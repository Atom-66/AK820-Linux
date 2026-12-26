//! Local data model for the rebuilt GUI: 75% + knob + TFT layout, per-layer
//! key remapping, macros, per-key colours and named profiles.
//!
//! Keymap and macro writes now have captured wire templates (`PROTOCOL.md`
//! §7); arbitrary remaps/macros beyond those templates and per-key colour
//! blocks are still stored locally and marked pending HID confirmation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::config::Config;

/// One physical keycap on the AK820 Pro (75% exploded layout + knob + TFT).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keycap {
    pub id: &'static str,
    pub label: &'static str,
    pub width: f32,
    /// Left edge in key units (`1u` = one standard key pitch).
    pub x: f32,
    /// Top edge in key units (see `KEYBOARD_HEIGHT_UNITS`).
    pub y: f32,
}

const fn k(id: &'static str, label: &'static str, width: f32, x: f32, y: f32) -> Keycap {
    Keycap {
        id,
        label,
        width,
        x,
        y,
    }
}

/// Width of the full board in key units: 15u main block + 0.5u bezel gap
/// (three C/W/B status LEDs) + 1u navigation column, plus a small right margin
/// for the oversized round knob aligned to that column.
pub const KEYBOARD_UNITS: f32 = 16.6;
/// Height of the full board in key units, including the 0.25u extra gap
/// between the F-row and the number row.
pub const KEYBOARD_HEIGHT_UNITS: f32 = 6.37;

/// Vertical grid positions of the six rows (in key units). The F-row starts
/// slightly below the bezel (room for the knob circle) and is separated from
/// row 1 by a 0.25u gap so the function row reads as its own exploded band.
pub const KEY_ROW_Y: [f32; 6] = [0.12, 1.37, 2.37, 3.37, 4.37, 5.37];
/// Raised 1u column column separating the navigation/TFT column from the main
/// 15u typing block; the C/W/B indicator LEDs sit in the 0.5u gap at x=15.25.
pub const NAV_COLUMN_X: f32 = 15.5;
/// C/W/B status LED dots drawn in the vertical gap beside rows 2–3.
pub const LED_INDICATOR_X: f32 = 15.25;
pub const LED_INDICATORS: [(&str, f32); 3] = [("C", 2.10), ("W", 2.70), ("B", 3.30)];

const F: f32 = KEY_ROW_Y[0];
const R1: f32 = KEY_ROW_Y[1];
const R2: f32 = KEY_ROW_Y[2];
const R3: f32 = KEY_ROW_Y[3];
const R4: f32 = KEY_ROW_Y[4];
const R5: f32 = KEY_ROW_Y[5];

