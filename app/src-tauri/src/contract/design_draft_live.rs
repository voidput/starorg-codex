//! Steering a draft while the assistant works on it (docs/plans/specs/mcp-cockpit-designs.md, "Live
//! drafts, comments and a draft on a display"): its earlier rounds, the player's comments with the
//! assistant's answers, and the draft on one of the player's displays. The files are
//! `starorg_mcp::designs`'; the display's state is [`crate::draft_display`]. Mirrored in
//! `app/src/lib/contract/designDrafts.ts`.
//!
//! Main window only, but for `design_draft_hide` and `design_draft_on_display`, which a display
//! calls about itself. With the player's switch off they give nothing. Nothing here saves: that is
//! `design_draft_save` alone, with the round the player saw.

use serde::{Deserialize, Serialize};
use starorg_mcp::designs::comments::{Comment, CommentState, CommentsState, NewComment, On};
use starorg_mcp::designs::drafts::Draft;
use starorg_mcp::designs::rounds::KeptRound;
use starorg_mcp::store::ToolError;

use super::design_drafts::{DesignDraft, DesignDraftsBackend, view};
use super::types::*;
use super::{BackendState, run};
use crate::display::Slot;
use crate::draft_display::{self, DraftDisplay};

/// Event for the main window, [`DesignDraftCommentsEvent`]: a draft's comments changed, or an
/// assistant began or stopped waiting for the player.
pub const DESIGN_DRAFT_COMMENTS_EVENT: &str = "design-draft-comments";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesignDraftCommentsEvent {
    /// The draft.
    pub id: String,
}

/// An earlier round that is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesignDraftRoundInfo {
    pub round: u32,
    /// Unix seconds.
    pub updated: u64,
    pub name: String,
}

impl From<KeptRound> for DesignDraftRoundInfo {
    fn from(r: KeptRound) -> Self {
        Self {
            round: r.round,
            updated: r.updated,
            name: r.name,
        }
    }
}

/// How many comments a draft has, by state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DesignDraftCommentCounts {
    pub open: u32,
    pub seen: u32,
    pub answered: u32,
}

impl DesignDraftCommentCounts {
    pub(super) fn of(list: &[Comment]) -> Self {
        let n = |s| list.iter().filter(|c| c.state == s).count() as u32;
        Self {
            open: n(CommentState::Open),
            seen: n(CommentState::Seen),
            answered: n(CommentState::Answered),
        }
    }
}

/// `design_draft_round`: one earlier round.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftRoundRequest {
    pub id: String,
    pub round: u32,
}

/// `design_draft_go_back`: from the round the player sees as the newest to an earlier one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftGoBack {
    pub id: String,
    /// Has to be the current one still.
    pub round: u32,
    pub to: u32,
}

/// `design_draft_comments`, and which draft.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftRef {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DesignDraftComments {
    pub state: CommentsState,
    /// Oldest first.
    pub comments: Vec<Comment>,
    /// An assistant waits for the player's word on this draft now.
    pub waiting: bool,
}

/// `design_draft_comment_put`: a new comment, or new words for an earlier one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftCommentPut {
    pub id: String,
    #[serde(default)]
    pub comment: Option<String>,
    /// The round the player looked at.
    pub round: u32,
    pub on: On,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftCommentRef {
    pub id: String,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftCommentsDelete {
    pub id: String,
    pub comments: Vec<String>,
}

/// `design_draft_show`: the draft on a display.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DesignDraftShow {
    pub id: String,
    pub slot: Slot,
    /// With live values instead of samples.
    #[serde(default)]
    pub live: bool,
}

/// The draft that is on a display.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignDraftOnDisplay {
    pub slot: Slot,
    pub id: String,
    pub live: bool,
    /// The display was closed before the draft came on it: it closes again at the stop.
    pub opened: bool,
    /// The current round; none when the draft cannot be read just now.
    pub round: Option<u32>,
    /// For that display only, and not when it named this round as the one it has.
    pub draft: Option<DesignDraft>,
}

