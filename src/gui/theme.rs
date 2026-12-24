//! Ajazz-inspired dark graphite theme with orange accent.

use eframe::egui::{self, Color32, RichText, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
pub const PANEL: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x22);
pub const CARD: Color32 = Color32::from_rgb(0x24, 0x24, 0x29);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x32);
pub const BORDER: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x35);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x1c);
pub const KEY_BG: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x31);
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x7a, 0x00);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xff, 0x94, 0x29);
pub const TEXT: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf2);
pub const MUTED: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xa4);
pub const OK: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
pub const ERROR: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0xa6, 0x23);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x14, 0x14, 0x16);

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "ak820-cjk".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/ak820-cjk-subset.otf"
        ))),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("ak820-cjk".to_owned());
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.extreme_bg_color = INPUT_BG;
    visuals.faint_bg_color = CARD;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERROR;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = KEY_BG;
    visuals.widgets.inactive.weak_bg_fill = KEY_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x3a, 0x2a, 0x1c);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x3a, 0x2a, 0x1c);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.open.bg_fill = CARD_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(ON_ACCENT).strong().size(13.0))
            .fill(ACCENT)
            .stroke(Stroke::new(1.0, ACCENT_HOVER))
            .corner_radius(6),
    )
}

pub fn secondary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT).size(13.0))
            .fill(KEY_BG)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(6),
    )
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(17.0).strong().color(TEXT));
}

pub fn muted_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.55)))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color));
        });
}

pub fn status_pill(ui: &mut egui::Ui, text: &str, ok: bool) {
    badge(ui, text, if ok { OK } else { ERROR });
}

pub fn pending_hid_badge(ui: &mut egui::Ui) {
    badge(ui, "Wymaga potwierdzenia ramki HID", WARN);
}

/// Draws a small vector icon for a sidebar tab (no external icon font needed).
pub fn paint_tab_icon(
    painter: &egui::Painter,
    tab: super::Tab,
    center: egui::Pos2,
    color: Color32,
) {
    let stroke = Stroke::new(1.5, color);
    let p = |dx: f32, dy: f32| center + egui::vec2(dx, dy);
    match tab {
        super::Tab::Overview => {
            // House: roof + body + door
            painter.line_segment([p(-7.0, 0.0), p(0.0, -7.0)], stroke);
            painter.line_segment([p(0.0, -7.0), p(7.0, 0.0)], stroke);
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-5.0, 0.0), p(5.0, 6.0)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(-1.5, 6.0), p(-1.5, 2.0)], stroke);
            painter.line_segment([p(1.5, 6.0), p(1.5, 2.0)], stroke);
        }
        super::Tab::Lighting => {
            // Palette circle with bright dots
            painter.circle_stroke(center, 7.0, stroke);
            for (dx, dy) in [(-3.0, -2.0), (0.0, -4.0), (3.0, -1.0), (2.0, 3.0)] {
                painter.circle_filled(p(dx, dy), 1.4, color);
            }
            painter.circle_filled(p(-1.5, 3.0), 2.0, color);
        }
        super::Tab::Tft => {
            // Monitor + stand
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-7.0, -6.0), p(7.0, 3.0)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(0.0, 3.0), p(0.0, 6.0)], stroke);
            painter.line_segment([p(-4.0, 6.0), p(4.0, 6.0)], stroke);
        }
        super::Tab::Keys => {
            // Keyboard outline + key rows
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-8.0, -5.0), p(8.0, 5.0)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            for row in [-2.5f32, 1.0] {
                for x in [-5.5f32, -2.0, 1.5, 5.0] {
                    painter.line_segment([p(x, row), p(x + 1.6, row)], stroke);
                }
            }
        }
        super::Tab::Settings => {
            // Gear: circle + 6 spokes
            painter.circle_stroke(center, 4.0, stroke);
            painter.circle_filled(center, 1.3, color);
            for index in 0..6 {
                let angle = index as f32 / 6.0 * std::f32::consts::TAU;
                let dir = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment([center + dir * 5.0, center + dir * 7.5], stroke);
            }
        }
        super::Tab::Diagnostics => {
            // Sliders / tools icon
            for (x, knob_y) in [(-4.0f32, -2.0f32), (0.0, 3.0), (4.0, -3.5)] {
                painter.line_segment([p(x, -7.0), p(x, 7.0)], stroke);
                painter.circle_filled(p(x, knob_y), 2.2, color);
            }
        }
        super::Tab::About => {
            painter.circle_stroke(center, 7.0, stroke);
            painter.circle_filled(p(0.0, -3.5), 1.3, color);
            painter.line_segment([p(0.0, -0.5), p(0.0, 4.5)], stroke);
        }
    }
}

