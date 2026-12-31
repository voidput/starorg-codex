//! The drafts folder: `<app data>/design-drafts/`, how an assistant's draft gets from either MCP
//! transport to the app, and the app's answer back. The command line server runs without the app,
//! so the two only share these files (docs/plans/specs/mcp-cockpit-designs.md, "File formats").
//!
//! - `<id>.json`: a [`Draft`] that waits for the player;
//! - `<id>.result.json`: a [`DraftResult`], what the app made of it. It stays (14 days) after the
//!   draft is saved or discarded, so the assistant can ask;
//! - `picture-<hex>.request.json` and `.answer.json`: a drawing asked for and given
//!   ([`super::pictures`]), there for seconds;
//! - `<id>.comments.json`, `<id>.round-<n>.json`, `<id>.waiting.json`: the player's comments with the
//!   assistant's answers ([`super::comments`]), the rounds before the current one
//!   ([`super::rounds`]) and that an assistant waits for the player now ([`super::wait`]). Versions
//!   before 2.3 know none of these names and leave the files alone;
//! - `monitor.json`: a [`MonitorSize`], the pixels of the monitor the game overlay shows on, as the
//!   app last saw them (no name, no place), for an assistant that drafts an overlay over the game.
//!
//! For the app: [`Drafts::list`] and [`Drafts::read`], [`Drafts::write_result`] (saved and
//! discarded also take the draft away), [`Drafts::remove`], [`Drafts::clean_up`]; for its watcher
//! [`Drafts::stamp`], [`Drafts::comment_stamps`] and [`Drafts::crowded`].
//!
//! The folder is hostile input: any program of this user can write there. File names come only from
//! ids of a strict grammar, links and other non-files are never read, sizes are checked before
//! parsing, a scan stops after a fixed number of entries, and errors name no path.

use super::check::{self, Finding};
use super::layouts::valid_id;
use super::pictures;
use super::rounds::round_number;
use super::wait;
use crate::store::{ToolError, ToolResult, tool_err};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_core::appdirs::AppDirs;
use starorg_core::fsutil;
use starorg_core::lock::{self, Lock, LockError};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const FOLDER: &str = "design-drafts";
pub const DRAFT_FORMAT: &str = "starorg-codex-design-draft";
pub const RESULT_FORMAT: &str = "starorg-codex-design-draft-result";
pub const VERSION: u32 = 1;
/// Drafts that may wait at once.
pub const MAX_WAITING: usize = 16;
/// A draft and an answer older than this are removed.
pub const MAX_AGE: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// A draft file: the document's own cap and room for the rest.
pub(super) const MAX_DRAFT_BYTES: u64 = check::MAX_BYTES as u64 + 64 * 1024;
const MAX_RESULT_BYTES: u64 = 256 * 1024;
/// Entries of the folder looked at, whatever is in there.
pub const MAX_SCAN: usize = 4096;
/// What is said while the folder holds more entries than that.
pub const CROWDED: &str = "the drafts folder holds too many other files, so drafts may be missed: the player has to clear the app's design-drafts folder, then it works again at once";
/// No write takes this long.
const MAX_WRITE: Duration = Duration::from_secs(60);
/// Answers kept after their draft is gone.
const MAX_RESULTS: usize = 64;
/// Parts of an answer, and the length of its texts.
const MAX_PARTS: usize = 100;
const MAX_TEXT: usize = 200;

