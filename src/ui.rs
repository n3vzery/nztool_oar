use crate::features::{BindKey, ConfigKey, DoubleClickButton, FeatureId};
use crate::state::{
    AppState, AutoClickerMode, ClickMethod, GLOBAL_STATE, InputState, ThemeConfig, ThemePreset,
    safe_lock,
};
use crate::update::UPDATE_STATE;
use crate::worker::{AUTO_CLICKER_MAX_DELAY_MS, AUTO_CLICKER_MIN_DELAY_MS};
use eframe::egui;
use log::error;
use rdev::Key;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Console::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn system_executable(name: &str) -> std::path::PathBuf {
    std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join(name)
}

/// Open a URL in the default browser via ShellExecuteW. Unlike spawning
/// `explorer.exe <url>` (which silently fails on some URLs, e.g. ones with
/// a query string), this always delegates to the registered handler.
fn open_url(url: &str) {
    use std::os::windows::ffi::OsStrExt;
    let verb: Vec<u16> = std::ffi::OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target: Vec<u16> = std::ffi::OsStr::new(url)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            HWND::default(),
            windows::core::PCWSTR(verb.as_ptr()),
            windows::core::PCWSTR(target.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOW,
        );
    }
}

fn lerp_color(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        (from.r() as f32 + (to.r() as f32 - from.r() as f32) * t) as u8,
        (from.g() as f32 + (to.g() as f32 - from.g() as f32) * t) as u8,
        (from.b() as f32 + (to.b() as f32 - from.b() as f32) * t) as u8,
        (from.a() as f32 + (to.a() as f32 - from.a() as f32) * t) as u8,
    )
}

/// Two-tone footer link text ("by nevzery" / "from GitLab") as a single
/// widget, so the whole row centers as one unit inside a centered layout
/// (a nested `ui.horizontal` row would take full width and stick left).
fn footer_link_job(
    prefix: &str,
    name: &str,
    prefix_color: egui::Color32,
    name_color: egui::Color32,
    size: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        prefix,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color: prefix_color,
            ..Default::default()
        },
    );
    job.append(
        name,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color: name_color,
            ..Default::default()
        },
    );
    job
}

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
            FeatureId::HackingRmbEscMtd,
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
            FeatureId::SaveItem,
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

const SIDEBAR_WIDTH: f32 = 70.0;
const TITLE_BAR_HEIGHT: f32 = 32.0;
const TITLE_BAR_BTN_WIDTH: f32 = 46.0;
/// Left inset of the title pill in the bar, clear of the window edge. The
/// title text sits one pill padding inside it.
const TITLE_TEXT_INSET: f32 = 14.0;
/// Horizontal padding between the title text and the pill edge.
const TITLE_PILL_PAD_X: f32 = 9.0;
/// Vertical padding above and below the title inside the pill. The pill is
/// fully rounded, so its corner radius is half its height.
const TITLE_PILL_PAD_Y: f32 = 4.0;
const WINDOW_RESIZE_BORDER: f32 = 8.0;
const CARD_RADIUS: f32 = 6.0;
const CARD_PADDING: f32 = 12.0;
const ROW_HEIGHT: f32 = 27.0;
const _ROW_SPACING: f32 = 10.0;
const CARD_SPACING: f32 = 10.0;
/// Horizontal inset of the scrollable page body from the panel edge. Cards are
/// laid out edge to edge with the panel, and at zero clearance their 1px border
/// and 6px corner radius read as cut off against the clip edge.
const PANEL_INSET: f32 = 6.0;
const KEYBIND_WIDTH: f32 = 64.0;
const TOGGLE_WIDTH: f32 = 36.0;
const LABEL_WIDTH: f32 = 128.0;
const CONTROL_GAP: f32 = 6.0;
const UI_THEME_ID_SOURCE: &str = "nztool_ui_theme";

#[derive(Clone, Copy)]
struct UiTheme {
    background: egui::Color32,
    sidebar: egui::Color32,
    card: egui::Color32,
    control: egui::Color32,
    control_hover: egui::Color32,
    border: egui::Color32,
    border_hover: egui::Color32,
    accent: egui::Color32,
    accent_text: egui::Color32,
    text: egui::Color32,
    muted: egui::Color32,
    subtle: egui::Color32,
    warning: egui::Color32,
    card_alpha: f32,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self::from_config(ThemeConfig::default())
    }
}

impl UiTheme {
    fn from_config(config: ThemeConfig) -> Self {
        let mut theme = match config.preset {
            ThemePreset::Default => Self::from_tokens(
                [0x0d, 0x0d, 0x0d],
                [0x18, 0x18, 0x18],
                [0x16, 0x16, 0x16],
                [0x2a, 0x2a, 0x2a],
                [0xf0, 0xf0, 0xf0],
                [0xf0, 0xf0, 0xf0],
                [0xa9, 0xa9, 0xa9],
            ),
            // Colors generated from the wallpaper and stored in the config;
            // the guardrails already ran when the palette was generated.
            ThemePreset::FromBackground => {
                let palette = config.generated_palette;
                Self::from_tokens(
                    palette.background,
                    palette.panel,
                    palette.card,
                    palette.border,
                    palette.accent,
                    palette.text,
                    palette.muted,
                )
            }
            ThemePreset::Lime => Self::from_tokens(
                [0x14, 0x14, 0x14],
                [0x1a, 0x1a, 0x1a],
                [0x19, 0x19, 0x19],
                [0x30, 0x30, 0x30],
                [0xd9, 0xff, 0x3a],
                [0xec, 0xec, 0xec],
                [0x8b, 0x8b, 0x8b],
            ),
            ThemePreset::Gruvbox => Self::from_tokens(
                [0x1d, 0x20, 0x21],
                [0x28, 0x28, 0x28],
                [0x32, 0x30, 0x2f],
                [0x50, 0x49, 0x45],
                [0xfa, 0xbd, 0x2f],
                [0xeb, 0xdb, 0xb2],
                [0xa8, 0x99, 0x84],
            ),
            ThemePreset::Amber => Self::from_tokens(
                [0x11, 0x10, 0x0d],
                [0x1a, 0x17, 0x11],
                [0x21, 0x1d, 0x14],
                [0x3a, 0x33, 0x22],
                [0xff, 0xb0, 0x00],
                [0xf1, 0xe5, 0xc8],
                [0x9b, 0x8d, 0x72],
            ),
            ThemePreset::Ice => Self::from_tokens(
                [0x0c, 0x11, 0x16],
                [0x11, 0x18, 0x20],
                [0x15, 0x1f, 0x29],
                [0x26, 0x36, 0x46],
                [0x7d, 0xd3, 0xfc],
                [0xe6, 0xf4, 0xff],
                [0x8e, 0xa4, 0xb7],
            ),
            ThemePreset::Czar => Self::from_tokens(
                [0x14, 0x08, 0x10],
                [0x1e, 0x0f, 0x18],
                [0x28, 0x14, 0x20],
                [0x5a, 0x3d, 0x2e],
                [0xd4, 0xaf, 0x37],
                [0xf4, 0xe8, 0xd4],
                [0xa8, 0x8b, 0x78],
            ),
            ThemePreset::Nord => Self::from_tokens(
                [0x2e, 0x34, 0x40],
                [0x3b, 0x42, 0x52],
                [0x43, 0x4c, 0x5e],
                [0x4c, 0x56, 0x6a],
                [0x88, 0xc0, 0xd0],
                [0xec, 0xef, 0xf4],
                [0x81, 0xa1, 0xc1],
            ),
            ThemePreset::Sakura => Self::from_tokens(
                [0x1a, 0x12, 0x18],
                [0x22, 0x1a, 0x22],
                [0x2a, 0x20, 0x30],
                [0x4a, 0x35, 0x48],
                [0xf4, 0xa7, 0xb9],
                [0xfc, 0xe4, 0xec],
                [0xb0, 0x8a, 0x9a],
            ),
            ThemePreset::Forest => Self::from_tokens(
                [0x0d, 0x14, 0x10],
                [0x14, 0x1f, 0x18],
                [0x1a, 0x29, 0x20],
                [0x2d, 0x4a, 0x38],
                [0x6b, 0xcf, 0x8e],
                [0xe8, 0xf5, 0xec],
                [0x7a, 0x9a, 0x86],
            ),
            ThemePreset::Midnight => Self::from_tokens(
                [0x0f, 0x0e, 0x1a],
                [0x16, 0x15, 0x28],
                [0x1c, 0x1b, 0x32],
                [0x35, 0x34, 0x5a],
                [0x9d, 0x8d, 0xf1],
                [0xe8, 0xe6, 0xff],
                [0x88, 0x84, 0xa8],
            ),
            ThemePreset::Rose => Self::from_tokens(
                [0x18, 0x10, 0x12],
                [0x22, 0x16, 0x1a],
                [0x2c, 0x1e, 0x24],
                [0x4a, 0x35, 0x40],
                [0xe8, 0xa0, 0xb4],
                [0xf5, 0xe8, 0xed],
                [0xa0, 0x80, 0x90],
            ),
            ThemePreset::Sunset => Self::from_tokens(
                [0x14, 0x10, 0x1a],
                [0x1c, 0x16, 0x24],
                [0x24, 0x1e, 0x2e],
                [0x3d, 0x34, 0x50],
                [0xff, 0x7b, 0x54],
                [0xff, 0xe8, 0xdc],
                [0xa8, 0x90, 0x88],
            ),
            ThemePreset::Ocean => Self::from_tokens(
                [0x0a, 0x12, 0x16],
                [0x10, 0x1c, 0x22],
                [0x15, 0x24, 0x28],
                [0x26, 0x4a, 0x52],
                [0x3d, 0xd6, 0xc6],
                [0xe0, 0xf4, 0xf1],
                [0x7a, 0xab, 0xa4],
            ),
            ThemePreset::Dracula => Self::from_tokens(
                [0x28, 0x2a, 0x36],
                [0x21, 0x22, 0x2c],
                [0x34, 0x37, 0x46],
                [0x44, 0x47, 0x5a],
                [0xbd, 0x93, 0xf9],
                [0xf8, 0xf8, 0xf2],
                [0x62, 0x72, 0xa4],
            ),
            ThemePreset::Monokai => Self::from_tokens(
                [0x27, 0x28, 0x22],
                [0x1e, 0x1f, 0x1c],
                [0x3e, 0x3d, 0x32],
                [0x49, 0x48, 0x3e],
                [0xa6, 0xe2, 0x2e],
                [0xf8, 0xf8, 0xf2],
                [0x75, 0x71, 0x5e],
            ),
            ThemePreset::Catppuccin => Self::from_tokens(
                [0x1e, 0x1e, 0x2e],
                [0x18, 0x18, 0x25],
                [0x31, 0x32, 0x44],
                [0x45, 0x47, 0x5a],
                [0xcb, 0xa6, 0xf7],
                [0xcd, 0xd6, 0xf4],
                [0xa6, 0xad, 0xc8],
            ),
            ThemePreset::TokyoNight => Self::from_tokens(
                [0x1a, 0x1b, 0x26],
                [0x16, 0x16, 0x1e],
                [0x24, 0x28, 0x3b],
                [0x3b, 0x42, 0x61],
                [0x7a, 0xa2, 0xf7],
                [0xc0, 0xca, 0xf5],
                [0x56, 0x5f, 0x89],
            ),
            ThemePreset::OneDark => Self::from_tokens(
                [0x28, 0x2c, 0x34],
                [0x21, 0x25, 0x2b],
                [0x2c, 0x31, 0x3a],
                [0x3e, 0x44, 0x51],
                [0x61, 0xaf, 0xef],
                [0xab, 0xb2, 0xbf],
                [0x5c, 0x63, 0x70],
            ),
            ThemePreset::Solarized => Self::from_tokens(
                [0x00, 0x2b, 0x36],
                [0x07, 0x36, 0x42],
                [0x0a, 0x39, 0x42],
                [0x58, 0x6e, 0x75],
                [0x2a, 0xa1, 0x98],
                [0xee, 0xe8, 0xd5],
                [0x93, 0xa1, 0xa1],
            ),
            ThemePreset::GitHubDark => Self::from_tokens(
                [0x0d, 0x11, 0x17],
                [0x16, 0x1b, 0x22],
                [0x21, 0x26, 0x2d],
                [0x30, 0x36, 0x3d],
                [0x58, 0xa6, 0xff],
                [0xc9, 0xd1, 0xd9],
                [0x8b, 0x94, 0x9e],
            ),
            ThemePreset::Synthwave => Self::from_tokens(
                [0x26, 0x23, 0x35],
                [0x1a, 0x15, 0x25],
                [0x2d, 0x2a, 0x3e],
                [0x4a, 0x45, 0x70],
                [0xff, 0x7e, 0xdb],
                [0xf0, 0xe7, 0xff],
                [0x90, 0x88, 0xa8],
            ),
            ThemePreset::Material => Self::from_tokens(
                [0x12, 0x12, 0x12],
                [0x1e, 0x1e, 0x1e],
                [0x25, 0x25, 0x25],
                [0x37, 0x37, 0x37],
                [0xbb, 0x86, 0xfc],
                [0xe1, 0xe1, 0xe1],
                [0x9e, 0x9e, 0x9e],
            ),
            ThemePreset::Everforest => Self::from_tokens(
                [0x2d, 0x35, 0x3b],
                [0x34, 0x3f, 0x44],
                [0x3d, 0x48, 0x4d],
                [0x4f, 0x58, 0x5e],
                [0xa7, 0xc0, 0x80],
                [0xd3, 0xc6, 0xaa],
                [0x85, 0x92, 0x89],
            ),
            ThemePreset::KanagawaWave => Self::from_tokens(
                [0x1f, 0x1f, 0x28],
                [0x16, 0x16, 0x1d],
                [0x2a, 0x2a, 0x37],
                [0x36, 0x36, 0x46],
                [0x7e, 0x9c, 0xd8],
                [0xdc, 0xd7, 0xba],
                [0x72, 0x71, 0x69],
            ),
            ThemePreset::KanagawaDragon => Self::from_tokens(
                [0x18, 0x16, 0x16],
                [0x0f, 0x0e, 0x0e],
                [0x22, 0x1c, 0x1c],
                [0x2d, 0x24, 0x24],
                [0xc0, 0xa3, 0x6e],
                [0xc8, 0xc0, 0x93],
                [0x72, 0x71, 0x69],
            ),
            ThemePreset::RosePine => Self::from_tokens(
                [0x19, 0x17, 0x24],
                [0x1f, 0x1d, 0x2e],
                [0x26, 0x23, 0x3a],
                [0x31, 0x2f, 0x47],
                [0xc4, 0xa7, 0xe7],
                [0xe0, 0xde, 0xf4],
                [0x6e, 0x6a, 0x86],
            ),
            ThemePreset::MidnightFrost => Self::from_tokens(
                [0x0b, 0x0e, 0x14],
                [0x0f, 0x13, 0x19],
                [0x15, 0x1b, 0x26],
                [0x1c, 0x24, 0x33],
                [0x7d, 0xcf, 0xff],
                [0xe6, 0xed, 0xf3],
                [0x7d, 0x85, 0x90],
            ),
            ThemePreset::NightOwl => Self::from_tokens(
                [0x01, 0x16, 0x27],
                [0x01, 0x11, 0x1d],
                [0x0b, 0x29, 0x42],
                [0x1d, 0x3b, 0x53],
                [0x82, 0xaa, 0xff],
                [0xd6, 0xde, 0xeb],
                [0x63, 0x77, 0x77],
            ),
            ThemePreset::Iceberg => Self::from_tokens(
                [0x16, 0x18, 0x21],
                [0x16, 0x18, 0x21],
                [0x1e, 0x21, 0x32],
                [0x24, 0x28, 0x3b],
                [0x84, 0xa0, 0xc6],
                [0xc6, 0xc8, 0xd1],
                [0x6b, 0x70, 0x89],
            ),
            ThemePreset::Ubuntu => Self::from_tokens(
                [0x2c, 0x00, 0x1e],
                [0x3b, 0x12, 0x2c],
                [0x45, 0x1b, 0x35],
                [0x5e, 0x2c, 0x4a],
                [0xe9, 0x54, 0x20],
                [0xf7, 0xf0, 0xe8],
                [0xc9, 0xa9, 0x96],
            ),
            ThemePreset::Mint => Self::from_tokens(
                [0x2f, 0x2f, 0x2f],
                [0x36, 0x36, 0x36],
                [0x3e, 0x3e, 0x3e],
                [0x52, 0x52, 0x52],
                [0x87, 0xcf, 0x3e],
                [0xef, 0xef, 0xef],
                [0xa0, 0xa0, 0xa0],
            ),
            ThemePreset::Fedora => Self::from_tokens(
                [0x1a, 0x1f, 0x24],
                [0x24, 0x2a, 0x31],
                [0x2d, 0x34, 0x3b],
                [0x3d, 0x47, 0x52],
                [0x51, 0xa2, 0xda],
                [0xf0, 0xf4, 0xf8],
                [0x8a, 0x9b, 0xa8],
            ),
            ThemePreset::Debian => Self::from_tokens(
                [0x1a, 0x0e, 0x14],
                [0x25, 0x15, 0x1d],
                [0x2f, 0x1b, 0x25],
                [0x4b, 0x2b, 0x39],
                [0xd7, 0x0a, 0x53],
                [0xf7, 0xe8, 0xee],
                [0xb1, 0x8b, 0x99],
            ),
            ThemePreset::Arch => Self::from_tokens(
                [0x0d, 0x14, 0x1a],
                [0x13, 0x1d, 0x26],
                [0x1a, 0x27, 0x33],
                [0x29, 0x3e, 0x4f],
                [0x17, 0x93, 0xd1],
                [0xe6, 0xf2, 0xf8],
                [0x7f, 0x9c, 0xb1],
            ),
            ThemePreset::Paper => Self::from_tokens(
                [0xf5, 0xf1, 0xe8],
                [0xec, 0xe7, 0xd9],
                [0xff, 0xfd, 0xf5],
                [0xd8, 0xd0, 0xbc],
                [0xc0, 0x48, 0x14],
                [0x3a, 0x34, 0x28],
                [0x8a, 0x80, 0x68],
            ),
            ThemePreset::Snow => Self::from_tokens(
                [0xed, 0xf1, 0xf4],
                [0xe2, 0xe8, 0xed],
                [0xfa, 0xfc, 0xfd],
                [0xc6, 0xd2, 0xdb],
                [0x2b, 0x7b, 0xb8],
                [0x2a, 0x34, 0x3b],
                [0x6e, 0x7e, 0x8c],
            ),
            ThemePreset::Sage => Self::from_tokens(
                [0xec, 0xf4, 0xec],
                [0xde, 0xea, 0xde],
                [0xf7, 0xfb, 0xf7],
                [0xc2, 0xd4, 0xc2],
                [0x3d, 0x8b, 0x4f],
                [0x2c, 0x36, 0x2c],
                [0x6e, 0x80, 0x6e],
            ),
            ThemePreset::Custom => Self::from_tokens(
                config.custom_background,
                config.custom_panel,
                config.custom_card,
                config.custom_border,
                config.custom_accent,
                config.custom_text,
                config.custom_muted,
            ),
        };
        theme.card_alpha = config.card_opacity.clamp(0.0, 1.0);
        theme
    }

