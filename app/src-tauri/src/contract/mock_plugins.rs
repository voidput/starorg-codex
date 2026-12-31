//! The Plugins list on the mock backend (docs/plans/specs/v2-plugin-host.md, section 9): the
//! real [`starorg_plugin_host::Host`] over scripted plugins, so the samples come from the
//! real state logic. Every state is shown once:
//!
//! - five built-in ids with their real manifests: Live telemetry waiting with "pick a
//!   channel", the bridge waiting on it, the MCP server off, the telemetry relay off (its
//!   setup opens first), Joystick slots, Navigation, Settings backup and Trade log off; Dumper's Repo, the real
//!   plugin over the mock's `network.dumpers` once the backend is attached (off before: the samples);
//! - `com.example.overlay`, stopped after an error; `com.example.lights`, not in this build;
//! - one running pair, `com.example.clock` and `com.example.panel`, which holds it.
//!
//! The switches live in memory and change nothing else in the mock (Live telemetry's own
//! section keeps its own state). All ids beyond the built-ins and all texts are synthetic.

use std::sync::{Arc, Mutex};

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginError, Readiness, Reason, SetupTarget, StopReason,
    SwitchOutcome, Unavailable,
};
use starorg_signals::Bus;

use super::mock::MockBackend;
use super::plugins::PluginBackend;
use crate::plugins::{self as p, PluginRuntime};

/// A scripted plugin: fixed manifest, availability, readiness and start result.
pub struct MockPlugin {
    manifest: &'static str,
    availability: Availability,
    on: Mutex<bool>,
    /// Switching on answers "needs setup" with this anchor (Live telemetry).
    needs_setup: Option<&'static str>,
    readiness: Readiness,
    start_error: Option<&'static str>,
    activity: Option<&'static str>,
    setup: Option<&'static str>,
    note: Option<&'static str>,
}

impl MockPlugin {
    fn new(manifest: &'static str, on: bool) -> Self {
        Self {
            manifest,
            availability: Availability::Available,
            on: Mutex::new(on),
            needs_setup: None,
            readiness: Readiness::Ready,
            start_error: None,
            activity: None,
            setup: None,
            note: None,
        }
    }

    fn switch(&self) -> std::sync::MutexGuard<'_, bool> {
        self.on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Plugin for MockPlugin {
    fn manifest(&self) -> &'static str {
        self.manifest
    }

    fn availability(&self) -> Availability {
        self.availability.clone()
    }

    fn enabled(&self) -> bool {
        *self.switch()
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if on && let Some(t) = self.needs_setup {
            return Ok(SwitchOutcome::NeedsSetup(SetupTarget::new(t)));
        }
        *self.switch() = on;
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        self.readiness.clone()
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        match self.start_error {
            Some(e) => Err(PluginError::new(e)),
            None => Ok(()),
        }
    }

    fn stop(&self, _why: StopReason) {}

    fn activity(&self) -> Option<String> {
        self.activity.map(str::to_owned)
    }

    fn setup(&self) -> Option<SetupTarget> {
        self.setup.map(SetupTarget::new)
    }

    fn pause_note(&self) -> Option<String> {
        self.note.map(str::to_owned)
    }
}

const OVERLAY: &str = r#"
[plugin]
id = "com.example.overlay"
name = "Example overlay"
description = "Shows a synthetic panel in a page of its own."
version = "0.3.0"
api = "1"
kind = ["sink"]
experimental = true

[capabilities]
signals = ["control.*", "alert.*"]
"#;

const LIGHTS: &str = r#"
[plugin]
id = "com.example.lights"
name = "Example lights"
description = "Lights the keys of a synthetic panel."
version = "0.1.0"
api = "1"
kind = ["device"]
"#;

const CLOCK: &str = r#"
[plugin]
id = "com.example.clock"
name = "Example clock"
description = "Ticks once a second for the example panel."
version = "1.0.0"
api = "1"
kind = ["provider"]
"#;

const PANEL: &str = r#"
[plugin]
id = "com.example.panel"
name = "Example panel"
description = "Shows the example clock's ticks."
version = "1.0.0"
api = "1"
kind = ["sink"]

[depends]
requires = ["com.example.clock"]
holds = true

[settings.seconds]
type = "bool"
label = "Show seconds"
help = "Ticks every second instead of every minute."
default = true

[settings.compact]
type = "bool"
label = "Compact"
default = false
"#;

/// The mock host's clock: 2026-12-23T04:26:40Z, so audit times are stable in the samples.
pub const MOCK_CLOCK: u64 = 1_798_000_000;

