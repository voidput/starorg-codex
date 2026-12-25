//! The telemetry bridge as a built-in plugin (docs/plans/specs/v2-bridge-and-mcp-plugins.md,
//! section 2, the switch and state half of B9).
//!
//! A wrapper over the backend. The switch is `[bridge] enabled`, saved by the same code as
//! Settings' bridge section; the server and its stream still follow `telemetry_bridge_sync`,
//! as in 1.x, so `start` and `stop` here change nothing. The row maps the server's facts onto
//! the host's states (section 2.6): a port that cannot be used is the bridge's own waiting
//! reason; any other failed start is `failed`.

use std::sync::{Mutex, PoisonError};

use starorg_plugin_api::{
    Plugin, PluginCtx, PluginError, Readiness, Reason, Report, SetupTarget, StopReason,
    SwitchOutcome,
};

use super::{BRIDGE_MANIFEST, BRIDGE_SETUP, BackendLink, backend};
use crate::contract::Backend;

pub struct BridgePlugin {
    link: BackendLink,
    /// The context of the current start: a server failure found later is reported through it.
    ctx: Mutex<Option<PluginCtx>>,
}

impl BridgePlugin {
    pub fn new(link: BackendLink) -> Self {
        Self {
            link,
            ctx: Mutex::new(None),
        }
    }
}

fn blocked(code: &str, text: String) -> Readiness {
    Readiness::Blocked(Reason::new(code, text).with_fix(SetupTarget::new(BRIDGE_SETUP)))
}

/// A port Settings would refuse (typed into `config.toml` by hand): the reason, else `None`.
fn port_problem(b: &dyn Backend) -> Option<String> {
    let prefs = b.telemetry_bridge_prefs();
    let live = b.telemetry_status().ok()?.settings.port;
    (prefs.port != 0)
        .then(|| crate::contract::telemetry::bridge_port_problem(prefs.port, live))
        .flatten()
}

/// The last start failed for another cause than the port: its text.
fn failure(b: &dyn Backend) -> Option<String> {
    let st = b.telemetry_host().bridge().status();
    st.error.filter(|_| st.port.is_none() && !st.port_in_use)
}

impl Plugin for BridgePlugin {
    fn manifest(&self) -> &'static str {
        BRIDGE_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.telemetry_bridge_prefs().enabled)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        let Some(b) = backend(&self.link) else {
            return Ok(SwitchOutcome::Done);
        };
        let prefs = starorg_core::config::BridgePrefs {
            enabled: on,
            ..b.telemetry_bridge_prefs()
        };
        b.telemetry_bridge_save(prefs)
            .map_err(|e| PluginError::new(e.message))?;
        // As Settings' bridge section: the server follows the switch at once. A stream that
        // does not start is Activity's line, as there.
        if let Err(e) = b.telemetry_bridge_sync() {
            b.telemetry_bridge_activity(
                &format!("Telemetry bridge: stream not started: {}", e.message),
                true,
            );
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        let Some(b) = backend(&self.link) else {
            return Readiness::Ready;
        };
        if let Some(p) = port_problem(b.as_ref()) {
            return blocked("port_not_usable", p);
        }
        let st = b.telemetry_host().bridge().status();
        if st.port.is_none() && st.port_in_use {
            let text = st
                .error
                .unwrap_or_else(|| "The bridge's port is in use by another program.".into());
            return blocked("port_in_use", text);
        }
        Readiness::Ready
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        if let Some(e) = backend(&self.link).and_then(|b| failure(b.as_ref())) {
            return Err(PluginError::new(e));
        }
        *self.ctx.lock().unwrap_or_else(PoisonError::into_inner) = Some(ctx);
        Ok(())
    }

    fn stop(&self, _why: StopReason) {
        self.ctx
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    fn activity(&self) -> Option<String> {
        let b = backend(&self.link)?;
        if let Some(e) = failure(b.as_ref()) {
            // The server failed after the start: the host marks the row stopped.
            if let Some(ctx) = &*self.ctx.lock().unwrap_or_else(PoisonError::into_inner) {
                ctx.report(Report::Failed(e));
            }
            return None;
        }
        b.telemetry_host()
            .bridge()
            .status()
            .port
            .map(|p| format!("Listening on port {p}"))
    }

    fn setup(&self) -> Option<SetupTarget> {
        Some(SetupTarget::new(BRIDGE_SETUP))
    }
}
