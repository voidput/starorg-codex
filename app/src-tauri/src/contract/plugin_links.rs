//! Links for sandboxed plugins and the buttons on their pages, in contract form
//! (docs/plans/specs/plugin-sandbox.md, section 22.16). Mirrored in
//! `app/src/lib/contract/pluginlinks.ts`.
//!
//! - A link reaches the app through [`crate::deeplink`], which emits [`PLUGIN_LINK_EVENT`] without
//!   a payload: every window hears an event, and only the main one may fetch the question.
//! - The window sends a ticket and an answer, never a value of the link.
//! - The labels are the package's words, held to one short line without hidden characters. Only
//!   these commands and the review have them; the rows of `plugins_list` do not.

use super::open::OpenScreen;
use super::plugins::PluginIdRequest;
use super::types::*;
use super::{Backend, BackendState, run};
use crate::pluginlink::{LinkDesk, Values};
use serde::{Deserialize, Serialize};
use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::LinkDecl;

/// Event name of "a plugin link arrived" (no payload; `plugin_link_pending` has it).
pub const PLUGIN_LINK_EVENT: &str = "plugin-link";

/// One value of a link, as the question shows it: plain text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLinkValue {
    pub name: String,
    pub text: String,
}

impl std::fmt::Debug for PluginLinkValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PluginLinkValue(..)")
    }
}

/// What the window shows after a plugin link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum PluginLinkPending {
    /// The question, until it is answered or 10 minutes old.
    Ask {
        ticket: u64,
        /// The plugin's row in `plugins_list`.
        id: String,
        /// What the lists call it: a private plugin's own name when there is one to show.
        plugin: String,
        /// The user's label of a private plugin's maker. Beside the name, which is the maker's text.
        #[serde(default)]
        maker: Option<String>,
        /// The id inside a private plugin's package.
        own_id: Option<String>,
        link: String,
        /// The package's words.
        label: String,
        /// In the order the package declares them.
        values: Vec<PluginLinkValue>,
        /// It only opens the plugin's page: "always" may be answered.
        opens_page: bool,
    },
    /// The plugin is there, and is off or may not run. Nothing was done.
    Off {
        ticket: u64,
        id: String,
        plugin: String,
        #[serde(default)]
        maker: Option<String>,
        own_id: Option<String>,
    },
    /// Show the plugin's page: the user allowed this link for good. Told once.
    Page { id: String },
    /// The link was refused, or is for no plugin that takes links here. Told once.
    Ignored,
}

