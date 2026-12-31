//! Reading a channel's `logbackups/*.log` into the trade log, in the mission history's way
//! ([`crate::gamelog::missions::backfill`]) but only when the player asks for it:
//!
//! - every backup the store has not marked read (the newest [`MAX_SCANNED`] of the folder),
//!   newest first, one chunk of [`READ_CHUNK`] per [`TradeBackfill::step`]; dropping the pass
//!   stops it, and a file it was in is read whole the next time;
//! - at most [`BACKFILL_FILE_MAX`] of a file;
//! - a read that fails marks nothing: the player can ask again.

use super::fold::TradeFold;
use super::store::Row;
use crate::gamelog::stints::{
    BACKFILL_FILE_MAX, MAX_SCANNED, READ_CHUNK, Scanned, backups, read_chunk,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// One backup being read.
#[derive(Debug)]
struct Reading {
    path: PathBuf,
    scanned: Scanned,
    pos: u64,
    fold: TradeFold,
}

/// What one [`TradeBackfill::step`] finished.
#[derive(Debug)]
pub enum Step {
    /// A file was read (to its end or the size cap): for `TradeStore::add_read`.
    Read(Vec<Row>, Scanned),
    /// A read failed: nothing of the file counts.
    Failed,
}

/// Reading `logbackups/*.log`, one chunk per step.
#[derive(Debug)]
pub struct TradeBackfill {
    channel: String,
    queue: VecDeque<(PathBuf, Scanned)>,
    reading: Option<Reading>,
    /// Files to read in this pass, those done included.
    pub files: u32,
    pub files_read: u32,
    pub files_failed: u32,
    /// Bytes of one file read at most ([`BACKFILL_FILE_MAX`]).
    pub file_max: u64,
}

impl TradeBackfill {
    /// The `*.log` in `dir` (`<install>/<CHANNEL>/logbackups`) that `wants` still asks for
    /// ([`TradeStore::wants`]). The folder is listed first, so a caller locks its store only per
    /// question.
    ///
    /// [`TradeStore::wants`]: super::store::TradeStore::wants
    pub fn plan(dir: &Path, channel: &str, mut wants: impl FnMut(&Scanned) -> bool) -> Self {
        let queue: VecDeque<_> = backups(Some(dir))
            .into_iter()
            .take(MAX_SCANNED)
            .map(|(path, mut s)| {
                // Two channels can have a file of one name.
                s.name = format!("{channel}/{}", s.name);
                (path, s)
            })
            .filter(|(_, s)| wants(s))
            .collect();
        Self {
            channel: channel.to_owned(),
            files: queue.len() as u32,
            queue,
            reading: None,
            files_read: 0,
            files_failed: 0,
            file_max: BACKFILL_FILE_MAX,
        }
    }

    pub fn is_done(&self) -> bool {
        self.queue.is_empty() && self.reading.is_none()
    }

    /// Read one chunk (file IO: hold no lock); `Some` when a file is done or failed.
    pub fn step(&mut self) -> Option<Step> {
        let mut r = match self.reading.take() {
            Some(r) => r,
            None => {
                let (path, scanned) = self.queue.pop_front()?;
                Reading {
                    path,
                    scanned,
                    pos: 0,
                    fold: TradeFold::new(&self.channel),
                }
            }
        };
        let left = self.file_max.saturating_sub(r.pos).min(READ_CHUNK);
        let Ok(chunk) = read_chunk(&r.path, r.pos, left) else {
            self.files_failed += 1;
            return Some(Step::Failed);
        };
        let n = chunk.len() as u64;
        r.pos += n;
        r.fold.bytes(&chunk);
        if n == left && left > 0 {
            self.reading = Some(r);
            return None;
        }
        // At the size cap the last line is cut: not read.
        if left > 0 {
            r.fold.end();
        }
        self.files_read += 1;
        Some(Step::Read(r.fold.drain(), r.scanned))
    }
}

#[cfg(test)]
mod tests;
