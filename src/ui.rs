use crate::features::{BindKey, ConfigKey, DoubleClickButton, FeatureId};
use crate::state::{
    AppState, AutoClickerMode, ClickMethod, GLOBAL_STATE, InputState, ThemeConfig, ThemePreset,
    safe_lock,
};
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

fn lerp_color(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        (from.r() as f32 + (to.r() as f32 - from.r() as f32) * t) as u8,
        (from.g() as f32 + (to.g() as f32 - from.g() as f32) * t) as u8,
        (from.b() as f32 + (to.b() as f32 - from.b() as f32) * t) as u8,
        (from.a() as f32 + (to.a() as f32 - from.a() as f32) * t) as u8,
    )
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

const SIDEBAR_WIDTH: f32 = 70.0;
const TITLE_BAR_HEIGHT: f32 = 32.0;
const TITLE_BAR_BTN_WIDTH: f32 = 46.0;
const WINDOW_RESIZE_BORDER: f32 = 8.0;
const CARD_RADIUS: f32 = 6.0;
const CARD_PADDING: f32 = 12.0;
const ROW_HEIGHT: f32 = 27.0;
const _ROW_SPACING: f32 = 10.0;
const CARD_SPACING: f32 = 10.0;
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
}

impl Default for UiTheme {
    fn default() -> Self {
        Self::from_config(ThemeConfig::default())
    }
}

impl UiTheme {
    fn from_config(config: ThemeConfig) -> Self {
        match config.preset {
            ThemePreset::Default => Self::from_tokens(
                [0x0d, 0x0d, 0x0d],
                [0x18, 0x18, 0x18],
                [0x16, 0x16, 0x16],
                [0x2a, 0x2a, 0x2a],
                [0xf0, 0xf0, 0xf0],
                [0xf0, 0xf0, 0xf0],
                [0xa9, 0xa9, 0xa9],
            ),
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
            ThemePreset::Custom => Self::from_tokens(
                config.custom_background,
                config.custom_panel,
                config.custom_card,
                config.custom_border,
                config.custom_accent,
                config.custom_text,
                config.custom_muted,
            ),
        }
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

fn set_active_theme(ctx: &egui::Context, theme: UiTheme) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(UI_THEME_ID_SOURCE), theme));
}

fn title_bar_button(
    ui: &mut egui::Ui,
    theme: UiTheme,
    label: &str,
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
        let text_color = if response.hovered() {
            hover_text
        } else {
            theme.muted
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(15.0),
            text_color,
        );
    }

    response
}

fn render_custom_title_bar(ctx: &egui::Context, theme: UiTheme) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let title = format!("nztool oar  v{}", env!("CARGO_PKG_VERSION"));
    let close_hover = egui::Color32::from_rgb(232, 17, 35);

    egui::TopBottomPanel::top("custom_title_bar")
        .exact_height(TITLE_BAR_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::none().fill(theme.sidebar))
        .show(ctx, |ui| {
            let bar_rect = ui.max_rect();
            ui.painter().hline(
                bar_rect.x_range(),
                bar_rect.bottom(),
                egui::Stroke::new(1.0, theme.border),
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                let buttons_width = TITLE_BAR_BTN_WIDTH * 3.0;
                let drag_width = (ui.available_width() - buttons_width).max(0.0);
                let (drag_rect, drag_response) = ui.allocate_exact_size(
                    egui::vec2(drag_width, TITLE_BAR_HEIGHT),
                    egui::Sense::click_and_drag(),
                );

                if drag_response.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_response.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }

                ui.painter().text(
                    drag_rect.left_center() + egui::vec2(14.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    title,
                    egui::FontId::proportional(12.5),
                    theme.text,
                );

                if title_bar_button(ui, theme, "\u{2014}", theme.control_hover, theme.text)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }

                let maximize_label = if maximized { "\u{29C9}" } else { "\u{25A1}" };
                if title_bar_button(ui, theme, maximize_label, theme.control_hover, theme.text)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }

                if title_bar_button(ui, theme, "\u{00D7}", close_hover, egui::Color32::WHITE)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
}

struct WindowResizeZone {
    id: &'static str,
    rect: egui::Rect,
    direction: egui::viewport::ResizeDirection,
    cursor: egui::CursorIcon,
}

