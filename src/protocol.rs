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

/// Built-in lighting effect IDs (vendor mode table, 0..=19).
pub const LIGHT_MODE_OFF: u8 = 0;
pub const LIGHT_MODE_STATIC: u8 = 1;
pub const LIGHT_MODE_COUNT: u8 = 20;
pub const LIGHT_MODES: [&str; 20] = [
    "off",
    "static",
    "singleon",
    "singleoff",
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
pub const LIGHT_DEFAULT_BRIGHTNESS: u8 = 5;
pub const LIGHT_DEFAULT_SPEED: u8 = 3;
pub const LIGHT_BRIGHTNESS_MAX: u8 = 5;
pub const LIGHT_SPEED_MAX: u8 = 5;
pub const LIGHT_DIRECTION_MAX: u8 = 3;
/// Maximum screen slot accepted by `rgb-keyboard.xml` (`gif_maxframes`).
pub const TFT_SLOT_MAX: u8 = 140;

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
