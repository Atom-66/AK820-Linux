//! HID discovery and report sending on top of `hidapi`.

use std::ffi::CString;
use std::thread;
use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::protocol::{wire, Frame, PRODUCT_IDS, REPORT_DELAY_MS, REPORT_ID, VENDOR_ID, WIRE_LEN};

/// Vendor usage pages exposed by the AK820 Pro HID collections.
pub const USAGE_PAGE_CONTROL: u16 = 0xff13;
pub const USAGE_PAGE_SCREEN: u16 = 0xff68;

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
