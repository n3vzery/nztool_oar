//! Derives the "From Background" theme palette from the user's wallpaper.
//!
//! The wallpaper is sampled down to at most 64x64 pixels, reduced to a few
//! dominant colors with a median-cut quantizer, and mapped onto the same seven
//! color slots every built-in theme uses (background, panel, card, border,
//! accent, text, muted). Saturation and lightness are clamped into the range the
//! built-in themes already occupy, and a WCAG contrast guardrail lifts text and
//! muted text until they clear their minimum ratio against the background.
//!
//! This module never touches the wallpaper feature itself: the caller hands over
//! an already-decoded image (see `ui::load_background_image`), so selecting the
//! theme does not re-read the file unless the wallpaper is reloaded.

use eframe::egui;
use serde::{Deserialize, Serialize};

/// Longest side of the analysed sample. 64x64 is 4096 pixels, which the
/// median-cut quantizer handles instantly and is plenty for dominant colors.
pub const MAX_SAMPLE_SIDE: usize = 64;

/// Number of palette buckets the median-cut quantizer produces.
pub const PALETTE_BUCKETS: usize = 8;

/// WCAG AA for normal text: primary text in the UI must clear this.
pub const MIN_TEXT_CONTRAST: f32 = 4.5;
/// Muted text is secondary/small hints; AA large text is 3.0.
pub const MIN_MUTED_CONTRAST: f32 = 3.0;
/// Accents carry icons and highlighted values: AA large text is 3.0.
pub const MIN_ACCENT_CONTRAST: f32 = 3.0;

/// HSL saturation below which an image counts as near-monochrome.
pub const MONOCHROME_SATURATION: f32 = 0.12;

// Guardrail ranges, chosen to sit inside the built-in themes' own range.
const BACKGROUND_L: (f32, f32) = (0.05, 0.13);
const BACKGROUND_S: f32 = 0.30;
const TEXT_L: (f32, f32) = (0.88, 0.96);
const TEXT_S: f32 = 0.12;
const MUTED_L: (f32, f32) = (0.50, 0.64);
const MUTED_S: f32 = 0.15;
const ACCENT_L: (f32, f32) = (0.55, 0.82);
const ACCENT_S: (f32, f32) = (0.45, 0.90);
const BORDER_L: (f32, f32) = (0.16, 0.34);
const BORDER_S: f32 = 0.40;
const PANEL_STEP: f32 = 0.045;
const CARD_STEP: f32 = 0.075;
const BORDER_ACCENT_MIX: f32 = 0.30;
const MONOCHROME_NEUTRAL_BG: f32 = 0.08;
const MONOCHROME_NEUTRAL_TEXT: f32 = 0.94;
const MONOCHROME_NEUTRAL_MUTED: f32 = 0.62;
const MONOCHROME_NEUTRAL_BORDER: f32 = 0.24;
const MONOCHROME_ACCENT_S: f32 = 0.55;
const MONOCHROME_ACCENT_L: f32 = 0.72;
const NEUTRAL_ACCENT: [u8; 3] = [0xf0, 0xf0, 0xf0];

/// The seven color slots of the theme system, filled from a wallpaper.
///
/// Stored in `ThemeConfig` so the generated theme survives a restart without
/// decoding the picture again.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ThemePalette {
    pub background: [u8; 3],
    pub panel: [u8; 3],
    pub card: [u8; 3],
    pub border: [u8; 3],
    pub accent: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
}

impl ThemePalette {
    /// Same colors as the built-in Default preset; used until the first
    /// generation (and whenever an image cannot be analysed).
    pub const DEFAULT: Self = Self {
        background: [0x0d, 0x0d, 0x0d],
        panel: [0x18, 0x18, 0x18],
        card: [0x16, 0x16, 0x16],
        border: [0x2a, 0x2a, 0x2a],
        accent: [0xf0, 0xf0, 0xf0],
        text: [0xf0, 0xf0, 0xf0],
        muted: [0xa9, 0xa9, 0xa9],
    };
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug)]
struct Hsl {
    h: f32,
    s: f32,
    l: f32,
}

/// One median-cut bucket: its average color and how much of the picture it
/// covers. `coverage` keeps a tiny saturated speck from winning the accent.
#[derive(Clone, Copy, Debug)]
struct Representative {
    hsl: Hsl,
    coverage: f32,
}

