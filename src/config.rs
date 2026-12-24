//! Shared profile configuration (`~/.config/ak820-linux/config.toml`).
//!
//! The same file is read by the CLI (`ak820ctl apply`), the `systemd --user`
//! oneshot service and the optional `ak820-linux` GUI frontend.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::protocol::{
    Rgb, LIGHT_BRIGHTNESS_MAX, LIGHT_DEFAULT_BRIGHTNESS, LIGHT_DEFAULT_SPEED, LIGHT_DIRECTION_MAX,
    LIGHT_MODE_COUNT, LIGHT_MODE_STATIC, LIGHT_SPEED_MAX, TFT_SLOT_MAX,
};

/// Environment variable overriding the profile path (handy for tests and
/// alternative profiles).
pub const CONFIG_ENV: &str = "AK820LINUX_CONFIG";

/// Legacy environment variable kept for compatibility with pre-0.3 scripts.
pub const LEGACY_CONFIG_ENV: &str = "AK820CTL_CONFIG";

/// Directory name used by versions before the AK820-Linux rename.
pub const LEGACY_CONFIG_DIR: &str = "ak820ctl";

/// TFT screen settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TftConfig {
    /// 1-based screen slot updated by the clock transaction.
    pub slot: u8,
    /// Path to the last image/GIF chosen in the GUI. It is stored for the
    /// user's convenience; uploading it is not implemented yet because the
    /// image transfer path is still pending hardware verification.
    pub last_image: String,
}

impl Default for TftConfig {
    fn default() -> Self {
        Self {
            slot: 1,
            last_image: String::new(),
        }
    }
}

/// Full profile shared between CLI, systemd unit and GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Run the TFT clock synchronization when applying the profile.
    pub time_sync: bool,
    /// Lighting effect ID (`0..=19`, see `PROTOCOL.md`).
    pub rgb_mode: u8,
    /// Backlight colour as `#RRGGBB`.
    pub rgb_color: String,
    /// `0` = single colour, `1` = rainbow.
    pub rgb_color_mode: u8,
    /// Brightness `0..=5`.
    pub brightness: u8,
    /// Effect speed `0..=5`.
    pub speed: u8,
    /// Effect direction `0..=3`.
    pub direction: u8,
    pub tft: TftConfig,
    /// Local keymap entries (placeholder until key remapping is documented
    /// and hardware-verified; stored in the profile only).
    pub keymaps: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            time_sync: true,
            rgb_mode: LIGHT_MODE_STATIC,
            rgb_color: "#ff8000".to_owned(),
            rgb_color_mode: 0,
            brightness: LIGHT_DEFAULT_BRIGHTNESS,
            speed: LIGHT_DEFAULT_SPEED,
            direction: 0,
            tft: TftConfig::default(),
            keymaps: BTreeMap::new(),
        }
    }
}

/// Profile validation error listing every invalid field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError(pub Vec<String>);

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("; "))
    }
}

impl std::error::Error for ValidationError {}

