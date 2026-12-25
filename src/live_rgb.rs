//! Background Device -> Host colour synchronization.
//!
//! The vendor application polls the control HID collection with
//! `GET_FEATURE` (`DeviceIoControl 0xB0192`) using an all-zero 65-byte buffer.
//! The keyboard answers with nine cyclically rotating 16-entry colour blocks
//! (`0x00` + 16 × `[index, R, G, B]`, report ID `0x00`) covering the full
//! `0x00..=0x8F` table at roughly 6 complete cycles per second. 81 of those
//! indices are the physical key LEDs from the vendor `rgb-keyboard.xml`
//! (`protocol::gui_key_light_index`); the extra live address `0x6E` is not a
//! key and is ignored.
//!
//! The poller keeps the UI non-blocking: a daemon thread reads blocks, merges
//! them into a shared table and stores a timestamp. When the device is absent
//! the GUI marks simulated effect palettes as `OFFLINE FALLBACK`; while a
//! keyboard is connected only real `GET_FEATURE` colours are shown.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::device;
use crate::model;
use crate::protocol::{
    decode_color_report, gui_key_light_index, COLOR_KEY_COUNT, COLOR_TABLE_ENTRIES,
};

/// Delay between consecutive `GET_FEATURE` requests. Nine blocks × 18 ms ≈
/// 162 ms per complete table, matching the captured ~6 Hz full-cycle rate.
pub const POLL_INTERVAL_MS: u64 = 18;
/// Back-off after a read/open error before retrying the HID interface.
pub const RETRY_INTERVAL_MS: u64 = 500;
/// A live colour table is considered fresh for this long.
pub const LIVE_FRESH_MS: u64 = 1200;

/// Full-table block mask: nine 16-entry blocks (`0x00` .. `0x80`).
const ALL_BLOCKS: u16 = 0x01ff;