/// Downscales a decoded picture to at most 64x64 pixels by averaging source
/// blocks. Fully transparent pixels are skipped, so PNGs with alpha do not drag
/// the palette toward black.
pub fn sample_image(image: &egui::ColorImage) -> Vec<[u8; 3]> {
    let [width, height] = image.size;
    if width == 0 || height == 0 || image.pixels.len() < width * height {
        return Vec::new();
    }

    let longest = width.max(height);
    let (dst_w, dst_h) = if longest <= MAX_SAMPLE_SIDE {
        (width, height)
    } else {
        let scale = MAX_SAMPLE_SIDE as f32 / longest as f32;
        (
            ((width as f32 * scale).round() as usize).clamp(1, MAX_SAMPLE_SIDE),
            ((height as f32 * scale).round() as usize).clamp(1, MAX_SAMPLE_SIDE),
        )
    };

    let mut out = Vec::with_capacity(dst_w * dst_h);
    for ty in 0..dst_h {
        let y0 = ty * height / dst_h;
        let y1 = ((ty + 1) * height / dst_h).max(y0 + 1);
        for tx in 0..dst_w {
            let x0 = tx * width / dst_w;
            let x1 = ((tx + 1) * width / dst_w).max(x0 + 1);
            let mut sum = [0u32; 3];
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let px = image.pixels[y * width + x];
                    if px.a() < 8 {
                        continue;
                    }
                    sum[0] += px.r() as u32;
                    sum[1] += px.g() as u32;
                    sum[2] += px.b() as u32;
                    count += 1;
                }
            }
            if count == 0 {
                out.push([0, 0, 0]);
            } else {
                out.push([
                    (sum[0] / count) as u8,
                    (sum[1] / count) as u8,
                    (sum[2] / count) as u8,
                ]);
            }
        }
    }
    out
}

/// Builds the theme palette from a sample produced by `sample_image`.
pub fn palette_from_sample(sample: &[[u8; 3]]) -> ThemePalette {
    if sample.is_empty() {
        return ThemePalette::DEFAULT;
    }

    let total = sample.len() as f32;
    let reps: Vec<Representative> = median_cut(sample, PALETTE_BUCKETS)
        .into_iter()
        .filter_map(|bucket| {
            let rgb = average_color(&bucket)?;
            Some(Representative {
                hsl: rgb_to_hsl(rgb),
                coverage: bucket.len() as f32 / total,
            })
        })
        .collect();
    if reps.is_empty() {
        return ThemePalette::DEFAULT;
    }

    let max_saturation = reps.iter().fold(0.0f32, |m, r| m.max(r.hsl.s));
    if max_saturation < MONOCHROME_SATURATION {
        return monochrome_palette(&reps);
    }

    let accent = *reps
        .iter()
        .max_by(|a, b| accent_score(a).total_cmp(&accent_score(b)))
        .expect("reps is non-empty");

    let darkest = reps.iter().map(|r| r.hsl.l).fold(f32::INFINITY, f32::min);
    let dark = reps
        .iter()
        .filter(|r| r.hsl.l <= darkest + 0.12 && r.hsl.s >= 0.03)
        .max_by(|a, b| a.hsl.s.total_cmp(&b.hsl.s))
        .unwrap_or(&accent);

    let lightest = reps
        .iter()
        .map(|r| r.hsl.l)
        .fold(f32::NEG_INFINITY, f32::max);
    let light = reps
        .iter()
        .filter(|r| r.hsl.l >= lightest - 0.12)
        .min_by(|a, b| a.hsl.s.total_cmp(&b.hsl.s))
        .unwrap_or(&accent);

    build_palette(dark.hsl, light.hsl, accent.hsl)
}

