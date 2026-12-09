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

enum Seg {
    Text(String),
    Code { lang: String, code: String },
    /// A closed ```mermaid block, drawn as a diagram.
    Mermaid(String),
    Table { head: Vec<String>, aligns: Vec<egui::Align>, rows: Vec<Vec<String>> },
    Image { alt: String, url: String },
}

fn split_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let (mut cells, mut cur, mut esc) = (Vec::new(), String::new(), false);
    for c in t.chars() {
        match (esc, c) {
            (true, '|') => cur.push('|'),
            (true, c) => {
                cur.push('\\');
                cur.push(c);
            }
            (false, '\\') => {
                esc = true;
                continue;
            }
            (false, '|') => cells.push(std::mem::take(&mut cur).trim().to_string()),
            (false, c) => cur.push(c),
        }
        esc = false;
    }
    cells.push(cur.trim().to_string());
    cells
}

/// A GFM delimiter row such as `|:---|---:|`; returns the column alignments.
fn parse_delimiter(line: &str) -> Option<Vec<egui::Align>> {
    if !line.contains('-') {
        return None;
    }
    let cells = split_row(line);
    let mut out = Vec::new();
    for c in &cells {
        let (l, r) = (c.starts_with(':'), c.ends_with(':'));
        let core = c.trim_matches(':');
        if core.is_empty() || !core.chars().all(|ch| ch == '-') {
            return None;
        }
        out.push(match (l, r) {
            (false, true) => egui::Align::Max,
            (true, true) => egui::Align::Center,
            _ => egui::Align::Min,
        });
    }
    Some(out)
}

/// Pulls `![alt](url)` images out of a line (also when wrapped in a link); returns the remaining text.
fn extract_images(line: &str) -> (String, Vec<(String, String)>) {
    let (mut rest, mut images, mut text) = (line, Vec::new(), String::new());
    while let Some(i) = rest.find("![") {
        let parsed = (|| {
            let after = &rest[i + 2..];
            let alt_end = after.find("](")?;
            let alt = &after[..alt_end];
            let url_part = &after[alt_end + 2..];
            let url_end = url_part.find(')')?;
            let url = url_part[..url_end].split_whitespace().next().unwrap_or("").trim_matches(['<', '>']);
            Some((alt.to_string(), url.to_string(), i + 2 + alt_end + 2 + url_end + 1))
        })();
        let Some((alt, url, end)) = parsed else { break };
        let mut head = &rest[..i];
        let mut tail = &rest[end..];
        // [![alt](img)](link): drop the link wrapper too
        if head.ends_with('[') {
            if let Some(close) = tail.strip_prefix("](").and_then(|t| t.find(')').map(|c| (t, c))) {
                head = &head[..head.len() - 1];
                tail = &close.0[close.1 + 1..];
            }
        }
        text.push_str(head);
        images.push((alt, url));
        rest = tail;
    }
    text.push_str(rest);
    (text, images)
}

/// Splits Markdown text into plain text, tables and images, which get their own widgets.
fn split_blocks(text: &str) -> Vec<Seg> {
    let lines: Vec<&str> = text.lines().collect();
    let mut segs = Vec::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, segs: &mut Vec<Seg>| {
        if !buf.is_empty() {
            segs.push(Seg::Text(std::mem::take(buf)));
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.contains('|') && i + 1 < lines.len() {
            if let Some(aligns) = parse_delimiter(lines[i + 1]) {
                let head = split_row(line);
                if head.len() == aligns.len() {
                    flush(&mut buf, &mut segs);
                    let mut rows = Vec::new();
                    i += 2;
                    while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                        let mut r = split_row(lines[i]);
                        r.resize(head.len(), String::new());
                        rows.push(r);
                        i += 1;
                    }
                    segs.push(Seg::Table { head, aligns, rows });
                    continue;
                }
            }
        }
        if line.contains("![") {
            let (rest, images) = extract_images(line);
            if !images.is_empty() {
                if !rest.trim().is_empty() {
                    buf.push_str(&rest);
                    buf.push('\n');
                }
                flush(&mut buf, &mut segs);
                segs.extend(images.into_iter().map(|(alt, url)| Seg::Image { alt, url }));
                i += 1;
                continue;
            }
        }
        buf.push_str(line);
        buf.push('\n');
        i += 1;
    }
    flush(&mut buf, &mut segs);
    segs
}

