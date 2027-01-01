//! The stream overlay on the mock backend: the same host ([`crate::overlay::OverlayHost`])
//! with its settings in memory, and no socket unless a test makes the host available.

use super::mock::MockBackend;
use crate::contract::overlay::OverlayBackend;
use crate::contract::telemetry::TelemetryBackend;
use crate::contract::types::{CmdResult, LogLevel};

impl OverlayBackend for MockBackend {
    fn overlay_host(&self) -> &crate::overlay::OverlayHost {
        self.telemetry.overlay()
    }

    fn overlay_prefs(&self) -> starorg_core::config::OverlayPrefs {
        self.tele().overlay.clone()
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
        self.tele().overlay = prefs.clone();
        Ok(())
    }

    fn overlay_ports(&self) -> (bool, u16, u16, u16) {
        let t = self.tele();
        (
            t.settings.enabled,
            t.settings.port,
            t.bridge.port,
            t.lan.port,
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
        let _ = self.telemetry_bridge_sync();
    }

    fn overlay_has_channel(&self) -> bool {
        crate::contract::telemetry::has_stream_channel(self)
    }

    fn overlay_tokens(&self) -> Option<std::sync::Arc<dyn crate::tokens::TokenStore>> {
        Some(self.telemetry_tokens())
    }

    fn overlay_obs_saved(&self) -> Option<crate::contract::types::TokenStoreKind> {
        self.tele().obs_password
    }

    fn overlay_obs_saved_put(
        &self,
        store: Option<crate::contract::types::TokenStoreKind>,
    ) -> CmdResult<()> {
        self.tele().obs_password = store;
        Ok(())
    }
}
