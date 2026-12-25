//! Native egui GUI for AK820-Linux — Azzaz-inspired dark theme, sidebar,
//! live RGB/TFT previews, keymap/macros, tray, autostart and updates.

mod keyboard;
mod tabs;
mod tft_tab;
mod theme;
mod tray;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::autostart;
use crate::config::Config;
use crate::device;
use crate::model::{
    self, profile_json_path, profiles_dir, sanitize_profile_name, Layer, ProfileData,
};
use crate::protocol::{self, DateTime, Frame};
use crate::settings::AppSettings;
use crate::tft;
use crate::update::{self, InstallOutcome, UpdateCheck};
use eframe::egui::{self, RichText, Stroke};

use theme::*;
use tray::{TrayEvent, TrayHandle};

const APP_ICON_PNG: &[u8] = include_bytes!("../../packaging/icons/ak820-linux-256.png");
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn load_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
    Some(ctx.load_texture("ak820-linux-icon", color, egui::TextureOptions::LINEAR))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Lighting,
    Tft,
    Keys,
    Settings,
    Diagnostics,
    About,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Overview,
        Tab::Lighting,
        Tab::Tft,
        Tab::Keys,
        Tab::Settings,
        Tab::Diagnostics,
        Tab::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Przegląd",
            Tab::Lighting => "Podświetlenie",
            Tab::Tft => "Ekranik TFT",
            Tab::Keys => "Klawisze & Makra",
            Tab::Settings => "Ustawienia",
            Tab::Diagnostics => "Diagnostyka",
            Tab::About => "O aplikacji / Aktualizacje",
        }
    }
}

#[derive(Clone)]
pub struct UnitStatus {
    pub active: String,
    pub enabled: String,
}

impl UnitStatus {
    fn fetch(unit: &str) -> Self {
        Self {
            active: systemctl(&["is-active", unit]),
            enabled: systemctl(&["is-enabled", unit]),
        }
    }

    fn is_active(&self) -> bool {
        self.active == "active"
    }

    fn is_enabled(&self) -> bool {
        self.enabled == "enabled"
    }
}

pub fn systemctl(args: &[&str]) -> String {
    match Command::new("systemctl").arg("--user").args(args).output() {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if text.is_empty() {
                let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                if err.is_empty() {
                    format!("exit {}", output.status.code().unwrap_or(-1))
                } else {
                    err
                }
            } else {
                text
            }
        }
        Err(error) => format!("niedostępny ({error})"),
    }
}

pub struct TftState {
    pub path_input: String,
    pub export_path: String,
    pub source: Option<Vec<tft::RawFrame>>,
    pub source_frames: usize,
    pub error: Option<String>,
    pub fit: tft::FitMode,
    pub brightness: i32,
    pub contrast: i32,
    pub speed: f32,
    pub frame_limit: usize,
    pub zoom: usize,
    pub playing: bool,
    pub frame_index: usize,
    pub last_frame_at: Instant,
    pub doc: tft::TftDocument,
    pub mode_preview: bool,
    pub grid: bool,
    pub brush_mode: bool,
    pub brush_size: u32,
    pub text_input: String,
    pub font_size: u32,
    pub color: [u8; 3],
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub canvas_texture: Option<egui::TextureHandle>,
    pub canvas_key: Option<(usize, u64)>,
    pub frame_versions: Vec<u64>,
    pub thumb_textures: Vec<Option<egui::TextureHandle>>,
    pub thumb_versions: Vec<u64>,
    pub last_paint: Option<(i32, i32)>,
    pub stroke_active: bool,
    pub saved_gif_path: String,
}

impl Default for TftState {
    fn default() -> Self {
        Self {
            path_input: String::new(),
            export_path: "~/ak820-tft-export.gif".to_owned(),
            source: None,
            source_frames: 0,
            error: None,
            fit: tft::FitMode::Fit,
            brightness: 0,
            contrast: 0,
            speed: 1.0,
            frame_limit: tft::TFT_MAX_FRAMES,
            zoom: 2,
            playing: true,
            frame_index: 0,
            last_frame_at: Instant::now(),
            doc: tft::TftDocument::blank_document(),
            mode_preview: false,
            grid: false,
            brush_mode: false,
            brush_size: 1,
            text_input: String::new(),
            font_size: 16,
            color: [255, 122, 0],
            hue: 28.0,
            sat: 1.0,
            val: 1.0,
            canvas_texture: None,
            canvas_key: None,
            frame_versions: Vec::new(),
            thumb_textures: Vec::new(),
            thumb_versions: Vec::new(),
            last_paint: None,
            stroke_active: false,
            saved_gif_path: String::new(),
        }
    }
}

impl TftState {
    pub fn options(&self) -> tft::TftOptions {
        tft::TftOptions {
            fit: self.fit,
            brightness: self.brightness,
            contrast: self.contrast,
            speed: self.speed,
            frame_limit: self.frame_limit,
        }
        .clamped()
    }

    pub fn reset_caches(&mut self) {
        self.canvas_texture = None;
        self.canvas_key = None;
        self.thumb_textures.clear();
        self.thumb_versions.clear();
        self.frame_versions = vec![0; self.doc.frame_count()];
    }

