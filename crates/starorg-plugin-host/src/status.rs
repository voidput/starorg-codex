//! What the host shows about its plugins: one row each, in start order.

use starorg_plugin_api::{Party, PluginKind, PluginRef, PluginState, SetupTarget};

use crate::registry::PluginOrigin;

/// What a grant covers (spec section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Capability {
    Signals,
    SignalSources,
    Net,
    Storage,
    Actions,
    Hid,
    Publish,
    Frames,
    Trusted,
    /// Pictures of the game window (threat model T19). Never granted to a third-party plugin;
    /// granted to no plugin in this version (the registry refuses a manifest that asks).
    Screen,
    /// The sandbox keys (plugin-sandbox spec section 5): only a first-party built-in has them
    /// (the registry refuses the rest).
    Shared,
    UserOrigin,
    SignIn,
    Secrets,
    Team,
    Log,
    Data,
    Values,
    Content,
    Memory,
}

impl Capability {
    pub const fn as_str(self) -> &'static str {
        match self {
            Capability::Signals => "signals",
            Capability::SignalSources => "signal_sources",
            Capability::Net => "net",
            Capability::Storage => "storage",
            Capability::Actions => "actions",
            Capability::Hid => "hid",
            Capability::Publish => "publish",
            Capability::Frames => "frames",
            Capability::Trusted => "trusted",
            Capability::Screen => "screen",
            Capability::Shared => "shared",
            Capability::UserOrigin => "user_origin",
            Capability::SignIn => "sign_in",
            Capability::Secrets => "secrets",
            Capability::Team => "team",
            Capability::Log => "log",
            Capability::Data => "data",
            Capability::Values => "values",
            Capability::Content => "content",
            Capability::Memory => "memory",
        }
    }
}

/// `Implicit`: a built-in's switch is on. `User`: a stored grant for a plugin that is not
/// compiled in (P5); no code path creates one in 2.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrantOrigin {
    Implicit,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub capability: Capability,
    /// The pattern, family, host, frame class or trusted name; empty for a yes/no capability.
    pub scope: String,
    pub origin: GrantOrigin,
    /// The plugin is running and may use it now.
    pub in_use: bool,
}

/// One row.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub kinds: Vec<PluginKind>,
    pub experimental: bool,
    pub session_only: bool,
    pub origin: PluginOrigin,
    /// First or third party ([`PluginOrigin::party`]).
    pub party: Party,
    /// The switch, whatever the state.
    pub enabled: bool,
    pub state: PluginState,
    /// Only while running.
    pub activity: Option<String>,
    pub requires: Vec<PluginRef>,
    pub optional: Vec<PluginRef>,
    /// Plugins that require this one.
    pub used_by: Vec<PluginRef>,
    /// Holder names (plugin ids, `host:bindings`), sorted. Empty for a plugin nobody holds.
    pub held_by: Vec<String>,
    pub grants: Vec<Grant>,
    /// The plugin's own settings (a Settings anchor), from [`starorg_plugin_api::Plugin::setup`].
    pub setup: Option<SetupTarget>,
    /// Providers: what the pause confirm adds, from [`starorg_plugin_api::Plugin::pause_note`].
    pub note: Option<String>,
    /// Its options (the `bool` fields of `[settings]`), in key order, with their values.
    pub options: Vec<crate::OptionStatus>,
}

/// Every row, or the reason there are none.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginList {
    /// [`starorg_plugin_api::API_MAJOR`].
    pub api: String,
    /// Set when `seal()` failed: the host runs nothing and shows this text.
    pub error: Option<String>,
    pub plugins: Vec<PluginStatus>,
}

/// The answer to [`crate::Host::set_enabled`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetOutcome {
    Done,
    /// Switching a plugin off would pause these (running or waiting, switch on). Nothing
    /// changed; ask again with `confirm`.
    NeedsConfirm {
        pauses: Vec<PluginRef>,
    },
    /// Nothing changed; the UI opens the target.
    NeedsSetup(SetupTarget),
    Refused(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SetResult {
    pub outcome: SetOutcome,
    /// The settled list after the pass this command waited for.
    pub list: PluginList,
}
