use crate::app::App;
use crate::mcp::{self, Connector};
use crate::theme::*;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

const ERROR: Color32 = Color32::from_rgb(230, 110, 110);

fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) {
    egui::Frame::new()
        .fill(INPUT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(text).frame(egui::Frame::NONE).hint_text(hint).desired_width(width));
        });
}

fn small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).size(13.0)).corner_radius(CornerRadius::same(8)).min_size(egui::vec2(0.0, 28.0)))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn tile(ui: &mut egui::Ui, name: &str, on: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 10, CARD);
    ui.painter().rect_stroke(rect, 10, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::new(17.0, bold()), if on { ACCENT_HOVER } else { DIM });
}

impl App {
    pub(crate) fn connectors_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(
            RichText::new("Local MCP servers that give your model tools (files, fetch, databases…). Enabled connectors start with each message and are stopped afterwards. Tool calls ask for permission unless a connector is set to Auto-run. Only add commands you trust.")
                .size(12.5)
                .color(DIM),
        );
        ui.add_space(12.0);

        let mut remove = None;
        let mut probe = None;
        egui::ScrollArea::vertical().max_height((ui.available_height() - 165.0).max(100.0)).auto_shrink([false, true]).show(ui, |ui| {
            if self.settings.connectors.is_empty() {
                ui.label(RichText::new("No connectors yet.").color(DIM));
            }
            for (i, c) in self.settings.connectors.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    tile(ui, &c.name, c.enabled);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(&c.name).size(15.0).color(TEXT));
                        let status = crate::util::short(&self.conn_status.get(&c.name).cloned().unwrap_or_else(|| "Local MCP server".into()), 46);
                        let color = if status.starts_with("Error") { ERROR } else { DIM };
                        ui.label(RichText::new(status).size(12.5).color(color));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_button(ui, "Remove").clicked() {
                            remove = Some(i);
                        }
                        if small_button(ui, "Test").clicked() {
                            probe = Some((c.name.clone(), c.command.clone()));
                        }
                        ui.checkbox(&mut c.enabled, "").on_hover_text("Enabled");
                        ui.checkbox(&mut c.auto_approve, RichText::new("Auto-run").size(12.0).color(DIM)).on_hover_text("Run this connector's tools without asking each time");
                    });
                });
                ui.add_space(8.0);
                ui.painter().hline(ui.min_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, BORDER));
                ui.add_space(10.0);
            }
        });
        if let Some(i) = remove {
            let c = self.settings.connectors.remove(i);
            self.conn_status.remove(&c.name);
        }
        if let Some((name, cmd)) = probe {
            self.conn_status.insert(name.clone(), "Testing…".into());
            let (tx, ctx) = (self.conn_tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send((name, mcp::probe(&cmd)));
                ctx.request_repaint();
            });
        }

        ui.add_space(16.0);
        ui.label(RichText::new("Add a connector").size(14.0).color(TEXT));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            field(ui, &mut self.conn_name, "Name", 110.0);
            let w = ui.available_width() - 80.0;
            field(ui, &mut self.conn_cmd, "npx -y @modelcontextprotocol/server-filesystem /path", w.max(120.0));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let name = self.conn_name.trim().to_string();
            let cmd = self.conn_cmd.trim().to_string();
            let exists = self.settings.connectors.iter().any(|c| c.name == name);
            let ok = !name.is_empty() && !cmd.is_empty() && !exists;
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Add").color(Color32::WHITE).size(13.0)).fill(ACCENT).corner_radius(CornerRadius::same(8)).min_size(egui::vec2(60.0, 28.0))).clicked() {
                self.settings.connectors.push(Connector { name, command: cmd, enabled: true, auto_approve: false });
                self.conn_name.clear();
                self.conn_cmd.clear();
            }
            ui.label(RichText::new("Presets:").size(12.5).color(DIM));
            if small_button(ui, "Files").clicked() {
                let home = dirs::home_dir().map(|h| h.display().to_string()).unwrap_or_else(|| "/".into());
                let home = if home.contains(' ') { format!("\"{home}\"") } else { home };
                self.conn_name = "Files".into();
                self.conn_cmd = format!("npx -y @modelcontextprotocol/server-filesystem {home}");
            }
            if small_button(ui, "Fetch").clicked() {
                self.conn_name = "Fetch".into();
                self.conn_cmd = "uvx mcp-server-fetch".into();
            }
        });
        if self.settings.connectors.iter().any(|c| c.name == self.conn_name.trim()) {
            ui.label(RichText::new("A connector with this name already exists.").size(12.5).color(ERROR));
        }
        ui.add_space(14.0);
    }
}