    fn from_tokens(
        background: [u8; 3],
        panel: [u8; 3],
        card: [u8; 3],
        border: [u8; 3],
        accent: [u8; 3],
        text: [u8; 3],
        muted: [u8; 3],
    ) -> Self {
        let background = color_from_rgb(background);
        let panel = color_from_rgb(panel);
        let card = color_from_rgb(card);
        let border = color_from_rgb(border);
        let accent = color_from_rgb(accent);
        let text = color_from_rgb(text);
        let muted = color_from_rgb(muted);
        let accent_text = if color_luma(accent) > 0.55 {
            egui::Color32::from_rgb(0x0d, 0x0d, 0x0d)
        } else {
            egui::Color32::from_rgb(0xf5, 0xf5, 0xf5)
        };

        Self {
            background,
            sidebar: panel,
            card,
            control: mix_color(card, accent, 0.08),
            control_hover: mix_color(card, accent, 0.16),
            border,
            border_hover: mix_color(border, accent, 0.45),
            accent,
            accent_text,
            text,
            muted,
            subtle: mix_color(muted, background, 0.35),
            warning: egui::Color32::from_rgb(255, 180, 80),
            card_alpha: 1.0,
        }
    }
}

fn color_from_rgb(rgb: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn color_luma(color: egui::Color32) -> f32 {
    (0.2126 * color.r() as f32 + 0.7152 * color.g() as f32 + 0.0722 * color.b() as f32) / 255.0
}

fn mix_color(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    lerp_color(from, to, t.clamp(0.0, 1.0))
}

fn themed_alpha(color: egui::Color32, alpha: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Full-window wallpaper backdrop. Painted into the background layer - the same
/// layer the panels draw into - before any panel is shown, so the image runs
/// edge to edge behind the title bar, the dock and every card, and every panel
/// above it only paints its own content.
fn paint_window_backdrop(
    ctx: &egui::Context,
    theme: UiTheme,
    wallpaper: Option<&egui::TextureHandle>,
    opacity: f32,
) {
    let rect = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    // The theme background stays the base, exactly as the central panel used to
    // be, so the image blends onto the same color it always did. With no image
    // this is the only shape, and the window is the solid theme color.
    painter.rect_filled(rect, 0.0, theme.background);
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    if let Some(tex) = wallpaper {
        if alpha > 0 {
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::from_white_alpha(alpha),
            );
        }
    }
}

/// The dock is a card like the section cards, so it keeps the same
/// `PANEL_INSET` margin from the window edges that the content cards keep from
/// their panel edges.
fn dock_card_rect(panel: egui::Rect) -> egui::Rect {
    panel.shrink(PANEL_INSET)
}

/// Card fill: one source for every card-like surface (section cards, the dock,
/// the title pill), so one Cards opacity slider drives them all and the
/// wallpaper shows through them equally.
fn card_fill(theme: UiTheme) -> egui::Color32 {
    themed_alpha(theme.card, (theme.card_alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

/// The title and the pill it sits on. Both are painted, never widgets: the
/// whole strip stays HTCAPTION in `window_chrome.rs`, so dragging and the
/// double click are unaffected.
struct TitleLayout {
    pill: egui::Rect,
    text: egui::Pos2,
    clip: egui::Rect,
}

/// Left-aligned title on a fully rounded pill: the pill starts
/// `TITLE_TEXT_INSET` from the bar's left edge, wraps the text with
/// `TITLE_PILL_PAD_X` / `TITLE_PILL_PAD_Y` padding and is centered vertically in
/// the bar; the text sits one padding inside the pill. Pill and text share one
/// clip short of the window buttons, so neither can paint over them at a narrow
/// width.
fn title_layout(bar: egui::Rect, galley: &egui::Galley) -> TitleLayout {
    let buttons_left = bar.right() - TITLE_BAR_BTN_WIDTH * 3.0;
    let clip = egui::Rect::from_min_max(
        egui::pos2(bar.left() + 8.0, bar.top()),
        egui::pos2(
            (buttons_left - 4.0).max(bar.left() + 8.0),
            bar.bottom(),
        ),
    );
    let pill = egui::Rect::from_min_size(
        egui::pos2(
            bar.left() + TITLE_TEXT_INSET,
            bar.center().y - (galley.size().y / 2.0 + TITLE_PILL_PAD_Y),
        ),
        egui::vec2(
            galley.size().x + TITLE_PILL_PAD_X * 2.0,
            galley.size().y + TITLE_PILL_PAD_Y * 2.0,
        ),
    );
    TitleLayout {
        pill,
        text: egui::pos2(
            pill.left() + TITLE_PILL_PAD_X,
            bar.center().y - galley.size().y / 2.0,
        ),
        clip,
    }
}

fn set_active_theme(ctx: &egui::Context, theme: UiTheme) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(UI_THEME_ID_SOURCE), theme));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TitleButtonIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn title_bar_button(
    ui: &mut egui::Ui,
    theme: UiTheme,
    icon: TitleButtonIcon,
    hover_fill: egui::Color32,
    hover_text: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(TITLE_BAR_BTN_WIDTH, TITLE_BAR_HEIGHT),
        egui::Sense::click(),
    );

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.1);
        if hover_t > 0.0 {
            ui.painter()
                .rect_filled(rect, 0.0, themed_alpha(hover_fill, (220.0 * hover_t) as u8));
        }
        let icon_color = if response.hovered() {
            hover_text
        } else {
            theme.muted
        };
        let c = rect.center();
        let stroke = egui::Stroke::new(1.0_f32, icon_color);
        let s = 5.0; // All icons have matching 10px dimensions

        match icon {
            TitleButtonIcon::Minimize => {
                ui.painter()
                    .line_segment([egui::pos2(c.x - s, c.y), egui::pos2(c.x + s, c.y)], stroke);
            }
            TitleButtonIcon::Maximize => {
                let r = egui::Rect::from_center_size(c, egui::vec2(s * 2.0, s * 2.0));
                ui.painter().rect_stroke(r, 0.0, stroke);
            }
            TitleButtonIcon::Restore => {
                let front = egui::Rect::from_min_max(
                    egui::pos2(c.x - s, c.y - 2.0),
                    egui::pos2(c.x + 2.0, c.y + s),
                );
                ui.painter().rect_stroke(front, 0.0, stroke);
                ui.painter().line_segment(
                    [egui::pos2(c.x - 2.0, c.y - s), egui::pos2(c.x + s, c.y - s)],
                    stroke,
                );
                ui.painter().line_segment(
                    [egui::pos2(c.x + s, c.y - s), egui::pos2(c.x + s, c.y + 2.0)],
                    stroke,
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x - 2.0, c.y - s),
                        egui::pos2(c.x - 2.0, c.y - 2.0),
                    ],
                    stroke,
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x + 2.0, c.y + 2.0),
                        egui::pos2(c.x + s, c.y + 2.0),
                    ],
                    stroke,
                );
            }
            TitleButtonIcon::Close => {
                let close_stroke = egui::Stroke::new(1.2_f32, icon_color);
                ui.painter().line_segment(
                    [egui::pos2(c.x - s, c.y - s), egui::pos2(c.x + s, c.y + s)],
                    close_stroke,
                );
                ui.painter().line_segment(
                    [egui::pos2(c.x - s, c.y + s), egui::pos2(c.x + s, c.y - s)],
                    close_stroke,
                );
            }
        }
    }

    response
}

fn render_custom_title_bar(ctx: &egui::Context, theme: UiTheme, wallpapered: bool) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    // Keep title short so it never crowds the window buttons.
    // Full version is shown in the sidebar footer.
    let title = "nztool oar";
    let close_hover = egui::Color32::from_rgb(232, 17, 35);
    // A wallpaper runs through the bar; without one the bar keeps the solid
    // panel fill and its divider of the plain theme.
    let bar_fill = if wallpapered {
        egui::Color32::TRANSPARENT
    } else {
        theme.sidebar
    };

    egui::TopBottomPanel::top("custom_title_bar")
        .exact_height(TITLE_BAR_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::none().fill(bar_fill))
        .show(ctx, |ui| {
            let bar_rect = ui.max_rect();
            if !wallpapered {
                ui.painter().hline(
                    bar_rect.x_range(),
                    bar_rect.bottom(),
                    egui::Stroke::new(1.0_f32, theme.border),
                );
            }

            // The title sits on a pill, painted on the bar itself.
            // Dragging and double-click live in the window procedure (the whole
            // strip is HTCAPTION up to the buttons), so a painted title neither
            // blocks the drag handle nor swallows the double click.
            let font = egui::FontId::proportional(12.5);
            let galley = ui
                .painter()
                .layout_no_wrap(title.to_owned(), font, theme.text);
            let layout = title_layout(bar_rect, &galley);
            // One painter, one clip: the pill is cut short with the text when
            // the window gets narrow, so neither reaches the buttons.
            let painter = ui.painter().with_clip_rect(layout.clip);
            painter.rect(
                layout.pill,
                // Fully rounded: corner radius is half the pill height.
                layout.pill.height() / 2.0,
                card_fill(theme),
                egui::Stroke::new(1.0_f32, theme.border),
            );
            painter.galley(layout.text, galley, theme.text);

            // Window buttons stay on the right edge: close, maximize, minimize.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                if title_bar_button(
                    ui,
                    theme,
                    TitleButtonIcon::Close,
                    close_hover,
                    egui::Color32::WHITE,
                )
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                let max_icon = if maximized {
                    TitleButtonIcon::Restore
                } else {
                    TitleButtonIcon::Maximize
                };
                if title_bar_button(ui, theme, max_icon, theme.control_hover, theme.text).clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }

                if title_bar_button(
                    ui,
                    theme,
                    TitleButtonIcon::Minimize,
                    theme.control_hover,
                    theme.text,
                )
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            });
        });
}

/// Dock footer role line, exactly as it is rendered: `role: USER`,
/// `role: TESTER` or `role: DEV` for the license role in force.
pub fn role_footer_text(role: crate::license::Role) -> &'static str {
    match role {
        crate::license::Role::Developer => "role: DEV",
        crate::license::Role::Tester => "role: TESTER",
        crate::license::Role::User => "role: USER",
    }
}

/// The tier half of [`role_footer_text`], painted in the footer's mute tone.
fn role_footer_label(role: crate::license::Role) -> &'static str {
    match role {
        crate::license::Role::Developer => "DEV",
        crate::license::Role::Tester => "TESTER",
        crate::license::Role::User => "USER",
    }
}

/// Left icon dock. It is a card in the section-card system: same fill source,
/// same radius, the same `PANEL_INSET` margins from the window edges, and the
/// same Cards opacity, so the wallpaper shows through it exactly like through a
/// section card. Returns the tab that was clicked, if any.
fn render_sidebar(
    ctx: &egui::Context,
    theme: UiTheme,
    active_tab: usize,
    role: crate::license::Role,
) -> Option<usize> {
    let mut clicked_tab = None;

    egui::SidePanel::left("sidebar")
        .exact_width(SIDEBAR_WIDTH)
        .resizable(false)
        // Transparent panel: the inset card is the only painted surface, so the
        // wallpaper shows in the gutters around it. The panel's own resize line
        // would be a straight divider at the card's right edge, so it is off and
        // the card stroke is the only edge there.
        .frame(egui::Frame::none())
        .show_separator_line(false)
        .show(ctx, |ui| {
            let card_rect = dock_card_rect(ui.max_rect());
            ui.painter().rect(
                card_rect,
                CARD_RADIUS,
                card_fill(theme),
                egui::Stroke::new(1.0_f32, theme.border),
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                ui.add_space(20.0);

                // Nav icons: (Lucide vector icon, tooltip)
                let tabs: &[(crate::icons::Icon, &str)] = &[
                    (crate::icons::Icon::Home, "Main"),
                    (crate::icons::Icon::Timer, "Timer"),
                    (crate::icons::Icon::Settings, "Advanced"),
                ];

                for (i, (icon, _label)) in tabs.iter().enumerate() {
                    let is_active = active_tab == i;
                    let icon_color = if is_active { theme.accent } else { theme.muted };

                    ui.add_space(8.0);

                    // Row container, as wide as the dock card.
                    let (row_rect, row_response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 44.0),
                        egui::Sense::click(),
                    );
                    if row_response.clicked() {
                        clicked_tab = Some(i);
                    }

                    // Active Background & Indicator & Hover Animation
                    let button_rect =
                        egui::Rect::from_center_size(row_rect.center(), egui::vec2(52.0, 40.0));

                    let hover_t = ui.ctx().animate_bool_with_time(
                        row_response.id,
                        row_response.hovered(),
                        0.12,
                    );
                    let active_t = ui.ctx().animate_bool_with_time(
                        ui.make_persistent_id(format!("tab_active_{}", i)),
                        is_active,
                        0.12,
                    );

                    if active_t > 0.0 {
                        ui.painter().rect_filled(
                            button_rect,
                            10.0, // 10px rounded rect
                            themed_alpha(theme.accent, (20.0 * active_t) as u8),
                        );
                        ui.painter().rect_stroke(
                            button_rect,
                            10.0,
                            egui::Stroke::new(
                                1.0_f32,
                                themed_alpha(theme.accent, (40.0 * active_t) as u8),
                            ),
                        );
                    } else if hover_t > 0.0 {
                        ui.painter().rect_filled(
                            button_rect,
                            10.0,
                            themed_alpha(theme.text, (10.0 * hover_t) as u8),
                        );
                    }

                    // Lucide vector icon centered in row
                    let icon_rect =
                        egui::Rect::from_center_size(row_rect.center(), egui::vec2(22.0, 22.0));
                    crate::icons::paint_icon(
                        ui.painter(),
                        *icon,
                        icon_rect,
                        icon_color,
                        if is_active { 2.0 } else { 1.7 },
                    );
                }

                // Bottom: version + watermark, inside the dock card.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(4.0);

                    // Watermark: the author line, then the license role below
                    ui.hyperlink_to(
                        footer_link_job(
                            "by ",
                            crate::channel::AUTHOR,
                            theme.subtle,
                            theme.muted,
                            10.0,
                        ),
                        crate::channel::profile_url(),
                    );

                    ui.add_space(1.0);

                    // License role in force. The mirror this binary was
                    // published to stays visible in the UPDATES card, so this
                    // footer line is free for the entitlement.
                    ui.label(footer_link_job(
                        "role: ",
                        role_footer_label(role),
                        theme.subtle,
                        theme.muted,
                        9.0,
                    ));

                    ui.add_space(2.0);

                    // Version
                    ui.label(
                        egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .color(theme.subtle)
                            .size(10.0),
                    );

                    ui.add_space(6.0);
                });
            });
        });

    clicked_tab
}

fn active_theme(ui: &egui::Ui) -> UiTheme {
    ui.ctx()
        .data(|d| d.get_temp(egui::Id::new(UI_THEME_ID_SOURCE)))
        .unwrap_or_default()
}

pub fn toggle_ui(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let theme = active_theme(ui);
    let desired_size = egui::vec2(TOGGLE_WIDTH, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_with_time(response.id, *on, 0.15);

        let off_bg = theme.control;
        let on_bg = theme.accent;

        let r = (off_bg.r() as f32 * (1.0 - how_on) + on_bg.r() as f32 * how_on) as u8;
        let g = (off_bg.g() as f32 * (1.0 - how_on) + on_bg.g() as f32 * how_on) as u8;
        let b = (off_bg.b() as f32 * (1.0 - how_on) + on_bg.b() as f32 * how_on) as u8;
        let bg_color = egui::Color32::from_rgb(r, g, b);

        let radius = 0.5 * rect.height();
        let track_stroke =
            egui::Stroke::new(1.0_f32, lerp_color(theme.border, theme.accent, how_on));

        ui.painter().rect(rect, radius, bg_color, track_stroke);

        let circle_radius = radius - 2.5;
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = egui::pos2(circle_x, rect.center().y);

        let off_knob = theme.muted;
        let on_knob = theme.accent_text;
        let kr = (off_knob.r() as f32 * (1.0 - how_on) + on_knob.r() as f32 * how_on) as u8;
        let kg = (off_knob.g() as f32 * (1.0 - how_on) + on_knob.g() as f32 * how_on) as u8;
        let kb = (off_knob.b() as f32 * (1.0 - how_on) + on_knob.b() as f32 * how_on) as u8;
        let knob_color = egui::Color32::from_rgb(kr, kg, kb);

        // Tactile knob shadow
        ui.painter().circle_filled(
            egui::pos2(center.x, center.y + 0.5),
            circle_radius,
            themed_alpha(egui::Color32::BLACK, 40),
        );
        ui.painter()
            .circle_filled(center, circle_radius, knob_color);
    }
    response
}

pub fn custom_toggle(on: &mut bool) -> impl egui::Widget + '_ {
    move |ui: &mut egui::Ui| toggle_ui(ui, on)
}

/// Scrollable page body shared by every view. The horizontal inset is applied
/// once here, so every card sits the same distance from the panel edges and its
/// 1px border and 6px corner radius are fully visible on both sides.
pub fn page_scroll<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .show(ui, |ui| {
            egui::Frame::none()
                .inner_margin(egui::Margin {
                    left: PANEL_INSET,
                    right: PANEL_INSET,
                    top: 0.0,
                    bottom: 0.0,
                })
                .show(ui, add_contents)
                .inner
        })
        .inner
}

pub fn section_card<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let theme = active_theme(ui);
    let card_id = ui.make_persistent_id(title);
    let rect: Option<egui::Rect> = ui.data(|d| d.get_temp(card_id));
    let hovered = rect.is_some_and(|r| ui.rect_contains_pointer(r));
    let hovered_t = ui.ctx().animate_bool_with_time(card_id, hovered, 0.12);

    let stroke_color = lerp_color(theme.border, theme.border_hover, hovered_t);

    let frame = egui::Frame::none()
        .fill(card_fill(theme))
        .stroke(egui::Stroke::new(1.0_f32, stroke_color))
        .rounding(CARD_RADIUS)
        // Half a stroke of outer margin so the painted border never straddles
        // the frame rect; the visible clearance from the panel edge comes from
        // the page inset in `page_scroll`.
        .outer_margin(egui::Margin::same(0.5))
        .inner_margin(egui::Margin {
            left: CARD_PADDING,
            right: CARD_PADDING,
            top: CARD_PADDING + 2.0,
            bottom: CARD_PADDING,
        });

    let inner_response = frame.show(ui, |ui| {
        // A card always spans the full column. `Frame` sizes itself to its
        // content, so a body without a full-width child (a lone label, a lone
        // button, or no body at all) would otherwise render a narrower,
        // left-anchored card instead of a sibling of the cards above it.
        ui.set_min_width(ui.available_width());

        ui.horizontal(|ui| {
            ui.add_space(5.0);
            ui.vertical(|ui| {
                let text_resp = ui.label(
                    egui::RichText::new(title.to_uppercase())
                        .family(egui::FontFamily::Proportional)
                        .size(13.0)
                        .color(theme.text)
                        .strong(),
                );
                let (line_rect, _) = ui.allocate_exact_size(
                    egui::vec2(text_resp.rect.width(), 2.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(line_rect, 0.0, theme.accent);
            });
        });

        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 1.0;

        add_contents(ui)
    });

    ui.data_mut(|d| d.insert_temp(card_id, inner_response.response.rect));
    inner_response.inner
}

/// Renders a keybind input button
pub fn keybind_field(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let theme = active_theme(ui);
    let desired_size = egui::vec2(KEYBIND_WIDTH, 26.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12);

        let bg = theme.control;
        let stroke_color = lerp_color(theme.border, theme.accent, hover_t);
        ui.painter()
            .rect(rect, 6.0, bg, egui::Stroke::new(1.0_f32, stroke_color));

        let display_text = if text.is_empty() { "bind" } else { text };
        let text_color = if text.is_empty() {
            theme.muted
        } else {
            theme.text
        };

        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            display_text,
            egui::FontId::monospace(12.0),
            text_color,
        );
    }
    response
}

