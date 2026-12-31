//! `design_draft_wait`: the player's next comment, save or discard, for a bounded time
//! (docs/plans/specs/mcp-cockpit-designs.md, "How the wait works").
//!
//! The wait looks at the times and sizes of its own draft's files a few times a second and opens
//! them only when they changed. It holds no lock and no thread but its own. While it runs,
//! `<id>.waiting.json` is fresh, so the app can say that the assistant waits; a killed server stops
//! saying so by itself. How a wait runs beside the other calls is the transport's
//! ([`crate::protocol`], [`Patience`]).

use super::comments::{Comment, CommentState};
use super::drafts::{DraftState, Drafts, hex16, modified};
use crate::store::{ToolError, ToolResult, tool_err};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use starorg_core::fsutil;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// The longest wait of one call, in seconds. MCP clients commonly give up on a request after 60.
pub const MAX_SECONDS: u32 = 45;
/// The tool's name, which the transports have to know: it runs beside the other calls.
pub const TOOL: &str = "design_draft_wait";
pub const WAITING_FORMAT: &str = "starorg-codex-design-draft-waiting";
/// How often the files are looked at.
const EVERY: Duration = Duration::from_millis(250);
/// How often the player's switch is read.
const SWITCH: Duration = Duration::from_secs(1);
/// How often the waiting file is written again, and how long one counts.
const BEAT: Duration = Duration::from_secs(10);
pub const FRESH: Duration = Duration::from_secs(15);
const MAX_WAITING_BYTES: u64 = 256;

/// Whether a call may take its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    Wait,
    /// Look once and answer: a call in a batch, or outside a transport.
    Look,
    /// Look once and answer: as many waits as there may be run already.
    Busy,
}

/// How a call waits, and whether somebody still hears its answer.
pub struct Waiting<'a> {
    pub patience: Patience,
    /// The client cancelled or went, or the server stops.
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
}

impl Waiting<'static> {
    /// Looks once.
    pub fn look() -> Self {
        Self {
            patience: Patience::Look,
            cancelled: &|| false,
        }
    }
}

/// Whether a waiting file written then still counts. A time in the future does not.
pub(super) fn fresh(modified: SystemTime) -> bool {
    modified.elapsed().is_ok_and(|a| a < FRESH)
}

#[derive(Serialize, Deserialize)]
struct WaitingFile {
    format: String,
    version: u32,
    id: String,
    /// The wait that wrote it, 16 hex digits.
    by: String,
}

/// What the wait ended with, as the tool says it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Happened {
    Comments,
    WentBack(u32),
    NewRound,
    Saved(Option<String>),
    Discarded,
    Gone,
    Nothing,
    Busy,
}

/// What to do after a wait that brought nothing new while comments still have no answer.
const UNANSWERED: &str = "Nothing new, but the comments in this answer still have no answer from you: do them, or say why not, and answer each (design_comment_answer), then wait again.";

impl Happened {
    fn name(&self) -> &'static str {
        match self {
            Self::Comments => "comments",
            Self::WentBack(_) => "went_back",
            Self::NewRound => "new_round",
            Self::Saved(_) => "saved",
            Self::Discarded => "discarded",
            Self::Gone => "gone",
            Self::Nothing => "nothing",
            Self::Busy => "busy",
        }
    }

    fn next(&self) -> &'static str {
        match self {
            Self::Comments => {
                "Change the draft, hand it in with `draft` and `round`, answer each comment (design_comment_answer), then wait again."
            }
            Self::WentBack(_) => {
                "The player went back to an earlier version: read it (design_draft_status, with_document true) and go on from there, not from your last one."
            }
            Self::NewRound => {
                "Another round was handed in, not by the player: read it (design_draft_status, with_document true) before you change anything."
            }
            Self::Saved(_) => "The player saved it: this draft is finished.",
            Self::Discarded => {
                "The player discarded it: this draft is finished. Ask before you start another."
            }
            Self::Gone => "The draft is not there any more: hand it in without `draft`.",
            Self::Nothing => {
                "Nothing yet. Wait again while the player is steering; after about ten of these in a row end your turn and tell the player to say \"check my comments\" when there are some."
            }
            Self::Busy => {
                "Other waits run already, so this one did not wait. Ask design_draft_status later."
            }
        }
    }
}

