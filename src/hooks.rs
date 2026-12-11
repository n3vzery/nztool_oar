use crate::features::{BindKey, DoubleClickButton, FeatureId};
use crate::state::{
    AdvancedOptions, AppState, BIND_TABLE, GLOBAL_STATE, InputState, is_game_focused, safe_lock,
};
use crate::worker::{Worker, WorkerMessage};
use log::{error, info};
use rdev::{Event, EventType, Key, grab};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
struct FeatureSnapshot {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    tips_y: i32,
    restart_y: i32,
    hack_y: i32,
    hack2_y: i32,
    hack_esc_y: i32,
    gun_digit: u32,
    double_click_btn: DoubleClickButton,
    options: AdvancedOptions,
}

impl FeatureSnapshot {
    fn from_state(s: &AppState) -> Self {
        Self {
            x: s.x_offset,
            y: s.y_offset,
            w: s.width,
            h: s.height,
            tips_y: s.tips_skip_y_offset,
            restart_y: s.restart_y_offset,
            hack_y: s.hacking_y_offset,
            hack2_y: s.hacking2_y_offset,
            hack_esc_y: s.hacking_esc_y_offset,
            gun_digit: s.gun_tool_digit,
            double_click_btn: s.double_click_button,
            options: s.advanced_options,
        }
    }
}

fn bound_feature_ids(key: &BindKey) -> Vec<FeatureId> {
    BIND_TABLE
        .read()
        .ok()
        .and_then(|table| table.get(key).cloned())
        .unwrap_or_default()
}

fn is_feature_enabled(feature_id: FeatureId) -> bool {
    GLOBAL_STATE.feature_enabled[feature_id as usize].load(Ordering::SeqCst)
}

fn worker_message_for(feature_id: FeatureId, snap: &FeatureSnapshot) -> Option<WorkerMessage> {
    match feature_id {
        FeatureId::ShiftToggle => Some(WorkerMessage::ShiftToggle),
        FeatureId::NoFallDamage => Some(WorkerMessage::NoFallDamage(snap.options)),
        FeatureId::HackingClickMtd => Some(WorkerMessage::HackingClickMtd {
            x: snap.x,
            y: snap.y,
            w: snap.w,
            h: snap.h,
            offset_y: snap.hack_y,
            options: snap.options,
        }),
        FeatureId::HackingJumpMtd => Some(WorkerMessage::HackingJumpMtd {
            x: snap.x,
            y: snap.y,
            w: snap.w,
            h: snap.h,
            offset_y: snap.hack2_y,
            options: snap.options,
        }),
        FeatureId::HackingEscMtd => Some(WorkerMessage::HackingEscMtd {
            x: snap.x,
            y: snap.y,
            w: snap.w,
            h: snap.h,
            offset_y: snap.hack_esc_y,
            options: snap.options,
        }),
        FeatureId::HackingRmbEscMtd => Some(WorkerMessage::HackingRmbEscMtd {
            x: snap.x,
            y: snap.y,
            w: snap.w,
            h: snap.h,
            offset_y: snap.hack_esc_y,
            options: snap.options,
        }),
        FeatureId::AutoHacking => Some(WorkerMessage::AutoHacking {
            x: snap.x,
            y: snap.y,
            w: snap.w,
            h: snap.h,
            offset_y: snap.hack_esc_y,
            options: snap.options,
        }),
        FeatureId::TipsSkip => Some(WorkerMessage::TipsSkip {
            x: snap.x,
            w: snap.w,
            y: snap.y + snap.tips_y,
            options: snap.options,
        }),
        FeatureId::Restart | FeatureId::AutoRestart => Some(WorkerMessage::Restart {
            x: snap.x,
            w: snap.w,
            y: snap.y + snap.restart_y,
            options: snap.options,
        }),
        FeatureId::FastLoadout => Some(WorkerMessage::FastLoadout(snap.options)),
        FeatureId::HoldItemBug => Some(WorkerMessage::HoldItemBug(snap.options)),
        FeatureId::SaveItem => Some(WorkerMessage::SaveItem(snap.options)),
        FeatureId::GangstaGrip => Some(WorkerMessage::GangstaGrip {
            digit: snap.gun_digit,
            options: snap.options,
        }),
        FeatureId::QuickExit => Some(WorkerMessage::QuickExit {
            x: snap.x,
            y: snap.y,
            options: snap.options,
        }),
        FeatureId::DoubleClick => Some(WorkerMessage::DoubleClick(
            snap.double_click_btn,
            snap.options,
        )),
        _ => None,
    }
}