    pub fn invalidate_frame(&mut self, index: usize) {
        while self.frame_versions.len() < self.doc.frame_count() {
            self.frame_versions.push(0);
        }
        if index < self.frame_versions.len() {
            self.frame_versions[index] = self.frame_versions[index].wrapping_add(1);
        }
        self.canvas_key = None;
    }

    pub fn invalidate_all(&mut self) {
        self.canvas_key = None;
        self.thumb_textures.clear();
        self.thumb_versions.clear();
        self.frame_versions = vec![0; self.doc.frame_count()];
    }

    pub fn sync_structure(&mut self) {
        if self.frame_versions.len() != self.doc.frame_count() {
            self.invalidate_all();
        }
        self.doc.clamp_selected();
    }

    pub fn reprocess(&mut self, _ctx: &egui::Context) {
        if let Some(source) = &self.source {
            self.doc = tft::TftDocument::from_raw(source, self.options());
            self.error = None;
        }
        self.frame_index = 0;
        self.last_frame_at = Instant::now();
        self.mode_preview = false;
        self.reset_caches();
    }

    pub fn displayed_index(&mut self, ctx: &egui::Context) -> usize {
        self.doc.clamp_selected();
        if !self.mode_preview {
            return self.doc.selected;
        }
        let total = self.doc.frame_count();
        if self.frame_index >= total {
            self.frame_index = 0;
        }
        if self.playing && total > 1 {
            let delay = self.doc.frames[self.frame_index].delay_ms.max(20);
            let elapsed = self.last_frame_at.elapsed().as_millis() as u32;
            if elapsed >= delay {
                self.frame_index = (self.frame_index + 1) % total;
                self.last_frame_at = Instant::now();
            }
            let remaining = delay.saturating_sub(self.last_frame_at.elapsed().as_millis() as u32);
            ctx.request_repaint_after(Duration::from_millis(remaining.max(10) as u64));
        }
        self.frame_index
    }

