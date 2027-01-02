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
use super::plugins::PluginOption;
use super::types::*;
use serde::{Deserialize, Serialize};
use starorg_plugin_api::{ContentGrant, LogGrant};
use starorg_plugin_host::installed::{Origin, time_text};
use starorg_plugin_host::installer::{InstalledView, Kept, Saved, Ticket};
use starorg_plugin_host::package::hex;
use starorg_plugin_host::private::{MAX_KEYS, PrivateError, PrivateList, Unread};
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
    /// A file signed with a key the user added on this PC.
    Private,
}

impl From<Origin> for PluginPackageOrigin {
    fn from(o: Origin) -> Self {
        match o {
            Origin::Index => Self::Index,
            Origin::File => Self::File,
            Origin::Private => Self::Private,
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
    /// Overlay templates.
    #[serde(default)]
    pub overlays: u32,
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
                    overlays: n(ContentGrant::Overlays),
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

/// How far the browser sign-in is that the user last began with Connect. The plugin host's own
/// view of it: no word of the plugin or of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSignInPhase {
    /// None is under way: none was begun, or the last one is kept (`signed_in`).
    None,
    /// For the browser, or for what the plugin makes of it.
    Waiting,
    /// The site said no.
    Refused,
    /// It took too long, the browser did not open, or the sign-in could not be kept.
    Failed,
}

/// A sandboxed plugin's row has this beside the fields of every plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPackage {
    /// Stable: `ready`, `not_installed`, `blocked_by_starorg`, `list_too_old`,
    /// `stop_list_unreadable`, `stop_list_newer`, `held_not_listed`, `not_the_published`,
    /// `withdrawn`, `older_than_published`, `needs_newer_app`, `below_minimum`, `key_not_known`,
    /// `changing`, `installed_list_unreadable`, `installed_list_not_opened`. A private plugin
    /// also: `needs_keyring`, `private_keys_unreadable`,
    /// `private_keys_not_opened`, `private_key_gone`, `not_the_installed`.
    pub state: String,
    /// Shown as is; empty when ready.
    pub text: String,
    /// Bytes sent to its named hosts today (UTC).
    pub sent_today: u64,
    pub sent_per_day: u64,
    /// A browser sign-in is kept for it in the system's password store: Disconnect
    /// (`plugin_sign_out`) deletes it, whatever state the plugin is in. Never the sign-in itself.
    pub signed_in: bool,
    /// A new list comes when it changes, except that `waiting` turns into `failed` by itself when
    /// a step takes over 150 seconds.
    pub sign_in_phase: PluginSignInPhase,
    /// It signs in at a server whose address the user has not entered yet
    /// (`plugin_set_address`): Connect does nothing before that.
    pub needs_address: bool,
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
    /// `looks`, `panels`, `mfds`, `overlays`.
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
    /// Stable: `published`, `not_published`, `not_checked`, `private`.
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
    /// Exactly with the standing `private`; `standing_text` is then a boxed line too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<PrivateReviewInfo>,
}

/// What a review says of a private plugin beside its rows. The `id` of the review is the slot's, its
/// `name` what the plugin is called once it is installed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateReviewInfo {
    /// The id inside the package.
    pub own_id: String,
    /// The name of the key on the user's list; for a new maker the plugin's own id.
    pub label: String,
    /// The fingerprint of its maker's key, when the key came with the file and is not on this
    /// PC's list: installing it puts the key there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_maker: Option<String>,
    /// With `new_maker`: this key was on the list before and was taken off it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed_before: bool,
    /// What the installed version is called, when the update gives it another name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_name: Option<String>,
    /// It replaces another file with the same version.
    pub same_version: bool,
    /// The switches it brings, and those the update takes away.
    #[serde(default)]
    pub options: Vec<PluginReviewOption>,
}

/// One switch of a private plugin, in its maker's words.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReviewOption {
    pub label: String,
    pub help: Option<String>,
    /// `new`, `changed` (its words), `same`, `gone`. New and changed ones are off after the
    /// install.
    pub change: String,
}

impl std::fmt::Debug for PluginReviewOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PluginReviewOption({})", self.change)
    }
}

