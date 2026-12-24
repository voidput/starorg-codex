//! The app's plugin host (docs/plans/specs/v2-plugin-host.md): one
//! [`starorg_plugin_host::Host`] per backend, behind the [`crate::contract::plugins`] commands.
//!
//! The host runs plugin code on its own thread. A built-in reaches the app only through the
//! backend link the app sets once the backend is shared ([`PluginRuntime::attach`]); until
//! then every built-in reads as off and does nothing, so a backend built for a test runs no
//! plugin unless the test attaches it.

use std::sync::{Arc, OnceLock, Weak};

use starorg_plugin_api::Version;
use starorg_plugin_host::{Host, HostOptions, Registry};
use starorg_signals::Bus;

use crate::contract::Backend;

/// Live telemetry's plugin id (fixed: grants and bindings refer to it).
pub const TELEMETRY_ID: &str = "com.voidput.telemetry";
/// The telemetry bridge's plugin id.
pub const BRIDGE_ID: &str = "com.voidput.bridge";
/// The local MCP server's plugin id.
pub const MCP_ID: &str = "com.voidput.mcp";

/// The built-ins' manifests, embedded; the graph test reads the same texts.
pub const TELEMETRY_MANIFEST: &str = include_str!("telemetry/plugin.toml");
pub const BRIDGE_MANIFEST: &str = include_str!("bridge/plugin.toml");
pub const MCP_MANIFEST: &str = include_str!("mcp/plugin.toml");

/// Settings anchors of the built-ins' own sections (`app/src/lib/settings.ts`): Live
/// telemetry's Connection card, the bridge's section, the MCP server's card.
pub const TELEMETRY_SETUP: &str = "telemetry";
pub const BRIDGE_SETUP: &str = "telemetry-bridge";
pub const MCP_SETUP: &str = "experimental";

/// The last sentence of Live telemetry's pause confirm.
pub const TELEMETRY_PAUSE_NOTE: &str = "The telemetry line is removed from USER.cfg.";

/// The backend as the built-ins see it: set once, weak, so a plugin never keeps the backend
/// alive.
pub type BackendLink = Arc<OnceLock<Weak<dyn Backend>>>;

/// The backend behind a link, while it lives.
pub fn backend(link: &BackendLink) -> Option<Arc<dyn Backend>> {
    link.get().and_then(Weak::upgrade)
}

/// A registry that refuses a manifest whose `min_app` is newer than this app.
pub fn app_registry() -> Registry {
    match Version::parse(env!("CARGO_PKG_VERSION")) {
        Ok(v) => Registry::for_app(v),
        Err(_) => Registry::new(),
    }
}

/// The host and the link its built-ins read the backend through.
pub struct PluginRuntime {
    host: Host,
    link: BackendLink,
}

impl PluginRuntime {
    /// Seals `registry` and starts the host. A registry that does not seal gives a host that
    /// runs nothing and shows why (`PluginList::error`); the rest of the app works.
    pub fn new(registry: Registry, bus: Bus, link: BackendLink) -> Self {
        Self::with_options(registry, bus, link, HostOptions::default())
    }

    /// [`Self::new`] with a clock or a storage folder (the mock: a fixed clock).
    pub fn with_options(
        registry: Registry,
        bus: Bus,
        link: BackendLink,
        options: HostOptions,
    ) -> Self {
        let host = match registry.seal() {
            Ok(sealed) => Host::with_options(sealed, bus, options),
            Err(errors) => Host::refused(errors, bus),
        };
        Self { host, link }
    }

    /// A host with no plugin: an empty list, and the Plugins card stays hidden.
    pub fn empty(bus: Bus) -> Self {
        Self::new(app_registry(), bus, BackendLink::default())
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    /// The backend is shared now: the built-ins can reach it. Runs a pass, so the list shows
    /// the switches as saved. A second call changes nothing.
    pub fn attach(&self, b: Weak<dyn Backend>) {
        let _ = self.link.set(b);
        self.host.refresh();
    }

    /// The app quits: every plugin stops in reverse start order, each once; nothing starts
    /// again.
    pub fn shutdown(&self) {
        self.host.shutdown();
    }
}