/// Sidebar navigation entry with a vector icon and a text label placed in a
/// clean column: icon at x=18, label at x=40 (14 px clear gap, never overlapping).
pub fn sidebar_nav(ui: &mut egui::Ui, tab: super::Tab, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let background = if active {
            ACCENT
        } else if response.hovered() {
            CARD_HOVER
        } else {
            Color32::TRANSPARENT
        };
        if background != Color32::TRANSPARENT {
            painter.rect_filled(rect, 6.0, background);
        }
        let icon_color = if active { ON_ACCENT } else { ACCENT };
        let text_color = if active { ON_ACCENT } else { TEXT };
        paint_tab_icon(
            painter,
            tab,
            egui::pos2(rect.left() + 18.0, rect.center().y),
            icon_color,
        );
        let galley = painter.layout_no_wrap(
            tab.label().to_owned(),
            egui::FontId::proportional(13.0),
            text_color,
        );
        painter.galley(
            egui::pos2(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0),
            galley,
            text_color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn slider_raw(
    ui: &mut egui::Ui,
    current: f64,
    min: f64,
    max: f64,
    step: f64,
    width: f32,
) -> (egui::Response, f64) {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(width, 22.0), sense);
    let mut value = current.clamp(min, max);
    let left = rect.left() + 7.0;
    let right = rect.right() - 7.0;
    if enabled && (response.is_pointer_button_down_on() || response.clicked()) {
        if let Some(pointer) = response.interact_pointer_pos() {
            let t = ((pointer.x - left) / (right - left)).clamp(0.0, 1.0) as f64;
            let raw = min + t * (max - min);
            let snapped = if step > 0.0 {
                min + ((raw - min) / step).round() * step
            } else {
                raw
            };
            let new_value = snapped.clamp(min, max);
            if (new_value - current).abs() > 1e-6 {
                value = new_value;
                response.mark_changed();
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center_y = rect.center().y;
        let track = egui::Rect::from_min_max(
            egui::pos2(left, center_y - 2.0),
            egui::pos2(right, center_y + 2.0),
        );
        let track_color = if enabled {
            Color32::from_rgb(0x3a, 0x3a, 0x43)
        } else {
            BORDER
        };
        painter.rect_filled(track, 2.0, track_color);
        let t = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let handle_x = left + (right - left) * t;
        let fill = egui::Rect::from_min_max(
            egui::pos2(left, center_y - 2.0),
            egui::pos2(handle_x.max(left), center_y + 2.0),
        );
        painter.rect_filled(
            fill,
            2.0,
            if enabled {
                ACCENT
            } else {
                MUTED.gamma_multiply(0.45)
            },
        );
        let hovered = enabled && (response.hovered() || response.dragged());
        let handle_color = if !enabled {
            MUTED
        } else if hovered {
            Color32::WHITE
        } else {
            TEXT
        };
        let handle_center = egui::pos2(handle_x, center_y);
        painter.circle_filled(handle_center, 7.5, CARD);
        painter.circle_filled(handle_center, 6.0, handle_color);
    }
    if enabled {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    (response, value)
}

/// Modern thin slider with orange fill from the left and a small filled round handle.
pub fn modern_slider_u8(
    ui: &mut egui::Ui,
    value: &mut u8,
    range: std::ops::RangeInclusive<u8>,
    width: f32,
) -> egui::Response {
    let min = f64::from(*range.start());
    let max = f64::from(*range.end());
    let (response, new_value) = slider_raw(ui, f64::from(*value), min, max, 1.0, width);
    if response.changed() {
        *value = new_value.round().clamp(min, max) as u8;
    }
    response
}

pub fn modern_slider_f32(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    width: f32,
) -> egui::Response {
    let min = f64::from(*range.start());
    let max = f64::from(*range.end());
    let (response, new_value) = slider_raw(ui, f64::from(*value), min, max, f64::from(step), width);
    if response.changed() {
        *value = new_value as f32;
    }
    response
}

/// Fixed-width, right-aligned numeric value used beside sliders in a Grid.
pub fn slider_value(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.allocate_ui_with_layout(
        egui::vec2(42.0, 22.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new(text.into())
                    .size(12.0)
                    .monospace()
                    .color(TEXT),
            );
        },
    );
}

fn parse_hex_color(hex: &str) -> Option<Color32> {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
    let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
    let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Circular colour swatch with tooltip and a clear active-selection marker.
pub fn color_swatch(ui: &mut egui::Ui, hex: &str, label: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 8.0, ACCENT.gamma_multiply(0.18));
            painter.rect_stroke(
                rect,
                8.0,
                Stroke::new(1.5, ACCENT),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, 8.0, CARD_HOVER);
            painter.rect_stroke(
                rect,
                8.0,
                Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
        }
        let color = parse_hex_color(hex).unwrap_or(TEXT);
        let center = rect.center();
        painter.circle_filled(center, 8.5, Color32::from_rgb(0x12, 0x12, 0x14));
        painter.circle_filled(center, 7.5, color);
        if selected {
            let check_stroke = Stroke::new(1.8, ON_ACCENT);
            painter.line_segment(
                [
                    center + egui::vec2(-3.2, 0.3),
                    center + egui::vec2(-0.8, 3.0),
                ],
                check_stroke,
            );
            painter.line_segment(
                [
                    center + egui::vec2(-0.8, 3.0),
                    center + egui::vec2(3.4, -2.6),
                ],
                check_stroke,
            );
        }
    }
    response
        .on_hover_text(format!("{label} ({hex})"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