/// What a draft is. A later kind joins here and in the Share format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Design,
    Panel,
    Look,
    /// A whole stream overlay.
    Overlay,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Design, Self::Panel, Self::Look, Self::Overlay];
    pub const NAMES: [&str; 4] = ["design", "panel", "look", "overlay"];

    pub fn name(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Panel => "panel",
            Self::Look => "look",
            Self::Overlay => "overlay",
        }
    }

    pub(super) fn plural(self) -> &'static str {
        match self {
            Self::Design => "designs",
            Self::Panel => "panels",
            Self::Look => "looks",
            Self::Overlay => "overlays",
        }
    }

    /// What the refs of a file's own items of this kind start with (`u0`, `l0`).
    pub(super) fn letter(self) -> char {
        match self {
            Self::Design => 'd',
            Self::Panel => 'u',
            Self::Look => 'l',
            Self::Overlay => 'o',
        }
    }

    /// It has pages that use panels and looks, which its file carries.
    pub(super) fn whole(self) -> bool {
        matches!(self, Self::Design | Self::Overlay)
    }

    /// `kind` in a Share file.
    pub fn share_name(self) -> &'static str {
        match self {
            Self::Design => "mfd",
            k => k.name(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// The player's item a draft is a change of, and the file revision it was read at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaces {
    pub id: String,
    pub rev: u64,
}

/// One draft as it lies in the folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub kind: Kind,
    /// From the document, cleaned; only to show.
    pub name: String,
    /// Unix seconds.
    pub created: u64,
    pub updated: u64,
    /// 1, and one more each time the assistant hands it in again.
    pub round: u32,
    /// The player went back: the earlier round this one is a copy of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<Replaces>,
    /// With `replaces` of a design: which of the document's own panels and looks (`u0`, `l0`...)
    /// are changed versions of which items of the player's. The others are new.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own: BTreeMap<String, String>,
    /// What the first check said (for the assistant; the app's import decides).
    #[serde(default)]
    pub found: Vec<Finding>,
    /// The Share file. Untrusted: read it as an import.
    pub document: Value,
}

/// What [`Drafts::put`] takes.
pub struct NewDraft {
    /// The assistant's own earlier draft that this takes the place of.
    pub id: Option<String>,
    /// With `id`: the round it was made from; refused when another came in between.
    pub round: Option<u32>,
    pub kind: Kind,
    pub name: String,
    pub replaces: Option<Replaces>,
    pub own: BTreeMap<String, String>,
    pub found: Vec<Finding>,
    pub document: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftState {
    /// On its card, waiting for the player.
    Shown,
    /// The import refused it (`error` says why).
    Unreadable,
    Saved,
    Discarded,
}

impl DraftState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Unreadable => "unreadable",
            Self::Saved => "saved",
            Self::Discarded => "discarded",
        }
    }

    pub(super) fn done(self) -> bool {
        matches!(self, Self::Saved | Self::Discarded)
    }
}

/// The app's answer to one round of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftResult {
    pub format: String,
    pub version: u32,
    pub id: String,
    /// The round this is about; the answer to an earlier one no longer counts.
    pub round: u32,
    pub state: DraftState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Parts the import dropped, changed or does not know, by element.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Finding>,
    /// With `saved`: the id of the player's item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_as: Option<String>,
}

impl DraftResult {
    pub fn new(draft: &Draft, state: DraftState) -> Self {
        Self {
            format: RESULT_FORMAT.into(),
            version: VERSION,
            id: draft.id.clone(),
            round: draft.round,
            state,
            error: None,
            parts: Vec::new(),
            saved_as: None,
        }
    }
}

/// What became of [`Drafts::finish`].
#[derive(Debug, PartialEq, Eq)]
pub enum Finished<T> {
    Saved(T),
    /// The draft is gone or the assistant has handed in a newer round: nothing was saved.
    Moved,
}

/// `draft-` and 16 lower-case hex digits: the only ids there are, so an id is a safe file name.
pub fn valid_draft_id(s: &str) -> bool {
    s.strip_prefix("draft-").is_some_and(hex16)
}

pub(super) fn hex16(h: &str) -> bool {
    hex(h, 16)
}

/// `n` lower-case hex digits.
pub(super) fn hex(h: &str, n: usize) -> bool {
    h.len() == n
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The monitor's file, written by the app ([`Drafts::put_monitor`]).
pub const MONITOR_FILE: &str = "monitor.json";
/// The largest side a monitor's file may name; larger is read as no file.
const MONITOR_MAX: u32 = 16384;

/// The pixels of the monitor the game overlay shows on: the one the player chose on the Game
/// overlay page (`chosen`), else the desktop's main one. Nothing that names or places it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorSize {
    pub w: u32,
    pub h: u32,
    pub chosen: bool,
}

