use crate::features::{BindKey, ConfigKey, DoubleClickButton, FeatureId};
use crate::state::{AppState, AutoClickerMode, ClickMethod, GLOBAL_STATE, InputState, safe_lock};
use crate::update::{UPDATE_STATE, start_update};
use crate::worker::{AUTO_CLICKER_MAX_DELAY_MS, AUTO_CLICKER_MIN_DELAY_MS};
use eframe::egui;
use log::error;
use rdev::Key;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Console::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// Logical grouping of features for display purposes only.
// Order here is what the user sees; matching to saved config is always
// done by FeatureId, so reordering this list never breaks existing configs.
const FEATURE_GROUPS: &[(&str, &[FeatureId])] = &[
    (
        "Hacking Device",
        &[
            FeatureId::HackingClickMtd,
            FeatureId::HackingJumpMtd,
            FeatureId::HackingEscMtd,
        ],
    ),
    (
        "Menu / Navigation",
        &[
            FeatureId::TipsSkip,
            FeatureId::Restart,
            FeatureId::QuickExit,
        ],
    ),
    (
        "Clicking & Item Macros",
        &[
            FeatureId::AutoClicker,
            FeatureId::DoubleClick,
            FeatureId::KeepItemClicker,
            FeatureId::HoldItemBug,
            FeatureId::FastLoadout,
            FeatureId::GangstaGrip,
        ],
    ),
    (
        "Movement",
        &[
            FeatureId::Bhop,
            FeatureId::NoFallDamage,
            FeatureId::ShiftToggle,
        ],
    ),
    ("System", &[FeatureId::ToggleAllMacros]),
];


fn toggle_ui(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired_size = ui.spacing().interact_size.y * egui::vec2(2.0, 1.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool(response.id, *on);
        let off_bg = egui::Color32::from_rgb(58, 61, 70);
        let on_bg = egui::Color32::from_rgb(123, 97, 255);
        
        // Simple lerp for Color32
        let r = (off_bg.r() as f32 * (1.0 - how_on) + on_bg.r() as f32 * how_on) as u8;
        let g = (off_bg.g() as f32 * (1.0 - how_on) + on_bg.g() as f32 * how_on) as u8;
        let b = (off_bg.b() as f32 * (1.0 - how_on) + on_bg.b() as f32 * how_on) as u8;
        let bg_color = egui::Color32::from_rgb(r, g, b);
        
        let radius = 0.5 * rect.height();
        ui.painter().rect(rect, radius, bg_color, egui::Stroke::NONE);
        
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = egui::pos2(circle_x, rect.center().y);
        ui.painter().circle_filled(center, 0.75 * radius, egui::Color32::WHITE);
    }
    response
}

pub fn custom_toggle(on: &mut bool) -> impl egui::Widget + '_ {
    move |ui: &mut egui::Ui| toggle_ui(ui, on)
}


pub struct KeyBindApp {
    pub state: Arc<Mutex<AppState>>,
    pub prev_ctrl: bool,
    pub prev_shift: bool,
    pub prev_alt: bool,
    pub prev_capslock: bool,
    pub prev_mouse_mid: bool,
    pub prev_mouse4: bool,
    pub prev_mouse5: bool,
    pub active_tab: usize,
}

impl KeyBindApp {
    pub fn new(state: Arc<Mutex<AppState>>) -> Self {
        Self {
            state,
            prev_ctrl: false,
            prev_shift: false,
            prev_alt: false,
            prev_capslock: false,
            prev_mouse_mid: false,
            prev_mouse4: false,
            prev_mouse5: false,
            active_tab: 0,
        }
    }
}

