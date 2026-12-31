//! The Trade log as a built-in plugin (docs/plans/specs/trade-log.md).
//!
//! While it is on, one thread follows the active channel's Game.log ([`crate::tradelog`]); its page
//! asks ([`crate::contract::trade_log`]). The switch is `[experimental] trade_log` in
//! `config.toml`; while it is off the commands are refused and nothing is read. It works with Live
//! telemetry off.

use std::sync::{Mutex, PoisonError};

use starorg_plugin_api::{
    Plugin, PluginCtx, PluginError, Readiness, Report, StopReason, SwitchOutcome,
};

use super::{BackendLink, TRADE_LOG_MANIFEST, backend};
use crate::tradelog::{self, Running, Timing};

pub struct TradeLogPlugin {
    link: BackendLink,
    timing: Timing,
    running: Mutex<Option<Running>>,
}

impl TradeLogPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self {
            link,
            timing: Timing::default(),
            running: Mutex::default(),
        }
    }

    /// Ends the thread that runs, and waits for it.
    fn end(&self) {
        let run = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(run);
    }
}

impl Plugin for TradeLogPlugin {
    fn manifest(&self) -> &'static str {
        TRADE_LOG_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.trade_log_switch())
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.trade_log_set_switch(on)
                .map_err(|e| PluginError::new(e.message))?;
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        self.end();
        let Some(b) = backend(&self.link) else {
            return Ok(());
        };
        let link = self.link.clone();
        let run = tradelog::start(
            b.trade_log_host().clone(),
            move || backend(&link)?.trade_log_source(),
            move || ctx.report(Report::Failed("it stopped while reading the log".into())),
            self.timing,
        )
        .map_err(PluginError::new)?;
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(run);
        Ok(())
    }

    fn stop(&self, _why: StopReason) {
        self.end();
    }

    /// What it reads; never a trade.
    fn activity(&self) -> Option<String> {
        Some("Follows the game's log".into())
    }
}