/// Neutral grays for a near-monochrome picture, with the picture's own hue kept
/// on the accent (a pure grayscale picture has no hue, so the accent stays the
/// neutral Default one).
fn monochrome_palette(reps: &[Representative]) -> ThemePalette {
    let tint = reps
        .iter()
        .max_by(|a, b| a.hsl.s.total_cmp(&b.hsl.s))
        .copied()
        .unwrap_or(Representative {
            hsl: Hsl {
                h: 0.0,
                s: 0.0,
                l: 0.5,
            },
            coverage: 1.0,
        });

    let background = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: MONOCHROME_NEUTRAL_BG,
    });
    let panel = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: (MONOCHROME_NEUTRAL_BG + PANEL_STEP).min(0.22),
    });
    let card = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: (MONOCHROME_NEUTRAL_BG + CARD_STEP).min(0.24),
    });
    let border = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: MONOCHROME_NEUTRAL_BORDER,
    });
    let text = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: MONOCHROME_NEUTRAL_TEXT,
    });
    let muted = hsl_to_rgb(Hsl {
        h: tint.hsl.h,
        s: 0.0,
        l: MONOCHROME_NEUTRAL_MUTED,
    });
    let accent = if tint.hsl.s >= 0.02 {
        hsl_to_rgb(Hsl {
            h: tint.hsl.h,
            s: MONOCHROME_ACCENT_S,
            l: MONOCHROME_ACCENT_L,
        })
    } else {
        NEUTRAL_ACCENT
    };

    let text = ensure_contrast(text, background, MIN_TEXT_CONTRAST);
    let muted = ensure_contrast(muted, background, MIN_MUTED_CONTRAST);
    let accent = ensure_contrast(accent, background, MIN_ACCENT_CONTRAST);

    ThemePalette {
        background,
        panel,
        card,
        border,
        accent,
        text,
        muted,
    }
}

/// Maps the sampled colors onto the seven theme slots. The darkest color drives
/// the background and its surfaces, the lightest one drives text and muted text,
/// and the most saturated dominant one becomes the accent.
fn build_palette(dark: Hsl, light: Hsl, accent: Hsl) -> ThemePalette {
    let background = Hsl {
        h: dark.h,
        s: dark.s.min(BACKGROUND_S),
        l: dark.l.clamp(BACKGROUND_L.0, BACKGROUND_L.1),
    };
    let panel = Hsl {
        h: background.h,
        s: background.s,
        l: (background.l + PANEL_STEP).min(0.22),
    };
    let card = Hsl {
        h: background.h,
        s: background.s,
        l: (background.l + CARD_STEP).min(0.24),
    };
    let text = Hsl {
        h: light.h,
        s: light.s.min(TEXT_S),
        l: light.l.clamp(TEXT_L.0, TEXT_L.1),
    };
    let muted = Hsl {
        h: text.h,
        s: (text.s * 0.6).min(MUTED_S),
        l: text.l.clamp(MUTED_L.0, MUTED_L.1),
    };
    let accent = Hsl {
        h: accent.h,
        s: accent.s.clamp(ACCENT_S.0, ACCENT_S.1),
        l: accent.l.clamp(ACCENT_L.0, ACCENT_L.1),
    };

    let background_rgb = hsl_to_rgb(background);
    let panel_rgb = hsl_to_rgb(panel);
    let card_rgb = hsl_to_rgb(card);
    let text_rgb = hsl_to_rgb(text);
    let muted_rgb = hsl_to_rgb(muted);
    let accent_rgb = hsl_to_rgb(accent);

    let border_hsl = rgb_to_hsl(mix_rgb(card_rgb, accent_rgb, BORDER_ACCENT_MIX));
    let border_rgb = hsl_to_rgb(Hsl {
        h: border_hsl.h,
        s: border_hsl.s.min(BORDER_S),
        l: border_hsl.l.clamp(BORDER_L.0, BORDER_L.1),
    });

    ThemePalette {
        background: background_rgb,
        panel: panel_rgb,
        card: card_rgb,
        border: border_rgb,
        accent: ensure_contrast(accent_rgb, background_rgb, MIN_ACCENT_CONTRAST),
        text: ensure_contrast(text_rgb, background_rgb, MIN_TEXT_CONTRAST),
        muted: ensure_contrast(muted_rgb, background_rgb, MIN_MUTED_CONTRAST),
    }
}

fn accent_score(rep: &Representative) -> f32 {
    rep.hsl.s * (0.5 + 0.5 * rep.coverage.sqrt())
}

fn median_cut(pixels: &[[u8; 3]], target: usize) -> Vec<Vec<[u8; 3]>> {
    let mut buckets: Vec<Vec<[u8; 3]>> = vec![pixels.to_vec()];
    while buckets.len() < target {
        let Some(index) = buckets
            .iter()
            .enumerate()
            .filter(|(_, bucket)| bucket.len() >= 2)
            .max_by_key(|(_, bucket)| channel_range(bucket))
            .map(|(index, _)| index)
        else {
            break;
        };
        if channel_range(&buckets[index]).0 == 0 {
            break;
        }
        let (left, right) = split_bucket(&buckets[index]);
        buckets[index] = left;
        buckets.push(right);
    }
    buckets
}

