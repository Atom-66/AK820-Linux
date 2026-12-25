//! Background Device -> Host colour synchronization.
//!
//! The vendor application polls the control HID collection with
//! `GET_FEATURE` (`DeviceIoControl 0xB0192`) using an all-zero 65-byte buffer.
//! The keyboard answers with nine cyclically rotating 16-entry colour blocks
//! (`0x00` + 16 × `[index, R, G, B]`, report ID `0x00`) covering the full
//! `0x00..=0x8F` table at roughly 6 complete cycles per second. 82 of those
//! indices belong to physical LED keys; `protocol::gui_key_light_index`
//! (including `prtsc = 0x6e`) maps them to GUI key ids.
//!
//! The poller keeps the UI non-blocking: a daemon thread reads blocks, merges
//! them into a shared table and stores a timestamp. When the device is absent
//! (or the app runs with `--dry-run`) the GUI falls back to the calibrated
//! effect palettes.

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
/// Full-table block mask: nine 16-entry blocks (`0x00` .. `0x80`).
const ALL_BLOCKS: u16 = 0x01ff;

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

    /// Current live colours mapped to GUI key ids (82 keys with LEDs).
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

/// One `GET_FEATURE` poll step. `Entries`/`Invalid`/`Error` mean a request was
/// actually issued; `NoDevice` means the poller stayed completely off the wire.
pub enum PollReply {
    Entries(Vec<(u8, [u8; 3])>),
    Invalid,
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
pub fn spawn(
    shared: SharedLive,
    pause: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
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
            PollReply::Entries(entries) => {
                if let Ok(mut state) = shared.lock() {
                    state.requests += 1;
                    state.apply_entries(&entries, Instant::now());
                }
                thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            PollReply::Invalid => {
                if let Ok(mut state) = shared.lock() {
                    state.requests += 1;
                }
                thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            PollReply::NoDevice => {
                if let Ok(mut state) = shared.lock() {
                    state.connected = false;
                    state.cycle_mask = 0;
                }
                thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
            }
            PollReply::Error(error) => {
                if let Ok(mut state) = shared.lock() {
                    state.requests += 1;
                    state.connected = false;
                    state.cycle_mask = 0;
                    state.error = Some(error);
                }
                thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
            }
        }
    }
}

struct HidSource {
    shared: SharedLive,
    device: Option<(HidDevice, String)>,
}

impl HidSource {
    fn new(shared: SharedLive) -> Self {
        Self {
            shared,
            device: None,
        }
    }
}

impl ColorSource for HidSource {
    fn poll(&mut self) -> PollReply {
        if self.device.is_none() {
            let Some((device, path)) = try_open() else {
                return PollReply::NoDevice;
            };
            if let Ok(mut state) = self.shared.lock() {
                state.device_path = Some(path.clone());
            }
            self.device = Some((device, path));
        }
        let Some((hid, path)) = &self.device else {
            return PollReply::NoDevice;
        };
        let mut buffer = [0u8; 65];
        match hid.get_feature_report(&mut buffer) {
            Ok(read) => {
                let report = &buffer[..read.min(buffer.len())];
                match decode_color_report(report) {
                    Some(entries) => PollReply::Entries(entries),
                    None => PollReply::Invalid,
                }
            }
            Err(error) => {
                let message = format!("{path}: {error}");
                self.device = None;
                PollReply::Error(message)
            }
        }
    }

    fn release(&mut self) {
        self.device = None;
    }
}

fn try_open() -> Option<(HidDevice, String)> {
    let mut api = device::api().ok()?;
    let _ = api.refresh_devices();
    let interfaces = device::find_interfaces(&api);
    let interface = device::select_control(&interfaces)?;
    let path = interface.path_display();
    let control = device::open_interface(&api, interface).ok()?;
    Some((control, path))
}

/// Number of keys with a mapped live colour entry (82 for the AK820 Pro).
pub const fn live_key_count() -> usize {
    COLOR_KEY_COUNT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    struct CountingSource {
        calls: Arc<std::sync::atomic::AtomicU64>,
    }

    impl CountingSource {
        fn poll_impl(&mut self) -> PollReply {
            self.calls.fetch_add(1, Ordering::SeqCst);
            PollReply::Invalid
        }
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
        assert_eq!(keys["esc"], [0x01, 0, 1]);
        assert_eq!(keys["prtsc"], [0x6e, 6, 14]);
        assert_eq!(keys["pagedown"], [0x79, 7, 9]);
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
}
