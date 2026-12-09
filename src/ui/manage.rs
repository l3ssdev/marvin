//! Settings sections for models, memory, generation options and chat import/export.
use super::settings::{field_frame, pill_button, section, ERROR};
use crate::app::App;
use crate::storage::{add_memory, export_chats, import_chats, MAX_MEMORY_CHARS};
use crate::theme::*;
use eframe::egui::{self, RichText};

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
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
                let frac = if p.total > 0 { p.done as f32 / p.total as f32 } else { 0.0 };
                let detail = if p.total > 0 { format!("{} · {} / {}", p.status, gb(p.done), gb(p.total)) } else { p.status.clone() };
                ui.label(RichText::new(format!("Pulling {}", p.name)).size(14.0).color(TEXT));
                ui.add(egui::ProgressBar::new(frac).show_percentage().animate(p.total == 0));
                ui.label(RichText::new(detail).size(12.0).color(DIM));
                if pill_button(ui, "Cancel").clicked() {
                    p.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            } else {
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
                ui.add(egui::TextEdit::singleline(&mut self.settings.keep_alive).frame(egui::Frame::NONE).hint_text("default (5m)").desired_width(110.0));
            });
            ui.label(RichText::new("e.g. 30m, 1h, -1 = forever").size(12.0).color(DIM));
        });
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
