//! Open links in contract form: a `starorg-codex://open/<screen>?q=<text>` link
//! ([`crate::openlink`]) opens a screen with its search filled in. Mirrored in
//! `app/src/lib/contract/open.ts`.
//!
//! The link reaches the app through [`crate::deeplink`], which emits [`OPEN_LINK_EVENT`] with
//! the [`OpenLink`] and holds it in [`crate::openlink::PendingOpen`] for a cold start; the UI
//! takes it with `open_pending_link` on mount and after each event. Nothing here writes,
//! applies, launches or turns anything on, and none of it depends on the relay.

use super::types::*;
use serde::{Deserialize, Serialize};

/// Event name of "an open link arrived"; the payload is the [`OpenLink`].
pub const OPEN_LINK_EVENT: &str = "open-link";

/// The screens an open link can name (the link's path; lowercase on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenScreen {
    Blueprints,
    Mining,
    Commodities,
    Loot,
    Wikelo,
    Shops,
    /// Missions & stats (the UI's `tele-missions` screen).
    Missions,
    /// Navigation (the UI's `nav` screen); its text may be a place link ([`crate::navlink`]).
    Navigation,
}

impl OpenScreen {
    pub const ALL: [OpenScreen; 8] = [
        OpenScreen::Blueprints,
        OpenScreen::Mining,
        OpenScreen::Commodities,
        OpenScreen::Loot,
        OpenScreen::Wikelo,
        OpenScreen::Shops,
        OpenScreen::Missions,
        OpenScreen::Navigation,
    ];

    /// The name in a link.
    pub fn name(self) -> &'static str {
        match self {
            OpenScreen::Blueprints => "blueprints",
            OpenScreen::Mining => "mining",
            OpenScreen::Commodities => "commodities",
            OpenScreen::Loot => "loot",
            OpenScreen::Wikelo => "wikelo",
            OpenScreen::Shops => "shops",
            OpenScreen::Missions => "missions",
            OpenScreen::Navigation => "navigation",
        }
    }

    /// A link's screen name, in any case.
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|x| x.name().eq_ignore_ascii_case(s))
    }

    /// The screen as the sidebar names it (Activity lines).
    pub fn label(self) -> &'static str {
        match self {
            OpenScreen::Blueprints => "Blueprints",
            OpenScreen::Mining => "Mining",
            OpenScreen::Commodities => "Commodities",
            OpenScreen::Loot => "Loot",
            OpenScreen::Wikelo => "Wikelo",
            OpenScreen::Shops => "Shops",
            OpenScreen::Missions => "Missions & stats",
            OpenScreen::Navigation => "Navigation",
        }
    }
}

/// A checked open link: the screen and the search for its search box (trimmed, at most 200
/// characters, may be empty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenLink {
    pub screen: OpenScreen,
    pub q: String,
}

/// `open_pending_link`: the open link that arrived before the UI listened (or since), cleared;
/// `null` when none is waiting or it is older than 10 minutes. Changes nothing else.
#[tauri::command(rename_all = "snake_case")]
pub async fn open_pending_link(
    pending: tauri::State<'_, crate::openlink::PendingOpen>,
) -> CmdResult<Option<OpenLink>> {
    Ok(pending.take_at(std::time::Instant::now()))
}

/// Command names, in handler order (all in [`super::COMMAND_NAMES`] and the TS client's
/// `COMMANDS`).
pub const OPEN_COMMAND_NAMES: &[&str] = &["open_pending_link"];
