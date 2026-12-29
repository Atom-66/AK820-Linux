//! Native egui GUI for AK820-Linux — studio-style dark configurator with a
//! fixed sidebar, context topbar, live RGB/TFT previews, per-key RGB editor,
//! key/macro editor, tray, autostart and verified updates.

mod color_picker;
mod i18n;
mod keyboard;
mod keys_tab;
mod perkey;
mod picker;
mod tabs;
mod tft_tab;
mod theme;
mod tray;

use std::collections::BTreeSet;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::autostart;
use crate::config::Config;
use crate::device;
use crate::hidlock;
use crate::live_rgb::{self, SharedLive};
use crate::model::{
    self, profile_json_path, profiles_dir, sanitize_profile_name, KeyAction, Layer, ProfileData,
};
use crate::protocol::{self, DateTime, Frame};
use crate::settings::{AppSettings, KeyboardLanguage};
use crate::tft;
use crate::update::{self, InstallOutcome, UpdateCheck};
use eframe::egui::{self, RichText, Stroke};

use color_picker::{rgb_hex, rgb_to_hsv};
use i18n::{tr, trf};
use picker::{PickerCategory, PickerMods};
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
    PerKey,
    Keys,
    Tft,
    Settings,
    Diagnostics,
    About,
}

impl Tab {
    pub const ALL: [Tab; 8] = [
        Tab::Overview,
        Tab::Lighting,
        Tab::PerKey,
        Tab::Keys,
        Tab::Tft,
        Tab::Settings,
        Tab::Diagnostics,
        Tab::About,
    ];

