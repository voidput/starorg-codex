//! Joystick slots as a built-in plugin (docs/plans/specs/v2-plugin-host.md, "Built so far").
//!
//! It runs nothing: its page asks ([`crate::contract::joysticks`]) and the backend reads two
//! files then. The switch is `[experimental] joystick_slots` in `config.toml`; while it is off
//! the commands are refused, so nothing is read. No text here names a stick: the plugin list
//! and the diagnostics report carry this plugin's id and state only.

use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};

use super::{BackendLink, JOYSTICKS_MANIFEST, backend};

pub struct JoysticksPlugin {
    link: BackendLink,
}

impl JoysticksPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self { link }
    }
}

impl Plugin for JoysticksPlugin {
    fn manifest(&self) -> &'static str {
        JOYSTICKS_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.joysticks_switch())
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.joysticks_set_switch(on)
                .map_err(|e| PluginError::new(e.message))?;
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }

    fn stop(&self, _why: StopReason) {}
}
