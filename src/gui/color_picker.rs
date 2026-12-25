//! Shared colour picker widgets: 2D saturation/value field, hue strip,
//! RGB sliders, HEX field, quick swatches and recent-colour history.

use eframe::egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};

use super::i18n::tr;
use super::theme::{ACCENT, BORDER, CARD_HOVER, INPUT_BG, MUTED};
use crate::settings::KeyboardLanguage;

pub fn hsv_to_rgb(hue: f32, sat: f32, val: f32) -> [u8; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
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

pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= 1e-6 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let sat = if max <= 1e-6 { 0.0 } else { delta / max };
    (hue.rem_euclid(360.0), sat, max)
}

pub fn rgb_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

pub fn parse_rgb_hex(input: &str) -> Option<[u8; 3]> {
    let trimmed = input.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
    let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
    let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
    Some([r, g, b])
}

fn hsv_mesh(rect: egui::Rect, hue: f32) -> egui::Mesh {
    const COLS: usize = 16;
    const ROWS: usize = 12;
    let mut mesh = egui::Mesh::default();
    for iy in 0..=ROWS {
        for ix in 0..=COLS {
            let s = ix as f32 / COLS as f32;
            let v = 1.0 - iy as f32 / ROWS as f32;
            let pos = Pos2::new(
                rect.left() + rect.width() * s,
                rect.top() + rect.height() * (1.0 - v),
            );
            let rgb = hsv_to_rgb(hue, s, v);
            mesh.colored_vertex(pos, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
    }
    let stride = (COLS + 1) as u32;
    for iy in 0..ROWS as u32 {
        for ix in 0..COLS as u32 {
            let a = iy * stride + ix;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, d, c);
        }
    }
    mesh
}

fn hue_mesh(rect: egui::Rect) -> egui::Mesh {
    const COLS: usize = 36;
    let mut mesh = egui::Mesh::default();
    for ix in 0..=COLS {
        let t = ix as f32 / COLS as f32;
        let rgb = hsv_to_rgb(t * 360.0, 1.0, 1.0);
        let x = rect.left() + rect.width() * t;
        let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
    }
    for ix in 0..COLS as u32 {
        let a = ix * 2;
        mesh.add_triangle(a, a + 2, a + 1);
        mesh.add_triangle(a + 1, a + 2, a + 3);
    }
    mesh
}

/// 2D saturation/value picker. Returns the new `(sat, val)` while dragging.
pub fn sv_picker(
    ui: &mut egui::Ui,
    hue: f32,
    sat: f32,
    val: f32,
    width: f32,
    height: f32,
) -> Option<(f32, f32)> {
    let width = width.clamp(90.0, 280.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(hsv_mesh(rect, hue)));
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let marker = Pos2::new(
        rect.left() + sat * rect.width(),
        rect.top() + (1.0 - val) * rect.height(),
    );
    painter.circle_stroke(marker, 5.0, Stroke::new(2.0, Color32::WHITE));
    painter.circle_stroke(marker, 5.0, Stroke::new(1.0, Color32::BLACK));
    let pointer = response
        .interact_pointer_pos()
        .or_else(|| ui.ctx().pointer_interact_pos())
        .or_else(|| response.hover_pos());
    if response.clicked() || response.dragged() {
        if let Some(pointer) = pointer {
            let s = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let v = (1.0 - (pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            return Some((s, v));
        }
    }
    None
}

pub fn hue_slider(ui: &mut egui::Ui, hue: f32, width: f32) -> Option<f32> {
    let width = width.clamp(90.0, 280.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::click_and_drag());
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(hue_mesh(rect)));
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let marker_x = rect.left() + hue.rem_euclid(360.0) / 360.0 * rect.width();
    painter.rect_filled(
        egui::Rect::from_min_max(
            Pos2::new(marker_x - 2.0, rect.top() - 3.0),
            Pos2::new(marker_x + 2.0, rect.bottom() + 3.0),
        ),
        2.0,
        Color32::WHITE,
    );
    let pointer = response
        .interact_pointer_pos()
        .or_else(|| ui.ctx().pointer_interact_pos())
        .or_else(|| response.hover_pos());
    if response.clicked() || response.dragged() {
        if let Some(pointer) = pointer {
            let t = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            return Some(t * 360.0);
        }
    }
    None
}

pub fn swatch_button(ui: &mut egui::Ui, rgb: [u8; 3], selected: bool, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    let painter = ui.painter();
    let fill = if response.hovered() {
        CARD_HOVER
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 5.0, fill);
    }
    let inner = rect.shrink(3.0);
    painter.rect_filled(inner, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    let stroke = if selected {
        Stroke::new(2.0, ACCENT)
    } else {
        Stroke::new(1.0, BORDER)
    };
    painter.rect_stroke(inner, 4.0, stroke, egui::StrokeKind::Inside);
    response.on_hover_text(label).clicked()
}

pub const QUICK_COLORS: [(&str, [u8; 3]); 8] = [
    ("Orange", [255, 122, 0]),
    ("Red", [239, 68, 68]),
    ("Yellow", [250, 204, 21]),
    ("Green", [34, 197, 94]),
    ("Cyan", [34, 211, 238]),
    ("Blue", [47, 129, 247]),
    ("Purple", [168, 85, 247]),
    ("White", [255, 255, 255]),
];

/// Complete picker: 2D field + hue strip + R/G/B sliders + HEX field +
/// quick swatches + recent-colour history. Returns `true` when the colour
/// changed. `hsv` and `hex` are kept in sync with `rgb` by the caller when
/// the colour is changed externally.
pub fn full_picker(
    ui: &mut egui::Ui,
    lang: KeyboardLanguage,
    rgb: &mut [u8; 3],
    hsv: &mut (f32, f32, f32),
    hex: &mut String,
    recent: &mut Vec<[u8; 3]>,
) -> bool {
    let mut changed = false;
    let width = ui.available_width().clamp(120.0, 260.0);
    if let Some((sat, val)) = sv_picker(ui, hsv.0, hsv.1, hsv.2, width, 90.0) {
        hsv.1 = sat;
        hsv.2 = val;
        *rgb = hsv_to_rgb(hsv.0, sat, val);
        *hex = rgb_hex(*rgb);
        changed = true;
    }
    ui.add_space(4.0);
    if let Some(hue) = hue_slider(ui, hsv.0, width) {
        hsv.0 = hue;
        *rgb = hsv_to_rgb(hue, hsv.1, hsv.2);
        *hex = rgb_hex(*rgb);
        changed = true;
    }
    ui.add_space(6.0);
    let mut rgb_changed = false;
    ui.horizontal(|ui| {
        for (label, channel) in [("R", 0usize), ("G", 1), ("B", 2)] {
            ui.label(RichText::new(label).size(11.5).color(MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut rgb[channel])
                        .range(0..=255)
                        .speed(1.0),
                )
                .changed()
            {
                rgb_changed = true;
            }
        }
    });
    if rgb_changed {
        *hsv = rgb_to_hsv(*rgb);
        *hex = rgb_hex(*rgb);
        changed = true;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("HEX").size(11.5).color(MUTED));
        let response = ui.add(
            egui::TextEdit::singleline(hex)
                .desired_width(92.0)
                .font(egui::TextStyle::Monospace)
                .background_color(INPUT_BG),
        );
        if response.changed() {
            if let Some(parsed) = parse_rgb_hex(hex) {
                if parsed != *rgb {
                    *rgb = parsed;
                    *hsv = rgb_to_hsv(parsed);
                    changed = true;
                }
            }
        }
        if parse_rgb_hex(hex).is_none() {
            ui.label(
                RichText::new(tr!(lang, "invalid"))
                    .size(10.5)
                    .color(super::theme::ERROR),
            );
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        for (label, preset) in QUICK_COLORS {
            if swatch_button(ui, preset, *rgb == preset, label) {
                *rgb = preset;
                *hsv = rgb_to_hsv(preset);
                *hex = rgb_hex(preset);
                changed = true;
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr!(lang, "Recent:")).size(11.0).color(MUTED));
        if recent.is_empty() {
            ui.label(RichText::new("—").size(11.0).color(MUTED));
        }
        for color in recent.iter().copied() {
            if swatch_button(ui, color, *rgb == color, &rgb_hex(color)) {
                *rgb = color;
                *hsv = rgb_to_hsv(color);
                *hex = rgb_hex(color);
                changed = true;
            }
        }
    });
    if changed && recent.first().copied() != Some(*rgb) {
        recent.retain(|c| c != rgb);
        recent.insert(0, *rgb);
        recent.truncate(8);
    }
    changed
}

pub fn swatch_color(ui: &mut egui::Ui, rgb: [u8; 3], size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .rect_filled(rect, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    ui.painter().rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrips_and_validates() {
        assert_eq!(parse_rgb_hex("#ff7a00"), Some([255, 122, 0]));
        assert_eq!(parse_rgb_hex("22c55e"), Some([34, 197, 94]));
        assert_eq!(rgb_hex([34, 197, 94]), "#22c55e");
        assert_eq!(parse_rgb_hex("#12345"), None);
        assert_eq!(parse_rgb_hex("#gggggg"), None);
    }

    #[test]
    fn hsv_roundtrips_primary_colors() {
        for rgb in [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 122, 0],
            [255, 255, 255],
            [0, 0, 0],
        ] {
            let (h, s, v) = rgb_to_hsv(rgb);
            let back = hsv_to_rgb(h, s, v);
            for channel in 0..3 {
                assert!(
                    (back[channel] as i32 - rgb[channel] as i32).abs() <= 1,
                    "{rgb:?} -> {back:?}"
                );
            }
        }
    }
}