    pub fn label(self, lang: KeyboardLanguage) -> &'static str {
        match self {
            Tab::Overview => tr!(lang, "Overview"),
            Tab::Lighting => tr!(lang, "Lighting"),
            Tab::PerKey => tr!(lang, "Per-Key RGB"),
            Tab::Keys => tr!(lang, "Keys & Macros"),
            Tab::Tft => tr!(lang, "TFT Screen"),
            Tab::Settings => tr!(lang, "Settings"),
            Tab::Diagnostics => tr!(lang, "Diagnostics"),
            Tab::About => tr!(lang, "About"),
        }
    }

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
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
        Err(error) => format!("unavailable ({error})"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TftTool {
    Pencil,
    Eraser,
    Fill,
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
    pub tool: TftTool,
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
    pub all_delay_ms: u32,
    pub drag_frame: Option<usize>,
    pub timeline_rects: Vec<egui::Rect>,
    pub text_tool_open: bool,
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
            tool: TftTool::Pencil,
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
            all_delay_ms: 100,
            drag_frame: None,
            timeline_rects: Vec::new(),
            text_tool_open: false,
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
        // Pause playback and stop scheduling repaints while the window is
        // hidden, minimized or occluded/unfocused so the app sleeps in tray.
        let visible = ctx.input(|input| {
            let viewport = input.viewport();
            viewport.minimized != Some(true)
                && viewport.visible().unwrap_or(true)
                && (viewport.occluded != Some(true) || viewport.focused == Some(true))
        });
        if visible && self.playing && total > 1 {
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
            self.error = Some("No file selected.".to_owned());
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
    pub focus_pending: u8,
    pub quitting: bool,
    /// Single-instance presence lock (`gui.lock`); taken in `run()` and
    /// released explicitly before spawning the replacement process on restart.
    pub app_lock: Option<hidlock::AppLock>,
    // Keymap editor
    pub layer: Layer,
    pub selected_key: Option<String>,
    pub km_kind: KmKind,
    pub km_key: String,
    pub km_mods: [bool; 4],
    pub km_media: String,
    pub km_mouse: String,
    pub km_macro_id: String,
    pub picker_category: PickerCategory,
    pub picker_search: String,
    pub picker_mods: PickerMods,
    pub recording_key: bool,
    pub recording_super: bool,
    // Macro editor
    pub selected_macro: Option<String>,
    pub new_macro_name: String,
    pub macro_event_kind: model::EventKind,
    pub macro_event_key: String,
    pub macro_event_delay: u32,
    pub macro_io_path: String,
    pub recording_macro: bool,
    pub macro_record_started: Option<Instant>,
    pub macro_last_event: Option<Instant>,
    // Per-key RGB editor
    pub perkey_selected: BTreeSet<String>,
    pub perkey_eraser: bool,
    pub perkey_color: [u8; 3],
    pub perkey_hsv: (f32, f32, f32),
    pub perkey_hex: String,
    pub perkey_recent: Vec<[u8; 3]>,
    pub perkey_last_rgb: [u8; 3],
    // Lighting colour picker
    pub lighting_hsv: (f32, f32, f32),
    pub lighting_hex: String,
    pub lighting_last_rgb: [u8; 3],
    pub lighting_recent: Vec<[u8; 3]>,
    // Lighting reactive preview pulse
    pub preview_pulse_origin: (f32, f32),
    pub preview_pulse_started: Option<Instant>,
    // Profile UI inputs
    pub new_profile_name: String,
    pub rename_profile_name: String,
    pub io_path: String,
    // Live Device -> Host RGB synchronization
    pub live_rgb: SharedLive,
    pub live_pause: Arc<AtomicBool>,
    pub live_active: Arc<AtomicBool>,
    pub live_stop: Arc<AtomicBool>,
    /// Last `ak820-preview` debug line printed (state transitions only).
    pub last_preview_debug: Option<String>,
    /// Whether this process can actually unmap/remap its native window
    /// (X11 backend, including XWayland). winit's Wayland backend ignores
    /// `ViewportCommand::Visible(false)`.
    pub hide_supported: bool,
}

impl GuiApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start_hidden: bool,
        dry_run: bool,
        app_lock: Option<hidlock::AppLock>,
    ) -> Self {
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
        // The autostart .desktop entry is the source of truth for both
        // switches, so an installer-provided default entry (or a manual edit)
        // is reflected in Settings immediately.
        let autostart_home = autostart::config_home();
        let autostart_enabled = autostart::is_enabled(&autostart_home);
        let mut autostart_drift = settings.autostart_enabled != autostart_enabled;
        settings.autostart_enabled = autostart_enabled;
        if let Some(minimized) = autostart::is_minimized(&autostart_home) {
            if settings.start_minimized != minimized {
                settings.start_minimized = minimized;
                autostart_drift = true;
            }
        }
        if autostart_drift {
            let _ = settings.save(&settings_path);
        }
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
        let tray_available = tray.available();
        let hide_supported = x11_display_available();
        let can_hide_to_tray = tray_available && hide_supported;
        let icon_texture = load_icon_texture(&cc.egui_ctx);
        let rgb = profile
            .config
            .rgb()
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or([255, 122, 0]);
        let hsv = rgb_to_hsv(rgb);
        let hex = rgb_hex(rgb);
        let ui_lang = settings.language;
        let live_rgb: SharedLive = live_rgb::shared();
        let live_pause = Arc::new(AtomicBool::new(false));
        let live_active = Arc::new(AtomicBool::new(false));
        let live_stop = Arc::new(AtomicBool::new(false));
        // Reading GET_FEATURE is not a write: live preview stays available in
        // dry-run too (dry-run only suppresses outgoing command frames).
        let wake_ctx = cc.egui_ctx.clone();
        let wake: live_rgb::Wake = Arc::new(move || wake_ctx.request_repaint());
        live_rgb::spawn(
            live_rgb.clone(),
            live_pause.clone(),
            live_active.clone(),
            live_stop.clone(),
            Some(wake),
        );
        let effective_start_hidden = start_hidden && can_hide_to_tray;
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
            status: tr!(ui_lang, "Ready.").to_owned(),
            status_error: false,
            dry_run,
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
            hidden: effective_start_hidden,
            hide_on_first_frame: effective_start_hidden,
            focus_pending: 0,
            quitting: false,
            app_lock,
            hide_supported,
            layer: Layer::Base,
            selected_key: None,
            km_kind: KmKind::Key,
            km_key: String::new(),
            km_mods: [false; 4],
            km_media: "MediaPlayPause".to_owned(),
            km_mouse: "Left".to_owned(),
            km_macro_id: String::new(),
            picker_category: PickerCategory::Basic,
            picker_search: String::new(),
            picker_mods: PickerMods::default(),
            recording_key: false,
            recording_super: false,
            selected_macro: None,
            new_macro_name: tr!(ui_lang, "New macro").to_owned(),
            macro_event_kind: model::EventKind::KeyDown,
            macro_event_key: String::new(),
            macro_event_delay: 20,
            macro_io_path: "~/ak820-macros.json".to_owned(),
            recording_macro: false,
            macro_record_started: None,
            macro_last_event: None,
            perkey_selected: BTreeSet::new(),
            perkey_eraser: false,
            perkey_color: rgb,
            perkey_hsv: hsv,
            perkey_hex: hex.clone(),
            perkey_recent: Vec::new(),
            perkey_last_rgb: rgb,
            lighting_hsv: hsv,
            lighting_hex: hex,
            lighting_last_rgb: rgb,
            lighting_recent: Vec::new(),
            preview_pulse_origin: (0.5, 0.45),
            preview_pulse_started: None,
            new_profile_name: String::new(),
            rename_profile_name: String::new(),
            io_path: String::new(),
            live_rgb,
            live_pause,
            live_active,
            live_stop,
            last_preview_debug: None,
        };
        if start_hidden && !effective_start_hidden {
            // A hidden launch without a tray or without a hide-capable window
            // backend would strand the app: show the window instead.
            app.hidden = false;
            app.hide_on_first_frame = false;
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(true));
            cc.egui_ctx.request_repaint();
        }
        if app.dry_run {
            app.status = tr!(
                app.settings.language,
                "Dry-run enabled: frames are previewed only, nothing is sent."
            )
            .to_owned();
        }
        if let Some(error) = init_error {
            app.set_error(trf!(
                app.settings.language,
                "Configuration error: {}",
                error
            ));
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
                app.status = trf!(app.settings.language, "Started: {}", app.status);
            }
        }
        app
    }

    pub fn lang(&self) -> KeyboardLanguage {
        self.settings.language
    }

    /// Fresh live colour table (144 entries) when the poller has a complete,
    /// fresh table; empty otherwise. Copies the fixed table without allocating
    /// per-key maps or Strings on every GUI frame. Reads are allowed in
    /// dry-run too (dry-run only blocks writes).
    pub fn live_colors_table(&self) -> Option<[[u8; 3]; protocol::COLOR_TABLE_ENTRIES]> {
        let state = self.live_rgb.lock().ok()?;
        if !state.live_connected() {
            return None;
        }
        Some(state.colors)
    }

    /// Lightweight live status snapshot for GUI frames.
    pub fn live_summary(&self) -> live_rgb::LiveSummary {
        self.live_rgb
            .lock()
            .map(|state| state.summary())
            .unwrap_or_default()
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

    pub fn is_connected(&self) -> bool {
        if !self.interfaces.is_empty() {
            return true;
        }
        // The live poller may have a device even before the cached interface
        // list refreshes (e.g. after hot-plug).
        self.live_rgb
            .lock()
            .map(|state| state.connected || state.device_path.is_some())
            .unwrap_or(false)
    }

    /// Human connection mode based on the detected PID (wired vs 2.4 GHz dongle).
    pub fn connection_mode(&self) -> &'static str {
        if self.interfaces.is_empty() {
            if self
                .live_rgb
                .lock()
                .map(|state| state.connected)
                .unwrap_or(false)
            {
                "USB"
            } else {
                "No device"
            }
        } else if self
            .interfaces
            .iter()
            .any(|iface| iface.product_id == 0xfdfd)
        {
            "2.4G"
        } else {
            "USB"
        }
    }

    pub fn sync_lighting_color_state(&mut self) {
        let rgb = self
            .profile
            .config
            .rgb()
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or([255, 122, 0]);
        if rgb != self.lighting_last_rgb {
            self.lighting_last_rgb = rgb;
            self.lighting_hsv = rgb_to_hsv(rgb);
            self.lighting_hex = rgb_hex(rgb);
        }
    }

    pub fn sync_perkey_color_state(&mut self) {
        if self.perkey_color != self.perkey_last_rgb {
            self.perkey_last_rgb = self.perkey_color;
            self.perkey_hsv = rgb_to_hsv(self.perkey_color);
            self.perkey_hex = rgb_hex(self.perkey_color);
        }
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
        self.tray.shared.set_language(self.settings.language);
        self.tray.refresh();
    }

    pub fn save_profile(&mut self, note: &str) -> bool {
        let lang = self.settings.language;
        if let Err(error) = self.profile.validate() {
            self.set_error(trf!(lang, "Invalid profile: {}", error));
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
        self.set_status(trf!(
            lang,
            "{} — profile '{}' and {}",
            note,
            name,
            self.config_path.display()
        ));
        true
    }

    pub fn save_config_only(&mut self) {
        let lang = self.settings.language;
        if let Err(error) = self.profile.validate() {
            self.set_error(trf!(lang, "Invalid profile: {}", error));
            return;
        }
        match self.profile.config.save(&self.config_path) {
            Ok(()) => {
                self.saved_profile.config = self.profile.config.clone();
                self.set_status(trf!(lang, "Saved config: {}", self.config_path.display()));
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn switch_profile(&mut self, name: &str) {
        if name == self.settings.active_profile {
            return;
        }
        let lang = self.settings.language;
        if self.profile != self.saved_profile
            && !self.save_profile(tr!(lang, "Saved current profile"))
        {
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
        self.perkey_selected.clear();
        self.recording_key = false;
        self.recording_macro = false;
        let last_image = self.profile.config.tft.last_image.clone();
        self.tft.path_input = last_image.clone();
        self.tft.source = None;
        self.tft.doc = tft::TftDocument::blank_document();
        self.tft.error = None;
        self.tft.reset_caches();
        self.lighting_last_rgb = [0, 0, 0];
        self.sync_lighting_color_state();
        self.set_status(trf!(lang, "Switched to profile: {}", name));
    }

    pub fn rename_profile(&mut self, new_name: &str) {
        let lang = self.settings.language;
        let old = self.settings.active_profile.clone();
        let name = match sanitize_profile_name(new_name) {
            Ok(name) => name,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        if name == old {
            self.set_status(trf!(lang, "Profile already named '{}'.", name));
            return;
        }
        if self.profiles.iter().any(|p| p == &name)
            || profile_json_path(&self.profiles_dir, &name)
                .map(|p| p.exists())
                .unwrap_or(false)
        {
            self.set_error(trf!(lang, "Profile '{}' already exists.", name));
            return;
        }
        let old_path = profile_json_path(&self.profiles_dir, &old).ok();
        self.settings.active_profile = name.clone();
        if !self.save_profile(tr!(lang, "Renamed profile")) {
            self.settings.active_profile = old;
            return;
        }
        if let Some(path) = old_path {
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
        }
        self.profiles.retain(|p| p != &old);
        if !self.profiles.contains(&name) {
            self.profiles.push(name.clone());
        }
        self.profiles.sort();
        self.save_settings();
        self.rename_profile_name.clear();
        self.set_status(trf!(lang, "Renamed profile: {} -> {}", old, name));
    }

    pub fn apply_autostart(&mut self) {
        let lang = self.settings.language;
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
                    tr!(lang, "enabled")
                } else {
                    tr!(lang, "disabled")
                };
                self.set_status(trf!(
                    lang,
                    "Autostart {} ({})",
                    state,
                    autostart::desktop_file_path(&autostart::config_home()).display()
                ));
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn add_profile(&mut self) {
        let lang = self.settings.language;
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
            self.set_error(trf!(lang, "Profile '{}' already exists.", name));
            return;
        }
        let lang = self.settings.language;
        if self.profile != self.saved_profile
            && !self.save_profile(tr!(lang, "Saved current profile"))
        {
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
        self.set_status(trf!(lang, "Added profile '{}' (copy of current)", name));
    }

    pub fn export_profile_json(&mut self, path: &str) {
        let lang = self.settings.language;
        let path = expand_path(path);
        let result = self.profile.validate().and_then(|()| {
            let text = self.profile.to_json()?;
            std::fs::write(&path, text)
                .map_err(|err| trf!(lang, "Cannot write {}: {}", path.display(), err))
        });
        match result {
            Ok(()) => self.set_status(trf!(lang, "Exported JSON: {}", path.display())),
            Err(error) => self.set_error(error),
        }
    }

    pub fn export_profile_toml(&mut self, path: &str) {
        let lang = self.settings.language;
        let path = expand_path(path);
        let result = self.profile.config.to_toml().and_then(|text| {
            std::fs::write(&path, text)
                .map_err(|err| trf!(lang, "Cannot write {}: {}", path.display(), err))
        });
        match result {
            Ok(()) => self.set_status(trf!(lang, "Exported TOML: {}", path.display())),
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
                if self.save_profile(tr!(self.settings.language, "Imported JSON profile")) {
                    let image = self.profile.config.tft.last_image.clone();
                    self.tft.path_input = image;
                    self.lighting_last_rgb = [0, 0, 0];
                    self.sync_lighting_color_state();
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn import_profile_toml(&mut self, path: &str) {
        let lang = self.settings.language;
        let path = expand_path(path);
        match std::fs::read_to_string(&path)
            .map_err(|err| trf!(lang, "Cannot read {}: {}", path.display(), err))
            .and_then(|text| Config::parse(&text))
        {
            Ok(config) => {
                self.profile.config = config;
                self.save_profile(tr!(lang, "Imported TOML configuration"));
                self.lighting_last_rgb = [0, 0, 0];
                self.sync_lighting_color_state();
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn transmit(&mut self, frames: &[Frame]) -> Result<(), String> {
        // Pause the live poller for the whole transaction. The poller keeps
        // its HID lock until an in-flight `04 F5` cycle is complete, so the
        // blocking lock acquire below waits for a clean controller state.
        self.live_pause.store(true, Ordering::SeqCst);
        let result = self.transmit_paused(frames);
        self.live_pause.store(false, Ordering::SeqCst);
        result
    }

    fn transmit_paused(&mut self, frames: &[Frame]) -> Result<(), String> {
        // Short gap before the write so the poller observes the pause and any
        // in-flight query/commit finishes.
        std::thread::sleep(Duration::from_millis(live_rgb::PAUSE_SETTLE_MS));
        let _lock = hidlock::HidLock::acquire()?;
        let mut api = device::api()?;
        let (hid, interfaces) =
            device::open_control_retry_gui(&mut api, self.selected_device_path.as_deref())?;
        self.interfaces = interfaces;
        let mut last_error = String::new();
        let mut sent = false;
        for attempt in 0..2u8 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(device::FEATURE_IO_RETRY_DELAY_MS));
            }
            match device::send_sequence(&hid, frames) {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(error) => last_error = error,
            }
        }
        if !sent {
            return Err(last_error);
        }
        // Keep the lock and pause held for a short post-write settle so the
        // controller finishes its final save/ACK before live polling or
        // another writer resumes.
        std::thread::sleep(Duration::from_millis(live_rgb::POST_WRITE_SETTLE_MS));
        Ok(())
    }

    pub fn send_frames(&mut self, frames: &[Frame], what: &str) {
        let lang = self.settings.language;
        if self.dry_run {
            self.last_dump = Some(crate::apply::frame_dump(frames));
            self.set_status(trf!(
                lang,
                "Dry-run: {} — {} frames, nothing sent to the device.",
                what,
                frames.len()
            ));
            return;
        }
        match self.transmit(frames) {
            Ok(()) => {
                self.last_dump = None;
                self.set_status(trf!(lang, "{}: sent {} frames.", what, frames.len()));
            }
            Err(error) => self.set_error(trf!(lang, "{}: error — {}", what, error)),
        }
    }

    pub fn sync_time_now(&mut self) {
        let slot = self.profile.config.tft.slot;
        let frames = protocol::time_sequence(slot, DateTime::now_local());
        let lang = self.settings.language;
        self.send_frames(&frames, &trf!(lang, "Time sync (slot {})", slot));
    }

    pub fn apply_profile(&mut self) {
        let lang = self.settings.language;
        if !self.save_profile(tr!(lang, "Saved profile")) {
            return;
        }
        match crate::apply::config_frames(&self.profile.config) {
            Ok(frames) => self.send_frames(&frames, tr!(lang, "Profile applied")),
            Err(error) => self.set_error(trf!(lang, "Invalid profile: {}", error)),
        }
    }

    pub fn apply_lighting(&mut self) {
        let lang = self.settings.language;
        let Some(rgb) = self.profile.config.rgb().ok() else {
            self.set_error(tr!(lang, "Invalid colour (expected #RRGGBB)."));
            return;
        };
        if let Err(error) = self.profile.config.validate() {
            self.set_error(trf!(lang, "Invalid profile: {}", error));
            return;
        }
        if !self.save_profile(tr!(lang, "Saved profile")) {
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
        self.send_frames(&frames, tr!(lang, "Lighting"));
    }

    pub fn upload_tft_to_keyboard(&mut self) {
        let lang = self.settings.language;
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
            self.set_status(trf!(
                lang,
                "Dry-run: TFT slot {} — {} chunks ({} B), nothing sent.",
                slot,
                chunks.len(),
                blob.len()
            ));
            return;
        }
        let _lock = match hidlock::HidLock::acquire() {
            Ok(lock) => lock,
            Err(error) => {
                self.set_error(format!("TFT: {error}"));
                return;
            }
        };
        let mut api = match device::api() {
            Ok(api) => api,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        let selected_path = self.selected_device_path.clone();
        let (hid, interfaces) =
            match device::open_control_retry_gui(&mut api, selected_path.as_deref()) {
                Ok(opened) => opened,
                Err(error) => {
                    self.set_error(format!("TFT: {error}"));
                    return;
                }
            };
        self.interfaces = interfaces.clone();
        let Some(screen) = device::select_screen(&interfaces) else {
            self.set_error(tr!(
                lang,
                "TFT: cannot open screen collection (0xFF68/0xFF67)."
            ));
            return;
        };
        let screen_path = screen.path_display();
        self.live_pause.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(live_rgb::PAUSE_SETTLE_MS));
        let result = device::send_screen_upload(&hid, &screen_path, slot, &blob);
        std::thread::sleep(Duration::from_millis(live_rgb::POST_WRITE_SETTLE_MS));
        self.live_pause.store(false, Ordering::SeqCst);
        match result {
            Ok(written) => self.set_status(trf!(
                lang,
                "TFT: sent slot {}, {} chunks ({} B).",
                slot,
                written,
                blob.len()
            )),
            Err(error) => self.set_error(trf!(lang, "TFT: error — {}", error)),
        }
    }

    pub fn save_tft_gif(&mut self) {
        let lang = self.settings.language;
        let dir = self.config_dir.join("tft");
        let path = dir.join("saved.gif");
        match self.tft.doc.export_gif(&path) {
            Ok(()) => {
                self.tft.saved_gif_path = path.display().to_string();
                self.set_status(trf!(lang, "Saved GIF: {}", path.display()));
            }
            Err(error) => self.set_error(trf!(lang, "Save GIF: {}", error)),
        }
    }

    pub fn export_tft_gif(&mut self) {
        let input = if self.tft.export_path.trim().is_empty() {
            "~/ak820-tft-export.gif"
        } else {
            self.tft.export_path.trim()
        };
        let lang = self.settings.language;
        let path = expand_path(input);
        match self.tft.doc.export_gif(&path) {
            Ok(()) => self.set_status(trf!(lang, "Exported GIF: {}", path.display())),
            Err(error) => self.set_error(trf!(lang, "Export GIF: {}", error)),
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

    pub fn assign_action(&mut self, key: &str, action: KeyAction) {
        self.profile
            .keymap
            .layer_mut(self.layer)
            .insert(key.to_owned(), action.clone());
        self.load_action_editor(&action);
        self.save_profile(tr!(self.settings.language, "Mapping saved"));
    }

    pub fn restore_key_default(&mut self, key: &str) {
        self.profile.keymap.layer_mut(self.layer).remove(key);
        self.save_profile(tr!(self.settings.language, "Restored default key"));
        if self.selected_key.as_deref() == Some(key) {
            self.km_kind = KmKind::Key;
            self.km_key.clear();
            self.km_mods = [false; 4];
        }
    }

    pub fn restore_layer_defaults(&mut self) {
        self.profile.keymap.layer_mut(self.layer).clear();
        self.save_profile(tr!(self.settings.language, "Restored default keyboard"));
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
        self.set_status(trf!(
            self.settings.language,
            "Selected HID device: {}",
            path
        ));
    }

    pub fn test_connection(&mut self) {
        let lang = self.settings.language;
        match device::api() {
            Ok(api) => {
                let interfaces = device::find_interfaces(&api);
                self.interfaces = interfaces.clone();
                if interfaces.is_empty() {
                    self.set_error(tr!(
                        lang,
                        "Connection test: no Ajazz AK820 Pro detected (0C45:8009/800A/FDFD)."
                    ));
                    return;
                }
                match device::select_control(&interfaces) {
                    Some(interface) => match device::open_interface(&api, interface) {
                        Ok(_) => self.set_status(trf!(
                            lang,
                            "Connection test OK — {} interfaces, control {} ({}).",
                            interfaces.len(),
                            interface.path_display(),
                            self.connection_mode()
                        )),
                        Err(error) => self.set_error(trf!(lang, "Connection test: {}", error)),
                    },
                    None => {
                        self.set_error(tr!(lang, "Connection test: no control HID collection."))
                    }
                }
            }
            Err(error) => self.set_error(trf!(lang, "Connection test: {}", error)),
        }
    }

    pub fn diagnostics_report(&self) -> String {
        let now = DateTime::now_local();
        let mut out = String::new();
        out.push_str(&format!(
            "AK820-Linux {} — diagnostic report\n",
            APP_VERSION
        ));
        out.push_str(&format!(
            "Time: {:04}-{:02}-{:02} {:02}:{:02}:{:02}\n",
            now.year, now.month, now.day, now.hour, now.minute, now.second
        ));
        out.push_str(&format!(
            "Connection: {} ({})\n",
            if self.is_connected() {
                "connected"
            } else {
                "no device"
            },
            self.connection_mode()
        ));
        out.push_str(&format!(
            "Dry-run: {}\n",
            if self.dry_run { "yes" } else { "no" }
        ));
        out.push_str(&format!("Profile: {}\n", self.settings.active_profile));
        out.push_str(&format!(
            "Config: {} ({} bytes)\n",
            self.config_path.display(),
            std::fs::metadata(&self.config_path)
                .map(|m| m.len())
                .unwrap_or(0)
        ));
        out.push_str(&format!(
            "ak820-sync.timer: active={} enabled={}\n",
            self.timer.active, self.timer.enabled
        ));
        out.push_str(&format!(
            "ak820-sync.service: active={} enabled={}\n",
            self.service.active, self.service.enabled
        ));
        out.push_str(&format!("HID interfaces: {}\n", self.interfaces.len()));
        for iface in &self.interfaces {
            out.push_str(&format!(
                "  {} vid={:04x} pid={:04x} iface={} usage_page=0x{:04x} usage=0x{:04x} product={}\n",
                iface.path_display(),
                iface.vendor_id,
                iface.product_id,
                iface.interface,
                iface.usage_page,
                iface.usage,
                iface.product.as_deref().unwrap_or("-")
            ));
        }
        out.push_str(&format!(
            "Selected HID: {}\n",
            self.selected_device_path.as_deref().unwrap_or("auto")
        ));
        if let Some(dump) = &self.last_dump {
            out.push_str("\nLast frames (dry-run):\n");
            out.push_str(dump);
        }
        out
    }

    pub fn can_hide_to_tray(&self) -> bool {
        self.settings.close_to_tray && self.tray.available() && self.hide_supported
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // winit ignores Focus while the freshly mapped window is still
        // YesWait; retry on the next few frames once it reports visible.
        self.focus_pending = 3;
        ctx.request_repaint();
    }

    pub fn hide_window(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        self.focus_pending = 0;
        self.live_active.store(false, Ordering::SeqCst);
        if std::env::var_os("AK820_LIVE_DEBUG").is_some() {
            let requests = self
                .live_rgb
                .lock()
                .map(|state| state.requests)
                .unwrap_or(0);
            eprintln!("ak820-live: hidden=true active=false requests={requests}");
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn finish_pending_focus(&mut self, ctx: &egui::Context) {
        if self.focus_pending == 0 || self.hidden {
            return;
        }
        let visible = ctx
            .input(|input| input.viewport().visible())
            .unwrap_or(false);
        if visible {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.focus_pending -= 1;
            if self.focus_pending > 0 {
                ctx.request_repaint();
            }
        } else {
            ctx.request_repaint();
        }
    }

    fn update_live_activity(&self, ctx: &egui::Context) {
        let viewport = ctx.input(|input| input.viewport().clone());
        let active = live_polling_enabled(self.hidden, self.quitting, self.tab, &viewport);
        let previous = self.live_active.swap(active, Ordering::SeqCst);
        if previous != active && std::env::var_os("AK820_LIVE_DEBUG").is_some() {
            let requests = self
                .live_rgb
                .lock()
                .map(|state| state.requests)
                .unwrap_or(0);
            eprintln!(
                "ak820-live: active={active} (hidden={} minimized={:?} visible={:?} focused={:?} occluded={:?} tab={:?}) requests={requests}",
                self.hidden,
                viewport.minimized,
                viewport.visible(),
                viewport.focused,
                viewport.occluded,
                self.tab.label(self.settings.language)
            );
        }
    }

    pub fn restart_app(&mut self, ctx: &egui::Context) {
        let lang = self.settings.language;
        let exe = restart_executable(&self.update.outcome);
        // Stop the live poller and release the presence lock before the
        // replacement starts: otherwise the new process sees gui.lock still
        // held by this exiting instance and quits with "already running".
        self.quitting = true;
        self.live_active.store(false, Ordering::SeqCst);
        self.live_pause.store(true, Ordering::SeqCst);
        drop(self.app_lock.take());
        match spawn_restart_process(&exe) {
            Ok(_) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => {
                self.quitting = false;
                self.app_lock = hidlock::AppLock::try_acquire().ok().flatten();
                self.live_pause.store(false, Ordering::SeqCst);
                self.set_error(trf!(lang, "Cannot run again: {}", error));
            }
        }
    }

    pub fn spawn_update_check(&mut self, ctx: &egui::Context) {
        if self.update.checking || self.update.installing {
            return;
        }
        self.update.checking = true;
        self.update.error = None;
        self.update.status = tr!(self.settings.language, "Checking for updates…").to_owned();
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
        self.update.status = tr!(self.settings.language, "Downloading update…").to_owned();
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
                    let lang = self.settings.language;
                    self.update.status = if check.newer {
                        trf!(lang, "Update available: {}", check.latest)
                    } else {
                        tr!(lang, "Updates checked.").to_owned()
                    };
                    self.update.check = Some(check);
                }
                UpdateMsg::CheckDone(Err(error)) => {
                    self.update.checking = false;
                    self.update.status =
                        tr!(self.settings.language, "Could not check for updates.").to_owned();
                    self.update.error = Some(error);
                }
                UpdateMsg::Progress(message) => {
                    self.update.status = message;
                }
                UpdateMsg::Installed(Ok(outcome)) => {
                    self.update.installing = false;
                    self.update.status = tr!(self.settings.language, "Update complete.").to_owned();
                    self.update.outcome = Some(outcome);
                }
                UpdateMsg::Installed(Err(error)) => {
                    self.update.installing = false;
                    self.update.status =
                        tr!(self.settings.language, "Update installation failed.").to_owned();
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
                    self.live_active.store(false, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && !self.quitting && self.can_hide_to_tray() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.hidden {
                self.hide_window(ctx);
            }
        }
        // When close_to_tray is disabled, or no tray/hide-capable window
        // backend is available, the close request is NOT cancelled so the app
        // exits normally instead of silently swallowing the click.
    }

    fn handle_key_capture(&mut self, ctx: &egui::Context) -> bool {
        if !self.recording_key {
            return false;
        }
        let events = ctx.input(|input| input.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                physical_key: _,
                pressed,
                repeat,
                modifiers,
            } = event
            {
                if picker::is_super_key(key) {
                    self.recording_super = pressed;
                    continue;
                }
                if picker::is_modifier_key(key) || repeat || !pressed {
                    continue;
                }
                let Some(name) = picker::egui_key_name(key) else {
                    continue;
                };
                let mut mods = Vec::new();
                if modifiers.ctrl {
                    mods.push("Ctrl".to_owned());
                }
                if modifiers.shift {
                    mods.push("Shift".to_owned());
                }
                if modifiers.alt {
                    mods.push("Alt".to_owned());
                }
                if self.recording_super {
                    mods.push("Super".to_owned());
                }
                let action = if mods.is_empty() {
                    KeyAction::Key {
                        key: name.to_owned(),
                    }
                } else {
                    KeyAction::Combo {
                        modifiers: mods.clone(),
                        key: name.to_owned(),
                    }
                };
                let summary = if mods.is_empty() {
                    name.to_owned()
                } else {
                    format!("{}+{}", mods.join("+"), name)
                };
                if let Some(selected) = self.selected_key.clone() {
                    self.assign_action(&selected, action);
                    let lang = self.settings.language;
                    self.set_status(trf!(lang, "Recorded key: {} -> {}", summary, selected));
                }
                self.recording_key = false;
                self.recording_super = false;
                return true;
            }
        }
        false
    }

    fn update_banner(&mut self, root_ui: &mut egui::Ui) {
        let Some(installed_path) = restart_required_path(&self.update.outcome) else {
            return;
        };
        let lang = self.settings.language;
        let ctx = root_ui.ctx().clone();
        let mut restart_now = false;
        egui::Panel::top("update_action_banner")
            .frame(
                egui::Frame::new()
                    .fill(ACCENT_DIM)
                    .stroke(Stroke::new(1.0, ACCENT))
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(root_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    badge(ui, tr!(lang, "Update complete."), OK);
                    ui.label(
                        RichText::new(trf!(
                            lang,
                            "Installed new version: {}",
                            installed_path.display()
                        ))
                        .strong()
                        .color(TEXT),
                    );
                    ui.label(
                        RichText::new(tr!(lang, "Restart to use the new version."))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, tr!(lang, "Restart now")).clicked() {
                            restart_now = true;
                        }
                    });
                });
            });
        if restart_now {
            self.restart_app(&ctx);
        }
    }

    fn topbar(&mut self, root_ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let mut choose_profile: Option<String> = None;
        let mut apply_clicked = false;
        let profiles = self.profiles.clone();
        let active = self.settings.active_profile.clone();
        let connected = self.is_connected();
        let mode = self.connection_mode();
        let dirty = self.profile != self.saved_profile;
        egui::Panel::top("topbar")
            .exact_size(58.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(root_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("Ajazz AK820 Pro")
                            .size(15.0)
                            .strong()
                            .color(TEXT),
                    );
                    let dot_color = if connected { OK } else { MUTED };
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 18.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, dot_color);
                    ui.label(
                        RichText::new(if connected {
                            trf!(self.settings.language, "Connected · {}", mode)
                        } else {
                            tr!(self.settings.language, "Not detected").to_owned()
                        })
                        .size(12.0)
                        .color(if connected { OK } else { MUTED }),
                    );
                    if self.dry_run {
                        badge(ui, tr!(lang, "Dry-run"), WARN);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, tr!(lang, "Apply to keyboard")).clicked() {
                            apply_clicked = true;
                        }
                        if dirty {
                            badge(ui, tr!(lang, "Unsaved changes"), ACCENT);
                        } else {
                            badge(ui, tr!(lang, "Saved"), OK);
                        }
                        ui.separator();
                        if profiles.len() <= 4 {
                            for name in profiles.iter().rev() {
                                let selected = *name == active;
                                if chip(ui, name, selected).clicked() && !selected {
                                    choose_profile = Some(name.clone());
                                }
                            }
                        } else {
                            egui::ComboBox::from_id_salt("topbar_profile")
                                .selected_text(active.clone())
                                .width(112.0)
                                .show_ui(ui, |ui| {
                                    for name in &profiles {
                                        if ui.selectable_label(*name == active, name).clicked() {
                                            choose_profile = Some(name.clone());
                                        }
                                    }
                                });
                        }
                        ui.label(RichText::new(tr!(lang, "Profile")).size(11.0).color(MUTED));
                    });
                });
            });
        if let Some(name) = choose_profile {
            self.switch_profile(&name);
        }
        if apply_clicked {
            self.apply_profile();
        }
    }

    fn sidebar(&mut self, root_ui: &mut egui::Ui) {
        let lang = self.settings.language;
        egui::Panel::left("sidebar")
            .exact_size(232.0)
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
                            RichText::new(format!("v{APP_VERSION} · {}", tr!(lang, "Studio")))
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
                    if sidebar_nav(ui, tab, active, lang).clicked() {
                        self.tab = tab;
                        self.recording_key = false;
                        self.recording_super = false;
                        self.recording_macro = false;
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
                    let connected = self.is_connected();
                    let status_color = if connected { OK } else { MUTED };
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, status_color);
                        ui.label(
                            RichText::new(if connected {
                                trf!(lang, "Connected ({})", self.connection_mode())
                            } else {
                                tr!(lang, "No device").to_owned()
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
        let lang = self.settings.language;
        egui::Panel::bottom("status_bar")
            .exact_size(30.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    let color = if self.status_error { ERROR } else { MUTED };
                    ui.label(RichText::new(&self.status).size(11.5).color(color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(trf!(lang, "Profile: {}", self.settings.active_profile))
                                .size(11.0)
                                .color(MUTED),
                        );
                        if self.profile != self.saved_profile {
                            ui.label(
                                RichText::new(tr!(lang, "Unsaved changes"))
                                    .size(11.0)
                                    .color(ACCENT),
                            );
                        }
                    });
                });
            });
    }
}

