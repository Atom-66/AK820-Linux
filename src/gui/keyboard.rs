//! Interactive 75% AK820 Pro keyboard widget shared by the RGB preview,
//! per-key editor and key remapping view. Supports click, click-and-drag
//! painting across keys, selection rings, changed-key markers and badges.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

use crate::model::{Keycap, KEYBOARD_UNITS, KEY_ROWS};

use super::theme::{ACCENT, BORDER, BORDER_STRONG, CARD, KEY_BG, MUTED, ON_ACCENT, TEXT};

pub struct KeyboardRender<'a> {
    /// Per-key fill overrides (`Keycap::id` → colour).
    pub colors: &'a BTreeMap<String, Color32>,
    /// Optional short badge shown under the key label.
    pub badges: &'a BTreeMap<String, String>,
    /// Keys modified from their default mapping (accent marker dot).
    pub changed: &'a BTreeSet<String>,
    /// Selected key ids.
    pub selected: &'a BTreeSet<String>,
    /// Whether clicks and drags are reported.
    pub interactive: bool,
    /// Optional TFT preview texture shown inside the TFT tile.
    pub screen_texture: Option<egui::TextureId>,
    /// Text shown on the TFT tile (e.g. current clock or "TFT").
    pub screen_text: &'a str,
}

#[derive(Default)]
pub struct KeyboardInteraction {
    pub clicked: Option<String>,
    pub painted: Option<String>,
    pub hovered: Option<String>,
}

fn luminance(color: Color32) -> f32 {
    (0.2126 * color.r() as f32 + 0.7152 * color.g() as f32 + 0.0722 * color.b() as f32) / 255.0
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

fn draw_tft_tile(ui: &egui::Ui, rect: Rect, render: &KeyboardRender<'_>, border: Stroke) {
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::from_rgb(0x0b, 0x0d, 0x11));
    painter.rect_stroke(rect, 6.0, border, egui::StrokeKind::Inside);
    let square = (rect.height() - 8.0).min(rect.width() - 8.0).max(10.0);
    let img_rect = Rect::from_center_size(rect.center(), Vec2::splat(square));
    if let Some(texture) = render.screen_texture {
        painter.image(
            texture,
            img_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(img_rect, 4.0, Color32::from_rgb(0x1c, 0x14, 0x08));
        painter.rect_stroke(
            img_rect,
            4.0,
            Stroke::new(1.0, ACCENT.gamma_multiply(0.75)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            img_rect.center(),
            Align2::CENTER_CENTER,
            render.screen_text,
            FontId::proportional((square * 0.30).clamp(7.0, 11.0)),
            ACCENT,
        );
    }
}

fn draw_knob(ui: &egui::Ui, rect: Rect, fill: Color32, border: Stroke, text_color: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, fill);
    painter.rect_stroke(rect, 8.0, border, egui::StrokeKind::Inside);
    let center = Pos2::new(rect.center().x, rect.center().y - 3.0);
    let radius = ((rect.height() * 0.32).max(7.0)).min(rect.width() * 0.32);
    painter.circle_filled(center, radius, Color32::from_rgb(0x14, 0x17, 0x1e));
    painter.circle_stroke(center, radius, Stroke::new(1.5, ACCENT.gamma_multiply(0.8)));
    painter.line_segment(
        [center, center + Vec2::new(0.0, -radius * 0.72)],
        Stroke::new(1.5, ACCENT),
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 6.0),
        Align2::CENTER_CENTER,
        "Knob",
        FontId::proportional(8.0),
        text_color,
    );
}

