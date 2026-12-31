//! The trades of the Trade log plugin in a small capped file in the app's data folder
//! (docs/plans/specs/trade-log.md), by the rules of the mission run history
//! ([`crate::gamelog::missions::store`]).
//!
//! - **File**: `<data>/telemetry/trades/trades.json`, at most [`MAX_ROWS`] rows and
//!   [`MAX_FILE_BYTES`] (the oldest go first), written through a temporary file and a rename.
//!   A file that is not a trade log is set aside as [`BAD_NAME`] before anything is written; one
//!   of a newer format is never written, and one that cannot be read is not written over while
//!   the app runs.
//! - **Rows** are what the log said ([`Row`]); every sum is worked out ([`super::ledger`]). No
//!   commodity name, handle, or player, shop or kiosk id.
//! - **One row per request** ([`Row::same`]): read again, a row only gains a refusal or a place.
//! - **Clear stays cleared**: a trade made at or before it is never added again, whichever log
//!   it is read from.
//! - **Old logs read** ([`super::backfill`]) are marked by channel, name and size.
//! - **Amounts**: in the file and in [`TradeStore::rows`], in no `Debug` text and no error.

use super::{Outcome, Side, Trade, Unit};
use crate::gamelog::stints::{MAX_SCANNED, Scanned, write_atomic};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// Rows kept at most (the oldest go first).
pub const MAX_ROWS: usize = 5000;
/// The file stays under this (the oldest rows go first).
pub const MAX_FILE_BYTES: usize = 2 << 20;
/// The file's name in its folder.
pub const FILE_NAME: &str = "trades.json";
/// Where a file that is not a trade log is set aside (before a new one is written).
pub const BAD_NAME: &str = "trades.json.bad";
/// The file format written (a newer one is left alone).
pub const FORMAT: u32 = 1;
/// The largest quantity or total the parser gives: [`MAX_ROWS`] of them still fit an `i64`.
const AMOUNT_MAX: u64 = 1_000_000_000_000_000;

/// One [`Trade`] as it is stored. The fields are described there.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// The log's folder (`LIVE`).
    pub channel: String,
    pub run_ms: i64,
    pub t_ms: i64,
    pub side: Side,
    pub commodity: String,
    pub quantity: u64,
    pub unit: Unit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    pub total: u64,
    pub auto_load: bool,
    pub shop: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    pub outcome: Outcome,
}

/// No amount, commodity, shop or place.
impl fmt::Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Row({:?}, {:?})", self.side, self.unit)
    }
}

impl Row {
    /// `None` for a trade without a log time.
    pub fn of(channel: &str, t: &Trade) -> Option<Self> {
        Some(Self {
            channel: channel.to_owned(),
            run_ms: t.run_ms?,
            t_ms: t.t_ms?,
            side: t.side,
            commodity: t.commodity.clone(),
            quantity: t.quantity,
            unit: t.unit,
            mode: t.mode.clone(),
            total: t.total,
            auto_load: t.auto_load,
            shop: t.shop.clone(),
            place: t.place.clone(),
            outcome: t.outcome.clone(),
        })
    }

    pub fn refused(&self) -> bool {
        self.outcome != Outcome::Requested
    }

    /// The same request, read again.
    pub fn same(&self, o: &Row) -> bool {
        (self.t_ms, self.side, self.quantity, self.total) == (o.t_ms, o.side, o.quantity, o.total)
            && self.channel == o.channel
            && self.commodity == o.commodity
            && self.shop == o.shop
    }

    /// What `again`, the same request read again, adds: a refusal or a place that was not known.
    /// True when something did.
    pub(super) fn absorb(&mut self, again: Row) -> bool {
        let refused = !self.refused() && again.refused();
        if refused {
            self.outcome = again.outcome;
        }
        let placed = self.place.is_none() && again.place.is_some();
        if placed {
            self.place = again.place;
        }
        refused || placed
    }

    /// Amounts as the parser gives them (a file can be edited by hand).
    fn is_sound(&self) -> bool {
        (1..=AMOUNT_MAX).contains(&self.quantity)
            && (1..=AMOUNT_MAX).contains(&self.total)
            && (self.side == Side::Sell || self.unit == Unit::CentiScu)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Doc {
    #[serde(default)]
    format: u32,
    /// The last Clear (wall time, Unix ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cleared_ms: Option<i64>,
    /// Oldest first.
    #[serde(default)]
    trades: Vec<Row>,
    /// The old logs read, oldest first; the name is `<channel>/<file>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scanned: Vec<Scanned>,
}

/// Any format's first question.
#[derive(Deserialize)]
struct Format {
    format: u32,
}

/// The trades: a file in the data folder, or memory only (`dir` `None`: the mock).
pub struct TradeStore {
    dir: Option<PathBuf>,
    doc: Doc,
    loaded: bool,
    /// The file is of a newer format, or could not be read this app run: never written.
    frozen: bool,
    /// A file that could not be parsed is set aside before the first write.
    set_aside: bool,
    /// Bumped at every change of the rows (the UI reads them again).
    pub revision: u64,
    pub error: Option<String>,
}

/// How many, nothing of them.
impl fmt::Debug for TradeStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TradeStore({})", self.doc.trades.len())
    }
}

