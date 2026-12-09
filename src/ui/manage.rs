//! Settings sections for models, memory, generation options and chat import/export.
use super::settings::{field_frame, pill_button, section, ERROR};
use crate::app::App;
use crate::storage::{add_memory, export_chats, import_chats, MAX_MEMORY_CHARS};
use crate::theme::*;
use eframe::egui::{self, RichText};

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

/// A slim rounded progress bar with the percentage to its right; `frac` None shows an animated indeterminate bar.
fn progress_bar(ui: &mut egui::Ui, frac: Option<f32>) {
    ui.horizontal(|ui| {
        let label_w = 44.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2((ui.available_width() - label_w).max(40.0), 8.0), egui::Sense::hover());
        let r = egui::CornerRadius::same(4);
        ui.painter().rect_filled(rect, r, INPUT);
        ui.painter().rect_stroke(rect, r, egui::Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        let text = match frac {
            Some(f) => {
                let w = (rect.width() * f.clamp(0.0, 1.0)).max(if f > 0.0 { 8.0 } else { 0.0 });
                ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), r, ACCENT);
                format!("{:.0}%", f * 100.0)
            }
            None => {
                let t = ui.input(|i| i.time) as f32;
                let w = rect.width() * 0.25;
                let x = rect.min.x + (rect.width() - w) * ((t * 0.8).sin() * 0.5 + 0.5);
                ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.min.y), egui::vec2(w, rect.height())), r, ACCENT);
                ui.ctx().request_repaint();
                String::new()
            }
        };
        ui.label(RichText::new(text).size(12.5).color(DIM));
    });
}

fn message(ui: &mut egui::Ui, m: &Option<Result<String, String>>) {
    match m {
        Some(Ok(t)) => ui.label(RichText::new(t).size(12.5).color(ACCENT_HOVER)),
        Some(Err(e)) => ui.label(RichText::new(e).size(12.5).color(ERROR)),
        None => return,
    };
}

impl App {
    pub(super) fn models_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            section(ui, "Download a model", "Any name from the Ollama library, e.g. llama3.2:3b or qwen2.5-coder:7b.");
            if let Some(p) = &self.pull {
                let frac = (p.total > 0).then(|| p.done as f32 / p.total as f32);
                let status = if p.status.starts_with("pulling ") && !p.status.contains("manifest") { "Downloading" } else { p.status.as_str() };
                let detail = if p.total > 0 { format!("{status} · {} / {}", gb(p.done), gb(p.total)) } else { status.to_string() };
                ui.label(RichText::new(format!("Pulling {}", p.name)).size(14.0).color(TEXT));
                ui.add_space(4.0);
                progress_bar(ui, frac);
                ui.label(RichText::new(detail).size(12.0).color(DIM));
                if pill_button(ui, "Cancel").clicked() {
                    p.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            } else {
                let unfinished = self.settings.unfinished_pull.clone();
                if !unfinished.is_empty() {
                    ui.label(RichText::new(format!("Unfinished download: {unfinished}")).size(14.0).color(TEXT));
                    ui.label(RichText::new("Resuming continues from the part already downloaded.").size(12.0).color(DIM));
                    ui.horizontal(|ui| {
                        if pill_button(ui, "Resume").clicked() {
                            self.pull_name = unfinished;
                            self.start_pull(ctx);
                        }
                        if pill_button(ui, "Discard").clicked() {
                            self.settings.unfinished_pull.clear();
                            self.save();
                        }
                    });
                    ui.add_space(14.0);
                }
                let mut go = false;
                field_frame().show(ui, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.pull_name).frame(egui::Frame::NONE).hint_text("model:tag").desired_width(f32::INFINITY));
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                ui.add_space(6.0);
                go |= ui.add_enabled(!self.pull_name.trim().is_empty(), egui::Button::new("Download")).clicked();
                if go {
                    self.start_pull(ctx);
                }
            }
            message(ui, &self.model_msg);