    pub fn ensure_canvas_texture(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<egui::TextureId> {
        self.doc.clamp_selected();
        while self.frame_versions.len() < self.doc.frame_count() {
            self.frame_versions.push(0);
        }
        let index = index.min(self.doc.frame_count().saturating_sub(1));
        let version = self.frame_versions.get(index).copied().unwrap_or(0);
        if self.canvas_key == Some((index, version)) && self.canvas_texture.is_some() {
            return self.canvas_texture.as_ref().map(|t| t.id());
        }
        let frame = &self.doc.frames[index];
        let image =
            egui::ColorImage::from_rgba_unmultiplied([tft::TFT_SIZE, tft::TFT_SIZE], &frame.rgba);
        self.canvas_texture =
            Some(ctx.load_texture("tft_canvas", image, egui::TextureOptions::NEAREST));
        self.canvas_key = Some((index, version));
        self.canvas_texture.as_ref().map(|t| t.id())
    }

    pub fn ensure_thumb(&mut self, ctx: &egui::Context, index: usize) -> Option<egui::TextureId> {
        if index >= self.doc.frame_count() {
            return None;
        }
        while self.frame_versions.len() < self.doc.frame_count() {
            self.frame_versions.push(0);
        }
        while self.thumb_textures.len() < self.doc.frame_count() {
            self.thumb_textures.push(None);
            self.thumb_versions.push(u64::MAX);
        }
        self.thumb_textures.truncate(self.doc.frame_count());
        self.thumb_versions.truncate(self.doc.frame_count());
        let version = self.frame_versions[index];
        if self.thumb_versions[index] == version && self.thumb_textures[index].is_some() {
            return self.thumb_textures[index].as_ref().map(|t| t.id());
        }
        const THUMB: usize = 32;
        let frame = &self.doc.frames[index];
        let mut pixels = vec![0u8; THUMB * THUMB * 4];
        for y in 0..THUMB {
            for x in 0..THUMB {
                let sx = (x * tft::TFT_SIZE / THUMB).min(tft::TFT_SIZE - 1);
                let sy = (y * tft::TFT_SIZE / THUMB).min(tft::TFT_SIZE - 1);
                let src = (sy * tft::TFT_SIZE + sx) * 4;
                let dst = (y * THUMB + x) * 4;
                pixels[dst..dst + 4].copy_from_slice(&frame.rgba[src..src + 4]);
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([THUMB, THUMB], &pixels);
        self.thumb_textures[index] = Some(ctx.load_texture(
            format!("tft_thumb_{index}"),
            image,
            egui::TextureOptions::NEAREST,
        ));
        self.thumb_versions[index] = version;
        self.thumb_textures[index].as_ref().map(|t| t.id())
    }

    pub fn load(&mut self, path: &str, ctx: &egui::Context) {
        self.path_input = path.to_owned();
        self.error = None;
        self.source = None;
        self.source_frames = 0;
        if path.trim().is_empty() {
            self.error = Some("Nie wybrano pliku.".to_owned());
            return;
        }
        match tft::load_animation(Path::new(path.trim())) {
            Ok(frames) => {
                self.source_frames = frames.len();
                self.frame_limit = self.frame_limit.min(frames.len()).max(1);
                self.doc = tft::TftDocument::from_raw(&frames, self.options());
                self.source = Some(frames);
                self.frame_index = 0;
                self.last_frame_at = Instant::now();
                self.playing = self.source_frames > 1;
                self.mode_preview = false;
                self.reset_caches();
                let _ = ctx;
            }
            Err(error) => {
                self.doc = tft::TftDocument::blank_document();
                self.error = Some(error);
                self.reset_caches();
            }
        }
    }
}

pub enum UpdateMsg {
    CheckDone(Result<Box<UpdateCheck>, String>),
    Progress(String),
    Installed(Result<InstallOutcome, String>),
}

pub struct UpdateState {
    pub tx: mpsc::Sender<UpdateMsg>,
    pub rx: mpsc::Receiver<UpdateMsg>,
    pub checking: bool,
    pub installing: bool,
    pub check: Option<UpdateCheck>,
    pub error: Option<String>,
    pub status: String,
    pub outcome: Option<InstallOutcome>,
    pub last_attempt: Option<Instant>,
}

impl UpdateState {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            checking: false,
            installing: false,
            check: None,
            error: None,
            status: String::new(),
            outcome: None,
            last_attempt: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KmKind {
    Key,
    Combo,
    Media,
    Mouse,
    Disabled,
    Macro,
}

pub struct GuiApp {
    pub icon_texture: Option<egui::TextureHandle>,
    pub config_path: PathBuf,
    pub config_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub profile: ProfileData,
    pub saved_profile: ProfileData,
    pub settings: AppSettings,
    pub profiles: Vec<String>,
    pub tab: Tab,
    pub status: String,
    pub status_error: bool,
    pub dry_run: bool,
    pub last_dump: Option<String>,
    pub interfaces: Vec<device::Interface>,
    pub selected_device_path: Option<String>,
    pub timer: UnitStatus,
    pub service: UnitStatus,
    pub tft: TftState,
    pub update: UpdateState,
    pub tray: TrayHandle,
    pub hidden: bool,
    pub hide_on_first_frame: bool,
    pub quitting: bool,
    // Keymap editor
    pub layer: Layer,
    pub selected_key: Option<String>,
    pub km_kind: KmKind,
    pub km_key: String,
    pub km_key_hint: String,
    pub km_mods: [bool; 4],
    pub km_media: String,
    pub km_mouse: String,
    pub km_macro_id: String,
    // Macro editor
    pub selected_macro: Option<String>,
    pub new_macro_name: String,
    pub macro_event_kind: model::EventKind,
    pub macro_event_key: String,
    pub macro_event_delay: u32,
    // RGB per-key paint mode
    pub paint_per_key: bool,
    // Lighting reactive preview pulse
    pub preview_pulse_origin: (f32, f32),
    pub preview_pulse_started: Option<Instant>,
    // Profile UI inputs
    pub new_profile_name: String,
    pub io_path: String,
}

impl GuiApp {
    fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        theme::apply(&cc.egui_ctx);
        let config_path = Config::default_path();
        let config_dir = config_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let profiles_dir = profiles_dir(&config_dir);
        let settings_path = AppSettings::path_in(&config_dir);
        let mut init_error: Option<String> = None;
        let mut settings = match AppSettings::load(&settings_path) {
            Ok(Some(settings)) => settings,
            Ok(None) => AppSettings::default(),
            Err(error) => {
                init_error = Some(error);
                AppSettings::default()
            }
        };
        if settings.active_profile.trim().is_empty() {
            settings.active_profile = "default".to_owned();
        }
        let profile_path = profile_json_path(&profiles_dir, &settings.active_profile)
            .unwrap_or_else(|_| profiles_dir.join("default.json"));
        let mut profile = if profile_path.is_file() {
            match ProfileData::load_json(&profile_path) {
                Ok(profile) => profile,
                Err(error) => {
                    init_error = Some(error);
                    ProfileData::default()
                }
            }
        } else {
            match Config::load_migrating(&config_path) {
                Ok(Some(config)) => ProfileData {
                    config,
                    ..Default::default()
                },
                Ok(None) => ProfileData::default(),
                Err(error) => {
                    init_error = Some(error);
                    ProfileData::default()
                }
            }
        };
        if profile.tft_clock_style.trim().is_empty() {
            profile.tft_clock_style = settings.tft_clock_style.clone();
        } else {
            settings.tft_clock_style = profile.tft_clock_style.clone();
        }
        let mut profiles = profiles_dir_names(&profiles_dir);
        if !profiles.contains(&settings.active_profile) {
            profiles.push(settings.active_profile.clone());
        }
        let tray = tray::start(Some(cc.egui_ctx.clone()));
        tray.shared
            .set_profiles(profiles.clone(), &settings.active_profile);
        let icon_texture = load_icon_texture(&cc.egui_ctx);
        let mut app = Self {
            icon_texture,
            config_path,
            config_dir,
            profiles_dir,
            saved_profile: profile.clone(),
            profile,
            settings,
            profiles,
            tab: Tab::Overview,
            status: "Gotowe.".to_owned(),
            status_error: false,
            dry_run: false,
            last_dump: None,
            interfaces: Vec::new(),
            selected_device_path: None,
            timer: UnitStatus {
                active: "?".to_owned(),
                enabled: "?".to_owned(),
            },
            service: UnitStatus {
                active: "?".to_owned(),
                enabled: "?".to_owned(),
            },
            tft: TftState::default(),
            update: UpdateState::new(),
            tray,
            hidden: start_hidden,
            hide_on_first_frame: start_hidden,
            quitting: false,
            layer: Layer::Base,
            selected_key: None,
            km_kind: KmKind::Key,
            km_key: String::new(),
            km_key_hint: "np. Esc".to_owned(),
            km_mods: [false; 4],
            km_media: "MediaPlayPause".to_owned(),
            km_mouse: "Left".to_owned(),
            km_macro_id: String::new(),
            selected_macro: None,
            new_macro_name: "Nowe makro".to_owned(),
            macro_event_kind: model::EventKind::KeyDown,
            macro_event_key: String::new(),
            macro_event_delay: 20,
            paint_per_key: false,
            preview_pulse_origin: (0.5, 0.45),
            preview_pulse_started: None,
            new_profile_name: String::new(),
            io_path: String::new(),
        };
        if let Some(error) = init_error {
            app.set_error(format!("Błąd konfiguracji: {error}"));
        }
        app.refresh_devices();
        app.refresh_units();
        let last_image = app.profile.config.tft.last_image.clone();
        app.tft.path_input = last_image.clone();
        if !last_image.trim().is_empty() {
            app.tft.load(&last_image, &cc.egui_ctx);
        }
        if app.settings.sync_clock_on_start {
            app.sync_time_now();
            if !app.status_error {
                app.status = format!("Start: {}", app.status);
            }
        }
        app
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_error = false;
    }

    pub fn set_error(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_error = true;
    }

    pub fn refresh_devices(&mut self) {
        match device::api() {
            Ok(api) => {
                self.interfaces = device::find_interfaces(&api);
                if let Some(selected) = &self.selected_device_path {
                    if !self
                        .interfaces
                        .iter()
                        .any(|iface| &iface.path_display() == selected)
                    {
                        self.selected_device_path = None;
                    }
                }
            }
            Err(error) => {
                self.interfaces.clear();
                self.selected_device_path = None;
                self.set_error(error);
            }
        }
    }

    pub fn refresh_units(&mut self) {
        self.timer = UnitStatus::fetch("ak820-sync.timer");
        self.service = UnitStatus::fetch("ak820-sync.service");
    }

    pub fn save_settings(&mut self) {
        self.settings.clamp_values();
        self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
        let path = AppSettings::path_in(&self.config_dir);
        match self.settings.save(&path) {
            Ok(()) => {}
            Err(error) => self.set_error(error),
        }
        self.tray
            .shared
            .set_profiles(self.profiles.clone(), &self.settings.active_profile);
    }

    pub fn save_profile(&mut self, note: &str) -> bool {
        if let Err(error) = self.profile.validate() {
            self.set_error(format!("Nieprawidłowy profil: {error}"));
            return false;
        }
        let name = sanitize_profile_name(&self.settings.active_profile)
            .unwrap_or_else(|_| "default".to_owned());
        self.settings.active_profile = name.clone();
        self.profile.tft_clock_style = self.settings.tft_clock_style.clone();
        if let Err(error) = self.profile.config.save(&self.config_path) {
            self.set_error(error);
            return false;
        }
        let profile_path = profile_json_path(&self.profiles_dir, &name)
            .unwrap_or_else(|_| self.profiles_dir.join("default.json"));
        if let Err(error) = self.profile.save_json(&profile_path) {
            self.set_error(error);
            return false;
        }
        self.saved_profile = self.profile.clone();
        if !self.profiles.contains(&name) {
            self.profiles.push(name.clone());
            self.profiles.sort();
        }
        self.save_settings();
        self.set_status(format!(
            "{note} — profil '{name}' i {}",
            self.config_path.display()
        ));
        true
    }

    pub fn save_config_only(&mut self) {
        if let Err(error) = self.profile.validate() {
            self.set_error(format!("Nieprawidłowy profil: {error}"));
            return;
        }
        match self.profile.config.save(&self.config_path) {
            Ok(()) => {
                self.saved_profile.config = self.profile.config.clone();
                self.set_status(format!(
                    "Zapisano konfigurację: {}",
                    self.config_path.display()
                ));
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn switch_profile(&mut self, name: &str) {
        if name == self.settings.active_profile {
            return;
        }
        if self.profile != self.saved_profile && !self.save_profile("Zapisano bieżący profil") {
            return;
        }
        let name = match sanitize_profile_name(name) {
            Ok(name) => name,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        let path = profile_json_path(&self.profiles_dir, &name)
            .unwrap_or_else(|_| self.profiles_dir.join("default.json"));
        let profile = if path.is_file() {
            match ProfileData::load_json(&path) {
                Ok(profile) => profile,
                Err(error) => {
                    self.set_error(error);
                    return;
                }
            }
        } else {
            ProfileData::default()
        };
        self.profile = profile;
        self.settings.active_profile = name.clone();
        self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
        self.saved_profile = self.profile.clone();
        if !self.profiles.contains(&name) {
            self.profiles.push(name.clone());
            self.profiles.sort();
        }
        let _ = self.profile.config.save(&self.config_path);
        self.save_settings();
        self.selected_key = None;
        self.selected_macro = None;
        let last_image = self.profile.config.tft.last_image.clone();
        self.tft.path_input = last_image.clone();
        self.tft.source = None;
        self.tft.doc = tft::TftDocument::blank_document();
        self.tft.error = None;
        self.tft.reset_caches();
        self.set_status(format!("Przełączono profil: {name}"));
    }

    pub fn apply_autostart(&mut self) {
        let result = if self.settings.autostart_enabled {
            let exe = std::env::current_exe()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "ak820-linux".to_owned());
            autostart::enable(
                &autostart::config_home(),
                &exe,
                self.settings.start_minimized,
            )
        } else {
            autostart::disable(&autostart::config_home())
        };
        match result {
            Ok(()) => {
                let state = if self.settings.autostart_enabled {
                    "włączony"
                } else {
                    "wyłączony"
                };
                self.set_status(format!(
                    "Autostart {state} ({})",
                    autostart::desktop_file_path(&autostart::config_home()).display()
                ));
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn add_profile(&mut self) {
        let name = match sanitize_profile_name(&self.new_profile_name) {
            Ok(name) => name,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        let path = match profile_json_path(&self.profiles_dir, &name) {
            Ok(path) => path,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        if path.exists() || self.profiles.contains(&name) {
            self.set_error(format!("Profil '{name}' już istnieje."));
            return;
        }
        if self.profile != self.saved_profile && !self.save_profile("Zapisano bieżący profil") {
            return;
        }
        let cloned = self.profile.clone();
        if let Err(error) = cloned.save_json(&path) {
            self.set_error(error);
            return;
        }
        self.profiles.push(name.clone());
        self.profiles.sort();
        self.settings.active_profile = name.clone();
        self.profile = cloned;
        self.saved_profile = self.profile.clone();
        self.save_settings();
        self.new_profile_name.clear();
        self.set_status(format!("Dodano profil '{name}' (kopia bieżącego)"));
    }

    pub fn export_profile_json(&mut self, path: &str) {
        let path = expand_path(path);
        let result = self.profile.validate().and_then(|()| {
            let text = self.profile.to_json()?;
            std::fs::write(&path, text)
                .map_err(|err| format!("Nie można zapisać {}: {err}", path.display()))
        });
        match result {
            Ok(()) => self.set_status(format!("Wyeksportowano JSON: {}", path.display())),
            Err(error) => self.set_error(error),
        }
    }

    pub fn export_profile_toml(&mut self, path: &str) {
        let path = expand_path(path);
        let result = self.profile.config.to_toml().and_then(|text| {
            std::fs::write(&path, text)
                .map_err(|err| format!("Nie można zapisać {}: {err}", path.display()))
        });
        match result {
            Ok(()) => self.set_status(format!("Wyeksportowano TOML: {}", path.display())),
            Err(error) => self.set_error(error),
        }
    }

    pub fn import_profile_json(&mut self, path: &str) {
        let path = expand_path(path);
        match ProfileData::load_json(&path) {
            Ok(profile) => {
                self.profile = profile;
                self.settings.tft_clock_style = self.profile.tft_clock_style.clone();
                self.selected_key = None;
                self.selected_macro = None;
                if self.save_profile("Zaimportowano profil JSON") {
                    let image = self.profile.config.tft.last_image.clone();
                    self.tft.path_input = image;
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn import_profile_toml(&mut self, path: &str) {
        let path = expand_path(path);
        match std::fs::read_to_string(&path)
            .map_err(|err| format!("Nie można odczytać {}: {err}", path.display()))
            .and_then(|text| Config::parse(&text))
        {
            Ok(config) => {
                self.profile.config = config;
                self.save_profile("Zaimportowano konfigurację TOML");
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn transmit(&mut self, frames: &[Frame]) -> Result<(), String> {
        let api = device::api()?;
        self.interfaces = device::find_interfaces(&api);
        let hid = match &self.selected_device_path {
            Some(path) => device::open_path(&api, path)?,
            None => {
                let interface = device::select_control(&self.interfaces).ok_or_else(|| {
                    "nie wykryto interfejsu Ajazz AK820 Pro (sprawdź kabel i regułę udev)"
                        .to_owned()
                })?;
                device::open_interface(&api, interface)?
            }
        };
        device::send_sequence(&hid, frames)
    }

    pub fn send_frames(&mut self, frames: &[Frame], what: &str) {
        if self.dry_run {
            self.last_dump = Some(crate::apply::frame_dump(frames));
            self.set_status(format!(
                "Dry-run: {what} — {} ramek, nic nie wysłano do urządzenia.",
                frames.len()
            ));
            return;
        }
        match self.transmit(frames) {
            Ok(()) => {
                self.last_dump = None;
                self.set_status(format!("{what}: wysłano {} ramek.", frames.len()));
            }
            Err(error) => self.set_error(format!("{what}: błąd — {error}")),
        }
    }

    pub fn sync_time_now(&mut self) {
        let slot = self.profile.config.tft.slot;
        let frames = protocol::time_sequence(slot, DateTime::now_local());
        self.send_frames(&frames, &format!("Synchronizacja czasu (slot {slot})"));
    }

    pub fn apply_profile(&mut self) {
        if !self.save_profile("Zapisano profil") {
            return;
        }
        match crate::apply::config_frames(&self.profile.config) {
            Ok(frames) => self.send_frames(&frames, "Zastosowanie profilu"),
            Err(error) => self.set_error(format!("Nieprawidłowy profil: {error}")),
        }
    }

    pub fn apply_lighting(&mut self) {
        let Some(rgb) = self.profile.config.rgb().ok() else {
            self.set_error("Nieprawidłowy kolor RGB (oczekiwano #RRGGBB).");
            return;
        };
        if let Err(error) = self.profile.config.validate() {
            self.set_error(format!("Nieprawidłowy profil: {error}"));
            return;
        }
        if !self.save_profile("Zapisano profil") {
            return;
        }
        let frames = protocol::lighting_sequence(
            self.profile.config.rgb_mode,
            rgb,
            self.profile.config.rgb_color_mode,
            self.profile.config.brightness,
            self.profile.config.speed,
            self.profile.config.direction,
        );
        self.send_frames(&frames, "Podświetlenie");
    }

    pub fn upload_tft_to_keyboard(&mut self) {
        let blob = match self.tft.doc.build_upload_blob() {
            Ok(blob) => blob,
            Err(error) => {
                self.set_error(format!("TFT: {error}"));
                return;
            }
        };
        let slot = self
            .profile
            .config
            .tft
            .slot
            .clamp(1, protocol::TFT_SLOT_MAX);
        let chunks = match protocol::screen_upload_chunks(&blob) {
            Ok(chunks) => chunks,
            Err(error) => {
                self.set_error(format!("TFT: {error}"));
                return;
            }
        };
        let chunk_count = chunks.len() as u16;
        let preamble = protocol::screen_upload_preamble(slot, chunk_count);
        if self.dry_run {
            let mut dump = crate::apply::frame_dump(&preamble);
            dump.push_str(&format!(
                "# TFT output reports: {} x 4097 B ({} B blob)\n# first chunk: {}\n",
                chunks.len(),
                blob.len(),
                protocol::hex_string(&chunks[0][..32])
            ));
            self.last_dump = Some(dump);
            self.set_status(format!(
                "Dry-run: TFT slot {slot} — {} chunków ({} B), nic nie wysłano.",
                chunks.len(),
                blob.len()
            ));
            return;
        }
        let api = match device::api() {
            Ok(api) => api,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        let interfaces = device::find_interfaces(&api);
        self.interfaces = interfaces.clone();
        let selected_path = self.selected_device_path.clone();
        let hid = match selected_path.as_deref() {
            Some(path) => device::open_path(&api, path),
            None => match device::select_control(&interfaces) {
                Some(interface) => device::open_interface(&api, interface),
                None => Err(
                    "nie wykryto interfejsu Ajazz AK820 Pro (sprawdź kabel i regułę udev)"
                        .to_owned(),
                ),
            },
        };
        let hid = match hid {
            Ok(hid) => hid,
            Err(error) => {
                self.set_error(format!("TFT: {error}"));
                return;
            }
        };
        let Some(screen) = device::select_screen(&interfaces) else {
            self.set_error("TFT: nie znaleziono kolekcji ekranu (0xFF68/0xFF67).");
            return;
        };
        let screen_path = screen.path_display();
        match device::send_screen_upload(&hid, &screen_path, slot, &blob) {
            Ok(written) => self.set_status(format!(
                "TFT: wysłano slot {slot}, {written} chunków ({} B).",
                blob.len()
            )),
            Err(error) => self.set_error(format!("TFT: błąd — {error}")),
        }
    }

    pub fn save_tft_gif(&mut self) {
        let dir = self.config_dir.join("tft");
        let path = dir.join("saved.gif");
        match self.tft.doc.export_gif(&path) {
            Ok(()) => {
                self.tft.saved_gif_path = path.display().to_string();
                self.set_status(format!("Zapisano GIF: {}", path.display()));
            }
            Err(error) => self.set_error(format!("Zapis GIF: {error}")),
        }
    }

    pub fn export_tft_gif(&mut self) {
        let input = if self.tft.export_path.trim().is_empty() {
            "~/ak820-tft-export.gif"
        } else {
            self.tft.export_path.trim()
        };
        let path = expand_path(input);
        match self.tft.doc.export_gif(&path) {
            Ok(()) => self.set_status(format!("Wyeksportowano GIF: {}", path.display())),
            Err(error) => self.set_error(format!("Eksport GIF: {error}")),
        }
    }

    pub fn enable_timer(&mut self) {
        let result = systemctl(&["enable", "--now", "ak820-sync.timer"]);
        self.refresh_units();
        self.set_status(format!(
            "systemctl --user enable --now ak820-sync.timer: {result}"
        ));
    }

    pub fn disable_timer(&mut self) {
        let result = systemctl(&["disable", "--now", "ak820-sync.timer"]);
        self.refresh_units();
        self.set_status(format!(
            "systemctl --user disable --now ak820-sync.timer: {result}"
        ));
    }

    pub fn load_action_editor(&mut self, action: &model::KeyAction) {
        match action {
            model::KeyAction::Key { key } => {
                self.km_kind = KmKind::Key;
                self.km_key = key.clone();
            }
            model::KeyAction::Combo { modifiers, key } => {
                self.km_kind = KmKind::Combo;
                self.km_key = key.clone();
                self.km_mods = [false; 4];
                for modifier in modifiers {
                    for (index, name) in model::MODIFIER_NAMES.iter().enumerate() {
                        if modifier == name {
                            self.km_mods[index] = true;
                        }
                    }
                }
            }
            model::KeyAction::Media { key } => {
                self.km_kind = KmKind::Media;
                self.km_media = key.clone();
            }
            model::KeyAction::Mouse { button } => {
                self.km_kind = KmKind::Mouse;
                self.km_mouse = button.clone();
            }
            model::KeyAction::Disabled => {
                self.km_kind = KmKind::Disabled;
            }
            model::KeyAction::Macro { macro_id } => {
                self.km_kind = KmKind::Macro;
                self.km_macro_id = macro_id.clone();
            }
        }
    }

    pub fn select_key(&mut self, key: &str) {
        self.selected_key = Some(key.to_owned());
        let action = self.profile.keymap.layer(self.layer).get(key).cloned();
        if let Some(action) = action {
            self.load_action_editor(&action);
        } else {
            self.km_kind = KmKind::Key;
            self.km_key.clear();
            self.km_mods = [false; 4];
            self.km_macro_id = self
                .profile
                .macros
                .first()
                .map(|m| m.id.clone())
                .unwrap_or_default();
        }
    }

    pub fn set_device_selected(&mut self, path: String) {
        self.selected_device_path = Some(path.clone());
        self.set_status(format!("Wybrano urządzenie HID: {path}"));
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub fn hide_window(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    pub fn restart_app(&mut self, ctx: &egui::Context) {
        let exe = match &self.update.outcome {
            Some(InstallOutcome::RestartRequired { installed_path })
                if installed_path.is_file() =>
            {
                installed_path.clone()
            }
            _ => std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ak820-linux")),
        };
        match Command::new(&exe).spawn() {
            Ok(_) => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => self.set_error(format!("Nie można uruchomić ponownie: {error}")),
        }
    }

    pub fn spawn_update_check(&mut self, ctx: &egui::Context) {
        if self.update.checking || self.update.installing {
            return;
        }
        self.update.checking = true;
        self.update.error = None;
        self.update.status = "Sprawdzanie aktualizacji…".to_owned();
        self.update.last_attempt = Some(Instant::now());
        let tx = self.update.tx.clone();
        let worker_ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = update::check_for_update(APP_VERSION).map(Box::new);
            let _ = tx.send(UpdateMsg::CheckDone(result));
            worker_ctx.request_repaint();
        });
        ctx.request_repaint();
    }

    pub fn spawn_update_install(&mut self, ctx: &egui::Context) {
        if self.update.installing {
            return;
        }
        let Some(check) = &self.update.check else {
            return;
        };
        if !check.newer {
            return;
        }
        let release = check.release.clone();
        let method = check.install_method.clone();
        self.update.installing = true;
        self.update.error = None;
        self.update.outcome = None;
        self.update.status = "Pobieranie aktualizacji…".to_owned();
        let tx = self.update.tx.clone();
        let worker_ctx = ctx.clone();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let progress_ctx = worker_ctx.clone();
            let mut progress = move |message: &str| {
                let _ = progress_tx.send(UpdateMsg::Progress(message.to_owned()));
                progress_ctx.request_repaint();
            };
            let result = update::perform_update(&release, &method, &mut progress);
            let _ = tx.send(UpdateMsg::Installed(result));
            worker_ctx.request_repaint();
        });
        ctx.request_repaint();
    }

    fn maybe_auto_update(&mut self, ctx: &egui::Context) {
        if !self.settings.updates_auto_check || self.update.checking || self.update.installing {
            return;
        }
        let due = match self.update.last_attempt {
            None => true,
            Some(at) => at.elapsed() > Duration::from_secs(6 * 60 * 60),
        };
        if due {
            self.spawn_update_check(ctx);
        }
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.update.rx.try_recv() {
            match message {
                UpdateMsg::CheckDone(Ok(check)) => {
                    let check = *check;
                    self.update.checking = false;
                    self.update.error = None;
                    self.update.status = if check.newer {
                        format!("Dostępna nowa wersja: {}", check.latest)
                    } else {
                        "Sprawdzono aktualizacje.".to_owned()
                    };
                    self.update.check = Some(check);
                }
                UpdateMsg::CheckDone(Err(error)) => {
                    self.update.checking = false;
                    self.update.status = "Nie udało się sprawdzić aktualizacji.".to_owned();
                    self.update.error = Some(error);
                }
                UpdateMsg::Progress(message) => {
                    self.update.status = message;
                }
                UpdateMsg::Installed(Ok(outcome)) => {
                    self.update.installing = false;
                    self.update.status = "Aktualizacja zakończona.".to_owned();
                    self.update.outcome = Some(outcome);
                }
                UpdateMsg::Installed(Err(error)) => {
                    self.update.installing = false;
                    self.update.status = "Instalacja nie powiodła się.".to_owned();
                    self.update.error = Some(error);
                }
            }
        }
        let _ = ctx;
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        let events = self.tray.shared.take_events();
        for event in events {
            match event {
                TrayEvent::ShowWindow => self.show_window(ctx),
                TrayEvent::SyncTime => self.sync_time_now(),
                TrayEvent::SelectProfile(name) => self.switch_profile(&name),
                TrayEvent::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && self.settings.close_to_tray && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(ctx);
        }
    }

    fn sidebar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::left("sidebar")
            .exact_size(240.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(12, 14)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(texture) = &self.icon_texture {
                        ui.add(
                            egui::Image::new((texture.id(), egui::vec2(34.0, 34.0)))
                                .maintain_aspect_ratio(true),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("AK820-Linux").size(15.0).strong().color(TEXT));
                        ui.label(
                            RichText::new(format!("v{APP_VERSION}"))
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                for tab in Tab::ALL {
                    let active = self.tab == tab;
                    if sidebar_nav(ui, tab, active).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new("Ajazz AK820 Pro · 75%")
                            .size(10.5)
                            .color(MUTED),
                    );
                    ui.add_space(6.0);
                    let connected = !self.interfaces.is_empty();
                    let status_color = if connected { OK } else { ERROR };
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, status_color);
                        ui.label(
                            RichText::new(if connected {
                                "Połączono"
                            } else {
                                "Brak urządzenia"
                            })
                            .size(11.5)
                            .strong()
                            .color(status_color),
                        );
                    });
                    ui.add_space(6.0);
                    ui.separator();
                });
            });
    }

    fn status_bar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    let color = if self.status_error { ERROR } else { MUTED };
                    ui.label(RichText::new(&self.status).size(11.5).color(color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Profil: {}", self.settings.active_profile))
                                .size(11.0)
                                .color(MUTED),
                        );
                        if self.profile != self.saved_profile {
                            ui.label(RichText::new("Niezapisane zmiany").size(11.0).color(ACCENT));
                        }
                    });
                });
            });
    }
}

fn profiles_dir_names(dir: &Path) -> Vec<String> {
    crate::model::list_profiles(dir)
}

fn expand_path(input: &str) -> PathBuf {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

impl eframe::App for GuiApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.hide_on_first_frame {
            self.hide_on_first_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
        }
        self.poll_tray(ctx);
        self.poll_updates(ctx);
        self.handle_close_request(ctx);
        if !self.hidden {
            self.maybe_auto_update(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.hide_on_first_frame {
            self.hide_on_first_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
        }
        self.poll_tray(&ctx);
        self.poll_updates(&ctx);
        self.handle_close_request(&ctx);

        if ctx.input(|input| input.key_pressed(egui::Key::Q) && input.modifiers.command) {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            self.profile.config.tft.last_image = path.display().to_string();
            self.tab = Tab::Tft;
            self.tft.load(&path.display().to_string(), &ctx);
            self.set_status(format!("Wczytano plik TFT: {}", path.display()));
        }

        self.sidebar(ui);
        self.status_bar(ui);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| match self.tab {
                        Tab::Overview => self.tab_overview(ui),
                        Tab::Lighting => self.tab_lighting(ui),
                        Tab::Tft => self.tab_tft(ui),
                        Tab::Keys => self.tab_keys(ui),
                        Tab::Settings => self.tab_settings(ui),
                        Tab::Diagnostics => self.tab_diagnostics(ui),
                        Tab::About => self.tab_about(ui),
                    });
            });
    }
}

pub fn run() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("ak820-linux {APP_VERSION}");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "ak820-linux {APP_VERSION}\n\n\
             AK820-Linux native GUI for the Ajazz AK820 Pro (backlight, TFT screen, \
             keymap & macros, tray, autostart and verified updates).\n\
             Usage: ak820-linux [--version] [--help] [--minimized]\n\
             Profile: ~/.config/ak820-linux/config.toml (override with AK820LINUX_CONFIG).\n\
             App settings: ~/.config/ak820-linux/app.json."
        );
        return Ok(());
    }
    let config_path = Config::default_path();
    let config_dir = config_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let settings_start_minimized = AppSettings::load(&AppSettings::path_in(&config_dir))
        .ok()
        .flatten()
        .map(|settings| settings.start_minimized)
        .unwrap_or(false);
    let start_minimized = settings_start_minimized
        || args
            .iter()
            .any(|arg| arg == "--minimized" || arg == "--hidden");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AK820-Linux")
        .with_app_id("ak820-linux")
        .with_inner_size([1260.0, 840.0])
        .with_min_inner_size([1020.0, 660.0])
        .with_visible(!start_minimized);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "ak820-linux",
        options,
        Box::new(move |cc| {
            if !start_minimized {
                cc.egui_ctx.request_repaint();
            }
            Ok(Box::new(GuiApp::new(cc, start_minimized)))
        }),
    )
}
