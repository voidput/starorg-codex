//! The mission run history (experimental, "Missions"; docs/plans/specs/sc-telemetry-port.md,
//! step M4): the finished runs of [`super::MissionsState`], kept in a small capped file in the
//! app's data folder, in the style of the join history ([`crate::gamelog::stints::Store`]).
//!
//! - **File**: `<data>/telemetry/missions/runs.json`, at most [`MAX_ROWS`] rows and
//!   [`MAX_FILE_BYTES`] (the oldest end goes first), written through a temporary file and a
//!   rename, never held open. A file that is not a run history is set aside as [`BAD_NAME`]
//!   before anything is written; one of a newer format is shown but never written.
//! - **Rows** are [`MissionRun`]s: the row key (a one-way hash, never the game's mission id),
//!   the contract's debug name and type, accept and end times, the result and whether it was
//!   someone else's contract. Never the toast's title (the game writes it, and it can name a
//!   player: the reader fills a title from game data instead), a handle, a giver, a shard, an
//!   address or an amount (no payout: decision 15 keeps those in memory unless a second switch
//!   says otherwise). A title in a file written before this rule is dropped when it is read,
//!   and the file is written again without it.
//! - **A file that cannot be read** (locked, no permission) is never written over while the
//!   app runs: the error is shown and the runs stay in memory only.
//! - **One row per key**: the same log read again adds nothing; a later end of the same
//!   mission replaces the row (a contract that came back after a rejoin, or `withdrawn`
//!   refined to `expired`); an `expired` row is never turned back into `withdrawn` by the
//!   first end line read again.
//! - **Clear stays cleared**: it keeps a watermark (`cleared_ms`, wall time); a run that ended
//!   at or before it is never added again, whichever log it is read from.
//! - **Backups read** (step M8, [`super::backfill`]): the `logbackups/` files already read in
//!   are marked by name and size, as the join history marks them, so each is read once.

use super::{MissionResult, MissionRun};
use crate::gamelog::stints::{MAX_ATTEMPTS, MAX_SCANNED, Scanned, write_atomic};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::PathBuf;

/// Rows kept at most (the oldest end goes first).
pub const MAX_ROWS: usize = 2000;
/// The history file stays under this (the oldest rows go first).
pub const MAX_FILE_BYTES: usize = 1 << 20;
/// The history file's name in its folder.
pub const FILE_NAME: &str = "runs.json";
/// Where a history file that cannot be read is set aside (before a new one is written).
pub const BAD_NAME: &str = "runs.json.bad";
/// The history file format written (a newer one is left alone).
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Doc {
    #[serde(default)]
    format: u32,
    /// The last Clear (wall time, Unix ms): a run that ended at or before it is not added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cleared_ms: Option<i64>,
    /// Oldest end first.
    #[serde(default)]
    runs: Vec<MissionRun>,
    /// The `logbackups/` files read in, oldest first (step M8; absent in files written
    /// before it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scanned: Vec<Scanned>,
}

/// Whether `new` (read later) replaces `old` of the same key: a later end wins; at the same
/// end the later line wins, except that `expired` is never turned back into `withdrawn`.
fn replaces(new: &MissionRun, old: &MissionRun) -> bool {
    match new.ended_ms.cmp(&old.ended_ms) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => {
            !(old.result == MissionResult::Expired && new.result == MissionResult::Withdrawn)
        }
    }
}

/// The mission run history: a file in the data folder, or memory only (`dir` `None`: the
/// mock).
#[derive(Debug)]
pub struct RunStore {
    dir: Option<PathBuf>,
    doc: Doc,
    loaded: bool,
    /// The file is of a newer format (shown, never written), or could not be read this app
    /// run (never written over).
    frozen: bool,
    /// A file that could not be parsed is set aside before the first write.
    set_aside: bool,
    /// Failed reads of a backup this app run (memory only).
    attempts: HashMap<Scanned, u32>,
    /// Bumped at every change (the UI reads the list again).
    pub revision: u64,
    pub error: Option<String>,
}

