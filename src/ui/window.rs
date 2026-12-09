use eframe::egui::{self, Color32, CornerRadius, Margin, RichText};
use crate::icons::{draw_icon, Icon};
use crate::theme::*;

pub fn icon_button(ui: &mut egui::Ui, icon: Icon) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), egui::Sense::click());
    if resp.hovered() {
        let fill = if icon == Icon::Close { Color32::from_rgb(170, 50, 50) } else { Color32::from_rgb(34, 34, 41) };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }
    draw_icon(ui.painter(), icon, rect.center(), Color32::from_rgb(190, 190, 200));
    resp
}

// Frameless windows have no native resize border, so emulate one.
pub fn resize_handles(ctx: &egui::Context) {
    use egui::viewport::ResizeDirection as D;
    let (pos, size) = ctx.input(|i| (i.pointer.hover_pos(), i.viewport_rect().size()));
    let Some(pos) = pos else { return };
    let m = 5.0;
    let (l, r, t, b) = (pos.x < m, pos.x > size.x - m, pos.y < m, pos.y > size.y - m);
    let (dir, cursor) = match (l, r, t, b) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeSouthEast),
        (true, ..) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        (_, _, _, true) => (D::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

pub fn title_bar(ui: &mut egui::Ui, ctx: &egui::Context, maximized: bool, sidebar_open: &mut bool) {
        egui::Panel::top("titlebar").exact_size(40.0).show_separator_line(false).frame(egui::Frame::new().inner_margin(Margin::symmetric(12, 4))).show(ui, |ui| {
            let drag = ui.interact(ui.max_rect(), ui.next_auto_id(), egui::Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            ui.horizontal_centered(|ui| {
                if icon_button(ui, Icon::Sidebar).on_hover_text("Toggle sidebar").clicked() {
                    *sidebar_open = !*sidebar_open;
                }
                ui.label(RichText::new("Marvin").color(DIM).size(13.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, Icon::Close).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if icon_button(ui, Icon::Max).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }
                    if icon_button(ui, Icon::Min).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                });
            });
        });
}