impl PluginLinkPending {
    /// The question's number; `None`: there is nothing to answer.
    pub fn ticket(&self) -> Option<u64> {
        match self {
            Self::Ask { ticket, .. } | Self::Off { ticket, .. } => Some(*ticket),
            Self::Page { .. } | Self::Ignored => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginLinkAnswer {
    Cancel,
    Open,
    /// Open, and do not ask again for this link. Only with `opens_page`.
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginLinkAnswerRequest {
    pub ticket: u64,
    pub answer: PluginLinkAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLinkAnswered {
    /// Show the page of this plugin.
    pub page: Option<String>,
}

/// What a parameter takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum PluginLinkParamKind {
    Text { max_length: u16 },
    Number { min: f64, max: f64 },
    Bool,
    Choice { choices: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginLinkParam {
    pub name: String,
    pub required: bool,
    pub kind: PluginLinkParamKind,
}

/// A link the installed package takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginLink {
    pub name: String,
    /// The package's words.
    pub label: String,
    pub opens_page: bool,
    /// The user allowed it for good: `plugin_link_ask_again` takes that back.
    pub always: bool,
    pub params: Vec<PluginLinkParam>,
}

/// A button on the plugin's page. Exactly one of `address` and `screen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginOpen {
    pub name: String,
    /// The package's words.
    pub label: String,
    /// Shown beside the button: the host and path of the `https` address.
    pub address: Option<String>,
    pub screen: Option<OpenScreen>,
}

/// `plugin_links`: empty for a plugin that has none or may not run now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginLinks {
    /// The SHA-256 of the package they were read from, 64 hex digits; `plugin_open` sends it back.
    pub file: String,
    pub links: Vec<PluginLink>,
    pub opens: Vec<PluginOpen>,
}

/// A link of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginLinkRequest {
    pub id: String,
    pub name: String,
}

/// The user's press on a button. `file`: [`PluginLinks::file`] of the list the button was shown
/// from; a press on a button of another package opens nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginOpenRequest {
    pub id: String,
    pub name: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginOpened {
    /// The window shows this screen; `null`: the browser has the address.
    pub screen: Option<OpenScreen>,
}

/// What the question shows of the plugin. None of it goes to Activity.
pub struct Who {
    /// What the lists call it.
    pub shown: String,
    /// The user's label of a private plugin's maker.
    pub maker: Option<String>,
    /// The id inside the package of a private plugin.
    pub own_id: Option<String>,
}

/// The plugin a link names.
pub enum Found {
    /// Nobody's id, a built-in's, or a plugin that was given no `links`.
    Unknown,
    /// It is off or may not run.
    Off {
        slot: String,
        /// The fixed name of its row, for Activity.
        name: String,
        who: Who,
    },
    On(FoundPlugin),
}

pub struct FoundPlugin {
    /// The id of its row.
    pub slot: String,
    /// The fixed name of its row, for Activity.
    pub name: String,
    pub who: Who,
    /// The SHA-256 of the package its links were read from.
    pub file: [u8; 32],
    pub links: Vec<LinkDecl>,
    /// The names of the links the user allowed for good.
    pub always: Vec<String>,
}

/// What the sandboxed plugins do for links and buttons. Called on the blocking pool.
pub trait PluginLinkHost: Send + Sync {
    /// By the id inside the package: what a link names. A row's own id is no plugin's.
    fn find(&self, id: &PluginId) -> Found;
    /// Refused unless the package of the row `slot` is still `file` and may run.
    fn is_still(&self, slot: &str, file: [u8; 32]) -> CmdResult<()>;
    /// Hands the running plugin the link the user said yes to; [`Self::is_still`] first.
    fn hand(&self, slot: &str, file: [u8; 32], link: &str, values: Values) -> CmdResult<()>;
    /// Asks no more for a link of the package `file` that only opens the page;
    /// [`Self::is_still`] first.
    fn allow_always(&self, slot: &str, file: [u8; 32], link: &str) -> CmdResult<()>;
    /// Asks for this link again.
    fn ask_again(&self, slot: &str, link: &str) -> CmdResult<()>;
    fn declared(&self, slot: &str) -> CmdResult<PluginLinks>;
    /// The user pressed the button `name` on the page of `slot`, shown from the package `file` (hex
    /// digits). Returns the fixed name of its row too, for Activity.
    fn open(&self, slot: &str, name: &str, file: &str) -> CmdResult<(PluginOpened, String)>;
}

fn links(b: &dyn Backend) -> CmdResult<&dyn PluginLinkHost> {
    let packages = b.plugins_packages().map(|p| p.links());
    packages.ok_or_else(super::plugins::not_available)
}

/// What the last plugin link left to show. A question comes again until it is answered.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_link_pending(
    desk: tauri::State<'_, LinkDesk>,
) -> CmdResult<Option<PluginLinkPending>> {
    Ok(desk.pending(std::time::Instant::now()))
}

/// The user's answer to the question with this ticket.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_link_answer(
    state: tauri::State<'_, BackendState>,
    desk: tauri::State<'_, LinkDesk>,
    req: PluginLinkAnswerRequest,
) -> CmdResult<PluginLinkAnswered> {
    let desk = desk.inner().clone();
    run(&state, move |b| {
        let now = std::time::Instant::now();
        let (done, line) = desk.answer(req.ticket, req.answer, links(b).ok(), now)?;
        if let Some((level, line)) = line {
            b.link_activity(level, &line);
        }
        Ok(done)
    })
    .await
}

/// The links and buttons of the plugin in a row.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_links(
    state: tauri::State<'_, BackendState>,
    req: PluginIdRequest,
) -> CmdResult<PluginLinks> {
    run(&state, move |b| links(b)?.declared(&req.id)).await
}

/// Takes back "Always allow this link".
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_link_ask_again(
    state: tauri::State<'_, BackendState>,
    req: PluginLinkRequest,
) -> CmdResult<PluginLinks> {
    run(&state, move |b| {
        let host = links(b)?;
        host.ask_again(&req.id, &req.name)?;
        host.declared(&req.id)
    })
    .await
}

/// The user pressed a button of the plugin's page. No plugin can ask for this.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_open(
    state: tauri::State<'_, BackendState>,
    req: PluginOpenRequest,
) -> CmdResult<PluginOpened> {
    run(&state, move |b| {
        let (done, plugin) = links(b)?.open(&req.id, &req.name, &req.file)?;
        let line = crate::pluginlink::press_line(&plugin, &req.name);
        b.link_activity(LogLevel::Info, &line);
        Ok(done)
    })
    .await
}

/// Command names, in handler order (all in [`super::COMMAND_NAMES`] and the TS client's
/// `COMMANDS`).
pub const PLUGIN_LINK_COMMAND_NAMES: &[&str] = &[
    "plugin_link_pending",
    "plugin_link_answer",
    "plugin_links",
    "plugin_link_ask_again",
    "plugin_open",
];
