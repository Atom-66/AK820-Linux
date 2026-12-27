//! Wire-format builders for the Ajazz AK820 Pro vendor HID protocol.
//!
//! The keyboard expects 65-byte HID feature reports on the wire: a leading
//! report number (`0x00`) followed by the 64-byte vendor frame. Every
//! multi-report transaction starts with `04 18` (begin) and ends with
//! `04 02` (commit), optionally followed by `04 f0` (save to flash). Command
//! reports also require a `GET_FEATURE` read-back handshake after a 35 ms
//! pause; without it the device silently ignores the write. See
//! `PROTOCOL.md`.

/// Sonix vendor ID used by the Ajazz AK820 Pro.
pub const VENDOR_ID: u16 = 0x0c45;
/// Wired revisions and the 2.4 GHz dongle.
pub const PRODUCT_IDS: [u16; 3] = [0x8009, 0x800a, 0xfdfd];

/// Full feature report as sent to the device: report ID + 64-byte payload.
pub const WIRE_LEN: usize = 65;
/// Vendor frame payload length, without the leading report ID.
pub const PAYLOAD_LEN: usize = 64;
/// Vendor application delay between consecutive reports (`cmd_delaytime`).
pub const REPORT_DELAY_MS: u64 = 35;

/// HID report ID byte (unnumbered vendor collection, always 0).
pub const REPORT_ID: u8 = 0x00;
/// First payload byte of a command frame.
pub const CMD_CLASS: u8 = 0x04;

pub const OP_BEGIN: u8 = 0x18;
pub const OP_LIGHT_DATA: u8 = 0x13;
pub const OP_COMMIT: u8 = 0x02;
/// Live per-key colour read query (`04 F5`, `payload[8] = 9` blocks); passive
/// `GET_FEATURE` without this command only returns echoes/zeros.
pub const OP_READ_COLORS: u8 = 0xF5;
pub const OP_SAVE: u8 = 0xf0;
pub const OP_SCREEN_RTC: u8 = 0x28;
/// Macro write / lighting profile transaction begin (`04 19`).
pub const OP_MACRO_BEGIN: u8 = 0x19;
/// Macro/staged block header and data (`04 15`, capture had `payload[8] = 8`).
pub const OP_BLOCK_DATA: u8 = 0x15;
/// Keymap table write (`04 11`, capture had `payload[8] = 9`).
pub const OP_KEYMAP_WRITE: u8 = 0x11;
/// Device settings write (`04 17`, Win lock capture uses `payload[2]=1`, `payload[8]=1`).
pub const OP_SETTINGS_WRITE: u8 = 0x17;
/// Real-time per-key lighting loop begin (`04 20`, `payload[8] = 8`).
pub const OP_REALTIME_BEGIN: u8 = 0x20;
/// Real-time per-key table frame (`04 01`, captured structure only).
pub const OP_REALTIME_FRAME: u8 = 0x01;
/// Screen/TFT image upload begin (`04 72`).
pub const OP_SCREEN_UPLOAD: u8 = 0x72;
/// Size of one screen output report: leading report ID plus 4096-byte chunk.
pub const SCREEN_REPORT_LEN: usize = 4097;
/// Payload bytes carried by one screen output report (PROTOCOL.md §5).
pub const SCREEN_CHUNK_LEN: usize = 4096;

/// Built-in lighting effect IDs (vendor mode table, 0..=19).
pub const LIGHT_MODE_OFF: u8 = 0;
pub const LIGHT_MODE_STATIC: u8 = 1;
pub const LIGHT_MODE_COUNT: u8 = 20;
pub const LIGHT_MODES: [&str; 20] = [
    "off",
    "static",
    "single-on",
    "single-off",
    "glittering",
    "falling",
    "colourful",
    "breath",
    "spectrum",
    "outward",
    "scrolling",
    "rolling",
    "rotating",
    "explode",
    "launch",
    "ripples",
    "flowing",
    "pulsating",
    "tilt",
    "shuttle",
];
/// HID wire mode IDs ordered by the physical AK820 Pro keyboard TFT menu
/// number (`00`..=`19`, verified on `0C45:8009`):
/// - `00` = wire `0` (`off`)
/// - `01`..=`09` = wire `11`..=`19` (`rolling`..`shuttle`)
/// - `10`..=`19` = wire `1`..=`10` (`static`..`scrolling`)
pub const LIGHT_MODES_KEYBOARD_ORDER: [u8; 20] = [
    0, 11, 12, 13, 14, 15, 16, 17, 18, 19, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
];
pub const LIGHT_DEFAULT_BRIGHTNESS: u8 = 5;
pub const LIGHT_DEFAULT_SPEED: u8 = 3;
pub const LIGHT_BRIGHTNESS_MAX: u8 = 5;
pub const LIGHT_SPEED_MAX: u8 = 5;
pub const LIGHT_DIRECTION_MAX: u8 = 3;
/// Maximum screen slot accepted by `rgb-keyboard.xml` (`gif_maxframes`).
pub const TFT_SLOT_MAX: u8 = 140;

/// Sleep Time dropdown option byte (`payload[6]` of the settings data frame).
/// Captured: 1 -> 1 min, 2 -> 5 min. `0` (no sleep) and `3` (30 min) follow the
/// same dropdown order from the vendor UI.
pub const SLEEP_OPTION_OFF: u8 = 0;
pub const SLEEP_OPTION_1_MIN: u8 = 1;
pub const SLEEP_OPTION_5_MIN: u8 = 2;
pub const SLEEP_OPTION_30_MIN: u8 = 3;
/// Key Response Time / debounce level (`payload[8]`), vendor range 1..=5.
pub const KEY_RESPONSE_MIN: u8 = 1;
pub const KEY_RESPONSE_MAX: u8 = 5;

/// Per-key RGB block count (`04 20` `payload[8]`) and table geometry.
pub const PER_KEY_BLOCKS: u8 = 8;
pub const PER_KEY_RECORDS: usize = 128;
pub const PER_KEY_TABLE_LEN: usize = PER_KEY_BLOCKS as usize * PAYLOAD_LEN;