/// Renders the keyboard and returns click / drag-paint interactions.
pub fn show(ui: &mut egui::Ui, render: &KeyboardRender<'_>) -> KeyboardInteraction {
    let mut interaction = KeyboardInteraction::default();
    let gap = 4.0;
    let height = 34.0;
    let row_gap = 3.0;
    let frame_height = KEY_ROWS.len() as f32 * height + (KEY_ROWS.len() - 1) as f32 * row_gap;

    egui::Frame::new()
        .fill(Color32::from_rgb(0x15, 0x18, 0x1f))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            let inner_width = ui.available_width().max(360.0);
            let unit = ((inner_width - gap * (KEYBOARD_UNITS - 1.0)) / KEYBOARD_UNITS).max(14.0);
            let total_width = unit * KEYBOARD_UNITS + gap * (KEYBOARD_UNITS - 1.0);
            let sense = if render.interactive {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::hover()
            };
            let (board_rect, response) =
                ui.allocate_exact_size(Vec2::new(total_width, frame_height), sense);

            let mut key_rects: Vec<(String, Rect)> = Vec::new();
            for (row_index, row) in KEY_ROWS.iter().enumerate() {
                let y = board_rect.top() + row_index as f32 * (height + row_gap);
                let mut cursor = 0.0f32;
                for key in *row {
                    let x = board_rect.left() + cursor * (unit + gap);
                    let width = (unit * key.width + gap * (key.width - 1.0)).max(14.0);
                    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));
                    key_rects.push((key.id.to_owned(), rect));
                    cursor += key.width;
                }
            }

            let pointer = response
                .interact_pointer_pos()
                .or_else(|| ui.ctx().pointer_interact_pos())
                .or_else(|| response.hover_pos());
            let hovered_id = pointer.and_then(|pos| {
                key_rects
                    .iter()
                    .find(|(_, rect)| rect.contains(pos))
                    .map(|(id, _)| id.clone())
            });
            let pointer_down = render.interactive
                && (response.is_pointer_button_down_on()
                    || response.clicked()
                    || response.dragged());
            if pointer_down {
                interaction.painted = hovered_id.clone();
            }
            if render.interactive && response.clicked() {
                interaction.clicked = hovered_id.clone();
            }
            interaction.hovered = if render.interactive && response.hovered() {
                hovered_id.clone()
            } else {
                None
            };

            for (id, rect) in &key_rects {
                let key = KEY_ROWS
                    .iter()
                    .flat_map(|row| row.iter())
                    .find(|key| key.id == id)
                    .copied()
                    .unwrap_or(Keycap {
                        id: "",
                        label: "",
                        width: 1.0,
                    });
                let selected = render.selected.contains(id);
                let hovered = interaction.hovered.as_deref() == Some(id.as_str());
                let base_fill = render.colors.get(id).copied().unwrap_or(KEY_BG);
                let fill = if render.colors.contains_key(id) {
                    base_fill
                } else if hovered {
                    Color32::from_rgb(0x2f, 0x36, 0x44)
                } else {
                    KEY_BG
                };
                let text_color = if render.colors.contains_key(id) {
                    if luminance(fill) > 0.55 {
                        ON_ACCENT
                    } else {
                        TEXT
                    }
                } else {
                    TEXT
                };
                let border = if selected {
                    Stroke::new(2.0, ACCENT)
                } else if hovered {
                    Stroke::new(1.0, BORDER_STRONG)
                } else {
                    Stroke::new(1.0, BORDER)
                };

                if key.id == "tft" {
                    let mut screen_text = render.screen_text;
                    if screen_text.is_empty() {
                        screen_text = "TFT";
                    }
                    let render_with = KeyboardRender {
                        colors: render.colors,
                        badges: render.badges,
                        changed: render.changed,
                        selected: render.selected,
                        interactive: render.interactive,
                        screen_texture: render.screen_texture,
                        screen_text,
                    };
                    draw_tft_tile(ui, *rect, &render_with, border);
                    if selected {
                        ui.painter().rect_stroke(
                            *rect,
                            6.0,
                            Stroke::new(2.0, ACCENT),
                            egui::StrokeKind::Inside,
                        );
                    }
                    continue;
                }
                if key.id == "knob" {
                    draw_knob(ui, *rect, fill, border, text_color);
                    if render.changed.contains(id) {
                        let dot = Pos2::new(rect.right() - 6.0, rect.top() + 6.0);
                        ui.painter().circle_filled(dot, 3.0, ACCENT);
                    }
                    continue;
                }

                let painter = ui.painter();
                painter.rect_filled(*rect, 6.0, fill);
                painter.rect_stroke(*rect, 6.0, border, egui::StrokeKind::Inside);
                let label_chars = key.label.chars().count().max(1) as f32;
                let base_size = (10.5f32)
                    .min((rect.width() - 4.0) / (label_chars * 0.64))
                    .clamp(6.5, 10.5);
                if let Some(badge) = render.badges.get(id) {
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + height * 0.36),
                        Align2::CENTER_CENTER,
                        truncate(key.label, 8),
                        FontId::proportional(base_size),
                        text_color,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + height * 0.74),
                        Align2::CENTER_CENTER,
                        truncate(badge, 9),
                        FontId::proportional((height * 0.24).clamp(6.0, 8.0)),
                        if selected { ACCENT } else { MUTED },
                    );
                } else {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        key.label,
                        FontId::proportional(base_size),
                        text_color,
                    );
                }
                if render.changed.contains(id) {
                    let dot = Pos2::new(rect.right() - 5.0, rect.top() + 5.0);
                    painter.circle_filled(dot, 2.8, ACCENT);
                }
            }
        });

    let _ = (CARD, MUTED);
    interaction
}
