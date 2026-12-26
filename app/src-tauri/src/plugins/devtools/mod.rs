//! Developer tools as a built-in plugin: the Dev screens (Explorer, Datasets, Diff, Files) and
//! the developer-only settings. Its switch is Developer mode's (app.json
//! `dev.developer_mode`), so 1.x users keep theirs; nothing runs in it: the explorer and
//! asset workers start when a screen asks, and switching off stops them
//! (`save_settings`).
//!
//! Options: `model_exports` and `sound_exports`, off by default. A settings folder from
//! before them takes Developer mode's value for both (`ConfigOptions::set_legacy`), so the
//! export buttons stay for whoever had them.

use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};

use super::{BackendLink, DEVTOOLS_MANIFEST, backend};

/// The options whose buttons it shows (its manifest's `[settings]`).
pub const MODEL_EXPORTS: &str = "model_exports";
pub const SOUND_EXPORTS: &str = "sound_exports";
pub const OPTIONS: [&str; 2] = [MODEL_EXPORTS, SOUND_EXPORTS];

pub struct DevtoolsPlugin {
    link: BackendLink,
}

impl DevtoolsPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self { link }
    }
}

impl Plugin for DevtoolsPlugin {
    fn manifest(&self) -> &'static str {
        DEVTOOLS_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.developer_mode())
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.set_developer_mode(on)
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

    /// Switched off: `set_developer_mode(false)` already stopped the workers. App exit: the
    /// backend stops them on its own way out.
    fn stop(&self, _why: StopReason) {}
}
