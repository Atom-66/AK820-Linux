//! Tab bodies for the AK820-Linux GUI.

use std::collections::BTreeMap;
use std::time::Instant;

use eframe::egui::{self, Color32, RichText};

use crate::autostart;
use crate::device;
use crate::lighting;
use crate::model::{
    self, EventKind, KeyAction, Layer, Macro, MacroEvent, PlaybackMode, KEY_ROWS, MEDIA_KEYS,
    MODIFIER_NAMES, MOUSE_BUTTONS,
};
use crate::protocol::{self, DateTime, LIGHT_MODES};
use crate::settings::KeyboardLanguage;
use crate::update::InstallOutcome;

use super::keyboard::{self, KeyboardRender};
use super::theme::*;
use super::{GuiApp, KmKind, Tab, APP_VERSION};

fn key_label(id: &str) -> String {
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

impl GuiApp {
    pub(super) fn tab_heading(&self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.label(RichText::new(title).size(22.0).strong().color(TEXT));
        muted_label(ui, subtitle);
        ui.add_space(10.0);
    }

    pub(super) fn show_dump(&self, ui: &mut egui::Ui) {
        if let Some(dump) = &self.last_dump {
            ui.add_space(6.0);
            ui.collapsing("Ramki (dry-run)", |ui| {
                egui::ScrollArea::both()
                    .max_height(160.0)
                    .show(ui, |ui| ui.monospace(dump));
            });
        }
    }

    pub fn tab_overview(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Przegląd",
            "Ajazz AK820 Pro — szybki status, akcje i synchronizacja zegara TFT.",
        );
        let connected = !self.interfaces.is_empty();
        let selected_profile = self.settings.active_profile.clone();
        let mut choose_profile: Option<String> = None;
        let mut apply_lighting = false;

        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section_title(ui, "Urządzenie");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ajazz AK820 Pro").size(16.0).strong());
                    status_pill(
                        ui,
                        if connected {
                            "Połączono"
                        } else {
                            "Nie wykryto"
                        },
                        connected,
                    );
                });
                ui.add_space(4.0);
                ui.label(format!("Aktywny profil: {}", self.settings.active_profile));
                ui.label(format!(
                    "Slot TFT: {} · klawiszy: {}",
                    self.profile.config.tft.slot,
                    model::all_key_ids().len()
                ));
                ui.label(format!(
                    "Interfejsy HID: {} · wybrany: {}",
                    self.interfaces.len(),
                    self.selected_device_path.as_deref().unwrap_or("auto")
                ));
                if !connected {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Podłącz klawiaturę kablem USB lub odbiornikiem 2.4 GHz.")
                            .size(12.0)
                            .color(MUTED),
                    );
                }
            });

            card(&mut cols[1], |ui| {
                section_title(ui, "Szybkie akcje");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Synchronizuj czas teraz").clicked() {
                        self.sync_time_now();
                    }
                    if secondary_button(ui, "Odśwież").clicked() {
                        self.refresh_devices();
                        self.refresh_units();
                        self.set_status("Odświeżono urządzenia i usługi.");
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Profil:");
                    egui::ComboBox::from_id_salt("quick_profile")
                        .selected_text(selected_profile.clone())
                        .show_ui(ui, |ui| {
                            for name in &self.profiles {
                                if ui
                                    .selectable_label(*name == selected_profile, name)
                                    .clicked()
                                {
                                    choose_profile = Some(name.clone());
                                }
                            }
                        });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Jasność RGB").size(12.5));
                    modern_slider_u8(ui, &mut self.profile.config.brightness, 0..=5, 170.0);
                    slider_value(ui, format!("{}/5", self.profile.config.brightness));
                });
                ui.horizontal(|ui| {
                    ui.label("Tryb RGB:");
                    let current =
                        protocol::light_mode_name(self.profile.config.rgb_mode).unwrap_or("?");
                    egui::ComboBox::from_id_salt("quick_mode")
                        .selected_text(format!("{:02} — {current}", self.profile.config.rgb_mode))
                        .show_ui(ui, |ui| {
                            for (id, name) in LIGHT_MODES.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.profile.config.rgb_mode,
                                    id as u8,
                                    format!("{id:02} — {name}"),
                                );
                            }
                        });
                    if secondary_button(ui, "Zastosuj").clicked() {
                        apply_lighting = true;
                    }
                });
            });
        });

        if let Some(name) = choose_profile {
            self.switch_profile(&name);
        }
        if apply_lighting {
            self.apply_lighting();
        }

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Synchronizacja zegara");
                let ok = self.timer.is_enabled() && self.timer.is_active();
                status_pill(
                    ui,
                    &format!(
                        "ak820-sync.timer: {}",
                        if ok {
                            "aktywny"
                        } else if !self.timer.is_enabled() {
                            "wyłączony"
                        } else {
                            "nieaktywny"
                        }
                    ),
                    ok,
                );
            });
            ui.add_space(4.0);
            ui.label(format!(
                "Timer: active={} · enabled={} · service={}",
                self.timer.active, self.timer.enabled, self.service.active
            ));
            ui.label(
                RichText::new(
                    "Synchronizacja: przy uruchomieniu (timer oneshot 5 s po starcie sesji) i po \
                     podłączeniu klawiatury (udev). Po ustawieniu zegar w klawiaturze sam odlicza \
                     czas — bez stałego procesu w tle.",
                )
                .size(12.0)
                .color(MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Synchronizuj czas teraz").clicked() {
                    self.sync_time_now();
                }
                if secondary_button(ui, "Włącz timer").clicked() {
                    self.enable_timer();
                }
                if secondary_button(ui, "Wyłącz timer").clicked() {
                    self.disable_timer();
                }
                if secondary_button(ui, "Odśwież status").clicked() {
                    self.refresh_units();
                    self.set_status("Odświeżono status usług systemd --user.");
                }
            });
        });
        ui.add_space(8.0);
        self.show_dump(ui);

        ui.add_space(8.0);
        let mut go_tab: Option<Tab> = None;
        card(ui, |ui| {
            section_title(ui, "Skróty");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (tab, description) in [
                    (Tab::Lighting, "Podgląd RGB na żywo"),
                    (Tab::Tft, "Podgląd GIF 1:1"),
                    (Tab::Keys, "Keymap i makra"),
                    (Tab::Settings, "Autostart i tray"),
                    (Tab::Diagnostics, "HID i systemd"),
                    (Tab::About, "Aktualizacje"),
                ] {
                    let label = format!("{} — {}", tab.label(), description);
                    if secondary_button(ui, &label).clicked() {
                        go_tab = Some(tab);
                    }
                }
            });
        });
        if let Some(tab) = go_tab {
            self.tab = tab;
        }
    }

    pub fn tab_lighting(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Podświetlenie",
            "Podgląd na żywo — efekty, kolor, jasność, kierunek (Lighting Direction) i per-key RGB.",
        );
        let ctx = ui.ctx().clone();
        let config = &self.profile.config;
        let mode = config.rgb_mode;
        let color_mode = config.rgb_color_mode;
        let brightness = config.brightness;
        let speed = config.speed;
        let direction = config.direction;
        let base = lighting::parse_hex(&config.rgb_color).unwrap_or([255, 128, 0]);
        let t = ctx.input(|input| input.time) as f32;
        let ids = model::all_key_ids();
        let total = ids.len();
        let positions = model::key_positions();
        let reactive = lighting::is_reactive_mode(mode);
        let pulse = if reactive {
            let restart = match self.preview_pulse_started {
                None => true,
                Some(started) => started.elapsed().as_secs_f32() > 1.6,
            };
            if restart {
                self.preview_pulse_started = Some(Instant::now());
            }
            let age = self
                .preview_pulse_started
                .map(|started| started.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            Some(lighting::PreviewPulse {
                origin_x: self.preview_pulse_origin.0,
                origin_y: self.preview_pulse_origin.1,
                age,
            })
        } else {
            self.preview_pulse_started = None;
            None
        };
        let mut colors = BTreeMap::new();
        for (index, id) in ids.iter().enumerate() {
            let raw = if let Some(over) = self
                .profile
                .per_key_rgb
                .get(*id)
                .and_then(|color| lighting::parse_hex(color))
            {
                over
            } else {
                let (x, y) = positions.get(*id).copied().unwrap_or((0.5, 0.5));
                lighting::preview_color_xy_pulse(
                    mode, base, color_mode, brightness, speed, direction, t, x, y, index, total,
                    pulse,
                )
            };
            let shown = if self.settings.preview_corrected {
                self.settings.rgb_correction.apply(raw)
            } else {
                raw
            };
            colors.insert(
                (*id).to_owned(),
                Color32::from_rgb(shown[0], shown[1], shown[2]),
            );
        }
        // Static mode (1) must stay motionless; reactive modes animate their
        // auto-demo pulse from the middle key.
        let animated = mode != 0 && mode != 1;
        if animated {
            ctx.request_repaint_after(std::time::Duration::from_millis(45));
        }
        let now = DateTime::now_local();
        let clock_text = format!("{:02}:{:02}", now.hour, now.minute);
        let empty_badges = BTreeMap::new();
        let interactive = self.paint_per_key || reactive;
        let render = KeyboardRender {
            colors: &colors,
            badges: &empty_badges,
            selected: None,
            interactive,
            screen_texture: None,
            screen_text: &clock_text,
        };
        let clicked = keyboard::show(ui, &render);
        if let Some(clicked) = clicked {
            if clicked != "tft" {
                if self.paint_per_key {
                    if let Some(rgb) = lighting::parse_hex(&self.profile.config.rgb_color) {
                        self.profile
                            .per_key_rgb
                            .insert(clicked.clone(), lighting::to_hex(rgb));
                        self.save_profile(&format!("Zapisano kolor per-key: {clicked}"));
                    }
                }
                if reactive {
                    if let Some((x, y)) = positions.get(clicked.as_str()).copied() {
                        self.preview_pulse_origin = (x, y);
                        self.preview_pulse_started = Some(Instant::now());
                        ctx.request_repaint();
                    }
                }
            }
        }
        let direction_text = match protocol::direction_arrow(mode, direction) {
            Some(protocol::DirectionArrow::Left) => "< lewo".to_owned(),
            Some(protocol::DirectionArrow::Right) => "> prawo".to_owned(),
            Some(protocol::DirectionArrow::Up) => "^ góra".to_owned(),
            Some(protocol::DirectionArrow::Down) => "v dół".to_owned(),
            None => "— (tryb bez kierunku)".to_owned(),
        };
        ui.horizontal_wrapped(|ui| {
            muted_label(
                ui,
                &format!(
                    "Podgląd: tryb {:02} ({}), jasność {}/5, prędkość {}/5, kierunek {} · {}",
                    mode,
                    lighting::mode_name(mode),
                    brightness,
                    speed,
                    direction_text,
                    if self.settings.preview_corrected {
                        "skorygowany (white balance + gamma)"
                    } else {
                        "surowy"
                    }
                ),
            );
            if reactive {
                muted_label(
                    ui,
                    "• tryb reaktywny: kliknij dowolny klawisz na podglądzie (auto-demo: G/H)",
                );
            }
        });
        ui.add_space(8.0);

        let mut apply = false;
        let mut save_only = false;
        card(ui, |ui| {
            section_title(ui, "Ustawienia podświetlenia");
            ui.add_space(5.0);
            egui::Grid::new("lighting_settings_grid")
                .num_columns(4)
                .spacing([12.0, 7.0])
                .show(ui, |ui| {
                    ui.label("Efekt:");
                    let mode_before = self.profile.config.rgb_mode;
                    let current =
                        protocol::light_mode_name(self.profile.config.rgb_mode).unwrap_or("?");
                    egui::ComboBox::from_id_salt("rgb_mode")
                        .selected_text(format!("{:02} — {current}", self.profile.config.rgb_mode))
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in LIGHT_MODES.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.profile.config.rgb_mode,
                                    id as u8,
                                    format!("{id:02} — {name}"),
                                );
                            }
                        });
                    if self.profile.config.rgb_mode != mode_before {
                        let mode = self.profile.config.rgb_mode;
                        if protocol::light_mode_supports_direction(mode) {
                            let direction = self.profile.config.direction;
                            let valid = if protocol::light_mode_direction_is_vertical(mode) {
                                matches!(direction, 0x02 | 0x03)
                            } else {
                                matches!(direction, 0x00 | 0x01)
                            };
                            if !valid {
                                self.profile.config.direction = protocol::default_direction(mode);
                            }
                        }
                        if !lighting::is_reactive_mode(mode) {
                            self.preview_pulse_started = None;
                        }
                    }
                    ui.label("Kolor:");
                    ui.horizontal(|ui| {
                        let parsed = self.profile.config.rgb().unwrap_or(protocol::Rgb {
                            r: 255,
                            g: 128,
                            b: 0,
                        });
                        let mut srgb = [parsed.r, parsed.g, parsed.b];
                        if ui.color_edit_button_srgb(&mut srgb).changed() {
                            self.profile.config.rgb_color =
                                format!("#{:02x}{:02x}{:02x}", srgb[0], srgb[1], srgb[2]);
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.profile.config.rgb_color)
                                .desired_width(92.0)
                                .hint_text("#RRGGBB"),
                        );
                        if self.profile.config.rgb().is_err() {
                            ui.colored_label(ERROR, "nieprawidłowy HEX");
                        }
                    });
                    ui.end_row();

                    ui.label("Tryb koloru:");
                    egui::ComboBox::from_id_salt("rgb_color_mode")
                        .selected_text(if self.profile.config.rgb_color_mode == 0 {
                            "Jednolity kolor"
                        } else {
                            "Tęcza (rainbow)"
                        })
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.profile.config.rgb_color_mode,
                                0,
                                "Jednolity kolor",
                            );
                            ui.selectable_value(
                                &mut self.profile.config.rgb_color_mode,
                                1,
                                "Tęcza (rainbow)",
                            );
                        });
                    ui.label("Szybkie kolory:");
                    ui.horizontal(|ui| {
                        let selected_hex =
                            self.profile.config.rgb_color.trim().to_ascii_lowercase();
                        for (label, hex) in [
                            ("Pomarańcz", "#ff7a00"),
                            ("Czerwień", "#ff3030"),
                            ("Zieleń", "#22c55e"),
                            ("Błękit", "#2f81f7"),
                            ("Fiolet", "#a855f7"),
                            ("Biel", "#ffffff"),
                        ] {
                            if color_swatch(ui, hex, label, selected_hex == hex).clicked() {
                                self.profile.config.rgb_color = hex.to_owned();
                            }
                        }
                    });
                    ui.end_row();
                });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            egui::Grid::new("lighting_sliders_grid")
                .num_columns(3)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Jasność (0–5):");
                    modern_slider_u8(ui, &mut self.profile.config.brightness, 0..=5, 220.0);
                    slider_value(ui, format!("{}/5", self.profile.config.brightness));
                    ui.end_row();

                    ui.label("Prędkość efektu (0–5):");
                    modern_slider_u8(ui, &mut self.profile.config.speed, 0..=5, 220.0);
                    slider_value(ui, format!("{}/5", self.profile.config.speed));
                    ui.end_row();

                    let mode = self.profile.config.rgb_mode;
                    if protocol::light_mode_supports_direction(mode) {
                        ui.label("Lighting Direction:");
                        ui.horizontal(|ui| {
                            let current_arrow =
                                protocol::direction_arrow(mode, self.profile.config.direction);
                            let arrows: [(protocol::DirectionArrow, &str); 2] =
                                if protocol::light_mode_direction_is_vertical(mode) {
                                    [
                                        (protocol::DirectionArrow::Up, "^ góra"),
                                        (protocol::DirectionArrow::Down, "v dół"),
                                    ]
                                } else {
                                    [
                                        (protocol::DirectionArrow::Left, "< lewo"),
                                        (protocol::DirectionArrow::Right, "> prawo"),
                                    ]
                                };
                            for (arrow, label) in arrows {
                                let selected = current_arrow == Some(arrow);
                                if ui.selectable_label(selected, label).clicked() {
                                    if let Some(byte) = protocol::direction_value(mode, arrow) {
                                        self.profile.config.direction = byte;
                                    }
                                }
                            }
                        });
                        slider_value(ui, format!("0x{:02x}", self.profile.config.direction));
                        ui.end_row();
                    } else {
                        ui.label("Lighting Direction:");
                        muted_label(ui, "— tryb nie obsługuje kierunku");
                        ui.label("");
                        ui.end_row();
                    }
                });
            ui.add_space(4.0);
            muted_label(
                ui,
                "Kolejność efektów 0–19 jak w oryginale. Kierunek: tryby 10 scrolling (^/v: \
                 0x02/0x03), 11 rolling, 12 rotating, 16 flowing, 18 tilt (</>: 0x01/0x00).",
            );
            muted_label(
                ui,
                "Podgląd strict: single = wybrany kolor, rainbow = paleta wielokolorowa; \
                 static (01) nieruchomy także w rainbow (kolumny statyczne lewo->prawo).",
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Zastosuj i zapisz").clicked() {
                    apply = true;
                }
                if secondary_button(ui, "Zapisz sam profil").clicked() {
                    save_only = true;
                }
            });
        });
        if apply {
            self.apply_lighting();
        } else if save_only {
            self.save_profile("Zapisano profil");
        }

        ui.add_space(12.0);
        let mut settings_changed = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Korekcja podglądu (white balance + gamma)");
                if self.settings.preview_corrected {
                    badge(ui, "Podgląd skorygowany", ACCENT);
                } else {
                    badge(ui, "Podgląd surowy", MUTED);
                }
            });
            muted_label(
                ui,
                "Symulacja koloru pod diody SMD AK820 Pro — nie zmienia ramek HID, tylko podgląd.",
            );
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut self.settings.preview_corrected,
                    "Pokaż podgląd skorygowany (odznaczone = surowy)",
                )
                .changed()
            {
                settings_changed = true;
            }
            let enabled = self.settings.preview_corrected;
            ui.add_enabled_ui(enabled, |ui| {
                let corr = &mut self.settings.rgb_correction;
                egui::Grid::new("preview_correction_grid")
                    .num_columns(3)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Kanał R (gain):");
                        if modern_slider_f32(ui, &mut corr.r_gain, 0.2..=2.5, 0.01, 220.0).changed()
                        {
                            settings_changed = true;
                        }
                        slider_value(ui, format!("{:.2}", corr.r_gain));
                        ui.end_row();

                        ui.label("Kanał G (gain):");
                        if modern_slider_f32(ui, &mut corr.g_gain, 0.2..=2.5, 0.01, 220.0).changed()
                        {
                            settings_changed = true;
                        }
                        slider_value(ui, format!("{:.2}", corr.g_gain));
                        ui.end_row();

                        ui.label("Kanał B (gain):");
                        if modern_slider_f32(ui, &mut corr.b_gain, 0.2..=2.5, 0.01, 220.0).changed()
                        {
                            settings_changed = true;
                        }
                        slider_value(ui, format!("{:.2}", corr.b_gain));
                        ui.end_row();

                        ui.label("Gamma:");
                        if modern_slider_f32(ui, &mut corr.gamma, 0.3..=3.0, 0.01, 220.0).changed()
                        {
                            settings_changed = true;
                        }
                        slider_value(ui, format!("{:.2}", corr.gamma));
                        ui.end_row();
                    });
            });
            if secondary_button(ui, "Reset korekcji").clicked() {
                self.settings.rgb_correction = lighting::RgbCorrection::default();
                self.settings.preview_corrected = false;
                settings_changed = true;
            }
        });
        if settings_changed {
            self.save_settings();
        }

        ui.add_space(12.0);
        let mut clear_per_key = false;
        let mut save_per_key = false;
        let mut send_per_key = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Per-Key RGB");
                badge(ui, "HID potwierdzony (0x20 -> 8x64 B -> 0x02)", OK);
            });
            muted_label(
                ui,
                "Potwierdzone kodowanie: 8 bloków × 64 B (512 B), 128 rekordów \
                 [light_index, R, G, B] w kolejności LED z rgb-keyboard.xml; kanały \
                 0..=254 (0xFF w aplikacji zapisuje się jako 0xFE). Kolory zapisują się \
                 też lokalnie w profilu.",
            );
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(
                        &mut self.paint_per_key,
                        "Tryb malowania: kliknij klawisz na podglądzie, aby nadać mu bieżący kolor",
                    )
                    .changed()
                {
                    // Nothing to persist; toggling mode only affects interaction.
                }
                if secondary_button(ui, "Wyczyść per-key").clicked() {
                    clear_per_key = true;
                }
                if secondary_button(ui, "Zapisz profil").clicked() {
                    save_per_key = true;
                }
                if primary_button(ui, "Wyślij per-key RGB").clicked() {
                    send_per_key = true;
                }
            });
            ui.label(format!(
                "Zapisane kolory per-key: {} / {}",
                self.profile.per_key_rgb.len(),
                model::all_key_ids().len()
            ));
        });
        if clear_per_key {
            self.profile.per_key_rgb.clear();
            self.save_profile("Wyczyszczono per-key RGB");
        } else if save_per_key {
            self.save_profile("Zapisano profil");
        }
        if send_per_key {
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
                self.set_error(format!("Per-key RGB: {error}"));
            } else {
                match protocol::per_key_rgb_sequence(&assignments) {
                    Ok(frames) => self.send_frames(
                        &frames,
                        &format!("Per-key RGB ({} klawiszy)", assignments.len()),
                    ),
                    Err(error) => self.set_error(format!("Per-key RGB: {error}")),
                }
            }
        }
        self.show_dump(ui);
    }

    pub fn tab_keys(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Klawisze & Makra",
            "Interaktywny układ 75% + knob + TFT, warstwy Base/Fn, makra i przypisania (lokalnie).",
        );
        let mut badges = BTreeMap::new();
        for (key, action) in self.profile.keymap.layer(self.layer) {
            badges.insert(
                key.clone(),
                truncate(&action.summary(&self.profile.macros), 11),
            );
        }
        let colors = BTreeMap::new();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Mapowanie klawiszy");
                pending_hid_badge(ui);
                ui.separator();
                ui.label("Warstwa:");
                ui.selectable_value(&mut self.layer, Layer::Base, "Base");
                ui.selectable_value(&mut self.layer, Layer::Fn, "Fn");
            });
            muted_label(
                ui,
                "Kliknij klawisz, aby przypisać inny klawisz, kombinację modyfikatorów, akcję \
                 multimedialną, przycisk myszy, wyłączenie lub makro. Zapis 0x18 -> 0x11 \
                 (payload[8]=0x09) -> 8×64 B -> AA55 -> 0x02 -> 0xF0 jest potwierdzony dla \
                 przypisania makra do F6; pozostałe mapowania zapisują się w profilu.",
            );
            ui.add_space(6.0);
            let render = KeyboardRender {
                colors: &colors,
                badges: &badges,
                selected: self.selected_key.as_deref(),
                interactive: true,
                screen_texture: None,
                screen_text: "",
            };
            let clicked = keyboard::show(ui, &render);
            if let Some(clicked) = clicked {
                self.select_key(&clicked);
            }
        });

        if let Some(selected) = self.selected_key.clone() {
            ui.add_space(10.0);
            let mut save_mapping = false;
            let mut remove_mapping = false;
            let mut send_keymap_confirmed = false;
            let keymap_template_ready = selected == "f6"
                && self.layer == Layer::Base
                && matches!(
                    self.profile.keymap.layer(self.layer).get(&selected),
                    Some(KeyAction::Macro { macro_id })
                        if self
                            .profile
                            .macros
                            .iter()
                            .any(|m| &m.id == macro_id && m.matches_confirmed_f6_template())
                );
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    section_title(
                        ui,
                        &format!("Edycja klawisza: {} ({})", key_label(&selected), selected),
                    );
                    badge(ui, self.layer.label(), ACCENT);
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Akcja:");
                    egui::ComboBox::from_id_salt("km_kind")
                        .selected_text(match self.km_kind {
                            KmKind::Key => "Klawisz",
                            KmKind::Combo => "Kombinacja",
                            KmKind::Media => "Skrót multimedialny",
                            KmKind::Mouse => "Przycisk myszy",
                            KmKind::Disabled => "Wyłącz klawisz",
                            KmKind::Macro => "Makro",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.km_kind, KmKind::Key, "Klawisz");
                            ui.selectable_value(
                                &mut self.km_kind,
                                KmKind::Combo,
                                "Kombinacja (Ctrl/Shift/Alt/Super)",
                            );
                            ui.selectable_value(
                                &mut self.km_kind,
                                KmKind::Media,
                                "Skrót multimedialny",
                            );
                            ui.selectable_value(&mut self.km_kind, KmKind::Mouse, "Przycisk myszy");
                            ui.selectable_value(
                                &mut self.km_kind,
                                KmKind::Disabled,
                                "Wyłącz klawisz",
                            );
                            ui.selectable_value(&mut self.km_kind, KmKind::Macro, "Makro");
                        });
                });
                ui.add_space(4.0);
                match self.km_kind {
                    KmKind::Key => {
                        ui.horizontal(|ui| {
                            ui.label("Docelowy klawisz:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.km_key)
                                    .desired_width(200.0)
                                    .hint_text("np. Esc / A / Space"),
                            );
                        });
                    }
                    KmKind::Combo => {
                        ui.horizontal(|ui| {
                            ui.label("Modyfikatory:");
                            for (index, name) in MODIFIER_NAMES.iter().enumerate() {
                                ui.checkbox(&mut self.km_mods[index], *name);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Klawisz:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.km_key)
                                    .desired_width(200.0)
                                    .hint_text("np. C / Tab"),
                            );
                        });
                    }
                    KmKind::Media => {
                        ui.horizontal(|ui| {
                            ui.label("Akcja multimedialna:");
                            egui::ComboBox::from_id_salt("km_media")
                                .selected_text(self.km_media.clone())
                                .show_ui(ui, |ui| {
                                    for key in MEDIA_KEYS {
                                        ui.selectable_value(
                                            &mut self.km_media,
                                            key.to_owned(),
                                            key,
                                        );
                                    }
                                });
                        });
                    }
                    KmKind::Mouse => {
                        ui.horizontal(|ui| {
                            ui.label("Przycisk myszy:");
                            egui::ComboBox::from_id_salt("km_mouse")
                                .selected_text(self.km_mouse.clone())
                                .show_ui(ui, |ui| {
                                    for button in MOUSE_BUTTONS {
                                        ui.selectable_value(
                                            &mut self.km_mouse,
                                            button.to_owned(),
                                            button,
                                        );
                                    }
                                });
                        });
                    }
                    KmKind::Disabled => {
                        muted_label(ui, "Klawisz będzie nieaktywny (brak zdarzenia).");
                    }
                    KmKind::Macro => {
                        ui.horizontal(|ui| {
                            ui.label("Makro:");
                            if self.profile.macros.is_empty() {
                                ui.label("Najpierw utwórz makro w sekcji poniżej.");
                            } else {
                                let current = self
                                    .profile
                                    .macros
                                    .iter()
                                    .find(|m| m.id == self.km_macro_id)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| "wybierz…".to_owned());
                                egui::ComboBox::from_id_salt("km_macro")
                                    .selected_text(current)
                                    .show_ui(ui, |ui| {
                                        for macro_def in &self.profile.macros {
                                            ui.selectable_value(
                                                &mut self.km_macro_id,
                                                macro_def.id.clone(),
                                                &macro_def.name,
                                            );
                                        }
                                    });
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Zapisz mapowanie").clicked() {
                        save_mapping = true;
                    }
                    if secondary_button(ui, "Usuń mapowanie").clicked() {
                        remove_mapping = true;
                    }
                    if keymap_template_ready {
                        if primary_button(ui, "Wyślij do klawiatury (szablon F6)").clicked() {
                            send_keymap_confirmed = true;
                        }
                        muted_label(ui, "potwierdzona transakcja 0x18 -> 0x11 … 0xF0");
                    } else {
                        muted_label(ui, "Zapis lokalny (bez wysyłania ramek).");
                    }
                });
            });
            if save_mapping {
                let action = match self.km_kind {
                    KmKind::Key => {
                        let key = self.km_key.trim().to_owned();
                        if key.is_empty() {
                            Err("Podaj nazwę docelowego klawisza.".to_owned())
                        } else {
                            Ok(KeyAction::Key { key })
                        }
                    }
                    KmKind::Combo => {
                        let modifiers: Vec<String> = MODIFIER_NAMES
                            .iter()
                            .enumerate()
                            .filter(|(index, _)| self.km_mods[*index])
                            .map(|(_, name)| (*name).to_owned())
                            .collect();
                        let key = self.km_key.trim().to_owned();
                        if modifiers.is_empty() || key.is_empty() {
                            Err("Kombinacja wymaga modyfikatora i klawisza.".to_owned())
                        } else {
                            Ok(KeyAction::Combo { modifiers, key })
                        }
                    }
                    KmKind::Media => Ok(KeyAction::Media {
                        key: self.km_media.clone(),
                    }),
                    KmKind::Mouse => Ok(KeyAction::Mouse {
                        button: self.km_mouse.clone(),
                    }),
                    KmKind::Disabled => Ok(KeyAction::Disabled),
                    KmKind::Macro => {
                        if self.km_macro_id.trim().is_empty() {
                            Err("Wybierz makro.".to_owned())
                        } else {
                            Ok(KeyAction::Macro {
                                macro_id: self.km_macro_id.clone(),
                            })
                        }
                    }
                };
                match action {
                    Ok(action) => {
                        self.profile
                            .keymap
                            .layer_mut(self.layer)
                            .insert(selected.clone(), action);
                        self.save_profile("Zapisano mapowanie");
                    }
                    Err(error) => self.set_error(error),
                }
            } else if remove_mapping {
                self.profile.keymap.layer_mut(self.layer).remove(&selected);
                self.save_profile("Usunięto mapowanie");
            }
            if send_keymap_confirmed {
                let frames = protocol::keymap_confirmed_sequence();
                self.send_frames(&frames, "Keymap (potwierdzony szablon: makro F6)");
            }
        } else {
            ui.add_space(8.0);
            muted_label(
                ui,
                "Kliknij klawisz na układzie powyżej, aby edytować mapowanie.",
            );
        }

        ui.add_space(12.0);
        let mut create_macro = false;
        let mut clicked_macro: Option<String> = None;
        let mut delete_macro_id: Option<String> = None;
        let mut duplicate_macro_id: Option<String> = None;
        let mut remove_event: Option<(String, usize)> = None;
        let mut add_event = false;
        let mut save_macros = false;
        let mut send_macro_confirmed = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Makra");
                pending_hid_badge(ui);
            });
            muted_label(
                ui,
                "Sekwencje zdarzeń (key down / key up) z opóźnieniami i trybem odtwarzania. \
                 Potwierdzony szablon: F6 key down 26 ms + F6 key up 0 ms, tryb Once \
                 (transakcja 0x19 -> 0x15 -> dane -> AA55 -> 0x02). Pozostałe makra zapisują się \
                 w profilu JSON do czasu potwierdzenia ich kodowania.",
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Nowe makro:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_macro_name)
                        .desired_width(180.0)
                        .hint_text("nazwa makra"),
                );
                if primary_button(ui, "+ Utwórz makro").clicked() {
                    create_macro = true;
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
                    ui.set_width(180.0);
                    if self.profile.macros.is_empty() {
                        muted_label(ui, "Brak makr. Utwórz pierwsze makro.");
                    }
                    for macro_def in &self.profile.macros {
                        let selected =
                            self.selected_macro.as_deref() == Some(macro_def.id.as_str());
                        let label = format!("{} ({} zd.)", macro_def.name, macro_def.events.len());
                        if ui.selectable_label(selected, label).clicked() {
                            clicked_macro = Some(macro_def.id.clone());
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    if let Some(selected_id) = self.selected_macro.clone() {
                        if let Some(index) =
                            self.profile.macros.iter().position(|m| m.id == selected_id)
                        {
                            let macro_def = &mut self.profile.macros[index];
                            ui.horizontal(|ui| {
                                ui.label("Nazwa:");
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut macro_def.name)
                                            .desired_width(180.0),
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
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new("Sekwencja zdarzeń:").strong());
                            egui::ScrollArea::vertical()
                                .id_salt("macro_events")
                                .max_height(180.0)
                                .show(ui, |ui| {
                                    for (event_index, event) in
                                        macro_def.events.iter_mut().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}.", event_index + 1));
                                            egui::ComboBox::from_id_salt((
                                                "event_kind",
                                                index,
                                                event_index,
                                            ))
                                            .selected_text(event.kind.label())
                                            .width(90.0)
                                            .show_ui(
                                                ui,
                                                |ui| {
                                                    for kind in
                                                        [EventKind::KeyDown, EventKind::KeyUp]
                                                    {
                                                        if ui
                                                            .selectable_value(
                                                                &mut event.kind,
                                                                kind,
                                                                kind.label(),
                                                            )
                                                            .changed()
                                                        {
                                                            save_macros = true;
                                                        }
                                                    }
                                                },
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut event.key)
                                                        .desired_width(110.0)
                                                        .hint_text("klawisz"),
                                                )
                                                .changed()
                                            {
                                                save_macros = true;
                                            }
                                            ui.label("opóźn.");
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut event.delay_ms)
                                                        .range(0..=5000)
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
                            ui.horizontal(|ui| {
                                ui.label("Dodaj zdarzenie:");
                                egui::ComboBox::from_id_salt("new_event_kind")
                                    .selected_text(self.macro_event_kind.label())
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyDown,
                                            "key down",
                                        );
                                        ui.selectable_value(
                                            &mut self.macro_event_kind,
                                            EventKind::KeyUp,
                                            "key up",
                                        );
                                    });
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.macro_event_key)
                                        .desired_width(110.0)
                                        .hint_text("np. A / Ctrl"),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut self.macro_event_delay)
                                        .range(0..=5000)
                                        .suffix(" ms"),
                                );
                                if secondary_button(ui, "+ Dodaj").clicked() {
                                    add_event = true;
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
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
                                    "Wysyłka HID dostępna tylko dla potwierdzonego szablonu F6 \
                                     (key down 26 ms + key up 0 ms, Once).",
                                );
                            }
                        }
                    } else {
                        muted_label(ui, "Wybierz makro z listy po lewej.");
                    }
                });
            });
        });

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
                self.set_error("Podaj klawisz dla zdarzenia makra.");
            } else if let Some(id) = self.selected_macro.clone() {
                if let Some(macro_def) = self.profile.macros.iter_mut().find(|m| m.id == id) {
                    macro_def.events.push(MacroEvent {
                        kind: self.macro_event_kind,
                        key: self.macro_event_key.trim().to_owned(),
                        delay_ms: self.macro_event_delay.min(60_000),
                    });
                }
                self.macro_event_key.clear();
                self.save_profile("Dodano zdarzenie makra");
            }
        } else if save_macros {
            self.save_profile("Zapisano makra");
        }
        if send_macro_confirmed {
            let frames = protocol::macro_confirmed_sequence();
            self.send_frames(&frames, "Makro (potwierdzony szablon F6)");
        }
    }

    pub fn tab_settings(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Ustawienia",
            "Profile, autostart z systemem, zasobnik systemowy oraz lokalne ustawienia sprzętowe.",
        );

        let mut add_profile = false;
        let mut switch_to: Option<String> = None;
        let mut export_json = false;
        let mut export_toml = false;
        let mut import_json = false;
        let mut import_toml = false;
        let mut settings_changed = false;
        let mut autostart_changed = false;
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section_title(ui, "Profile");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("Aktywny: {}", self.settings.active_profile));
                    for name in self.profiles.clone() {
                        let active = name == self.settings.active_profile;
                        if ui.selectable_label(active, &name).clicked() && !active {
                            switch_to = Some(name);
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Nowy profil:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_profile_name)
                            .desired_width(130.0)
                            .hint_text("np. Gaming"),
                    );
                    if primary_button(ui, "Dodaj (kopia)").clicked() {
                        add_profile = true;
                    }
                });
                ui.add_space(4.0);
                ui.label("Import/eksport:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.io_path)
                        .desired_width(ui.available_width())
                        .hint_text("/ścieżka/do/profilu.json lub .toml"),
                );
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, "Eksport JSON").clicked() {
                        export_json = true;
                    }
                    if secondary_button(ui, "Eksport TOML").clicked() {
                        export_toml = true;
                    }
                    if secondary_button(ui, "Import JSON").clicked() {
                        import_json = true;
                    }
                    if secondary_button(ui, "Import TOML").clicked() {
                        import_toml = true;
                    }
                });
                ui.collapsing("Podgląd config.toml", |ui| {
                    match self.profile.config.to_toml() {
                        Ok(text) => {
                            egui::ScrollArea::vertical()
                                .max_height(110.0)
                                .show(ui, |ui| ui.monospace(text));
                        }
                        Err(error) => {
                            ui.colored_label(ERROR, format!("Profil niepoprawny: {error}"));
                        }
                    }
                });
            });
            card(&mut cols[1], |ui| {
                section_title(ui, "Autostart i zasobnik systemowy");
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Plik autostartu: {}",
                            autostart::desktop_file_path(&autostart::config_home()).display()
                        ))
                        .size(10.5)
                        .color(MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
                if ui
                    .checkbox(
                        &mut self.settings.autostart_enabled,
                        "Uruchamiaj AK820-Linux z systemem (autostart)",
                    )
                    .changed()
                {
                    settings_changed = true;
                    autostart_changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.start_minimized,
                        "Uruchamiaj zminimalizowane do zasobnika (--minimized)",
                    )
                    .changed()
                {
                    settings_changed = true;
                    if self.settings.autostart_enabled {
                        autostart_changed = true;
                    }
                }
                if ui
                    .checkbox(
                        &mut self.settings.close_to_tray,
                        "Chowaj do zasobnika po zamknięciu okna (X); wyjście: tray lub Ctrl+Q",
                    )
                    .changed()
                {
                    settings_changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.sync_clock_on_start,
                        "Automatyczna synchronizacja zegara TFT przy starcie aplikacji",
                    )
                    .changed()
                {
                    settings_changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.autostart_sync_clock,
                        "Synchronizacja zegara przy logowaniu (autostart + start aplikacji)",
                    )
                    .changed()
                {
                    settings_changed = true;
                }
                muted_label(
                    ui,
                    "Zasobnik: StatusNotifierItem (ksni); Otwórz / profil / Synchronizuj / Zakończ.",
                );
            });
        });
        if add_profile {
            self.add_profile();
        }
        if let Some(name) = switch_to {
            self.switch_profile(&name);
        }
        let io_path = self.io_path.clone();
        if export_json {
            self.export_profile_json(&io_path);
        } else if export_toml {
            self.export_profile_toml(&io_path);
        } else if import_json {
            self.import_profile_json(&io_path);
        } else if import_toml {
            self.import_profile_toml(&io_path);
        }
        if settings_changed {
            self.save_settings();
        }
        if autostart_changed {
            self.apply_autostart();
        }

        ui.add_space(8.0);
        let mut hw_changed = false;
        let mut reset_hw = false;
        let mut send_win_lock: Option<bool> = None;
        let mut send_power_settings = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Ustawienia sprzętowe");
                badge(ui, "Win lock + Sleep + Key Response: HID potwierdzony", OK);
            });
            muted_label(
                ui,
                "Win lock: 0x18->0x17->0x02; Sleep/Key Response: 0x18->0x17->data->0x02 \
                 (payload[6]=Sleep, payload[8]=Key Response). Backlight/polling lokalne.",
            );
            ui.add_space(4.0);
            egui::Grid::new("hw_settings")
                .num_columns(2)
                .spacing([14.0, 3.0])
                .show(ui, |ui| {
                    ui.label("Język interfejsu aplikacji:");
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.settings.language == KeyboardLanguage::English,
                                "English",
                            )
                            .clicked()
                        {
                            self.settings.language = KeyboardLanguage::English;
                            hw_changed = true;
                        }
                        if ui
                            .selectable_label(
                                self.settings.language == KeyboardLanguage::Chinese,
                                "中文",
                            )
                            .clicked()
                        {
                            self.settings.language = KeyboardLanguage::Chinese;
                            hw_changed = true;
                        }
                        muted_label(ui, "tylko UI aplikacji — 0 ramek HID (potwierdzone)");
                    });
                    ui.end_row();

                    ui.label("Blokada klawisza Win:");
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut self.settings.win_lock, "Zablokowany")
                            .changed()
                        {
                            hw_changed = true;
                            send_win_lock = Some(self.settings.win_lock);
                        }
                        muted_label(ui, "0x18 -> 0x17 -> 0x02 (potwierdzone)");
                    });
                    ui.end_row();

                    ui.label("Czas uśpienia (Sleep Time):");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("sleep_time_option")
                            .selected_text(match self.settings.sleep_time_option {
                                protocol::SLEEP_OPTION_OFF => "No Sleep",
                                protocol::SLEEP_OPTION_1_MIN => "1 min",
                                protocol::SLEEP_OPTION_5_MIN => "5 min",
                                protocol::SLEEP_OPTION_30_MIN => "30 min",
                                _ => "5 min",
                            })
                            .show_ui(ui, |ui| {
                                for (value, label) in [
                                    (protocol::SLEEP_OPTION_OFF, "No Sleep"),
                                    (protocol::SLEEP_OPTION_1_MIN, "1 min"),
                                    (protocol::SLEEP_OPTION_5_MIN, "5 min"),
                                    (protocol::SLEEP_OPTION_30_MIN, "30 min"),
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.sleep_time_option,
                                            value,
                                            label,
                                        )
                                        .changed()
                                    {
                                        hw_changed = true;
                                    }
                                }
                            });
                        muted_label(ui, "potwierdzone 1 min (0x01) / 5 min (0x02)");
                    });
                    ui.end_row();

                    ui.label("Key Response Time / Debounce:");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("key_response_level")
                            .selected_text(format!("{} Level", self.settings.key_response_level))
                            .show_ui(ui, |ui| {
                                for level in protocol::KEY_RESPONSE_MIN..=protocol::KEY_RESPONSE_MAX
                                {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.key_response_level,
                                            level,
                                            format!("{level} Level"),
                                        )
                                        .changed()
                                    {
                                        hw_changed = true;
                                    }
                                }
                            });
                        if primary_button(ui, "Wyślij Sleep + Key Response").clicked() {
                            send_power_settings = true;
                        }
                    });
                    ui.end_row();

                    ui.label("Wyłączenie podświetlenia (min):");
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.settings.backlight_timeout_min)
                                    .range(0..=1440)
                                    .suffix(" min"),
                            )
                            .changed()
                        {
                            hw_changed = true;
                        }
                        muted_label(ui, "lokalnie — brak ramki");
                    });
                    ui.end_row();

                    ui.label("Polling rate:");
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.settings.polling_rate_hz)
                                    .range(125..=8000)
                                    .suffix(" Hz"),
                            )
                            .changed()
                        {
                            hw_changed = true;
                        }
                        muted_label(ui, "lokalnie — brak ustawienia w aplikacji Ajazz");
                    });
                    ui.end_row();
                });
            ui.add_space(4.0);
            if secondary_button(ui, "Przywróć ustawienia fabryczne (lokalnie)").clicked() {
                reset_hw = true;
            }
        });
        if reset_hw {
            let defaults = crate::settings::AppSettings::default();
            self.settings.language = defaults.language;
            self.settings.win_lock = defaults.win_lock;
            self.settings.sleep_time_option = defaults.sleep_time_option;
            self.settings.key_response_level = defaults.key_response_level;
            self.settings.sleep_timeout_min = defaults.sleep_timeout_min;
            self.settings.backlight_timeout_min = defaults.backlight_timeout_min;
            self.settings.polling_rate_hz = defaults.polling_rate_hz;
            self.settings.debounce_ms = defaults.debounce_ms;
            hw_changed = true;
            self.set_status("Przywrócono lokalne ustawienia fabryczne.");
        }
        if hw_changed {
            self.save_settings();
        }
        if let Some(enabled) = send_win_lock {
            let frames = protocol::win_lock_sequence(enabled);
            self.send_frames(
                &frames,
                if enabled {
                    "Blokada klawisza Win: włączona"
                } else {
                    "Blokada klawisza Win: wyłączona"
                },
            );
        }
        if send_power_settings {
            let frames = protocol::power_settings_sequence(
                self.settings.sleep_time_option,
                self.settings.key_response_level,
            );
            self.send_frames(
                &frames,
                &format!(
                    "Sleep Time {} + Key Response {} Level",
                    match self.settings.sleep_time_option {
                        protocol::SLEEP_OPTION_OFF => "No Sleep",
                        protocol::SLEEP_OPTION_1_MIN => "1 min",
                        protocol::SLEEP_OPTION_5_MIN => "5 min",
                        protocol::SLEEP_OPTION_30_MIN => "30 min",
                        _ => "5 min",
                    },
                    self.settings.key_response_level
                ),
            );
        }

        ui.add_space(8.0);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Aplikacja");
                if ui
                    .checkbox(
                        &mut self.dry_run,
                        "Dry-run — buduj i pokazuj ramki, nic nie wysyłaj",
                    )
                    .changed()
                {
                    self.set_status(if self.dry_run {
                        "Dry-run włączony: ramki będą tylko wyświetlane w Diagnostyce."
                    } else {
                        "Dry-run wyłączony: ramki będą wysyłane do klawiatury."
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Zapisz konfigurację").clicked() {
                    self.save_config_only();
                }
                if secondary_button(ui, "Zastosuj teraz").clicked() {
                    self.apply_profile();
                }
                ui.label(
                    RichText::new(format!(
                        "Profil: {} · Ustawienia: {}",
                        self.config_path.display(),
                        crate::settings::AppSettings::path_in(&self.config_dir).display()
                    ))
                    .size(10.5)
                    .color(MUTED),
                );
            });
        });
        self.show_dump(ui);
    }

    pub fn tab_diagnostics(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Diagnostyka",
            "Techniczne tabele HID, status usług systemd --user oraz podgląd ramek.",
        );
        let mut refresh = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Interfejsy HID (/dev/hidraw*)");
                if secondary_button(ui, "Odśwież urządzenia").clicked() {
                    refresh = true;
                }
            });
            ui.add_space(4.0);
            if self.interfaces.is_empty() {
                ui.colored_label(
                    ERROR,
                    "Nie wykryto urządzenia Ajazz AK820 Pro (VID 0c45, PID 8009/800a/fdfd).",
                );
                muted_label(ui, "Sprawdź połączenie USB/odbiornik oraz regułę udev.");
            } else {
                let auto_selected =
                    device::select_control(&self.interfaces).map(|iface| iface.path.clone());
                let mut clicked_path: Option<String> = None;
                egui::Grid::new("device_grid")
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Wybór");
                        ui.strong("Ścieżka");
                        ui.strong("VID:PID");
                        ui.strong("Interfejs");
                        ui.strong("Usage page/usage");
                        ui.strong("Produkt");
                        ui.end_row();
                        for iface in &self.interfaces {
                            let path = iface.path_display();
                            let selected =
                                self.selected_device_path.as_deref() == Some(path.as_str());
                            if ui.radio(selected, "").clicked() {
                                clicked_path = Some(path.clone());
                            }
                            ui.monospace(&path);
                            ui.monospace(format!(
                                "{:04x}:{:04x}",
                                iface.vendor_id, iface.product_id
                            ));
                            ui.monospace(format!("iface {}", iface.interface));
                            ui.monospace(format!(
                                "0x{:04x}/0x{:04x}",
                                iface.usage_page, iface.usage
                            ));
                            ui.horizontal(|ui| {
                                ui.label(iface.product.as_deref().unwrap_or("-"));
                                if auto_selected.as_deref() == Some(iface.path.as_c_str()) {
                                    badge(ui, "auto", OK);
                                }
                            });
                            ui.end_row();
                        }
                    });
                if let Some(path) = clicked_path {
                    self.set_device_selected(path);
                }
                muted_label(
                    ui,
                    "Domyślnie wybierana jest kolekcja kontrolna (0xFF13 -> 0xFF68 -> vendor). \
                     Ręczny wybór jest używany przy wysyłaniu ramek.",
                );
            }
        });
        if refresh {
            self.refresh_devices();
            self.refresh_units();
            self.set_status("Odświeżono urządzenia HID i usługi systemd.");
        }

        ui.add_space(12.0);
        let mut do_refresh_units = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Usługi systemd --user");
                if secondary_button(ui, "Odśwież status").clicked() {
                    do_refresh_units = true;
                }
            });
            ui.add_space(4.0);
            egui::Grid::new("units_grid")
                .num_columns(3)
                .striped(true)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Jednostka");
                    ui.strong("Stan (raw)");
                    ui.strong("Podsumowanie");
                    ui.end_row();
                    ui.monospace("ak820-sync.timer");
                    ui.monospace(format!("{} / {}", self.timer.active, self.timer.enabled));
                    ui.horizontal(|ui| {
                        if self.timer.is_enabled() && self.timer.is_active() {
                            badge(ui, "aktywny", OK);
                        } else {
                            badge(ui, "nieaktywny", WARN);
                        }
                    });
                    ui.end_row();
                    ui.monospace("ak820-sync.service");
                    ui.monospace(format!(
                        "{} / {}",
                        self.service.active, self.service.enabled
                    ));
                    ui.label(format!("active={}", self.service.active));
                    ui.end_row();
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Synchronizuj czas teraz").clicked() {
                    self.sync_time_now();
                }
                if secondary_button(ui, "Włącz timer (enable --now)").clicked() {
                    self.enable_timer();
                }
                if secondary_button(ui, "Wyłącz timer (disable --now)").clicked() {
                    self.disable_timer();
                }
            });
            muted_label(
                ui,
                "Synchronizacja: przy uruchomieniu (jednorazowy timer oneshot 5 s po starcie sesji) \
                 i po podłączeniu klawiatury (udev). Zegar w klawiaturze sam odlicza czas — bez \
                 stałego procesu w tle (ak820-sync.timer).",
            );
        });
        if do_refresh_units {
            self.refresh_units();
            self.set_status("Odświeżono status usług systemd --user.");
        }

        ui.add_space(12.0);
        card(ui, |ui| {
            section_title(ui, "Ramki i testy");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, "Podejrzyj ramki synchronizacji czasu (dry-run)").clicked()
                {
                    let frames = protocol::time_sequence(
                        self.profile.config.tft.slot,
                        DateTime::now_local(),
                    );
                    self.last_dump = Some(crate::apply::frame_dump(&frames));
                    self.set_status(format!(
                        "Podgląd ramek synchronizacji czasu: {} ramek (nic nie wysłano).",
                        frames.len()
                    ));
                }
                if secondary_button(ui, "Odśwież urządzenia").clicked() {
                    self.refresh_devices();
                    self.set_status("Odświeżono urządzenia HID.");
                }
            });
            muted_label(
                ui,
                if self.dry_run {
                    "Dry-run jest WŁĄCZONY (Ustawienia): wysyłka ramek jest wyłączona."
                } else {
                    "Dry-run jest wyłączony (Ustawienia); przyciski synchronizacji wysyłają ramki."
                },
            );
            self.show_dump(ui);
        });
    }

    pub fn tab_about(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "O aplikacji / Aktualizacje",
            "AK820-Linux — natywna aplikacja Linux dla Ajazz AK820 Pro.",
        );
        card(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(texture) = &self.icon_texture {
                    ui.add(
                        egui::Image::new((texture.id(), egui::vec2(64.0, 64.0)))
                            .maintain_aspect_ratio(true),
                    );
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("AK820-Linux").size(21.0).strong());
                    ui.label(format!("Wersja {APP_VERSION} · GPL-3.0-or-later"));
                    ui.label(
                        RichText::new(
                            "Sterowanie podświetleniem RGB, ekranikiem TFT, klawiaturą, \
                             makrami, profilem systemd i aktualizacjami. Logo w oryginalnych kolorach.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.hyperlink_to(
                    "GitHub: Atom-66/AK820-Linux",
                    "https://github.com/Atom-66/AK820-Linux",
                );
                ui.separator();
                ui.hyperlink_to("Strona: ak820.atomicmc.pl", "https://ak820.atomicmc.pl");
                ui.separator();
                ui.hyperlink_to(
                    "PROTOCOL.md",
                    "https://github.com/Atom-66/AK820-Linux/blob/main/PROTOCOL.md",
                );
            });
        });

        ui.add_space(12.0);
        let ctx = ui.ctx().clone();
        let mut auto_changed = false;
        let mut check_now = false;
        let mut install_now = false;
        let mut restart_now = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Aktualizacje (GitHub Releases)");
                if self.settings.updates_auto_check {
                    badge(ui, "auto co 6 h", OK);
                } else {
                    badge(ui, "auto wyłączone", MUTED);
                }
            });
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut self.settings.updates_auto_check,
                    "Automatycznie sprawdzaj aktualizacje w tle",
                )
                .changed()
            {
                auto_changed = true;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, "Sprawdź teraz").clicked() {
                    check_now = true;
                }
                if self.update.checking {
                    ui.spinner();
                    ui.label("Sprawdzanie…");
                }
                if self.update.installing {
                    ui.spinner();
                    ui.label("Instalowanie…");
                }
                ui.label(format!("Obecna wersja: v{APP_VERSION}"));
            });
            ui.add_space(4.0);
            if !self.update.status.is_empty() {
                ui.label(&self.update.status);
            }
            let method = self
                .update
                .check
                .as_ref()
                .map(|check| check.install_method.label())
                .unwrap_or_else(|| crate::update::detect_install_method().label());
            ui.label(
                RichText::new(format!("Wykryta metoda instalacji: {method}"))
                    .size(11.0)
                    .color(MUTED),
            );
            if let Some(error) = &self.update.error {
                ui.colored_label(ERROR, error);
            }
            if let Some(check) = &self.update.check {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&check.release.name).strong());
                    ui.label(format!("v{}", check.latest));
                    if !check.release.published_at.is_empty() {
                        ui.label(
                            RichText::new(&check.release.published_at)
                                .size(11.0)
                                .color(MUTED),
                        );
                    }
                });
                if !check.release.notes.is_empty() {
                    ui.add_space(4.0);
                    let notes = crate::update::plain_release_notes(&check.release.notes);
                    egui::ScrollArea::vertical()
                        .id_salt("release_notes")
                        .max_height(230.0)
                        .show(ui, |ui| {
                            for line in notes.lines() {
                                ui.label(RichText::new(line).size(12.0));
                            }
                        });
                }
                if let Some(asset) = &check.asset {
                    ui.label(
                        RichText::new(format!("Paczka: {}", asset.name))
                            .size(11.5)
                            .color(MUTED),
                    );
                }
                if check.newer {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let can_install =
                            !self.update.installing && check.asset.is_some();
                        if ui.add_enabled(can_install, egui::Button::new(
                            RichText::new("Aktualizuj").color(ON_ACCENT).strong(),
                        ).fill(ACCENT)).clicked() {
                            install_now = true;
                        }
                        if check.asset.is_none() {
                            ui.colored_label(
                                WARN,
                                "Brak paczki dla tej metody instalacji — pobierz ręcznie z GitHub Releases.",
                            );
                        }
                        ui.hyperlink_to("Wydanie na GitHub", &check.release.html_url);
                    });
                } else {
                    ui.colored_label(OK, "Masz najnowszą wersję.");
                }
            }
            if let Some(outcome) = &self.update.outcome {
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                match outcome {
                    InstallOutcome::RestartRequired { installed_path } => {
                        ui.label(format!(
                            "Zainstalowano nową wersję: {}",
                            installed_path.display()
                        ));
                        ui.horizontal(|ui| {
                            if primary_button(ui, "Uruchom ponownie teraz").clicked() {
                                restart_now = true;
                            }
                            muted_label(ui, "Uruchom ponownie, aby użyć nowej wersji.");
                        });
                    }
                    InstallOutcome::ManualDownload { path, instructions } => {
                        ui.label("Paczka gotowa (weryfikacja zakończona):");
                        ui.monospace(path.display().to_string());
                        ui.label(instructions);
                    }
                }
            }
            ui.add_space(6.0);
            muted_label(
                ui,
                &format!(
                    "Pobierane paczki są weryfikowane sumą SHA-256 z SHA256SUMS oraz podpisem \
                     Ed25519 (SHA256SUMS.sig). Katalog pobrań: {}",
                    crate::update::update_cache_dir().display()
                ),
            );
        });
        if auto_changed {
            self.save_settings();
            if self.settings.updates_auto_check && self.update.check.is_none() {
                self.spawn_update_check(&ctx);
            }
        }
        if check_now {
            self.spawn_update_check(&ctx);
        }
        if install_now {
            self.spawn_update_install(&ctx);
        }
        if restart_now {
            self.restart_app(&ctx);
        }
    }
}
