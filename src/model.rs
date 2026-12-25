//! Local data model for the rebuilt GUI: 75% + knob + TFT layout, per-layer
//! key remapping, macros, per-key colours and named profiles.
//!
//! Keymap and macro writes now have captured wire templates (`PROTOCOL.md`
//! §7); arbitrary remaps/macros beyond those templates and per-key colour
//! blocks are still stored locally and marked pending HID confirmation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;

/// One physical keycap on the AK820 Pro (75% layout + knob + TFT tile).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keycap {
    pub id: &'static str,
    pub label: &'static str,
    pub width: f32,
}

const fn k(id: &'static str, label: &'static str, width: f32) -> Keycap {
    Keycap { id, label, width }
}

/// Width of the widest row in key units (used by the visual keyboard).
pub const KEYBOARD_UNITS: f32 = 16.0;

pub const KEY_ROWS: [&[Keycap]; 6] = [
    &[
        k("esc", "Esc", 1.0),
        k("f1", "F1", 1.0),
        k("f2", "F2", 1.0),
        k("f3", "F3", 1.0),
        k("f4", "F4", 1.0),
        k("f5", "F5", 1.0),
        k("f6", "F6", 1.0),
        k("f7", "F7", 1.0),
        k("f8", "F8", 1.0),
        k("f9", "F9", 1.0),
        k("f10", "F10", 1.0),
        k("f11", "F11", 1.0),
        k("f12", "F12", 1.0),
        k("del", "Del", 1.0),
        k("knob", "Knob", 2.0),
    ],
    &[
        k("grave", "~", 1.0),
        k("1", "1", 1.0),
        k("2", "2", 1.0),
        k("3", "3", 1.0),
        k("4", "4", 1.0),
        k("5", "5", 1.0),
        k("6", "6", 1.0),
        k("7", "7", 1.0),
        k("8", "8", 1.0),
        k("9", "9", 1.0),
        k("0", "0", 1.0),
        k("minus", "-", 1.0),
        k("equal", "=", 1.0),
        k("backspace", "Bksp", 2.0),
        k("home", "Home", 1.0),
    ],
    &[
        k("tab", "Tab", 1.5),
        k("q", "Q", 1.0),
        k("w", "W", 1.0),
        k("e", "E", 1.0),
        k("r", "R", 1.0),
        k("t", "T", 1.0),
        k("y", "Y", 1.0),
        k("u", "U", 1.0),
        k("i", "I", 1.0),
        k("o", "O", 1.0),
        k("p", "P", 1.0),
        k("leftbracket", "[", 1.0),
        k("rightbracket", "]", 1.0),
        k("backslash", "\\", 1.5),
        k("pageup", "PgUp", 1.0),
    ],
    &[
        k("capslock", "CapsLock", 1.75),
        k("a", "A", 1.0),
        k("s", "S", 1.0),
        k("d", "D", 1.0),
        k("f", "F", 1.0),
        k("g", "G", 1.0),
        k("h", "H", 1.0),
        k("j", "J", 1.0),
        k("k", "K", 1.0),
        k("l", "L", 1.0),
        k("semicolon", ";", 1.0),
        k("apostrophe", "'", 1.0),
        k("enter", "Enter", 2.25),
        k("pagedown", "PgDn", 1.0),
    ],
    &[
        k("shiftleft", "Shift", 2.25),
        k("z", "Z", 1.0),
        k("x", "X", 1.0),
        k("c", "C", 1.0),
        k("v", "V", 1.0),
        k("b", "B", 1.0),
        k("n", "N", 1.0),
        k("m", "M", 1.0),
        k("comma", ",", 1.0),
        k("period", ".", 1.0),
        k("slash", "/", 1.0),
        k("shiftright", "Shift", 1.75),
        k("up", "Up", 1.0),
        k("tft", "TFT", 1.0),
    ],
    &[
        k("ctrlleft", "Ctrl", 1.25),
        k("win", "Win", 1.25),
        k("altleft", "Alt", 1.25),
        k("space", "Space", 6.25),
        k("altright", "Alt", 1.0),
        k("fn", "Fn", 1.0),
        k("ctrlright", "Ctrl", 1.0),
        k("left", "Left", 1.0),
        k("down", "Down", 1.0),
        k("right", "Right", 1.0),
    ],
];

pub fn all_key_ids() -> Vec<&'static str> {
    KEY_ROWS
        .iter()
        .flat_map(|row| row.iter().map(|key| key.id))
        .collect()
}