fn split(content: &str) -> Vec<Seg> {
    let mut segs = Vec::new();
    let mut text = String::new();
    let mut code: Option<(&str, String)> = None;
    for line in content.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            match code.take() {
                Some((lang, body)) if lang.eq_ignore_ascii_case("mermaid") => segs.push(Seg::Mermaid(body)),
                Some((lang, body)) => segs.push(Seg::Code { lang: lang.to_string(), code: body }),
                None => {
                    if !text.is_empty() {
                        segs.extend(text_segs(&std::mem::take(&mut text)));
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
        segs.push(Seg::Code { lang: lang.to_string(), code: body });
    }
    if !text.is_empty() {
        segs.extend(text_segs(&text));
    }
    segs
}

fn text_segs(text: &str) -> Vec<Seg> {
    split_blocks(text)
        .into_iter()
        .map(|s| match s {
            Seg::Text(t) => Seg::Text(promote_headings(&t)),
            other => other,
        })
        .collect()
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

/// Swaps typographic characters the bundled fonts lack (they show as empty boxes) for plain ones.
fn normalize_glyphs(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2010}' | '\u{2011}' | '\u{2043}' => '-',
            '\u{202f}' | '\u{2007}' | '\u{2009}' | '\u{200a}' | '\u{2008}' => ' ',
            c => c,
        })
        .filter(|c| !matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{00ad}'))
        .collect()
}

/// Parsed blocks per message text, so finished messages aren't re-parsed on every frame.
fn parsed(content: &str) -> std::rc::Rc<Vec<Seg>> {
    thread_local! {
        static PARSED: RefCell<HashMap<u64, std::rc::Rc<Vec<Seg>>>> = RefCell::new(HashMap::new());
    }
    let mut h = DefaultHasher::new();
    content.hash(&mut h);
    let key = h.finish();
    PARSED.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(v) = c.get(&key) {
            return v.clone();
        }
        // The streaming message changes on every token; keep the cache from growing without bound.
        if c.len() > 400 {
            c.clear();
        }
        let v = std::rc::Rc::new(split(&normalize_glyphs(content)));
        c.insert(key, v.clone());
        v
    })
}