pub fn reset_button(ui: &mut egui::Ui) -> egui::Response {
    let theme = active_theme(ui);
    let desired_size = egui::vec2(24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12);

        let bg = theme.control;
        let stroke_color = lerp_color(theme.border, theme.accent, hover_t);
        ui.painter()
            .rect(rect, 4.0, bg, egui::Stroke::new(1.0_f32, stroke_color));

        let icon_color = lerp_color(theme.muted, theme.text, hover_t);
        let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(13.0, 13.0));
        crate::icons::paint_icon(
            ui.painter(),
            crate::icons::Icon::Refresh,
            icon_rect,
            icon_color,
            1.6,
        );
    }
    response
}

pub fn settings_row<R>(
    ui: &mut egui::Ui,
    label: &str,
    add_widget: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let theme = active_theme(ui);
    let desired_size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |row_ui| {
        let font_id = egui::FontId::proportional(12.0);
        let galley = row_ui
            .painter()
            .layout_no_wrap(label.to_owned(), font_id, theme.muted);
        let label_w = galley.size().x;

        let label_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        row_ui.painter().galley(label_pos, galley, theme.muted);

        let right_rect = egui::Rect::from_min_max(
            egui::pos2((rect.left() + label_w + 6.0).min(rect.right()), rect.top()),
            rect.max,
        );

        row_ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |right_ui| add_widget(right_ui),
        )
    })
    .inner
    .inner
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let theme = active_theme(ui);
    let btn = egui::Button::new(egui::RichText::new(text).color(theme.accent_text).strong())
        .fill(theme.accent)
        .rounding(6.0);
    ui.add(btn)
}

pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Option<crate::icons::Icon>,
    text: &str,
    exact_size: Option<egui::Vec2>,
    primary: bool,
) -> egui::Response {
    let theme = active_theme(ui);
    let font_id = egui::FontId::proportional(12.0);
    let text_color = if primary {
        theme.accent_text
    } else {
        theme.text
    };
    let text_galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_id, text_color);

    let icon_width = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() {
        6.0
    } else {
        0.0
    };
    let content_width = text_galley.size().x + icon_width + gap;

    let desired_size = if let Some(sz) = exact_size {
        sz
    } else {
        egui::vec2(content_width + 16.0, 24.0)
    };

    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12);

        let (bg, stroke) = if primary {
            let bg_hover = mix_color(theme.accent, egui::Color32::WHITE, 0.15);
            let bg = lerp_color(theme.accent, bg_hover, hover_t);
            (bg, egui::Stroke::NONE)
        } else {
            let bg = lerp_color(theme.control, theme.control_hover, hover_t);
            let border_c = lerp_color(theme.border, theme.border_hover, hover_t);
            (bg, egui::Stroke::new(1.0_f32, border_c))
        };

        ui.painter().rect(rect, 6.0, bg, stroke);

        let mut cur_x = rect.center().x - (content_width / 2.0);
        let center_y = rect.center().y;

        if let Some(ic) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(cur_x + icon_width / 2.0, center_y),
                egui::vec2(13.0, 13.0),
            );
            crate::icons::paint_icon(ui.painter(), ic, icon_rect, text_color, 1.5);
            cur_x += icon_width + gap;
        }

        if !text.is_empty() {
            let text_pos = egui::pos2(cur_x, center_y - text_galley.size().y / 2.0);
            ui.painter().galley(text_pos, text_galley, text_color);
        }
    }

    response
}

fn theme_color_row(ui: &mut egui::Ui, label: &str, color: &mut [u8; 3]) -> bool {
    settings_row(ui, label, |ui| ui.color_edit_button_srgb(color)).changed()
}

fn render_theme_card(
    ui: &mut egui::Ui,
    s: &mut AppState,
    bg_size: Option<[usize; 2]>,
    bg_gif_frames: Option<usize>,
    bg_error: Option<&str>,
    bg_loading: bool,
) -> ThemeCardAction {
    let mut action = ThemeCardAction::None;
    section_card(ui, "Theme", |ui| {
        let previous_preset = s.theme.preset;
        let has_background_image = !s.theme.background_image_path.trim().is_empty();
        settings_row(ui, "Preset:", |ui| {
            egui::ComboBox::from_id_salt("theme_preset_select")
                .selected_text(s.theme.preset.to_string())
                .show_ui(ui, |ui| {
                    for preset in ThemePreset::all_sorted() {
                        if preset == ThemePreset::FromBackground && !has_background_image {
                            // Permanent entry, but without a picture there is
                            // nothing to derive colors from: show it greyed out.
                            ui.add_enabled(
                                false,
                                egui::SelectableLabel::new(
                                    s.theme.preset == preset,
                                    preset.to_string(),
                                ),
                            )
                            .on_disabled_hover_text(
                                "Pick a background image first (Theme > Image).",
                            );
                            ui.label(
                                egui::RichText::new("needs a background image")
                                    .size(10.0)
                                    .color(theme_muted(ui)),
                            );
                        } else {
                            ui.selectable_value(&mut s.theme.preset, preset, preset.to_string());
                        }
                    }
                });
        });

        if s.theme.preset != previous_preset {
            s.save_config_logged();
            ui.ctx().request_repaint();
            if s.theme.preset == ThemePreset::FromBackground {
                action = ThemeCardAction::RegenerateTheme;
            }
        }

        if s.theme.preset == ThemePreset::Custom {
            let mut changed = false;
            changed |= theme_color_row(ui, "Background:", &mut s.theme.custom_background);
            changed |= theme_color_row(ui, "Panel:", &mut s.theme.custom_panel);
            changed |= theme_color_row(ui, "Card:", &mut s.theme.custom_card);
            changed |= theme_color_row(ui, "Border:", &mut s.theme.custom_border);
            changed |= theme_color_row(ui, "Accent:", &mut s.theme.custom_accent);
            changed |= theme_color_row(ui, "Text:", &mut s.theme.custom_text);
            changed |= theme_color_row(ui, "Muted:", &mut s.theme.custom_muted);

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if icon_button(
                    ui,
                    Some(crate::icons::Icon::Refresh),
                    "Reset Custom",
                    None,
                    false,
                )
                .clicked()
                {
                    let bg_path = s.theme.background_image_path.clone();
                    let bg_opacity = s.theme.background_image_opacity;
                    let generated_palette = s.theme.generated_palette;
                    s.theme = ThemeConfig {
                        preset: ThemePreset::Custom,
                        ..ThemeConfig::default()
                    };
                    s.theme.background_image_path = bg_path;
                    s.theme.background_image_opacity = bg_opacity;
                    // Colors derived from the wallpaper are not a custom color
                    // the user reset: keep them for the "From Background" entry.
                    s.theme.generated_palette = generated_palette;
                    changed = true;
                }
            });

            if changed {
                s.save_config_logged();
                ui.ctx().request_repaint();
            }
        }

        ui.add_space(4.0);
        let mut cards_changed = false;
        settings_row(ui, "Cards:", |ui| {
            let resp = ui.add(egui::Slider::new(&mut s.theme.card_opacity, 0.1..=1.0));
            cards_changed = resp.changed();
        });
        if cards_changed {
            s.theme.card_opacity = s.theme.card_opacity.clamp(0.1, 1.0);
            s.save_config_logged();
            ui.ctx().request_repaint();
        }
        let mut opacity_changed = false;
        settings_row(ui, "Opacity:", |ui| {
            let resp = ui.add(egui::Slider::new(
                &mut s.theme.background_image_opacity,
                0.1..=1.0,
            ));
            opacity_changed = resp.changed();
        });
        if opacity_changed {
            s.theme.background_image_opacity = s.theme.background_image_opacity.clamp(0.1, 1.0);
            s.save_config_logged();
        }

        ui.add_space(4.0);
        ui.colored_label(
            theme_muted(ui),
            egui::RichText::new("BACKGROUND PICTURE").strong(),
        );
        ui.add_space(2.0);
        let mut browse_clicked = false;
        let path_resp = settings_row(ui, "Image:", |ui| {
            // Right-to-left row: button first so it docks right of the field.
            if icon_button(
                ui,
                Some(crate::icons::Icon::Folder),
                "Browse...",
                None,
                false,
            )
            .clicked()
            {
                browse_clicked = true;
            }
            ui.text_edit_singleline(&mut s.theme.background_image_path)
        });
        let path_confirmed =
            path_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            if browse_clicked
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose background picture")
                    .add_filter("Images", &["png", "jpg", "jpeg", "gif"])
                    .pick_file()
            {
                s.theme.background_image_path = path.to_string_lossy().to_string();
                s.save_config_logged();
                action = ThemeCardAction::ReloadBg;
                ui.ctx().request_repaint();
            }
            if icon_button(ui, Some(crate::icons::Icon::Check), "Apply", None, true).clicked()
                || path_confirmed
            {
                s.save_config_logged();
                action = ThemeCardAction::ReloadBg;
                ui.ctx().request_repaint();
            }
            if icon_button(ui, Some(crate::icons::Icon::Trash), "Clear", None, false).clicked() {
                s.theme.background_image_path.clear();
                s.save_config_logged();
                action = ThemeCardAction::ClearBg;
                ui.ctx().request_repaint();
            }
            if bg_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Loading...")
                            .color(theme_muted(ui))
                            .size(11.0),
                    );
                });
            } else if let Some(frames) = bg_gif_frames {
                ui.label(
                    egui::RichText::new(format!(
                        "GIF {}x{} · {} frames",
                        bg_size.map(|s| s[0]).unwrap_or(0),
                        bg_size.map(|s| s[1]).unwrap_or(0),
                        frames
                    ))
                    .color(theme_muted(ui))
                    .size(11.0),
                );
            } else if let Some([w, h]) = bg_size {
                ui.label(
                    egui::RichText::new(format!("Loaded {w}x{h}"))
                        .color(theme_muted(ui))
                        .size(11.0),
                );
            }
        });
        // GIF-only override: keep playing while minimized/unfocused.
        let path_is_gif = is_gif_path(s.theme.background_image_path.trim().trim_matches('"'));
        if path_is_gif {
            settings_row(ui, "Always animate:", |ui| {
                let mut always = s.theme.background_gif_always_animate;
                let resp = ui.add(custom_toggle(&mut always));
                if resp.changed() {
                    s.theme.background_gif_always_animate = always;
                    s.save_config_logged();
                    ui.ctx().request_repaint();
                }
                resp
            });
        }
        if let Some(err) = bg_error {
            ui.colored_label(
                egui::Color32::from_rgb(255, 120, 120),
                egui::RichText::new(err).size(11.0),
            );
        } else if s.theme.background_image_path.trim().is_empty() {
            ui.label(
                egui::RichText::new("Use Browse or paste a .png/.jpg/.gif path, then Apply.")
                    .color(theme_muted(ui))
                    .size(11.0),
            );
        }
    });
    action
}

fn theme_muted(ui: &egui::Ui) -> egui::Color32 {
    active_theme(ui).muted
}

pub struct RowAction {
    pub bind_clicked: bool,
    pub reset_clicked: bool,
}

/// Action requested by the Theme card (applied by `update()` after the
/// panels are drawn, since the card cannot borrow the whole app while the
/// state lock is held).
enum ThemeCardAction {
    None,
    ReloadBg,
    ClearBg,
    /// "From Background" was just selected: derive the palette from the
    /// already-loaded wallpaper.
    RegenerateTheme,
}

pub fn feature_row(ui: &mut egui::Ui, label: &str, bind_text: &str, is_on: &mut bool) -> RowAction {
    let theme = active_theme(ui);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Sense::hover(),
    );

    let mut action = RowAction {
        bind_clicked: false,
        reset_clicked: false,
    };

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |row_ui| {
        row_ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |left_ui| {
                left_ui.add_sized(
                    egui::vec2(LABEL_WIDTH, ROW_HEIGHT),
                    egui::Label::new(egui::RichText::new(label).color(theme.muted).size(12.0)),
                );
            },
        );

        row_ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |right_ui| {
                right_ui.add(custom_toggle(is_on));
                right_ui.add_space(CONTROL_GAP);

                if reset_button(right_ui).clicked() {
                    action.reset_clicked = true;
                }
                right_ui.add_space(CONTROL_GAP);

                if keybind_field(right_ui, bind_text).clicked() {
                    action.bind_clicked = true;
                }
            },
        );
    });

    action
}
pub fn render_feature_group(
    ui: &mut egui::Ui,
    s: &mut AppState,
    group_idx: usize,
) -> Option<FeatureId> {
    let mut bind_clicked_feature = None;
    if let Some((group_name, group_ids)) = FEATURE_GROUPS.get(group_idx) {
        ui.add_space(CARD_SPACING);
        section_card(ui, group_name, |ui| {
            for &feature_id in *group_ids {
                if let Some(i) = s.features.iter().position(|f| f.id == feature_id) {
                    let label = format!("{}:", s.features[i].name);
                    let mut is_on = s.features[i].enabled;

                    let bind_text = if s.features[i].selecting {
                        "...".to_string()
                    } else if let Some(k) = s.features[i].bind_key {
                        k.to_string()
                    } else if s.features[i].id == FeatureId::AutoRestart {
                        "-".to_string()
                    } else {
                        "".to_string()
                    };

                    let prev_enabled = is_on;

                    let action = feature_row(ui, &label, &bind_text, &mut is_on);

                    if action.bind_clicked {
                        s.features[i].selecting = true;
                        bind_clicked_feature = Some(feature_id);
                    }

                    if action.reset_clicked {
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
                        s.save_config_logged();
                    }

                    if is_on != prev_enabled {
                        s.features[i].enabled = is_on;
                        if s.features[i].bind_key.is_none()
                            && s.features[i].id != FeatureId::AutoRestart
                        {
                            s.features[i].enabled = false;
                        } else if !s.features[i].enabled {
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
                        s.save_config_logged();
                    }
                }
            }
        });
    }
    bind_clicked_feature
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
    /// Last window level sent to winit; avoids re-applying z-order every frame.
    pub last_window_level: Option<egui::WindowLevel>,
    pub bind_conflict_message: Option<String>,
    /// Portable preset-code UI state. Kept here, never in SerializableConfig.
    pub preset_code_input: String,
    pub preset_code_status: Option<String>,
    pub preset_code_status_is_error: bool,
    /// License card input, and the result of the last Apply/Remove.
    pub license_input: String,
    pub license_message: Option<(bool, String)>,
    pub bg_texture: Option<egui::TextureHandle>,
    pub bg_error: Option<String>,
    pub bg_reload_requested: bool,
    pub bg_loading: bool,
    pub bg_load_id: u64,
    pub bg_receiver: Option<mpsc::Receiver<BackgroundLoadResult>>,
    pub bg_gif: Option<BackgroundGif>,
    pub bg_gif_frame: usize,
    /// Accumulated VISIBLE time of the animation. Unlike a start `Instant`,
    /// this freezes while the window is minimized (see advance block).
    pub bg_gif_clock_ms: u64,
    pub bg_gif_last_tick: Option<std::time::Instant>,
    /// At most 64x64 pixels of the current wallpaper, kept so the
    /// "From Background" palette can be regenerated without re-reading the file.
    pub bg_sample: Option<Vec<[u8; 3]>>,
    /// Regenerate the "From Background" palette as soon as the next wallpaper
    /// load finishes (the picture changed while that theme was active).
    pub bg_palette_pending: bool,
    /// Owns the Discord IPC worker thread; see `crate::discord`.
    pub presence: crate::discord::DiscordPresence,
}

pub enum LoadedBackground {
    Gif(BackgroundGif),
    Still(egui::ColorImage),
}

pub struct BackgroundLoadResult {
    pub load_id: u64,
    pub result: Result<LoadedBackground, String>,
}

impl KeyBindApp {
    /// Stores a palette generated from the cached wallpaper sample and persists
    /// it, so "From Background" keeps its colors across restarts. Never rereads
    /// the picture: the sample is the one taken when the image was decoded.
    fn apply_background_palette(sample: Option<&[[u8; 3]]>, s: &mut AppState) {
        let Some(sample) = sample else {
            return;
        };
        s.theme.generated_palette = crate::bg_theme::palette_from_sample(sample);
        s.theme.preset = ThemePreset::FromBackground;
        s.save_config_logged();
    }

    pub fn new(state: Arc<Mutex<AppState>>) -> Self {
        // The presence worker starts with the saved option, so a disabled card
        // never flashes a payload before the first frame reaches `set_enabled`.
        let discord_enabled = state
            .lock()
            .map(|s| s.discord_presence_enabled)
            .unwrap_or(true);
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
            last_window_level: None,
            bind_conflict_message: None,
            preset_code_input: String::new(),
            preset_code_status: None,
            preset_code_status_is_error: false,
            license_input: String::new(),
            license_message: None,
            bg_texture: None,
            bg_error: None,
            bg_loading: false,
            bg_load_id: 0,
            bg_receiver: None,
            bg_gif: None,
            bg_gif_frame: 0,
            bg_gif_clock_ms: 0,
            bg_gif_last_tick: None,
            bg_sample: None,
            bg_palette_pending: false,
            presence: crate::discord::DiscordPresence::new(discord_enabled),
            // Asynchronously load the saved picture (if any) on first paint.
            bg_reload_requested: true,
        }
    }
}

/// Loads a user-supplied background picture into an egui image.
/// Large files are downscaled so the GPU texture stays reasonable.
fn load_background_image(path: &str) -> Result<egui::ColorImage, String> {
    let img = image::open(path).map_err(|e| format!("Failed to open image: {e}"))?;
    let img = img.thumbnail(1280, 720);
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let raw = rgba.into_raw();
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, &raw))
}

/// Animated background: composited GIF frames with per-frame delays.
/// GIFs are streamed, downscaled and capped in frame count so RAM usage
/// stays minimal (~20-60 MB instead of hundreds). Frames are held in Arc
/// to allow zero-copy GPU texture updates during animation.
pub struct BackgroundGif {
    pub frames: Vec<Arc<egui::ColorImage>>,
    pub delays_ms: Vec<u64>,
    pub total_ms: u64,
}