/// (largest per-channel range, pixel count) for a bucket.
fn channel_range(bucket: &[[u8; 3]]) -> (u8, usize) {
    let mut min = [u8::MAX; 3];
    let mut max = [0u8; 3];
    for rgb in bucket {
        for channel in 0..3 {
            min[channel] = min[channel].min(rgb[channel]);
            max[channel] = max[channel].max(rgb[channel]);
        }
    }
    let range = (0..3)
        .map(|channel| max[channel] - min[channel])
        .max()
        .unwrap_or(0);
    (range, bucket.len())
}

fn split_bucket(bucket: &[[u8; 3]]) -> (Vec<[u8; 3]>, Vec<[u8; 3]>) {
    let mut min = [u8::MAX; 3];
    let mut max = [0u8; 3];
    for rgb in bucket {
        for channel in 0..3 {
            min[channel] = min[channel].min(rgb[channel]);
            max[channel] = max[channel].max(rgb[channel]);
        }
    }
    let split_channel = (0..3)
        .max_by_key(|&channel| max[channel] - min[channel])
        .unwrap_or(0);

    let mut sorted = bucket.to_vec();
    sorted.sort_unstable_by_key(|rgb| rgb[split_channel]);
    let middle = sorted.len() / 2;
    let right = sorted.split_off(middle);
    (sorted, right)
}

fn average_color(bucket: &[[u8; 3]]) -> Option<[u8; 3]> {
    if bucket.is_empty() {
        return None;
    }
    let count = bucket.len() as u32;
    let mut sum = [0u32; 3];
    for rgb in bucket {
        for channel in 0..3 {
            sum[channel] += rgb[channel] as u32;
        }
    }
    Some([
        (sum[0] / count) as u8,
        (sum[1] / count) as u8,
        (sum[2] / count) as u8,
    ])
}

fn rgb_to_hsl(rgb: [u8; 3]) -> Hsl {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let delta = max - min;
    if delta <= f32::EPSILON {
        return Hsl { h: 0.0, s: 0.0, l };
    }
    let s = if l > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let h = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    Hsl {
        h: (h * 60.0).rem_euclid(360.0),
        s: s.clamp(0.0, 1.0),
        l,
    }
}

fn hsl_to_rgb(hsl: Hsl) -> [u8; 3] {
    let h = hsl.h.rem_euclid(360.0);
    let s = hsl.s.clamp(0.0, 1.0);
    let l = hsl.l.clamp(0.0, 1.0);
    if s <= f32::EPSILON {
        let value = (l * 255.0).round() as u8;
        return [value, value, value];
    }
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [to_channel(r1 + m), to_channel(g1 + m), to_channel(b1 + m)]
}

fn to_channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn mix_rgb(from: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    [
        mix(from[0], to[0]),
        mix(from[1], to[1]),
        mix(from[2], to[2]),
    ]
}

