//! Reading the channel's `logbackups/*.log` into the mission run history (experimental,
//! "Missions"; docs/plans/specs/sc-telemetry-port.md, step M8), in the join history's way
//! ([`crate::gamelog::stints::Backfill`]):
//!
//! - the newest [`BACKFILL_FILES`] backups the history has not marked read, newest first, one
//!   chunk of [`READ_CHUNK`] per [`MissionBackfill::step`] (the host calls one per poll);
//! - at most [`BACKFILL_FILE_MAX`] of a file is read (128 MiB): the runs that ended in that
//!   part count, a contract still open at the cut is left out (it has no end);
//! - each file gets its own fold ([`BackupFold`]: the session lines and the mission lines,
//!   nothing else), which honours the history's Clear watermark, as [`super::store::RunStore`]
//!   does again when the runs are added: a run that ended before a Clear never comes back;
//! - a read that fails marks nothing (tried again at a later start, at most 3 times a run).
//!
//! Nothing but the finished runs leaves a fold (the same [`MissionRun`] rows the live reader
//! writes: no mission id, handle, giver, shard or amount).

use super::store::RunStore;
use super::{MissionRun, MissionsState};
use crate::gamelog::session::SessionState;
use crate::gamelog::stints::{BACKFILL_FILE_MAX, BACKFILL_FILES, READ_CHUNK, Scanned};
use crate::gamelog::{LINE_MAX, LogEvent, parse_ts, split_ts};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The missions of one backup: the session lines (as events) and the mission lines, in the
/// order the live reader passes them to its [`super::SharedMissions`] hook.
#[derive(Debug, Default)]
pub struct BackupFold {
    session: SessionState,
    state: MissionsState,
    partial: Vec<u8>,
}

impl BackupFold {
    /// A fold that keeps no run that ended at or before `cleared_ms` (the history's Clear).
    pub fn new(cleared_ms: Option<i64>) -> Self {
        let mut f = Self::default();
        if let Some(c) = cleared_ms {
            f.state.set_cleared(c);
        }
        f
    }

    /// One line of the file.
    pub fn line(&mut self, line: &str) {
        let line = line
            .trim_end_matches(['\r', '\n'])
            .trim_start_matches('\u{feff}');
        let (ts, body) = split_ts(line);
        let t = ts.and_then(parse_ts);
        if let Some(evs) = self.session.apply(body, t) {
            let events: Vec<LogEvent> = evs
                .into_iter()
                .map(|e| LogEvent {
                    seq: 0,
                    kind: e.kind,
                    t_ms: e.t,
                    detail: e.detail,
                    data: e.data,
                })
                .collect();
            if !events.is_empty() {
                self.state.session_events(&events);
            }
            return;
        }
        self.state.line(body, t);
    }

    /// Raw bytes: complete lines are folded, a partial last line waits for the next chunk.
    pub fn bytes(&mut self, data: &[u8]) {
        let mut rest = data;
        while let Some(nl) = memchr::memchr(b'\n', rest) {
            let (line, tail) = rest.split_at(nl);
            rest = &tail[1..];
            if self.partial.is_empty() {
                // A complete line inside one chunk: the same length cap as a joined one.
                if line.len() <= LINE_MAX {
                    self.line(&String::from_utf8_lossy(line));
                }
            } else {
                let mut l = std::mem::take(&mut self.partial);
                l.extend_from_slice(line);
                if l.len() <= LINE_MAX {
                    self.line(&String::from_utf8_lossy(&l));
                }
            }
        }
        self.partial.extend_from_slice(rest);
        if self.partial.len() > LINE_MAX {
            self.partial.clear();
        }
    }

    /// End of the file (a last line without a newline is read): the runs that ended in it,
    /// oldest first.
    pub fn finish(mut self) -> Vec<MissionRun> {
        let p = std::mem::take(&mut self.partial);
        if !p.is_empty() && p.len() <= LINE_MAX {
            self.line(&String::from_utf8_lossy(&p));
        }
        self.state.drain_finished()
    }

    /// Only the start of the file was read (the size cap): the runs that ended in that part.
    /// A partial line at the cut is dropped; open contracts have no run anyway.
    pub fn finish_cut(mut self) -> Vec<MissionRun> {
        self.state.drain_finished()
    }
}

/// One backup being read.
#[derive(Debug)]
struct Reading {
    path: PathBuf,
    scanned: Scanned,
    pos: u64,
    fold: BackupFold,
}

