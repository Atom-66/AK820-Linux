//! Frame sequence builders for profile application.

use crate::config::Config;
use crate::protocol::{lighting_sequence, time_sequence, DateTime, Frame};

/// Builds every report needed to apply a profile: the TFT clock transaction
/// (when `time_sync` is enabled) followed by the lighting transaction.
pub fn config_frames(config: &Config) -> Result<Vec<Frame>, String> {
    config.validate().map_err(|e| e.to_string())?;
    let mut frames = Vec::new();
    if config.time_sync {
        frames.extend(time_sequence(config.tft.slot, DateTime::now_local()));
    }
    let rgb = config.rgb()?;
    frames.extend(lighting_sequence(
        config.rgb_mode,
        rgb,
        config.rgb_color_mode,
        config.brightness,
        config.speed,
        config.direction,
    ));
    Ok(frames)
}

/// Builds the fallback sequence used by `ak820ctl apply` when no profile
/// exists yet: TFT clock synchronization only.
pub fn default_time_frames(slot: u8) -> Vec<Frame> {
    time_sequence(slot, DateTime::now_local())
}

/// Formats frames for a dry-run preview (65-byte wire hex per report).
pub fn frame_dump(frames: &[Frame]) -> String {
    use crate::protocol::{hex_string, wire};

    let mut out = format!(
        "# {} frame(s), 65 bytes each (report ID + 64-byte payload)\n",
        frames.len()
    );
    for (index, frame) in frames.iter().enumerate() {
        out.push_str(&format!(
            "frame {}: {}  [readback={}]\n",
            index + 1,
            hex_string(&wire(&frame.payload)),
            frame.readback
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{OP_BEGIN, OP_COMMIT, OP_LIGHT_DATA, OP_SAVE, OP_SCREEN_RTC};

    #[test]
    fn config_frames_combines_clock_and_lighting() {
        let config = Config {
            time_sync: true,
            rgb_mode: 7,
            rgb_color: "#102030".to_owned(),
            rgb_color_mode: 1,
            brightness: 2,
            speed: 4,
            direction: 3,
            tft: crate::config::TftConfig {
                slot: 2,
                ..Default::default()
            },
            ..Config::default()
        };
        let frames = config_frames(&config).unwrap();
        assert_eq!(frames.len(), 9);
        assert_eq!(&frames[0].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&frames[1].payload[..2], &[0x04, OP_SCREEN_RTC]);
        assert_eq!(frames[2].payload[1], 2);
        assert_eq!(&frames[3].payload[..2], &[0x04, OP_COMMIT]);
        assert_eq!(&frames[4].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&frames[5].payload[..2], &[0x04, OP_LIGHT_DATA]);
        assert_eq!(frames[6].payload[0], 7);
        assert_eq!(&frames[6].payload[1..4], &[0x10, 0x20, 0x30]);
        assert_eq!(frames[6].payload[8], 1);
        assert_eq!(frames[6].payload[9], 2);
        assert_eq!(frames[6].payload[10], 4);
        assert_eq!(frames[6].payload[11], 3);
        assert_eq!(&frames[7].payload[..2], &[0x04, OP_COMMIT]);
        assert_eq!(&frames[8].payload[..2], &[0x04, OP_SAVE]);
    }

    #[test]
    fn config_frames_skips_clock_when_disabled() {
        let config = Config {
            time_sync: false,
            ..Config::default()
        };
        let frames = config_frames(&config).unwrap();
        assert_eq!(frames.len(), 5);
        assert_eq!(&frames[0].payload[..2], &[0x04, OP_BEGIN]);
        assert_eq!(&frames[1].payload[..2], &[0x04, OP_LIGHT_DATA]);
    }

    #[test]
    fn config_frames_rejects_invalid_profile() {
        let config = Config {
            rgb_color: "not-a-colour".to_owned(),
            ..Config::default()
        };
        assert!(config_frames(&config).is_err());
    }

    #[test]
    fn default_time_frames_has_clock_transaction() {
        let frames = default_time_frames(1);
        assert_eq!(frames.len(), 4);
        assert_eq!(&frames[1].payload[..2], &[0x04, OP_SCREEN_RTC]);
    }

    #[test]
    fn frame_dump_lists_all_frames_as_hex() {
        let frames = default_time_frames(1);
        let dump = frame_dump(&frames);
        assert!(dump.starts_with("# 4 frame(s), 65 bytes each"));
        assert!(dump.contains("frame 4: 00 04 02"));
        assert!(dump.contains("[readback=true]"));
    }
}