/// Captured LED-slot order of the AK820 Pro per-key table. Each non-zero byte
/// is the vendor `light_index` (from `rgb-keyboard.xml`); 81 keys occupy the
/// first 81 records and the remaining slots stay zero.
pub const PER_KEY_LAYOUT: [u8; PER_KEY_RECORDS] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x77, 0x13, 0x14,
    0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x67, 0x75, 0x25, 0x26, 0x27,
    0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x43, 0x76, 0x37, 0x38, 0x39, 0x3a,
    0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x55, 0x79, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e,
    0x4f, 0x50, 0x51, 0x52, 0x53, 0x54, 0x65, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x62, 0x63, 0x64,
    0x66, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Maps the GUI key id to the vendor `light_index` (None for controls without
/// a key LED entry in the captured 81-key `rgb-keyboard.xml` table: knob, TFT).
pub fn gui_key_light_index(key_id: &str) -> Option<u8> {
    let index = match key_id {
        "esc" => 1,
        "f1" => 2,
        "f2" => 3,
        "f3" => 4,
        "f4" => 5,
        "f5" => 6,
        "f6" => 7,
        "f7" => 8,
        "f8" => 9,
        "f9" => 10,
        "f10" => 11,
        "f11" => 12,
        "f12" => 13,
        "del" => 119,
        "grave" => 19,
        "1" => 20,
        "2" => 21,
        "3" => 22,
        "4" => 23,
        "5" => 24,
        "6" => 25,
        "7" => 26,
        "8" => 27,
        "9" => 28,
        "0" => 29,
        "minus" => 30,
        "equal" => 31,
        "backspace" => 103,
        "home" => 117,
        "tab" => 37,
        "q" => 38,
        "w" => 39,
        "e" => 40,
        "r" => 41,
        "t" => 42,
        "y" => 43,
        "u" => 44,
        "i" => 45,
        "o" => 46,
        "p" => 47,
        "leftbracket" => 48,
        "rightbracket" => 49,
        "backslash" => 67,
        "pageup" => 118,
        "capslock" => 55,
        "a" => 56,
        "s" => 57,
        "d" => 58,
        "f" => 59,
        "g" => 60,
        "h" => 61,
        "j" => 62,
        "k" => 63,
        "l" => 64,
        "semicolon" => 65,
        "apostrophe" => 66,
        "enter" => 85,
        "pagedown" => 121,
        "shiftleft" => 73,
        "z" => 74,
        "x" => 75,
        "c" => 76,
        "v" => 77,
        "b" => 78,
        "n" => 79,
        "m" => 80,
        "comma" => 81,
        "period" => 82,
        "slash" => 83,
        "shiftright" => 84,
        "up" => 101,
        "ctrlleft" => 91,
        "win" => 92,
        "altleft" => 93,
        "space" => 94,
        "altright" => 95,
        "fn" => 96,
        "ctrlright" => 98,
        "left" => 99,
        "down" => 100,
        "right" => 102,
        _ => return None,
    };
    Some(index)
}

/// Full feature report returned by `GET_FEATURE` on the control collection:
/// report ID `0x00` + 64-byte payload (16 entries of `[index, R, G, B]`).
pub const COLOR_REPORT_LEN: usize = 65;
/// Payload part of one colour report, without the leading report ID. Linux
/// hidraw returns exactly these 64 bytes for unnumbered feature reports.
pub const COLOR_REPORT_PAYLOAD_LEN: usize = COLOR_REPORT_LEN - 1;
/// The complete live colour table covers `0x00..=0x8F` in nine 16-entry
/// blocks returned cyclically by the device (~6 Hz full cycles).
pub const COLOR_TABLE_ENTRIES: usize = 144;
/// Records (`[light_index, R, G, B]`) in one colour block report.
pub const COLOR_BLOCK_ENTRIES: usize = 16;
/// Number of physical LED keys reported in the live colour table (81 keys from
/// the vendor `rgb-keyboard.xml`; the extra live address `0x6E` is not a key).
pub const COLOR_KEY_COUNT: usize = 81;

/// Decodes one `GET_FEATURE` colour block into a fixed-size stack array so
/// hot polling paths avoid per-report heap allocation. Accepts both the
/// 65-byte Windows report (`0x00` report ID + payload) and the 64-byte payload
/// returned by Linux hidraw for unnumbered feature reports. Returns `None` for
/// ACK replies (`04 20`/`04 02`/`04 f5` echoes) and malformed reports.
pub fn decode_color_report_fixed(report: &[u8]) -> Option<[(u8, [u8; 3]); COLOR_BLOCK_ENTRIES]> {
    let payload = match report.len() {
        COLOR_REPORT_LEN if report[0] == REPORT_ID => &report[1..],
        COLOR_REPORT_PAYLOAD_LEN => report,
        _ => return None,
    };
    let base = payload[0];
    if !base.is_multiple_of(16) || base > 0x80 {
        return None;
    }
    let mut entries = [(0u8, [0u8; 3]); COLOR_BLOCK_ENTRIES];
    for (index, entry) in entries.iter_mut().enumerate() {
        let offset = 4 * index;
        let expected = base.wrapping_add(index as u8);
        if payload[offset] != expected {
            return None;
        }
        *entry = (
            expected,
            [
                payload[offset + 1],
                payload[offset + 2],
                payload[offset + 3],
            ],
        );
    }
    Some(entries)
}

/// Decodes one `GET_FEATURE` colour block: 16 `[index, R, G, B]` records whose
/// indices are sequential and aligned to a 16-entry block (`0x00`, `0x10`, …
/// `0x80`). Accepts both the 65-byte Windows report (`0x00` report ID +
/// payload) and the 64-byte payload returned by Linux hidraw for unnumbered
/// feature reports. Returns `None` for ACK replies (`04 20`/`04 02`/`04 f5`
/// echoes) and malformed reports.
pub fn decode_color_report(report: &[u8]) -> Option<Vec<(u8, [u8; 3])>> {
    decode_color_report_fixed(report).map(|entries| entries.to_vec())
}

/// Whether the selected effect accepts the single-colour mode. The captured
/// vendor preview shows `06_colourful` and `08_spectrum` ignoring the
/// Colorful checkbox (`NO_SINGLE_SUPPORT`); they are rainbow-only.
pub fn light_mode_supports_single(mode: u8) -> bool {
    !matches!(mode, 6 | 8)
}

/// Arrow direction choices used by the Lighting Direction control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionArrow {
    Left,
    Right,
    Up,
    Down,
}

/// Lighting modes that expose the vendor "Lighting Direction" section.
pub const LIGHT_MODES_WITH_DIRECTION: [u8; 5] = [10, 11, 12, 16, 18];

pub fn light_mode_supports_direction(mode: u8) -> bool {
    LIGHT_MODES_WITH_DIRECTION.contains(&mode)
}

/// `scrolling` (mode 10) uses ▲/▼; the remaining directional modes use ◀/▶.
pub fn light_mode_direction_is_vertical(mode: u8) -> bool {
    mode == 10
}

/// Default direction byte for a mode: down (0x03) for scrolling, right
/// (0x00) for the horizontal directional modes.
pub fn default_direction(mode: u8) -> u8 {
    if light_mode_direction_is_vertical(mode) {
        0x03
    } else {
        0x00
    }
}

