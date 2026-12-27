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

/// Calibrated multi-colour palettes sampled from the supplied Ajazz preview
/// GIFs (`rgb_previews/` and `direction_gifs/`). Used whenever live
/// Device -> Host colours are unavailable (disconnected keyboard or
/// `--dry-run`). Each effect keeps its own character instead of one generic
/// rainbow: e.g. `falling` is blue/indigo, `spectrum` teal/blue, `static`
/// cyan/green/amber/blue columns.
pub const CALIBRATED_PALETTES: [&[[u8; 3]]; 20] = [
    &[],
    &[
        [64, 196, 204],
        [92, 220, 140],
        [230, 150, 70],
        [120, 140, 230],
    ],
    &[[90, 200, 220], [130, 160, 230], [220, 120, 160]],
    &[[230, 200, 120], [120, 220, 200], [230, 140, 110]],
    &[
        [74, 150, 214],
        [112, 196, 196],
        [118, 126, 220],
        [96, 200, 140],
        [210, 150, 92],
    ],
    &[
        [70, 110, 190],
        [96, 146, 222],
        [64, 96, 168],
        [128, 160, 224],
    ],
    &[
        [138, 96, 228],
        [102, 140, 232],
        [86, 206, 142],
        [210, 86, 126],
        [228, 150, 80],
    ],
    &[[86, 170, 228], [112, 150, 210], [142, 196, 220]],
    &[
        [70, 168, 228],
        [86, 200, 214],
        [124, 196, 232],
        [160, 210, 232],
    ],
    &[
        [214, 96, 140],
        [186, 92, 200],
        [228, 140, 100],
        [120, 210, 150],
    ],
    &[
        [80, 140, 214],
        [96, 190, 200],
        [120, 130, 224],
        [210, 160, 90],
    ],
    &[
        [80, 140, 214],
        [120, 196, 200],
        [200, 120, 130],
        [150, 190, 130],
    ],
    &[
        [146, 224, 150],
        [102, 110, 224],
        [88, 200, 132],
        [176, 160, 224],
    ],
    &[
        [110, 190, 230],
        [86, 204, 180],
        [180, 130, 220],
        [230, 150, 120],
    ],
    &[[120, 180, 230], [160, 196, 240], [80, 140, 220]],
    &[[120, 180, 230], [150, 210, 210], [210, 150, 130]],
    &[
        [120, 190, 200],
        [96, 150, 210],
        [160, 200, 150],
        [128, 110, 200],
    ],
    &[
        [80, 200, 210],
        [96, 170, 230],
        [160, 200, 230],
        [220, 160, 100],
    ],
    &[
        [110, 190, 200],
        [96, 150, 210],
        [140, 190, 180],
        [200, 170, 110],
    ],
    &[
        [120, 220, 140],
        [150, 110, 220],
        [96, 190, 220],
        [220, 140, 160],
    ],
];

