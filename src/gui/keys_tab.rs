//! "Klawisze & Makra" tab: interactive 75% keyboard with changed-key
//! markers, dual key-picker (physical capture + searchable categorised list),
//! Base/Fn layers, per-key/whole-keyboard restore and the macro editor.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use eframe::egui::{self, RichText, Stroke};

use crate::model::{EventKind, KeyAction, Layer, Macro, MacroEvent, PlaybackMode, KEY_ROWS};
use crate::protocol;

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
        let mut result: Option<(String, KeyAction)> = None;
        let query = self.picker_search.trim().to_lowercase();
        let search_active = !query.is_empty();
        let category = self.picker_category;
        let use_mods = category == PickerCategory::System;

        // System category exposes explicit modifier toggles.
        if use_mods {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Modyfikatory:").size(11.5).color(MUTED));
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
                    if !label.to_lowercase().contains(&query)
                        && !value.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, label, 128.0, false).clicked() {
                        result = Some((
                            selected.to_owned(),
                            KeyAction::Media {
                                key: (*value).to_owned(),
                            },
                        ));
                    }
                }
                for (label, button) in MOUSE_LABELS {
                    if !label.to_lowercase().contains(&query)
                        && !button.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    matched += 1;
                    if tile_button(ui, label, 128.0, false).clicked() {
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
                if "wyłącz klawisz".contains(&query) || "wylacz klawisz".contains(&query) {
                    matched += 1;
                    if tile_button(ui, "Wyłącz klawisz", 128.0, false).clicked() {
                        result = Some((selected.to_owned(), KeyAction::Disabled));
                    }
                }
                if matched == 0 {
                    muted_label(ui, "Brak wyników wyszukiwania.");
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
                        if tile_button(ui, label, 132.0, false).clicked() {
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
                        if tile_button(ui, label, 128.0, false).clicked() {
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
                        "Brak zapisanych makr — utwórz makro w edytorze poniżej.",
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for macro_def in &self.profile.macros {
                            let label =
                                format!("{} ({} zd.)", macro_def.name, macro_def.events.len());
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
                if tile_button(ui, "Wyłącz klawisz", 150.0, false).clicked() {
                    result = Some((selected.to_owned(), KeyAction::Disabled));
                }
                muted_label(ui, "Klawisz nie wygeneruje żadnego zdarzenia.");
            }
        }
        result
    }

    pub fn tab_keys(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Klawisze & Makra",
            "Interaktywny układ 75% + knob + TFT, warstwy Base/Fn, nagrywanie i lista klawiszy oraz edytor makr.",
        );
        let ctx = ui.ctx().clone();
        self.handle_key_capture(&ctx);
        self.record_macro_events(&ctx);

        let mut clicked_key: Option<String> = None;
        let mut layer_changed = false;
        let mut restore_key = false;
        let mut restore_all = false;

        // ----- Interactive keyboard card -----
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Układ klawiatury");
                ui.separator();
                ui.label(RichText::new("Warstwa:").size(12.0).color(MUTED));
                if chip(ui, "Warstwa podstawowa", self.layer == Layer::Base).clicked()
                    && self.layer != Layer::Base
                {
                    self.layer = Layer::Base;
                    layer_changed = true;
                }
                if chip(ui, "Warstwa Fn", self.layer == Layer::Fn).clicked()
                    && self.layer != Layer::Fn
                {
                    self.layer = Layer::Fn;
                    layer_changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "Przywróć całą klawiaturę").clicked() {
                        restore_all = true;
                    }
                    let has_selected = self.selected_key.is_some();
                    if ui
                        .add_enabled(
                            has_selected,
                            egui::Button::new(
                                RichText::new("Przywróć domyślny klawisz").size(13.0),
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
            let changed: BTreeSet<String> = layer_map.keys().cloned().collect();
            let mut badges = BTreeMap::new();
            for (key, action) in layer_map {
                badges.insert(
                    key.clone(),
                    truncate(&action.summary(&self.profile.macros), 9),
                );
            }
            let colors = BTreeMap::new();
            let mut selected = BTreeSet::new();
            if let Some(key) = &self.selected_key {
                selected.insert(key.clone());
            }
            ui.add_space(4.0);
            let render = KeyboardRender {
                colors: &colors,
                badges: &badges,
                changed: &changed,
                selected: &selected,
                interactive: true,
                screen_texture: None,
                screen_text: "TFT",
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
                    "Kliknij klawisz, aby edytować. Pomarańczowa kropka = zmienione mapowanie.",
                );
                pending_hid_badge(ui);
            });
        });

        if layer_changed {
            if let Some(key) = self.selected_key.clone() {
                self.select_key(&key);
            }
        }
        if let Some(key) = clicked_key {
            self.select_key(&key);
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
                    .map(|action| action.summary(&self.profile.macros))
                    .unwrap_or_else(|| "domyślny klawisz".to_owned());
                ui.horizontal_wrapped(|ui| {
                    section_title(
                        ui,
                        &format!("Przypisanie: {} ({})", key_label(&selected), selected),
                    );
                    badge(ui, self.layer.label(), ACCENT);
                    badge(ui, &format!("Akcja: {current_summary}"), MUTED);
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if self.recording_key {
                        if primary_button(ui, "Zatrzymaj nagrywanie").clicked() {
                            stop_recording = true;
                        }
                        badge(ui, "Słucham klawiatury… naciśnij klawisz lub skrót", ACCENT);
                    } else if secondary_button(ui, "Nagraj klawisz / kombinację").clicked() {
                        self.recording_key = true;
                        self.recording_super = false;
                        self.recording_macro = false;
                    }
                    if secondary_button(ui, "Przywróć domyślny").clicked() {
                        restore_from_panel = true;
                    }
                });
                if self.recording_key {
                    muted_label(
                        ui,
                        "Przechwycone zostanie fizyczne wciśnięcie klawisza lub skrótu, np. Ctrl+Shift+S (Esc też jest klawiszem).",
                    );
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Lista klawiszy / akcji").size(13.0).strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.picker_search)
                            .desired_width(230.0)
                            .hint_text("Szukaj klawisza lub akcji…"),
                    );
                    if !self.picker_search.is_empty() && ui.small_button("Wyczyść").clicked() {
                        self.picker_search.clear();
                    }
                });
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for category in PickerCategory::ALL {
                        if chip(ui, category.label(), self.picker_category == category).clicked() {
                            self.picker_category = category;
                        }
                    }
                });
                ui.add_space(5.0);
                if let Some(assignment) = self.render_picker_items(ui, &selected) {
                    pending_assign = Some(assignment);
                }
            } else {
                section_title(ui, "Przypisanie klawisza");
                ui.add_space(4.0);
                muted_label(
                    ui,
                    "Kliknij klawisz na układzie powyżej, aby wybrać akcję: nagraj fizyczny klawisz lub skorzystaj z kategorii listy (Podstawowe, Funkcyjne, Numpad, Multimedia, Mysz, Systemowe / Kombinacje, Makra, Wyłącz klawisz).",
                );
            }
        });

        if stop_recording {
            self.recording_key = false;
            self.recording_super = false;
            self.set_status("Anulowano nagrywanie klawisza.");
        }
        if restore_from_panel {
            if let Some(key) = self.selected_key.clone() {
                self.restore_key_default(&key);
            }
        }
        if let Some((key, action)) = pending_assign {
            let summary = action.summary(&self.profile.macros);
            self.assign_action(&key, action);
            self.set_status(format!("Przypisano {summary} -> {key}"));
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
                section_title(ui, "Edytor makr");
                pending_hid_badge(ui);
                if self.recording_macro {
                    badge(ui, "Nagrywanie makra — naciśnij klawisze", ACCENT);
                }
            });
            muted_label(
                ui,
                "Oś zdarzeń: Key Down / Key Up + opóźnienie w ms po zdarzeniu. Możesz nagrać sekwencję lub dodać/edytować klawisz z listy. Potwierdzony szablon F6 (26 ms / 0 ms, Once) można wysłać do klawiatury.",
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Nowe makro:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_macro_name)
                        .desired_width(160.0)
                        .hint_text("nazwa makra"),
                );
                if primary_button(ui, "+ Nowe").clicked() {
                    create_macro = true;
                }
                ui.separator();
                ui.label("Import/Eksport:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.macro_io_path)
                        .desired_width(190.0)
                        .hint_text("~/ak820-macros.json"),
                );
                if secondary_button(ui, "Import").clicked() {
                    import_macros = true;
                }
                if secondary_button(ui, "Eksport").clicked() {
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
                        muted_label(ui, "Brak makr. Utwórz pierwsze makro.");
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("macro_list")
                        .max_height(230.0)
                        .show(ui, |ui| {
                            for macro_def in &self.profile.macros {
                                let selected =
                                    self.selected_macro.as_deref() == Some(macro_def.id.as_str());
                                let label = format!(
                                    "{} ({} zd.)",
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
                                ui.label("Nazwa:");
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut macro_def.name)
                                            .desired_width(170.0),
                                    )
                                    .changed()
                                {
                                    save_macros = true;
                                }
                                ui.label("Tryb:");
                                egui::ComboBox::from_id_salt("macro_mode")
                                    .selected_text(macro_def.mode.label())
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
                                                    mode.label(),
                                                )
                                                .changed()
                                            {
                                                save_macros = true;
                                            }
                                        }
                                    });
                                if self.recording_macro {
                                    if primary_button(ui, "Stop nagrywania").clicked() {
                                        toggle_macro_recording = true;
                                    }
                                } else if secondary_button(ui, "Nagraj makro").clicked() {
                                    toggle_macro_recording = true;
                                }
                            });
                            ui.add_space(3.0);
                            ui.label(RichText::new("Oś zdarzeń").size(12.5).strong());
                            egui::ScrollArea::vertical()
                                .id_salt("macro_events")
                                .max_height(165.0)
                                .show(ui, |ui| {
                                    if macro_def.events.is_empty() {
                                        muted_label(
                                            ui,
                                            "Brak zdarzeń — nagraj makro lub dodaj zdarzenie poniżej.",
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
                                                "KEY DOWN"
                                            } else {
                                                "KEY UP"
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
                                                                "KEY DOWN"
                                                            } else {
                                                                "KEY UP"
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
                                                "klawisz…".to_owned()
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
                                            ui.label(RichText::new("-> delay").size(11.0).color(MUTED));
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
                                            if ui.small_button("Usuń").clicked() {
                                                remove_event =
                                                    Some((selected_id.clone(), event_index));
                                            }
                                        });
                                    }
                                });
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Dodaj:");
                                egui::ComboBox::from_id_salt("new_event_kind")
                                    .selected_text(if self.macro_event_kind == EventKind::KeyDown {
                                        "KEY DOWN"
                                    } else {
                                        "KEY UP"
                                    })
                                    .width(92.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyDown,
                                            "KEY DOWN",
                                        );
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyUp,
                                            "KEY UP",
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
                                if secondary_button(ui, "+ Dodaj").clicked() {
                                    add_event = true;
                                }
                            });
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                if secondary_button(ui, "Duplikuj makro").clicked() {
                                    duplicate_macro_id = Some(selected_id.clone());
                                }
                                if secondary_button(ui, "Usuń makro").clicked() {
                                    delete_macro_id = Some(selected_id.clone());
                                }
                                if primary_button(ui, "Zapisz makra").clicked() {
                                    save_macros = true;
                                }
                                if macro_def.matches_confirmed_f6_template()
                                    && primary_button(ui, "Wyślij makro (szablon F6)").clicked()
                                {
                                    send_macro_confirmed = true;
                                }
                            });
                            if !macro_def.matches_confirmed_f6_template() {
                                muted_label(
                                    ui,
                                    "Wysyłka HID: potwierdzony szablon F6 = KEY DOWN 26 ms + KEY UP 0 ms, tryb Once.",
                                );
                            }
                        }
                    } else {
                        muted_label(ui, "Wybierz makro z listy po lewej lub utwórz nowe.");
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
                "Makro".to_owned()
            } else {
                self.new_macro_name.trim().to_owned()
            };
            self.profile.macros.push(Macro::new(id.clone(), name));
            self.selected_macro = Some(id);
            self.new_macro_name = "Nowe makro".to_owned();
            self.save_profile("Dodano makro");
        } else if let Some(id) = duplicate_macro_id {
            if let Some(original) = self.profile.macros.iter().find(|m| m.id == id).cloned() {
                let new_id = self.profile.next_macro_id();
                let mut copy = original;
                copy.id = new_id.clone();
                copy.name = format!("{} (kopia)", copy.name);
                self.profile.macros.push(copy);
                self.selected_macro = Some(new_id);
                self.save_profile("Zduplikowano makro");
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
            self.save_profile("Usunięto makro");
        } else if let Some((id, event_index)) = remove_event {
            if let Some(macro_def) = self.profile.macros.iter_mut().find(|m| m.id == id) {
                if event_index < macro_def.events.len() {
                    macro_def.events.remove(event_index);
                }
            }
            self.save_profile("Usunięto zdarzenie makra");
        } else if add_event {
            if self.macro_event_key.trim().is_empty() {
                self.set_error("Wybierz klawisz dla zdarzenia makra.");
            } else if let Some(id) = self.selected_macro.clone() {
                if let Some(macro_def) = self.profile.macros.iter_mut().find(|m| m.id == id) {
                    macro_def.events.push(MacroEvent {
                        kind: self.macro_event_kind,
                        key: self.macro_event_key.trim().to_owned(),
                        delay_ms: self.macro_event_delay.min(60_000),
                    });
                }
                self.save_profile("Dodano zdarzenie makra");
            }
        } else if save_macros {
            self.save_profile("Zapisano makra");
        }
        if toggle_macro_recording {
            if self.recording_macro {
                self.recording_macro = false;
                self.save_profile("Nagrano makro");
                self.set_status("Zakończono nagrywanie makra.");
            } else if self.selected_macro.is_some() {
                self.recording_key = false;
                self.recording_super = false;
                self.recording_macro = true;
                self.macro_record_started = Some(Instant::now());
                self.macro_last_event = None;
                self.set_status("Nagrywanie makra: naciśnij klawisze w oknie, potem Stop.");
            }
        }
        if send_macro_confirmed {
            let frames = protocol::macro_confirmed_sequence();
            self.send_frames(&frames, "Makro (potwierdzony szablon F6)");
        }
        if export_macros {
            let path = expand_path(&self.macro_io_path);
            match serde_json::to_string_pretty(&self.profile.macros) {
                Ok(text) => match std::fs::write(&path, text) {
                    Ok(()) => self.set_status(format!("Wyeksportowano makra: {}", path.display())),
                    Err(error) => {
                        self.set_error(format!("Nie można zapisać {}: {error}", path.display()))
                    }
                },
                Err(error) => self.set_error(format!("Błąd eksportu makr: {error}")),
            }
        }
        if import_macros {
            let path = expand_path(&self.macro_io_path);
            match std::fs::read_to_string(&path)
                .map_err(|error| format!("Nie można odczytać {}: {error}", path.display()))
                .and_then(|text| {
                    serde_json::from_str::<Vec<Macro>>(&text)
                        .or_else(|_| serde_json::from_str::<Macro>(&text).map(|m| vec![m]))
                        .map_err(|error| format!("Nieprawidłowy JSON makr: {error}"))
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
                        self.save_profile(&format!("Zaimportowano makra ({imported})"));
                    } else {
                        self.set_error(
                            "Nie zaimportowano żadnego makra (puste lub nieprawidłowe).",
                        );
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
