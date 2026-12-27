//! The Plugins list in contract form (docs/plans/specs/v2-plugin-host.md, section 9): one row
//! per plugin the app runs, its switch, and the audit list. Self-contained like
//! [`super::overlay`]: types, the [`PluginBackend`] half of the backend and the commands live
//! here; both backends implement it over one [`starorg_plugin_host::Host`]
//! ([`crate::plugins::PluginRuntime`]). Mirrored in `app/src/lib/contract/plugins.ts`.
//!
//! - The host computes every state; this file only turns its types into served ones.
//! - The switches stay where they are (`[experimental] telemetry`, `[bridge] enabled`, the
//!   MCP server's memory-only switch): `plugin_set_enabled` ends in the same code the old
//!   Settings sections call, so the two cannot disagree.
//! - The audit list holds ids, capability names and counts, never a value.

use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};
use starorg_plugin_api as api;
use starorg_plugin_host as host;

/// Event name of [`PluginList`]: the whole list after every host pass that changed a state,
/// an activity line or a hold.
pub const PLUGINS_EVENT: &str = "plugins";

/// A plugin and its display name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginRef {
    pub id: String,
    pub name: String,
}

impl From<&api::PluginRef> for PluginRef {
    fn from(r: &api::PluginRef) -> Self {
        Self {
            id: r.id.to_string(),
            name: r.name.clone(),
        }
    }
}

/// Why a plugin cannot run now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReason {
    /// Stable, snake_case: `pick_channel`, `port_in_use`.
    pub code: String,
    /// Shown as is (a sentence part for a provider's reason, a sentence for a port).
    pub text: String,
    /// The Settings anchor where the user fixes it.
    pub fix: Option<String>,
}

impl From<&api::Reason> for PluginReason {
    fn from(r: &api::Reason) -> Self {
        Self {
            code: r.code.clone(),
            text: r.text.clone(),
            fix: r.fix.as_ref().map(|f| f.as_str().to_owned()),
        }
    }
}

/// The state of a required plugin that is not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginProviderState {
    Off,
    Waiting,
    Failed,
    Unavailable,
}

/// What a waiting plugin waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluginWaitCause {
    /// A required plugin is not running; its own reason comes along.
    Provider {
        id: String,
        name: String,
        state: PluginProviderState,
        reason: Option<PluginReason>,
    },
    /// The plugin's own condition.
    Own { reason: PluginReason },
}

/// Why a plugin is not in this version of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginUnavailable {
    NotInThisBuild,
    StoreBuild,
    Platform,
    /// A required plugin is not in this version (`provider` names it).
    Provider,
}

/// `{ "state": "off" | "waiting" | "running" | "failed" | "unavailable", .. }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PluginStateInfo {
    Off,
    Waiting {
        cause: PluginWaitCause,
    },
    Running,
    Failed {
        text: String,
    },
    Unavailable {
        why: PluginUnavailable,
        provider: Option<PluginRef>,
    },
}

impl From<&api::PluginState> for PluginStateInfo {
    fn from(s: &api::PluginState) -> Self {
        match s {
            api::PluginState::Off => Self::Off,
            api::PluginState::Running => Self::Running,
            api::PluginState::Failed { text } => Self::Failed { text: text.clone() },
            api::PluginState::Waiting(api::WaitCause::Own(r)) => Self::Waiting {
                cause: PluginWaitCause::Own { reason: r.into() },
            },
            api::PluginState::Waiting(api::WaitCause::Provider {
                id,
                name,
                state,
                reason,
            }) => Self::Waiting {
                cause: PluginWaitCause::Provider {
                    id: id.to_string(),
                    name: name.clone(),
                    state: match state {
                        api::ProviderState::Off => PluginProviderState::Off,
                        api::ProviderState::Waiting => PluginProviderState::Waiting,
                        api::ProviderState::Failed => PluginProviderState::Failed,
                        api::ProviderState::Unavailable => PluginProviderState::Unavailable,
                    },
                    reason: reason.as_ref().map(PluginReason::from),
                },
            },
            api::PluginState::Unavailable(u) => {
                let (why, provider) = match u {
                    api::Unavailable::NotInThisBuild => (PluginUnavailable::NotInThisBuild, None),
                    api::Unavailable::StoreBuild => (PluginUnavailable::StoreBuild, None),
                    api::Unavailable::Platform => (PluginUnavailable::Platform, None),
                    api::Unavailable::Provider(r) => (PluginUnavailable::Provider, Some(r.into())),
                };
                Self::Unavailable { why, provider }
            }
        }
    }
}

/// Whose plugin it is, for the list's two groups: `first` (StarOrg's own: the game's files,
/// this PC or StarOrg's services) or `third` (a service or hardware maker StarOrg does not
/// run; every plugin that is not built in).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginParty {
    #[default]
    First,
    Third,
}

impl From<api::Party> for PluginParty {
    fn from(p: api::Party) -> Self {
        match p {
            api::Party::First => Self::First,
            api::Party::Third => Self::Third,
        }
    }
}

