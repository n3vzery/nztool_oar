use crate::features::{BindKey, ConfigKey, DoubleClickButton, FeatureId, SerializableFeature};
use crate::state::{
    AdvancedOptions, AutoClickerMode, ClickMethod, SerializableConfig, ThemeConfig, ThemePreset,
    sanitize_preset_name,
};
use base64::Engine;
use flate2::Compression;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{Read, Write};

/// Prefix for version 1 portable preset codes.
pub const CODE_PREFIX: &str = "NZCFG1:";
/// Maximum accepted code length after ASCII whitespace is stripped.
pub const MAX_CODE_LEN: usize = 32 * 1024;
/// Maximum portable JSON payload size.
pub const MAX_JSON_LEN: usize = 64 * 1024;
const TAG_LEN: usize = 8;
const ENVELOPE_HEADER_LEN: usize = 1 + 4;
/// Checksum domain separator: format name plus version, without the colon.
const TAG_CONTEXT: &[u8] = b"NZCFG1";

/// Portable, versioned preset data. Paths, monitor identity, timer, overlay,
/// and other machine-local settings are deliberately absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetCodeV1 {
    /// Original preset name as shown in the Preset dropdown.
    pub name: String,
    pub features: Vec<PresetFeatureV1>,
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
    pub double_click_button: DoubleClickButton,
    pub trust_mode: bool,
    pub allow_duplicate_binds: bool,
    pub advanced: PresetAdvancedV1,
    pub theme: PresetThemeV1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetFeatureV1 {
    pub id: FeatureId,
    pub bind_key: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetAdvancedV1 {
    pub hacking_delay_ms: u64,
    pub hacking_postmessage_count: u32,
    pub hacking_esc_double_tap_delay_ms: u64,
    pub double_click_delay_ms: u64,
    pub double_click_count: u32,
    pub keep_item_button: DoubleClickButton,
    pub keep_item_repress_ms: u64,
    pub bhop_tap_interval_ms: u64,
    pub poll_interval_ms: u64,
    pub no_fall_damage_delay_ms: u64,
    pub quick_exit_delay_ms: u64,
    pub quick_exit_first_x: i32,
    pub quick_exit_first_y: i32,
    pub quick_exit_second_x: i32,
    pub quick_exit_second_y: i32,
    pub fast_loadout_wheel_delta: i32,
    pub fast_loadout_click_pre_delay_ms: u64,
    pub hold_item_tap_delay_ms: u64,
    pub save_item_step_delay_ms: u64,
    pub gangsta_grip_step_delay_ms: u64,
    pub restart_key_delay_ms: u64,
    pub restart_settle_delay_ms: u64,
    pub navigation_block_input: bool,
    pub focus_cache_ttl_ms: u64,
    pub auto_hack_settle_delay_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetThemeV1 {
    pub preset: ThemePreset,
    pub custom_background: [u8; 3],
    pub custom_panel: [u8; 3],
    pub custom_card: [u8; 3],
    pub custom_border: [u8; 3],
    pub custom_accent: [u8; 3],
    pub custom_text: [u8; 3],
    pub custom_muted: [u8; 3],
    pub background_image_opacity: f32,
    pub background_gif_always_animate: bool,
    pub card_opacity: f32,
}

impl PresetCodeV1 {
    /// Build portable data from a saved preset/config snapshot and its
    /// dropdown name.
    pub fn from_config(config: &SerializableConfig, name: &str) -> Self {
        Self {
            name: name.to_string(),
            features: config
                .features
                .iter()
                .map(|feature| PresetFeatureV1 {
                    id: feature.id,
                    bind_key: feature.bind_key.clone(),
                    enabled: feature.enabled,
                })
                .collect(),
            auto_clicker_delay: config.auto_clicker_delay,
            auto_clicker_method: config.auto_clicker_method,
            auto_clicker_click_count: config.auto_clicker_click_count,
            auto_clicker_mode: config.auto_clicker_mode,
            auto_clicker_key: config.auto_clicker_key,
            position_x: config.position_x,
            position_y: config.position_y,
            tips_skip_y_offset: config.tips_skip_y_offset,
            restart_y_offset: config.restart_y_offset,
            hacking_y_offset: config.hacking_y_offset,
            hacking2_y_offset: config.hacking2_y_offset,
            hacking_esc_y_offset: config.hacking_esc_y_offset,
            gun_tool_digit: config.gun_tool_digit,
            double_click_button: config.double_click_button,
            trust_mode: config.trust_mode,
            allow_duplicate_binds: config.allow_duplicate_binds,
            advanced: PresetAdvancedV1::from_options(&config.advanced_options),
            theme: PresetThemeV1::from_theme(&config.theme),
        }
    }

    /// Build a complete preset-file config with app defaults for every local
    /// field the code intentionally does not carry.
    pub fn to_serializable_config(&self) -> SerializableConfig {
        let mut config = SerializableConfig::default();
        config.features = self
            .features
            .iter()
            .map(|feature| SerializableFeature {
                id: feature.id,
                bind_key: feature.bind_key.clone(),
                enabled: feature.enabled,
            })
            .collect();
        config.auto_clicker_delay = self.auto_clicker_delay;
        config.auto_clicker_method = self.auto_clicker_method;
        config.auto_clicker_click_count = self.auto_clicker_click_count;
        config.auto_clicker_mode = self.auto_clicker_mode;
        config.auto_clicker_key = self.auto_clicker_key;
        config.position_x = self.position_x;
        config.position_y = self.position_y;
        config.tips_skip_y_offset = self.tips_skip_y_offset;
        config.restart_y_offset = self.restart_y_offset;
        config.hacking_y_offset = self.hacking_y_offset;
        config.hacking2_y_offset = self.hacking2_y_offset;
        config.hacking_esc_y_offset = self.hacking_esc_y_offset;
        config.gun_tool_digit = self.gun_tool_digit;
        config.double_click_button = self.double_click_button;
        config.trust_mode = self.trust_mode;
        config.allow_duplicate_binds = self.allow_duplicate_binds;
        config.advanced_options = self.advanced.to_options();
        config.theme = self.theme.to_theme();
        config
    }

    pub fn validate(&self) -> Result<(), PresetCodeError> {
        validate_preset(self)
    }
}

impl PresetAdvancedV1 {
    fn from_options(options: &AdvancedOptions) -> Self {
        Self {
            hacking_delay_ms: options.hacking_delay_ms,
            hacking_postmessage_count: options.hacking_postmessage_count,
            hacking_esc_double_tap_delay_ms: options.hacking_esc_double_tap_delay_ms,
            double_click_delay_ms: options.double_click_delay_ms,
            double_click_count: options.double_click_count,
            keep_item_button: options.keep_item_button,
            keep_item_repress_ms: options.keep_item_repress_ms,
            bhop_tap_interval_ms: options.bhop_tap_interval_ms,
            poll_interval_ms: options.poll_interval_ms,
            no_fall_damage_delay_ms: options.no_fall_damage_delay_ms,
            quick_exit_delay_ms: options.quick_exit_delay_ms,
            quick_exit_first_x: options.quick_exit_first_x,
            quick_exit_first_y: options.quick_exit_first_y,
            quick_exit_second_x: options.quick_exit_second_x,
            quick_exit_second_y: options.quick_exit_second_y,
            fast_loadout_wheel_delta: options.fast_loadout_wheel_delta,
            fast_loadout_click_pre_delay_ms: options.fast_loadout_click_pre_delay_ms,
            hold_item_tap_delay_ms: options.hold_item_tap_delay_ms,
            save_item_step_delay_ms: options.save_item_step_delay_ms,
            gangsta_grip_step_delay_ms: options.gangsta_grip_step_delay_ms,
            restart_key_delay_ms: options.restart_key_delay_ms,
            restart_settle_delay_ms: options.restart_settle_delay_ms,
            navigation_block_input: options.navigation_block_input,
            focus_cache_ttl_ms: options.focus_cache_ttl_ms,
            auto_hack_settle_delay_ms: options.auto_hack_settle_delay_ms,
        }
    }

    fn to_options(self) -> AdvancedOptions {
        AdvancedOptions {
            hacking_delay_ms: self.hacking_delay_ms,
            hacking_postmessage_count: self.hacking_postmessage_count,
            hacking_esc_double_tap_delay_ms: self.hacking_esc_double_tap_delay_ms,
            double_click_delay_ms: self.double_click_delay_ms,
            double_click_count: self.double_click_count,
            keep_item_button: self.keep_item_button,
            keep_item_repress_ms: self.keep_item_repress_ms,
            bhop_tap_interval_ms: self.bhop_tap_interval_ms,
            poll_interval_ms: self.poll_interval_ms,
            no_fall_damage_delay_ms: self.no_fall_damage_delay_ms,
            quick_exit_delay_ms: self.quick_exit_delay_ms,
            quick_exit_first_x: self.quick_exit_first_x,
            quick_exit_first_y: self.quick_exit_first_y,
            quick_exit_second_x: self.quick_exit_second_x,
            quick_exit_second_y: self.quick_exit_second_y,
            fast_loadout_wheel_delta: self.fast_loadout_wheel_delta,
            fast_loadout_click_pre_delay_ms: self.fast_loadout_click_pre_delay_ms,
            hold_item_tap_delay_ms: self.hold_item_tap_delay_ms,
            save_item_step_delay_ms: self.save_item_step_delay_ms,
            gangsta_grip_step_delay_ms: self.gangsta_grip_step_delay_ms,
            restart_key_delay_ms: self.restart_key_delay_ms,
            restart_settle_delay_ms: self.restart_settle_delay_ms,
            navigation_block_input: self.navigation_block_input,
            focus_cache_ttl_ms: self.focus_cache_ttl_ms,
            auto_hack_settle_delay_ms: self.auto_hack_settle_delay_ms,
        }
    }

    fn validate(self) -> Result<(), PresetCodeError> {
        max_u64("Hacking delay", self.hacking_delay_ms, 250)?;
        range_u32(
            "Hacking postmessage count",
            self.hacking_postmessage_count,
            1,
            500,
        )?;
        max_u64(
            "Hacking Esc double-tap delay",
            self.hacking_esc_double_tap_delay_ms,
            250,
        )?;
        max_u64("Double-click delay", self.double_click_delay_ms, 500)?;
        range_u32("Double-click count", self.double_click_count, 2, 10)?;
        range_u64("Keep Item repress delay", self.keep_item_repress_ms, 2, 500)?;
        range_u64("Bhop tap interval", self.bhop_tap_interval_ms, 1, 100)?;
        range_u64("Poll interval", self.poll_interval_ms, 1, 100)?;
        max_u64("No Fall Damage delay", self.no_fall_damage_delay_ms, 500)?;
        max_u64("Quick Exit delay", self.quick_exit_delay_ms, 500)?;
        range_i32(
            "Fast Loadout wheel delta",
            self.fast_loadout_wheel_delta,
            -960,
            960,
        )?;
        max_u64(
            "Fast Loadout click pre-delay",
            self.fast_loadout_click_pre_delay_ms,
            500,
        )?;
        max_u64("Hold Item tap delay", self.hold_item_tap_delay_ms, 250)?;
        max_u64("Save Item step delay", self.save_item_step_delay_ms, 500)?;
        max_u64(
            "Gangsta Grip step delay",
            self.gangsta_grip_step_delay_ms,
            250,
        )?;
        max_u64("Restart key delay", self.restart_key_delay_ms, 500)?;
        max_u64("Restart settle delay", self.restart_settle_delay_ms, 500)?;
        max_u64("Focus cache TTL", self.focus_cache_ttl_ms, 1_000)?;
        max_u64(
            "Auto Hack settle delay",
            self.auto_hack_settle_delay_ms,
            500,
        )?;
        Ok(())
    }
}

impl PresetThemeV1 {
    fn from_theme(theme: &ThemeConfig) -> Self {
        Self {
            preset: theme.preset,
            custom_background: theme.custom_background,
            custom_panel: theme.custom_panel,
            custom_card: theme.custom_card,
            custom_border: theme.custom_border,
            custom_accent: theme.custom_accent,
            custom_text: theme.custom_text,
            custom_muted: theme.custom_muted,
            background_image_opacity: theme.background_image_opacity,
            background_gif_always_animate: theme.background_gif_always_animate,
            card_opacity: theme.card_opacity,
        }
    }

    fn to_theme(self) -> ThemeConfig {
        let mut theme = ThemeConfig::default();
        theme.preset = self.preset;
        theme.custom_background = self.custom_background;
        theme.custom_panel = self.custom_panel;
        theme.custom_card = self.custom_card;
        theme.custom_border = self.custom_border;
        theme.custom_accent = self.custom_accent;
        theme.custom_text = self.custom_text;
        theme.custom_muted = self.custom_muted;
        theme.background_image_opacity = self.background_image_opacity;
        theme.background_gif_always_animate = self.background_gif_always_animate;
        theme.card_opacity = self.card_opacity;
        theme
    }

    fn validate(self) -> Result<(), PresetCodeError> {
        opacity("Background image opacity", self.background_image_opacity)?;
        opacity("Card opacity", self.card_opacity)?;
        Ok(())
    }
}

/// Human-readable validation and codec failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetCodeError {
    EmptyCode,
    TooLong,
    WrongPrefix,
    NewerVersion,
    UnsupportedVersion(u64),
    EmptyPayload,
    InvalidBase64,
    EnvelopeTooShort,
    UnknownCodec(u8),
    JsonTooLarge,
    ChecksumMismatch,
    DecompressionLimit,
    DecompressionFailed(String),
    DeclaredLengthMismatch,
    InvalidJson(String),
    SerializationFailed(String),
    CompressionFailed(String),
    InvalidValue(String),
    DuplicateFeature(FeatureId),
    MissingFeature(FeatureId),
}

impl fmt::Display for PresetCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCode => write!(f, "Preset code is empty."),
            Self::TooLong => write!(f, "Preset code is too long (maximum 32 KiB)."),
            Self::WrongPrefix => {
                write!(
                    f,
                    "That is not an NZ preset code (expected the NZCFG1: prefix)."
                )
            }
            Self::NewerVersion => write!(
                f,
                "This preset code was made by a newer version of the app. Update the app to import it."
            ),
            Self::UnsupportedVersion(version) => {
                write!(
                    f,
                    "This preset code uses an unsupported format version ({version})."
                )
            }
            Self::EmptyPayload => write!(f, "Preset code is missing its data."),
            Self::InvalidBase64 => write!(f, "Preset code contains invalid Base64URL data."),
            Self::EnvelopeTooShort => write!(f, "Preset code is truncated."),
            Self::UnknownCodec(codec) => {
                write!(
                    f,
                    "Preset code uses an unknown compression method ({codec})."
                )
            }
            Self::JsonTooLarge => write!(f, "Preset data is too large."),
            Self::ChecksumMismatch => {
                write!(
                    f,
                    "Preset code is incomplete or corrupted (checksum mismatch)."
                )
            }
            Self::DecompressionLimit => write!(f, "Preset data expands beyond the allowed size."),
            Self::DecompressionFailed(error) => {
                write!(f, "Preset data could not be decompressed: {error}")
            }
            Self::DeclaredLengthMismatch => {
                write!(f, "Preset data length does not match its header.")
            }
            Self::InvalidJson(error) => write!(f, "Preset data is not valid JSON: {error}"),
            Self::SerializationFailed(error) => {
                write!(f, "Preset data could not be serialized: {error}")
            }
            Self::CompressionFailed(error) => {
                write!(f, "Preset data could not be compressed: {error}")
            }
            Self::InvalidValue(message) => write!(f, "{message}"),
            Self::DuplicateFeature(id) => {
                write!(f, "Preset contains duplicate feature: {id}.")
            }
            Self::MissingFeature(id) => {
                write!(f, "Preset is missing required feature: {id}.")
            }
        }
    }
}