impl Drop for KeyBindApp {
    fn drop(&mut self) {
        // Signal rdev::grab thread to shut down gracefully
        GLOBAL_STATE.rdev_shutdown.store(true, Ordering::SeqCst);

        let input_state = InputState;
        let mouse_thread_id = input_state.get_mouse_hook_thread_id();
        if mouse_thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageA(mouse_thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        let keyboard_thread_id = input_state.get_keyboard_hook_thread_id();
        if keyboard_thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageA(keyboard_thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn egui_to_rdev_key(key: egui::Key) -> Option<Key> {
    use egui::Key::*;
    match key {
        A => Some(Key::KeyA),
        B => Some(Key::KeyB),
        C => Some(Key::KeyC),
        D => Some(Key::KeyD),
        E => Some(Key::KeyE),
        F => Some(Key::KeyF),
        G => Some(Key::KeyG),
        H => Some(Key::KeyH),
        I => Some(Key::KeyI),
        J => Some(Key::KeyJ),
        K => Some(Key::KeyK),
        L => Some(Key::KeyL),
        M => Some(Key::KeyM),
        N => Some(Key::KeyN),
        O => Some(Key::KeyO),
        P => Some(Key::KeyP),
        Q => Some(Key::KeyQ),
        R => Some(Key::KeyR),
        S => Some(Key::KeyS),
        T => Some(Key::KeyT),
        U => Some(Key::KeyU),
        V => Some(Key::KeyV),
        W => Some(Key::KeyW),
        X => Some(Key::KeyX),
        Y => Some(Key::KeyY),
        Z => Some(Key::KeyZ),
        Num0 => Some(Key::Num0),
        Num1 => Some(Key::Num1),
        Num2 => Some(Key::Num2),
        Num3 => Some(Key::Num3),
        Num4 => Some(Key::Num4),
        Num5 => Some(Key::Num5),
        Num6 => Some(Key::Num6),
        Num7 => Some(Key::Num7),
        Num8 => Some(Key::Num8),
        Num9 => Some(Key::Num9),
        F1 => Some(Key::F1),
        F2 => Some(Key::F2),
        F3 => Some(Key::F3),
        F4 => Some(Key::F4),
        F5 => Some(Key::F5),
        F6 => Some(Key::F6),
        F7 => Some(Key::F7),
        F8 => Some(Key::F8),
        F9 => Some(Key::F9),
        F10 => Some(Key::F10),
        F11 => Some(Key::F11),
        F12 => Some(Key::F12),
        Space => Some(Key::Space),
        Enter => Some(Key::Return),
        Escape => Some(Key::Escape),
        Tab => Some(Key::Tab),
        Backspace => Some(Key::Backspace),
        Insert => Some(Key::Insert),
        Delete => Some(Key::Delete),
        Home => Some(Key::Home),
        End => Some(Key::End),
        PageUp => Some(Key::PageUp),
        PageDown => Some(Key::PageDown),
        ArrowLeft => Some(Key::LeftArrow),
        ArrowRight => Some(Key::RightArrow),
        ArrowUp => Some(Key::UpArrow),
        ArrowDown => Some(Key::DownArrow),
        OpenBracket => Some(Key::LeftBracket),
        CloseBracket => Some(Key::RightBracket),
        Semicolon => Some(Key::SemiColon),
        Comma => Some(Key::Comma),
        Period => Some(Key::Dot),
        Slash => Some(Key::Slash),
        Backslash => Some(Key::BackSlash),
        Minus => Some(Key::Minus),
        Equals => Some(Key::Equal),
        Backtick => Some(Key::BackQuote),
        Quote => Some(Key::Quote),
        _ => None,
    }
}

impl eframe::App for KeyBindApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [27.0 / 255.0, 27.0 / 255.0, 27.0 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(state_lock) = UPDATE_STATE.get() {
            if let Ok(mut update) = state_lock.lock() {
                if update.has_update && !update.skipped {
                    let mut is_open = true;
                    egui::Window::new("Update Available")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .open(&mut is_open)
                        .show(ctx, |ui| {
                            ui.label(format!(
                                "A new update ({}) is available. Do you want to update?",
                                update.new_version
                            ));
                            ui.add_space(8.0);

                            if let Some(body) = &update.body {
                                ui.label("Release Notes:");
                                egui::ScrollArea::vertical()
                                    .max_height(200.0)
                                    .show(ui, |ui| {
                                        render_markdown(ui, body);
                                    });
                                ui.add_space(8.0);
                            }

                            if update.in_progress {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(&update.status);
                                });
                            } else {
                                ui.label(&update.status);
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if ui.button("Update").clicked() {
                                        start_update();
                                    }
                                    if ui.button("Skip").clicked() {
                                        update.skipped = true;
                                    }
                                });
                            }
                        });
                    if !is_open {
                        update.skipped = true;
                    }
                }
            }
        }