/// Maps an arrow to the direction byte confirmed in `ak820_direction_frames.txt`.
pub fn direction_value(mode: u8, arrow: DirectionArrow) -> Option<u8> {
    match (mode, arrow) {
        (10, DirectionArrow::Up) => Some(0x02),
        (10, DirectionArrow::Down) => Some(0x03),
        (11 | 12 | 16 | 18, DirectionArrow::Left) => Some(0x01),
        (11 | 12 | 16 | 18, DirectionArrow::Right) => Some(0x00),
        _ => None,
    }
}

/// Decodes the current direction byte into the arrow shown by the UI. Unknown
/// bytes fall back to the mode default (down for scrolling, right otherwise).
pub fn direction_arrow(mode: u8, direction: u8) -> Option<DirectionArrow> {
    if !light_mode_supports_direction(mode) {
        return None;
    }
    match (mode, direction) {
        (10, 0x02) => Some(DirectionArrow::Up),
        (10, _) => Some(DirectionArrow::Down),
        (11 | 12 | 16 | 18, 0x01) => Some(DirectionArrow::Left),
        (11 | 12 | 16 | 18, _) => Some(DirectionArrow::Right),
        _ => None,
    }
}

/// Maps a HID wire mode ID (`0..=19`) to the mode number displayed on the
/// physical AK820 Pro keyboard TFT screen (`0..=19`).
pub const fn light_mode_keyboard_number(wire_mode: u8) -> u8 {
    match wire_mode {
        0 => 0,
        1..=10 => wire_mode + 9,
        11..=19 => wire_mode - 10,
        _ => wire_mode,
    }
}

/// Maps a physical AK820 Pro keyboard TFT mode number (`0..=19`) to its HID
/// wire mode ID (`0..=19`).
pub const fn light_mode_from_keyboard_number(kb_num: u8) -> Option<u8> {
    if (kb_num as usize) < LIGHT_MODES_KEYBOARD_ORDER.len() {
        Some(LIGHT_MODES_KEYBOARD_ORDER[kb_num as usize])
    } else {
        None
    }
}

/// Human-readable effect name for an effect ID.
pub fn light_mode_name(mode: u8) -> Option<&'static str> {
    LIGHT_MODES.get(mode as usize).copied()
}

/// Tail marker used by the lighting and RTC payloads.
pub const MAGIC_TAIL: [u8; 2] = [0xaa, 0x55];

/// Wraps a 64-byte vendor frame into the 65-byte feature report buffer.
pub fn wire(payload: &[u8; PAYLOAD_LEN]) -> [u8; WIRE_LEN] {
    let mut out = [0u8; WIRE_LEN];
    out[0] = REPORT_ID;
    out[1..].copy_from_slice(payload);
    out
}

/// One report of a transaction plus whether the device expects a
/// `GET_FEATURE` read-back handshake after the write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub payload: [u8; PAYLOAD_LEN],
    pub readback: bool,
}

impl Frame {
    pub fn new(payload: [u8; PAYLOAD_LEN], readback: bool) -> Self {
        Self { payload, readback }
    }
}

/// Builds a `04 <opcode>` command frame with an empty body.
pub fn command(opcode: u8) -> [u8; PAYLOAD_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = CMD_CLASS;
    payload[1] = opcode;
    payload
}

/// Builds a `04 <opcode>` command frame with a 16-bit little-endian count at
/// bytes 8..=9 (used by `0x13` and `0x28` with count 1).
pub fn command_with_count(opcode: u8, count: u16) -> [u8; PAYLOAD_LEN] {
    let mut payload = command(opcode);
    payload[8] = count as u8;
    payload[9] = (count >> 8) as u8;
    payload
}

/// RGB colour as three 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// Parses `RRGGBB` or `#RRGGBB` (case-insensitive).
    pub fn parse_hex(input: &str) -> Result<Self, String> {
        let text = input.trim();
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "invalid colour '{input}': expected RRGGBB or #RRGGBB"
            ));
        }
        let parse = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&hex[range], 16)
                .map_err(|_| format!("invalid colour '{input}': expected RRGGBB or #RRGGBB"))
        };
        Ok(Self {
            r: parse(0..2)?,
            g: parse(2..4)?,
            b: parse(4..6)?,
        })
    }
}

/// Builds the 64-byte lighting effect payload (sent after command `0x13`).
///
/// * `mode` — effect ID (`1` = static colour),
/// * `color_mode` — `0` solid colour, `1` rainbow,
/// * `brightness` / `speed` — `0..=5`,
/// * `direction` — `0..=3`.
pub fn light_payload(
    mode: u8,
    rgb: Rgb,
    color_mode: u8,
    brightness: u8,
    speed: u8,
    direction: u8,
) -> [u8; PAYLOAD_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = mode;
    if mode != 0 {
        payload[1] = rgb.r;
        payload[2] = rgb.g;
        payload[3] = rgb.b;
    }
    payload[8] = color_mode;
    payload[9] = brightness;
    payload[10] = speed;
    payload[11] = direction;
    payload[14] = MAGIC_TAIL[0];
    payload[15] = MAGIC_TAIL[1];
    payload
}

/// Full report sequence for one lighting effect with arbitrary mode,
/// colour mode, brightness, speed and direction, saved to flash.
///
/// The device silently ignores writes unless command reports are followed by
/// a 35 ms pause and a `GET_FEATURE` read-back; payload-bearing light data and
/// the flash save are sent without read-back, matching the vendor helper.
pub fn lighting_sequence(
    mode: u8,
    rgb: Rgb,
    color_mode: u8,
    brightness: u8,
    speed: u8,
    direction: u8,
) -> Vec<Frame> {
    vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(command_with_count(OP_LIGHT_DATA, 1), true),
        Frame::new(
            light_payload(mode, rgb, color_mode, brightness, speed, direction),
            false,
        ),
        Frame::new(command(OP_COMMIT), true),
        Frame::new(command(OP_SAVE), false),
    ]
}

/// Full report sequence that selects a static backlight colour and saves it.
pub fn rgb_sequence(rgb: Rgb, brightness: u8, speed: u8, direction: u8) -> Vec<Frame> {
    lighting_sequence(LIGHT_MODE_STATIC, rgb, 0, brightness, speed, direction)
}

/// Local wall-clock time used by the TFT clock frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// 0 = Sunday, matching both `GetLocalTime` and `localtime_r`.
    pub weekday: u8,
}

impl DateTime {
    #[cfg(unix)]
    pub fn now_local() -> Self {
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&now, &mut tm);
            Self {
                year: (tm.tm_year + 1900) as u16,
                month: (tm.tm_mon + 1) as u8,
                day: tm.tm_mday as u8,
                hour: tm.tm_hour as u8,
                minute: tm.tm_min as u8,
                second: tm.tm_sec as u8,
                weekday: tm.tm_wday as u8,
            }
        }
    }
}