impl std::error::Error for PresetCodeError {}

fn max_u64(name: &str, value: u64, max: u64) -> Result<(), PresetCodeError> {
    if value > max {
        return Err(PresetCodeError::InvalidValue(format!(
            "{name} must be at most {max}."
        )));
    }
    Ok(())
}

fn range_u64(name: &str, value: u64, min: u64, max: u64) -> Result<(), PresetCodeError> {
    if !(min..=max).contains(&value) {
        return Err(PresetCodeError::InvalidValue(format!(
            "{name} must be between {min} and {max}."
        )));
    }
    Ok(())
}

fn range_u32(name: &str, value: u32, min: u32, max: u32) -> Result<(), PresetCodeError> {
    if !(min..=max).contains(&value) {
        return Err(PresetCodeError::InvalidValue(format!(
            "{name} must be between {min} and {max}."
        )));
    }
    Ok(())
}

fn range_i32(name: &str, value: i32, min: i32, max: i32) -> Result<(), PresetCodeError> {
    if !(min..=max).contains(&value) {
        return Err(PresetCodeError::InvalidValue(format!(
            "{name} must be between {min} and {max}."
        )));
    }
    Ok(())
}

fn validate_preset_name(name: &str) -> Result<(), PresetCodeError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(PresetCodeError::InvalidValue(
            "Preset name cannot be empty.".to_string(),
        ));
    }
    if trimmed.chars().count() > 64 {
        return Err(PresetCodeError::InvalidValue(
            "Preset name must be at most 64 characters.".to_string(),
        ));
    }
    // Reuse the Create flow's sanitizer as the single source of truth. A code
    // name must already be canonical, so anything the sanitizer would strip or
    // rewrite is rejected instead of silently changing the original name.
    match sanitize_preset_name(trimmed) {
        Some(clean) if clean == trimmed => Ok(()),
        _ => Err(PresetCodeError::InvalidValue(
            "Preset name contains invalid characters.".to_string(),
        )),
    }
}

