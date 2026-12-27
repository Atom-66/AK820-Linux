//! HID discovery and report sending on top of `hidapi`.

use std::ffi::CString;
use std::fs::OpenOptions;
use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::protocol::{
    screen_upload_chunks, screen_upload_commit, screen_upload_preamble, wire, Frame, PRODUCT_IDS,
    REPORT_DELAY_MS, REPORT_ID, SCREEN_REPORT_LEN, VENDOR_ID, WIRE_LEN,
};

/// Delay used between consecutive 4097-byte TFT output reports (observed
/// 145–152 ms gaps in the captured PNG/GIF uploads).
pub const TFT_CHUNK_DELAY_MS: u64 = 150;

/// Vendor usage pages exposed by the AK820 Pro HID collections.
pub const USAGE_PAGE_CONTROL: u16 = 0xff13;
pub const USAGE_PAGE_SCREEN: u16 = 0xff68;

/// How long `ak820ctl` waits for a hidraw node to appear and become openable
/// (device enumeration + udev/logind uaccess ACL) before reporting an error.
pub const OPEN_READY_TIMEOUT: Duration = Duration::from_millis(5000);
/// Delay between device readiness attempts.
pub const OPEN_RETRY_INTERVAL: Duration = Duration::from_millis(200);
/// Shorter readiness wait for GUI actions so an absent keyboard does not
/// stall the window or a button click.
pub const GUI_OPEN_READY_TIMEOUT: Duration = Duration::from_millis(1200);

/// A matching AK820 Pro HID interface, flattened for display/selection.
#[derive(Debug, Clone)]
pub struct Interface {
    pub path: CString,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product: Option<String>,
    pub usage_page: u16,
    pub usage: u16,
    pub interface: i32,
}

impl Interface {
    fn from_info(info: &DeviceInfo) -> Self {
        Self {
            path: info.path().to_owned(),
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            product: info.product_string().map(str::to_owned),
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface: info.interface_number(),
        }
    }

    pub fn path_display(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

pub fn api() -> Result<HidApi, String> {
    HidApi::new().map_err(|e| format!("failed to initialise hidapi: {e}"))
}

/// All HID interfaces whose VID/PID match the AK820 Pro family.
pub fn find_interfaces(api: &HidApi) -> Vec<Interface> {
    api.device_list()
        .filter(|info| info.vendor_id() == VENDOR_ID && PRODUCT_IDS.contains(&info.product_id()))
        .map(Interface::from_info)
        .collect()
}

/// Picks the vendor control collection that accepts the 64-byte feature
/// frames. Current firmware exposes it on usage page `0xFF13`; older
/// layouts may expose it on `0xFF68`.
pub fn select_control(interfaces: &[Interface]) -> Option<&Interface> {
    interfaces
        .iter()
        .find(|i| i.usage_page == USAGE_PAGE_CONTROL)
        .or_else(|| {
            interfaces
                .iter()
                .find(|i| i.usage_page == USAGE_PAGE_SCREEN)
        })
        .or_else(|| interfaces.iter().find(|i| i.usage_page >= 0xff00))
        .or_else(|| interfaces.first())
}

/// Picks the screen collection that accepts 4097-byte output reports
/// (`usage_page 0xFF68`, alternate `0xFF67`).
pub fn select_screen(interfaces: &[Interface]) -> Option<&Interface> {
    interfaces
        .iter()
        .find(|i| i.usage_page == USAGE_PAGE_SCREEN)
        .or_else(|| interfaces.iter().find(|i| i.usage_page == 0xff67))
}

pub fn open_interface(api: &HidApi, interface: &Interface) -> Result<HidDevice, String> {
    api.open_path(&interface.path).map_err(|e| {
        format!(
            "cannot open {}: {e} (install udev/99-ajazz-ak820-pro.rules or check permissions)",
            interface.path_display()
        )
    })
}

pub fn open_path(api: &HidApi, path: &str) -> Result<HidDevice, String> {
    let c_path = CString::new(path).map_err(|_| format!("invalid device path '{path}'"))?;
    api.open_path(&c_path)
        .map_err(|e| format!("cannot open {path}: {e}"))
}

/// Retries `attempt` until it succeeds or `timeout` elapses, returning the
/// last error. Used to ride out the short window after login/hot-plug where
/// the hidraw node exists but is not yet accessible.
pub fn retry_until<T>(
    timeout: Duration,
    interval: Duration,
    mut attempt: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match attempt() {
            Ok(value) => return Ok(value),
            Err(error) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(error);
                }
                thread::sleep(interval.min(deadline.saturating_duration_since(now)));
            }
        }
    }
}

/// Opens the control collection, waiting briefly for hidraw readiness.
///
/// Returns the opened device together with the freshly enumerated interface
/// list so callers (TFT screen selection, diagnostics) see the same devices.
pub fn open_control_retry(
    api: &mut HidApi,
    device_path: Option<&str>,
) -> Result<(HidDevice, Vec<Interface>), String> {
    open_control_with_timeout(api, device_path, OPEN_READY_TIMEOUT, OPEN_RETRY_INTERVAL)
}