impl std::fmt::Debug for PrivateReviewInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrivateReviewInfo({})", self.same_version)
    }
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
            standing_text: r.standing_text(),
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
            private: r.private.as_ref().map(|p| PrivateReviewInfo {
                own_id: p.own_id.to_string(),
                label: p.label.clone(),
                new_maker: p.new_maker.clone(),
                removed_before: p.removed_before,
                previous_name: p.previous_name.clone(),
                same_version: p.same_version,
                options: (r.options.iter())
                    .map(|o| PluginReviewOption {
                        label: o.label.clone(),
                        help: o.help.clone(),
                        change: o.change.as_str().into(),
                    })
                    .collect(),
            }),
        }
    }
}

/// How the list of the user's own keys is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivateKeysState {
    Ok,
    /// Changed by something else, or damaged: "Start anew" is offered.
    Unreadable,
    /// It cannot be opened now.
    NotOpened,
    /// The system has no keyring, or it gives no answer.
    NoKeyring,
}

/// A signing key the user added.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateKeyInfo {
    pub key_id: String,
    pub label: String,
    /// UTC, seconds.
    pub added_at: String,
}

impl std::fmt::Debug for PrivateKeyInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrivateKeyInfo({})", self.key_id)
    }
}

/// A private plugin that is installed, or was.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivatePluginInfo {
    /// The id of its row in `plugins_list`; empty when it has none any more.
    pub slot: String,
    /// The id inside its package.
    pub own_id: String,
    pub key_id: String,
    pub installed: bool,
    /// The host name of the server the user entered for it. Here and nowhere else: the plugin
    /// list goes to every window and says only `needs_address`.
    pub address: Option<String>,
}

impl std::fmt::Debug for PrivatePluginInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrivatePluginInfo({})", self.slot)
    }
}

/// `private_keys`: the one answer, beside a review, that names the user's keys and the ids of
/// what they signed. For the main window only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateKeys {
    pub state: PrivateKeysState,
    /// Shown as is; empty when `state` is `ok`.
    pub text: String,
    /// With `unreadable`: nothing says any more which private plugin some saved data is from. No
    /// plugin gets that back after `private_keys_start_anew`, so "it is there again" is not said.
    pub nobodys_data: bool,
    /// At most this many.
    pub max_keys: u32,
    pub keys: Vec<PrivateKeyInfo>,
    pub plugins: Vec<PrivatePluginInfo>,
}

impl From<&PrivateList> for PrivateKeys {
    fn from(l: &PrivateList) -> Self {
        Self {
            state: PrivateKeysState::Ok,
            text: String::new(),
            nobodys_data: false,
            max_keys: MAX_KEYS as u32,
            keys: (l.keys().iter())
                .map(|k| PrivateKeyInfo {
                    key_id: k.id.to_string(),
                    label: k.label.clone(),
                    added_at: time_text(k.added),
                })
                .collect(),
            plugins: (l.plugins().iter())
                .map(|p| PrivatePluginInfo {
                    slot: p.slot.as_ref().map(ToString::to_string).unwrap_or_default(),
                    own_id: p.own_id.to_string(),
                    key_id: p.key.to_string(),
                    installed: false,
                    address: None,
                })
                .collect(),
        }
    }
}

impl From<Unread> for PrivateKeys {
    fn from(why: Unread) -> Self {
        Self {
            state: match why {
                Unread::NoKeyring => PrivateKeysState::NoKeyring,
                Unread::Damaged => PrivateKeysState::Unreadable,
                Unread::NotOpened => PrivateKeysState::NotOpened,
            },
            text: PrivateError::from(why).to_string(),
            nobodys_data: false,
            max_keys: MAX_KEYS as u32,
            keys: Vec::new(),
            plugins: Vec::new(),
        }
    }
}

/// `private_key_add`. A system dialog asks before anything is kept.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateKeyAddRequest {
    /// The public key: the text of a minisign `.pub` file, or its key line.
    pub key: String,
    /// The user's name for it.
    pub label: String,
}

impl std::fmt::Debug for PrivateKeyAddRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PrivateKeyAddRequest(..)")
    }
}

/// `private_key_remove`: uninstalls what the key signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateKeyRemoveRequest {
    pub key_id: String,
    pub saved: PluginSavedAnswer,
}

