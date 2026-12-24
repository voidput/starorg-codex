//! LAN view on the real backend (docs/plans/specs/telemetry-lan-view.md): the host
//! ([`crate::lan::LanHost`]) does the work over `config.toml` `[lan]`, `lan-devices.json` and
//! the OS keyring; this backend says where the settings are and whether Live telemetry is on.

use super::RealBackend;
use crate::contract::lan::LanBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::contract::types::{CmdResult, LogLevel};
use starorg_core::config::Config;

impl LanBackend for RealBackend {
    fn lan_host(&self) -> &crate::lan::LanHost {
        self.telemetry.lan()
    }

    fn lan_prefs(&self) -> starorg_core::config::LanPrefs {
        starorg_core::config::lan_prefs(&self.config())
    }

    fn lan_save(&self, prefs: &starorg_core::config::LanPrefs) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(super::io)?;
        starorg_core::config::set_lan_prefs(&mut cfg, prefs);
        cfg.save(self.dirs()).map_err(super::io)
    }

    fn lan_telemetry(&self) -> (bool, u16, u16, u16) {
        let cfg = self.config();
        let s = starorg_core::telemetry::settings(&cfg);
        (
            s.enabled,
            s.port,
            self.telemetry_bridge_prefs().port,
            starorg_core::config::overlay_prefs(&cfg).port,
        )
    }

    fn lan_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }
}
