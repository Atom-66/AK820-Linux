//! Perceived RGB preview and colour-correction helpers.
//!
//! These routines never build HID reports. They drive the live keyboard
//! visualisation in the GUI, simulating the selected effect, brightness,
//! speed and direction, plus an optional white-balance/gamma correction to
//! approximate the SMD LEDs of the AK820 Pro.

use serde::{Deserialize, Serialize};

use crate::protocol::{LIGHT_MODES, LIGHT_MODE_COUNT};

/// Channel gains and gamma applied to the raw RGB value for the corrected
/// preview ("skorygowany" vs "surowy").
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RgbCorrection {
    pub r_gain: f32,
    pub g_gain: f32,
    pub b_gain: f32,
    pub gamma: f32,
}

impl Default for RgbCorrection {
    fn default() -> Self {
        Self {
            r_gain: 1.0,
            g_gain: 1.0,
            b_gain: 1.0,
            gamma: 1.0,
        }
    }
}

impl RgbCorrection {
    pub fn clamped(self) -> Self {
        let gain = |v: f32| {
            if v.is_finite() {
                v.clamp(0.1, 3.0)
            } else {
                1.0
            }
        };
        let gamma = if self.gamma.is_finite() {
            self.gamma.clamp(0.3, 3.0)
        } else {
            1.0
        };
        Self {
            r_gain: gain(self.r_gain),
            g_gain: gain(self.g_gain),
            b_gain: gain(self.b_gain),
            gamma,
        }
    }

    /// Applies gamma and per-channel gain to a raw colour.
    pub fn apply(self, rgb: [u8; 3]) -> [u8; 3] {
        let c = self.clamped();
        let channel = |value: u8, gain: f32| -> u8 {
            let normalized = (value as f32 / 255.0).powf(c.gamma) * gain;
            (normalized * 255.0).round().clamp(0.0, 255.0) as u8
        };
        [
            channel(rgb[0], c.r_gain),
            channel(rgb[1], c.g_gain),
            channel(rgb[2], c.b_gain),
        ]
    }
}

/// Parses `#RRGGBB` / `RRGGBB` into bytes.
pub fn parse_hex(color: &str) -> Option<[u8; 3]> {
    let text = color.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).ok();
    Some([parse(0..2)?, parse(2..4)?, parse(4..6)?])
}

pub fn to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn scale(rgb: [u8; 3], factor: f32) -> [u8; 3] {
    let f = factor.clamp(0.0, 1.5);
    [
        (rgb[0] as f32 * f).clamp(0.0, 255.0) as u8,
        (rgb[1] as f32 * f).clamp(0.0, 255.0) as u8,
        (rgb[2] as f32 * f).clamp(0.0, 255.0) as u8,
    ]
}

