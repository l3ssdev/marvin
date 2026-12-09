use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use crate::app::App;
use crate::icons::{draw_icon, Icon};
use crate::theme::*;

use std::sync::atomic::Ordering;

impl App {
    pub(crate) fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.2).max(10.0));
            ui.label(RichText::new("Welcome to Marvin").size(30.0).color(TEXT));
            ui.add_space(4.0);
            ui.label(RichText::new("Local models for web research, coding and technical work").color(DIM));
            ui.add_space(28.0);

            let gap = 12.0;
            let cw = ((width - 3.0 * gap) / 4.0).clamp(130.0, 200.0);
            let cards = [
                (Icon::Globe, "Research the web", "Search and answer with cited sources.", Color32::from_rgb(60, 130, 255), "Search the web for "),
                (Icon::Terminal, "Debug an error", "Paste a stack trace or log output.", Color32::from_rgb(235, 130, 60), "Help me debug this error:\n\n"),
                (Icon::Spark, "Explain a concept", "Clear, technical explanations.", Color32::from_rgb(214, 110, 150), "Explain in detail: "),
                (Icon::Code, "Write code", "Functions, scripts and snippets.", Color32::from_rgb(40, 190, 170), "Write a function that "),
            ];
            let total = cw * 4.0 + gap * 3.0;
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = gap;
                for (icon, title, desc, tint, prompt) in cards {
                    if feature_card(ui, cw, icon, title, desc, tint).clicked() {
                        self.input = prompt.to_string();
                    }
                }
            });
            ui.add_space(30.0);
            self.input_box(ui, ctx, width);
        });
    }

    pub(crate) fn input_box(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) {
        let frame = egui::Frame::new()
            .fill(INPUT)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(width - 34.0);
                if !self.attachments.is_empty() {
                    let mut remove = None;
                    ui.horizontal_wrapped(|ui| {
                        for (i, a) in self.attachments.iter().enumerate() {
                            let kind = if a.image.is_some() { "Image" } else { "File" };
                            if ui.small_button(format!("{kind}: {}  ×", crate::util::short(&a.name, 28))).on_hover_text("Remove").clicked() {
                                remove = Some(i);
                            }
                        }
                    });
                    if let Some(i) = remove {
                        self.attachments.remove(i);
                    }
                    ui.add_space(4.0);
                }
                let matches = self.slash_matches();
                let mut enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                if !matches.is_empty() {
                    self.slash_sel = self.slash_sel.min(matches.len() - 1);
                    let (down, up, tab) = ui.input_mut(|i| {
                        (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
                    });
                    if down {
                        self.slash_sel = (self.slash_sel + 1) % matches.len();
                    }
                    if up {
                        self.slash_sel = (self.slash_sel + matches.len() - 1) % matches.len();
                    }
                    if tab || (enter && self.input.trim_end() != matches[self.slash_sel].0.trim_end()) {
                        self.input = matches[self.slash_sel].0.to_string();
                        enter = false;
                    }
                }
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut self.input)
                        .hint_text("Ask anything — code, debugging, research…")
                        .desired_rows(1)
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE)
                        .lock_focus(true),
                );
                if resp.has_focus() && enter {
                    while self.input.ends_with('\n') {
                        self.input.pop();
                    }
                    self.send(ctx);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    self.plus_menu(ui);
                    if self.settings.web_search && search_chip(ui).clicked() {
                        self.settings.web_search = false;
                        self.save();
                    }
                    if !self.notice.is_empty() {
                        ui.label(RichText::new(crate::util::short(&self.notice, 60)).size(12.0).color(DIM));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if round_button(ui, self.streaming).clicked() {
                            if self.streaming {
                                self.stop.store(true, Ordering::Relaxed);
                            } else {
                                self.send(ctx);
                            }
                        }
                        self.model_picker(ui);
                        self.thinking_picker(ui);
                    });
                });
            });
        self.slash_popup(ctx, frame.response.rect);
    }
}

const SLASH_COMMANDS: [(&str, &str); 2] = [
    ("/compact", "Summarise older messages to free up context"),
    ("/remember ", "Save a fact to memory, e.g. /remember I prefer Rust"),
];

impl App {
    /// Commands matching what has been typed, while the input is just a slash word.
    fn slash_matches(&self) -> Vec<(&'static str, &'static str)> {
        let t = self.input.as_str();
        let word = t.trim_end();
        if !word.starts_with('/') || word.contains(char::is_whitespace) {
            return Vec::new();
        }
        SLASH_COMMANDS.iter().copied().filter(|c| c.0.starts_with(word)).collect()
    }

