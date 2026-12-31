//! The trade-only fold of the Trade log plugin: the bytes of a Game.log to [`Row`]s, with no
//! session, person, event or signal kept. The live reader feeds it what [`Tail`] read, the old
//! logs their chunks ([`super::backfill`]).
//!
//! Log times and [`Row::run_ms`] are the ones [`GameLog`] gives its trades, so a log has the same
//! rows whoever reads it, live or as a backup.
//!
//! [`Tail`]: crate::gamelog::tail::Tail
//! [`GameLog`]: crate::gamelog::GameLog

use super::Trades;
use super::store::{MAX_ROWS, Row};
use crate::gamelog::tail::Read1;
use crate::gamelog::{LINE_MAX, parse_ts, split_ts};
use std::collections::VecDeque;
use std::fmt;

/// One channel's log.
pub struct TradeFold {
    channel: String,
    trades: Trades,
    /// Time of this log's first stamped line.
    first_t: Option<i64>,
    last_t: Option<i64>,
    /// A line that spans two reads.
    partial: Vec<u8>,
    /// New and changed rows since the last [`Self::drain`], at most [`MAX_ROWS`].
    out: VecDeque<Row>,
}

/// How many, nothing of them.
impl fmt::Debug for TradeFold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TradeFold({} waiting)", self.out.len())
    }
}

impl TradeFold {
    /// `channel`: the log's folder (`LIVE`), for its rows.
    pub fn new(channel: &str) -> Self {
        Self {
            channel: channel.to_owned(),
            trades: Trades::default(),
            first_t: None,
            last_t: None,
            partial: Vec::new(),
            out: VecDeque::new(),
        }
    }

    /// What one poll of the tail read.
    pub fn apply(&mut self, read: &Read1) {
        if read.reset {
            self.new_log();
        }
        self.bytes(&read.data);
    }

    /// Another log, or the same one from its start. Rows not taken yet stay.
    fn new_log(&mut self) {
        let out = std::mem::take(&mut self.out);
        *self = Self {
            out,
            ..Self::new(&self.channel)
        };
    }

    /// Raw bytes: complete lines are folded, a partial last line waits for the next ones.
    pub fn bytes(&mut self, data: &[u8]) {
        let mut rest = data;
        while let Some(nl) = memchr::memchr(b'\n', rest) {
            let (line, tail) = rest.split_at(nl);
            rest = &tail[1..];
            if self.partial.is_empty() {
                self.line(line);
            } else {
                let mut l = std::mem::take(&mut self.partial);
                l.extend_from_slice(line);
                self.line(&l);
            }
        }
        self.partial.extend_from_slice(rest);
        if self.partial.len() > LINE_MAX {
            // Not a log line.
            self.partial.clear();
        }
    }

    /// The file ends here: a last line without a newline is read.
    pub fn end(&mut self) {
        let last = std::mem::take(&mut self.partial);
        self.line(&last);
    }

    fn line(&mut self, line: &[u8]) {
        if line.is_empty() || line.len() > LINE_MAX {
            return;
        }
        let line = String::from_utf8_lossy(line);
        let (ts, body) = split_ts(line.trim_end_matches('\r'));
        self.last_t = ts.and_then(parse_ts).or(self.last_t);
        self.first_t = self.first_t.or(self.last_t);
        let Some(row) = self
            .trades
            .line(body, self.last_t, self.first_t)
            .and_then(|t| Row::of(&self.channel, t))
        else {
            return;
        };
        if let Some(waiting) = self.out.iter_mut().rev().find(|o| o.same(&row)) {
            waiting.absorb(row);
            return;
        }
        self.out.push_back(row);
        if self.out.len() > MAX_ROWS {
            self.out.pop_front();
        }
    }

    /// The rows to give to [`super::store::TradeStore::add`], in the log's order. A row comes
    /// again when the server refused it after the last call.
    pub fn drain(&mut self) -> Vec<Row> {
        std::mem::take(&mut self.out).into()
    }
}

#[cfg(test)]
mod tests;