pub fn render(ui: &mut egui::Ui, cache: &mut CommonMarkCache, content: &str, key: (usize, usize), auto_images: bool) {
    let segs = parsed(content);
    let mut i = 0;
    while i < segs.len() {
        match &segs[i] {
            Seg::Image { .. } if matches!(segs.get(i + 1), Some(Seg::Image { .. })) => {
                let mut group = Vec::new();
                while let Some(Seg::Image { alt, url }) = segs.get(i) {
                    group.push((alt.clone(), url.clone()));
                    i += 1;
                }
                gallery_block(ui, &group, auto_images);
                continue;
            }
            Seg::Text(t) => {
                CommonMarkViewer::new().show(ui, cache, t);
            }
            Seg::Code { lang, code } => code_block(ui, lang, code, (key, i)),
            Seg::Mermaid(src) => diagram_block(ui, src, (key, i)),
            Seg::Table { head, aligns, rows } => table_block(ui, head, aligns, rows, (key, i)),
            Seg::Image { alt, url } => image_block(ui, alt, url, auto_images),
        }
        i += 1;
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

/// Inline Markdown (bold, italic, code, links) as a single wrapped text job, for table cells.
fn inline_job(text: &str, size: f32, bold_all: bool, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let base = |bold: bool| FontId::new(size, if bold || bold_all { bold_family() } else { egui::FontFamily::Proportional });
    let (mut bold, mut italic) = (false, false);
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut cur) = (0, String::new());
    let push = |job: &mut LayoutJob, s: &mut String, bold: bool, italic: bool| {
        if !s.is_empty() {
            let fmt = TextFormat { italics: italic, ..TextFormat::simple(base(bold), color) };
            job.append(s, 0.0, fmt);
            s.clear();
        }
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && chars.get(i + 1) == Some(&'*') {
            push(&mut job, &mut cur, bold, italic);
            bold = !bold;
            i += 2;
        } else if c == '*' || (c == '_' && (i == 0 || !chars[i - 1].is_alphanumeric()) && chars.get(i + 1).is_some_and(|n| !n.is_whitespace())) {
            push(&mut job, &mut cur, bold, italic);
            italic = !italic;
            i += 1;
        } else if c == '`' {
            push(&mut job, &mut cur, bold, italic);
            let end = chars[i + 1..].iter().position(|&x| x == '`').map(|p| i + 1 + p);
            if let Some(e) = end {
                let code: String = chars[i + 1..e].iter().collect();
                let fmt = TextFormat { background: CODE_BG, ..TextFormat::simple(FontId::monospace(size - 0.5), Color32::from_rgb(150, 220, 205)) };
                job.append(&code, 0.0, fmt);
                i = e + 1;
            } else {
                cur.push(c);
                i += 1;
            }
        } else if c == '[' {
            // [label](url): show the label as a link-coloured text
            let close = chars[i + 1..].iter().position(|&x| x == ']').map(|p| i + 1 + p);
            let link = close.filter(|&cl| chars.get(cl + 1) == Some(&'(')).and_then(|cl| chars[cl + 2..].iter().position(|&x| x == ')').map(|p| (cl, cl + 2 + p)));
            if let Some((cl, end)) = link {
                push(&mut job, &mut cur, bold, italic);
                let label: String = chars[i + 1..cl].iter().collect();
                let fmt = TextFormat { underline: Stroke::new(1.0, ACCENT), ..TextFormat::simple(base(bold), ACCENT_HOVER) };
                job.append(&label, 0.0, fmt);
                i = end + 1;
            } else {
                cur.push(c);
                i += 1;
            }
        } else {
            cur.push(c);
            i += 1;
        }
    }
    push(&mut job, &mut cur, bold, italic);
    job
}

/// A cell that is only a link (`[label](url)` or a bare URL) becomes a clickable hyperlink.
fn cell_link(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    if let Some(inner) = t.strip_prefix('[').and_then(|r| r.strip_suffix(')')) {
        let (label, url) = inner.split_once("](")?;
        return (crate::net::is_web_url(url) && !label.contains(']')).then(|| (label.to_string(), url.to_string()));
    }
    (crate::net::is_web_url(t) && !t.contains(char::is_whitespace)).then(|| (t.to_string(), t.to_string()))
}

fn bold_family() -> egui::FontFamily {
    bold()
}

fn table_block(ui: &mut egui::Ui, head: &[String], aligns: &[egui::Align], rows: &[Vec<String>], id: impl Hash + std::fmt::Debug) {
    let n = head.len().max(1);
    ui.add_space(6.0);
    let outer = egui::Frame::new().corner_radius(CornerRadius::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt(("tbl_scroll", &format!("{id:?}"))).auto_shrink([false, true]).show(ui, |ui| {
            let col_w = (ui.available_width() / n as f32).max(130.0);
            let max_w = col_w - 28.0;
            egui::Grid::new(("tbl", &format!("{id:?}")))
                .num_columns(n)
                .spacing([0.0, 0.0])
                .with_row_color(|r, _| match r {
                    0 => Some(CODE_HEAD),
                    r if r % 2 == 0 => Some(Color32::from_rgb(17, 17, 21)),
                    _ => Some(CARD),
                })
                .show(ui, |ui| {
                    let cell = |ui: &mut egui::Ui, text: &str, align: egui::Align, is_head: bool| {
                        egui::Frame::new().inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
                            ui.set_width(max_w);
                            if let Some((label, url)) = cell_link(text) {
                                ui.hyperlink_to(RichText::new(label).size(13.5).color(ACCENT_HOVER), url);
                                return;
                            }
                            let job = inline_job(text, if is_head { 13.0 } else { 13.5 }, is_head, if is_head { TEXT } else { Color32::from_rgb(205, 205, 214) });
                            ui.with_layout(egui::Layout::top_down(align), |ui| {
                                ui.add(egui::Label::new(job).selectable(true));
                            });
                        });
                    };
                    for (h, a) in head.iter().zip(aligns) {
                        cell(ui, h, *a, true);
                    }
                    ui.end_row();
                    for row in rows {
                        for (c, a) in row.iter().zip(aligns) {
                            cell(ui, c, *a, false);
                        }
                        ui.end_row();
                    }
                });
        });
    });
    ui.painter().rect_stroke(outer.response.rect, CornerRadius::same(10), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    ui.add_space(8.0);
}

