//! The local MCP server as a built-in plugin (docs/plans/specs/v2-bridge-and-mcp-plugins.md,
//! section 3, B10).
//!
//! A thin wrapper over the backend's MCP calls, the same ones Settings' card uses: the switch
//! is the server's memory-only one ([`crate::mcp::McpHost::switch`]), so every app start
//! begins off. The server is started only by the user's switch or "Try again": never again
//! after a failure by itself, and every start makes a new token.

use std::sync::atomic::{AtomicU64, Ordering};

use starorg_plugin_api::{
    Plugin, PluginCtx, PluginError, Readiness, SetupTarget, StopReason, SwitchOutcome,
};

use super::{BackendLink, MCP_MANIFEST, MCP_SETUP, backend};
use crate::contract::types::McpToggle;

pub struct McpPlugin {
    link: BackendLink,
    /// The start attempts already answered for: a start that finds a newer attempt (the
    /// switch was just used) reports its result; one that finds none ("Try again") tries.
    seen: AtomicU64,
}

impl McpPlugin {
    pub fn new(link: BackendLink) -> Self {
        Self {
            link,
            seen: AtomicU64::new(0),
        }
    }
}

impl Plugin for McpPlugin {
    fn manifest(&self) -> &'static str {
        MCP_MANIFEST
    }

    fn enabled(&self) -> bool {
        backend(&self.link).is_some_and(|b| b.mcp_switch().on)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        if let Some(b) = backend(&self.link) {
            b.set_mcp_enabled(McpToggle { enabled: on })
                .map_err(|e| PluginError::new(e.message))?;
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }

    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        let Some(b) = backend(&self.link) else {
            return Ok(());
        };
        let st = b.mcp_status().map_err(|e| PluginError::new(e.message))?;
        if st.running {
            self.seen.store(b.mcp_switch().attempts, Ordering::SeqCst);
            return Ok(());
        }
        let attempts = b.mcp_switch().attempts;
        let st = if self.seen.swap(attempts, Ordering::SeqCst) == attempts {
            // Nothing tried since the last answer: the user asked to try again.
            let st = b
                .set_mcp_enabled(McpToggle { enabled: true })
                .map_err(|e| PluginError::new(e.message))?;
            self.seen.store(b.mcp_switch().attempts, Ordering::SeqCst);
            st
        } else {
            st
        };
        if st.running {
            Ok(())
        } else {
            Err(PluginError::new(
                st.error
                    .unwrap_or_else(|| "the server did not start".into()),
            ))
        }
    }

    fn stop(&self, why: StopReason) {
        // Switched off: `set_enabled(false)` stopped the server. App exit: stop it here, as the
        // exit path did before (it also stops it itself, a no-op then). Paused or failed: an
        // MCP server has no provider; a failed one is not running.
        if why == StopReason::AppExit
            && let Some(b) = backend(&self.link)
        {
            let _ = b.set_mcp_enabled(McpToggle { enabled: false });
        }
    }

    fn activity(&self) -> Option<String> {
        let st = backend(&self.link)?.mcp_status().ok()?;
        st.url.map(|u| format!("Listening on {u}"))
    }

    fn setup(&self) -> Option<SetupTarget> {
        Some(SetupTarget::new(MCP_SETUP))
    }
}