/// A comment as a tool hands it out. Only `text` is the player's word; the names are of the design.
pub(super) fn told(c: &Comment) -> Value {
    let mut out =
        json!({"comment": c.id, "state": c.state.name(), "round": c.round, "about": c.on.what});
    if let Some(s) = &c.on.shape {
        out["shape"] = s.as_str().into();
    }
    if let Some(p) = &c.on.page {
        out["page"] = json!(p);
    }
    if let Some(p) = &c.on.panel {
        out["panel"] = json!({"ref": p.reference, "name": p.name});
    }
    if let Some(p) = &c.on.part {
        out["part"] = json!(p);
    }
    if let Some(a) = &c.on.area {
        out["area"] = json!(a);
    }
    out["text"] = c.text.as_str().into();
    // Opened again by the player: what was said before.
    if let Some(a) = &c.answer {
        out["your_answer"] = json!({"text": a.text, "round": a.round});
    }
    out
}

/// What the tool was asked.
pub(super) struct Ask<'a> {
    pub id: &'a str,
    /// The last round the assistant knows; none: the current one.
    pub round: Option<u32>,
    pub time: Duration,
}

/// The app's sign that an assistant waits, while this lives.
struct Beat<'a> {
    store: &'a Drafts,
    id: &'a str,
    by: String,
    last: Option<Instant>,
}

impl Beat<'_> {
    /// Failing is no reason to end a wait: the app then says that nobody waits.
    fn tick(&mut self) {
        if self.last.is_none_or(|t| t.elapsed() >= BEAT) {
            self.last = Some(Instant::now());
            let _ = self.store.write_waiting(self.id, &self.by);
        }
    }
}

impl Drop for Beat<'_> {
    fn drop(&mut self) {
        if self.last.is_some() {
            let _ = self.store.remove_waiting(self.id, &self.by);
        }
    }
}

/// Time and size of the files a wait looks at.
type Marks = [Option<(u64, SystemTime)>; 3];

impl Drafts {
    fn waiting_file(&self, id: &str) -> ToolResult<PathBuf> {
        Ok(self.file(id, false)?.with_extension("waiting.json"))
    }

    fn write_waiting(&self, id: &str, by: &str) -> ToolResult<()> {
        let _lock = self.locked()?;
        if self.read(id)?.is_none() {
            return Ok(());
        }
        let f = WaitingFile {
            format: WAITING_FORMAT.into(),
            version: 1,
            id: id.into(),
            by: by.into(),
        };
        self.write(&self.waiting_file(id)?, &f, MAX_WAITING_BYTES)
    }

    fn remove_waiting(&self, id: &str, by: &str) -> ToolResult<()> {
        let path = self.waiting_file(id)?;
        let _lock = self.locked()?;
        if !self.there()? {
            return Ok(());
        }
        let Some(b) = Self::bytes(&path, MAX_WAITING_BYTES)? else {
            return Ok(());
        };
        if serde_json::from_slice::<WaitingFile>(&b).is_ok_and(|f| f.by == by) {
            self.delete(&path)?;
        }
        Ok(())
    }

    /// Whether an assistant waits for the player's word on this draft now.
    pub fn waited_for(&self, id: &str) -> bool {
        let read = || -> Option<bool> {
            let path = self.waiting_file(id).ok()?;
            if !self.there().ok()? || !fresh(modified(&std::fs::symlink_metadata(&path).ok()?)) {
                return None;
            }
            let b = Self::bytes(&path, MAX_WAITING_BYTES).ok()??;
            let f: WaitingFile = serde_json::from_slice(&b).ok()?;
            Some(f.format == WAITING_FORMAT && f.version == 1 && f.id == id && hex16(&f.by))
        };
        read().unwrap_or(false)
    }

    fn marks(&self, id: &str) -> ToolResult<Marks> {
        let of = |p: PathBuf| {
            let m = std::fs::symlink_metadata(p).ok()?;
            Some((m.len(), modified(&m)))
        };
        Ok([
            of(self.file(id, false)?),
            of(self.file(id, true)?),
            of(self.comments_file(id)?),
        ])
    }

