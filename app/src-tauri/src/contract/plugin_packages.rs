//! Installing, updating, changing and removing sandboxed plugins, in contract form
//! (docs/plans/specs/plugin-sandbox.md, sections 22.5, 22.6 and 22.9.5). The commands are
//! [`super::plugins`]'; the types are mirrored in `app/src/lib/contract/plugins.ts`.
//!
//! - **Nothing the window sends is a yes.** What needs one (player data together with a way
//!   out, the raw log, "remove all", the repair of the stop list) is asked by a system dialog the backend opens.
//! - **The window sends no path.** The file comes from the backend's own file dialog.
//! - No shipped build has a sandboxed plugin: [`PluginPackages`] is absent there, the served
//!   lists are as before, and every command here answers "not available".
//! - Texts come from the backend, never from a package.

use std::collections::BTreeMap;

use super::packs::{PackDocument, PackKind};
use super::types::*;
use serde::{Deserialize, Serialize};
use starorg_plugin_api::{ContentGrant, LogGrant};
use starorg_plugin_host::installed::{Origin, time_text};
use starorg_plugin_host::installer::{InstalledView, Kept, Saved, Ticket};
use starorg_plugin_host::package::hex;
use starorg_plugin_host::review::{Pick, Refusal};
use starorg_plugin_host::saved::DataState;

/// Where a package came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginPackageOrigin {
    /// The official list.
    Index,
    /// A file the user picked.
    File,
}

impl From<Origin> for PluginPackageOrigin {
    fn from(o: Origin) -> Self {
        match o {
            Origin::Index => Self::Index,
            Origin::File => Self::File,
        }
    }
}

/// What a plugin may read of `Game.log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginLogPick {
    Off,
    Events,
    Redacted,
    Raw,
}

impl From<Pick> for PluginLogPick {
    fn from(p: Pick) -> Self {
        match p {
            Pick::Off => Self::Off,
            Pick::Level(LogGrant::Events) => Self::Events,
            Pick::Level(LogGrant::Redacted) => Self::Redacted,
            Pick::Level(LogGrant::Raw) => Self::Raw,
        }
    }
}

impl From<PluginLogPick> for Pick {
    fn from(p: PluginLogPick) -> Self {
        match p {
            PluginLogPick::Off => Self::Off,
            PluginLogPick::Events => Self::Level(LogGrant::Events),
            PluginLogPick::Redacted => Self::Level(LogGrant::Redacted),
            PluginLogPick::Raw => Self::Level(LogGrant::Raw),
        }
    }
}

/// The log grant of an installed plugin that asked for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLogLevel {
    /// In force now.
    pub now: PluginLogPick,
    /// The most its package asks for: the highest level that can be picked.
    pub asked: PluginLogPick,
}

/// How a plugin's database is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginDataState {
    Ok,
    /// Nothing is saved yet.
    New,
    /// Written by a newer version of the plugin.
    Newer,
    Damaged,
    /// It cannot be opened: offer "Start with an empty database", as for a damaged one.
    Unreadable,
}

impl From<DataState> for PluginDataState {
    fn from(s: DataState) -> Self {
        match s {
            DataState::Ok => Self::Ok,
            DataState::New => Self::New,
            DataState::Newer => Self::Newer,
            DataState::Damaged => Self::Damaged,
            DataState::Unreadable => Self::Unreadable,
        }
    }
}

/// The database of a plugin that may keep one, in bytes. `limit` and `asked` are 0 when the
/// installed version asks for none and an earlier one left it: show its size and "Delete data".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginData {
    pub used: u64,
    /// The user's.
    pub limit: u64,
    /// What the plugin would like at most.
    pub asked: u64,
    pub state: PluginDataState,
}

/// How many cockpit documents a package brings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginContentCounts {
    pub looks: u32,
    pub panels: u32,
    pub mfds: u32,
}