fn profiles_dir_names(dir: &Path) -> Vec<String> {
    crate::model::list_profiles(dir)
}

fn restart_required_path(outcome: &Option<InstallOutcome>) -> Option<PathBuf> {
    match outcome {
        Some(InstallOutcome::RestartRequired { installed_path }) => Some(installed_path.clone()),
        _ => None,
    }
}

/// Path of the binary to launch after an update. Prefers the freshly installed
/// path, then `current_exe()` with a Linux ` (deleted)` suffix stripped (the
/// old executable was replaced on disk by the update), and finally the binary
/// name so the PATH lookup in the shell finds it.
fn restart_executable(outcome: &Option<InstallOutcome>) -> PathBuf {
    let current = std::env::current_exe().ok();
    resolve_restart_executable(outcome, current.as_deref())
}

fn resolve_restart_executable(outcome: &Option<InstallOutcome>, current: Option<&Path>) -> PathBuf {
    if let Some(InstallOutcome::RestartRequired { installed_path }) = outcome {
        if installed_path.is_file() {
            return installed_path.clone();
        }
    }
    if let Some(current) = current {
        let text = current.to_string_lossy();
        if let Some(stripped) = text.strip_suffix(" (deleted)") {
            let candidate = PathBuf::from(stripped);
            if candidate.is_file() {
                return candidate;
            }
        }
        if current.is_file() {
            return current.to_path_buf();
        }
    }
    PathBuf::from("ak820-linux")
}