enum Tex {
    Ready(egui::TextureHandle),
    Failed(String),
}

thread_local! {
    static TEX: RefCell<HashMap<String, Tex>> = RefCell::new(HashMap::new());
}

/// Moves a finished download into a texture and returns the current state of `url`.
fn poll_texture(ui: &egui::Ui, url: &str) -> Option<Result<egui::TextureHandle, String>> {
    if let Some(r) = crate::webimg::take_if_ready(url) {
        let t = match r {
            Ok(img) => Tex::Ready(ui.ctx().load_texture(url, img, egui::TextureOptions::LINEAR)),
            Err(e) => Tex::Failed(e),
        };
        TEX.with(|c| c.borrow_mut().insert(url.to_string(), t));
    }
    TEX.with(|c| c.borrow().get(url).map(|t| match t {
        Tex::Ready(h) => Ok(h.clone()),
        Tex::Failed(e) => Err(e.clone()),
    }))
}

/// Several images in a row as a mosaic: a big lead image and smaller cropped tiles, like a news gallery.
fn gallery_block(ui: &mut egui::Ui, items: &[(String, String)], auto: bool) {
    let states: Vec<_> = items.iter().map(|(a, u)| (a, u, poll_texture(ui, u))).collect();
    let ready: Vec<_> = states.iter().filter_map(|(a, u, t)| t.as_ref().and_then(|r| r.as_ref().ok()).map(|h| (a.as_str(), u.as_str(), h.clone()))).take(5).collect();
    let pending = states.iter().filter(|(_, u, t)| t.is_none() && crate::webimg::is_loading(u)).count();
    let untouched: Vec<_> = states.iter().filter(|(_, u, t)| t.is_none() && !crate::webimg::is_loading(u)).collect();
    if auto {
        for (_, u, _) in &untouched {
            crate::webimg::request(u, ui.ctx());
        }
    }
    ui.add_space(6.0);
    if ready.is_empty() {
        if pending > 0 || (auto && !untouched.is_empty()) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading images…").size(13.0).color(DIM));
            });
        } else if !untouched.is_empty() {
            egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                let hosts: std::collections::BTreeSet<_> = untouched.iter().map(|(_, u, _)| crate::webimg::host_of(u)).collect();
                ui.label(RichText::new(format!("{} images", untouched.len())).size(13.5).color(TEXT));
                ui.label(RichText::new(format!("From {}. Loading them contacts those websites.", hosts.into_iter().collect::<Vec<_>>().join(", "))).small().color(DIM));
                if ui.button("Load images").clicked() {
                    for (_, u, _) in &untouched {
                        crate::webimg::request(u, ui.ctx());
                    }
                }
            });
        }
        ui.add_space(6.0);
        return;
    }
    let (w, h, gap) = (ui.available_width().min(760.0), 220.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    let n = ready.len();
    let rects: Vec<egui::Rect> = match n {
        1 => vec![rect],
        2 => {
            let cw = (w - gap) / 2.0;
            (0..2).map(|i| egui::Rect::from_min_size(rect.min + egui::vec2(i as f32 * (cw + gap), 0.0), egui::vec2(cw, h))).collect()
        }
        _ => {
            let unit = (w - 2.0 * gap) / 4.0;
            let (lw, rh) = (unit * 2.0, (h - gap) / 2.0);
            let mut v = vec![egui::Rect::from_min_size(rect.min, egui::vec2(lw, h))];
            let rest = n - 1;
            let cols = if rest > 2 { 2 } else { 1 };
            let tw = (w - lw - gap - gap * (cols as f32 - 1.0)) / cols as f32;
            for i in 0..rest {
                let (c, r) = (i / 2, i % 2);
                let th = if rest == 1 || (rest == 3 && i == 2) { h } else { rh };
                let y = if th == h { 0.0 } else { r as f32 * (rh + gap) };
                v.push(egui::Rect::from_min_size(rect.min + egui::vec2(lw + gap + c as f32 * (tw + gap), y), egui::vec2(tw, th)));
            }
            v
        }
    };
    for ((alt, url, tex), r) in ready.iter().zip(rects) {
        let resp = ui.interact(r, ui.make_persistent_id(("gal", url)), egui::Sense::click());
        // Crop to fill the tile instead of stretching
        let s = tex.resolution_vec2();
        let tile = r.size();
        let scale = (tile.x / s.x).max(tile.y / s.y);
        let vis = tile / (s * scale);
        let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), vis);
        let zoom = if resp.hovered() { 1.03 } else { 1.0 };
        let uv = egui::Rect::from_center_size(uv.center(), uv.size() / zoom);
        ui.painter().add(egui::epaint::RectShape::filled(r, CornerRadius::same(10), Color32::WHITE).with_texture(tex.id(), uv));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let label = if alt.trim().is_empty() { crate::webimg::host_of(url) } else { format!("{} · {}", alt.trim(), crate::webimg::host_of(url)) };
            let bar = egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 28.0), r.max);
            ui.painter().rect_filled(bar, CornerRadius { sw: 10, se: 10, nw: 0, ne: 0 }, Color32::from_black_alpha(170));
            ui.painter().with_clip_rect(bar).text(bar.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(11.5), Color32::WHITE);
        }
        if resp.clicked() && crate::net::is_web_url(url) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(*url));
        }
    }
    ui.add_space(8.0);
}

