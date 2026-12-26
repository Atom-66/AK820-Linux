//! "Per-Key RGB" tab: LED-key preview with group selection, click-and-drag
//! painting, eraser, fill-selected, full colour palette with recent colours
//! and the confirmed per-key upload.

use std::collections::BTreeMap;

use eframe::egui::{self, Color32, RichText};

use crate::lighting;
use crate::model;
use crate::protocol;

use super::color_picker::{full_picker, swatch_color};
use super::i18n::{tr, trf};
use super::keyboard::{self, KeyboardRender};
use super::theme::*;
use super::GuiApp;

fn paint_keys() -> Vec<&'static str> {
    model::key_ids()
        .iter()
        .copied()
        .filter(|key| protocol::gui_key_light_index(key).is_some())
        .collect()
}

fn paint_key_count() -> usize {
    model::key_ids()
        .iter()
        .filter(|key| protocol::gui_key_light_index(key).is_some())
        .count()
}

const GROUP_WASD: [&str; 4] = ["w", "a", "s", "d"];
const GROUP_ARROWS: [&str; 4] = ["left", "down", "up", "right"];
const GROUP_NUMBER_ROW: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
const GROUP_FUNCTION: [&str; 12] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
];
const GROUP_MODIFIERS: [&str; 8] = [
    "shiftleft",
    "shiftright",
    "ctrlleft",
    "ctrlright",
    "altleft",
    "altright",
    "win",
    "fn",
];

impl GuiApp {
    fn perkey_select(&mut self, keys: &[&str]) {
        self.perkey_selected = keys.iter().map(|key| (*key).to_owned()).collect();
    }

    fn perkey_apply_color(&mut self, keys: &[String], erase: bool) {
        if erase {
            for key in keys {
                self.profile.per_key_rgb.remove(key);
            }
        } else {
            let hex = lighting::to_hex(self.perkey_color);
            for key in keys {
                if protocol::gui_key_light_index(key).is_some() {
                    self.profile.per_key_rgb.insert(key.clone(), hex.clone());
                }
            }
        }
    }

    fn send_per_key_rgb(&mut self) {
        let lang = self.settings.language;
        let mut assignments: Vec<(u8, protocol::Rgb)> = Vec::new();
        let mut parse_error: Option<String> = None;
        for (key, color) in &self.profile.per_key_rgb {
            let Some(index) = protocol::gui_key_light_index(key) else {
                continue;
            };
            match protocol::Rgb::parse_hex(color) {
                Ok(rgb) => assignments.push((index, rgb)),
                Err(error) => parse_error = Some(format!("{key}: {error}")),
            }
        }
        if let Some(error) = parse_error {
            self.set_error(format!("Per-Key RGB: {error}"));
            return;
        }
        if assignments.is_empty() {
            self.set_error(tr!(lang, "No saved colours — paint some keys first."));
            return;
        }
        match protocol::per_key_rgb_sequence(&assignments) {
            Ok(frames) => {
                self.save_profile(tr!(lang, "Saved per-key RGB"));
                self.send_frames(
                    &frames,
                    &trf!(lang, "Per-Key RGB ({} keys)", assignments.len()),
                );
            }
            Err(error) => self.set_error(format!("Per-Key RGB: {error}")),
        }
    }

