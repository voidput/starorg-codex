//! The stream overlay on the real backend (docs/plans/specs/obs-overlay.md): the host
//! ([`crate::overlay::OverlayHost`]) does the work over `config.toml` `[overlay]`; this backend
//! says where the settings are and which ports are taken.

use super::RealBackend;
use crate::contract::overlay::OverlayBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::contract::types::{CmdResult, LogLevel};
use starorg_core::config::Config;

impl OverlayBackend for RealBackend {
    fn overlay_host(&self) -> &crate::overlay::OverlayHost {
        self.telemetry.overlay()
    }

    fn overlay_prefs(&self) -> starorg_core::config::OverlayPrefs {
        starorg_core::config::overlay_prefs(&self.config())
    }

    fn overlay_panel_sources(&self) -> Vec<crate::designer::panel_overlay::PanelSource> {
        crate::contract::telemetry::TelemetryBackend::telemetry_cockpit_doc(self)
            .map(|d| crate::designer::panel_overlay::sources(&d.overlays))
            .unwrap_or_default()
    }

    fn overlay_design(&self, slot: &str) -> Option<crate::designer::overlay_design::Design> {
        let doc = crate::contract::telemetry::TelemetryBackend::telemetry_cockpit_doc(self)?;
        crate::designer::overlay_design::read(slot, doc.overlay_designs.get(slot)?)
    }

    fn overlay_save(&self, prefs: &starorg_core::config::OverlayPrefs) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(super::io)?;
        starorg_core::config::set_overlay_prefs(&mut cfg, prefs);
        cfg.save(self.dirs()).map_err(super::io)
    }

    fn overlay_ports(&self) -> (bool, u16, u16, u16) {
        let cfg = self.config();
        let s = starorg_core::telemetry::settings(&cfg);
        (
            s.enabled,
            s.port,
            self.telemetry_bridge_prefs().port,
            starorg_core::config::lan_prefs(&cfg).port,
        )
    }

    fn overlay_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }

    fn link_activity(&self, level: LogLevel, line: &str) {
        self.log(level, None, None, line);
    }

    fn overlay_after_switch(&self) {
        // Same line as Settings' configure and the screen's stop write for a failed sync.
        if let Err(e) = self.telemetry_bridge_sync() {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Telemetry bridge: stream not started: {}", e.message),
            );
        }
    }

    fn overlay_has_channel(&self) -> bool {
        crate::contract::telemetry::has_stream_channel(self)
    }

    fn overlay_tokens(&self) -> Option<std::sync::Arc<dyn crate::tokens::TokenStore>> {
        Some(self.telemetry_tokens())
    }

    fn overlay_obs_saved(&self) -> Option<crate::contract::types::TokenStoreKind> {
        self.app_file().obs_password
    }

    fn overlay_obs_saved_put(
        &self,
        store: Option<crate::contract::types::TokenStoreKind>,
    ) -> CmdResult<()> {
        let mut a = self.app_file();
        a.obs_password = store;
        self.save_app_file(&a)
    }
}
