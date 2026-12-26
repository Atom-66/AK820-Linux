//! "Klawisze & Makra" tab: interactive 75% keyboard with changed-key
//! markers, dual key-picker (physical capture + searchable categorised list),
//! Base/Fn layers, per-key/whole-keyboard restore and the macro editor.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use eframe::egui::{self, RichText, Stroke};

use crate::model::{self, EventKind, KeyAction, Layer, Macro, MacroEvent, PlaybackMode, KEY_ROWS};
use crate::protocol;

use super::i18n::{localize_summary, tr, trf};
use super::keyboard::{self, KeyboardRender};
use super::picker::{
    self, PickerCategory, BASIC_KEYS, FUNCTION_KEYS, MOUSE_LABELS, MULTIMEDIA_KEYS, NUMPAD_KEYS,
};
use super::theme::*;
use super::{expand_path, GuiApp};

pub fn key_label(id: &str) -> String {
    for row in KEY_ROWS {
        for key in row {
            if key.id == id {
                return key.label.to_owned();
            }
        }
    }
    id.to_owned()
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn tile_button(ui: &mut egui::Ui, label: &str, width: f32, selected: bool) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(if selected {
            ON_ACCENT
        } else {
            TEXT
        }))
        .fill(if selected { ACCENT } else { KEY_BG })
        .stroke(Stroke::new(
            1.0,
            if selected { ACCENT_HOVER } else { BORDER },
        ))
        .corner_radius(6)
        .min_size(egui::vec2(width, 27.0)),
    )
}

impl GuiApp {
    pub fn action_for_key(&self, name: &str, use_mods: bool) -> KeyAction {
        if use_mods && self.picker_mods.any() {
            KeyAction::Combo {
                modifiers: self.picker_mods.names(),
                key: name.to_owned(),
            }
        } else {
            KeyAction::Key {
                key: name.to_owned(),
            }
        }
    }

    fn record_macro_events(&mut self, ctx: &egui::Context) {
        if !self.recording_macro {
            return;
        }
        let Some(selected) = self.selected_macro.clone() else {
            self.recording_macro = false;
            return;
        };
        let Some(index) = self.profile.macros.iter().position(|m| m.id == selected) else {
            self.recording_macro = false;
            return;
        };
        let events = ctx.input(|input| input.events.clone());
        let now = Instant::now();
        for event in events {
            if let egui::Event::Key {
                key,
                pressed,
                repeat,
                ..
            } = event
            {
                if repeat || picker::is_modifier_key(key) || picker::is_super_key(key) {
                    continue;
                }
                let Some(name) = picker::egui_key_name(key) else {
                    continue;
                };
                let reference = self
                    .macro_last_event
                    .or(self.macro_record_started)
                    .unwrap_or(now);
                let delay = now.duration_since(reference).as_millis().min(60_000) as u32;
                let macro_def = &mut self.profile.macros[index];
                macro_def.events.push(MacroEvent {
                    kind: if pressed {
                        EventKind::KeyDown
                    } else {
                        EventKind::KeyUp
                    },
                    key: name.to_owned(),
                    delay_ms: delay,
                });
                self.macro_last_event = Some(now);
            }
        }
    }