            ui.add_space(24.0);
            section(ui, "Installed models", "Deleting frees disk space; you can download a model again later.");
            if let Some(e) = &self.models_err {
                ui.label(RichText::new(e).size(12.5).color(ERROR));
            }
            if self.models.is_empty() && self.models_err.is_none() {
                ui.label(RichText::new("No models installed.").color(DIM));
            }
            let mut delete = None;
            for m in self.models.clone() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&m).size(14.0).color(if m == self.settings.model { ACCENT_HOVER } else { TEXT }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.confirm_model.as_deref() == Some(m.as_str()) {
                            if pill_button(ui, "Cancel").clicked() {
                                self.confirm_model = None;
                            }
                            if pill_button(ui, "Confirm delete").clicked() {
                                delete = Some(m.clone());
                            }
                        } else if pill_button(ui, "Delete").clicked() {
                            self.confirm_model = Some(m.clone());
                        }
                    });
                });
            }
            if let Some(name) = delete {
                self.confirm_model = None;
                self.remove_model(name, ctx);
            }
        });
    }

    pub(super) fn memory_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            ui.checkbox(&mut self.settings.memory_enabled, RichText::new("Use memory in every chat").size(13.5));
            ui.label(RichText::new("Facts below are added to the system prompt. Type /remember <fact> in a chat, or ask the model to remember something (needs a tool-capable model).").size(12.5).color(DIM));
            ui.add_space(14.0);
            let mut remove = None;
            if self.settings.memory.is_empty() {
                ui.label(RichText::new("Nothing remembered yet.").color(DIM));
            }
            for (i, m) in self.settings.memory.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(m).size(13.5).color(TEXT));
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.settings.memory.remove(i);
            }
            ui.add_space(14.0);
            let mut add = false;
            field_frame().show(ui, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.memory_input).frame(egui::Frame::NONE).hint_text("e.g. I use Fedora and prefer Rust examples").char_limit(MAX_MEMORY_CHARS).desired_width(f32::INFINITY));
                add = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            ui.add_space(6.0);
            add |= ui.add_enabled(!self.memory_input.trim().is_empty(), egui::Button::new("Add")).clicked();
            if add {
                add_memory(&mut self.settings.memory, &self.memory_input);
                self.memory_input.clear();
            }
            ui.add_space(8.0);
            if !self.settings.memory.is_empty() && pill_button(ui, "Forget everything").clicked() {
                self.settings.memory.clear();
            }
        });
    }

    pub(super) fn generation_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        section(ui, "Generation", "Sampling and runtime options sent to Ollama.");
        ui.checkbox(&mut self.settings.custom_temperature, RichText::new("Custom temperature").size(13.5));
        if self.settings.custom_temperature {
            ui.add(egui::Slider::new(&mut self.settings.temperature, 0.0..=2.0).step_by(0.05));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Seed").size(13.5).color(DIM));
            ui.add(egui::DragValue::new(&mut self.settings.seed).range(0..=u32::MAX));
            ui.label(RichText::new("0 = random").size(12.0).color(DIM));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Keep model loaded").size(13.5).color(DIM));
            field_frame().show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.settings.keep_alive).frame(egui::Frame::NONE).hint_text("default (30m)").desired_width(110.0));
            });
            ui.label(RichText::new("e.g. 30m, 1h, -1 = forever").size(12.0).color(DIM));
        });
        ui.checkbox(&mut self.settings.preload_model, RichText::new("Preload the model when opening a chat").size(13.5))
            .on_hover_text("Loads the model in the background so your first message doesn't wait. Uses memory while Marvin is open.");
        ui.checkbox(&mut self.settings.show_images, RichText::new("Load images from answers automatically").size(13.5))
            .on_hover_text("Off: you click to load each image. Loading contacts the website the image is hosted on.");
        ui.checkbox(&mut self.settings.auto_compact, RichText::new("Compact long chats automatically").size(13.5))
            .on_hover_text("When the context window is 80% full, older messages are summarised by the model. The originals stay in the chat file and can be restored.");
        ui.checkbox(&mut self.settings.auto_title, RichText::new("Generate chat titles with the model").size(13.5));
    }

    pub(super) fn chats_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        section(ui, "Chat backup", "Export every chat to ~/Downloads, or import an export (existing chats are kept).");
        ui.horizontal(|ui| {
            if pill_button(ui, "Export all chats").clicked() {
                self.transfer_msg = Some(export_chats(&self.chats).map(|p| format!("Saved to {p}")));
            }
            if pill_button(ui, "Browse…").clicked() {
                match crate::attach::pick(false, false) {
                    Ok(p) => {
                        if let Some(p) = p.first() {
                            self.import_path = p.display().to_string();
                        }
                    }
                    Err(e) => self.transfer_msg = Some(Err(e)),
                }
            }
        });
        ui.add_space(6.0);
        field_frame().show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.import_path).frame(egui::Frame::NONE).hint_text("/path/to/marvin-chats.json").desired_width(f32::INFINITY));
        });
        ui.add_space(6.0);
        if ui.add_enabled(!self.import_path.trim().is_empty(), egui::Button::new("Import chats")).clicked() {
            let path = self.import_path.clone();
            self.transfer_msg = Some(import_chats(&mut self.chats, &path).map(|n| format!("Imported {n} chat{}", if n == 1 { "" } else { "s" })));
            self.current = None;
        }
        message(ui, &self.transfer_msg);
    }
}