/// The drafts folder of one app data folder.
pub struct Drafts {
    pub(super) dir: PathBuf,
    lock: PathBuf,
}

/// A file of ours in the folder.
struct Entry {
    id: String,
    result: bool,
    modified: SystemTime,
}

impl Drafts {
    pub fn new(dirs: &AppDirs) -> Self {
        Self {
            dir: dirs.data.join(FOLDER),
            lock: dirs.locks().join("design-drafts.lock"),
        }
    }

    /// The folder, for a watcher.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the folder is there. A link or a file in its place is refused.
    pub(super) fn there(&self) -> ToolResult<bool> {
        match std::fs::symlink_metadata(&self.dir) {
            Ok(m) if m.is_dir() => Ok(true),
            Ok(_) => {
                tool_err("the drafts folder is not a plain folder; nothing was read or written")
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => tool_err(format!("the drafts folder cannot be read ({})", e.kind())),
        }
    }

    pub(super) fn file(&self, id: &str, result: bool) -> ToolResult<PathBuf> {
        if !valid_draft_id(id) {
            return tool_err("that is not a draft id (design_draft gives one)");
        }
        let end = if result { "result.json" } else { "json" };
        Ok(self.dir.join(format!("{id}.{end}")))
    }

    /// Held while files change, for both processes. Waits up to two seconds.
    pub(super) fn locked(&self) -> ToolResult<Lock> {
        for _ in 0..40 {
            match lock::try_lock(&self.lock) {
                Ok(l) => return Ok(l),
                Err(LockError::Held(_)) => std::thread::sleep(Duration::from_millis(50)),
                Err(LockError::Io { source, .. }) => {
                    return tool_err(format!("the drafts cannot be locked ({})", source.kind()));
                }
            }
        }
        tool_err("the drafts are in use; try again")
    }

    /// The plain files whose name `pick` knows, and whether the folder holds more entries than are
    /// looked at.
    pub(super) fn files<T>(
        &self,
        pick: impl Fn(&str) -> Option<T>,
    ) -> ToolResult<(Vec<(T, std::fs::Metadata)>, bool)> {
        if !self.there()? {
            return Ok((Vec::new(), false));
        }
        let mut dir = std::fs::read_dir(&self.dir)
            .map_err(|e| ToolError(format!("the drafts folder cannot be read ({})", e.kind())))?;
        let out = dir
            .by_ref()
            .take(MAX_SCAN)
            .flatten()
            .filter_map(|e| {
                let what = pick(e.file_name().to_str()?)?;
                // `DirEntry::metadata` does not follow a link.
                Some((what, e.metadata().ok().filter(|m| m.is_file())?))
            })
            .collect();
        Ok((out, dir.next().is_some()))
    }

    /// The drafts and answers, newest first, and whether the folder holds more than is looked at.
    fn scan(&self) -> ToolResult<(Vec<Entry>, bool)> {
        let (files, more) = self.files(entry_name)?;
        let mut out: Vec<Entry> = files
            .into_iter()
            .map(|((id, result), m)| Entry {
                id,
                result,
                modified: modified(&m),
            })
            .collect();
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        Ok((out, more))
    }

    /// Whether the folder holds more entries than are looked at: drafts may be missed until the
    /// player deletes the foreign ones ([`CROWDED`]).
    pub fn crowded(&self) -> bool {
        matches!(self.files(|_| None::<()>), Ok((_, true)))
    }

    /// Changes whenever something for the app does: a draft, a new round, a picture asked for, or
    /// the folder being crowded. For a watcher: one folder listing, no file is opened.
    pub fn stamp(&self) -> u64 {
        let Ok((mut files, more)) = self.files(|n| {
            let ours =
                matches!(entry_name(n), Some((_, false))) || pictures::request_name(n).is_some();
            ours.then(|| n.to_string())
        }) else {
            return 1;
        };
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut h = DefaultHasher::new();
        more.hash(&mut h);
        for (name, m) in &files {
            (name, m.len(), m.modified().ok()).hash(&mut h);
        }
        h.finish()
    }

    /// By draft, what changes when its comments do or when an assistant starts or stops waiting for
    /// the player. For a watcher, beside [`Self::stamp`]: one folder listing, no file is opened.
    pub fn comment_stamps(&self) -> BTreeMap<String, u64> {
        let (files, _) = self
            .files(|n| side_name(n).filter(|(_, s)| !matches!(s, Side::Round(_))))
            .unwrap_or_default();
        let mut out: BTreeMap<String, u64> = BTreeMap::new();
        for ((id, side), m) in files {
            let mut h = DefaultHasher::new();
            match side {
                // Written again and again while a wait runs: only that it is fresh counts.
                Side::Waiting if !wait::fresh(modified(&m)) => continue,
                Side::Waiting => 1u8.hash(&mut h),
                _ => (2u8, m.len(), m.modified().ok()).hash(&mut h),
            }
            // The order of a listing is nobody's promise.
            let e = out.entry(id).or_default();
            *e = e.wrapping_add(h.finish());
        }
        out
    }

    /// A file's bytes when it is a plain file within its cap.
    pub(super) fn bytes(path: &Path, cap: u64) -> ToolResult<Option<Vec<u8>>> {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Ok(m) if m.is_file() && m.len() <= cap => {}
            _ => return tool_err("that draft cannot be read"),
        }
        fsutil::read_limited(path, cap).map_err(|_| ToolError("that draft cannot be read".into()))
    }