/// The folder's words for the player.
fn said(e: ToolError) -> AppError {
    let mut c = e.0.chars();
    let first: String = c.next().into_iter().flat_map(char::to_uppercase).collect();
    AppError::new(ErrorCode::Invalid, format!("{first}{}.", c.as_str()))
}

/// A kept round as a draft: what belongs to the current one (answers, comments) is left empty.
fn old_round(d: Draft) -> DesignDraft {
    DesignDraft {
        answered: true,
        ..DesignDraft::bare(d)
    }
}

/// The steering half of the backend; all of it over the drafts folder.
pub trait DesignDraftLiveBackend: DesignDraftsBackend {
    fn design_draft_round(&self, a: DesignDraftRoundRequest) -> CmdResult<Option<DesignDraft>> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(None);
        };
        Ok(folder
            .read_round(&a.id, a.round)
            .map_err(said)?
            .map(old_round))
    }

    fn design_draft_go_back(&self, a: DesignDraftGoBack) -> CmdResult<Option<DesignDraft>> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(None);
        };
        let d = folder.go_back(&a.id, a.round, a.to).map_err(said)?;
        Ok(d.map(|d| view(&folder, d)))
    }

    fn design_draft_comments(&self, a: DesignDraftRef) -> CmdResult<DesignDraftComments> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(DesignDraftComments::default());
        };
        let c = folder.comments(&a.id).map_err(said)?;
        Ok(DesignDraftComments {
            state: c.state,
            comments: c.list,
            waiting: folder.waited_for(&a.id),
        })
    }

    fn design_draft_comment_put(&self, a: DesignDraftCommentPut) -> CmdResult<Option<Comment>> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(None);
        };
        let n = NewComment {
            comment: a.comment,
            round: a.round,
            on: a.on,
            text: a.text,
        };
        folder.put_comment(&a.id, n).map_err(said)
    }

    fn design_draft_comment_reopen(&self, a: DesignDraftCommentRef) -> CmdResult<bool> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(false);
        };
        folder.reopen_comment(&a.id, &a.comment).map_err(said)
    }

    fn design_draft_comments_delete(&self, a: DesignDraftCommentsDelete) -> CmdResult<bool> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(false);
        };
        folder.delete_comments(&a.id, &a.comments).map_err(said)
    }

    /// The round of a draft that waits; `None` when it does not, or the switch is off.
    fn design_draft_now(&self, id: &str) -> CmdResult<Option<u32>> {
        let Some(folder) = self.design_drafts_folder() else {
            return Ok(None);
        };
        Ok(folder.read(id).map_err(said)?.map(|d| d.round))
    }
}

impl<T: DesignDraftsBackend + ?Sized> DesignDraftLiveBackend for T {}

/// One earlier round of a draft. `null`: it is not kept any more.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_round(
    state: tauri::State<'_, BackendState>,
    req: DesignDraftRoundRequest,
) -> CmdResult<Option<DesignDraft>> {
    run(&state, move |b| b.design_draft_round(req)).await
}

/// The content of an earlier round as a new one. `null`: `round` is not the current one any more;
/// nothing was changed.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_go_back<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: DesignDraftGoBack,
) -> CmdResult<Option<DesignDraft>> {
    let r = run(&state, move |b| b.design_draft_go_back(req)).await;
    follow(app).await;
    r
}

#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_comments(
    state: tauri::State<'_, BackendState>,
    req: DesignDraftRef,
) -> CmdResult<DesignDraftComments> {
    run(&state, move |b| b.design_draft_comments(req)).await
}

/// `null`: the draft is gone.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_comment_put(
    state: tauri::State<'_, BackendState>,
    req: DesignDraftCommentPut,
) -> CmdResult<Option<Comment>> {
    run(&state, move |b| b.design_draft_comment_put(req)).await
}

