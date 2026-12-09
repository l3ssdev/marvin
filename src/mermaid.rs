//! Draws Mermaid diagrams locally: parse and lay out to SVG, then rasterise to an image.
use eframe::egui;
use mermaid_rs_renderer::{render_with_options, RenderOptions, Theme};

const MAX_SIDE: f32 = 4000.0;
const MAX_SOURCE: usize = 20_000;

pub fn key(src: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    format!("mermaid:{:x}", h.finish())
}

pub fn render(src: &str) -> Result<egui::ColorImage, String> {
    if src.len() > MAX_SOURCE {
        return Err("diagram is too large".into());
    }
    let theme = Theme::dark();
    let font = theme.font_family.split(',').next().unwrap_or("sans-serif").trim().trim_matches('"').to_string();
    let background = theme.background.clone();
    let svg = render_with_options(src, RenderOptions { theme, ..RenderOptions::modern() }).map_err(|e| e.to_string())?;

    let mut opt = usvg::Options { font_family: font, ..Default::default() };
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(&svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    // Twice the size keeps text sharp on high-DPI screens.
    let scale = (2.0_f32).min(MAX_SIDE / size.width().max(size.height()).max(1.0));
    let (w, h) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or("diagram is too large")?;
    if let Some(c) = parse_hex(&background) {
        pixmap.fill(c);
    }
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()))
}

fn parse_hex(s: &str) -> Option<resvg::tiny_skia::Color> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(resvg::tiny_skia::Color::from_rgba8(v(0)?, v(2)?, v(4)?, 255))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_flowchart_and_sequence() {
        for src in ["flowchart TD\n A[Start] --> B{Ok?}\n B -->|yes| C[Done]", "sequenceDiagram\n Customer->>ATM: Insert card\n ATM-->>Customer: Receipt"] {
            let img = render(src).expect("renders");
            assert!(img.width() > 50 && img.height() > 50);
        }
        assert!(render("this is not a diagram").is_err());
    }
}
