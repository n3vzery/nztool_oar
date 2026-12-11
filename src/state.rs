use crate::channel::Mirror;
use crate::features::{
    BindKey, ConfigKey, DoubleClickButton, Feature, FeatureId, SerializableFeature,
};
use crate::license::{MachineId, Role};
use crate::preset_code::PresetCodeV1;
use log::{error, info, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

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
    pub save_item_guard: AtomicBool,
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
    pub keep_item_repress_ms: AtomicU64,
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
            save_item_guard: AtomicBool::new(false),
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
            keep_item_repress_ms: AtomicU64::new(5),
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
    #[serde(default = "default_keep_item_repress_ms")]
    pub keep_item_repress_ms: u64,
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
    #[serde(default = "default_save_item_step_delay_ms")]
    pub save_item_step_delay_ms: u64,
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
    #[serde(default = "default_auto_hack_settle_delay_ms")]
    pub auto_hack_settle_delay_ms: u64,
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
            keep_item_repress_ms: default_keep_item_repress_ms(),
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
            save_item_step_delay_ms: default_save_item_step_delay_ms(),
            gangsta_grip_step_delay_ms: default_gangsta_grip_step_delay_ms(),
            restart_key_delay_ms: default_restart_key_delay_ms(),
            restart_settle_delay_ms: default_restart_settle_delay_ms(),
            navigation_block_input: default_navigation_block_input(),
            focus_cache_ttl_ms: default_focus_cache_ttl_ms(),
            auto_hack_settle_delay_ms: default_auto_hack_settle_delay_ms(),
        }
    }
}

impl AdvancedOptions {
    /// Clamp values to the ranges the UI can display. This deliberately does
    /// not apply the legacy keep-item migration: saved presets and imported
    /// codes must retain their chosen 50 ms value.
    fn clamp_to_ui_ranges(&mut self) {
        self.hacking_delay_ms = self.hacking_delay_ms.min(250);
        self.hacking_postmessage_count = self.hacking_postmessage_count.clamp(1, 500);
        self.hacking_esc_double_tap_delay_ms = self.hacking_esc_double_tap_delay_ms.min(250);
        self.double_click_delay_ms = self.double_click_delay_ms.min(500);
        self.double_click_count = self.double_click_count.clamp(2, 10);
        self.keep_item_repress_ms = self.keep_item_repress_ms.clamp(2, 500);
        self.bhop_tap_interval_ms = self.bhop_tap_interval_ms.clamp(1, 100);
        self.poll_interval_ms = self.poll_interval_ms.clamp(1, 100);
        self.no_fall_damage_delay_ms = self.no_fall_damage_delay_ms.min(500);
        self.quick_exit_delay_ms = self.quick_exit_delay_ms.min(500);
        self.fast_loadout_wheel_delta = self.fast_loadout_wheel_delta.clamp(-960, 960);
        self.fast_loadout_click_pre_delay_ms = self.fast_loadout_click_pre_delay_ms.min(500);
        self.hold_item_tap_delay_ms = self.hold_item_tap_delay_ms.min(250);
        self.save_item_step_delay_ms = self.save_item_step_delay_ms.min(500);
        self.gangsta_grip_step_delay_ms = self.gangsta_grip_step_delay_ms.min(250);
        self.restart_key_delay_ms = self.restart_key_delay_ms.min(500);
        self.restart_settle_delay_ms = self.restart_settle_delay_ms.min(500);
        self.focus_cache_ttl_ms = self.focus_cache_ttl_ms.min(1_000);
        self.auto_hack_settle_delay_ms = self.auto_hack_settle_delay_ms.min(500);
    }

    /// One-time migration for settings saved by v3.7.1-v3.9.0, where 50 ms was
    /// the old default. Preset files must not use this.
    fn migrate_legacy_keep_item_delay(&mut self) {
        if self.keep_item_repress_ms >= 50 {
            self.keep_item_repress_ms = default_keep_item_repress_ms();
        }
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
    /// Colors derived from the user's background picture (see `bg_theme`).
    FromBackground,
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
    Ubuntu,
    Mint,
    Fedora,
    Debian,
    Arch,
    Paper,
    Snow,
    Sage,
    Custom,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 39] = [
        ThemePreset::Default,
        ThemePreset::FromBackground,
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
        ThemePreset::Ubuntu,
        ThemePreset::Mint,
        ThemePreset::Fedora,
        ThemePreset::Debian,
        ThemePreset::Arch,
        ThemePreset::Paper,
        ThemePreset::Snow,
        ThemePreset::Sage,
        ThemePreset::Custom,
    ];

    /// All presets for the dropdown: Default first, From Background second,
    /// Custom last, everything else alphabetical by display name.
    pub fn all_sorted() -> Vec<ThemePreset> {
        let mut presets = Self::ALL.to_vec();
        presets.sort_by(|a, b| {
            fn rank(p: &ThemePreset) -> (u8, String) {
                match p {
                    ThemePreset::Default => (0, String::new()),
                    ThemePreset::FromBackground => (1, String::new()),
                    ThemePreset::Custom => (3, String::new()),
                    _ => (2, p.to_string()),
                }
            }
            rank(a).cmp(&rank(b))
        });
        presets
    }
}