impl BackgroundGif {
    fn frame_index(&self, elapsed_ms: u64) -> usize {
        if self.frames.is_empty() || self.total_ms == 0 {
            return 0;
        }
        let mut t = elapsed_ms % self.total_ms;
        for (i, &d) in self.delays_ms.iter().enumerate() {
            if t < d {
                return i;
            }
            t -= d;
        }
        0
    }

    /// Milliseconds from `elapsed_ms` until the currently shown frame ends.
    fn ms_until_next_frame(&self, elapsed_ms: u64) -> u64 {
        if self.frames.is_empty() || self.total_ms == 0 {
            return 250;
        }
        let mut t = elapsed_ms % self.total_ms;
        for &d in &self.delays_ms {
            if t < d {
                return d - t;
            }
            t -= d;
        }
        self.delays_ms.first().copied().unwrap_or(250)
    }
}

/// Converts an `image` frame delay to milliseconds.
/// `numer_denom_ms` is a ratio OF milliseconds: (10, 1) == 10ms.
fn gif_frame_delay_ms(delay: image::Delay) -> u64 {
    let (num, denom) = delay.numer_denom_ms();
    if denom == 0 {
        return 100;
    }
    (num as u64 / denom as u64).clamp(20, 10_000)
}

/// Decodes frames of a GIF using streaming to avoid buffering full-res
/// images in RAM. Unneeded high-FPS frames are combined to maintain ~30 FPS,
/// cutting CPU resize time and RAM by 50% while preserving smooth playback.
fn load_background_gif(path: &str) -> Result<BackgroundGif, String> {
    use image::AnimationDecoder;
    let file = std::fs::File::open(path).map_err(|e| format!("Failed to open gif: {e}"))?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
        .map_err(|e| format!("Failed to decode gif: {e}"))?;

    let mut frames: Vec<Arc<egui::ColorImage>> = Vec::new();
    let mut delays_ms: Vec<u64> = Vec::new();

    // Normalizes animation to max ~33 FPS to save memory and CPU
    let min_delay_ms: u64 = 30;
    let max_frames: usize = 120;
    let mut pending_delay_ms: u64 = 0;

    for frame_res in decoder.into_frames() {
        let frame = frame_res.map_err(|e| format!("Failed to decode gif frame: {e}"))?;
        let delay_ms = gif_frame_delay_ms(frame.delay());
        pending_delay_ms += delay_ms;

        // If not enough time has passed and we already have at least one frame,
        // merge delay with adjacent frame to maintain target ~30 FPS.
        if pending_delay_ms < min_delay_ms && !frames.is_empty() {
            continue;
        }

        let buffer = frame.into_buffer();
        let (w, h) = buffer.dimensions();

        // Downscale GIF frame efficiently to fit bounding box (up to 640x384)
        let small_buffer = if w > 640 || h > 384 {
            let scale = (640.0 / w as f32).min(384.0 / h as f32);
            let target_w = ((w as f32 * scale).round() as u32).max(1);
            let target_h = ((h as f32 * scale).round() as u32).max(1);
            image::imageops::thumbnail(&buffer, target_w, target_h)
        } else {
            buffer
        };

        let size = [
            small_buffer.width() as usize,
            small_buffer.height() as usize,
        ];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &small_buffer.into_raw());
        frames.push(Arc::new(color_image));
        delays_ms.push(pending_delay_ms);
        pending_delay_ms = 0;

        if frames.len() >= max_frames {
            break;
        }
    }

    // Attach any trailing delay to the last frame
    if pending_delay_ms > 0
        && let Some(last_delay) = delays_ms.last_mut()
    {
        *last_delay += pending_delay_ms;
    }

    if frames.len() < 2 {
        return Err("Not an animated gif (single frame)".to_string());
    }

    let total_ms = delays_ms.iter().sum();
    Ok(BackgroundGif {
        frames,
        delays_ms,
        total_ms,
    })
}

/// True for `.gif` paths (case-insensitive, quotes already stripped).
fn is_gif_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

