//! Key catalogue for the key remapping picker, physical key capture names and
//! display helpers. Pure UI data — no HID logic.

use eframe::egui::Key;

use super::i18n::tr;
use crate::settings::KeyboardLanguage;

#[cfg(test)]
use crate::model::{MEDIA_KEYS, MOUSE_BUTTONS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerCategory {
    Basic,
    Function,
    Numpad,
    Multimedia,
    Mouse,
    System,
    Macros,
    Off,
}

impl PickerCategory {
    pub const ALL: [PickerCategory; 8] = [
        PickerCategory::Basic,
        PickerCategory::Function,
        PickerCategory::Numpad,
        PickerCategory::Multimedia,
        PickerCategory::Mouse,
        PickerCategory::System,
        PickerCategory::Macros,
        PickerCategory::Off,
    ];

    pub fn label(self, lang: KeyboardLanguage) -> &'static str {
        match self {
            Self::Basic => tr!(lang, "Basic"),
            Self::Function => tr!(lang, "Function"),
            Self::Numpad => tr!(lang, "Numpad"),
            Self::Multimedia => tr!(lang, "Multimedia"),
            Self::Mouse => tr!(lang, "Mouse"),
            Self::System => tr!(lang, "System / Combos"),
            Self::Macros => tr!(lang, "Macros"),
            Self::Off => tr!(lang, "Disable key"),
        }
    }
}

/// Modifier selections used by the "Systemowe / Kombinacje" picker category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PickerMods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl PickerMods {
    pub fn any(self) -> bool {
        self.ctrl || self.shift || self.alt || self.super_key
    }

    pub fn names(self) -> Vec<String> {
        let mut out = Vec::new();
        if self.ctrl {
            out.push("Ctrl".to_owned());
        }
        if self.shift {
            out.push("Shift".to_owned());
        }
        if self.alt {
            out.push("Alt".to_owned());
        }
        if self.super_key {
            out.push("Super".to_owned());
        }
        out
    }
}

pub const BASIC_KEYS: &[&str] = &[
    "Esc",
    "Tab",
    "CapsLock",
    "Shift",
    "Ctrl",
    "Alt",
    "Super",
    "Space",
    "Enter",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Left",
    "Right",
    "Up",
    "Down",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "-",
    "=",
    "[",
    "]",
    "\\",
    ";",
    "'",
    "`",
    ",",
    ".",
    "/",
];

pub const FUNCTION_KEYS: &[&str] = &[
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15",
    "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
];

pub const NUMPAD_KEYS: &[(&str, &str)] = &[
    ("NumLock", "NumLock"),
    ("Num0", "Num 0"),
    ("Num1", "Num 1"),
    ("Num2", "Num 2"),
    ("Num3", "Num 3"),
    ("Num4", "Num 4"),
    ("Num5", "Num 5"),
    ("Num6", "Num 6"),
    ("Num7", "Num 7"),
    ("Num8", "Num 8"),
    ("Num9", "Num 9"),
    ("NumDivide", "Num /"),
    ("NumMultiply", "Num *"),
    ("NumMinus", "Num -"),
    ("NumPlus", "Num +"),
    ("NumEnter", "Num Enter"),
    ("NumDecimal", "Num ."),
];

pub const MULTIMEDIA_KEYS: &[(&str, &str)] = &[
    ("Volume up", "VolumeUp"),
    ("Volume down", "VolumeDown"),
    ("Mute", "VolumeMute"),
    ("Play / Pause", "MediaPlayPause"),
    ("Next track", "MediaNext"),
    ("Previous track", "MediaPrev"),
    ("Stop", "MediaStop"),
    ("Calculator", "Calculator"),
    ("Browser", "BrowserHome"),
    ("Mail", "Mail"),
];

pub const MOUSE_LABELS: &[(&str, &str)] = &[
    ("Left button", "Left"),
    ("Right button", "Right"),
    ("Middle button", "Middle"),
    ("Back", "Back"),
    ("Forward", "Forward"),
    ("Scroll up", "WheelUp"),
    ("Scroll down", "WheelDown"),
];

pub fn is_modifier_key(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
    )
}

pub fn is_super_key(key: Key) -> bool {
    matches!(key, Key::SuperLeft | Key::SuperRight)
}