impl std::fmt::Display for ThemePreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThemePreset::Default => write!(f, "Default"),
            ThemePreset::FromBackground => write!(f, "From Background"),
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
            ThemePreset::Ubuntu => write!(f, "Ubuntu"),
            ThemePreset::Mint => write!(f, "Mint"),
            ThemePreset::Fedora => write!(f, "Fedora"),
            ThemePreset::Debian => write!(f, "Debian"),
            ThemePreset::Arch => write!(f, "Arch"),
            ThemePreset::Paper => write!(f, "Paper"),
            ThemePreset::Snow => write!(f, "Snow"),
            ThemePreset::Sage => write!(f, "Sage"),
            ThemePreset::Custom => write!(f, "Custom"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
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
    /// Absolute path to a background picture (png/jpg/gif). Empty = no picture.
    #[serde(default)]
    pub background_image_path: String,
    /// Wallpaper opacity (0.1..=1.0).
    #[serde(default = "default_background_image_opacity")]
    pub background_image_opacity: f32,
    /// GIF keeps animating while minimized/unfocused. Default pauses.
    #[serde(default)]
    pub background_gif_always_animate: bool,
    /// Section card opacity (0.1..=1.0). Lower it to see the wallpaper through the blocks.
    #[serde(default = "default_card_opacity")]
    pub card_opacity: f32,
    /// Palette generated from the background picture for
    /// [`ThemePreset::FromBackground`]. Kept in the config so the generated
    /// theme survives a restart without decoding the picture again.
    #[serde(default)]
    pub generated_palette: crate::bg_theme::ThemePalette,
}

fn default_card_opacity() -> f32 {
    1.0
}

fn default_background_image_opacity() -> f32 {
    0.85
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
            background_image_path: String::new(),
            background_image_opacity: default_background_image_opacity(),
            background_gif_always_animate: false,
            card_opacity: default_card_opacity(),
            generated_palette: crate::bg_theme::ThemePalette::DEFAULT,
        }
    }
}

/// Incremented when saved settings need a one-time migration.
/// 1 = v26.11.0: existing users switch their update mirror to Auto.
pub const SETTINGS_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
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
    #[serde(default)]
    pub custom_obs_path: Option<String>,
    #[serde(default)]
    pub auto_timer_enabled: bool,
    #[serde(default = "default_trust_mode")]
    pub timer_sound_enabled: bool,
    #[serde(default = "default_target_time")]
    pub target_time_seconds: f32,
    #[serde(default = "default_timer_start_delay")]
    pub timer_start_delay_ms: u32,
    #[serde(default)]
    pub best_time_seconds: Option<f32>,
    #[serde(default)]
    pub custom_success_sound: Option<String>,
    #[serde(default)]
    pub custom_fail_sound: Option<String>,
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default)]
    pub topmost_over_everything: bool,
    #[serde(default)]
    pub overlay_enabled: bool,
    #[serde(default)]
    pub overlay_position: u8,
    #[serde(default = "default_rodman_flasks")]
    pub rodman_flasks_enabled: bool,
    #[serde(default = "default_discord_presence")]
    pub discord_presence_enabled: bool,
    /// Machine-local offline license code. Deliberately absent from preset
    /// codes: `preset_code.rs` builds its payload from explicit fields, so
    /// this one never leaves the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_code: Option<String>,
    #[serde(default)]
    pub mirror: Mirror,
    #[serde(default)]
    pub settings_version: u32,
}

impl Default for SerializableConfig {
    fn default() -> Self {
        Self {
            monitor_id: "1".to_string(),
            features: Vec::new(),
            auto_clicker_delay: 6,
            auto_clicker_method: ClickMethod::default(),
            auto_clicker_click_count: 1,
            auto_clicker_mode: AutoClickerMode::default(),
            auto_clicker_key: ConfigKey::KeyE,
            position_x: 0,
            position_y: 0,
            tips_skip_y_offset: default_tips_skip_y(),
            restart_y_offset: default_restart_y(),
            hacking_y_offset: default_hacking_y(),
            hacking2_y_offset: default_hacking2_y(),
            hacking_esc_y_offset: default_hacking_esc_y(),
            gun_tool_digit: default_gun_tool_digit(),
            double_click_button: default_double_click_button(),
            trust_mode: default_trust_mode(),
            allow_duplicate_binds: false,
            advanced_options: AdvancedOptions::default(),
            theme: ThemeConfig::default(),
            custom_obs_path: None,
            auto_timer_enabled: false,
            timer_sound_enabled: default_trust_mode(),
            target_time_seconds: default_target_time(),
            timer_start_delay_ms: default_timer_start_delay(),
            best_time_seconds: None,
            custom_success_sound: None,
            custom_fail_sound: None,
            always_on_top: false,
            topmost_over_everything: false,
            overlay_enabled: false,
            overlay_position: 0,
            rodman_flasks_enabled: default_rodman_flasks(),
            discord_presence_enabled: true,
            license_code: None,
            mirror: Mirror::default(),
            settings_version: SETTINGS_VERSION,
        }
    }
}

/// Apply pending settings migrations exactly once.
/// Returns true when the config changed and needs to be persisted.
fn apply_settings_migration(config: &mut SerializableConfig) -> bool {
    if config.settings_version >= SETTINGS_VERSION {
        return false;
    }
    config.mirror = Mirror::Auto;
    config.settings_version = SETTINGS_VERSION;
    true
}