fn apply_dark_theme(ctx: &egui::Context, theme: UiTheme) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = theme.background;
    visuals.panel_fill = theme.background;

    let r6 = egui::Rounding::same(6.0);
    visuals.widgets.noninteractive.rounding = r6;
    visuals.widgets.inactive.rounding = r6;
    visuals.widgets.hovered.rounding = r6;
    visuals.widgets.active.rounding = r6;
    visuals.widgets.open.rounding = r6;

    visuals.widgets.noninteractive.bg_fill = theme.background;
    visuals.widgets.inactive.bg_fill = theme.control;
    visuals.widgets.hovered.bg_fill = theme.control_hover;
    visuals.widgets.active.bg_fill = theme.accent;

    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, theme.border);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, theme.border_hover);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, theme.accent_text);

    visuals.selection.bg_fill = themed_alpha(theme.accent, 80);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, theme.accent);

    ctx.set_visuals(visuals);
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
        if let Some(s) = safe_lock(&self.state) {
            let theme = UiTheme::from_config(s.theme.clone());
            let c = theme.background;
            return [
                c.r() as f32 / 255.0,
                c.g() as f32 / 255.0,
                c.b() as f32 / 255.0,
                1.0,
            ];
        }
        [21.0 / 255.0, 21.0 / 255.0, 21.0 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::window_chrome::update_metrics(
            ctx,
            WINDOW_RESIZE_BORDER,
            TITLE_BAR_HEIGHT,
            TITLE_BAR_BTN_WIDTH * 3.0,
        );
        crate::window_chrome::install(frame);

        if let Some(s) = safe_lock(&self.state) {
            let theme = UiTheme::from_config(s.theme.clone());
            set_active_theme(ctx, theme);
            apply_dark_theme(ctx, theme);
        }

        let mut start_download = false;
        let mut open_url_target = None;
        if let Some(state_lock) = UPDATE_STATE.get()
            && let Ok(mut update) = state_lock.lock()
            && update.has_update
            && !update.skipped
        {
            let mut is_open = true;
            egui::Window::new("Update Available")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut is_open)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "A new update ({}) is available.",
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

                    match &update.progress {
                        crate::update::UpdateProgress::Idle => {
                            ui.horizontal(|ui| {
                                if update.download_url.is_some() {
                                    if ui.button("Download").clicked() {
                                        start_download = true;
                                    }
                                }
                                if ui.button("Open release").clicked() {
                                    open_url_target = Some(update.release_url.clone());
                                }
                                if ui.button("Skip").clicked() {
                                    update.skipped = true;
                                }
                            });
                        }
                        crate::update::UpdateProgress::Downloading { downloaded, total } => {
                            let (fraction, text) = if let Some(tot) = total {
                                let f = (*downloaded as f32) / (*tot as f32);
                                (
                                    f.clamp(0.0, 1.0),
                                    format!(
                                        "{:.1} MB / {:.1} MB ({:.0}%)",
                                        *downloaded as f64 / 1_048_576.0,
                                        *tot as f64 / 1_048_576.0,
                                        f * 100.0
                                    ),
                                )
                            } else {
                                (0.5, format!("{:.1} MB", *downloaded as f64 / 1_048_576.0))
                            };

                            ui.add(egui::ProgressBar::new(fraction).text(text).animate(true));
                            ui.add_space(4.0);
                            ui.label("Downloading update...");
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                        crate::update::UpdateProgress::Verifying => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Verifying checksum...");
                            });
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                        crate::update::UpdateProgress::ReadyToRestart => {
                            ui.label("Update installed. Restarting...");
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                        crate::update::UpdateProgress::Failed(err) => {
                            ui.colored_label(
                                egui::Color32::from_rgb(230, 80, 80),
                                format!("Update failed: {err}"),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.button("Retry").clicked() {
                                    start_download = true;
                                }
                                if ui.button("Open release").clicked() {
                                    open_url_target = Some(update.release_url.clone());
                                }
                                if ui.button("Skip").clicked() {
                                    update.skipped = true;
                                }
                            });
                        }
                    }
                });
            if !is_open {
                update.skipped = true;
            }
        }

        if start_download {
            crate::update::start_auto_update();
            ctx.request_repaint();
        }
        if let Some(url) = open_url_target {
            open_url(&url);
        }

        let Some(mut s) = safe_lock(&self.state) else {
            error!("Failed to lock state in UI update");
            return;
        };

        crate::window_chrome::update_topmost(s.always_on_top, s.topmost_over_everything);
        // Cheap per frame: the worker observes the timer on its own thread, so the
        // card follows the map even while this window paints nothing (minimized).
        self.presence.set_enabled(s.discord_presence_enabled);
        let desired_level = if s.always_on_top || s.topmost_over_everything {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        if self.last_window_level != Some(desired_level) {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(desired_level));
            self.last_window_level = Some(desired_level);
        }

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
                let feature_id = s.features[idx].id;
                if let Some(conflict) = s.find_bind_owner(bk, feature_id) {
                    self.bind_conflict_message =
                        Some(format!("Bind {:?} is already used by {:?}", bk, conflict));
                    s.features[idx].selecting = false;
                } else {
                    self.bind_conflict_message = None;
                    s.features[idx].bind_key = Some(bk);
                    s.features[idx].selecting = false;
                    s.save_config_logged();
                }
            }
        }

        let theme = UiTheme::from_config(s.theme.clone());
        set_active_theme(ctx, theme);
        apply_dark_theme(ctx, theme);

        // Check for completed background loads from worker thread
        if let Some(rx) = &self.bg_receiver {
            if let Ok(load_result) = rx.try_recv() {
                if load_result.load_id == self.bg_load_id {
                    self.bg_loading = false;
                    self.bg_receiver = None;
                    match load_result.result {
                        Ok(LoadedBackground::Gif(gif)) => {
                            self.bg_gif_clock_ms = 0;
                            self.bg_gif_last_tick = Some(std::time::Instant::now());
                            self.bg_gif_frame = 0;
                            if let Some(first_frame) = gif.frames.first() {
                                self.bg_sample = Some(crate::bg_theme::sample_image(first_frame));
                                self.bg_texture = Some(ctx.load_texture(
                                    "nztool_background",
                                    egui::ImageData::Color(Arc::clone(first_frame)),
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                            self.bg_gif = Some(gif);
                            self.bg_error = None;
                        }
                        Ok(LoadedBackground::Still(img)) => {
                            self.bg_sample = Some(crate::bg_theme::sample_image(&img));
                            self.bg_gif = None;
                            self.bg_gif_frame = 0;
                            self.bg_gif_clock_ms = 0;
                            self.bg_gif_last_tick = None;
                            self.bg_texture = Some(ctx.load_texture(
                                "nztool_background",
                                img,
                                egui::TextureOptions::LINEAR,
                            ));
                            self.bg_error = None;
                        }
                        Err(e) => {
                            self.bg_error = Some(e);
                        }
                    }

                    // A new picture arrived while "From Background" is active, or
                    // the theme was selected before the first picture finished
                    // loading: derive the palette now that the pixels are here.
                    if self.bg_palette_pending {
                        self.bg_palette_pending = false;
                        if s.theme.preset == ThemePreset::FromBackground && self.bg_sample.is_some()
                        {
                            Self::apply_background_palette(self.bg_sample.as_deref(), &mut s);
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }

        // Background picture: loaded on startup and whenever Apply is
        // pressed in the Theme card (typing alone never triggers a load).
        // Loading is fully asynchronous in a background thread so UI never freezes.
        if self.bg_reload_requested {
            self.bg_reload_requested = false;
            self.bg_load_id += 1;
            let current_load_id = self.bg_load_id;
            let path = s
                .theme
                .background_image_path
                .trim()
                .trim_matches('"')
                .to_string();

            if path.is_empty() {
                self.bg_loading = false;
                self.bg_receiver = None;
                self.bg_texture = None;
                self.bg_error = None;
                self.bg_gif = None;
                self.bg_gif_frame = 0;
                self.bg_gif_clock_ms = 0;
                self.bg_gif_last_tick = None;
                self.bg_sample = None;
                self.bg_palette_pending = false;
            } else {
                self.bg_loading = true;
                self.bg_error = None;
                let (tx, rx) = mpsc::channel();
                self.bg_receiver = Some(rx);

                let ctx_clone = ctx.clone();
                let _ = std::thread::Builder::new()
                    .name("bg-image-loader".into())
                    .spawn(move || {
                        let res = if is_gif_path(&path) {
                            match load_background_gif(&path) {
                                Ok(gif) => Ok(LoadedBackground::Gif(gif)),
                                Err(_) => {
                                    // Fall back to still picture if GIF was single frame or decoder failed
                                    load_background_image(&path).map(LoadedBackground::Still)
                                }
                            }
                        } else {
                            load_background_image(&path).map(LoadedBackground::Still)
                        };

                        let _ = tx.send(BackgroundLoadResult {
                            load_id: current_load_id,
                            result: res,
                        });
                        ctx_clone.request_repaint();
                    });
            }
        }

        // Advance animated background: swap in the current GIF frame and
        // schedule a repaint exactly when the next frame is due.
        // While minimized or unfocused the clock freezes (hidden time is
        // never counted), so the gif pauses instead of playing invisibly,
        // unless "Always animate" is on.
        if self.bg_gif.is_some() {
            let always_animate = s.theme.background_gif_always_animate;
            let hidden = ctx.input(|i| {
                // A minimized window is never visible, so never animate it even
                // when "always animate" is set (that option still applies to a
                // visible but unfocused window).
                i.viewport().minimized.unwrap_or(false)
                    || (!always_animate && !i.viewport().focused.unwrap_or(true))
            });
            if hidden {
                self.bg_gif_last_tick = None;
                // Long heartbeat only, so a restore self-heals even if the
                // OS coalesces events; no per-frame wake-ups while hidden.
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                let now = std::time::Instant::now();
                if let Some(last) = self.bg_gif_last_tick {
                    self.bg_gif_clock_ms += now.duration_since(last).as_millis() as u64;
                }
                self.bg_gif_last_tick = Some(now);
                let elapsed_ms = self.bg_gif_clock_ms;
                let (idx, wait_ms) = self
                    .bg_gif
                    .as_ref()
                    .map(|g| (g.frame_index(elapsed_ms), g.ms_until_next_frame(elapsed_ms)))
                    .unwrap_or((0, 250));
                if idx != self.bg_gif_frame {
                    self.bg_gif_frame = idx;
                    if let (Some(gif), Some(tex)) = (self.bg_gif.as_ref(), self.bg_texture.as_mut())
                    {
                        if let Some(frame) = gif.frames.get(idx) {
                            tex.set(
                                egui::ImageData::Color(Arc::clone(frame)),
                                egui::TextureOptions::LINEAR,
                            );
                        }
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(
                    wait_ms.clamp(16, 1000),
                ));
            }
        }

        // One backdrop for the whole window: the theme background with the
        // wallpaper over it, painted before any panel so the dock gutters and
        // the title bar show the same image as the content area.
        let wallpapered = self.bg_texture.is_some();
        paint_window_backdrop(
            ctx,
            theme,
            self.bg_texture.as_ref(),
            s.theme.background_image_opacity,
        );
        render_custom_title_bar(ctx, theme, wallpapered);

        // Dock: an inset card that shares the section cards' fill and Cards
        // opacity, so one slider drives both and the wallpaper shows through
        // both equally.
        if let Some(tab) = render_sidebar(ctx, theme, self.active_tab, s.role()) {
            self.active_tab = tab;
        }

        // Snapshot background state for the Theme card (the card cannot
        // borrow the app while the state lock is held).
        let bg_snapshot_size = self.bg_texture.as_ref().map(|t| t.size());
        let bg_snapshot_error = self.bg_error.clone();
        let bg_snapshot_gif_frames = self.bg_gif.as_ref().map(|g| g.frames.len());
        let bg_snapshot_loading = self.bg_loading;
        let mut theme_action = ThemeCardAction::None;

        egui::CentralPanel::default()
            // Transparent: the backdrop is painted once for the whole window,
            // behind every panel, instead of per panel.
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                page_scroll(ui, |ui| {
                    crate::timer::sync_settings(
                        s.auto_timer_enabled,
                        s.timer_sound_enabled,
                        s.target_time_seconds,
                        s.timer_start_delay_ms,
                        s.custom_success_sound.clone(),
                        s.custom_fail_sound.clone(),
                        s.rodman_flasks_enabled,
                    );
                    crate::overlay::set_overlay_enabled(s.overlay_enabled);
                    crate::overlay::set_overlay_pos(s.overlay_position);

                    if self.active_tab == 0 {
                        if InputState.are_all_macros_disabled() {
                            ui.vertical_centered(|ui| {
                                ui.colored_label(egui::Color32::RED, "ALL MACROS DISABLED");
                            });
                        }

                        if let Some(msg) = &self.bind_conflict_message {
                            ui.vertical_centered(|ui| {
                                ui.colored_label(theme.warning, msg);
                            });
                        }

                        let mut clicked_feature = None;
                        ui.columns(2, |columns| {
                            let left_ui = &mut columns[0];
                            left_ui.vertical(|ui| {
                                if let Some(fid) = render_feature_group(ui, &mut s, 0) {
                                    clicked_feature = Some(fid);
                                }

                                if let Some(fid) = render_feature_group(ui, &mut s, 1) {
                                    clicked_feature = Some(fid);
                                }

                                if let Some(fid) = render_feature_group(ui, &mut s, 2) {
                                    clicked_feature = Some(fid);
                                }
                            });

                            let right_ui = &mut columns[1];
                            right_ui.vertical(|ui| {
                                if let Some(fid) = render_feature_group(ui, &mut s, 3) {
                                    clicked_feature = Some(fid);
                                }

                                if let Some(fid) = render_feature_group(ui, &mut s, 4) {
                                    clicked_feature = Some(fid);
                                }

                                ui.add_space(CARD_SPACING);
                                let preset_code_input = &mut self.preset_code_input;
                                let preset_code_status = &mut self.preset_code_status;
                                let preset_code_status_is_error =
                                    &mut self.preset_code_status_is_error;
                                section_card(ui, "Options", |ui| {

                                    let label_width = 72.0;

                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            egui::vec2(label_width, ROW_HEIGHT),
                                            egui::Label::new(
                                                egui::RichText::new("Preset:")
                                                    .color(theme.muted)
                                                    .size(12.0),
                                            ),
                                        );
                                        let mut selected = s.selected_preset.clone();

                                        let cb_width = ui.available_width();
                                        egui::ComboBox::from_id_salt("preset_select_tab0")
                                            .selected_text(if selected.is_empty() {
                                                "None".to_string()
                                            } else {
                                                selected.clone()
                                            })
                                            .width(cb_width.max(60.0))
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut selected,
                                                    String::new(),
                                                    "None",
                                                );
                                                for preset in &s.presets {
                                                    ui.selectable_value(
                                                        &mut selected,
                                                        preset.clone(),
                                                        preset.clone(),
                                                    );
                                                }
                                            });

                                        s.selected_preset = selected;
                                    });

                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(label_width + ui.spacing().item_spacing.x);
                                        let avail = ui.available_width();
                                        let spacing = ui.spacing().item_spacing.x;
                                        let btn_width = ((avail - spacing * 2.0) / 3.0).max(40.0);
                                        let has_preset = !s.selected_preset.is_empty();

                                        let load_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Play),
                                            "Load",
                                            Some(egui::vec2(btn_width, 24.0)),
                                            false,
                                        );
                                        if load_resp
                                            .on_hover_text("Apply selected preset")
                                            .on_disabled_hover_text("Select a preset first")
                                            .clicked()
                                            && has_preset
                                        {
                                            let to_load = s.selected_preset.clone();
                                            if let Err(e) = s.load_preset(&to_load) {
                                                error!("Failed to load preset: {}", e);
                                            }
                                        }

                                        let save_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Check),
                                            "Save",
                                            Some(egui::vec2(btn_width, 24.0)),
                                            false,
                                        );
                                        if save_resp
                                            .on_hover_text("Overwrite selected preset with current settings")
                                            .on_disabled_hover_text("Select a preset first")
                                            .clicked()
                                            && has_preset
                                        {
                                            let to_save = s.selected_preset.clone();
                                            if let Err(e) = s.save_preset(&to_save) {
                                                error!("Failed to save preset: {}", e);
                                            }
                                            s.refresh_presets();
                                        }

                                        let del_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Trash),
                                            "Delete",
                                            Some(egui::vec2(btn_width, 24.0)),
                                            false,
                                        );
                                        if del_resp
                                            .on_hover_text("Delete selected preset")
                                            .on_disabled_hover_text("Select a preset first")
                                            .clicked()
                                            && has_preset
                                        {
                                            let to_delete = s.selected_preset.clone();
                                            let _ = s.delete_preset(&to_delete);
                                            s.selected_preset = String::new();
                                            s.refresh_presets();
                                        }
                                    });

                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            egui::vec2(label_width, ROW_HEIGHT),
                                            egui::Label::new(
                                                egui::RichText::new("New Name:")
                                                    .color(theme.muted)
                                                    .size(12.0),
                                            ),
                                        );
                                        let create_btn_width = 58.0;
                                        let spacing = ui.spacing().item_spacing.x;
                                        let text_width = (ui.available_width() - create_btn_width - spacing).max(40.0);
                                        ui.add_sized(
                                            [text_width, ROW_HEIGHT],
                                            egui::TextEdit::singleline(&mut s.preset_name_input)
                                                .hint_text("Preset name"),
                                        );
                                        let btn_clicked = ui
                                            .add_sized([create_btn_width, ROW_HEIGHT], egui::Button::new("Create"))
                                            .clicked();
                                        if btn_clicked {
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

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            egui::vec2(label_width, ROW_HEIGHT),
                                            egui::Label::new(
                                                egui::RichText::new("Code:")
                                                    .color(theme.muted)
                                                    .size(12.0),
                                            ),
                                        );
                                        let has_preset = !s.selected_preset.is_empty();
                                        let copy_width = ui.available_width();
                                        let copy_resp = ui
                                            .add_enabled_ui(has_preset, |ui| {
                                                icon_button(
                                                    ui,
                                                    None,
                                                    "Copy code",
                                                    Some(egui::vec2(copy_width, ROW_HEIGHT)),
                                                    false,
                                                )
                                            })
                                            .inner;
                                        if copy_resp
                                            .on_hover_text("Copy the selected preset as one code")
                                            .on_disabled_hover_text("Select a preset first")
                                            .clicked()
                                            && has_preset
                                        {
                                            let selected = s.selected_preset.clone();
                                            match s.export_preset_code(&selected) {
                                                Ok(code) => {
                                                    let characters = code.chars().count();
                                                    ui.ctx().copy_text(code);
                                                    *preset_code_status = Some(format!(
                                                        "Copied, {characters} characters"
                                                    ));
                                                    *preset_code_status_is_error = false;
                                                }
                                                Err(error) => {
                                                    *preset_code_status = Some(format!(
                                                        "Copy failed: {error}"
                                                    ));
                                                    *preset_code_status_is_error = true;
                                                }
                                            }
                                        }
                                    });

                                    ui.add_space(4.0);
                                    let import_response = ui
                                        .horizontal(|ui| {
                                            ui.add_sized(
                                                egui::vec2(label_width, ROW_HEIGHT),
                                                egui::Label::new(
                                                    egui::RichText::new("Import:")
                                                        .color(theme.muted)
                                                        .size(12.0),
                                                ),
                                            );
                                            ui.add_sized(
                                                [ui.available_width(), ROW_HEIGHT],
                                                egui::TextEdit::singleline(
                                                    &mut *preset_code_input,
                                                )
                                                .hint_text("NZCFG1: paste preset code here...")
                                                .desired_width(f32::INFINITY),
                                            )
                                        })
                                        .inner;

                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(
                                            label_width + ui.spacing().item_spacing.x,
                                        );
                                        let spacing = ui.spacing().item_spacing.x;
                                        let button_width =
                                            ((ui.available_width() - spacing) / 2.0)
                                                .max(40.0);
                                        let paste_resp = ui.add_sized(
                                            [button_width, ROW_HEIGHT],
                                            egui::Button::new("Paste"),
                                        );
                                        if paste_resp
                                            .on_hover_text("Paste from the clipboard")
                                            .clicked()
                                        {
                                            import_response.request_focus();
                                            ui.ctx().send_viewport_cmd(
                                                egui::ViewportCommand::RequestPaste,
                                            );
                                        }

                                        let apply_resp = ui.add_sized(
                                            [button_width, ROW_HEIGHT],
                                            egui::Button::new(
                                                egui::RichText::new("Apply")
                                                    .color(theme.accent_text)
                                                    .strong(),
                                            )
                                            .fill(theme.accent)
                                            .rounding(6.0),
                                        );
                                        if apply_resp
                                            .on_hover_text("Add the pasted preset as a new preset")
                                            .clicked()
                                        {
                                            match crate::preset_code::decode_preset(
                                                &*preset_code_input,
                                            ) {
                                                Ok(preset) => {
                                                    match s.import_preset_code(&preset) {
                                                        Ok(name) => {
                                                            preset_code_input.clear();
                                                            *preset_code_status = Some(format!(
                                                                "Added as a new preset: {name}"
                                                            ));
                                                            *preset_code_status_is_error = false;
                                                        }
                                                        Err(error) => {
                                                            *preset_code_status = Some(format!(
                                                                "Import failed: {error}"
                                                            ));
                                                            *preset_code_status_is_error = true;
                                                        }
                                                    }
                                                }
                                                Err(error) => {
                                                    *preset_code_status =
                                                        Some(format!("Import failed: {error}"));
                                                    *preset_code_status_is_error = true;
                                                }
                                            }
                                        }
                                    });

                                    if let Some(status) = &*preset_code_status {
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(
                                                label_width + ui.spacing().item_spacing.x,
                                            );
                                            let color = if *preset_code_status_is_error {
                                                egui::Color32::from_rgb(255, 120, 120)
                                            } else {
                                                theme.accent
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(status)
                                                        .size(11.0)
                                                        .color(color),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                });

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Misc", |ui| {
                                    ui.horizontal(|ui| {
                                        let kill_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Power),
                                            "KILL OAR",
                                            Some(egui::vec2(86.0, 24.0)),
                                            true,
                                        );
                                        if kill_resp.clicked() {
                                            let mut cmd = std::process::Command::new(
                                                system_executable("taskkill.exe"),
                                            );
                                            cmd.args(["/IM", "OAR-Win64-Shipping.exe", "/F"]);
                                            use std::os::windows::process::CommandExt;
                                            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
                                            let _ = cmd.spawn();
                                        }

                                        let open_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Play),
                                            "OPEN OAR",
                                            Some(egui::vec2(88.0, 24.0)),
                                            true,
                                        );
                                        if open_resp.clicked() {
                                            open_url("steam://launch/2551020");
                                        }

                                        let obs_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Gamepad),
                                            "OPEN OBS",
                                            Some(egui::vec2(88.0, 24.0)),
                                            true,
                                        );
                                        if obs_resp.clicked() {
                                            if let Err(e) = crate::obs::launch_obs(s.custom_obs_path.as_deref()) {
                                                log::warn!("Failed to auto-launch OBS: {e}. Prompting user to select obs64.exe...");
                                                if let Some(picked) = rfd::FileDialog::new()
                                                    .add_filter("Executable", &["exe"])
                                                    .set_title("Select obs64.exe")
                                                    .pick_file()
                                                {
                                                    let path_str = picked.to_string_lossy().to_string();
                                                    s.custom_obs_path = Some(path_str.clone());
                                                    s.save_config_logged();
                                                    let _ = crate::obs::launch_obs(Some(&path_str));
                                                }
                                            }
                                        }
                                        if obs_resp.secondary_clicked() {
                                            if let Some(picked) = rfd::FileDialog::new()
                                                .add_filter("Executable", &["exe"])
                                                .set_title("Change OBS Path (select obs64.exe)")
                                                .pick_file()
                                            {
                                                s.custom_obs_path = Some(picked.to_string_lossy().to_string());
                                                s.save_config_logged();
                                            }
                                        }
                                        obs_resp.on_hover_text("Open OBS Studio (Right-click to set custom obs64.exe path)");
                                    });

                                    ui.add_space(4.0);
                                    settings_row(ui, "Only OAR Window:", |ui| {
                                        let mut tm = s.trust_mode;
                                        let resp = ui.add(custom_toggle(&mut tm));
                                        if resp.changed() {
                                            s.trust_mode = tm;
                                            GLOBAL_STATE.trust_mode.store(tm, Ordering::SeqCst);
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    ui.add_space(4.0);
                                    egui::CollapsingHeader::new("System Timing")
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            settings_row(ui, "Polling Interval:", |ui| {
                                                ui.horizontal(|ui| {
                                                    let mut val =
                                                        s.advanced_options.poll_interval_ms;
                                                    let resp = ui.add(
                                                        egui::DragValue::new(&mut val)
                                                            .speed(1.0)
                                                            .range(1..=100u64),
                                                    );
                                                    if resp.changed() {
                                                        s.advanced_options.poll_interval_ms = val;
                                                        s.save_config_logged();
                                                    }
                                                    ui.label("ms");
                                                    resp
                                                })
                                            });
                                            settings_row(ui, "Focus Cache TTL:", |ui| {
                                                ui.horizontal(|ui| {
                                                    let mut val =
                                                        s.advanced_options.focus_cache_ttl_ms;
                                                    let resp = ui.add(
                                                        egui::DragValue::new(&mut val)
                                                            .speed(1.0)
                                                            .range(0..=1000u64),
                                                    );
                                                    if resp.changed() {
                                                        s.advanced_options.focus_cache_ttl_ms = val;
                                                        s.save_config_logged();
                                                    }
                                                    ui.label("ms");
                                                    resp
                                                })
                                            });
                                        });
                                    });
                            });
                        });

                        if clicked_feature.is_some() {
                            unsafe {
                                self.prev_ctrl =
                                    (GetAsyncKeyState(VK_CONTROL.0 as i32) & 0x8000u16 as i16) != 0;
                                self.prev_shift =
                                    (GetAsyncKeyState(VK_SHIFT.0 as i32) & 0x8000u16 as i16) != 0;
                                self.prev_alt =
                                    (GetAsyncKeyState(VK_MENU.0 as i32) & 0x8000u16 as i16) != 0;
                                self.prev_capslock =
                                    (GetAsyncKeyState(VK_CAPITAL.0 as i32) & 0x8000u16 as i16) != 0;
                                self.prev_mouse_mid =
                                    (GetAsyncKeyState(0x04) & 0x8000u16 as i16) != 0;
                                self.prev_mouse4 = (GetAsyncKeyState(0x05) & 0x8000u16 as i16) != 0;
                                self.prev_mouse5 = (GetAsyncKeyState(0x06) & 0x8000u16 as i16) != 0;
                            }
                        }
                    }
                    if self.active_tab == 2 {
                        // Two column options layout (Advanced Options)
                        ui.columns(2, |columns| {
                            let left_ui = &mut columns[0];

                            left_ui.add_space(CARD_SPACING);
                            section_card(left_ui, "Monitor & Window", |ui| {
                                settings_row(ui, "Monitor ID:", |ui| {
                                    let mut val = s.monitor_id.clone();
                                    let resp = ui.add_sized(
                                        [100.0, 24.0],
                                        egui::TextEdit::singleline(&mut val),
                                    );
                                    if resp.changed() {
                                        s.monitor_id = val;
                                        s.update_screen_position();
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Position & Size:", |ui| {
                                    ui.label(format!(
                                        "{}x{} ({}x{})",
                                        s.x_offset, s.y_offset, s.width, s.height
                                    ))
                                });
                                settings_row(ui, "Window Center X:", |ui| {
                                    let mut val = s.position_x;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.position_x = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Window Center Y:", |ui| {
                                    let mut val = s.position_y;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.position_y = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Allow Duplicate Binds:", |ui| {
                                    let mut allow_dup = s.allow_duplicate_binds;
                                    let resp = ui.add(custom_toggle(&mut allow_dup));
                                    if resp.changed() {
                                        s.allow_duplicate_binds = allow_dup;
                                        if allow_dup {
                                            self.bind_conflict_message = None;
                                        }
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                            });

                            left_ui.add_space(CARD_SPACING);
                            section_card(left_ui, "Hacking Device Offsets", |ui| {
                                settings_row(ui, "Click Y Offset:", |ui| {
                                    let mut val = s.hacking_y_offset;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.hacking_y_offset = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Jump Y Offset:", |ui| {
                                    let mut val = s.hacking2_y_offset;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.hacking2_y_offset = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Esc Y Offset:", |ui| {
                                    let mut val = s.hacking_esc_y_offset;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.hacking_esc_y_offset = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });

                                ui.add_space(4.0);
                                egui::CollapsingHeader::new("Hacking Timing")
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        settings_row(ui, "Start Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val = s.advanced_options.hacking_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=250u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.hacking_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "PostMessage Burst:", |ui| {
                                            let mut val =
                                                s.advanced_options.hacking_postmessage_count;
                                            let resp = ui.add(
                                                egui::DragValue::new(&mut val)
                                                    .speed(1.0)
                                                    .range(1..=500u32),
                                            );
                                            if resp.changed() {
                                                s.advanced_options.hacking_postmessage_count = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        });
                                        settings_row(ui, "Esc Double Tap Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val = s
                                                    .advanced_options
                                                    .hacking_esc_double_tap_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=250u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options
                                                        .hacking_esc_double_tap_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                    });
                            });

                            left_ui.add_space(CARD_SPACING);
                            section_card(left_ui, "Menu & Navigation Offsets", |ui| {
                                settings_row(ui, "Tips Skip Y Offset:", |ui| {
                                    let mut val = s.tips_skip_y_offset;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.tips_skip_y_offset = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });
                                settings_row(ui, "Restart Y Offset:", |ui| {
                                    let mut val = s.restart_y_offset;
                                    let resp = ui.add(egui::DragValue::new(&mut val).speed(1.0));
                                    if resp.changed() {
                                        s.restart_y_offset = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });

                                ui.add_space(4.0);
                                egui::CollapsingHeader::new("Navigation Timing & Coordinates")
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        settings_row(ui, "Restart Key Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.restart_key_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.restart_key_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Restart/Tips Settle:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.restart_settle_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.restart_settle_delay_ms =
                                                        val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Block Input:", |ui| {
                                            let mut val = s.advanced_options.navigation_block_input;
                                            let resp = ui.add(custom_toggle(&mut val));
                                            if resp.changed() {
                                                s.advanced_options.navigation_block_input = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        });
                                        settings_row(ui, "Quick Exit Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.quick_exit_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.quick_exit_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Quick Exit Click 1:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val_x =
                                                    s.advanced_options.quick_exit_first_x;
                                                let mut val_y =
                                                    s.advanced_options.quick_exit_first_y;
                                                ui.label("X:");
                                                let rx = ui.add(
                                                    egui::DragValue::new(&mut val_x).speed(1.0),
                                                );
                                                ui.label("Y:");
                                                let ry = ui.add(
                                                    egui::DragValue::new(&mut val_y).speed(1.0),
                                                );
                                                if rx.changed() || ry.changed() {
                                                    s.advanced_options.quick_exit_first_x = val_x;
                                                    s.advanced_options.quick_exit_first_y = val_y;
                                                    s.save_config_logged();
                                                }
                                                rx
                                            })
                                        });
                                        settings_row(ui, "Quick Exit Click 2:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val_x =
                                                    s.advanced_options.quick_exit_second_x;
                                                let mut val_y =
                                                    s.advanced_options.quick_exit_second_y;
                                                ui.label("X:");
                                                let rx = ui.add(
                                                    egui::DragValue::new(&mut val_x).speed(1.0),
                                                );
                                                ui.label("Y:");
                                                let ry = ui.add(
                                                    egui::DragValue::new(&mut val_y).speed(1.0),
                                                );
                                                if rx.changed() || ry.changed() {
                                                    s.advanced_options.quick_exit_second_x = val_x;
                                                    s.advanced_options.quick_exit_second_y = val_y;
                                                    s.save_config_logged();
                                                }
                                                rx
                                            })
                                        });
                                    });
                            });

                            left_ui.add_space(CARD_SPACING);
                            section_card(left_ui, "Updates", |ui| {
                                settings_row(ui, "Current Version:", |ui| {
                                    ui.label(format!("v{}", env!("CARGO_PKG_VERSION")))
                                });

                                settings_row(ui, "Mirror:", |ui| {
                                    let mut selected = s.mirror;
                                    let resp = egui::ComboBox::from_id_salt("update_mirror_select")
                                        .selected_text(selected.label())
                                        .show_ui(ui, |ui| {
                                            let mut clicked = false;
                                            for m in crate::channel::Mirror::ALL {
                                                if ui.selectable_value(&mut selected, m, m.label()).clicked() {
                                                    clicked = true;
                                                }
                                            }
                                            clicked
                                        });
                                    if resp.inner.unwrap_or(false) && s.mirror != selected {
                                        s.mirror = selected;
                                        crate::channel::set_current_mirror(selected);
                                        s.save_config_logged();
                                    }
                                });

                                settings_row(ui, "Check for Updates:", |ui| {
                                    let resp = icon_button(
                                        ui,
                                        Some(crate::icons::Icon::Download),
                                        "CHECK UPDATES",
                                        Some(egui::vec2(136.0, 24.0)),
                                        true,
                                    );
                                    if resp.clicked() {
                                        if let Some(state_lock) = UPDATE_STATE.get()
                                            && let Ok(mut update) = state_lock.lock()
                                        {
                                            update.skipped = false;
                                        }
                                        crate::update::check_for_updates();
                                    }
                                    resp
                                });

                                if let Some(state_lock) = UPDATE_STATE.get()
                                    && let Ok(update) = state_lock.lock()
                                {
                                    if !update.status.is_empty() {
                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(&update.status)
                                                .size(11.0)
                                                .color(theme.muted),
                                        );
                                    }
                                }
                            });

                            left_ui.add_space(CARD_SPACING);
                            section_card(left_ui, "License", |ui| {
                                settings_row(ui, "Your HWID:", |ui| {
                                    ui.horizontal(|ui| {
                                        match &s.hwid {
                                            Some(hwid) => {
                                                ui.label(
                                                    egui::RichText::new(&hwid.short)
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(theme.text),
                                                );
                                                if icon_button(
                                                    ui,
                                                    None,
                                                    "Copy",
                                                    Some(egui::vec2(56.0, 20.0)),
                                                    false,
                                                )
                                                .on_hover_text("Copy the full hardware ID")
                                                .clicked()
                                                {
                                                    ui.ctx().copy_text(hwid.hash.clone());
                                                }
                                            }
                                            None => {
                                                ui.label(
                                                    egui::RichText::new("unavailable")
                                                        .size(12.0)
                                                        .color(egui::Color32::from_rgb(255, 120, 120)),
                                                );
                                            }
                                        }
                                    })
                                    .inner
                                });

                                settings_row(ui, "Status:", |ui| {
                                    let status = s.license_status_text();
                                    let color = if s.license_invalid {
                                        egui::Color32::from_rgb(255, 120, 120)
                                    } else if s.role() != crate::license::Role::User {
                                        theme.accent
                                    } else {
                                        theme.muted
                                    };
                                    ui.label(egui::RichText::new(status).size(12.0).color(color))
                                });

                                ui.add_space(6.0);
                                ui.add_sized(
                                    [ui.available_width(), ROW_HEIGHT],
                                    egui::TextEdit::singleline(&mut self.license_input)
                                        .hint_text("NZLIC1: paste license code here...")
                                        .desired_width(f32::INFINITY),
                                );

                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    let spacing = ui.spacing().item_spacing.x;
                                    let button_width =
                                        ((ui.available_width() - spacing) / 2.0).max(40.0);
                                    let apply_resp = ui.add_sized(
                                        [button_width, ROW_HEIGHT],
                                        egui::Button::new(
                                            egui::RichText::new("Apply")
                                                .color(theme.accent_text)
                                                .strong(),
                                        )
                                        .fill(theme.accent)
                                        .rounding(6.0),
                                    );
                                    if apply_resp.clicked() {
                                        match s.apply_license(&self.license_input) {
                                            Ok(role) => {
                                                s.save_config_logged();
                                                self.license_input.clear();
                                                self.license_message =
                                                    Some((false, format!("License applied: {role}.")));
                                            }
                                            Err(error) => {
                                                self.license_message = Some((true, error.to_string()));
                                            }
                                        }
                                    }

                                    if ui
                                        .add_sized([button_width, ROW_HEIGHT], egui::Button::new("Remove"))
                                        .on_hover_text("Forget the stored license code")
                                        .clicked()
                                    {
                                        s.remove_license();
                                        s.save_config_logged();
                                        self.license_input.clear();
                                        self.license_message = Some((false, "License removed.".to_string()));
                                    }
                                });

                                if let Some((is_error, message)) = &self.license_message {
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(message)
                                                .size(11.0)
                                                .color(if *is_error {
                                                    egui::Color32::from_rgb(255, 120, 120)
                                                } else {
                                                    theme.accent
                                                }),
                                        )
                                        .wrap(),
                                    );
                                }

                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Codes are verified offline on this machine; nothing is sent anywhere.",
                                    )
                                    .size(11.0)
                                    .color(theme.muted),
                                );
                            });

                            let right_ui = &mut columns[1];
                            right_ui.add_space(CARD_SPACING);
                            theme_action = render_theme_card(
                                right_ui,
                                &mut s,
                                bg_snapshot_size,
                                bg_snapshot_gif_frames,
                                bg_snapshot_error.as_deref(),
                                bg_snapshot_loading,
                            );

                            right_ui.add_space(CARD_SPACING);
                            section_card(right_ui, "Spam & Click Macros", |ui| {
                                settings_row(ui, "Auto Clicker Mode:", |ui| {
                                    ui.horizontal(|ui| {
                                        let mouse_selected =
                                            s.auto_clicker_mode == AutoClickerMode::Mouse;
                                        let kb_selected =
                                            s.auto_clicker_mode == AutoClickerMode::Keyboard;
                                        let mut changed = false;
                                        if ui.selectable_label(mouse_selected, "Mouse").clicked() {
                                            s.auto_clicker_mode = AutoClickerMode::Mouse;
                                            changed = true;
                                        }
                                        if ui.selectable_label(kb_selected, "Keyboard").clicked() {
                                            s.auto_clicker_mode = AutoClickerMode::Keyboard;
                                            changed = true;
                                        }
                                        if changed {
                                            s.save_config_logged();
                                        }
                                    })
                                });

                                if s.auto_clicker_mode == AutoClickerMode::Keyboard {
                                    settings_row(ui, "Key to Spam:", |ui| {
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
                                            s.save_config_logged();
                                        }
                                    });
                                }

                                settings_row(ui, "Auto Clicker Delay:", |ui| {
                                    let mut val = s.auto_clicker_delay;
                                    let resp = ui.add(
                                        egui::Slider::new(
                                            &mut val,
                                            AUTO_CLICKER_MIN_DELAY_MS..=AUTO_CLICKER_MAX_DELAY_MS,
                                        )
                                        .text("ms"),
                                    );
                                    if resp.changed() {
                                        s.auto_clicker_delay = val;
                                        s.save_config_logged();
                                    }
                                    resp
                                });

                                if s.auto_clicker_mode == AutoClickerMode::Mouse {
                                    settings_row(ui, "Click Method:", |ui| {
                                        ui.horizontal(|ui| {
                                            let send_input_selected =
                                                s.auto_clicker_method == ClickMethod::SendInput;
                                            let post_message_selected =
                                                s.auto_clicker_method == ClickMethod::PostMessage;
                                            let mut changed = false;
                                            if ui
                                                .selectable_label(send_input_selected, "SendInput")
                                                .clicked()
                                            {
                                                s.auto_clicker_method = ClickMethod::SendInput;
                                                changed = true;
                                            }
                                            if ui
                                                .selectable_label(
                                                    post_message_selected,
                                                    "PostMessage",
                                                )
                                                .clicked()
                                            {
                                                s.auto_clicker_method = ClickMethod::PostMessage;
                                                changed = true;
                                            }
                                            if changed {
                                                s.save_config_logged();
                                            }
                                        })
                                    });

                                    if s.auto_clicker_method == ClickMethod::PostMessage {
                                        settings_row(ui, "Clicks per trigger:", |ui| {
                                            let mut val = s.auto_clicker_click_count;
                                            let resp = ui.add(
                                                egui::DragValue::new(&mut val)
                                                    .speed(1.0)
                                                    .range(1..=20),
                                            );
                                            if resp.changed() {
                                                s.auto_clicker_click_count = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        });
                                    }
                                }

                                settings_row(ui, "Double Click Button:", |ui| {
                                    ui.horizontal(|ui| {
                                        let left_selected =
                                            s.double_click_button == DoubleClickButton::Left;
                                        let right_selected =
                                            s.double_click_button == DoubleClickButton::Right;
                                        let mut changed = false;
                                        if ui.selectable_label(left_selected, "LMB").clicked() {
                                            s.double_click_button = DoubleClickButton::Left;
                                            changed = true;
                                        }
                                        if ui.selectable_label(right_selected, "RMB").clicked() {
                                            s.double_click_button = DoubleClickButton::Right;
                                            changed = true;
                                        }
                                        if changed {
                                            s.save_config_logged();
                                        }
                                    })
                                });

                                settings_row(ui, "Keep Item Button:", |ui| {
                                    ui.horizontal(|ui| {
                                        let left_selected = s.advanced_options.keep_item_button
                                            == DoubleClickButton::Left;
                                        let right_selected = s.advanced_options.keep_item_button
                                            == DoubleClickButton::Right;
                                        let mut changed = false;
                                        if ui.selectable_label(left_selected, "LMB").clicked() {
                                            s.advanced_options.keep_item_button =
                                                DoubleClickButton::Left;
                                            changed = true;
                                        }
                                        if ui.selectable_label(right_selected, "RMB").clicked() {
                                            s.advanced_options.keep_item_button =
                                                DoubleClickButton::Right;
                                            changed = true;
                                        }
                                        if changed {
                                            s.save_config_logged();
                                        }
                                    })
                                });

                                settings_row(ui, "Gangsta Grip Digit:", |ui| {
                                    let mut val = s.gun_tool_digit;
                                    let resp = ui
                                        .add(egui::DragValue::new(&mut val).range(1..=3))
                                        .on_hover_text("Weapon slot used by the gun/tool key (1-3)");
                                    if resp.changed() {
                                        s.set_gun_tool_digit(val);
                                        s.save_config_logged();
                                    }
                                    resp
                                });

                                ui.add_space(4.0);
                                ui.columns(3, |cols| {
                                    if cols[0].button("Save").clicked() {
                                        s.save_config_logged();
                                    }
                                    if cols[1].button("Load").clicked() {
                                        let _ = s.load_config();
                                    }
                                    if cols[2].button("Default").clicked() {
                                        s.reset_to_defaults();
                                    }
                                });

                                ui.add_space(4.0);
                                egui::CollapsingHeader::new("Click Macro Tuning")
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        settings_row(ui, "Double Click Count:", |ui| {
                                            let mut val = s.advanced_options.double_click_count;
                                            let resp = ui.add(
                                                egui::DragValue::new(&mut val)
                                                    .speed(1.0)
                                                    .range(2..=10u32),
                                            );
                                            if resp.changed() {
                                                s.advanced_options.double_click_count = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        });
                                        settings_row(ui, "Double Click Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.double_click_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.double_click_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Fast Loadout Wheel:", |ui| {
                                            let mut val =
                                                s.advanced_options.fast_loadout_wheel_delta;
                                            let resp = ui.add(
                                                egui::DragValue::new(&mut val)
                                                    .speed(10.0)
                                                    .range(-960..=960),
                                            );
                                            if resp.changed() {
                                                s.advanced_options.fast_loadout_wheel_delta = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        });
                                        settings_row(ui, "Fast Loadout Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val = s
                                                    .advanced_options
                                                    .fast_loadout_click_pre_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options
                                                        .fast_loadout_click_pre_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Hold Item Tap Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.hold_item_tap_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=250u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.hold_item_tap_delay_ms = val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Keep Item Re-press:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.keep_item_repress_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(2..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.keep_item_repress_ms =
                                                        val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Save Item Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.save_item_step_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=500u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.save_item_step_delay_ms =
                                                        val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                        settings_row(ui, "Gangsta Grip Delay:", |ui| {
                                            ui.horizontal(|ui| {
                                                let mut val =
                                                    s.advanced_options.gangsta_grip_step_delay_ms;
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut val)
                                                        .speed(1.0)
                                                        .range(0..=250u64),
                                                );
                                                if resp.changed() {
                                                    s.advanced_options.gangsta_grip_step_delay_ms =
                                                        val;
                                                    s.save_config_logged();
                                                }
                                                ui.label("ms");
                                                resp
                                            })
                                        });
                                    });
                            });

                            // Card 5: Movement
                            right_ui.add_space(CARD_SPACING);
                            section_card(right_ui, "Movement", |ui| {
                                settings_row(ui, "Bhop Tap Interval:", |ui| {
                                    ui.horizontal(|ui| {
                                        let mut val = s.advanced_options.bhop_tap_interval_ms;
                                        let resp = ui.add(
                                            egui::DragValue::new(&mut val)
                                                .speed(1.0)
                                                .range(1..=100u64),
                                        );
                                        if resp.changed() {
                                            s.advanced_options.bhop_tap_interval_ms = val;
                                            s.save_config_logged();
                                        }
                                        ui.label("ms");
                                        resp
                                    })
                                });
                                settings_row(ui, "No Fall Damage Delay:", |ui| {
                                    ui.horizontal(|ui| {
                                        let mut val = s.advanced_options.no_fall_damage_delay_ms;
                                        let resp = ui.add(
                                            egui::DragValue::new(&mut val)
                                                .speed(1.0)
                                                .range(0..=500u64),
                                        );
                                        if resp.changed() {
                                            s.advanced_options.no_fall_damage_delay_ms = val;
                                            s.save_config_logged();
                                        }
                                        ui.label("ms");
                                        resp
                                    })
                                });
                            });

                            // Misc (Kill OAR / Check Updates / Only OAR Window / System Timing) now
                            // lives on the Main dashboard (Tab 0) only: removed here to avoid
                            // duplicated controls that could drift out of sync.

                            if s.dev_mode {
                                right_ui.add_space(8.0);
                                section_card(right_ui, "Developer Tools", |ui| {
                                    settings_row(ui, "Always on Top:", |ui| {
                                        let mut val = s.always_on_top;
                                        let resp = ui.add(custom_toggle(&mut val));
                                        if resp.changed() {
                                            s.always_on_top = val;
                                            if !val {
                                                s.topmost_over_everything = false;
                                            }
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    settings_row(ui, "Over Everything:", |ui| {
                                        let mut val = s.topmost_over_everything;
                                        let resp = ui.add(custom_toggle(&mut val));
                                        if resp.changed() {
                                            s.topmost_over_everything = val;
                                            if val {
                                                s.always_on_top = true;
                                            }
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    ui.add_space(4.0);

                                    settings_row(ui, "Auto Restart (Alarm):", |ui| {
                                        if let Some(i) = s.features.iter().position(|f| f.id == FeatureId::AutoRestart) {
                                            let mut val = s.features[i].enabled;
                                            let resp = ui.add(custom_toggle(&mut val));
                                            if resp.changed() {
                                                s.features[i].enabled = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        } else {
                                            ui.label("-")
                                        }
                                    });

                                    settings_row(ui, "Auto Hacking:", |ui| {
                                        if let Some(i) = s.features.iter().position(|f| f.id == FeatureId::AutoHacking) {
                                            let mut val = s.features[i].enabled;
                                            let resp = ui.add(custom_toggle(&mut val));
                                            if resp.changed() {
                                                s.features[i].enabled = val;
                                                s.save_config_logged();
                                            }
                                            resp
                                        } else {
                                            ui.label("-")
                                        }
                                    });

                                    ui.add_space(6.0);

                                    settings_row(ui, "Enable Click Debugging:", |ui| {
                                        let mut debug_enabled =
                                            GLOBAL_STATE.click_debug_enabled.load(Ordering::SeqCst);
                                        let resp = ui.add(custom_toggle(&mut debug_enabled));
                                        if resp.changed() {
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
                                        resp
                                    });
                                    ui.add_space(8.0);
                                    if icon_button(ui, Some(crate::icons::Icon::FileText), "Open Log Directory", None, false).clicked() {
                                        let config_path = crate::state::get_config_path();
                                        if let Some(parent) = config_path.parent() {
                                            let _ = std::process::Command::new(system_executable(
                                                "explorer.exe",
                                            ))
                                            .arg(parent)
                                            .spawn();
                                        }
                                    }

                                    ui.add_space(8.0);
                                    egui::CollapsingHeader::new("Memory Diagnostics (Game Data)")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            let timer_snap = crate::timer::get_snapshot(
                                                s.target_time_seconds,
                                                s.timer_sound_enabled,
                                                s.auto_timer_enabled,
                                            );
                                            let is_conn = timer_snap.is_game_connected;
                                            settings_row(ui, "Game Connection:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(if is_conn {
                                                        "Connected (OAR-Win64-Shipping)"
                                                    } else {
                                                        "Not Running"
                                                    })
                                                    .strong()
                                                    .color(if is_conn {
                                                        egui::Color32::from_rgb(80, 220, 100)
                                                    } else {
                                                        egui::Color32::from_rgb(220, 80, 80)
                                                    }),
                                                );
                                            });

                                            settings_row(ui, "Level Map:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(if timer_snap.level_name.is_empty() {
                                                        "-"
                                                    } else {
                                                        &timer_snap.level_name
                                                    })
                                                    .monospace()
                                                    .color(theme.text),
                                                );
                                            });

                                            settings_row(ui, "Loading Ended:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{}", timer_snap.debug_loading_ended))
                                                        .monospace()
                                                        .color(if timer_snap.debug_loading_ended == 1 {
                                                            theme.accent
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });

                                            settings_row(ui, "Match Active:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{}", timer_snap.debug_match_active))
                                                        .monospace()
                                                        .color(if timer_snap.debug_match_active == 1 {
                                                            theme.accent
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });

                                            settings_row(ui, "End Heist:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{}", timer_snap.debug_end_heist))
                                                        .monospace()
                                                        .color(if timer_snap.debug_end_heist == 1 {
                                                            egui::Color32::from_rgb(70, 220, 100)
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });

                                            settings_row(ui, "In-Game Match Time:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{:.2} s", timer_snap.debug_match_time))
                                                        .monospace()
                                                        .color(theme.text),
                                                );
                                            });

                                            settings_row(ui, "Alarm Tripped:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{}", timer_snap.debug_alarm_tripped))
                                                        .monospace()
                                                        .color(if timer_snap.debug_alarm_tripped == 1 {
                                                            egui::Color32::from_rgb(255, 80, 80)
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });

                                            settings_row(ui, "Pawn Interactable:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{}", timer_snap.debug_pawn_interactable))
                                                        .monospace()
                                                        .color(if timer_snap.debug_pawn_interactable == 1 {
                                                            egui::Color32::from_rgb(80, 255, 80)
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });

                                            settings_row(ui, "Target Is Keypad:", |ui| {
                                                ui.label(
                                                    egui::RichText::new(if timer_snap.debug_pawn_keypad { "YES" } else { "NO" })
                                                        .monospace()
                                                        .color(if timer_snap.debug_pawn_keypad {
                                                            egui::Color32::from_rgb(80, 255, 80)
                                                        } else {
                                                            theme.muted
                                                        }),
                                                );
                                            });
                                        });
                                });
                            }
                        });
                    }

                    if self.active_tab == 1 {
                        let timer_snap = crate::timer::get_snapshot(
                            s.target_time_seconds,
                            s.timer_sound_enabled,
                            s.auto_timer_enabled,
                        );

                        if timer_snap.phase == crate::timer::TimerPhase::Running
                            && !ui
                                .ctx()
                                .input(|i| i.viewport().minimized.unwrap_or(false))
                        {
                            ui.ctx().request_repaint();
                        }

                        // PB automatic tracker
                        let elapsed_secs = timer_snap.elapsed.as_secs_f32();
                        if timer_snap.phase == crate::timer::TimerPhase::Finished && elapsed_secs > 0.1 {
                            if timer_snap.target_met == Some(true) {
                                if s.best_time_seconds.map_or(true, |best| elapsed_secs < best) {
                                    s.best_time_seconds = Some(elapsed_secs);
                                    s.save_config_logged();
                                }
                            }
                        }

                        ui.columns(2, |columns| {
                            let left_ui = &mut columns[0];
                            left_ui.vertical(|ui| {
                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Speedrun Timer", |ui| {
                                    let time_str = crate::timer::format_time(timer_snap.display_elapsed());
                                    let display_color = match timer_snap.phase {
                                        crate::timer::TimerPhase::Running => theme.accent,
                                        crate::timer::TimerPhase::Finished => {
                                            match timer_snap.target_met {
                                                Some(true) => egui::Color32::from_rgb(70, 220, 100),
                                                Some(false) => egui::Color32::from_rgb(240, 80, 80),
                                                None => theme.muted,
                                            }
                                        }
                                        _ => theme.text,
                                    };

                                    ui.add_space(4.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new(&time_str)
                                                .size(38.0)
                                                .strong()
                                                .color(display_color),
                                        );
                                    });

                                    let status_text = match timer_snap.phase {
                                        crate::timer::TimerPhase::WaitingForGame => {
                                            if timer_snap.is_game_connected {
                                                "READY: Waiting for heist load"
                                            } else {
                                                "WAITING: Game not detected"
                                            }
                                        }
                                        crate::timer::TimerPhase::WaitingForStart => "READY: Waiting for the heist to load",
                                        crate::timer::TimerPhase::Running => "HEIST IN PROGRESS",
                                        crate::timer::TimerPhase::Finished => {
                                            match timer_snap.target_met {
                                                Some(true) => "GOAL MET! (Passed under target)",
                                                Some(false) => "TARGET MISSED (Time exceeded)",
                                                None => "RUN STOPPED (left to menu)",
                                            }
                                        }
                                    };
                                    let status_color = match timer_snap.phase {
                                        crate::timer::TimerPhase::WaitingForStart => egui::Color32::from_rgb(255, 205, 80),
                                        crate::timer::TimerPhase::Running => egui::Color32::from_rgb(80, 200, 120),
                                        crate::timer::TimerPhase::Finished => {
                                            match timer_snap.target_met {
                                                Some(true) => egui::Color32::from_rgb(80, 220, 100),
                                                Some(false) => egui::Color32::from_rgb(240, 80, 80),
                                                None => theme.muted,
                                            }
                                        }
                                        _ => theme.muted,
                                    };

                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new(status_text)
                                                .size(12.0)
                                                .strong()
                                                .color(status_color),
                                        );
                                    });

                                    ui.add_space(6.0);

                                    // PB / Best time line
                                    settings_row(ui, "Personal Best:", |ui| {
                                        ui.horizontal(|ui| {
                                            if let Some(best) = s.best_time_seconds {
                                                ui.label(
                                                    egui::RichText::new(crate::timer::format_time(std::time::Duration::from_secs_f32(best)))
                                                        .strong()
                                                        .color(egui::Color32::from_rgb(255, 215, 0)),
                                                );
                                                if ui.small_button("Reset").clicked() {
                                                    s.best_time_seconds = None;
                                                    s.save_config_logged();
                                                }
                                            } else {
                                                ui.label(egui::RichText::new("No record yet").color(theme.muted));
                                            }
                                        })
                                    });

                                    ui.add_space(6.0);
                                    ui.add_space(6.0);
                                    let timer_card_w = ui.available_width();
                                    let timer_spacing = 4.0;
                                    let timer_btn_w = ((timer_card_w - 3.0 * timer_spacing) / 4.0).floor().max(44.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = timer_spacing;
                                        let is_running =
                                            timer_snap.phase == crate::timer::TimerPhase::Running;
                                        let start_resp = icon_button(
                                            ui,
                                            Some(if is_running { crate::icons::Icon::Power } else { crate::icons::Icon::Play }),
                                            if is_running { "STOP" } else { "START" },
                                            Some(egui::vec2(timer_btn_w, 26.0)),
                                            true,
                                        );
                                        if start_resp.clicked() {
                                            if is_running {
                                                crate::timer::manual_stop(
                                                    s.target_time_seconds,
                                                    s.timer_sound_enabled,
                                                    s.custom_success_sound.as_deref(),
                                                    s.custom_fail_sound.as_deref(),
                                                );
                                            } else {
                                                crate::timer::manual_start();
                                            }
                                        }

                                        let reset_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Refresh),
                                            "RESET",
                                            Some(egui::vec2(timer_btn_w, 26.0)),
                                            false,
                                        );
                                        if reset_resp.clicked() {
                                            crate::timer::manual_reset();
                                        }

                                        let xp_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Volume),
                                            "Test XP",
                                            Some(egui::vec2(timer_btn_w, 26.0)),
                                            false,
                                        );
                                        if xp_resp
                                            .on_hover_text("Test success XP sound")
                                            .clicked()
                                        {
                                            crate::timer::play_success_sound(
                                                s.custom_success_sound.as_deref(),
                                            );
                                        }

                                        let hit_resp = icon_button(
                                            ui,
                                            Some(crate::icons::Icon::Volume),
                                            "Test Hit",
                                            Some(egui::vec2(timer_btn_w, 26.0)),
                                            false,
                                        );
                                        if hit_resp
                                            .on_hover_text("Test fail hit sound")
                                            .clicked()
                                        {
                                            crate::timer::play_fail_sound(
                                                s.custom_fail_sound.as_deref(),
                                            );
                                        }
                                    });

                                });
                                ui.add_space(CARD_SPACING);
                                section_card(ui, "In-Game HUD Overlay", |ui| {
                                    settings_row(ui, "Enable Overlay:", |ui| {
                                        let mut val = s.overlay_enabled;
                                        let resp = ui.add(custom_toggle(&mut val));
                                        if resp.changed() {
                                            s.overlay_enabled = val;
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    settings_row(ui, "HUD Position:", |ui| {
                                        let current = s.overlay_position;
                                        let mut selected = current;
                                        egui::ComboBox::from_id_salt("overlay_pos_combo")
                                            .selected_text(match selected {
                                                0 => "Top Center",
                                                1 => "Top Right",
                                                2 => "Top Left",
                                                3 => "Bottom Center",
                                                _ => "Top Center",
                                            })
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(&mut selected, 0, "Top Center");
                                                ui.selectable_value(&mut selected, 1, "Top Right");
                                                ui.selectable_value(&mut selected, 2, "Top Left");
                                                ui.selectable_value(&mut selected, 3, "Bottom Center");
                                            });
                                        if selected != current {
                                            s.overlay_position = selected;
                                            s.save_config_logged();
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Direct click-through topmost HUD rendered above OAR. 100% transparent and safe: no DLL injection needed."
                                        )
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                });

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Patch OAR", |ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "Downloads and installs the Classic Maps mod files into the game folder."
                                        )
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                    ui.add_space(4.0);

                                    let open_resp = icon_button(
                                        ui,
                                        Some(crate::icons::Icon::ExternalLink),
                                        "Open on GitLab",
                                        None,
                                        false,
                                    );
                                    if open_resp
                                        .on_hover_text("Open the Classic Maps patcher on GitLab")
                                        .clicked()
                                    {
                                        open_url("https://gitlab.com/n3vzery/nzbuild_oar");
                                    }
                                });
                            });

                            let right_ui = &mut columns[1];
                            right_ui.vertical(|ui| {
                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Timer Calibration", |ui| {
                                    settings_row(ui, "Target Time:", |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            let total_ms = (s.target_time_seconds * 1000.0).round() as u64;
                                            let mut mins = (total_ms / 60_000) as u32;
                                            let mut secs = ((total_ms % 60_000) / 1000) as u32;
                                            let mut millis = (total_ms % 1000) as u32;

                                            let mut changed = false;
                                            let r3 = ui.add_sized(
                                                [44.0, 20.0],
                                                egui::DragValue::new(&mut millis)
                                                    .range(0..=999)
                                                    .speed(10)
                                                    .custom_formatter(|n, _| format!("{:03}ms", n.round() as i64))
                                                    .custom_parser(|s| {
                                                        let s = s.trim().trim_end_matches("ms").trim();
                                                        s.parse::<f64>().ok()
                                                    }),
                                            );
                                            if r3.changed() { changed = true; }
                                            ui.label(egui::RichText::new(".").color(theme.muted).size(11.0));
                                            let r2 = ui.add_sized(
                                                [30.0, 20.0],
                                                egui::DragValue::new(&mut secs)
                                                    .range(0..=59)
                                                    .suffix("s"),
                                            );
                                            if r2.changed() { changed = true; }
                                            ui.label(egui::RichText::new(":").color(theme.muted).size(11.0));
                                            let r1 = ui.add_sized(
                                                [34.0, 20.0],
                                                egui::DragValue::new(&mut mins)
                                                    .range(0..=120)
                                                    .suffix("m"),
                                            );
                                            if r1.changed() { changed = true; }

                                            if changed {
                                                s.target_time_seconds = mins as f32 * 60.0 + secs as f32 + (millis as f32 / 1000.0);
                                                s.save_config_logged();
                                            }
                                            r1 | r2 | r3
                                        }).inner
                                    });



                                    settings_row(ui, "Auto Timer (Game State):", |ui| {
                                        let mut auto = s.auto_timer_enabled;
                                        let resp = ui.add(custom_toggle(&mut auto));
                                        if resp.changed() {
                                            s.auto_timer_enabled = auto;
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    settings_row(ui, "Sound Alerts:", |ui| {
                                        let mut sound = s.timer_sound_enabled;
                                        let resp = ui.add(custom_toggle(&mut sound));
                                        if resp.changed() {
                                            s.timer_sound_enabled = sound;
                                            s.save_config_logged();
                                        }
                                        resp
                                    });
                                });

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Discord Rich Presence", |ui| {
                                    settings_row(ui, "Enable:", |ui| {
                                        let mut enabled = s.discord_presence_enabled;
                                        let resp = ui.add(custom_toggle(&mut enabled));
                                        if resp.changed() {
                                            s.discord_presence_enabled = enabled;
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Shows the map and the run timer on your Discord profile. Needs the Discord desktop app; nothing is sent anywhere else."
                                        )
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                });

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Speedrun Modifiers", |ui| {
                                    settings_row(ui, "Rodman 20k Flasks:", |ui| {
                                        let mut enabled = s.rodman_flasks_enabled;
                                        let resp = ui.add(custom_toggle(&mut enabled));
                                        if resp.changed() {
                                            s.rodman_flasks_enabled = enabled;
                                            s.save_config_logged();
                                        }
                                        resp
                                    });

                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Eliminates beaker RNG on Science Lab (Rodman). Locks all pink flasks to exactly $20,000 in memory for competitive speedruns."
                                        )
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                });

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "About", |ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("OAR Speedrun Timer")
                                                    .strong()
                                                    .color(theme.accent)
                                                    .size(13.0),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                                    .color(theme.muted)
                                                    .size(11.0),
                                            );
                                        });

                                        ui.add_space(4.0);

                                        // Retime notice
                                        let retime_bg = themed_alpha(egui::Color32::from_rgb(255, 180, 50), 25);
                                        let retime_border = themed_alpha(egui::Color32::from_rgb(255, 180, 50), 90);
                                        egui::Frame::none()
                                            .fill(retime_bg)
                                            .stroke(egui::Stroke::new(1.0_f32, retime_border))
                                            .rounding(6.0)
                                            .inner_margin(8.0)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let (info_rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                                                    crate::icons::paint_icon(
                                                        ui.painter(),
                                                        crate::icons::Icon::Info,
                                                        info_rect,
                                                        egui::Color32::from_rgb(255, 195, 60),
                                                        1.6,
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        egui::RichText::new("Retime Notice:")
                                                            .strong()
                                                            .color(egui::Color32::from_rgb(255, 195, 60))
                                                            .size(11.5),
                                                    );
                                                });
                                                ui.add_space(2.0);
                                                ui.label(
                                                    egui::RichText::new("Please note: final run time will always be officially retimed according to speedrun leaderboard rules. The in-game live timer is meant as a real-time pacing guide during your run.")
                                                        .size(11.0)
                                                        .color(theme.text),
                                                );
                                            });

                                        ui.add_space(6.0);

                                        settings_row(ui, "Developer:", |ui| {
                                            ui.hyperlink_to(
                                                egui::RichText::new(crate::channel::AUTHOR)
                                                    .color(theme.accent)
                                                    .underline(),
                                                crate::channel::profile_url(),
                                            );
                                        });

                                        settings_row(ui, "Repository:", |ui| {
                                            ui.hyperlink_to(
                                                egui::RichText::new(crate::channel::label())
                                                    .color(theme.accent)
                                                    .underline(),
                                                crate::channel::project_url(),
                                            );
                                        });

                                        settings_row(ui, "Game Process:", |ui| {
                                            let is_conn = timer_snap.is_game_connected;
                                            ui.label(
                                                egui::RichText::new(if is_conn { "Connected (OAR-Win64-Shipping)" } else { "Not Running" })
                                                    .size(11.0)
                                                    .color(if is_conn {
                                                        egui::Color32::from_rgb(80, 220, 100)
                                                    } else {
                                                        theme.muted
                                                    }),
                                            );
                                        });
                                    });
                                });
                            });
                        });
                    }
                });
            });

        match theme_action {
            ThemeCardAction::ReloadBg => {
                self.bg_reload_requested = true;
                // The picture is about to change: regenerate once it has
                // loaded, but only while the generated theme is the active one.
                if s.theme.preset == ThemePreset::FromBackground {
                    self.bg_palette_pending = true;
                }
            }
            ThemeCardAction::ClearBg => {
                self.bg_load_id += 1;
                self.bg_loading = false;
                self.bg_receiver = None;
                self.bg_texture = None;
                self.bg_error = None;
                self.bg_gif = None;
                self.bg_gif_frame = 0;
                self.bg_gif_clock_ms = 0;
                self.bg_gif_last_tick = None;
                self.bg_sample = None;
                self.bg_palette_pending = false;
            }
            ThemeCardAction::RegenerateTheme => {
                if self.bg_sample.is_some() && !self.bg_loading {
                    Self::apply_background_palette(self.bg_sample.as_deref(), &mut s);
                    ctx.request_repaint();
                } else {
                    // A different picture is still being decoded (or the load
                    // failed): derive the palette from the pixels that land,
                    // rather than from the previous wallpaper.
                    self.bg_palette_pending = true;
                    if !self.bg_loading {
                        self.bg_reload_requested = true;
                    }
                }
            }
            ThemeCardAction::None => {}
        }
    }
}

