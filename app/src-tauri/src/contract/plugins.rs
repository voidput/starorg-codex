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

pub use super::plugin_packages::*;
use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};
use starorg_plugin_api as api;
use starorg_plugin_host as host;
use starorg_plugin_host::private::is_private_slot;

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
    /// The words are a private plugin's, not the app's: say so beside it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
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
            own: false,
        }
    }
}

/// One row of the Plugins list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    /// The app's own, or the maker's for a private plugin (spec 22.15.14): plain text, and the
    /// label of its maker belongs beside it.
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
    /// A sandboxed plugin's package. No shipped build has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PluginPackage>,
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
            package: None,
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
    /// Only in a build with sandboxed plugins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packages: Option<PluginPackagesInfo>,
}

/// The host's part of the list; [`PluginBackend::plugin_list`] adds the packages.
impl From<&host::PluginList> for PluginList {
    fn from(l: &host::PluginList) -> Self {
        Self {
            api: l.api.clone(),
            error: l.error.clone(),
            plugins: l.plugins.iter().map(PluginInfo::from).collect(),
            packages: None,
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
        Ok(self.plugin_list(&h.list()))
    }

    /// The sandboxed plugins, in a build that has some.
    fn plugins_packages(&self) -> Option<&dyn PluginPackages> {
        None
    }

    /// The host's list as served: with what is installed in each slot.
    fn plugin_list(&self, l: &host::PluginList) -> PluginList {
        let mut out = PluginList::from(l);
        if let Some(p) = self.plugins_packages() {
            out.packages = p.info();
            out.plugins.retain(|row| !p.hides(&row.id));
            for row in &mut out.plugins {
                row.package = p.package(&row.id);
                if let Some(name) = p.shown_name(&row.id) {
                    row.name = name;
                }
                row.options.extend(p.options(&row.id));
            }
            // A slot with nothing in it uses nothing, whether or not its own row is shown.
            let there = |id: &str| {
                let package = p.package(id);
                package.is_none_or(|p| p.installed.is_some())
            };
            for row in &mut out.plugins {
                row.used_by.retain(|r| there(&r.id));
                p.name_refs(&mut row.used_by);
            }
        } else {
            out.plugins.retain(|row| !is_private_slot(&row.id));
            for row in &mut out.plugins {
                row.used_by.retain(|r| !is_private_slot(&r.id));
            }
        }
        out
    }

    /// The user's switch from the Plugins list. Switching a provider off while its
    /// dependents are on answers `needs_confirm` and changes nothing until `confirm`.
    fn plugin_set_enabled(&self, req: PluginSetRequest) -> CmdResult<PluginSetResult> {
        if req.enabled
            && let Some(p) = self.plugins_packages()
        {
            p.before_start(&req.id);
        }
        let r = self
            .plugins_host()
            .set_enabled(&req.id, req.enabled, req.confirm);
        let mut out = PluginSetResult::from(&r);
        if let Some(p) = self.plugins_packages() {
            p.name_refs(&mut out.pauses);
        }
        out.list = self.plugin_list(&r.list);
        Ok(out)
    }

    /// One of a plugin's options; never starts or stops it (a sandboxed one gets a fresh
    /// instance).
    fn plugin_set_option(&self, req: PluginOptionRequest) -> CmdResult<PluginList> {
        let host = self.plugins_host();
        if let Some(p) = self.plugins_packages().filter(|_| req.value.is_none())
            && p.options(&req.id).iter().any(|o| o.key == req.key)
        {
            p.set_option(&req.id, &req.key, req.on)?;
            return Ok(self.plugin_list(&host.list()));
        }
        match &req.value {
            Some(v) => host.set_choice(&req.id, &req.key, v),
            None => host.set_option(&req.id, &req.key, req.on),
        }
        .map(|l| self.plugin_list(&l))
        .map_err(|m| AppError::new(ErrorCode::Invalid, m))
    }

    /// "Try again" on a stopped plugin.
    fn plugin_retry(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        Ok(self.plugin_list(&self.plugins_host().retry(&req.id)))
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

    /// Reviews the newest version of a sandboxed plugin on the official list: a first install,
    /// or an update.
    fn plugin_review_index(&self, req: PluginIdRequest) -> CmdResult<PluginReview> {
        packages(self)?.review_index(&req.id)
    }

    /// Reviews a file the user picks in the system's file dialog; `None`: nothing was picked.
    fn plugin_review_file(&self) -> CmdResult<Option<PluginReview>> {
        packages(self)?.review_file()
    }

    fn plugin_review_cancel(&self, req: PluginTicketRequest) -> CmdResult<()> {
        packages(self)?.cancel(req.ticket);
        Ok(())
    }

    /// Installs what was reviewed. What needs a yes is asked here, by system dialogs.
    fn plugin_install(&self, req: PluginInstallRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.install(req))
    }

    /// The log level of an installed plugin: off and down at once, up through the dialogs.
    fn plugin_set_log(&self, req: PluginLogRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.set_log(req))
    }