        let Some(mut s) = safe_lock(&self.state) else {
            error!("Failed to lock state in UI update");
            return;
        };
        if let Some(idx) = s.features.iter().position(|f| f.selecting) {
            // Spam repaint to detect modifier changes
            ctx.request_repaint_after(Duration::from_millis(16));

            // Check for regular key events
            let key = ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    {
                        // Only accept regular keys when no modifiers are pressed
                        if !modifiers.ctrl
                            && !modifiers.shift
                            && !modifiers.alt
                            && (*key == egui::Key::Escape || egui_to_rdev_key(*key).is_some())
                        {
                            return Some(*key);
                        }
                    }
                }
                None
            });

            // check mods via winapi (bypasses egui focus block)
            let ctrl_down =
                unsafe { (GetAsyncKeyState(VK_CONTROL.0 as i32) & 0x8000u16 as i16) != 0 };
            let shift_down =
                unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) & 0x8000u16 as i16) != 0 };
            let alt_down = unsafe { (GetAsyncKeyState(VK_MENU.0 as i32) & 0x8000u16 as i16) != 0 };
            let capslock_down =
                unsafe { (GetAsyncKeyState(VK_CAPITAL.0 as i32) & 0x8000u16 as i16) != 0 };
            let mouse_mid_down = unsafe { (GetAsyncKeyState(0x04) & 0x8000u16 as i16) != 0 };
            let mouse4_down = unsafe { (GetAsyncKeyState(0x05) & 0x8000u16 as i16) != 0 };
            let mouse5_down = unsafe { (GetAsyncKeyState(0x06) & 0x8000u16 as i16) != 0 };

            let new_bind = if ctrl_down && !self.prev_ctrl {
                Some(BindKey::Keyboard(Key::ControlLeft))
            } else if shift_down && !self.prev_shift {
                Some(BindKey::Keyboard(Key::ShiftLeft))
            } else if alt_down && !self.prev_alt {
                Some(BindKey::Keyboard(Key::Alt))
            } else if capslock_down && !self.prev_capslock {
                Some(BindKey::Keyboard(Key::CapsLock))
            } else if mouse_mid_down && !self.prev_mouse_mid {
                Some(BindKey::MouseMiddle)
            } else if mouse4_down && !self.prev_mouse4 {
                Some(BindKey::Mouse4)
            } else if mouse5_down && !self.prev_mouse5 {
                Some(BindKey::Mouse5)
            } else if let Some(k) = key {
                if k == egui::Key::Escape {
                    s.features[idx].selecting = false;
                    None
                } else {
                    egui_to_rdev_key(k).map(BindKey::Keyboard)
                }
            } else {
                None
            };

            self.prev_ctrl = ctrl_down;
            self.prev_shift = shift_down;
            self.prev_alt = alt_down;
            self.prev_capslock = capslock_down;
            self.prev_mouse_mid = mouse_mid_down;
            self.prev_mouse4 = mouse4_down;
            self.prev_mouse5 = mouse5_down;

            if let Some(bk) = new_bind {
                s.features[idx].bind_key = Some(bk);
                s.features[idx].selecting = false;
                let _ = s.save_config();
            }
        }

        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = egui::Color32::from_rgb(27, 27, 27); // #1B1B1B
        visuals.panel_fill = egui::Color32::from_rgb(22, 22, 22);
        
        // Consistent 8px rounding for all widgets
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(8.0);
        visuals.widgets.inactive.rounding = egui::Rounding::same(8.0);
        visuals.widgets.hovered.rounding = egui::Rounding::same(8.0);
        visuals.widgets.active.rounding = egui::Rounding::same(8.0);
        visuals.widgets.open.rounding = egui::Rounding::same(8.0);
        
        // Styled colors for buttons and inputs
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(33, 33, 38);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(45, 45, 52);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(123, 97, 255);
        
        // Selection highlight color
        visuals.selection.bg_fill = egui::Color32::from_rgb(123, 97, 255);
        
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(27, 27, 27);
        ctx.set_visuals(visuals);

        egui::SidePanel::left("sidebar")
            .exact_width(150.0)
            .frame(egui::Frame::none().fill(egui::Color32::from_rgb(22, 22, 22)))
            .show(ctx, |ui| {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("Nztool OAR").strong().size(22.0).color(egui::Color32::WHITE));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let badge_width = 46.0; // Approximate width of "v3.0.0" badge
                        let spacer = (ui.available_width() - badge_width) / 2.0;
                        if spacer > 0.0 {
                            ui.add_space(spacer);
                        }
                        egui::Frame::none()
                            .fill(egui::Color32::from_rgb(35, 35, 40))
                            .rounding(egui::Rounding::same(4.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11.0).color(egui::Color32::GRAY));
                            });
                    });
                });
                ui.add_space(30.0);
                
                let tabs = [("Main", "🏠"), ("Options", "⚙"), ("Presets", "📁")];
                for (i, (tab_name, icon)) in tabs.iter().enumerate() {
                    let is_active = self.active_tab == i;
                    let bg_color = if is_active { egui::Color32::from_rgba_unmultiplied(123, 97, 255, 40) } else { egui::Color32::TRANSPARENT };
                    let text_color = if is_active { egui::Color32::from_rgb(123, 97, 255) } else { egui::Color32::GRAY };
                    
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        
                        let indicator_color = if is_active { egui::Color32::from_rgb(123, 97, 255) } else { egui::Color32::TRANSPARENT };
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(4.0, 30.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 2.0, indicator_color);
                        
                        let button = egui::Button::new(
                            egui::RichText::new(format!(" {}  {}", icon, tab_name)).size(15.0).color(text_color)
                        )
                        .fill(bg_color)
                        .rounding(egui::Rounding::same(6.0))
                        .min_size(egui::vec2(120.0, 35.0));
                        
                        if ui.add(button).clicked() {
                            self.active_tab = i;
                        }
                    });
                }
                
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        // Center horizontally
                        let total_w = 48.0; // Approx width
                        ui.add_space((ui.available_width() - total_w) / 2.0);
                        
                        ui.spacing_mut().item_spacing.x = 2.0; // Reduce spacing between "by" and "n3vzery"
                        
                        ui.label(egui::RichText::new("by").color(egui::Color32::GRAY).size(11.0));
                        ui.hyperlink_to(
                            egui::RichText::new("n3vzery").color(egui::Color32::from_rgb(123, 97, 255)).size(11.0),
                            "https://github.com/n3vzery",
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::from_rgb(27, 27, 27)))
            .show(ctx, |ui| {
egui::ScrollArea::vertical().show(ui, |ui| {
                if self.active_tab == 0 {
                if InputState.are_all_macros_disabled() {
                    ui.vertical_centered(|ui| {
                        ui.colored_label(egui::Color32::RED, "ALL MACROS DISABLED");
                    });
                }

                for (group_name, group_ids) in FEATURE_GROUPS {
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(22, 22, 22))
                        .rounding(egui::Rounding::same(8.0))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(40, 40, 45)))
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.colored_label(
                                egui::Color32::from_rgb(120, 160, 220),
                                egui::RichText::new(*group_name).strong(),
                            );
                            ui.add_space(4.0);
                            egui::Grid::new(format!("grid_{}", group_name))
                                .num_columns(4)
                                .spacing([15.0, 8.0])
                                .show(ui, |ui| {
                                    for &feature_id in *group_ids {
                                        let Some(i) =
                                            s.features.iter().position(|f| f.id == feature_id)
                                        else {
                                            continue;
                                        };

                                        // 1. Feature Name
                                        ui.add_sized([180.0, 20.0], egui::Label::new(format!("{}:", s.features[i].name)));

                                        // 2. Select Key Button
                                        let key_text = if s.features[i].selecting {
                                            "[ Press Key... ]".into()
                                        } else if let Some(k) = s.features[i].bind_key {
                                            k.to_string()
                                        } else {
                                            "[ Click to Bind ]".into()
                                        };

                                        if ui.add_sized([120.0, 22.0], egui::Button::new(key_text)).clicked() {
                                            s.features[i].selecting = true;
                                            unsafe {
                                                self.prev_ctrl =
                                                    (GetAsyncKeyState(VK_CONTROL.0 as i32)
                                                        & 0x8000u16 as i16)
                                                        != 0;
                                                self.prev_shift =
                                                    (GetAsyncKeyState(VK_SHIFT.0 as i32)
                                                        & 0x8000u16 as i16)
                                                        != 0;
                                                self.prev_alt =
                                                    (GetAsyncKeyState(VK_MENU.0 as i32)
                                                        & 0x8000u16 as i16)
                                                        != 0;
                                                self.prev_capslock =
                                                    (GetAsyncKeyState(VK_CAPITAL.0 as i32)
                                                        & 0x8000u16 as i16)
                                                        != 0;
                                                self.prev_mouse_mid = (GetAsyncKeyState(0x04)
                                                    & 0x8000u16 as i16)
                                                    != 0;
                                                self.prev_mouse4 = (GetAsyncKeyState(0x05)
                                                    & 0x8000u16 as i16)
                                                    != 0;
                                                self.prev_mouse5 = (GetAsyncKeyState(0x06)
                                                    & 0x8000u16 as i16)
                                                    != 0;
                                            }
                                        }

                                        // 3. Reset Button
                                        if ui.button("Reset").clicked() {
                                            if s.features[i].id == FeatureId::ShiftToggle {
                                                s.release_shift();
                                            }
                                            if s.features[i].id == FeatureId::KeepItemClicker {
                                                InputState.set_lmb_hold_active(false);
                                                crate::worker::send_mouse_hold(
                                                    s.advanced_options.keep_item_button,
                                                    false,
                                                );
                                            }
                                            s.features[i].bind_key = None;
                                            s.features[i].enabled = false;
                                            s.features[i].selecting = false;
                                            let _ = s.save_config();
                                        }

                                        let prev_enabled = s.features[i].enabled;
                                        ui.add(custom_toggle(&mut s.features[i].enabled));

                                        if s.features[i].enabled != prev_enabled {
                                            if s.features[i].bind_key.is_none() {
                                                // Snaps back to false if no key is bound
                                                s.features[i].enabled = false;
                                            } else {
                                                if !s.features[i].enabled {
                                                    if s.features[i].id == FeatureId::ShiftToggle {
                                                        s.release_shift();
                                                    }
                                                    if s.features[i].id == FeatureId::KeepItemClicker {
                                                        InputState.set_lmb_hold_active(false);
                                                        crate::worker::send_mouse_hold(
                                                            s.advanced_options.keep_item_button,
                                                            false,
                                                        );
                                                    }
                                                    if s.features[i].id == FeatureId::ToggleAllMacros {
                                                        GLOBAL_STATE
                                                            .all_macros_disabled
                                                            .store(false, Ordering::SeqCst);
                                                    }
                                                }
                                                let _ = s.save_config();
                                            }
                                        }

                                        ui.end_row();
                                    }
                                });
                        });
                    });
                }

                } // End Tab 0
                if self.active_tab == 1 {
                egui::CollapsingHeader::new("Options").default_open(true).show(ui, |ui| {
                    // --- 1. Monitor & Window Coordinates ---
                    ui.colored_label(
                        egui::Color32::from_rgb(120, 160, 220),
                        egui::RichText::new("Monitor & Window").strong(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Monitor ID:");
                        if ui.text_edit_singleline(&mut s.monitor_id).changed() {
                            s.update_screen_position();
                            let _ = s.save_config();
                        }
                    });

                    ui.label(format!(
                        "Monitor Pos: {}x{}, Size: {}x{}",
                        s.x_offset, s.y_offset, s.width, s.height
                    ));

                    ui.horizontal(|ui| {
                        ui.label("Window Center X:");
                        if ui
                            .add(egui::DragValue::new(&mut s.position_x).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                        ui.label("Y:");
                        if ui
                            .add(egui::DragValue::new(&mut s.position_y).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // --- 2. Hacking Device Offsets ---
                    ui.colored_label(
                        egui::Color32::from_rgb(120, 160, 220),
                        egui::RichText::new("Hacking Device Offsets").strong(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Click Y Offset:");
                        if ui
                            .add(egui::DragValue::new(&mut s.hacking_y_offset).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Jump Y Offset:");
                        if ui
                            .add(egui::DragValue::new(&mut s.hacking2_y_offset).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Esc Y Offset:");
                        if ui
                            .add(egui::DragValue::new(&mut s.hacking_esc_y_offset).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    egui::CollapsingHeader::new("Hacking Timing")
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Start Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.hacking_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=250u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("PostMessage Burst:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.hacking_postmessage_count,
                                        )
                                        .speed(1.0)
                                        .range(1..=500u32),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Esc Double Tap Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.hacking_esc_double_tap_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=250u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // --- 3. Menu & Navigation Offsets ---
                    ui.colored_label(
                        egui::Color32::from_rgb(120, 160, 220),
                        egui::RichText::new("Menu & Navigation Offsets").strong(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Tips Skip Y Offset:");
                        if ui
                            .add(egui::DragValue::new(&mut s.tips_skip_y_offset).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Restart Y Offset:");
                        if ui
                            .add(egui::DragValue::new(&mut s.restart_y_offset).speed(1.0))
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    egui::CollapsingHeader::new("Navigation Timing & Coordinates")
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Restart Key Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.restart_key_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=500u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Restart/Tips Settle:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.restart_settle_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=500u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Block Input:");
                                if ui
                                    .checkbox(&mut s.advanced_options.navigation_block_input, "")
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Quick Exit Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.quick_exit_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=500u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Quick Exit Click 1 X:");
                                let x_changed = ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.quick_exit_first_x,
                                        )
                                        .speed(1.0),
                                    )
                                    .changed();
                                ui.label("Y:");
                                let y_changed = ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.quick_exit_first_y,
                                        )
                                        .speed(1.0),
                                    )
                                    .changed();
                                if x_changed || y_changed {
                                    let _ = s.save_config();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Quick Exit Click 2 X:");
                                let x_changed = ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.quick_exit_second_x,
                                        )
                                        .speed(1.0),
                                    )
                                    .changed();
                                ui.label("Y:");
                                let y_changed = ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.quick_exit_second_y,
                                        )
                                        .speed(1.0),
                                    )
                                    .changed();
                                if x_changed || y_changed {
                                    let _ = s.save_config();
                                }
                            });
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // --- 4. Clicking & Item Macros Settings ---
                    ui.colored_label(
                        egui::Color32::from_rgb(120, 160, 220),
                        egui::RichText::new("Spam & Click Macros").strong(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Auto Clicker Mode:");
                        let mouse_selected = s.auto_clicker_mode == AutoClickerMode::Mouse;
                        let kb_selected = s.auto_clicker_mode == AutoClickerMode::Keyboard;
                        if ui.selectable_label(mouse_selected, "Mouse").clicked() {
                            s.auto_clicker_mode = AutoClickerMode::Mouse;
                            let _ = s.save_config();
                        }
                        if ui.selectable_label(kb_selected, "Keyboard").clicked() {
                            s.auto_clicker_mode = AutoClickerMode::Keyboard;
                            let _ = s.save_config();
                        }
                    });

                    if s.auto_clicker_mode == AutoClickerMode::Keyboard {
                        ui.horizontal(|ui| {
                            ui.label("Key to Spam:");
                            let prev_key = s.auto_clicker_key;
                            egui::ComboBox::from_id_salt("ac_key_select")
                                .selected_text(format!("{:?}", s.auto_clicker_key))
                                .show_ui(ui, |ui| {
                                    let keys = [
                                        ConfigKey::KeyE,
                                        ConfigKey::KeyF,
                                        ConfigKey::Space,
                                        ConfigKey::KeyQ,
                                        ConfigKey::KeyR,
                                        ConfigKey::KeyC,
                                        ConfigKey::KeyV,
                                        ConfigKey::KeyG,
                                        ConfigKey::Tab,
                                    ];
                                    for k in keys {
                                        ui.selectable_value(
                                            &mut s.auto_clicker_key,
                                            k,
                                            format!("{:?}", k),
                                        );
                                    }
                                });
                            if s.auto_clicker_key != prev_key {
                                let _ = s.save_config();
                            }
                        });
                    }

                    // Auto Clicker Delay slider
                    ui.horizontal(|ui| {
                        ui.label("Auto Clicker Delay:");
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut s.auto_clicker_delay,
                                    AUTO_CLICKER_MIN_DELAY_MS..=AUTO_CLICKER_MAX_DELAY_MS,
                                )
                                .text("ms"),
                            )
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                    });

                    if s.auto_clicker_mode == AutoClickerMode::Mouse {
                        // Auto Clicker Method selection
                        ui.horizontal(|ui| {
                            ui.label("Click Method:");
                            let send_input_selected =
                                s.auto_clicker_method == ClickMethod::SendInput;
                            let post_message_selected =
                                s.auto_clicker_method == ClickMethod::PostMessage;
                            if ui
                                .selectable_label(send_input_selected, "SendInput")
                                .clicked()
                            {
                                s.auto_clicker_method = ClickMethod::SendInput;
                                let _ = s.save_config();
                            }
                            if ui
                                .selectable_label(post_message_selected, "PostMessage")
                                .clicked()
                            {
                                s.auto_clicker_method = ClickMethod::PostMessage;
                                let _ = s.save_config();
                            }
                        });

                        // PostMessage click count
                        if s.auto_clicker_method == ClickMethod::PostMessage {
                            ui.horizontal(|ui| {
                                ui.label("Clicks per trigger:");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut s.auto_clicker_click_count)
                                            .speed(1.0)
                                            .range(1..=20),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                            });
                        }
                    }

                    ui.add_space(5.0);

                    // Double Click Button selection
                    ui.horizontal(|ui| {
                        ui.label("Double Click Button:");
                        let left_selected = s.double_click_button == DoubleClickButton::Left;
                        let right_selected = s.double_click_button == DoubleClickButton::Right;
                        if ui.selectable_label(left_selected, "LMB").clicked() {
                            s.double_click_button = DoubleClickButton::Left;
                            let _ = s.save_config();
                        }
                        if ui.selectable_label(right_selected, "RMB").clicked() {
                            s.double_click_button = DoubleClickButton::Right;
                            let _ = s.save_config();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Keep Item Button:");
                        let left_selected =
                            s.advanced_options.keep_item_button == DoubleClickButton::Left;
                        let right_selected =
                            s.advanced_options.keep_item_button == DoubleClickButton::Right;
                        if ui.selectable_label(left_selected, "LMB").clicked() {
                            s.advanced_options.keep_item_button = DoubleClickButton::Left;
                            let _ = s.save_config();
                        }
                        if ui.selectable_label(right_selected, "RMB").clicked() {
                            s.advanced_options.keep_item_button = DoubleClickButton::Right;
                            let _ = s.save_config();
                        }
                    });

                    egui::CollapsingHeader::new("Click Macro Tuning")
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Double Click Count:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.double_click_count,
                                        )
                                        .speed(1.0)
                                        .range(2..=10u32),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Double Click Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.double_click_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=500u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Fast Loadout Wheel:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.fast_loadout_wheel_delta,
                                        )
                                        .speed(10.0)
                                        .range(-960..=960),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Fast Loadout Click Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.fast_loadout_click_pre_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=500u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Hold Item Tap Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.hold_item_tap_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=250u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Gangsta Grip Step Delay:");
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut s.advanced_options.gangsta_grip_step_delay_ms,
                                        )
                                        .speed(1.0)
                                        .range(0..=250u64),
                                    )
                                    .changed()
                                {
                                    let _ = s.save_config();
                                }
                                ui.label("ms");
                            });
                        });

                    ui.add_space(5.0);

                    // Gangsta Grip Digit & Save/Load/Default buttons
                    ui.horizontal(|ui| {
                        ui.label("Gangsta Grip Digit:");
                        let mut val = s.gun_tool_digit;
                        if ui
                            .add(egui::DragValue::new(&mut val).range(1..=6969))
                            .changed()
                        {
                            if val == 6969 {
                                s.dev_mode = true;
                                s.gun_tool_digit = 3;
                            } else {
                                s.gun_tool_digit = val.clamp(1, 3);
                            }
                            let _ = s.save_config();
                        }

                        ui.add_space(20.0); // Visual separator

                        if ui.button("Save").clicked() {
                            let _ = s.save_config();
                        }
                        if ui.button("Load").clicked() {
                            let _ = s.load_config();
                        }
                        if ui.button("Default").clicked() {
                            s.reset_to_defaults();
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    ui.colored_label(
                        egui::Color32::from_rgb(120, 160, 220),
                        egui::RichText::new("Movement & Safety").strong(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Bhop Tap Interval:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut s.advanced_options.bhop_tap_interval_ms)
                                    .speed(1.0)
                                    .range(1..=100u64),
                            )
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                        ui.label("ms");
                    });

                    ui.horizontal(|ui| {
                        ui.label("No Fall Damage Delay:");
                        if ui
                            .add(
                                egui::DragValue::new(
                                    &mut s.advanced_options.no_fall_damage_delay_ms,
                                )
                                .speed(1.0)
                                .range(0..=500u64),
                            )
                            .changed()
                        {
                            let _ = s.save_config();
                        }
                        ui.label("ms");
                    });
                });

                } // End Tab 1
                if self.active_tab == 2 {
                ui.label("Presets");

                ui.horizontal(|ui| {
                    ui.label("Select Preset:");
                    let mut selected = s.selected_preset.clone();
                    let prev_selected = selected.clone();

                    egui::ComboBox::from_id_salt("preset_select")
                        .selected_text(if selected.is_empty() {
                            "None".to_string()
                        } else {
                            selected.clone()
                        })
                        .show_ui(ui, |ui| {
                            for preset in &s.presets {
                                ui.selectable_value(&mut selected, preset.clone(), preset.clone());
                            }
                        });

                    if selected != prev_selected {
                        s.selected_preset = selected.clone();
                        // Load the preset automatically when selected
                        if let Err(e) = s.load_preset(&selected) {
                            error!("Failed to load preset: {}", e);
                        }
                    }

                    // Delete button (only if a preset is selected)
                    if !s.selected_preset.is_empty() {
                        if ui.button("Delete").clicked() {
                            let to_delete = s.selected_preset.clone();
                            let _ = s.delete_preset(&to_delete);
                            s.selected_preset = String::new();
                            s.refresh_presets();
                        }
                    }
                });

                // Create new preset input and button
                ui.horizontal(|ui| {
                    ui.label("New Preset Name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut s.preset_name_input).desired_width(120.0),
                    );
                    if ui.button("Create").clicked() {
                        let name = s.preset_name_input.trim().to_string();
                        if !name.is_empty() {
                            match s.save_preset(&name) {
                                Ok(clean_name) => {
                                    s.selected_preset = clean_name;
                                    s.preset_name_input = String::new();
                                    s.refresh_presets();
                                }
                                Err(e) => {
                                    error!("Failed to save preset: {}", e);
                                }
                            }
                        }
                    }
                });

                } // End Tab 2
                if self.active_tab == 1 {
                ui.label("Misc");
                ui.horizontal(|ui| {
                    if ui.button("Kill OAR").clicked() {
                        let mut cmd = std::process::Command::new("taskkill");
                        cmd.args(["/IM", "OAR-Win64-Shipping.exe", "/F"]);
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
                        let _ = cmd.spawn();
                    }
                    if ui.button("Check Updates").clicked() {
                        if let Some(state_lock) = UPDATE_STATE.get() {
                            if let Ok(mut update) = state_lock.lock() {
                                update.skipped = false;
                            }
                        }
                        crate::update::check_for_updates();
                    }
                });

                ui.add_space(5.0);
                let mut tm = s.trust_mode;
                if ui.checkbox(&mut tm, "Only OAR Window").changed() {
                    s.trust_mode = tm;
                    GLOBAL_STATE.trust_mode.store(tm, Ordering::SeqCst);
                    let _ = s.save_config();
                }

                } // End Tab 3
                if self.active_tab == 1 {
                egui::CollapsingHeader::new("System Timing")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Polling Interval:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut s.advanced_options.poll_interval_ms)
                                        .speed(1.0)
                                        .range(1..=100u64),
                                )
                                .changed()
                            {
                                let _ = s.save_config();
                            }
                            ui.label("ms");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Focus Cache TTL:");
                            if ui
                                .add(
                                    egui::DragValue::new(
                                        &mut s.advanced_options.focus_cache_ttl_ms,
                                    )
                                    .speed(1.0)
                                    .range(0..=1000u64),
                                )
                                .changed()
                            {
                                let _ = s.save_config();
                            }
                            ui.label("ms");
                        });
                    });

                if s.dev_mode {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.heading("Developer Tools");

                    // Dev Step Delays sliders

                    let mut debug_enabled = GLOBAL_STATE.click_debug_enabled.load(Ordering::SeqCst);
                    if ui
                        .checkbox(&mut debug_enabled, "Enable Click Debugging")
                        .changed()
                    {
                        GLOBAL_STATE
                            .click_debug_enabled
                            .store(debug_enabled, Ordering::SeqCst);
                        unsafe {
                            if debug_enabled {
                                let _ = AllocConsole();
                            } else {
                                let _ = FreeConsole();
                            }
                        }
                    }

                    if ui.button("Open Log Directory").clicked() {
                        let config_path = crate::state::get_config_path();
                        if let Some(parent) = config_path.parent() {
                            let _ = std::process::Command::new("explorer").arg(parent).spawn();
                        }
                    }
                } // End if dev_mode
                
                } // End Tab 4

            });
        });
    }
}