fn opacity(name: &str, value: f32) -> Result<(), PresetCodeError> {
    if !value.is_finite() || !(0.1..=1.0).contains(&value) {
        return Err(PresetCodeError::InvalidValue(format!(
            "{name} must be between 0.1 and 1.0."
        )));
    }
    Ok(())
}

/// Validate all portable values without changing them. Out-of-range values are
/// errors, never clamped.
pub fn validate_preset(preset: &PresetCodeV1) -> Result<(), PresetCodeError> {
    validate_preset_name(&preset.name)?;
    let mut seen = [false; FeatureId::ALL.len()];
    for feature in &preset.features {
        let Some(index) = FeatureId::ALL.iter().position(|id| *id == feature.id) else {
            return Err(PresetCodeError::InvalidValue(format!(
                "Preset contains an unknown feature ID: {}.",
                feature.id
            )));
        };
        if seen[index] {
            return Err(PresetCodeError::DuplicateFeature(feature.id));
        }
        seen[index] = true;
        if let Some(bind_key) = &feature.bind_key {
            if bind_key.len() > 64 || BindKey::from_string(bind_key).is_none() {
                return Err(PresetCodeError::InvalidValue(format!(
                    "Feature {} has an unknown bind key: {}.",
                    feature.id, bind_key
                )));
            }
        }
    }
    for (index, id) in FeatureId::ALL.iter().enumerate() {
        if !seen[index] {
            return Err(PresetCodeError::MissingFeature(*id));
        }
    }

    range_u32(
        "Auto clicker delay",
        preset.auto_clicker_delay,
        crate::worker::AUTO_CLICKER_MIN_DELAY_MS,
        crate::worker::AUTO_CLICKER_MAX_DELAY_MS,
    )?;
    range_u32(
        "Auto clicker click count",
        preset.auto_clicker_click_count,
        1,
        20,
    )?;
    range_u32("Gun/tool digit", preset.gun_tool_digit, 1, 3)?;
    preset.advanced.validate()?;
    preset.theme.validate()?;
    Ok(())
}

