use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const BG: Color32 = Color32::from_rgb(14, 14, 17);
pub const SIDEBAR: Color32 = Color32::from_rgb(9, 9, 11);
pub const CARD: Color32 = Color32::from_rgb(22, 22, 27);
pub const CARD_HOVER: Color32 = Color32::from_rgb(30, 30, 37);
pub const INPUT: Color32 = Color32::from_rgb(20, 20, 25);
pub const BORDER: Color32 = Color32::from_rgb(36, 36, 43);
pub const ACCENT: Color32 = Color32::from_rgb(38, 150, 140);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(52, 172, 160);
pub const TEXT: Color32 = Color32::from_rgb(230, 230, 236);
pub const DIM: Color32 = Color32::from_rgb(128, 128, 140);
pub const RADIUS: u8 = 12;

pub fn bold() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("ubuntu-r".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/Ubuntu-R.ttf")).into());
    fonts.font_data.insert("ubuntu-b".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSans-Bold.ttf")).into());
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "ubuntu-r".into());
    fonts.families.insert(bold(), vec!["ubuntu-b".into(), "ubuntu-r".into()]);
    ctx.set_fonts(fonts);
}

pub fn setup_style(ctx: &egui::Context) {
    setup_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = Color32::from_rgb(18, 18, 22);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.extreme_bg_color = Color32::from_rgb(10, 10, 12);
    v.hyperlink_color = Color32::from_rgb(110, 190, 220);
    v.menu_corner_radius = CornerRadius::same(12);
    v.window_corner_radius = CornerRadius::same(16);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(30, 90, 86);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(150, 215, 205));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.corner_radius = CornerRadius::same(9);
    }
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_fill = CARD_HOVER;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 9.0);
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(18.5, bold()));
        s.text_styles.iter_mut().for_each(|(k, f)| {
            f.size = match k {
                egui::TextStyle::Heading => 18.5,
                egui::TextStyle::Small => 12.0,
                egui::TextStyle::Monospace => 14.0,
                _ => 16.0,
            }
        });
    });
}
