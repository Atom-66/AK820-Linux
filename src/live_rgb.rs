//! Background Device -> Host colour synchronization.
//!
//! Reading the live per-key LED colours is a vendor transaction on the
//! control HID collection (`usage_page 0xFF13`), not a passive `GET_FEATURE`.
//! The poller sends `SET_FEATURE` command `04 F5` with `payload[8] = 0x09`
//! (nine blocks), drains the command echo/ACK with `GET_FEATURE`, reads nine
//! 65-byte blocks (`0x00` report ID + 16 × `[index, R, G, B]`) covering the
//! full `0x00..=0x8F` table, and closes with `SET_FEATURE` `04 02`
//! (commit/save) plus its ACK before starting the next `04 F5` cycle. 81 of
//! those indices are the physical key LEDs from the vendor `rgb-keyboard.xml`
//! (`protocol::gui_key_light_index`); the extra live address `0x6E` is not a
//! key and is ignored. A passive `GET_FEATURE` (no preceding `04 F5`) returns
//! only the last echo or all-zero bytes.
//!
//! The poller keeps the UI non-blocking: a daemon thread runs the query
//! transaction, merges blocks into a shared table and stores a timestamp.
//! When the device is absent the GUI marks simulated effect palettes as
//! `OFFLINE FALLBACK`; while a keyboard is connected only real queried
//! colours are shown.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::device;
use crate::model;
use crate::protocol::{
    decode_color_report_fixed, gui_key_light_index, wire, CMD_CLASS, COLOR_BLOCK_ENTRIES,
    COLOR_KEY_COUNT, COLOR_TABLE_ENTRIES, OP_COMMIT, OP_READ_COLORS, PAYLOAD_LEN, WIRE_LEN,
};

