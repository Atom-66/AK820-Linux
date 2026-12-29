//! Overview, Lighting, Settings, Diagnostics and About tab bodies.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Stroke};

use crate::device;
use crate::lighting;
use crate::model;
use crate::protocol::{self, DateTime, LIGHT_MODES_KEYBOARD_ORDER};
use crate::settings::KeyboardLanguage;
use crate::update::{self, InstallOutcome};

use super::color_picker::full_picker;
use super::i18n::{tr, trf};
use super::keyboard::{self, KeyboardRender};
use super::theme::*;
use super::{GuiApp, Tab, APP_VERSION};

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

/// Where the Lighting preview colours come from. Simulated effect palettes
/// are only ever used when no keyboard is connected (`OfflineFallback`) and
/// are labelled `OFFLINE FALLBACK`; a connected keyboard never shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewSource {
    LiveKeyboard,
    WaitingForLive,
    OfflineFallback,
}

impl PreviewSource {
    pub fn live_connected(self) -> bool {
        matches!(self, Self::LiveKeyboard)
    }

    pub fn using_fallback(self) -> bool {
        matches!(self, Self::OfflineFallback)
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::LiveKeyboard => "Live from keyboard",
            Self::WaitingForLive => "Waiting for live GET_FEATURE",
            Self::OfflineFallback => "OFFLINE FALLBACK",
        }
    }

    pub fn color_source(self) -> &'static str {
        match self {
            Self::LiveKeyboard => "device-live-GET_FEATURE",
            Self::WaitingForLive => "connected-waiting-for-live-GET_FEATURE",
            Self::OfflineFallback => "offline-fallback-palette",
        }
    }
}

/// Resolves one preview key colour. Live `GET_FEATURE` data always wins
/// verbatim for every effect mode (00..19); a connected keyboard without a
/// fresh table stays dark (`None`) instead of showing simulated colours; only
/// offline (no device) may invoke the simulated palette.
pub fn preview_key_color(
    live: Option<&[[u8; 3]; protocol::COLOR_TABLE_ENTRIES]>,
    device_connected: bool,
    key_id: &str,
    simulate: impl FnOnce() -> [u8; 3],
) -> (PreviewSource, Option<[u8; 3]>) {
    if let Some(colors) = live {
        let rgb = protocol::gui_key_light_index(key_id)
            .map(|index| colors[index as usize])
            .unwrap_or([0, 0, 0]);
        (PreviewSource::LiveKeyboard, Some(rgb))
    } else if device_connected {
        (PreviewSource::WaitingForLive, None)
    } else {
        (PreviewSource::OfflineFallback, Some(simulate()))
    }
}

impl GuiApp {
    pub(super) fn tab_heading(&self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.label(RichText::new(title).size(21.0).strong().color(TEXT));
        ui.add_space(1.0);
        muted_label(ui, subtitle);
        ui.add_space(10.0);
    }

