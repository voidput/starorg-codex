//! Navigation as a built-in plugin (docs/plans/specs/nav-game-overlay.md).
//!
//! It runs nothing: its page asks ([`crate::contract::nav`]). The switch is
//! `[experimental] navigation` in `config.toml`; while it is off the command is refused.

use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};

use super::{BackendLink, NAV_MANIFEST, backend};

pub struct NavPlugin {
    link: BackendLink,
}

impl NavPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self { link }
    }
}

impl Plugin for NavPlugin {
    fn manifest(&self) -> &'static str {
        NAV_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.nav_switch())
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.nav_set_switch(on)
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