/// Real captured `GET_FEATURE` response blocks for `01 static` single colour
/// `#FF0000` (9 blocks, 64-byte hidraw payload without report ID). Used only
/// by the deterministic replay test hook (`AK820_LIVE_REPLAY=1`).
pub const STATIC_RED_REPLAY_FRAMES: [&str; 9] = [
    "0000000001a8000002a8000003a8000004a8000005a8000006a8000007a8000008a8000009a800000aa800000ba800000ca800000da800000e0000000f000000",
    "10000000110000001200000013a8000014a8000015a8000016a8000017a8000018a8000019a800001aa800001ba800001ca800001da800001ea800001fa80000",
    "20000000210000002200000023a8000024a8000025a8000026a8000027a8000028a8000029a800002aa800002ba800002ca800002da800002ea800002fa80000",
    "30a8000031a80000320000003300000034000000350000003600000037a8000038a8000039a800003aa800003ba800003ca800003da800003ea800003fa80000",
    "40a8000041a8000042a8000043a80000440000004500000046000000470000004800000049a800004aa800004ba800004ca800004da800004ea800004fa80000",
    "50a8000051a8000052a8000053a8000054a8000055a80000560000005700000058000000590000005a0000005ba800005ca800005da800005ea800005fa80000",
    "60a800006100000062a8000063a8000064a8000065a8000066a8000067a8000068000000690000006a0000006b0000006c0000006d0000006e0000006f000000",
    "700000007100000072000000730000007400000075a8000076a8000077a800007800000079a800007a0000007b0000007c0000007d0000007e0000007f000000",
    "800000008100000082000000830000008400000085000000860000008700000088000000890000008a0000008b0000008c0000008d0000008e0000008f000000",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveTransport {
    #[default]
    Hid,
    /// Test-only replay of recorded device responses (`AK820_LIVE_REPLAY`).
    Replay,
}

#[derive(Debug, Clone)]
pub struct LiveRgbState {
    pub connected: bool,
    /// Set once all nine blocks have been received at least once.
    pub ready: bool,
    pub colors: [[u8; 3]; COLOR_TABLE_ENTRIES],
    pub cycle_mask: u16,
    pub cycles: u64,
    pub frames: u64,
    /// Number of `GET_FEATURE` requests issued by the background poller.
    pub requests: u64,
    pub last_update: Option<Instant>,
    pub error: Option<String>,
    pub device_path: Option<String>,
    /// First bytes of the most recent `GET_FEATURE` response (raw wire bytes).
    pub raw_preview: Option<[u8; 16]>,
    pub raw_len: usize,
    pub transport: LiveTransport,
}

impl Default for LiveRgbState {
    fn default() -> Self {
        Self {
            connected: false,
            ready: false,
            colors: [[0; 3]; COLOR_TABLE_ENTRIES],
            cycle_mask: 0,
            cycles: 0,
            frames: 0,
            requests: 0,
            last_update: None,
            error: None,
            device_path: None,
            raw_preview: None,
            raw_len: 0,
            transport: LiveTransport::Hid,
        }
    }
}

impl LiveRgbState {
    pub fn fresh(&self, max_age: Duration) -> bool {
        self.connected
            && self.ready
            && self
                .last_update
                .map(|at| at.elapsed() <= max_age)
                .unwrap_or(false)
    }

    /// True when a complete colour table was received recently (live data).
    pub fn live_connected(&self) -> bool {
        self.fresh(Duration::from_millis(LIVE_FRESH_MS))
    }

    pub fn record_raw(&mut self, report: &[u8]) {
        let mut preview = [0u8; 16];
        let copy = report.len().min(preview.len());
        preview[..copy].copy_from_slice(&report[..copy]);
        self.raw_preview = Some(preview);
        self.raw_len = report.len();
    }

    /// Hex of the first 16 bytes (or fewer) of the last raw `GET_FEATURE`
    /// response, for debug logs and diagnostics.
    pub fn raw_hex16(&self) -> String {
        match self.raw_preview {
            Some(bytes) => {
                let len = self.raw_len.min(bytes.len());
                bytes[..len]
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect()
            }
            None => "none".to_owned(),
        }
    }

    /// Current live colours mapped to GUI key ids (81 key LEDs).
    pub fn key_colors(&self) -> BTreeMap<String, [u8; 3]> {
        let mut out = BTreeMap::new();
        for key in model::all_key_ids() {
            if let Some(index) = gui_key_light_index(key) {
                out.insert(key.to_owned(), self.colors[index as usize]);
            }
        }
        out
    }

    /// Number of physical keys with a non-black colour in the current table.
    pub fn lit_keys(&self) -> usize {
        model::all_key_ids()
            .into_iter()
            .filter_map(gui_key_light_index)
            .filter(|index| self.colors[*index as usize] != [0, 0, 0])
            .count()
    }

    /// Applies one decoded 16-entry block, returning true when the block was
    /// valid and stored.
    pub fn apply_entries(&mut self, entries: &[(u8, [u8; 3])], now: Instant) -> bool {
        if entries.len() != 16 {
            return false;
        }
        let first = entries[0].0;
        if !first.is_multiple_of(16) || first > 0x80 {
            return false;
        }
        if entries
            .iter()
            .enumerate()
            .any(|(offset, &(index, _))| index != first + offset as u8)
        {
            return false;
        }
        let block = first / 16;
        for &(index, rgb) in entries {
            if (index as usize) < COLOR_TABLE_ENTRIES {
                self.colors[index as usize] = rgb;
            }
        }
        self.frames += 1;
        self.cycle_mask |= 1 << block;
        if self.cycle_mask == ALL_BLOCKS {
            self.cycle_mask = 0;
            self.cycles += 1;
            self.ready = true;
        }
        self.connected = true;
        self.error = None;
        self.last_update = Some(now);
        true
    }
}

pub type SharedLive = Arc<Mutex<LiveRgbState>>;

pub fn shared() -> SharedLive {
    Arc::new(Mutex::new(LiveRgbState::default()))
}

/// Idle wait while polling is fully disabled (window hidden/minimized or a
/// non-RGB tab is open). The thread keeps sleeping without touching HID.
const IDLE_INTERVAL_MS: u64 = 50;

/// One `GET_FEATURE` poll step. `Report` means a real request was issued and
/// the device answered with `raw` bytes (decoded into entries when it is a
/// colour block). `NoDevice` means the poller stayed completely off the wire.
pub enum PollReply {
    Report {
        raw: Vec<u8>,
        entries: Option<Vec<(u8, [u8; 3])>>,
    },
    NoDevice,
    Error(String),
}

trait ColorSource {
    fn poll(&mut self) -> PollReply;
    fn release(&mut self) {}
}

/// Spawns the background poller. `pause` is raised while the GUI sends a
/// command transaction so the read-back handshakes are not consumed by the
/// poller. `active` is raised only while the window is visible and an RGB
/// preview tab is open; while it is false the poller issues zero HID requests
/// and releases the device handle. `stop` ends the thread on exit.
///
/// Test hook: `AK820_LIVE_REPLAY=1` feeds captured device responses through
/// the same decode/state pipeline without touching HID. An optional
/// `AK820_LIVE_REPLAY_FILE` overrides the frames (hex lines or capture rows).
pub fn spawn(
    shared: SharedLive,
    pause: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let replay = std::env::var_os("AK820_LIVE_REPLAY").is_some();
    if replay {
        if let Ok(mut state) = shared.lock() {
            state.transport = LiveTransport::Replay;
        }
        let mut source = ReplaySource::from_env();
        thread::Builder::new()
            .name("ak820-live-rgb-replay".to_owned())
            .spawn(move || poll_loop_with(&shared, &pause, &active, &stop, &mut source))
            .ok();
        return;
    }
    let mut source = HidSource::new(shared.clone());
    thread::Builder::new()
        .name("ak820-live-rgb".to_owned())
        .spawn(move || poll_loop_with(&shared, &pause, &active, &stop, &mut source))
        .ok();
}

fn poll_loop_with<S: ColorSource>(
    shared: &SharedLive,
    pause: &AtomicBool,
    active: &AtomicBool,
    stop: &AtomicBool,
    source: &mut S,
) {
    let mut was_active = false;
    let debug = std::env::var_os("AK820_LIVE_DEBUG").is_some();
    let mut logged_valid = 0u32;
    let mut logged_invalid = 0u32;
    while !stop.load(Ordering::Relaxed) {
        if !active.load(Ordering::Relaxed) {
            if was_active {
                source.release();
                was_active = false;
            }
            thread::sleep(Duration::from_millis(IDLE_INTERVAL_MS));
            continue;
        }
        was_active = true;
        if pause.load(Ordering::Relaxed) {
            source.release();
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        if !active.load(Ordering::Relaxed) {
            continue;
        }
        match source.poll() {
            PollReply::Report { raw, entries } => {
                let valid = entries.is_some();
                if let Ok(mut state) = shared.lock() {
                    state.requests += 1;
                    state.record_raw(&raw);
                    if let Some(entries) = entries {
                        state.apply_entries(&entries, Instant::now());
                    }
                    if debug
                        && ((valid && logged_valid < 3)
                            || (!valid && logged_invalid < 2)
                            || (valid && state.frames > 0 && state.frames % 540 == 0))
                    {
                        eprintln!(
                            "ak820-live: GET_FEATURE len={} raw16={} valid={} transport={:?} connected={} ready={} frames={} requests={} path={}",
                            state.raw_len,
                            state.raw_hex16(),
                            valid,
                            state.transport,
                            state.connected,
                            state.ready,
                            state.frames,
                            state.requests,
                            state.device_path.as_deref().unwrap_or("-"),
                        );
                        if valid {
                            logged_valid += 1;
                        } else {
                            logged_invalid += 1;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            PollReply::NoDevice => {
                if let Ok(mut state) = shared.lock() {
                    state.connected = false;
                    state.cycle_mask = 0;
                    state.device_path = None;
                }
                thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
            }
            PollReply::Error(error) => {
                if let Ok(mut state) = shared.lock() {
                    state.connected = false;
                    state.cycle_mask = 0;
                    state.error = Some(error);
                }
                thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
            }
        }
    }
}

struct ReplaySource {
    frames: Vec<Vec<u8>>,
    index: usize,
}

impl ReplaySource {
    fn from_env() -> Self {
        let frames = std::env::var_os("AK820_LIVE_REPLAY_FILE")
            .and_then(|path| load_replay_frames(&path.to_string_lossy()))
            .filter(|frames| !frames.is_empty())
            .unwrap_or_else(|| {
                STATIC_RED_REPLAY_FRAMES
                    .iter()
                    .filter_map(|hex| decode_hex(hex))
                    .collect()
            });
        Self { frames, index: 0 }
    }
}

fn load_replay_frames(path: &str) -> Option<Vec<Vec<u8>>> {
    let text = std::fs::read_to_string(path).ok()?;
    let frames: Vec<Vec<u8>> = text
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let hex = line.rsplit('|').next().unwrap_or(line).trim();
            decode_hex(hex)
        })
        .collect();
    (!frames.is_empty()).then_some(frames)
}

impl ColorSource for ReplaySource {
    fn poll(&mut self) -> PollReply {
        if self.frames.is_empty() {
            return PollReply::NoDevice;
        }
        let raw = self.frames[self.index % self.frames.len()].clone();
        self.index = self.index.wrapping_add(1);
        let entries = decode_color_report(&raw);
        PollReply::Report { raw, entries }
    }
}

/// Invalid reports tolerated on one interface before probing the next HID
/// collection. Some collections answer GET_FEATURE with command echoes or
/// ACKs instead of the live colour table; probing must not stop at the first
/// openable interface.
const INVALID_REPORTS_BEFORE_ROTATE: u32 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveCandidate {
    path: String,
    usage_page: u16,
    usage: u16,
}

/// Unique HID interfaces ordered for live-colour probing. Vendor-defined
/// collections are tried before the keyboard boot interface; the control
/// collection is attempted last among them because its GET_FEATURE replies
/// can be command ACKs, while the colour table may live on another vendor
/// collection.
fn live_candidates(interfaces: &[device::Interface]) -> Vec<LiveCandidate> {
    let mut by_path: std::collections::BTreeMap<String, (u8, LiveCandidate)> =
        std::collections::BTreeMap::new();
    for interface in interfaces {
        let path = interface.path_display();
        let rank = if interface.usage_page >= 0xff00 {
            if interface.usage_page == device::USAGE_PAGE_CONTROL {
                2
            } else {
                0
            }
        } else if interface.usage_page == 0 {
            1
        } else {
            3
        };
        let candidate = LiveCandidate {
            path: path.clone(),
            usage_page: interface.usage_page,
            usage: interface.usage,
        };
        match by_path.get(&path) {
            Some((old_rank, _)) if *old_rank <= rank => {}
            _ => {
                by_path.insert(path, (rank, candidate));
            }
        }
    }
    if by_path.values().any(|(rank, _)| *rank <= 2) {
        // Prefer vendor-defined collections when the device exposes any;
        // avoid sending GET_FEATURE to the boot keyboard interface.
        by_path.retain(|_, (rank, _)| *rank <= 2);
    }
    let mut candidates: Vec<(u8, LiveCandidate)> = by_path.into_values().collect();
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.path.cmp(&b.1.path)));
    candidates
        .into_iter()
        .map(|(_, candidate)| candidate)
        .collect()
}

fn discover_candidates() -> Result<Vec<LiveCandidate>, String> {
    let mut api = device::api()?;
    let _ = api.refresh_devices();
    let interfaces = device::find_interfaces(&api);
    Ok(live_candidates(&interfaces))
}

struct HidSource {
    shared: SharedLive,
    candidates: Vec<LiveCandidate>,
    cursor: usize,
    device: Option<(HidDevice, LiveCandidate)>,
    invalid_streak: u32,
    locked_path: Option<String>,
}

impl HidSource {
    fn new(shared: SharedLive) -> Self {
        Self {
            shared,
            candidates: Vec::new(),
            cursor: 0,
            device: None,
            invalid_streak: 0,
            locked_path: None,
        }
    }

    fn open_candidate(candidate: &LiveCandidate) -> Result<HidDevice, String> {
        let api = device::api()?;
        device::open_path(&api, &candidate.path).map_err(|error| {
            format!(
                "{error} (usage_page=0x{:04x} usage=0x{:04x})",
                candidate.usage_page, candidate.usage
            )
        })
    }

    fn refresh_candidates_keeping_lock(&mut self) -> Result<bool, String> {
        self.candidates = discover_candidates()?;
        if let Some(locked) = &self.locked_path {
            if let Some(index) = self.candidates.iter().position(|c| &c.path == locked) {
                self.cursor = index;
            } else {
                self.locked_path = None;
            }
        }
        if self.candidates.is_empty() {
            self.cursor = 0;
            return Ok(false);
        }
        if self.cursor >= self.candidates.len() {
            self.cursor = 0;
        }
        Ok(true)
    }

    fn advance_candidate(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        self.cursor = (self.cursor + 1) % self.candidates.len();
        self.invalid_streak = 0;
    }
}

impl ColorSource for HidSource {
    fn poll(&mut self) -> PollReply {
        let debug = std::env::var_os("AK820_LIVE_DEBUG").is_some();
        if self.candidates.is_empty() {
            match self.refresh_candidates_keeping_lock() {
                Ok(true) => {}
                Ok(false) => return PollReply::NoDevice,
                Err(error) => return PollReply::Error(error),
            }
        }
        if self.device.is_none() {
            let mut last_error = None;
            let mut opened = false;
            for _ in 0..self.candidates.len() {
                if self.cursor >= self.candidates.len() {
                    self.cursor = 0;
                }
                let candidate = self.candidates[self.cursor].clone();
                match Self::open_candidate(&candidate) {
                    Ok(hid) => {
                        if debug {
                            eprintln!(
                                "ak820-live: opened {} usage_page=0x{:04x} usage=0x{:04x}",
                                candidate.path, candidate.usage_page, candidate.usage
                            );
                        }
                        if let Ok(mut state) = self.shared.lock() {
                            state.device_path = Some(candidate.path.clone());
                            state.error = None;
                        }
                        self.device = Some((hid, candidate));
                        self.invalid_streak = 0;
                        opened = true;
                        break;
                    }
                    Err(error) => {
                        last_error = Some(error);
                        self.cursor = (self.cursor + 1) % self.candidates.len();
                    }
                }
            }
            if !opened {
                self.candidates.clear();
                return match last_error {
                    Some(error) => PollReply::Error(error),
                    None => PollReply::NoDevice,
                };
            }
        }
        let Some((hid, candidate)) = self.device.as_ref() else {
            return PollReply::NoDevice;
        };
        let path = candidate.path.clone();
        let mut buffer = [0u8; 65];
        match hid.get_feature_report(&mut buffer) {
            Ok(read) => {
                let raw = buffer[..read.min(buffer.len())].to_vec();
                let entries = decode_color_report(&raw);
                if entries.is_some() {
                    if self.locked_path.as_deref() != Some(path.as_str()) {
                        self.locked_path = Some(path.clone());
                        if debug && self.shared.lock().is_ok() {
                            eprintln!(
                                "ak820-live: live colour table on {} usage_page=0x{:04x} usage=0x{:04x}",
                                path, candidate.usage_page, candidate.usage
                            );
                        }
                    }
                    self.invalid_streak = 0;
                } else {
                    self.invalid_streak += 1;
                    if self.locked_path.is_none()
                        && self.invalid_streak >= INVALID_REPORTS_BEFORE_ROTATE
                    {
                        self.device = None;
                        self.advance_candidate();
                    }
                }
                PollReply::Report { raw, entries }
            }
            Err(error) => {
                let message = format!("{path}: {error}");
                self.device = None;
                if self.locked_path.is_some() {
                    // A single failed read may be a transient unplug or USB
                    // error; retry the same collection on the next poll.
                    self.locked_path = None;
                }
                self.advance_candidate();
                PollReply::Error(message)
            }
        }
    }

    fn release(&mut self) {
        self.device = None;
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let hex = s.trim();
    if hex.is_empty() || !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// Number of keys with a mapped live colour entry (81 for the AK820 Pro).
pub const fn live_key_count() -> usize {
    COLOR_KEY_COUNT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_hex(s: &str) -> Vec<u8> {
        super::decode_hex(s).expect("valid hex")
    }

    struct CountingSource {
        calls: Arc<std::sync::atomic::AtomicU64>,
    }

    impl CountingSource {
        fn poll_impl(&mut self) -> PollReply {
            self.calls.fetch_add(1, Ordering::SeqCst);
            PollReply::Report {
                raw: vec![0u8; 65],
                entries: None,
            }
        }
    }

    #[test]
    fn linux_hidraw_64_byte_payload_marks_live_connected_with_raw_frame() {
        let frames: Vec<Vec<u8>> = STATIC_RED_REPLAY_FRAMES
            .iter()
            .map(|hex| decode_hex(hex))
            .collect();
        assert!(frames.iter().all(|f| f.len() == 64));
        let prefixes: Vec<String> = frames
            .iter()
            .map(|frame| {
                frame[..16]
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect()
            })
            .collect();
        let shared = shared();
        let pause = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        struct ScriptedSource {
            frames: Vec<Vec<u8>>,
            index: usize,
        }
        impl ColorSource for ScriptedSource {
            fn poll(&mut self) -> PollReply {
                let raw = self.frames[self.index % self.frames.len()].clone();
                self.index += 1;
                let entries = decode_color_report(&raw);
                PollReply::Report { raw, entries }
            }
        }
        let mut source = ScriptedSource { frames, index: 0 };
        let thread_shared = shared.clone();
        let thread_pause = pause.clone();
        let thread_active = active.clone();
        let thread_stop = stop.clone();
        let handle = thread::spawn(move || {
            poll_loop_with(
                &thread_shared,
                &thread_pause,
                &thread_active,
                &thread_stop,
                &mut source,
            );
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if shared.lock().unwrap().live_connected() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "64-byte reports never became live"
            );
            thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
        let state = shared.lock().unwrap();
        assert!(state.connected);
        assert!(state.ready);
        assert!(state.frames >= 9);
        assert_eq!(state.raw_len, 64);
        // Raw Linux hidraw payload bytes, first 16 bytes hex of the last block.
        assert!(prefixes.contains(&state.raw_hex16()));
        let keys = state.key_colors();
        assert_eq!(keys.len(), 81);
        assert!(keys.values().all(|rgb| *rgb == [0xa8, 0, 0]));
    }

    #[test]
    fn live_probe_prefers_vendor_collections_and_dedupes_paths() {
        let iface = |path: &str, page: u16, usage: u16, interface: i32| device::Interface {
            path: std::ffi::CString::new(path).expect("path"),
            vendor_id: 0x0c45,
            product_id: 0x8009,
            product: Some("AK820".to_owned()),
            usage_page: page,
            usage,
            interface,
        };
        let interfaces = vec![
            iface("/dev/hidraw4", 0x0001, 0x0006, 0),
            iface("/dev/hidraw7", 0x0000, 0x0001, 1),
            iface("/dev/hidraw7", 0xffff, 0x0001, 1),
            iface("/dev/hidraw8", 0xff68, 0x0001, 2),
            iface("/dev/hidraw9", 0xff13, 0x0001, 3),
        ];
        let observed: Vec<(String, u16)> = live_candidates(&interfaces)
            .into_iter()
            .map(|candidate| (candidate.path, candidate.usage_page))
            .collect();
        assert_eq!(
            observed,
            vec![
                ("/dev/hidraw7".to_owned(), 0xffff),
                ("/dev/hidraw8".to_owned(), 0xff68),
                ("/dev/hidraw9".to_owned(), 0xff13),
            ]
        );
        // Without vendor collections the boot interface is still a fallback.
        let fallback = live_candidates(&interfaces[..2]);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].path, "/dev/hidraw7");
    }

    impl ColorSource for CountingSource {
        fn poll(&mut self) -> PollReply {
            self.poll_impl()
        }
    }

    #[test]
    fn poller_issues_zero_hid_requests_while_inactive_and_resumes() {
        let shared = shared();
        let pause = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let mut source = CountingSource {
            calls: calls.clone(),
        };
        let thread_shared = shared.clone();
        let thread_pause = pause.clone();
        let thread_active = active.clone();
        let thread_stop = stop.clone();
        let handle = thread::spawn(move || {
            poll_loop_with(
                &thread_shared,
                &thread_pause,
                &thread_active,
                &thread_stop,
                &mut source,
            );
        });

        thread::sleep(Duration::from_millis(120));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(shared.lock().unwrap().requests, 0);

        active.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(150));
        let running = calls.load(Ordering::SeqCst);
        assert!(running > 0, "poller did not resume when active");
        assert_eq!(shared.lock().unwrap().requests, running);

        active.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(90));
        let stopped = calls.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            stopped,
            "poller kept issuing GET_FEATURE while inactive"
        );
        assert_eq!(shared.lock().unwrap().requests, stopped);

        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
    }

    #[test]
    fn state_merges_a_full_nine_block_cycle() {
        let mut state = LiveRgbState::default();
        let now = Instant::now();
        // Feed nine synthetic blocks with distinct colours for all 144 indices.
        for block in 0..9u8 {
            let mut entries = Vec::new();
            for i in 0..16u8 {
                let index = block * 16 + i;
                entries.push((index, [index, block, i]));
            }
            assert!(state.apply_entries(&entries, now));
            assert!(!state.ready || block == 8);
        }
        assert_eq!(state.frames, 9);
        assert_eq!(state.cycles, 1);
        assert!(state.ready);
        assert!(state.fresh(Duration::from_secs(1)));
        let keys = state.key_colors();
        assert_eq!(keys.len(), COLOR_KEY_COUNT);
        assert_eq!(keys.len(), 81);
        assert_eq!(keys["esc"], [0x01, 0, 1]);
        assert_eq!(keys["pagedown"], [0x79, 7, 9]);
        assert!(!keys.contains_key("prtsc"));
        assert!(!keys.contains_key("knob"));
        assert_eq!(state.lit_keys(), COLOR_KEY_COUNT);
    }

    #[test]
    fn state_ignores_invalid_block_and_expires() {
        let mut state = LiveRgbState::default();
        let now = Instant::now();
        assert!(!state.apply_entries(&[], now));
        assert!(!state.apply_entries(&[(0x00, [1, 2, 3])], now));
        // Valid single block marks frames but table is not ready yet.
        let entries: Vec<(u8, [u8; 3])> = (0..16u8).map(|i| (i, [255, 0, 0])).collect();
        assert!(state.apply_entries(&entries, now));
        assert_eq!(state.frames, 1);
        assert!(!state.ready);
        assert!(!state.fresh(Duration::from_secs(1)));
        assert!(!LiveRgbState::default().fresh(Duration::from_secs(1)));
    }

    #[test]
    fn raw_hex_preview_records_actual_wire_bytes() {
        let mut state = LiveRgbState::default();
        let first = decode_hex(STATIC_RED_REPLAY_FRAMES[0]);
        state.record_raw(&first);
        assert_eq!(state.raw_len, 64);
        assert_eq!(state.raw_hex16(), "0000000001a8000002a8000003a80000");
        let second = decode_hex(STATIC_RED_REPLAY_FRAMES[1]);
        state.record_raw(&second);
        assert_eq!(state.raw_len, 64);
        assert_eq!(state.raw_hex16(), "10000000110000001200000013a80000");
    }

    #[test]
    fn decoder_matches_state_update_from_report_sample() {
        let block = decode_hex(
            "00100000001100000012000000133c193b147dbcbc15a86246166f2d5b17300000183f797c19a800001a7496751b6ca3a31c274f131d5f49281e1a4e411f0c4e13",
        );
        let entries = decode_color_report(&block).unwrap();
        let mut state = LiveRgbState::default();
        assert!(state.apply_entries(&entries, Instant::now()));
        assert_eq!(state.colors[0x13], [60, 25, 59]);
        assert_eq!(state.colors[0x17], [48, 0, 0]);
        assert_eq!(state.frames, 1);
    }

    #[test]
    fn real_static_red_capture_cycle_maps_rgb_to_the_right_keys() {
        // Complete nine-block GET_FEATURE cycle from /home/atom/Imports
        // (ak820_final_bundle / ak820_device_to_host_frames.txt,
        // 2026-12-25 01:57:58.745–01:57:58.791) while the vendor app had
        // static single colour #FF0000 applied. Raw report is 65 bytes:
        // 00 report ID + sixteen [index, R, G, B] records per block.
        let frames = [
            "000000000001a8000002a8000003a8000004a8000005a8000006a8000007a8000008a8000009a800000aa800000ba800000ca800000da800000e0000000f000000",
            "0010000000110000001200000013a8000014a8000015a8000016a8000017a8000018a8000019a800001aa800001ba800001ca800001da800001ea800001fa80000",
            "00200000002100000022000000230000002400000025a8000026a8000027a8000028a8000029a800002aa800002ba800002ca800002da800002ea800002fa80000",
            "0030a8000031a80000320000003300000034000000350000003600000037a8000038a8000039a800003aa800003ba800003ca800003da800003ea800003fa80000",
            "0040a8000041a8000042a8000043a80000440000004500000046000000470000004800000049a800004aa800004ba800004ca800004da800004ea800004fa80000",
            "0050a8000051a8000052a8000053a8000054a8000055a80000560000005700000058000000590000005a0000005ba800005ca800005da800005ea800005fa80000",
            "0060a800006100000062a8000063a8000064a8000065a8000066a8000067a8000068000000690000006a0000006b0000006c0000006d0000006e0000006f000000",
            "00700000007100000072000000730000007400000075a8000076a8000077a800007800000079a800007a0000007b0000007c0000007d0000007e0000007f000000",
            "00800000008100000082000000830000008400000085000000860000008700000088000000890000008a0000008b0000008c0000008d0000008e0000008f000000",
        ];
        let mut state = LiveRgbState::default();
        let now = Instant::now();
        for hex in frames {
            let report = decode_hex(hex);
            assert_eq!(report.len(), 65);
            let entries = decode_color_report(&report).expect("valid captured block");
            assert!(state.apply_entries(&entries, now));
        }
        assert!(state.ready);
        assert_eq!(state.cycles, 1);
        let keys = state.key_colors();
        assert_eq!(keys.len(), 81);
        for key in [
            "esc", "f12", "del", "a", "space", "up", "right", "pageup", "home",
        ] {
            assert_eq!(keys[key], [0xa8, 0, 0], "wrong colour for {key}");
        }
        assert!(keys.values().all(|rgb| *rgb == [0xa8, 0, 0]));
        assert!(!keys.contains_key("prtsc"));
        assert!(!keys.contains_key("knob"));
        assert_eq!(state.lit_keys(), 81);
    }

    #[test]
    fn real_capture_extra_0x6e_address_is_decoded_but_not_a_key() {
        // Block 0x60 at 02:08:55.156 (glittering mode) has a non-zero value at
        // 0x6E (74, 102, 89). 0x6E is not in the vendor 81-key layout, so it
        // must decode normally but never be painted onto a GUI key.
        let report = decode_hex(
            "006090c5ac610000006202020163160900646a5000655319bb6644623b670078ef68000000690000006a0000006b0000006c0000006d0000006e4a66596f000000",
        );
        let entries = decode_color_report(&report).unwrap();
        assert!(entries.contains(&(0x6e, [0x4a, 0x66, 0x59])));
        let mut state = LiveRgbState::default();
        assert!(state.apply_entries(&entries, Instant::now()));
        let keys = state.key_colors();
        assert_eq!(keys.len(), 81);
        assert_eq!(keys.get("fn"), Some(&[0x90, 0xc5, 0xac]));
        assert_eq!(keys.get("left"), Some(&[22, 9, 0]));
        assert_eq!(keys.get("right"), Some(&[0x44, 0x62, 0x3b]));
        assert!(!keys.contains_key("prtsc"));
        assert!(!keys.contains_key("knob"));
    }
}