/// Activates one feature. Returns true if the input event should be consumed.
fn activate_feature(
    feature_id: FeatureId,
    input: &InputState,
    tx: &mpsc::Sender<WorkerMessage>,
    snap: &FeatureSnapshot,
) -> bool {
    if !is_feature_enabled(feature_id) {
        return false;
    }

    if feature_id == FeatureId::ToggleAllMacros {
        let _ = input.toggle_all_macros_disabled();
        return true;
    }

    if input.are_all_macros_disabled() {
        return false;
    }

    if feature_id == FeatureId::AutoClicker {
        let _ = input.toggle_autoclicker();
        return true;
    }

    if feature_id == FeatureId::Bhop {
        let _ = input.toggle_bhop();
        return true;
    }

    if feature_id == FeatureId::KeepItemClicker {
        let _ = input.toggle_lmb_hold();
        return true;
    }

    if let Some(msg) = worker_message_for(feature_id, snap) {
        let _ = tx.send(msg);
        return true;
    }

    false
}

fn activate_bound_features(
    bind_key: BindKey,
    input: &InputState,
    tx: &mpsc::Sender<WorkerMessage>,
    snap: &FeatureSnapshot,
) -> bool {
    let mut consumed = false;
    for feature_id in bound_feature_ids(&bind_key) {
        if activate_feature(feature_id, input, tx, snap) {
            consumed = true;
        }
    }
    consumed
}

// globals for mouse hook to dispatch xbutton events
pub static MOUSE_HOOK_TX: OnceLock<mpsc::Sender<WorkerMessage>> = OnceLock::new();
pub static MOUSE_HOOK_STATE: OnceLock<Arc<Mutex<AppState>>> = OnceLock::new();
pub static MOUSE_HOOK_INPUT: OnceLock<InputState> = OnceLock::new();
static MOUSE4_BINDING_ENABLED: AtomicBool = AtomicBool::new(false);
static MOUSE5_BINDING_ENABLED: AtomicBool = AtomicBool::new(false);
pub static MOUSE_BIND_TX: OnceLock<mpsc::SyncSender<BindKey>> = OnceLock::new();

