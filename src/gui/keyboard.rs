//! Interactive 75% AK820 Pro keyboard widget shared by the RGB preview,
//! per-key editor and key remapping view. The exploded physical layout
//! matches the real board: separate F-row groups (Esc | F1–F4 | F5–F8 |
//! F9–F12 | Del), a standalone round knob aligned to the right navigation
//! column, a 0.5u bezel gap carrying the C/W/B indicator LEDs, the TFT tile
//! directly above Right / right of Up, and an arrow cluster separated from
//! the modifiers.
//!
//! Keycaps stay dark with a clear tint of the LED colour and coloured
//! legends, the knob is drawn as a standalone round dial, and the TFT tile
//! is a readable square inside its cell.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

use crate::model::{
    Keycap, KEYBOARD_HEIGHT_UNITS, KEYBOARD_UNITS, KEY_ROWS, LED_INDICATORS, LED_INDICATOR_X,
};

use super::theme::{ACCENT, BORDER, BORDER_STRONG, CARD, KEY_BG, MUTED, ON_ACCENT, TEXT};

pub struct KeyboardRender<'a> {
    /// Per-key fill overrides (`Keycap::id` → colour). Keys are static layout
    /// ids so redraws do not allocate per-key Strings.
    pub colors: &'a BTreeMap<&'static str, Color32>,
    /// Optional short badge shown under the key label.
    pub badges: &'a BTreeMap<&'static str, String>,
    /// Keys modified from their default mapping (accent marker dot).
    pub changed: &'a BTreeSet<&'static str>,
    /// Selected key ids.
    pub selected: &'a BTreeSet<&'static str>,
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
    pub clicked: Option<&'static str>,
    pub painted: Option<&'static str>,
    pub hovered: Option<&'static str>,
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

fn truncate(text: &str, max_chars: usize) -> std::borrow::Cow<'_, str> {
    if text.chars().count() <= max_chars {
        std::borrow::Cow::Borrowed(text)
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        std::borrow::Cow::Owned(out)
    }
}

fn draw_tft_tile(ui: &egui::Ui, rect: Rect, render: &KeyboardRender<'_>, selected: bool) {
    let painter = ui.painter();
    // Square panel sitting inside the cell directly above Right and to the
    // right of Up (aligned with the Home/PgUp/PgDn column), with a small inset
    // so it never bleeds into the neighbouring keycaps.
    let side = (rect.width().min(rect.height()) * 0.96).max(12.0);
    let screen = Rect::from_center_size(rect.center(), Vec2::splat(side));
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

fn draw_knob(ui: &egui::Ui, rect: Rect, color: Option<Color32>, selected: bool, radius: f32) {
    let painter = ui.painter();
    let radius = radius.max(8.0);
    let center = rect.center();
    // Also record the knob's LED colour in the well so live red/blue frames
    // visibly tint the dial, like the ring LED on the physical knob.
    let rim = color
        .filter(|c| u16::from(c.r()) + u16::from(c.g()) + u16::from(c.b()) > 24)
        .map(legend_color)
        .unwrap_or(Color32::from_rgb(0x7a, 0x84, 0x94));
    painter.circle_filled(center, radius, Color32::from_rgb(0x16, 0x1a, 0x21));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(if selected { 2.2 } else { 1.8 }, rim),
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
        FontId::proportional((radius * 0.62).clamp(7.0, 9.5)),
        TEXT,
    );
    if selected {
        painter.circle_stroke(center, radius + 2.0, Stroke::new(1.2, ACCENT));
    }
}

fn draw_indicator_leds(ui: &egui::Ui, left: f32, top: f32, unit: f32) {
    let painter = ui.painter();
    let x = left + LED_INDICATOR_X * unit;
    let dot_radius = (unit * 0.065).clamp(2.0, 3.0);
    let font = FontId::proportional((unit * 0.22).clamp(7.5, 9.0));
    for (label, grid_y) in LED_INDICATORS {
        let dot = Pos2::new(x, top + grid_y * unit);
        painter.circle_filled(dot, dot_radius, Color32::from_rgb(0xf2, 0xf5, 0xfa));
        painter.circle_stroke(dot, dot_radius + 0.9, Stroke::new(0.8, ACCENT));
        painter.text(
            Pos2::new(x, dot.y + unit * 0.135),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            Color32::from_rgb(0xc3, 0xcc, 0xda),
        );
    }
}

