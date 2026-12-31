//! The telemetry relay as a built-in plugin (docs/plans/specs/telemetry-relay.md, "As a
//! plugin").
//!
//! A wrapper over the relay host. The switch is `[relay] plugin`: whether the relay is part of
//! the user's app at all ([`crate::relay::RelayHost::set_plugin`]). Start sharing and Stop
//! sharing are the window's own commands (`set_relay_settings`), never this switch and never
//! the plugin host's passes.
//!
//! - On starts nothing: it shows the relay's parts. Off stops sharing at once and keeps the
//!   address, the room, the password, the sign-in and the groups; nothing of the relay runs or
//!   opens the keyring until it is on again.
//! - The row's state is the relay's own ([`RelayFacts`]): `running` while connected or while
//!   neither sharing nor See my team is started, every other state a reason with a fixed text. The relay's words,
//!   the room, the names and every secret stay out; the address's host and the kinds of data
//!   are named.
//! - Without the `relay` feature (every shipped build since 2.3) it is not registered, so the
//!   Plugins list has no row for it. One built unavailable all the same reads nothing.

use std::sync::mpsc;
use std::time::Duration;

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginError, Readiness, Reason, SetupTarget, StopReason,
    SwitchOutcome, Unavailable,
};

use super::{BackendLink, RELAY_MANIFEST, RELAY_SETUP, backend};
use crate::contract::relay::RelayBlock;
use crate::relay::RelayFacts;
use starorg_relay::Mode;
use starorg_relay::rooms::{NEW_GRANT_REASON, ROOM_ENDED_REASON};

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
    // Seeing the team alone sends nothing: it needs no kind of data.
    .filter(|b| f.settings.enabled || !b.only_sharing())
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
        // The app's own words for a room that is over: checking the password would not help.
        S::Refused { reason } if reason == ROOM_ENDED_REASON || reason == NEW_GRANT_REASON => {
            return blocked("error_refused", format!("{reason} Nothing is sent"));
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
    // On, and the user has started neither sharing nor See my team: nothing to wait for.
    if !f.settings.enabled && !f.settings.team {
        return Readiness::Ready;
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

/// What the relay does now, while the row reads as running.
pub fn activity_of(f: &RelayFacts) -> String {
    let host = f.host.as_deref().unwrap_or("the relay");
    match f.mode {
        Some(Mode::View) => format!("Seeing your team at {host}. Nothing is sent"),
        _ if !f.settings.enabled => "Not sharing. Nothing is sent".into(),
        Some(Mode::PublishReceive) => {
            format!("Sharing with {host}: {}. Seeing your team", f.sends)
        }
        _ => format!("Sharing with {host}: {}", f.sends),
    }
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
        self.facts().is_some_and(|f| f.plugin)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if !self.available {
            return Ok(SwitchOutcome::Done);
        }
        let Some(b) = backend(&self.link) else {
            return Ok(SwitchOutcome::Done);
        };
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("starorg-relay-switch".into())
            .spawn(move || {
                let _ = tx.send(b.relay_host().set_plugin(on));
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
        self.facts().map(|f| activity_of(&f))
    }

    fn setup(&self) -> Option<SetupTarget> {
        self.available.then(|| SetupTarget::new(RELAY_SETUP))
    }
}

#[cfg(test)]
mod tests;