fn render_markdown(ui: &mut egui::Ui, text: &str) {
    let theme = active_theme(ui);
    ui.vertical(|ui| {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                ui.add_space(4.0);
                continue;
            }
            if let Some(header) = line.strip_prefix("# ") {
                ui.add(egui::Label::new(
                    egui::RichText::new(header)
                        .strong()
                        .size(18.0)
                        .color(theme.text),
                ));
            } else if let Some(header) = line.strip_prefix("## ") {
                ui.add(egui::Label::new(
                    egui::RichText::new(header)
                        .strong()
                        .size(16.0)
                        .color(theme.accent),
                ));
            } else if let Some(header) = line.strip_prefix("### ") {
                ui.add(egui::Label::new(
                    egui::RichText::new(header)
                        .strong()
                        .size(14.0)
                        .color(theme.text),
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
                        let (b_rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(b_rect.center(), 2.0, theme.accent);
                    }
                    render_inline_styled_text(ui, content);
                });
            }
        }
    });
}

fn render_inline_styled_text(ui: &mut egui::Ui, text: &str) {
    let theme = active_theme(ui);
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
                            ui.label(
                                egui::RichText::new(&remaining[..end_bold])
                                    .strong()
                                    .color(theme.text),
                            );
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
                                    .background_color(themed_alpha(theme.muted, 30)),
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
                        ui.label(
                            egui::RichText::new(&remaining[..end_bold])
                                .strong()
                                .color(theme.text),
                        );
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
                                .background_color(themed_alpha(theme.muted, 30)),
                        ));
                        current = &remaining[end_code + 1..];
                    } else {
                        ui.label(&current[c_idx..]);
                        break;
                    }
                }
                (None, None) => {
                    ui.label(egui::RichText::new(current).color(theme.text));
                    break;
                }
            }
        }
    });
}