/// Maps an egui physical key to the canonical key name stored in the profile.
pub fn egui_key_name(key: Key) -> Option<&'static str> {
    let name = match key {
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::Escape => "Esc",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Enter => "Enter",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Colon => ":",
        Key::Comma => ",",
        Key::Backslash => "\\",
        Key::Slash => "/",
        Key::Pipe => "|",
        Key::Questionmark => "?",
        Key::Exclamationmark => "!",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::OpenCurlyBracket => "{",
        Key::CloseCurlyBracket => "}",
        Key::Backtick => "`",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Plus => "+",
        Key::Equals => "=",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::BrowserBack => "BrowserBack",
        Key::BrowserForward => "BrowserForward",
        Key::BrowserRefresh => "BrowserRefresh",
        Key::BrowserSearch => "BrowserSearch",
        Key::BrowserHome => "BrowserHome",
        Key::BrowserFavorites => "BrowserFavorites",
        Key::BrowserStop => "BrowserStop",
        Key::MediaPlayPause => "MediaPlayPause",
        Key::MediaTrackNext => "MediaNext",
        Key::MediaTrackPrevious => "MediaPrev",
        Key::MediaStop => "MediaStop",
        Key::AudioVolumeMute => "VolumeMute",
        Key::AudioVolumeDown => "VolumeDown",
        Key::AudioVolumeUp => "VolumeUp",
        Key::LaunchMail => "Mail",
        Key::LaunchApp1 => "BrowserHome",
        Key::LaunchApp2 => "Calculator",
        Key::CapsLock => "CapsLock",
        Key::NumLock => "NumLock",
        Key::PrintScreen => "PrtSc",
        Key::Pause => "Pause",
        Key::Menu => "Menu",
        Key::Help => "Help",
        Key::Power => "Power",
        Key::Sleep => "Sleep",
        _ => return None,
    };
    Some(name)
}

/// English label for an action key value (media / mouse labels when known).
#[cfg(test)]
pub fn action_label(value: &str) -> String {
    for (label, key) in MULTIMEDIA_KEYS {
        if *key == value {
            return (*label).to_owned();
        }
    }
    for (label, button) in MOUSE_LABELS {
        if *button == value {
            return (*label).to_owned();
        }
    }
    value.to_owned()
}

/// Ensures a key name is accepted by the profile model (used for tests).
#[cfg(test)]
pub fn is_known_media(value: &str) -> bool {
    MEDIA_KEYS.contains(&value) || matches!(value, "BrowserHome" | "Mail")
}

#[cfg(test)]
pub fn is_known_mouse(value: &str) -> bool {
    MOUSE_BUTTONS.contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_lists_cover_required_groups() {
        for expected in [
            "A",
            "Z",
            "0",
            "9",
            "Enter",
            "Space",
            "Backspace",
            "Tab",
            "Esc",
            "Left",
            "Right",
            "Up",
            "Down",
        ] {
            assert!(
                BASIC_KEYS.contains(&expected),
                "missing basic key {expected}"
            );
        }
        assert_eq!(FUNCTION_KEYS.len(), 24);
        for expected in ["Num0", "Num9", "NumEnter", "NumMultiply"] {
            assert!(NUMPAD_KEYS.iter().any(|(value, _)| *value == expected));
        }
        for (label, value) in MULTIMEDIA_KEYS {
            assert!(
                is_known_media(value),
                "unknown media value {label} -> {value}"
            );
        }
        for (label, value) in MOUSE_LABELS {
            assert!(
                is_known_mouse(value),
                "unknown mouse value {label} -> {value}"
            );
        }
    }

    #[test]
    fn egui_key_names_are_canonical() {
        assert_eq!(egui_key_name(Key::Escape), Some("Esc"));
        assert_eq!(egui_key_name(Key::A), Some("A"));
        assert_eq!(egui_key_name(Key::F6), Some("F6"));
        assert_eq!(egui_key_name(Key::Num5), Some("5"));
        assert_eq!(egui_key_name(Key::ArrowUp), Some("Up"));
        assert_eq!(egui_key_name(Key::ControlLeft), None);
        assert!(is_modifier_key(Key::ControlLeft));
        assert!(is_super_key(Key::SuperLeft));
    }

    #[test]
    fn action_labels_resolve_media_and_mouse() {
        assert_eq!(action_label("VolumeUp"), "Volume up");
        assert_eq!(action_label("Left"), "Left button");
        assert_eq!(action_label("F6"), "F6");
    }
}