/// Maps a hue into the calibrated palette of an effect with linear blending
/// between neighbouring palette entries.
pub fn calibrated_color(mode: u8, hue_deg: f32) -> [u8; 3] {
    let palette = CALIBRATED_PALETTES
        .get(mode as usize)
        .copied()
        .unwrap_or(&[]);
    if palette.is_empty() {
        return hsv(hue_deg.rem_euclid(360.0), 0.9, 1.0);
    }
    let count = palette.len() as f32;
    let position = hue_deg.rem_euclid(360.0) / 360.0 * count;
    let index = position.floor() as usize % palette.len();
    let next = (index + 1) % palette.len();
    let t = position.fract();
    let a = palette[index];
    let b = palette[next];
    [
        (a[0] as f32 * (1.0 - t) + b[0] as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
        (a[1] as f32 * (1.0 - t) + b[1] as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
        (a[2] as f32 * (1.0 - t) + b[2] as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
    ]
}

/// Optional key-press pulse that drives the reactive effects (single-on,
/// explode, launch, ripples). `age` is seconds since the key at
/// `(origin_x, origin_y)` was pressed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewPulse {
    pub origin_x: f32,
    pub origin_y: f32,
    pub age: f32,
}

/// Reactive modes that stay dark until a key is pressed in the preview.
pub const PULSE_DRIVEN_MODES: [u8; 4] = [2, 13, 14, 15];

pub fn is_pulse_driven_mode(mode: u8) -> bool {
    PULSE_DRIVEN_MODES.contains(&mode)
}

pub fn is_reactive_mode(mode: u8) -> bool {
    is_pulse_driven_mode(mode) || mode == 3
}

fn speed_factor(speed: u8) -> f32 {
    0.25 + speed.min(5) as f32 * 0.22
}

/// Signed motion phase for a mode. Directional modes reverse sign when the
/// confirmed direction byte selects the opposite arrow; other modes always use
/// `+1`.
pub fn direction_sign(mode: u8, direction: u8) -> f32 {
    match crate::protocol::direction_arrow(mode, direction) {
        Some(crate::protocol::DirectionArrow::Left | crate::protocol::DirectionArrow::Up) => -1.0,
        _ => 1.0,
    }
}

/// Simulates the colour of a key at normalized physical position `(x, y)`
/// (`0..=1`, left-to-right and top-to-bottom) for the selected effect at time
/// `t` (seconds). `brightness`, `speed` and `direction` follow the protocol
/// ranges `0..=5`, `0..=5`, `0..=3`; `mode` is the effect ID `0..=19`.
///
/// Strict colour modes:
/// * `color_mode == 0` (single) always derives every key colour from `base`
///   (only brightness/saturation shading, never a rainbow);
/// * `color_mode == 1` (rgb) uses the multi-colour HSV palette;
/// * `mode == 1` (static) never depends on `t` — rainbow columns are placed
///   statically left-to-right.
#[allow(clippy::too_many_arguments)]
pub fn preview_color_xy_pulse(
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
    pulse: Option<PreviewPulse>,
) -> [u8; 3] {
    if mode == 0
        || mode >= LIGHT_MODE_COUNT
        || brightness == 0
        || total_keys == 0
        || (base == [0, 0, 0] && color_mode != 1)
    {
        return [0, 0, 0];
    }
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(0.0, 1.0);
    let single = color_mode != 1;
    let intensity = brightness.min(5) as f32 / 5.0;

    // Static: no `t` dependence at all (single and rainbow).
    if mode == 1 {
        let color = if single {
            base
        } else {
            calibrated_color(1, x * 300.0)
        };
        return scale(color, intensity);
    }

    let speed_factor = speed_factor(speed);
    let sign = direction_sign(mode, direction);
    let phase = t * speed_factor * sign;
    let sin01 = |value: f32| (value.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let dx = x - 0.5;
    let dy = y - 0.5;
    let radius = (dx * dx + dy * dy).sqrt() * 2.0;

    // Hue used only when color_mode == 1; single mode always falls back to base.
    let mut hue = x * 300.0 - phase * 70.0;
    let with_pulse = |panel: Option<PreviewPulse>, radius_scale: f32| -> Option<(f32, f32)> {
        let pulse = panel?;
        if pulse.age < 0.0 || pulse.age > 1.6 {
            return None;
        }
        let odx = x - pulse.origin_x.clamp(0.0, 1.0);
        let ody = y - pulse.origin_y.clamp(0.0, 1.0);
        let dist = (odx * odx + ody * ody).sqrt() * radius_scale;
        let env = (1.0 - pulse.age / 1.6).clamp(0.0, 1.0);
        Some((dist, env))
    };

    let factor = match mode {
        // SingleOn: only the pressed key (or nearest cluster) lights up.
        2 => {
            let Some((dist, env)) = with_pulse(pulse, 1.0) else {
                return [0, 0, 0];
            };
            hue = dist * 600.0 + t * 90.0;
            ((1.0 - dist / 0.18).clamp(0.0, 1.0) * env).max(0.0)
        }
        // SingleOff: all keys stay lit; the pressed key turns off briefly.
        3 => {
            if let Some((dist, env)) = with_pulse(pulse, 1.0) {
                1.0 - (1.0 - dist / 0.18).clamp(0.0, 1.0) * env
            } else {
                1.0
            }
        }
        // Glittering: sparse random flashes across the board.
        4 => {
            let cell = (t * speed_factor * 9.0) as u32;
            let h = hash(key_index as u32 ^ cell.wrapping_mul(0x9e37_79b9));
            hue = x * 300.0 + phase * 20.0 + (h % 360) as f32 * 0.05;
            if h.is_multiple_of(5) {
                1.0
            } else {
                0.16
            }
        }
        // Falling: a wave travelling down the rows.
        5 => {
            let wave = 1.0 - (y * 3.0 - phase * 2.0).rem_euclid(1.0);
            hue = x * 300.0 - phase * 70.0;
            0.15 + wave * 0.85
        }
        // Colourful: always a moving rainbow in rgb mode; single uses base.
        6 => {
            hue = (x * 360.0 + y * 120.0 - phase * 80.0).rem_euclid(360.0);
            1.0
        }
        // Breath: smooth global brightness breathing.
        7 => {
            hue = x * 300.0 + t * speed_factor * 50.0;
            0.25 + 0.75 * sin01(t * speed_factor * 4.0)
        }
        // Spectrum: static-ish rainbow gradient sweeping across columns.
        8 => {
            hue = (x * 240.0 - phase * 90.0).rem_euclid(360.0);
            1.0
        }
        // Outward: rings expanding from the board centre.
        9 => {
            let ring = sin01(radius * 6.0 - phase * 6.0);
            hue = x * 300.0 - phase * 70.0;
            0.2 + ring * 0.8
        }
        // Scrolling: vertical wave (▲/▼ direction, byte 0x02 / 0x03).
        10 => {
            let wave = sin01((y - phase * 0.5).rem_euclid(1.0) * std::f32::consts::TAU);
            hue = (y * 300.0 - phase * 70.0).rem_euclid(360.0);
            0.2 + wave * 0.8
        }
        // Rolling: horizontal bands (◀/▶ direction, byte 0x01 / 0x00).
        11 => {
            let wave = sin01(x * 9.0 - phase * 5.0);
            hue = (x * 300.0 - phase * 70.0).rem_euclid(360.0);
            0.2 + wave * 0.8
        }
        // Rotating: radial sweep around the keyboard centre.
        12 => {
            let angle = dy.atan2(dx) + phase * 3.0;
            hue = angle.to_degrees().rem_euclid(360.0);
            0.35 + (angle.cos() * 0.5 + 0.5) * 0.65
        }
        // Explode: ring expanding from the pressed key.
        13 => {
            let Some((dist, env)) = with_pulse(pulse, 2.0) else {
                return [0, 0, 0];
            };
            let ring = pulse.map(|p| p.age).unwrap_or(0.0) * speed_factor * 0.9;
            hue = (dist * 420.0 + t * 80.0).rem_euclid(360.0);
            (1.0 - (dist - ring).abs() * 5.0).clamp(0.0, 1.0) * env
        }
        // Launch: a launch wave racing from the pressed key outward.
        14 => {
            let Some((dist, env)) = with_pulse(pulse, 2.0) else {
                return [0, 0, 0];
            };
            let head = pulse.map(|p| p.age).unwrap_or(0.0) * speed_factor * 1.3;
            hue = (dist * 320.0 + t * 160.0).rem_euclid(360.0);
            (1.0 - (dist - head).abs() * 5.0).clamp(0.0, 1.0) * env
        }
        // Ripples: concentric rings repeating from the pressed key.
        15 => {
            let Some((dist, env)) = with_pulse(pulse, 2.0) else {
                return [0, 0, 0];
            };
            let age = pulse.map(|p| p.age).unwrap_or(0.0);
            hue = (dist * 400.0 + age * 120.0).rem_euclid(360.0);
            (0.25 + 0.75 * sin01(dist * 18.0 - age * speed_factor * 10.0)) * env
        }
        // Flowing: horizontal flow wave (◀/▶ direction).
        16 => {
            let wave = sin01(x * 7.0 - phase * 4.0);
            hue = (x * 300.0 - phase * 70.0).rem_euclid(360.0);
            0.25 + 0.75 * wave
        }
        // Pulsating: global pulse.
        17 => {
            hue = (x * 300.0 + t * speed_factor * 40.0).rem_euclid(360.0);
            0.2 + 0.8 * sin01(t * speed_factor * 5.0)
        }
        // Tilt: diagonal wave moving horizontally (◀/▶ direction).
        18 => {
            let coord = x + 0.35 * y;
            let wave = sin01(coord * 5.0 - phase * 4.0);
            hue = (coord * 300.0 - phase * 70.0).rem_euclid(360.0);
            0.2 + 0.8 * wave
        }
        // Shuttle: bright band bouncing horizontally.
        19 => {
            let bounce = 1.0 - (phase.rem_euclid(2.0) - 1.0).abs();
            hue = x * 300.0 - phase * 70.0;
            (1.0 - (x - bounce).abs()).clamp(0.0, 1.0)
        }
        _ => 1.0,
    };

    let color = if single {
        base
    } else {
        calibrated_color(mode, hue)
    };
    scale(color, factor.clamp(0.0, 1.0) * intensity)
}

/// Wrapper without a reactive pulse.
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
    preview_color_xy_pulse(
        mode, base, color_mode, brightness, speed, direction, t, x, y, key_index, total_keys, None,
    )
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
    fn static_mode_is_motionless_for_single_and_rainbow() {
        for (color_mode, base) in [(0u8, [255u8, 128, 0]), (0u8, [0, 0, 0]), (1u8, [0, 0, 0])] {
            for x in [0.05, 0.25, 0.5, 0.75, 0.95] {
                for y in [0.1, 0.5, 0.9] {
                    let a = preview_color_xy(1, base, color_mode, 5, 5, 0, 0.0, x, y, 0, 80);
                    let b = preview_color_xy(1, base, color_mode, 5, 5, 0, 5.0, x, y, 0, 80);
                    assert_eq!(a, b, "static mode must ignore time (mode {color_mode})");
                }
            }
        }
        // Static rainbow: identical columns, differing colours left -> right.
        let left = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.2, 0.1, 0, 80);
        let left_other_row = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.2, 0.9, 40, 80);
        assert_eq!(left, left_other_row);
        let right = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.8, 0.1, 10, 80);
        assert_ne!(left, right);
        let left_t5 = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 5.0, 0.2, 0.1, 0, 80);
        assert_eq!(left, left_t5);
    }

    #[test]
    fn single_color_mode_never_produces_rainbow() {
        for mode in 1..LIGHT_MODE_COUNT {
            for color_mode_base in [[255u8, 0, 0], [0, 255, 0], [0, 0, 255]] {
                for t in [0.0, 0.37, 1.9] {
                    for (x, y) in [(0.1, 0.2), (0.5, 0.5), (0.9, 0.8)] {
                        let rgb = preview_color_xy_pulse(
                            mode,
                            color_mode_base,
                            0,
                            5,
                            4,
                            0,
                            t,
                            x,
                            y,
                            12,
                            80,
                            Some(PreviewPulse {
                                origin_x: 0.5,
                                origin_y: 0.5,
                                age: 0.2,
                            }),
                        );
                        // A single-colour effect can only scale the chosen colour:
                        // channels that are zero in the base stay zero.
                        for channel in 0..3 {
                            if color_mode_base[channel] == 0 {
                                assert_eq!(
                                    rgb[channel], 0,
                                    "mode {mode} produced rainbow channel {channel} in single mode"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn direction_arrows_reverse_motion_in_supported_modes() {
        let sample_mode = |mode: u8, direction: u8, t: f32| -> Vec<[u8; 3]> {
            let mut samples = Vec::with_capacity(121);
            for iy in 0..11 {
                for ix in 0..11 {
                    samples.push(preview_color_xy(
                        mode,
                        [255, 0, 0],
                        0,
                        5,
                        4,
                        direction,
                        t,
                        ix as f32 / 10.0,
                        iy as f32 / 10.0,
                        iy * 11 + ix,
                        121,
                    ));
                }
            }
            samples
        };
        let brightness = |rgb: [u8; 3]| rgb.into_iter().map(u32::from).sum::<u32>();

        // Vertical scrolling: up = 0x02 moves the wave upward, down = 0x03 downward.
        let peak_y = |direction: u8, t: f32| {
            let mut best = (0usize, 0u32);
            for iy in 0..21 {
                let y = iy as f32 / 20.0;
                let value = brightness(preview_color_xy(
                    10,
                    [255, 0, 0],
                    0,
                    5,
                    5,
                    direction,
                    t,
                    0.4,
                    y,
                    0,
                    80,
                ));
                if value > best.1 {
                    best = (iy, value);
                }
            }
            best.0 as i32
        };
        let down_start = peak_y(0x03, 0.0);
        let down_later = peak_y(0x03, 0.25);
        let up_start = peak_y(0x02, 0.0);
        let up_later = peak_y(0x02, 0.25);
        assert_ne!(down_start, down_later);
        assert!(
            down_later > down_start,
            "down arrow must move wave to larger y"
        );
        assert!(up_later < up_start, "up arrow must move wave to smaller y");

        // Horizontal directional modes: left = 0x01 moves toward smaller x,
        // right = 0x00 toward larger x.
        for mode in [11u8, 16, 18] {
            let peak_x = |direction: u8, t: f32| {
                let mut best = (0usize, 0u32);
                for ix in 0..81 {
                    let x = ix as f32 / 80.0;
                    let value = brightness(preview_color_xy(
                        mode,
                        [255, 0, 0],
                        0,
                        5,
                        5,
                        direction,
                        t,
                        x,
                        0.5,
                        0,
                        80,
                    ));
                    if value > best.1 {
                        best = (ix, value);
                    }
                }
                best.0 as i32
            };
            let right_start = peak_x(0x00, 0.0);
            let right_later = peak_x(0x00, 0.08);
            let left_start = peak_x(0x01, 0.0);
            let left_later = peak_x(0x01, 0.08);
            assert!(
                right_later > right_start,
                "mode {mode}: right arrow must move wave to larger x ({right_start} -> {right_later})"
            );
            assert!(
                left_later < left_start,
                "mode {mode}: left arrow must move wave to smaller x ({left_start} -> {left_later})"
            );
        }

        // Every directional mode must produce a different frame for its two arrows.
        for mode in crate::protocol::LIGHT_MODES_WITH_DIRECTION {
            let (first, second) = if crate::protocol::light_mode_direction_is_vertical(mode) {
                (0x02, 0x03)
            } else {
                (0x01, 0x00)
            };
            let one = sample_mode(mode, first, 0.4);
            let two = sample_mode(mode, second, 0.4);
            assert_ne!(one, two, "mode {mode}: direction must change the frame");
        }
        let rot_left = sample_mode(12, 0x01, 0.4);
        let rot_right = sample_mode(12, 0x00, 0.4);
        assert_ne!(rot_left, rot_right);
    }

    #[test]
    fn reactive_modes_respond_to_key_press_pulse() {
        let center = PreviewPulse {
            origin_x: 0.5,
            origin_y: 0.5,
            age: 0.2,
        };
        let colors = |mode: u8, pulse: Option<PreviewPulse>| -> Vec<[u8; 3]> {
            (0..9)
                .flat_map(|iy| {
                    (0..9).map(move |ix| {
                        preview_color_xy_pulse(
                            mode,
                            [255, 0, 0],
                            0,
                            5,
                            4,
                            0,
                            0.0,
                            ix as f32 / 8.0,
                            iy as f32 / 8.0,
                            iy * 9 + ix,
                            81,
                            pulse,
                        )
                    })
                })
                .collect()
        };
        for mode in [2u8, 13, 14, 15] {
            let idle = colors(mode, None);
            assert!(
                idle.iter().all(|rgb| *rgb == [0, 0, 0]),
                "mode {mode} must be dark without a pulse"
            );
            let active = colors(mode, Some(center));
            assert!(
                active.iter().any(|rgb| *rgb != [0, 0, 0]),
                "mode {mode} must light keys after a pulse"
            );
        }
        // SingleOff is lit when idle and turns the pressed key darker.
        let idle = colors(3, None);
        assert!(idle.iter().any(|rgb| *rgb != [0, 0, 0]));
        let pressed = preview_color_xy_pulse(
            3,
            [255, 0, 0],
            0,
            5,
            4,
            0,
            0.0,
            0.5,
            0.5,
            40,
            81,
            Some(center),
        );
        let idle_center = preview_color_xy(3, [255, 0, 0], 0, 5, 4, 0, 0.0, 0.5, 0.5, 40, 81);
        assert!(pressed[0] < idle_center[0]);
    }

    #[test]
    fn falling_and_scrolling_use_row_and_column_axes() {
        let fall_same_row_a = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.4, 0, 80);
        let fall_same_row_b = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.9, 0.4, 60, 80);
        assert_eq!(fall_same_row_a, fall_same_row_b);
        let fall_next_row = preview_color_xy(5, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.8, 40, 80);
        assert_ne!(fall_same_row_a, fall_next_row);

        // Scrolling has ▲/▼ (vertical), so columns of the same row share colour.
        let scroll_same_row_a = preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.4, 0, 80);
        let scroll_same_row_b =
            preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.9, 0.4, 60, 80);
        assert_eq!(scroll_same_row_a, scroll_same_row_b);
        let scroll_next_row = preview_color_xy(10, [255, 0, 0], 0, 5, 3, 0, 0.3, 0.1, 0.8, 40, 80);
        assert_ne!(scroll_same_row_a, scroll_next_row);
    }

    #[test]
    fn static_single_colour_fills_every_key_with_clean_base_colour() {
        let base = [255, 0, 0];
        let positions = crate::model::key_positions();
        for t in [0.0, 0.75, 4.25] {
            for (index, (id, (x, y))) in positions.iter().enumerate() {
                let rgb = preview_color_xy(
                    1,
                    base,
                    0, // Single color
                    5, // max brightness
                    3,
                    0,
                    t,
                    *x,
                    *y,
                    index,
                    positions.len(),
                );
                assert_eq!(rgb, base, "static single key {id} at t={t} not clean red");
            }
        }
        // Dimmer brightness scales uniformly, still one hue only (R>0, G=B=0).
        for (index, (_, (x, y))) in positions.iter().enumerate() {
            let rgb = preview_color_xy(1, base, 0, 3, 3, 0, 1.0, *x, *y, index, positions.len());
            assert_eq!(rgb, [153, 0, 0]);
        }
    }

    #[test]
    fn static_colourful_and_mode_06_use_their_own_palettes_not_stale_ones() {
        // 01 static Colorful is time-independent and multicolour.
        let left_a = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.05, 0.5, 0, 80);
        let left_b = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 3.0, 0.05, 0.5, 0, 80);
        let right = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.95, 0.5, 10, 80);
        assert_eq!(left_a, left_b);
        assert_ne!(left_a, right);
        assert_eq!(left_a, calibrated_color(1, 0.05 * 300.0));
        // 06 colourful keeps its own calibrated palette and is never monochrome.
        let m6 = preview_color_xy(6, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.3, 0.4, 5, 80);
        let m1 = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.3, 0.4, 5, 80);
        assert_ne!(m6, m1, "mode 06 must not reuse static palette slot");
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
    fn calibrated_palettes_cover_modes_and_remain_varied() {
        assert_eq!(CALIBRATED_PALETTES.len(), LIGHT_MODE_COUNT as usize);
        assert!(CALIBRATED_PALETTES[0].is_empty());
        for mode in 1..LIGHT_MODE_COUNT {
            assert!(
                !CALIBRATED_PALETTES[mode as usize].is_empty(),
                "mode {mode} needs a calibrated palette"
            );
            let a = calibrated_color(mode, 10.0);
            let b = calibrated_color(mode, 190.0);
            assert_ne!(a, b, "palette for mode {mode} should vary with hue");
        }
        // Static rainbow still differs left to right and ignores time.
        let left = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.05, 0.5, 0, 80);
        let right = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 0.0, 0.95, 0.5, 10, 80);
        let later = preview_color_xy(1, [0, 0, 0], 1, 5, 3, 0, 4.0, 0.05, 0.5, 0, 80);
        assert_ne!(left, right);
        assert_eq!(left, later);
    }

    #[test]
    fn hex_parse_and_format_roundtrip() {
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("00AAff"), Some([0, 170, 255]));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(to_hex([255, 128, 0]), "#ff8000");
    }
}
