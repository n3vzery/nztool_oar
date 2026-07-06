use crate::features::{BindKey, DoubleClickButton, FeatureId};
use crate::state::{AppState, BIND_TABLE, GLOBAL_STATE, InputState, is_game_focused, safe_lock};
use crate::worker::{Worker, WorkerMessage};
use log::{error, info};
use rdev::{Event, EventType, Key, grab};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// globals for mouse hook to dispatch xbutton events
pub static MOUSE_HOOK_TX: OnceLock<mpsc::Sender<WorkerMessage>> = OnceLock::new();
pub static MOUSE_HOOK_STATE: OnceLock<Arc<Mutex<AppState>>> = OnceLock::new();
pub static MOUSE_HOOK_INPUT: OnceLock<InputState> = OnceLock::new();

/// Low-level mouse hook callback. Must only be registered via `SetWindowsHookExW`.
///
/// # Safety
/// `l_param` must be a valid pointer to `MSLLHOOKSTRUCT` when `n_code >= 0`.
pub unsafe extern "system" fn low_level_mouse_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code == HC_ACTION as i32 {
        unsafe {
            let ms_ll = *(l_param.0 as *const MSLLHOOKSTRUCT);

            // ignore injected events to avoid looping
            if (ms_ll.flags & LLMHF_INJECTED) == 0 {
                if w_param.0 as u32 == WM_LBUTTONDOWN {
                    GLOBAL_STATE.lmb_down.store(true, Ordering::SeqCst);
                    if GLOBAL_STATE.click_debug_enabled.load(Ordering::SeqCst) {
                        info!("Click at: ({}, {})", ms_ll.pt.x, ms_ll.pt.y);
                    }
                } else if w_param.0 as u32 == WM_LBUTTONUP {
                    GLOBAL_STATE.lmb_down.store(false, Ordering::SeqCst);
                } else if w_param.0 as u32 == 0x020B || w_param.0 as u32 == 0x020C {
                    // WM_XBUTTONDOWN (0x020B) / WM_XBUTTONUP (0x020C) - side mouse buttons
                    let xbutton = (ms_ll.mouseData >> 16) as u16;
                    let bind_key = if xbutton == 1 {
                        BindKey::Mouse4
                    } else {
                        BindKey::Mouse5
                    };

                    // check if this button is bound to any enabled feature
                    let is_bound = if is_game_focused() {
                        if let Ok(table) = BIND_TABLE.read() {
                            if let Some(&feature_id) = table.get(&bind_key) {
                                GLOBAL_STATE.feature_enabled[feature_id as usize]
                                    .load(Ordering::SeqCst)
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    if is_bound {
                        // only dispatch macro on button down, not up
                        if w_param.0 as u32 == 0x020B {
                            thread::spawn(move || {
                                handle_mouse_bind(bind_key);
                            });
                        }
                        // block the event from reaching the game
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), n_code, w_param, l_param) }
}

// dispatches a mouse button bind through the worker channel
/// Mouse4/5 are handled exclusively by the low-level mouse hook.
/// ShiftToggle on Shift keys is handled by the shift polling loop (rdev misses modifiers).
fn rdev_should_defer(bind_key: BindKey, feature_id: FeatureId) -> bool {
    matches!(bind_key, BindKey::Mouse4 | BindKey::Mouse5)
        || (feature_id == FeatureId::ShiftToggle
            && matches!(
                bind_key,
                BindKey::Keyboard(Key::ShiftLeft) | BindKey::Keyboard(Key::ShiftRight)
            ))
}

pub fn handle_mouse_bind(bind_key: BindKey) {
    if !is_game_focused() {
        return;
    }

    let (Some(tx), Some(state), Some(input)) = (
        MOUSE_HOOK_TX.get(),
        MOUSE_HOOK_STATE.get(),
        MOUSE_HOOK_INPUT.get(),
    ) else {
        return;
    };

    let Some(s) = safe_lock(state) else {
        return;
    };

    let Some(feature) = s
        .features
        .iter()
        .find(|f| f.enabled && f.bind_key == Some(bind_key))
    else {
        return;
    };

    let feature_id = feature.id;
    let x = s.x_offset;
    let y = s.y_offset;
    let w = s.width;
    let h = s.height;
    let tips_y = s.tips_skip_y_offset;
    let restart_y = s.restart_y_offset;
    let hack_y = s.hacking_y_offset;
    let hack2_y = s.hacking2_y_offset;
    let hack_esc_y = s.hacking_esc_y_offset;
    let gun_digit = s.gun_tool_digit;
    let double_click_btn = s.double_click_button;
    let options = s.advanced_options;
    drop(s);

    if feature_id == FeatureId::ToggleAllMacros {
        let _ = input.toggle_all_macros_disabled();
        return;
    }
    if input.are_all_macros_disabled() {
        return;
    }
    if feature_id == FeatureId::AutoClicker {
        let _ = input.toggle_autoclicker();
        return;
    }
    if feature_id == FeatureId::Bhop {
        let _ = input.toggle_bhop();
        return;
    }
    if feature_id == FeatureId::KeepItemClicker {
        let _ = input.toggle_lmb_hold();
        return;
    }

    let msg = match feature_id {
        FeatureId::ShiftToggle => Some(WorkerMessage::ShiftToggle),
        FeatureId::NoFallDamage => Some(WorkerMessage::NoFallDamage(options)),
        FeatureId::HackingClickMtd => Some(WorkerMessage::HackingClickMtd {
            x,
            y,
            w,
            h,
            offset_y: hack_y,
            options,
        }),
        FeatureId::HackingJumpMtd => Some(WorkerMessage::HackingJumpMtd {
            x,
            y,
            w,
            h,
            offset_y: hack2_y,
            options,
        }),
        FeatureId::HackingEscMtd => Some(WorkerMessage::HackingEscMtd {
            x,
            y,
            w,
            h,
            offset_y: hack_esc_y,
            options,
        }),
        FeatureId::TipsSkip => Some(WorkerMessage::TipsSkip {
            x,
            w,
            y: y + tips_y,
            options,
        }),
        FeatureId::Restart => Some(WorkerMessage::Restart {
            x,
            w,
            y: y + restart_y,
            options,
        }),
        FeatureId::FastLoadout => Some(WorkerMessage::FastLoadout(options)),
        FeatureId::HoldItemBug => Some(WorkerMessage::HoldItemBug(options)),
        FeatureId::GangstaGrip => Some(WorkerMessage::GangstaGrip {
            digit: gun_digit,
            options,
        }),
        FeatureId::QuickExit => Some(WorkerMessage::QuickExit { x, y, options }),
        FeatureId::DoubleClick => Some(WorkerMessage::DoubleClick(double_click_btn, options)),
        _ => None,
    };

    if let Some(m) = msg {
        let _ = tx.send(m);
    }
}

/// Low-level keyboard hook callback. Must only be registered via `SetWindowsHookExW`.
///
/// # Safety
/// `l_param` must be a valid pointer to `KBDLLHOOKSTRUCT` when `n_code >= 0`.
pub unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code == HC_ACTION as i32 {
        unsafe {
            let kb_ll = *(l_param.0 as *const KBDLLHOOKSTRUCT);

            // ignore injected keys to prevent loops
            if !kb_ll.flags.contains(LLKHF_INJECTED) {
                let is_key_down =
                    w_param.0 as u32 == WM_KEYDOWN || w_param.0 as u32 == WM_SYSKEYDOWN;
                let is_key_up = w_param.0 as u32 == WM_KEYUP || w_param.0 as u32 == WM_SYSKEYUP;

                // VK_SPACE = 0x20
                if kb_ll.vkCode == 0x20 {
                    if is_key_down {
                        GLOBAL_STATE.space_down.store(true, Ordering::SeqCst);
                    } else if is_key_up {
                        GLOBAL_STATE.space_down.store(false, Ordering::SeqCst);
                    }
                }

                // VK_SHIFT = 0x10, VK_LSHIFT = 0xA0, VK_RSHIFT = 0xA1
                if kb_ll.vkCode == 0x10 || kb_ll.vkCode == 0xA0 || kb_ll.vkCode == 0xA1 {
                    if is_key_down {
                        GLOBAL_STATE.shift_down.store(true, Ordering::SeqCst);
                    } else if is_key_up {
                        GLOBAL_STATE.shift_down.store(false, Ordering::SeqCst);
                    }
                }

                // VK_CONTROL = 0x11, VK_LCONTROL = 0xA2, VK_RCONTROL = 0xA3
                if kb_ll.vkCode == 0x11 || kb_ll.vkCode == 0xA2 || kb_ll.vkCode == 0xA3 {
                    if is_key_down {
                        GLOBAL_STATE.ctrl_down.store(true, Ordering::SeqCst);
                    } else if is_key_up {
                        GLOBAL_STATE.ctrl_down.store(false, Ordering::SeqCst);
                    }
                }

                // VK_MENU = 0x12, VK_LMENU = 0xA4, VK_RMENU = 0xA5
                if kb_ll.vkCode == 0x12 || kb_ll.vkCode == 0xA4 || kb_ll.vkCode == 0xA5 {
                    if is_key_down {
                        GLOBAL_STATE.alt_down.store(true, Ordering::SeqCst);
                    } else if is_key_up {
                        GLOBAL_STATE.alt_down.store(false, Ordering::SeqCst);
                    }
                }

                // VK_CAPITAL = 0x14
                if kb_ll.vkCode == 0x14 {
                    if is_key_down {
                        GLOBAL_STATE.capslock_down.store(true, Ordering::SeqCst);
                    } else if is_key_up {
                        GLOBAL_STATE.capslock_down.store(false, Ordering::SeqCst);
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), n_code, w_param, l_param) }
}

pub fn start_hotkey_listener(state: Arc<Mutex<AppState>>, input_state: InputState) {
    let input_mouse = input_state.clone();
    let input_keyboard = input_state.clone();
    let input_bhop = input_state.clone();
    let input_ac = input_state.clone();
    let input_hotkey = input_state.clone();
    let input_mod_poll = input_state.clone();

    // Create worker channel early so all threads can access it
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerMessage>();
    let worker_tx_mod = worker_tx.clone();
    let worker_tx_hk = worker_tx.clone();

    // store refs for the mouse hook to use
    let _ = MOUSE_HOOK_TX.set(worker_tx.clone());
    let _ = MOUSE_HOOK_STATE.set(state.clone());
    let _ = MOUSE_HOOK_INPUT.set(input_state.clone());

    // Start the real mouse listener in a separate thread with a message loop
    thread::spawn(move || {
        unsafe {
            // Store current thread ID for clean shutdown
            input_mouse
                .set_mouse_hook_thread_id(windows::Win32::System::Threading::GetCurrentThreadId());

            let hook = match SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(low_level_mouse_proc),
                HINSTANCE::default(),
                0,
            ) {
                Ok(h) => h,
                Err(e) => {
                    error!("SetWindowsHookExW failed for mouse hook: {:?}", e);
                    return;
                }
            };
            let mut msg = MSG::default();
            loop {
                // Check shutdown flag before blocking on GetMessageW
                if GLOBAL_STATE.rdev_shutdown.load(Ordering::SeqCst) {
                    break;
                }

                match GetMessageW(&mut msg, HWND::default(), 0, 0) {
                    BOOL(0) => break, // WM_QUIT received
                    BOOL(-1) => {
                        error!("GetMessageW failed in mouse hook");
                        break;
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if UnhookWindowsHookEx(hook).is_err() {
                error!("UnhookWindowsHookEx failed for mouse hook");
            }
        }
    });

    // Start the keyboard hook in a separate thread with a message loop
    thread::spawn(move || {
        unsafe {
            // Store current thread ID for clean shutdown
            input_keyboard.set_keyboard_hook_thread_id(
                windows::Win32::System::Threading::GetCurrentThreadId(),
            );

            let hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_keyboard_proc),
                HINSTANCE::default(),
                0,
            ) {
                Ok(h) => h,
                Err(e) => {
                    error!("SetWindowsHookExW failed for keyboard hook: {:?}", e);
                    return;
                }
            };
            let mut msg = MSG::default();
            loop {
                // Check shutdown flag before blocking on GetMessageW
                if GLOBAL_STATE.rdev_shutdown.load(Ordering::SeqCst) {
                    break;
                }

                match GetMessageW(&mut msg, HWND::default(), 0, 0) {
                    BOOL(0) => break, // WM_QUIT received
                    BOOL(-1) => {
                        error!("GetMessageW failed in keyboard hook");
                        break;
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if UnhookWindowsHookEx(hook).is_err() {
                error!("UnhookWindowsHookEx failed for keyboard hook");
            }
        }
    });

    // bhop loop
    thread::spawn(move || {
        loop {
            let bhop_enabled = input_bhop.is_bhop_active();
            let all_disabled = input_bhop.are_all_macros_disabled();

            if bhop_enabled && is_game_focused() && !all_disabled {
                if input_bhop.is_space_down() {
                    crate::worker::send_key_tap(0x39); // Space key
                    let tap_interval = GLOBAL_STATE.bhop_tap_interval_ms.load(Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(tap_interval));
                } else {
                    let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(poll_interval));
                }
            } else {
                let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                thread::sleep(Duration::from_millis(poll_interval));
            }
        }
    });

    // shift polling loop
    // using winapi since rdev misses modifiers
    thread::spawn(move || {
        let mut prev_shift = false;
        loop {
            let shift_down = input_mod_poll.is_shift_down();
            let all_disabled = input_mod_poll.are_all_macros_disabled();

            if is_game_focused()
                && !all_disabled
                && shift_down
                && !prev_shift
            {
                let is_shift_toggle_bound_and_enabled = {
                    if let Ok(table) = BIND_TABLE.read() {
                        [Key::ShiftLeft, Key::ShiftRight].iter().any(|&shift_key| {
                            table
                                .get(&BindKey::Keyboard(shift_key))
                                .is_some_and(|&feature_id| {
                                    feature_id == FeatureId::ShiftToggle
                                        && GLOBAL_STATE.feature_enabled
                                            [FeatureId::ShiftToggle as usize]
                                            .load(Ordering::SeqCst)
                                })
                        })
                    } else {
                        false
                    }
                };
                if is_shift_toggle_bound_and_enabled {
                    let _ = worker_tx_mod.send(WorkerMessage::ShiftToggle);
                }
            }

            prev_shift = shift_down;
            let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
            thread::sleep(Duration::from_millis(poll_interval));
        }
    });

    thread::spawn(move || {
        loop {
            let enabled = GLOBAL_STATE.feature_enabled[FeatureId::AutoClicker as usize]
                .load(Ordering::SeqCst);
            let active = input_ac.is_autoclicker_active();
            let all_disabled = input_ac.are_all_macros_disabled();

            if active && enabled && is_game_focused() && !all_disabled {
                if input_ac.is_lmb_down() {
                    let mode_keyboard = GLOBAL_STATE
                        .autoclicker_mode_keyboard
                        .load(Ordering::SeqCst);
                    if mode_keyboard {
                        let scan =
                            GLOBAL_STATE.autoclicker_key_scancode.load(Ordering::SeqCst) as u16;
                        crate::worker::send_key_tap(scan);
                    } else {
                        let postmessage =
                            GLOBAL_STATE.autoclicker_postmessage.load(Ordering::SeqCst);
                        if postmessage {
                            let click_count =
                                GLOBAL_STATE.autoclicker_click_count.load(Ordering::SeqCst);
                            crate::worker::send_mouse_click_postmessage(click_count);
                        } else {
                            crate::worker::send_mouse_click();
                        }
                    }

                    let delay_ms = GLOBAL_STATE.autoclicker_delay.load(Ordering::SeqCst);
                    if delay_ms > 0 {
                        thread::sleep(Duration::from_millis(delay_ms as u64));
                    } else {
                        thread::yield_now();
                    }
                } else {
                    let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(poll_interval));
                }
            } else {
                let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                thread::sleep(Duration::from_millis(poll_interval));
            }
        }
    });

    // LMB Hold Toggle worker thread
    let input_lmb_hold = input_state.clone();
    thread::spawn(move || {
        let mut was_active_and_focused = false;
        let mut held_button = DoubleClickButton::Left;
        loop {
            let enabled = GLOBAL_STATE.feature_enabled[FeatureId::KeepItemClicker as usize]
                .load(Ordering::SeqCst);

            let active = input_lmb_hold.is_lmb_hold_active();
            let focused = is_game_focused();
            let all_disabled = input_lmb_hold.are_all_macros_disabled();
            let currently_active = active && enabled && focused && !all_disabled;

            if currently_active {
                let hold_button = if GLOBAL_STATE.keep_item_button_right.load(Ordering::SeqCst) {
                    DoubleClickButton::Right
                } else {
                    DoubleClickButton::Left
                };
                if was_active_and_focused && held_button != hold_button {
                    crate::worker::send_mouse_hold(held_button, false);
                }
                crate::worker::send_mouse_hold(hold_button, true);
                held_button = hold_button;
                was_active_and_focused = true;
                let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                thread::sleep(Duration::from_millis(poll_interval));
            } else {
                if was_active_and_focused {
                    crate::worker::send_mouse_hold(held_button, false);
                    was_active_and_focused = false;
                }
                let poll_interval = GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst);
                thread::sleep(Duration::from_millis(poll_interval));
            }
        }
    });

    // Worker thread for feature execution
    let worker_state = state.clone();
    thread::spawn(move || {
        while let Ok(msg) = worker_rx.recv() {
            match msg {
                WorkerMessage::ShiftToggle => {
                    if let Some(mut s) = safe_lock(&worker_state) {
                        s.toggle_shift();
                    }
                }
                WorkerMessage::NoFallDamage(options) => {
                    Worker::no_fall_damage(options);
                }
                WorkerMessage::HackingClickMtd {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                } => {
                    Worker::hacking_click_mtd(x, y, w, h, offset_y, options);
                }
                WorkerMessage::HackingJumpMtd {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                } => {
                    Worker::hacking_jump_mtd(x, y, w, h, offset_y, options);
                }
                WorkerMessage::HackingEscMtd {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                } => {
                    Worker::hacking_esc_mtd(x, y, w, h, offset_y, options);
                }
                WorkerMessage::TipsSkip { x, w, y, options } => {
                    Worker::tips_skip(x, w, y, options);
                }
                WorkerMessage::Restart { x, w, y, options } => {
                    Worker::restart(x, w, y, options);
                }
                WorkerMessage::FastLoadout(options) => {
                    Worker::fast_loadout(options);
                }
                WorkerMessage::HoldItemBug(options) => {
                    Worker::hold_item_bug(options);
                }
                WorkerMessage::GangstaGrip { digit, options } => {
                    Worker::gangsta_grip(digit, options);
                }

                WorkerMessage::QuickExit { x, y, options } => {
                    Worker::quick_exit(x, y, options);
                }
                WorkerMessage::DoubleClick(btn, options) => {
                    Worker::double_click(btn, options);
                }
            }
        }
    });

    let state_clone_hk = state.clone();
    thread::spawn(move || {
        let callback = move |event: Event| {
            // Gracefully shut down if requested
            if GLOBAL_STATE.rdev_shutdown.load(Ordering::SeqCst) {
                return None;
            }

            // If it's a mouse event, just let it pass through to the system
            if let EventType::ButtonRelease(_)
            | EventType::MouseMove { .. }
            | EventType::Wheel { .. } = event.event_type
            {
                return Some(event);
            }

            if let EventType::ButtonPress(b) = event.event_type
                && (b == rdev::Button::Left
                    || b == rdev::Button::Right
                    || b == rdev::Button::Unknown(4)
                    || b == rdev::Button::Unknown(5))
            {
                return Some(event);
            }

            // Check if game is focused before handling hotkeys
            if !is_game_focused() {
                return Some(event);
            }

            let matched_key = match event.event_type {
                EventType::KeyPress(k) => Some(BindKey::Keyboard(k)),
                EventType::ButtonPress(rdev::Button::Middle) => Some(BindKey::MouseMiddle),
                _ => None,
            };

            if let Some(key) = matched_key {
                let matched_feature = {
                    if let Ok(table) = BIND_TABLE.read() {
                        table.get(&key).copied()
                    } else {
                        None
                    }
                };

                if let Some(feature_id) = matched_feature {
                    if rdev_should_defer(key, feature_id) {
                        return Some(event);
                    }

                    let is_enabled =
                        GLOBAL_STATE.feature_enabled[feature_id as usize].load(Ordering::SeqCst);
                    if is_enabled {
                        // Handle toggle features immediately without locking State
                        if feature_id == FeatureId::ToggleAllMacros {
                            let _ = input_hotkey.toggle_all_macros_disabled();
                            return None;
                        }

                        if input_hotkey.are_all_macros_disabled() {
                            return Some(event);
                        }

                        if feature_id == FeatureId::AutoClicker {
                            let _ = input_hotkey.toggle_autoclicker();
                            return None;
                        }

                        if feature_id == FeatureId::Bhop {
                            let _ = input_hotkey.toggle_bhop();
                            return None;
                        }

                        if feature_id == FeatureId::KeepItemClicker {
                            let _ = input_hotkey.toggle_lmb_hold();
                            return None;
                        }

                        // For other features, minimal lock scope to copy needed data
                        let feature_action = {
                            let Some(s) = safe_lock(&state_clone_hk) else {
                                error!("Failed to lock state in hotkey callback");
                                return Some(event);
                            };

                            let x = s.x_offset;
                            let y = s.y_offset;
                            let w = s.width;
                            let h = s.height;
                            let tips_y = s.tips_skip_y_offset;
                            let restart_y = s.restart_y_offset;
                            let hack_y = s.hacking_y_offset;
                            let hack2_y = s.hacking2_y_offset;
                            let hack_esc_y = s.hacking_esc_y_offset;
                            let gun_digit = s.gun_tool_digit;
                            let double_click_btn = s.double_click_button;
                            let options = s.advanced_options;

                            match feature_id {
                                FeatureId::ShiftToggle => Some(WorkerMessage::ShiftToggle),
                                FeatureId::NoFallDamage => {
                                    Some(WorkerMessage::NoFallDamage(options))
                                }
                                FeatureId::HackingClickMtd => {
                                    Some(WorkerMessage::HackingClickMtd {
                                        x,
                                        y,
                                        w,
                                        h,
                                        offset_y: hack_y,
                                        options,
                                    })
                                }
                                FeatureId::HackingJumpMtd => Some(WorkerMessage::HackingJumpMtd {
                                    x,
                                    y,
                                    w,
                                    h,
                                    offset_y: hack2_y,
                                    options,
                                }),
                                FeatureId::HackingEscMtd => Some(WorkerMessage::HackingEscMtd {
                                    x,
                                    y,
                                    w,
                                    h,
                                    offset_y: hack_esc_y,
                                    options,
                                }),
                                FeatureId::TipsSkip => Some(WorkerMessage::TipsSkip {
                                    x,
                                    w,
                                    y: y + tips_y,
                                    options,
                                }),
                                FeatureId::Restart => Some(WorkerMessage::Restart {
                                    x,
                                    w,
                                    y: y + restart_y,
                                    options,
                                }),
                                FeatureId::FastLoadout => Some(WorkerMessage::FastLoadout(options)),
                                FeatureId::HoldItemBug => Some(WorkerMessage::HoldItemBug(options)),
                                FeatureId::GangstaGrip => Some(WorkerMessage::GangstaGrip {
                                    digit: gun_digit,
                                    options,
                                }),
                                FeatureId::QuickExit => {
                                    Some(WorkerMessage::QuickExit { x, y, options })
                                }
                                FeatureId::DoubleClick => {
                                    Some(WorkerMessage::DoubleClick(double_click_btn, options))
                                }
                                _ => None,
                            }
                        };

                        if let Some(action) = feature_action {
                            let _ = worker_tx_hk.send(action);
                            return None;
                        }
                    }
                }
            }

            Some(event)
        };

        if let Err(error) = grab(callback) {
            eprintln!("Error in hotkey listener: {:?}", error);
        }
    });
}
