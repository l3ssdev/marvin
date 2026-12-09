use eframe::egui::{self, text::LayoutJob, Color32, CornerRadius, FontId, Margin, RichText, Stroke, TextFormat};
use egui_commonmark::syntect::{
    easy::HighlightLines,
    highlighting::ThemeSet,
    parsing::SyntaxSet,
    util::LinesWithEndings,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};
use std::cell::RefCell;

use crate::icons::{draw_icon, Icon};
use crate::theme::*;

const CODE_BG: Color32 = Color32::from_rgb(11, 11, 14);
const CODE_HEAD: Color32 = Color32::from_rgb(19, 19, 24);

enum Seg<'a> {
    Text(String),
    Code { lang: &'a str, code: String },
}

fn split(content: &str) -> Vec<Seg<'_>> {
    let mut segs = Vec::new();
    let mut text = String::new();
    let mut code: Option<(&str, String)> = None;
    for line in content.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            match code.take() {
                Some((lang, body)) => segs.push(Seg::Code { lang, code: body }),
                None => {
                    if !text.is_empty() {
                        segs.push(Seg::Text(promote_headings(&std::mem::take(&mut text))));
                    }
                    let lang = t.trim_start_matches('`').split_whitespace().next().unwrap_or("");
                    code = Some((lang, String::new()));
                }
            }
        } else if let Some((_, body)) = code.as_mut() {
            body.push_str(line);
            body.push('\n');
        } else {
            text.push_str(line);
            text.push('\n');
        }
    }
    if let Some((lang, body)) = code {
        segs.push(Seg::Code { lang, code: body });
    }
    if !text.is_empty() {
        segs.push(Seg::Text(promote_headings(&text)));
    }
    segs
}

/// Small local models often write "Section title:" as plain text; turn those lines into headings.
fn promote_headings(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len() + 16);
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        let prev_blank = i == 0 || lines[i - 1].trim().is_empty();
        let next_blank = i + 1 >= lines.len() || lines[i + 1].trim().is_empty();
        let looks_like_title = (3..=70).contains(&t.chars().count())
            && (t.ends_with(':') || t.ends_with('?'))
            && !t.starts_with(['-', '*', '#', '>', '|', '`'])
            && !t.chars().next().is_some_and(|c| c.is_ascii_digit())
            && !line.starts_with(' ')
            && t.split_whitespace().count() <= 10;
        let hashes = line.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            // Only h1 uses the bold font, so every heading level maps to it.
            out.push_str("# ");
            out.push_str(line[hashes..].trim());
        } else if prev_blank && next_blank && looks_like_title && mostly_capitalised(t) {
            out.push_str("# ");
            out.push_str(t.trim_end_matches(':'));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn mostly_capitalised(t: &str) -> bool {
    let long: Vec<&str> = t.split_whitespace().filter(|w| w.chars().count() > 3).collect();
    long.is_empty() || long.iter().filter(|w| w.starts_with(|c: char| c.is_uppercase())).count() * 2 >= long.len()
}

pub fn render(ui: &mut egui::Ui, cache: &mut CommonMarkCache, content: &str, key: (usize, usize)) {
    for (i, seg) in split(content).into_iter().enumerate() {
        match seg {
            Seg::Text(t) => {
                CommonMarkViewer::new().show(ui, cache, &t);
            }
            Seg::Code { lang, code } => code_block(ui, lang, &code, (key, i)),
        }
    }
}

fn code_block(ui: &mut egui::Ui, lang: &str, code: &str, id: impl Hash + std::fmt::Debug) {
    let code = code.trim_end_matches('\n');
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(CODE_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Frame::new()
                .fill(CODE_HEAD)
                .corner_radius(CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 })
                .inner_margin(Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let name = if lang.is_empty() { "text" } else { lang };
                        ui.label(RichText::new(name).small().color(DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            copy_button(ui, code, id);
                        });
                    });
                });
            egui::Frame::new().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(highlight(lang, code)).extend().selectable(true));
                });
            });
        });
    ui.add_space(4.0);
}

fn copy_button(ui: &mut egui::Ui, code: &str, id: impl Hash + std::fmt::Debug) {
    let state_id = egui::Id::NULL.with(("copied", id));
    let now = ui.input(|i| i.time);
    let at: Option<f64> = ui.data(|d| d.get_temp(state_id));
    let copied = at.is_some_and(|t| now - t < 1.6);
    let label = if copied { "Copied" } else { "Copy" };
    let galley = ui.painter().layout_no_wrap(label.into(), FontId::proportional(12.0), DIM);
    let size = egui::vec2(galley.size().x + 28.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let col = if resp.hovered() { TEXT } else { DIM };
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6, CARD_HOVER);
    }
    let icon = if copied { Icon::Check } else { Icon::Copy };
    draw_icon(ui.painter(), icon, egui::pos2(rect.left() + 12.0, rect.center().y), col);
    ui.painter().text(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        col,
    );
    if resp.clicked() {
        ui.ctx().copy_text(code.to_owned());
        ui.data_mut(|d| d.insert_temp(state_id, now));
    }
    if copied {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
    }
}

fn highlight(lang: &str, code: &str) -> Arc<LayoutJob> {
    thread_local! {
        static CACHE: RefCell<HashMap<u64, Arc<LayoutJob>>> = RefCell::new(HashMap::new());
    }
    static SYNTAXES: OnceLock<(SyntaxSet, ThemeSet)> = OnceLock::new();

    let mut h = DefaultHasher::new();
    (lang, code).hash(&mut h);
    let key = h.finish();
    if let Some(j) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return j;
    }
    let (ss, ts) = SYNTAXES.get_or_init(|| (SyntaxSet::load_defaults_newlines(), ThemeSet::load_defaults()));
    let font = FontId::monospace(13.5);
    let plain = TextFormat::simple(font.clone(), TEXT);
    let mut job = LayoutJob::default();
    let syntax = ss
        .find_syntax_by_token(lang)
        .or_else(|| ss.find_syntax_by_extension(lang))
        .filter(|_| !lang.is_empty());
    match (syntax, ts.themes.get("base16-ocean.dark")) {
        (Some(syn), Some(theme)) if code.len() < 60_000 => {
            let mut hl = HighlightLines::new(syn, theme);
            for line in LinesWithEndings::from(code) {
                match hl.highlight_line(line, ss) {
                    Ok(ranges) => {
                        for (st, text) in ranges {
                            let c = st.foreground;
                            job.append(text, 0.0, TextFormat::simple(font.clone(), Color32::from_rgb(c.r, c.g, c.b)));
                        }
                    }
                    Err(_) => job.append(line, 0.0, plain.clone()),
                }
            }
        }
        _ => job.append(code, 0.0, plain),
    }
    let job = Arc::new(job);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(key, job.clone());
    });
    job
}
