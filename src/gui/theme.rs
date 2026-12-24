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