    pub(super) fn show_dump(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        if let Some(dump) = self.last_dump.clone() {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    card_title(ui, tr!(lang, "Dry-run frame preview"));
                    if secondary_button(ui, tr!(lang, "Copy frames")).clicked() {
                        ui.ctx().copy_text(dump.clone());
                        self.set_status(tr!(lang, "Frames copied to clipboard."));
                    }
                });
                ui.add_space(4.0);
                render_frame_dump(ui, &dump);
            });
        }
    }

    pub fn tab_overview(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "Overview"),
            tr!(
                lang,
                "Connection status, quick controls and TFT clock synchronization."
            ),
        );
        let connected = self.is_connected();
        let mode_label = self.connection_mode();
        let selected_profile = self.settings.active_profile.clone();
        let mut choose_profile: Option<String> = None;
        let mut apply_lighting = false;

        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                ui.horizontal_wrapped(|ui| {
                    section_title(ui, tr!(lang, "Device"));
                    status_pill(
                        ui,
                        if connected {
                            tr!(lang, "Connected")
                        } else {
                            tr!(lang, "Not detected")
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
                    tr!(
                        lang,
                        "75% · knob · 128×128 TFT screen · 0C45:8009 / 800A / FDFD"
                    ),
                );
                ui.add_space(6.0);
                egui::Grid::new("overview_device_grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new(tr!(lang, "Mode")).size(12.0).color(MUTED));
                        ui.label(
                            RichText::new(if connected {
                                trf!(lang, "{} (active)", mode_label)
                            } else {
                                tr!(lang, "No device").to_owned()
                            })
                            .size(12.5)
                            .color(TEXT),
                        );
                        ui.end_row();
                        ui.label(RichText::new(tr!(lang, "Profile")).size(12.0).color(MUTED));
                        ui.label(RichText::new(&selected_profile).size(12.5).color(TEXT));
                        ui.end_row();
                        ui.label(RichText::new(tr!(lang, "TFT slot")).size(12.0).color(MUTED));
                        ui.label(
                            RichText::new(trf!(
                                lang,
                                "{} · interfaces: {}",
                                self.profile.config.tft.slot,
                                self.interfaces.len()
                            ))
                            .size(12.5)
                            .color(TEXT),
                        );
                        ui.end_row();
                        ui.label(RichText::new(tr!(lang, "Battery")).size(12.0).color(MUTED));
                        ui.label(
                            RichText::new(tr!(lang, "No data (HID does not report battery level)"))
                                .size(12.0)
                                .color(MUTED),
                        );
                        ui.end_row();
                    });
                if !connected {
                    ui.add_space(4.0);
                    muted_label(
                        ui,
                        tr!(
                            lang,
                            "Connect the keyboard via USB cable or the 2.4 GHz dongle (udev rule)."
                        ),
                    );
                }
            });

            card(&mut cols[1], |ui| {
                section_title(ui, tr!(lang, "Quick actions"));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, tr!(lang, "Sync time now")).clicked() {
                        self.sync_time_now();
                    }
                    if secondary_button(ui, tr!(lang, "Refresh")).clicked() {
                        self.refresh_devices();
                        self.refresh_units();
                        self.set_status(tr!(lang, "Devices and services refreshed."));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tr!(lang, "Profile:"));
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
                    ui.label(RichText::new(tr!(lang, "Brightness")).size(12.5));
                    modern_slider_u8(ui, &mut self.profile.config.brightness, 0..=5, 150.0);
                    slider_value(ui, trf!(lang, "{} / 5", self.profile.config.brightness));
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr!(lang, "Effect")).size(12.5));
                    let current = lighting::mode_name(self.profile.config.rgb_mode);
                    let current_num =
                        protocol::light_mode_keyboard_number(self.profile.config.rgb_mode);
                    egui::ComboBox::from_id_salt("quick_mode")
                        .selected_text(format!("{:02} — {}", current_num, tr!(lang, current)))
                        .width(170.0)
                        .show_ui(ui, |ui| {
                            for (kb_num, &wire_id) in LIGHT_MODES_KEYBOARD_ORDER.iter().enumerate()
                            {
                                let name = lighting::mode_name(wire_id);
                                ui.selectable_value(
                                    &mut self.profile.config.rgb_mode,
                                    wire_id,
                                    format!("{kb_num:02} — {}", tr!(lang, name)),
                                );
                            }
                        });
                    if secondary_button(ui, tr!(lang, "Apply")).clicked() {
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
                section_title(ui, tr!(lang, "Clock synchronization"));
                let ok = self.timer.is_enabled() && self.timer.is_active();
                status_pill(
                    ui,
                    &trf!(
                        lang,
                        "ak820-sync.timer: {}",
                        if ok {
                            tr!(lang, "active")
                        } else if !self.timer.is_enabled() {
                            tr!(lang, "disabled")
                        } else {
                            tr!(lang, "inactive")
                        }
                    ),
                    ok,
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr!(
                    lang,
                    "Clock sync at session startup (oneshot timer 5 s after login) and when the keyboard is plugged in (udev). The keyboard RTC keeps time on its own."
                ))
                .size(12.0)
                .color(MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, tr!(lang, "Sync time now")).clicked() {
                    self.sync_time_now();
                }
                if secondary_button(ui, tr!(lang, "Enable timer")).clicked() {
                    self.enable_timer();
                }
                if secondary_button(ui, tr!(lang, "Disable timer")).clicked() {
                    self.disable_timer();
                }
                if secondary_button(ui, tr!(lang, "Refresh status")).clicked() {
                    self.refresh_units();
                    self.set_status(tr!(lang, "systemd --user service status refreshed."));
                }
            });
        });

        ui.add_space(10.0);
        let mut go_tab: Option<Tab> = None;
        card(ui, |ui| {
            section_title(ui, tr!(lang, "Shortcuts"));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (tab, description) in [
                    (Tab::Lighting, tr!(lang, "RGB effects and directions")),
                    (Tab::PerKey, tr!(lang, "Per-key colours")),
                    (Tab::Keys, tr!(lang, "Remapping and macros")),
                    (Tab::Tft, tr!(lang, "128×128 PNG/GIF editor")),
                    (Tab::Settings, tr!(lang, "Device, application, profiles")),
                    (Tab::Diagnostics, tr!(lang, "HID, frames and tests")),
                    (Tab::About, tr!(lang, "Version and updates")),
                ] {
                    let label = format!("{} — {}", tab.label(lang), description);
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
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "Lighting"),
            tr!(
                lang,
                "Live preview, all effects, colour (Colorful / single colour) and lighting direction."
            ),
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
        let ids = model::key_ids();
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
        // Live Device -> Host colours (fresh GET_FEATURE table, ~6 Hz) always
        // take precedence verbatim for every effect mode. If a keyboard is
        // connected but no complete fresh table is available yet, the preview
        // stays unlit and waits instead of showing a simulated palette.
        // Simulated palettes are only allowed offline (no device) and are
        // clearly badged OFFLINE FALLBACK.
        let live_state = self.live_summary();
        let live = self.live_colors_table();
        let device_connected =
            self.is_connected() || live_state.connected || live_state.has_device_path;
        let mut colors: BTreeMap<&'static str, Color32> = BTreeMap::new();
        let preview_source = if live.is_some() {
            PreviewSource::LiveKeyboard
        } else if device_connected {
            PreviewSource::WaitingForLive
        } else {
            PreviewSource::OfflineFallback
        };
        for (index, id) in ids.iter().enumerate() {
            let (_, shown) = preview_key_color(live.as_ref(), device_connected, id, || {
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
                        mode, base, color_mode, brightness, speed, direction, t, x, y, index,
                        total, pulse,
                    )
                };
                if self.settings.preview_corrected {
                    self.settings.rgb_correction.apply(raw)
                } else {
                    raw
                }
            });
            if let Some(shown) = shown {
                colors.insert(*id, Color32::from_rgb(shown[0], shown[1], shown[2]));
            }
        }
        if std::env::var_os("AK820_LIVE_DEBUG").is_some() {
            let status = format!(
                "live_connected={} using_fallback={} source={} device_connected={} transport={:?} keys_live={} error={}",
                preview_source.live_connected(),
                preview_source.using_fallback(),
                preview_source.color_source(),
                device_connected,
                live_state.transport,
                live_state.lit_keys,
                live_state.error.as_deref().unwrap_or("-"),
            );
            if self.last_preview_debug.as_deref() != Some(status.as_str()) {
                eprintln!(
                    "ak820-preview: {status} raw16={} raw_len={}",
                    live_state.raw_hex16(),
                    live_state.raw_len
                );
                self.last_preview_debug = Some(status);
            }
        }
        let animated = mode != 0 && mode != 1;
        // Only animate locally rendered fallback palettes. Live tables wake
        // the GUI from the poller when a new full cycle arrives; hidden,
        // minimized or inactive windows schedule no periodic repaints at all.
        if self.live_active.load(Ordering::Relaxed)
            && preview_source == PreviewSource::OfflineFallback
            && animated
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(45));
        }
        let now = DateTime::now_local();
        let clock_text = format!("{:02}:{:02}", now.hour, now.minute);
        let empty_badges: BTreeMap<&'static str, String> = BTreeMap::new();
        let empty_changed: BTreeSet<&'static str> = BTreeSet::new();
        let empty_selected: BTreeSet<&'static str> = BTreeSet::new();

        let available = ui.available_width();
        let left_w = 205.0;
        let gap = 10.0;
        let right_w = (available - left_w - gap).max(420.0);

        let mut new_mode: Option<u8> = None;
        let mut apply = false;
        let mut save_only = false;
        let mut settings_changed = false;
        let mut clicked_key: Option<&'static str> = None;
        let mut color_mode_click: Option<u8> = None;
        let supports_single = protocol::light_mode_supports_single(mode);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // ----- Left: mode catalogue -----
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_max_width(left_w);
                ui.set_width(left_w);
                card(ui, |ui| {
                    section_title(ui, tr!(lang, "Effect modes"));
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (kb_num, &wire_id) in LIGHT_MODES_KEYBOARD_ORDER.iter().enumerate() {
                        let name = lighting::mode_name(wire_id);
                        if mode_item(ui, kb_num as u8, tr!(lang, name), mode == wire_id) {
                            new_mode = Some(wire_id);
                        }
                    }
                });
            });
            ui.add_space(gap);
            // ----- Right: wide live preview, then Parameters below it -----
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_max_width(right_w);
                ui.set_width(right_w);
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        section_title(ui, tr!(lang, "Live preview"));
                        if reactive {
                            badge(ui, tr!(lang, "Reactive mode — click a key"), ACCENT);
                        } else if animated {
                            badge(ui, tr!(lang, "Animated"), OK);
                        } else {
                            badge(ui, tr!(lang, "Static"), MUTED);
                        }
                        badge(
                            ui,
                            tr!(lang, preview_source.badge()),
                            if preview_source == PreviewSource::LiveKeyboard {
                                OK
                            } else {
                                WARN
                            },
                        );
                    });
                    ui.add_space(4.0);
                    let render = KeyboardRender {
                        colors: &colors,
                        badges: &empty_badges,
                        changed: &empty_changed,
                        selected: &empty_selected,
                        interactive: reactive
                            && preview_source == PreviewSource::OfflineFallback,
                        screen_texture: None,
                        screen_text: &clock_text,
                        max_key_height: 36.0,
                    };
                    let interaction = keyboard::show(ui, &render);
                    if let Some(key) = interaction.clicked {
                        if key != "tft" {
                            clicked_key = Some(key);
                        }
                    }
                    ui.add_space(6.0);
                    let direction_text = match protocol::direction_arrow(mode, direction) {
                        Some(protocol::DirectionArrow::Left) => tr!(lang, "< left"),
                        Some(protocol::DirectionArrow::Right) => tr!(lang, "> right"),
                        Some(protocol::DirectionArrow::Up) => tr!(lang, "^ up"),
                        Some(protocol::DirectionArrow::Down) => tr!(lang, "v down"),
                        None => tr!(lang, "— (mode without direction)"),
                    };
                    ui.label(
                        RichText::new(trf!(
                            lang,
                            "{} · mode {} ({}) · brightness {}/5 · speed {}/5 · direction {}",
                            self.settings.active_profile,
                            format!("{:02}", protocol::light_mode_keyboard_number(mode)),
                            tr!(lang, lighting::mode_name(mode)),
                            brightness,
                            speed,
                            direction_text
                        ))
                        .size(12.0)
                        .color(TEXT),
                    );
                    muted_label(
                        ui,
                        &match preview_source {
                            PreviewSource::LiveKeyboard => {
                                tr!(lang, "Live from keyboard").to_owned()
                            }
                            PreviewSource::WaitingForLive => {
                                if let Some(error) = &live_state.error {
                                    trf!(lang, "Connected, live GET_FEATURE error: {}", error)
                                } else {
                                    trf!(
                                        lang,
                                        "Connected — waiting for live GET_FEATURE (requests {}, raw {}; 04 F5 colour read cycle in progress).",
                                        live_state.requests,
                                        live_state.raw_hex16()
                                    )
                                }
                            }
                            PreviewSource::OfflineFallback => {
                                if self.settings.preview_corrected {
                                    tr!(lang, "Corrected preview (white balance + gamma).").to_owned()
                                } else {
                                    tr!(
                                        lang,
                                        "OFFLINE FALLBACK: simulated effect palette, not device colours."
                                    )
                                    .to_owned()
                                }
                            }
                        },
                    );
                });
                ui.add_space(gap);
                // ----- Parameters directly under the keyboard preview -----
                card(ui, |ui| {
                    section_title(ui, tr!(lang, "Parameters"));
                    ui.add_space(4.0);
                    let params_w = ui.available_width();
                    let inner_gap = 18.0;
                    let picker_w = (params_w * 0.4).clamp(230.0, 270.0);
                    let controls_w = (params_w - inner_gap - picker_w).max(260.0);
                    let mut rgb = base;
                    let mut hsv = self.lighting_hsv;
                    let mut hex = self.lighting_hex.clone();
                    let mut recent = std::mem::take(&mut self.lighting_recent);
                    let mut picker_changed = false;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // Left: effect info, sliders, colour mode, direction, actions.
                        ui.vertical(|ui| {
                            ui.set_width(controls_w);
                            ui.set_max_width(controls_w);
                            ui.set_width(controls_w);
                            ui.label(
                                RichText::new(trf!(
                                    lang,
                                    "Effect: {} — {}",
                                    format!(
                                        "{:02}",
                                        protocol::light_mode_keyboard_number(
                                            self.profile.config.rgb_mode
                                        )
                                    ),
                                    tr!(lang, lighting::mode_name(self.profile.config.rgb_mode))
                                ))
                                .size(12.5)
                                .color(TEXT),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                ui.add_sized(
                                    [70.0, 20.0],
                                    egui::Label::new(
                                        RichText::new(tr!(lang, "Brightness"))
                                            .size(12.0)
                                            .color(MUTED),
                                    ),
                                );
                                let slider_w = (ui.available_width() - 44.0).max(110.0);
                                modern_slider_u8(
                                    ui,
                                    &mut self.profile.config.brightness,
                                    0..=5,
                                    slider_w,
                                );
                                slider_value(
                                    ui,
                                    format!("{}/5", self.profile.config.brightness),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                ui.add_sized(
                                    [70.0, 20.0],
                                    egui::Label::new(
                                        RichText::new(tr!(lang, "Speed"))
                                            .size(12.0)
                                            .color(MUTED),
                                    ),
                                );
                                let slider_w = (ui.available_width() - 44.0).max(110.0);
                                let mut speed_value = self.profile.config.speed.clamp(1, 5);
                                if modern_slider_u8(ui, &mut speed_value, 1..=5, slider_w)
                                    .changed()
                                {
                                    self.profile.config.speed = speed_value;
                                }
                                slider_value(ui, format!("{}/5", speed_value));
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr!(lang, "Colour mode"))
                                    .size(12.0)
                                    .color(MUTED),
                            );
                            ui.horizontal(|ui| {
                                if chip(ui, tr!(lang, "Colorful (RGB)"), color_mode == 1).clicked()
                                {
                                    color_mode_click = Some(1);
                                }
                                ui.add_enabled_ui(supports_single, |ui| {
                                    if chip(ui, tr!(lang, "Single color"), color_mode == 0)
                                        .clicked()
                                    {
                                        color_mode_click = Some(0);
                                    }
                                });
                            });
                            if supports_single {
                                if color_mode == 1 {
                                    muted_label(
                                        ui,
                                        tr!(
                                            lang,
                                            "Colorful uses the multi-colour palette of the effect."
                                        ),
                                    );
                                }
                            } else {
                                muted_label(
                                    ui,
                                    tr!(
                                        lang,
                                        "This effect only supports Colorful (RGB). Single color is unavailable."
                                    ),
                                );
                            }
                            if protocol::light_mode_supports_direction(mode) {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_sized(
                                        [118.0, 20.0],
                                        egui::Label::new(
                                            RichText::new(tr!(lang, "Lighting Direction"))
                                                .size(12.0)
                                                .color(MUTED),
                                        ),
                                    );
                                    let current_arrow = protocol::direction_arrow(
                                        mode,
                                        self.profile.config.direction,
                                    );
                                    let arrows: [(protocol::DirectionArrow, &str); 2] =
                                        if protocol::light_mode_direction_is_vertical(mode) {
                                            [
                                                (protocol::DirectionArrow::Up, tr!(lang, "^ up")),
                                                (
                                                    protocol::DirectionArrow::Down,
                                                    tr!(lang, "v down"),
                                                ),
                                            ]
                                        } else {
                                            [
                                                (
                                                    protocol::DirectionArrow::Left,
                                                    tr!(lang, "< left"),
                                                ),
                                                (
                                                    protocol::DirectionArrow::Right,
                                                    tr!(lang, "> right"),
                                                ),
                                            ]
                                        };
                                    for (arrow, label) in arrows {
                                        let selected = current_arrow == Some(arrow);
                                        if chip(ui, label, selected).clicked() {
                                            if let Some(byte) =
                                                protocol::direction_value(mode, arrow)
                                            {
                                                self.profile.config.direction = byte;
                                            }
                                        }
                                    }
                                    slider_value(
                                        ui,
                                        format!("0x{:02x}", self.profile.config.direction),
                                    );
                                });
                            }
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if primary_button(ui, tr!(lang, "Apply lighting")).clicked() {
                                    apply = true;
                                }
                                if secondary_button(ui, tr!(lang, "Save profile")).clicked() {
                                    save_only = true;
                                }
                            });
                            ui.add_space(2.0);
                            egui::CollapsingHeader::new(tr!(
                                lang,
                                "Preview correction (WB + gamma)"
                            ))
                            .id_salt("lighting_preview_correction")
                            .default_open(false)
                            .show(ui, |ui| {
                                if ui
                                    .checkbox(
                                        &mut self.settings.preview_corrected,
                                        tr!(lang, "Show corrected preview"),
                                    )
                                    .changed()
                                {
                                    settings_changed = true;
                                }
                                let enabled = self.settings.preview_corrected;
                                ui.add_enabled_ui(enabled, |ui| {
                                    let corr = &mut self.settings.rgb_correction;
                                    for (label, value, range) in [
                                        (tr!(lang, "R gain"), &mut corr.r_gain, 0.2..=2.5f32),
                                        (tr!(lang, "G gain"), &mut corr.g_gain, 0.2..=2.5f32),
                                        (tr!(lang, "B gain"), &mut corr.b_gain, 0.2..=2.5f32),
                                        (tr!(lang, "Gamma"), &mut corr.gamma, 0.3..=3.0f32),
                                    ] {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(label).size(11.0).color(MUTED),
                                            );
                                            if modern_slider_f32(ui, value, range, 0.01, 130.0)
                                                .changed()
                                            {
                                                settings_changed = true;
                                            }
                                            slider_value(ui, format!("{:.2}", value));
                                        });
                                    }
                                });
                                if secondary_button(ui, tr!(lang, "Reset correction")).clicked() {
                                    self.settings.rgb_correction =
                                        lighting::RgbCorrection::default();
                                    self.settings.preview_corrected = false;
                                    settings_changed = true;
                                }
                            });
                            if self.settings.preview_corrected {
                                muted_label(
                                    ui,
                                    tr!(
                                        lang,
                                        "SMD LED colour simulation — does not change HID frames."
                                    ),
                                );
                            }
                        });
                        ui.add_space(inner_gap);
                        // Right: colour picker (SV field, hue, RGB/HEX, swatches).
                        ui.vertical(|ui| {
                            ui.set_width(picker_w);
                            ui.set_max_width(picker_w);
                            ui.set_width(picker_w);
                            picker_changed =
                                full_picker(ui, lang, &mut rgb, &mut hsv, &mut hex, &mut recent);
                        });
                    });
                    self.lighting_recent = recent;
                    if picker_changed {
                        self.profile.config.rgb_color =
                            super::color_picker::rgb_hex(rgb);
                        self.lighting_hsv = hsv;
                        self.lighting_hex = hex;
                        self.lighting_last_rgb = rgb;
                    }
                });
            });
        });

        if let Some(mode) = new_mode {
            self.profile.config.rgb_mode = mode;
            if !protocol::light_mode_supports_single(mode) {
                self.profile.config.rgb_color_mode = 1;
            }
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
            if protocol::light_mode_supports_single(self.profile.config.rgb_mode) || mode == 1 {
                self.profile.config.rgb_color_mode = mode;
            }
        }
        if let Some(clicked) = clicked_key {
            if let Some((x, y)) = positions.get(clicked).copied() {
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
            self.save_profile(tr!(lang, "Saved profile"));
        }
        self.show_dump(ui);
    }

    pub fn tab_settings(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let language_before = lang;
        self.tab_heading(
            ui,
            tr!(lang, "Settings"),
            tr!(
                lang,
                "Device, Application and Profiles — Sleep Time, Debounce, Win Lock, tray, autostart and JSON import/export."
            ),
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
            // ----- Left column: device -----
            card(&mut cols[0], |ui| {
                section_title(ui, tr!(lang, "Device"));
                ui.add_space(5.0);
                egui::Grid::new("device_settings_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new(tr!(lang, "Sleep Time:")).color(TEXT));
                        egui::ComboBox::from_id_salt("sleep_time_option")
                            .selected_text(match self.settings.sleep_time_option {
                                protocol::SLEEP_OPTION_OFF => tr!(lang, "No Sleep"),
                                protocol::SLEEP_OPTION_1_MIN => tr!(lang, "1 min"),
                                protocol::SLEEP_OPTION_5_MIN => tr!(lang, "5 min"),
                                protocol::SLEEP_OPTION_30_MIN => tr!(lang, "30 min"),
                                _ => tr!(lang, "5 min"),
                            })
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for (value, label) in [
                                    (protocol::SLEEP_OPTION_OFF, tr!(lang, "No Sleep")),
                                    (protocol::SLEEP_OPTION_1_MIN, tr!(lang, "1 min")),
                                    (protocol::SLEEP_OPTION_5_MIN, tr!(lang, "5 min")),
                                    (protocol::SLEEP_OPTION_30_MIN, tr!(lang, "30 min")),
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

                        ui.label(RichText::new(tr!(lang, "Debounce / Key Response:")).color(TEXT));
                        egui::ComboBox::from_id_salt("key_response_level")
                            .selected_text(trf!(lang, "{} Level", self.settings.key_response_level))
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for level in protocol::KEY_RESPONSE_MIN..=protocol::KEY_RESPONSE_MAX
                                {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.key_response_level,
                                            level,
                                            trf!(lang, "{} Level", level),
                                        )
                                        .changed()
                                    {
                                        hw_changed = true;
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label(RichText::new(tr!(lang, "Win key lock:")).color(TEXT));
                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(&mut self.settings.win_lock, tr!(lang, "Locked"))
                                .changed()
                            {
                                hw_changed = true;
                                send_win_lock = Some(self.settings.win_lock);
                            }
                            ui.add_space(6.0);
                            muted_label(ui, tr!(lang, "sent immediately"));
                        });
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, tr!(lang, "Send Sleep + Key Response")).clicked() {
                        send_power_settings = true;
                    }
                    if secondary_button(ui, tr!(lang, "Restore defaults (locally)")).clicked() {
                        reset_hw = true;
                    }
                });
                ui.add_space(4.0);
                egui::CollapsingHeader::new(tr!(lang, "Advanced (local only)"))
                    .id_salt("device_advanced")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr!(lang, "Backlight timeout (min):"));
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
                            ui.label(tr!(lang, "Polling rate:"));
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
                            muted_label(ui, tr!(lang, "Not sent by the application"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr!(lang, "Debounce (ms):"));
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
                section_title(ui, tr!(lang, "Application"));
                ui.add_space(4.0);
                let checkboxes: [(usize, &'static str, bool); 5] = [
                    (
                        0,
                        "Close to tray on X; exit: Quit or Ctrl+Q",
                        self.settings.close_to_tray,
                    ),
                    (1, "Start with system", self.settings.autostart_enabled),
                    (2, "Start minimized to tray", self.settings.start_minimized),
                    (
                        3,
                        "Sync TFT clock when the app starts",
                        self.settings.sync_clock_on_start,
                    ),
                    (
                        4,
                        "Sync at login (autostart)",
                        self.settings.autostart_sync_clock,
                    ),
                ];
                for (index, label, value) in checkboxes {
                    let mut flag = value;
                    if ui.checkbox(&mut flag, tr!(lang, label)).changed() {
                        match index {
                            0 => self.settings.close_to_tray = flag,
                            1 => {
                                self.settings.autostart_enabled = flag;
                                autostart_changed = true;
                            }
                            2 => {
                                self.settings.start_minimized = flag;
                                if self.settings.autostart_enabled {
                                    autostart_changed = true;
                                }
                            }
                            3 => self.settings.sync_clock_on_start = flag,
                            4 => {
                                self.settings.autostart_sync_clock = flag;
                                autostart_changed = true;
                            }
                            _ => {}
                        }
                        settings_changed = true;
                    }
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr!(lang, "Menu language:")).color(TEXT));
                    if chip(
                        ui,
                        tr!(lang, "English"),
                        self.settings.language == KeyboardLanguage::English,
                    )
                    .clicked()
                    {
                        self.settings.language = KeyboardLanguage::English;
                        settings_changed = true;
                    }
                    if chip(
                        ui,
                        tr!(lang, "中文"),
                        self.settings.language == KeyboardLanguage::Chinese,
                    )
                    .clicked()
                    {
                        self.settings.language = KeyboardLanguage::Chinese;
                        settings_changed = true;
                    }
                });
                muted_label(ui, tr!(lang, "UI only"));
                ui.add_space(2.0);
                if ui
                    .checkbox(
                        &mut self.dry_run,
                        tr!(lang, "Dry-run — preview frames without sending"),
                    )
                    .changed()
                {
                    self.set_status(if self.dry_run {
                        tr!(lang, "Dry-run enabled: frame sending disabled.")
                    } else {
                        tr!(lang, "Dry-run disabled: frames will be sent.")
                    });
                }
                muted_label(ui, tr!(lang, "Autostart entry managed automatically."));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, tr!(lang, "Save configuration")).clicked() {
                        self.save_config_only();
                    }
                    if secondary_button(ui, tr!(lang, "Apply now")).clicked() {
                        self.apply_profile();
                    }
                });
                muted_label(
                    ui,
                    tr!(
                        lang,
                        "Profile and application settings are stored in the config folder."
                    ),
                );
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            section_title(ui, tr!(lang, "Profiles"));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(trf!(lang, "Active: {}", self.settings.active_profile))
                        .strong()
                        .color(TEXT),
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
                ui.label(RichText::new(tr!(lang, "New profile:")).color(TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_profile_name)
                        .desired_width(150.0)
                        .hint_text(tr!(lang, "e.g. Gaming")),
                );
                if primary_button(ui, tr!(lang, "Add (copy)")).clicked() {
                    add_profile = true;
                }
                ui.separator();
                ui.label(RichText::new(tr!(lang, "Rename:")).color(TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut self.rename_profile_name)
                        .desired_width(150.0)
                        .hint_text(self.settings.active_profile.clone()),
                );
                if secondary_button(ui, tr!(lang, "Rename")).clicked() {
                    rename_profile = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!(lang, "Import/export:")).color(TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut self.io_path)
                        .desired_width(280.0)
                        .hint_text(tr!(lang, "/path/to/profile.json or .toml")),
                );
                if secondary_button(ui, tr!(lang, "Export JSON")).clicked() {
                    export_json = true;
                }
                if secondary_button(ui, tr!(lang, "Import JSON")).clicked() {
                    import_json = true;
                }
                if secondary_button(ui, tr!(lang, "Export TOML")).clicked() {
                    export_toml = true;
                }
                if secondary_button(ui, tr!(lang, "Import TOML")).clicked() {
                    import_toml = true;
                }
            });
            ui.collapsing(tr!(lang, "Preview config.toml"), |ui| {
                match self.profile.config.to_toml() {
                    Ok(text) => {
                        egui::ScrollArea::vertical()
                            .id_salt("config_toml_preview")
                            .max_height(130.0)
                            .show(ui, |ui| ui.monospace(text));
                    }
                    Err(error) => {
                        ui.colored_label(ERROR, trf!(lang, "Profile invalid: {}", error));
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
            let language_changed = self.settings.language != language_before;
            self.save_settings();
            if language_changed {
                let new_lang = self.settings.language;
                if self.dry_run {
                    self.set_status(tr!(
                        new_lang,
                        "Dry-run enabled: frames are previewed only, nothing is sent."
                    ));
                } else {
                    self.set_status(tr!(new_lang, "Ready."));
                }
                ui.ctx().request_repaint();
            }
        }
        if autostart_changed {
            self.apply_autostart();
        }
        if reset_hw {
            let defaults = crate::settings::AppSettings::default();
            self.settings.win_lock = defaults.win_lock;
            self.settings.sleep_time_option = defaults.sleep_time_option;
            self.settings.key_response_level = defaults.key_response_level;
            self.settings.sleep_timeout_min = defaults.sleep_timeout_min;
            self.settings.backlight_timeout_min = defaults.backlight_timeout_min;
            self.settings.polling_rate_hz = defaults.polling_rate_hz;
            self.settings.debounce_ms = defaults.debounce_ms;
            hw_changed = true;
            self.set_status(tr!(lang, "Restored local defaults."));
        }
        if hw_changed {
            self.save_settings();
        }
        if let Some(enabled) = send_win_lock {
            let frames = protocol::win_lock_sequence(enabled);
            self.send_frames(
                &frames,
                if enabled {
                    tr!(lang, "Win key lock: enabled")
                } else {
                    tr!(lang, "Win key lock: disabled")
                },
            );
        }
        if send_power_settings {
            let frames = protocol::power_settings_sequence(
                self.settings.sleep_time_option,
                self.settings.key_response_level,
            );
            let sleep_label = match self.settings.sleep_time_option {
                protocol::SLEEP_OPTION_OFF => tr!(lang, "No Sleep"),
                protocol::SLEEP_OPTION_1_MIN => tr!(lang, "1 min"),
                protocol::SLEEP_OPTION_5_MIN => tr!(lang, "5 min"),
                protocol::SLEEP_OPTION_30_MIN => tr!(lang, "30 min"),
                _ => tr!(lang, "5 min"),
            };
            self.send_frames(
                &frames,
                &trf!(
                    lang,
                    "Sleep Time {} + Key Response {} Level",
                    sleep_label,
                    self.settings.key_response_level
                ),
            );
        }
        self.show_dump(ui);
    }

    pub fn tab_diagnostics(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "Diagnostics"),
            tr!(
                lang,
                "Connection tests, HID tables, systemd --user status, dry-run and readable frame preview."
            ),
        );
        let connected = self.is_connected();
        let mut refresh = false;
        let mut test_conn = false;
        let mut copy_report = false;
        let live = self.live_summary();
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Connection and tests"));
                status_pill(
                    ui,
                    if connected {
                        tr!(lang, "Connected")
                    } else {
                        tr!(lang, "Not detected")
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
                if primary_button(ui, tr!(lang, "Test connection")).clicked() {
                    test_conn = true;
                }
                if secondary_button(ui, tr!(lang, "Refresh devices")).clicked() {
                    refresh = true;
                }
                if secondary_button(ui, tr!(lang, "Copy diagnostic report")).clicked() {
                    copy_report = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(
                        &mut self.dry_run,
                        tr!(lang, "Dry-run — preview frames without sending"),
                    )
                    .changed()
                {
                    self.set_status(if self.dry_run {
                        tr!(lang, "Dry-run enabled: frame sending disabled.")
                    } else {
                        tr!(lang, "Dry-run disabled: frames will be sent.")
                    });
                }
                muted_label(
                    ui,
                    if self.dry_run {
                        tr!(lang, "Sending to the device is disabled.")
                    } else {
                        tr!(lang, "Send buttons use the selected HID interface.")
                    },
                );
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let label = if live.fresh(std::time::Duration::from_millis(1200)) {
                    tr!(lang, "Reading colours from the keyboard")
                } else {
                    tr!(lang, "Live sync idle")
                };
                badge(ui, label, if live.connected { OK } else { MUTED });
                ui.label(
                    RichText::new(trf!(
                        lang,
                        "{} frames received · {} keys tracked · {} cycles",
                        live.frames,
                        live.lit_keys,
                        live.cycles
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
            });
        });
        if test_conn {
            self.test_connection();
        }
        if refresh {
            self.refresh_devices();
            self.refresh_units();
            self.set_status(tr!(lang, "Refreshed HID devices and systemd services."));
        }
        if copy_report {
            let report = self.diagnostics_report();
            ui.ctx().copy_text(report);
            self.set_status(tr!(lang, "Diagnostic report copied to clipboard."));
        }

        ui.add_space(10.0);
        let mut clicked_path: Option<String> = None;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "HID interfaces (/dev/hidraw*)"));
                if secondary_button(ui, tr!(lang, "Refresh")).clicked() {
                    refresh = true;
                }
            });
            ui.add_space(4.0);
            if self.interfaces.is_empty() {
                ui.colored_label(
                    ERROR,
                    tr!(
                        lang,
                        "No Ajazz AK820 Pro detected (VID 0c45, PID 8009/800a/fdfd)."
                    ),
                );
                muted_label(
                    ui,
                    tr!(lang, "Check the USB connection / dongle and the udev rule."),
                );
            } else {
                let auto_selected =
                    device::select_control(&self.interfaces).map(|iface| iface.path.clone());
                egui::Grid::new("device_grid")
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for header in [
                            tr!(lang, "Select"),
                            tr!(lang, "Path"),
                            "VID:PID",
                            tr!(lang, "Interface"),
                            "Usage page/usage",
                            tr!(lang, "Product"),
                        ] {
                            ui.label(RichText::new(header).strong().color(TEXT));
                        }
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
                    tr!(
                        lang,
                        "By default the control collection is selected (0xFF13 -> 0xFF68 -> vendor). Manual selection is used when sending frames."
                    ),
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
                section_title(ui, tr!(lang, "systemd --user services"));
                if secondary_button(ui, tr!(lang, "Refresh status")).clicked() {
                    refresh_units = true;
                }
            });
            ui.add_space(4.0);
            egui::Grid::new("units_grid")
                .num_columns(3)
                .striped(true)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for header in [
                        tr!(lang, "Unit"),
                        tr!(lang, "State (raw)"),
                        tr!(lang, "Summary"),
                    ] {
                        ui.label(RichText::new(header).strong().color(TEXT));
                    }
                    ui.end_row();
                    ui.monospace("ak820-sync.timer");
                    ui.monospace(format!("{} / {}", self.timer.active, self.timer.enabled));
                    if self.timer.is_enabled() && self.timer.is_active() {
                        badge(ui, tr!(lang, "active"), OK);
                    } else {
                        badge(ui, tr!(lang, "inactive"), WARN);
                    }
                    ui.end_row();
                    ui.monospace("ak820-sync.service");
                    ui.monospace(format!(
                        "{} / {}",
                        self.service.active, self.service.enabled
                    ));
                    ui.label(
                        RichText::new(trf!(lang, "active={}", self.service.active)).color(TEXT),
                    );
                    ui.end_row();
                });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, tr!(lang, "Sync time now")).clicked() {
                    self.sync_time_now();
                }
                if secondary_button(ui, tr!(lang, "Enable timer (enable --now)")).clicked() {
                    self.enable_timer();
                }
                if secondary_button(ui, tr!(lang, "Disable timer (disable --now)")).clicked() {
                    self.disable_timer();
                }
            });
            muted_label(
                ui,
                tr!(
                    lang,
                    "Clock sync: at startup (oneshot timer 5 s after session start) and when the keyboard is plugged in (udev)."
                ),
            );
        });
        if refresh_units {
            self.refresh_units();
            self.set_status(tr!(lang, "systemd --user service status refreshed."));
        }

        ui.add_space(10.0);
        let mut preview_time = false;
        let mut preview_lighting = false;
        let mut preview_per_key = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Frame preview"));
                badge(ui, tr!(lang, "dry-run preview"), MUTED);
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, tr!(lang, "Time sync frames")).clicked() {
                    preview_time = true;
                }
                if secondary_button(ui, tr!(lang, "Lighting frames")).clicked() {
                    preview_lighting = true;
                }
                if secondary_button(ui, tr!(lang, "Per-key RGB frames")).clicked() {
                    preview_per_key = true;
                }
                if let Some(dump) = self.last_dump.clone() {
                    if secondary_button(ui, tr!(lang, "Copy frames")).clicked() {
                        ui.ctx().copy_text(dump);
                        self.set_status(tr!(lang, "Frames copied to clipboard."));
                    }
                }
            });
            ui.add_space(4.0);
            if let Some(dump) = self.last_dump.clone() {
                render_frame_dump(ui, &dump);
            } else {
                muted_label(
                    ui,
                    tr!(
                        lang,
                        "No frame preview — pick a frame category above or run an action in dry-run."
                    ),
                );
            }
        });
        if preview_time {
            let frames =
                protocol::time_sequence(self.profile.config.tft.slot, DateTime::now_local());
            self.last_dump = Some(crate::apply::frame_dump(&frames));
            self.set_status(trf!(
                lang,
                "Time sync frame preview: {} frames (nothing sent).",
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
                self.set_status(trf!(
                    lang,
                    "Lighting frame preview: {} frames (nothing sent).",
                    frames.len()
                ));
            } else {
                self.set_error(tr!(lang, "Invalid RGB colour in profile."));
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
                    self.set_status(trf!(
                        lang,
                        "Per-key RGB frame preview: {} frames (nothing sent).",
                        frames.len()
                    ));
                }
                Err(error) => self.set_error(format!("Per-Key RGB: {error}")),
            }
        }
    }

    pub fn tab_about(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        self.tab_heading(
            ui,
            tr!(lang, "About"),
            tr!(
                lang,
                "AK820-Linux — native Linux app for the Ajazz AK820 Pro, updates and changelog."
            ),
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
                    ui.label(
                        RichText::new("AK820-Linux")
                            .size(21.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        RichText::new(trf!(
                            lang,
                            "Version {} · GPL-3.0-or-later",
                            APP_VERSION
                        ))
                        .color(TEXT),
                    );
                    ui.label(
                        RichText::new(tr!(
                            lang,
                            "Ajazz AK820 Pro configurator: RGB lighting, per-key RGB, 128×128 TFT screen, keys and macros, profiles, tray, autostart and updates verified with SHA-256 and Ed25519."
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(
                    tr!(lang, "GitHub: Atom-66/AK820-Linux"),
                    "https://github.com/Atom-66/AK820-Linux",
                );
                ui.separator();
                ui.hyperlink_to(
                    tr!(lang, "Website: ak820.atomcode.pl"),
                    "https://ak820.atomcode.pl",
                );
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
        let restart_path = match &self.update.outcome {
            Some(InstallOutcome::RestartRequired { installed_path }) => {
                Some(installed_path.clone())
            }
            _ => None,
        };
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, tr!(lang, "Updates (GitHub Releases)"));
                if self.settings.updates_auto_check {
                    badge(ui, tr!(lang, "auto every 6 h"), OK);
                } else {
                    badge(ui, tr!(lang, "auto disabled"), MUTED);
                }
            });
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut self.settings.updates_auto_check,
                    tr!(lang, "Automatically check for updates in the background"),
                )
                .changed()
            {
                auto_changed = true;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, tr!(lang, "Check now")).clicked() {
                    check_now = true;
                }
                if self.update.checking {
                    ui.spinner();
                    ui.label(tr!(lang, "Checking…"));
                }
                if self.update.installing {
                    ui.spinner();
                    ui.label(tr!(lang, "Installing…"));
                }
                ui.label(
                    RichText::new(trf!(lang, "Current version: v{}", APP_VERSION)).color(TEXT),
                );
                let method = self
                    .update
                    .check
                    .as_ref()
                    .map(|check| check.install_method.label())
                    .unwrap_or_else(|| update::detect_install_method().label());
                badge(ui, &trf!(lang, "Method: {}", method), MUTED);
            });
            if !self.update.status.is_empty() {
                ui.label(RichText::new(&self.update.status).color(TEXT));
            }
            if let Some(error) = &self.update.error {
                ui.colored_label(ERROR, error);
            }
            if let Some(path) = &restart_path {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    badge(ui, tr!(lang, "Update complete."), OK);
                    ui.label(
                        RichText::new(trf!(lang, "Installed new version: {}", path.display()))
                            .strong()
                            .color(TEXT),
                    );
                    if primary_button(ui, tr!(lang, "Restart now")).clicked() {
                        restart_now = true;
                    }
                    muted_label(ui, tr!(lang, "Restart to use the new version."));
                });
            }
            if let Some(check) = &self.update.check {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&check.release.name).strong().color(TEXT));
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
                                ui.label(RichText::new(line).size(12.0).color(TEXT));
                            }
                        });
                }
                if let Some(asset) = &check.asset {
                    ui.label(
                        RichText::new(trf!(lang, "Package: {}", asset.name))
                            .size(11.5)
                            .color(MUTED),
                    );
                }
                if check.newer {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if restart_path.is_some() {
                            if primary_button(ui, tr!(lang, "Restart now")).clicked() {
                                restart_now = true;
                            }
                        } else {
                            let can_install = !self.update.installing && check.asset.is_some();
                            if ui
                                .add_enabled(
                                    can_install,
                                    egui::Button::new(
                                        RichText::new(tr!(lang, "Update"))
                                            .color(Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(ACCENT),
                                )
                                .clicked()
                            {
                                install_now = true;
                            }
                        }
                        if check.asset.is_none() && restart_path.is_none() {
                            ui.colored_label(
                                WARN,
                                tr!(
                                    lang,
                                    "No package for this install method — download manually from GitHub Releases."
                                ),
                            );
                        }
                        ui.hyperlink_to(
                            tr!(lang, "Release on GitHub"),
                            &check.release.html_url,
                        );
                    });
                } else {
                    ui.colored_label(OK, tr!(lang, "You have the latest version."));
                }
            }
            if let Some(outcome) = &self.update.outcome {
                match outcome {
                    InstallOutcome::RestartRequired { .. } => {}
                    InstallOutcome::ManualDownload { path, instructions } => {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(tr!(lang, "Package ready (verification complete):"));
                        ui.monospace(path.display().to_string());
                        ui.label(instructions);
                    }
                }
            }
            ui.add_space(6.0);
            muted_label(
                ui,
                &trf!(
                    lang,
                    "Packages are verified with the SHA-256 checksum from SHA256SUMS and the Ed25519 signature (SHA256SUMS.sig). Download folder: {}",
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
            section_title(ui, tr!(lang, "Changelog"));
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

#[cfg(test)]
mod preview_tests {
    use super::*;
    use crate::live_rgb::{LiveRgbState, STATIC_RED_REPLAY_FRAMES};
    use crate::protocol::decode_color_report;
    use std::cell::Cell;

    fn decode_hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    fn live_red_state() -> LiveRgbState {
        let mut state = LiveRgbState::default();
        let now = Instant::now();
        for hex in STATIC_RED_REPLAY_FRAMES {
            let raw = decode_hex(hex);
            let entries = decode_color_report(&raw).expect("captured block");
            assert!(state.apply_entries(&entries, now));
        }
        assert!(state.live_connected());
        state
    }

    #[test]
    fn live_colours_win_verbatim_for_every_effect_and_colour_mode() {
        let state = live_red_state();
        let live = state.colors;
        let ids = model::key_ids();
        assert_eq!(
            ids.iter()
                .filter(|id| protocol::gui_key_light_index(id).is_some())
                .count(),
            81
        );
        assert!(state.key_colors().values().all(|rgb| *rgb == [0xa8, 0, 0]));
        let simulated_calls = Cell::new(0usize);
        for mode in 0..20u8 {
            for color_mode in [0u8, 1] {
                for (index, id) in ids.iter().enumerate() {
                    let (source, rgb) = preview_key_color(Some(&live), true, id, || {
                        simulated_calls.set(simulated_calls.get() + 1);
                        lighting::preview_color_xy(
                            mode,
                            [255, 122, 0],
                            color_mode,
                            5,
                            3,
                            0,
                            0.5,
                            0.4,
                            0.4,
                            index,
                            ids.len(),
                        )
                    });
                    assert_eq!(source, PreviewSource::LiveKeyboard);
                    assert!(source.live_connected());
                    assert!(!source.using_fallback());
                    assert_eq!(source.badge(), "Live from keyboard");
                    let expected = protocol::gui_key_light_index(id)
                        .map(|index| live[index as usize])
                        .unwrap_or([0, 0, 0]);
                    assert_eq!(rgb, Some(expected), "mode {mode} cm {color_mode} key {id}");
                }
            }
        }
        assert_eq!(
            simulated_calls.get(),
            0,
            "live preview must never invoke simulated palettes"
        );
    }

    #[test]
    fn connected_without_live_data_waits_instead_of_showing_fallback_palette() {
        let calls = Cell::new(0usize);
        let (source, rgb) = preview_key_color(None, true, "a", || {
            calls.set(calls.get() + 1);
            [255, 122, 0]
        });
        assert_eq!(source, PreviewSource::WaitingForLive);
        assert_eq!(rgb, None);
        assert!(!source.live_connected());
        assert!(!source.using_fallback());
        assert_eq!(
            source.color_source(),
            "connected-waiting-for-live-GET_FEATURE"
        );
        assert_eq!(source.badge(), "Waiting for live GET_FEATURE");
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn offline_preview_is_explicitly_labelled_offline_fallback() {
        let (source, rgb) = preview_key_color(None, false, "a", || [255, 122, 0]);
        assert_eq!(source, PreviewSource::OfflineFallback);
        assert_eq!(rgb, Some([255, 122, 0]));
        assert!(!source.live_connected());
        assert!(source.using_fallback());
        assert_eq!(source.badge(), "OFFLINE FALLBACK");
        assert_eq!(source.color_source(), "offline-fallback-palette");
    }

    #[test]
    fn calibrated_palette_label_is_gone_from_translations() {
        assert!(!crate::gui::i18n::ALL_TRANSLATIONS
            .iter()
            .any(|(en, _)| *en == "Calibrated palette"));
        assert!(crate::gui::i18n::ALL_TRANSLATIONS
            .iter()
            .any(|(en, _)| *en == "OFFLINE FALLBACK"));
    }
}