/// Normalized physical key centres (`x`, `y` in `0..=1`, left-to-right,
/// top-to-bottom) derived from the 75% layout geometry. Used by the RGB
/// preview so effect axes follow columns/rows of the real keyboard.
pub fn key_positions() -> BTreeMap<&'static str, (f32, f32)> {
    let rows = KEY_ROWS.len() as f32;
    let mut map = BTreeMap::new();
    for (row_index, row) in KEY_ROWS.iter().enumerate() {
        let mut cursor = 0.0f32;
        for key in *row {
            let x = (cursor + key.width * 0.5) / KEYBOARD_UNITS;
            let y = (row_index as f32 + 0.5) / rows;
            map.insert(key.id, (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
            cursor += key.width;
        }
    }
    map
}

/// Keymap layer selected in the GUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    #[default]
    Base,
    Fn,
}

impl Layer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Base => "Base",
            Self::Fn => "Fn",
        }
    }
}

/// Action assigned to a key on one layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KeyAction {
    Key { key: String },
    Combo { modifiers: Vec<String>, key: String },
    Media { key: String },
    Mouse { button: String },
    Disabled,
    Macro { macro_id: String },
}

impl Default for KeyAction {
    fn default() -> Self {
        Self::Key { key: String::new() }
    }
}

impl KeyAction {
    pub fn summary(&self, macros: &[Macro]) -> String {
        match self {
            Self::Key { key } => key.clone(),
            Self::Combo { modifiers, key } => format!("{}+{}", modifiers.join("+"), key),
            Self::Media { key } => format!("♪ {key}"),
            Self::Mouse { button } => format!("Mouse: {button}"),
            Self::Disabled => "Disabled".to_owned(),
            Self::Macro { macro_id } => macros
                .iter()
                .find(|m| &m.id == macro_id)
                .map(|m| format!("Macro: {}", m.name))
                .unwrap_or_else(|| format!("Macro: {macro_id}")),
        }
    }
}

pub const MODIFIER_NAMES: [&str; 4] = ["Ctrl", "Shift", "Alt", "Super"];
pub const MEDIA_KEYS: [&str; 8] = [
    "MediaPlayPause",
    "MediaNext",
    "MediaPrev",
    "MediaStop",
    "VolumeUp",
    "VolumeDown",
    "VolumeMute",
    "Calculator",
];
pub const MOUSE_BUTTONS: [&str; 7] = [
    "Left",
    "Right",
    "Middle",
    "Back",
    "Forward",
    "WheelUp",
    "WheelDown",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct KeymapData {
    pub base: BTreeMap<String, KeyAction>,
    #[serde(rename = "fn")]
    pub fn_layer: BTreeMap<String, KeyAction>,
}

impl KeymapData {
    pub fn layer(&self, layer: Layer) -> &BTreeMap<String, KeyAction> {
        match layer {
            Layer::Base => &self.base,
            Layer::Fn => &self.fn_layer,
        }
    }

    pub fn layer_mut(&mut self, layer: Layer) -> &mut BTreeMap<String, KeyAction> {
        match layer {
            Layer::Base => &mut self.base,
            Layer::Fn => &mut self.fn_layer,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    KeyDown,
    KeyUp,
}

impl EventKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::KeyDown => "Key Down",
            Self::KeyUp => "Key Up",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    #[default]
    Once,
    Hold,
    Loop,
}

impl PlaybackMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Once => "Once",
            Self::Hold => "On hold",
            Self::Loop => "Loop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroEvent {
    pub kind: EventKind,
    pub key: String,
    /// Delay after this event in milliseconds.
    pub delay_ms: u32,
}

impl Default for MacroEvent {
    fn default() -> Self {
        Self {
            kind: EventKind::KeyDown,
            key: String::new(),
            delay_ms: 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mode: PlaybackMode,
    #[serde(default)]
    pub events: Vec<MacroEvent>,
}

impl Macro {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mode: PlaybackMode::Once,
            events: Vec::new(),
        }
    }

    /// True when this macro matches the exact template captured from the
    /// vendor application: one F6 key-down with 26 ms delay, one F6 key-up
    /// with 0 ms delay, playback once (Repeat=1).
    pub fn matches_confirmed_f6_template(&self) -> bool {
        if self.mode != PlaybackMode::Once || self.events.len() != 2 {
            return false;
        }
        let down = &self.events[0];
        let up = &self.events[1];
        down.kind == EventKind::KeyDown
            && down.key.eq_ignore_ascii_case("f6")
            && down.delay_ms == 26
            && up.kind == EventKind::KeyUp
            && up.key.eq_ignore_ascii_case("f6")
            && up.delay_ms == 0
    }
}

/// Complete editable profile: shared `config.toml` plus local keymap, macros,
/// per-key colours and TFT clock style. Persisted as JSON in
/// `~/.config/ak820-linux/profiles/<name>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileData {
    pub config: Config,
    pub macros: Vec<Macro>,
    pub keymap: KeymapData,
    pub per_key_rgb: BTreeMap<String, String>,
    pub tft_clock_style: String,
}