/// The package in a sandboxed plugin's slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInstalled {
    pub version: String,
    /// Of the package file, 64 hex digits.
    pub sha256: String,
    /// The id of the key that signed it.
    pub key_id: String,
    pub origin: PluginPackageOrigin,
    /// The official list has this copy, or had it. `false`: show "Not published" for good.
    pub listed: bool,
    /// UTC, seconds.
    pub installed_at: String,
    /// The version the official list offers instead.
    pub update: Option<String>,
    /// The official list was read and does not name this plugin.
    pub not_offered: bool,
    /// The official list has withdrawn this version: warn. It goes on running.
    pub yanked: bool,
    /// The grants that are given and on, as `installed.toml` spells them.
    pub grants: Vec<String>,
    /// `None`: it asked for no log.
    pub log: Option<PluginLogLevel>,
    /// Bytes, when it asks for more than every plugin gets.
    pub memory: Option<u64>,
    pub content: PluginContentCounts,
    /// `None`: it has no database.
    pub data: Option<PluginData>,
    /// Everything it has saved on this PC: the `<size>` of the uninstall's question.
    pub saved_bytes: u64,
}

impl From<&InstalledView> for PluginInstalled {
    fn from(v: &InstalledView) -> Self {
        let level = |grants: &[String]| {
            let found = grants.iter().find_map(|g| g.strip_prefix("log:"));
            found
                .and_then(LogGrant::parse)
                .map(|l| PluginLogPick::from(Pick::Level(l)))
        };
        let on = v.entry.on();
        let asks = v.asks.as_ref();
        Self {
            version: v.entry.version.to_string(),
            sha256: hex(&v.entry.sha256),
            key_id: v.entry.signer.key_id().to_string(),
            origin: v.entry.given.origin.into(),
            listed: v.published,
            installed_at: time_text(v.entry.given.installed_at),
            update: v.update.map(|u| u.to_string()),
            not_offered: v.not_offered,
            yanked: v.yanked,
            log: level(&v.entry.given.capabilities).map(|given| PluginLogLevel {
                now: level(&on).unwrap_or(PluginLogPick::Off),
                asked: asks
                    .and_then(|a| a.log)
                    .map_or(given, |l| Pick::Level(l).into()),
            }),
            grants: on,
            memory: asks.and_then(|a| a.memory),
            content: asks.map_or_else(PluginContentCounts::default, |a| {
                let n = |k: ContentGrant| {
                    let at = ContentGrant::ALL.iter().position(|c| *c == k);
                    at.map_or(0, |i| u32::try_from(a.content[i]).unwrap_or(u32::MAX))
                };
                PluginContentCounts {
                    looks: n(ContentGrant::Looks),
                    panels: n(ContentGrant::Panels),
                    mfds: n(ContentGrant::Mfds),
                }
            }),
            data: v.data.map(|d| PluginData {
                used: d.used,
                limit: d.limit,
                asked: d.asked,
                state: d.state.into(),
            }),
            saved_bytes: v.saved,
        }
    }
}

/// A sandboxed plugin's row has this beside the fields of every plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPackage {
    /// Stable: `ready`, `not_installed`, `blocked_by_starorg`, `list_too_old`,
    /// `stop_list_unreadable`, `stop_list_newer`, `held_not_listed`, `not_the_published`,
    /// `withdrawn`, `older_than_published`, `needs_newer_app`, `below_minimum`, `key_not_known`,
    /// `changing`, `installed_list_unreadable`, `installed_list_not_opened`.
    pub state: String,
    /// Shown as is; empty when ready.
    pub text: String,
    /// Bytes sent to its named hosts today (UTC).
    pub sent_today: u64,
    pub sent_per_day: u64,
    pub installed: Option<PluginInstalled>,
}

/// What the Plugins list says about sandboxed plugins as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPackagesInfo {
    /// This build installs a plugin from a file.
    pub from_file: bool,
    /// The list of installed plugins does not read: none runs, and "Remove all sandboxed
    /// plugins" is offered. Not for one that cannot be opened.
    pub list_unreadable: bool,
    /// The stop list on this PC is damaged: none runs, and "Repair the plugin block list" is
    /// offered.
    pub stop_list_damaged: bool,
}

/// One line of a review: what the plugin gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReviewLine {
    /// `net`, `storage`, `log`, `data`, ...
    pub kind: String,
    pub text: String,
    /// The installed version does not have it.
    pub more: bool,
}

