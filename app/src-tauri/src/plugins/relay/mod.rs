//! The telemetry relay as a built-in plugin (docs/plans/specs/telemetry-relay.md, "As a
//! plugin").
//!
//! A wrapper over the relay host, as the bridge's: the switch is `[relay] enabled`, and
//! changing it here is Start sharing and Stop sharing, the same command the Sharing screen
//! calls (`set_relay_settings`). `start` and `stop` change nothing: what is sent, when and
//! whether at all stays with [`crate::relay::RelayHost`], so the host's own passes can never
//! start a share.
//!
//! - Switching on needs what Start sharing needs (address, room, its password or invite, a
//!   sign-in, a kind of data). While anything is missing, or not known without opening the
//!   keyring, the answer is "needs setup" and nothing changes.
//! - The row's state is the relay's own ([`RelayFacts`]): `running` only while connected,
//!   every other state a reason with a fixed text. The relay's words, the room, the names and
//!   every secret stay out; the address's host and the kinds of data are named.
//! - Without the `relay` feature the plugin is unavailable and reads nothing.

use std::sync::mpsc;
use std::time::Duration;

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginError, Readiness, Reason, SetupTarget, StopReason,
    SwitchOutcome, Unavailable,
};

use super::{BackendLink, RELAY_MANIFEST, RELAY_SETUP, backend};
use crate::contract::relay::{RelayBlock, RelaySettingsRequest};
use crate::relay::RelayFacts;

/// The longest the switch waits for a save. A stop has ended the connection by then; only the
/// write may still wait behind a keyring prompt, and the plugin host must not wait with it.
const SAVE_WAIT: Duration = Duration::from_secs(3);

pub struct RelayPlugin {
    link: BackendLink,
    available: bool,
}

impl RelayPlugin {
    /// `available`: sharing is part of this build ([`crate::relay::RELAY_AVAILABLE`]).
    pub fn new(link: BackendLink, available: bool) -> Self {
        Self { link, available }
    }

    fn facts(&self) -> Option<RelayFacts> {
        // Not in this build: neither config.toml nor anything else is read for the relay.
        if !self.available {
            return None;
        }
        backend(&self.link).map(|b| b.relay_host().facts())
    }
}

/// A missing piece in a few words (`NEED_WORD` in `app/src/lib/relay.ts`).
fn need(b: RelayBlock) -> Option<(&'static str, &'static str)> {
    Some(match b {
        RelayBlock::NoAddress => ("no_address", "the relay address"),
        RelayBlock::NoRoom => ("no_room", "the room"),
        RelayBlock::NoDoor => ("no_door", "the room password or an invite"),
        RelayBlock::SignedOut => ("signed_out", "a sign-in to this relay"),
        RelayBlock::NoGroups => ("no_groups", "at least one kind of data"),
        RelayBlock::TelemetryOff | RelayBlock::NotLive | RelayBlock::RelayOff => return None,
    })
}

/// What must be filled in before sharing can send, in the order the user fills it in.
fn missing(f: &RelayFacts) -> Vec<(&'static str, &'static str)> {
    [
        RelayBlock::NoAddress,
        RelayBlock::NoRoom,
        RelayBlock::NoDoor,
        RelayBlock::SignedOut,
        RelayBlock::NoGroups,
    ]
    .into_iter()
    .filter(|b| f.blocked_by.contains(b))
    .filter_map(need)
    .collect()
}

/// The row's condition from the relay's own state.
pub fn readiness_of(f: &RelayFacts) -> Readiness {
    use starorg_relay::Status as S;
    let blocked = |code: &str, text: String| {
        Readiness::Blocked(Reason::new(code, text).with_fix(SetupTarget::new(RELAY_SETUP)))
    };
    let host = f.host.as_deref().unwrap_or("the relay");
    match &f.publisher {
        // First: whatever else reads as missing, data is going out.
        S::Connected { .. } => return Readiness::Ready,
        S::Connecting => return blocked("connecting", format!("connecting to {host}")),
        S::Waiting => {
            return blocked(
                "in_lobby",
                format!("waiting for someone in the room at {host} to let you in"),
            );
        }
        S::NeedsSignIn => {
            return blocked(
                "sign_in_expired",
                format!("the sign-in to {host} has ended: sign in again. Nothing is sent"),
            );
        }
        S::Replaced => {
            return blocked(
                "error_replaced",
                "another connection of your account took over: retry to share from here again. \
                 Nothing is sent"
                    .into(),
            );
        }
        // The relay's own words stay on the Sharing screen: they may name anyone.
        S::Refused { .. } => {
            return blocked(
                "error_refused",
                format!(
                    "the relay {host} refused the connection: check the room and its password, then retry. \
                     Nothing is sent"
                ),
            );
        }
        S::Unreachable { .. } => {
            return blocked(
                "error_unreachable",
                format!("cannot reach {host}, trying again by itself. Nothing is sent"),
            );
        }
        S::Off => {}
    }
    let missing = missing(f);
    if let Some((code, _)) = missing.first() {
        let words: Vec<&str> = missing.iter().map(|(_, w)| *w).collect();
        return blocked(
            code,
            format!("still needed: {}. Nothing is sent", words.join(", ")),
        );
    }
    if !f.live {
        return blocked(
            "waiting_for_game",
            "waiting for Live telemetry to stream the game. Nothing is sent until then".into(),
        );
    }
    blocked("starting", format!("about to connect to {host}"))
}

impl Plugin for RelayPlugin {
    fn manifest(&self) -> &'static str {
        RELAY_MANIFEST
    }

    fn availability(&self) -> Availability {
        if self.available {
            Availability::Available
        } else {
            Availability::Unavailable(Unavailable::NotInThisBuild)
        }
    }

    fn enabled(&self) -> bool {
        self.facts().is_some_and(|f| f.settings.enabled)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        let (Some(f), Some(b)) = (self.facts(), backend(&self.link)) else {
            return Ok(SwitchOutcome::Done);
        };
        if f.settings.enabled == on {
            return Ok(SwitchOutcome::Done);
        }
        if on && (!f.secrets_known || !missing(&f).is_empty()) {
            return Ok(SwitchOutcome::NeedsSetup(SetupTarget::new(RELAY_SETUP)));
        }
        let mut settings = f.settings;
        settings.enabled = on;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("starorg-relay-switch".into())
            .spawn(move || {
                let _ = tx.send(b.set_relay_settings(RelaySettingsRequest {
                    settings,
                    password: None,
                }));
            })
            .map_err(|_| PluginError::new("the app could not start the save; try again"))?;
        match rx.recv_timeout(SAVE_WAIT) {
            Ok(Err(e)) => Err(PluginError::new(e.message)),
            // Still saving: the row follows when it is done (`RelayHost::set_on_change`).
            Ok(Ok(_)) | Err(_) => Ok(SwitchOutcome::Done),
        }
    }

    fn readiness(&self) -> Readiness {
        self.facts().map_or(Readiness::Ready, |f| readiness_of(&f))
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }

    fn stop(&self, _why: StopReason) {}

    fn activity(&self) -> Option<String> {
        let f = self.facts()?;
        Some(format!(
            "Sharing with {}: {}",
            f.host.as_deref().unwrap_or("the relay"),
            f.sends
        ))
    }

    fn setup(&self) -> Option<SetupTarget> {
        self.available.then(|| SetupTarget::new(RELAY_SETUP))
    }
}

#[cfg(test)]
mod tests;