/// What one [`MissionBackfill::step`] finished.
#[derive(Debug)]
pub enum Step {
    /// A file was read (to its end or the size cap): its runs, and its mark for
    /// [`RunStore::add_read`].
    Read(Vec<MissionRun>, Scanned),
    /// A read failed: nothing of the file counts ([`RunStore::failed`]).
    Failed(Scanned),
}

/// Reading `logbackups/*.log` into the mission run history, one chunk per step.
#[derive(Debug)]
pub struct MissionBackfill {
    queue: VecDeque<(PathBuf, Scanned)>,
    reading: Option<Reading>,
    cleared_ms: Option<i64>,
    pub files_read: u32,
    /// Bytes of one file read at most ([`BACKFILL_FILE_MAX`]).
    pub file_max: u64,
}

impl Default for MissionBackfill {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            reading: None,
            cleared_ms: None,
            files_read: 0,
            file_max: BACKFILL_FILE_MAX,
        }
    }
}

impl MissionBackfill {
    /// The newest [`BACKFILL_FILES`] `*.log` in `dir` that `store` has not read; the folds
    /// honour `store`'s Clear watermark as of now.
    pub fn plan(dir: Option<&Path>, store: &mut RunStore) -> Self {
        let mut files: Vec<(std::time::SystemTime, PathBuf, Scanned)> = Vec::new();
        if let Some(dir) = dir
            && let Ok(rd) = std::fs::read_dir(dir)
        {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let is_log = Path::new(&name)
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("log"));
                // Plain files only: never open a directory.
                let Ok(m) = e.metadata() else { continue };
                if !is_log || !m.is_file() {
                    continue;
                }
                let mtime = m.modified().unwrap_or(std::time::UNIX_EPOCH);
                files.push((
                    mtime,
                    e.path(),
                    Scanned {
                        name,
                        bytes: m.len(),
                    },
                ));
            }
        }
        files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.name.cmp(&a.2.name)));
        let queue = files
            .into_iter()
            .take(BACKFILL_FILES)
            .filter(|(_, _, s)| store.wants(s))
            .map(|(_, p, s)| (p, s))
            .collect();
        Self {
            queue,
            cleared_ms: store.cleared_ms(),
            ..Self::default()
        }
    }

    /// A Clear while reading: the folds still to come (and the one reading now, from here on)
    /// drop the runs that ended before it too. The store drops them anyway.
    pub fn set_cleared(&mut self, cleared_ms: i64) {
        self.cleared_ms = Some(self.cleared_ms.map_or(cleared_ms, |c| c.max(cleared_ms)));
        if let Some(r) = &mut self.reading {
            r.fold.state.set_cleared(cleared_ms);
        }
    }

    pub fn pending(&self) -> usize {
        self.queue.len() + usize::from(self.reading.is_some())
    }

    pub fn is_done(&self) -> bool {
        self.pending() == 0
    }

    /// Read one chunk (no lock needed); `Some` when a file is done or failed.
    pub fn step(&mut self) -> Option<Step> {
        if self.reading.is_none() {
            let (path, scanned) = self.queue.pop_front()?;
            self.reading = Some(Reading {
                path,
                scanned,
                pos: 0,
                fold: BackupFold::new(self.cleared_ms),
            });
        }
        let r = self.reading.as_mut()?;
        let left = self.file_max.saturating_sub(r.pos).min(READ_CHUNK);
        let done = match read_chunk(&r.path, r.pos, left) {
            Ok(b) => {
                r.pos += b.len() as u64;
                r.fold.bytes(&b);
                (b.len() as u64) < left || left == 0
            }
            // Locked for a moment or gone: nothing of it counts and it is not marked read.
            Err(_) => {
                let r = self.reading.take()?;
                return Some(Step::Failed(r.scanned));
            }
        };
        if !done {
            return None;
        }
        let r = self.reading.take()?;
        self.files_read += 1;
        let rows = if r.pos >= self.file_max && r.scanned.bytes > self.file_max {
            r.fold.finish_cut()
        } else {
            r.fold.finish()
        };
        Some(Step::Read(rows, r.scanned))
    }
}

/// Up to `max` bytes of `path` from `pos`; the file is closed again before this returns.
fn read_chunk(path: &Path, pos: u64, max: u64) -> std::io::Result<Vec<u8>> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(pos))?;
    let mut b = Vec::new();
    f.take(max).read_to_end(&mut b)?;
    Ok(b)
}

#[cfg(test)]
mod tests;
