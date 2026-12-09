use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use crate::app::App;
use crate::net::is_web_url;
use crate::theme::*;
use crate::util::save_markdown;

impl App {
    pub(crate) fn messages(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.current else { return };
        let streaming = self.streaming;
        let status = self.status.clone();
        let scroll = std::mem::take(&mut self.scroll_bottom);
        let count = self.chats[idx].messages.len();
        let title = self.chats[idx].title.clone();
        let num_ctx = self.settings.num_ctx;
        let show_images = self.settings.show_images;
        let avail = ui.available_width();
        let col = avail.min(780.0);
        let chat_id = self.chats[idx].id;
        let compacting = self.compacting;
        let (mut restore, mut compact) = (false, false);
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(streaming).show_viewport(ui, |ui, view| {
            ui.horizontal(|ui| {
                ui.add_space(((avail - col) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(col - 20.0);
                    ui.add_space(20.0);
                    let top = ui.cursor().top();
                    for (n, m) in self.chats[idx].messages.iter().enumerate() {
                        let is_last = n + 1 == count;
                        // Messages far off screen are skipped and replaced by their last measured height.
                        let start = ui.cursor().top();
                        if !is_last {
                            if let Some(&(w, h)) = self.heights.get(&(chat_id, n)) {
                                let y = start - top;
                                if (w - col).abs() < 1.0 && (y + h < view.min.y - 1000.0 || y > view.max.y + 1000.0) {
                                    ui.add_space(h);
                                    continue;
                                }
                            }
                        }
                        if m.archived {
                            continue;
                        }
                        if m.summary {
                            egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::CollapsingHeader::new(RichText::new("Earlier messages were compacted into a summary").color(DIM))
                                    .id_salt(("summary", idx, n))
                                    .show(ui, |ui| {
                                        ui.label(&m.content);
                                        ui.add_space(4.0);
                                        if ui.small_button("Restore original messages").clicked() {
                                            restore = true;
                                        }
                                    });
                            });
                            ui.add_space(18.0);
                            self.heights.insert((chat_id, n), (col, ui.cursor().top() - start));
                            continue;
                        }
                        if m.role == "user" {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                egui::Frame::new()
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(16))
                                    .inner_margin(Margin::symmetric(16, 10))
                                    .show(ui, |ui| {
                                        ui.set_max_width(560.0);
                                        if !m.content.is_empty() {
                                            ui.label(&m.content);
                                        }
                                        for a in &m.attachments {
                                            ui.label(RichText::new(format!("{} {}", if a.image.is_some() { "Image:" } else { "File:" }, a.name)).small().color(DIM));
                                        }
                                    });
                            });
                        } else {
                            if !m.thinking.is_empty() {
                                let live = streaming && is_last && m.content.is_empty();
                                reasoning_block(ui, egui::Id::NULL.with(("think", idx, n)), m.thinking.trim_start().trim_start_matches("<think>").trim_start(), live);
                            }
                            if !m.sources.is_empty() {
                                sources_block(ui, egui::Id::NULL.with(("src", idx, n)), &m.sources);
                            }
                            let n_tools = m.tools.len() + m.tool_calls.len();
                            if n_tools > 0 {
                                egui::CollapsingHeader::new(RichText::new(format!("Used {n_tools} tool call{}", if n_tools == 1 { "" } else { "s" })).color(DIM))
                                    .id_salt(("tools", idx, n))
                                    .show(ui, |ui| {
                                        for t in &m.tools {
                                            ui.label(RichText::new(t).color(DIM));
                                        }
                                        for (k, t) in m.tool_calls.iter().enumerate() {
                                            egui::CollapsingHeader::new(RichText::new(&t.label).color(DIM)).id_salt(("tool", idx, n, k)).show(ui, |ui| {
                                                ui.label(RichText::new("Arguments").small().color(DIM));
                                                ui.label(RichText::new(&t.args).monospace().size(12.0));
                                                ui.add_space(4.0);
                                                ui.label(RichText::new("Result").small().color(DIM));
                                                egui::ScrollArea::vertical().id_salt(("toolres", idx, n, k)).max_height(220.0).show(ui, |ui| {
                                                    ui.label(RichText::new(&t.result).monospace().size(12.0));
                                                });
                                            });
                                        }
                                    });
                            }
                            if streaming && is_last && m.content.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new(&status).color(DIM));
                                });
                            }
                            super::markdown::render(ui, &mut self.cache, &m.content, (idx, n), show_images);
                            if !m.error.is_empty() {
                                ui.label(RichText::new(format!("Error: {}", m.error)).color(egui::Color32::from_rgb(230, 100, 100)));
                            }
                            if !(streaming && is_last) && !m.stats.is_empty() {
                                let st = &m.stats;
                                let mut line = format!("{} tokens", st.eval_count);
                                if let Some(tps) = st.tokens_per_sec() {
                                    line += &format!(" · {tps:.1} tok/s");
                                }
                                line += &format!(" · {} prompt tokens", st.prompt_tokens);
                                ui.label(RichText::new(line).small().color(DIM));
                                let limit = if num_ctx > 0 { num_ctx as u64 } else { 4096 };
                                if st.prompt_tokens * 100 >= limit * 85 {
                                    let hint = if num_ctx > 0 { "Raise the context window in Settings." } else { "Ollama's default window is often 4096; raise it in Settings → Context window." };
                                    ui.label(RichText::new(format!("Context nearly full ({} of {limit} tokens): older messages may be ignored. {hint}", st.prompt_tokens)).small().color(egui::Color32::from_rgb(230, 170, 80)));
                                }
                            }
                            if !(streaming && is_last) && !m.content.is_empty() {
                                let key = egui::Id::NULL.with(("saved", idx, n));
                                ui.horizontal(|ui| {
                                    if action_chip(ui, crate::icons::Icon::Download, "Download .md").clicked() {
                                        let msg = match save_markdown(&title, &m.content) {
                                            Ok(p) => format!("Saved to {p}"),
                                            Err(e) => format!("Could not save: {e}"),
                                        };
                                        ui.data_mut(|d| d.insert_temp(key, msg));
                                    }
                                    if is_last && !compacting && action_chip(ui, crate::icons::Icon::Download, "Compact chat").on_hover_text("Summarise older messages to free up context").clicked() {
                                        compact = true;
                                    }
                                    if let Some(msg) = ui.data(|d| d.get_temp::<String>(key)) {
                                        ui.label(RichText::new(msg).small().color(DIM));
                                    }
                                });
                            }
                        }
                        ui.add_space(18.0);
                        self.heights.insert((chat_id, n), (col, ui.cursor().top() - start));
                    }
                    if scroll {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                });
            });
        });
        if restore {
            self.restore_compacted(idx);
        }
        if compact {
            self.start_compact(ui.ctx());
        }
    }
}