/// A Mermaid diagram drawn locally; the source is shown as code if it can't be drawn.
fn diagram_block(ui: &mut egui::Ui, src: &str, id: impl Hash + std::fmt::Debug) {
    let key = crate::mermaid::key(src);
    match poll_texture(ui, &key) {
        Some(Ok(tex)) => {
            ui.add_space(6.0);
            let s = tex.resolution_vec2() / 2.0;
            let scale = (ui.available_width() / s.x).min(1.0);
            let r = egui::Frame::new().fill(CODE_BG).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.add(egui::Image::new(&tex).fit_to_exact_size(s * scale));
            });
            r.response.on_hover_text("Mermaid diagram");
            ui.add_space(6.0);
        }
        Some(Err(_)) => code_block(ui, "mermaid", src, id),
        None if crate::webimg::is_loading(&key) => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Drawing diagram…").size(13.0).color(DIM));
            });
        }
        None => {
            let owned = src.to_string();
            crate::webimg::request_job(&key, ui.ctx(), move || crate::mermaid::render(&owned));
        }
    }
}

fn image_block(ui: &mut egui::Ui, alt: &str, url: &str, auto: bool) {
    let known = poll_texture(ui, url);
    ui.add_space(6.0);
    let card = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| add(ui));
    };
    match known {
        Some(Ok(tex)) => {
            let avail = ui.available_width().min(620.0);
            let s = tex.resolution_vec2();
            let scale = (avail / s.x).min(420.0 / s.y).min(1.0);
            let resp = ui.add(egui::Image::new(&tex).fit_to_exact_size(s * scale).corner_radius(10).sense(egui::Sense::click()));
            if resp.on_hover_text(format!("{} - click to open", crate::webimg::host_of(url))).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && crate::net::is_web_url(url) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            if !alt.trim().is_empty() {
                ui.label(RichText::new(alt.trim()).small().color(DIM));
            }
        }
        Some(Err(e)) => {
            card(ui, &mut |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Image unavailable · {} · {e}", crate::webimg::host_of(url))).size(12.5).color(DIM));
                    if ui.small_button("Retry").clicked() {
                        TEX.with(|c| c.borrow_mut().remove(url));
                        crate::webimg::request(url, ui.ctx());
                    }
                });
            });
        }
        None if crate::webimg::is_loading(url) => {
            card(ui, &mut |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Loading image from {}…", crate::webimg::host_of(url))).size(13.0).color(DIM));
                });
            });
        }
        None if auto => crate::webimg::request(url, ui.ctx()),
        None => {
            card(ui, &mut |ui| {
                ui.label(RichText::new(if alt.trim().is_empty() { "Image" } else { alt.trim() }).size(13.5).color(TEXT));
                ui.label(RichText::new(format!("From {}. Loading it contacts that website.", crate::webimg::host_of(url))).small().color(DIM));
                if ui.button("Load image").clicked() {
                    crate::webimg::request(url, ui.ctx());
                }
            });
        }
    }
    ui.add_space(6.0);
}