    /// The user's limit for a plugin's database, held between what it uses and what it may ask.
    fn plugin_set_data_limit(&self, req: PluginDataLimitRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.set_data_limit(req))
    }

    /// The server of a plugin that was given `user_server`. A change ends its sign-in.
    fn plugin_set_address(&self, req: PluginAddressRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.set_address(req))
    }

    /// Deletes the plugin's database; the plugin stays.
    fn plugin_delete_data(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.delete_data(&req.id))
    }

    /// After a database did not read: an empty one, and the old file stays beside it.
    fn plugin_start_empty(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.start_empty(&req.id))
    }

    /// The user pressed Connect at a plugin that signs in at a host it names. The list comes back
    /// at once; `signed_in` changes when the browser is done and the plugin kept its sign-in.
    fn plugin_sign_in(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.sign_in(&req.id))
    }

    /// The user pressed Disconnect.
    fn plugin_sign_out(&self, req: PluginIdRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.sign_out(&req.id))
    }

    fn plugin_uninstall(&self, req: PluginUninstallRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.uninstall(req))
    }

    /// Only while the list of installed plugins does not read.
    fn plugins_remove_all(&self) -> CmdResult<PluginList> {
        changed(self, |p| p.remove_all())
    }

    /// Only while the stop list on this PC is damaged: a fresh official list takes its place.
    fn plugins_repair_stop_list(&self) -> CmdResult<PluginList> {
        changed(self, |p| p.repair_stop_list())
    }

    /// Whose live values there can be, and what each is; empty in a build without sandboxed
    /// plugins. The values themselves are in `telemetry_signals`.
    fn plugin_values(&self) -> CmdResult<Vec<PluginValueSource>> {
        let p = self.plugins_packages();
        Ok(p.map(|p| p.value_sources()).unwrap_or_default())
    }

    /// The user's own signing keys and what they signed.
    fn private_keys(&self) -> CmdResult<PrivateKeys> {
        packages(self)?.private_keys()
    }

    /// "Try again" at a keyring that gave no answer: it is asked once more, and what waits for it
    /// starts if it answers.
    fn private_keys_retry(&self) -> CmdResult<PluginList> {
        changed(self, |p| p.private_keys_retry())
    }

    /// Adds a key, after a system dialog. Only with Developer tools on.
    fn private_key_add(&self, req: PrivateKeyAddRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.private_key_add(req))
    }

    /// Removes a key and uninstalls what it signed, after a system dialog.
    fn private_key_remove(&self, req: PrivateKeyRemoveRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.private_key_remove(req))
    }

    /// Only while the list of keys does not read: an empty one, and every private plugin goes.
    fn private_keys_start_anew(&self, req: PrivateKeysAnewRequest) -> CmdResult<PluginList> {
        changed(self, |p| p.private_keys_start_anew(req))
    }

    fn plugins_kept_data(&self) -> CmdResult<PluginKeptData> {
        Ok(packages(self)?.kept())
    }

    fn plugin_delete_kept(&self, req: PluginIdRequest) -> CmdResult<PluginKeptData> {
        let p = packages(self)?;
        p.delete_kept(&req.id)?;
        Ok(p.kept())
    }
}

fn packages<B: PluginBackend + ?Sized>(b: &B) -> CmdResult<&dyn PluginPackages> {
    b.plugins_packages().ok_or_else(not_available)
}

/// Runs `change` and answers the list as it is after it.
fn changed<B: PluginBackend + ?Sized>(
    b: &B,
    change: impl FnOnce(&dyn PluginPackages) -> CmdResult<()>,
) -> CmdResult<PluginList> {
    change(packages(b)?)?;
    b.plugins_list()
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
    plugin_review_index(req: PluginIdRequest) -> PluginReview;
    plugin_review_file() -> Option<PluginReview>;
    plugin_review_cancel(req: PluginTicketRequest) -> ();
    plugins_kept_data() -> PluginKeptData;
    plugin_values() -> Vec<PluginValueSource>;
    plugin_delete_kept(req: PluginIdRequest) -> PluginKeptData;
    private_keys() -> PrivateKeys;
}

/// The commands that change a sandboxed plugin. Every window hears of it: a plugin that is off
/// changes no state of the host, which would say so itself.
macro_rules! package_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* );)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name<R: tauri::Runtime>(
                app: tauri::AppHandle<R>,
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<PluginList> {
                use tauri::Emitter;
                let list = run(&state, move |b| b.$name($($arg),*)).await?;
                let _ = app.emit(PLUGINS_EVENT, &list);
                Ok(list)
            }
        )*
    };
}

package_commands! {
    plugin_install(req: PluginInstallRequest);
    plugin_set_log(req: PluginLogRequest);
    plugin_set_data_limit(req: PluginDataLimitRequest);
    plugin_set_address(req: PluginAddressRequest);
    plugin_delete_data(req: PluginIdRequest);
    plugin_start_empty(req: PluginIdRequest);
    plugin_sign_in(req: PluginIdRequest);
    plugin_sign_out(req: PluginIdRequest);
    plugin_uninstall(req: PluginUninstallRequest);
    plugins_remove_all();
    plugins_repair_stop_list();
    private_keys_retry();
    private_key_add(req: PrivateKeyAddRequest);
    private_key_remove(req: PrivateKeyRemoveRequest);
    private_keys_start_anew(req: PrivateKeysAnewRequest);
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
    "plugin_review_index",
    "plugin_review_file",
    "plugin_review_cancel",
    "plugin_install",
    "plugin_set_log",
    "plugin_set_data_limit",
    "plugin_set_address",
    "plugin_delete_data",
    "plugin_start_empty",
    "plugin_sign_in",
    "plugin_sign_out",
    "plugin_uninstall",
    "plugins_remove_all",
    "plugins_repair_stop_list",
    "plugins_kept_data",
    "plugin_delete_kept",
    "plugin_values",
    "private_keys",
    "private_keys_retry",
    "private_key_add",
    "private_key_remove",
    "private_keys_start_anew",
];