impl Default for ProfileData {
    fn default() -> Self {
        Self {
            config: Config::default(),
            macros: Vec::new(),
            keymap: KeymapData::default(),
            per_key_rgb: BTreeMap::new(),
            tft_clock_style: "digital".to_owned(),
        }
    }
}

impl ProfileData {
    pub fn validate(&self) -> Result<(), String> {
        self.config.validate().map_err(|e| e.to_string())?;
        let valid_keys = all_key_ids();
        for (key, action) in self.keymap.base.iter().chain(self.keymap.fn_layer.iter()) {
            if !valid_keys.contains(&key.as_str()) {
                return Err(format!("unknown key in keymap: {key}"));
            }
            validate_action(action, &self.macros)?;
        }
        let mut ids = Vec::new();
        for macro_def in &self.macros {
            if macro_def.name.trim().is_empty() {
                return Err("macro name cannot be empty".to_owned());
            }
            if ids.contains(&macro_def.id) {
                return Err(format!("zduplikowane ID makra: {}", macro_def.id));
            }
            ids.push(macro_def.id.clone());
            for event in &macro_def.events {
                if event.key.trim().is_empty() {
                    return Err(format!("macro '{}' has an empty event", macro_def.name));
                }
                if event.delay_ms > 60_000 {
                    return Err(format!(
                        "macro '{}' delay is too long (max 60000 ms)",
                        macro_def.name
                    ));
                }
            }
        }
        for (key, color) in &self.per_key_rgb {
            if !valid_keys.contains(&key.as_str()) {
                return Err(format!("unknown per-key RGB key: {key}"));
            }
            if crate::lighting::parse_hex(color).is_none() {
                return Err(format!("invalid per-key colour for {key}: {color}"));
            }
        }
        if self.tft_clock_style.trim().is_empty() {
            return Err("TFT clock style cannot be empty".to_owned());
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|err| format!("cannot serialize profile: {err}"))?;
        text.push('\n');
        Ok(text)
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let profile: Self =
            serde_json::from_str(text).map_err(|err| format!("invalid profile JSON: {err}"))?;
        profile.validate()?;
        Ok(profile)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let text = self.to_json()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|err| format!("cannot write {}: {err}", tmp.display()))?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("cannot replace {}: {err}", path.display()));
        }
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        Self::from_json(&text)
    }

    /// Generates the next unused local macro id.
    pub fn next_macro_id(&self) -> String {
        let mut n = self.macros.len() + 1;
        loop {
            let id = format!("macro-{n}");
            if !self.macros.iter().any(|m| m.id == id) {
                return id;
            }
            n += 1;
        }
    }
}

fn validate_action(action: &KeyAction, macros: &[Macro]) -> Result<(), String> {
    match action {
        KeyAction::Key { key } => {
            if key.trim().is_empty() {
                Err("key mapping cannot be empty".to_owned())
            } else {
                Ok(())
            }
        }
        KeyAction::Combo { modifiers, key } => {
            if key.trim().is_empty() || modifiers.is_empty() {
                Err("kombinacja wymaga modyfikatora i klawisza".to_owned())
            } else {
                Ok(())
            }
        }
        KeyAction::Media { key } | KeyAction::Mouse { button: key } => {
            if key.trim().is_empty() {
                Err("action requires a value".to_owned())
            } else {
                Ok(())
            }
        }
        KeyAction::Disabled => Ok(()),
        KeyAction::Macro { macro_id } => {
            if macros.iter().any(|m| &m.id == macro_id) {
                Ok(())
            } else {
                Err(format!("macro {macro_id} does not exist"))
            }
        }
    }
}

pub fn profiles_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("profiles")
}

pub fn profile_json_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(format!("{}.json", sanitize_profile_name(name)?)))
}

/// Accepts letters, digits, spaces, `_`, `-` and `.` (no path separators).
pub fn sanitize_profile_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("profile name cannot be empty".to_owned());
    }
    if trimmed.len() > 64 {
        return Err("profile name can be at most 64 characters".to_owned());
    }
    if trimmed == "." || trimmed == ".." || trimmed.contains('/') || trimmed.contains('\\') {
        return Err("profile name contains forbidden characters".to_owned());
    }
    if trimmed
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
    {
        Ok(trimmed.to_owned())
    } else {
        Err("profile name may only contain letters, digits, spaces, _ - .".to_owned())
    }
}

