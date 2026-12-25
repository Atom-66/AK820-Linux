//! Rebuilt 3-column TFT editor tab modelled after the original Windows
//! AK820 Pro application: screen preview (left), editing canvas + timeline +
//! text/brush toolbar (centre), colour picker and action buttons (right).

use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};

use crate::gui::theme::*;
use crate::gui::GuiApp;
use crate::protocol;
use crate::tft;

fn hsv_to_rgb(hue: f32, sat: f32, val: f32) -> [u8; 3] {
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

fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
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

fn sv_picker(ui: &mut egui::Ui, hue: f32, sat: f32, val: f32) -> Option<(f32, f32)> {
    let width = ui.available_width().clamp(110.0, 220.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 118.0), Sense::click_and_drag());
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(hsv_mesh(rect, hue)));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let marker = Pos2::new(
        rect.left() + sat * rect.width(),
        rect.top() + (1.0 - val) * rect.height(),
    );
    painter.circle_stroke(marker, 5.0, Stroke::new(2.0, Color32::WHITE));
    painter.circle_stroke(marker, 5.0, Stroke::new(1.0, Color32::BLACK));
    if (response.clicked() || response.dragged()) && response.interact_pointer_pos().is_some() {
        let pointer = response.interact_pointer_pos().unwrap();
        let s = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let v = (1.0 - (pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        return Some((s, v));
    }
    None
}

fn hue_slider(ui: &mut egui::Ui, hue: f32) -> Option<f32> {
    let width = ui.available_width().clamp(110.0, 220.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::click_and_drag());
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(hue_mesh(rect)));
    painter.rect_stroke(
        rect,
        3.0,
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
    if (response.clicked() || response.dragged()) && response.interact_pointer_pos().is_some() {
        let pointer = response.interact_pointer_pos().unwrap();
        let t = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        return Some(t * 360.0);
    }
    None
}

fn swatch_button(ui: &mut egui::Ui, rgb: [u8; 3], selected: bool, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    let stroke = if selected {
        Stroke::new(2.0, ACCENT)
    } else {
        Stroke::new(1.0, BORDER)
    };
    painter.rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
    response.on_hover_text(label).clicked()
}

#[derive(Default)]
struct TftActions {
    new_doc: bool,
    import: bool,
    delete_doc: bool,
    save_gif: bool,
    export_gif: bool,
    upload: bool,
    sync_time: bool,
    add_frame: bool,
    duplicate_frame: bool,
    undo: bool,
    fill: bool,
    clear: bool,
    delete_frame: bool,
    add_text: bool,
    save_style: bool,
}

impl GuiApp {
    pub fn tab_tft(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Ekranik TFT",
            "Edytor 128×128 (PNG/GIF) — klatki, tekst, pędzel, paleta kolorów i wysyłka do klawiatury.",
        );
        let ctx = ui.ctx().clone();
        if self.tft.source.is_none()
            && self.tft.error.is_none()
            && !self.tft.path_input.trim().is_empty()
            && std::path::Path::new(self.tft.path_input.trim()).is_file()
        {
            let path = self.tft.path_input.clone();
            self.tft.load(&path, &ctx);
        }
        if self.tft.frame_versions.len() != self.tft.doc.frame_count() {
            self.tft.invalidate_all();
        }
        let display_index = self.tft.displayed_index(&ctx);
        let canvas_texture = self.tft.ensure_canvas_texture(&ctx, display_index);
        let mut actions = TftActions::default();
        let mut timeline_click: Option<usize> = None;
        let mut preset_color: Option<[u8; 3]> = None;

        ui.columns(3, |cols| {
            // ----- Left column: LED screen preview + project buttons -----
            card(&mut cols[0], |ui| {
                section_title(ui, "Podgląd ekranu LED");
                ui.add_space(6.0);
                let side = (ui.available_width() - 12.0).clamp(124.0, 180.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, 6.0, Color32::from_rgb(0x09, 0x09, 0x0c));
                painter.rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(1.5, ACCENT.gamma_multiply(0.8)),
                    egui::StrokeKind::Inside,
                );
                if let Some(texture) = canvas_texture {
                    painter.image(
                        texture,
                        rect.shrink(5.0),
                        egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Klatki: {}", self.tft.doc.frame_count()))
                            .strong()
                            .color(ACCENT),
                    );
                    ui.label(
                        RichText::new(format!("{}×{} px", tft::TFT_SIZE, tft::TFT_SIZE))
                            .size(11.0)
                            .color(MUTED),
                    );
                });
                if let Some(source) = self.tft.source.as_ref() {
                    ui.label(
                        RichText::new(format!("Źródło: {} klatek", source.len()))
                            .size(11.0)
                            .color(MUTED),
                    );
                }
                ui.add_space(6.0);
                ui.label("Plik (PNG/GIF):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.tft.path_input)
                        .desired_width(ui.available_width())
                        .hint_text("/ścieżka/do/pliku.png lub .gif"),
                );
                if let Some(error) = &self.tft.error {
                    ui.colored_label(ERROR, error);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "Nowy").clicked() {
                        actions.new_doc = true;
                    }
                    if secondary_button(ui, "Importuj").clicked() {
                        actions.import = true;
                    }
                    if secondary_button(ui, "Usuń").clicked() {
                        actions.delete_doc = true;
                    }
                });
                muted_label(
                    ui,
                    "PNG/GIF możesz też przeciągnąć na okno aplikacji. Import tworzy edytowalną animację 128×128.",
                );
            });

            // ----- Centre column: canvas, timeline and toolbar -----
            card(&mut cols[1], |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Podgląd obrazu:").strong());
                    ui.checkbox(&mut self.tft.grid, "Siatka (Grid)");
                    ui.separator();
                    if ui
                        .selectable_label(!self.tft.mode_preview, "Edycja")
                        .clicked()
                    {
                        self.tft.mode_preview = false;
                    }
                    if ui
                        .selectable_label(self.tft.mode_preview, "Podgląd")
                        .clicked()
                    {
                        self.tft.mode_preview = true;
                        self.tft.frame_index = self.tft.doc.selected;
                        self.tft.last_frame_at = Instant::now();
                    }
                });
                ui.add_space(4.0);
                let side = (ui.available_width() - 4.0).clamp(160.0, 292.0);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
                let painter = ui.painter();
                painter.rect_filled(rect, 5.0, Color32::from_rgb(0x08, 0x08, 0x0b));
                painter.rect_stroke(
                    rect,
                    5.0,
                    Stroke::new(1.0, BORDER),
                    egui::StrokeKind::Inside,
                );
                if let Some(texture) = canvas_texture {
                    painter.image(
                        texture,
                        rect,
                        egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                if self.tft.grid {
                    let grid = Color32::from_white_alpha(42);
                    for step in 1..16 {
                        let t = step as f32 / 16.0;
                        let x = rect.left() + rect.width() * t;
                        let y = rect.top() + rect.height() * t;
                        painter.line_segment(
                            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                            Stroke::new(1.0, grid),
                        );
                        painter.line_segment(
                            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                            Stroke::new(1.0, grid),
                        );
                    }
                }
                if !self.tft.mode_preview {
                    if response.drag_started() || response.clicked() {
                        self.tft.doc.push_undo();
                        self.tft.last_paint = None;
                        self.tft.stroke_active = true;
                    }
                    let pointer = response.interact_pointer_pos();
                    if (response.is_pointer_button_down_on() || response.clicked())
                        && rect.contains(pointer.unwrap_or(Pos2::ZERO))
                    {
                        if let Some(pointer) = pointer {
                            let px =
                                (((pointer.x - rect.left()) / rect.width()) * 128.0).floor() as i32;
                            let py =
                                (((pointer.y - rect.top()) / rect.height()) * 128.0).floor() as i32;
                            let px = px.clamp(0, 127);
                            let py = py.clamp(0, 127);
                            let radius = if self.tft.brush_mode {
                                self.tft.brush_size.min(12)
                            } else {
                                0
                            };
                            let color = [
                                self.tft.color[0],
                                self.tft.color[1],
                                self.tft.color[2],
                                255,
                            ];
                            if let Some((lx, ly)) = self.tft.last_paint {
                                let steps = (px - lx).abs().max((py - ly).abs()).max(1);
                                for step in 0..=steps {
                                    let x = lx + (px - lx) * step / steps;
                                    let y = ly + (py - ly) * step / steps;
                                    self.tft.doc.paint_brush_raw(x, y, radius, color);
                                }
                            } else {
                                self.tft.doc.paint_brush_raw(px, py, radius, color);
                            }
                            self.tft.last_paint = Some((px, py));
                            let selected = self.tft.doc.selected;
                            self.tft.invalidate_frame(selected);
                        }
                    }
                    if response.drag_stopped() || response.clicked() {
                        self.tft.last_paint = None;
                        self.tft.stroke_active = false;
                    }
                } else {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "Odtwarzanie: klatka {} / {}",
                            display_index + 1,
                            self.tft.doc.frame_count()
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }

                // Timeline with frame thumbnails and per-frame ms badges.
                ui.add_space(6.0);
                let frame_count = self.tft.doc.frame_count();
                let selected_frame = self.tft.doc.selected;
                let ctx = ui.ctx().clone();
                egui::ScrollArea::horizontal()
                    .id_salt("tft_timeline")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .max_height(86.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                            for index in 0..frame_count {
                                let thumb = self.tft.ensure_thumb(&ctx, index);
                                let delay = self.tft.doc.frames[index].delay_ms;
                                let (thumb_rect, thumb_response) =
                                    ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::click());
                                let painter = ui.painter();
                                painter.rect_filled(
                                    thumb_rect,
                                    4.0,
                                    Color32::from_rgb(0x0b, 0x0b, 0x0e),
                                );
                                if let Some(texture) = thumb {
                                    painter.image(
                                        texture,
                                        thumb_rect.shrink(4.0),
                                        egui::Rect::from_min_max(
                                            Pos2::new(0.0, 0.0),
                                            Pos2::new(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                }
                                let stroke = if selected_frame == index {
                                    Stroke::new(2.0, ACCENT)
                                } else {
                                    Stroke::new(1.0, BORDER)
                                };
                                painter.rect_stroke(
                                    thumb_rect,
                                    4.0,
                                    stroke,
                                    egui::StrokeKind::Inside,
                                );
                                painter.rect_filled(
                                    egui::Rect::from_min_max(
                                        Pos2::new(thumb_rect.right() - 32.0, thumb_rect.bottom() - 15.0),
                                        Pos2::new(thumb_rect.right() - 2.0, thumb_rect.bottom() - 2.0),
                                    ),
                                    3.0,
                                    Color32::from_rgba_unmultiplied(8, 8, 10, 200),
                                );
                                painter.text(
                                    Pos2::new(thumb_rect.right() - 5.0, thumb_rect.bottom() - 3.0),
                                    Align2::RIGHT_BOTTOM,
                                    format!("{delay}"),
                                    FontId::proportional(10.0),
                                    ACCENT,
                                );
                                if thumb_response.clicked() {
                                    timeline_click = Some(index);
                                }
                            }
                        });
                    });
                if let Some(index) = timeline_click {
                    self.tft.doc.selected = index.min(self.tft.doc.frame_count() - 1);
                    self.tft.frame_index = self.tft.doc.selected;
                    self.tft.mode_preview = false;
                    self.tft.canvas_key = None;
                }

                // Toolbar below timeline.
                ui.add_space(6.0);
                let selected = self.tft.doc.selected;
                let mut delay_value = self.tft.doc.frames[selected].delay_ms;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Tekst:");
                    let text_response = ui.add(
                        egui::TextEdit::singleline(&mut self.tft.text_input)
                            .desired_width(92.0)
                            .hint_text("Wpisz tekst..."),
                    );
                    ui.label("FontSize:");
                    ui.add(
                        egui::DragValue::new(&mut self.tft.font_size)
                            .range(8..=64)
                            .speed(1),
                    );
                    let enter = text_response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if secondary_button(ui, "Tekst +").clicked() || enter {
                        actions.add_text = true;
                    }
                });
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, "+ Klatka").clicked() {
                        actions.add_frame = true;
                    }
                    if secondary_button(ui, "Duplikuj").clicked() {
                        actions.duplicate_frame = true;
                    }
                    let tool = if self.tft.brush_mode {
                        "Pędzel"
                    } else {
                        "Ołówek"
                    };
                    if secondary_button(ui, tool).clicked() {
                        self.tft.brush_mode = !self.tft.brush_mode;
                    }
                    if self.tft.brush_mode {
                        ui.add(
                            egui::DragValue::new(&mut self.tft.brush_size)
                                .range(0..=12)
                                .prefix("r "),
                        );
                    }
                    if secondary_button(ui, "Cofnij").clicked() {
                        actions.undo = true;
                    }
                    if secondary_button(ui, "Wypełnij").clicked() {
                        actions.fill = true;
                    }
                    if secondary_button(ui, "Wyczyść").clicked() {
                        actions.clear = true;
                    }
                    if secondary_button(ui, "Usuń klatkę").clicked() {
                        actions.delete_frame = true;
                    }
                    ui.label("ms:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut delay_value)
                                .range(20..=4000)
                                .speed(5),
                        )
                        .changed()
                    {
                        self.tft.doc.frames[selected].delay_ms = delay_value.clamp(20, 4000);
                        self.tft.invalidate_frame(selected);
                    }
                });
            });

            // ----- Right column: colour picker + action buttons -----
            card(&mut cols[2], |ui| {
                section_title(ui, "Ustawienia koloru");
                ui.add_space(4.0);
                if let Some((sat, val)) = sv_picker(ui, self.tft.hue, self.tft.sat, self.tft.val) {
                    self.tft.sat = sat;
                    self.tft.val = val;
                    self.tft.color = hsv_to_rgb(self.tft.hue, sat, val);
                }
                ui.add_space(4.0);
                if let Some(hue) = hue_slider(ui, self.tft.hue) {
                    self.tft.hue = hue;
                    self.tft.color = hsv_to_rgb(hue, self.tft.sat, self.tft.val);
                }
                ui.add_space(4.0);
                let mut rgb_changed = false;
                ui.horizontal(|ui| {
                    ui.label("R");
                    if ui
                        .add(egui::DragValue::new(&mut self.tft.color[0]).range(0..=255))
                        .changed()
                    {
                        rgb_changed = true;
                    }
                    ui.label("G");
                    if ui
                        .add(egui::DragValue::new(&mut self.tft.color[1]).range(0..=255))
                        .changed()
                    {
                        rgb_changed = true;
                    }
                    ui.label("B");
                    if ui
                        .add(egui::DragValue::new(&mut self.tft.color[2]).range(0..=255))
                        .changed()
                    {
                        rgb_changed = true;
                    }
                });
                if rgb_changed {
                    let (h, s, v) = rgb_to_hsv(self.tft.color);
                    self.tft.hue = h;
                    self.tft.sat = s;
                    self.tft.val = v;
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, rgb) in [
                        ("Czerwony", [239, 68, 68]),
                        ("Pomarańczowy", [255, 122, 0]),
                        ("Żółty", [250, 204, 21]),
                        ("Zielony", [34, 197, 94]),
                        ("Błękit", [47, 129, 247]),
                        ("Cyjan", [34, 211, 238]),
                        ("Fiolet", [168, 85, 247]),
                        ("Biały", [255, 255, 255]),
                    ] {
                        if swatch_button(ui, rgb, self.tft.color == rgb, label) {
                            preset_color = Some(rgb);
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label("Ścieżka eksportu GIF:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.tft.export_path)
                        .desired_width(ui.available_width())
                        .hint_text("~/ak820-tft-export.gif"),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Slot TFT:");
                    ui.add(
                        egui::DragValue::new(&mut self.profile.config.tft.slot)
                            .range(1..=protocol::TFT_SLOT_MAX),
                    );
                });
                ui.add_space(8.0);
                let full_width = ui.available_width();
                if ui
                    .add_sized(
                        [full_width, 30.0],
                        egui::Button::new(RichText::new("Synchronizuj czas (Time Sync)").strong()),
                    )
                    .clicked()
                {
                    actions.sync_time = true;
                }
                if ui
                    .add_sized(
                        [full_width, 30.0],
                        egui::Button::new(RichText::new("Zapisz GIF").strong()),
                    )
                    .clicked()
                {
                    actions.save_gif = true;
                }
                if ui
                    .add_sized(
                        [full_width, 30.0],
                        egui::Button::new(RichText::new("Eksportuj GIF").strong()),
                    )
                    .clicked()
                {
                    actions.export_gif = true;
                }
                if ui
                    .add_sized(
                        [full_width, 32.0],
                        egui::Button::new(
                            RichText::new("Wyślij do klawiatury (Upload to keyboard)")
                                .color(ON_ACCENT)
                                .strong(),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                {
                    actions.upload = true;
                }
                ui.add_space(4.0);
                if let Ok(blob) = self.tft.doc.build_upload_blob() {
                    ui.label(
                        RichText::new(format!(
                            "Blob: {} ({} klatek)",
                            tft::format_bytes(blob.len()),
                            self.tft.doc.frame_count()
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }
                if !self.tft.saved_gif_path.is_empty() {
                    ui.label(
                        RichText::new(format!("Zapisany GIF: {}", self.tft.saved_gif_path))
                            .size(10.5)
                            .color(MUTED),
                    );
                }
            });
        });

        if let Some(rgb) = preset_color {
            self.tft.color = rgb;
            let (h, s, v) = rgb_to_hsv(rgb);
            self.tft.hue = h;
            self.tft.sat = s;
            self.tft.val = v;
        }
        if let Some(index) = timeline_click {
            self.tft.doc.selected = index.min(self.tft.doc.frame_count() - 1);
        }

        // Editing actions (executed after the column closures release ui).
        if actions.new_doc || actions.delete_doc {
            self.tft.source = None;
            self.tft.source_frames = 0;
            self.tft.path_input.clear();
            self.tft.error = None;
            self.tft.doc = tft::TftDocument::blank_document();
            self.tft.mode_preview = false;
            self.tft.reset_caches();
            self.profile.config.tft.last_image.clear();
            self.set_status(if actions.new_doc {
                "Nowy projekt TFT (128×128)."
            } else {
                "Usunięto projekt TFT."
            });
        } else if actions.import {
            let path = self.tft.path_input.clone();
            self.tft.load(&path, &ctx);
            if self.tft.error.is_none() {
                self.profile.config.tft.last_image = path;
                self.save_profile("Wczytano obraz/GIF do edytora TFT");
                self.set_status("Wczytano obraz/GIF do edytora TFT.");
            }
        }
        if actions.add_frame {
            self.tft.doc.add_frame();
            self.tft.mode_preview = false;
            self.tft.sync_structure();
        }
        if actions.duplicate_frame {
            self.tft.doc.duplicate_frame();
            self.tft.mode_preview = false;
            self.tft.sync_structure();
        }
        if actions.undo && self.tft.doc.undo() {
            self.tft.sync_structure();
            self.tft.invalidate_all();
            self.set_status("Cofnięto ostatnią edycję TFT.");
        }
        if actions.fill {
            let color = [self.tft.color[0], self.tft.color[1], self.tft.color[2], 255];
            self.tft.doc.fill_selected(color);
            let selected = self.tft.doc.selected;
            self.tft.invalidate_frame(selected);
        }
        if actions.clear {
            self.tft.doc.clear_selected();
            let selected = self.tft.doc.selected;
            self.tft.invalidate_frame(selected);
        }
        if actions.delete_frame && self.tft.doc.delete_frame() {
            self.tft.mode_preview = false;
            self.tft.sync_structure();
            self.set_status("Usunięto klatkę TFT.");
        }
        if actions.add_text {
            let text = self.tft.text_input.trim().to_owned();
            if text.is_empty() {
                self.set_status("Wpisz tekst, aby dodać go do klatki.");
            } else {
                let scale = (self.tft.font_size / 8).clamp(1, 8);
                let text_width =
                    (text.chars().count() as i32 * 6 * scale as i32 - scale as i32).max(1);
                let x = ((tft::TFT_SIZE as i32 - text_width) / 2).max(2);
                let y = 50;
                let color = [self.tft.color[0], self.tft.color[1], self.tft.color[2], 255];
                if self.tft.doc.draw_text(&text, x, y, scale, color) {
                    let selected = self.tft.doc.selected;
                    self.tft.invalidate_frame(selected);
                    self.set_status(format!("Dodano tekst „{text}” do klatki."));
                }
            }
        }
        if actions.sync_time {
            self.sync_time_now();
        }
        if actions.save_gif {
            self.save_tft_gif();
        }
        if actions.export_gif {
            self.export_tft_gif();
        }
        if actions.upload {
            self.upload_tft_to_keyboard();
        }

        // Conversion options (legacy preview controls retained in a collapsible).
        ui.add_space(12.0);
        let mut reprocess = false;
        card(ui, |ui| {
            egui::CollapsingHeader::new(
                "Opcje obrazu (Fit / jasność / kontrast / FPS / limit klatek)",
            )
            .id_salt("tft_image_options")
            .default_open(false)
            .show(ui, |ui| {
                muted_label(
                    ui,
                    "Zmiana tych opcji ponownie przetwarza źródło i resetuje edycję klatek.",
                );
                egui::Grid::new("tft_controls")
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Dopasowanie:");
                        ui.horizontal(|ui| {
                            for fit in tft::FitMode::ALL {
                                if ui
                                    .selectable_label(self.tft.fit == fit, fit.label())
                                    .clicked()
                                    && self.tft.fit != fit
                                {
                                    self.tft.fit = fit;
                                    reprocess = true;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("Prędkość / FPS:");
                        if ui
                            .add(
                                egui::Slider::new(&mut self.tft.speed, 0.25..=4.0)
                                    .logarithmic(true)
                                    .text("×"),
                            )
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                        ui.label("Jasność:");
                        if ui
                            .add(egui::Slider::new(&mut self.tft.brightness, -100..=100))
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                        ui.label("Kontrast:");
                        if ui
                            .add(egui::Slider::new(&mut self.tft.contrast, -100..=100))
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                        ui.label("Limit klatek:");
                        let max_frames = self.tft.source_frames.max(1);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.tft.frame_limit,
                                    1..=tft::TFT_MAX_FRAMES.min(max_frames),
                                )
                                .text("klatek"),
                            )
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                    });
            });
        });
        if reprocess {
            self.tft.reprocess(&ctx);
            self.set_status("Przetworzono obraz TFT z nowymi opcjami.");
        }

        // Clock style / sync (slot selector lives in the right column).
        ui.add_space(12.0);
        let mut style_changed = false;
        card(ui, |ui| {
            section_title(ui, "Zegar ekraniku");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Styl / motyw zegara:");
                let styles = [
                    ("digital", "Cyfrowy"),
                    ("analog", "Analogowy"),
                    ("minimal", "Minimalistyczny"),
                    ("datetime", "Data i godzina"),
                ];
                let current_label = styles
                    .iter()
                    .find(|(id, _)| *id == self.profile.tft_clock_style)
                    .map(|(_, label)| *label)
                    .unwrap_or("Cyfrowy");
                egui::ComboBox::from_id_salt("tft_clock_style")
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        for (id, label) in styles {
                            if ui
                                .selectable_label(self.profile.tft_clock_style == id, label)
                                .clicked()
                            {
                                self.profile.tft_clock_style = id.to_owned();
                                style_changed = true;
                            }
                        }
                    });
                badge(ui, "Styl lokalny (brak ramki HID)", WARN);
            });
            muted_label(
                ui,
                "Synchronizacja czasu używa potwierdzonej transakcji RTC (0x28). Wybór stylu \
                 zegara jest zapisywany lokalnie — oryginalna aplikacja Beta 1.0.0.5 nie \
                 eksponuje ramki stylu/menu TFT.",
            );
            if secondary_button(ui, "Zapisz styl w profilu").clicked() {
                actions.save_style = true;
            }
        });
        if style_changed {
            self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
            self.save_settings();
        }
        if actions.save_style {
            self.save_profile("Zapisano styl zegara TFT");
        }
        self.show_dump(ui);
    }
}