/// Renders the keyboard and returns click / drag-paint interactions.
pub fn show(ui: &mut egui::Ui, render: &KeyboardRender<'_>) -> KeyboardInteraction {
    let mut interaction = KeyboardInteraction::default();
    let cap_height_units = 0.945;
    let cap_gap_units = 0.055;

    egui::Frame::new()
        .fill(Color32::from_rgb(0x15, 0x18, 0x1f))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            let inner_width = ui.available_width().max(360.0);
            // Preserve the physical board aspect ratio: one key pitch = one
            // unit, capped so compact cards stay readable.
            let max_height = render.max_key_height.max(18.0);
            let unit = (inner_width / KEYBOARD_UNITS)
                .min(max_height / cap_height_units)
                .max(12.0);
            let total_width = unit * KEYBOARD_UNITS;
            let board_height = unit * KEYBOARD_HEIGHT_UNITS;
            let left_inset = ((inner_width - total_width) * 0.5).max(0.0);
            let sense = if render.interactive {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::hover()
            };
            let (board_rect, response) =
                ui.allocate_exact_size(Vec2::new(inner_width, board_height), sense);
            let board_left = board_rect.left() + left_inset;
            let board_top = board_rect.top();
            let cap_gap = unit * cap_gap_units;
            let cap_height = unit * cap_height_units;

            let mut key_rects: Vec<(&'static str, Keycap, Rect)> =
                Vec::with_capacity(KEY_ROWS.iter().map(|row| row.len()).sum());
            for row in KEY_ROWS {
                for key in row {
                    let rect = Rect::from_min_size(
                        Pos2::new(
                            board_left + key.x * unit + cap_gap * 0.5,
                            board_top + key.y * unit + cap_gap * 0.5,
                        ),
                        Vec2::new((key.width * unit - cap_gap).max(10.0), cap_height),
                    );
                    key_rects.push((key.id, *key, rect));
                }
            }

            let pointer = response
                .interact_pointer_pos()
                .or_else(|| ui.ctx().pointer_interact_pos())
                .or_else(|| response.hover_pos());
            let hovered_id = pointer.and_then(|pos| {
                key_rects
                    .iter()
                    .find(|(_, _, rect)| rect.contains(pos))
                    .map(|(id, _, _)| *id)
            });
            let pointer_down = render.interactive
                && (response.is_pointer_button_down_on()
                    || response.clicked()
                    || response.dragged());
            if pointer_down {
                interaction.painted = hovered_id;
            }
            if render.interactive && response.clicked() {
                interaction.clicked = hovered_id;
            }
            interaction.hovered = if render.interactive && response.hovered() {
                hovered_id
            } else {
                None
            };

            draw_indicator_leds(ui, board_left, board_top, unit);

            for (id, key, rect) in &key_rects {
                let selected = render.selected.contains(*id);
                let hovered = interaction.hovered == Some(*id);
                let key_color = render.colors.get(*id).copied();
                let base_fill = key_color
                    .map(|color| blend(KEY_BG, color, 0.55))
                    .unwrap_or(KEY_BG);
                let fill = if hovered {
                    blend(base_fill, Color32::from_rgb(0x44, 0x4d, 0x5e), 0.25)
                } else {
                    base_fill
                };
                let text_color = key_color.map(legend_color).unwrap_or(TEXT);
                let border = if selected {
                    Stroke::new(2.0, ACCENT)
                } else if hovered {
                    Stroke::new(1.0, BORDER_STRONG)
                } else if let Some(color) = key_color
                    .filter(|c| u16::from(c.r()) + u16::from(c.g()) + u16::from(c.b()) > 24)
                {
                    Stroke::new(1.2, blend(BORDER_STRONG, color, 0.7))
                } else {
                    Stroke::new(1.0, BORDER)
                };

                if key.id == "tft" {
                    draw_tft_tile(ui, *rect, render, selected);
                    continue;
                }
                if key.id == "knob" {
                    draw_knob(ui, *rect, key_color, selected, unit * 0.53);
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
                if let Some(badge) = render.badges.get(*id) {
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + cap_height * 0.37),
                        Align2::CENTER_CENTER,
                        truncate(key.label, 8),
                        FontId::proportional(base_size),
                        text_color,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + cap_height * 0.74),
                        Align2::CENTER_CENTER,
                        truncate(badge, 9),
                        FontId::proportional((cap_height * 0.23).clamp(6.0, 8.0)),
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
                if render.changed.contains(*id) {
                    let dot = Pos2::new(rect.right() - 5.0, rect.top() + 5.0);
                    painter.circle_filled(dot, 2.8, ACCENT);
                }
            }
        });

    let _ = CARD;
    interaction
}
