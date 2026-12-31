//! The player's comments on a draft and the assistant's answers: `<id>.comments.json` in the drafts
//! folder (docs/plans/specs/mcp-cockpit-designs.md, "Live drafts, comments and a draft on a
//! display"). Comments and answers share one file, so one write changes both.
//!
//! The app adds, edits, reopens and deletes; the tools only read, mark as seen what they hand out
//! with its text ([`Drafts::take_comments`]) and answer what was seen
//! ([`Drafts::answer_comments`]). Every change is read, change and write inside the drafts' lock,
//! so neither process loses the other's.
//!
//! Hostile input like the rest of the folder: a comment that breaks the grammar is left out, the
//! others stay; a damaged file reads as no comments; one of a newer version is never written over.

use super::drafts::{Drafts, Kind, clean_text, hex, hidden, valid_draft_id};
use super::layouts::valid_id;
use super::pictures::SHAPES;
use crate::store::{ToolResult, tool_err};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_core::fsutil;
use std::path::PathBuf;

pub const COMMENTS_FORMAT: &str = "starorg-codex-design-draft-comments";
pub const VERSION: u32 = 1;
/// Comments one draft may have.
pub const MAX_COMMENTS: usize = 40;
/// Characters of a comment and of an answer.
pub const MAX_COMMENT: usize = 1000;
pub const MAX_ANSWER: usize = 600;
/// Line breaks a comment keeps.
pub const MAX_BREAKS: usize = 20;
/// Characters of the name of a page, a panel or a part.
pub const MAX_NAME: usize = 60;
const MAX_BYTES: u64 = 384 * 1024;
/// A page's or panel's side in thousandths.
const WHOLE: u16 = 1000;
/// The least side of an area the player drew.
const MIN_AREA: u16 = 10;
/// Pages of a design (the app's `MAX_PAGES`), and cells of a panel's own grid.
const PAGES: u8 = 10;
const GRID: u8 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    All,
    Page,
    Panel,
    Part,
    Area,
}

/// `[x, y, w, h]` in thousandths of the page (of the panel, for a panel's draft).
pub type Box4 = [u16; 4];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnPage {
    /// 0 is the first.
    pub at: u8,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnPanel {
    /// The document's own ref (`u0`) or a ready-made panel's id.
    #[serde(rename = "ref")]
    pub reference: String,
    pub name: String,
    #[serde(rename = "box")]
    pub place: Box4,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnPart {
    /// The element's kind.
    pub kind: String,
    pub name: String,
    /// As in the document, on the panel's own grid.
    pub at: [u8; 4],
    /// The one signal or action it is bound to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
}

/// What a comment is about, as it was in the comment's round. Never rewritten: the window looks
/// the place up again in the round it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct On {
    pub what: What,
    /// The arrangement that was drawn, for a design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<OnPage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<OnPanel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<OnPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Box4>,
}

fn inside(b: Box4, least: u16) -> bool {
    let [x, y, w, h] = b;
    w >= least
        && h >= least
        && x.checked_add(w).is_some_and(|r| r <= WHOLE)
        && y.checked_add(h).is_some_and(|r| r <= WHOLE)
}

/// The grammar of a signal, an action or an element's kind.
fn valid_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

impl On {
    /// On the whole draft.
    pub fn all() -> Self {
        Self {
            what: What::All,
            shape: None,
            page: None,
            panel: None,
            part: None,
            area: None,
        }
    }

    /// Whether a draft of this kind has such a place: a look is one thing, a panel's own draft has
    /// no pages, and only a design is arranged for a shape.
    fn is_in(&self, kind: Kind) -> bool {
        let place = match kind {
            Kind::Look => self.what == What::All,
            Kind::Panel => self.page.is_none(),
            Kind::Design | Kind::Overlay => self.what == What::All || self.page.is_some(),
        };
        place && (self.shape.is_none() || kind == Kind::Design)
    }

    /// Within its grammar, its names cleaned; `None` when it is not.
    fn checked(mut self) -> Option<Self> {
        let has = (
            self.page.is_some(),
            self.panel.is_some(),
            self.part.is_some(),
            self.area.is_some(),
        );
        // A panel's own draft has no pages, so a panel, a part and an area may be without one.
        let fits = match self.what {
            What::All => has == (false, false, false, false),
            What::Page => has == (true, false, false, false),
            What::Panel => matches!(has, (_, true, false, false)),
            What::Part => matches!(has, (_, true, true, false)),
            What::Area => matches!(has, (_, false, false, true)),
        };
        let good = fits
            && self.shape.as_deref().is_none_or(|s| SHAPES.contains(&s))
            && self.page.as_ref().is_none_or(|p| p.at < PAGES)
            && self
                .panel
                .as_ref()
                .is_none_or(|p| valid_id(&p.reference) && inside(p.place, 1))
            && self.area.is_none_or(|a| inside(a, MIN_AREA))
            && self.part.as_ref().is_none_or(|p| {
                let [x, y, w, h] = p.at;
                valid_name(&p.kind)
                    && p.reads.as_deref().is_none_or(valid_name)
                    && w > 0
                    && h > 0
                    && p.at.iter().all(|n| *n <= GRID)
                    && x + w <= GRID
                    && y + h <= GRID
            });
        if !good {
            return None;
        }
        let names = [
            self.page.as_mut().map(|p| &mut p.name),
            self.panel.as_mut().map(|p| &mut p.name),
            self.part.as_mut().map(|p| &mut p.name),
        ];
        for n in names.into_iter().flatten() {
            *n = clean_text(n, MAX_NAME);
        }
        Some(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentState {
    /// No tool has handed these words out yet.
    Open,
    /// A tool's answer carried them.
    Seen,
    Answered,
}

impl CommentState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Seen => "seen",
            Self::Answered => "answered",
        }
    }
}

/// The assistant's words to one comment. Untrusted text: one line, shown as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub text: String,
    /// Unix seconds.
    pub at: u64,
    /// The round that did it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    /// Unix seconds.
    pub made: u64,
    pub changed: u64,
    /// The round the player looked at.
    pub round: u32,
    pub on: On,
    pub text: String,
    pub state: CommentState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
}

