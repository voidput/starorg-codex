//! Device lights on the real backend (docs/plans/specs/v2-devices-and-bindings.md, D12): the
//! channel's `profile.toml`, `[experimental] devices` in `config.toml`, Live telemetry's row
//! from the plugin host, and the native dialogs for layout files.

use std::path::PathBuf;

use starorg_core::config::Config;
use starorg_plugin_api::{PluginState, ProviderState, WaitCause};

use super::dialogs::FileFilter;
use super::{RealBackend, io};
use crate::contract::devices::*;
use crate::contract::plugins::PluginBackend;
use crate::contract::types::{ChannelRef, CmdResult};
use crate::devices::DevicesRuntime;
use crate::plugins::{TELEMETRY_ID, TELEMETRY_SETUP};

const LAYOUT_FILTER: FileFilter = FileFilter {
    name: "Light layout",
    extensions: &["toml"],
};

/// The real backend's device runtime over the system's HID devices (none without the
/// `virpil` feature), on the telemetry host's signal bus.
pub(super) fn runtime(telemetry: &crate::telemetry::TelemetryHost) -> DevicesRuntime {
    runtime_over(crate::devices::system_registry(), telemetry)
}

fn runtime_over(
    registry: starorg_devices::Registry,
    telemetry: &crate::telemetry::TelemetryHost,
) -> DevicesRuntime {
    DevicesRuntime::new(registry, telemetry.signal_bus().clone())
}

impl RealBackend {
    /// Device lights over another registry (tests: the mock transport, or none at all).
    pub fn with_device_registry(mut self, registry: starorg_devices::Registry) -> Self {
        self.devices = runtime_over(registry, &self.telemetry);
        self.plugins = super::plugins::runtime(
            &self.telemetry,
            &self.devices,
            self.dirs(),
            &self.plugin_options,
            &self.cfg.dialogs,
        );
        self
    }
}

/// Live telemetry's plugin row as the device screen shows it.
pub fn provider_of(host: &starorg_plugin_host::Host) -> DeviceProvider {
    let list = host.list();
    let Some(row) = list.plugins.iter().find(|p| p.id == TELEMETRY_ID) else {
        return DeviceProvider {
            state: DeviceProviderState::Off,
            reason: None,
            setup: Some(TELEMETRY_SETUP.into()),
        };
    };
    let (state, reason) = match &row.state {
        PluginState::Running => (DeviceProviderState::Running, None),
        PluginState::Off => (DeviceProviderState::Off, None),
        PluginState::Waiting(WaitCause::Own(r)) => {
            (DeviceProviderState::Waiting, Some(r.text.clone()))
        }
        PluginState::Waiting(WaitCause::Provider { state, reason, .. }) => (
            match state {
                ProviderState::Off => DeviceProviderState::Off,
                ProviderState::Failed => DeviceProviderState::Failed,
                ProviderState::Unavailable => DeviceProviderState::Unavailable,
                ProviderState::Waiting => DeviceProviderState::Waiting,
            },
            reason.as_ref().map(|r| r.text.clone()),
        ),
        PluginState::Failed { text } => (DeviceProviderState::Failed, Some(text.clone())),
        PluginState::Unavailable(_) => (DeviceProviderState::Unavailable, None),
    };
    DeviceProvider {
        state,
        reason,
        setup: Some(TELEMETRY_SETUP.into()),
    }
}

impl DeviceBackend for RealBackend {
    fn devices_runtime(&self) -> &DevicesRuntime {
        &self.devices
    }

    /// By the install's folder: an install has one id before it is registered and another after.
    fn devices_channel_key(&self, ch: &ChannelRef) -> String {
        self.resolve(ch)
            .ok()
            .and_then(|f| Some(Self::profile_key(&f, f.channel(&ch.channel).ok()?)))
            .unwrap_or_else(|| format!("{}/{}", ch.install, ch.channel))
    }

    fn devices_profile(&self, ch: &ChannelRef) -> CmdResult<toml::Table> {
        let f = self.resolve(ch)?;
        let c = f.channel(&ch.channel)?;
        Ok(self.profile_file_held(&f, c)?.table)
    }