/// Parse a saved config, converting mirror values removed from the enum.
/// Migrates pre-removal configs that still store GitFlic to Auto; the flag
/// tells callers to persist the fixed config.
fn parse_saved_config(
    json: &str,
) -> Result<(SerializableConfig, bool), Box<dyn std::error::Error>> {
    let mut value: serde_json::Value = serde_json::from_str(json)?;
    let legacy_gitflic = value
        .get("mirror")
        .and_then(|mirror| mirror.as_str())
        .is_some_and(|mirror| mirror.eq_ignore_ascii_case("gitflic"));
    if legacy_gitflic && let Some(object) = value.as_object_mut() {
        object.insert(
            "mirror".to_string(),
            serde_json::Value::String("Auto".to_string()),
        );
    }
    Ok((serde_json::from_value(value)?, legacy_gitflic))
}

fn default_rodman_flasks() -> bool {
    true
}

fn default_discord_presence() -> bool {
    true
}

fn default_target_time() -> f32 {
    60.0
}

fn default_timer_start_delay() -> u32 {
    0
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
fn default_save_item_step_delay_ms() -> u64 {
    25
}
fn default_keep_item_repress_ms() -> u64 {
    5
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
fn default_auto_hack_settle_delay_ms() -> u64 {
    60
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
    pub custom_obs_path: Option<String>,
    pub auto_timer_enabled: bool,
    pub timer_sound_enabled: bool,
    pub target_time_seconds: f32,
    pub timer_start_delay_ms: u32,
    pub best_time_seconds: Option<f32>,
    pub custom_success_sound: Option<String>,
    pub custom_fail_sound: Option<String>,
    pub always_on_top: bool,
    pub topmost_over_everything: bool,
    pub overlay_enabled: bool,
    pub overlay_position: u8,
    pub rodman_flasks_enabled: bool,
    pub discord_presence_enabled: bool,
    pub mirror: Mirror,
    /// Stored license code exactly as applied; `None` means no code.
    pub license_code: Option<String>,
    /// Role the stored code grants right now (`User` when absent or invalid).
    pub license_role: Role,
    /// Expiry of the stored code in Unix seconds, when it has one.
    pub license_expires: Option<i64>,
    /// A code is stored but no longer verifies (wrong machine, expired, corrupt).
    pub license_invalid: bool,
    /// This machine's hardware ID; `None` when the registry read failed.
    pub hwid: Option<MachineId>,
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
        .filter(|c| {
            c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ' || *c == '(' || *c == ')'
        })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn read_preset_config(
    presets_dir: &std::path::Path,
    name: &str,
) -> Result<SerializableConfig, Box<dyn std::error::Error>> {
    let clean_name = sanitize_preset_name(name).ok_or("Invalid preset name")?;
    let path = presets_dir.join(format!("{}.json", clean_name));
    if !path.exists() {
        return Err("Preset file does not exist".into());
    }
    let json = std::fs::read_to_string(&path)?;
    let (config, _) = parse_saved_config(&json)?;
    Ok(config)
}

fn write_preset_json(
    presets_dir: &std::path::Path,
    name: &str,
    config: &SerializableConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = presets_dir.join(format!("{}.json", name));
    let json = serde_json::to_string_pretty(config)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Write a newly imported preset under its requested name without ever
/// replacing an existing file. Collisions get "(2)", "(3)", and so on.
fn write_imported_preset(
    presets_dir: &std::path::Path,
    config: &SerializableConfig,
    requested_name: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let base_name = sanitize_preset_name(requested_name).ok_or("Invalid preset name")?;
    std::fs::create_dir_all(presets_dir)?;
    for index in 1..=10_000u32 {
        let name = if index == 1 {
            base_name.clone()
        } else {
            format!("{base_name} ({index})")
        };
        let path = presets_dir.join(format!("{}.json", name));
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = serde_json::to_writer_pretty(&mut file, config) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(error.into());
        }
        if let Err(error) = file.flush() {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(error.into());
        }
        return Ok(name);
    }
    Err("Could not find an unused name for the imported preset".into())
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

    /// Snapshot all settings as they are stored in config files. This is also
    /// the source used when exporting a portable preset code.
    pub(crate) fn to_serializable(&self) -> SerializableConfig {
        SerializableConfig {
            monitor_id: self.monitor_id.clone(),
            features: self
                .features
                .iter()
                .map(|f| SerializableFeature {
                    id: f.id,
                    bind_key: f.bind_key.as_ref().map(|k| k.to_string()),
                    enabled: f.enabled,
                })
                .collect(),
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
            theme: self.theme.clone(),
            custom_obs_path: self.custom_obs_path.clone(),
            auto_timer_enabled: self.auto_timer_enabled,
            timer_sound_enabled: self.timer_sound_enabled,
            target_time_seconds: self.target_time_seconds,
            timer_start_delay_ms: self.timer_start_delay_ms,
            best_time_seconds: self.best_time_seconds,
            custom_success_sound: self.custom_success_sound.clone(),
            custom_fail_sound: self.custom_fail_sound.clone(),
            always_on_top: self.always_on_top,
            topmost_over_everything: self.topmost_over_everything,
            overlay_enabled: self.overlay_enabled,
            overlay_position: self.overlay_position,
            rodman_flasks_enabled: self.rodman_flasks_enabled,
            discord_presence_enabled: self.discord_presence_enabled,
            license_code: self.license_code.clone(),
            mirror: self.mirror,
            settings_version: SETTINGS_VERSION,
        }
    }

    pub fn save_config(&self) -> Result<(), Box<dyn std::error::Error>> {
        let config_path = get_config_path();
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let config = self.to_serializable();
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
        let (mut config, legacy_gitflic) = parse_saved_config(&json)?;

        // One-time migration for users upgrading to 26.11.0: opt them into the
        // new automatic mirror selection. The persisted settings version makes
        // this run once, so later manual changes are preserved. Configs saved
        // before GitFlic removal are always fixed and persisted.
        let migrate_update_mirror = legacy_gitflic || apply_settings_migration(&mut config);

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
        self.gun_tool_digit = if (1..=3).contains(&config.gun_tool_digit) {
            config.gun_tool_digit
        } else {
            1
        };
        self.double_click_button = config.double_click_button;
        self.trust_mode = config.trust_mode;
        self.allow_duplicate_binds = config.allow_duplicate_binds;
        self.advanced_options = config.advanced_options;
        self.advanced_options.migrate_legacy_keep_item_delay();
        self.advanced_options.clamp_to_ui_ranges();
        self.theme = config.theme;
        self.custom_obs_path = config.custom_obs_path;
        self.auto_timer_enabled = config.auto_timer_enabled;
        self.timer_sound_enabled = config.timer_sound_enabled;
        self.target_time_seconds = config.target_time_seconds.max(1.0);
        self.timer_start_delay_ms = config.timer_start_delay_ms;
        self.best_time_seconds = config.best_time_seconds;
        self.custom_success_sound = config.custom_success_sound;
        self.custom_fail_sound = config.custom_fail_sound;
        self.always_on_top = config.always_on_top;
        self.topmost_over_everything = config.topmost_over_everything;
        self.overlay_enabled = config.overlay_enabled;
        self.overlay_position = config.overlay_position;
        self.rodman_flasks_enabled = config.rodman_flasks_enabled;
        self.discord_presence_enabled = config.discord_presence_enabled;
        self.license_code = config.license_code;
        self.mirror = config.mirror;
        self.refresh_license();
        crate::channel::set_current_mirror(self.mirror);
        GLOBAL_STATE
            .trust_mode
            .store(self.trust_mode, Ordering::SeqCst);
        self.synchronize_global_tables();

        if migrate_update_mirror {
            info!(
                "Settings migrated to v{}: update mirror set to Auto",
                env!("CARGO_PKG_VERSION")
            );
            if let Err(e) = self.save_config() {
                warn!("Failed to persist settings migration: {}", e);
            }
        }

        Ok(())
    }

    pub fn refresh_presets(&mut self) {
        let presets_dir = get_presets_dir();
        self.refresh_presets_in_dir(&presets_dir);
    }

    fn refresh_presets_in_dir(&mut self, presets_dir: &std::path::Path) {
        let mut list = Vec::new();
        let _ = std::fs::create_dir_all(presets_dir);
        if let Ok(entries) = std::fs::read_dir(presets_dir) {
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
        let presets_dir = get_presets_dir();
        self.save_preset_to_dir(&presets_dir, name)
    }

    fn save_preset_to_dir(
        &self,
        presets_dir: &std::path::Path,
        name: &str,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let clean_name = sanitize_preset_name(name).ok_or("Invalid preset name")?;
        std::fs::create_dir_all(presets_dir)?;
        let mut config = self.to_serializable();
        // The license is machine-local: never copy it into a preset file that
        // may be shared, imported elsewhere, or turned into a preset code.
        config.license_code = None;
        write_preset_json(presets_dir, &clean_name, &config)?;
        Ok(clean_name)
    }

    /// Read a selected preset file and encode its portable values as a code.
    pub fn export_preset_code(&self, name: &str) -> Result<String, Box<dyn std::error::Error>> {
        let presets_dir = get_presets_dir();
        self.export_preset_code_from_dir(&presets_dir, name)
    }

    fn export_preset_code_from_dir(
        &self,
        presets_dir: &std::path::Path,
        name: &str,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let config = read_preset_config(presets_dir, name)?;
        let preset = PresetCodeV1::from_config(&config, name);
        Ok(crate::preset_code::encode_preset(&preset)?)
    }

    pub fn load_preset(&mut self, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let presets_dir = get_presets_dir();
        self.load_preset_from_dir(&presets_dir, name)
    }

    fn load_preset_from_dir(
        &mut self,
        presets_dir: &std::path::Path,
        name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.load_preset_from_dir_impl(presets_dir, name, true)
    }

    fn load_preset_from_dir_impl(
        &mut self,
        presets_dir: &std::path::Path,
        name: &str,
        persist: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let config = read_preset_config(presets_dir, name)?;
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
        self.gun_tool_digit = if (1..=3).contains(&config.gun_tool_digit) {
            config.gun_tool_digit
        } else {
            1
        };
        self.double_click_button = config.double_click_button;
        self.trust_mode = config.trust_mode;
        self.allow_duplicate_binds = config.allow_duplicate_binds;
        self.advanced_options = config.advanced_options;
        self.advanced_options.clamp_to_ui_ranges();
        self.theme = config.theme;
        GLOBAL_STATE
            .trust_mode
            .store(self.trust_mode, Ordering::SeqCst);
        if persist {
            let _ = self.save_config();
        }
        Ok(())
    }

    /// Import a validated portable preset as a new file. The active settings
    /// are never changed; only the preset list and selection are refreshed.
    pub fn import_preset_code(
        &mut self,
        preset: &PresetCodeV1,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let presets_dir = get_presets_dir();
        self.import_preset_code_in_dir(&presets_dir, preset)
    }

    fn import_preset_code_in_dir(
        &mut self,
        presets_dir: &std::path::Path,
        preset: &PresetCodeV1,
    ) -> Result<String, Box<dyn std::error::Error>> {
        // Re-check here so callers cannot bypass the codec's validation.
        preset.validate()?;
        let config = preset.to_serializable_config();
        let clean_name = write_imported_preset(presets_dir, &config, &preset.name)?;
        self.refresh_presets_in_dir(presets_dir);
        self.selected_preset = clean_name.clone();
        Ok(clean_name)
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
                Feature {
                    id: FeatureId::HackingRmbEscMtd,
                    name: "RMB + Esc mtd".into(),
                    bind_key: None,
                    enabled: false,
                    selecting: false,
                },
                Feature {
                    id: FeatureId::AutoHacking,
                    name: "Auto Hacking".into(),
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
                    id: FeatureId::AutoRestart,
                    name: "Auto Restart".into(),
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
                    id: FeatureId::SaveItem,
                    name: "Save Item".into(),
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
            gun_tool_digit: 1,
            dev_mode: false,
            presets: Vec::new(),
            selected_preset: String::new(),
            preset_name_input: String::new(),
            double_click_button: DoubleClickButton::Left,
            trust_mode: true,
            allow_duplicate_binds: false,
            advanced_options: AdvancedOptions::default(),
            theme: ThemeConfig::default(),
            custom_obs_path: None,
            auto_timer_enabled: false,
            timer_sound_enabled: true,
            target_time_seconds: 60.0,
            timer_start_delay_ms: 0,
            best_time_seconds: None,
            custom_success_sound: None,
            custom_fail_sound: None,
            always_on_top: false,
            topmost_over_everything: false,
            overlay_enabled: false,
            overlay_position: 0,
            rodman_flasks_enabled: true,
            discord_presence_enabled: true,
            mirror: Mirror::default(),
            license_code: None,
            license_role: Role::User,
            license_expires: None,
            license_invalid: false,
            hwid: None,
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
        self.always_on_top = false;
        self.topmost_over_everything = false;
        self.overlay_enabled = false;
        self.overlay_position = 0;
        self.rodman_flasks_enabled = true;
        self.discord_presence_enabled = true;
        self.mirror = Mirror::default();
        crate::channel::set_current_mirror(self.mirror);
        self.selected_preset = String::new();
        self.preset_name_input = String::new();
        self.monitor_id = "1".to_string();
        self.double_click_button = DoubleClickButton::Left;
        self.trust_mode = true;
        self.allow_duplicate_binds = false;
        self.advanced_options = AdvancedOptions::default();
        self.theme = ThemeConfig::default();
        // The license is machine-local rather than a display setting, so the
        // Default button keeps the stored code and re-derives the role from it.
        self.license_role = Role::User;
        self.license_expires = None;
        self.license_invalid = false;
        self.refresh_license();
        GLOBAL_STATE.trust_mode.store(true, Ordering::SeqCst);
        self.update_screen_position();
        self.refresh_presets();
        self.synchronize_global_tables();
    }

    // --- License (offline Ed25519 entitlement) ---

    /// Entitlement currently granted by the stored code.
    pub fn role(&self) -> Role {
        self.license_role
    }

    /// True when the current role is at least `required`.
    /// Public entitlement API; later features gate on this instead of dev_mode.
    #[allow(dead_code)]
    pub fn has_role(&self, required: Role) -> bool {
        self.role().allows(required)
    }

    /// Re-verify the stored code against this machine and the clock. Runs at
    /// load, on apply, on remove and on reset, so a code that expires while the
    /// app is running is caught on the next load. This is also the only place
    /// `dev_mode` is derived: it is a function of the license, nothing else.
    pub fn refresh_license(&mut self) {
        self.hwid = crate::license::machine_id();
        self.license_role = Role::User;
        self.license_expires = None;
        self.license_invalid = false;
        if let Some(code) = self.license_code.clone() {
            let result = match self.hwid.as_ref() {
                Some(hwid) => crate::license::verified_license(
                    &code,
                    &hwid.hash,
                    crate::license::now_unix(),
                ),
                None => Err(crate::license::LicenseError::MachineIdUnavailable),
            };
            match result {
                Ok(payload) => {
                    self.license_role = payload.role;
                    self.license_expires = payload.expires;
                }
                Err(_) => self.license_invalid = true,
            }
        }
        self.sync_license_dev_mode();
        // The Discord worker reads this shared slot on its own poll, so a role
        // change reaches the card even when the window never paints a frame.
        crate::discord::set_license_tier(self.license_role);
    }

    /// Verify and remember a pasted code. Returns the granted role. Nothing is
    /// stored when the code fails verification; the caller saves the config.
    pub fn apply_license(
        &mut self,
        code: &str,
    ) -> Result<Role, crate::license::LicenseError> {
        let hwid = crate::license::machine_id()
            .ok_or(crate::license::LicenseError::MachineIdUnavailable)?;
        let payload = crate::license::verified_license(
            code,
            &hwid.hash,
            crate::license::now_unix(),
        )?;
        self.license_code = Some(code.trim().to_string());
        self.refresh_license();
        Ok(payload.role)
    }

    /// Forget the stored code, then re-derive the role (and `dev_mode`) from
    /// what is left, which is nothing.
    pub fn remove_license(&mut self) {
        self.license_code = None;
        self.refresh_license();
    }

    /// One-line status for the License card.
    pub fn license_status_text(&self) -> String {
        if self.license_code.is_none() {
            return Role::User.label().to_string();
        }
        if self.license_invalid {
            return "Invalid or expired license".to_string();
        }
        match self.role() {
            Role::Developer => Role::Developer.label().to_string(),
            Role::Tester => match self.license_expires {
                Some(expires) => {
                    format!("Tester until {}", crate::license::format_utc_date(expires))
                }
                None => Role::Tester.label().to_string(),
            },
            Role::User => Role::User.label().to_string(),
        }
    }

    /// `dev_mode` is not independent state: it is recomputed from the stored
    /// license every time `refresh_license` runs. A Developer code is the only
    /// thing that can turn the Developer Tools card on, and any lower role turns
    /// it off immediately; no session flag can keep it alive.
    fn sync_license_dev_mode(&mut self) {
        self.dev_mode = self.license_role == Role::Developer && !self.license_invalid;
    }

    /// Apply one Gangsta Grip Digit entry. The value is always clamped to the
    /// normal 1..=3 weapon-slot range and has no other side effect.
    pub fn set_gun_tool_digit(&mut self, value: u32) {
        self.gun_tool_digit = value.clamp(1, 3);
    }

    /// Test hook: install an already-verified payload without a signature, so
    /// role-dependent state can be tested without the private key.
    #[cfg(test)]
    pub(crate) fn install_test_license(&mut self, role: Role, expires: Option<i64>) {
        self.license_code = Some("test-license".to_string());
        self.license_role = role;
        self.license_expires = expires;
        self.license_invalid = false;
        self.sync_license_dev_mode();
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
        GLOBAL_STATE.keep_item_repress_ms.store(
            self.advanced_options.keep_item_repress_ms.clamp(2, 500),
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
    use super::{
        AdvancedOptions, AppState, BindKey, FeatureId, PresetCodeV1, SETTINGS_VERSION,
        SerializableConfig, SerializableFeature, ThemeConfig, ThemePreset,
        apply_settings_migration, parse_saved_config,
    };
    use crate::channel::Mirror;
    use crate::license::Role;

    #[test]
    fn theme_list_puts_from_background_second_and_keeps_the_rest_in_order() {
        let presets = ThemePreset::all_sorted();
        assert_eq!(presets.len(), ThemePreset::ALL.len());
        assert_eq!(presets[0], ThemePreset::Default);
        assert_eq!(presets[1], ThemePreset::FromBackground);
        assert_eq!(presets.last(), Some(&ThemePreset::Custom));

        // Everything between keeps the previous alphabetical order.
        let middle: Vec<String> = presets[2..presets.len() - 1]
            .iter()
            .map(ToString::to_string)
            .collect();
        let mut sorted = middle.clone();
        sorted.sort();
        assert_eq!(middle, sorted);
        assert_eq!(middle.len(), 36);
    }

    #[test]
    fn generated_palette_is_optional_and_round_trips() {
        let theme = ThemeConfig::default();
        let mut saved = serde_json::to_value(&theme).unwrap();
        // Configs written before this field existed have no palette at all.
        saved.as_object_mut().unwrap().remove("generated_palette");
        let old: ThemeConfig = serde_json::from_value(saved).unwrap();
        assert_eq!(
            old.generated_palette,
            crate::bg_theme::ThemePalette::DEFAULT
        );

        let mut generated = ThemeConfig::default();
        generated.generated_palette.accent = [0x7a, 0x9b, 0xc4];
        generated.generated_palette.background = [0x11, 0x14, 0x18];
        let raw = serde_json::to_string(&generated).unwrap();
        let back: ThemeConfig = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.generated_palette, generated.generated_palette);
        assert_ne!(
            back.generated_palette,
            crate::bg_theme::ThemePalette::DEFAULT
        );
    }

    #[test]
    fn migrates_old_config_to_auto_only_once() {
        let mut config: SerializableConfig = serde_json::from_str(
            r#"{
                "monitor_id": "1",
                "features": [],
                "auto_clicker_delay": 10,
                "auto_clicker_method": "SendInput",
                "position_x": 0,
                "position_y": 0,
                "mirror": "GitLab"
            }"#,
        )
        .unwrap();

        assert_eq!(config.settings_version, 0);
        assert!(apply_settings_migration(&mut config));
        assert_eq!(config.mirror, Mirror::Auto);
        assert_eq!(config.settings_version, SETTINGS_VERSION);

        // A later launch must not overwrite a manual mirror choice.
        config.mirror = Mirror::Codeberg;
        assert!(!apply_settings_migration(&mut config));
        assert_eq!(config.mirror, Mirror::Codeberg);
    }

    #[test]
    fn loads_legacy_gitflic_config_as_auto() {
        let (config, migrated) = parse_saved_config(
            r#"{
                "monitor_id": "legacy-config",
                "features": [],
                "auto_clicker_delay": 42,
                "auto_clicker_method": "SendInput",
                "position_x": 321,
                "position_y": -12,
                "target_time_seconds": 45.5,
                "mirror": "GitFlic",
                "settings_version": 1
            }"#,
        )
        .unwrap();

        assert!(migrated);
        assert_eq!(config.mirror, Mirror::Auto);
        assert_eq!(config.monitor_id, "legacy-config");
        assert_eq!(config.auto_clicker_delay, 42);
        assert_eq!(config.position_x, 321);
        assert_eq!(config.position_y, -12);
        assert_eq!(config.target_time_seconds, 45.5);
        assert_eq!(config.settings_version, 1);
    }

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

    #[test]
    fn test_auto_features() {
        use super::*;
        let mut state = AppState::new();
        for f in &mut state.features {
            f.enabled = false;
            f.bind_key = None;
        }

        let auto_restart = state
            .features
            .iter()
            .find(|f| f.id == FeatureId::AutoRestart);
        assert!(
            auto_restart.is_some(),
            "Auto Restart must be present in AppState features"
        );
        let auto_restart = auto_restart.unwrap();
        assert_eq!(auto_restart.name, "Auto Restart");
        assert_eq!(auto_restart.enabled, false);
        assert_eq!(auto_restart.bind_key, None);

        let auto_hack = state
            .features
            .iter()
            .find(|f| f.id == FeatureId::AutoHacking);
        assert!(
            auto_hack.is_some(),
            "Auto Hacking must be present in AppState features"
        );
        let auto_hack = auto_hack.unwrap();
        assert_eq!(auto_hack.name, "Auto Hacking");
        assert_eq!(auto_hack.enabled, false);
        assert_eq!(auto_hack.bind_key, None);

        let rmb_esc = state
            .features
            .iter()
            .find(|f| f.id == FeatureId::HackingRmbEscMtd);
        assert!(
            rmb_esc.is_some(),
            "RMB + Esc mtd must be present in AppState features"
        );
        let rmb_esc = rmb_esc.unwrap();
        assert_eq!(rmb_esc.name, "RMB + Esc mtd");
        assert_eq!(rmb_esc.enabled, false);
        assert_eq!(rmb_esc.bind_key, None);

        let mut state = state;
        if let Some(f) = state
            .features
            .iter_mut()
            .find(|f| f.id == FeatureId::AutoRestart)
        {
            f.enabled = true;
        }
        if let Some(f) = state
            .features
            .iter_mut()
            .find(|f| f.id == FeatureId::AutoHacking)
        {
            f.enabled = true;
        }
        if let Some(f) = state
            .features
            .iter_mut()
            .find(|f| f.id == FeatureId::HackingRmbEscMtd)
        {
            f.enabled = true;
        }
        state.synchronize_global_tables();
        assert!(
            GLOBAL_STATE.feature_enabled[FeatureId::AutoRestart as usize].load(Ordering::SeqCst)
        );
        assert!(
            GLOBAL_STATE.feature_enabled[FeatureId::AutoHacking as usize].load(Ordering::SeqCst)
        );
        assert!(
            GLOBAL_STATE.feature_enabled[FeatureId::HackingRmbEscMtd as usize]
                .load(Ordering::SeqCst)
        );
    }

    struct TempPresets {
        path: std::path::PathBuf,
    }

    impl TempPresets {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
            use std::time::{SystemTime, UNIX_EPOCH};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "nztool_preset_test_{}_{}_{}_{}",
                label,
                std::process::id(),
                stamp,
                NEXT.fetch_add(1, AtomicOrdering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &std::path::Path {
            &self.path
        }
    }

    impl Drop for TempPresets {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn json_files(path: &std::path::Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(path)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .collect()
    }

    fn sample_import_preset() -> PresetCodeV1 {
        let mut config = SerializableConfig::default();
        config.features = FeatureId::ALL
            .iter()
            .map(|id| SerializableFeature {
                id: *id,
                bind_key: if *id == FeatureId::Restart {
                    Some("F1".to_string())
                } else {
                    None
                },
                enabled: *id == FeatureId::Restart,
            })
            .collect();
        config.auto_clicker_delay = 11;
        config.position_x = 654;
        config.position_y = -321;
        config.advanced_options.keep_item_repress_ms = 50;
        config.theme.preset = ThemePreset::Gruvbox;
        config.theme.background_image_path = "C:/sender/background.png".to_string();
        PresetCodeV1::from_config(&config, "My Preset")
    }

    #[test]
    fn importing_same_code_twice_creates_two_presets_without_overwriting() {
        let temp = TempPresets::new("twice");
        let mut state = AppState::new();
        let before = state.to_serializable();
        let payload = sample_import_preset();

        let first = state
            .import_preset_code_in_dir(temp.path(), &payload)
            .unwrap();
        assert_eq!(first, "My Preset");
        let first_json = std::fs::read_to_string(temp.path().join("My Preset.json")).unwrap();
        assert_eq!(state.to_serializable(), before);

        let second = state
            .import_preset_code_in_dir(temp.path(), &payload)
            .unwrap();
        assert_eq!(second, "My Preset (2)");
        assert_eq!(
            std::fs::read_to_string(temp.path().join("My Preset.json")).unwrap(),
            first_json
        );
        assert_eq!(state.to_serializable(), before);
        assert_eq!(state.selected_preset, "My Preset (2)");
        assert_eq!(
            state.presets,
            vec!["My Preset".to_string(), "My Preset (2)".to_string()]
        );
        assert_eq!(json_files(temp.path()).len(), 2);

        let reexported = state
            .export_preset_code_from_dir(temp.path(), &second)
            .unwrap();
        assert_eq!(
            crate::preset_code::decode_preset(&reexported).unwrap().name,
            "My Preset (2)"
        );
    }

    #[test]
    fn imported_name_skips_an_existing_file() {
        let temp = TempPresets::new("skip");
        let sentinel = "do not overwrite";
        std::fs::write(temp.path().join("My Preset.json"), sentinel).unwrap();
        let mut state = AppState::new();
        let name = state
            .import_preset_code_in_dir(temp.path(), &sample_import_preset())
            .unwrap();
        assert_eq!(name, "My Preset (2)");
        assert_eq!(
            std::fs::read_to_string(temp.path().join("My Preset.json")).unwrap(),
            sentinel
        );
    }

    #[test]
    fn failed_import_creates_no_preset() {
        let temp = TempPresets::new("failed");
        let mut state = AppState::new();
        let before = state.to_serializable();
        let presets_before = state.presets.clone();
        let selected_before = state.selected_preset.clone();
        let mut payload = sample_import_preset();
        payload.features[1] = payload.features[0].clone();

        let error = state
            .import_preset_code_in_dir(temp.path(), &payload)
            .unwrap_err();
        assert!(error.to_string().contains("duplicate feature"));
        assert!(json_files(temp.path()).is_empty());
        assert_eq!(state.to_serializable(), before);
        assert_eq!(state.presets, presets_before);
        assert_eq!(state.selected_preset, selected_before);
    }

    #[test]
    fn imported_preset_loads_with_existing_load() {
        let temp = TempPresets::new("load");
        let mut writer = AppState::new();
        let mut payload = sample_import_preset();
        payload.auto_clicker_delay = 13;
        payload.position_x = 777;
        payload.theme.preset = ThemePreset::Gruvbox;
        let name = writer
            .import_preset_code_in_dir(temp.path(), &payload)
            .unwrap();

        let mut loader = AppState::new();
        loader
            .load_preset_from_dir_impl(temp.path(), &name, false)
            .unwrap();
        assert_eq!(loader.auto_clicker_delay, 13);
        assert_eq!(loader.position_x, 777);
        assert_eq!(loader.advanced_options.keep_item_repress_ms, 50);
        assert_eq!(loader.theme.preset, ThemePreset::Gruvbox);
        assert_eq!(loader.theme.background_image_path, "");
        let restart = loader
            .features
            .iter()
            .find(|feature| feature.id == FeatureId::Restart)
            .unwrap();
        assert!(restart.enabled);
        assert_eq!(restart.bind_key, BindKey::from_string("F1"));
    }

    #[test]
    fn file_presets_and_export_still_work() {
        let temp = TempPresets::new("file");
        let mut state = AppState::new();
        state.auto_clicker_delay = 17;
        state.position_x = 321;
        if let Some(feature) = state
            .features
            .iter_mut()
            .find(|feature| feature.id == FeatureId::Restart)
        {
            feature.bind_key = BindKey::from_string("F1");
            feature.enabled = true;
        }
        let name = state
            .save_preset_to_dir(temp.path(), "File preset")
            .unwrap();
        assert!(temp.path().join("File preset.json").exists());

        let code = state
            .export_preset_code_from_dir(temp.path(), &name)
            .unwrap();
        assert!(code.starts_with(crate::preset_code::CODE_PREFIX));
        let decoded = crate::preset_code::decode_preset(&code).unwrap();
        assert_eq!(decoded.name, "File preset");
        assert_eq!(decoded.auto_clicker_delay, 17);
        assert_eq!(decoded.position_x, 321);

        let mut loader = AppState::new();
        loader
            .load_preset_from_dir_impl(temp.path(), &name, false)
            .unwrap();
        assert_eq!(loader.auto_clicker_delay, 17);
        assert_eq!(loader.position_x, 321);
        let restart = loader
            .features
            .iter()
            .find(|feature| feature.id == FeatureId::Restart)
            .unwrap();
        assert!(restart.enabled);
        assert_eq!(restart.bind_key, BindKey::from_string("F1"));
    }

    #[test]
    fn digit_entry_never_enables_developer_mode() {
        let mut state = AppState::new();
        state.license_code = None;
        state.license_role = Role::User;
        state.license_expires = None;
        state.license_invalid = false;
        state.dev_mode = false;

        // Every value, including the old 1344 backdoor, only clamps to 1..=3.
        for digit in [0u32, 1, 2, 3, 4, 13, 134, 1343, 1344, 1345, 999_999] {
            state.set_gun_tool_digit(digit);
            assert!(
                (1..=3).contains(&state.gun_tool_digit),
                "digit {digit} was not clamped to 1..=3"
            );
            assert!(!state.dev_mode, "digit {digit} enabled dev_mode");
        }

        // Only a Developer license turns the Developer Tools flag on.
        state.install_test_license(Role::Developer, None);
        assert!(state.dev_mode, "a Developer license must enable dev_mode");
        for digit in [1u32, 3, 1344] {
            state.set_gun_tool_digit(digit);
            assert!(
                state.dev_mode,
                "digit {digit} disabled the Developer license flag"
            );
        }

        // A lower role never turns it on.
        state.install_test_license(Role::Tester, Some(4_000_000_000));
        assert!(!state.dev_mode, "a Tester license must not enable dev_mode");

        // Removing the Developer license turns it back off.
        state.install_test_license(Role::Developer, None);
        assert!(state.dev_mode);
        state.remove_license();
        assert!(!state.dev_mode, "removing the license must disable dev_mode");
        assert_eq!(state.role(), Role::User);
        assert!(state.license_code.is_none());
    }

}
