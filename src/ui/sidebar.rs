use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use crate::app::App;
use crate::icons::{draw_icon, Icon};
use crate::storage::save_chat;
use crate::theme::*;
use crate::update::State as UpdateState;
use crate::util::*;

impl App {
    fn update_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (title, detail, action): (String, String, Option<&str>) = match &self.update {
            UpdateState::Available(m) => (format!("Update available · v{}", m.version), short(m.notes.lines().next().unwrap_or("A new version is ready."), 60), Some("Update")),
            UpdateState::Installing => ("Updating…".into(), "Downloading and verifying".into(), None),
            UpdateState::Ready => ("Update installed".into(), "Restart Marvin to use the new version.".into(), Some("Restart")),
            UpdateState::InstallFailed(e) => ("Update failed".into(), short(e, 90), Some("Retry")),
            _ => return,
        };
        ui.add_space(6.0);
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, ACCENT)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).color(TEXT).size(14.0));
            ui.label(RichText::new(detail).color(DIM).size(12.0));
            if let Some(label) = action {
                ui.add_space(6.0);
                let b = egui::Button::new(RichText::new(label).color(Color32::WHITE).size(13.0)).fill(ACCENT).corner_radius(CornerRadius::same(8));
                if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    match self.update {
                        UpdateState::Ready => self.restart_app(&ctx),
                        UpdateState::InstallFailed(_) => self.check_updates(&ctx),
                        _ => self.install_update(&ctx),
                    }
                }
            } else {
                ui.add_space(4.0);
                ui.add(egui::ProgressBar::new(0.0).animate(true).desired_height(4.0));
            }
        });
        ui.add_space(6.0);
    }

    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if let Some(e) = &self.models_err {
            ui.colored_label(Color32::from_rgb(230, 110, 110), short(e, 120));
        }
        ui.add_space(8.0);

        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
                draw_icon(ui.painter(), Icon::Search, r.center(), DIM);
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search chats").frame(egui::Frame::NONE).desired_width(f32::INFINITY));
            });
        });
        ui.add_space(6.0);
        if nav_item(ui, Icon::Plus, "New chat", false).clicked() && !self.streaming {
            self.current = None;
            self.input.clear();
        }
        if nav_item(ui, Icon::Settings, "Settings", false).clicked() {
            self.show_settings = true;
        }
        ui.add_space(8.0);

        egui::Panel::bottom("update_card").show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| self.update_card(ui));

        let q = self.search.to_lowercase();
        let mut rows: Vec<(usize, String, u64, bool)> = self
            .chats
            .iter()
            .enumerate()
            .filter(|(_, c)| q.is_empty() || c.title.to_lowercase().contains(&q) || c.messages.iter().any(|m| m.content.to_lowercase().contains(&q)))
            .map(|(i, c)| (i, c.title.clone(), c.updated, c.pinned))
            .collect();
        rows.sort_by_key(|r| !r.3);
        let mut select = None;
        let mut action: Option<(usize, RowAction)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut last_bucket = 255;
            for (i, title, updated, pinned) in &rows {
                let (b, label) = if *pinned { (0, "Pinned") } else { let (b, l) = bucket(*updated); (b + 1, l) };
                if b != last_bucket {
                    last_bucket = b;
                    ui.add_space(8.0);
                    ui.label(RichText::new(label).color(DIM).size(11.5));
                    ui.add_space(2.0);
                }
                match chat_row(ui, title, self.current == Some(*i), *pinned) {
                    RowAction::Select => select = Some(*i),
                    RowAction::None => {}
                    a => action = Some((*i, a)),
                }
            }
            if rows.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(if q.is_empty() { "No chats yet" } else { "No matches" }).color(DIM).size(12.5));
            }
        });
        if !self.streaming {
            if let Some(i) = select {
                self.current = Some(i);
                self.scroll_bottom = true;
            }
        }
        if let Some((i, a)) = action {
            let id = self.chats[i].id;
            match a {
                RowAction::Delete if !self.streaming => self.confirm_delete = Some(id),
                RowAction::Rename => self.renaming = Some((id, self.chats[i].title.clone())),
                RowAction::TogglePin => {
                    self.chats[i].pinned = !self.chats[i].pinned;
                    save_chat(&self.chats[i]);
                }
                _ => {}
            }
        }
    }
}

pub enum RowAction {
    None,
    Select,
    Delete,
    Rename,
    TogglePin,
}

pub fn chat_row(ui: &mut egui::Ui, title: &str, selected: bool, pinned: bool) -> RowAction {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
    let hovered = resp.hovered();
    if selected || hovered {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if selected { CARD_HOVER } else { CARD });
    }
    ui.painter().text(
        rect.left_center() + egui::vec2(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        short(&if pinned { format!("• {title}") } else { title.to_string() }, 26),
        egui::FontId::proportional(14.5),
        if selected { TEXT } else { Color32::from_rgb(190, 190, 200) },
    );
    let mut action = if resp.clicked() { RowAction::Select } else { RowAction::None };
    if hovered || selected {
        let tr = egui::Rect::from_center_size(rect.right_center() - egui::vec2(16.0, 0.0), egui::vec2(24.0, 24.0));
        let t = ui.interact(tr, resp.id.with("del"), egui::Sense::click());
        if t.hovered() {
            ui.painter().rect_filled(tr, CornerRadius::same(6), Color32::from_rgb(52, 52, 62));
        }
        draw_icon(ui.painter(), Icon::Trash, tr.center(), if t.hovered() { TEXT } else { DIM });
        if t.clicked() {
            action = RowAction::Delete;
        }
    }
    resp.context_menu(|ui| {
        if ui.button("Rename").clicked() {
            action = RowAction::Rename;
            ui.close();
        }
        if ui.button(if pinned { "Unpin" } else { "Pin to top" }).clicked() {
            action = RowAction::TogglePin;
            ui.close();
        }
        if ui.button("Delete").clicked() {
            action = RowAction::Delete;
            ui.close();
        }
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    action
}

pub fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    if selected || resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if selected { CARD_HOVER } else { CARD });
    }
    draw_icon(ui.painter(), icon, rect.left_center() + egui::vec2(18.0, 0.0), Color32::from_rgb(200, 200, 210));
    ui.painter().text(rect.left_center() + egui::vec2(38.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(15.0), TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn model_row(ui: &mut egui::Ui, name: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
    if selected || resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(9), if selected { Color32::from_rgb(24, 52, 50) } else { CARD_HOVER });
    }
    let (title, detail) = model_parts(name);
    let x = rect.left() + 12.0;
    ui.painter().text(egui::pos2(x, rect.top() + 7.0), egui::Align2::LEFT_TOP, short(&title, 30), egui::FontId::proportional(14.5), TEXT);
    ui.painter().text(egui::pos2(x, rect.top() + 26.0), egui::Align2::LEFT_TOP, short(&detail, 34), egui::FontId::proportional(12.0), DIM);
    if selected {
        ui.painter().circle_filled(egui::pos2(rect.right() - 16.0, rect.center().y), 4.0, ACCENT_HOVER);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