fn render_markdown(ui: &mut egui::Ui, text: &str) {
    ui.vertical(|ui| {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                ui.add_space(4.0);
                continue;
            }
            if let Some(header) = line.strip_prefix("# ") {
                ui.heading(header);
            } else if let Some(header) = line.strip_prefix("## ") {
                ui.add(egui::Label::new(
                    egui::RichText::new(header).strong().size(16.0),
                ));
            } else if let Some(header) = line.strip_prefix("### ") {
                ui.add(egui::Label::new(
                    egui::RichText::new(header).strong().size(14.0),
                ));
            } else {
                let (is_bullet, content) = if let Some(bullet) = line.strip_prefix("* ") {
                    (true, bullet)
                } else if let Some(bullet) = line.strip_prefix("- ") {
                    (true, bullet)
                } else {
                    (false, line)
                };

                ui.horizontal(|ui| {
                    if is_bullet {
                        ui.label("•");
                    }
                    render_inline_styled_text(ui, content);
                });
            }
        }
    });
}

fn render_inline_styled_text(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        let mut current = text;
        while !current.is_empty() {
            let next_bold = current.find("**");
            let next_code = current.find('`');

            match (next_bold, next_code) {
                (Some(b_idx), Some(c_idx)) => {
                    if b_idx < c_idx {
                        if b_idx > 0 {
                            ui.label(&current[..b_idx]);
                        }
                        let remaining = &current[b_idx + 2..];
                        if let Some(end_bold) = remaining.find("**") {
                            ui.strong(&remaining[..end_bold]);
                            current = &remaining[end_bold + 2..];
                        } else {
                            ui.label(&current[b_idx..]);
                            break;
                        }
                    } else {
                        if c_idx > 0 {
                            ui.label(&current[..c_idx]);
                        }
                        let remaining = &current[c_idx + 1..];
                        if let Some(end_code) = remaining.find('`') {
                            ui.add(egui::Label::new(
                                egui::RichText::new(&remaining[..end_code])
                                    .code()
                                    .background_color(egui::Color32::from_rgba_unmultiplied(
                                        128, 128, 128, 30,
                                    )),
                            ));
                            current = &remaining[end_code + 1..];
                        } else {
                            ui.label(&current[c_idx..]);
                            break;
                        }
                    }
                }
                (Some(b_idx), None) => {
                    if b_idx > 0 {
                        ui.label(&current[..b_idx]);
                    }
                    let remaining = &current[b_idx + 2..];
                    if let Some(end_bold) = remaining.find("**") {
                        ui.strong(&remaining[..end_bold]);
                        current = &remaining[end_bold + 2..];
                    } else {
                        ui.label(&current[b_idx..]);
                        break;
                    }
                }
                (None, Some(c_idx)) => {
                    if c_idx > 0 {
                        ui.label(&current[..c_idx]);
                    }
                    let remaining = &current[c_idx + 1..];
                    if let Some(end_code) = remaining.find('`') {
                        ui.add(egui::Label::new(
                            egui::RichText::new(&remaining[..end_code])
                                .code()
                                .background_color(egui::Color32::from_rgba_unmultiplied(
                                    128, 128, 128, 30,
                                )),
                        ));
                        current = &remaining[end_code + 1..];
                    } else {
                        ui.label(&current[c_idx..]);
                        break;
                    }
                }
                (None, None) => {
                    ui.label(current);
                    break;
                }
            }
        }
    });
}
