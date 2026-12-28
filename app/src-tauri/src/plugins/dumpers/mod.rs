//! Dumper's Repo as a built-in plugin (docs/plans/specs/dumpers-repo-upload.md).
//!
//! It runs nothing of its own: "Sync now" and the automatic run are the backend's
//! (`contract/real/dumpers.rs`), and both refuse while the switch is off, so nothing is sent.
//! The switch is `network.dumpers` in `app.json`, the 2.1 Settings switch "Upload blueprints to
//! Dumper's Repo": the plugin reads and writes that one value, so a user who had it on has the
//! plugin on after the update, and there is no second copy to disagree. The sync key stays
//! where it was ([`crate::tokens`], slot `dumpers-repo`).

use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};

use super::{BackendLink, DUMPERS_MANIFEST, backend};

pub struct DumpersPlugin {
    link: BackendLink,
}

impl DumpersPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self { link }
    }
}

impl Plugin for DumpersPlugin {
    fn manifest(&self) -> &'static str {
        DUMPERS_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.dumpers_switch())
    }

    /// Saves `network.dumpers`. Without the backend (not attached yet, or gone) nothing could
    /// be saved: an error, not a success that changed nothing.
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        let b = backend(&self.link).ok_or_else(|| {
            PluginError::new(
                "Dumper's Repo could not be switched: the app is still starting. Try again in a moment.",
            )
        })?;
        b.set_dumpers_switch(on)
            .map_err(|e| PluginError::new(e.message))?;
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }

    fn stop(&self, _why: StopReason) {}

    /// Whether a key is saved; never the key, the account or a blueprint name.
    fn activity(&self) -> Option<String> {
        let b = backend(&self.link)?;
        let key = b.dumpers_status().ok()?.key_set;
        let auto = b.get_settings().is_ok_and(|s| s.network.dumpers_auto);
        Some(
            match (key, auto) {
                (false, _) => "No key saved yet: nothing is sent",
                (true, false) => "Key saved: uploads when you press Sync now",
                (true, true) => "Key saved: sends new blueprints by itself",
            }
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No backend behind the link: switching says so instead of reporting a change it did not
    /// make, and the switch still reads off.
    #[test]
    fn switching_without_the_backend_is_an_error() {
        let p = DumpersPlugin::new(BackendLink::default());
        for on in [true, false] {
            let e = p.set_enabled(on).unwrap_err();
            assert!(e.text.contains("could not be switched"), "{}", e.text);
        }
        assert!(!p.enabled());
    }
}
