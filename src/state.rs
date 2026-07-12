use crate::features::{
    BindKey, ConfigKey, DoubleClickButton, Feature, FeatureId, SerializableFeature,
};
use log::{error, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// global state
pub struct GlobalInputState {
    pub lmb_down: AtomicBool,
    pub space_down: AtomicBool,
    pub autoclicker_active: AtomicBool,
    pub bhop_active: AtomicBool,
    pub ctrl_down: AtomicBool,
    pub shift_down: AtomicBool,
    pub alt_down: AtomicBool,
    pub capslock_down: AtomicBool,
    pub mouse_hook_thread_id: AtomicU32,
    pub keyboard_hook_thread_id: AtomicU32,
    pub last_focus_check: AtomicU64,
    pub cached_focus_value: AtomicBool,
    pub rdev_shutdown: AtomicBool,
    pub lmb_hold_active: AtomicBool,
    pub click_debug_enabled: AtomicBool,
    pub all_macros_disabled: AtomicBool,
    pub trust_mode: AtomicBool,
    pub feature_enabled: [AtomicBool; 32],
    pub autoclicker_delay: AtomicU32,
    pub autoclicker_postmessage: AtomicBool,
    pub autoclicker_click_count: AtomicU32,
    pub autoclicker_mode_keyboard: AtomicBool,
    pub autoclicker_key_scancode: AtomicU32,
    pub keep_item_button_right: AtomicBool,
    pub bhop_tap_interval_ms: AtomicU64,
    pub poll_interval_ms: AtomicU64,
    pub focus_cache_ttl_ms: AtomicU64,
}

impl Default for GlobalInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalInputState {
    pub const fn new() -> Self {
        #[allow(clippy::declare_interior_mutable_const)]
        const ATOMIC_FALSE: AtomicBool = AtomicBool::new(false);
        Self {
            lmb_down: AtomicBool::new(false),
            space_down: AtomicBool::new(false),
            autoclicker_active: AtomicBool::new(false),
            bhop_active: AtomicBool::new(false),
            ctrl_down: AtomicBool::new(false),
            shift_down: AtomicBool::new(false),
            alt_down: AtomicBool::new(false),
            capslock_down: AtomicBool::new(false),
            mouse_hook_thread_id: AtomicU32::new(0),
            keyboard_hook_thread_id: AtomicU32::new(0),
            last_focus_check: AtomicU64::new(0),
            cached_focus_value: AtomicBool::new(false),
            rdev_shutdown: AtomicBool::new(false),
            lmb_hold_active: AtomicBool::new(false),
            click_debug_enabled: AtomicBool::new(false),
            all_macros_disabled: AtomicBool::new(false),
            trust_mode: AtomicBool::new(true),
            feature_enabled: [
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
                ATOMIC_FALSE,
            ],
            autoclicker_delay: AtomicU32::new(6),
            autoclicker_postmessage: AtomicBool::new(false),
            autoclicker_click_count: AtomicU32::new(1),
            autoclicker_mode_keyboard: AtomicBool::new(false),
            autoclicker_key_scancode: AtomicU32::new(0x12),
            keep_item_button_right: AtomicBool::new(false),
            bhop_tap_interval_ms: AtomicU64::new(3),
            poll_interval_ms: AtomicU64::new(1),
            focus_cache_ttl_ms: AtomicU64::new(100),
        }
    }
}

pub static GLOBAL_STATE: GlobalInputState = GlobalInputState::new();
pub static BIND_TABLE: std::sync::LazyLock<RwLock<HashMap<BindKey, Vec<FeatureId>>>> =
    std::sync::LazyLock::new(|| RwLock::new(HashMap::new()));

#[derive(Clone)]
pub struct InputState;

impl InputState {
    pub fn is_lmb_down(&self) -> bool {
        GLOBAL_STATE.lmb_down.load(Ordering::SeqCst)
    }

    #[allow(dead_code)]
    pub fn set_lmb_down(&self, down: bool) {
        GLOBAL_STATE.lmb_down.store(down, Ordering::SeqCst);
    }

    #[allow(dead_code)]
    pub fn set_space_down(&self, down: bool) {
        GLOBAL_STATE.space_down.store(down, Ordering::SeqCst);
    }

    pub fn is_space_down(&self) -> bool {
        GLOBAL_STATE.space_down.load(Ordering::SeqCst)
    }

    pub fn toggle_autoclicker(&self) -> bool {
        let current = GLOBAL_STATE.autoclicker_active.load(Ordering::SeqCst);
        GLOBAL_STATE
            .autoclicker_active
            .store(!current, Ordering::SeqCst);
        !current
    }

    pub fn is_autoclicker_active(&self) -> bool {
        GLOBAL_STATE.autoclicker_active.load(Ordering::SeqCst)
    }

    pub fn toggle_bhop(&self) -> bool {
        let current = GLOBAL_STATE.bhop_active.load(Ordering::SeqCst);
        GLOBAL_STATE.bhop_active.store(!current, Ordering::SeqCst);
        !current
    }

    pub fn is_bhop_active(&self) -> bool {
        GLOBAL_STATE.bhop_active.load(Ordering::SeqCst)
    }

    pub fn toggle_lmb_hold(&self) -> bool {
        let current = GLOBAL_STATE.lmb_hold_active.load(Ordering::SeqCst);
        GLOBAL_STATE
            .lmb_hold_active
            .store(!current, Ordering::SeqCst);
        !current
    }

    pub fn is_lmb_hold_active(&self) -> bool {
        GLOBAL_STATE.lmb_hold_active.load(Ordering::SeqCst)
    }

    pub fn set_lmb_hold_active(&self, active: bool) {
        GLOBAL_STATE.lmb_hold_active.store(active, Ordering::SeqCst);
    }

    #[allow(dead_code)]
    pub fn is_ctrl_down(&self) -> bool {
        GLOBAL_STATE.ctrl_down.load(Ordering::SeqCst)
    }

    pub fn is_shift_down(&self) -> bool {
        GLOBAL_STATE.shift_down.load(Ordering::SeqCst)
    }

    #[allow(dead_code)]
    pub fn is_alt_down(&self) -> bool {
        GLOBAL_STATE.alt_down.load(Ordering::SeqCst)
    }

    #[allow(dead_code)]
    pub fn is_capslock_down(&self) -> bool {
        GLOBAL_STATE.capslock_down.load(Ordering::SeqCst)
    }

    pub fn set_mouse_hook_thread_id(&self, id: u32) {
        GLOBAL_STATE
            .mouse_hook_thread_id
            .store(id, Ordering::SeqCst);
    }

    pub fn get_mouse_hook_thread_id(&self) -> u32 {
        GLOBAL_STATE.mouse_hook_thread_id.load(Ordering::SeqCst)
    }

    pub fn set_keyboard_hook_thread_id(&self, id: u32) {
        GLOBAL_STATE
            .keyboard_hook_thread_id
            .store(id, Ordering::SeqCst);
    }

    pub fn get_keyboard_hook_thread_id(&self) -> u32 {
        GLOBAL_STATE.keyboard_hook_thread_id.load(Ordering::SeqCst)
    }

    pub fn toggle_all_macros_disabled(&self) -> bool {
        let current = GLOBAL_STATE.all_macros_disabled.load(Ordering::SeqCst);
        GLOBAL_STATE
            .all_macros_disabled
            .store(!current, Ordering::SeqCst);
        !current
    }

    pub fn are_all_macros_disabled(&self) -> bool {
        GLOBAL_STATE.all_macros_disabled.load(Ordering::SeqCst)
    }
}

pub fn safe_lock<T>(mutex: &Arc<Mutex<T>>) -> Option<std::sync::MutexGuard<'_, T>> {
    match mutex.lock() {
        Ok(guard) => Some(guard),
        Err(poisoned) => {
            error!("Mutex poisoned, recovering with poisoned data");
            Some(poisoned.into_inner())
        }
    }
}