/// Builds the 64-byte TFT clock payload (sent after command `0x28`).
///
/// `slot` is the 1-based screen/animation slot to update.
pub fn rtc_payload(slot: u8, dt: DateTime) -> [u8; PAYLOAD_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = 0x00;
    payload[1] = slot;
    payload[2] = 0x5a;
    payload[3] = (dt.year % 100) as u8;
    payload[4] = dt.month;
    payload[5] = dt.day;
    payload[6] = dt.hour;
    payload[7] = dt.minute;
    payload[8] = dt.second;
    payload[10] = dt.weekday;
    payload[62] = MAGIC_TAIL[0];
    payload[63] = MAGIC_TAIL[1];
    payload
}

/// Full report sequence that sets the TFT clock for one screen slot.
///
/// Every frame in the clock transaction is followed by a `GET_FEATURE`
/// read-back handshake.
pub fn time_sequence(slot: u8, dt: DateTime) -> Vec<Frame> {
    vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(command_with_count(OP_SCREEN_RTC, 1), true),
        Frame::new(rtc_payload(slot, dt), true),
        Frame::new(command(OP_COMMIT), true),
    ]
}

/// Builds the exact 11-frame macro write transaction captured from the vendor
/// application (`Macro Manager → Save` for F6 key down 26 ms + F6 key up 0 ms,
/// Repeat=1). The capture repeated this transaction twice back-to-back and
/// sent no `0xF0` save; every report was followed by a `GET_FEATURE` read-back.
/// Arbitrary macro encodings beyond this captured template are not verified.
pub fn macro_confirmed_sequence() -> Vec<Frame> {
    let mut block = command(OP_BLOCK_DATA);
    block[8] = 0x08;
    let mut subheader = [0u8; PAYLOAD_LEN];
    subheader[0] = 0x90;
    subheader[1] = 0x01;
    let mut data = [0u8; PAYLOAD_LEN];
    data[16] = 0x04;
    data[26] = 0x3f;
    data[27] = 0xb0;
    data[28] = 0x1a;
    data[31] = 0x50;
    data[34] = 0x3f;
    data[35] = 0x30;
    data[36] = 0x0a;
    data[39] = 0x50;
    let mut tail = [0u8; PAYLOAD_LEN];
    tail[62] = MAGIC_TAIL[0];
    tail[63] = MAGIC_TAIL[1];
    vec![
        Frame::new(command(OP_MACRO_BEGIN), true),
        Frame::new(block, true),
        Frame::new(subheader, true),
        Frame::new([0u8; PAYLOAD_LEN], true),
        Frame::new([0u8; PAYLOAD_LEN], true),
        Frame::new([0u8; PAYLOAD_LEN], true),
        Frame::new([0u8; PAYLOAD_LEN], true),
        Frame::new([0u8; PAYLOAD_LEN], true),
        Frame::new(data, true),
        Frame::new(tail, true),
        Frame::new(command(OP_COMMIT), true),
    ]
}

/// Builds the exact 13-frame keymap table write captured from the vendor
/// application (Macro Definition → Apply, assigning the macro to F6). The same
/// transaction shape was observed for Caps→Esc (`PROTOCOL.md` §7).
pub fn keymap_confirmed_sequence() -> Vec<Frame> {
    let mut write = command(OP_KEYMAP_WRITE);
    write[8] = 0x09;
    let mut first_block = [0u8; PAYLOAD_LEN];
    first_block[28] = 0x06;
    let mut tail = [0u8; PAYLOAD_LEN];
    tail[62] = MAGIC_TAIL[0];
    tail[63] = MAGIC_TAIL[1];
    let mut frames = vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(write, true),
        Frame::new(first_block, true),
    ];
    for _ in 0..7 {
        frames.push(Frame::new([0u8; PAYLOAD_LEN], true));
    }
    frames.push(Frame::new(tail, true));
    frames.push(Frame::new(command(OP_COMMIT), true));
    frames.push(Frame::new(command(OP_SAVE), true));
    frames
}

/// Builds the 4-frame Win lock transaction captured at 20:34:20 (ON) and
/// 20:34:23 (OFF). The captured prefix of the data frame is stored verbatim;
/// bytes after offset 9 were not included in the capture and stay zero.
pub fn win_lock_sequence(enabled: bool) -> Vec<Frame> {
    let mut settings = command(OP_SETTINGS_WRITE);
    settings[2] = 0x01;
    settings[8] = 0x01;
    let mut data = [0u8; PAYLOAD_LEN];
    data[2] = 0x01;
    data[4] = u8::from(enabled);
    data[6] = 0x02;
    data[8] = 0x01;
    vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(settings, true),
        Frame::new(data, true),
        Frame::new(command(OP_COMMIT), true),
    ]
}

/// Builds the 4-frame power settings transaction captured for Sleep Time and
/// Key Response Time (`04 18 -> 04 17(payload[2]=1,payload[8]=1) -> data ->
/// 04 02`). The captured data frame always carries both fields:
/// `payload[6]` = Sleep Time option (`1` = 1 min, `2` = 5 min) and
/// `payload[8]` = Key Response Time level (`1`..=`5`). Tail `AA 55` at
/// `payload[62..64]`.
pub fn power_settings_sequence(sleep_option: u8, key_response_level: u8) -> Vec<Frame> {
    let mut settings = command(OP_SETTINGS_WRITE);
    settings[2] = 0x01;
    settings[8] = 0x01;
    let mut data = [0u8; PAYLOAD_LEN];
    data[1] = 0x01;
    data[6] = sleep_option;
    data[8] = key_response_level;
    data[62] = MAGIC_TAIL[0];
    data[63] = MAGIC_TAIL[1];
    vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(settings, true),
        Frame::new(data, true),
        Frame::new(command(OP_COMMIT), true),
    ]
}

/// Builds the `04 72` screen upload begin frame for one slot and chunk count.
pub fn screen_upload_command(slot: u8, chunk_count: u16) -> [u8; PAYLOAD_LEN] {
    let mut payload = command(OP_SCREEN_UPLOAD);
    payload[2] = slot;
    payload[8] = chunk_count as u8;
    payload[9] = (chunk_count >> 8) as u8;
    payload
}

/// Feature-report preamble of the confirmed TFT upload transaction:
/// `04 18 -> 04 72(slot, chunk_count)`. The N × 4097-byte output reports are
/// sent on the screen collection, followed by [`screen_upload_commit`].
pub fn screen_upload_preamble(slot: u8, chunk_count: u16) -> Vec<Frame> {
    vec![
        Frame::new(command(OP_BEGIN), true),
        Frame::new(screen_upload_command(slot, chunk_count), true),
    ]
}

