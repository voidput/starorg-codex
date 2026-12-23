//! LAN view on the mock backend: the same host ([`crate::lan::LanHost`]) with its settings in
//! memory, an in-memory device list and secret, and no socket unless a test makes the host
//! available on loopback.

use super::mock::MockBackend;
use crate::contract::lan::LanBackend;
use crate::contract::types::{CmdResult, LogLevel};

impl LanBackend for MockBackend {
    fn lan_host(&self) -> &crate::lan::LanHost {
        self.telemetry.lan()
    }

    fn lan_prefs(&self) -> starorg_core::config::LanPrefs {
        self.tele().lan.clone()
    }

    fn lan_save(&self, prefs: &starorg_core::config::LanPrefs) -> CmdResult<()> {
        self.tele().lan = prefs.clone();
        Ok(())
    }

    fn lan_telemetry(&self) -> (bool, u16, u16, u16) {
        let t = self.tele();
        (
            t.settings.enabled,
            t.settings.port,
            t.bridge.port,
            t.overlay.port,
        )
    }

    fn lan_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }
}
