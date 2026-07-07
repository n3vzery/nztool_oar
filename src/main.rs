#![windows_subsystem = "windows"]

pub mod features;
pub mod hooks;
pub mod state;
pub mod ui;
pub mod update;
pub mod window_chrome;
pub mod utils;
pub mod worker;

pub use features::*;
pub use hooks::*;
pub use state::*;
pub use ui::*;
pub use worker::*;

use eframe::egui;
use log::warn;
use std::sync::{Arc, Mutex};

fn load_icon() -> egui::IconData {
    match image::load_from_memory(include_bytes!("nz.ico")) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_vec(),
                width,
                height,
            }
        }
        Err(e) => {
            warn!("Failed to load app icon: {}", e);
            egui::IconData::default()
        }
    }
}

fn main() -> eframe::Result<()> {
    utils::SimpleLogger::init();
    update::check_for_updates();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([680.0, 560.0])
            .with_min_inner_size([560.0, 460.0])
            .with_resizable(true)
            .with_decorations(false)
            .with_transparent(false)
            .with_icon(load_icon()),
        ..Default::default()
    };

    let state = Arc::new(Mutex::new(AppState::new()));
    hooks::start_hotkey_listener(state.clone(), InputState);

    eframe::run_native(
        &format!("nztool oar - v{}", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|_cc| Ok(Box::new(ui::KeyBindApp::new(state)))),
    )
}
