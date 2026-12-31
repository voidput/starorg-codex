//! Live telemetry (experimental): Star Citizen's own local gRPC service,
//! `sc.game.telemetry.v1.GameTelemetryService`, read on `127.0.0.1:<port>`.
//!
//! A Rust port of the read path and the guarded trigger path of sc-telemetry (same owner,
//! MIT): `sctelemetry/schema.py`, `server.py` and `mock.py`. The game hosts the service only
//! when the player turns it on (`server.game.telemetry.enabled` in `user.cfg`, as the game's
//! own setup notes say), on its default port 2942 unless the launcher variable
//! `GRPC_CLIENT_SERVER_PORT` says otherwise; the app finds the port the game names in its
//! Game.log (`starorg_core::telemetry::discover`).
//!
//! - Opt-in only, off by default, and offered only for a channel whose build is 5.0 or newer
//!   ([`offered`]): PTU 5.0 today, LIVE on its own once LIVE reaches 5.0. An unknown version
//!   is not offered.
//! - Nothing leaves the computer. The service is plaintext and guarded only by the player's
//!   passphrase (5.0.203 and newer; nothing before), so the client connects to loopback only and refuses any other host ([`client::LoopbackAddr`]).
//! - No CIG-derived file is in the repo: no `.proto`, no extracted descriptor, no
//!   recording. The schema is read at run time from the user's own `StarCitizen.exe`
//!   ([`schema`]) and cached in the app's cache folder; tests and the UI preview use the
//!   synthetic schema in [`mock`].
//!
//! Read: [`client::TelemetryClient::stream`] and [`live::run`] (reconnect with backoff, a
//! [`live::LinkStatus`], frames throttled for the UI as [`frames::Frame`]: a small stable
//! [`frames::Snapshot`] plus the raw frame as JSON). Write: `TriggerGameAction` for the
//! actions the game itself lists as triggerable, and only through a [`trigger::TriggerGate`]
//! the user has switched on separately. Alerts: [`alerts`] (rules over frames, a port of
//! sc-telemetry's `alerts.py`; delivery is the app's, behind its own switch).
//!
//! Around the stream: a 10-minute [`history::History`] of the headline values for the graphs,
//! [`record`]ings of sessions (only with "Record sessions" on) and their [`replay`].

pub mod alerts;
pub mod client;
pub mod codec;
pub mod context;
pub mod controls;
pub mod destination;
pub mod frames;
pub mod gamelog;
pub mod guns;
pub mod history;
pub mod json;
pub mod life;
pub mod live;
pub mod mock;
pub mod publish;
pub mod qtfloor;
pub mod record;
pub mod replay;
pub mod schema;
pub mod shields;
pub mod shipcaps;
pub mod text;
pub mod trigger;

use starorg_core::build::GameVersion;

/// Full name of the game's telemetry service.
pub const SERVICE: &str = "sc.game.telemetry.v1.GameTelemetryService";

/// The file that defines [`SERVICE`] (sc-telemetry `schema.py` `MARKER`).
pub const MARKER: &str = "sc/game/telemetry/v1/api.proto";

/// The game's own default port (2942). One value with the gate in `starorg_core::telemetry`.
pub use starorg_core::telemetry::DEFAULT_PORT;

/// First game version with the telemetry service this crate supports (`TriggerGameAction`
/// and the vehicle fields arrived in PTU 5.0.0; sc-telemetry `docs/telemetry/api-spec.md` §7).
/// The gate's own [`starorg_core::telemetry::MIN_VERSION`], so the two cannot drift.
pub use starorg_core::telemetry::MIN_VERSION as MIN_GAME_VERSION;

/// Whether live telemetry may be offered for a channel whose build has this version
/// (`BuildInfo::game_version`). `None` (version unknown) is not offered. Same rule as
/// [`starorg_core::telemetry::eligible_version`].
pub fn offered(game_version: Option<GameVersion>) -> bool {
    starorg_core::telemetry::eligible_version(game_version).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(major: u32, minor: u32, patch: u32) -> Option<GameVersion> {
        Some(GameVersion {
            major,
            minor,
            patch,
        })
    }

    #[test]
    fn offered_from_5_0_only() {
        assert!(!offered(None));
        assert!(!offered(v(4, 10, 0)));
        assert!(!offered(v(4, 99, 9)));
        assert!(offered(v(5, 0, 0)));
        assert!(offered(v(5, 1, 2)));
        assert!(offered(v(6, 0, 0)));
    }
}
