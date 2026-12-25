//! Reusable visual AK820 Pro keyboard (75% layout + knob + TFT tile).
//!
//! Shared by the live RGB preview and the Keymap/Macro tab. It renders keycaps
//! coloured per key, optional remap/macro badges and a small TFT screen tile.

use std::collections::BTreeMap;

use eframe::egui::{self, Color32, FontId, RichText, Stroke};

use crate::model::{Keycap, KEYBOARD_UNITS, KEY_ROWS};

use super::theme::{ACCENT, BORDER, CARD, KEY_BG, MUTED, ON_ACCENT, TEXT};

pub struct KeyboardRender<'a> {
    /// Per-key fill overrides (`Keycap::id` → colour).
    pub colors: &'a BTreeMap<String, Color32>,
    /// Optional short badge shown under the key label.
    pub badges: &'a BTreeMap<String, String>,
    /// Selected key id.
    pub selected: Option<&'a str>,
    /// Whether clicks return the clicked key id.
    pub interactive: bool,
    /// Optional TFT preview texture (shown inside the TFT tile).
    pub screen_texture: Option<egui::TextureId>,
    /// Text shown on the TFT tile (e.g. current clock or "TFT").
    pub screen_text: &'a str,
}

fn luminance(color: Color32) -> f32 {
    (0.2126 * color.r() as f32 + 0.7152 * color.g() as f32 + 0.0722 * color.b() as f32) / 255.0
}

fn draw_screen_tile(ui: &mut egui::Ui, width: f32, height: f32, render: &KeyboardRender<'_>) {
    let (rect, _response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, Color32::from_rgb(0x0c, 0x0c, 0x0f));
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let square = (height - 8.0).max(12.0);
    let img_rect =
        egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 4.0), egui::vec2(square, square));
    if let Some(texture) = render.screen_texture {
        painter.image(
            texture,
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(img_rect, 3.0, Color32::from_rgb(0x1b, 0x12, 0x08));
        painter.rect_stroke(
            img_rect,
            3.0,
            Stroke::new(1.0, ACCENT.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            img_rect.center(),
            egui::Align2::CENTER_CENTER,
            "TFT",
            FontId::proportional((square * 0.28).clamp(6.0, 10.0)),
            ACCENT,
        );
    }
    if !render.screen_text.is_empty() && render.screen_text != "TFT" && rect.width() > square + 18.0
    {
        painter.text(
            egui::pos2(img_rect.max.x + 5.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            render.screen_text,
            FontId::proportional(9.0),
            MUTED,
        );
    }
}

pub fn show(ui: &mut egui::Ui, render: &KeyboardRender<'_>) -> Option<String> {
    let avail = ui.available_width().max(480.0);
    let gap = 3.0;
    let unit = ((avail - gap * (KEYBOARD_UNITS - 1.0)) / KEYBOARD_UNITS).max(15.0);
    let height = 36.0;
    let mut clicked = None;

    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            for row in KEY_ROWS {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, 2.0);
                    for key in row {
                        if key.id == "tft" {
                            draw_screen_tile(ui, unit * key.width - gap, height, render);
                            continue;
                        }
                        let response = draw_key(ui, key, unit, height, gap, render);
                        if response.clicked() && render.interactive {
                            clicked = Some(key.id.to_owned());
                        }
                    }
                });
                ui.add_space(2.0);
            }
        });
    clicked
}

fn draw_key(
    ui: &mut egui::Ui,
    key: &Keycap,
    unit: f32,
    height: f32,
    gap: f32,
    render: &KeyboardRender<'_>,
) -> egui::Response {
    let fill = render.colors.get(key.id).copied().unwrap_or(KEY_BG);
    let selected = render.selected == Some(key.id);
    let text_color = if luminance(fill) > 0.55 {
        ON_ACCENT
    } else {
        TEXT
    };
    let width = (unit * key.width - gap).max(16.0);
    let badge = render.badges.get(key.id);
    let label = match badge {
        Some(badge) => format!("{}\n{}", key.label, truncate(badge, 11)),
        None => key.label.to_owned(),
    };
    let text = RichText::new(label)
        .size(if badge.is_some() { 8.5 } else { 10.5 })
        .color(text_color);
    let stroke = if selected {
        Stroke::new(2.0, ACCENT)
    } else {
        Stroke::new(1.0, BORDER)
    };
    let response = ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(5)
            .min_size(egui::vec2(width, height)),
    );
    if let Some(badge) = badge {
        response.on_hover_text(format!("{}: {}", key.label, badge))
    } else {
        response
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
