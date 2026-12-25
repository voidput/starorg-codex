//! Device lights on the mock backend (docs/plans/specs/v2-devices-and-bindings.md, D13): the
//! real registry and binding engine over `starorg_devices::mock`, with made-up devices in
//! every state, so the samples and the Devices screen come from the real logic. Nothing here
//! can reach a real device: the transport is the mock's, and the Virpil-like devices' driver
//! writes nothing at all.
//!
//! | Device | State |
//! |---|---|
//! | Test panel `ffff:0001:ff00/SN-0001` | connected; three bindings on LIVE: a one-click one, one with a map, one for a signal this build does not know |
//! | Test strip `ffff:0002:ff00` | connected, no binding (level and text outputs) |
//! | Remembered `ffff:0003:ff00/SN-0003` "Left panel" | not connected, one binding |
//! | Virpil-like `3344:8001:ff00/MOCK-V1` | connected, "not supported yet" (unknown model) |
//! | Virpil-like `3344:8002:ff00/MOCK-V2` | connected, an untested family with 8 lights by address |
//! | Virpil-like `3344:8003:ff00/MOCK-V3` | `no_access`: the Linux rule card |
//!
//! All ids and serials are synthetic (`SN-`, `MOCK-`); Virpil's vendor id is the one the specs
//! name, the product ids are made up.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use starorg_devices::mock::MockTransport;
use starorg_devices::{
    ColourDepth, Descriptor, DeviceDriver, DeviceId, DeviceIo, DriverError, DriverSpec, Group,
    HidGrant, HidMatch, IoError, Output, OutputFrame, OutputId, OutputKind, Registry,
};

use super::devices::*;
use super::mock::MockBackend;
use super::types::{ChannelRef, CmdResult};
use crate::devices::DevicesRuntime;

/// The mock's install, as the rest of the mock names it.
pub const MOCK_INSTALL: &str = "inst-7f3a";
/// Virpil's vendor id (the specs name it); the products below are made up.
pub const VIRPIL_LIKE: u16 = 0x3344;
pub const UNKNOWN_PRODUCT: u16 = 0x8001;
pub const UNTESTED_PRODUCT: u16 = 0x8002;
pub const NO_ACCESS_PRODUCT: u16 = 0x8003;
/// The made-up untested family's model name.
pub const UNTESTED_MODEL: &str = "Virpil grip, older family (untested)";

/// The panel's stored lights on LIVE: a one-click binding, one with a map and its own
/// priority, one for a signal this build does not know; and a remembered panel that is not
/// plugged in.
pub const LIVE_DEVICES: &str = r##"
[devices]
format = 1

[[devices.device]]
id = "ffff:0001:ff00/SN-0001"
label = "Right panel"

[[devices.device.binding]]
output = "led.0"
signal = "control.gear"

[[devices.device.binding]]
output = "led.0"
signal = "alert.missile_incoming"
priority = 150
map = [
  { when = "active", show = "#ff0000", blink = "fast" },
  { when = "any", show = "pass" },
]

[[devices.device.binding]]
output = "led.2"
signal = "control.from_a_newer_version"

[[devices.device]]
id = "ffff:0003:ff00/SN-0003"
label = "Left panel"
idle = "off"

[[devices.device.binding]]
output = "led.0"
signal = "control.lights"
"##;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key(ch: &ChannelRef) -> String {
    format!("{}/{}", ch.install, ch.channel)
}

pub fn live() -> ChannelRef {
    ChannelRef {
        install: MOCK_INSTALL.into(),
        channel: "LIVE".into(),
    }
}