pub fn is_game_focused() -> bool {
    if !GLOBAL_STATE.trust_mode.load(Ordering::SeqCst) {
        return true;
    }
    let focus_cache_ttl_ms = GLOBAL_STATE.focus_cache_ttl_ms.load(Ordering::Relaxed);
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let last = GLOBAL_STATE.last_focus_check.load(Ordering::Relaxed);
    if now.saturating_sub(last) < focus_cache_ttl_ms {
        return GLOBAL_STATE.cached_focus_value.load(Ordering::Relaxed);
    }
    let result = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            false
        } else {
            let mut process_id = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut process_id));
            if process_id == 0 {
                false
            } else {
                let handle = OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                    false,
                    process_id,
                );
                if let Ok(h) = handle {
                    let mut buffer = [0u8; 260];
                    let len = K32GetModuleBaseNameA(h, None, &mut buffer);
                    if CloseHandle(h).is_err() {
                        warn!("CloseHandle failed in is_game_focused");
                    }
                    if len > 0 {
                        let name = std::str::from_utf8(&buffer[..len as usize]).unwrap_or("");
                        name.eq_ignore_ascii_case("OAR-Win64-Shipping.exe")
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
        }
    };
    GLOBAL_STATE
        .cached_focus_value
        .store(result, Ordering::Relaxed);
    GLOBAL_STATE.last_focus_check.store(now, Ordering::Relaxed);
    result
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum ClickMethod {
    #[default]
    SendInput,
    PostMessage,
}