impl RunStore {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            doc: Doc {
                format: FORMAT,
                ..Doc::default()
            },
            loaded: false,
            frozen: false,
            set_aside: false,
            attempts: HashMap::new(),
            revision: 0,
            error: None,
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE_NAME))
    }

    /// Read the file once (a missing or unreadable one is an empty history).
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Some(p) = self.path() else { return };
        match std::fs::read(&p) {
            Ok(b) => match serde_json::from_slice::<Doc>(&b) {
                Ok(d) => {
                    self.frozen = d.format > FORMAT;
                    if self.frozen {
                        self.error = Some(format!(
                            "{} was written by a newer version of the app (format {}); it is shown but not changed",
                            p.display(),
                            d.format
                        ));
                    }
                    self.doc = d;
                    self.doc.format = self.doc.format.max(FORMAT);
                    self.doc.runs.sort_by_key(|r| r.ended_ms);
                    let over = self.doc.runs.len().saturating_sub(MAX_ROWS);
                    self.doc.runs.drain(..over);
                    // Titles of a file written before they were left out: dropped, and the
                    // file written again without them.
                    let mut titled = false;
                    for r in &mut self.doc.runs {
                        titled |= r.title.take().is_some();
                    }
                    if titled {
                        self.save();
                    }
                }
                Err(e) => {
                    self.set_aside = true;
                    self.error = Some(format!(
                        "{} is not a mission history file ({e}); it is kept as {BAD_NAME} when a new one is written",
                        p.display()
                    ));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                // Locked or not allowed: it may hold a good history, so it is not written over
                // while the app runs (new runs stay in memory).
                self.frozen = true;
                self.error = Some(format!(
                    "cannot read {}: {e}; it is not changed until the app starts again",
                    p.display()
                ));
            }
        }
    }

    /// Newest end first.
    pub fn rows(&mut self) -> Vec<MissionRun> {
        self.load();
        self.doc.runs.iter().rev().cloned().collect()
    }

    pub fn len(&mut self) -> usize {
        self.load();
        self.doc.runs.len()
    }

    pub fn is_empty(&mut self) -> bool {
        self.len() == 0
    }

    /// The last Clear, if any (wall time, Unix ms).
    pub fn cleared_ms(&mut self) -> Option<i64> {
        self.load();
        self.doc.cleared_ms
    }

    /// A backup to read at this start: not read before, and not failed
    /// [`MAX_ATTEMPTS`] times while the app runs.
    pub fn wants(&mut self, s: &Scanned) -> bool {
        self.load();
        !self.doc.scanned.contains(s) && self.attempts.get(s).copied().unwrap_or(0) < MAX_ATTEMPTS
    }

    /// Reading `s` failed: nothing is marked, a later start tries again.
    pub fn failed(&mut self, s: Scanned) {
        if self.attempts.len() >= MAX_SCANNED {
            self.attempts.clear();
        }
        *self.attempts.entry(s).or_default() += 1;
    }

    /// [`Self::add`] the runs of a backup read in, and mark the backup read (saved even when
    /// it held no run, so it is not read again).
    pub fn add_read(&mut self, rows: Vec<MissionRun>, scanned: Scanned) -> usize {
        self.load();
        let n = self.add(rows);
        if !self.doc.scanned.contains(&scanned) {
            self.doc.scanned.push(scanned);
            let over = self.doc.scanned.len().saturating_sub(MAX_SCANNED);
            self.doc.scanned.drain(..over);
            self.save();
        }
        n
    }

    /// Add runs (oldest first): a new key is a new row, a known key is replaced by a later
    /// end ([`replaces`]); a run with no end time, or that ended at or before the last Clear,
    /// is left out. Saved when anything changed. Returns how many rows were added or replaced.
    pub fn add(&mut self, rows: Vec<MissionRun>) -> usize {
        self.load();
        let cleared = self.doc.cleared_ms;
        let mut n = 0;
        for mut r in rows {
            // The toast's title is never written (it can name a player).
            r.title = None;
            let Some(end) = r.ended_ms else { continue };
            if cleared.is_some_and(|c| end <= c) {
                continue;
            }
            match self.doc.runs.iter_mut().find(|o| o.key == r.key) {
                Some(o) => {
                    if *o != r && replaces(&r, o) {
                        *o = r;
                        n += 1;
                    }
                }
                None => {
                    self.doc.runs.push(r);
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.doc.runs.sort_by_key(|r| r.ended_ms);
            let over = self.doc.runs.len().saturating_sub(MAX_ROWS);
            self.doc.runs.drain(..over);
            self.revision += 1;
            self.save();
        }
        n
    }

    /// Forget every run as of `now_ms` (wall time, Unix ms): no run that ended before then
    /// comes back, whichever log it is read from again. The backups read stay marked. A file
    /// that cannot be changed (newer format, or unreadable this run) is left alone, and so is
    /// memory: `Err` says why.
    pub fn clear(&mut self, now_ms: i64) -> Result<(), String> {
        self.load();
        if self.frozen && self.dir.is_some() {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "the mission history file cannot be changed".to_owned()));
        }
        self.doc.runs.clear();
        self.doc.cleared_ms = Some(self.doc.cleared_ms.map_or(now_ms, |c| c.max(now_ms)));
        self.revision += 1;
        self.save();
        match &self.error {
            Some(e) if self.dir.is_some() => Err(e.clone()),
            _ => Ok(()),
        }
    }

    /// The file's size as it would be written now, and 1, or (0, 0) when empty (the mock's
    /// Storage row, which has no file).
    pub fn usage(&mut self) -> (u64, u64) {
        self.load();
        if self.doc.runs.is_empty() && self.doc.cleared_ms.is_none() && self.doc.scanned.is_empty()
        {
            return (0, 0);
        }
        (
            serde_json::to_vec(&self.doc).map_or(0, |v| v.len() as u64),
            1,
        )
    }

    fn save(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if self.frozen {
            return;
        }
        if self.set_aside {
            // The unreadable file is kept, once, before it is replaced.
            match std::fs::rename(dir.join(FILE_NAME), dir.join(BAD_NAME)) {
                Ok(()) => self.set_aside = false,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.set_aside = false,
                Err(e) => {
                    self.error = Some(format!(
                        "cannot set {} aside: {e}; it is not replaced",
                        dir.join(FILE_NAME).display()
                    ));
                    return;
                }
            }
        }
        let mut text = match serde_json::to_vec(&self.doc) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        while text.len() > MAX_FILE_BYTES && !self.doc.runs.is_empty() {
            let cut = (self.doc.runs.len() / 10).max(1);
            self.doc.runs.drain(..cut);
            text = serde_json::to_vec(&self.doc).unwrap_or_default();
        }
        self.error = write_atomic(&dir, FILE_NAME, &text)
            .err()
            .map(|e| format!("cannot write {}: {e}", dir.join(FILE_NAME).display()));
    }
}

#[cfg(test)]
mod tests;