/// Starts the replacement binary from a short-lived detached shell helper that
/// waits for this process to exit, then `exec`s the new binary in its own
/// process group with inherited environment (DISPLAY, WAYLAND_DISPLAY,
/// XDG_RUNTIME_DIR, ...) and detached stdio.
fn spawn_restart_process(exe: &Path) -> std::io::Result<std::process::Child> {
    Command::new("/bin/sh")
        .arg("-c")
        .arg("sleep 0.5; exec \"$1\"")
        .arg("ak820-restart")
        .arg(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

impl Drop for GuiApp {
    fn drop(&mut self) {
        self.live_stop.store(true, Ordering::SeqCst);
    }
}

fn x11_display_available() -> bool {
    std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty())
}

/// GET_FEATURE polling runs only while the window is shown and an RGB preview
/// tab (Lighting or Per-Key RGB) is open; hidden/minimized/occluded windows and
/// every other tab keep it fully stopped. Dry-run does not disable reads.
fn live_polling_enabled(
    hidden: bool,
    quitting: bool,
    tab: Tab,
    viewport: &egui::ViewportInfo,
) -> bool {
    let focused = viewport.focused == Some(true);
    !hidden
        && !quitting
        && matches!(tab, Tab::Lighting | Tab::PerKey)
        && (viewport.visible().unwrap_or(true) || focused)
        && viewport.minimized != Some(true)
        && (viewport.occluded != Some(true) || focused)
}

pub fn expand_path(input: &str) -> PathBuf {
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
            self.hidden = true;
            self.live_active.store(false, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.poll_tray(ctx);
        self.poll_updates(ctx);
        self.handle_close_request(ctx);
        self.finish_pending_focus(ctx);
        self.update_live_activity(ctx);
        if !self.hidden {
            self.maybe_auto_update(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.hide_on_first_frame {
            self.hide_on_first_frame = false;
            self.hidden = true;
            self.live_active.store(false, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.poll_tray(&ctx);
        self.poll_updates(&ctx);
        self.handle_close_request(&ctx);
        self.finish_pending_focus(&ctx);
        self.update_live_activity(&ctx);

        if ctx.input(|input| {
            input.key_pressed(egui::Key::Q)
                && input.modifiers.command
                && !self.recording_key
                && !self.recording_macro
        }) {
            self.quitting = true;
            self.live_active.store(false, Ordering::SeqCst);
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
        self.topbar(ui);
        self.update_banner(ui);
        self.status_bar(ui);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(18, 14)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .id_salt(("tab_scroll", self.tab.index()))
                    .show(ui, |ui| match self.tab {
                        Tab::Overview => self.tab_overview(ui),
                        Tab::Lighting => self.tab_lighting(ui),
                        Tab::PerKey => self.tab_perkey(ui),
                        Tab::Keys => self.tab_keys(ui),
                        Tab::Tft => self.tab_tft(ui),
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
             AK820-Linux native GUI for the Ajazz AK820 Pro (backlight, per-key RGB, TFT screen, \
             keymap & macros, tray, autostart and verified updates).\n\
             Usage: ak820-linux [--version] [--help] [--minimized|--tray] [--dry-run]\n\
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
    // Single-instance presence lock: ak820-sync.service skips its startup sync
    // while this lock is held, and a second GUI launch exits instead of
    // opening the same HID collection twice.
    let app_lock = match hidlock::AppLock::try_acquire() {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            eprintln!("ak820-linux: already running (another instance owns the keyboard); exiting");
            return Ok(());
        }
        Err(error) => {
            eprintln!("ak820-linux: warning: cannot create run lock: {error}");
            None
        }
    };
    let settings_start_minimized = AppSettings::load(&AppSettings::path_in(&config_dir))
        .ok()
        .flatten()
        .map(|settings| settings.start_minimized)
        .unwrap_or(false);
    let start_minimized = settings_start_minimized
        || args
            .iter()
            .any(|arg| arg == "--minimized" || arg == "--tray" || arg == "--hidden");
    let start_dry_run = args.iter().any(|arg| arg == "--dry-run");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AK820-Linux — Ajazz AK820 Pro")
        .with_app_id("ak820-linux")
        .with_inner_size([1260.0, 840.0])
        .with_min_inner_size([1080.0, 700.0])
        .with_visible(!start_minimized);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    // winit's Wayland backend implements `Window::set_visible` as a no-op, so
    // `ViewportCommand::Visible(false)` cannot hide to the tray there. XWayland
    // is available on Wayland desktops (DISPLAY set), where winit's X11 backend
    // unmaps/maps the window reliably — use it for working hide/restore, like
    // lx-hub-next's GTK window.hide()/show() pair.
    #[cfg(target_os = "linux")]
    if x11_display_available() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        }));
    }
    eframe::run_native(
        "ak820-linux",
        options,
        Box::new(move |cc| {
            if !start_minimized {
                cc.egui_ctx.request_repaint();
            }
            Ok(Box::new(GuiApp::new(
                cc,
                start_minimized,
                start_dry_run,
                app_lock,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_banner_path_is_exposed_for_installed_updates() {
        assert_eq!(restart_required_path(&None), None);
        let path = PathBuf::from("/usr/bin/ak820-linux");
        let outcome = Some(InstallOutcome::RestartRequired {
            installed_path: path.clone(),
        });
        assert_eq!(restart_required_path(&outcome), Some(path));
        let manual = Some(InstallOutcome::ManualDownload {
            path: PathBuf::from("/tmp/pkg.tar.gz"),
            instructions: "install manually".to_owned(),
        });
        assert_eq!(restart_required_path(&manual), None);
    }

    #[test]
    fn live_polling_gate_follows_window_and_tab_state() {
        let mut viewport = egui::ViewportInfo::default();
        assert!(live_polling_enabled(false, false, Tab::Lighting, &viewport));
        assert!(live_polling_enabled(false, false, Tab::PerKey, &viewport));
        for tab in [
            Tab::Overview,
            Tab::Keys,
            Tab::Tft,
            Tab::Settings,
            Tab::Diagnostics,
            Tab::About,
        ] {
            assert!(!live_polling_enabled(false, false, tab, &viewport));
        }
        assert!(!live_polling_enabled(true, false, Tab::Lighting, &viewport));
        assert!(!live_polling_enabled(false, true, Tab::Lighting, &viewport));
        // `--dry-run` only blocks writes; live GET_FEATURE preview reads stay on.
        assert!(live_polling_enabled(false, false, Tab::Lighting, &viewport));
        viewport.minimized = Some(true);
        assert!(!live_polling_enabled(
            false,
            false,
            Tab::Lighting,
            &viewport
        ));
        viewport.minimized = Some(false);
        viewport.occluded = Some(true);
        assert!(!live_polling_enabled(
            false,
            false,
            Tab::Lighting,
            &viewport
        ));
        // A focused window is on screen even if a compositor reports it as
        // occluded; keep live colour polling running while the user is using it.
        viewport.focused = Some(true);
        assert!(live_polling_enabled(false, false, Tab::Lighting, &viewport));
        viewport.focused = Some(false);
        assert!(!live_polling_enabled(
            false,
            false,
            Tab::Lighting,
            &viewport
        ));
        viewport.occluded = Some(false);
        assert!(live_polling_enabled(false, false, Tab::Lighting, &viewport));
    }

    fn test_temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ak820-restart-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn restart_executable_prefers_installed_and_survives_deleted_suffix() {
        let dir = test_temp_dir("exe");
        let installed = dir.join("installed-ak820-linux");
        std::fs::write(&installed, b"#!/bin/sh\n").unwrap();
        let outcome = Some(InstallOutcome::RestartRequired {
            installed_path: installed.clone(),
        });
        // The freshly installed path wins over current_exe().
        assert_eq!(
            resolve_restart_executable(&outcome, Some(Path::new("/old/ak820-linux"))),
            installed
        );
        // A replaced binary reports "<path> (deleted)" from /proc/self/exe;
        // resolve it to the new file on disk, never the deleted path.
        let replaced = dir.join("ak820-linux");
        std::fs::write(&replaced, b"#!/bin/sh\n").unwrap();
        let deleted = PathBuf::from(format!("{} (deleted)", replaced.display()));
        assert_eq!(resolve_restart_executable(&None, Some(&deleted)), replaced);
        // Missing installed path falls back to the stripped current_exe path.
        let missing = Some(InstallOutcome::RestartRequired {
            installed_path: dir.join("missing"),
        });
        assert_eq!(
            resolve_restart_executable(&missing, Some(&deleted)),
            replaced
        );
        // Nothing usable on disk: fall back to the PATH-resolved binary name.
        assert_eq!(
            resolve_restart_executable(&None, Some(Path::new("/no/such/ak820-linux"))),
            PathBuf::from("ak820-linux")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restart_helper_spawns_detached_process_with_inherited_env() {
        use std::os::unix::fs::PermissionsExt;
        let dir = test_temp_dir("spawn");
        let script = dir.join("fake-ak820-linux");
        let marker = dir.join("started.txt");
        std::fs::write(
            &script,
            b"#!/bin/sh\nprintf 'ok:%s:%s' \"$AK820_RESTART_TEST_TOKEN\" \"$DISPLAY\" > \"$AK820_RESTART_TEST_MARKER\"\nexit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let token = format!("token-{}", std::process::id());
        std::env::set_var("AK820_RESTART_TEST_TOKEN", &token);
        std::env::set_var("AK820_RESTART_TEST_MARKER", &marker);
        let previous_display = std::env::var_os("DISPLAY");
        std::env::set_var("DISPLAY", ":77");

        let mut child = spawn_restart_process(&script).expect("spawn restart helper");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !marker.is_file() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = child.wait().unwrap();
        assert!(status.success(), "restart helper exited with {status:?}");
        let text = std::fs::read_to_string(&marker).unwrap_or_default();
        assert_eq!(text, format!("ok:{token}::77"));

        match previous_display {
            Some(value) => std::env::set_var("DISPLAY", value),
            None => std::env::remove_var("DISPLAY"),
        }
        std::env::remove_var("AK820_RESTART_TEST_TOKEN");
        std::env::remove_var("AK820_RESTART_TEST_MARKER");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