/// Delay between consecutive `GET_FEATURE` reads while collecting the nine
/// colour blocks (captured vendor bursts are ~5–6 ms apart). With the ACK
/// reads and `04 02` commit, one full refresh takes roughly 100–160 ms
/// (~6–8 Hz), matching the captured vendor live preview.
pub const POLL_INTERVAL_MS: u64 = 8;
/// Pause after sending `04 F5` before reading its echo/ACK (captured ~6 ms).
const QUERY_ACK_DELAY_MS: u64 = 5;
/// Pause before sending the closing `04 02` commit (captured ~37 ms).
const SAVE_DELAY_MS: u64 = 30;
/// Worst-case settle wait before a GUI write once `pause` is raised, so a
/// poller cycle stops cleanly before the control HID interface is opened.
pub const PAUSE_SETTLE_MS: u64 = SAVE_DELAY_MS + QUERY_ACK_DELAY_MS + POLL_INTERVAL_MS + 5;
/// Extra wait after a completed GUI write (while the HID lock is still held
/// and the poller paused) so the controller finishes the save/ACK before live
/// polling resumes.
pub const POST_WRITE_SETTLE_MS: u64 = 50;
/// Non-block responses (short echo, ACK) tolerated before the first block.
const MAX_DRAIN_READS: u8 = 6;
/// Number of 64-byte colour blocks returned by `04 F5` (`payload[8] = 9`).
const LIVE_BLOCKS: u8 = 9;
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
        preview_hex16(self.raw_preview, self.raw_len)
    }

    /// Current live colours mapped to GUI key ids (81 key LEDs).
    pub fn key_colors(&self) -> BTreeMap<String, [u8; 3]> {
        let mut out = BTreeMap::new();
        for key in model::key_ids() {
            if let Some(index) = gui_key_light_index(key) {
                out.insert((*key).to_owned(), self.colors[index as usize]);
            }
        }
        out
    }

    /// Number of physical keys with a non-black colour in the current table.
    pub fn lit_keys(&self) -> usize {
        model::key_ids()
            .iter()
            .filter_map(|key| gui_key_light_index(key))
            .filter(|index| self.colors[*index as usize] != [0, 0, 0])
            .count()
    }

    /// Copies only what the GUI needs from the shared state (one short lock,
    /// no per-key map allocation).
    pub fn summary(&self) -> LiveSummary {
        LiveSummary {
            connected: self.connected,
            ready: self.ready,
            frames: self.frames,
            cycles: self.cycles,
            requests: self.requests,
            transport: self.transport,
            error: self.error.clone(),
            has_device_path: self.device_path.is_some(),
            lit_keys: self.lit_keys(),
            raw_preview: self.raw_preview,
            raw_len: self.raw_len,
            last_update: self.last_update,
        }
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

/// Callback used to wake the GUI when the poller stores new state.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Lightweight, allocation-free snapshot of the live state for GUI frames.
#[derive(Debug, Clone, Default)]
pub struct LiveSummary {
    pub connected: bool,
    pub ready: bool,
    pub frames: u64,
    pub cycles: u64,
    pub requests: u64,
    pub transport: LiveTransport,
    pub error: Option<String>,
    pub has_device_path: bool,
    pub lit_keys: usize,
    pub raw_preview: Option<[u8; 16]>,
    pub raw_len: usize,
    pub last_update: Option<Instant>,
}

impl LiveSummary {
    pub fn fresh(&self, max_age: Duration) -> bool {
        self.connected
            && self.ready
            && self
                .last_update
                .map(|at| at.elapsed() <= max_age)
                .unwrap_or(false)
    }

    pub fn live_connected(&self) -> bool {
        self.fresh(Duration::from_millis(LIVE_FRESH_MS))
    }

    pub fn raw_hex16(&self) -> String {
        preview_hex16(self.raw_preview, self.raw_len)
    }
}

fn preview_hex16(preview: Option<[u8; 16]>, raw_len: usize) -> String {
    match preview {
        Some(bytes) => {
            let len = raw_len.min(bytes.len());
            bytes[..len]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        }
        None => "none".to_owned(),
    }
}

pub fn shared() -> SharedLive {
    Arc::new(Mutex::new(LiveRgbState::default()))
}

/// Idle wait while polling is fully disabled (window hidden/minimized or a
/// non-RGB tab is open). The thread keeps sleeping without touching HID.
const IDLE_INTERVAL_MS: u64 = 50;
/// Minimum spacing between throttled GUI wake-ups for repeated non-final
/// reports (final block-cycle / connection transitions wake immediately).
const WAKE_THROTTLE_MS: u64 = 90;

/// One `GET_FEATURE` poll step. `Report` means a real request was issued and
/// the device answered with `raw` bytes (decoded into fixed entries when it is
/// a colour block). `NoDevice` means the poller stayed completely off the wire.
pub enum PollReply {
    Report {
        raw: [u8; WIRE_LEN],
        raw_len: u8,
        entries: Option<[(u8, [u8; 3]); COLOR_BLOCK_ENTRIES]>,
    },
    NoDevice,
    Error(String),
}

trait ColorSource {
    fn poll(&mut self) -> PollReply;
    fn release(&mut self) {}
    /// True while a multi-step HID transaction (e.g. the `04 F5` query cycle)
    /// must finish before the poller can honour a pause request.
    fn busy(&self) -> bool {
        false
    }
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
    wake: Option<Wake>,
) {
    let replay = std::env::var_os("AK820_LIVE_REPLAY").is_some();
    if replay {
        if let Ok(mut state) = shared.lock() {
            state.transport = LiveTransport::Replay;
        }
        let mut source = ReplaySource::from_env();
        thread::Builder::new()
            .name("ak820-live-rgb-replay".to_owned())
            .spawn(move || {
                poll_loop_with_wake(
                    &shared,
                    &pause,
                    &active,
                    &stop,
                    &mut source,
                    wake.as_deref(),
                )
            })
            .ok();
        return;
    }
    let mut source = HidSource::new(shared.clone());
    thread::Builder::new()
        .name("ak820-live-rgb".to_owned())
        .spawn(move || {
            poll_loop_with_wake(
                &shared,
                &pause,
                &active,
                &stop,
                &mut source,
                wake.as_deref(),
            )
        })
        .ok();
}

fn notify_wake(
    wake: Option<&(dyn Fn() + Send + Sync)>,
    last: &mut Option<Instant>,
    force: bool,
    allow_throttled: bool,
) {
    let Some(wake) = wake else { return };
    let now = Instant::now();
    if !force {
        if !allow_throttled {
            return;
        }
        if last.is_some_and(|at| now.duration_since(at) < Duration::from_millis(WAKE_THROTTLE_MS)) {
            return;
        }
    }
    *last = Some(now);
    wake();
}

#[cfg(test)]
fn poll_loop_with<S: ColorSource>(
    shared: &SharedLive,
    pause: &AtomicBool,
    active: &AtomicBool,
    stop: &AtomicBool,
    source: &mut S,
) {
    poll_loop_with_wake(shared, pause, active, stop, source, None);
}

fn poll_loop_with_wake<S: ColorSource>(
    shared: &SharedLive,
    pause: &AtomicBool,
    active: &AtomicBool,
    stop: &AtomicBool,
    source: &mut S,
    wake: Option<&(dyn Fn() + Send + Sync)>,
) {
    let mut was_active = false;
    let debug = std::env::var_os("AK820_LIVE_DEBUG").is_some();
    let mut logged_valid = 0u32;
    let mut logged_invalid = 0u32;
    let mut last_wake: Option<Instant> = None;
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
        if pause.load(Ordering::Relaxed) && !source.busy() {
            source.release();
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        if !active.load(Ordering::Relaxed) {
            continue;
        }
        match source.poll() {
            PollReply::Report {
                raw,
                raw_len,
                entries,
            } => {
                let valid = entries.is_some();
                let mut force_wake = false;
                let mut allow_throttled = false;
                if let Ok(mut state) = shared.lock() {
                    let before = (
                        state.cycles,
                        state.ready,
                        state.connected,
                        state.error.is_some(),
                    );
                    state.requests += 1;
                    state.record_raw(&raw[..raw_len as usize]);
                    if let Some(entries) = entries {
                        state.apply_entries(&entries, Instant::now());
                    }
                    force_wake = before
                        != (
                            state.cycles,
                            state.ready,
                            state.connected,
                            state.error.is_some(),
                        );
                    // While waiting for the first fresh live table, update the
                    // waiting/diagnostic raw preview at a throttled rate. Once
                    // live data is fresh, only new completed cycles wake the UI.
                    allow_throttled = !state.live_connected();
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
                notify_wake(wake, &mut last_wake, force_wake, allow_throttled);
                thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            PollReply::NoDevice => {
                let mut changed = false;
                if let Ok(mut state) = shared.lock() {
                    changed =
                        state.connected || state.cycle_mask != 0 || state.device_path.is_some();
                    state.connected = false;
                    state.cycle_mask = 0;
                    state.device_path = None;
                }
                notify_wake(wake, &mut last_wake, changed, false);
                thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
            }
            PollReply::Error(error) => {
                let mut changed = false;
                if let Ok(mut state) = shared.lock() {
                    changed = state.connected
                        || state.cycle_mask != 0
                        || state.error.as_deref() != Some(error.as_str());
                    state.connected = false;
                    state.cycle_mask = 0;
                    state.error = Some(error);
                }
                notify_wake(wake, &mut last_wake, changed, false);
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
        let frame = &self.frames[self.index % self.frames.len()];
        let len = frame.len().min(WIRE_LEN);
        let mut raw = [0u8; WIRE_LEN];
        raw[..len].copy_from_slice(&frame[..len]);
        self.index = self.index.wrapping_add(1);
        let entries = decode_color_report_fixed(&raw[..len]);
        PollReply::Report {
            raw,
            raw_len: len as u8,
            entries,
        }
    }
}

/// `SET_FEATURE` report that starts a live per-key colour read: `04 F5` with
/// `payload[8] = 9` (nine 64-byte data blocks follow the ACK).
fn live_query_wire() -> [u8; WIRE_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = CMD_CLASS;
    payload[1] = OP_READ_COLORS;
    payload[8] = LIVE_BLOCKS;
    wire(&payload)
}

/// `SET_FEATURE` report that commits/ends the `04 F5` read transaction
/// (`04 02`), matching the captured vendor sequence.
fn live_save_wire() -> [u8; WIRE_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = CMD_CLASS;
    payload[1] = OP_COMMIT;
    wire(&payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueryPhase {
    Idle,
    Reading { drains: u8, blocks: u8 },
    Saving,
}

fn next_query_phase(phase: QueryPhase, valid_block: bool) -> QueryPhase {
    match phase {
        QueryPhase::Reading { drains, blocks } if valid_block => {
            let blocks = blocks + 1;
            if blocks >= LIVE_BLOCKS {
                QueryPhase::Saving
            } else {
                QueryPhase::Reading { drains, blocks }
            }
        }
        QueryPhase::Reading { drains, blocks } if blocks == 0 && drains < MAX_DRAIN_READS => {
            QueryPhase::Reading {
                drains: drains + 1,
                blocks: 0,
            }
        }
        QueryPhase::Reading { .. } => QueryPhase::Idle,
        other => other,
    }
}

struct HidSource {
    shared: SharedLive,
    device: Option<HidDevice>,
    path: Option<String>,
    phase: QueryPhase,
    /// Exclusive HID transaction lock held for the whole `04 F5` query cycle
    /// (query write → ACK drain → 9 blocks → `04 02` commit/ACK), never
    /// released between individual steps. This guarantees a GUI/CLI writer
    /// never starts while the controller is mid-query.
    cycle_lock: Option<crate::hidlock::HidLock>,
    debug: bool,
}

impl HidSource {
    fn new(shared: SharedLive) -> Self {
        Self {
            shared,
            device: None,
            path: None,
            phase: QueryPhase::Idle,
            cycle_lock: None,
            debug: std::env::var_os("AK820_LIVE_DEBUG").is_some(),
        }
    }

    fn ensure_cycle_lock(&mut self) -> bool {
        if self.cycle_lock.is_some() {
            return true;
        }
        match crate::hidlock::HidLock::try_acquire() {
            Ok(Some(lock)) => {
                self.cycle_lock = Some(lock);
                true
            }
            Ok(None) | Err(_) => {
                self.release();
                false
            }
        }
    }
}

fn open_control() -> Result<Option<(HidDevice, String)>, String> {
    // `HidApi::new()` already performs one device enumeration; calling
    // `refresh_devices()` here again doubled the udev scan cost on every
    // 500 ms no-device retry while the live preview tab was open.
    let api = device::api()?;
    let interfaces = device::find_interfaces(&api);
    let Some(interface) = device::select_control(&interfaces) else {
        return Ok(None);
    };
    let path = interface.path_display();
    let control = device::open_interface(&api, interface)?;
    Ok(Some((control, path)))
}

impl ColorSource for HidSource {
    fn poll(&mut self) -> PollReply {
        let debug = self.debug;
        // The lock is held for the complete query cycle, not re-taken per
        // step: a GUI/CLI writer waits for the cycle to finish, so the
        // controller is never left mid-`04 F5` when lighting frames start.
        if !self.ensure_cycle_lock() {
            return PollReply::NoDevice;
        }
        if self.device.is_none() {
            match open_control() {
                Ok(Some((device, path))) => {
                    if debug {
                        eprintln!("ak820-live: opened control interface {path}");
                    }
                    if let Ok(mut state) = self.shared.lock() {
                        state.device_path = Some(path.clone());
                        state.error = None;
                    }
                    self.device = Some(device);
                    self.path = Some(path);
                    self.phase = QueryPhase::Idle;
                }
                Ok(None) => {
                    self.release();
                    return PollReply::NoDevice;
                }
                Err(error) => {
                    self.release();
                    return PollReply::Error(error);
                }
            }
        }
        let mut buffer = [0u8; WIRE_LEN];

        match self.phase {
            QueryPhase::Idle => {
                // A passive GET_FEATURE returns echoes/zeros; the live table
                // is only produced after the vendor `04 F5` read command.
                let write = self
                    .device
                    .as_ref()
                    .map(|device| device.send_feature_report(&live_query_wire()));
                if let Some(Err(error)) = write {
                    let message = format!(
                        "{}: {error} (04 F5 live colour query)",
                        self.path.as_deref().unwrap_or("-")
                    );
                    self.release();
                    return PollReply::Error(message);
                }
                if debug {
                    eprintln!(
                        "ak820-live: sent 04 F5 (9 blocks) on {}",
                        self.path.as_deref().unwrap_or("-")
                    );
                }
                self.phase = QueryPhase::Reading {
                    drains: 0,
                    blocks: 0,
                };
                thread::sleep(Duration::from_millis(QUERY_ACK_DELAY_MS));
            }
            QueryPhase::Saving => {
                thread::sleep(Duration::from_millis(SAVE_DELAY_MS));
                let write = self
                    .device
                    .as_ref()
                    .map(|device| device.send_feature_report(&live_save_wire()));
                if let Some(Err(error)) = write {
                    let message = format!(
                        "{}: {error} (04 02 commit)",
                        self.path.as_deref().unwrap_or("-")
                    );
                    self.release();
                    return PollReply::Error(message);
                }
                self.phase = QueryPhase::Idle;
                thread::sleep(Duration::from_millis(QUERY_ACK_DELAY_MS));
                let reply = match self
                    .device
                    .as_ref()
                    .map(|device| device.get_feature_report(&mut buffer))
                {
                    Some(Ok(read)) => {
                        let len = read.min(WIRE_LEN);
                        if debug {
                            eprintln!(
                                "ak820-live: 04 02 ACK raw16={}",
                                hex_preview(&buffer[..len])
                            );
                        }
                        PollReply::Report {
                            raw: buffer,
                            raw_len: len as u8,
                            entries: None,
                        }
                    }
                    Some(Err(error)) => {
                        let message = format!("{}: {error}", self.path.as_deref().unwrap_or("-"));
                        self.release();
                        PollReply::Error(message)
                    }
                    None => {
                        self.release();
                        PollReply::NoDevice
                    }
                };
                // The commit and its ACK are complete: release the HID lock.
                self.cycle_lock = None;
                return reply;
            }
            QueryPhase::Reading { .. } => {}
        }

        let read = self
            .device
            .as_ref()
            .map(|device| device.get_feature_report(&mut buffer));
        match read {
            Some(Ok(read)) => {
                let len = read.min(WIRE_LEN);
                let entries = decode_color_report_fixed(&buffer[..len]);
                if let QueryPhase::Reading { .. } = self.phase {
                    self.phase = next_query_phase(self.phase, entries.is_some());
                    if matches!(self.phase, QueryPhase::Idle) {
                        self.cycle_lock = None;
                    }
                }
                PollReply::Report {
                    raw: buffer,
                    raw_len: len as u8,
                    entries,
                }
            }
            Some(Err(error)) => {
                let message = format!("{}: {error}", self.path.as_deref().unwrap_or("-"));
                self.release();
                PollReply::Error(message)
            }
            None => {
                self.release();
                PollReply::NoDevice
            }
        }
    }

    fn release(&mut self) {
        self.device = None;
        self.path = None;
        self.phase = QueryPhase::Idle;
        self.cycle_lock = None;
    }

    fn busy(&self) -> bool {
        self.cycle_lock.is_some() || !matches!(self.phase, QueryPhase::Idle)
    }
}

fn hex_preview(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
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
    use crate::protocol::decode_color_report;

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
                raw: [0u8; WIRE_LEN],
                raw_len: WIRE_LEN as u8,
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
                let frame = &self.frames[self.index % self.frames.len()];
                let len = frame.len().min(WIRE_LEN);
                let mut raw = [0u8; WIRE_LEN];
                raw[..len].copy_from_slice(&frame[..len]);
                self.index += 1;
                let entries = decode_color_report_fixed(&raw[..len]);
                PollReply::Report {
                    raw,
                    raw_len: len as u8,
                    entries,
                }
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
    fn live_query_and_save_report_frames_match_capture() {
        let query = live_query_wire();
        assert_eq!(query.len(), WIRE_LEN);
        assert_eq!(
            &query[..10],
            &[0x00, 0x04, 0xf5, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09]
        );
        assert!(query[10..].iter().all(|byte| *byte == 0));
        let save = live_save_wire();
        assert_eq!(
            &save[..10],
            &[0x00, 0x04, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
        assert!(save[10..].iter().all(|byte| *byte == 0));

        // The captured 9-byte echo and 65-byte ACK are not colour blocks.
        let short_echo = decode_hex("0004f5000000000000");
        assert!(decode_color_report(&short_echo).is_none());
        let ack = decode_hex(
            "0004f50001000000000900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        );
        assert_eq!(ack.len(), 65);
        assert!(decode_color_report(&ack).is_none());
    }

    #[test]
    fn live_query_phase_skips_acks_collects_nine_blocks_then_saves() {
        let mut phase = QueryPhase::Reading {
            drains: 0,
            blocks: 0,
        };
        // Short echo + 65-byte ACK are drained without counting blocks.
        phase = next_query_phase(phase, false);
        phase = next_query_phase(phase, false);
        assert_eq!(
            phase,
            QueryPhase::Reading {
                drains: 2,
                blocks: 0
            }
        );
        for block in 0..LIVE_BLOCKS {
            phase = next_query_phase(phase, true);
            if block + 1 < LIVE_BLOCKS {
                assert_eq!(
                    phase,
                    QueryPhase::Reading {
                        drains: 2,
                        blocks: block + 1
                    }
                );
            }
        }
        assert_eq!(phase, QueryPhase::Saving);
        // Too many non-block replies before the first block abort to Idle.
        let mut flooding = QueryPhase::Reading {
            drains: 0,
            blocks: 0,
        };
        for _ in 0..MAX_DRAIN_READS {
            flooding = next_query_phase(flooding, false);
        }
        assert_eq!(
            flooding,
            QueryPhase::Reading {
                drains: 6,
                blocks: 0
            }
        );
        assert_eq!(next_query_phase(flooding, false), QueryPhase::Idle);
        // Malformed reply in the middle of the block stream restarts.
        assert_eq!(
            next_query_phase(
                QueryPhase::Reading {
                    drains: 0,
                    blocks: 4
                },
                false
            ),
            QueryPhase::Idle
        );
    }

    impl ColorSource for CountingSource {
        fn poll(&mut self) -> PollReply {
            self.poll_impl()
        }
    }

    #[test]
    fn poller_wakes_gui_only_while_active_on_new_cycles() {
        use std::sync::atomic::AtomicU64;

        struct RedSource {
            index: usize,
            frames: Vec<Vec<u8>>,
        }
        impl ColorSource for RedSource {
            fn poll(&mut self) -> PollReply {
                let frame = &self.frames[self.index % self.frames.len()];
                let len = frame.len().min(WIRE_LEN);
                let mut raw = [0u8; WIRE_LEN];
                raw[..len].copy_from_slice(&frame[..len]);
                self.index += 1;
                let entries = decode_color_report_fixed(&raw[..len]);
                PollReply::Report {
                    raw,
                    raw_len: len as u8,
                    entries,
                }
            }
        }

        let shared = shared();
        let pause = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let wake_calls = Arc::new(AtomicU64::new(0));
        let wake_calls_thread = wake_calls.clone();
        let wake: Wake = Arc::new(move || {
            wake_calls_thread.fetch_add(1, Ordering::SeqCst);
        });
        let mut source = RedSource {
            index: 0,
            frames: STATIC_RED_REPLAY_FRAMES
                .iter()
                .map(|hex| decode_hex(hex))
                .collect(),
        };
        let thread_shared = shared.clone();
        let thread_pause = pause.clone();
        let thread_active = active.clone();
        let thread_stop = stop.clone();
        let handle = thread::spawn(move || {
            poll_loop_with_wake(
                &thread_shared,
                &thread_pause,
                &thread_active,
                &thread_stop,
                &mut source,
                Some(wake.as_ref()),
            );
        });

        thread::sleep(Duration::from_millis(120));
        assert_eq!(wake_calls.load(Ordering::SeqCst), 0);
        active.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(260));
        assert!(
            wake_calls.load(Ordering::SeqCst) > 0,
            "poller did not wake the GUI when new colour cycles arrived"
        );
        active.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(100));
        let settled = wake_calls.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(180));
        assert_eq!(
            wake_calls.load(Ordering::SeqCst),
            settled,
            "poller kept waking the GUI while hidden/inactive"
        );

        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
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
    fn poller_finishes_inflight_busy_cycle_before_honouring_pause() {
        struct BusySource {
            calls: Arc<std::sync::atomic::AtomicU64>,
            released: Arc<std::sync::atomic::AtomicU64>,
            busy: Arc<AtomicBool>,
        }
        impl ColorSource for BusySource {
            fn poll(&mut self) -> PollReply {
                self.calls.fetch_add(1, Ordering::SeqCst);
                PollReply::Report {
                    raw: [0u8; WIRE_LEN],
                    raw_len: WIRE_LEN as u8,
                    entries: None,
                }
            }
            fn release(&mut self) {
                self.released.fetch_add(1, Ordering::SeqCst);
            }
            fn busy(&self) -> bool {
                self.busy.load(Ordering::SeqCst)
            }
        }
        let shared = shared();
        let pause = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let released = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let busy = Arc::new(AtomicBool::new(true));
        let mut source = BusySource {
            calls: calls.clone(),
            released: released.clone(),
            busy: busy.clone(),
        };
        let t_shared = shared.clone();
        let t_pause = pause.clone();
        let t_active = active.clone();
        let t_stop = stop.clone();
        let handle = thread::spawn(move || {
            poll_loop_with(&t_shared, &t_pause, &t_active, &t_stop, &mut source)
        });
        while calls.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        pause.store(true, Ordering::SeqCst);
        let before = calls.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(60));
        let during = calls.load(Ordering::SeqCst);
        assert!(
            during > before,
            "poller abandoned an in-flight cycle at pause (calls stayed {before})"
        );
        busy.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(60));
        let settled = calls.load(Ordering::SeqCst);
        assert!(
            released.load(Ordering::SeqCst) > 0,
            "busy source never released"
        );
        thread::sleep(Duration::from_millis(80));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            settled,
            "poller started a new cycle while paused"
        );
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