pub fn set_mouse_bindings(mouse4_enabled: bool, mouse5_enabled: bool) {
    MOUSE4_BINDING_ENABLED.store(mouse4_enabled, Ordering::Release);
    MOUSE5_BINDING_ENABLED.store(mouse5_enabled, Ordering::Release);
}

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
                    // Save Item one-shot guard: swallow the physical finger
                    // release once, so letting go of a held LMB does not
                    // reach the game (the item would drop). Synthetic
                    // (injected) releases always pass through.
                    if GLOBAL_STATE.save_item_guard.swap(false, Ordering::SeqCst) {
                        return LRESULT(1);
                    }
                } else if w_param.0 as u32 == 0x020B || w_param.0 as u32 == 0x020C {
                    // WM_XBUTTONDOWN (0x020B) / WM_XBUTTONUP (0x020C) - side mouse buttons
                    let xbutton = (ms_ll.mouseData >> 16) as u16;
                    let (bind_key, is_bound) = if xbutton == 1 {
                        (
                            BindKey::Mouse4,
                            MOUSE4_BINDING_ENABLED.load(Ordering::Acquire),
                        )
                    } else {
                        (
                            BindKey::Mouse5,
                            MOUSE5_BINDING_ENABLED.load(Ordering::Acquire),
                        )
                    };

                    if is_bound && GLOBAL_STATE.cached_focus_value.load(Ordering::Acquire) {
                        if w_param.0 as u32 == 0x020B
                            && let Some(tx) = MOUSE_BIND_TX.get()
                        {
                            // A full queue drops bursts instead of delaying the Windows hook.
                            let _ = tx.try_send(bind_key);
                        }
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

    let snap = {
        let Some(s) = safe_lock(state) else {
            return;
        };
        FeatureSnapshot::from_state(&s)
    };

    let _ = activate_bound_features(bind_key, input, tx, &snap);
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

                // VK_ESCAPE = 0x1B. Pause: no signal handling, timer runs through pause (spec).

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

/// Poll rate while a macro can actually act; honors the user setting.
fn active_poll_interval() -> Duration {
    Duration::from_millis(GLOBAL_STATE.poll_interval_ms.load(Ordering::SeqCst).max(1))
}

/// Poll rate while no macro can act: enough for a quick focus/enable response,
/// but only 20 wake-ups per second instead of one per millisecond.
fn idle_poll_interval() -> Duration {
    Duration::from_millis(50)
}

pub fn start_hotkey_listener(state: Arc<Mutex<AppState>>, input_state: InputState) {
    let input_mouse = input_state.clone();
    let input_keyboard = input_state.clone();
    let input_bhop = input_state.clone();
    let input_ac = input_state.clone();
    let input_hotkey = input_state.clone();
    let input_mod_poll = input_state.clone();

    let (worker_tx, worker_rx) = mpsc::channel::<WorkerMessage>();
    let (mouse_bind_tx, mouse_bind_rx) = mpsc::sync_channel::<BindKey>(32);
    let worker_tx_mod = worker_tx.clone();
    let worker_tx_hk = worker_tx.clone();

    let _ = MOUSE_HOOK_TX.set(worker_tx.clone());
    let _ = MOUSE_HOOK_STATE.set(state.clone());
    let _ = MOUSE_HOOK_INPUT.set(input_state.clone());
    let _ = MOUSE_BIND_TX.set(mouse_bind_tx);

    thread::spawn(move || {
        while let Ok(bind_key) = mouse_bind_rx.recv() {
            handle_mouse_bind(bind_key);
        }
    });

    // WH_MOUSE_LL requires a dedicated thread with an active GetMessageW loop
    thread::spawn(move || unsafe {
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
            if GLOBAL_STATE.rdev_shutdown.load(Ordering::SeqCst) {
                break;
            }

            match GetMessageW(&mut msg, HWND::default(), 0, 0) {
                BOOL(0) => break,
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
    });

    // low-level keyboard hook requires a message pump as well
    thread::spawn(move || {
        unsafe {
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
            let active = bhop_enabled && !all_disabled && is_game_focused();

            if active {
                if input_bhop.is_space_down() {
                    crate::worker::send_key_tap(0x39); // Space key
                    let tap_interval = GLOBAL_STATE
                        .bhop_tap_interval_ms
                        .load(Ordering::SeqCst)
                        .max(1);
                    thread::sleep(Duration::from_millis(tap_interval));
                } else {
                    thread::sleep(active_poll_interval());
                }
            } else {
                thread::sleep(idle_poll_interval());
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

            let active = !all_disabled && is_game_focused();
            if active && shift_down && !prev_shift {
                let is_shift_toggle_bound_and_enabled =
                    [Key::ShiftLeft, Key::ShiftRight].iter().any(|&shift_key| {
                        bound_feature_ids(&BindKey::Keyboard(shift_key))
                            .iter()
                            .any(|&feature_id| {
                                feature_id == FeatureId::ShiftToggle
                                    && is_feature_enabled(feature_id)
                            })
                    });
                if is_shift_toggle_bound_and_enabled {
                    let _ = worker_tx_mod.send(WorkerMessage::ShiftToggle);
                }
            }

            prev_shift = shift_down;
            thread::sleep(if active {
                active_poll_interval()
            } else {
                idle_poll_interval()
            });
        }
    });

    thread::spawn(move || {
        loop {
            let enabled = GLOBAL_STATE.feature_enabled[FeatureId::AutoClicker as usize]
                .load(Ordering::SeqCst);
            let active = input_ac.is_autoclicker_active();
            let all_disabled = input_ac.are_all_macros_disabled();
            let active = active && enabled && !all_disabled && is_game_focused();

            if active {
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
                        // Delay 0 used to busy-spin on `yield_now()`: one core at
                        // 100% plus a SendInput flood (tens of thousands of
                        // clicks/sec) that lagged the whole PC. Floor at 1ms:
                        // still ~1000 clicks/sec max, but yields the CPU.
                        thread::sleep(Duration::from_millis(1));
                    }
                } else {
                    thread::sleep(active_poll_interval());
                }
            } else {
                thread::sleep(idle_poll_interval());
            }
        }
    });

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
                let button_changed = was_active_and_focused && held_button != hold_button;
                if button_changed {
                    crate::worker::send_mouse_hold(held_button, false);
                }
                // Send DOWN every iteration: the game picks up items on
                // a fresh press edge, so continuous re-pressing is what
                // grabs items while sprinting. Never sending UP keeps the
                // hold active (nothing drops). The sleep interval equals
                // keep_item_repress_ms (default 5ms = 200 presses/sec):
                // reliable like v2.5.0 (1000/sec) but far less SendInput
                // traffic.
                crate::worker::send_mouse_hold(hold_button, true);
                held_button = hold_button;
                was_active_and_focused = true;
                let repress_ms = GLOBAL_STATE
                    .keep_item_repress_ms
                    .load(Ordering::SeqCst)
                    .max(2);
                thread::sleep(Duration::from_millis(repress_ms));
            } else {
                if was_active_and_focused {
                    crate::worker::send_mouse_hold(held_button, false);
                    was_active_and_focused = false;
                }
                thread::sleep(idle_poll_interval());
            }
        }
    });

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
                WorkerMessage::HackingRmbEscMtd {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                } => {
                    Worker::hacking_rmb_esc_mtd(x, y, w, h, offset_y, options);
                }
                WorkerMessage::AutoHacking {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                } => {
                    Worker::auto_hacking(x, y, w, h, offset_y, options);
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
                WorkerMessage::SaveItem(options) => {
                    Worker::save_item(options);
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
            if GLOBAL_STATE.rdev_shutdown.load(Ordering::SeqCst) {
                return None;
            }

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

            if !is_game_focused() {
                return Some(event);
            }

            let matched_key = match event.event_type {
                EventType::KeyPress(k) => Some(BindKey::Keyboard(k)),
                EventType::ButtonPress(rdev::Button::Middle) => Some(BindKey::MouseMiddle),
                _ => None,
            };

            if let Some(key) = matched_key {
                let feature_ids = bound_feature_ids(&key);
                if !feature_ids.is_empty()
                    && feature_ids
                        .iter()
                        .any(|&feature_id| rdev_should_defer(key, feature_id))
                {
                    return Some(event);
                }

                if feature_ids.iter().any(|&id| is_feature_enabled(id)) {
                    let snap = {
                        let Some(s) = safe_lock(&state_clone_hk) else {
                            error!("Failed to lock state in hotkey callback");
                            return Some(event);
                        };
                        FeatureSnapshot::from_state(&s)
                    };

                    if activate_bound_features(key, &input_hotkey, &worker_tx_hk, &snap) {
                        return None;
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
