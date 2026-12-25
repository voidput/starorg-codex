//! The HID transport over the `hidapi` crate (task D5; decision: `docs/decisions/hid-library.md`).
//! Behind the `hid` feature, off by default until the owner and CI confirm the library.
//!
//! Backends: `hidraw` read through sysfs on Linux (`linux-native-basic-udev`), the native HID
//! API on Windows (`windows-native`). No libusb, no C compiled, no `unsafe` here.

use std::ffi::CString;
use std::sync::Mutex;

use hidapi::{HidApi, HidDevice, HidError};

use crate::io::{Interface, IoError, MAX_REPORT, RawIo, Transport};

/// The real transport. One per process: `hidapi` keeps one context. Making it starts nothing:
/// the library is started by the first [`Transport::enumerate`], so an app with device lights
/// switched off never lists a device.
#[derive(Default)]
pub struct HidTransport {
    api: Mutex<Option<HidApi>>,
}

impl HidTransport {
    pub fn new() -> HidTransport {
        HidTransport::default()
    }

    /// The library is running (something was listed).
    pub fn started(&self) -> bool {
        lock(&self.api).is_some()
    }
}

/// The error kinds the screen tells apart. Text from the library is not passed on, so no
/// device path reaches a row or a log.
fn map_err(e: HidError) -> IoError {
    match e {
        HidError::IoError { error } => match error.kind() {
            std::io::ErrorKind::PermissionDenied => IoError::NoAccess,
            std::io::ErrorKind::NotFound
            | std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::NotConnected => IoError::Gone,
            std::io::ErrorKind::ResourceBusy => IoError::Busy,
            k => IoError::Other(k.to_string()),
        },
        HidError::HidApiError { message } => {
            let m = message.to_ascii_lowercase();
            if m.contains("access is denied") || m.contains("permission denied") {
                IoError::NoAccess
            } else if m.contains("sharing violation") || m.contains("busy") {
                IoError::Busy
            } else if m.contains("not connected") || m.contains("no such device") {
                IoError::Gone
            } else {
                IoError::Other("hid error".into())
            }
        }
        _ => IoError::Other("hid error".into()),
    }
}

fn lock(m: &Mutex<Option<HidApi>>) -> std::sync::MutexGuard<'_, Option<HidApi>> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Transport for HidTransport {
    fn enumerate(&self) -> Result<Vec<Interface>, IoError> {
        let mut slot = lock(&self.api);
        let api = match &mut *slot {
            Some(api) => api,
            none => none.insert(HidApi::new().map_err(map_err)?),
        };
        api.reset_devices().map_err(map_err)?;
        api.add_devices(0, 0).map_err(map_err)?;
        Ok(api
            .device_list()
            .filter_map(|d| {
                // A path that is not UTF-8 is skipped rather than guessed at.
                let path = d.path().to_str().ok()?.to_string();
                Some(Interface {
                    vendor: d.vendor_id(),
                    product: d.product_id(),
                    usage_page: d.usage_page(),
                    interface: d.interface_number(),
                    serial: d.serial_number().map(str::to_string),
                    path,
                })
            })
            .collect())
    }

    fn open(&self, iface: &Interface) -> Result<Box<dyn RawIo>, IoError> {
        let path = CString::new(iface.path.as_bytes()).map_err(|_| IoError::Gone)?;
        // Only a listed interface is opened, so the library runs by now.
        let dev = match &*lock(&self.api) {
            Some(api) => api.open_path(&path).map_err(map_err)?,
            None => return Err(IoError::Gone),
        };
        Ok(Box::new(HidIo { dev }))
    }
}

struct HidIo {
    dev: HidDevice,
}

impl RawIo for HidIo {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
        let mut buf = Vec::with_capacity(body.len() + 1);
        buf.push(report);
        buf.extend_from_slice(body);
        self.dev.send_feature_report(&buf).map_err(map_err)
    }

    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError> {
        let len = len.min(MAX_REPORT);
        let mut buf = vec![0u8; len + 1];
        buf[0] = report;
        let n = self.dev.get_feature_report(&mut buf).map_err(map_err)?;
        // `n` counts the report id. Bounded by what was asked, whatever the device said.
        let n = n.clamp(1, len + 1);
        Ok(buf[1..n].to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hardware check, by hand only: lists HID interfaces (vendor, product, usage page and
    /// interface number; never serials) and opens none. Run with
    /// `cargo test -p starorg-devices --features hid -- --ignored hid_lists_interfaces`.
    #[test]
    #[ignore = "needs real HID devices"]
    fn hid_lists_interfaces() {
        let t = HidTransport::new();
        for i in t.enumerate().unwrap() {
            println!(
                "{:04x}:{:04x} page {:04x} interface {}",
                i.vendor, i.product, i.usage_page, i.interface
            );
        }
    }

    #[test]
    fn making_the_transport_starts_no_library() {
        assert!(!HidTransport::new().started());
    }

    #[test]
    fn errors_map_to_the_kinds_the_screen_shows() {
        let io = |k| HidError::IoError {
            error: std::io::Error::from(k),
        };
        assert_eq!(
            map_err(io(std::io::ErrorKind::PermissionDenied)),
            IoError::NoAccess
        );
        assert_eq!(map_err(io(std::io::ErrorKind::NotFound)), IoError::Gone);
        assert_eq!(map_err(io(std::io::ErrorKind::ResourceBusy)), IoError::Busy);
        assert_eq!(
            map_err(HidError::HidApiError {
                message: "Access is denied.".into()
            }),
            IoError::NoAccess
        );
        // Library text is never passed on.
        assert_eq!(
            map_err(HidError::HidApiError {
                message: "odd failure at /dev/hidraw9".into()
            }),
            IoError::Other("hid error".into())
        );
    }
}