impl std::fmt::Display for ClickMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClickMethod::SendInput => write!(f, "SendInput"),
            ClickMethod::PostMessage => write!(f, "PostMessage"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum AutoClickerMode {
    #[default]
    Mouse,
    Keyboard,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct AdvancedOptions {
    #[serde(default = "default_hacking_delay_ms")]
    pub hacking_delay_ms: u64,
    #[serde(default = "default_hacking_postmessage_count")]
    pub hacking_postmessage_count: u32,
    #[serde(default = "default_hacking_esc_double_tap_delay_ms")]
    pub hacking_esc_double_tap_delay_ms: u64,
    #[serde(default = "default_double_click_delay_ms")]
    pub double_click_delay_ms: u64,
    #[serde(default = "default_double_click_count")]
    pub double_click_count: u32,
    #[serde(default = "default_keep_item_button")]
    pub keep_item_button: DoubleClickButton,
    #[serde(default = "default_bhop_tap_interval_ms")]
    pub bhop_tap_interval_ms: u64,
    #[serde(default = "default_poll_interval_ms")]
    pub poll_interval_ms: u64,
    #[serde(default = "default_no_fall_damage_delay_ms")]
    pub no_fall_damage_delay_ms: u64,
    #[serde(default = "default_quick_exit_delay_ms")]
    pub quick_exit_delay_ms: u64,
    #[serde(default = "default_quick_exit_first_x")]
    pub quick_exit_first_x: i32,
    #[serde(default = "default_quick_exit_first_y")]
    pub quick_exit_first_y: i32,
    #[serde(default = "default_quick_exit_second_x")]
    pub quick_exit_second_x: i32,
    #[serde(default = "default_quick_exit_second_y")]
    pub quick_exit_second_y: i32,
    #[serde(default = "default_fast_loadout_wheel_delta")]
    pub fast_loadout_wheel_delta: i32,
    #[serde(default = "default_fast_loadout_click_pre_delay_ms")]
    pub fast_loadout_click_pre_delay_ms: u64,
    #[serde(default = "default_hold_item_tap_delay_ms")]
    pub hold_item_tap_delay_ms: u64,
    #[serde(default = "default_gangsta_grip_step_delay_ms")]
    pub gangsta_grip_step_delay_ms: u64,
    #[serde(default = "default_restart_key_delay_ms")]
    pub restart_key_delay_ms: u64,
    #[serde(default = "default_restart_settle_delay_ms")]
    pub restart_settle_delay_ms: u64,
    #[serde(default = "default_navigation_block_input")]
    pub navigation_block_input: bool,
    #[serde(default = "default_focus_cache_ttl_ms")]
    pub focus_cache_ttl_ms: u64,
}

impl Default for AdvancedOptions {
    fn default() -> Self {
        Self {
            hacking_delay_ms: default_hacking_delay_ms(),
            hacking_postmessage_count: default_hacking_postmessage_count(),
            hacking_esc_double_tap_delay_ms: default_hacking_esc_double_tap_delay_ms(),
            double_click_delay_ms: default_double_click_delay_ms(),
            double_click_count: default_double_click_count(),
            keep_item_button: default_keep_item_button(),
            bhop_tap_interval_ms: default_bhop_tap_interval_ms(),
            poll_interval_ms: default_poll_interval_ms(),
            no_fall_damage_delay_ms: default_no_fall_damage_delay_ms(),
            quick_exit_delay_ms: default_quick_exit_delay_ms(),
            quick_exit_first_x: default_quick_exit_first_x(),
            quick_exit_first_y: default_quick_exit_first_y(),
            quick_exit_second_x: default_quick_exit_second_x(),
            quick_exit_second_y: default_quick_exit_second_y(),
            fast_loadout_wheel_delta: default_fast_loadout_wheel_delta(),
            fast_loadout_click_pre_delay_ms: default_fast_loadout_click_pre_delay_ms(),
            hold_item_tap_delay_ms: default_hold_item_tap_delay_ms(),
            gangsta_grip_step_delay_ms: default_gangsta_grip_step_delay_ms(),
            restart_key_delay_ms: default_restart_key_delay_ms(),
            restart_settle_delay_ms: default_restart_settle_delay_ms(),
            navigation_block_input: default_navigation_block_input(),
            focus_cache_ttl_ms: default_focus_cache_ttl_ms(),
        }
    }
}

impl AdvancedOptions {
    fn clamp_to_ui_ranges(&mut self) {
        self.hacking_delay_ms = self.hacking_delay_ms.min(250);
        self.hacking_postmessage_count = self.hacking_postmessage_count.clamp(1, 500);
        self.hacking_esc_double_tap_delay_ms = self.hacking_esc_double_tap_delay_ms.min(250);
        self.double_click_delay_ms = self.double_click_delay_ms.min(500);
        self.double_click_count = self.double_click_count.clamp(2, 10);
        self.bhop_tap_interval_ms = self.bhop_tap_interval_ms.clamp(1, 100);
        self.poll_interval_ms = self.poll_interval_ms.clamp(1, 100);
        self.no_fall_damage_delay_ms = self.no_fall_damage_delay_ms.min(500);
        self.quick_exit_delay_ms = self.quick_exit_delay_ms.min(500);
        self.fast_loadout_wheel_delta = self.fast_loadout_wheel_delta.clamp(-960, 960);
        self.fast_loadout_click_pre_delay_ms = self.fast_loadout_click_pre_delay_ms.min(500);
        self.hold_item_tap_delay_ms = self.hold_item_tap_delay_ms.min(250);
        self.gangsta_grip_step_delay_ms = self.gangsta_grip_step_delay_ms.min(250);
        self.restart_key_delay_ms = self.restart_key_delay_ms.min(500);
        self.restart_settle_delay_ms = self.restart_settle_delay_ms.min(500);
        self.focus_cache_ttl_ms = self.focus_cache_ttl_ms.min(1_000);
    }
}

impl std::fmt::Display for AutoClickerMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AutoClickerMode::Mouse => write!(f, "Mouse"),
            AutoClickerMode::Keyboard => write!(f, "Keyboard"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum ThemePreset {
    #[default]
    Default,
    Lime,
    Gruvbox,
    Amber,
    Ice,
    #[serde(rename = "Czar", alias = "Tsar", alias = "tsar", alias = "czar")]
    Czar,
    Nord,
    Sakura,
    Forest,
    Midnight,
    Rose,
    Sunset,
    Ocean,
    Dracula,
    Monokai,
    Catppuccin,
    TokyoNight,
    OneDark,
    Solarized,
    GitHubDark,
    Synthwave,
    Material,
    Everforest,
    KanagawaWave,
    KanagawaDragon,
    RosePine,
    MidnightFrost,
    NightOwl,
    Iceberg,
    Custom,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 30] = [
        ThemePreset::Default,
        ThemePreset::Lime,
        ThemePreset::Gruvbox,
        ThemePreset::Amber,
        ThemePreset::Ice,
        ThemePreset::Czar,
        ThemePreset::Nord,
        ThemePreset::Sakura,
        ThemePreset::Forest,
        ThemePreset::Midnight,
        ThemePreset::Rose,
        ThemePreset::Sunset,
        ThemePreset::Ocean,
        ThemePreset::Dracula,
        ThemePreset::Monokai,
        ThemePreset::Catppuccin,
        ThemePreset::TokyoNight,
        ThemePreset::OneDark,
        ThemePreset::Solarized,
        ThemePreset::GitHubDark,
        ThemePreset::Synthwave,
        ThemePreset::Material,
        ThemePreset::Everforest,
        ThemePreset::KanagawaWave,
        ThemePreset::KanagawaDragon,
        ThemePreset::RosePine,
        ThemePreset::MidnightFrost,
        ThemePreset::NightOwl,
        ThemePreset::Iceberg,
        ThemePreset::Custom,
    ];
}

impl std::fmt::Display for ThemePreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThemePreset::Default => write!(f, "Default"),
            ThemePreset::Lime => write!(f, "Lime"),
            ThemePreset::Gruvbox => write!(f, "Gruvbox"),
            ThemePreset::Amber => write!(f, "Amber"),
            ThemePreset::Ice => write!(f, "Ice"),
            ThemePreset::Czar => write!(f, "Czar"),
            ThemePreset::Nord => write!(f, "Nord"),
            ThemePreset::Sakura => write!(f, "Sakura"),
            ThemePreset::Forest => write!(f, "Forest"),
            ThemePreset::Midnight => write!(f, "Midnight"),
            ThemePreset::Rose => write!(f, "Rose"),
            ThemePreset::Sunset => write!(f, "Sunset"),
            ThemePreset::Ocean => write!(f, "Ocean"),
            ThemePreset::Dracula => write!(f, "Dracula"),
            ThemePreset::Monokai => write!(f, "Monokai"),
            ThemePreset::Catppuccin => write!(f, "Catppuccin Mocha"),
            ThemePreset::TokyoNight => write!(f, "Tokyo Night"),
            ThemePreset::OneDark => write!(f, "One Dark"),
            ThemePreset::Solarized => write!(f, "Solarized"),
            ThemePreset::GitHubDark => write!(f, "GitHub Dark"),
            ThemePreset::Synthwave => write!(f, "Synthwave"),
            ThemePreset::Material => write!(f, "Material"),
            ThemePreset::Everforest => write!(f, "Everforest"),
            ThemePreset::KanagawaWave => write!(f, "Kanagawa Wave"),
            ThemePreset::KanagawaDragon => write!(f, "Kanagawa Dragon"),
            ThemePreset::RosePine => write!(f, "Rose Pine"),
            ThemePreset::MidnightFrost => write!(f, "Midnight Frost"),
            ThemePreset::NightOwl => write!(f, "Night Owl"),
            ThemePreset::Iceberg => write!(f, "Iceberg"),
            ThemePreset::Custom => write!(f, "Custom"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct ThemeConfig {
    #[serde(default)]
    pub preset: ThemePreset,
    #[serde(default = "default_theme_background")]
    pub custom_background: [u8; 3],
    #[serde(default = "default_theme_panel")]
    pub custom_panel: [u8; 3],
    #[serde(default = "default_theme_card")]
    pub custom_card: [u8; 3],
    #[serde(default = "default_theme_border")]
    pub custom_border: [u8; 3],
    #[serde(default = "default_theme_accent")]
    pub custom_accent: [u8; 3],
    #[serde(default = "default_theme_text")]
    pub custom_text: [u8; 3],
    #[serde(default = "default_theme_muted")]
    pub custom_muted: [u8; 3],
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            preset: ThemePreset::Default,
            custom_background: default_theme_background(),
            custom_panel: default_theme_panel(),
            custom_card: default_theme_card(),
            custom_border: default_theme_border(),
            custom_accent: default_theme_accent(),
            custom_text: default_theme_text(),
            custom_muted: default_theme_muted(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SerializableConfig {
    pub monitor_id: String,
    pub features: Vec<SerializableFeature>,
    pub auto_clicker_delay: u32,
    pub auto_clicker_method: ClickMethod,
    #[serde(default = "default_auto_clicker_click_count")]
    pub auto_clicker_click_count: u32,
    #[serde(default = "default_auto_clicker_mode")]
    pub auto_clicker_mode: AutoClickerMode,
    #[serde(default = "default_auto_clicker_key")]
    pub auto_clicker_key: ConfigKey,
    pub position_x: i32,
    pub position_y: i32,
    #[serde(default = "default_tips_skip_y")]
    pub tips_skip_y_offset: i32,
    #[serde(default = "default_restart_y")]
    pub restart_y_offset: i32,
    #[serde(default = "default_hacking_y")]
    pub hacking_y_offset: i32,
    #[serde(default = "default_hacking2_y")]
    pub hacking2_y_offset: i32,
    #[serde(default = "default_hacking_esc_y")]
    pub hacking_esc_y_offset: i32,
    #[serde(default = "default_gun_tool_digit")]
    pub gun_tool_digit: u32,
    #[serde(default = "default_double_click_button")]
    pub double_click_button: DoubleClickButton,
    #[serde(default = "default_trust_mode")]
    pub trust_mode: bool,
    #[serde(default)]
    pub allow_duplicate_binds: bool,
    #[serde(default)]
    pub advanced_options: AdvancedOptions,
    #[serde(default)]
    pub theme: ThemeConfig,
}

fn default_theme_background() -> [u8; 3] {
    [0x0d, 0x0d, 0x0d]
}
fn default_theme_panel() -> [u8; 3] {
    [0x18, 0x18, 0x18]
}
fn default_theme_card() -> [u8; 3] {
    [0x16, 0x16, 0x16]
}
fn default_theme_border() -> [u8; 3] {
    [0x2a, 0x2a, 0x2a]
}
fn default_theme_accent() -> [u8; 3] {
    [0xf0, 0xf0, 0xf0]
}
fn default_theme_text() -> [u8; 3] {
    [0xf0, 0xf0, 0xf0]
}
fn default_theme_muted() -> [u8; 3] {
    [0xa9, 0xa9, 0xa9]
}

fn default_trust_mode() -> bool {
    true
}
fn default_double_click_button() -> DoubleClickButton {
    DoubleClickButton::Left
}
fn default_keep_item_button() -> DoubleClickButton {
    DoubleClickButton::Left
}
fn default_tips_skip_y() -> i32 {
    830
}
fn default_restart_y() -> i32 {
    486
}
fn default_hacking_y() -> i32 {
    -140
}
fn default_hacking2_y() -> i32 {
    -140
}
fn default_hacking_esc_y() -> i32 {
    -140
}
fn default_auto_clicker_click_count() -> u32 {
    1
}
fn default_gun_tool_digit() -> u32 {
    1
}
fn default_auto_clicker_mode() -> AutoClickerMode {
    AutoClickerMode::Mouse
}
fn default_auto_clicker_key() -> ConfigKey {
    ConfigKey::KeyE
}
fn default_hacking_delay_ms() -> u64 {
    12
}
fn default_hacking_postmessage_count() -> u32 {
    100
}
fn default_hacking_esc_double_tap_delay_ms() -> u64 {
    1
}
fn default_double_click_delay_ms() -> u64 {
    20
}
fn default_double_click_count() -> u32 {
    2
}
fn default_bhop_tap_interval_ms() -> u64 {
    3
}
fn default_poll_interval_ms() -> u64 {
    1
}
fn default_no_fall_damage_delay_ms() -> u64 {
    7
}
fn default_quick_exit_delay_ms() -> u64 {
    15
}
fn default_quick_exit_first_x() -> i32 {
    722
}
fn default_quick_exit_first_y() -> i32 {
    731
}
fn default_quick_exit_second_x() -> i32 {
    719
}
fn default_quick_exit_second_y() -> i32 {
    546
}
fn default_fast_loadout_wheel_delta() -> i32 {
    120
}
fn default_fast_loadout_click_pre_delay_ms() -> u64 {
    2
}
fn default_hold_item_tap_delay_ms() -> u64 {
    1
}
fn default_gangsta_grip_step_delay_ms() -> u64 {
    0
}
fn default_restart_key_delay_ms() -> u64 {
    30
}
fn default_restart_settle_delay_ms() -> u64 {
    10
}
fn default_navigation_block_input() -> bool {
    true
}
fn default_focus_cache_ttl_ms() -> u64 {
    100
}

pub struct AppState {
    pub features: Vec<Feature>,
    pub monitor_id: String,
    pub x_offset: i32,
    pub y_offset: i32,
    pub width: i32,
    pub height: i32,
    pub shift_held: bool,
    pub auto_clicker_delay: u32,
    pub auto_clicker_method: ClickMethod,
    pub auto_clicker_click_count: u32,
    pub auto_clicker_mode: AutoClickerMode,
    pub auto_clicker_key: ConfigKey,
    pub position_x: i32,
    pub position_y: i32,
    pub tips_skip_y_offset: i32,
    pub restart_y_offset: i32,
    pub hacking_y_offset: i32,
    pub hacking2_y_offset: i32,
    pub hacking_esc_y_offset: i32,
    pub gun_tool_digit: u32,
    pub dev_mode: bool,
    pub presets: Vec<String>,
    pub selected_preset: String,
    pub preset_name_input: String,
    pub double_click_button: DoubleClickButton,
    pub trust_mode: bool,
    pub allow_duplicate_binds: bool,
    pub advanced_options: AdvancedOptions,
    pub theme: ThemeConfig,
}

pub fn get_config_path() -> std::path::PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(appdata)
        .join("nzconfig")
        .join("config.json")
}

pub fn get_presets_dir() -> std::path::PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(appdata)
        .join("nzconfig")
        .join("presets")
}

pub fn sanitize_preset_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn find_bind_owner(&self, key: BindKey, excluding: FeatureId) -> Option<FeatureId> {
        if self.allow_duplicate_binds {
            return None;
        }
        self.features
            .iter()
            .find(|f| f.id != excluding && f.bind_key == Some(key))
            .map(|f| f.id)
    }

    pub fn save_config_logged(&self) {
        if let Err(e) = self.save_config() {
            error!("Failed to save config: {}", e);
        }
    }

    pub fn save_config(&self) -> Result<(), Box<dyn std::error::Error>> {
        let config_path = get_config_path();
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let features: Vec<SerializableFeature> = self
            .features
            .iter()
            .map(|f| SerializableFeature {
                id: f.id,
                bind_key: f.bind_key.as_ref().map(|k| k.to_string()),
                enabled: f.enabled,
            })
            .collect();

        let config = SerializableConfig {
            monitor_id: self.monitor_id.clone(),
            features,
            auto_clicker_delay: self.auto_clicker_delay,
            auto_clicker_method: self.auto_clicker_method,
            auto_clicker_click_count: self.auto_clicker_click_count,
            auto_clicker_mode: self.auto_clicker_mode,
            auto_clicker_key: self.auto_clicker_key,
            position_x: self.position_x,
            position_y: self.position_y,
            tips_skip_y_offset: self.tips_skip_y_offset,
            restart_y_offset: self.restart_y_offset,
            hacking_y_offset: self.hacking_y_offset,
            hacking2_y_offset: self.hacking2_y_offset,
            hacking_esc_y_offset: self.hacking_esc_y_offset,
            gun_tool_digit: self.gun_tool_digit,
            double_click_button: self.double_click_button,
            trust_mode: self.trust_mode,
            allow_duplicate_binds: self.allow_duplicate_binds,
            advanced_options: self.advanced_options,
            theme: self.theme,
        };

        let json = serde_json::to_string_pretty(&config)?;
        std::fs::write(&config_path, json)?;
        self.synchronize_global_tables();
        Ok(())
    }

    pub fn load_config(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let config_path = get_config_path();
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !config_path.exists() {
            self.synchronize_global_tables();
            return Ok(());
        }
        let json = std::fs::read_to_string(&config_path)?;
        let config: SerializableConfig = serde_json::from_str(&json)?;
        self.monitor_id = config.monitor_id;
        for sf in config.features {
            if let Some(feature) = self.features.iter_mut().find(|f| f.id == sf.id) {
                feature.bind_key = sf.bind_key.as_deref().and_then(BindKey::from_string);
                feature.enabled = sf.enabled;
            }
        }
        self.auto_clicker_delay = config.auto_clicker_delay.clamp(
            crate::worker::AUTO_CLICKER_MIN_DELAY_MS,
            crate::worker::AUTO_CLICKER_MAX_DELAY_MS,
        );
        self.auto_clicker_method = config.auto_clicker_method;
        self.auto_clicker_click_count = config.auto_clicker_click_count.clamp(1, 20);
        self.auto_clicker_mode = config.auto_clicker_mode;
        self.auto_clicker_key = config.auto_clicker_key;
        self.position_x = config.position_x;
        self.position_y = config.position_y;
        self.tips_skip_y_offset = config.tips_skip_y_offset;
        self.restart_y_offset = config.restart_y_offset;
        self.hacking_y_offset = config.hacking_y_offset;
        self.hacking2_y_offset = config.hacking2_y_offset;
        self.hacking_esc_y_offset = config.hacking_esc_y_offset;
        self.gun_tool_digit = config.gun_tool_digit.clamp(1, 3);
        self.double_click_button = config.double_click_button;
        self.trust_mode = config.trust_mode;
        self.allow_duplicate_binds = config.allow_duplicate_binds;
        self.advanced_options = config.advanced_options;
        self.advanced_options.clamp_to_ui_ranges();
        self.theme = config.theme;
        GLOBAL_STATE
            .trust_mode
            .store(self.trust_mode, Ordering::SeqCst);
        self.synchronize_global_tables();
        Ok(())
    }

    pub fn refresh_presets(&mut self) {
        let presets_dir = get_presets_dir();
        let mut list = Vec::new();
        let _ = std::fs::create_dir_all(&presets_dir);
        if let Ok(entries) = std::fs::read_dir(&presets_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().is_some_and(|ext| ext == "json")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && let Some(clean_name) = sanitize_preset_name(stem)
                {
                    if clean_name != stem {
                        let new_path = path.with_file_name(format!("{}.json", clean_name));
                        let _ = std::fs::rename(&path, &new_path);
                        list.push(clean_name);
                    } else {
                        list.push(stem.to_string());
                    }
                }
            }
        }
        list.sort_by_key(|a| a.to_lowercase());
        self.presets = list;
    }

    pub fn save_preset(&self, name: &str) -> Result<String, Box<dyn std::error::Error>> {
        let clean_name = sanitize_preset_name(name).ok_or("Invalid preset name")?;
        let presets_dir = get_presets_dir();
        std::fs::create_dir_all(&presets_dir)?;
        let path = presets_dir.join(format!("{}.json", clean_name));
        let features: Vec<SerializableFeature> = self
            .features
            .iter()
            .map(|f| SerializableFeature {
                id: f.id,
                bind_key: f.bind_key.as_ref().map(|k| k.to_string()),
                enabled: f.enabled,
            })
            .collect();

        let config = SerializableConfig {
            monitor_id: self.monitor_id.clone(),
            features,
            auto_clicker_delay: self.auto_clicker_delay,
            auto_clicker_method: self.auto_clicker_method,
            auto_clicker_click_count: self.auto_clicker_click_count,
            auto_clicker_mode: self.auto_clicker_mode,
            auto_clicker_key: self.auto_clicker_key,
            position_x: self.position_x,
            position_y: self.position_y,
            tips_skip_y_offset: self.tips_skip_y_offset,
            restart_y_offset: self.restart_y_offset,
            hacking_y_offset: self.hacking_y_offset,
            hacking2_y_offset: self.hacking2_y_offset,
            hacking_esc_y_offset: self.hacking_esc_y_offset,
            gun_tool_digit: self.gun_tool_digit,
            double_click_button: self.double_click_button,
            trust_mode: self.trust_mode,
            allow_duplicate_binds: self.allow_duplicate_binds,
            advanced_options: self.advanced_options,
            theme: self.theme,
        };

        let json = serde_json::to_string_pretty(&config)?;
        std::fs::write(&path, json)?;
        Ok(clean_name)
    }

    pub fn load_preset(&mut self, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let clean_name = sanitize_preset_name(name).ok_or("Invalid preset name")?;
        let presets_dir = get_presets_dir();
        let path = presets_dir.join(format!("{}.json", clean_name));
        if !path.exists() {
            return Err("Preset file does not exist".into());
        }
        let json = std::fs::read_to_string(&path)?;
        let config: SerializableConfig = serde_json::from_str(&json)?;
        self.monitor_id = config.monitor_id;
        for sf in config.features {
            if let Some(feature) = self.features.iter_mut().find(|f| f.id == sf.id) {
                feature.bind_key = sf.bind_key.as_deref().and_then(BindKey::from_string);
                feature.enabled = sf.enabled;
            }
        }
        self.auto_clicker_delay = config.auto_clicker_delay.clamp(
            crate::worker::AUTO_CLICKER_MIN_DELAY_MS,
            crate::worker::AUTO_CLICKER_MAX_DELAY_MS,
        );
        self.auto_clicker_method = config.auto_clicker_method;
        self.auto_clicker_click_count = config.auto_clicker_click_count.clamp(1, 20);
        self.auto_clicker_mode = config.auto_clicker_mode;
        self.auto_clicker_key = config.auto_clicker_key;
        self.position_x = config.position_x;
        self.position_y = config.position_y;
        self.tips_skip_y_offset = config.tips_skip_y_offset;
        self.restart_y_offset = config.restart_y_offset;
        self.hacking_y_offset = config.hacking_y_offset;
        self.hacking2_y_offset = config.hacking2_y_offset;
        self.hacking_esc_y_offset = config.hacking_esc_y_offset;
        self.gun_tool_digit = config.gun_tool_digit.clamp(1, 3);
        self.double_click_button = config.double_click_button;
        self.trust_mode = config.trust_mode;
        self.allow_duplicate_binds = config.allow_duplicate_binds;
        self.advanced_options = config.advanced_options;
        self.advanced_options.clamp_to_ui_ranges();
        self.theme = config.theme;
        GLOBAL_STATE
            .trust_mode
            .store(self.trust_mode, Ordering::SeqCst);
        let _ = self.save_config();
        Ok(())
    }

    pub fn delete_preset(&mut self, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let clean_name = sanitize_preset_name(name).ok_or("Invalid preset name")?;
        let presets_dir = get_presets_dir();
        let path = presets_dir.join(format!("{}.json", clean_name));
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    pub fn new() -> Self {
        let mut state = Self {
            features: vec![
                // -- Hacking Device --
                Feature {
                    id: FeatureId::HackingClickMtd,
                    name: "Click mtd".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::HackingJumpMtd,
                    name: "Jump mtd".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::HackingEscMtd,
                    name: "Esc mtd".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                // -- Menu / Navigation --
                Feature {
                    id: FeatureId::TipsSkip,
                    name: "Tips Skip".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::Restart,
                    name: "Restart".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::QuickExit,
                    name: "Quick Exit".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                // -- Clicking & Item Macros --
                Feature {
                    id: FeatureId::AutoClicker,
                    name: "Auto Clicker".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::DoubleClick,
                    name: "Double Click".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::KeepItemClicker,
                    name: "Keep Item Clicker".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::HoldItemBug,
                    name: "Hold Item Bug".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::FastLoadout,
                    name: "Fast Loadout".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                // -- Movement & Combat --
                Feature {
                    id: FeatureId::Bhop,
                    name: "Bhop".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::NoFallDamage,
                    name: "No Fall Damage".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::ShiftToggle,
                    name: "Shift Toggle".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::GangstaGrip,
                    name: "Gangsta Grip".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                // -- System --
                Feature {
                    id: FeatureId::ToggleAllMacros,
                    name: "Toggle All Macros".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
            ],
            monitor_id: String::new(),
            x_offset: 0,
            y_offset: 0,
            width: 0,
            height: 0,
            shift_held: false,
            auto_clicker_delay: 0,
            auto_clicker_method: ClickMethod::default(),
            auto_clicker_click_count: 0,
            auto_clicker_mode: AutoClickerMode::default(),
            auto_clicker_key: ConfigKey::KeyE,
            position_x: 0,
            position_y: 0,
            tips_skip_y_offset: 0,
            restart_y_offset: 0,
            hacking_y_offset: 0,
            hacking2_y_offset: 0,
            hacking_esc_y_offset: 0,
            gun_tool_digit: 0,
            dev_mode: false,
            presets: Vec::new(),
            selected_preset: String::new(),
            preset_name_input: String::new(),
            double_click_button: DoubleClickButton::Left,
            trust_mode: true,
            allow_duplicate_binds: false,
            advanced_options: AdvancedOptions::default(),
            theme: ThemeConfig::default(),
        };
        state.reset_to_defaults();
        if let Err(e) = state.load_config() {
            eprintln!("Failed to load config: {}", e);
        }
        state
    }

    pub fn update_screen_position(&mut self) {
        let mon_id: i32 = self.monitor_id.parse().unwrap_or(1);
        unsafe {
            let mut monitors: Vec<windows::Win32::Graphics::Gdi::MONITORINFO> = Vec::new();
            unsafe extern "system" fn enum_monitor_callback(
                h_monitor: windows::Win32::Graphics::Gdi::HMONITOR,
                _: windows::Win32::Graphics::Gdi::HDC,
                _: *mut windows::Win32::Foundation::RECT,
                dw_data: windows::Win32::Foundation::LPARAM,
            ) -> windows::Win32::Foundation::BOOL {
                unsafe {
                    let monitors =
                        &mut *(dw_data.0 as *mut Vec<windows::Win32::Graphics::Gdi::MONITORINFO>);
                    let mut info = windows::Win32::Graphics::Gdi::MONITORINFO {
                        cbSize: std::mem::size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>()
                            as u32,
                        ..Default::default()
                    };
                    if windows::Win32::Graphics::Gdi::GetMonitorInfoW(h_monitor, &mut info)
                        .as_bool()
                    {
                        monitors.push(info);
                    }
                    windows::Win32::Foundation::TRUE
                }
            }
            let _ = windows::Win32::Graphics::Gdi::EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitor_callback),
                windows::Win32::Foundation::LPARAM(
                    &mut monitors as *mut Vec<windows::Win32::Graphics::Gdi::MONITORINFO> as isize,
                ),
            );
            if let Some(mon) = monitors.get((mon_id - 1).max(0) as usize) {
                self.x_offset = mon.rcMonitor.left;
                self.y_offset = mon.rcMonitor.top;
                self.width = mon.rcMonitor.right - mon.rcMonitor.left;
                self.height = mon.rcMonitor.bottom - mon.rcMonitor.top;
            }
        }
    }

    pub fn toggle_shift(&mut self) {
        self.shift_held = !self.shift_held;
        crate::worker::send_key_state(0x2A, self.shift_held);
    }

    pub fn release_shift(&mut self) {
        if self.shift_held {
            self.shift_held = false;
            crate::worker::send_key_state(0x2A, false);
        }
    }

    pub fn reset_to_defaults(&mut self) {
        self.auto_clicker_delay = 6;
        self.auto_clicker_method = ClickMethod::default();
        self.auto_clicker_click_count = 1;
        self.auto_clicker_mode = AutoClickerMode::default();
        self.auto_clicker_key = ConfigKey::KeyE;
        self.position_x = 0;
        self.position_y = 0;
        self.tips_skip_y_offset = 830;
        self.restart_y_offset = 486;
        self.hacking_y_offset = -140;
        self.hacking2_y_offset = -140;
        self.hacking_esc_y_offset = -140;
        self.gun_tool_digit = 1;
        self.dev_mode = false;
        self.selected_preset = String::new();
        self.preset_name_input = String::new();
        self.monitor_id = "1".to_string();
        self.double_click_button = DoubleClickButton::Left;
        self.trust_mode = true;
        self.allow_duplicate_binds = false;
        self.advanced_options = AdvancedOptions::default();
        self.theme = ThemeConfig::default();
        GLOBAL_STATE.trust_mode.store(true, Ordering::SeqCst);
        self.update_screen_position();
        self.refresh_presets();
        self.synchronize_global_tables();
    }

    pub fn synchronize_global_tables(&self) {
        for feature in &self.features {
            let id = feature.id as usize;
            if id < 32 {
                GLOBAL_STATE.feature_enabled[id].store(feature.enabled, Ordering::SeqCst);
            }
        }

        if let Ok(mut table) = BIND_TABLE.write() {
            table.clear();
            for feature in &self.features {
                if let Some(key) = feature.bind_key {
                    table.entry(key).or_default().push(feature.id);
                }
            }
        }

        crate::hooks::set_mouse_bindings(
            self.features
                .iter()
                .any(|feature| feature.bind_key == Some(BindKey::Mouse4) && feature.enabled),
            self.features
                .iter()
                .any(|feature| feature.bind_key == Some(BindKey::Mouse5) && feature.enabled),
        );

        GLOBAL_STATE
            .autoclicker_delay
            .store(self.auto_clicker_delay, Ordering::SeqCst);
        GLOBAL_STATE.autoclicker_postmessage.store(
            matches!(self.auto_clicker_method, ClickMethod::PostMessage),
            Ordering::SeqCst,
        );
        GLOBAL_STATE
            .autoclicker_click_count
            .store(self.auto_clicker_click_count, Ordering::SeqCst);
        GLOBAL_STATE.autoclicker_mode_keyboard.store(
            matches!(self.auto_clicker_mode, AutoClickerMode::Keyboard),
            Ordering::SeqCst,
        );

        let rdev_k = self.auto_clicker_key.to_rdev();
        let scancode = crate::worker::rdev_key_to_scancode(rdev_k).unwrap_or(0x12);
        GLOBAL_STATE
            .autoclicker_key_scancode
            .store(scancode as u32, Ordering::SeqCst);
        GLOBAL_STATE.keep_item_button_right.store(
            matches!(
                self.advanced_options.keep_item_button,
                DoubleClickButton::Right
            ),
            Ordering::SeqCst,
        );
        GLOBAL_STATE.bhop_tap_interval_ms.store(
            self.advanced_options.bhop_tap_interval_ms.max(1),
            Ordering::SeqCst,
        );
        GLOBAL_STATE.poll_interval_ms.store(
            self.advanced_options.poll_interval_ms.max(1),
            Ordering::SeqCst,
        );
        GLOBAL_STATE
            .focus_cache_ttl_ms
            .store(self.advanced_options.focus_cache_ttl_ms, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::AdvancedOptions;

    #[test]
    fn loaded_options_are_limited_to_ui_ranges() {
        let mut options = AdvancedOptions {
            hacking_postmessage_count: u32::MAX,
            double_click_count: 0,
            bhop_tap_interval_ms: 0,
            poll_interval_ms: u64::MAX,
            fast_loadout_wheel_delta: i32::MAX,
            ..AdvancedOptions::default()
        };

        options.clamp_to_ui_ranges();

        assert_eq!(options.hacking_postmessage_count, 500);
        assert_eq!(options.double_click_count, 2);
        assert_eq!(options.bhop_tap_interval_ms, 1);
        assert_eq!(options.poll_interval_ms, 100);
        assert_eq!(options.fast_loadout_wheel_delta, 960);
    }
}