/// The mock's device state: switches and profiles in memory.
pub struct MockDevices {
    runtime: OnceLock<DevicesRuntime>,
    transport: MockTransport,
    switch: AtomicBool,
    availability: Mutex<DevicesAvailability>,
    provider: Mutex<DeviceProvider>,
    profiles: Mutex<HashMap<String, toml::Table>>,
    tried: Mutex<BTreeSet<DeviceId>>,
    /// Layout files "written" by the mock's save dialog, by path: never a file on disk.
    pub(crate) files: Mutex<HashMap<String, String>>,
    /// What the mock's open dialog answers (`None`: cancelled).
    pub(crate) open_path: Mutex<Option<String>>,
    /// Tests: runs once after the next read of a profile, before its reader goes on.
    #[cfg(test)]
    pub(crate) after_read: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Default for MockDevices {
    fn default() -> Self {
        let mut profiles = HashMap::new();
        profiles.insert(
            key(&live()),
            LIVE_DEVICES
                .parse::<toml::Table>()
                .expect("the mock table parses"),
        );
        Self {
            runtime: OnceLock::new(),
            transport: MockTransport::new(),
            // The mock shows the screen with devices: switched on, as a tester would have it.
            switch: AtomicBool::new(true),
            availability: Mutex::new(DevicesAvailability::Available),
            provider: Mutex::new(DeviceProvider {
                state: DeviceProviderState::Running,
                reason: None,
                setup: Some(crate::plugins::TELEMETRY_SETUP.into()),
            }),
            profiles: Mutex::new(profiles),
            tried: Mutex::new(BTreeSet::new()),
            files: Mutex::new(HashMap::new()),
            open_path: Mutex::new(None),
            #[cfg(test)]
            after_read: Mutex::new(None),
        }
    }
}

/// The made-up Virpil-like driver: describes from the product id and writes nothing at all
/// (as the real driver does until its byte layout is measured in).
struct VirpilLike {
    product: u16,
}

fn led(i: usize) -> OutputId {
    OutputId::new(&format!("led.{i}")).expect("a valid id")
}

impl DeviceDriver for VirpilLike {
    fn opened(&mut self, id: &DeviceId) {
        self.product = id.product;
    }

    fn describe(&mut self, _io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError> {
        Ok(match self.product {
            UNTESTED_PRODUCT => Descriptor {
                model: UNTESTED_MODEL.into(),
                outputs: (0..8)
                    .map(|i| Output {
                        id: led(i),
                        kind: OutputKind::Indicator {
                            colour: ColourDepth::Rgb {
                                bits: 2,
                                levels: vec![0, 85, 170, 255],
                            },
                        },
                        label: format!("LED {}", i + 1),
                    })
                    .collect(),
                inputs: Vec::new(),
                layout: vec![Group {
                    name: "By address".into(),
                    outputs: (0..8).map(led).collect(),
                }],
                mapped: false,
            },
            _ => Descriptor {
                model: "Virpil device (not supported yet)".into(),
                outputs: Vec::new(),
                inputs: Vec::new(),
                layout: Vec::new(),
                mapped: false,
            },
        })
    }

    fn render(&mut self, _io: &mut dyn DeviceIo, _frame: &OutputFrame) -> Result<(), DriverError> {
        Ok(())
    }

    fn release(&mut self, _io: &mut dyn DeviceIo) -> Result<(), DriverError> {
        Ok(())
    }
}

fn virpil_like_driver() -> DriverSpec {
    DriverSpec {
        owner: crate::devices::VIRPIL_ID.into(),
        grants: vec![HidGrant {
            vendor: VIRPIL_LIKE,
            usage_page: 0xff00,
            feature_reports: vec![0x02],
        }],
        matches: vec![HidMatch {
            vendor: VIRPIL_LIKE,
            product: None,
            usage_page: 0xff00,
            interface: None,
        }],
        make: Arc::new(|| Box::new(VirpilLike { product: 0 })),
    }
}

impl MockDevices {
    fn runtime(&self, bus: &starorg_signals::Bus) -> &DevicesRuntime {
        self.runtime.get_or_init(|| {
            let t = &self.transport;
            let registry = Registry::new(Arc::new(t.clone()));
            registry
                .add_driver(t.driver("mock:devices"))
                .expect("the mock driver");
            registry
                .add_driver(virpil_like_driver())
                .expect("the Virpil-like driver");
            t.plug_panel();
            t.plug_strip();
            t.plug_as(VIRPIL_LIKE, UNKNOWN_PRODUCT, 0xff00, 1, Some("MOCK-V1"));
            t.plug_as(VIRPIL_LIKE, UNTESTED_PRODUCT, 0xff00, 1, Some("MOCK-V2"));
            let no_access = t.plug_as(VIRPIL_LIKE, NO_ACCESS_PRODUCT, 0xff00, 1, Some("MOCK-V3"));
            t.fail_open(&no_access, Some(IoError::NoAccess));
            DevicesRuntime::new(registry, bus.clone())
        })
    }

    /// The mock transport, for tests (plug, unplug, frames).
    pub fn transport(&self) -> &MockTransport {
        &self.transport
    }

    pub fn set_switch(&self, on: bool) {
        self.switch.store(on, Ordering::SeqCst);
    }

    pub fn set_availability(&self, a: DevicesAvailability) {
        *lock(&self.availability) = a;
    }