impl Config {
    fn config_base() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|value| !value.is_empty())
                    .map(|home| PathBuf::from(home).join(".config"))
            })
            .unwrap_or_else(|| PathBuf::from(".config"))
    }

    /// Default profile location: `$AK820LINUX_CONFIG` (or legacy
    /// `$AK820CTL_CONFIG`), else `$XDG_CONFIG_HOME/ak820-linux/config.toml`,
    /// else `$HOME/.config/ak820-linux/config.toml`.
    pub fn default_path() -> PathBuf {
        for name in [CONFIG_ENV, LEGACY_CONFIG_ENV] {
            if let Some(path) = std::env::var_os(name) {
                if !path.is_empty() {
                    return PathBuf::from(path);
                }
            }
        }
        Self::config_base().join("ak820-linux").join("config.toml")
    }

    /// Location used by versions before the AK820-Linux rename.
    pub fn legacy_path() -> PathBuf {
        Self::config_base()
            .join(LEGACY_CONFIG_DIR)
            .join("config.toml")
    }

    /// Loads the profile at `path`; if it is missing, migrates an existing
    /// profile from the legacy `~/.config/ak820ctl/config.toml` location.
    pub fn load_migrating(path: &Path) -> Result<Option<Self>, String> {
        if let Some(config) = Self::load(path)? {
            return Ok(Some(config));
        }
        let legacy = Self::legacy_path();
        if legacy == path {
            return Ok(None);
        }
        let Some(config) = Self::load(&legacy)? else {
            return Ok(None);
        };
        let _ = config.save(path);
        Ok(Some(config))
    }

    /// Colour configured in the profile.
    pub fn rgb(&self) -> Result<Rgb, String> {
        Rgb::parse_hex(&self.rgb_color)
    }

    /// Validates every field, returning all problems at once.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let mut errors = Vec::new();
        if self.rgb_mode >= LIGHT_MODE_COUNT {
            errors.push(format!(
                "rgb_mode must be 0..={} (got {})",
                LIGHT_MODE_COUNT - 1,
                self.rgb_mode
            ));
        }
        if let Err(error) = Rgb::parse_hex(&self.rgb_color) {
            errors.push(format!("rgb_color: {error}"));
        }
        if self.rgb_color_mode > 1 {
            errors.push(format!(
                "rgb_color_mode must be 0 (single colour) or 1 (rainbow), got {}",
                self.rgb_color_mode
            ));
        }
        if self.brightness > LIGHT_BRIGHTNESS_MAX {
            errors.push(format!(
                "brightness must be 0..={LIGHT_BRIGHTNESS_MAX} (got {})",
                self.brightness
            ));
        }
        if self.speed > LIGHT_SPEED_MAX {
            errors.push(format!(
                "speed must be 0..={LIGHT_SPEED_MAX} (got {})",
                self.speed
            ));
        }
        if self.direction > LIGHT_DIRECTION_MAX {
            errors.push(format!(
                "direction must be 0..={LIGHT_DIRECTION_MAX} (got {})",
                self.direction
            ));
        }
        if self.tft.slot == 0 || self.tft.slot > TFT_SLOT_MAX {
            errors.push(format!(
                "tft.slot must be 1..={TFT_SLOT_MAX} (got {})",
                self.tft.slot
            ));
        }
        for key in self.keymaps.keys() {
            if key.trim().is_empty() {
                errors.push("keymaps keys must not be empty".to_owned());
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ValidationError(errors))
        }
    }

    /// Parses and validates a profile from TOML text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Config = toml::from_str(text).map_err(|e| format!("invalid profile: {e}"))?;
        config.validate().map_err(|e| e.to_string())?;
        Ok(config)
    }

    /// Serializes the profile as pretty TOML after validation.
    pub fn to_toml(&self) -> Result<String, String> {
        self.validate().map_err(|e| e.to_string())?;
        let mut text = toml::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize profile: {e}"))?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok(text)
    }

    /// Loads a profile. Returns `Ok(None)` when the file does not exist,
    /// mirroring the CLI `apply` fallback to time-sync-only.
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let config = Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(config))
    }

    /// Loads the profile or falls back to defaults (used by the GUI).
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        Ok(Self::load(path)?.unwrap_or_default())
    }

    /// Validates and saves the profile, creating parent directories.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_toml()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.toml".to_owned());
        let tmp = path.with_file_name(format!(".{file_name}.tmp"));
        fs::write(&tmp, &text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        if let Err(error) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("cannot replace {}: {error}", path.display()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ak820-linux-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir.join("config.toml")
    }

    #[test]
    fn default_profile_is_valid_and_serializable() {
        let config = Config::default();
        assert!(config.time_sync);
        assert_eq!(config.rgb_mode, LIGHT_MODE_STATIC);
        assert_eq!(config.rgb_color, "#ff8000");
        assert_eq!(config.brightness, 5);
        assert_eq!(config.speed, 3);
        assert_eq!(config.tft.slot, 1);
        config.validate().unwrap();
        let text = config.to_toml().unwrap();
        assert!(text.contains("time_sync = true"));
        assert!(text.contains("rgb_color = \"#ff8000\""));
        assert!(text.contains("brightness = 5"));
        assert!(text.contains("speed = 3"));
        assert!(text.contains("[tft]"));
    }

    #[test]
    fn parse_round_trips_full_profile() {
        let text = r##"
time_sync = true
rgb_mode = 4
rgb_color = "#12abEF"
rgb_color_mode = 1
brightness = 2
speed = 4
direction = 1

[tft]
slot = 3
last_image = "/tmp/picture.gif"

[keymaps]
CapsLock = "Esc"
"##;
        let config = Config::parse(text).unwrap();
        assert_eq!(config.rgb_mode, 4);
        assert_eq!(
            config.rgb().unwrap(),
            Rgb {
                r: 0x12,
                g: 0xab,
                b: 0xef
            }
        );
        assert_eq!(config.rgb_color_mode, 1);
        assert_eq!(config.brightness, 2);
        assert_eq!(config.speed, 4);
        assert_eq!(config.direction, 1);
        assert_eq!(config.tft.slot, 3);
        assert_eq!(config.tft.last_image, "/tmp/picture.gif");
        assert_eq!(
            config.keymaps.get("CapsLock").map(String::as_str),
            Some("Esc")
        );
        let reparsed = Config::parse(&config.to_toml().unwrap()).unwrap();
        assert_eq!(reparsed, config);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let config = Config::parse("rgb_color = \"#112233\"\n").unwrap();
        assert!(config.time_sync);
        assert_eq!(config.rgb_mode, LIGHT_MODE_STATIC);
        assert_eq!(config.rgb_color, "#112233");
        assert_eq!(config.brightness, LIGHT_DEFAULT_BRIGHTNESS);
        assert_eq!(config.tft.slot, 1);
        assert!(config.keymaps.is_empty());
    }

    #[test]
    fn validation_reports_out_of_range_fields() {
        let config = Config {
            rgb_mode: 99,
            rgb_color: "orange".to_owned(),
            rgb_color_mode: 2,
            brightness: 9,
            speed: 6,
            direction: 4,
            tft: TftConfig {
                slot: 0,
                last_image: String::new(),
            },
            keymaps: BTreeMap::from([(" ".to_owned(), "Esc".to_owned())]),
            ..Config::default()
        };
        let errors = config.validate().unwrap_err();
        assert_eq!(errors.0.len(), 8, "{errors}");
        let joined = errors.to_string();
        assert!(joined.contains("rgb_mode"));
        assert!(joined.contains("rgb_color"));
        assert!(joined.contains("brightness"));
        assert!(joined.contains("tft.slot"));
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = temp_path("save");
        let mut config = Config {
            rgb_color: "#00ff80".to_owned(),
            ..Config::default()
        };
        config.tft.last_image = "/home/user/wave.gif".to_owned();
        config
            .keymaps
            .insert("CapsLock".to_owned(), "Esc".to_owned());
        config.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap().unwrap();
        assert_eq!(loaded, config);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_missing_file_returns_none() {
        let path = temp_path("missing");
        assert_eq!(Config::load(&path).unwrap(), None);
        let loaded = Config::load_or_default(&path).unwrap();
        assert_eq!(loaded, Config::default());
    }

    #[test]
    fn save_rejects_invalid_profile() {
        let path = temp_path("invalid");
        let config = Config {
            brightness: 80,
            ..Config::default()
        };
        assert!(config.save(&path).is_err());
        assert!(!path.exists());
    }
}