fn render_window_resize_zone(ctx: &egui::Context, zone: WindowResizeZone) {
    egui::Area::new(egui::Id::new(zone.id))
        .order(egui::Order::Foreground)
        .interactable(true)
        .fixed_pos(zone.rect.min)
        .show(ctx, |ui| {
            let (_, response) =
                ui.allocate_exact_size(zone.rect.size(), egui::Sense::click());
            if response.hovered() {
                ctx.set_cursor_icon(zone.cursor);
            }
            if response.clicked() || response.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(zone.direction));
            }
        });
}

fn window_resize_zones(rect: egui::Rect, border: f32) -> [WindowResizeZone; 8] {
    [
        WindowResizeZone {
            id: "window_resize_nw",
            rect: egui::Rect::from_min_size(rect.left_top(), egui::vec2(border, border)),
            direction: egui::viewport::ResizeDirection::NorthWest,
            cursor: egui::CursorIcon::ResizeNwSe,
        },
        WindowResizeZone {
            id: "window_resize_ne",
            rect: egui::Rect::from_min_size(
                egui::pos2(rect.right() - border, rect.top()),
                egui::vec2(border, border),
            ),
            direction: egui::viewport::ResizeDirection::NorthEast,
            cursor: egui::CursorIcon::ResizeNeSw,
        },
        WindowResizeZone {
            id: "window_resize_sw",
            rect: egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - border),
                egui::vec2(border, border),
            ),
            direction: egui::viewport::ResizeDirection::SouthWest,
            cursor: egui::CursorIcon::ResizeNeSw,
        },
        WindowResizeZone {
            id: "window_resize_se",
            rect: egui::Rect::from_min_size(
                egui::pos2(rect.right() - border, rect.bottom() - border),
                egui::vec2(border, border),
            ),
            direction: egui::viewport::ResizeDirection::SouthEast,
            cursor: egui::CursorIcon::ResizeNwSe,
        },
        WindowResizeZone {
            id: "window_resize_n",
            rect: egui::Rect::from_min_max(
                egui::pos2(rect.left() + border, rect.top()),
                egui::pos2(rect.right() - border, rect.top() + border),
            ),
            direction: egui::viewport::ResizeDirection::North,
            cursor: egui::CursorIcon::ResizeVertical,
        },
        WindowResizeZone {
            id: "window_resize_s",
            rect: egui::Rect::from_min_max(
                egui::pos2(rect.left() + border, rect.bottom() - border),
                egui::pos2(rect.right() - border, rect.bottom()),
            ),
            direction: egui::viewport::ResizeDirection::South,
            cursor: egui::CursorIcon::ResizeVertical,
        },
        WindowResizeZone {
            id: "window_resize_w",
            rect: egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + border),
                egui::pos2(rect.left() + border, rect.bottom() - border),
            ),
            direction: egui::viewport::ResizeDirection::West,
            cursor: egui::CursorIcon::ResizeHorizontal,
        },
        WindowResizeZone {
            id: "window_resize_e",
            rect: egui::Rect::from_min_max(
                egui::pos2(rect.right() - border, rect.top() + border),
                egui::pos2(rect.right(), rect.bottom() - border),
            ),
            direction: egui::viewport::ResizeDirection::East,
            cursor: egui::CursorIcon::ResizeHorizontal,
        },
    ]
}

fn render_window_resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }

    let rect = ctx.screen_rect();
    let zones = window_resize_zones(rect, WINDOW_RESIZE_BORDER);
    for zone in zones {
        render_window_resize_zone(ctx, zone);
    }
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

        // Subtle accent glow on ON state only
        if how_on > 0.05 {
            let glow_alpha = (how_on * 20.0) as u8;
            let glow_rect = rect.expand(3.0);
            ui.painter().rect(
                glow_rect,
                radius + 3.0,
                themed_alpha(theme.accent, glow_alpha),
                egui::Stroke::NONE,
            );
        }

        ui.painter()
            .rect(rect, radius, bg_color, egui::Stroke::NONE);

        // The circle slider inside
        let circle_radius = radius - 2.0;
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = egui::pos2(circle_x, rect.center().y);

        let off_knob = theme.muted;
        let on_knob = theme.accent_text;
        let kr = (off_knob.r() as f32 * (1.0 - how_on) + on_knob.r() as f32 * how_on) as u8;
        let kg = (off_knob.g() as f32 * (1.0 - how_on) + on_knob.g() as f32 * how_on) as u8;
        let kb = (off_knob.b() as f32 * (1.0 - how_on) + on_knob.b() as f32 * how_on) as u8;
        let knob_color = egui::Color32::from_rgb(kr, kg, kb);

        ui.painter()
            .circle_filled(center, circle_radius, knob_color);
    }
    response
}

