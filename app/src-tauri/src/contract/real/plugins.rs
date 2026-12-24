//! The Plugins list on the real backend (docs/plans/specs/v2-plugin-host.md, section 9): one
//! host, built with the other hosts in [`RealBackend::new`] on the telemetry host's signal
//! bus, sealed before the app's `setup`.

use super::RealBackend;
use crate::contract::plugins::PluginBackend;
use crate::plugins::PluginRuntime;

/// The real backend's plugin host: Live telemetry, the bridge, the MCP server and Virpil LEDs
/// (its storage, the "written to" marker, under `<data>/plugins`).
pub(super) fn runtime(
    telemetry: &crate::telemetry::TelemetryHost,
    devices: &crate::devices::DevicesRuntime,
    dirs: &starorg_core::appdirs::AppDirs,
    config_writes: &std::sync::Arc<std::sync::Mutex<()>>,
) -> PluginRuntime {
    PluginRuntime::builtins(
        telemetry.signal_bus().clone(),
        devices,
        Some(dirs.data.join("plugins")),
        Some(std::sync::Arc::new(
            crate::plugins::options::ConfigOptions::new(dirs.clone(), config_writes.clone()),
        )),
    )
}

impl PluginBackend for RealBackend {
    fn plugins_host(&self) -> &starorg_plugin_host::Host {
        self.plugins.host()
    }

    fn plugins_attach(&self, b: std::sync::Weak<dyn crate::contract::Backend>) {
        self.plugins.attach(b);
    }
}

impl RealBackend {
    /// The plugin host and its backend link (the app attaches the shared backend once).
    pub fn plugins_runtime(&self) -> &PluginRuntime {
        &self.plugins
    }
}