    fn devices_profile_save(&self, ch: &ChannelRef, table: &toml::Table) -> CmdResult<()> {
        let mut f = self.resolve(ch)?;
        self.register(&mut f)?;
        let c = f.channel(&ch.channel)?;
        // The file as it is now, with `[devices]` from `table`: every other key stays.
        let mut file = self.profile_file_held(&f, c)?;
        match table.get("devices") {
            Some(d) => {
                file.table.insert("devices".into(), d.clone());
            }
            None => {
                file.table.remove("devices");
            }
        }
        file.save(&self.data_dir(&f, c)).map_err(io)
    }

    fn devices_availability(&self) -> DevicesAvailability {
        crate::devices::availability_name(&crate::devices::availability())
    }

    fn devices_lights_work(&self) -> bool {
        #[cfg(feature = "virpil")]
        return self.devices.virpil().is_some_and(|p| p.lights_work());
        #[cfg(not(feature = "virpil"))]
        false
    }

    fn devices_switch(&self) -> bool {
        crate::devices::switch_of(&self.config())
    }

    fn devices_set_switch(&self, on: bool) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        crate::devices::set_switch(&mut cfg, on);
        cfg.save(self.dirs()).map_err(io)
    }

    fn devices_provider(&self) -> DeviceProvider {
        provider_of(self.plugins_host())
    }

    fn devices_engine_channel(&self) -> Option<ChannelRef> {
        use crate::contract::telemetry::TelemetryBackend;
        self.telemetry.target().or_else(|| {
            self.telemetry_status()
                .ok()
                .and_then(|st| self.telemetry_background_pick(&st))
        })
    }

    #[cfg(feature = "virpil")]
    fn devices_support(&self, id: &starorg_devices::DeviceId) -> Option<DeviceSupport> {
        crate::devices::virpil_support(&self.devices, id)
    }

    #[cfg(feature = "virpil")]
    fn devices_set_tried(&self, id: &starorg_devices::DeviceId, on: bool) -> CmdResult<()> {
        crate::devices::virpil_set_tried(&self.devices, id, on)
    }

    fn devices_pick_save(&self, file_name: &str) -> Option<PathBuf> {
        self.cfg
            .dialogs
            .get()?
            .save_file("Export the light layout", file_name, LAYOUT_FILTER)
    }

    fn devices_pick_open(&self) -> Option<PathBuf> {
        self.cfg
            .dialogs
            .get()?
            .pick_file("Import a light layout", LAYOUT_FILTER)
    }

    fn devices_write_file(&self, path: &std::path::Path, text: &str) -> CmdResult<()> {
        self.layout_write(path, text)
    }

    fn devices_read_file(&self, path: &std::path::Path, limit: u64) -> CmdResult<String> {
        self.layout_read(path, limit)
    }
}

impl RealBackend {
    fn layout_write(&self, path: &std::path::Path, text: &str) -> CmdResult<()> {
        starorg_core::fsutil::write_atomic(path, text.as_bytes()).map_err(io)
    }

    fn layout_read(&self, path: &std::path::Path, limit: u64) -> CmdResult<String> {
        let bytes = starorg_core::fsutil::read_limited(path, limit)
            .map_err(io)?
            .ok_or_else(|| {
                crate::contract::types::AppError::new(
                    crate::contract::types::ErrorCode::NotFound,
                    format!("{} not found", path.display()),
                )
            })?;
        String::from_utf8(bytes)
            .map_err(|_| crate::devices::ops::invalid("This is not a light layout file."))
    }
}

impl RealBackend {
    pub(super) fn profile_key(f: &super::Found, ch: &starorg_core::discovery::Channel) -> String {
        format!("{}/{}", f.install.root.display(), ch.name)
    }

    /// Every writer of a channel's `profile.toml` takes this for its whole load, change and
    /// save (see [`DevicesRuntime::profile_lock`]).
    pub(super) fn profile_lock(
        &self,
        f: &super::Found,
        ch: &starorg_core::discovery::Channel,
    ) -> std::sync::Arc<std::sync::Mutex<()>> {
        self.devices.profile_lock(&Self::profile_key(f, ch))
    }
}