/// Small ghost button with a drawn icon, for actions under an answer.
fn action_chip(ui: &mut egui::Ui, icon: crate::icons::Icon, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), DIM);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 40.0, 26.0), egui::Sense::click());
    let col = if resp.hovered() { TEXT } else { DIM };
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(13), CARD_HOVER);
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(13), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    crate::icons::draw_icon(ui.painter(), icon, rect.left_center() + egui::vec2(15.0, 0.0), col);
    ui.painter().galley(egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0), galley, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Collapsible "Reasoning" section: a pill header and the thoughts in a quote-style block.
/// Rounded toggle button with an icon and a chevron; returns the state to show the body with.
fn pill(ui: &mut egui::Ui, id: egui::Id, icon: crate::icons::Icon, label: &str, accent: bool) -> egui::collapsing_header::CollapsingState {
    use crate::icons::draw_icon;
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0), DIM);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 62.0, 28.0), egui::Sense::click());
    let open = state.openness(ui.ctx());
    let col = if resp.hovered() { TEXT } else { DIM };
    ui.painter().rect_filled(rect, CornerRadius::same(14), if resp.hovered() { CARD_HOVER } else { CARD });
    ui.painter().rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    draw_icon(ui.painter(), icon, rect.left_center() + egui::vec2(18.0, 0.0), if accent { ACCENT_HOVER } else { col });
    ui.painter().galley(egui::pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0), galley, col);
    let c = egui::pos2(rect.right() - 16.0, rect.center().y);
    let dx = 4.5;
    // Chevron points right when closed and down when open.
    let pts = if open < 0.5 {
        vec![c + egui::vec2(-2.0, -dx), c + egui::vec2(2.5, 0.0), c + egui::vec2(-2.0, dx)]
    } else {
        vec![c + egui::vec2(-dx, -2.0), c + egui::vec2(0.0, 2.5), c + egui::vec2(dx, -2.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        state.toggle(ui);
    }
    state
}

/// Numbered list of the web pages an answer was based on.
fn sources_block(ui: &mut egui::Ui, id: egui::Id, sources: &[crate::ollama::Source]) {
    let label = format!("{} source{}", sources.len(), if sources.len() == 1 { "" } else { "s" });
    let mut state = pill(ui, id, crate::icons::Icon::Globe, &label, false);
    state.show_body_unindented(ui, |ui| {
        ui.add_space(6.0);
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, s) in sources.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}", i + 1)).small().color(ACCENT_HOVER));
                    ui.vertical(|ui| {
                        if is_web_url(&s.url) {
                            ui.hyperlink_to(crate::util::short(&s.title, 90), &s.url).on_hover_text(&s.url);
                        } else {
                            ui.label(&s.title);
                        }
                        ui.label(RichText::new(crate::webimg::host_of(&s.url)).small().color(DIM));
                    });
                });
                if i + 1 < sources.len() {
                    ui.add_space(4.0);
                }
            }
        });
    });
    ui.add_space(8.0);
}

fn reasoning_block(ui: &mut egui::Ui, id: egui::Id, text: &str, live: bool) {
    let label = if live { "Thinking…" } else { "Reasoning" };
    let mut state = pill(ui, id, crate::icons::Icon::Spark, label, live);
    if live {
        ui.ctx().request_repaint();
    }
    state.show_body_unindented(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let bar = ui.available_rect_before_wrap();
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new(text).size(13.5).color(DIM).italics());
                ui.add_space(2.0);
            });
            let h = ui.min_rect().height();
            ui.painter().line_segment([egui::pos2(bar.left() - 5.0, bar.top()), egui::pos2(bar.left() - 5.0, bar.top() + h)], Stroke::new(2.0, BORDER));
        });
    });
    ui.add_space(6.0);
}