    /// Writes the monitor's pixels when they changed; makes the folder when it is not there. For
    /// the app, while the player's switch is on.
    pub fn put_monitor(&self, m: MonitorSize) -> ToolResult<()> {
        if !(1..=MONITOR_MAX).contains(&m.w) || !(1..=MONITOR_MAX).contains(&m.h) {
            return tool_err("not a monitor's size");
        }
        if self.monitor() == Some(m) {
            return Ok(());
        }
        let _lock = self.locked()?;
        if !self.there()? {
            std::fs::create_dir_all(&self.dir).map_err(|e| {
                ToolError(format!("the drafts folder cannot be made ({})", e.kind()))
            })?;
        }
        self.write(&self.dir.join(MONITOR_FILE), &m, 256)
    }

    /// The monitor the app last wrote; `None` when there is none or it cannot be read.
    pub fn monitor(&self) -> Option<MonitorSize> {
        if !self.there().ok()? {
            return None;
        }
        let b = Self::bytes(&self.dir.join(MONITOR_FILE), 256).ok()??;
        serde_json::from_slice::<MonitorSize>(&b)
            .ok()
            .filter(|m| (1..=MONITOR_MAX).contains(&m.w) && (1..=MONITOR_MAX).contains(&m.h))
    }

    /// The drafts that wait, newest first (at most [`MAX_WAITING`]). Damaged files are left out and
    /// hide no good one.
    pub fn list(&self) -> ToolResult<Vec<Draft>> {
        let (files, _) = self.scan()?;
        Ok(files
            .iter()
            .filter(|f| !f.result && !too_old(f.modified))
            .filter_map(|f| self.read(&f.id).ok().flatten())
            .take(MAX_WAITING)
            .collect())
    }

    /// One draft; `None` when it is not there (saved, discarded, too old). One whose own round was
    /// saved or discarded is gone too, even when its file could not be removed then.
    pub fn read(&self, id: &str) -> ToolResult<Option<Draft>> {
        let path = self.file(id, false)?;
        if !self.there()? {
            return Ok(None);
        }
        let Some(b) = Self::bytes(&path, MAX_DRAFT_BYTES)? else {
            return Ok(None);
        };
        let Some(d) = Self::parsed(&b, id) else {
            return tool_err("that draft cannot be read");
        };
        let done = matches!(self.result(id), Ok(Some(r)) if r.round == d.round && r.state.done());
        Ok((!done).then_some(d))
    }