/// One capability in force (built-ins: implied by the switch).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginGrant {
    /// `signals`, `net`, `storage`, `frames`, `trusted`, ...
    pub capability: String,
    /// The pattern, family, frame class or trusted name; empty for a yes/no capability.
    pub scope: String,
    /// `implicit` (a built-in's switch) or `user`.
    pub origin: String,
    /// The plugin is running and may use it now.
    pub in_use: bool,
}

impl From<&host::Grant> for PluginGrant {
    fn from(g: &host::Grant) -> Self {
        Self {
            capability: g.capability.as_str().to_owned(),
            scope: g.scope.clone(),
            origin: match g.origin {
                host::GrantOrigin::Implicit => "implicit",
                host::GrantOrigin::User => "user",
            }
            .to_owned(),
            in_use: g.in_use,
        }
    }
}

/// One of a plugin's options: an extra switch under its main one, or a choice of a few values,
/// shown on its Settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginOption {
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    /// A switch's value; false for a choice.
    pub on: bool,
    /// A choice's values, in order; none for a switch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// A choice's value; none for a switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl From<&host::OptionStatus> for PluginOption {
    fn from(o: &host::OptionStatus) -> Self {
        Self {
            key: o.key.clone(),
            label: o.label.clone(),
            help: o.help.clone(),
            on: o.on,
            choices: o.choices.clone(),
            value: o.value.clone(),
        }
    }
}

/// One row of the Plugins list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    /// `provider`, `sink`, `device`, `server`.
    pub kinds: Vec<String>,
    pub experimental: bool,
    /// The switch is never saved: off again at every start of the app.
    pub session_only: bool,
    /// "Built-in" for every row in 2.0 (threat model R12).
    pub tier: String,
    /// The list's group. Older samples have none: first party.
    #[serde(default)]
    pub party: PluginParty,
    /// The switch, whatever the state.
    pub enabled: bool,
    pub state: PluginStateInfo,
    /// Only while running.
    pub activity: Option<String>,
    pub requires: Vec<PluginRef>,
    pub optional: Vec<PluginRef>,
    /// Plugins that require this one.
    pub used_by: Vec<PluginRef>,
    /// Holder names (plugin ids, `host:bindings`); providers only.
    pub held_by: Vec<String>,
    pub grants: Vec<PluginGrant>,
    /// The Settings anchor of the plugin's own section.
    pub setup: Option<String>,
    /// Providers: the last sentence of the pause confirm.
    pub note: Option<String>,
    /// Its options (extra switches), in key order. Older samples have none.
    #[serde(default)]
    pub options: Vec<PluginOption>,
}

impl From<&host::PluginStatus> for PluginInfo {
    fn from(p: &host::PluginStatus) -> Self {
        let refs = |v: &[api::PluginRef]| v.iter().map(PluginRef::from).collect();
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            version: p.version.clone(),
            kinds: p.kinds.iter().map(|k| k.as_str().to_owned()).collect(),
            experimental: p.experimental,
            session_only: p.session_only,
            tier: p.origin.tier().to_owned(),
            party: p.party.into(),
            enabled: p.enabled,
            state: (&p.state).into(),
            activity: p.activity.clone(),
            requires: refs(&p.requires),
            optional: refs(&p.optional),
            used_by: refs(&p.used_by),
            held_by: p.held_by.clone(),
            grants: p.grants.iter().map(PluginGrant::from).collect(),
            setup: p.setup.as_ref().map(|s| s.as_str().to_owned()),
            note: p.note.clone(),
            options: p.options.iter().map(PluginOption::from).collect(),
        }
    }
}

/// `plugins_list`, and the [`PLUGINS_EVENT`] payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginList {
    /// The plugin API major the host runs.
    pub api: String,
    /// The compiled-in plugins did not pass the host's check: nothing runs, the card shows
    /// this text and no rows. The rest of the app works.
    pub error: Option<String>,
    /// In start order.
    pub plugins: Vec<PluginInfo>,
}

impl From<&host::PluginList> for PluginList {
    fn from(l: &host::PluginList) -> Self {
        Self {
            api: l.api.clone(),
            error: l.error.clone(),
            plugins: l.plugins.iter().map(PluginInfo::from).collect(),
        }
    }
}

/// `plugin_set_enabled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSetRequest {
    pub id: String,
    pub enabled: bool,
    /// Switching a provider off pauses its dependents only with this set.
    #[serde(default)]
    pub confirm: bool,
}

/// `plugin_retry`.
/// Change one of a plugin's options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginOptionRequest {
    pub id: String,
    pub key: String,
    /// A switch's new value (ignored with `value`).
    pub on: bool,
    /// A choice's new value: one of its `choices`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIdRequest {
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSetOutcome {
    Done,
    /// Nothing changed: these would pause. Ask again with `confirm`.
    NeedsConfirm,
    /// Nothing changed: the switch cannot be turned on in one click; open `setup`.
    NeedsSetup,
    Refused,
}

