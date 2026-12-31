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
    options: &std::sync::Arc<crate::plugins::options::ConfigOptions>,
    dialogs: &super::DialogSlot,
) -> PluginRuntime {
    let rt = PluginRuntime::builtins(
        telemetry.signal_bus().clone(),
        devices,
        Some(dirs.data.join("plugins")),
        Some(options.clone()),
    );
    rt.set_dialogs(dialogs.clone());
    rt
}

/// Plugin options in config.toml (`[plugins."<id>"]`), under the backend's config lock.
/// Developer tools' exports take Developer mode's saved value until their table exists.
pub(super) fn options(
    dirs: &starorg_core::appdirs::AppDirs,
    config_writes: &std::sync::Arc<std::sync::Mutex<()>>,
    developer_mode: bool,
) -> std::sync::Arc<crate::plugins::options::ConfigOptions> {
    let o = crate::plugins::options::ConfigOptions::new(dirs.clone(), config_writes.clone());
    o.set_legacy(
        crate::plugins::DEVTOOLS_ID,
        &crate::plugins::devtools::OPTIONS,
        developer_mode,
    );
    std::sync::Arc::new(o)
}

impl PluginBackend for RealBackend {
    fn plugins_host(&self) -> &starorg_plugin_host::Host {
        self.plugins.host()
    }

    fn plugins_attach(&self, b: std::sync::Weak<dyn crate::contract::Backend>) {
        self.plugins.attach(b);
    }

    fn plugins_packages(&self) -> Option<&dyn crate::contract::plugins::PluginPackages> {
        self.plugins.packages()
    }
}

impl RealBackend {
    /// The plugin host and its backend link (the app attaches the shared backend once).
    pub fn plugins_runtime(&self) -> &PluginRuntime {
        &self.plugins
    }
}