    /// Floating list of commands above the input box.
    fn slash_popup(&mut self, ctx: &egui::Context, anchor: egui::Rect) {
        let matches = self.slash_matches();
        if matches.is_empty() {
            return;
        }
        let mut picked = None;
        egui::Area::new(egui::Id::NULL.with("slash_popup")).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(anchor.left_top() + egui::vec2(8.0, -8.0)).show(ctx, |ui| {
            egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(6)).show(ui, |ui| {
                ui.set_width((anchor.width() * 0.6).clamp(260.0, 460.0));
                for (i, (cmd, desc)) in matches.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
                    if resp.hovered() {
                        self.slash_sel = i;
                    }
                    if i == self.slash_sel {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), CARD_HOVER);
                    }
                    ui.painter().text(rect.left_top() + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, cmd.trim_end(), egui::FontId::monospace(14.0), ACCENT_HOVER);
                    ui.painter().text(rect.left_top() + egui::vec2(10.0, 24.0), egui::Align2::LEFT_TOP, desc, egui::FontId::proportional(12.0), DIM);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(*cmd);
                    }
                }
            });
        });
        if let Some(cmd) = picked {
            self.input = cmd.to_string();
            if cmd.trim_end() == "/compact" {
                self.send(ctx);
            }
        }
    }

    /// "+" button with a menu for photos, files and web search.
    fn plus_menu(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
        ui.painter().circle_filled(rect.center(), 15.0, if resp.hovered() { CARD_HOVER } else { CARD });
        ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(1.0, BORDER));
        draw_icon(ui.painter(), Icon::Plus, rect.center(), TEXT);
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let mut picked = None;
        egui::Popup::menu(&resp).align(egui::RectAlign::TOP_START).gap(8.0).width(230.0).show(|ui| {
            ui.set_min_width(220.0);
            if menu_item(ui, Icon::Plus, "Add photos", false).clicked() {
                picked = Some(true);
                ui.close();
            }
            if menu_item(ui, Icon::Code, "Add files", false).clicked() {
                picked = Some(false);
                ui.close();
            }
            if menu_item(ui, Icon::Globe, "Web search", self.settings.web_search).clicked() {
                self.settings.web_search = !self.settings.web_search;
                self.save();
                ui.close();
            }
        });
        if let Some(images_only) = picked.filter(|_| !self.streaming) {
            match crate::attach::pick(true, images_only) {
                Ok(p) => self.add_files(p),
                Err(e) => self.notice = e,
            }
        }
    }

    /// Model for this chat; unloading of the previous model happens on send.
    fn model_picker(&mut self, ui: &mut egui::Ui) {
        let current = self.chat_model();
        let label = if current.is_empty() { "No models".to_string() } else { crate::util::short(&crate::util::model_parts(&current).0, 24) };
        let enabled = !self.streaming;
        let resp = dropdown_pill(ui, None, &label, enabled).on_hover_text("Model for this chat");
        let mut chosen = None;
        if enabled {
            egui::Popup::menu(&resp).align(egui::RectAlign::TOP_END).gap(8.0).width(280.0).show(|ui| {
                ui.set_min_width(270.0);
                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    for m in &self.models {
                        if super::sidebar::model_row(ui, m, *m == current).clicked() {
                            chosen = Some(m.clone());
                            ui.close();
                        }
                    }
                });
            });
        }
        if let Some(m) = chosen {
            self.set_chat_model(&m);
        }
    }

    /// Whether the model may reason before answering.
    fn thinking_picker(&mut self, ui: &mut egui::Ui) {
        use crate::storage::Thinking;
        let label = match self.settings.thinking {
            Thinking::Auto => "Thinking: Auto",
            Thinking::On => "Thinking: On",
            Thinking::Off => "Thinking: Off",
        };
        let enabled = !self.streaming;
        let resp = dropdown_pill(ui, Some(Icon::Spark), label, enabled).on_hover_text("Let the model reason before answering. Off is faster.");
        if !enabled {
            return;
        }
        let mut chosen = None;
        egui::Popup::menu(&resp).align(egui::RectAlign::TOP_END).gap(8.0).width(280.0).show(|ui| {
            ui.set_min_width(270.0);
            for (v, title, desc) in [
                (Thinking::Auto, "Auto", "Only on models that think fast"),
                (Thinking::On, "On", "Better answers, slower to start"),
                (Thinking::Off, "Off", "Answers straight away"),
            ] {
                if choice_row(ui, title, desc, self.settings.thinking == v).clicked() {
                    chosen = Some(v);
                    ui.close();
                }
            }
        });
        if let Some(v) = chosen {
            self.settings.thinking = v;
            self.save();
        }
    }
}

