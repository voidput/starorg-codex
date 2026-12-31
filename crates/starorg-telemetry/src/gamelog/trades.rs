//! Commodity trades from Game.log: what you bought and sold at a commodity terminal, how much
//! and for how many aUEC (docs/plans/specs/trade-log.md).
//!
//! - **Requests, not receipts.** The game logs the request your terminal sends
//!   (`SendCommodityBuyRequest`, `SendCommoditySellRequest`) and an error when the server turns
//!   one down (`RmToken_CommodityTransactionResponse`). No line says that one went through, so
//!   a trade is [`Outcome::Requested`] until an error makes it [`Outcome::Refused`].
//!   `AddPlayerCommodityItem` is not a receipt: it lists the terminal's stock again, after sells
//!   and with no trade at all too.
//! - **Commodity**: the request's own `resourceGUID`, the record id of the game data's
//!   commodity. Never a name from a line nearby, which can be another commodity's.
//! - **Units**: a buy counts centi-SCU, a sell whole SCU (rounded up by the game), and a sell of
//!   loose items (`transactionMode[Entities]`) counts items ([`Unit`]). Kept as whole numbers.
//! - **Place**: the last `RequestLocationInventory` place, only while it can still be true: a
//!   quantum arrival or another session clears it. A respawn does not: `Spawned!` is written at
//!   other moments too, so after waking elsewhere the place can be the old one. Often there is none; the shop's
//!   name is always there, but many stations share one (`SCShop_Admin_lt_base_g`).
//! - **Read again, kept once.** The tail can read the same file from its start again: a request
//!   already in the list is not added twice.
//! - **Amounts.** Off unless asked for ([`super::GameLog::set_trades`]). Trades are not
//!   [`super::LogEvent`]s: those go to paired devices and the bridge. They are in no view and no
//!   `Debug` text, and this fold keeps them in memory only, at most [`TRADES_CAP`]. The player,
//!   shop and kiosk ids of the lines are never kept. (The lines themselves reach a plugin that
//!   was granted the log's lines.)
//!
//! The Trade log plugin has a reader of its own: [`fold`] (the bytes of a log to rows), [`store`]
//! (the rows in a file), [`backfill`] (older logs) and [`ledger`] (what the rows add up to).

use super::between;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt;

pub mod backfill;
pub mod fold;
pub mod ledger;
pub mod store;

#[cfg(test)]
mod tests;

/// Trades kept (oldest dropped first).
pub const TRADES_CAP: usize = 500;
/// A refusal belongs to the oldest unanswered request of its side at most this long before it.
/// Seen: refusals after 0.8 to 1.1 s, requests of one side 4 s apart or more.
const REFUSAL_MS: i64 = 3_000;

const PROVIDER: &str = "<CEntityComponentCommodityUIProvider::";
const BUY: &str = "SendCommodityBuyRequest> ";
const SELL: &str = "SendCommoditySellRequest> ";
const RESPONSE: &str =
    "RmToken_CommodityTransactionResponse> Commodity Transaction Response Error ";
const PLACE: &str = "<RequestLocationInventory> ";
/// After one of these the last place is not where you are any more.
const MOVED: [&str; 4] = [
    "<Quantum Drive Arrived - ",
    "<Join PU> ",
    "<Update Shard Id> ",
    "Loading screen for ",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Buy,
    Sell,
}

/// What [`Trade::quantity`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Hundredths of an SCU.
    CentiScu,
    /// Loose items (a hand-mined gem): their size is not in the line.
    Item,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Outcome {
    /// Sent, and no error seen. The log has no line for success.
    Requested,
    /// The server's reason, as the log names it (`InvalidQuantityError`).
    Refused { reason: String },
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Trade {
    /// Increases by one per trade of this reader.
    pub seq: u64,
    /// The Game.log it is from: the time of that log's first stamped line, Unix ms. The same
    /// each time the log is read.
    pub run_ms: Option<i64>,
    /// Log time, Unix ms.
    pub t_ms: Option<i64>,
    pub side: Side,
    /// The commodity's record id (lower case), as `game-commodities` has it.
    pub commodity: String,
    pub quantity: u64,
    pub unit: Unit,
    /// A sell's `transactionMode`, as the log names it.
    pub mode: Option<String>,
    /// aUEC for all of it, before any auto-loading fee.
    pub total: u64,
    pub auto_load: bool,
    /// The shop's class name.
    pub shop: String,
    /// The place's name in the log (`Stanton2_Orison`), when it is known.
    pub place: Option<String>,
    pub outcome: Outcome,
}

/// No amount, commodity, shop or place.
impl fmt::Debug for Trade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Trade({}, {:?}, {:?})", self.seq, self.side, self.unit)
    }
}

impl Trade {
    /// The same request read again. Its place may differ (what was read before it).
    fn same(&self, o: &Trade) -> bool {
        self.t_ms.is_some()
            && (self.t_ms, self.side, self.quantity, self.total)
                == (o.t_ms, o.side, o.quantity, o.total)
            && self.commodity == o.commodity
            && self.shop == o.shop
    }
}

/// A request the server may still refuse; `seq` is `None` for one that did not parse, so that
/// its refusal is not put on another.
struct Open {
    side: Side,
    t_ms: i64,
    seq: Option<u64>,
}

/// The fold: feed it every line's body.
#[derive(Default)]
pub struct Trades {
    list: VecDeque<Trade>,
    open: VecDeque<Open>,
    seq: u64,
    place: Option<String>,
}