/// Final `04 02` feature report after all screen chunks (no `0xF0` save).
pub fn screen_upload_commit() -> Frame {
    Frame::new(command(OP_COMMIT), true)
}

/// Splits a padded TFT upload blob into 4097-byte screen output reports
/// (`0x00` report ID + 4096-byte chunk). The blob length must be a non-zero
/// multiple of 4096 bytes (as produced by `tft::build_blob`).
pub fn screen_upload_chunks(blob: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if blob.is_empty() || !blob.len().is_multiple_of(SCREEN_CHUNK_LEN) {
        return Err(format!(
            "TFT blob must be a multiple of {SCREEN_CHUNK_LEN} B (got {} B)",
            blob.len()
        ));
    }
    let chunks: Vec<Vec<u8>> = blob
        .chunks(SCREEN_CHUNK_LEN)
        .map(|chunk| {
            let mut report = vec![0u8; SCREEN_REPORT_LEN];
            report[0] = REPORT_ID;
            report[1..].copy_from_slice(chunk);
            report
        })
        .collect();
    if chunks.len() > u16::MAX as usize {
        return Err(format!("too many TFT chunks: {}", chunks.len()));
    }
    Ok(chunks)
}

/// Scales an 8-bit colour channel into the per-key RGB table range. The
/// capture showed `#FF` stored as `0xFE`; channels are scaled into `0..=254`.
pub fn per_key_channel(value: u8) -> u8 {
    ((u16::from(value) * 254 + 127) / 255) as u8
}

/// Builds the 512-byte per-key RGB table (8 × 64-byte blocks). Every record is
/// `[light_index, r, g, b]` in the captured `PER_KEY_LAYOUT` slot order.
/// Assignments map vendor `light_index` values to colours; unassigned keys
/// keep `0,0,0` (matching the idle captured table).
pub fn per_key_table(assignments: &[(u8, Rgb)]) -> Result<[u8; PER_KEY_TABLE_LEN], String> {
    for &(index, _) in assignments {
        if !PER_KEY_LAYOUT.contains(&index) {
            return Err(format!(
                "unknown per-key LED index {index} (outside the LED table)"
            ));
        }
    }
    let mut table = [0u8; PER_KEY_TABLE_LEN];
    for (slot, &light_index) in PER_KEY_LAYOUT.iter().enumerate() {
        if light_index == 0 {
            continue;
        }
        let base = slot * 4;
        table[base] = light_index;
        if let Some(&(_, rgb)) = assignments.iter().find(|(index, _)| *index == light_index) {
            table[base + 1] = per_key_channel(rgb.r);
            table[base + 2] = per_key_channel(rgb.g);
            table[base + 3] = per_key_channel(rgb.b);
        }
    }
    Ok(table)
}

/// Confirmed real-time per-key RGB transaction (PROTOCOL.md §7.4):
/// `04 20(payload[8]=8) -> 8 × 64-byte table blocks -> 04 02`.
pub fn per_key_rgb_sequence(assignments: &[(u8, Rgb)]) -> Result<Vec<Frame>, String> {
    let table = per_key_table(assignments)?;
    let mut begin = command(OP_REALTIME_BEGIN);
    begin[8] = PER_KEY_BLOCKS;
    let mut frames = Vec::with_capacity(PER_KEY_BLOCKS as usize + 2);
    frames.push(Frame::new(begin, true));
    for block in table.chunks(PAYLOAD_LEN) {
        let mut payload = [0u8; PAYLOAD_LEN];
        payload.copy_from_slice(block);
        frames.push(Frame::new(payload, true));
    }
    frames.push(Frame::new(command(OP_COMMIT), true));
    Ok(frames)
}

