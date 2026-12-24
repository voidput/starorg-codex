//! Device lights for the 2.x plugin framework (spec: `docs/plans/specs/v2-devices-and-bindings.md`).
//!
//! - [`DeviceId`]: what a device says about itself, the key in the profile.
//! - [`Descriptor`], [`OutputKind`], [`OutputState`]: what a device has and what the engine asks
//!   an output to show.
//! - [`DeviceDriver`] and [`DeviceIo`]: a driver turns whole frames into feature reports and
//!   never holds a handle.
//! - [`Registry`]: opens matching interfaces, one worker thread each, merges output changes
//!   into frames and sends a frame only when it changed.
//! - [`guard`]: the never-send list and the allowed report shapes, the grant, the size check
//!   and the write cap, on every call.
//! - [`mock`]: a transport and two drivers with no hardware behind them.
//!
//! This crate names no signal: a `kind = device` plugin gets none, and by the time a driver
//! renders, the binding engine has turned values into output states. No async runtime; plain
//! threads. The HID transport (`hid` feature, off by default) is the only code that touches a
//! real device.

mod driver;
pub mod guard;
#[cfg(feature = "hid")]
pub mod hid;
mod id;
mod io;
mod kinds;
pub mod mock;
mod registry;

pub use driver::{DeviceDriver, DriverError, DriverFactory, DriverSpec, HidMatch, OutputFrame};
pub use guard::{Guard, GuardCounts, MsClock, NEVER, ONLY, Port, ReportPattern, ReportShape};
pub use id::{BadDeviceId, DeviceId, MAX_SERIAL};
pub use io::{DeviceIo, HidGrant, Interface, IoError, MAX_REPORT, RawIo, Refusal, Transport};
pub use kinds::{
    ColourDepth, Descriptor, Group, Input, InputKind, MAX_OUTPUT_ID, MAX_OUTPUTS, Output, OutputId,
    OutputKind, OutputState, Rgb8,
};
pub use registry::{
    ASK_TIMEOUT, ChangeFn, DESCRIBE_TIMEOUT, DeviceState, DeviceStatus, MAX_DEVICES,
    MAX_THREADS_PER_PATH, OTHER_ERRORS, RETRY, Registry, RegistryAudit,
};

#[cfg(test)]
mod registry_safety_tests;
#[cfg(test)]
mod registry_tests;
