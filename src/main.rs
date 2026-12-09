#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod attach;
mod icons;
mod mcp;
mod mermaid;
mod net;
mod ollama;
mod webimg;
mod search;
mod signing;
mod storage;
mod theme;
mod ui;
mod update;
mod util;

use app::App;
use eframe::egui;

fn main() -> eframe::Result {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("marvin {}", update::VERSION);
        return Ok(());
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 256, height: 256 })
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([760.0, 480.0])
            .with_title("Marvin")
            .with_app_id("marvin")
            .with_decorations(false)
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native("Marvin", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