/// A theme, widget or layout in the package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReviewContent {
    /// `looks`, `panels`, `mfds`.
    pub kind: String,
    /// Its file name without the ending.
    pub name: String,
    /// `new`, `changed`, `same`, `gone`.
    pub change: String,
    /// The JSON text of a new or changed widget or layout: list every button of it with its
    /// real action, read by the designer's own importer.
    pub document: Option<String>,
}

/// One log level the user can pick, and the boxed line it leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReviewLevel {
    pub pick: PluginLogPick,
    /// `None` for off.
    pub text: Option<String>,
    pub louder: Option<String>,
}

/// What would be installed. One waits at a time, for five minutes; it can be answered once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReview {
    pub ticket: u64,
    pub id: String,
    pub name: String,
    pub version: String,
    /// 64 hex digits.
    pub sha256: String,
    pub key_id: String,
    pub origin: PluginPackageOrigin,
    /// Stable: `published`, `not_published`, `not_checked`.
    pub standing: String,
    pub standing_text: String,
    /// The version it replaces: an update.
    pub previous: Option<String>,
    pub replaces_unpublished: bool,
    pub lines: Vec<PluginReviewLine>,
    /// Kinds of grant the new version no longer asks for.
    pub dropped: Vec<String>,
    pub content: Vec<PluginReviewContent>,
    /// Not empty: `plugin_install` needs one of these as `log`.
    pub levels: Vec<PluginReviewLevel>,
    /// The boxed line above all others.
    pub louder: Option<String>,
}

impl From<&Ticket> for PluginReview {
    fn from(t: &Ticket) -> Self {
        let r = &t.review;
        Self {
            ticket: t.number,
            id: r.id.to_string(),
            name: r.name.clone(),
            version: r.version.to_string(),
            sha256: hex(&r.sha256),
            key_id: r.signer.key_id().to_string(),
            origin: r.origin.into(),
            standing: r.standing.as_str().into(),
            standing_text: r.standing.text().into(),
            previous: r.previous.map(|v| v.to_string()),
            replaces_unpublished: r.replaces_unpublished,
            lines: (r.lines.iter())
                .map(|l| PluginReviewLine {
                    kind: l.kind.into(),
                    text: l.text.clone(),
                    more: l.more,
                })
                .collect(),
            dropped: r.dropped.iter().map(|d| (*d).into()).collect(),
            content: (r.content.iter())
                .map(|c| PluginReviewContent {
                    kind: c.kind.as_str().into(),
                    name: c.name.clone(),
                    change: c.change.as_str().into(),
                    document: c.document.clone(),
                })
                .collect(),
            levels: (r.levels.iter())
                .map(|l| PluginReviewLevel {
                    pick: l.pick.into(),
                    text: l.text.map(Into::into),
                    louder: l.louder.clone(),
                })
                .collect(),
            louder: r.louder.clone(),
        }
    }
}

/// `plugin_install`: the log level, exactly when the review offers levels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginInstallRequest {
    pub ticket: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<PluginLogPick>,
}

/// `plugin_review_cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginTicketRequest {
    pub ticket: u64,
}

/// `plugin_set_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginLogRequest {
    pub id: String,
    pub log: PluginLogPick,
}

/// `plugin_set_data_limit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDataLimitRequest {
    pub id: String,
    pub bytes: u64,
}

/// What an uninstall does with what the plugin saved. The user answers; there is no default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSavedAnswer {
    Keep,
    Delete,
}

impl From<PluginSavedAnswer> for Saved {
    fn from(a: PluginSavedAnswer) -> Self {
        match a {
            PluginSavedAnswer::Keep => Self::Keep,
            PluginSavedAnswer::Delete => Self::Delete,
        }
    }
}

/// `plugin_uninstall`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginUninstallRequest {
    pub id: String,
    pub saved: PluginSavedAnswer,
}

/// What one removed plugin left on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginKeptItem {
    pub id: String,
    pub bytes: u64,
}

/// "Data of removed plugins".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginKeptData {
    pub items: Vec<PluginKeptItem>,
}

