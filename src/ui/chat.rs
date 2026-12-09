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
        let avail = ui.available_width();
        let col = avail.min(780.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(streaming).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(((avail - col) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(col - 20.0);
                    ui.add_space(20.0);
                    for (n, m) in self.chats[idx].messages.iter().enumerate() {
                        let is_last = n + 1 == count;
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
                                egui::CollapsingHeader::new(RichText::new("Reasoning").color(DIM)).id_salt(("think", idx, n)).show(ui, |ui| {
                                    ui.label(RichText::new(&m.thinking).color(DIM).italics());
                                });
                            }
                            if !m.sources.is_empty() {
                                egui::CollapsingHeader::new(RichText::new(format!("{} sources", m.sources.len())).color(DIM))
                                    .id_salt(("src", idx, n))
                                    .show(ui, |ui| {
                                        for (i, s) in m.sources.iter().enumerate() {
                                            let label = format!("[{}] {}", i + 1, s.title);
                                            if is_web_url(&s.url) {
                                                ui.hyperlink_to(label, &s.url);
                                            } else {
                                                ui.label(label);
                                            }
                                        }
                                    });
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
                            super::markdown::render(ui, &mut self.cache, &m.content, (idx, n));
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
                                    if ui.small_button("Download .md").clicked() {
                                        let msg = match save_markdown(&title, &m.content) {
                                            Ok(p) => format!("Saved to {p}"),
                                            Err(e) => format!("Could not save: {e}"),
                                        };
                                        ui.data_mut(|d| d.insert_temp(key, msg));
                                    }
                                    if let Some(msg) = ui.data(|d| d.get_temp::<String>(key)) {
                                        ui.label(RichText::new(msg).small().color(DIM));
                                    }
                                });
                            }
                        }
                        ui.add_space(18.0);
                    }
                    if scroll {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                });
            });
        });
    }
}