#[cfg(test)]
mod role_footer_tests {
    use super::{role_footer_label, role_footer_text};
    use crate::license::Role;

    #[test]
    fn the_footer_names_every_license_role() {
        assert_eq!(role_footer_text(Role::User), "role: USER");
        assert_eq!(role_footer_text(Role::Tester), "role: TESTER");
        assert_eq!(role_footer_text(Role::Developer), "role: DEV");
    }

    #[test]
    fn the_two_tone_line_renders_exactly_the_mapped_text() {
        for role in [Role::User, Role::Tester, Role::Developer] {
            assert_eq!(
                format!("role: {}", role_footer_label(role)),
                role_footer_text(role)
            );
        }
    }
}

#[cfg(test)]
mod bg_gif_tests {
    use super::{BackgroundGif, egui, gif_frame_delay_ms};

    fn sample() -> BackgroundGif {
        BackgroundGif {
            frames: vec![
                std::sync::Arc::new(egui::ColorImage::new([1, 1], egui::Color32::BLACK));
                3
            ],
            delays_ms: vec![100, 200, 400],
            total_ms: 700,
        }
    }

    #[test]
    fn picks_frame_by_elapsed() {
        let g = sample();
        assert_eq!(g.frame_index(0), 0);
        assert_eq!(g.frame_index(99), 0);
        assert_eq!(g.frame_index(100), 1);
        assert_eq!(g.frame_index(299), 1);
        assert_eq!(g.frame_index(300), 2);
        assert_eq!(g.frame_index(699), 2);
        assert_eq!(g.frame_index(700), 0);
        assert_eq!(g.frame_index(850), 1);
    }

    #[test]
    fn waits_until_frame_end() {
        let g = sample();
        assert_eq!(g.ms_until_next_frame(0), 100);
        assert_eq!(g.ms_until_next_frame(150), 150);
        assert_eq!(g.ms_until_next_frame(699), 1);
    }

    #[test]
    fn converts_gif_delay_ratio_to_ms() {
        // (10, 1) is 10ms, not 10 seconds.
        assert_eq!(
            gif_frame_delay_ms(image::Delay::from_numer_denom_ms(100, 1)),
            100
        );
        assert_eq!(
            gif_frame_delay_ms(image::Delay::from_numer_denom_ms(1000, 30)),
            33
        );
        // Absurdly fast gifs are clamped to 20ms.
        assert_eq!(
            gif_frame_delay_ms(image::Delay::from_numer_denom_ms(5, 1)),
            20
        );
    }
}

#[cfg(test)]
mod card_layout_tests {
    use super::{
        CARD_RADIUS, CARD_SPACING, PANEL_INSET, SIDEBAR_WIDTH, TITLE_BAR_BTN_WIDTH,
        TITLE_BAR_HEIGHT, TITLE_PILL_PAD_X, TITLE_TEXT_INSET, ThemeConfig, UiTheme,
        card_fill, egui, icon_button, page_scroll, paint_window_backdrop,
        render_custom_title_bar, render_sidebar, section_card, settings_row,
    };