    /// What there is to say now, and the round it is about; `None`: nothing.
    fn news(&self, id: &str, base: &mut Option<u32>) -> ToolResult<Option<(Happened, u32)>> {
        let (d, r) = (self.read(id)?, self.result(id)?);
        let Some(d) = d else {
            let known = base.is_some() || r.is_some();
            let round = r.as_ref().map_or(base.unwrap_or(1), |r| r.round);
            return match r {
                _ if !known => tool_err(
                    "no draft with that id (one is kept for 14 days). design_draft_status without `draft` lists those that wait",
                ),
                Some(r) if r.state == DraftState::Saved => {
                    Ok(Some((Happened::Saved(r.saved_as), round)))
                }
                Some(r) if r.state == DraftState::Discarded => {
                    Ok(Some((Happened::Discarded, round)))
                }
                _ => Ok(Some((Happened::Gone, round))),
            };
        };
        let known = *base.get_or_insert(d.round);
        if d.round < known {
            return tool_err(format!(
                "there is no round {known} of that draft: the newest round is {}",
                d.round
            ));
        }
        if d.round != known {
            let what = d.restored.map_or(Happened::NewRound, Happened::WentBack);
            return Ok(Some((what, d.round)));
        }
        let open = |c: &Comment| c.state == CommentState::Open;
        Ok(self
            .comments(id)?
            .list
            .iter()
            .any(open)
            .then_some((Happened::Comments, d.round)))
    }

    /// Waits, at most `ask.time`, until the player (or another assistant) did something with the
    /// draft. `allowed` reads the player's switch. Cancelled, it marks nothing as seen.
    pub(super) fn wait(
        &self,
        ask: &Ask<'_>,
        allowed: &dyn Fn() -> bool,
        w: &Waiting<'_>,
    ) -> ToolResult<Value> {
        let ended = || ToolError("the wait was ended".into());
        let started = Instant::now();
        let mut beat = Beat {
            store: self,
            id: ask.id,
            by: fsutil::random_id(8),
            last: None,
        };
        let mut base = ask.round;
        let mut seen: Option<Marks> = None;
        let mut failed: Option<ToolError> = None;
        let mut switch = Instant::now();
        let (what, round) = loop {
            if (w.cancelled)() {
                return Err(ended());
            }
            let marks = self.marks(ask.id)?;
            if seen != Some(marks) {
                let first = seen.is_none();
                match self.news(ask.id, &mut base) {
                    Ok(Some(n)) => break n,
                    Ok(None) => {
                        seen = Some(marks);
                        failed = None;
                    }
                    Err(e) if first && failed.is_none() => return Err(e),
                    // Looked at again: another program may hold the file for a moment.
                    Err(e) => {
                        failed = Some(e);
                        seen = None;
                    }
                }
            }
            let left = ask.time.saturating_sub(started.elapsed());
            if w.patience != Patience::Wait || left.is_zero() {
                if let Some(e) = failed {
                    return Err(e);
                }
                let what = if w.patience == Patience::Busy {
                    Happened::Busy
                } else {
                    Happened::Nothing
                };
                break (what, base.unwrap_or(1));
            }
            if switch.elapsed() >= SWITCH {
                switch = Instant::now();
                if !allowed() {
                    return tool_err(format!("unknown tool {TOOL}"));
                }
            }
            beat.tick();
            std::thread::sleep(left.min(EVERY));
        };
        let comments = if matches!(what, Happened::Nothing | Happened::Busy) {
            // One that came in just now is for the next wait, which says that it is new.
            let mut list = self.comments(ask.id)?.list;
            list.retain(|c| c.state == CommentState::Seen);
            list
        } else {
            self.take_comments(ask.id, &|| (w.cancelled)())?
                .ok_or_else(ended)?
        };
        let mut out = json!({"draft": ask.id, "round": round, "happened": what.name()});
        match &what {
            Happened::WentBack(to) => out["restored"] = json!(to),
            Happened::Saved(Some(id)) => out["saved_as"] = id.as_str().into(),
            _ => {}
        }
        out["comments"] = comments.iter().map(told).collect();
        out["next"] = if what == Happened::Nothing && !comments.is_empty() {
            UNANSWERED.into()
        } else {
            what.next().into()
        };
        Ok(out)
    }
}
