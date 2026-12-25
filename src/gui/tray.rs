//! StatusNotifierItem / AppIndicator tray integration via `ksni`.
//!
//! Menu: Open AK820-Linux, Active profile (submenu), Sync time now,
//! separator, Quit (localized EN/ZH). Left click activates (toggle window)
//! through `Tray::activate`.

use std::sync::{Arc, Mutex};

use eframe::egui;

use super::i18n::tr;
use crate::settings::KeyboardLanguage;
use ksni::blocking::TrayMethods;
use ksni::menu::{StandardItem, SubMenu};
use ksni::MenuItem;

const APP_ICON_PNG: &[u8] = include_bytes!("../../packaging/icons/ak820-linux-256.png");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    SyncTime,
    SelectProfile(String),
    Quit,
}

#[derive(Clone)]
pub struct TrayShared {
    pub events: Arc<Mutex<Vec<TrayEvent>>>,
    pub profiles: Arc<Mutex<Vec<String>>>,
    pub active_profile: Arc<Mutex<String>>,
    pub language: Arc<Mutex<KeyboardLanguage>>,
    pub ctx: Option<egui::Context>,
}

impl TrayShared {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
            profiles: Arc::new(Mutex::new(vec!["default".to_owned()])),
            active_profile: Arc::new(Mutex::new("default".to_owned())),
            language: Arc::new(Mutex::new(KeyboardLanguage::English)),
            ctx: Some(ctx),
        }
    }

    pub fn push(&self, event: TrayEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    pub fn take_events(&self) -> Vec<TrayEvent> {
        self.events
            .lock()
            .map(|mut events| std::mem::take(&mut *events))
            .unwrap_or_default()
    }

    pub fn set_profiles(&self, profiles: Vec<String>, active: &str) {
        if let Ok(mut guard) = self.profiles.lock() {
            *guard = profiles;
        }
        if let Ok(mut guard) = self.active_profile.lock() {
            *guard = active.to_owned();
        }
    }

    pub fn set_language(&self, language: KeyboardLanguage) {
        if let Ok(mut guard) = self.language.lock() {
            *guard = language;
        }
    }
}

pub struct Ak820Tray {
    shared: TrayShared,
}

fn icon_pixmap() -> Vec<ksni::Icon> {
    let Ok(image) = image::load_from_memory(APP_ICON_PNG) else {
        return Vec::new();
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut data = rgba.into_raw();
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    vec![ksni::Icon {
        width: width as i32,
        height: height as i32,
        data,
    }]
}

impl ksni::Tray for Ak820Tray {
    fn id(&self) -> String {
        "ak820-linux".to_owned()
    }

    fn title(&self) -> String {
        "AK820-Linux".to_owned()
    }

    fn icon_name(&self) -> String {
        "ak820-linux".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        icon_pixmap()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        // Left click restores/focuses the window (requirement: tray click shows
        // the window; closing X hides it to the tray).
        self.shared.push(TrayEvent::ShowWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let profiles = self
            .shared
            .profiles
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let active = self
            .shared
            .active_profile
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let lang = self
            .shared
            .language
            .lock()
            .map(|guard| *guard)
            .unwrap_or(KeyboardLanguage::English);

        let open_shared = self.shared.clone();
        let open = StandardItem {
            label: tr!(lang, "Open AK820-Linux").to_owned(),
            icon_name: "ak820-linux".to_owned(),
            activate: Box::new(move |_this: &mut Self| {
                open_shared.push(TrayEvent::ShowWindow);
            }),
            ..Default::default()
        };
        let mut profile_items: Vec<MenuItem<Self>> = profiles
            .iter()
            .map(|name| {
                let label = if name == &active {
                    format!("✓ {name}")
                } else {
                    name.clone()
                };
                let shared = self.shared.clone();
                let value = name.clone();
                StandardItem {
                    label,
                    activate: Box::new(move |_this: &mut Self| {
                        shared.push(TrayEvent::SelectProfile(value.clone()));
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();
        if profile_items.is_empty() {
            profile_items.push(
                StandardItem {
                    label: "default".to_owned(),
                    ..Default::default()
                }
                .into(),
            );
        }
        let profiles_menu = SubMenu {
            label: tr!(lang, "Active profile").to_owned(),
            submenu: profile_items,
            ..Default::default()
        };
        let sync_shared = self.shared.clone();
        let sync = StandardItem {
            label: tr!(lang, "Sync time now").to_owned(),
            activate: Box::new(move |_this: &mut Self| {
                sync_shared.push(TrayEvent::SyncTime);
            }),
            ..Default::default()
        };
        let quit_shared = self.shared.clone();
        let quit = StandardItem {
            label: tr!(lang, "Quit").to_owned(),
            icon_name: "application-exit".to_owned(),
            activate: Box::new(move |_this: &mut Self| {
                quit_shared.push(TrayEvent::Quit);
            }),
            ..Default::default()
        };
        vec![
            open.into(),
            profiles_menu.into(),
            sync.into(),
            MenuItem::Separator,
            quit.into(),
        ]
    }
}

pub struct TrayHandle {
    pub shared: TrayShared,
    _handle: Option<ksni::blocking::Handle<Ak820Tray>>,
    available: bool,
}

impl TrayHandle {
    /// True only when the StatusNotifierItem service is registered on the
    /// session bus (watcher present, tray not disabled). Closing the window
    /// must never hide the app when this is false.
    pub fn available(&self) -> bool {
        self.available
    }

    /// Rebinds menu labels (language/profile changes) in the running tray.
    pub fn refresh(&self) {
        if let Some(handle) = &self._handle {
            let _ = handle.update(|_| ());
        }
    }
}

fn session_bus_available() -> bool {
    if std::env::var("AK820_DISABLE_TRAY").is_ok() {
        return false;
    }
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return true;
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| std::path::PathBuf::from(dir).join("bus").exists())
        .unwrap_or(false)
}

pub fn start(ctx: Option<egui::Context>) -> TrayHandle {
    let shared = match &ctx {
        Some(ctx) => TrayShared::new(ctx.clone()),
        None => TrayShared {
            events: Arc::new(Mutex::new(Vec::new())),
            profiles: Arc::new(Mutex::new(vec!["default".to_owned()])),
            active_profile: Arc::new(Mutex::new("default".to_owned())),
            language: Arc::new(Mutex::new(KeyboardLanguage::English)),
            ctx: None,
        },
    };
    if !session_bus_available() {
        return TrayHandle {
            shared,
            _handle: None,
            available: false,
        };
    }
    let tray = Ak820Tray {
        shared: shared.clone(),
    };
    // Require a real StatusNotifierWatcher: with assume_sni_available(true)
    // ksni succeeds even when no tray host can display the icon, which would
    // strand a close-to-tray window with no way to restore it.
    let handle = tray
        .disable_dbus_name(false)
        .assume_sni_available(false)
        .spawn()
        .ok();
    let available = handle.is_some();
    TrayHandle {
        shared,
        _handle: handle,
        available,
    }
}