pub fn custom_toggle(on: &mut bool) -> impl egui::Widget + '_ {
    move |ui: &mut egui::Ui| toggle_ui(ui, on)
}

/// Renders a card container with strict padding and border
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
        .fill(theme.card)
        .stroke(egui::Stroke::new(1.0, stroke_color))
        .rounding(CARD_RADIUS)
        .inner_margin(egui::Margin {
            left: CARD_PADDING,
            right: CARD_PADDING,
            top: CARD_PADDING + 2.0, // tighter top padding
            bottom: CARD_PADDING,
        });

    let inner_response = frame.show(ui, |ui| {
        // Section Header
        ui.horizontal(|ui| {
            ui.add_space(5.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(title.to_uppercase())
                        .family(egui::FontFamily::Proportional)
                        .size(13.0)
                        .color(theme.text)
                        .strong(), // SemiBold weight via strong()
                );
                // Accent line (70px x 2px)
                let (line_rect, _) =
                    ui.allocate_exact_size(egui::vec2(70.0, 2.0), egui::Sense::hover());
                ui.painter().rect_filled(line_rect, 0.0, theme.accent);
            });
        });

        ui.add_space(6.0); // Space between header and rows (reduced from 8.0)

        // Tight vertical gap between rows inside a card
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
            .rect(rect, 6.0, bg, egui::Stroke::new(1.0, stroke_color));

        let display_text = if text.is_empty() { "bind" } else { text };
        let text_color = if text.is_empty() {
            theme.muted
        } else {
            theme.text
        };

        // Center text perfectly horizontally and vertically using Align2::CENTER_CENTER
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

/// Renders the square reset button
pub fn reset_button(ui: &mut egui::Ui) -> egui::Response {
    let theme = active_theme(ui);
    let desired_size = egui::vec2(24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12);

        let bg = theme.control;
        let stroke_color = lerp_color(egui::Color32::TRANSPARENT, theme.accent, hover_t);
        ui.painter()
            .rect(rect, 4.0, bg, egui::Stroke::new(1.0, stroke_color));

        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "↻",
            egui::FontId::proportional(14.0),
            theme.muted,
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
        // Label on the left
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

        // Widget on the right
        row_ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(rect)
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

fn theme_color_row(ui: &mut egui::Ui, label: &str, color: &mut [u8; 3]) -> bool {
    settings_row(ui, label, |ui| ui.color_edit_button_srgb(color)).changed()
}

fn render_theme_card(ui: &mut egui::Ui, s: &mut AppState) {
    section_card(ui, "Theme", |ui| {
        let previous_preset = s.theme.preset;
        settings_row(ui, "Preset:", |ui| {
            egui::ComboBox::from_id_salt("theme_preset_select")
                .selected_text(s.theme.preset.to_string())
                .show_ui(ui, |ui| {
                    for preset in ThemePreset::ALL {
                        ui.selectable_value(&mut s.theme.preset, preset, preset.to_string());
                    }
                });
        });

        if s.theme.preset != previous_preset {
            s.save_config_logged();
            ui.ctx().request_repaint();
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
                if ui.button("Reset Custom").clicked() {
                    s.theme = ThemeConfig {
                        preset: ThemePreset::Custom,
                        ..ThemeConfig::default()
                    };
                    changed = true;
                }
            });

            if changed {
                s.save_config_logged();
                ui.ctx().request_repaint();
            }
        }
    });
}

pub struct RowAction {
    pub bind_clicked: bool,
    pub reset_clicked: bool,
}