/// `false`: the comment or its draft is gone.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_comment_reopen(
    state: tauri::State<'_, BackendState>,
    req: DesignDraftCommentRef,
) -> CmdResult<bool> {
    run(&state, move |b| b.design_draft_comment_reopen(req)).await
}

/// `false`: none of them was there.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_comments_delete(
    state: tauri::State<'_, BackendState>,
    req: DesignDraftCommentsDelete,
) -> CmdResult<bool> {
    run(&state, move |b| b.design_draft_comments_delete(req)).await
}

/// Puts the draft on a display. The window opens that display next when `opened` says that it was
/// closed, and takes the draft off again if it does not open. `null`: the draft is gone.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_show<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: DesignDraftShow,
) -> CmdResult<Option<DesignDraftOnDisplay>> {
    let id = req.id.clone();
    let Some(round) = run(&state, move |b| b.design_draft_now(&id)).await? else {
        return Ok(None);
    };
    let s = draft_display::show(&app, req.slot, req.id, req.live, round);
    Ok(Some(on_display(s, Some(round))))
}

/// Takes the draft off its display: the main window, or that display itself. `keep_open` (left out:
/// false): the display stays open although it was opened for the draft, because something else goes
/// on it. `false`: no draft was on it.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_hide<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    keep_open: Option<bool>,
) -> CmdResult<bool> {
    let own = crate::display::slot_of(window.label());
    Ok(draft_display::stop(&app, own, keep_open.unwrap_or(false)))
}

/// The draft that is on a display: for the main window where it is, for a display only its own, with
/// the draft (left out when `round` says that the display has it). `null`: none.
#[tauri::command(rename_all = "snake_case")]
pub async fn design_draft_on_display<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    here: tauri::State<'_, DraftDisplay>,
    round: Option<u32>,
) -> CmdResult<Option<DesignDraftOnDisplay>> {
    let own = crate::display::slot_of(window.label());
    if here
        .shown()
        .is_some_and(|s| own.is_none_or(|o| o == s.slot))
    {
        // Saved, discarded or switched off a moment ago: not shown once more.
        follow(app).await;
    }
    let Some(slot) = own else {
        return Ok(here.shown().map(|s| {
            let told = s.round;
            on_display(s, Some(told))
        }));
    };
    let Some(s) = here.asked(slot) else {
        return Ok(None);
    };
    let id = s.id.clone();
    let d = run(&state, move |b| {
        // Read as an import by the display itself, which keeps its last good round meanwhile.
        Ok(b.design_drafts_folder()
            .and_then(|f| f.read(&id).ok().flatten()))
    })
    .await?;
    let now = d.as_ref().map(|d| d.round);
    let mut out = on_display(s, now);
    out.draft = d.filter(|d| round != Some(d.round)).map(DesignDraft::bare);
    Ok(Some(out))
}

fn on_display(s: draft_display::Shown, now: Option<u32>) -> DesignDraftOnDisplay {
    DesignDraftOnDisplay {
        slot: s.slot,
        id: s.id,
        live: s.live,
        opened: s.opened,
        round: now,
        draft: None,
    }
}

/// [`draft_display::follow`] off the async threads: it reads the draft.
pub(super) async fn follow<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    let _ = tauri::async_runtime::spawn_blocking(move || draft_display::follow(&app)).await;
}

/// Command names, in handler order (the TS side's `DESIGN_DRAFT_LIVE_COMMANDS` matches).
pub const DESIGN_DRAFT_LIVE_COMMAND_NAMES: &[&str] = &[
    "design_draft_round",
    "design_draft_go_back",
    "design_draft_comments",
    "design_draft_comment_put",
    "design_draft_comment_reopen",
    "design_draft_comments_delete",
    "design_draft_show",
    "design_draft_hide",
    "design_draft_on_display",
];

/// Those a display may call, about itself.
pub const DISPLAY_MAY_CALL: [&str; 2] = ["design_draft_hide", "design_draft_on_display"];

#[cfg(test)]
#[path = "tests_design_draft_live.rs"]
pub(crate) mod tests;
