#![windows_subsystem = "windows"]

pub mod bg_theme;
pub mod channel;
pub mod discord;
pub mod features;
pub mod hooks;
pub mod icons;
pub mod license;
pub mod obs;
pub mod overlay;
pub mod preset_code;
pub mod state;
pub mod timer;
pub mod ui;
pub mod update;
pub mod utils;
pub mod window_chrome;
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

    // Clean up leftover .old binary after self-update
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("exe.old");
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }

    let app_state = AppState::new();
    timer::sync_settings(
        app_state.auto_timer_enabled,
        app_state.timer_sound_enabled,
        app_state.target_time_seconds,
        app_state.timer_start_delay_ms,
        app_state.custom_success_sound.clone(),
        app_state.custom_fail_sound.clone(),
        app_state.rodman_flasks_enabled,
    );
    overlay::set_overlay_enabled(app_state.overlay_enabled);
    overlay::set_overlay_pos(app_state.overlay_position);

    update::check_for_updates();
    timer::start_worker();
    overlay::start_overlay_subsystem();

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

    let state = Arc::new(Mutex::new(app_state));
    hooks::start_hotkey_listener(state.clone(), InputState);

    eframe::run_native(
        &format!("nztool oar - v{}", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(ui::KeyBindApp::new(state)))
        }),
    )
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Inter.ttf")),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("Inter".to_owned());
    ctx.set_fonts(fonts);
}