pub fn list_profiles(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                return None;
            }
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_contains_unique_ids_and_expected_special_keys() {
        let ids = all_key_ids();
        let unique: std::collections::BTreeSet<_> = ids.iter().copied().collect();
        assert_eq!(ids.len(), unique.len());
        assert!(!ids.contains(&"prtsc"), "AK820 Pro 75% has no PrtSc keycap");
        assert!(ids.contains(&"del"), "Del key missing");
        for expected in [
            "esc",
            "f1",
            "f12",
            "del",
            "tft",
            "knob",
            "space",
            "fn",
            "win",
            "ctrlleft",
            "ctrlright",
            "shiftleft",
            "shiftright",
        ] {
            assert!(ids.contains(&expected), "missing key {expected}");
        }
    }

    #[test]
    fn tft_is_lower_right_and_knob_ends_top_row() {
        let top = KEY_ROWS[0];
        assert_eq!(top.last().map(|k| k.id), Some("knob"));
        assert!(!top.iter().any(|k| k.id == "tft"));
        assert_eq!(KEY_ROWS[1].last().map(|k| k.id), Some("home"));
        assert_eq!(KEY_ROWS[2].last().map(|k| k.id), Some("pageup"));
        assert_eq!(KEY_ROWS[3].last().map(|k| k.id), Some("pagedown"));
        let bottom_rows = &KEY_ROWS[4..];
        assert_eq!(bottom_rows[0].last().map(|k| k.id), Some("tft"));
        assert_eq!(bottom_rows[1].last().map(|k| k.id), Some("right"));
        assert_eq!(bottom_rows[0].iter().rev().nth(1).map(|k| k.id), Some("up"));
        let positions = key_positions();
        let (tft_x, tft_y) = positions["tft"];
        let (knob_x, knob_y) = positions["knob"];
        let (pgdn_x, pgdn_y) = positions["pagedown"];
        assert!(tft_y > pgdn_y && knob_y < tft_y);
        assert!(knob_x > tft_x * 0.5);
        assert!(tft_x > pgdn_x - 0.01);
        assert!(tft_x >= 0.9 && tft_y >= 0.75);
    }

    #[test]
    fn profile_json_roundtrip_with_macros_keymap_and_per_key() {
        let mut profile = ProfileData::default();
        profile.config.rgb_color = "#ff7a00".to_owned();
        profile.macros.push(Macro {
            id: "macro-1".to_owned(),
            name: "Kopiuj".to_owned(),
            mode: PlaybackMode::Once,
            events: vec![
                MacroEvent {
                    kind: EventKind::KeyDown,
                    key: "Ctrl".to_owned(),
                    delay_ms: 20,
                },
                MacroEvent {
                    kind: EventKind::KeyUp,
                    key: "Ctrl".to_owned(),
                    delay_ms: 20,
                },
            ],
        });
        profile.keymap.base.insert(
            "capslock".to_owned(),
            KeyAction::Combo {
                modifiers: vec!["Ctrl".to_owned()],
                key: "C".to_owned(),
            },
        );
        profile.keymap.base.insert(
            "esc".to_owned(),
            KeyAction::Macro {
                macro_id: "macro-1".to_owned(),
            },
        );
        profile.keymap.fn_layer.insert(
            "f1".to_owned(),
            KeyAction::Media {
                key: "MediaPlayPause".to_owned(),
            },
        );
        profile
            .per_key_rgb
            .insert("esc".to_owned(), "#ff0000".to_owned());
        profile.validate().unwrap();
        let json = profile.to_json().unwrap();
        let parsed = ProfileData::from_json(&json).unwrap();
        assert_eq!(parsed, profile);
        assert_eq!(
            parsed
                .keymap
                .base
                .get("capslock")
                .unwrap()
                .summary(&parsed.macros),
            "Ctrl+C"
        );
    }

    #[test]
    fn validation_rejects_unknown_key_and_bad_macro_reference() {
        let mut profile = ProfileData::default();
        profile
            .keymap
            .base
            .insert("notakey".to_owned(), KeyAction::Disabled);
        assert!(profile.validate().is_err());

        let mut profile = ProfileData::default();
        profile.keymap.base.insert(
            "esc".to_owned(),
            KeyAction::Macro {
                macro_id: "missing".to_owned(),
            },
        );
        assert!(profile.validate().is_err());

        let mut profile = ProfileData::default();
        profile
            .per_key_rgb
            .insert("esc".to_owned(), "red".to_owned());
        assert!(profile.validate().is_err());
    }

    #[test]
    fn profile_names_are_sanitized_and_saved() {
        assert!(sanitize_profile_name("  Gaming 75% ").is_err());
        assert_eq!(sanitize_profile_name("Gaming 75").unwrap(), "Gaming 75");
        assert!(sanitize_profile_name("../evil").is_err());
        assert!(sanitize_profile_name("").is_err());

        let dir = std::env::temp_dir().join(format!("ak820-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = profile_json_path(&dir, "default").unwrap();
        let profile = ProfileData::default();
        profile.save_json(&path).unwrap();
        assert_eq!(list_profiles(&dir), vec!["default".to_owned()]);
        assert_eq!(ProfileData::load_json(&path).unwrap(), profile);
        let _ = fs::remove_dir_all(&dir);
    }
}