    pub fn set_provider(&self, p: DeviceProvider) {
        *lock(&self.provider) = p;
    }

    /// What the mock's open dialog answers next (`None`: cancelled).
    pub fn set_open(&self, path: Option<&str>) {
        *lock(&self.open_path) = path.map(str::to_string);
    }

    /// A layout file the mock's save dialog "wrote".
    pub fn file(&self, path: &str) -> Option<String> {
        lock(&self.files).get(path).cloned()
    }

    /// Puts a file where the mock's open dialog can find it.
    pub fn put_file(&self, path: &str, text: &str) {
        lock(&self.files).insert(path.to_string(), text.to_string());
    }
}

impl DeviceBackend for MockBackend {
    fn devices_runtime(&self) -> &DevicesRuntime {
        self.devices.runtime(self.telemetry.signal_bus())
    }

    fn devices_profile(&self, ch: &ChannelRef) -> CmdResult<toml::Table> {
        let t = lock(&self.devices.profiles)
            .get(&key(ch))
            .cloned()
            .unwrap_or_default();
        #[cfg(test)]
        {
            let f = lock(&self.devices.after_read).take();
            if let Some(f) = f {
                f();
            }
        }
        Ok(t)
    }

    fn devices_profile_save(&self, ch: &ChannelRef, table: &toml::Table) -> CmdResult<()> {
        lock(&self.devices.profiles).insert(key(ch), table.clone());
        Ok(())
    }

    fn devices_availability(&self) -> DevicesAvailability {
        *lock(&self.devices.availability)
    }

    /// As the real plugin until its layout is measured in.
    fn devices_lights_work(&self) -> bool {
        false
    }

    fn devices_switch(&self) -> bool {
        self.devices.switch.load(Ordering::SeqCst)
    }

    fn devices_set_switch(&self, on: bool) -> CmdResult<()> {
        self.devices.set_switch(on);
        Ok(())
    }

    fn devices_provider(&self) -> DeviceProvider {
        lock(&self.devices.provider).clone()
    }

    fn devices_engine_channel(&self) -> Option<ChannelRef> {
        Some(live())
    }

    fn devices_support(&self, id: &DeviceId) -> Option<DeviceSupport> {
        if id.vendor != VIRPIL_LIKE {
            return None;
        }
        let (status, leds) = match id.product {
            UNTESTED_PRODUCT => (DeviceSupportStatus::Untested, 8),
            _ => (DeviceSupportStatus::Unknown, 0),
        };
        Some(DeviceSupport {
            plugin: crate::devices::VIRPIL_ID.into(),
            status,
            model: (status == DeviceSupportStatus::Untested).then(|| "older-grip".into()),
            leds,
            report_len: None,
            frames: 0,
            resets: 0,
            last_error: (id.product == NO_ACCESS_PRODUCT).then(|| "permission".into()),
            tried: lock(&self.devices.tried).contains(id),
            lights_work: false,
        })
    }

    fn devices_set_tried(&self, id: &DeviceId, on: bool) -> CmdResult<()> {
        if id.vendor != VIRPIL_LIKE || id.product != UNTESTED_PRODUCT {
            return Err(crate::devices::ops::invalid(
                "This device has nothing to try.",
            ));
        }
        let mut t = lock(&self.devices.tried);
        if on {
            t.insert(id.clone());
        } else {
            t.remove(id);
        }
        Ok(())
    }

    fn devices_pick_save(&self, file_name: &str) -> Option<std::path::PathBuf> {
        Some(std::path::PathBuf::from(format!(
            "mock-layouts/{file_name}"
        )))
    }

    fn devices_pick_open(&self) -> Option<std::path::PathBuf> {
        lock(&self.devices.open_path)
            .clone()
            .map(std::path::PathBuf::from)
    }

    fn devices_write_file(&self, path: &std::path::Path, text: &str) -> CmdResult<()> {
        lock(&self.devices.files).insert(path.display().to_string(), text.to_string());
        Ok(())
    }

    fn devices_read_file(&self, path: &std::path::Path, limit: u64) -> CmdResult<String> {
        let text = lock(&self.devices.files)
            .get(&path.display().to_string())
            .cloned()
            .ok_or_else(|| {
                crate::contract::types::AppError::new(
                    crate::contract::types::ErrorCode::NotFound,
                    format!("{} not found", path.display()),
                )
            })?;
        if text.len() as u64 > limit {
            return Err(crate::devices::ops::invalid(
                "A layout file is at most 64 KiB.",
            ));
        }
        Ok(text)
    }
}
