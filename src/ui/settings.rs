use crate::app::App;
use crate::icons::Icon;
use crate::net::validate_host;
use crate::storage::SYSTEM_PROMPT;
use crate::update::{self, State as UpdateState};
use crate::theme::*;
use crate::ui::window::icon_button;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

pub(super) const ERROR: Color32 = Color32::from_rgb(230, 110, 110);

pub(super) fn section(ui: &mut egui::Ui, title: &str, hint: &str) {
    ui.label(RichText::new(title).size(15.0).color(TEXT));
    ui.label(RichText::new(hint).size(12.5).color(DIM));
    ui.add_space(8.0);
}

pub(super) fn field_frame() -> egui::Frame {
    egui::Frame::new().fill(INPUT).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(12, 8))
}

pub(super) fn pill_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(13.5))
            .corner_radius(CornerRadius::same(10))
            .min_size(egui::vec2(0.0, 32.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        // Dim the app behind the modal; clicking the backdrop or pressing Esc closes it.
        let screen = ctx.content_rect();
        let backdrop = egui::Area::new(egui::Id::NULL.with("settings_backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(RADIUS), Color32::from_black_alpha(150));
            resp
        });
        let mut close = backdrop.inner.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape));

        let size = egui::vec2(860.0f32.min(screen.width() - 40.0), 580.0f32.min(screen.height() - 40.0));
        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(17, 17, 21))
            .stroke(Stroke::new(1.0, Color32::from_rgb(44, 44, 52)))
            .corner_radius(CornerRadius::same(18))
            .shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 0, color: Color32::from_black_alpha(160) })
            .inner_margin(Margin::ZERO);
        egui::Window::new("Settings")
            .title_bar(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size(size)
            .resizable(false)
            .collapsible(false)
            .frame(frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let header_h = 56.0;
                ui.allocate_ui_with_layout(egui::vec2(size.x, header_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(26.0);
                    ui.label(RichText::new("Settings").size(18.0).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(14.0);
                        if icon_button(ui, Icon::Close).clicked() {
                            close = true;
                        }
                    });
                });
                let (line, _) = ui.allocate_exact_size(egui::vec2(size.x, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(line, 0.0, BORDER);

                let body_h = size.y - header_h - 1.0;
                let side_w = 220.0;
                ui.allocate_ui_with_layout(egui::vec2(size.x, body_h), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.allocate_ui_with_layout(egui::vec2(side_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.add_space(14.0);
                        for (i, (icon, label)) in [(Icon::Settings, "General"), (Icon::Code, "Models"), (Icon::Search, "Memory"), (Icon::Terminal, "Connectors"), (Icon::Spark, "Updates")].into_iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(side_w - 28.0, 36.0), egui::Sense::click());
                                let on = self.settings_tab == i;
                                if on || resp.hovered() {
                                    ui.painter().rect_filled(rect, CornerRadius::same(9), if on { CARD_HOVER } else { Color32::from_rgb(26, 26, 32) });
                                }
                                let col = if on { TEXT } else { DIM };
                                crate::icons::draw_icon(ui.painter(), icon, egui::pos2(rect.left() + 20.0, rect.center().y), col);
                                ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), col);
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.settings_tab = i;
                                }
                            });
                            ui.add_space(3.0);
                        }
                    });
                    let (vline, _) = ui.allocate_exact_size(egui::vec2(1.0, body_h), egui::Sense::hover());
                    ui.painter().rect_filled(vline, 0.0, BORDER);

                    let content_w = size.x - side_w - 1.0;
                    ui.allocate_ui_with_layout(egui::vec2(content_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::Frame::new().inner_margin(Margin::symmetric(30, 22)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                            ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);
                            ui.set_width(content_w - 60.0);
                            ui.set_height(body_h - 44.0);
                            let title = ["General", "Models", "Memory", "Connectors", "Updates"][self.settings_tab.min(4)];
                            ui.label(RichText::new(title).size(20.0).color(TEXT));
                            ui.add_space(14.0);
                            match self.settings_tab {
                                1 => self.models_tab(ui, ctx),
                                2 => self.memory_tab(ui),
                                3 => self.connectors_tab(ui, ctx),
                                tab => {
                                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                        ui.set_width(ui.available_width() - 12.0);
                                        if tab == 0 {
                                            self.general_tab(ui);
                                        } else {
                                            self.updates_tab(ui, ctx);
                                        }
                                    });
                                }
                            }
                        });
                    });
                });
            });

        if close {
            self.show_settings = false;
            self.save();
            self.refresh_models();
        }
    }

    fn general_tab(&mut self, ui: &mut egui::Ui) {
        section(ui, "Ollama host", "Where your local models are served.");
        field_frame().show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.settings.host).frame(egui::Frame::NONE).desired_width(f32::INFINITY));
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.settings.allow_remote_host, RichText::new("Allow remote host").size(13.5))
            .on_hover_text("Off: only localhost is accepted, so your prompts stay on this machine.");
        if let Err(e) = validate_host(&self.settings.host, self.settings.allow_remote_host) {
            ui.label(RichText::new(e).size(12.5).color(ERROR));
        }
        ui.add_space(8.0);
        if pill_button(ui, "Reload models").clicked() {
            self.refresh_models();
            self.save();
        }

        ui.add_space(24.0);
        section(ui, "Context window", "Tokens of history Ollama keeps (num_ctx). 0 uses the model's default, which is often small for long chats.");
        field_frame().show(ui, |ui| {
            ui.add(egui::DragValue::new(&mut self.settings.num_ctx).range(0..=1_048_576).speed(256));
        });

        self.generation_section(ui);

        ui.add_space(24.0);
        section(ui, "System prompt", "Instructions sent with every conversation.");
        field_frame().show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.settings.system_prompt).frame(egui::Frame::NONE).desired_rows(8).desired_width(f32::INFINITY));
        });
        ui.add_space(8.0);
        if pill_button(ui, "Reset prompt").clicked() {
            self.settings.system_prompt = SYSTEM_PROMPT.into();
        }
        self.chats_section(ui);
        ui.add_space(8.0);
    }

    fn updates_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, &format!("Marvin v{}", update::VERSION), "Manifest URL (https) published with marvin-release. Leave empty to disable.");
        field_frame().show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.settings.update_url).frame(egui::Frame::NONE).hint_text("https://example.com/marvin/latest.json").desired_width(f32::INFINITY));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if pill_button(ui, "Check for updates").clicked() && !self.settings.update_url.trim().is_empty() {
                self.check_updates(ctx);
            }
            ui.add_space(10.0);
            let (text, color) = match &self.update {
                UpdateState::Checking => ("Checking…".to_string(), DIM),
                UpdateState::UpToDate => ("You're on the latest version.".to_string(), DIM),
                UpdateState::Available(m) => (format!("v{} is available.", m.version), ACCENT_HOVER),
                UpdateState::Failed(e) | UpdateState::InstallFailed(e) => (e.clone(), ERROR),
                _ => (String::new(), DIM),
            };
            ui.label(RichText::new(text).size(12.5).color(color));
        });
    }
}