    /// A draft's file (the current round's or an earlier one's) when all of it fits.
    pub(super) fn parsed(b: &[u8], id: &str) -> Option<Draft> {
        let d: Draft = serde_json::from_slice(b).ok()?;
        let fits = d.format == DRAFT_FORMAT
            && d.version == VERSION
            && d.id == id
            && d.replaces.as_ref().is_none_or(|r| valid_id(&r.id))
            && d.own.values().all(|v| valid_id(v))
            && check::document(&d.document).is_ok();
        fits.then_some(d)
    }

    /// The app's answer to a draft, also after the draft is gone.
    pub fn result(&self, id: &str) -> ToolResult<Option<DraftResult>> {
        let path = self.file(id, true)?;
        if !self.there()? {
            return Ok(None);
        }
        let Some(b) = Self::bytes(&path, MAX_RESULT_BYTES)? else {
            return Ok(None);
        };
        let r = serde_json::from_slice::<DraftResult>(&b)
            .ok()
            .filter(|r| r.format == RESULT_FORMAT && r.version == VERSION && r.id == id);
        // Half an answer is none: the draft still waits.
        Ok(r.map(tidy))
    }

    /// Writes a draft: a new one, or the next round of one that still waits.
    pub fn put(&self, n: NewDraft) -> ToolResult<Draft> {
        let _lock = self.locked()?;
        if !self.there()? {
            std::fs::create_dir_all(&self.dir).map_err(|e| {
                ToolError(format!("the drafts folder cannot be made ({})", e.kind()))
            })?;
        }
        self.sweep()?;
        let now = fsutil::unix_now();
        let mut before = None;
        let (id, created, round) = match n.id {
            Some(id) => {
                let Some(b) = self.read(&id)? else {
                    return tool_err(
                        "that draft is not waiting any more (saved, discarded or too old): hand this in without `draft`",
                    );
                };
                if n.round.is_some_and(|r| r != b.round) {
                    let why = match b.restored {
                        Some(to) => format!(
                            "the player went back to version {to}, which is round {} now",
                            b.round
                        ),
                        None => format!(
                            "that draft is at round {} now: another round was handed in",
                            b.round
                        ),
                    };
                    return tool_err(format!(
                        "{why}. Read it (design_draft_status, with_document true), go on from there and hand that in with round {}",
                        b.round
                    ));
                }
                let next = (id, b.created, b.round.saturating_add(1));
                before = Some(b);
                next
            }
            None => {
                if self.crowded() {
                    return tool_err(CROWDED);
                }
                if self.list()?.len() >= MAX_WAITING {
                    return tool_err(format!(
                        "{MAX_WAITING} drafts wait already: improve one of yours (`draft`), or the player saves or discards some in the app first"
                    ));
                }
                (format!("draft-{}", fsutil::random_id(8)), now, 1)
            }
        };
        let d = Draft {
            format: DRAFT_FORMAT.into(),
            version: VERSION,
            id,
            kind: n.kind,
            name: n.name,
            created,
            updated: now,
            round,
            restored: None,
            replaces: n.replaces,
            own: n.own,
            found: n.found,
            document: n.document,
        };
        if let Some(b) = &before {
            let _ = self.keep_round(b);
        }
        self.write_draft(&d)?;
        Ok(d)
    }

    /// The current round. The caller holds the lock.
    pub(super) fn write_draft(&self, d: &Draft) -> ToolResult<()> {
        self.write(&self.file(&d.id, false)?, d, MAX_DRAFT_BYTES)
    }

