//! The telemetry relay on the real backend (docs/plans/specs/telemetry-relay.md): the host
//! ([`crate::relay::RelayHost`]) does the work over `config.toml` `[relay]`, the OS keyring
//! (or the owner-only files beside the StarOrg tokens) and the relay's own sign-in; this
//! backend says whether Live telemetry is on.

use super::RealBackend;
use crate::contract::relay::RelayBackend;

impl RelayBackend for RealBackend {
    fn relay_host(&self) -> &crate::relay::RelayHost {
        &self.relay
    }

    fn relay_telemetry_on(&self) -> bool {
        starorg_core::telemetry::settings(&self.config()).enabled
    }
}
