//! Virpil LEDs, the first device plugin of the 2.x framework (spec:
//! `docs/plans/specs/v2-virpil-leds.md`).
//!
//! - [`proto`]: the only module that builds a report: three commands, the identity reply.
//! - [`table`]: the device table (`data/devices.toml`) and the step from identity codes to a
//!   model, a family or unknown.
//! - [`session`]: one open device, the [`starorg_devices::DeviceDriver`] the registry runs.
//! - [`VirpilPlugin`]: the built-in plugin; while it runs its driver is in the device registry.
//!
//! The byte values no spec in the repository gives (command bytes, the identity address and
//! reply offsets, the LED bit order) are not here: [`proto::Layout::MEASURED`] is `None` until
//! the owner moves them in, and until then the driver lists Virpil devices as "not supported
//! yet" and sends nothing to them.

pub mod proto;
pub mod session;
pub mod table;

#[cfg(test)]
mod plugin_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
pub(crate) mod testing;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use starorg_devices::{DeviceId, DriverSpec, HidGrant, HidMatch, MsClock, Registry};
use starorg_plugin_api::{
    Availability, Manifest, Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome,
};

use crate::proto::{INTERFACE, Layout, USAGE_PAGE, VENDOR};
use crate::session::{Diag, Env, Session, Shared};
use crate::table::Table;

/// The plugin id.
pub const ID: &str = "tools.starorg.virpil";
/// The manifest, compiled in.
pub const MANIFEST: &str = include_str!("../plugin.toml");

/// Reads and changes the user's switch where it lives (the app's `[experimental] devices`
/// key, spec Open 10). The app gives both functions.
#[derive(Clone)]
pub struct Switch {
    pub get: Arc<dyn Fn() -> bool + Send + Sync>,
    pub set: Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>,
}

impl Switch {
    /// A switch kept in memory, off at first (tests, the app's mock).
    pub fn memory() -> Switch {
        let on = Arc::new(AtomicBool::new(false));
        let o = on.clone();
        Switch {
            get: Arc::new(move || on.load(Ordering::SeqCst)),
            set: Arc::new(move |v| {
                o.store(v, Ordering::SeqCst);
                Ok(())
            }),
        }
    }
}

/// The interfaces the driver opens: vendor `0x3344`, usage page `0xFF00`, and interface 1
/// where the OS gives an interface number (`-1`: it gives none, the usage page alone holds).
pub fn matches() -> Vec<HidMatch> {
    [Some(INTERFACE), Some(-1)]
        .into_iter()
        .map(|interface| HidMatch {
            vendor: VENDOR,
            product: None,
            usage_page: USAGE_PAGE,
            interface,
        })
        .collect()
}

/// The manifest's `hid` grant.
pub fn grants() -> Vec<HidGrant> {
    Manifest::parse(MANIFEST)
        .map(|m| m.capabilities.hid.iter().map(HidGrant::from).collect())
        .unwrap_or_default()
}

/// The built-in plugin. While it runs, its driver is in the device registry; stopping it
/// (switch off, provider paused, failure, app exit) removes the driver, which releases every
/// device it opened (a reset where we had written) and closes it.
pub struct VirpilPlugin {
    registry: Registry,
    switch: Switch,
    availability: Availability,
    layout: Option<Layout>,
    table: Arc<Table>,
    shared: Mutex<Arc<Shared>>,
    clock: MsClock,
    sleep: Arc<dyn Fn(std::time::Duration) + Send + Sync>,
}

impl VirpilPlugin {
    /// With the measured layout (none yet), the built-in table and the system clock.
    pub fn new(registry: Registry, switch: Switch) -> VirpilPlugin {
        let start = std::time::Instant::now();
        VirpilPlugin {
            registry,
            switch,
            availability: Availability::Available,
            layout: Layout::MEASURED,
            table: Arc::new(Table::builtin()),
            shared: Mutex::new(Arc::new(Shared::default())),
            clock: Arc::new(move || start.elapsed().as_millis() as u64),
            sleep: Arc::new(std::thread::sleep),
        }
    }

    /// `Unavailable` in a build that cannot use it (the Store flavour, spec Open 7).
    pub fn with_availability(mut self, a: Availability) -> VirpilPlugin {
        self.availability = a;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_layout(mut self, layout: Option<Layout>) -> VirpilPlugin {
        self.layout = layout;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_table(mut self, table: Table) -> VirpilPlugin {
        self.table = Arc::new(table);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_timing(
        mut self,
        clock: MsClock,
        sleep: Arc<dyn Fn(std::time::Duration) + Send + Sync>,
    ) -> VirpilPlugin {
        self.clock = clock;
        self.sleep = sleep;
        self
    }

    fn shared(&self) -> Arc<Shared> {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The driver spec for one run, with the plugin's storage for the marker.
    pub fn driver(&self, storage: Option<starorg_plugin_api::Storage>) -> DriverSpec {
        let env = Env {
            layout: self.layout,
            table: self.table.clone(),
            storage,
            shared: self.shared(),
            sleep: self.sleep.clone(),
            clock: self.clock.clone(),
        };
        DriverSpec {
            owner: ID.to_string(),
            grants: grants(),
            matches: matches(),
            make: Arc::new(move || Box::new(Session::new(env.clone()))),
        }
    }

    /// "Try this device" answered yes (or taken back): an untested device is driven from now
    /// on, for this run of the plugin.
    pub fn set_tried(&self, id: &DeviceId, on: bool) {
        self.shared().set_tried(id, on);
    }

    /// Whether "Try this device" was answered yes for this device in this run.
    pub fn tried(&self, id: &DeviceId) -> bool {
        self.shared().tried(id)
    }

    /// Whether the driver can send anything at all: false until the owner moves the measured
    /// byte layout in ([`Layout::MEASURED`]). Until then no Virpil light changes.
    pub fn lights_work(&self) -> bool {
        self.layout.is_some()
    }

    /// The diagnostics lines, one per device, without serials.
    pub fn diagnostics(&self) -> Vec<(String, Diag)> {
        self.shared().diagnostics()
    }
}

impl Plugin for VirpilPlugin {
    fn manifest(&self) -> &'static str {
        MANIFEST
    }

    fn availability(&self) -> Availability {
        self.availability.clone()
    }

    fn enabled(&self) -> bool {
        (self.switch.get)()
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        (self.switch.set)(on).map_err(PluginError::new)?;
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        // Without storage there is no marker, and without the marker nothing is written.
        let storage = ctx
            .storage()
            .map_err(|e| PluginError::new(format!("no plugin storage: {}", e.why)))?;
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(Shared::default());
        self.registry
            .add_driver(self.driver(Some(storage)))
            .map_err(PluginError::new)
    }

    fn stop(&self, _why: StopReason) {
        self.registry.remove_driver(ID);
    }
}