pub const KEY_ROWS: [&[Keycap]; 6] = [
    &[
        k("esc", "Esc", 1.0, 0.0, F),
        k("f1", "F1", 1.0, 1.25, F),
        k("f2", "F2", 1.0, 2.25, F),
        k("f3", "F3", 1.0, 3.25, F),
        k("f4", "F4", 1.0, 4.25, F),
        k("f5", "F5", 1.0, 5.50, F),
        k("f6", "F6", 1.0, 6.50, F),
        k("f7", "F7", 1.0, 7.50, F),
        k("f8", "F8", 1.0, 8.50, F),
        k("f9", "F9", 1.0, 9.75, F),
        k("f10", "F10", 1.0, 10.75, F),
        k("f11", "F11", 1.0, 11.75, F),
        k("f12", "F12", 1.0, 12.75, F),
        k("del", "Del", 1.0, 14.0, F),
        k("knob", "Knob", 1.0, NAV_COLUMN_X, F),
    ],
    &[
        k("grave", "~", 1.0, 0.0, R1),
        k("1", "1", 1.0, 1.0, R1),
        k("2", "2", 1.0, 2.0, R1),
        k("3", "3", 1.0, 3.0, R1),
        k("4", "4", 1.0, 4.0, R1),
        k("5", "5", 1.0, 5.0, R1),
        k("6", "6", 1.0, 6.0, R1),
        k("7", "7", 1.0, 7.0, R1),
        k("8", "8", 1.0, 8.0, R1),
        k("9", "9", 1.0, 9.0, R1),
        k("0", "0", 1.0, 10.0, R1),
        k("minus", "-", 1.0, 11.0, R1),
        k("equal", "=", 1.0, 12.0, R1),
        k("backspace", "Bksp", 2.0, 13.0, R1),
        k("home", "Home", 1.0, NAV_COLUMN_X, R1),
    ],
    &[
        k("tab", "Tab", 1.5, 0.0, R2),
        k("q", "Q", 1.0, 1.5, R2),
        k("w", "W", 1.0, 2.5, R2),
        k("e", "E", 1.0, 3.5, R2),
        k("r", "R", 1.0, 4.5, R2),
        k("t", "T", 1.0, 5.5, R2),
        k("y", "Y", 1.0, 6.5, R2),
        k("u", "U", 1.0, 7.5, R2),
        k("i", "I", 1.0, 8.5, R2),
        k("o", "O", 1.0, 9.5, R2),
        k("p", "P", 1.0, 10.5, R2),
        k("leftbracket", "[", 1.0, 11.5, R2),
        k("rightbracket", "]", 1.0, 12.5, R2),
        k("backslash", "\\", 1.5, 13.5, R2),
        k("pageup", "PgUp", 1.0, NAV_COLUMN_X, R2),
    ],
    &[
        k("capslock", "CapsLock", 1.75, 0.0, R3),
        k("a", "A", 1.0, 1.75, R3),
        k("s", "S", 1.0, 2.75, R3),
        k("d", "D", 1.0, 3.75, R3),
        k("f", "F", 1.0, 4.75, R3),
        k("g", "G", 1.0, 5.75, R3),
        k("h", "H", 1.0, 6.75, R3),
        k("j", "J", 1.0, 7.75, R3),
        k("k", "K", 1.0, 8.75, R3),
        k("l", "L", 1.0, 9.75, R3),
        k("semicolon", ";", 1.0, 10.75, R3),
        k("apostrophe", "'", 1.0, 11.75, R3),
        k("enter", "Enter", 2.25, 12.75, R3),
        k("pagedown", "PgDn", 1.0, NAV_COLUMN_X, R3),
    ],
    &[
        k("shiftleft", "Shift", 2.25, 0.0, R4),
        k("z", "Z", 1.0, 2.25, R4),
        k("x", "X", 1.0, 3.25, R4),
        k("c", "C", 1.0, 4.25, R4),
        k("v", "V", 1.0, 5.25, R4),
        k("b", "B", 1.0, 6.25, R4),
        k("n", "N", 1.0, 7.25, R4),
        k("m", "M", 1.0, 8.25, R4),
        k("comma", ",", 1.0, 9.25, R4),
        k("period", ".", 1.0, 10.25, R4),
        k("slash", "/", 1.0, 11.25, R4),
        k("shiftright", "Shift", 1.75, 12.25, R4),
        // Air gap (14.0..14.5) separates the typing block from the arrow
        // cluster; Up sits directly above Down and TFT above Right in the
        // navigation column.
        k("up", "Up", 1.0, 14.5, R4),
        k("tft", "TFT", 1.0, NAV_COLUMN_X, R4),
    ],
    &[
        k("ctrlleft", "Ctrl", 1.25, 0.0, R5),
        k("win", "Win", 1.25, 1.25, R5),
        k("altleft", "Alt", 1.25, 2.5, R5),
        k("space", "Space", 6.25, 3.75, R5),
        k("altright", "Alt", 1.0, 10.0, R5),
        k("fn", "Fn", 1.0, 11.0, R5),
        k("ctrlright", "Ctrl", 1.0, 12.0, R5),
        // 0.5u gap after right Ctrl separates the inverted-T arrow cluster.
        k("left", "Left", 1.0, 13.5, R5),
        k("down", "Down", 1.0, 14.5, R5),
        k("right", "Right", 1.0, NAV_COLUMN_X, R5),
    ],
];

/// Static list of all physical key ids in layout order (cached, no allocation
/// per draw frame).
pub fn key_ids() -> &'static [&'static str] {
    static IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    IDS.get_or_init(|| {
        KEY_ROWS
            .iter()
            .flat_map(|row| row.iter().map(|key| key.id))
            .collect()
    })
}

pub fn all_key_ids() -> Vec<&'static str> {
    key_ids().to_vec()
}

/// Maps a stored key id back to its static layout id without cloning.
pub fn key_id_static(id: &str) -> Option<&'static str> {
    key_ids().iter().copied().find(|key| *key == id)
}