    /// The app's default window size (main.rs).
    fn window() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(680.0, 560.0))
    }

    fn frame(
        ctx: &egui::Context,
        step: usize,
        run: impl FnMut(&egui::Context),
    ) -> egui::FullOutput {
        frame_in(ctx, window(), step, run)
    }

    /// Same, in a window of a given size (for narrow-width checks).
    fn frame_in(
        ctx: &egui::Context,
        screen: egui::Rect,
        step: usize,
        run: impl FnMut(&egui::Context),
    ) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(step as f64 * 0.1),
            ..Default::default()
        };
        ctx.run(raw, run)
    }

    fn filled_rects(out: &egui::FullOutput) -> Vec<egui::epaint::RectShape> {
        out.shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) => Some(*r),
                _ => None,
            })
            .collect()
    }

    fn close(a: egui::Rect, b: egui::Rect) -> bool {
        (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
    }

    /// Cards are the layout unit of every view: each one fills the inset page
    /// column, shares its left and right edges with its siblings, and keeps its
    /// border and rounded corners clear of the panel edges. Guards both the
    /// content-sized-width regression and the edge clearance.
    #[test]
    fn every_card_fills_the_inset_column() {
        let ctx = egui::Context::default();
        let mut cards: Vec<(&'static str, egui::Rect)> = Vec::new();
        let mut panel = egui::Rect::NOTHING;
        let mut page = egui::Rect::NOTHING;
        let mut left_col = egui::Rect::NOTHING;
        let mut right_col = egui::Rect::NOTHING;
        let mut clip = egui::Rect::NOTHING;
        let mut clip_right = egui::Rect::NOTHING;

        // Two frames: the scroll area decides the scrollbar width on the first
        // pass, so the column width settles on the second one.
        for step in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    // The app's default window size (main.rs).
                    egui::vec2(680.0, 560.0),
                )),
                time: Some(step as f64 * 0.1),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        panel = ui.max_rect();
                        page_scroll(ui, |ui| {
                            page = ui.max_rect();
                            ui.columns(2, |cols| {
                                left_col = cols[0].max_rect();
                                right_col = cols[1].max_rect();
                                clip = cols[0].clip_rect();
                                clip_right = cols[1].clip_rect();
                                let ui = &mut cols[0];
                                cards.clear();

                                let mut remember = |ui: &egui::Ui, title: &'static str| {
                                    let id = ui.make_persistent_id(title);
                                    let rect = ui.data(|d| d.get_temp::<egui::Rect>(id));
                                    cards.push((title, rect.unwrap_or(egui::Rect::NOTHING)));
                                };

                                section_card(ui, "In-Game HUD Overlay", |ui| {
                                    settings_row(ui, "Enable Overlay:", |ui| {
                                        ui.label("x");
                                    });
                                });
                                remember(ui, "In-Game HUD Overlay");

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Patch OAR", |ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "Downloads and installs the Classic Maps mod files into the game folder.",
                                        )
                                        .size(11.0),
                                    );
                                    ui.add_space(4.0);
                                    icon_button(
                                        ui,
                                        Some(crate::icons::Icon::ExternalLink),
                                        "Open on GitLab",
                                        None,
                                        false,
                                    );
                                });
                                remember(ui, "Patch OAR");

                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Empty Body", |_ui| {});
                                remember(ui, "Empty Body");

                                // A card in the second column proves the right
                                // panel edge: same inset, same column fill.
                                section_card(&mut cols[1], "Right Column Card", |_ui| {});
                                remember(&mut cols[1], "Right Column Card");
                            });
                        });
                    });
            });
        }

        let rect_of = |title: &str| {
            cards
                .iter()
                .find(|(name, _)| *name == title)
                .map(|(_, rect)| *rect)
                .unwrap()
        };
        let hud = rect_of("In-Game HUD Overlay");
        let patch = rect_of("Patch OAR");
        let empty = rect_of("Empty Body");
        let right = rect_of("Right Column Card");

        // The page is the panel minus PANEL_INSET on each side, and the two
        // columns together span that inset page, so every card inherits the
        // inset through the column it lives in at every window size.
        assert!(
            (page.left() - panel.left() - PANEL_INSET).abs() < 0.01,
            "page left {} != panel left {} + inset {PANEL_INSET}",
            page.left(),
            panel.left()
        );
        assert!(
            panel.right() - page.right() >= PANEL_INSET - 0.01,
            "page right {} does not clear the panel right {} by the inset {PANEL_INSET}",
            page.right(),
            panel.right()
        );
        assert!(
            (left_col.left() - page.left()).abs() < 0.01,
            "left column {:?} does not start at the page left {:?}",
            left_col,
            page
        );
        assert!(
            (right_col.right() - page.right()).abs() < 0.01,
            "right column {:?} does not end at the page right {:?}",
            right_col,
            page
        );

        let checks = [
            ("In-Game HUD Overlay", hud, left_col, clip),
            ("Patch OAR", patch, left_col, clip),
            ("Empty Body", empty, left_col, clip),
            ("Right Column Card", right, right_col, clip_right),
        ];
        for (name, card, col, col_clip) in checks {
            assert!(
                (card.left() - col.left()).abs() < 0.01,
                "{name}: left edge {} != column left {}",
                card.left(),
                col.left()
            );
            assert!(
                (card.right() - col.right()).abs() < 0.01,
                "{name}: right edge {} != column right {}",
                card.right(),
                col.right()
            );

            // The frame paints half a stroke inside its allocated rect, so this
            // is what the user actually sees: a full border and full corner
            // arcs, clear of both panel edges and of the scroll clip rect.
            let painted = card.shrink(0.5);
            assert!(
                panel.right() - painted.right() >= PANEL_INSET,
                "{name}: painted right {} does not clear the panel right {} by {PANEL_INSET}",
                painted.right(),
                panel.right()
            );
            assert!(
                painted.left() > col_clip.left() && painted.right() < col_clip.right(),
                "{name}: painted rect {:?} is not inside the scroll clip rect {:?}",
                painted,
                col_clip
            );
        }

        // Only the panel-side edge can be pinned to the half stroke exactly;
        // the right column instead proves the same clearance on the right.
        assert!(
            (hud.shrink(0.5).left() - panel.left() - (PANEL_INSET + 0.5)).abs() < 0.01,
            "HUD card painted left {} is not the panel left + {PANEL_INSET} + half stroke",
            hud.shrink(0.5).left()
        );

        for (name, card) in [("Patch OAR", patch), ("Empty Body", empty)] {
            assert!(
                (card.left() - hud.left()).abs() < 0.01,
                "{name}: left edge {} != HUD card left {}",
                card.left(),
                hud.left()
            );
            assert!(
                (card.right() - hud.right()).abs() < 0.01,
                "{name}: right edge {} != HUD card right {}",
                card.right(),
                hud.right()
            );
        }
    }

    /// The dock is a card: same fill source and radius as a section card, the
    /// same Cards opacity, and the same `PANEL_INSET` margin from the window
    /// edges, so the wallpaper shows in the gutters around it.
    #[test]
    fn the_dock_is_an_inset_card_on_the_cards_opacity() {
        let theme = UiTheme::from_config(ThemeConfig {
            card_opacity: 0.5,
            ..Default::default()
        });
        assert!(
            (theme.card_alpha - 0.5).abs() < 1e-6,
            "the Cards setting must reach the dock as card_alpha"
        );
        // The fill a section card paints at this Cards value.
        let expected_fill = egui::Color32::from_rgba_unmultiplied(
            theme.card.r(),
            theme.card.g(),
            theme.card.b(),
            (0.5f32 * 255.0) as u8,
        );

        let ctx = egui::Context::default();
        let mut card = None;
        let mut out = None;
        for step in 0..2 {
            let frame_out = frame(&ctx, step, |ctx| {
                render_sidebar(ctx, theme, 0, crate::license::Role::User);
            });
            card = filled_rects(&frame_out)
                .into_iter()
                .find(|r| r.fill == expected_fill && (r.rounding.nw - CARD_RADIUS).abs() < 0.01);
            out = Some(frame_out);
        }
        let out = out.unwrap();
        let card = card.expect("the dock did not paint a card at the Cards opacity");

        let inset = PANEL_INSET;
        let expected = egui::Rect::from_min_max(
            egui::pos2(inset, inset),
            egui::pos2(SIDEBAR_WIDTH - inset, window().height() - inset),
        );
        assert!(
            close(card.rect, expected),
            "dock card {:?} is not the panel inset by {inset}: {:?}",
            card.rect,
            expected
        );
        assert_eq!(
            card.fill.a(),
            127,
            "the dock must follow the Cards slider, not a fixed fill"
        );
        assert!(
            card.rect.right() <= SIDEBAR_WIDTH - inset + 0.01,
            "dock card {:?} does not clear the right edge by {inset}",
            card.rect
        );

        // The version block stays at the bottom of the dock card, and no dock
        // text spills out of it.
        let labels: Vec<egui::Rect> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    // A centered galley paints from its center, so the visual
                    // bounds come from its rows, not from pos + size.
                    let mut rect = egui::Rect::NOTHING;
                    for row in &t.galley.rows {
                        rect = rect.union(row.rect.translate(t.pos.to_vec2()));
                    }
                    Some(rect)
                }
                _ => None,
            })
            .collect();
        assert!(!labels.is_empty(), "the dock printed nothing");
        for label in &labels {
            assert!(
                label.left() >= card.rect.left() - 0.01
                    && label.right() <= card.rect.right() + 0.01
                    && label.bottom() <= card.rect.bottom() + 0.01,
                "dock text {label:?} escapes the dock card {:?}",
                card.rect
            );
        }
        assert!(
            labels.iter().any(|l| l.center().y > card.rect.bottom() - 60.0),
            "the version block is not at the bottom of the dock card"
        );

        // The card stroke is the dock outline and stays.
        assert!(
            card.stroke.width > 0.0 && card.stroke.color == theme.border,
            "the dock card lost its rounded border"
        );

        // No panel divider at the card's right edge: neither the SidePanel
        // resize line nor a straight, full-height stroke along the boundary.
        // egui emits the line even when it is off, so only a painted stroke
        // counts (a zero-width stroke is nothing).
        let painted = |s: &egui::epaint::PathStroke| {
            s.width > 0.0
                && matches!(s.color, egui::epaint::ColorMode::Solid(c) if c.a() > 0)
        };
        for cs in &out.shapes {
            match &cs.shape {
                egui::Shape::LineSegment { points, stroke } => {
                    let vertical = (points[0].x - points[1].x).abs() < 0.5;
                    let tall = (points[0].y - points[1].y).abs() > 100.0;
                    assert!(
                        !(vertical && tall && painted(stroke)),
                        "a vertical divider {points:?} is painted at the dock edge"
                    );
                }
                egui::Shape::Rect(r) => {
                    assert!(
                        !(r.rect.height() > 100.0 && r.rect.width() <= 4.0),
                        "a vertical divider {:?} is painted at the dock edge",
                        r.rect
                    );
                }
                _ => {}
            }
        }
    }

    /// The title sits on the left of the window, and the bar is transparent over
    /// the wallpaper; without one it keeps the solid theme fill and divider.
    #[test]
    fn the_title_is_left_aligned_and_the_bar_follows_the_wallpaper() {
        let ctx = egui::Context::default();
        // A mid Cards opacity: the pill must carry the section-card fill at
        // this value, not merely an opaque card color.
        let theme = UiTheme {
            card_alpha: 0.5,
            ..UiTheme::default()
        };

        let out = frame(&ctx, 0, |ctx| render_custom_title_bar(ctx, theme, true));
        let (clip, text) = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some((cs.clip_rect, t.clone())),
                _ => None,
            })
            .expect("the title was not painted");
        let title = egui::Rect::from_min_size(text.pos, text.galley.size());

        // The pill behind it: the bar's left inset, the text one padding in,
        // equal padding on both sides, centered on the text and on the bar.
        let (pill_clip, pill) = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == card_fill(theme) => Some((cs.clip_rect, *r)),
                _ => None,
            })
            .expect("the title pill was not painted");
        assert!(
            (pill.rect.left() - (window().left() + TITLE_TEXT_INSET)).abs() < 0.5,
            "pill left {} is not the bar left inset {}",
            pill.rect.left(),
            window().left() + TITLE_TEXT_INSET
        );
        assert!(
            (title.left() - (pill.rect.left() + TITLE_PILL_PAD_X)).abs() < 0.5,
            "title left {} is not the pill left plus its padding",
            title.left()
        );
        assert!(
            (pill.rect.right() - title.right() - TITLE_PILL_PAD_X).abs() < 0.5,
            "the pill does not wrap the title right edge with padding"
        );
        assert!(
            (pill.rect.center().y - title.center().y).abs() < 0.5
                && (pill.rect.center().y - window().top() - TITLE_BAR_HEIGHT / 2.0).abs() < 0.5,
            "pill center {} is not the bar and text center",
            pill.rect.center().y
        );
        assert!(
            pill.rect.height() > title.height() && pill.rect.height() < TITLE_BAR_HEIGHT,
            "pill height {} does not wrap the title inside the bar",
            pill.rect.height()
        );
        // Fully rounded: every corner is half the pill height.
        let radius = pill.rect.height() / 2.0;
        for corner in [
            pill.rounding.nw,
            pill.rounding.ne,
            pill.rounding.sw,
            pill.rounding.se,
        ] {
            assert!(
                (corner - radius).abs() < 0.01,
                "corner {corner} is not half the pill height {radius}"
            );
        }
        // Exactly the section-card paint, following the Cards opacity.
        assert_eq!(pill.fill, card_fill(theme), "pill fill is not the card fill");
        assert_eq!(
            pill.fill.a(),
            (theme.card_alpha * 255.0) as u8,
            "pill fill does not follow card_alpha"
        );
        assert_eq!(pill.stroke.width, 1.0, "pill border is not 1 px");
        assert_eq!(
            pill.stroke.color, theme.border,
            "pill border is not theme.border"
        );
        assert_eq!(pill_clip, clip, "pill and title do not share one clip");

        assert!(
            clip.left() <= title.left() + 0.01,
            "title clip {:?} cuts the left edge of {title:?}",
            clip
        );
        assert!(
            clip.right() <= window().right() - TITLE_BAR_BTN_WIDTH * 3.0,
            "title clip {:?} runs under the window buttons",
            clip
        );
        assert!(
            filled_rects(&out).iter().all(|r| r.fill != theme.sidebar),
            "the bar must be transparent over the wallpaper"
        );

        // Over a wallpaper the bar has no divider: neither the fill nor the
        // TopBottomPanel separator may cross it.
        let bar_divider = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, stroke } => {
                let horizontal = (points[0].y - points[1].y).abs() < 0.5;
                let wide = (points[0].x - points[1].x).abs() > 100.0;
                let painted = stroke.width > 0.0
                    && matches!(
                        stroke.color,
                        egui::epaint::ColorMode::Solid(c) if c.a() > 0
                    );
                (horizontal && wide && painted).then_some(*points)
            }
            _ => None,
        });
        assert!(
            bar_divider.is_none(),
            "a divider {bar_divider:?} crosses the title bar over the wallpaper"
        );

        let out = frame(&ctx, 1, |ctx| render_custom_title_bar(ctx, theme, false));
        let bar = filled_rects(&out)
            .into_iter()
            .find(|r| r.fill == theme.sidebar)
            .expect("the solid title bar fill is missing without a wallpaper");
        assert!(
            (bar.rect.width() - window().width()).abs() < 0.01
                && (bar.rect.height() - TITLE_BAR_HEIGHT).abs() < 0.01,
            "solid bar {:?} is not the full title bar",
            bar.rect
        );

        // Without a wallpaper the bar keeps its bottom border.
        let border_line = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, stroke } => {
                let horizontal = (points[0].y - points[1].y).abs() < 0.5;
                let wide = (points[0].x - points[1].x).abs() > 100.0;
                let border = matches!(
                    stroke.color,
                    egui::epaint::ColorMode::Solid(c) if c == theme.border
                );
                (horizontal && wide && border).then_some(*points)
            }
            _ => None,
        });
        assert!(
            border_line.is_some(),
            "the solid title bar lost its bottom border"
        );

        // The title, its pill and the clip each carries, from one frame.
        let shapes = |out: &egui::FullOutput| {
            let (text_clip, text) = out
                .shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) => Some((cs.clip_rect, t.clone())),
                    _ => None,
                })
                .expect("the title was not painted");
            let (pill_clip, pill) = out
                .shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == card_fill(theme) => {
                        Some((cs.clip_rect, *r))
                    }
                    _ => None,
                })
                .expect("the title pill was not painted");
            (
                text_clip,
                egui::Rect::from_min_size(text.pos, text.galley.size()),
                pill,
                pill_clip,
            )
        };

        // Narrow window: the pill and the title keep the same left edges and
        // share the clip that stops short of the buttons.
        let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 560.0));
        let out = frame_in(&ctx, narrow, 2, |ctx| {
            render_custom_title_bar(ctx, theme, true)
        });
        let (clip, title, pill, pill_clip) = shapes(&out);
        assert!(
            (pill.rect.left() - (narrow.left() + TITLE_TEXT_INSET)).abs() < 0.5,
            "narrow pill left {} moved off the bar inset",
            pill.rect.left()
        );
        assert!(
            (title.left() - (narrow.left() + TITLE_TEXT_INSET + TITLE_PILL_PAD_X)).abs() < 0.5,
            "narrow title left {} moved off the pill padding",
            title.left()
        );
        assert_eq!(pill_clip, clip, "the narrow pill is not clipped with the title");
        assert!(
            clip.right() <= narrow.right() - TITLE_BAR_BTN_WIDTH * 3.0
                && clip.right() > clip.left(),
            "narrow title clip {:?} does not stop before the window buttons",
            clip
        );

        // Extreme width: the clip really cuts the pill and the title instead of
        // both fitting, so neither can ever paint over the buttons.
        let tiny = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 560.0));
        let out = frame_in(&ctx, tiny, 3, |ctx| {
            render_custom_title_bar(ctx, theme, true)
        });
        let (clip, title, pill, pill_clip) = shapes(&out);
        assert_eq!(pill_clip, clip, "the cut pill is not clipped with the title");
        assert!(
            clip.right() <= tiny.right() - TITLE_BAR_BTN_WIDTH * 3.0,
            "tiny-width clip {:?} reaches the window buttons",
            clip
        );
        assert!(
            pill.rect.right() > clip.right() && title.right() > clip.right(),
            "the clip does not cut the pill {:?} and the title {title:?} at {clip:?}",
            pill.rect
        );
    }

    /// The wallpaper is painted once for the whole window, on the background
    /// layer, so it also reaches the dock gutters and the title bar.
    #[test]
    fn the_backdrop_covers_the_whole_window() {
        let ctx = egui::Context::default();
        let theme = UiTheme::default();
        let tex = ctx.load_texture(
            "wallpaper",
            egui::ColorImage::new([2, 2], egui::Color32::RED),
            egui::TextureOptions::LINEAR,
        );

        let mut out = None;
        for step in 0..2 {
            out = Some(frame(&ctx, step, |ctx| {
                paint_window_backdrop(ctx, theme, Some(&tex), 0.75);
            }));
        }
        let out = out.unwrap();

        let base = filled_rects(&out)
            .into_iter()
            .find(|r| r.fill == theme.background)
            .expect("the theme background base is missing");
        assert!(
            close(base.rect, window()),
            "backdrop base {:?} does not cover the window",
            base.rect
        );

        let mesh = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Mesh(m) => Some(m),
                _ => None,
            })
            .expect("the wallpaper image is missing");
        assert!(
            close(mesh.calc_bounds(), window()),
            "wallpaper {:?} does not cover the window",
            mesh.calc_bounds()
        );
        let tint = (0.75f32 * 255.0) as u8;
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.color == egui::Color32::from_white_alpha(tint)),
            "the wallpaper opacity must still come from the Opacity setting"
        );
    }
}