/// The mock's plugins, in the order they are registered (the host orders them for start).
pub fn scripted() -> Vec<Arc<MockPlugin>> {
    let telemetry = MockPlugin {
        needs_setup: Some(p::TELEMETRY_SETUP),
        readiness: Readiness::Blocked(
            Reason::new("pick_channel", "pick a channel")
                .with_fix(SetupTarget::new(p::TELEMETRY_SETUP)),
        ),
        setup: Some(p::TELEMETRY_SETUP),
        note: Some(p::TELEMETRY_PAUSE_NOTE),
        ..MockPlugin::new(p::TELEMETRY_MANIFEST, true)
    };
    let bridge = MockPlugin {
        setup: Some(p::BRIDGE_SETUP),
        activity: Some("Listening on port 8765"),
        ..MockPlugin::new(p::BRIDGE_MANIFEST, true)
    };
    let mcp = MockPlugin {
        setup: Some(p::MCP_SETUP),
        ..MockPlugin::new(p::MCP_MANIFEST, false)
    };
    // Here in every build, so the samples are one file; the app's own list has it only with the
    // `relay` feature (`plugins::builtin_registry`).
    let relay = MockPlugin {
        needs_setup: Some(p::RELAY_SETUP),
        setup: Some(p::RELAY_SETUP),
        ..MockPlugin::new(p::RELAY_MANIFEST, false)
    };
    let joysticks = MockPlugin::new(p::JOYSTICKS_MANIFEST, false);
    let nav = MockPlugin::new(p::NAV_MANIFEST, false);
    let settings = MockPlugin::new(p::SETTINGS_BACKUP_MANIFEST, false);
    let trades = MockPlugin::new(p::TRADE_LOG_MANIFEST, false);
    let devtools = MockPlugin::new(p::DEVTOOLS_MANIFEST, false);
    let overlay = MockPlugin {
        start_error: Some("the example page could not open its window"),
        ..MockPlugin::new(OVERLAY, true)
    };
    let lights = MockPlugin {
        availability: Availability::Unavailable(Unavailable::NotInThisBuild),
        ..MockPlugin::new(LIGHTS, false)
    };
    let clock = MockPlugin {
        activity: Some("Ticking"),
        ..MockPlugin::new(CLOCK, true)
    };
    let panel = MockPlugin {
        activity: Some("Showing 2 ticks"),
        ..MockPlugin::new(PANEL, true)
    };
    [
        telemetry, bridge, mcp, relay, joysticks, nav, settings, trades, devtools, overlay, lights,
        clock, panel,
    ]
    .into_iter()
    .map(Arc::new)
    .collect()
}

/// A host over [`scripted`] and Dumper's Repo, with its own bus (the mock's stream does not
/// feed it).
pub fn scripted_runtime() -> PluginRuntime {
    let mut r = p::app_registry();
    for plugin in scripted() {
        r.register_builtin(plugin);
    }
    let link = p::BackendLink::default();
    r.register_builtin(Arc::new(p::dumpers::DumpersPlugin::new(link.clone())));
    PluginRuntime::with_options(
        r,
        Bus::new(),
        link,
        starorg_plugin_host::HostOptions {
            clock: Some(Arc::new(|| MOCK_CLOCK)),
            options: Some(Arc::new(crate::plugins::options::MemOptions::default())),
            ..Default::default()
        },
    )
}

impl MockBackend {
    /// The compiled-in plugins over this mock instead of the scripted ones (tests: the old
    /// Settings paths and the Plugins list agree). Attach the shared backend after.
    pub fn with_builtin_plugins(mut self) -> Self {
        // As a new config: the devices switch off too.
        self.devices.set_switch(false);
        let bus = self.telemetry.signal_bus().clone();
        let devices = crate::contract::devices::DeviceBackend::devices_runtime(&self);
        self.plugins = PluginRuntime::builtins(
            bus,
            devices,
            None,
            Some(Arc::new(crate::plugins::options::MemOptions::default())),
        );
        self
    }
}

impl PluginBackend for MockBackend {
    fn plugins_host(&self) -> &starorg_plugin_host::Host {
        self.plugins.host()
    }

    fn plugins_attach(&self, b: std::sync::Weak<dyn super::Backend>) {
        self.plugins.attach(b);
    }

    fn plugins_packages(&self) -> Option<&dyn super::plugins::PluginPackages> {
        self.plugins.packages()
    }
}
