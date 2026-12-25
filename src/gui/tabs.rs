//! Overview, Lighting, Settings, Diagnostics and About tab bodies.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Stroke};

use crate::autostart;
use crate::device;
use crate::lighting;
use crate::model;
use crate::protocol::{self, DateTime, LIGHT_MODES};
use crate::settings::KeyboardLanguage;
use crate::update::{self, InstallOutcome};

use super::color_picker::full_picker;
use super::keyboard::{self, KeyboardRender};
use super::theme::*;
use super::{GuiApp, Tab, APP_VERSION};

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

impl GuiApp {
    pub(super) fn tab_heading(&self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.label(RichText::new(title).size(21.0).strong().color(TEXT));
        ui.add_space(1.0);
        muted_label(ui, subtitle);
        ui.add_space(10.0);
    }

    pub(super) fn show_dump(&mut self, ui: &mut egui::Ui) {
        if let Some(dump) = self.last_dump.clone() {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    card_title(ui, "Podgląd ramek (dry-run)");
                    if secondary_button(ui, "Kopiuj ramki").clicked() {
                        ui.ctx().copy_text(dump.clone());
                        self.set_status("Skopiowano ramki do schowka.");
                    }
                });
                ui.add_space(4.0);
                render_frame_dump(ui, &dump);
            });
        }
    }

    pub fn tab_overview(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Przegląd",
            "Ajazz AK820 Pro — status połączenia, szybkie przełączniki i synchronizacja zegara TFT.",
        );
        let connected = self.is_connected();
        let mode_label = self.connection_mode();
        let selected_profile = self.settings.active_profile.clone();
        let mut choose_profile: Option<String> = None;
        let mut apply_lighting = false;

        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                ui.horizontal_wrapped(|ui| {
                    section_title(ui, "Urządzenie");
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
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Ajazz AK820 Pro")
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                muted_label(
                    ui,
                    "75% · knob · ekran TFT 128×128 · 0C45:8009 / 800A / FDFD",
                );
                ui.add_space(6.0);
                egui::Grid::new("overview_device_grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Tryb").size(12.0).color(MUTED));
                        ui.label(
                            RichText::new(if connected {
                                format!("{mode_label} (aktywny)")
                            } else {
                                "brak urządzenia".to_owned()
                            })
                            .size(12.5),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Profil").size(12.0).color(MUTED));
                        ui.label(RichText::new(&selected_profile).size(12.5));
                        ui.end_row();
                        ui.label(RichText::new("Slot TFT").size(12.0).color(MUTED));
                        ui.label(
                            RichText::new(format!(
                                "{} · interfejsy HID: {}",
                                self.profile.config.tft.slot,
                                self.interfaces.len()
                            ))
                            .size(12.5),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Bateria").size(12.0).color(MUTED));
                        ui.label(
                            RichText::new("brak danych (HID nie raportuje poziomu)")
                                .size(12.0)
                                .color(MUTED),
                        );
                        ui.end_row();
                    });
                if !connected {
                    ui.add_space(4.0);
                    muted_label(
                        ui,
                        "Podłącz klawiaturę kablem USB lub odbiornikiem 2.4 GHz (reguła udev).",
                    );
                }
            });

            card(&mut cols[1], |ui| {
                section_title(ui, "Szybkie akcje");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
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
                        .width(150.0)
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
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Jasność").size(12.5));
                    modern_slider_u8(ui, &mut self.profile.config.brightness, 0..=5, 150.0);
                    slider_value(ui, format!("{}/5", self.profile.config.brightness));
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Efekt").size(12.5));
                    let current =
                        protocol::light_mode_name(self.profile.config.rgb_mode).unwrap_or("?");
                    egui::ComboBox::from_id_salt("quick_mode")
                        .selected_text(format!("{:02} — {current}", self.profile.config.rgb_mode))
                        .width(170.0)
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

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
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
            ui.label(
                RichText::new(
                    "Synchronizacja przy uruchomieniu (timer oneshot 5 s po starcie sesji) i po \
                     podłączeniu klawiatury (udev). Zegar RTC w klawiaturze sam odlicza czas.",
                )
                .size(12.0)
                .color(MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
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

        ui.add_space(10.0);
        let mut go_tab: Option<Tab> = None;
        card(ui, |ui| {
            section_title(ui, "Skróty");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (tab, description) in [
                    (Tab::Lighting, "Efekty RGB i kierunki"),
                    (Tab::PerKey, "Kolory pojedynczych klawiszy"),
                    (Tab::Keys, "Remapowanie i makra"),
                    (Tab::Tft, "Edytor PNG/GIF 128×128"),
                    (Tab::Settings, "Urządzenie, aplikacja, profile"),
                    (Tab::Diagnostics, "HID, ramki i testy"),
                    (Tab::About, "Wersja i aktualizacje"),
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
        self.show_dump(ui);
    }

    pub fn tab_lighting(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Podświetlenie",
            "Podgląd na żywo, wszystkie tryby efektów, kolor (Colorful / jeden kolor) i Lighting Direction.",
        );
        self.sync_lighting_color_state();
        let ctx = ui.ctx().clone();
        let mode = self.profile.config.rgb_mode;
        let color_mode = self.profile.config.rgb_color_mode;
        let brightness = self.profile.config.brightness;
        let speed = self.profile.config.speed;
        let direction = self.profile.config.direction;
        let base = lighting::parse_hex(&self.profile.config.rgb_color).unwrap_or([255, 122, 0]);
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
        let animated = mode != 0 && mode != 1;
        if animated {
            ctx.request_repaint_after(std::time::Duration::from_millis(45));
        }
        let now = DateTime::now_local();
        let clock_text = format!("{:02}:{:02}", now.hour, now.minute);
        let empty_badges = BTreeMap::new();
        let empty_changed = BTreeSet::new();
        let empty_selected = BTreeSet::new();

        let available = ui.available_width();
        let left_w = 214.0;
        let right_w = 286.0;
        let gap = 10.0;
        let center_w = (available - left_w - right_w - gap * 2.0).max(360.0);

        let mut new_mode: Option<u8> = None;
        let mut apply = false;
        let mut save_only = false;
        let mut settings_changed = false;
        let mut clicked_key: Option<String> = None;
        let mut color_mode_click: Option<u8> = None;

        ui.horizontal_top(|ui| {
            // ----- Left: mode catalogue -----
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_max_width(left_w);
                ui.set_width(left_w);
                card(ui, |ui| {
                    section_title(ui, "Tryby efektów");
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (index, name) in LIGHT_MODES.iter().enumerate() {
                        let id = index as u8;
                        if mode_item(ui, id, name, mode == id) {
                            new_mode = Some(id);
                        }
                    }
                });
            });
            ui.add_space(gap);
            // ----- Centre: live keyboard preview -----
            ui.vertical(|ui| {
                ui.set_width(center_w);
                ui.set_max_width(center_w);
                ui.set_width(center_w);
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        section_title(ui, "Podgląd na żywo");
                        if reactive {
                            badge(ui, "Tryb reaktywny — kliknij klawisz", ACCENT);
                        } else if animated {
                            badge(ui, "Animacja", OK);
                        } else {
                            badge(ui, "Statyczny", MUTED);
                        }
                    });
                    ui.add_space(4.0);
                    let render = KeyboardRender {
                        colors: &colors,
                        badges: &empty_badges,
                        changed: &empty_changed,
                        selected: &empty_selected,
                        interactive: reactive,
                        screen_texture: None,
                        screen_text: &clock_text,
                    };
                    let interaction = keyboard::show(ui, &render);
                    if let Some(key) = interaction.clicked {
                        if key != "tft" {
                            clicked_key = Some(key);
                        }
                    }
                    ui.add_space(6.0);
                    let direction_text = match protocol::direction_arrow(mode, direction) {
                        Some(protocol::DirectionArrow::Left) => "< lewo",
                        Some(protocol::DirectionArrow::Right) => "> prawo",
                        Some(protocol::DirectionArrow::Up) => "^ góra",
                        Some(protocol::DirectionArrow::Down) => "v dół",
                        None => "— (tryb bez kierunku)",
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} · tryb {:02} ({}) · jasność {}/5 · prędkość {}/5 · kierunek {}",
                            self.settings.active_profile,
                            mode,
                            lighting::mode_name(mode),
                            brightness,
                            speed,
                            direction_text
                        ))
                        .size(12.0)
                        .color(TEXT),
                    );
                    muted_label(
                        ui,
                        if self.settings.preview_corrected {
                            "Podgląd skorygowany (white balance + gamma)."
                        } else {
                            "Podgląd surowy. Kolory per-key nadpisują podgląd dla zapisanych klawiszy."
                        },
                    );
                });
            });
            ui.add_space(gap);
            // ----- Right: parameters -----
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_max_width(right_w);
                ui.set_width(right_w);
                card(ui, |ui| {
                    section_title(ui, "Parametry");
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(format!(
                            "Efekt: {:02} — {}",
                            self.profile.config.rgb_mode,
                            lighting::mode_name(self.profile.config.rgb_mode)
                        ))
                        .size(12.5)
                        .color(TEXT),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Jasność").size(12.0).color(MUTED));
                        modern_slider_u8(
                            ui,
                            &mut self.profile.config.brightness,
                            0..=5,
                            168.0,
                        );
                        slider_value(ui, format!("{}/5", self.profile.config.brightness));
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Prędkość").size(12.0).color(MUTED));
                        let mut speed_value = self.profile.config.speed.clamp(1, 5);
                        if modern_slider_u8(ui, &mut speed_value, 1..=5, 168.0).changed() {
                            self.profile.config.speed = speed_value;
                        }
                        slider_value(ui, format!("{}/5", speed_value));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Tryb koloru").size(12.0).color(MUTED));
                    ui.horizontal(|ui| {
                        if chip(ui, "Colorful (RGB)", color_mode == 1).clicked() {
                            color_mode_click = Some(1);
                        }
                        if chip(ui, "Jeden kolor", color_mode == 0).clicked() {
                            color_mode_click = Some(0);
                        }
                    });
                    if color_mode == 1 {
                        muted_label(ui, "Colorful używa wielokolorowej palety efektu.");
                    }
                    ui.add_space(4.0);
                    let mut rgb = base;
                    let mut hsv = self.lighting_hsv;
                    let mut hex = self.lighting_hex.clone();
                    let mut recent = std::mem::take(&mut self.lighting_recent);
                    let changed = full_picker(ui, &mut rgb, &mut hsv, &mut hex, &mut recent);
                    self.lighting_recent = recent;
                    if changed {
                        self.profile.config.rgb_color = super::color_picker::rgb_hex(rgb);
                        self.lighting_hsv = hsv;
                        self.lighting_hex = hex;
                        self.lighting_last_rgb = rgb;
                    }
                    if protocol::light_mode_supports_direction(mode) {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Lighting Direction").size(12.0).color(MUTED),
                        );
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
                                if chip(ui, label, selected).clicked() {
                                    if let Some(byte) = protocol::direction_value(mode, arrow) {
                                        self.profile.config.direction = byte;
                                    }
                                }
                            }
                            slider_value(ui, format!("0x{:02x}", self.profile.config.direction));
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_button(ui, "Zastosuj podświetlenie").clicked() {
                            apply = true;
                        }
                        if secondary_button(ui, "Zapisz profil").clicked() {
                            save_only = true;
                        }
                    });
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new("Korekcja podglądu (WB + gamma)")
                        .id_salt("lighting_preview_correction")
                        .default_open(false)
                        .show(ui, |ui| {
                            if ui
                                .checkbox(
                                    &mut self.settings.preview_corrected,
                                    "Pokaż podgląd skorygowany",
                                )
                                .changed()
                            {
                                settings_changed = true;
                            }
                            let enabled = self.settings.preview_corrected;
                            ui.add_enabled_ui(enabled, |ui| {
                                let corr = &mut self.settings.rgb_correction;
                                for (label, value, range) in [
                                    ("R gain", &mut corr.r_gain, 0.2..=2.5f32),
                                    ("G gain", &mut corr.g_gain, 0.2..=2.5f32),
                                    ("B gain", &mut corr.b_gain, 0.2..=2.5f32),
                                    ("Gamma", &mut corr.gamma, 0.3..=3.0f32),
                                ] {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(label).size(11.0).color(MUTED));
                                        if modern_slider_f32(ui, value, range, 0.01, 130.0)
                                            .changed()
                                        {
                                            settings_changed = true;
                                        }
                                        slider_value(ui, format!("{:.2}", value));
                                    });
                                }
                            });
                            if secondary_button(ui, "Reset korekcji").clicked() {
                                self.settings.rgb_correction = lighting::RgbCorrection::default();
                                self.settings.preview_corrected = false;
                                settings_changed = true;
                            }
                        });
                    if self.settings.preview_corrected {
                        muted_label(ui, "Symulacja koloru diod SMD — nie zmienia ramek HID.");
                    }
                });
            });
        });

        if let Some(mode) = new_mode {
            self.profile.config.rgb_mode = mode;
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
        if let Some(mode) = color_mode_click {
            self.profile.config.rgb_color_mode = mode;
        }
        if let Some(clicked) = clicked_key {
            if let Some((x, y)) = positions.get(clicked.as_str()).copied() {
                self.preview_pulse_origin = (x, y);
                self.preview_pulse_started = Some(Instant::now());
                ctx.request_repaint();
            }
        }
        if settings_changed {
            self.save_settings();
        }
        if apply {
            self.apply_lighting();
        } else if save_only {
            self.save_profile("Zapisano profil");
        }
        self.show_dump(ui);
    }

    pub fn tab_settings(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Ustawienia",
            "Karty Urządzenie, Aplikacja i Profile — Sleep Time, Debounce, Win Lock, tray, autostart i import/eksport JSON.",
        );
        let mut add_profile = false;
        let mut switch_to: Option<String> = None;
        let mut rename_profile = false;
        let mut export_json = false;
        let mut export_toml = false;
        let mut import_json = false;
        let mut import_toml = false;
        let mut settings_changed = false;
        let mut autostart_changed = false;
        let mut hw_changed = false;
        let mut send_win_lock: Option<bool> = None;
        let mut send_power_settings = false;
        let mut reset_hw = false;

        ui.columns(2, |cols| {
            // ----- Left column: device + app -----
            card(&mut cols[0], |ui| {
                ui.horizontal_wrapped(|ui| {
                    section_title(ui, "Urządzenie");
                    hid_confirmed_badge(ui);
                });
                muted_label(
                    ui,
                    "Win lock: 0x18->0x17->0x02; Sleep/Key Response: 0x18->0x17->data->0x02 (payload[6]=Sleep, payload[8]=Key Response).",
                );
                ui.add_space(5.0);
                egui::Grid::new("device_settings_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Sleep Time:");
                        egui::ComboBox::from_id_salt("sleep_time_option")
                            .selected_text(match self.settings.sleep_time_option {
                                protocol::SLEEP_OPTION_OFF => "No Sleep",
                                protocol::SLEEP_OPTION_1_MIN => "1 min",
                                protocol::SLEEP_OPTION_5_MIN => "5 min",
                                protocol::SLEEP_OPTION_30_MIN => "30 min",
                                _ => "5 min",
                            })
                            .width(140.0)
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
                        ui.end_row();

                        ui.label("Debounce / Key Response:");
                        egui::ComboBox::from_id_salt("key_response_level")
                            .selected_text(format!(
                                "{} Level",
                                self.settings.key_response_level
                            ))
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for level in
                                    protocol::KEY_RESPONSE_MIN..=protocol::KEY_RESPONSE_MAX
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
                            muted_label(ui, "wysyłane od razu");
                        });
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "Wyślij Sleep + Key Response").clicked() {
                        send_power_settings = true;
                    }
                    if secondary_button(ui, "Przywróć domyślne (lokalnie)").clicked() {
                        reset_hw = true;
                    }
                });
                ui.add_space(4.0);
                egui::CollapsingHeader::new("Zaawansowane (lokalne — brak ramki HID)")
                    .id_salt("device_advanced")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Wyłączenie podświetlenia (min):");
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
                        });
                        ui.horizontal(|ui| {
                            ui.label("Polling rate:");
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
                            muted_label(ui, "brak w aplikacji Ajazz");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Debounce (ms):");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut self.settings.debounce_ms)
                                        .range(0..=50)
                                        .suffix(" ms"),
                                )
                                .changed()
                            {
                                hw_changed = true;
                            }
                        });
                    });
            });

            card(&mut cols[1], |ui| {
                section_title(ui, "Aplikacja");
                ui.add_space(4.0);
                for (flag, label) in [
                    (
                        &mut self.settings.close_to_tray,
                        "X chowa do zasobnika (tray); wyjście: Zakończ lub Ctrl+Q",
                    ),
                    (
                        &mut self.settings.start_minimized,
                        "Uruchamiaj zminimalizowane do zasobnika (--minimized)",
                    ),
                    (
                        &mut self.settings.autostart_enabled,
                        "Uruchamiaj z systemem (autostart)",
                    ),
                    (
                        &mut self.settings.sync_clock_on_start,
                        "Synchronizuj zegar TFT przy starcie aplikacji",
                    ),
                    (
                        &mut self.settings.autostart_sync_clock,
                        "Synchronizacja przy logowaniu (autostart)",
                    ),
                ] {
                    if ui.checkbox(flag, label).changed() {
                        settings_changed = true;
                        if label.contains("autostart") || label.contains("Uruchamiaj") {
                            autostart_changed = true;
                        }
                    }
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label("Język menu TFT:");
                    if chip(
                        ui,
                        "English",
                        self.settings.language == KeyboardLanguage::English,
                    )
                    .clicked()
                    {
                        self.settings.language = KeyboardLanguage::English;
                        settings_changed = true;
                    }
                    if chip(ui, "中文", self.settings.language == KeyboardLanguage::Chinese)
                        .clicked()
                    {
                        self.settings.language = KeyboardLanguage::Chinese;
                        settings_changed = true;
                    }
                    muted_label(ui, "tylko UI — 0 ramek HID");
                });
                ui.add_space(2.0);
                if ui
                    .checkbox(
                        &mut self.dry_run,
                        "Dry-run — buduj i pokazuj ramki, nic nie wysyłaj",
                    )
                    .changed()
                {
                    self.set_status(if self.dry_run {
                        "Dry-run włączony: ramki tylko w podglądzie."
                    } else {
                        "Dry-run wyłączony: ramki będą wysyłane."
                    });
                }
                muted_label(
                    ui,
                    &format!(
                        "Autostart: {}",
                        autostart::desktop_file_path(&autostart::config_home()).display()
                    ),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "Zapisz konfigurację").clicked() {
                        self.save_config_only();
                    }
                    if secondary_button(ui, "Zastosuj teraz").clicked() {
                        self.apply_profile();
                    }
                });
                muted_label(
                    ui,
                    &format!(
                        "Profil: {} · Ustawienia: {}",
                        self.config_path.display(),
                        crate::settings::AppSettings::path_in(&self.config_dir).display()
                    ),
                );
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            section_title(ui, "Profile");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("Aktywny: {}", self.settings.active_profile)).strong(),
                );
                for name in self.profiles.clone() {
                    let active = name == self.settings.active_profile;
                    if chip(ui, &name, active).clicked() && !active {
                        switch_to = Some(name);
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Nowy profil:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_profile_name)
                        .desired_width(150.0)
                        .hint_text("np. Gaming"),
                );
                if primary_button(ui, "Dodaj (kopia)").clicked() {
                    add_profile = true;
                }
                ui.separator();
                ui.label("Zmień nazwę:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.rename_profile_name)
                        .desired_width(150.0)
                        .hint_text(self.settings.active_profile.clone()),
                );
                if secondary_button(ui, "Zmień nazwę").clicked() {
                    rename_profile = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Import/eksport:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.io_path)
                        .desired_width(300.0)
                        .hint_text("/ścieżka/do/profilu.json lub .toml"),
                );
                if secondary_button(ui, "Eksport JSON").clicked() {
                    export_json = true;
                }
                if secondary_button(ui, "Import JSON").clicked() {
                    import_json = true;
                }
                if secondary_button(ui, "Eksport TOML").clicked() {
                    export_toml = true;
                }
                if secondary_button(ui, "Import TOML").clicked() {
                    import_toml = true;
                }
            });
            ui.collapsing("Podgląd config.toml", |ui| {
                match self.profile.config.to_toml() {
                    Ok(text) => {
                        egui::ScrollArea::vertical()
                            .id_salt("config_toml_preview")
                            .max_height(130.0)
                            .show(ui, |ui| ui.monospace(text));
                    }
                    Err(error) => {
                        ui.colored_label(ERROR, format!("Profil niepoprawny: {error}"));
                    }
                }
            });
        });

        if add_profile {
            self.add_profile();
        }
        if let Some(name) = switch_to {
            self.switch_profile(&name);
        }
        if rename_profile {
            let name = if self.rename_profile_name.trim().is_empty() {
                self.settings.active_profile.clone()
            } else {
                self.rename_profile_name.clone()
            };
            self.rename_profile(&name);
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
        self.show_dump(ui);
    }

    pub fn tab_diagnostics(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "Diagnostyka",
            "Testy połączenia, tabele HID, status systemd --user, dry-run i czytelny podgląd ramek.",
        );
        let connected = self.is_connected();
        let mut refresh = false;
        let mut test_conn = false;
        let mut copy_report = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Połączenie i testy");
                status_pill(
                    ui,
                    if connected {
                        "Połączono"
                    } else {
                        "Nie wykryto"
                    },
                    connected,
                );
                badge(
                    ui,
                    self.connection_mode(),
                    if connected { ACCENT } else { MUTED },
                );
                badge(ui, &format!("v{APP_VERSION}"), MUTED);
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Test połączenia").clicked() {
                    test_conn = true;
                }
                if secondary_button(ui, "Odśwież urządzenia").clicked() {
                    refresh = true;
                }
                if secondary_button(ui, "Kopiuj raport diagnostyczny").clicked() {
                    copy_report = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(
                        &mut self.dry_run,
                        "Dry-run — buduj i pokazuj ramki, nic nie wysyłaj",
                    )
                    .changed()
                {
                    self.set_status(if self.dry_run {
                        "Dry-run włączony: wysyłka ramek wyłączona."
                    } else {
                        "Dry-run wyłączony: ramki będą wysyłane."
                    });
                }
                muted_label(
                    ui,
                    if self.dry_run {
                        "Wysyłka do urządzenia jest wyłączona."
                    } else {
                        "Przyciski wysyłki używają wybranego interfejsu HID."
                    },
                );
            });
        });
        if test_conn {
            self.test_connection();
        }
        if refresh {
            self.refresh_devices();
            self.refresh_units();
            self.set_status("Odświeżono urządzenia HID i usługi systemd.");
        }
        if copy_report {
            let report = self.diagnostics_report();
            ui.ctx().copy_text(report);
            self.set_status("Skopiowano raport diagnostyczny do schowka.");
        }

        ui.add_space(10.0);
        let mut clicked_path: Option<String> = None;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Interfejsy HID (/dev/hidraw*)");
                if secondary_button(ui, "Odśwież").clicked() {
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
                muted_label(
                    ui,
                    "Domyślnie wybierana jest kolekcja kontrolna (0xFF13 -> 0xFF68 -> vendor). Ręczny wybór jest używany przy wysyłaniu ramek.",
                );
            }
        });
        if let Some(path) = clicked_path {
            self.set_device_selected(path);
        }
        if refresh {
            self.refresh_devices();
            self.refresh_units();
        }

        ui.add_space(10.0);
        let mut refresh_units = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Usługi systemd --user");
                if secondary_button(ui, "Odśwież status").clicked() {
                    refresh_units = true;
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
                    if self.timer.is_enabled() && self.timer.is_active() {
                        badge(ui, "aktywny", OK);
                    } else {
                        badge(ui, "nieaktywny", WARN);
                    }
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
            ui.horizontal_wrapped(|ui| {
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
                "Synchronizacja: przy uruchomieniu (timer oneshot 5 s po starcie sesji) i po podłączeniu klawiatury (udev).",
            );
        });
        if refresh_units {
            self.refresh_units();
            self.set_status("Odświeżono status usług systemd --user.");
        }

        ui.add_space(10.0);
        let mut preview_time = false;
        let mut preview_lighting = false;
        let mut preview_per_key = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "Podgląd ramek");
                badge(ui, "dry-run podgląd", MUTED);
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, "Ramki synchronizacji czasu").clicked() {
                    preview_time = true;
                }
                if secondary_button(ui, "Ramki podświetlenia").clicked() {
                    preview_lighting = true;
                }
                if secondary_button(ui, "Ramki per-key RGB").clicked() {
                    preview_per_key = true;
                }
                if let Some(dump) = self.last_dump.clone() {
                    if secondary_button(ui, "Kopiuj ramki").clicked() {
                        ui.ctx().copy_text(dump);
                        self.set_status("Skopiowano ramki do schowka.");
                    }
                }
            });
            ui.add_space(4.0);
            if let Some(dump) = self.last_dump.clone() {
                render_frame_dump(ui, &dump);
            } else {
                muted_label(
                    ui,
                    "Brak podglądu — wybierz rodzaj ramek powyżej lub użyj akcji z włączonym dry-run.",
                );
            }
        });
        if preview_time {
            let frames =
                protocol::time_sequence(self.profile.config.tft.slot, DateTime::now_local());
            self.last_dump = Some(crate::apply::frame_dump(&frames));
            self.set_status(format!(
                "Podgląd ramek synchronizacji czasu: {} ramek (nic nie wysłano).",
                frames.len()
            ));
        }
        if preview_lighting {
            if let Ok(rgb) = self.profile.config.rgb() {
                let frames = protocol::lighting_sequence(
                    self.profile.config.rgb_mode,
                    rgb,
                    self.profile.config.rgb_color_mode,
                    self.profile.config.brightness,
                    self.profile.config.speed,
                    self.profile.config.direction,
                );
                self.last_dump = Some(crate::apply::frame_dump(&frames));
                self.set_status(format!(
                    "Podgląd ramek podświetlenia: {} ramek (nic nie wysłano).",
                    frames.len()
                ));
            } else {
                self.set_error("Nieprawidłowy kolor RGB w profilu.");
            }
        }
        if preview_per_key {
            let mut assignments: Vec<(u8, protocol::Rgb)> = Vec::new();
            for (key, color) in &self.profile.per_key_rgb {
                if let (Some(index), Ok(rgb)) = (
                    protocol::gui_key_light_index(key),
                    protocol::Rgb::parse_hex(color),
                ) {
                    assignments.push((index, rgb));
                }
            }
            match protocol::per_key_rgb_sequence(&assignments) {
                Ok(frames) => {
                    self.last_dump = Some(crate::apply::frame_dump(&frames));
                    self.set_status(format!(
                        "Podgląd ramek per-key RGB: {} ramek (nic nie wysłano).",
                        frames.len()
                    ));
                }
                Err(error) => self.set_error(format!("Per-key RGB: {error}")),
            }
        }
    }

    pub fn tab_about(&mut self, ui: &mut egui::Ui) {
        self.tab_heading(
            ui,
            "O aplikacji",
            "AK820-Linux — natywna aplikacja Linux dla Ajazz AK820 Pro, aktualizacje i dziennik zmian.",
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
                    ui.label(RichText::new("AK820-Linux").size(21.0).strong().color(TEXT));
                    ui.label(format!("Wersja {APP_VERSION} · GPL-3.0-or-later"));
                    ui.label(
                        RichText::new(
                            "Konfigurator Ajazz AK820 Pro: podświetlenie RGB, per-key RGB, \
                             ekranik TFT 128×128, klawisze i makra, profile, tray, autostart \
                             oraz aktualizacje z weryfikacją SHA-256 i Ed25519.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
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

        ui.add_space(10.0);
        let ctx = ui.ctx().clone();
        let mut auto_changed = false;
        let mut check_now = false;
        let mut install_now = false;
        let mut restart_now = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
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
            ui.horizontal_wrapped(|ui| {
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
                let method = self
                    .update
                    .check
                    .as_ref()
                    .map(|check| check.install_method.label())
                    .unwrap_or_else(|| update::detect_install_method().label());
                badge(ui, &format!("Metoda: {method}"), MUTED);
            });
            if !self.update.status.is_empty() {
                ui.label(&self.update.status);
            }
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
                    let notes = update::plain_release_notes(&check.release.notes);
                    egui::ScrollArea::vertical()
                        .id_salt("release_notes")
                        .max_height(200.0)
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
                    ui.horizontal_wrapped(|ui| {
                        let can_install = !self.update.installing && check.asset.is_some();
                        if ui
                            .add_enabled(
                                can_install,
                                egui::Button::new(
                                    RichText::new("Aktualizuj").color(ON_ACCENT).strong(),
                                )
                                .fill(ACCENT),
                            )
                            .clicked()
                        {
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
                    "Paczki są weryfikowane sumą SHA-256 z SHA256SUMS oraz podpisem Ed25519 (SHA256SUMS.sig). Katalog pobrań: {}",
                    update::update_cache_dir().display()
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

        ui.add_space(10.0);
        card(ui, |ui| {
            section_title(ui, "Dziennik zmian");
            ui.add_space(4.0);
            let notes = update::plain_release_notes(CHANGELOG);
            egui::ScrollArea::vertical()
                .id_salt("changelog")
                .max_height(190.0)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    for line in notes.lines() {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            ui.add_space(3.0);
                            continue;
                        }
                        let first = trimmed.split(' ').next().unwrap_or("");
                        let is_version = (trimmed.starts_with('[') && trimmed.contains(']'))
                            || (first.chars().next().is_some_and(|c| c.is_ascii_digit())
                                && first.contains('.'));
                        let is_section = matches!(
                            trimmed,
                            "Added" | "Changed" | "Fixed" | "Removed" | "Deprecated" | "Security"
                        );
                        if is_version {
                            ui.add_space(4.0);
                            ui.label(RichText::new(trimmed).size(13.0).strong().color(ACCENT));
                        } else if is_section {
                            ui.label(
                                RichText::new(trimmed)
                                    .size(12.0)
                                    .strong()
                                    .color(ACCENT_HOVER),
                            );
                        } else if trimmed.starts_with("•") {
                            ui.label(RichText::new(trimmed).size(12.0).color(TEXT));
                        } else {
                            ui.label(RichText::new(trimmed).size(11.5).color(MUTED));
                        }
                    }
                });
        });
    }
}

fn render_frame_dump(ui: &mut egui::Ui, dump: &str) {
    egui::Frame::new()
        .fill(INPUT_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut first = true;
            for line in dump.lines() {
                if let Some(rest) = line.strip_prefix("frame ") {
                    let (label, bytes) = match rest.split_once(':') {
                        Some((label, bytes)) => (label.trim(), bytes.trim()),
                        None => (rest.trim(), ""),
                    };
                    if !first {
                        ui.add_space(4.0);
                    }
                    first = false;
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, &format!("frame {label}"), ACCENT);
                        ui.add(
                            egui::Label::new(
                                RichText::new(bytes).monospace().size(10.5).color(TEXT),
                            )
                            .wrap(),
                        );
                    });
                } else if line.starts_with('#') {
                    if !first {
                        ui.add_space(2.0);
                    }
                    first = false;
                    ui.label(RichText::new(line).size(11.0).color(MUTED));
                } else {
                    ui.label(RichText::new(line).monospace().size(10.5).color(MUTED));
                }
            }
        });
}