/// How many, nothing of them.
impl fmt::Debug for Trades {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Trades({})", self.list.len())
    }
}

/// The value of `key[...]`, the key as a whole word.
fn value<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    between(s, &format!(" {key}["), "]").map(str::trim)
}

/// A name of the game: letters, digits, `_` and `-` only.
fn name(s: &str, max: usize) -> Option<String> {
    ((1..=max).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
    .then(|| s.to_owned())
}

/// `1234.000000` -> the nearest whole number; above zero, and small enough to be exact.
fn amount(s: &str) -> Option<u64> {
    let digits = s.bytes().all(|c| c.is_ascii_digit() || c == b'.');
    let n = s.parse::<f64>().ok().filter(|_| digits)?.round();
    // In range, so the cast keeps the value.
    (1.0..=1e15).contains(&n).then_some(n as u64)
}

fn guid(s: &str) -> Option<String> {
    let ok = s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        });
    ok.then(|| s.to_ascii_lowercase())
}

impl Trades {
    /// One line without its time stamp; `run_ms`: see [`Trade::run_ms`]. Returns the trade the
    /// line asked for (also when it was in the list already) or refused.
    pub fn line(&mut self, body: &str, t_ms: Option<i64>, run_ms: Option<i64>) -> Option<&Trade> {
        let mut seq = None;
        if let Some(at) = body.find(PROVIDER) {
            let rest = &body[at + PROVIDER.len()..];
            if let Some(r) = rest.strip_prefix(BUY) {
                seq = self.request(Side::Buy, r, t_ms, run_ms);
            } else if let Some(r) = rest.strip_prefix(SELL) {
                seq = self.request(Side::Sell, r, t_ms, run_ms);
            } else if let Some(r) = rest.strip_prefix(RESPONSE) {
                seq = self.refusal(r, t_ms);
            }
        } else if let Some(at) = body.find(PLACE) {
            self.place = value(&body[at..], "Location").and_then(|p| name(p, 60));
        } else if MOVED.iter().any(|m| body.contains(m)) {
            self.place = None;
        }
        let seq = seq?;
        self.list.iter().rev().find(|t| t.seq == seq)
    }

    fn request(
        &mut self,
        side: Side,
        s: &str,
        t_ms: Option<i64>,
        run_ms: Option<i64>,
    ) -> Option<u64> {
        let seq = parse(side, s).map(|mut trade| {
            trade.t_ms = t_ms;
            if let Some(kept) = self.list.iter().find(|k| k.same(&trade)) {
                return kept.seq;
            }
            self.seq += 1;
            trade.seq = self.seq;
            trade.run_ms = run_ms;
            trade.place = self.place.clone();
            self.list.push_back(trade);
            while self.list.len() > TRADES_CAP {
                self.list.pop_front();
            }
            self.seq
        });
        if let Some(t_ms) = t_ms {
            self.drop_answered(t_ms);
            self.open.push_back(Open { side, t_ms, seq });
        }
        seq
    }

    /// Requests too old (or, after another log, too new) for a refusal at `now`.
    fn drop_answered(&mut self, now: i64) {
        self.open
            .retain(|o| (0..=REFUSAL_MS).contains(&(now - o.t_ms)));
    }

    fn refusal(&mut self, s: &str, t_ms: Option<i64>) -> Option<u64> {
        let side = match value(s, "type") {
            Some("Buying") => Side::Buy,
            Some("Selling") => Side::Sell,
            _ => return None,
        };
        let now = t_ms?;
        self.drop_answered(now);
        let at = self.open.iter().position(|o| o.side == side)?;
        let seq = self.open.remove(at)?.seq?;
        let reason = value(s, "result").and_then(|r| name(r, 60));
        let t = self.list.iter_mut().rev().find(|t| t.seq == seq)?;
        t.outcome = Outcome::Refused {
            reason: reason.unwrap_or_else(|| "unknown".into()),
        };
        Some(seq)
    }

    /// Another Game.log, or the same one from its start: the trades stay.
    pub fn new_log(&mut self) {
        self.place = None;
        self.open.clear();
    }

    /// Oldest first.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = &Trade> + ExactSizeIterator {
        self.list.iter()
    }
}

/// A request's fields. `None` when one is missing or not what it should be: a trade with a
/// guessed amount is worse than none.
fn parse(side: Side, s: &str) -> Option<Trade> {
    let count = value(s, "quantity")?;
    let mode = value(s, "transactionMode").and_then(|m| name(m, 40));
    let (total, quantity, unit) = match side {
        Side::Buy => {
            let centi = count.strip_suffix("cSCU")?.trim_end();
            (value(s, "price")?, amount(centi)?, Unit::CentiScu)
        }
        Side::Sell if mode.as_deref() == Some("Entities") => {
            (value(s, "amount")?, amount(count)?, Unit::Item)
        }
        Side::Sell => {
            let centi = amount(count)?.checked_mul(100)?;
            (value(s, "amount")?, centi, Unit::CentiScu)
        }
    };
    Some(Trade {
        seq: 0,
        run_ms: None,
        t_ms: None,
        side,
        commodity: guid(value(s, "resourceGUID")?)?,
        quantity,
        unit,
        mode,
        total: amount(total)?,
        auto_load: value(s, "autoLoading") == Some("1"),
        shop: name(value(s, "shopName")?, 80)?,
        place: None,
        outcome: Outcome::Requested,
    })
}