/// Renders a full feature row enforcing exact 4-column alignment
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

    // Create an explicit UI area for the row
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |row_ui| {
        // Draw the label firmly on the left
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

        // Draw the controls firmly on the right
        row_ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |right_ui| {
                // Toggle
                right_ui.add(custom_toggle(is_on));
                right_ui.add_space(CONTROL_GAP);

                // Reset Button
                if reset_button(right_ui).clicked() {
                    action.reset_clicked = true;
                }
                right_ui.add_space(CONTROL_GAP);

                // Keybind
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
                        if s.features[i].bind_key.is_none() {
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
    pub bind_conflict_message: Option<String>,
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
            bind_conflict_message: None,
        }
    }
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

    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, theme.border);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, theme.border_hover);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, theme.accent_text);

    visuals.selection.bg_fill = themed_alpha(theme.accent, 80);
    visuals.selection.stroke = egui::Stroke::new(1.0, theme.accent);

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
            let theme = UiTheme::from_config(s.theme);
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

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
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

        let theme = UiTheme::from_config(s.theme);
        set_active_theme(ctx, theme);
        apply_dark_theme(ctx, theme);
        render_custom_title_bar(ctx, theme);

        // Sidebar: 70px icon-only nav
        let sidebar_bg = theme.sidebar;
        let sidebar_border = theme.border;

        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(egui::Frame::none().fill(sidebar_bg))
            .show(ctx, |ui| {
                // Draw right border manually
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [rect.right_top(), rect.right_bottom()],
                    egui::Stroke::new(1.0, sidebar_border),
                );

                ui.add_space(20.0);

                // Nav icons: (emoji icon, tooltip)
                let tabs: &[(&str, &str)] = &[("🏠", "Main"), ("⚙", "Advanced")];

                for (i, (icon, _label)) in tabs.iter().enumerate() {
                    let is_active = self.active_tab == i;
                    let icon_color = if is_active { theme.accent } else { theme.muted };

                    ui.add_space(8.0);

                    // Row container
                    let (row_rect, row_response) = ui
                        .allocate_exact_size(egui::vec2(SIDEBAR_WIDTH, 44.0), egui::Sense::click());
                    if row_response.clicked() {
                        self.active_tab = i;
                    }

                    // Active Background & Glow & Hover Animation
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
                                1.0,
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

                    // Icon centered in row
                    let icon_galley = ui.painter().layout_no_wrap(
                        icon.to_string(),
                        egui::FontId::proportional(22.0),
                        icon_color,
                    );
                    let icon_pos = egui::pos2(
                        row_rect.center().x - icon_galley.size().x / 2.0,
                        row_rect.center().y - icon_galley.size().y / 2.0,
                    );
                    ui.painter().galley(icon_pos, icon_galley, icon_color);
                }

                // Bottom: version + watermark
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(4.0);

                    // Watermark (single horizontal row)
                    ui.horizontal(|ui| {
                        ui.add_space(11.0); // manual centering offset for sidebar
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(egui::RichText::new("by").color(theme.subtle).size(10.0));
                        ui.hyperlink_to(
                            egui::RichText::new("n3vzery").color(theme.muted).size(10.0),
                            "https://github.com/n3vzery",
                        );
                    });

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

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme.background))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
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
                            // Left Column
                            let left_ui = &mut columns[0];
                            left_ui.vertical(|ui| {
                                // 1. Hacking Device
                                if let Some(fid) = render_feature_group(ui, &mut s, 0) {
                                    clicked_feature = Some(fid);
                                }

                                // 2. Menu / Navigation
                                if let Some(fid) = render_feature_group(ui, &mut s, 1) {
                                    clicked_feature = Some(fid);
                                }

                                // 3. Clicking & Item Macros
                                if let Some(fid) = render_feature_group(ui, &mut s, 2) {
                                    clicked_feature = Some(fid);
                                }
                            });

                            // Right Column
                            let right_ui = &mut columns[1];
                            right_ui.vertical(|ui| {
                                // 1. Movement
                                if let Some(fid) = render_feature_group(ui, &mut s, 3) {
                                    clicked_feature = Some(fid);
                                }

                                // 2. System
                                if let Some(fid) = render_feature_group(ui, &mut s, 4) {
                                    clicked_feature = Some(fid);
                                }

                                // 3. Options (Presets) card
                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Options", |ui| {
                                    ui.colored_label(
                                        theme.muted,
                                        egui::RichText::new("PRESETS").strong(),
                                    );
                                    ui.add_space(4.0);

                                    settings_row(ui, "Select Preset:", |ui| {
                                        let mut selected = s.selected_preset.clone();
                                        let prev_selected = selected.clone();

                                        egui::ComboBox::from_id_salt("preset_select_tab0")
                                            .selected_text(if selected.is_empty() {
                                                "None".to_string()
                                            } else {
                                                selected.clone()
                                            })
                                            .show_ui(ui, |ui| {
                                                for preset in &s.presets {
                                                    ui.selectable_value(
                                                        &mut selected,
                                                        preset.clone(),
                                                        preset.clone(),
                                                    );
                                                }
                                            });

                                        if selected != prev_selected {
                                            s.selected_preset = selected.clone();
                                            if let Err(e) = s.load_preset(&selected) {
                                                error!("Failed to load preset: {}", e);
                                            }
                                        }

                                        // Delete button
                                        if !s.selected_preset.is_empty() {
                                            ui.add_space(6.0);
                                            if ui.button("Delete").clicked() {
                                                let to_delete = s.selected_preset.clone();
                                                let _ = s.delete_preset(&to_delete);
                                                s.selected_preset = String::new();
                                                s.refresh_presets();
                                            }
                                        }
                                    });

                                    settings_row(ui, "New Preset Name:", |ui| {
                                        // Create button first (placed on the right)
                                        let btn_clicked = ui
                                            .add_sized([75.0, 24.0], egui::Button::new("Create"))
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

                                        ui.add_space(6.0);

                                        // TextEdit second (placed to the left of the button, taking remaining middle width)
                                        let text_width = ui.available_width();
                                        ui.add_sized(
                                            [text_width, 24.0],
                                            egui::TextEdit::singleline(&mut s.preset_name_input),
                                        );
                                    });
                                });

                                // 4. Misc card
                                ui.add_space(CARD_SPACING);
                                section_card(ui, "Misc", |ui| {
                                    ui.horizontal(|ui| {
                                        let kill_btn = egui::Button::new(
                                            egui::RichText::new("KILL OAR")
                                                .color(theme.accent_text)
                                                .strong(),
                                        )
                                        .fill(theme.accent)
                                        .rounding(6.0);
                                        if ui.add_sized([74.0, 24.0], kill_btn).clicked() {
                                            let mut cmd = std::process::Command::new("taskkill");
                                            cmd.args(["/IM", "OAR-Win64-Shipping.exe", "/F"]);
                                            use std::os::windows::process::CommandExt;
                                            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
                                            let _ = cmd.spawn();
                                        }

                                        let open_btn = egui::Button::new(
                                            egui::RichText::new("OPEN OAR")
                                                .color(theme.accent_text)
                                                .strong(),
                                        )
                                        .fill(theme.accent)
                                        .rounding(6.0);
                                        if ui.add_sized([78.0, 24.0], open_btn).clicked() {
                                            let mut cmd = std::process::Command::new("cmd");
                                            cmd.args(["/C", "start", "", "steam://launch/2551020"]);
                                            use std::os::windows::process::CommandExt;
                                            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
                                            let _ = cmd.spawn();
                                        }

                                        let update_btn = egui::Button::new(
                                            egui::RichText::new("CHECK UPDATES")
                                                .color(theme.accent_text)
                                                .strong(),
                                        )
                                        .fill(theme.accent)
                                        .rounding(6.0);
                                        if ui.add_sized([112.0, 24.0], update_btn).clicked() {
                                            if let Some(state_lock) = UPDATE_STATE.get()
                                                && let Ok(mut update) = state_lock.lock()
                                            {
                                                update.skipped = false;
                                            }
                                            crate::update::check_for_updates();
                                        }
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
                    if self.active_tab == 1 {
                        // Two column options layout
                        ui.columns(2, |columns| {
                            // Left Column
                            let left_ui = &mut columns[0];

                            // Card 1: Monitor & Window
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

                            // Card 2: Hacking Device Offsets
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

                            // Card 3: Menu & Navigation Offsets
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

                            // Right Column
                            let right_ui = &mut columns[1];
                            // Card 4: Theme
                            right_ui.add_space(CARD_SPACING);
                            render_theme_card(right_ui, &mut s);

                            // Card 5: Spam & Click Macros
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
                                    let resp =
                                        ui.add(egui::DragValue::new(&mut val).range(1..=6969));
                                    if resp.changed() {
                                        if val == 6969 {
                                            s.dev_mode = true;
                                            s.gun_tool_digit = 3;
                                        } else {
                                            s.gun_tool_digit = val.clamp(1, 3);
                                        }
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
                            // lives on the Main dashboard (Tab 0) only — removed here to avoid
                            // duplicated controls that could drift out of sync.

                            if s.dev_mode {
                                right_ui.add_space(8.0);
                                section_card(right_ui, "Developer Tools", |ui| {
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
                                    if ui.button("Open Log Directory").clicked() {
                                        let config_path = crate::state::get_config_path();
                                        if let Some(parent) = config_path.parent() {
                                            let _ = std::process::Command::new("explorer")
                                                .arg(parent)
                                                .spawn();
                                        }
                                    }
                                });
                            }
                        });
                    }

                    // Tab index 2 ("Presets Manager") removed — Presets are already
                    // managed from the "Options" card on the Main dashboard (Tab 0).
                });
            });

        render_window_resize_handles(ctx);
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
                    ui.label(current);
                    break;
                }
            }
        }
    });
}
