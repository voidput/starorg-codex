//! The driver trait (spec section 4). A driver never sees a signal: by the time `render` runs,
//! the engine has turned everything into [`OutputState`].

use std::sync::Arc;

use crate::id::DeviceId;
use crate::io::{DeviceIo, HidGrant, Interface, IoError};
use crate::kinds::{Descriptor, OutputId, OutputState};

/// Which interfaces a driver handles. A match is by vendor, product, usage page and interface
/// number, never by an OS device number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidMatch {
    pub vendor: u16,
    /// `None`: every product of the vendor.
    pub product: Option<u16>,
    /// Must be inside the plugin's `hid` grant.
    pub usage_page: u16,
    /// Where the OS gives one, an extra condition on the USB interface number.
    pub interface: Option<i32>,
}

impl HidMatch {
    pub fn matches(&self, iface: &Interface) -> bool {
        self.vendor == iface.vendor
            && self.product.is_none_or(|p| p == iface.product)
            && self.usage_page == iface.usage_page
            && self.interface.is_none_or(|i| i == iface.interface)
    }

    /// Inside a grant: same vendor and usage page.
    pub fn inside(&self, grants: &[HidGrant]) -> bool {
        grants
            .iter()
            .any(|g| g.vendor == self.vendor && g.usage_page == self.usage_page)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DriverError {
    #[error(transparent)]
    Io(#[from] IoError),
    /// The device answered something the driver cannot use. The text names no bytes.
    #[error("unexpected answer: {0}")]
    Protocol(String),
}

/// Every output of the device, in descriptor order, always.
#[derive(Clone, Copy, Debug)]
pub struct OutputFrame<'a> {
    pub states: &'a [(OutputId, OutputState)],
}

pub trait DeviceDriver: Send {
    /// The identity of the interface this driver was made for, before `describe`. A driver
    /// that keeps something per device (the Virpil "written to" marker) keys it by this; the
    /// default ignores it.
    fn opened(&mut self, _id: &DeviceId) {}
    /// Read identity from an opened device and say what it has.
    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError>;
    /// Show this frame. Called only when the frame differs from the last one sent.
    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError>;
    /// Give every output back to the device.
    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError>;
}

/// Makes one driver per opened interface.
pub type DriverFactory = Arc<dyn Fn() -> Box<dyn DeviceDriver> + Send + Sync>;

/// A device plugin's driver, as it is added to the registry while the plugin runs.
#[derive(Clone)]
pub struct DriverSpec {
    /// The plugin id: the audit list names it.
    pub owner: String,
    /// The plugin's `hid` grant.
    pub grants: Vec<HidGrant>,
    pub matches: Vec<HidMatch>,
    pub make: DriverFactory,
}