/// Encode a validated preset as one `NZCFG1:` line.
pub fn encode_preset(preset: &PresetCodeV1) -> Result<String, PresetCodeError> {
    let mut preset = preset.clone();
    preset.name = preset.name.trim().to_string();
    validate_preset(&preset)?;
    let json = serde_json::to_vec(&preset)
        .map_err(|error| PresetCodeError::SerializationFailed(error.to_string()))?;
    encode_json_bytes(&json)
}

fn encode_json_bytes(json: &[u8]) -> Result<String, PresetCodeError> {
    if json.len() > MAX_JSON_LEN {
        return Err(PresetCodeError::JsonTooLarge);
    }
    let compressed = compress_raw(json)?;
    let (codec, body) = if compressed.len() < json.len() {
        (1u8, compressed.as_slice())
    } else {
        (0u8, json)
    };
    let json_len = u32::try_from(json.len()).map_err(|_| PresetCodeError::JsonTooLarge)?;
    let tag = checksum(codec, json_len, body);
    let mut envelope = Vec::with_capacity(ENVELOPE_HEADER_LEN + body.len() + TAG_LEN);
    envelope.push(codec);
    envelope.extend_from_slice(&json_len.to_be_bytes());
    envelope.extend_from_slice(body);
    envelope.extend_from_slice(&tag);
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(envelope);
    let code = format!("{CODE_PREFIX}{encoded}");
    if code.len() > MAX_CODE_LEN {
        return Err(PresetCodeError::TooLong);
    }
    Ok(code)
}