    pub(super) fn write<T: Serialize>(&self, path: &Path, v: &T, cap: u64) -> ToolResult<()> {
        let b =
            serde_json::to_vec(v).map_err(|_| ToolError("the draft cannot be written".into()))?;
        if b.len() as u64 > cap {
            return tool_err("the draft is too large");
        }
        fsutil::write_atomic(path, &b)
            .map_err(|e| ToolError(format!("the draft cannot be written ({})", e.kind())))
    }

    /// Writes the app's answer. Saved and discarded take the draft away. `false`, and nothing
    /// written, when the draft is gone or the assistant has handed in a newer round: read it again.
    pub fn write_result(&self, r: DraftResult) -> ToolResult<bool> {
        let path = self.file(&r.id, true)?;
        let _lock = self.locked()?;
        if self.read(&r.id)?.is_none_or(|d| d.round != r.round) {
            return Ok(false);
        }
        let r = tidy(r);
        self.write(&path, &r, MAX_RESULT_BYTES)?;
        if r.state.done() {
            self.delete(&self.file(&r.id, false)?)?;
            self.drop_sides(&r.id, false);
        }
        Ok(true)
    }

    /// The player's save of one round, as one step: with the drafts locked it checks that `round`
    /// is still the one that waits, runs `save` (which gives the id it saved as), then writes the
    /// answer and takes the draft away. No round can come in between, so none is saved unseen.
    /// `save` failing leaves the draft as it was.
    pub fn finish<T, E: From<ToolError>>(
        &self,
        id: &str,
        round: u32,
        save: impl FnOnce(&Draft) -> Result<(T, String), E>,
    ) -> Result<Finished<T>, E> {
        let _lock = self.locked()?;
        let Some(d) = self.read(id)?.filter(|d| d.round == round) else {
            return Ok(Finished::Moved);
        };
        let (out, saved_as) = save(&d)?;
        // Saved: from here on nothing may say that it was not. Either of the two that works keeps
        // the draft from coming back.
        let answer = tidy(DraftResult {
            saved_as: Some(saved_as),
            ..DraftResult::new(&d, DraftState::Saved)
        });
        let _ = self
            .file(id, true)
            .and_then(|p| self.write(&p, &answer, MAX_RESULT_BYTES));
        let _ = self.file(id, false).and_then(|p| self.delete(&p));
        self.drop_sides(id, false);
        Ok(Finished::Saved(out))
    }

