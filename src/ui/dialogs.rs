use crate::app::App;
use crate::ollama::Decision;
use crate::theme::*;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(17, 17, 21))
        .stroke(Stroke::new(1.0, Color32::from_rgb(44, 44, 52)))
        .corner_radius(CornerRadius::same(14))
        .shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(160) })
        .inner_margin(Margin::same(20))
}

fn button(ui: &mut egui::Ui, label: &str, primary: bool) -> egui::Response {
    let text = RichText::new(label).size(13.5).color(if primary { Color32::WHITE } else { TEXT });
    let b = egui::Button::new(text).corner_radius(CornerRadius::same(9)).min_size(egui::vec2(0.0, 30.0));
    ui.add(if primary { b.fill(ACCENT) } else { b }).on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    /// Modal prompts: tool approval, chat deletion and renaming.
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        self.approval_dialog(ctx);
        self.delete_dialog(ctx);
        self.rename_dialog(ctx);
    }

    fn approval_dialog(&mut self, ctx: &egui::Context) {
        let Some(a) = &self.pending_approval else { return };
        let (connector, tool, args) = (a.connector.clone(), a.tool.clone(), a.args.clone());
        let mut decision = None;
        egui::Window::new("approval")
            .title_bar(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([460.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .frame(card())
            .show(ctx, |ui| {
                ui.label(RichText::new("Allow this tool call?").size(17.0).color(TEXT));
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{connector} · {tool}")).size(14.0).color(ACCENT_HOVER));
                ui.add_space(8.0);
                egui::Frame::new().fill(INPUT).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(if args.trim().is_empty() || args == "null" { "(no arguments)" } else { &args }).monospace().size(12.5).color(DIM));
                    });
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if button(ui, "Allow once", true).clicked() {
                        decision = Some(Decision::Once);
                    }
                    if button(ui, &format!("Always allow {connector}"), false).clicked() {
                        decision = Some(Decision::Always);
                    }
                    if button(ui, "Deny", false).clicked() {
                        decision = Some(Decision::Deny);
                    }
                });
            });
        if let Some(d) = decision {
            if let Some(a) = self.pending_approval.take() {
                if d == Decision::Always {
                    if let Some(c) = self.settings.connectors.iter_mut().find(|c| c.name == a.connector) {
                        c.auto_approve = true;
                    }
                    self.save();
                }
                let _ = a.reply.send(d);
            }
        }
    }

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete else { return };
        let Some(title) = self.chats.iter().find(|c| c.id == id).map(|c| c.title.clone()) else {
            self.confirm_delete = None;
            return;
        };
        let (mut yes, mut no) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        egui::Window::new("delete_chat")
            .title_bar(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([380.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .frame(card())
            .show(ctx, |ui| {
                ui.label(RichText::new("Delete this chat?").size(17.0).color(TEXT));
                ui.add_space(6.0);
                ui.label(RichText::new(format!("“{}” will be removed permanently.", crate::util::short(&title, 50))).size(13.0).color(DIM));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    yes = button(ui, "Delete", true).clicked();
                    no |= button(ui, "Cancel", false).clicked();
                });
            });
        if yes {
            self.delete_chat(id);
        }
        if yes || no {
            self.confirm_delete = None;
        }
    }

    fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some((id, text)) = &mut self.renaming else { return };
        let id = *id;
        let (mut save, mut cancel) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        egui::Window::new("rename_chat")
            .title_bar(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([380.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .frame(card())
            .show(ctx, |ui| {
                ui.label(RichText::new("Rename chat").size(17.0).color(TEXT));
                ui.add_space(10.0);
                egui::Frame::new().fill(INPUT).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(9)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(text).frame(egui::Frame::NONE).desired_width(f32::INFINITY));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    save |= button(ui, "Save", true).clicked();
                    cancel |= button(ui, "Cancel", false).clicked();
                });
            });
        if save {
            let t = std::mem::take(text);
            self.rename_chat(id, &t);
        }
        if save || cancel {
            self.renaming = None;
        }
    }
}