    pub fn tab_perkey(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "Per-Key RGB"),
            tr!(
                lang,
                "Per-key colour editor: groups, drag painting, eraser and upload."
            ),
        );
        self.sync_perkey_color_state();

        let mut clicked_group: Option<Vec<&'static str>> = None;
        let mut select_all = false;
        let mut deselect_all = false;
        let mut fill_selected = false;
        let mut clear_all = false;
        let mut save_profile = false;
        let mut send = false;
        let mut painted_key: Option<&'static str> = None;

        let colors: BTreeMap<&'static str, Color32> = model::key_ids()
            .iter()
            .filter_map(|key| {
                self.profile
                    .per_key_rgb
                    .get(*key)
                    .and_then(|hex| lighting::parse_hex(hex))
                    .map(|rgb| (*key, Color32::from_rgb(rgb[0], rgb[1], rgb[2])))
            })
            .collect();
        let badges: BTreeMap<&'static str, String> = BTreeMap::new();
        let changed: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();
        let selected: std::collections::BTreeSet<&'static str> = model::key_ids()
            .iter()
            .copied()
            .filter(|key| self.perkey_selected.contains(*key))
            .collect();

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Keyboard"));
                ui.label(
                    RichText::new(trf!(
                        lang,
                        "Saved: {}/{} LED keys",
                        self.profile.per_key_rgb.len(),
                        paint_key_count()
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
                if self.perkey_eraser {
                    badge(
                        ui,
                        tr!(lang, "Eraser: click a key to turn its LED off"),
                        WARN,
                    );
                }
            });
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
            if let Some(key) = interaction.painted {
                if key != "tft" {
                    painted_key = Some(key);
                }
            }
            ui.add_space(2.0);
            muted_label(
                ui,
                tr!(
                    lang,
                    "Click and drag across keys to paint with the current colour. Selected keys have an orange outline."
                ),
            );
        });

        if let Some(key) = painted_key {
            if protocol::gui_key_light_index(key).is_some() {
                let key = key.to_owned();
                self.perkey_apply_color(std::slice::from_ref(&key), self.perkey_eraser);
            }
        }

        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section_title(ui, tr!(lang, "Group selection and tools"));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr!(lang, "Quick selection"))
                        .size(12.0)
                        .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, tr!(lang, "Select all")).clicked() {
                        select_all = true;
                    }
                    if secondary_button(ui, tr!(lang, "Deselect")).clicked() {
                        deselect_all = true;
                    }
                    if secondary_button(ui, "WASD").clicked() {
                        clicked_group = Some(GROUP_WASD.to_vec());
                    }
                    if secondary_button(ui, tr!(lang, "Arrows")).clicked() {
                        clicked_group = Some(GROUP_ARROWS.to_vec());
                    }
                    if secondary_button(ui, tr!(lang, "Number row")).clicked() {
                        clicked_group = Some(GROUP_NUMBER_ROW.to_vec());
                    }
                    if secondary_button(ui, tr!(lang, "Function row (F1–F12)")).clicked() {
                        clicked_group = Some(GROUP_FUNCTION.to_vec());
                    }
                    if secondary_button(ui, tr!(lang, "Modifiers")).clicked() {
                        clicked_group = Some(GROUP_MODIFIERS.to_vec());
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr!(lang, "Painting tools"))
                        .size(12.0)
                        .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    if chip(ui, tr!(lang, "Eraser (LED off)"), self.perkey_eraser).clicked() {
                        self.perkey_eraser = !self.perkey_eraser;
                    }
                    if primary_button(ui, tr!(lang, "Fill selected")).clicked() {
                        fill_selected = true;
                    }
                    if danger_button(ui, tr!(lang, "Clear all")).clicked() {
                        clear_all = true;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    swatch_color(ui, self.perkey_color, 22.0);
                    ui.label(
                        RichText::new(trf!(
                            lang,
                            "Current colour: {} · selected: {}",
                            self.perkey_hex,
                            self.perkey_selected.len()
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, tr!(lang, "Send to keyboard")).clicked() {
                        send = true;
                    }
                    if secondary_button(ui, tr!(lang, "Save profile")).clicked() {
                        save_profile = true;
                    }
                });
            });

            card(&mut cols[1], |ui| {
                section_title(ui, tr!(lang, "Colour palette"));
                ui.add_space(4.0);
                let changed = full_picker(
                    ui,
                    lang,
                    &mut self.perkey_color,
                    &mut self.perkey_hsv,
                    &mut self.perkey_hex,
                    &mut self.perkey_recent,
                );
                if changed {
                    self.perkey_last_rgb = self.perkey_color;
                }
            });
        });

        if select_all {
            let keys = paint_keys();
            self.perkey_selected = keys.iter().map(|key| (*key).to_owned()).collect();
        }
        if deselect_all {
            self.perkey_selected.clear();
        }
        if let Some(group) = clicked_group {
            self.perkey_select(&group);
        }
        if fill_selected {
            let keys: Vec<String> = self.perkey_selected.iter().cloned().collect();
            if keys.is_empty() {
                self.set_status(tr!(lang, "Select keys (or a group) to fill."));
            } else {
                self.perkey_apply_color(&keys, self.perkey_eraser);
                self.set_status(trf!(
                    lang,
                    "Filled {} keys with {}",
                    keys.len(),
                    self.perkey_hex
                ));
            }
        }
        if clear_all {
            self.profile.per_key_rgb.clear();
            self.perkey_selected.clear();
            self.save_profile(tr!(lang, "Cleared per-key RGB"));
        }
        if save_profile {
            self.save_profile(tr!(lang, "Saved profile"));
        }
        if send {
            self.send_per_key_rgb();
        }
        self.show_dump(ui);
    }
}