    pub(super) fn delete(&self, path: &Path) -> ToolResult<()> {
        match fsutil::remove_retry(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                tool_err(format!("the draft cannot be removed ({})", e.kind()))
            }
            _ => Ok(()),
        }
    }

    /// A draft is over: its earlier rounds and its waiting file go, with `comments` those too (the
    /// assistant may still read the last ones after a save). What stays goes with a later sweep.
    fn drop_sides(&self, id: &str, comments: bool) {
        let mine = |n: &str| {
            side_name(n)
                .filter(|(i, s)| i == id && (comments || !matches!(s, Side::Comments)))
                .map(|_| n.to_string())
        };
        for (name, _) in self.files(mine).unwrap_or_default().0 {
            let _ = self.delete(&self.dir.join(name));
        }
    }

    /// Removes a draft with its answer, comments and earlier rounds, readable or not.
    pub fn remove(&self, id: &str) -> ToolResult<()> {
        let (draft, result) = (self.file(id, false)?, self.file(id, true)?);
        let _lock = self.locked()?;
        if self.there()? {
            self.delete(&draft)?;
            self.delete(&result)?;
            self.drop_sides(id, true);
        }
        Ok(())
    }

    /// Removes drafts and answers older than [`MAX_AGE`] and the oldest answers over their cap.
    /// Every new draft does this too. Files with other names are left alone.
    pub fn clean_up(&self) -> ToolResult<()> {
        if !self.there()? {
            return Ok(());
        }
        let _lock = self.locked()?;
        self.sweep()
    }

    fn sweep(&self) -> ToolResult<()> {
        self.sweep_pictures()?;
        let (files, _) = self.scan()?;
        let mut answers = 0;
        for f in &files {
            let waits = f.result && files.iter().any(|d| !d.result && d.id == f.id);
            answers += usize::from(f.result && !waits);
            // Saved or discarded, and its file could not be removed then.
            let done = !f.result && matches!(self.read(&f.id), Ok(None));
            if done || too_old(f.modified) || (f.result && !waits && answers > MAX_RESULTS) {
                self.delete(&self.file(&f.id, f.result)?)?;
            }
        }
        self.sweep_sides()?;
        self.sweep_temporary()
    }

    /// Side files whose draft is gone: comments stay as long as the draft's answer does.
    fn sweep_sides(&self) -> ToolResult<()> {
        // Asked of the file itself: a crowded folder's listing may miss it.
        let there = |id: &str, result: bool| {
            self.file(id, result)
                .is_ok_and(|p| std::fs::symlink_metadata(p).is_ok())
        };
        for ((name, id, side), m) in self
            .files(|n| side_name(n).map(|(id, side)| (n.to_string(), id, side)))?
            .0
        {
            let stays = match side {
                Side::Comments => there(&id, false) || there(&id, true),
                Side::Round(_) => there(&id, false),
                Side::Waiting => {
                    there(&id, false) && modified(&m).elapsed().is_ok_and(|a| a < MAX_WRITE)
                }
            };
            if !stays {
                self.delete(&self.dir.join(name))?;
            }
        }
        Ok(())
    }

    /// What an interrupted write of ours left (`.draft-….json.tmp-…`). The caller holds the lock,
    /// so none of them is being written; the age is for a program that does not take it.
    fn sweep_temporary(&self) -> ToolResult<()> {
        let (files, _) = self.files(|n| {
            let (of, _) = n.strip_prefix('.')?.split_once(".tmp-")?;
            let ours =
                entry_name(of).is_some() || side_name(of).is_some() || pictures::file_name(of);
            ours.then(|| n.to_string())
        })?;
        for (name, m) in files {
            if modified(&m).elapsed().is_ok_and(|a| a > MAX_WRITE) {
                self.delete(&self.dir.join(name))?;
            }
        }
        Ok(())
    }
}

/// A draft's or an answer's file name: the id, and whether it is the answer.
fn entry_name(name: &str) -> Option<(String, bool)> {
    let name = name.strip_suffix(".json")?;
    let (id, result) = match name.strip_suffix(".result") {
        Some(id) => (id, true),
        None => (name, false),
    };
    valid_draft_id(id).then(|| (id.into(), result))
}

/// A file beside a draft, which versions before 2.3 do not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Comments,
    Round(u32),
    Waiting,
}

fn side_name(name: &str) -> Option<(String, Side)> {
    let (id, what) = name.strip_suffix(".json")?.split_once('.')?;
    let side = match what {
        "comments" => Side::Comments,
        "waiting" => Side::Waiting,
        n => Side::Round(round_number(n)?),
    };
    valid_draft_id(id).then(|| (id.into(), side))
}

pub(super) fn modified(m: &std::fs::Metadata) -> SystemTime {
    m.modified().unwrap_or(SystemTime::UNIX_EPOCH)
}

fn too_old(modified: SystemTime) -> bool {
    modified.elapsed().is_ok_and(|a| a > MAX_AGE)
}

/// An answer with its texts and counts within their caps.
fn tidy(mut r: DraftResult) -> DraftResult {
    r.parts.truncate(MAX_PARTS);
    for p in &mut r.parts {
        p.path = clean_text(&p.path, MAX_TEXT);
        p.what = clean_text(&p.what, MAX_TEXT);
        p.detail = clean_text(&p.detail, MAX_TEXT);
    }
    r.error = r.error.map(|e| clean_text(&e, MAX_TEXT));
    r.saved_as = r.saved_as.filter(|s| valid_id(s));
    r
}

/// Control, direction and other characters that change a text without being seen.
pub(super) fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// One line without control and direction characters, at most `max` characters.
pub(super) fn clean_text(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !hidden(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}