/// Normalized physical key centres (`x`, `y` in `0..=1`, left-to-right,
/// top-to-bottom) derived from the 75% layout geometry. Used by the RGB
/// preview so effect axes follow columns/rows of the real keyboard. Computed
/// once and cached because the preview redraws every frame.
pub fn key_positions() -> &'static BTreeMap<&'static str, (f32, f32)> {
    static POSITIONS: OnceLock<BTreeMap<&'static str, (f32, f32)>> = OnceLock::new();
    POSITIONS.get_or_init(|| {
        let mut map = BTreeMap::new();
        for row in KEY_ROWS {
            for key in row {
                let x = (key.x + key.width * 0.5) / KEYBOARD_UNITS;
                let y = (key.y + 0.5) / KEYBOARD_HEIGHT_UNITS;
                map.insert(key.id, (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
            }
        }
        map
    })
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

    fn key_by_id(id: &str) -> Keycap {
        KEY_ROWS
            .iter()
            .flat_map(|row| row.iter())
            .find(|key| key.id == id)
            .copied()
            .unwrap_or_else(|| panic!("missing key {id}"))
    }

    #[test]
    fn layout_matches_exploded_ak820_pro_geometry() {
        let right = |key: Keycap| key.x + key.width;
        // F-row groups with 0.25u gaps: Esc | F1–F4 | F5–F8 | F9–F12 | Del | Knob.
        let esc = key_by_id("esc");
        let f1 = key_by_id("f1");
        let f4 = key_by_id("f4");
        let f5 = key_by_id("f5");
        let f8 = key_by_id("f8");
        let f9 = key_by_id("f9");
        let f12 = key_by_id("f12");
        let del = key_by_id("del");
        let knob = key_by_id("knob");
        assert!((f1.x - (right(esc) + 0.25)).abs() < 1e-4);
        assert!((f5.x - (right(f4) + 0.25)).abs() < 1e-4);
        assert!((f9.x - (right(f8) + 0.25)).abs() < 1e-4);
        assert!((del.x - (right(f12) + 0.25)).abs() < 1e-4);
        assert!((knob.x - (right(del) + 0.5)).abs() < 1e-4);
        assert_eq!(knob.x, NAV_COLUMN_X, "knob aligned to navigation column");

        // Vertical gap between F-row and number row.
        assert_eq!(KEY_ROW_Y[0], F);
        assert!((KEY_ROW_Y[1] - (F + 1.0) - 0.25).abs() < 1e-4);

        // 15u typing block separated from the 1u navigation column by 0.5u.
        assert_eq!(del.y, f1.y);
        let row1_grave = key_by_id("grave");
        assert!(row1_grave.y > F + 1.0);
        for id in ["backspace", "backslash", "enter"] {
            let key = key_by_id(id);
            assert!(
                (right(key) - 15.0).abs() < 1e-4,
                "{id} must end the 15u block"
            );
        }
        assert!((right(key_by_id("shiftright")) - 14.0).abs() < 1e-4);
        for id in ["home", "pageup", "pagedown", "tft", "right"] {
            assert_eq!(key_by_id(id).x, NAV_COLUMN_X, "{id} in nav column");
            assert_eq!(
                key_by_id(id).y,
                if id == "tft" {
                    R4
                } else if id == "right" {
                    R5
                } else {
                    R1 + (match id {
                        "pageup" => 1.0,
                        "pagedown" => 2.0,
                        _ => 0.0,
                    })
                }
            );
        }
        assert!((NAV_COLUMN_X - 15.0 - 0.5).abs() < 1e-4);
        assert_eq!(LED_INDICATOR_X, 15.25);

        // Arrow cluster: 0.5u from modifiers, Up above Down, TFT right of Up
        // and directly above Right.
        let ctrlright = key_by_id("ctrlright");
        let left = key_by_id("left");
        let down = key_by_id("down");
        let right_key = key_by_id("right");
        let up = key_by_id("up");
        let tft = key_by_id("tft");
        assert!((left.x - (right(ctrlright) + 0.5)).abs() < 1e-4);
        assert_eq!(down.x, left.x + 1.0);
        assert_eq!(right_key.x, down.x + 1.0);
        assert_eq!(up.x, down.x);
        assert_eq!(up.y, R4);
        assert_eq!(down.y, R5);
        assert_eq!(tft.x, up.x + 1.0);
        assert_eq!(tft.x, right_key.x);
        assert!(tft.y < right_key.y);
        assert_eq!(right(key_by_id("shiftright")), 14.0);
        assert!((up.x - (right(key_by_id("shiftright")) + 0.5)).abs() < 1e-4);

        // Physical key widths.
        for (id, width) in [
            ("backspace", 2.0),
            ("tab", 1.5),
            ("backslash", 1.5),
            ("capslock", 1.75),
            ("enter", 2.25),
            ("shiftleft", 2.25),
            ("shiftright", 1.75),
            ("ctrlleft", 1.25),
            ("win", 1.25),
            ("altleft", 1.25),
            ("space", 6.25),
            ("altright", 1.0),
            ("fn", 1.0),
            ("ctrlright", 1.0),
        ] {
            assert_eq!(key_by_id(id).width, width, "width of {id}");
        }
        // Space row lands exactly on 15u and the arrow block on 16.5u.
        assert_eq!(right(key_by_id("space")), 10.0);
        assert_eq!(right(key_by_id("right")), 16.5);
        assert_eq!(KEYBOARD_UNITS, 16.6);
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
