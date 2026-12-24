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

/// Simulates the colour of key `key_index` for the selected effect at time
/// `t` (seconds). `brightness`, `speed` and `direction` follow the protocol
/// ranges `0..=5`, `0..=5`, `0..=3`; `mode` is the effect ID `0..=19`.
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
    if mode == 0
        || mode >= LIGHT_MODE_COUNT
        || brightness == 0
        || total_keys == 0
        || base == [0, 0, 0] && color_mode != 1
    {
        return [0, 0, 0];
    }
    let total = total_keys.max(1) as f32;
    let pos = key_index as f32 / (total - 1.0).max(1.0);
    let speed_factor = 0.25 + speed.min(5) as f32 * 0.22;
    let dir = match direction {
        1 => -1.0,
        2 => 1.7,
        3 => -1.7,
        _ => 1.0,
    };
    let phase = t * speed_factor * dir;
    let rainbow = color_mode == 1;
    let hue_base = phase * 70.0 + pos * 300.0;
    let base = if rainbow {
        hsv(hue_base, 0.9, 1.0)
    } else {
        base
    };
    let sin01 = |value: f32| (value.sin() * 0.5 + 0.5).clamp(0.0, 1.0);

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
            let wave = 1.0 - ((pos * 3.0 + phase).rem_euclid(1.0));
            scale(base, 0.15 + wave * 0.85)
        }
        6 => {
            let h = (phase * 80.0 + pos * 360.0).rem_euclid(360.0);
            hsv(h, 0.9, 1.0)
        }
        7 => scale(base, 0.25 + 0.75 * sin01(t * speed_factor * 4.0)),
        8 => hsv((phase * 90.0 + pos * 240.0).rem_euclid(360.0), 0.95, 1.0),
        9 => {
            let center = (pos - 0.5).abs() * 2.0;
            let ring = sin01(center * 6.0 - t * speed_factor * 6.0);
            scale(base, 0.2 + ring * 0.8)
        }
        10 => {
            let wave = sin01((pos + phase) * std::f32::consts::TAU);
            scale(base, 0.2 + wave * 0.8)
        }
        11 => {
            let wave = sin01(key_index as f32 * 0.45 - phase * 5.0);
            scale(base, 0.2 + wave * 0.8)
        }
        12 => {
            let angle = key_index as f32 / total * std::f32::consts::TAU + phase * 3.0;
            scale(base, 0.35 + ((angle.cos() * 0.5 + 0.5) * 0.65))
        }
        13 => {
            let cell = (phase * 4.0).fract();
            let distance = (pos - cell).abs();
            scale(base, (1.0 - distance * 4.0).clamp(0.08, 1.0))
        }
        14 => {
            let head = phase.rem_euclid(1.0);
            let distance = (pos - head).abs();
            scale(base, (1.0 - distance * 5.0).clamp(0.08, 1.0))
        }
        15 => scale(base, 0.25 + 0.75 * sin01((pos * 9.0 - phase * 7.0) * 1.4)),
        16 => scale(base, 0.25 + 0.75 * sin01(pos * 7.0 + phase * 4.0)),
        17 => scale(base, 0.2 + 0.8 * sin01(t * speed_factor * 5.0)),
        18 => scale(base, 0.2 + pos * 0.8),
        19 => {
            let bounce = 1.0 - (phase.rem_euclid(2.0) - 1.0).abs();
            scale(base, 1.0 - (pos - bounce).abs())
        }
        _ => base,
    };
    let intensity = brightness.min(5) as f32 / 5.0;
    scale(color, intensity)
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
    fn every_mode_produces_bounded_colours() {
        for mode in 0..LIGHT_MODE_COUNT {
            for key in [0usize, 17, 79] {
                let rgb = preview_color(mode, [200, 80, 20], mode % 2, 5, 4, 2, 1.23, key, 80);
                assert_eq!(rgb.len(), 3);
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