/// `c-` and 8 lower-case hex digits.
pub fn valid_comment_id(s: &str) -> bool {
    s.strip_prefix("c-").is_some_and(|h| hex(h, 8))
}

/// The player's words: line breaks kept (the first [`MAX_BREAKS`]), other control and all direction
/// characters removed. Not cut: the caller counts.
fn clean_comment(s: &str) -> String {
    let s = s
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let mut breaks = 0;
    s.trim()
        .chars()
        .filter_map(|c| match c {
            '\n' => {
                breaks += 1;
                Some(if breaks > MAX_BREAKS { ' ' } else { '\n' })
            }
            '\t' => Some(' '),
            c if hidden(c) => None,
            c => Some(c),
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// An answer as one line. Not cut: the caller counts.
fn clean_answer(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    clean_text(&s, usize::MAX)
}

fn within(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max
}

impl Comment {
    /// One read from the file, within its grammar.
    fn checked(mut self) -> Option<Self> {
        self.text = clean_comment(&self.text);
        self.on = self.on.checked()?;
        if let Some(a) = &mut self.answer {
            a.text = clean_answer(&a.text);
        }
        let good = valid_comment_id(&self.id)
            && self.round > 0
            && within(&self.text, MAX_COMMENT)
            && self
                .answer
                .as_ref()
                .is_none_or(|a| within(&a.text, MAX_ANSWER) && a.round != Some(0))
            && (self.state != CommentState::Answered || self.answer.is_some());
        good.then_some(self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentsState {
    /// Read, or there are none yet.
    #[default]
    Ok,
    /// The file cannot be read; the next comment replaces it.
    Damaged,
    /// Written by a newer version of the app; left alone.
    Newer,
}

/// A draft's comments, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comments {
    pub state: CommentsState,
    pub list: Vec<Comment>,
}

#[derive(Serialize)]
struct FileOut<'a> {
    format: &'a str,
    version: u32,
    id: &'a str,
    comments: &'a [Comment],
}

/// What [`Drafts::put_comment`] takes.
#[derive(Debug, Clone, PartialEq)]
pub struct NewComment {
    /// An earlier comment whose text this replaces.
    pub comment: Option<String>,
    /// The round the player looked at.
    pub round: u32,
    pub on: On,
    pub text: String,
}

/// One of the assistant's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAnswer {
    pub comment: String,
    pub text: String,
    pub round: Option<u32>,
}

/// What became of one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    Answered,
    /// It is open: the player wrote or changed it since it was read.
    ChangedSince,
    /// The player deleted it.
    Gone,
}

impl Answered {
    pub fn name(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::ChangedSince => "changed_since",
            Self::Gone => "gone",
        }
    }
}

const NEWER: &str = "the comments of this draft were written by a newer version of StarOrg Codex";

impl Drafts {
    pub(super) fn comments_file(&self, id: &str) -> ToolResult<PathBuf> {
        if !valid_draft_id(id) {
            return tool_err("that is not a draft id (design_draft gives one)");
        }
        Ok(self.dir.join(format!("{id}.comments.json")))
    }

    /// The comments of a draft, also after it was saved or discarded. No lock: a write is a rename.
    pub fn comments(&self, id: &str) -> ToolResult<Comments> {
        let path = self.comments_file(id)?;
        let none = |state| Comments {
            state,
            list: Vec::new(),
        };
        if !self.there()? {
            return Ok(none(CommentsState::Ok));
        }
        let b = match Self::bytes(&path, MAX_BYTES) {
            Ok(None) => return Ok(none(CommentsState::Ok)),
            Ok(Some(b)) => b,
            Err(_) => return Ok(none(CommentsState::Damaged)),
        };
        let Ok(v) = serde_json::from_slice::<Value>(&b) else {
            return Ok(none(CommentsState::Damaged));
        };
        let ours = v["format"] == COMMENTS_FORMAT;
        if ours
            && v["version"]
                .as_u64()
                .is_some_and(|n| n > u64::from(VERSION))
        {
            return Ok(none(CommentsState::Newer));
        }
        let list = v["comments"]
            .as_array()
            .filter(|_| ours && v["version"] == VERSION && v["id"] == id);
        let Some(list) = list else {
            return Ok(none(CommentsState::Damaged));
        };
        let mut out: Vec<Comment> = Vec::new();
        for c in list.iter().take(MAX_COMMENTS) {
            let c = Comment::deserialize(c).ok().and_then(Comment::checked);
            if let Some(c) = c
                && !out.iter().any(|o| o.id == c.id)
            {
                out.push(c);
            }
        }
        Ok(Comments {
            state: CommentsState::Ok,
            list: out,
        })
    }

    /// The comments for a change; the caller holds the lock.
    fn comments_to_change(&self, id: &str) -> ToolResult<Vec<Comment>> {
        let c = self.comments(id)?;
        if c.state == CommentsState::Newer {
            return tool_err(NEWER);
        }
        Ok(c.list)
    }

    fn write_comments(&self, id: &str, list: &[Comment]) -> ToolResult<()> {
        let path = self.comments_file(id)?;
        if list.is_empty() {
            return self.delete(&path);
        }
        let f = FileOut {
            format: COMMENTS_FORMAT,
            version: VERSION,
            id,
            comments: list,
        };
        self.write(&path, &f, MAX_BYTES)
    }

    /// The player's comment: a new one, or new words for an earlier one, which is open again then
    /// and loses its answer. `None`: the draft is gone.
    pub fn put_comment(&self, id: &str, n: NewComment) -> ToolResult<Option<Comment>> {
        let text = clean_comment(&n.text);
        if text.is_empty() {
            return tool_err("a comment needs some words");
        }
        if !within(&text, MAX_COMMENT) {
            return tool_err(format!("a comment has at most {MAX_COMMENT} characters"));
        }
        let Some(on) = n.on.checked() else {
            return tool_err("that is no place in a draft");
        };
        if n.comment.as_deref().is_some_and(|c| !valid_comment_id(c)) {
            return tool_err("that is not a comment");
        }
        let _lock = self.locked()?;
        let Some(d) = self.read(id)? else {
            return Ok(None);
        };
        // Rounds may have come while the player typed, never one from the future.
        if !(1..=d.round).contains(&n.round) {
            return tool_err("that version of the draft does not exist");
        }
        if !on.is_in(d.kind) {
            return tool_err("that is no place in this draft");
        }
        let mut list = self.comments_to_change(id)?;
        let now = fsutil::unix_now();
        let out = match n.comment {
            Some(c) => {
                let Some(old) = list.iter_mut().find(|x| x.id == c) else {
                    return tool_err("that comment is gone");
                };
                if old.text == text {
                    return Ok(Some(old.clone()));
                }
                old.text = text;
                old.changed = now;
                old.state = CommentState::Open;
                old.answer = None;
                old.clone()
            }
            None => {
                if list.len() >= MAX_COMMENTS {
                    return tool_err(format!(
                        "a draft has at most {MAX_COMMENTS} comments: delete some first"
                    ));
                }
                let id = loop {
                    let id = format!("c-{}", fsutil::random_id(4));
                    if !list.iter().any(|c| c.id == id) {
                        break id;
                    }
                };
                let c = Comment {
                    id,
                    made: now,
                    changed: now,
                    round: n.round,
                    on,
                    text,
                    state: CommentState::Open,
                    answer: None,
                };
                list.push(c.clone());
                c
            }
        };
        self.write_comments(id, &list)?;
        Ok(Some(out))
    }

    /// Opens a comment again; an answer it has stays beside it. `false`: it or its draft is gone.
    pub fn reopen_comment(&self, id: &str, comment: &str) -> ToolResult<bool> {
        self.comments_file(id)?;
        let _lock = self.locked()?;
        if self.read(id)?.is_none() {
            return Ok(false);
        }
        let mut list = self.comments_to_change(id)?;
        let Some(c) = list.iter_mut().find(|c| c.id == comment) else {
            return Ok(false);
        };
        if c.state != CommentState::Open {
            c.state = CommentState::Open;
            c.changed = fsutil::unix_now();
            self.write_comments(id, &list)?;
        }
        Ok(true)
    }

    /// Deletes these comments. `false`: none of them was there.
    pub fn delete_comments(&self, id: &str, comments: &[String]) -> ToolResult<bool> {
        self.comments_file(id)?;
        let _lock = self.locked()?;
        let mut list = self.comments_to_change(id)?;
        let had = list.len();
        list.retain(|c| !comments.contains(&c.id));
        if list.len() == had {
            return Ok(false);
        }
        self.write_comments(id, &list)?;
        Ok(true)
    }

    /// The comments that are not answered, for a tool's answer; those that were open are seen from
    /// now on. `None`, and nothing marked, when `cancelled` says that nobody hears the answer.
    pub fn take_comments(
        &self,
        id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> ToolResult<Option<Vec<Comment>>> {
        let unanswered = |list: Vec<Comment>| -> Vec<Comment> {
            list.into_iter()
                .filter(|c| c.state != CommentState::Answered)
                .collect()
        };
        let now = unanswered(self.comments(id)?.list);
        if now.iter().all(|c| c.state != CommentState::Open) {
            return Ok((!cancelled()).then_some(now));
        }
        let _lock = self.locked()?;
        let mut list = self.comments_to_change(id)?;
        if cancelled() {
            return Ok(None);
        }
        for c in &mut list {
            if c.state == CommentState::Open {
                c.state = CommentState::Seen;
            }
        }
        self.write_comments(id, &list)?;
        Ok(Some(unanswered(list)))
    }

    /// The assistant's answers, all or (when one is not valid) none. Refused once the draft is
    /// saved, discarded or too old.
    pub fn answer_comments(
        &self,
        id: &str,
        answers: Vec<NewAnswer>,
    ) -> ToolResult<Vec<(String, Answered)>> {
        self.comments_file(id)?;
        let mut clean: Vec<NewAnswer> = Vec::new();
        for mut a in answers {
            if !valid_comment_id(&a.comment) {
                return tool_err(
                    "comment is the id of one of the draft's comments, like c-0a1b2c3d",
                );
            }
            if clean.iter().any(|c| c.comment == a.comment) {
                return tool_err(format!("{} is answered twice in one call", a.comment));
            }
            a.text = clean_answer(&a.text);
            if !within(&a.text, MAX_ANSWER) {
                return tool_err(format!(
                    "the answer to {} needs 1 to {MAX_ANSWER} characters; it has {}",
                    a.comment,
                    a.text.chars().count()
                ));
            }
            clean.push(a);
        }
        let _lock = self.locked()?;
        let Some(d) = self.read(id)? else {
            return tool_err(
                "that draft is not waiting any more (saved, discarded or too old), so its comments take no answers",
            );
        };
        let mut list = self.comments_to_change(id)?;
        let at = fsutil::unix_now();
        let mut out = Vec::new();
        let mut write = false;
        for a in clean {
            let Some(c) = list.iter_mut().find(|c| c.id == a.comment) else {
                out.push((a.comment, Answered::Gone));
                continue;
            };
            if c.state == CommentState::Open {
                out.push((a.comment, Answered::ChangedSince));
                continue;
            }
            if a.round.is_some_and(|r| !(c.round..=d.round).contains(&r)) {
                return tool_err(format!(
                    "round for {} is one from {} (the comment's) to {} (the newest), or left out",
                    a.comment, c.round, d.round
                ));
            }
            let same = c.state == CommentState::Answered
                && c.answer
                    .as_ref()
                    .is_some_and(|o| o.text == a.text && o.round == a.round);
            if !same {
                c.state = CommentState::Answered;
                c.answer = Some(Answer {
                    text: a.text,
                    at,
                    round: a.round,
                });
                write = true;
            }
            out.push((a.comment, Answered::Answered));
        }
        if write {
            self.write_comments(id, &list)?;
        }
        Ok(out)
    }
}
