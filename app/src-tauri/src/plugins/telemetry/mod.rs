//! Live telemetry as a built-in plugin (docs/plans/specs/v2-telemetry-plugin.md, LT5 and the
//! switch half of LT8).
//!
//! A wrapper over the backend's telemetry half. The switch is `[experimental] telemetry`, read
//! and written by the code that owns it: switching on is never one click (a channel is picked
//! and `USER.cfg` is written), so it answers "needs setup"; switching off is
//! `telemetry_configure` with the switch off, the same path as Settings, which removes the
//! lines from `USER.cfg`.
//!
//! The stream itself still follows `telemetry_bridge_sync` and the screens' holds, as in 1.x:
//! `start`, `stop` and `demand` here change nothing (the hold set of LT7 is not built), so a
//! user who touches nothing sees no change. The host's state is what Live telemetry can serve.

use starorg_plugin_api::{
    Plugin, PluginCtx, PluginError, Readiness, Reason, SetupTarget, StopReason, SwitchOutcome,
};
use starorg_telemetry::live::LinkStatus;

use super::{BackendLink, TELEMETRY_MANIFEST, TELEMETRY_PAUSE_NOTE, TELEMETRY_SETUP, backend};
use crate::contract::telemetry::{CvarState, TelemetryConfigureRequest, TelemetryStatus};
use crate::contract::types::ChannelRef;

pub struct TelemetryPlugin {
    link: BackendLink,
}

impl TelemetryPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self { link }
    }
}

fn blocked(code: &str, text: &str) -> Readiness {
    Readiness::Blocked(Reason::new(code, text).with_fix(SetupTarget::new(TELEMETRY_SETUP)))
}

/// Whether Live telemetry can serve now, from values it already has (spec section 3). Game
/// not running, connecting and unreachable are not reasons: the plugin runs and the game is a
/// signal value. `streaming`: the channel streaming now; `port_question`: the page asks which
/// port to use.
pub fn readiness_of(
    st: &TelemetryStatus,
    streaming: Option<&ChannelRef>,
    link: &LinkStatus,
    port_question: bool,
) -> Readiness {
    if streaming.is_none() && crate::telemetry::background_target(&st.channels, None, &[]).is_none()
    {
        // A channel carries the line but is not offered (older than 5.0), or none does.
        let too_old = st
            .channels
            .iter()
            .any(|c| !c.offered && c.telemetry_line.state == CvarState::Set);
        return if too_old {
            blocked("game_too_old", "game older than 5.0")
        } else {
            blocked("pick_channel", "pick a channel")
        };
    }
    match link {
        LinkStatus::NoSchema { .. } => {
            return blocked("no_schema", "cannot read the game's program file");
        }
        LinkStatus::PassphraseRefused { .. } | LinkStatus::NoPassphraseYet => {
            return blocked("passphrase", "the game refused the passphrase");
        }
        _ => {}
    }
    if port_question {
        return blocked("port_question", "choose which port to use");
    }
    Readiness::Ready
}

impl Plugin for TelemetryPlugin {
    fn manifest(&self) -> &'static str {
        TELEMETRY_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link)
            .and_then(|b| b.telemetry_status().ok())
            .is_some_and(|st| st.settings.enabled)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if on {
            return Ok(SwitchOutcome::NeedsSetup(SetupTarget::new(TELEMETRY_SETUP)));
        }
        let Some(b) = backend(&self.link) else {
            return Ok(SwitchOutcome::Done);
        };
        let st = b
            .telemetry_status()
            .map_err(|e| PluginError::new(e.message))?;
        if !st.settings.enabled {
            return Ok(SwitchOutcome::Done);
        }
        // Settings' own off path: the channel that carries the lines (the one streaming now
        // first), and every other channel released with it.
        let target = b
            .telemetry_host()
            .target()
            .or_else(|| crate::telemetry::background_target(&st.channels, None, &[]));
        let settings = crate::contract::telemetry::TelemetrySettings {
            enabled: false,
            ..st.settings
        };
        b.telemetry_configure(TelemetryConfigureRequest {
            target,
            settings,
            replace_other: false,
        })
        .map_err(|e| PluginError::new(e.message))?;
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        let Some(b) = backend(&self.link) else {
            return Readiness::Ready;
        };
        let Ok(st) = b.telemetry_status() else {
            return Readiness::Ready;
        };
        let host = b.telemetry_host();
        let port_question = host.dial_view().is_some_and(|v| v.port_notice.is_some());
        readiness_of(&st, host.target().as_ref(), &host.link(), port_question)
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }

    fn stop(&self, _why: StopReason) {}

    fn activity(&self) -> Option<String> {
        let b = backend(&self.link)?;
        Some(if b.telemetry_host().target().is_some() {
            "Streaming".into()
        } else {
            "Idle: nothing is using the stream".into()
        })
    }

    fn setup(&self) -> Option<SetupTarget> {
        Some(SetupTarget::new(TELEMETRY_SETUP))
    }

    fn pause_note(&self) -> Option<String> {
        Some(TELEMETRY_PAUSE_NOTE.into())
    }
}
