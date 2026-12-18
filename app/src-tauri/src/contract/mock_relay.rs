//! The telemetry relay on the mock backend: the same host ([`crate::relay::RelayHost`]) over
//! stand-ins (`crate::relay::fake`): settings in memory, an in-memory token store, a sign-in
//! that returns a synthetic token, and a publisher that connects to nothing. The mock's
//! synthetic telemetry stream never feeds it, so nothing is ever "sent".

use super::mock::MockBackend;
use crate::contract::relay::RelayBackend;

impl RelayBackend for MockBackend {
    fn relay_host(&self) -> &crate::relay::RelayHost {
        &self.relay
    }

    fn relay_telemetry_on(&self) -> bool {
        self.telemetry_settings_enabled()
    }
}
