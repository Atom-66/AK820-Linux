//! TFT editor tab — 3-column 128×128 PNG/GIF editor restyled for the studio
//! design system: preview/import, canvas/timeline/tools, colour and upload.

use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};

use crate::gui::color_picker::{hsv_to_rgb, hue_slider, rgb_to_hsv, sv_picker, swatch_button};
use crate::gui::theme::*;
use crate::gui::{GuiApp, TftTool};
use crate::protocol;
use crate::tft;

fn swatch_button_rgb(ui: &mut egui::Ui, rgb: [u8; 3], selected: bool, label: &str) -> bool {
    swatch_button(ui, rgb, selected, label)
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
    redo: bool,
    clear: bool,
    fill_selected: bool,
    delete_frame: bool,
    add_text: bool,
    move_frame: Option<(usize, usize)>,
    shift_frame: Option<i32>,
    set_all_delays: bool,
    reprocess: bool,
}

impl GuiApp {
    pub fn tab_tft(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Ekranik TFT",
            "Edytor 128×128 PNG/GIF: podgląd, płótno, oś czasu z przeciąganiem, narzędzia i wysyłka 0x72.",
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

        let available = ui.available_width();
        let left_w = 208.0;
        let right_w = 244.0;
        let gap = 10.0;
        let center_w = (available - left_w - right_w - gap * 2.0).max(360.0);

        ui.horizontal_top(|ui| {
            // ----- Left column: preview + import -----
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_max_width(left_w);
                ui.set_width(left_w);
                card(ui, |ui| {
                    section_title(ui, "Podgląd 1:1");
                    ui.add_space(5.0);
                    let side = (ui.available_width() - 8.0).clamp(120.0, 170.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, 8.0, Color32::from_rgb(0x08, 0x0a, 0x0d));
                    painter.rect_stroke(
                        rect,
                        8.0,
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
                    ui.add_space(5.0);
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
                    ui.add_space(4.0);
                    ui.label(RichText::new("Plik (PNG/GIF)").size(11.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tft.path_input)
                            .desired_width(ui.available_width())
                            .hint_text("ścieżka do .png / .gif"),
                    );
                    if let Some(error) = &self.tft.error {
                        ui.colored_label(ERROR, error);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_button(ui, "Nowy").clicked() {
                            actions.new_doc = true;
                        }
                        if secondary_button(ui, "Importuj").clicked() {
                            actions.import = true;
                        }
                        if danger_button(ui, "Usuń").clicked() {
                            actions.delete_doc = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Kadrowanie / skalowanie").size(11.5).color(MUTED));
                    ui.horizontal_wrapped(|ui| {
                        for fit in tft::FitMode::ALL {
                            let label = match fit {
                                tft::FitMode::Fit => "Dopasuj",
                                tft::FitMode::Crop => "Przytnij",
                                tft::FitMode::Stretch => "Rozciągnij",
                            };
                            if chip(ui, label, self.tft.fit == fit).clicked()
                                && self.tft.fit != fit
                            {
                                self.tft.fit = fit;
                                actions.reprocess = true;
                            }
                        }
                    });
                    muted_label(
                        ui,
                        "Podgląd i edytor pokazują wynik kadrowania. PNG/GIF można też przeciągnąć na okno.",
                    );
                });
            });
            ui.add_space(gap);

            // ----- Centre column: canvas, timeline, tools -----
            ui.vertical(|ui| {
                ui.set_width(center_w);
                ui.set_max_width(center_w);
                ui.set_width(center_w);
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        card_title(ui, "Płótno");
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
                        ui.separator();
                        ui.checkbox(&mut self.tft.grid, "Siatka");
                        ui.separator();
                        if self.tft.mode_preview
                            && secondary_button(ui, "Odśwież podgląd").clicked()
                        {
                            self.tft.frame_index = self.tft.doc.selected;
                            self.tft.last_frame_at = Instant::now();
                        }
                        muted_label(ui, &format!("Klatka {} / {}", display_index + 1, self.tft.doc.frame_count()));
                    });
                    ui.add_space(4.0);
                    let side = (ui.available_width() - 4.0).clamp(160.0, 300.0);
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
                    let painter = ui.painter();
                    painter.rect_filled(rect, 6.0, Color32::from_rgb(0x07, 0x09, 0x0c));
                    painter.rect_stroke(
                        rect,
                        6.0,
                        Stroke::new(1.0, BORDER_STRONG),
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
                        let grid = Color32::from_white_alpha(36);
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
                        let pointer = response
                            .interact_pointer_pos()
                            .or_else(|| ui.ctx().pointer_interact_pos())
                            .or_else(|| response.hover_pos());
                        let pixel_at = |pos: Pos2| -> (i32, i32) {
                            let px = (((pos.x - rect.left()) / rect.width()) * 128.0).floor()
                                as i32;
                            let py = (((pos.y - rect.top()) / rect.height()) * 128.0).floor()
                                as i32;
                            (px.clamp(0, 127), py.clamp(0, 127))
                        };
                        if self.tft.tool == TftTool::Fill {
                            if response.clicked() {
                                if let Some(pointer) = pointer {
                                    if rect.contains(pointer) {
                                        let (px, py) = pixel_at(pointer);
                                        let color = [
                                            self.tft.color[0],
                                            self.tft.color[1],
                                            self.tft.color[2],
                                            255,
                                        ];
                                        if self.tft.doc.flood_fill(px, py, color) {
                                            let selected = self.tft.doc.selected;
                                            self.tft.invalidate_frame(selected);
                                        }
                                    }
                                }
                            }
                        } else {
                            if response.drag_started() || response.clicked() {
                                self.tft.doc.push_undo();
                                self.tft.last_paint = None;
                                self.tft.stroke_active = true;
                            }
                            if (response.is_pointer_button_down_on() || response.clicked())
                                && rect.contains(pointer.unwrap_or(Pos2::ZERO))
                            {
                                if let Some(pointer) = pointer {
                                    let (px, py) = pixel_at(pointer);
                                    let color = if self.tft.tool == TftTool::Eraser {
                                        [0, 0, 0, 255]
                                    } else {
                                        [
                                            self.tft.color[0],
                                            self.tft.color[1],
                                            self.tft.color[2],
                                            255,
                                        ]
                                    };
                                    if let Some((lx, ly)) = self.tft.last_paint {
                                        let steps = (px - lx).abs().max((py - ly).abs()).max(1);
                                        for step in 0..=steps {
                                            let x = lx + (px - lx) * step / steps;
                                            let y = ly + (py - ly) * step / steps;
                                            self.tft.doc.paint_brush_raw(x, y, 0, color);
                                        }
                                    } else {
                                        self.tft.doc.paint_brush_raw(px, py, 0, color);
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
                        }
                    }

                    // Timeline with thumbnails, ms badges and drag reorder.
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Oś czasu").size(12.0).strong());
                        muted_label(ui, "przeciągnij klatkę, aby zmienić kolejność");
                    });
                    let frame_count = self.tft.doc.frame_count();
                    let selected_frame = self.tft.doc.selected;
                    let old_rects = std::mem::take(&mut self.tft.timeline_rects);
                    let mut new_rects: Vec<egui::Rect> = Vec::with_capacity(frame_count);
                    let mut drag_frame = self.tft.drag_frame;
                    let mut move_frame: Option<(usize, usize)> = None;
                    let ctx_timeline = ui.ctx().clone();
                    egui::ScrollArea::horizontal()
                        .id_salt("tft_timeline")
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
                        .max_height(88.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                for index in 0..frame_count {
                                    let thumb = self.tft.ensure_thumb(&ctx_timeline, index);
                                    let delay = self.tft.doc.frames[index].delay_ms;
                                    let (thumb_rect, thumb_response) = ui.allocate_exact_size(
                                        Vec2::new(58.0, 58.0),
                                        Sense::click_and_drag(),
                                    );
                                    new_rects.push(thumb_rect);
                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        thumb_rect,
                                        5.0,
                                        Color32::from_rgb(0x0a, 0x0c, 0x10),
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
                                    let is_dragging = drag_frame == Some(index);
                                    let stroke = if selected_frame == index {
                                        Stroke::new(2.0, ACCENT)
                                    } else if is_dragging {
                                        Stroke::new(2.0, ACCENT_HOVER)
                                    } else if thumb_response.hovered() {
                                        Stroke::new(1.0, BORDER_STRONG)
                                    } else {
                                        Stroke::new(1.0, BORDER)
                                    };
                                    painter.rect_stroke(
                                        thumb_rect,
                                        5.0,
                                        stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                    painter.rect_filled(
                                        egui::Rect::from_min_max(
                                            Pos2::new(
                                                thumb_rect.right() - 30.0,
                                                thumb_rect.bottom() - 15.0,
                                            ),
                                            Pos2::new(
                                                thumb_rect.right() - 2.0,
                                                thumb_rect.bottom() - 2.0,
                                            ),
                                        ),
                                        3.0,
                                        Color32::from_rgba_unmultiplied(8, 10, 12, 205),
                                    );
                                    painter.text(
                                        Pos2::new(
                                            thumb_rect.right() - 5.0,
                                            thumb_rect.bottom() - 3.0,
                                        ),
                                        Align2::RIGHT_BOTTOM,
                                        format!("{delay}"),
                                        FontId::proportional(10.0),
                                        ACCENT,
                                    );
                                    if thumb_response.drag_started() {
                                        drag_frame = Some(index);
                                    }
                                    if thumb_response.drag_stopped() {
                                        if let Some(from) = drag_frame.take() {
                                            let pos = thumb_response
                                                .interact_pointer_pos()
                                                .or_else(|| ctx_timeline.pointer_latest_pos());
                                            if let Some(pos) = pos {
                                                let rects = if old_rects.len() == frame_count {
                                                    &old_rects
                                                } else {
                                                    &new_rects
                                                };
                                                if let Some((to, _)) = rects.iter().enumerate().min_by(
                                                    |(_, a), (_, b)| {
                                                        let da = (a.center().x - pos.x).abs();
                                                        let db = (b.center().x - pos.x).abs();
                                                        da.partial_cmp(&db)
                                                            .unwrap_or(std::cmp::Ordering::Equal)
                                                    },
                                                ) {
                                                    if to != from {
                                                        move_frame = Some((from, to));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if thumb_response.clicked() {
                                        timeline_click = Some(index);
                                    }
                                }
                            });
                        });
                    self.tft.timeline_rects = new_rects;
                    self.tft.drag_frame = if move_frame.is_some() { None } else { drag_frame };
                    if let Some((from, to)) = move_frame {
                        actions.move_frame = Some((from, to));
                    }

                    // Timeline / frame controls.
                    ui.add_space(4.0);
                    if let Some(index) = timeline_click {
                        self.tft.doc.selected = index.min(frame_count.saturating_sub(1));
                        self.tft.frame_index = self.tft.doc.selected;
                        self.tft.mode_preview = false;
                        self.tft.canvas_key = None;
                    }
                    let selected = self.tft.doc.selected.min(frame_count.saturating_sub(1));
                    let mut delay_value = self.tft.doc.frames[selected].delay_ms;
                    ui.horizontal_wrapped(|ui| {
                        if secondary_button(ui, "+ Klatka").clicked() {
                            actions.add_frame = true;
                        }
                        if secondary_button(ui, "Duplikuj").clicked() {
                            actions.duplicate_frame = true;
                        }
                        if secondary_button(ui, "< Przesuń").clicked() {
                            actions.shift_frame = Some(-1);
                        }
                        if secondary_button(ui, "Przesuń >").clicked() {
                            actions.shift_frame = Some(1);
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
                        ui.label("wszystkie:");
                        ui.add(
                            egui::DragValue::new(&mut self.tft.all_delay_ms)
                                .range(20..=4000)
                                .speed(5),
                        );
                        if secondary_button(ui, "Ustaw ms wszystkich").clicked() {
                            actions.set_all_delays = true;
                        }
                    });

                    // Tools.
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if chip(ui, "Ołówek", self.tft.tool == TftTool::Pencil).clicked() {
                            self.tft.tool = TftTool::Pencil;
                        }
                        if chip(ui, "Gumka", self.tft.tool == TftTool::Eraser).clicked() {
                            self.tft.tool = TftTool::Eraser;
                        }
                        if chip(ui, "Wiadro (wypełnij)", self.tft.tool == TftTool::Fill).clicked()
                        {
                            self.tft.tool = TftTool::Fill;
                        }
                        ui.separator();
                        if secondary_button(ui, "Cofnij").clicked() {
                            actions.undo = true;
                        }
                        if secondary_button(ui, "Ponów").clicked() {
                            actions.redo = true;
                        }
                        if secondary_button(ui, "Wypełnij").clicked() {
                            actions.fill_selected = true;
                        }
                        if secondary_button(ui, "Wyczyść").clicked() {
                            actions.clear = true;
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Tekst:");
                        let text_response = ui.add(
                            egui::TextEdit::singleline(&mut self.tft.text_input)
                                .desired_width(130.0)
                                .hint_text("Wpisz tekst..."),
                        );
                        ui.label("Rozmiar:");
                        ui.add(
                            egui::DragValue::new(&mut self.tft.font_size)
                                .range(1..=8)
                                .prefix("×"),
                        );
                        let enter = text_response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if secondary_button(ui, "Dodaj tekst").clicked() || enter {
                            actions.add_text = true;
                        }
                    });
                });
            });
            ui.add_space(gap);

            // ----- Right column: colour + actions -----
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_max_width(right_w);
                ui.set_width(right_w);
                card(ui, |ui| {
                    section_title(ui, "Kolor i wysyłka");
                    ui.add_space(4.0);
                    let picker_width = ui.available_width().clamp(110.0, 212.0);
                    if let Some((sat, val)) =
                        sv_picker(ui, self.tft.hue, self.tft.sat, self.tft.val, picker_width, 104.0)
                    {
                        self.tft.sat = sat;
                        self.tft.val = val;
                        self.tft.color = hsv_to_rgb(self.tft.hue, sat, val);
                    }
                    ui.add_space(3.0);
                    if let Some(hue) = hue_slider(ui, self.tft.hue, picker_width) {
                        self.tft.hue = hue;
                        self.tft.color = hsv_to_rgb(hue, self.tft.sat, self.tft.val);
                    }
                    ui.add_space(4.0);
                    let mut rgb_changed = false;
                    ui.horizontal(|ui| {
                        for (label, index) in [("R", 0usize), ("G", 1), ("B", 2)] {
                            ui.label(RichText::new(label).size(10.5).color(MUTED));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut self.tft.color[index])
                                        .range(0..=255)
                                        .speed(1),
                                )
                                .changed()
                            {
                                rgb_changed = true;
                            }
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
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (label, rgb) in super::color_picker::QUICK_COLORS {
                            if swatch_button_rgb(ui, rgb, self.tft.color == rgb, label) {
                                preset_color = Some(rgb);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("Eksport GIF").size(11.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tft.export_path)
                            .desired_width(ui.available_width())
                            .hint_text("~/ak820-tft-export.gif"),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label("Slot TFT:");
                        ui.add(
                            egui::DragValue::new(&mut self.profile.config.tft.slot)
                                .range(1..=protocol::TFT_SLOT_MAX),
                        );
                    });
                    ui.add_space(6.0);
                    let full_width = ui.available_width();
                    if ui
                        .add_sized(
                            [full_width, 28.0],
                            egui::Button::new(
                                RichText::new("Synchronizuj czas (Time Sync)").strong(),
                            ),
                        )
                        .clicked()
                    {
                        actions.sync_time = true;
                    }
                    if ui
                        .add_sized(
                            [full_width, 28.0],
                            egui::Button::new(RichText::new("Zapisz GIF").strong()),
                        )
                        .clicked()
                    {
                        actions.save_gif = true;
                    }
                    if ui
                        .add_sized(
                            [full_width, 28.0],
                            egui::Button::new(RichText::new("Eksportuj GIF").strong()),
                        )
                        .clicked()
                    {
                        actions.export_gif = true;
                    }
                    ui.add_space(3.0);
                    if ui
                        .add_sized(
                            [full_width, 32.0],
                            egui::Button::new(
                                RichText::new("Wyślij do klawiatury (0x72)")
                                    .color(ON_ACCENT)
                                    .strong(),
                            )
                            .fill(ACCENT)
                            .corner_radius(7),
                        )
                        .clicked()
                    {
                        actions.upload = true;
                    }
                    ui.add_space(4.0);
                    if let Ok(blob) = self.tft.doc.build_upload_blob() {
                        ui.label(
                            RichText::new(format!(
                                "Blob: {} ({} klatek, {} chunków 4096 B)",
                                tft::format_bytes(blob.len()),
                                self.tft.doc.frame_count(),
                                blob.len() / 4096
                            ))
                            .size(10.5)
                            .color(MUTED),
                        );
                    }
                    if !self.tft.saved_gif_path.is_empty() {
                        ui.label(
                            RichText::new(format!("Zapisany GIF: {}", self.tft.saved_gif_path))
                                .size(10.0)
                                .color(MUTED),
                        );
                    }
                });
            });
        });

        if let Some(rgb) = preset_color {
            self.tft.color = rgb;
            let (h, s, v) = rgb_to_hsv(rgb);
            self.tft.hue = h;
            self.tft.sat = s;
            self.tft.val = v;
        }

        // ----- Apply deferred actions -----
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
        if actions.reprocess {
            self.tft.reprocess(&ctx);
            self.set_status("Przetworzono obraz TFT z nowymi opcjami kadrowania.");
        }
        if let Some((from, to)) = actions.move_frame {
            if self.tft.doc.move_frame(from, to) {
                self.tft.mode_preview = false;
                self.tft.sync_structure();
                self.tft.invalidate_all();
                self.set_status("Przeniesiono klatkę na osi czasu.");
            }
        }
        if let Some(delta) = actions.shift_frame {
            if self.tft.doc.shift_frame(delta) {
                self.tft.mode_preview = false;
                self.tft.sync_structure();
                self.tft.invalidate_all();
                self.set_status("Przeniesiono klatkę.");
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
        if actions.redo && self.tft.doc.redo() {
            self.tft.sync_structure();
            self.tft.invalidate_all();
            self.set_status("Ponowiono edycję TFT.");
        }
        if actions.fill_selected {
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
        if actions.set_all_delays {
            self.tft.doc.set_all_delays(self.tft.all_delay_ms);
            self.tft.invalidate_all();
            self.set_status(format!(
                "Ustawiono {} ms dla wszystkich klatek.",
                self.tft.all_delay_ms
            ));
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
                let scale = self.tft.font_size.clamp(1, 8);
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

        // Conversion options (brightness/contrast/speed/frame limit).
        ui.add_space(10.0);
        let mut reprocess = false;
        card(ui, |ui| {
            egui::CollapsingHeader::new("Opcje obrazu (jasność / kontrast / FPS / limit klatek)")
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

        // Clock style.
        ui.add_space(10.0);
        let mut style_changed = false;
        let mut save_style = false;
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
                for (id, label) in styles {
                    if chip(ui, label, self.profile.tft_clock_style == id).clicked() {
                        self.profile.tft_clock_style = id.to_owned();
                        style_changed = true;
                    }
                }
                badge(ui, "Styl lokalny (brak ramki HID)", WARN);
                if secondary_button(ui, "Zapisz styl w profilu").clicked() {
                    save_style = true;
                }
            });
            muted_label(
                ui,
                "Synchronizacja czasu używa potwierdzonej transakcji RTC (0x28). Wybór stylu zegara zapisuje się lokalnie.",
            );
        });
        if style_changed {
            self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
            self.save_settings();
        }
        if save_style {
            self.save_profile("Zapisano styl zegara TFT");
        }
        self.show_dump(ui);
    }
}