fn compress_raw(json: &[u8]) -> Result<Vec<u8>, PresetCodeError> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(json)
        .map_err(|error| PresetCodeError::CompressionFailed(error.to_string()))?;
    encoder
        .finish()
        .map_err(|error| PresetCodeError::CompressionFailed(error.to_string()))
}

fn checksum(codec: u8, json_len: u32, body: &[u8]) -> [u8; TAG_LEN] {
    let mut hasher = Sha256::new();
    hasher.update(TAG_CONTEXT);
    hasher.update([codec]);
    hasher.update(json_len.to_be_bytes());
    hasher.update(body);
    let digest = hasher.finalize();
    let mut tag = [0u8; TAG_LEN];
    tag.copy_from_slice(&digest[..TAG_LEN]);
    tag
}

/// Decode and strictly validate one portable preset code.
pub fn decode_preset(code: &str) -> Result<PresetCodeV1, PresetCodeError> {
    // Strip ASCII whitespace and enforce the limit on the stripped code without
    // allocating an unbounded normalized copy.
    let mut normalized = String::with_capacity(code.len().min(MAX_CODE_LEN));
    for character in code.chars() {
        if character.is_ascii_whitespace() {
            continue;
        }
        if normalized.len() + character.len_utf8() > MAX_CODE_LEN {
            return Err(PresetCodeError::TooLong);
        }
        normalized.push(character);
    }
    if normalized.is_empty() {
        return Err(PresetCodeError::EmptyCode);
    }
    let Some(payload) = normalized.strip_prefix(CODE_PREFIX) else {
        return Err(classify_prefix(&normalized));
    };
    if payload.is_empty() {
        return Err(PresetCodeError::EmptyPayload);
    }
    if payload.contains('=') {
        return Err(PresetCodeError::InvalidBase64);
    }
    let envelope = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| PresetCodeError::InvalidBase64)?;
    if envelope.len() < ENVELOPE_HEADER_LEN + TAG_LEN {
        return Err(PresetCodeError::EnvelopeTooShort);
    }
    let codec = envelope[0];
    let json_len =
        u32::from_be_bytes([envelope[1], envelope[2], envelope[3], envelope[4]]) as usize;
    if json_len > MAX_JSON_LEN {
        return Err(PresetCodeError::JsonTooLarge);
    }
    let tag_start = envelope.len() - TAG_LEN;
    let body = &envelope[ENVELOPE_HEADER_LEN..tag_start];
    let tag = &envelope[tag_start..];
    if checksum(codec, json_len as u32, body).as_slice() != tag {
        return Err(PresetCodeError::ChecksumMismatch);
    }
    let json = match codec {
        0 => {
            if body.len() != json_len {
                return Err(PresetCodeError::DeclaredLengthMismatch);
            }
            body.to_vec()
        }
        1 => decompress_body(body, json_len)?,
        other => return Err(PresetCodeError::UnknownCodec(other)),
    };
    if json.len() != json_len {
        return Err(PresetCodeError::DeclaredLengthMismatch);
    }
    let mut preset: PresetCodeV1 = serde_json::from_slice(&json)
        .map_err(|error| PresetCodeError::InvalidJson(error.to_string()))?;
    preset.name = preset.name.trim().to_string();
    validate_preset(&preset)?;
    Ok(preset)
}