#[cfg(test)]
mod block_tests {
    use super::*;

    #[test]
    fn parses_tables_with_alignment() {
        let segs = split_blocks("Intro\n\n| Name | Qty |\n|:--|--:|\n| a \\| b | **2** |\n\nafter");
        assert!(matches!(&segs[0], Seg::Text(t) if t.contains("Intro")));
        let Seg::Table { head, aligns, rows } = &segs[1] else { panic!("no table") };
        assert_eq!(head, &["Name", "Qty"]);
        assert_eq!(aligns, &[egui::Align::Min, egui::Align::Max]);
        assert_eq!(rows[0], ["a | b", "**2**"]);
        assert!(matches!(&segs[2], Seg::Text(t) if t.contains("after")));
    }

    #[test]
    fn closed_mermaid_fence_becomes_diagram() {
        let segs = split("a\n```mermaid\nflowchart TD\nA-->B\n```\nb\n```mermaid\nflowchart TD");
        assert!(segs.iter().any(|s| matches!(s, Seg::Mermaid(c) if c.contains("A-->B"))));
        assert!(matches!(segs.last(), Some(Seg::Code { lang, .. }) if lang == "mermaid"));
    }

    #[test]
    fn link_cells_and_glyphs() {
        assert_eq!(cell_link("[Docs](https://a.b/c)"), Some(("Docs".into(), "https://a.b/c".into())));
        assert_eq!(cell_link("https://a.b"), Some(("https://a.b".into(), "https://a.b".into())));
        assert_eq!(cell_link("see https://a.b"), None);
        assert_eq!(normalize_glyphs("high\u{2011}res\u{202f}x"), "high-res x");
    }

    #[test]
    fn plain_pipes_are_not_tables() {
        assert!(matches!(split_blocks("a | b\nc | d").as_slice(), [Seg::Text(_)]));
    }

    #[test]
    fn extracts_images_and_link_wrappers() {
        let segs = split_blocks("see ![cat](https://x.org/c.png) now\n[![logo](https://x.org/l.png)](https://x.org)");
        let urls: Vec<_> = segs.iter().filter_map(|s| if let Seg::Image { url, .. } = s { Some(url.as_str()) } else { None }).collect();
        assert_eq!(urls, ["https://x.org/c.png", "https://x.org/l.png"]);
        assert!(!segs.iter().any(|s| matches!(s, Seg::Text(t) if t.contains("x.org)"))));
    }
}