impl From<Vec<Kept>> for PluginKeptData {
    fn from(kept: Vec<Kept>) -> Self {
        let items = kept.into_iter().map(|k| PluginKeptItem {
            id: k.id.to_string(),
            bytes: k.bytes,
        });
        Self {
            items: items.collect(),
        }
    }
}

/// A refusal as the window gets it: the text is fixed, or the app's own.
pub fn refused(r: Refusal) -> AppError {
    let code = match &r {
        Refusal::Cancelled => ErrorCode::Cancelled,
        Refusal::Busy | Refusal::StillStopping => ErrorCode::Busy,
        Refusal::TicketOver => ErrorCode::Stale,
        Refusal::PickALevel => ErrorCode::NeedsDecision,
        _ => ErrorCode::Invalid,
    };
    AppError::new(code, r.to_string())
}

/// What one live value of a plugin is. The kinds and units of the signal catalogue, without
/// alerts, pulses, times and ratio lists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum PluginValueKind {
    Bool,
    Number { unit: String, min: f64, max: f64 },
    Count,
    State { keys: Vec<String> },
    Text { max_chars: u16 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginValueDef {
    /// The value's id is `plugin.<slug>.<name>`.
    pub name: String,
    pub kind: PluginValueKind,
}

/// `plugin_values`: a plugin of this app that can have live values of its own (spec 22.11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginValueSource {
    pub id: String,
    pub slug: String,
    /// The app's own name for it, never the package's.
    pub name: String,
    /// Its package is there and whole.
    pub installed: bool,
    /// What the package declares; empty while it is not installed.
    pub values: Vec<PluginValueDef>,
}

/// Every command here in a build without sandboxed plugins.
pub fn not_available() -> AppError {
    AppError::new(
        ErrorCode::Invalid,
        "not available in this version of the app",
    )
}

/// The sandboxed plugins of a build that has some. Called on the blocking pool; none of its
/// calls may be made from the plugin host's own thread except [`Self::package`], [`Self::info`]
/// and [`Self::documents_changed`].
pub trait PluginPackages: Send + Sync {
    /// `None`: `id` is no sandboxed plugin.
    fn package(&self, id: &str) -> Option<PluginPackage>;
    fn info(&self) -> PluginPackagesInfo;
    /// The cockpit content of the plugins that are installed, on and may run, each file checked
    /// against the installed package. As they are in the package: the designer reads them as it
    /// reads an import.
    fn documents(&self, kind: PackKind) -> Vec<PackDocument>;
    /// Would [`Self::documents`] answer something else than when this was last asked? From the
    /// plugin host's thread, after each of its passes.
    fn documents_changed(&self) -> bool;
    /// The live values of the plugins that run, by id, encoded as `telemetry_signals` encodes a
    /// signal's; and a number that grows with every change. For this PC's own windows only.
    fn values(&self) -> (u64, BTreeMap<String, serde_json::Value>);
    /// Whose live values there can be, and what each is.
    fn value_sources(&self) -> Vec<PluginValueSource>;
    /// The user turns `id` on: an old stop list is read first.
    fn before_start(&self, id: &str);
    fn review_index(&self, id: &str) -> CmdResult<PluginReview>;
    /// Opens the system's file dialog. `None`: the user picked nothing.
    fn review_file(&self) -> CmdResult<Option<PluginReview>>;
    fn cancel(&self, ticket: u64);
    fn install(&self, req: PluginInstallRequest) -> CmdResult<()>;
    fn set_log(&self, req: PluginLogRequest) -> CmdResult<()>;
    fn set_data_limit(&self, req: PluginDataLimitRequest) -> CmdResult<()>;
    fn delete_data(&self, id: &str) -> CmdResult<()>;
    fn start_empty(&self, id: &str) -> CmdResult<()>;
    fn uninstall(&self, req: PluginUninstallRequest) -> CmdResult<()>;
    fn remove_all(&self) -> CmdResult<()>;
    /// Asks first, then reads the official list.
    fn repair_stop_list(&self) -> CmdResult<()>;
    fn kept(&self) -> PluginKeptData;
    fn delete_kept(&self, id: &str) -> CmdResult<()>;
}