/// Opens the control collection with a shorter readiness wait (GUI actions).
pub fn open_control_retry_gui(
    api: &mut HidApi,
    device_path: Option<&str>,
) -> Result<(HidDevice, Vec<Interface>), String> {
    open_control_with_timeout(
        api,
        device_path,
        GUI_OPEN_READY_TIMEOUT,
        OPEN_RETRY_INTERVAL,
    )
}

pub fn open_control_with_timeout(
    api: &mut HidApi,
    device_path: Option<&str>,
    timeout: Duration,
    interval: Duration,
) -> Result<(HidDevice, Vec<Interface>), String> {
    retry_until(timeout, interval, || {
        if let Some(path) = device_path {
            let device = open_path(api, path)?;
            return Ok((device, find_interfaces(api)));
        }
        api.refresh_devices()
            .map_err(|e| format!("failed to enumerate HID devices: {e}"))?;
        let interfaces = find_interfaces(api);
        let interface = select_control(&interfaces).ok_or_else(|| {
            "no Ajazz AK820 Pro HID interface found (check cable and udev rule)".to_owned()
        })?;
        let device = open_interface(api, interface)?;
        Ok((device, interfaces))
    })
}

/// Sends one report, followed by the `GET_FEATURE` read-back handshake when
/// the vendor sequence requires it.
pub fn send_frame(device: &HidDevice, frame: &Frame) -> Result<(), String> {
    let buffer = wire(&frame.payload);
    debug_assert_eq!(buffer.len(), WIRE_LEN);
    thread::sleep(Duration::from_millis(REPORT_DELAY_MS));
    device
        .send_feature_report(&buffer)
        .map_err(|e| format!("feature report write failed: {e}"))?;
    if frame.readback {
        thread::sleep(Duration::from_millis(REPORT_DELAY_MS));
        let mut reply = [0u8; WIRE_LEN];
        reply[0] = REPORT_ID;
        device
            .get_feature_report(&mut reply)
            .map_err(|e| format!("feature report read-back failed: {e}"))?;
    }
    Ok(())
}

/// Sends all frames of a transaction with the vendor's inter-report delay
/// and read-back handshakes.
pub fn send_sequence(device: &HidDevice, frames: &[Frame]) -> Result<(), String> {
    for frame in frames {
        send_frame(device, frame)?;
    }
    Ok(())
}

/// Writes one 4097-byte screen output report (report ID `0x00` + 4096-byte
/// chunk) to the screen collection's hidraw node, matching the vendor
/// application's `WriteFile` on handle `0xb7c`.
pub fn write_screen_report(path: &str, report: &[u8]) -> Result<(), String> {
    if report.len() != SCREEN_REPORT_LEN {
        return Err(format!(
            "screen report must be {SCREEN_REPORT_LEN} B (got {})",
            report.len()
        ));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("cannot open screen collection {path}: {e}"))?;
    file.write_all(report)
        .map_err(|e| format!("failed to write screen report to {path}: {e}"))
}

/// Performs the confirmed TFT upload transaction: `04 18 -> 04 72` on the
/// control collection, N × 4097-byte output reports on the screen collection
/// and the final `04 02` commit. Returns the number of chunks written.
pub fn send_screen_upload(
    control: &HidDevice,
    screen_path: &str,
    slot: u8,
    blob: &[u8],
) -> Result<usize, String> {
    let chunks = screen_upload_chunks(blob)?;
    let chunk_count = chunks.len() as u16;
    for frame in screen_upload_preamble(slot, chunk_count) {
        send_frame(control, &frame)?;
    }
    for (index, chunk) in chunks.iter().enumerate() {
        if index > 0 {
            thread::sleep(Duration::from_millis(TFT_CHUNK_DELAY_MS));
        }
        write_screen_report(screen_path, chunk)?;
    }
    thread::sleep(Duration::from_millis(TFT_CHUNK_DELAY_MS));
    send_frame(control, &screen_upload_commit())?;
    Ok(chunks.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn retry_until_waits_for_a_late_device() {
        let attempts = Cell::new(0);
        let value = retry_until(Duration::from_millis(500), Duration::from_millis(5), || {
            let seen = attempts.get() + 1;
            attempts.set(seen);
            if seen < 3 {
                Err(format!(
                    "cannot open /dev/hidraw9: device not ready ({seen})"
                ))
            } else {
                Ok(42)
            }
        })
        .unwrap();
        assert_eq!(value, 42);
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn retry_until_reports_the_last_error_after_timeout() {
        let attempts = Cell::new(0);
        let err = retry_until(Duration::from_millis(30), Duration::from_millis(5), || {
            attempts.set(attempts.get() + 1);
            Err::<(), String>(format!("attempt {}", attempts.get()))
        })
        .unwrap_err();
        assert!(attempts.get() >= 2, "expected retries, got {err}");
        assert!(err.starts_with("attempt "));
    }
}
