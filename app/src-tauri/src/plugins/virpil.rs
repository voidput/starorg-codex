//! Virpil LEDs as a built-in (docs/plans/specs/v2-virpil-leds.md): the crate's plugin with the
//! app feature `virpil`, a stand-in with the same manifest without it. Its switch is
//! `[experimental] devices` (devices spec Open 3), off unless the user turns it on.
//!
//! The crate lights nothing yet: its byte layout is not measured in (`Layout::MEASURED` is
//! `None`), so Virpil devices are listed as "not supported yet" and nothing is sent to them.

use std::sync::Arc;

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome,
};
use starorg_plugin_host::Registry;

use super::{BackendLink, backend};
use crate::devices::{DevicesRuntime, VIRPIL_MANIFEST};

fn get(link: &BackendLink) -> bool {
    backend(link).is_some_and(|b| b.devices_switch())
}

fn set(link: &BackendLink, on: bool) -> Result<(), String> {
    let b = backend(link).ok_or("the app is not ready")?;
    b.devices_set_switch(on).map_err(|e| e.message)?;
    if !on {
        // Before the host takes the driver away: the engine gives every light back itself.
        b.devices_runtime().switched_off();
    }
    b.devices_runtime().wake();
    Ok(())
}

/// Registers Virpil LEDs: the real plugin over the app's device registry with the `virpil`
/// feature (unavailable in the Store flavour), else a stand-in that says why it is not here.
pub fn register(r: &mut Registry, link: &BackendLink, devices: &DevicesRuntime) {
    #[cfg(feature = "virpil")]
    {
        let (g, s) = (link.clone(), link.clone());
        let plugin = Arc::new(
            starorg_plugin_virpil::VirpilPlugin::new(
                devices.registry().clone(),
                starorg_plugin_virpil::Switch {
                    get: Arc::new(move || get(&g)),
                    set: Arc::new(move |on| set(&s, on)),
                },
            )
            .with_availability(crate::devices::availability()),
        );
        devices.set_virpil(plugin.clone());
        r.register_builtin(plugin);
    }
    #[cfg(not(feature = "virpil"))]
    {
        let _ = devices;
        r.register_builtin(Arc::new(StandIn { link: link.clone() }));
    }
}

/// Virpil LEDs in a build without the `virpil` feature: its manifest and switch, never
/// started.
pub struct StandIn {
    link: BackendLink,
}

impl Plugin for StandIn {
    fn manifest(&self) -> &'static str {
        VIRPIL_MANIFEST
    }

    fn availability(&self) -> Availability {
        crate::devices::availability()
    }

    fn enabled(&self) -> bool {
        get(&self.link)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        set(&self.link, on).map_err(PluginError::new)?;
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Err(PluginError::new(
            "Virpil LEDs are not part of this version.",
        ))
    }

    fn stop(&self, _why: StopReason) {}
}
