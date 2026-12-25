//! Dark studio design system for AK820-Linux — neutral graphite surfaces,
//! subtle amber accent, shared cards, buttons, badges, sliders and icons.

use eframe::egui::{self, Color32, RichText, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x19, 0x1f);
pub const CARD: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x24);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x22, 0x27, 0x33);
pub const BORDER: Color32 = Color32::from_rgb(0x2b, 0x31, 0x3d);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x3a, 0x42, 0x52);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x13, 0x16, 0x1b);
pub const KEY_BG: Color32 = Color32::from_rgb(0x25, 0x2b, 0x36);
pub const ACCENT: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x3b, 0x2e, 0x16);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xef, 0xf3);
pub const MUTED: Color32 = Color32::from_rgb(0x8b, 0x93, 0xa3);
pub const OK: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
pub const ERROR: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0xa6, 0x23);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x17, 0x11, 0x04);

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
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = KEY_BG;
    visuals.widgets.inactive.weak_bg_fill = KEY_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x33, 0x2b, 0x1c);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x33, 0x2b, 0x1c);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ON_ACCENT);
    visuals.widgets.open.bg_fill = CARD_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(14)
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.with_layout(
                egui::Layout::top_down(egui::Align::Min).with_cross_justify(false),
                |ui| {
                    ui.set_width(width);
                    ui.set_max_width(width);
                    add(ui)
                },
            )
            .inner
        })
        .inner
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(ON_ACCENT).strong().size(13.0))
            .fill(ACCENT)
            .stroke(Stroke::new(1.0, ACCENT_HOVER))
            .corner_radius(7),
    )
}

pub fn secondary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT).size(13.0))
            .fill(KEY_BG)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(7),
    )
}

pub fn danger_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(ERROR).size(12.5))
            .fill(CARD)
            .stroke(Stroke::new(1.0, ERROR.gamma_multiply(0.5)))
            .corner_radius(7),
    )
}

/// Small selectable pill used for category tabs, layers and tool choices.
pub fn chip(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let (fill, stroke, color) = if selected {
        (ACCENT, ACCENT_HOVER, ON_ACCENT)
    } else {
        (KEY_BG, BORDER, TEXT)
    };
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).strong().color(color))
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke))
            .corner_radius(14)
            .min_size(egui::vec2(0.0, 24.0)),
    )
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(16.0).strong().color(TEXT));
}

pub fn card_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(14.0).strong().color(TEXT));
}

pub fn muted_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

pub fn status_pill(ui: &mut egui::Ui, text: &str, ok: bool) {
    badge(ui, text, if ok { OK } else { ERROR });
}

pub fn pending_hid_badge(ui: &mut egui::Ui) {
    badge(ui, "Zapis lokalny (brak potwierdzonej ramki HID)", WARN);
}

pub fn hid_confirmed_badge(ui: &mut egui::Ui) {
    badge(ui, "Protokół HID potwierdzony", OK);
}

/// Draws a small vector icon for a sidebar tab (no external icon font needed).
pub fn paint_tab_icon(
    painter: &egui::Painter,
    tab: super::Tab,
    center: egui::Pos2,
    color: Color32,
) {
    let stroke = Stroke::new(1.6, color);
    let p = |dx: f32, dy: f32| center + egui::vec2(dx, dy);
    match tab {
        super::Tab::Overview => {
            painter.line_segment([p(-7.0, 0.0), p(0.0, -7.0)], stroke);
            painter.line_segment([p(0.0, -7.0), p(7.0, 0.0)], stroke);
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-5.0, 0.0), p(5.0, 6.0)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(-1.5, 6.0), p(-1.5, 2.0)], stroke);
            painter.line_segment([p(1.5, 6.0), p(1.5, 2.0)], stroke);
        }
        super::Tab::Lighting => {
            painter.circle_stroke(center, 7.0, stroke);
            for (dx, dy) in [(-3.0, -2.0), (0.0, -4.0), (3.0, -1.0), (2.0, 3.0)] {
                painter.circle_filled(p(dx, dy), 1.4, color);
            }
            painter.circle_filled(p(-1.5, 3.0), 2.0, color);
        }
        super::Tab::PerKey => {
            for (i, (dx, dy)) in [
                (-5.0, -5.0),
                (0.0, -5.0),
                (5.0, -5.0),
                (-5.0, 1.0),
                (0.0, 1.0),
                (5.0, 1.0),
            ]
            .into_iter()
            .enumerate()
            {
                let fill = if i == 4 {
                    color
                } else {
                    color.gamma_multiply(0.35)
                };
                painter.rect_filled(
                    egui::Rect::from_min_max(p(dx - 2.2, dy - 2.2), p(dx + 2.2, dy + 2.2)),
                    1.2,
                    fill,
                );
            }
        }
        super::Tab::Tft => {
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
            painter.circle_stroke(center, 4.0, stroke);
            painter.circle_filled(center, 1.3, color);
            for index in 0..6 {
                let angle = index as f32 / 6.0 * std::f32::consts::TAU;
                let dir = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment([center + dir * 5.0, center + dir * 7.5], stroke);
            }
        }
        super::Tab::Diagnostics => {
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

/// Sidebar navigation entry with a vector icon and a text label.
pub fn sidebar_nav(ui: &mut egui::Ui, tab: super::Tab, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click());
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
            painter.rect_filled(rect, 8.0, background);
        }
        if active {
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + 7.0),
                egui::vec2(3.0, rect.height() - 14.0),
            );
            painter.rect_filled(bar, 2.0, ACCENT_HOVER);
        }
        let icon_color = if active { ON_ACCENT } else { ACCENT };
        let text_color = if active { ON_ACCENT } else { TEXT };
        paint_tab_icon(
            painter,
            tab,
            egui::pos2(rect.left() + 22.0, rect.center().y),
            icon_color,
        );
        let galley = painter.layout_no_wrap(
            tab.label().to_owned(),
            egui::FontId::proportional(13.5),
            text_color,
        );
        painter.galley(
            egui::pos2(rect.left() + 44.0, rect.center().y - galley.size().y / 2.0),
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
        let pointer = response
            .interact_pointer_pos()
            .or_else(|| ui.ctx().pointer_interact_pos())
            .or_else(|| response.hover_pos());
        if let Some(pointer) = pointer {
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
            Color32::from_rgb(0x39, 0x40, 0x4e)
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

/// Modern thin slider with amber fill from the left and a round handle.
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
