//! Interactive 75% AK820 Pro keyboard widget shared by the RGB preview,
//! per-key editor and key remapping view. Supports click, click-and-drag
//! painting across keys, selection rings, changed-key markers and badges.
//!
//! Keycaps stay dark with a subtle tint of the LED colour and coloured
//! legends (instead of filling the whole cap with a flat orange block), the
//! knob is drawn as a standalone round dial with its label centred inside,
//! and the TFT tile is a readable 1:1 square above the right arrow key.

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
    /// Maximum key height in points (compact layouts can lower this).
    pub max_key_height: f32,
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

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - t) + (y as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn legend_color(color: Color32) -> Color32 {
    if color.r() == 0 && color.g() == 0 && color.b() == 0 {
        MUTED
    } else if luminance(color) < 0.45 {
        blend(color, Color32::WHITE, 0.55)
    } else {
        blend(color, Color32::WHITE, 0.2)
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

fn draw_tft_tile(ui: &egui::Ui, rect: Rect, render: &KeyboardRender<'_>, selected: bool) {
    let painter = ui.painter();
    // Slightly larger than a 1u key (the 0.85" panel sits above the right
    // arrow) but still inside the cell with a small breathing gap.
    let side = rect.height().max(rect.width()) + 1.5;
    let screen = Rect::from_center_size(rect.center(), Vec2::splat(side.max(12.0)));
    painter.rect_filled(screen, 4.0, Color32::from_rgb(0x08, 0x0a, 0x0e));
    painter.rect_stroke(
        screen,
        4.0,
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { ACCENT } else { BORDER_STRONG },
        ),
        egui::StrokeKind::Inside,
    );
    let inner = screen.shrink(2.5);
    if let Some(texture) = render.screen_texture {
        painter.image(
            texture,
            inner,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(inner, 2.5, Color32::from_rgb(0x12, 0x0d, 0x07));
        let text = if render.screen_text.is_empty() {
            "TFT"
        } else {
            render.screen_text
        };
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional((side * 0.4).clamp(8.0, 12.0)),
            Color32::from_rgb(0xf0, 0x9a, 0x30),
        );
    }
}

fn draw_knob(ui: &egui::Ui, rect: Rect, color: Option<Color32>, selected: bool) {
    let painter = ui.painter();
    let radius = (rect.height().min(rect.width()) * 0.48).max(8.0);
    let center = rect.center();
    let rim = color
        .filter(|c| c.r() + c.g() + c.b() > 24)
        .map(legend_color)
        .unwrap_or(Color32::from_rgb(0x7a, 0x84, 0x94));
    painter.circle_filled(center, radius, Color32::from_rgb(0x16, 0x1a, 0x21));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(if selected { 2.2 } else { 1.6 }, rim),
    );
    painter.circle_stroke(center, (radius - 3.0).max(4.0), Stroke::new(0.8, BORDER));
    // Position indicator notch at 12 o'clock.
    painter.line_segment(
        [
            center + Vec2::new(0.0, -(radius - 1.0)),
            center + Vec2::new(0.0, -radius * 0.45),
        ],
        Stroke::new(1.4, rim),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        "Knob",
        FontId::proportional((radius * 0.72).clamp(7.5, 9.5)),
        TEXT,
    );
    if selected {
        painter.circle_stroke(center, radius + 2.0, Stroke::new(1.2, ACCENT));
    }
}

/// Renders the keyboard and returns click / drag-paint interactions.
pub fn show(ui: &mut egui::Ui, render: &KeyboardRender<'_>) -> KeyboardInteraction {
    let mut interaction = KeyboardInteraction::default();
    let gap = 4.0;
    let row_gap = 3.0;
    let frame_height_units = KEY_ROWS.len() as f32;

    egui::Frame::new()
        .fill(Color32::from_rgb(0x15, 0x18, 0x1f))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            let inner_width = ui.available_width().max(360.0);
            let unit = ((inner_width - gap * (KEYBOARD_UNITS - 1.0)) / KEYBOARD_UNITS).max(14.0);
            // Near-square keycaps keep the board readable and proportional.
            let height = (unit * 0.98).clamp(18.0, render.max_key_height.max(18.0));
            let frame_height = frame_height_units * height + (KEY_ROWS.len() - 1) as f32 * row_gap;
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
                let key_color = render.colors.get(id).copied();
                let base_fill = key_color
                    .map(|color| blend(KEY_BG, color, 0.26))
                    .unwrap_or(KEY_BG);
                let fill = if hovered {
                    blend(base_fill, Color32::from_rgb(0x44, 0x4d, 0x5e), 0.35)
                } else {
                    base_fill
                };
                let text_color = key_color.map(legend_color).unwrap_or(TEXT);
                let border = if selected {
                    Stroke::new(2.0, ACCENT)
                } else if hovered {
                    Stroke::new(1.0, BORDER_STRONG)
                } else {
                    Stroke::new(1.0, BORDER)
                };

                if key.id == "tft" {
                    draw_tft_tile(ui, *rect, render, selected);
                    continue;
                }
                if key.id == "knob" {
                    draw_knob(ui, *rect, key_color, selected);
                    continue;
                }

                let painter = ui.painter();
                painter.rect_filled(*rect, 5.0, fill);
                painter.rect_stroke(*rect, 5.0, border, egui::StrokeKind::Inside);
                // Thin top highlight gives the cap a subtle physical edge.
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + 4.0, rect.top() + 1.5),
                        Pos2::new(rect.right() - 4.0, rect.top() + 1.5),
                    ],
                    Stroke::new(0.7, Color32::from_white_alpha(18)),
                );
                let label_chars = key.label.chars().count().max(1) as f32;
                let base_size = (10.5f32)
                    .min((rect.width() - 2.0) / (label_chars * 0.62))
                    .clamp(7.0, 10.5);
                if let Some(badge) = render.badges.get(id) {
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + height * 0.37),
                        Align2::CENTER_CENTER,
                        truncate(key.label, 8),
                        FontId::proportional(base_size),
                        text_color,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + height * 0.74),
                        Align2::CENTER_CENTER,
                        truncate(badge, 9),
                        FontId::proportional((height * 0.23).clamp(6.0, 8.0)),
                        if selected { ON_ACCENT } else { MUTED },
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

    let _ = CARD;
    interaction
}
