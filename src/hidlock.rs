//! Advisory locks that serialize HID access between `ak820-sync.service`
//! (`ak820ctl apply`) and the GUI / other `ak820ctl` commands.
//!
//! Two lock files live in the user's runtime directory (`$XDG_RUNTIME_DIR`,
//! override with `AK820_LOCK_DIR`):
//!
//! - `hid.lock`  — exclusive transaction lock taken around every HID write
//!   sequence (CLI commands, GUI transmissions and each live-preview poll
//!   step). `flock(2)` locks are released automatically when the process
//!   exits, so a crashed writer can never leave the device locked.
//! - `gui.lock`  — held by the GUI for its whole lifetime. The startup sync
//!   service checks it and skips its run when the GUI is already running
//!   (the GUI owns the keyboard and performs its own startup sync).
//!
//! A small `sync.stamp` marker debounces bursts of `ak820ctl apply` starts
//! (udev emits one `add` event per hidraw collection, and the startup timer
//! can fire around the same time): a successful startup sync is not repeated
//! within [`SYNC_DEBOUNCE`]. Set `AK820_FORCE_SYNC=1` to bypass the debounce.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::thread;
#[cfg(test)]
use std::time::Instant;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Environment override for the lock directory (used by tests).
pub const LOCK_DIR_ENV: &str = "AK820_LOCK_DIR";
/// Environment switch that bypasses the startup-sync debounce.
pub const FORCE_SYNC_ENV: &str = "AK820_FORCE_SYNC";

const HID_LOCK_FILE: &str = "hid.lock";
const GUI_LOCK_FILE: &str = "gui.lock";
const SYNC_STAMP_FILE: &str = "sync.stamp";

/// Minimum interval between two successful startup syncs triggered by
/// repeated service starts (udev collections + startup timer).
pub const SYNC_DEBOUNCE: Duration = Duration::from_secs(10);

/// Directory holding the lock and stamp files for the current user.
pub fn default_lock_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(LOCK_DIR_ENV) {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        if !runtime.is_empty() {
            return PathBuf::from(runtime).join("ak820-linux");
        }
    }
    let uid = unsafe { libc::geteuid() };
    std::env::temp_dir().join(format!("ak820-linux-{uid}"))
}

fn ensure_dir(dir: &Path) -> Result<(), String> {
    if dir.is_dir() {
        return Ok(());
    }
    match fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
    {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        Err(err) => Err(format!(
            "cannot create lock directory {}: {err}",
            dir.display()
        )),
    }
}

fn open_lock_file(dir: &Path, name: &str) -> Result<File, String> {
    ensure_dir(dir)?;
    let path = dir.join(name);
    OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)
        .map_err(|err| format!("cannot open lock file {}: {err}", path.display()))
}

fn flock(file: &File, op: i32) -> Result<bool, String> {
    let rc = unsafe { libc::flock(file.as_raw_fd(), op) };
    if rc == 0 {
        return Ok(true);
    }
    let err = std::io::Error::last_os_error();
    if op & libc::LOCK_NB != 0 && err.raw_os_error() == Some(libc::EWOULDBLOCK) {
        return Ok(false);
    }
    Err(format!("flock failed: {err}"))
}

/// Exclusive HID transaction lock held while a write sequence runs.
#[derive(Debug)]
pub struct HidLock {
    _file: File,
}

impl HidLock {
    /// Blocks until the HID device is free. Safe because every holder keeps
    /// the lock only for one short transaction and the kernel releases it if
    /// the holder dies.
    pub fn acquire() -> Result<Self, String> {
        Self::acquire_blocking_in(&default_lock_dir())
    }

    /// Non-blocking attempt, used by the live-preview poller so a pending
    /// CLI transaction is never starved.
    pub fn try_acquire() -> Result<Option<Self>, String> {
        Self::try_acquire_in(&default_lock_dir())
    }

    fn acquire_blocking_in(dir: &Path) -> Result<Self, String> {
        let file = open_lock_file(dir, HID_LOCK_FILE)?;
        flock(&file, libc::LOCK_EX)?;
        Ok(Self { _file: file })
    }

    fn try_acquire_in(dir: &Path) -> Result<Option<Self>, String> {
        let file = open_lock_file(dir, HID_LOCK_FILE)?;
        if flock(&file, libc::LOCK_EX | libc::LOCK_NB)? {
            Ok(Some(Self { _file: file }))
        } else {
            Ok(None)
        }
    }