/// Rounded pill with an optional icon, a label and a drop-down arrow; attach a popup to the response.
fn dropdown_pill(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, enabled: bool) -> egui::Response {
    let fg = if enabled { TEXT } else { DIM };
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0), fg);
    let lead = if icon.is_some() { 22.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 44.0 + lead, 30.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hot = enabled && (resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)));
    ui.painter().rect_filled(rect, CornerRadius::same(15), if hot { CARD_HOVER } else { CARD });
    ui.painter().rect_stroke(rect, CornerRadius::same(15), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    if let Some(icon) = icon {
        draw_icon(ui.painter(), icon, rect.left_center() + egui::vec2(20.0, 0.0), if enabled { ACCENT_HOVER } else { DIM });
    }
    ui.painter().galley(egui::pos2(rect.left() + 14.0 + lead, rect.center().y - galley.size().y / 2.0), galley, fg);
    let c = egui::pos2(rect.right() - 17.0, rect.center().y);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![c + egui::vec2(-4.5, -2.0), c + egui::vec2(4.5, -2.0), c + egui::vec2(0.0, 3.5)],
        DIM,
        Stroke::NONE,
    ));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Two-line option row with a check mark, for small choice menus.
fn choice_row(ui: &mut egui::Ui, title: &str, desc: &str, checked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(260.0), 46.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), CARD_HOVER);
    }
    ui.painter().text(rect.left_top() + egui::vec2(14.0, 9.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(14.5), TEXT);
    ui.painter().text(rect.left_top() + egui::vec2(14.0, 27.0), egui::Align2::LEFT_TOP, desc, egui::FontId::proportional(12.0), DIM);
    if checked {
        draw_icon(ui.painter(), Icon::Check, rect.right_center() - egui::vec2(18.0, 0.0), ACCENT_HOVER);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Removable chip shown while web search is on.
fn search_chip(ui: &mut egui::Ui) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let fg = Color32::from_rgb(120, 205, 195);
    let galley = ui.painter().layout_no_wrap("Web search".into(), font, fg);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 70.0, 30.0), egui::Sense::click());
    let fill = Color32::from_rgba_unmultiplied(38, 150, 140, if resp.hovered() { 70 } else { 46 });
    ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(15), Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    draw_icon(ui.painter(), Icon::Globe, rect.left_center() + egui::vec2(18.0, 0.0), fg);
    ui.painter().galley(egui::pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    draw_icon(ui.painter(), Icon::Close, rect.right_center() - egui::vec2(16.0, 0.0), if resp.hovered() { TEXT } else { fg });
    resp.on_hover_text("Turn off web search").on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn menu_item(ui: &mut egui::Ui, icon: Icon, label: &str, checked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(220.0), 36.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), CARD_HOVER);
    }
    draw_icon(ui.painter(), icon, rect.left_center() + egui::vec2(18.0, 0.0), TEXT);
    ui.painter().text(rect.left_center() + egui::vec2(40.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), TEXT);
    if checked {
        draw_icon(ui.painter(), Icon::Check, rect.right_center() - egui::vec2(18.0, 0.0), ACCENT_HOVER);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn feature_card(ui: &mut egui::Ui, w: f32, icon: Icon, title: &str, desc: &str, tint: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 124.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(14), if resp.hovered() { CARD_HOVER } else { CARD });
    let glow = p.with_clip_rect(rect);
    let center = egui::pos2(rect.right() - 46.0, rect.top() + 38.0);
    for i in 0..9 {
        let r = 62.0 - i as f32 * 6.5;
        glow.circle_filled(center, r, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 9));
    }
    p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(56, 56, 66) } else { BORDER }), egui::StrokeKind::Inside);
    draw_icon(p, icon, rect.left_top() + egui::vec2(24.0, 26.0), tint);
    p.text(rect.left_top() + egui::vec2(16.0, 52.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(15.0), TEXT);
    let g = p.layout(desc.to_string(), egui::FontId::proportional(12.5), DIM, w - 32.0);
    p.galley(rect.left_top() + egui::vec2(16.0, 76.0), g, DIM);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn round_button(ui: &mut egui::Ui, stop: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    ui.painter().circle_filled(rect.center(), 16.0, if resp.hovered() { ACCENT_HOVER } else { ACCENT });
    draw_icon(ui.painter(), if stop { Icon::Stop } else { Icon::Send }, rect.center(), Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