fn decompress_body(body: &[u8], declared_len: usize) -> Result<Vec<u8>, PresetCodeError> {
    let decoder = flate2::read::DeflateDecoder::new(body);
    let mut limited = decoder.take((MAX_JSON_LEN + 1) as u64);
    let mut output = Vec::with_capacity(declared_len.min(MAX_JSON_LEN));
    limited
        .read_to_end(&mut output)
        .map_err(|error| PresetCodeError::DecompressionFailed(error.to_string()))?;
    if output.len() > MAX_JSON_LEN {
        return Err(PresetCodeError::DecompressionLimit);
    }
    Ok(output)
}

fn classify_prefix(code: &str) -> PresetCodeError {
    let Some(rest) = code.strip_prefix("NZCFG") else {
        return PresetCodeError::WrongPrefix;
    };
    let Some((version, _)) = rest.split_once(':') else {
        return PresetCodeError::WrongPrefix;
    };
    let Ok(version) = version.parse::<u64>() else {
        return PresetCodeError::WrongPrefix;
    };
    match version {
        1 => PresetCodeError::WrongPrefix,
        2.. => PresetCodeError::NewerVersion,
        other => PresetCodeError::UnsupportedVersion(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{SerializableConfig, ThemePreset};
    use serde_json::{Value, json};

    fn sample_preset() -> PresetCodeV1 {
        let features = FeatureId::ALL
            .iter()
            .enumerate()
            .map(|(index, id)| PresetFeatureV1 {
                id: *id,
                bind_key: match index {
                    0 => Some("F1".to_string()),
                    1 => Some("Mouse 4".to_string()),
                    2 => Some("E".to_string()),
                    3 => Some("Mouse Middle".to_string()),
                    4 => Some("Space".to_string()),
                    _ => None,
                },
                enabled: index % 3 == 0,
            })
            .collect();
        PresetCodeV1 {
            name: "My Preset".to_string(),
            features,
            auto_clicker_delay: 6,
            auto_clicker_method: ClickMethod::PostMessage,
            auto_clicker_click_count: 4,
            auto_clicker_mode: AutoClickerMode::Keyboard,
            auto_clicker_key: ConfigKey::KeyQ,
            position_x: -1920,
            position_y: 240,
            tips_skip_y_offset: 830,
            restart_y_offset: 486,
            hacking_y_offset: -140,
            hacking2_y_offset: -141,
            hacking_esc_y_offset: -142,
            gun_tool_digit: 2,
            double_click_button: DoubleClickButton::Right,
            trust_mode: true,
            allow_duplicate_binds: true,
            advanced: PresetAdvancedV1 {
                hacking_delay_ms: 25,
                hacking_postmessage_count: 3,
                hacking_esc_double_tap_delay_ms: 30,
                double_click_delay_ms: 40,
                double_click_count: 3,
                keep_item_button: DoubleClickButton::Right,
                keep_item_repress_ms: 50,
                bhop_tap_interval_ms: 12,
                poll_interval_ms: 8,
                no_fall_damage_delay_ms: 60,
                quick_exit_delay_ms: 70,
                quick_exit_first_x: 10,
                quick_exit_first_y: 20,
                quick_exit_second_x: 30,
                quick_exit_second_y: 40,
                fast_loadout_wheel_delta: -120,
                fast_loadout_click_pre_delay_ms: 80,
                hold_item_tap_delay_ms: 90,
                save_item_step_delay_ms: 100,
                gangsta_grip_step_delay_ms: 110,
                restart_key_delay_ms: 120,
                restart_settle_delay_ms: 130,
                navigation_block_input: true,
                focus_cache_ttl_ms: 140,
                auto_hack_settle_delay_ms: 150,
            },
            theme: PresetThemeV1 {
                preset: ThemePreset::Gruvbox,
                custom_background: [1, 2, 3],
                custom_panel: [4, 5, 6],
                custom_card: [7, 8, 9],
                custom_border: [10, 11, 12],
                custom_accent: [13, 14, 15],
                custom_text: [16, 17, 18],
                custom_muted: [19, 20, 21],
                background_image_opacity: 0.75,
                background_gif_always_animate: true,
                card_opacity: 0.9,
            },
        }
    }

    fn envelope(codec: u8, declared_len: u32, body: &[u8]) -> String {
        let tag = checksum(codec, declared_len, body);
        let mut bytes = Vec::new();
        bytes.push(codec);
        bytes.extend_from_slice(&declared_len.to_be_bytes());
        bytes.extend_from_slice(body);
        bytes.extend_from_slice(&tag);
        format!(
            "{CODE_PREFIX}{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
        )
    }

    fn code_for_value(value: &Value) -> String {
        encode_json_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
    }

    #[test]
    fn checksum_uses_nzcfg1_domain_without_the_colon() {
        assert_eq!(
            checksum(0, 2, b"{}"),
            [0x14, 0x76, 0x46, 0x97, 0x7c, 0x67, 0x7f, 0x8b]
        );
    }

    #[test]
    fn export_import_round_trip() {
        let preset = sample_preset();
        let code = encode_preset(&preset).unwrap();
        let decoded = decode_preset(&code).unwrap();
        assert_eq!(decoded, preset);
        assert_eq!(decoded.name, "My Preset");
    }

    #[test]
    fn code_has_exact_prefix_and_no_whitespace() {
        let code = encode_preset(&sample_preset()).unwrap();
        assert!(code.starts_with(CODE_PREFIX));
        assert!(!code.contains('\n'));
        assert!(!code.contains('\r'));
        assert!(!code.contains(' '));
        assert!(!code[CODE_PREFIX.len()..].contains('='));
    }

    #[test]
    fn strips_ascii_whitespace_before_decoding() {
        let code = encode_preset(&sample_preset()).unwrap();
        let padded = format!(" \r\n\t{code}\n ");
        assert_eq!(decode_preset(&padded).unwrap(), sample_preset());
    }

    #[test]
    fn rejects_wrong_prefix() {
        assert!(matches!(
            decode_preset("this is not a preset"),
            Err(PresetCodeError::WrongPrefix)
        ));
    }

    #[test]
    fn rejects_newer_version() {
        let error = decode_preset("NZCFG2:AAAA").unwrap_err();
        assert!(matches!(error, PresetCodeError::NewerVersion));
        assert!(error.to_string().contains("newer version"));
    }

    #[test]
    fn rejects_truncated_code() {
        let code = encode_preset(&sample_preset()).unwrap();
        let truncated = &code[..code.len() - 12];
        assert!(decode_preset(truncated).is_err());
    }

    #[test]
    fn one_character_tamper_fails_checksum() {
        let code = encode_preset(&sample_preset()).unwrap();
        let mut characters: Vec<char> = code.chars().collect();
        let index = CODE_PREFIX.len() + 12;
        characters[index] = if characters[index] == 'A' { 'B' } else { 'A' };
        let tampered: String = characters.into_iter().collect();
        assert!(matches!(
            decode_preset(&tampered),
            Err(PresetCodeError::ChecksumMismatch)
        ));
    }

    #[test]
    fn rejects_invalid_base64url_character() {
        assert!(matches!(
            decode_preset("NZCFG1:abc$def"),
            Err(PresetCodeError::InvalidBase64)
        ));
    }

    #[test]
    fn rejects_base64_padding() {
        assert!(matches!(
            decode_preset("NZCFG1:AAAA="),
            Err(PresetCodeError::InvalidBase64)
        ));
    }

    #[test]
    fn rejects_empty_payload() {
        assert!(matches!(
            decode_preset("NZCFG1:"),
            Err(PresetCodeError::EmptyPayload)
        ));
    }

    #[test]
    fn rejects_oversized_input() {
        let code = format!("{CODE_PREFIX}{}", "A".repeat(MAX_CODE_LEN));
        assert!(matches!(
            decode_preset(&code),
            Err(PresetCodeError::TooLong)
        ));
    }

    #[test]
    fn stops_decompression_at_limit() {
        let bomb = vec![b' '; MAX_JSON_LEN + 4096];
        let compressed = compress_raw(&bomb).unwrap();
        let code = envelope(1, MAX_JSON_LEN as u32, &compressed);
        assert!(matches!(
            decode_preset(&code),
            Err(PresetCodeError::DecompressionLimit)
        ));
    }

    #[test]
    fn rejects_declared_length_mismatch() {
        let json = serde_json::to_vec(&sample_preset()).unwrap();
        let code = envelope(0, (json.len() - 1) as u32, &json);
        assert!(matches!(
            decode_preset(&code),
            Err(PresetCodeError::DeclaredLengthMismatch)
        ));
    }

    #[test]
    fn rejects_unknown_field() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .insert("custom_obs_path".to_string(), json!("C:/secret"));
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidJson(_)));
        assert!(error.to_string().contains("unknown field"));
    }

    #[test]
    fn rejects_missing_field() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value.as_object_mut().unwrap().remove("theme");
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidJson(_)));
        assert!(error.to_string().contains("missing field"));
    }

    #[test]
    fn rejects_unknown_enum_value() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["auto_clicker_method"] = json!("Bogus");
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidJson(_)));
    }

    #[test]
    fn rejects_unknown_feature_id() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["features"][0]["id"] = json!("UnknownFeature");
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidJson(_)));
    }

    #[test]
    fn rejects_unknown_codec() {
        let code = envelope(2, 0, &[]);
        assert!(matches!(
            decode_preset(&code),
            Err(PresetCodeError::UnknownCodec(2))
        ));
    }

    #[test]
    fn rejects_duplicate_feature_id() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        let duplicate = value["features"][0].clone();
        value["features"].as_array_mut().unwrap().push(duplicate);
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::DuplicateFeature(_)));
    }

    #[test]
    fn rejects_missing_feature_id() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["features"].as_array_mut().unwrap().pop();
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::MissingFeature(_)));
    }

    #[test]
    fn round_trip_preserves_original_preset_name() {
        let mut preset = sample_preset();
        preset.name = "My Preset".to_string();
        let decoded = decode_preset(&encode_preset(&preset).unwrap()).unwrap();
        assert_eq!(decoded.name, "My Preset");
    }

    #[test]
    fn trims_surrounding_whitespace_from_name() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["name"] = json!("  My Preset  ");
        let decoded = decode_preset(&code_for_value(&value)).unwrap();
        assert_eq!(decoded.name, "My Preset");
    }

    #[test]
    fn rejects_empty_name() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["name"] = json!("   ");
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidValue(_)));
        assert!(error.to_string().contains("empty"));
    }

    #[test]
    fn rejects_name_with_path_separators() {
        for name in ["My/Preset", r"My\Preset"] {
            let mut value = serde_json::to_value(sample_preset()).unwrap();
            value["name"] = json!(name);
            let error = decode_preset(&code_for_value(&value)).unwrap_err();
            assert!(matches!(error, PresetCodeError::InvalidValue(_)));
            assert!(error.to_string().contains("invalid characters"));
        }
    }

    #[test]
    fn rejects_name_longer_than_64_characters() {
        let mut value = serde_json::to_value(sample_preset()).unwrap();
        value["name"] = json!("N".repeat(65));
        let error = decode_preset(&code_for_value(&value)).unwrap_err();
        assert!(matches!(error, PresetCodeError::InvalidValue(_)));
        assert!(error.to_string().contains("64"));
    }

    #[test]
    fn rejects_invalid_bind_key() {
        let mut preset = sample_preset();
        preset.features[0].bind_key = Some("DefinitelyNotAKey".to_string());
        assert!(matches!(
            encode_preset(&preset),
            Err(PresetCodeError::InvalidValue(_))
        ));
    }

    #[test]
    fn rejects_out_of_range_auto_clicker_delay() {
        let mut preset = sample_preset();
        preset.auto_clicker_delay = crate::worker::AUTO_CLICKER_MAX_DELAY_MS + 1;
        assert!(matches!(
            encode_preset(&preset),
            Err(PresetCodeError::InvalidValue(_))
        ));
    }

    #[test]
    fn rejects_out_of_range_advanced_option() {
        let mut preset = sample_preset();
        preset.advanced.double_click_count = 1;
        assert!(matches!(
            encode_preset(&preset),
            Err(PresetCodeError::InvalidValue(_))
        ));
    }

    #[test]
    fn rejects_invalid_theme_opacity() {
        let mut preset = sample_preset();
        preset.theme.card_opacity = 1.1;
        assert!(matches!(
            encode_preset(&preset),
            Err(PresetCodeError::InvalidValue(_))
        ));
    }

    #[test]
    fn preserves_keep_item_repress_50_ms() {
        let preset = sample_preset();
        assert_eq!(preset.advanced.keep_item_repress_ms, 50);
        let decoded = decode_preset(&encode_preset(&preset).unwrap()).unwrap();
        assert_eq!(decoded.advanced.keep_item_repress_ms, 50);
        let config = decoded.to_serializable_config();
        assert_eq!(config.advanced_options.keep_item_repress_ms, 50);
    }

    #[test]
    fn never_encodes_local_paths_or_machine_fields() {
        let mut config = SerializableConfig::default();
        config.features = sample_preset()
            .features
            .into_iter()
            .map(|feature| SerializableFeature {
                id: feature.id,
                bind_key: feature.bind_key,
                enabled: feature.enabled,
            })
            .collect();
        config.monitor_id = "secret-monitor".to_string();
        config.custom_obs_path = Some("C:/secret_obs".to_string());
        config.custom_success_sound = Some("C:/secret_success".to_string());
        config.custom_fail_sound = Some("C:/secret_fail".to_string());
        config.theme.background_image_path = "C:/secret_background.png".to_string();
        let preset = PresetCodeV1::from_config(&config, "My Preset");
        let json = serde_json::to_string(&preset).unwrap();
        for forbidden in [
            "monitor_id",
            "custom_obs_path",
            "custom_success_sound",
            "custom_fail_sound",
            "background_image_path",
            "settings_version",
            "target_time_seconds",
            "overlay_enabled",
            "mirror",
        ] {
            assert!(!json.contains(forbidden), "unexpected key {forbidden}");
        }
        let decoded = decode_preset(&encode_preset(&preset).unwrap()).unwrap();
        let rebuilt = decoded.to_serializable_config();
        assert_eq!(rebuilt.monitor_id, "1");
        assert_eq!(rebuilt.custom_obs_path, None);
        assert_eq!(rebuilt.custom_success_sound, None);
        assert_eq!(rebuilt.custom_fail_sound, None);
        assert_eq!(rebuilt.theme.background_image_path, "");
    }
}