    #[cfg(test)]
    fn acquire_timeout_in(dir: &Path, timeout: Duration) -> Result<Self, String> {
        let file = open_lock_file(dir, HID_LOCK_FILE)?;
        let deadline = Instant::now() + timeout;
        loop {
            if flock(&file, libc::LOCK_EX | libc::LOCK_NB)? {
                return Ok(Self { _file: file });
            }
            if Instant::now() >= deadline {
                return Err("HID device busy: another AK820-Linux process is writing".to_owned());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Single-instance lock held by the GUI process for its whole lifetime.
#[derive(Debug)]
pub struct AppLock {
    _file: File,
}

impl AppLock {
    /// Takes the GUI presence lock. `Ok(None)` means another GUI instance is
    /// already running and owns the keyboard.
    pub fn try_acquire() -> Result<Option<Self>, String> {
        Self::try_acquire_in(&default_lock_dir())
    }

    fn try_acquire_in(dir: &Path) -> Result<Option<Self>, String> {
        let file = open_lock_file(dir, GUI_LOCK_FILE)?;
        if flock(&file, libc::LOCK_EX | libc::LOCK_NB)? {
            Ok(Some(Self { _file: file }))
        } else {
            Ok(None)
        }
    }
}

/// True when a GUI instance currently holds the presence lock.
pub fn gui_running() -> bool {
    gui_running_in(&default_lock_dir())
}

fn gui_running_in(dir: &Path) -> bool {
    match open_lock_file(dir, GUI_LOCK_FILE) {
        Ok(file) => matches!(flock(&file, libc::LOCK_EX | libc::LOCK_NB), Ok(false)),
        Err(_) => false,
    }
}

/// Records a successful startup sync so duplicate udev/timer starts skip.
pub fn mark_sync_completed() {
    let _ = mark_sync_completed_in(&default_lock_dir());
}

fn mark_sync_completed_in(dir: &Path) -> Result<(), String> {
    ensure_dir(dir)?;
    let path = dir.join(SYNC_STAMP_FILE);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|err| format!("cannot write sync stamp {}: {err}", path.display()))?;
    writeln!(file, "{now}")
        .map_err(|err| format!("cannot write sync stamp {}: {err}", path.display()))
}

/// True when a startup sync succeeded less than `within` ago.
pub fn sync_recently_completed(within: Duration) -> bool {
    sync_recently_completed_in(&default_lock_dir(), within)
}

fn sync_recently_completed_in(dir: &Path, within: Duration) -> bool {
    let path = dir.join(SYNC_STAMP_FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(stamp) = text.trim().parse::<u64>() else {
        return false;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    now.saturating_sub(stamp) < within.as_secs()
}

/// True when the user explicitly requested an immediate sync.
pub fn force_sync_requested() -> bool {
    std::env::var_os(FORCE_SYNC_ENV)
        .map(|value| !value.is_empty() && value != "0")
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ak820-hidlock-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn hid_lock_excludes_a_second_holder_until_released() {
        let dir = temp_dir("exclusive");
        let first = HidLock::acquire_blocking_in(&dir).unwrap();
        assert!(HidLock::try_acquire_in(&dir).unwrap().is_none());
        let start = Instant::now();
        let err = HidLock::acquire_timeout_in(&dir, Duration::from_millis(40))
            .expect_err("second holder must time out");
        assert!(err.contains("busy"), "unexpected error: {err}");
        assert!(start.elapsed() >= Duration::from_millis(30));
        drop(first);
        assert!(HidLock::try_acquire_in(&dir).unwrap().is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocking_acquire_waits_for_release_from_another_thread() {
        let dir = temp_dir("wait");
        let holder = HidLock::acquire_blocking_in(&dir).unwrap();
        let waiter_dir = dir.clone();
        let handle = thread::spawn(move || HidLock::acquire_blocking_in(&waiter_dir));
        thread::sleep(Duration::from_millis(60));
        drop(holder);
        let acquired = handle.join().unwrap();
        assert!(acquired.is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_lock_reports_running_gui_and_releases_on_drop() {
        let dir = temp_dir("gui");
        assert!(!gui_running_in(&dir));
        let lock = AppLock::try_acquire_in(&dir).unwrap();
        assert!(lock.is_some());
        assert!(gui_running_in(&dir));
        assert!(AppLock::try_acquire_in(&dir).unwrap().is_none());
        drop(lock);
        assert!(!gui_running_in(&dir));
        assert!(AppLock::try_acquire_in(&dir).unwrap().is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_stamp_debounces_only_after_a_recent_success() {
        let dir = temp_dir("stamp");
        assert!(!sync_recently_completed_in(&dir, SYNC_DEBOUNCE));
        mark_sync_completed_in(&dir).unwrap();
        assert!(sync_recently_completed_in(&dir, SYNC_DEBOUNCE));
        assert!(!sync_recently_completed_in(&dir, Duration::ZERO));
        // A stale stamp (more than the debounce window old) is ignored.
        fs::write(dir.join(SYNC_STAMP_FILE), "0\n").unwrap();
        assert!(!sync_recently_completed_in(&dir, SYNC_DEBOUNCE));
        let _ = fs::remove_dir_all(&dir);
    }
}