/// The answer to `plugin_set_enabled`: what happened and the settled list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSetResult {
    pub outcome: PluginSetOutcome,
    /// `needs_confirm`: running or waiting dependents with their switch on.
    pub pauses: Vec<PluginRef>,
    /// `needs_setup`: the Settings anchor to open.
    pub setup: Option<String>,
    /// `refused`: why.
    pub message: Option<String>,
    pub list: PluginList,
}

impl From<&host::SetResult> for PluginSetResult {
    fn from(r: &host::SetResult) -> Self {
        let (outcome, pauses, setup, message) = match &r.outcome {
            host::SetOutcome::Done => (PluginSetOutcome::Done, Vec::new(), None, None),
            host::SetOutcome::NeedsConfirm { pauses } => (
                PluginSetOutcome::NeedsConfirm,
                pauses.iter().map(PluginRef::from).collect(),
                None,
                None,
            ),
            host::SetOutcome::NeedsSetup(t) => (
                PluginSetOutcome::NeedsSetup,
                Vec::new(),
                Some(t.as_str().to_owned()),
                None,
            ),
            host::SetOutcome::Refused(m) => {
                (PluginSetOutcome::Refused, Vec::new(), None, Some(m.clone()))
            }
        };
        Self {
            outcome,
            pauses,
            setup,
            message,
            list: (&r.list).into(),
        }
    }
}

/// One audit entry: ids, capability names and counts, never a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAuditEntry {
    /// UTC, seconds (`2026-12-23T19:15:52Z`); the newest for merged entries.
    pub at: String,
    pub plugin: String,
    /// `granted`, `revoked`, `denied`, `started`, `stopped`, `failed`, `press`.
    pub kind: String,
    pub what: String,
    pub count: u32,
}

impl From<&host::AuditEntry> for PluginAuditEntry {
    fn from(e: &host::AuditEntry) -> Self {
        Self {
            at: e.at.clone(),
            plugin: e.plugin.to_string(),
            kind: e.kind.as_str().to_owned(),
            what: e.what.clone(),
            count: e.count,
        }
    }
}

/// `plugins_audit`: oldest first, at most [`host::AUDIT_ENTRIES`], this run of the app only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAudit {
    pub entries: Vec<PluginAuditEntry>,
}

/// The Plugins half of the backend.
pub trait PluginBackend {
    /// The one plugin host of this backend.
    fn plugins_host(&self) -> &host::Host;

    /// The backend is shared now (`crate::run`): the built-ins may reach it. A backend whose
    /// plugins need no backend ignores it.
    fn plugins_attach(&self, _b: std::sync::Weak<dyn super::Backend>) {}

    /// Every row, in start order. Runs a host pass first, so conditions that changed without a
    /// command (a game channel set up, a port freed) are read again.
    fn plugins_list(&self) -> CmdResult<PluginList> {
        let h = self.plugins_host();
        h.refresh();
        Ok((&h.list()).into())
    }

    /// The user's switch from the Plugins list. Switching a provider off while its
    /// dependents are on answers `needs_confirm` and changes nothing until `confirm`.
    fn plugin_set_enabled(&self, req: PluginSetRequest) -> CmdResult<PluginSetResult> {
        let r = self
            .plugins_host()
            .set_enabled(&req.id, req.enabled, req.confirm);
        Ok((&r).into())
    }

    /// "Try again" on a stopped plugin.
    /// One of a plugin's options; never starts or stops it.
    fn plugin_set_option(&self, req: PluginOptionRequest) -> CmdResult<PluginList> {
        let host = self.plugins_host();
        match &req.value {
            Some(v) => host.set_choice(&req.id, &req.key, v),
            None => host.set_option(&req.id, &req.key, req.on),
        }
        .map(|l| (&l).into())
        .map_err(|m| AppError::new(ErrorCode::Invalid, m))
    }

    fn plugin_retry(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        Ok((&self.plugins_host().retry(&req.id)).into())
    }

    fn plugins_audit(&self) -> CmdResult<PluginAudit> {
        Ok(PluginAudit {
            entries: self
                .plugins_host()
                .audit()
                .iter()
                .map(PluginAuditEntry::from)
                .collect(),
        })
    }
}

macro_rules! plugin_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

plugin_commands! {
    plugins_list() -> PluginList;
    plugin_retry(req: PluginIdRequest) -> PluginList;
    plugins_audit() -> PluginAudit;
    plugin_set_option(req: PluginOptionRequest) -> PluginList;
}

/// The Plugins list's switch. Live telemetry's own sections read their status again after it
/// (every window: the change came from none of them).
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_set_enabled<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: PluginSetRequest,
) -> CmdResult<PluginSetResult> {
    let r = run(&state, move |b| b.plugin_set_enabled(req)).await?;
    if r.outcome == PluginSetOutcome::Done {
        super::telemetry::status_changed(&app, PLUGINS_EVENT);
    }
    Ok(r)
}

/// Command names, in handler order (the TS side's `PLUGIN_COMMANDS` matches).
pub const PLUGIN_COMMAND_NAMES: &[&str] = &[
    "plugins_list",
    "plugin_set_enabled",
    "plugin_retry",
    "plugins_audit",
    "plugin_set_option",
];
