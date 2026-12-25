//! TFT editor tab — 3-column 128×128 PNG/GIF editor: preview/import,
//! canvas/timeline/icon tools, colour and screen upload.

use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};

use crate::gui::color_picker::{hsv_to_rgb, hue_slider, rgb_to_hsv, sv_picker};
use crate::gui::i18n::{tr, trf};
use crate::gui::theme::*;
use crate::gui::{GuiApp, TftTool};
use crate::protocol;
use crate::tft;

#[derive(Clone, Copy)]
enum ToolIcon {
    Pencil,
    Eraser,
    Fill,
    Undo,
    Redo,
    Clear,
    Text,
    Trash,
}

fn icon_button(ui: &mut egui::Ui, icon: ToolIcon, selected: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if selected {
            ACCENT
        } else if response.hovered() {
            CARD_HOVER
        } else {
            KEY_BG
        };
        let color = if selected { Color32::WHITE } else { TEXT };
        painter.rect_filled(rect, 5.0, fill);
        painter.rect_stroke(
            rect,
            5.0,
            Stroke::new(
                1.0,
                if selected {
                    ACCENT_HOVER
                } else if response.hovered() {
                    BORDER_STRONG
                } else {
                    BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
        let c = rect.center();
        let p = |dx: f32, dy: f32| c + Vec2::new(dx, dy);
        let stroke = Stroke::new(1.6, color);
        match icon {
            ToolIcon::Pencil => {
                painter.line_segment([p(-5.0, 5.0), p(3.5, -3.5)], stroke);
                painter.line_segment([p(-5.0, 5.0), p(-5.5, 5.5)], Stroke::new(2.4, color));
                painter.line_segment([p(2.0, -5.0), p(5.0, -2.0)], stroke);
            }
            ToolIcon::Eraser => {
                painter.line_segment([p(-5.0, 1.0), p(1.0, -5.0)], stroke);
                painter.line_segment([p(-5.0, 1.0), p(-0.5, 5.0)], stroke);
                painter.line_segment([p(1.0, -5.0), p(5.0, -0.5)], stroke);
                painter.line_segment([p(-0.5, 5.0), p(5.0, -0.5)], stroke);
            }
            ToolIcon::Fill => {
                painter.line_segment([p(-4.0, -1.0), p(1.0, -5.0)], stroke);
                painter.line_segment([p(-4.0, -1.0), p(1.0, 4.0)], stroke);
                painter.circle_filled(p(4.5, 3.5), 2.4, color);
            }
            ToolIcon::Undo => {
                painter.line_segment([p(-5.0, 0.0), p(4.0, 0.0)], stroke);
                painter.line_segment([p(-5.0, 0.0), p(-1.5, -3.0)], stroke);
                painter.line_segment([p(-5.0, 0.0), p(-1.5, 3.0)], stroke);
            }
            ToolIcon::Redo => {
                painter.line_segment([p(-4.0, 0.0), p(5.0, 0.0)], stroke);
                painter.line_segment([p(5.0, 0.0), p(1.5, -3.0)], stroke);
                painter.line_segment([p(5.0, 0.0), p(1.5, 3.0)], stroke);
            }
            ToolIcon::Clear => {
                painter.line_segment([p(-5.0, -5.0), p(5.0, 5.0)], stroke);
                painter.line_segment([p(5.0, -5.0), p(-5.0, 5.0)], stroke);
            }
            ToolIcon::Text => {
                painter.line_segment([p(-5.0, -5.0), p(5.0, -5.0)], stroke);
                painter.line_segment([p(0.0, -5.0), p(0.0, 5.0)], stroke);
            }
            ToolIcon::Trash => {
                painter.line_segment([p(-5.0, -3.5), p(5.0, -3.5)], stroke);
                painter.line_segment([p(-2.5, -3.5), p(-2.0, -5.5)], stroke);
                painter.line_segment([p(2.5, -3.5), p(2.0, -5.5)], stroke);
                painter.line_segment([p(-3.5, -3.5), p(-3.0, 5.0)], stroke);
                painter.line_segment([p(3.5, -3.5), p(3.0, 5.0)], stroke);
                painter.line_segment([p(-3.0, 5.0), p(3.0, 5.0)], stroke);
            }
        }
    }
    response.on_hover_text(tooltip)
}

#[derive(Default)]
struct TftActions {
    new_doc: bool,
    import: bool,
    delete_doc: bool,
    export_gif: bool,
    upload: bool,
    sync_time: bool,
    add_frame: bool,
    duplicate_frame: bool,
    undo: bool,
    redo: bool,
    clear: bool,
    delete_frame: bool,
    add_text: bool,
    move_frame: Option<(usize, usize)>,
    set_all_delays: bool,
    reprocess: bool,
}

impl GuiApp {
    pub fn tab_tft(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "TFT Screen"),
            tr!(
                lang,
                "128×128 PNG/GIF editor: preview, canvas, drag timeline, tools and upload."
            ),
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
            ui.spacing_mut().item_spacing.x = 0.0;
            // ----- Left column: preview + import -----
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_max_width(left_w);
                ui.set_width(left_w);
                card(ui, |ui| {
                    section_title(ui, tr!(lang, "1:1 preview"));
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
                            RichText::new(trf!(
                                lang,
                                "Frames: {}",
                                self.tft.doc.frame_count()
                            ))
                            .strong()
                            .color(ACCENT),
                        );
                        ui.label(
                            RichText::new(trf!(
                                lang,
                                "{}×{} px",
                                tft::TFT_SIZE,
                                tft::TFT_SIZE
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr!(lang, "File (PNG/GIF)"))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tft.path_input)
                            .desired_width(ui.available_width())
                            .hint_text(tr!(lang, "PNG or GIF file")),
                    );
                    if let Some(error) = &self.tft.error {
                        ui.colored_label(ERROR, error);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_button(ui, tr!(lang, "New")).clicked() {
                            actions.new_doc = true;
                        }
                        if secondary_button(ui, tr!(lang, "Import")).clicked() {
                            actions.import = true;
                        }
                        if danger_button(ui, tr!(lang, "Delete")).clicked() {
                            actions.delete_doc = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr!(lang, "Crop / scale"))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for fit in tft::FitMode::ALL {
                            let label = match fit {
                                tft::FitMode::Fit => tr!(lang, "Fit"),
                                tft::FitMode::Crop => tr!(lang, "Crop"),
                                tft::FitMode::Stretch => tr!(lang, "Stretch"),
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
                        tr!(
                            lang,
                            "Preview and editor show the crop result. You can also drop a PNG/GIF onto the window."
                        ),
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
                        card_title(ui, tr!(lang, "Canvas"));
                        if ui
                            .selectable_label(!self.tft.mode_preview, tr!(lang, "Edit"))
                            .clicked()
                        {
                            self.tft.mode_preview = false;
                        }
                        if ui
                            .selectable_label(self.tft.mode_preview, tr!(lang, "Preview"))
                            .clicked()
                        {
                            self.tft.mode_preview = true;
                            self.tft.frame_index = self.tft.doc.selected;
                            self.tft.last_frame_at = Instant::now();
                        }
                        ui.separator();
                        ui.checkbox(&mut self.tft.grid, tr!(lang, "Grid"));
                        ui.separator();
                        if self.tft.mode_preview
                            && secondary_button(ui, tr!(lang, "Refresh preview")).clicked()
                        {
                            self.tft.frame_index = self.tft.doc.selected;
                            self.tft.last_frame_at = Instant::now();
                        }
                        muted_label(
                            ui,
                            &trf!(
                                lang,
                                "Frame {} / {}",
                                display_index + 1,
                                self.tft.doc.frame_count()
                            ),
                        );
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
                        ui.label(RichText::new(tr!(lang, "Timeline")).size(12.0).strong());
                        ui.add_space(6.0);
                        muted_label(ui, tr!(lang, "drag a frame to reorder"));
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
                        .max_height(82.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                for index in 0..frame_count {
                                    let thumb = self.tft.ensure_thumb(&ctx_timeline, index);
                                    let delay = self.tft.doc.frames[index].delay_ms;
                                    let (thumb_rect, thumb_response) = ui.allocate_exact_size(
                                        Vec2::new(56.0, 56.0),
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

                    // Slim timeline controls: +, duplicate, delete, small ms.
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
                        if secondary_button(ui, "+").clicked() {
                            actions.add_frame = true;
                        }
                        if secondary_button(ui, tr!(lang, "Duplicate")).clicked() {
                            actions.duplicate_frame = true;
                        }
                        if icon_button(
                            ui,
                            ToolIcon::Trash,
                            false,
                            tr!(lang, "Delete frame"),
                        )
                        .clicked()
                        {
                            actions.delete_frame = true;
                        }
                        ui.label(muted_small(tr!(lang, "ms")));
                        if ui
                            .add_sized(
                                [48.0, 22.0],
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

                    // Compact icon tool strip.
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if icon_button(
                            ui,
                            ToolIcon::Pencil,
                            self.tft.tool == TftTool::Pencil,
                            tr!(lang, "Pencil"),
                        )
                        .clicked()
                        {
                            self.tft.tool = TftTool::Pencil;
                        }
                        if icon_button(
                            ui,
                            ToolIcon::Eraser,
                            self.tft.tool == TftTool::Eraser,
                            tr!(lang, "Eraser"),
                        )
                        .clicked()
                        {
                            self.tft.tool = TftTool::Eraser;
                        }
                        if icon_button(
                            ui,
                            ToolIcon::Fill,
                            self.tft.tool == TftTool::Fill,
                            tr!(lang, "Fill"),
                        )
                        .clicked()
                        {
                            self.tft.tool = TftTool::Fill;
                        }
                        ui.separator();
                        if icon_button(ui, ToolIcon::Undo, false, tr!(lang, "Undo")).clicked() {
                            actions.undo = true;
                        }
                        if icon_button(ui, ToolIcon::Redo, false, tr!(lang, "Redo")).clicked() {
                            actions.redo = true;
                        }
                        ui.separator();
                        if icon_button(ui, ToolIcon::Clear, false, tr!(lang, "Clear")).clicked() {
                            actions.clear = true;
                        }
                        ui.separator();
                        if icon_button(
                            ui,
                            ToolIcon::Text,
                            self.tft.text_tool_open,
                            tr!(lang, "Text"),
                        )
                        .clicked()
                        {
                            self.tft.text_tool_open = !self.tft.text_tool_open;
                        }
                    });
                    if self.tft.text_tool_open {
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            let text_response = ui.add(
                                egui::TextEdit::singleline(&mut self.tft.text_input)
                                    .desired_width(150.0)
                                    .hint_text(tr!(lang, "Type text…")),
                            );
                            ui.label(tr!(lang, "Font size"));
                            ui.add(
                                egui::DragValue::new(&mut self.tft.font_size)
                                    .range(1..=8)
                                    .prefix("×"),
                            );
                            let enter = text_response.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter));
                            if secondary_button(ui, tr!(lang, "Add text")).clicked() || enter {
                                actions.add_text = true;
                            }
                        });
                    }
                });
            });
            ui.add_space(gap);

            // ----- Right column: colour + actions -----
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_max_width(right_w);
                ui.set_width(right_w);
                card(ui, |ui| {
                    section_title(ui, tr!(lang, "Colour and output"));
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
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
                        for (label, rgb) in super::color_picker::QUICK_COLORS {
                            if super::color_picker::swatch_button(
                                ui,
                                rgb,
                                self.tft.color == rgb,
                                tr!(lang, label),
                            ) {
                                preset_color = Some(rgb);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr!(lang, "GIF export"))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tft.export_path)
                            .desired_width(ui.available_width())
                            .hint_text("output.gif"),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(tr!(lang, "TFT slot:"));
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
                            egui::Button::new(RichText::new(tr!(lang, "Sync time")).strong()),
                        )
                        .clicked()
                    {
                        actions.sync_time = true;
                    }
                    if ui
                        .add_sized(
                            [full_width, 28.0],
                            egui::Button::new(RichText::new(tr!(lang, "Export GIF")).strong()),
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
                                RichText::new(tr!(lang, "Send to screen"))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(ACCENT)
                            .corner_radius(7),
                        )
                        .clicked()
                    {
                        actions.upload = true;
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
                tr!(lang, "New TFT project (128×128).")
            } else {
                tr!(lang, "TFT project deleted.")
            });
        } else if actions.import {
            let path = self.tft.path_input.clone();
            self.tft.load(&path, &ctx);
            if self.tft.error.is_none() {
                self.profile.config.tft.last_image = path;
                self.save_profile(tr!(lang, "Loaded image/GIF into the TFT editor"));
                self.set_status(tr!(lang, "Image/GIF loaded into the TFT editor."));
            }
        }
        if actions.reprocess {
            self.tft.reprocess(&ctx);
            self.set_status(tr!(lang, "TFT image reprocessed with new crop options."));
        }
        if let Some((from, to)) = actions.move_frame {
            if self.tft.doc.move_frame(from, to) {
                self.tft.mode_preview = false;
                self.tft.sync_structure();
                self.tft.invalidate_all();
                self.set_status(tr!(lang, "Frame moved on the timeline."));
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
            self.set_status(tr!(lang, "Last TFT edit undone."));
        }
        if actions.redo && self.tft.doc.redo() {
            self.tft.sync_structure();
            self.tft.invalidate_all();
            self.set_status(tr!(lang, "TFT edit redone."));
        }
        if actions.clear {
            self.tft.doc.clear_selected();
            let selected = self.tft.doc.selected;
            self.tft.invalidate_frame(selected);
        }
        if actions.set_all_delays {
            self.tft.doc.set_all_delays(self.tft.all_delay_ms);
            self.tft.invalidate_all();
            self.set_status(trf!(
                lang,
                "Set {} ms for all frames.",
                self.tft.all_delay_ms
            ));
        }
        if actions.delete_frame && self.tft.doc.delete_frame() {
            self.tft.mode_preview = false;
            self.tft.sync_structure();
            self.set_status(tr!(lang, "TFT frame deleted."));
        }
        if actions.add_text {
            let text = self.tft.text_input.trim().to_owned();
            if text.is_empty() {
                self.set_status(tr!(lang, "Type text to add it to the frame."));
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
                    self.set_status(trf!(lang, "Added text \"{}\" to the frame.", text));
                }
            }
        }
        if actions.sync_time {
            self.sync_time_now();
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
            egui::CollapsingHeader::new(tr!(
                lang,
                "Image options (brightness / contrast / FPS / frame limit)"
            ))
            .id_salt("tft_image_options")
            .default_open(false)
            .show(ui, |ui| {
                muted_label(
                    ui,
                    tr!(
                        lang,
                        "Changing these options reprocesses the source and resets frame edits."
                    ),
                );
                egui::Grid::new("tft_controls")
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr!(lang, "Speed / FPS:"));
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
                        ui.label(tr!(lang, "Brightness:"));
                        if ui
                            .add(egui::Slider::new(&mut self.tft.brightness, -100..=100))
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                        ui.label(tr!(lang, "Contrast:"));
                        if ui
                            .add(egui::Slider::new(&mut self.tft.contrast, -100..=100))
                            .changed()
                        {
                            reprocess = true;
                        }
                        ui.end_row();
                        ui.label(tr!(lang, "Frame limit:"));
                        let max_frames = self.tft.source_frames.max(1);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.tft.frame_limit,
                                    1..=tft::TFT_MAX_FRAMES.min(max_frames),
                                )
                                .text(tr!(lang, "frames")),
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
            self.set_status(tr!(lang, "TFT image reprocessed with new options."));
        }

        // Clock style.
        ui.add_space(10.0);
        let mut style_changed = false;
        let mut save_style = false;
        card(ui, |ui| {
            section_title(ui, tr!(lang, "Screen clock"));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!(lang, "Clock style / theme:"));
                let styles = [
                    ("digital", tr!(lang, "Digital")),
                    ("analog", tr!(lang, "Analog")),
                    ("minimal", tr!(lang, "Minimal")),
                    ("datetime", tr!(lang, "Date & time")),
                ];
                for (id, label) in styles {
                    if chip(ui, label, self.profile.tft_clock_style == id).clicked() {
                        self.profile.tft_clock_style = id.to_owned();
                        style_changed = true;
                    }
                }
                badge(ui, tr!(lang, "Local style (no HID frame)"), WARN);
                if secondary_button(ui, tr!(lang, "Save style to profile")).clicked() {
                    save_style = true;
                }
            });
            muted_label(
                ui,
                tr!(
                    lang,
                    "Time sync uses the confirmed RTC transaction. The clock style choice is stored locally."
                ),
            );
        });
        if style_changed {
            self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
            self.save_settings();
        }
        if save_style {
            self.save_profile(tr!(lang, "Saved TFT clock style"));
        }
        self.show_dump(ui);
    }
}

fn muted_small(text: &str) -> RichText {
    RichText::new(text).size(11.0).color(MUTED)
}
