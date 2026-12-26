//! Navigation as a built-in plugin (docs/plans/specs/nav-game-overlay.md).
//!
//! While it is on it guides to one destination ([`crate::navlive`]); its page asks
//! ([`crate::contract::nav`]). The switch is `[experimental] navigation` in `config.toml`; while it
//! is off the commands are refused, nothing runs and the position is forgotten.

use std::sync::{Mutex, PoisonError};

use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};

use super::{BackendLink, NAV_MANIFEST, backend};
use crate::navlive::{self, Clipboard, Pc, Running};

pub struct NavPlugin {
    link: BackendLink,
    running: Mutex<Option<Running>>,
}

impl NavPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self {
            link,
            running: Mutex::default(),
        }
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

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        let Some(b) = backend(&self.link) else {
            return Ok(());
        };
        let run =
            navlive::start(b.nav_host().clone(), ctx, Pc::default()).map_err(PluginError::new)?;
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(run);
        Ok(())
    }

    fn stop(&self, _why: StopReason) {
        let run = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(run);
    }

    /// What it reads; never where the player is or wants to go.
    fn activity(&self) -> Option<String> {
        let b = backend(&self.link)?;
        Some(
            match b.nav_host().clipboard() {
                Clipboard::Off => "The clipboard is not read",
                Clipboard::Waiting => "Reads the clipboard when the game runs",
                Clipboard::Reading => "Reads the clipboard for /showlocation",
                Clipboard::Missing => "The clipboard cannot be read on this desktop",
            }
            .into(),
        )
    }
}