impl TradeStore {
    /// `dir`: `<data>/telemetry/trades`. Nothing is read before the first question.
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
            revision: 0,
            error: None,
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE_NAME))
    }

    /// Read the file once (a missing one is an empty trade log).
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Some(p) = self.path() else { return };
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                // Locked or not allowed: it may hold good rows.
                self.frozen = true;
                self.error = Some(format!(
                    "cannot read {}: {e}; it is not changed until the app starts again",
                    p.display()
                ));
                return;
            }
        };
        // Asked first: a newer format may not parse as this one, and is no bad file.
        let format = serde_json::from_slice::<Format>(&bytes).map_or(0, |f| f.format);
        let doc = serde_json::from_slice::<Doc>(&bytes);
        if format > FORMAT {
            self.frozen = true;
            self.error = Some(format!(
                "{} was written by a newer version of the app (format {format}); it is not changed",
                p.display()
            ));
        }
        match doc {
            Ok(d) => {
                self.doc = d;
                self.doc.format = self.doc.format.max(FORMAT);
                self.doc.trades.retain(Row::is_sound);
                self.trim();
            }
            Err(_) if self.frozen => {}
            // Where, not what: serde's message can quote a value.
            Err(e) => {
                self.set_aside = true;
                self.error = Some(format!(
                    "{} is not a trade log file (line {}, column {}); it is kept as {BAD_NAME} when a new one is written",
                    p.display(),
                    e.line(),
                    e.column()
                ));
            }
        }
    }

    /// In time order, the newest [`MAX_ROWS`].
    fn trim(&mut self) {
        self.doc.trades.sort_by_key(|r| r.t_ms);
        let over = self.doc.trades.len().saturating_sub(MAX_ROWS);
        self.doc.trades.drain(..over);
    }

    /// Oldest first, as [`super::ledger::ledger`] takes them.
    pub fn rows(&mut self) -> &[Row] {
        self.load();
        &self.doc.trades
    }

    pub fn cleared_ms(&mut self) -> Option<i64> {
        self.load();
        self.doc.cleared_ms
    }

    /// An old log that was not read before.
    pub fn wants(&mut self, s: &Scanned) -> bool {
        self.load();
        !self.doc.scanned.contains(s)
    }

    /// [`Self::add`] the rows of an old log, and mark it read (also when it held none).
    pub fn add_read(&mut self, rows: Vec<Row>, scanned: Scanned) -> usize {
        self.load();
        let marked = !self.doc.scanned.contains(&scanned);
        if marked {
            self.doc.scanned.push(scanned);
            let over = self.doc.scanned.len().saturating_sub(MAX_SCANNED);
            self.doc.scanned.drain(..over);
        }
        let n = self.merge(rows);
        if marked || n > 0 {
            self.save();
        }
        n
    }

    /// Add what a [`super::fold::TradeFold`] read; saved when anything changed. Returns how many
    /// rows are new or gained something.
    pub fn add(&mut self, rows: Vec<Row>) -> usize {
        self.load();
        let n = self.merge(rows);
        if n > 0 {
            self.save();
        }
        n
    }

    fn merge(&mut self, rows: Vec<Row>) -> usize {
        let cleared = self.doc.cleared_ms;
        let mut n = 0;
        for r in rows {
            if cleared.is_some_and(|c| r.t_ms <= c) {
                continue;
            }
            // The newest are the likely ones.
            match self.doc.trades.iter_mut().rev().find(|o| o.same(&r)) {
                Some(o) => n += usize::from(o.absorb(r)),
                None => {
                    self.doc.trades.push(r);
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.trim();
            self.revision += 1;
        }
        n
    }

    /// Forget every trade as of `now_ms` (wall time, Unix ms); the old logs read stay marked. A bad
    /// file goes too, also one set aside earlier. When the file cannot be changed, it and memory
    /// keep their trades: `Err` says why.
    pub fn clear(&mut self, now_ms: i64) -> Result<(), String> {
        self.load();
        if self.frozen {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "the trade log file cannot be changed".to_owned()));
        }
        // First: when it cannot go, nothing was cleared.
        if let Some(bad) = self.dir.as_ref().map(|d| d.join(BAD_NAME)) {
            match std::fs::remove_file(&bad) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(format!("cannot delete {}: {e}", bad.display()));
                }
                _ => {}
            }
        }
        let trades = std::mem::take(&mut self.doc.trades);
        let cleared_ms = self.doc.cleared_ms;
        let error = self.error.take();
        // A bad file is written over, not kept.
        let set_aside = std::mem::take(&mut self.set_aside);
        self.doc.cleared_ms = cleared_ms.max(Some(now_ms));
        self.save();
        if let Some(e) = self.error.take() {
            self.doc.trades = trades;
            self.doc.cleared_ms = cleared_ms;
            self.error = error;
            self.set_aside = set_aside;
            return Err(e);
        }
        self.revision += 1;
        Ok(())
    }

    /// The file's size as it would be written now, and 1, or (0, 0) when empty (the mock's
    /// Storage row, which has no file).
    pub fn usage(&mut self) -> (u64, u64) {
        self.load();
        let d = &self.doc;
        if d.trades.is_empty() && d.cleared_ms.is_none() && d.scanned.is_empty() {
            return (0, 0);
        }
        (serde_json::to_vec(d).map_or(0, |v| v.len() as u64), 1)
    }

    fn save(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if self.frozen {
            return;
        }
        if self.set_aside {
            // The bad file is kept, once, before it is replaced.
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
        while text.len() > MAX_FILE_BYTES && !self.doc.trades.is_empty() {
            let cut = (self.doc.trades.len() / 10).max(1);
            self.doc.trades.drain(..cut);
            text = serde_json::to_vec(&self.doc).unwrap_or_default();
        }
        self.error = write_atomic(&dir, FILE_NAME, &text)
            .err()
            .map(|e| format!("cannot write {}: {e}", dir.join(FILE_NAME).display()));
    }
}

#[cfg(test)]
pub(super) mod tests;