/// `private_keys_start_anew`: only while the list is `unreadable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateKeysAnewRequest {
    pub saved: PluginSavedAnswer,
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

/// `plugin_set_address`: the server of a plugin that was given `user_server`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginAddressRequest {
    pub id: String,
    /// What the user typed or pasted; only its host name is kept. `None`: take it away.
    pub address: Option<String>,
}

impl std::fmt::Debug for PluginAddressRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PluginAddressRequest({})", self.id)
    }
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
    /// What the lists call it: a private plugin's own name when there is one to show.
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
    /// What the windows call the private plugin in `id` (spec 22.15.14). `None`: the name of its
    /// row. From the plugin host's thread too.
    fn shown_name(&self, _id: &str) -> Option<String> {
        None
    }
    /// Gives private plugins in `refs` the name they are shown with. Nothing requires one, so they
    /// stand only where a list says who uses something.
    fn name_refs(&self, refs: &mut [super::plugins::PluginRef]) {
        for r in refs {
            if let Some(name) = self.shown_name(&r.id) {
                r.name = name;
            }
        }
    }
    /// The row of `id` is left out of the served list: a private one with nothing in it, while
    /// Developer tools is off.
    fn hides(&self, _id: &str) -> bool {
        false
    }
    /// `None`: as in a build without sandboxed plugins.
    fn info(&self) -> Option<PluginPackagesInfo>;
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
    /// The switches the private plugin in `id` brings, under those of its row. From the plugin
    /// host's thread too.
    fn options(&self, _id: &str) -> Vec<PluginOption> {
        Vec::new()
    }
    /// Changes one of [`Self::options`]; the caller has looked that it is one. The plugin gets a
    /// fresh instance.
    fn set_option(&self, _id: &str, _key: &str, _on: bool) -> CmdResult<()> {
        Err(not_available())
    }
    /// The user turns `id` on: an old stop list is read first.
    fn before_start(&self, id: &str);
    fn review_index(&self, id: &str) -> CmdResult<PluginReview>;
    /// Opens the system's file dialog. `None`: the user picked nothing.
    fn review_file(&self) -> CmdResult<Option<PluginReview>>;
    fn cancel(&self, ticket: u64);
    fn install(&self, req: PluginInstallRequest) -> CmdResult<()>;
    fn set_log(&self, req: PluginLogRequest) -> CmdResult<()>;
    fn set_data_limit(&self, req: PluginDataLimitRequest) -> CmdResult<()>;
    fn set_address(&self, req: PluginAddressRequest) -> CmdResult<()>;
    fn delete_data(&self, id: &str) -> CmdResult<()>;
    fn start_empty(&self, id: &str) -> CmdResult<()>;
    fn uninstall(&self, req: PluginUninstallRequest) -> CmdResult<()>;
    /// The user pressed Connect: the running plugin may open the browser once. Nothing else
    /// starts a sign-in.
    fn sign_in(&self, id: &str) -> CmdResult<()>;
    /// Deletes what is kept of the sign-in, also with the plugin stopped, blocked or failed.
    fn sign_out(&self, id: &str) -> CmdResult<()>;
    fn remove_all(&self) -> CmdResult<()>;
    /// Asks first, then reads the official list.
    fn repair_stop_list(&self) -> CmdResult<()>;
    fn kept(&self) -> PluginKeptData;
    fn delete_kept(&self, id: &str) -> CmdResult<()>;
    /// The user's own signing keys (spec 22.15). Refused in a build that takes none.
    fn private_keys(&self) -> CmdResult<PrivateKeys>;
    /// The user presses "Try again" at a keyring that gave no answer: only this asks it again.
    fn private_keys_retry(&self) -> CmdResult<()>;
    /// Asks first.
    fn private_key_add(&self, req: PrivateKeyAddRequest) -> CmdResult<()>;
    /// Asks first.
    fn private_key_remove(&self, req: PrivateKeyRemoveRequest) -> CmdResult<()>;
    /// Asks first.
    fn private_keys_start_anew(&self, req: PrivateKeysAnewRequest) -> CmdResult<()>;
    /// The links these plugins take and the buttons on their pages.
    fn links(&self) -> &dyn super::plugin_links::PluginLinkHost;
}