fn hsv(hue_deg: f32, sat: f32, val: f32) -> [u8; 3] {
    let h = hue_deg.rem_euclid(360.0) / 60.0;
    let c = val * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = val - c;
    [
        ((r + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).clamp(0.0, 255.0) as u8,
    ]
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Simulates the colour of a key at normalized physical position `(x, y)`
/// (`0..=1`, left-to-right and top-to-bottom) for the selected effect at time
/// `t` (seconds). `brightness`, `speed` and `direction` follow the protocol
/// ranges `0..=5`, `0..=5`, `0..=3`; `mode` is the effect ID `0..=19`.
///
/// Horizontal effects (including `mode = 1` static + `color_mode = 1`
/// rainbow) flow along the `x` axis, i.e. column by column from left to
/// right, matching the physical 75% layout used by the vendor preview.
#[allow(clippy::too_many_arguments)]
pub fn preview_color_xy(
    mode: u8,
    base: [u8; 3],
    color_mode: u8,
    brightness: u8,
    speed: u8,
    direction: u8,
    t: f32,
    x: f32,
    y: f32,
    key_index: usize,
    total_keys: usize,
) -> [u8; 3] {
    if mode == 0
        || mode >= LIGHT_MODE_COUNT
        || brightness == 0
        || total_keys == 0
        || base == [0, 0, 0] && color_mode != 1
    {
        return [0, 0, 0];
    }
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(0.0, 1.0);
    let speed_factor = 0.25 + speed.min(5) as f32 * 0.22;
    let dir = match direction {
        1 => -1.0,
        2 => 1.7,
        3 => -1.7,
        _ => 1.0,
    };
    let phase = t * speed_factor * dir;
    let rainbow = color_mode == 1;
    let hue_base = x * 300.0 - phase * 70.0;
    let base = if rainbow {
        hsv(hue_base, 0.9, 1.0)
    } else {
        base
    };
    let sin01 = |value: f32| (value.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let dx = x - 0.5;
    let dy = y - 0.5;
    let radius = (dx * dx + dy * dy).sqrt() * 2.0;

    let color = match mode {
        1 => base,
        2 => {
            let active = ((t * speed_factor * 3.0) as usize) % total_keys.max(1);
            if active == key_index {
                base
            } else {
                [0, 0, 0]
            }
        }
        3 => {
            let active = ((t * speed_factor * 3.0) as usize) % total_keys.max(1);
            if active == key_index {
                [0, 0, 0]
            } else {
                base
            }
        }
        4 => {
            let cell = (t * speed_factor * 9.0) as u32;
            let h = hash(key_index as u32 ^ cell.wrapping_mul(0x9e37_79b9));
            if h.is_multiple_of(5) {
                scale(base, 1.0)
            } else {
                scale(base, 0.16)
            }
        }
        5 => {
            // Falling: a wave travelling down the rows.
            let wave = 1.0 - (y * 3.0 - phase * 2.0).rem_euclid(1.0);
            scale(base, 0.15 + wave * 0.85)
        }
        6 => {
            let h = (x * 360.0 - phase * 80.0).rem_euclid(360.0);
            hsv(h, 0.9, 1.0)
        }
        7 => scale(base, 0.25 + 0.75 * sin01(t * speed_factor * 4.0)),
        8 => hsv((x * 240.0 - phase * 90.0).rem_euclid(360.0), 0.95, 1.0),
        9 => {
            // Outward: rings expanding from the centre of the board.
            let ring = sin01(radius * 6.0 - phase * 6.0);
            scale(base, 0.2 + ring * 0.8)
        }
        10 => {
            // Scrolling: horizontal wave left -> right.
            let wave = sin01((x - phase).rem_euclid(1.0) * std::f32::consts::TAU);
            scale(base, 0.2 + wave * 0.8)
        }
        11 => {
            // Rolling: vertical colour bands moving along the columns.
            let wave = sin01(x * 9.0 - phase * 5.0);
            scale(base, 0.2 + wave * 0.8)
        }
        12 => {
            // Rotating: radial sweep around the keyboard centre.
            let angle = dy.atan2(dx) + phase * 3.0;
            scale(base, 0.35 + ((angle.cos() * 0.5 + 0.5) * 0.65))
        }
        13 => {
            // Explode: a ring travelling outward from the centre.
            let cell = (phase * 4.0).rem_euclid(1.0);
            let distance = (radius - cell).abs();
            scale(base, (1.0 - distance * 4.0).clamp(0.08, 1.0))
        }
        14 => {
            // Launch: sweep moving left -> right.
            let head = phase.rem_euclid(1.0);
            let distance = (x - head).abs();
            scale(base, (1.0 - distance * 4.0).clamp(0.08, 1.0))
        }
        15 => {
            // Ripples: concentric rings animated radially.
            scale(base, 0.25 + 0.75 * sin01(radius * 9.0 - phase * 7.0))
        }
        16 => scale(base, 0.25 + 0.75 * sin01(x * 7.0 - phase * 4.0)),
        17 => scale(base, 0.2 + 0.8 * sin01(t * speed_factor * 5.0)),
        18 => {
            // Tilt: vertical brightness ramp top -> bottom.
            scale(base, 0.2 + y * 0.8)
        }
        19 => {
            // Shuttle: a bright band bouncing horizontally.
            let bounce = 1.0 - (phase.rem_euclid(2.0) - 1.0).abs();
            scale(base, 1.0 - (x - bounce).abs())
        }
        _ => base,
    };
    let intensity = brightness.min(5) as f32 / 5.0;
    scale(color, intensity)
}

/// Convenience wrapper using a flat key index (kept for callers without
/// layout geometry); horizontal axis only.
#[allow(clippy::too_many_arguments)]
pub fn preview_color(
    mode: u8,
    base: [u8; 3],
    color_mode: u8,
    brightness: u8,
    speed: u8,
    direction: u8,
    t: f32,
    key_index: usize,
    total_keys: usize,
) -> [u8; 3] {
    let total = total_keys.max(1);
    let pos = key_index as f32 / (total.saturating_sub(1).max(1)) as f32;
    preview_color_xy(
        mode, base, color_mode, brightness, speed, direction, t, pos, 0.5, key_index, total,
    )
}

/// Human-readable effect name for the UI.
pub fn mode_name(mode: u8) -> &'static str {
    LIGHT_MODES.get(mode as usize).copied().unwrap_or("?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correction_identity_and_gain_gamma_behaviour() {
        let identity = RgbCorrection::default();
        assert_eq!(identity.apply([10, 120, 255]), [10, 120, 255]);
        let red = RgbCorrection {
            r_gain: 2.0,
            gamma: 1.0,
            ..Default::default()
        };
        let out = red.apply([100, 100, 100]);
        assert!(out[0] > out[1]);
        assert_eq!(out[1], out[2]);
        let gamma = RgbCorrection {
            gamma: 2.0,
            ..Default::default()
        };
        assert!(gamma.apply([128, 128, 128])[0] < 128);
    }

    #[test]
    fn preview_off_and_brightness_zero_are_dark() {
        assert_eq!(
            preview_color(0, [255, 0, 0], 0, 5, 3, 0, 1.0, 0, 80),
            [0, 0, 0]
        );
        assert_eq!(
            preview_color(1, [255, 0, 0], 0, 0, 3, 0, 1.0, 0, 80),
            [0, 0, 0]
        );
    }

    #[test]
    fn static_mode_uses_colour_and_brightness() {
        let full = preview_color(1, [255, 128, 0], 0, 5, 3, 0, 0.0, 4, 80);
        assert_eq!(full, [255, 128, 0]);
        let dim = preview_color(1, [255, 128, 0], 0, 2, 3, 0, 0.0, 4, 80);
        assert!(dim[0] < full[0] && dim[0] > 0);
    }

    #[test]
    fn breath_effect_changes_over_time() {
        let a = preview_color(7, [255, 128, 0], 0, 5, 5, 0, 0.0, 0, 80);
        let b = preview_color(7, [255, 128, 0], 0, 5, 5, 0, 0.4, 0, 80);
        assert_ne!(a, b);
    }

    #[test]
    fn rainbow_static_flows_across_columns_left_to_right() {
        let same_x_a = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.25, 0.1, 0, 80);
        let same_x_b = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.25, 0.9, 40, 80);
        assert_eq!(same_x_a, same_x_b, "columns must share one colour");
        let other_column = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.75, 0.1, 10, 80);
        assert_ne!(same_x_a, other_column, "different columns must differ");

        // At t = 0.5 s the colour that was at x must have moved to a larger x
        // (left -> right flow), with speed 5 => speed_factor 1.35.
        let t = 0.5;
        let speed_factor = 0.25 + 5.0 * 0.22;
        let shift = phase_shift(t, speed_factor) / 300.0;
        let x0 = 0.2;
        let before = preview_color_xy(1, [0, 0, 0], 1, 5, 5, 0, 0.0, x0, 0.5, 0, 80);
        let after = preview_color_xy(1, [0, 0, 0], 1, 5, 5, 0, t, x0 + shift, 0.5, 0, 80);
        for channel in 0..3 {
            assert!(
                (before[channel] as i16 - after[channel] as i16).abs() <= 2,
                "expected left-to-right shift: {before:?} vs {after:?}"
            );
        }
    }

    fn phase_shift(t: f32, speed_factor: f32) -> f32 {
        t * speed_factor * 70.0
    }

    #[test]
    fn falling_and_scrolling_use_row_and_column_axes() {
        let fall_same_row_a = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.4, 0, 80);
        let fall_same_row_b = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.9, 0.4, 60, 80);
        assert_eq!(fall_same_row_a, fall_same_row_b);
        let fall_next_row = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.8, 40, 80);
        assert_ne!(fall_same_row_a, fall_next_row);

        let scroll_same_col_a = preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.4, 0.1, 0, 80);
        let scroll_same_col_b =
            preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.4, 0.9, 60, 80);
        assert_eq!(scroll_same_col_a, scroll_same_col_b);
        let scroll_next_col = preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.8, 0.1, 40, 80);
        assert_ne!(scroll_same_col_a, scroll_next_col);
    }

    #[test]
    fn every_mode_produces_bounded_colours() {
        for mode in 0..LIGHT_MODE_COUNT {
            for key in [0usize, 17, 79] {
                let rgb = preview_color(mode, [200, 80, 20], mode % 2, 5, 4, 2, 1.23, key, 80);
                assert_eq!(rgb.len(), 3);
                let xy = preview_color_xy(
                    mode,
                    [200, 80, 20],
                    mode % 2,
                    5,
                    4,
                    2,
                    1.23,
                    0.3,
                    0.7,
                    key,
                    80,
                );
                assert_eq!(xy.len(), 3);
            }
        }
    }

    #[test]
    fn hex_parse_and_format_roundtrip() {
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("00AAff"), Some([0, 170, 255]));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(to_hex([255, 128, 0]), "#ff8000");
    }
}
