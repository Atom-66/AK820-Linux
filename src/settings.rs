//! Application settings persisted in `~/.config/ak820-linux/app.json`.
//!
//! Separated from the shared `config.toml` profile so the CLI and systemd
//! service keep reading only confirmed profile fields, while GUI preferences
//! (tray, autostart, local hardware settings pending HID confirmation and
//! update preferences) live next to it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::lighting::RgbCorrection;
use crate::protocol::{
    KEY_RESPONSE_MAX, KEY_RESPONSE_MIN, SLEEP_OPTION_30_MIN, SLEEP_OPTION_5_MIN,
};

pub const APP_SETTINGS_FILE: &str = "app.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyboardLanguage {
    #[default]
    English,
    Chinese,
}

impl KeyboardLanguage {
    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Chinese => "中文",
        }
    }
}

/// GUI and local device preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Hide to the system tray when the window close button is pressed.
    pub close_to_tray: bool,
    /// Start hidden in the tray (also used by the autostart entry).
    pub start_minimized: bool,
    /// Send the current clock to the TFT right after the GUI starts.
    pub sync_clock_on_start: bool,
    /// Mirror the autostart entry in `~/.config/autostart/ak820-linux.desktop`.
    pub autostart_enabled: bool,
    /// Included in autostart description; clock sync at login follows
    /// `sync_clock_on_start`.
    pub autostart_sync_clock: bool,
    /// Menu language on the TFT screen (local setting pending HID capture).
    pub language: KeyboardLanguage,
    pub win_lock: bool,
    /// Confirmed Sleep Time option byte (0=No sleep, 1=1 min, 2=5 min, 3=30 min).
    pub sleep_time_option: u8,
    /// Confirmed Key Response Time / debounce level (1..=5).
    pub key_response_level: u8,
    pub sleep_timeout_min: u16,
    pub backlight_timeout_min: u16,
    pub polling_rate_hz: u16,
    pub debounce_ms: u8,
    pub tft_clock_style: String,
    pub active_profile: String,
    pub updates_auto_check: bool,
    pub rgb_correction: RgbCorrection,
    pub preview_corrected: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            start_minimized: false,
            sync_clock_on_start: true,
            autostart_enabled: false,
            autostart_sync_clock: true,
            language: KeyboardLanguage::English,
            win_lock: false,
            sleep_time_option: SLEEP_OPTION_5_MIN,
            key_response_level: KEY_RESPONSE_MIN,
            sleep_timeout_min: 300,
            backlight_timeout_min: 0,
            polling_rate_hz: 1000,
            debounce_ms: 0,
            tft_clock_style: "digital".to_owned(),
            active_profile: "default".to_owned(),
            updates_auto_check: true,
            rgb_correction: RgbCorrection::default(),
            preview_corrected: false,
        }
    }
}

impl AppSettings {
    pub fn path_in(config_dir: &Path) -> PathBuf {
        config_dir.join(APP_SETTINGS_FILE)
    }

    pub fn clamp_values(&mut self) {
        self.rgb_correction = self.rgb_correction.clamped();
        self.sleep_time_option = self.sleep_time_option.min(SLEEP_OPTION_30_MIN);
        self.key_response_level = self
            .key_response_level
            .clamp(KEY_RESPONSE_MIN, KEY_RESPONSE_MAX);
        self.polling_rate_hz = self.polling_rate_hz.clamp(125, 8000);
        self.sleep_timeout_min = self.sleep_timeout_min.min(1440);
        self.backlight_timeout_min = self.backlight_timeout_min.min(1440);
        self.debounce_ms = self.debounce_ms.min(50);
        if self.tft_clock_style.trim().is_empty() {
            self.tft_clock_style = "digital".to_owned();
        }
        if self.active_profile.trim().is_empty() {
            self.active_profile = "default".to_owned();
        }
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("cannot read {}: {err}", path.display())),
        };
        let mut settings: Self = serde_json::from_str(&text)
            .map_err(|err| format!("invalid {}: {err}", path.display()))?;
        settings.clamp_values();
        Ok(Some(settings))
    }

    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        Ok(Self::load(path)?.unwrap_or_default())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut clean = self.clone();
        clean.clamp_values();
        let text = serde_json::to_string_pretty(&clean)
            .map_err(|err| format!("cannot serialize app settings: {err}"))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
            }
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|err| format!("cannot write {}: {err}", tmp.display()))?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("cannot replace {}: {err}", path.display()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ak820-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join(APP_SETTINGS_FILE)
    }

    #[test]
    fn defaults_match_product_requirements() {
        let settings = AppSettings::default();
        assert!(settings.close_to_tray);
        assert!(!settings.start_minimized);
        assert!(settings.sync_clock_on_start);
        assert!(!settings.autostart_enabled);
        assert!(settings.autostart_sync_clock);
        assert_eq!(settings.language, KeyboardLanguage::English);
        assert!(settings.updates_auto_check);
        assert_eq!(settings.active_profile, "default");
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_path("roundtrip");
        let mut settings = AppSettings {
            close_to_tray: false,
            start_minimized: true,
            language: KeyboardLanguage::Chinese,
            polling_rate_hz: 1000,
            ..Default::default()
        };
        settings.rgb_correction.r_gain = 1.25;
        settings.save(&path).unwrap();
        let loaded = AppSettings::load(&path).unwrap().unwrap();
        assert!(!loaded.close_to_tray);
        assert!(loaded.start_minimized);
        assert_eq!(loaded.language, KeyboardLanguage::Chinese);
        assert!((loaded.rgb_correction.r_gain - 1.25).abs() < 0.001);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_file_uses_defaults_and_clamps_values() {
        let path = temp_path("missing");
        assert_eq!(AppSettings::load(&path).unwrap(), None);
        let mut settings = AppSettings {
            polling_rate_hz: 65535,
            debounce_ms: 99,
            ..Default::default()
        };
        settings.clamp_values();
        assert_eq!(settings.polling_rate_hz, 8000);
        assert_eq!(settings.debounce_ms, 50);
    }
}