fn mode_item(ui: &mut egui::Ui, mode: u8, name: &str, selected: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if selected {
            ACCENT_DIM
        } else if response.hovered() {
            CARD_HOVER
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, 6.0, fill);
        }
        if selected {
            painter.rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let icon_color = if selected { ACCENT } else { MUTED };
        draw_mode_icon(
            painter,
            egui::pos2(rect.left() + 15.0, rect.center().y),
            mode,
            icon_color,
        );
        painter.text(
            egui::pos2(rect.left() + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("{:02}  {}", mode, name),
            FontId::proportional(12.0),
            if selected { ACCENT_HOVER } else { TEXT },
        );
        if selected {
            let dot = egui::pos2(rect.right() - 9.0, rect.center().y);
            painter.circle_filled(dot, 2.5, ACCENT);
        }
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn draw_mode_icon(painter: &egui::Painter, center: Pos2, mode: u8, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let p = |dx: f32, dy: f32| center + egui::vec2(dx, dy);
    match mode {
        0 => {
            painter.circle_stroke(center, 5.5, stroke);
            painter.line_segment([p(-4.0, 4.0), p(4.0, -4.0)], stroke);
        }
        1 => {
            painter.rect_filled(
                egui::Rect::from_center_size(center, egui::vec2(10.0, 10.0)),
                2.0,
                color,
            );
        }
        2 => {
            painter.circle_stroke(center, 6.0, stroke);
            painter.circle_filled(center, 3.0, color);
        }
        3 => {
            painter.circle_stroke(center, 6.0, stroke);
            painter.circle_filled(center, 2.0, color.gamma_multiply(0.5));
        }
        4 => {
            for (dx, dy) in [
                (-4.0, -3.0),
                (3.0, -4.0),
                (0.0, 2.0),
                (4.0, 3.0),
                (-4.0, 4.0),
            ] {
                painter.circle_filled(p(dx, dy), 1.5, color);
            }
        }
        5 => {
            painter.line_segment([p(0.0, -6.0), p(0.0, 5.0)], stroke);
            painter.line_segment([p(-3.5, 2.0), p(0.0, 5.5)], stroke);
            painter.line_segment([p(3.5, 2.0), p(0.0, 5.5)], stroke);
        }
        6 => {
            for (dx, tone) in [(-4.0, 0.45f32), (0.0, 0.75), (4.0, 1.0)] {
                painter.rect_filled(
                    egui::Rect::from_min_size(p(dx - 1.5, -5.0), egui::vec2(3.0, 10.0)),
                    1.0,
                    color.gamma_multiply(tone),
                );
            }
        }
        7 => {
            painter.circle_stroke(center, 6.0, stroke);
            painter.circle_stroke(center, 3.0, stroke);
        }
        8 => {
            for i in 0..3 {
                let x = -5.0 + i as f32 * 4.0;
                painter.rect_filled(
                    egui::Rect::from_min_size(p(x, -4.0), egui::vec2(2.5, 8.0)),
                    1.0,
                    color.gamma_multiply(0.4 + i as f32 * 0.3),
                );
            }
        }
        9 => {
            painter.circle_stroke(center, 2.0, stroke);
            painter.circle_stroke(center, 5.5, stroke);
        }
        10 => {
            painter.line_segment([p(-5.0, -4.0), p(-5.0, 4.0)], stroke);
            painter.line_segment([p(-5.0, -4.0), p(4.0, -4.0)], stroke);
            painter.line_segment([p(4.0, -4.0), p(4.0, 4.0)], stroke);
        }
        11 => {
            painter.line_segment([p(-5.0, -3.0), p(5.0, -3.0)], stroke);
            painter.line_segment([p(-5.0, 3.0), p(5.0, 3.0)], stroke);
            painter.line_segment([p(-2.0, -5.0), p(-5.0, -3.0)], stroke);
            painter.line_segment([p(2.0, 5.0), p(5.0, 3.0)], stroke);
        }
        12 => {
            painter.circle_stroke(center, 5.5, stroke);
            painter.line_segment([center, p(3.5, -3.5)], stroke);
        }
        13 => {
            for (dx, dy) in [
                (0.0, -6.0),
                (5.5, -2.0),
                (5.0, 5.0),
                (-5.0, 5.0),
                (-5.5, -2.0),
            ] {
                painter.line_segment([p(dx * 0.45, dy * 0.45), p(dx, dy)], stroke);
            }
            painter.circle_filled(center, 2.0, color);
        }
        14 => {
            painter.line_segment([p(-5.0, 4.0), p(0.0, -5.0)], stroke);
            painter.line_segment([p(0.0, -5.0), p(5.0, 4.0)], stroke);
            painter.line_segment([p(-2.0, 1.0), p(2.0, 1.0)], stroke);
        }
        15 => {
            for i in 1..=3 {
                painter.circle_stroke(center, 2.0 * i as f32, stroke);
            }
        }
        16 => {
            let mut prev = p(-6.0, 2.0);
            for i in 1..=6 {
                let x = -6.0 + i as f32 * 2.0;
                let y = (i as f32 * 1.4).sin() * -3.0;
                let next = p(x, y);
                painter.line_segment([prev, next], stroke);
                prev = next;
            }
        }
        17 => {
            painter.circle_filled(center, 5.5, color.gamma_multiply(0.4));
            painter.circle_filled(center, 2.8, color);
        }
        18 => {
            painter.line_segment([p(-5.0, 5.0), p(5.0, -5.0)], stroke);
            painter.line_segment([p(5.0, -5.0), p(1.0, -5.0)], stroke);
            painter.line_segment([p(5.0, -5.0), p(5.0, -1.0)], stroke);
        }
        _ => {
            painter.line_segment([p(-5.0, 0.0), p(5.0, 0.0)], stroke);
            painter.line_segment([p(-2.0, -3.0), p(-5.0, 0.0)], stroke);
            painter.line_segment([p(2.0, 3.0), p(5.0, 0.0)], stroke);
        }
    }
}