/// Formats a wire buffer as space-separated lowercase hex bytes.
pub fn hex_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: DateTime = DateTime {
        year: 2026,
        month: 12,
        day: 23,
        hour: 4,
        minute: 5,
        second: 6,
        weekday: 3,
    };

    #[test]
    fn wire_prepends_report_id_and_is_65_bytes() {
        let frame = command(OP_BEGIN);
        let wire = wire(&frame);
        assert_eq!(wire.len(), WIRE_LEN);
        assert_eq!(wire[0], 0x00);
        assert_eq!(&wire[1..3], &[0x04, 0x18]);
        assert!(wire[3..].iter().all(|&b| b == 0));
    }

    #[test]
    fn rgb_sequence_has_expected_opcodes_and_count() {
        let seq = rgb_sequence(
            Rgb {
                r: 0x12,
                g: 0x34,
                b: 0x56,
            },
            5,
            3,
            0,
        );
        assert_eq!(seq.len(), 5);
        assert_eq!(&seq[0].payload[..2], &[0x04, 0x18]);
        assert_eq!(&seq[1].payload[..2], &[0x04, 0x13]);
        assert_eq!(seq[1].payload[8], 1);
        assert_eq!(&seq[3].payload[..2], &[0x04, 0x02]);
        assert_eq!(&seq[4].payload[..2], &[0x04, 0xf0]);
        assert_eq!(&seq[2].payload[..4], &[1, 0x12, 0x34, 0x56]);
        assert_eq!(
            seq.iter().map(|f| f.readback).collect::<Vec<_>>(),
            [true, true, false, true, false]
        );
    }

    #[test]
    fn light_payload_fields_match_protocol() {
        let p = light_payload(
            1,
            Rgb {
                r: 0xde,
                g: 0xad,
                b: 0xbe,
            },
            0,
            4,
            2,
            3,
        );
        assert_eq!(p[0], 1);
        assert_eq!(&p[1..4], &[0xde, 0xad, 0xbe]);
        assert_eq!(p[8], 0);
        assert_eq!(p[9], 4);
        assert_eq!(p[10], 2);
        assert_eq!(p[11], 3);
        assert_eq!(&p[14..16], &[0xaa, 0x55]);
        assert!(p[4..8].iter().all(|&b| b == 0));
        assert!(p[12..14].iter().all(|&b| b == 0));
        assert!(p[16..].iter().all(|&b| b == 0));
    }

    #[test]
    fn lighting_sequence_carries_mode_and_rainbow_flag() {
        let seq = lighting_sequence(
            4,
            Rgb {
                r: 0xaa,
                g: 0xbb,
                b: 0xcc,
            },
            1,
            2,
            5,
            1,
        );
        assert_eq!(seq.len(), 5);
        assert_eq!(seq[2].payload[0], 4);
        assert_eq!(&seq[2].payload[1..4], &[0xaa, 0xbb, 0xcc]);
        assert_eq!(seq[2].payload[8], 1);
        assert_eq!(seq[2].payload[9], 2);
        assert_eq!(seq[2].payload[10], 5);
        assert_eq!(seq[2].payload[11], 1);
        assert_eq!(&seq[2].payload[14..16], &[0xaa, 0x55]);
        assert_eq!(light_mode_name(0), Some("off"));
        assert_eq!(light_mode_name(19), Some("shuttle"));
        assert_eq!(light_mode_name(20), None);
    }

    #[test]
    fn light_mode_table_matches_report_numbers_and_wire_ids() {
        // Names/numbers from REPORT.md §3 (00 off from vendor list,
        // 01 static .. 19 shuttle). The index is also the mode byte sent in
        // light_payload(payload[0]); no off-by-one or mislabeled mode.
        const EXPECTED: [&str; 20] = [
            "off",
            "static",
            "single-on",
            "single-off",
            "glittering",
            "falling",
            "colourful",
            "breath",
            "spectrum",
            "outward",
            "scrolling",
            "rolling",
            "rotating",
            "explode",
            "launch",
            "ripples",
            "flowing",
            "pulsating",
            "tilt",
            "shuttle",
        ];
        assert_eq!(LIGHT_MODES, EXPECTED);
        for (index, name) in EXPECTED.iter().enumerate() {
            let id = index as u8;
            assert_eq!(light_mode_name(id), Some(*name));
            let seq = lighting_sequence(id, Rgb { r: 1, g: 2, b: 3 }, 1, 5, 3, 0);
            assert_eq!(
                seq[2].payload[0], id,
                "wire mode byte for {index:02} {name}"
            );
        }
        assert_eq!(light_mode_name(20), None);
    }

    #[test]
    fn keyboard_mode_numbers_match_hardware_tft_mapping() {
        let expected_wire_by_kb: [(u8, u8, &str); 20] = [
            (0, 0, "off"),
            (1, 11, "rolling"),
            (2, 12, "rotating"),
            (3, 13, "explode"),
            (4, 14, "launch"),
            (5, 15, "ripples"),
            (6, 16, "flowing"),
            (7, 17, "pulsating"),
            (8, 18, "tilt"),
            (9, 19, "shuttle"),
            (10, 1, "static"),
            (11, 2, "single-on"),
            (12, 3, "single-off"),
            (13, 4, "glittering"),
            (14, 5, "falling"),
            (15, 6, "colourful"),
            (16, 7, "breath"),
            (17, 8, "spectrum"),
            (18, 9, "outward"),
            (19, 10, "scrolling"),
        ];
        for (kb_num, wire_id, name) in expected_wire_by_kb {
            assert_eq!(light_mode_from_keyboard_number(kb_num), Some(wire_id));
            assert_eq!(light_mode_keyboard_number(wire_id), kb_num);
            assert_eq!(light_mode_name(wire_id), Some(name));
        }
        assert_eq!(light_mode_from_keyboard_number(20), None);
    }

    #[test]
    fn light_payload_omits_colour_when_effect_is_off() {
        let p = light_payload(0, Rgb { r: 1, g: 2, b: 3 }, 0, 5, 3, 0);
        assert_eq!(p[0], 0);
        assert_eq!(&p[1..4], &[0, 0, 0]);
        assert_eq!(&p[14..16], &[0xaa, 0x55]);
    }

    #[test]
    fn rtc_payload_layout_matches_protocol() {
        let p = rtc_payload(1, SAMPLE);
        assert_eq!(p[0], 0x00);
        assert_eq!(p[1], 1);
        assert_eq!(p[2], 0x5a);
        assert_eq!(p[3], 26);
        assert_eq!(p[4], 12);
        assert_eq!(p[5], 23);
        assert_eq!(p[6], 4);
        assert_eq!(p[7], 5);
        assert_eq!(p[8], 6);
        assert_eq!(p[9], 0);
        assert_eq!(p[10], 3);
        assert_eq!(&p[62..64], &[0xaa, 0x55]);
        assert!(p[11..62].iter().all(|&b| b == 0));
    }

    #[test]
    fn time_sequence_has_expected_opcodes_and_payload() {
        let seq = time_sequence(2, SAMPLE);
        assert_eq!(seq.len(), 4);
        assert_eq!(&seq[0].payload[..2], &[0x04, 0x18]);
        assert_eq!(&seq[1].payload[..2], &[0x04, 0x28]);
        assert_eq!(seq[1].payload[8], 1);
        assert_eq!(seq[2].payload, rtc_payload(2, SAMPLE));
        assert_eq!(&seq[3].payload[..2], &[0x04, 0x02]);
        assert!(seq.iter().all(|f| f.readback));
    }

    #[test]
    fn hex_colour_parsing_accepts_with_and_without_hash() {
        assert_eq!(
            Rgb::parse_hex("ff8000").unwrap(),
            Rgb {
                r: 0xff,
                g: 0x80,
                b: 0x00
            }
        );
        assert_eq!(
            Rgb::parse_hex("#00AAff").unwrap(),
            Rgb {
                r: 0x00,
                g: 0xaa,
                b: 0xff
            }
        );
        assert!(Rgb::parse_hex("12345").is_err());
        assert!(Rgb::parse_hex("zzzzzz").is_err());
    }

    #[test]
    fn hex_dump_is_space_separated_lowercase() {
        assert_eq!(hex_string(&[0x00, 0x04, 0xab]), "00 04 ab");
    }

    const CAPTURED_MACRO_A: [&str; 11] = [
        "0004190000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0004150000000000000800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0090010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000040000000000000000003fb01a00005000003f300a000050000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000aa55",
        "0004020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ];

    const CAPTURED_KEYMAP_B: [&str; 13] = [
        "0004180000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0004110000000000000900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000060000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000aa55",
        "0004020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0004f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ];

    fn wire_hex(frame: &Frame) -> String {
        wire(&frame.payload)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn macro_confirmed_sequence_matches_captured_wire_frames() {
        let seq = macro_confirmed_sequence();
        assert_eq!(seq.len(), CAPTURED_MACRO_A.len());
        for (index, (frame, expected)) in seq.iter().zip(CAPTURED_MACRO_A).enumerate() {
            assert_eq!(wire_hex(frame), expected, "macro frame {}", index + 1);
            assert!(frame.readback);
        }
    }

    #[test]
    fn keymap_confirmed_sequence_matches_captured_wire_frames() {
        let seq = keymap_confirmed_sequence();
        assert_eq!(seq.len(), CAPTURED_KEYMAP_B.len());
        for (index, (frame, expected)) in seq.iter().zip(CAPTURED_KEYMAP_B).enumerate() {
            assert_eq!(wire_hex(frame), expected, "keymap frame {}", index + 1);
        }
    }

    #[test]
    fn power_settings_sequence_matches_captured_sleep_and_key_response() {
        // Captured Sleep Time 1 min with Key Response 1 Level.
        let sleep_1min = power_settings_sequence(SLEEP_OPTION_1_MIN, 1);
        assert_eq!(sleep_1min.len(), 4);
        assert_eq!(&sleep_1min[0].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&sleep_1min[1].payload[..2], &[0x04, OP_SETTINGS_WRITE]);
        assert_eq!((sleep_1min[1].payload[2], sleep_1min[1].payload[8]), (1, 1));
        assert_eq!(sleep_1min[2].payload[1], 1);
        assert_eq!(sleep_1min[2].payload[6], 1);
        assert_eq!(sleep_1min[2].payload[8], 1);
        assert_eq!(&sleep_1min[2].payload[62..64], &[0xaa, 0x55]);
        assert_eq!(&sleep_1min[3].payload[..2], &[0x04, OP_COMMIT]);

        // Captured Sleep Time 5 min (keeps Key Response 1 Level).
        let sleep_5min = power_settings_sequence(SLEEP_OPTION_5_MIN, 1);
        assert_eq!(sleep_5min[2].payload[6], 2);
        assert_eq!(sleep_5min[2].payload[8], 1);

        // Captured Key Response 2 Level -> 1 Level with Sleep Time 5 min.
        let key_resp_2 = power_settings_sequence(SLEEP_OPTION_5_MIN, 2);
        assert_eq!(key_resp_2[2].payload[6], 2);
        assert_eq!(key_resp_2[2].payload[8], 2);
        let key_resp_1 = power_settings_sequence(SLEEP_OPTION_5_MIN, 1);
        assert_eq!(key_resp_1[2].payload[8], 1);
    }

    #[test]
    fn tft_upload_frames_match_captured_png_and_gif_headers() {
        // Captured 22:28:18.028 PNG upload to slot 2: 9 chunks (0x09).
        let png = screen_upload_command(2, 9);
        assert_eq!(
            wire_hex(&Frame::new(png, true)),
            "0004720200000000000900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"
        );
        // Captured 22:29:52.663 GIF upload to slot 3: 17 chunks (0x11).
        let gif = screen_upload_command(3, 17);
        assert_eq!(gif[2], 3);
        assert_eq!(gif[8], 0x11);
        let pre = screen_upload_preamble(2, 9);
        assert_eq!(pre.len(), 2);
        assert_eq!(&pre[0].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&pre[1].payload[..2], &[0x04, OP_SCREEN_UPLOAD]);
        assert_eq!(&screen_upload_commit().payload[..2], &[0x04, OP_COMMIT]);
    }

    #[test]
    fn screen_upload_chunks_wrap_report_id_and_reject_bad_sizes() {
        let mut blob = vec![0xffu8; 4096 * 2];
        blob[0] = 1;
        blob[1] = 25;
        let chunks = screen_upload_chunks(&blob).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].len(), SCREEN_REPORT_LEN);
        assert_eq!(chunks[0][0], 0x00);
        assert_eq!(&chunks[0][1..3], &[1, 25]);
        assert!(screen_upload_chunks(&[1, 2, 3]).is_err());
        assert!(screen_upload_chunks(&[]).is_err());
    }

    #[test]
    fn per_key_table_matches_captured_layout_and_esc_red_colour() {
        let initial = per_key_table(&[]).unwrap();
        assert_eq!(initial.len(), 512);
        // Captured initial table begins 01 00 00 00 02 00 00 00 03 ...
        assert_eq!(&initial[..8], &[1, 0, 0, 0, 2, 0, 0, 0]);
        // Captured Esc #FF0000: first record 01 fe 00 00.
        let red = per_key_table(&[(1, Rgb { r: 255, g: 0, b: 0 })]).unwrap();
        assert_eq!(&red[..4], &[0x01, 0xfe, 0x00, 0x00]);
        // Captured Esc #00FF00 / #0000FF.
        let green = per_key_table(&[(1, Rgb { r: 0, g: 255, b: 0 })]).unwrap();
        assert_eq!(&green[..4], &[0x01, 0x00, 0xfe, 0x00]);
        let blue = per_key_table(&[(1, Rgb { r: 0, g: 0, b: 255 })]).unwrap();
        assert_eq!(&blue[..4], &[0x01, 0x00, 0x00, 0xfe]);
        // Key A = light_index 0x38 at record 45 (byte offset 180) in the
        // captured 81-key table (no PrtSc entry at 0x6E).
        let a_red = per_key_table(&[(0x38, Rgb { r: 255, g: 0, b: 0 })]).unwrap();
        assert_eq!(&a_red[180..184], &[0x38, 0xfe, 0x00, 0x00]);
        assert!(per_key_table(&[(0xff, Rgb { r: 1, g: 2, b: 3 })]).is_err());
    }

    #[test]
    fn per_key_sequence_has_loop_envelope_from_capture() {
        let frames = per_key_rgb_sequence(&[(0x38, Rgb { r: 255, g: 0, b: 0 })]).unwrap();
        assert_eq!(frames.len(), 10);
        assert_eq!(&frames[0].payload[..2], &[0x04, OP_REALTIME_BEGIN]);
        assert_eq!(frames[0].payload[8], 0x08);
        // Key A = light_index 0x38 sits in block 2, record 13 (offset 52),
        // matching the captured table byte offset 180.
        assert_eq!(frames[3].payload[52..56], [0x38, 0xfe, 0x00, 0x00]);
        assert!(frames[1..9].iter().all(|f| f.payload.len() == 64));
        assert_eq!(&frames[9].payload[..2], &[0x04, OP_COMMIT]);
    }

    #[test]
    fn gui_key_indices_cover_all_led_keys() {
        let mut indices: Vec<u8> = crate::model::all_key_ids()
            .into_iter()
            .filter_map(gui_key_light_index)
            .collect();
        indices.sort_unstable();
        let mut layout: Vec<u8> = PER_KEY_LAYOUT
            .into_iter()
            .filter(|&index| index != 0)
            .collect();
        layout.sort_unstable();
        assert_eq!(indices, layout);
        assert_eq!(indices.len(), 81);
        assert_eq!(gui_key_light_index("knob"), None);
        assert_eq!(gui_key_light_index("tft"), None);
        assert_eq!(gui_key_light_index("prtsc"), None);
        assert!(!PER_KEY_LAYOUT.contains(&0x6e));
    }

    #[test]
    fn direction_mapping_matches_captured_frames() {
        assert!(light_mode_supports_direction(10));
        assert!(light_mode_supports_direction(11));
        assert!(light_mode_supports_direction(12));
        assert!(light_mode_supports_direction(16));
        assert!(light_mode_supports_direction(18));
        assert!(!light_mode_supports_direction(1));
        assert!(!light_mode_supports_direction(13));
        assert!(!light_mode_supports_direction(15));
        assert_eq!(direction_value(10, DirectionArrow::Up), Some(0x02));
        assert_eq!(direction_value(10, DirectionArrow::Down), Some(0x03));
        assert_eq!(direction_value(10, DirectionArrow::Left), None);
        for mode in [11, 12, 16, 18] {
            assert_eq!(direction_value(mode, DirectionArrow::Left), Some(0x01));
            assert_eq!(direction_value(mode, DirectionArrow::Right), Some(0x00));
            assert_eq!(direction_value(mode, DirectionArrow::Up), None);
        }
        assert_eq!(direction_arrow(10, 0x02), Some(DirectionArrow::Up));
        assert_eq!(direction_arrow(10, 0x03), Some(DirectionArrow::Down));
        assert_eq!(direction_arrow(11, 0x01), Some(DirectionArrow::Left));
        assert_eq!(direction_arrow(11, 0x00), Some(DirectionArrow::Right));
        assert_eq!(direction_arrow(1, 0), None);
    }

    fn decode_hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn color_report_decodes_report_md_blocks() {
        // REPORT.md §4 sample block (base 0x10, 16 keys).
        let block = decode_hex(
            "00100000001100000012000000133c193b147dbcbc15a86246166f2d5b17300000183f797c19a800001a7496751b6ca3a31c274f131d5f49281e1a4e411f0c4e13",
        );
        let entries = decode_color_report(&block).unwrap();
        assert_eq!(entries.len(), 16);
        assert_eq!(entries[0], (0x10, [0, 0, 0]));
        assert_eq!(entries[1], (0x11, [0, 0, 0]));
        assert_eq!(entries[2], (0x12, [0, 0, 0]));
        assert_eq!(entries[3], (0x13, [60, 25, 59]));
        assert_eq!(entries[4], (0x14, [125, 188, 188]));
        assert_eq!(entries[5], (0x15, [168, 98, 70]));
        assert_eq!(entries[6], (0x16, [111, 45, 91]));
        assert_eq!(entries[7], (0x17, [48, 0, 0]));
        assert_eq!(entries[15], (0x1f, [12, 78, 19]));

        // First non-zero sample from REPORT.md (base 0x00).
        let first = decode_hex(
            "00000000000107031302697549039bc400040000000520635206050707071d150b08a860020984c6c60a314f4f0b271d080c0000a40d121d1d0e0000000f000000",
        );
        let entries = decode_color_report(&first).unwrap();
        assert_eq!(entries[0], (0x00, [0, 0, 0]));
        assert_eq!(entries[1], (0x01, [7, 3, 19]));
        assert_eq!(entries[2], (0x02, [105, 117, 73]));
        assert_eq!(entries[10], (0x0a, [49, 79, 79]));
        assert_eq!(entries[14], (0x0e, [0, 0, 0]));
        assert_eq!(entries[15], (0x0f, [0, 0, 0]));
    }

    #[test]
    fn color_report_accepts_linux_hidraw_64_byte_payload_and_rejects_bad_report_id() {
        let win = decode_hex(
            "00100000001100000012000000133c193b147dbcbc15a86246166f2d5b17300000183f797c19a800001a7496751b6ca3a31c274f131d5f49281e1a4e411f0c4e13",
        );
        assert_eq!(win.len(), 65);
        let linux = win[1..].to_vec();
        assert_eq!(linux.len(), 64);
        let from_win = decode_color_report(&win).unwrap();
        let from_linux = decode_color_report(&linux).unwrap();
        assert_eq!(from_win, from_linux);
        assert_eq!(from_linux[3], (0x13, [60, 25, 59]));
        // A 65-byte report with a non-zero report ID stays invalid.
        let mut bad_id = win.clone();
        bad_id[0] = 0x01;
        assert!(decode_color_report(&bad_id).is_none());
        // Zeroed 64-byte payload is not a colour block.
        assert!(decode_color_report(&[0u8; 64]).is_none());
    }

    #[test]
    fn color_report_rejects_ack_and_malformed_reports() {
        let ack = decode_hex(
            "0004200001000000000800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        );
        assert_eq!(ack.len(), 65);
        assert!(decode_color_report(&ack).is_none());
        assert!(decode_color_report(&[0u8; 64]).is_none());
        let mut bad_base = decode_hex(
            "00100000001100000012000000133c193b147dbcbc15a86246166f2d5b17300000183f797c19a800001a7496751b6ca3a31c274f131d5f49281e1a4e411f0c4e13",
        );
        bad_base[1] = 0x05;
        assert!(decode_color_report(&bad_base).is_none());
        let mut bad_index = bad_base;
        bad_index[1] = 0x10;
        bad_index[17] = 0x20;
        assert!(decode_color_report(&bad_index).is_none());
        let mut bad_id = bad_index;
        bad_id[17] = 0x14;
        bad_id[0] = 0x01;
        assert!(decode_color_report(&bad_id).is_none());
    }

    #[test]
    fn all_81_live_color_indices_map_to_physical_keys() {
        let mut mapped = 0usize;
        for key in crate::model::all_key_ids() {
            if let Some(index) = gui_key_light_index(key) {
                mapped += 1;
                assert!(
                    PER_KEY_LAYOUT.contains(&index),
                    "index {index:#04x} for {key} missing from per-key layout"
                );
            }
        }
        assert_eq!(mapped, COLOR_KEY_COUNT);
        assert_eq!(gui_key_light_index("prtsc"), None);
        assert_eq!(gui_key_light_index("knob"), None);
        assert!(light_mode_supports_single(1));
        assert!(light_mode_supports_single(7));
        assert!(!light_mode_supports_single(6));
        assert!(!light_mode_supports_single(8));
    }

    #[test]
    fn win_lock_sequence_encodes_value_in_data_frame() {
        let on = win_lock_sequence(true);
        let off = win_lock_sequence(false);
        assert_eq!(on.len(), 4);
        assert_eq!(&on[0].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&on[1].payload[..2], &[0x04, OP_SETTINGS_WRITE]);
        assert_eq!((on[1].payload[2], on[1].payload[8]), (1, 1));
        assert_eq!(&on[2].payload[..10], &[0, 0, 1, 0, 1, 0, 2, 0, 1, 0]);
        assert_eq!(&off[2].payload[..10], &[0, 0, 1, 0, 0, 0, 2, 0, 1, 0]);
        assert_eq!(&on[3].payload[..2], &[0x04, OP_COMMIT]);
        assert_eq!(off[3].payload, on[3].payload);
    }
}