    fn render_picker_items(
        &mut self,
        ui: &mut egui::Ui,
        selected: &str,
    ) -> Option<(String, KeyAction)> {
        let lang = self.settings.language;
        let mut result: Option<(String, KeyAction)> = None;
        let query = self.picker_search.trim().to_lowercase();
        let search_active = !query.is_empty();
        let category = self.picker_category;
        let use_mods = category == PickerCategory::System;

        // System category exposes explicit modifier toggles.
        if use_mods {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr!(lang, "Modifiers:"))
                        .size(11.5)
                        .color(MUTED),
                );
                if chip(ui, "Ctrl", self.picker_mods.ctrl).clicked() {
                    self.picker_mods.ctrl = !self.picker_mods.ctrl;
                }
                if chip(ui, "Shift", self.picker_mods.shift).clicked() {
                    self.picker_mods.shift = !self.picker_mods.shift;
                }
                if chip(ui, "Alt", self.picker_mods.alt).clicked() {
                    self.picker_mods.alt = !self.picker_mods.alt;
                }
                if chip(ui, "Super", self.picker_mods.super_key).clicked() {
                    self.picker_mods.super_key = !self.picker_mods.super_key;
                }
            });
            ui.add_space(2.0);
        }

        if search_active {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                let mut matched = 0usize;
                for key in BASIC_KEYS.iter().chain(FUNCTION_KEYS.iter()) {
                    if !key.to_lowercase().contains(&query) {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, key, 58.0, false).clicked() {
                        result = Some((selected.to_owned(), self.action_for_key(key, use_mods)));
                    }
                }
                for (value, label) in NUMPAD_KEYS {
                    if !label.to_lowercase().contains(&query)
                        && !value.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, label, 76.0, false).clicked() {
                        result = Some((selected.to_owned(), self.action_for_key(value, use_mods)));
                    }
                }
                for (label, value) in MULTIMEDIA_KEYS {
                    let shown = tr!(lang, label);
                    if !label.to_lowercase().contains(&query)
                        && !shown.to_lowercase().contains(&query)
                        && !value.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, shown, 128.0, false).clicked() {
                        result = Some((
                            selected.to_owned(),
                            KeyAction::Media {
                                key: (*value).to_owned(),
                            },
                        ));
                    }
                }
                for (label, button) in MOUSE_LABELS {
                    let shown = tr!(lang, label);
                    if !label.to_lowercase().contains(&query)
                        && !shown.to_lowercase().contains(&query)
                        && !button.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, shown, 128.0, false).clicked() {
                        result = Some((
                            selected.to_owned(),
                            KeyAction::Mouse {
                                button: (*button).to_owned(),
                            },
                        ));
                    }
                }
                for macro_def in &self.profile.macros {
                    if !macro_def.name.to_lowercase().contains(&query) {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, &macro_def.name, 140.0, false).clicked() {
                        result = Some((
                            selected.to_owned(),
                            KeyAction::Macro {
                                macro_id: macro_def.id.clone(),
                            },
                        ));
                    }
                }
                let disable_label = tr!(lang, "Disable key");
                if disable_label.to_lowercase().contains(&query) {
                    matched += 1;
                    if tile_button(ui, disable_label, 128.0, false).clicked() {
                        result = Some((selected.to_owned(), KeyAction::Disabled));
                    }
                }
                if matched == 0 {
                    muted_label(ui, tr!(lang, "No search results."));
                }
            });
            return result;
        }

        match category {
            PickerCategory::Basic => {
                egui::Grid::new("picker_basic")
                    .num_columns(12)
                    .spacing([5.0, 5.0])
                    .show(ui, |ui| {
                        for (index, key) in BASIC_KEYS.iter().enumerate() {
                            if tile_button(ui, key, 58.0, false).clicked() {
                                result =
                                    Some((selected.to_owned(), self.action_for_key(key, use_mods)));
                            }
                            if index % 12 == 11 {
                                ui.end_row();
                            }
                        }
                    });
            }
            PickerCategory::Function => {
                egui::Grid::new("picker_function")
                    .num_columns(8)
                    .spacing([5.0, 5.0])
                    .show(ui, |ui| {
                        for (index, key) in FUNCTION_KEYS.iter().enumerate() {
                            if tile_button(ui, key, 62.0, false).clicked() {
                                result =
                                    Some((selected.to_owned(), self.action_for_key(key, use_mods)));
                            }
                            if index % 8 == 7 {
                                ui.end_row();
                            }
                        }
                    });
            }
            PickerCategory::Numpad => {
                ui.horizontal_wrapped(|ui| {
                    for (value, label) in NUMPAD_KEYS {
                        if tile_button(ui, label, 82.0, false).clicked() {
                            result =
                                Some((selected.to_owned(), self.action_for_key(value, use_mods)));
                        }
                    }
                });
            }
            PickerCategory::Multimedia => {
                ui.horizontal_wrapped(|ui| {
                    for (label, value) in MULTIMEDIA_KEYS {
                        if tile_button(ui, tr!(lang, label), 132.0, false).clicked() {
                            result = Some((
                                selected.to_owned(),
                                KeyAction::Media {
                                    key: (*value).to_owned(),
                                },
                            ));
                        }
                    }
                });
            }
            PickerCategory::Mouse => {
                ui.horizontal_wrapped(|ui| {
                    for (label, button) in MOUSE_LABELS {
                        if tile_button(ui, tr!(lang, label), 128.0, false).clicked() {
                            result = Some((
                                selected.to_owned(),
                                KeyAction::Mouse {
                                    button: (*button).to_owned(),
                                },
                            ));
                        }
                    }
                });
            }
            PickerCategory::System => {
                egui::Grid::new("picker_system")
                    .num_columns(12)
                    .spacing([5.0, 5.0])
                    .show(ui, |ui| {
                        for (index, key) in
                            BASIC_KEYS.iter().chain(FUNCTION_KEYS.iter()).enumerate()
                        {
                            if tile_button(ui, key, 58.0, false).clicked() {
                                result =
                                    Some((selected.to_owned(), self.action_for_key(key, true)));
                            }
                            if index % 12 == 11 {
                                ui.end_row();
                            }
                        }
                    });
            }
            PickerCategory::Macros => {
                if self.profile.macros.is_empty() {
                    muted_label(
                        ui,
                        tr!(
                            lang,
                            "No macros saved — create a macro in the editor below."
                        ),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for macro_def in &self.profile.macros {
                            let label =
                                trf!(lang, "{} ({} ev.)", macro_def.name, macro_def.events.len());
                            if tile_button(ui, &label, 150.0, false).clicked() {
                                result = Some((
                                    selected.to_owned(),
                                    KeyAction::Macro {
                                        macro_id: macro_def.id.clone(),
                                    },
                                ));
                            }
                        }
                    });
                }
            }
            PickerCategory::Off => {
                if tile_button(ui, tr!(lang, "Disable key"), 150.0, false).clicked() {
                    result = Some((selected.to_owned(), KeyAction::Disabled));
                }
                muted_label(ui, tr!(lang, "Key will not generate any event."));
            }
        }
        result
    }

    pub fn tab_keys(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "Keys & Macros"),
            tr!(
                lang,
                "Interactive 75% layout with knob and TFT, Base/Fn layers, recording, key list and macro editor."
            ),
        );
        let ctx = ui.ctx().clone();
        self.handle_key_capture(&ctx);
        self.record_macro_events(&ctx);

        let mut clicked_key: Option<&'static str> = None;
        let mut layer_changed = false;
        let mut restore_key = false;
        let mut restore_all = false;

        // ----- Interactive keyboard card -----
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Keyboard layout"));
                ui.separator();
                ui.label(RichText::new(tr!(lang, "Layer:")).size(12.0).color(MUTED));
                if chip(ui, tr!(lang, "Base layer"), self.layer == Layer::Base).clicked()
                    && self.layer != Layer::Base
                {
                    self.layer = Layer::Base;
                    layer_changed = true;
                }
                if chip(ui, tr!(lang, "Fn layer"), self.layer == Layer::Fn).clicked()
                    && self.layer != Layer::Fn
                {
                    self.layer = Layer::Fn;
                    layer_changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, tr!(lang, "Restore whole keyboard")).clicked() {
                        restore_all = true;
                    }
                    let has_selected = self.selected_key.is_some();
                    if ui
                        .add_enabled(
                            has_selected,
                            egui::Button::new(
                                RichText::new(tr!(lang, "Restore default key")).size(13.0),
                            )
                            .fill(KEY_BG)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(7),
                        )
                        .clicked()
                    {
                        restore_key = true;
                    }
                });
            });
            let layer_map = self.profile.keymap.layer(self.layer);
            let changed: BTreeSet<&'static str> = model::key_ids()
                .iter()
                .copied()
                .filter(|key| layer_map.contains_key(*key))
                .collect();
            let mut badges: BTreeMap<&'static str, String> = BTreeMap::new();
            for id in model::key_ids() {
                if let Some(action) = layer_map.get(*id) {
                    let summary = localize_summary(lang, &action.summary(&self.profile.macros));
                    badges.insert(*id, truncate(&summary, 9));
                }
            }
            let colors = BTreeMap::new();
            let selected: BTreeSet<&'static str> = self
                .selected_key
                .as_deref()
                .and_then(model::key_id_static)
                .into_iter()
                .collect();
            ui.add_space(4.0);
            let render = KeyboardRender {
                colors: &colors,
                badges: &badges,
                changed: &changed,
                selected: &selected,
                interactive: true,
                screen_texture: None,
                screen_text: "TFT",
                max_key_height: 34.0,
            };
            let interaction = keyboard::show(ui, &render);
            if let Some(key) = interaction.clicked {
                if key != "tft" {
                    clicked_key = Some(key);
                }
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                muted_label(
                    ui,
                    tr!(
                        lang,
                        "Click a key to edit it. Orange dot = changed mapping."
                    ),
                );
            });
        });

        if layer_changed {
            if let Some(key) = self.selected_key.clone() {
                self.select_key(&key);
            }
        }
        if let Some(key) = clicked_key {
            self.select_key(key);
        }
        if restore_key {
            if let Some(key) = self.selected_key.clone() {
                self.restore_key_default(&key);
            }
        }
        if restore_all {
            self.restore_layer_defaults();
        }

        ui.add_space(10.0);
        let mut pending_assign: Option<(String, KeyAction)> = None;
        let mut stop_recording = false;
        let mut restore_from_panel = false;

        card(ui, |ui| {
            if let Some(selected) = self.selected_key.clone() {
                let current_summary = self
                    .profile
                    .keymap
                    .layer(self.layer)
                    .get(&selected)
                    .map(|action| localize_summary(lang, &action.summary(&self.profile.macros)))
                    .unwrap_or_else(|| tr!(lang, "default key").to_owned());
                ui.horizontal_wrapped(|ui| {
                    section_title(
                        ui,
                        &trf!(lang, "Assignment: {} ({})", key_label(&selected), selected),
                    );
                    badge(ui, tr!(lang, self.layer.label()), ACCENT);
                    badge(ui, &trf!(lang, "Action: {}", current_summary), MUTED);
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if self.recording_key {
                        if primary_button(ui, tr!(lang, "Stop recording")).clicked() {
                            stop_recording = true;
                        }
                        badge(
                            ui,
                            tr!(lang, "Listening for keyboard… press a key or shortcut"),
                            ACCENT,
                        );
                    } else if secondary_button(ui, tr!(lang, "Record key / combo")).clicked() {
                        self.recording_key = true;
                        self.recording_super = false;
                        self.recording_macro = false;
                    }
                    if secondary_button(ui, tr!(lang, "Restore default")).clicked() {
                        restore_from_panel = true;
                    }
                });
                if self.recording_key {
                    muted_label(
                        ui,
                        tr!(
                            lang,
                            "The physical key press or shortcut will be captured, e.g. Ctrl+Shift+S (Esc is also a key)."
                        ),
                    );
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr!(lang, "Key / action list"))
                            .size(13.0)
                            .strong(),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.picker_search)
                            .desired_width(230.0)
                            .hint_text(tr!(lang, "Search for a key or action…")),
                    );
                    if !self.picker_search.is_empty()
                        && ui.small_button(tr!(lang, "Clear")).clicked()
                    {
                        self.picker_search.clear();
                    }
                });
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for category in PickerCategory::ALL {
                        if chip(ui, category.label(lang), self.picker_category == category)
                            .clicked()
                        {
                            self.picker_category = category;
                        }
                    }
                });
                ui.add_space(5.0);
                if let Some(assignment) = self.render_picker_items(ui, &selected) {
                    pending_assign = Some(assignment);
                }
            } else {
                section_title(ui, tr!(lang, "Key assignment"));
                ui.add_space(4.0);
                muted_label(
                    ui,
                    tr!(
                        lang,
                        "Click a key on the layout above to select an action: record a physical key or use the list categories (Basic, Function, Numpad, Multimedia, Mouse, System / Combos, Macros, Disable key)."
                    ),
                );
            }
        });

        if stop_recording {
            self.recording_key = false;
            self.recording_super = false;
            self.set_status(tr!(lang, "Cancel key recording."));
        }
        if restore_from_panel {
            if let Some(key) = self.selected_key.clone() {
                self.restore_key_default(&key);
            }
        }
        if let Some((key, action)) = pending_assign {
            let summary = localize_summary(lang, &action.summary(&self.profile.macros));
            self.assign_action(&key, action);
            self.set_status(trf!(lang, "Assigned {} -> {}", summary, key));
        }

        // ----- Macro editor -----
        ui.add_space(10.0);
        let mut create_macro = false;
        let mut clicked_macro: Option<String> = None;
        let mut delete_macro_id: Option<String> = None;
        let mut duplicate_macro_id: Option<String> = None;
        let mut remove_event: Option<(String, usize)> = None;
        let mut add_event = false;
        let mut save_macros = false;
        let mut send_macro_confirmed = false;
        let mut toggle_macro_recording = false;
        let mut import_macros = false;
        let mut export_macros = false;
        let mut select_macro_key: Option<String> = None;

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Macro editor"));
                if self.recording_macro {
                    badge(ui, tr!(lang, "Recording macro — press keys"), ACCENT);
                }
            });
            muted_label(
                ui,
                tr!(
                    lang,
                    "Event timeline: Key Down / Key Up + delay in ms after the event. Record a sequence or add/edit a key from the list. The confirmed F6 template (26 ms / 0 ms, Once) can be sent to the keyboard."
                ),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!(lang, "New macro:"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_macro_name)
                        .desired_width(160.0)
                        .hint_text(tr!(lang, "macro name")),
                );
                if primary_button(ui, tr!(lang, "+ New")).clicked() {
                    create_macro = true;
                }
                ui.separator();
                ui.label(tr!(lang, "Import/Export:"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.macro_io_path)
                        .desired_width(190.0)
                        .hint_text("~/ak820-macros.json"),
                );
                if secondary_button(ui, tr!(lang, "Import")).clicked() {
                    import_macros = true;
                }
                if secondary_button(ui, tr!(lang, "Export")).clicked() {
                    export_macros = true;
                }
            });
            if let Some(existing) = self.selected_macro.clone() {
                if !self.profile.macros.iter().any(|m| m.id == existing) {
                    self.selected_macro = self.profile.macros.first().map(|m| m.id.clone());
                }
            } else if let Some(first) = self.profile.macros.first() {
                self.selected_macro = Some(first.id.clone());
            }
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(205.0);
                    if self.profile.macros.is_empty() {
                        muted_label(ui, tr!(lang, "No macros. Create the first macro."));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("macro_list")
                        .max_height(230.0)
                        .show(ui, |ui| {
                            for macro_def in &self.profile.macros {
                                let selected =
                                    self.selected_macro.as_deref() == Some(macro_def.id.as_str());
                                let label = trf!(
                                    lang,
                                    "{} ({} ev.)",
                                    trunk_macro_name(&macro_def.name),
                                    macro_def.events.len()
                                );
                                if ui.selectable_label(selected, label).clicked() {
                                    clicked_macro = Some(macro_def.id.clone());
                                }
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    if let Some(selected_id) = self.selected_macro.clone() {
                        if let Some(index) =
                            self.profile.macros.iter().position(|m| m.id == selected_id)
                        {
                            let macro_def = &mut self.profile.macros[index];
                            ui.horizontal_wrapped(|ui| {
                                ui.label(tr!(lang, "Name:"));
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut macro_def.name)
                                            .desired_width(170.0),
                                    )
                                    .changed()
                                {
                                    save_macros = true;
                                }
                                ui.label(tr!(lang, "Mode:"));
                                egui::ComboBox::from_id_salt("macro_mode")
                                    .selected_text(tr!(lang, macro_def.mode.label()))
                                    .show_ui(ui, |ui| {
                                        for mode in [
                                            PlaybackMode::Once,
                                            PlaybackMode::Hold,
                                            PlaybackMode::Loop,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut macro_def.mode,
                                                    mode,
                                                    tr!(lang, mode.label()),
                                                )
                                                .changed()
                                            {
                                                save_macros = true;
                                            }
                                        }
                                    });
                                if self.recording_macro {
                                    if primary_button(ui, tr!(lang, "Stop recording")).clicked() {
                                        toggle_macro_recording = true;
                                    }
                                } else if secondary_button(ui, tr!(lang, "Record macro")).clicked() {
                                    toggle_macro_recording = true;
                                }
                            });
                            ui.add_space(3.0);
                            ui.label(RichText::new(tr!(lang, "Event timeline")).size(12.5).strong());
                            egui::ScrollArea::vertical()
                                .id_salt("macro_events")
                                .max_height(165.0)
                                .show(ui, |ui| {
                                    if macro_def.events.is_empty() {
                                        muted_label(
                                            ui,
                                            tr!(
                                                lang,
                                                "No events — record a macro or add an event below."
                                            ),
                                        );
                                    }
                                    for (event_index, event) in
                                        macro_def.events.iter_mut().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}", event_index + 1))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(MUTED),
                                            );
                                            egui::ComboBox::from_id_salt((
                                                "event_kind",
                                                index,
                                                event_index,
                                            ))
                                            .selected_text(if event.kind == EventKind::KeyDown {
                                                tr!(lang, "KEY DOWN")
                                            } else {
                                                tr!(lang, "KEY UP")
                                            })
                                            .width(92.0)
                                            .show_ui(ui, |ui| {
                                                for kind in
                                                    [EventKind::KeyDown, EventKind::KeyUp]
                                                {
                                                    if ui
                                                        .selectable_value(
                                                            &mut event.kind,
                                                            kind,
                                                            if kind == EventKind::KeyDown {
                                                                tr!(lang, "KEY DOWN")
                                                            } else {
                                                                tr!(lang, "KEY UP")
                                                            },
                                                        )
                                                        .changed()
                                                    {
                                                        save_macros = true;
                                                    }
                                                }
                                            });
                                            egui::ComboBox::from_id_salt((
                                                "event_key",
                                                index,
                                                event_index,
                                            ))
                                            .selected_text(if event.key.is_empty() {
                                                tr!(lang, "key…").to_owned()
                                            } else {
                                                event.key.clone()
                                            })
                                            .width(96.0)
                                            .show_ui(ui, |ui| {
                                                egui::ScrollArea::vertical()
                                                    .id_salt(("event_key_list", index, event_index))
                                                    .max_height(180.0)
                                                    .show(ui, |ui| {
                                                        for key in BASIC_KEYS
                                                            .iter()
                                                            .chain(FUNCTION_KEYS.iter())
                                                        {
                                                            if ui
                                                                .selectable_value(
                                                                    &mut event.key,
                                                                    (*key).to_owned(),
                                                                    *key,
                                                                )
                                                                .changed()
                                                            {
                                                                save_macros = true;
                                                            }
                                                        }
                                                    });
                                            });
                                            ui.label(RichText::new(tr!(lang, "-> delay")).size(11.0).color(MUTED));
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut event.delay_ms)
                                                        .range(0..=60_000)
                                                        .suffix(" ms"),
                                                )
                                                .changed()
                                            {
                                                save_macros = true;
                                            }
                                            if ui.small_button(tr!(lang, "Delete")).clicked() {
                                                remove_event =
                                                    Some((selected_id.clone(), event_index));
                                            }
                                        });
                                    }
                                });
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(tr!(lang, "Add:"));
                                egui::ComboBox::from_id_salt("new_event_kind")
                                    .selected_text(if self.macro_event_kind == EventKind::KeyDown {
                                        tr!(lang, "KEY DOWN")
                                    } else {
                                        tr!(lang, "KEY UP")
                                    })
                                    .width(92.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyDown,
                                            tr!(lang, "KEY DOWN"),
                                        );
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyUp,
                                            tr!(lang, "KEY UP"),
                                        );
                                    });
                                if self.macro_event_key.is_empty() {
                                    self.macro_event_key = "A".to_owned();
                                }
                                egui::ComboBox::from_id_salt("new_event_key")
                                    .selected_text(self.macro_event_key.clone())
                                    .width(96.0)
                                    .show_ui(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("new_event_key_list")
                                            .max_height(180.0)
                                            .show(ui, |ui| {
                                                for key in BASIC_KEYS
                                                    .iter()
                                                    .chain(FUNCTION_KEYS.iter())
                                                {
                                                    ui.selectable_value(
                                                        &mut self.macro_event_key,
                                                        (*key).to_owned(),
                                                        *key,
                                                    );
                                                }
                                            });
                                    });
                                ui.add(
                                    egui::DragValue::new(&mut self.macro_event_delay)
                                        .range(0..=60_000)
                                        .suffix(" ms"),
                                );
                                if secondary_button(ui, tr!(lang, "+ Add")).clicked() {
                                    add_event = true;
                                }
                            });
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                if secondary_button(ui, tr!(lang, "Duplicate macro")).clicked() {
                                    duplicate_macro_id = Some(selected_id.clone());
                                }
                                if secondary_button(ui, tr!(lang, "Delete macro")).clicked() {
                                    delete_macro_id = Some(selected_id.clone());
                                }
                                if primary_button(ui, tr!(lang, "Save macros")).clicked() {
                                    save_macros = true;
                                }
                                if macro_def.matches_confirmed_f6_template()
                                    && primary_button(ui, tr!(lang, "Send macro (F6 template)")).clicked()
                                {
                                    send_macro_confirmed = true;
                                }
                            });
                            if !macro_def.matches_confirmed_f6_template() {
                                muted_label(
                                    ui,
                                    tr!(
                                        lang,
                                        "HID send: confirmed F6 template = KEY DOWN 26 ms + KEY UP 0 ms, Once mode."
                                    ),
                                );
                            }
                        }
                    } else {
                        muted_label(ui, tr!(lang, "Select a macro from the list on the left or create a new one."));
                    }
                });
            });
        });
        let _ = &mut select_macro_key;

        if let Some(id) = clicked_macro {
            self.selected_macro = Some(id);
        }
        if create_macro {
            let id = self.profile.next_macro_id();
            let name = if self.new_macro_name.trim().is_empty() {
                tr!(lang, "Macro").to_owned()
            } else {
                self.new_macro_name.trim().to_owned()
            };
            self.profile.macros.push(Macro::new(id.clone(), name));
            self.selected_macro = Some(id);
            self.new_macro_name = tr!(lang, "New macro").to_owned();
            self.save_profile(tr!(lang, "Macro added"));
        } else if let Some(id) = duplicate_macro_id {
            if let Some(original) = self.profile.macros.iter().find(|m| m.id == id).cloned() {
                let new_id = self.profile.next_macro_id();
                let mut copy = original;
                copy.id = new_id.clone();
                copy.name = trf!(lang, "{} (copy)", copy.name);
                self.profile.macros.push(copy);
                self.selected_macro = Some(new_id);
                self.save_profile(tr!(lang, "Macro duplicated"));
            }
        } else if let Some(id) = delete_macro_id {
            self.profile.macros.retain(|m| m.id != id);
            for layer in [Layer::Base, Layer::Fn] {
                self.profile.keymap.layer_mut(layer).retain(
                    |_, action| !matches!(action, KeyAction::Macro { macro_id } if macro_id == &id),
                );
            }
            if self.selected_macro.as_deref() == Some(id.as_str()) {
                self.selected_macro = self.profile.macros.first().map(|m| m.id.clone());
            }
            self.recording_macro = false;
            self.save_profile(tr!(lang, "Macro deleted"));
        } else if let Some((id, event_index)) = remove_event {
            if let Some(macro_def) = self.profile.macros.iter_mut().find(|m| m.id == id) {
                if event_index < macro_def.events.len() {
                    macro_def.events.remove(event_index);
                }
            }
            self.save_profile(tr!(lang, "Macro event deleted"));
        } else if add_event {
            if self.macro_event_key.trim().is_empty() {
                self.set_error(tr!(lang, "Select a key for the macro event."));
            } else if let Some(id) = self.selected_macro.clone() {
                if let Some(macro_def) = self.profile.macros.iter_mut().find(|m| m.id == id) {
                    macro_def.events.push(MacroEvent {
                        kind: self.macro_event_kind,
                        key: self.macro_event_key.trim().to_owned(),
                        delay_ms: self.macro_event_delay.min(60_000),
                    });
                }
                self.save_profile(tr!(lang, "Macro event added"));
            }
        } else if save_macros {
            self.save_profile(tr!(lang, "Macros saved"));
        }
        if toggle_macro_recording {
            if self.recording_macro {
                self.recording_macro = false;
                self.save_profile(tr!(lang, "Macro recorded"));
                self.set_status(tr!(lang, "Macro recording finished."));
            } else if self.selected_macro.is_some() {
                self.recording_key = false;
                self.recording_super = false;
                self.recording_macro = true;
                self.macro_record_started = Some(Instant::now());
                self.macro_last_event = None;
                self.set_status(tr!(
                    lang,
                    "Recording macro: press keys in the window, then Stop."
                ));
            }
        }
        if send_macro_confirmed {
            let frames = protocol::macro_confirmed_sequence();
            self.send_frames(&frames, tr!(lang, "Macro (confirmed F6 template)"));
        }
        if export_macros {
            let path = expand_path(&self.macro_io_path);
            match serde_json::to_string_pretty(&self.profile.macros) {
                Ok(text) => match std::fs::write(&path, text) {
                    Ok(()) => self.set_status(trf!(lang, "Exported macros: {}", path.display())),
                    Err(error) => {
                        self.set_error(trf!(lang, "Cannot save {}: {}", path.display(), error))
                    }
                },
                Err(error) => self.set_error(trf!(lang, "Macro export error: {}", error)),
            }
        }
        if import_macros {
            let path = expand_path(&self.macro_io_path);
            match std::fs::read_to_string(&path)
                .map_err(|error| trf!(lang, "Cannot read {}: {}", path.display(), error))
                .and_then(|text| {
                    serde_json::from_str::<Vec<Macro>>(&text)
                        .or_else(|_| serde_json::from_str::<Macro>(&text).map(|m| vec![m]))
                        .map_err(|error| trf!(lang, "Invalid macro JSON: {}", error))
                }) {
                Ok(macros) => {
                    let mut imported = 0usize;
                    for mut macro_def in macros {
                        if macro_def.name.trim().is_empty()
                            || macro_def
                                .events
                                .iter()
                                .any(|event| event.key.trim().is_empty() || event.delay_ms > 60_000)
                        {
                            continue;
                        }
                        if self.profile.macros.iter().any(|m| m.id == macro_def.id) {
                            macro_def.id = self.profile.next_macro_id();
                        }
                        self.profile.macros.push(macro_def);
                        imported += 1;
                    }
                    if imported > 0 {
                        self.selected_macro = self.profile.macros.last().map(|m| m.id.clone());
                        self.save_profile(&trf!(lang, "Imported macros ({})", imported));
                    } else {
                        self.set_error(tr!(lang, "No macro was imported (empty or invalid)."));
                    }
                }
                Err(error) => self.set_error(error),
            }
        }
    }
}

fn trunk_macro_name(name: &str) -> String {
    truncate(name, 18)
}
