//! The transport side (spec section 5): what a driver may do to a device, and what the host
//! does to an opened interface.
//!
//! A driver never holds a handle. It gets a [`DeviceIo`] the registry built for one opened
//! interface; that port runs every call through the [`crate::guard`] checks first.

use std::fmt;

use starorg_plugin_api::HidEntry;

/// Longest feature report body, and longest read.
pub const MAX_REPORT: usize = 64;

/// What a driver may do. Feature reports only in P3: no output reports, no input reads, no raw
/// descriptor access.
pub trait DeviceIo {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError>;
    /// Returns at most `len` bytes (itself at most [`MAX_REPORT`]), report id not included.
    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError>;
}

/// Why a guarded call was refused by the host. Any of these is a driver bug.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// On the never-send list (R34). Checked before the grant.
    NeverSend,
    /// The report id is not in the plugin's `hid` grant for this interface.
    NotGranted,
    /// Body or read longer than [`MAX_REPORT`].
    TooLong,
}

impl Refusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Refusal::NeverSend => "never_send",
            Refusal::NotGranted => "not_granted",
            Refusal::TooLong => "too_long",
        }
    }
}

/// The transport errors the screen tells apart (spec section 5).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IoError {
    /// The OS lists the device but refuses to open it (Linux: no udev rule).
    #[error("the system does not let this app open the device")]
    NoAccess,
    /// Another program holds it exclusively.
    #[error("another program is using the device")]
    Busy,
    /// Unplugged or powered off.
    #[error("the device is gone")]
    Gone,
    /// Stopped by the host's checks: a driver bug.
    #[error("refused by the host: {}", .0.as_str())]
    Refused(Refusal),
    /// Over the write cap: dropped and counted. The registry sends the newest frame when a
    /// token is free.
    #[error("over the write cap")]
    Limited,
    /// Anything else. The text names no path.
    #[error("device error: {0}")]
    Other(String),
}

/// One HID interface as enumeration lists it. The OS path stays inside the transport, for the
/// time the device is open; it is never part of an identity.
#[derive(Clone, PartialEq, Eq)]
pub struct Interface {
    pub vendor: u16,
    pub product: u16,
    /// 0 where the OS does not give one.
    pub usage_page: u16,
    /// -1 where the OS does not give one.
    pub interface: i32,
    pub serial: Option<String>,
    pub(crate) path: String,
}

impl fmt::Debug for Interface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Interface")
            .field("vendor", &format_args!("{:04x}", self.vendor))
            .field("product", &format_args!("{:04x}", self.product))
            .field("usage_page", &format_args!("{:04x}", self.usage_page))
            .field("interface", &self.interface)
            .finish_non_exhaustive()
    }
}

impl Interface {
    pub fn id(&self) -> crate::DeviceId {
        crate::DeviceId {
            vendor: self.vendor,
            product: self.product,
            usage_page: self.usage_page,
            serial: crate::DeviceId::serial_from_os(self.serial.as_deref()),
        }
    }
}

/// An opened interface, below the guard. Only transports implement it.
pub trait RawIo: Send {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError>;
    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError>;
}

/// Lists and opens HID interfaces: the HID library behind the `hid` feature, or the mock.
pub trait Transport: Send + Sync {
    fn enumerate(&self) -> Result<Vec<Interface>, IoError>;
    fn open(&self, iface: &Interface) -> Result<Box<dyn RawIo>, IoError>;
}

/// One `hid` entry of a plugin's manifest: the interfaces and report ids it may use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidGrant {
    pub vendor: u16,
    pub usage_page: u16,
    pub feature_reports: Vec<u8>,
}

impl From<&HidEntry> for HidGrant {
    fn from(e: &HidEntry) -> HidGrant {
        HidGrant {
            vendor: e.vendor,
            usage_page: e.usage_page,
            feature_reports: e.feature_reports.clone(),
        }
    }
}