/// WCAG 2.1 relative luminance of an sRGB color.
pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    fn channel(value: u8) -> f32 {
        let linear = value as f32 / 255.0;
        if linear <= 0.03928 {
            linear / 12.92
        } else {
            ((linear + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// WCAG 2.1 contrast ratio, 1.0 (identical) .. 21.0 (black on white).
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (bright, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (bright + 0.05) / (dark + 0.05)
}

/// Moves the foreground's lightness away from the background until the contrast
/// ratio clears `minimum`. This is the guardrail that keeps text readable on
/// palettes the raw image would have made too flat.
pub fn ensure_contrast(foreground: [u8; 3], background: [u8; 3], minimum: f32) -> [u8; 3] {
    if contrast_ratio(foreground, background) >= minimum {
        return foreground;
    }
    let lighten = relative_luminance(foreground) >= relative_luminance(background);
    let mut hsl = rgb_to_hsl(foreground);
    let mut color = foreground;
    // 64 steps of 0.02 lightness reach either end of the scale from anywhere.
    for _ in 0..64 {
        hsl.l = if lighten {
            (hsl.l + 0.02).min(1.0)
        } else {
            (hsl.l - 0.02).max(0.0)
        };
        color = hsl_to_rgb(hsl);
        if contrast_ratio(color, background) >= minimum {
            break;
        }
        if (lighten && hsl.l >= 1.0) || (!lighten && hsl.l <= 0.0) {
            break;
        }
    }
    color
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::{
        MIN_ACCENT_CONTRAST, MIN_MUTED_CONTRAST, MIN_TEXT_CONTRAST, ThemePalette, contrast_ratio,
        ensure_contrast, palette_from_sample, relative_luminance, rgb_to_hsl, sample_image,
    };

    fn solid(color: [u8; 3], len: usize) -> Vec<[u8; 3]> {
        vec![color; len]
    }

    fn split(first: [u8; 3], second: [u8; 3], half: usize) -> Vec<[u8; 3]> {
        let mut sample = solid(first, half);
        sample.extend(solid(second, half));
        sample
    }

    #[test]
    fn solid_wallpaper_downsamples_and_becomes_a_dark_theme_with_a_blue_accent() {
        let image = egui::ColorImage::new([128, 64], egui::Color32::from_rgb(0x33, 0x66, 0xcc));
        let sample = sample_image(&image);
        assert_eq!(sample.len(), 64 * 32);
        assert!(sample.iter().all(|rgb| *rgb == [0x33, 0x66, 0xcc]));

        let palette = palette_from_sample(&sample);
        assert!(relative_luminance(palette.background) < 0.2);
        assert!(rgb_to_hsl(palette.text).l >= 0.85);
        assert!(contrast_ratio(palette.text, palette.background) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(palette.muted, palette.background) >= MIN_MUTED_CONTRAST);
        assert!(contrast_ratio(palette.accent, palette.background) >= MIN_ACCENT_CONTRAST);

        let accent = rgb_to_hsl(palette.accent);
        assert!((accent.h - 220.0).abs() < 12.0, "accent hue {}", accent.h);
        assert!(accent.s >= 0.45);
        assert!(palette.accent[2] > palette.accent[0]);
    }

    #[test]
    fn two_color_split_takes_the_saturated_half_as_accent() {
        let sample = split([0x10, 0x18, 0x20], [0xff, 0x7a, 0x1a], 2048);
        let palette = palette_from_sample(&sample);

        let accent = rgb_to_hsl(palette.accent);
        assert!((accent.h - 25.0).abs() < 12.0, "accent hue {}", accent.h);
        assert!(palette.accent[0] > 180);
        assert!(palette.accent[1] > 80);
        assert!(palette.accent[2] < 110);
        assert!(relative_luminance(palette.background) < 0.05);
        assert!(contrast_ratio(palette.text, palette.background) >= MIN_TEXT_CONTRAST);
    }

    #[test]
    fn near_monochrome_wallpaper_falls_back_to_neutral_grays_and_keeps_the_hue_on_the_accent() {
        let mut sample = Vec::new();
        for index in 0..4096u32 {
            let value = 0x6a + (index % 0x30) as u8;
            sample.push([value, value.saturating_add(3), value.saturating_add(10)]);
        }

        let palette = palette_from_sample(&sample);
        assert_eq!(palette.background[0], palette.background[1]);
        assert_eq!(palette.background[1], palette.background[2]);
        assert_eq!(palette.panel[0], palette.panel[1]);
        assert_eq!(palette.text[0], palette.text[1]);
        assert!(
            palette.accent[2] > palette.accent[0],
            "accent keeps the blue tint"
        );
        assert!(contrast_ratio(palette.text, palette.background) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(palette.muted, palette.background) >= MIN_MUTED_CONTRAST);
        assert!(contrast_ratio(palette.accent, palette.background) >= MIN_ACCENT_CONTRAST);
    }

    #[test]
    fn very_bright_wallpaper_still_gets_a_dark_background_and_readable_text() {
        let sample = solid([0xff, 0xf7, 0xe0], 4096);
        let palette = palette_from_sample(&sample);

        assert!(relative_luminance(palette.background) < 0.2);
        assert!(rgb_to_hsl(palette.text).l >= 0.85);
        assert!(contrast_ratio(palette.text, palette.background) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(palette.muted, palette.background) >= MIN_MUTED_CONTRAST);
        assert!(contrast_ratio(palette.accent, palette.background) >= MIN_ACCENT_CONTRAST);
    }

    #[test]
    fn contrast_guard_lifts_text_that_is_too_close_to_the_background() {
        let background = [0x20, 0x20, 0x20];
        let text = [0x3a, 0x3a, 0x3a];
        assert!(contrast_ratio(text, background) < MIN_TEXT_CONTRAST);

        let fixed = ensure_contrast(text, background, MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(fixed, background) >= MIN_TEXT_CONTRAST);
        assert!(rgb_to_hsl(fixed).l > rgb_to_hsl(text).l);
    }

    #[test]
    fn empty_sample_falls_back_to_the_default_palette() {
        assert_eq!(palette_from_sample(&[]), ThemePalette::DEFAULT);
    }
}
