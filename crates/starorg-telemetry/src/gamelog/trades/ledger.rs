//! What the rows of the trade log add up to (docs/plans/specs/trade-log.md, section 6): a pure
//! function, worked out again whenever it is asked for.
//!
//! Per channel and commodity, in time order, refused rows left out:
//!
//! - A sell in SCU is matched to the buys of its own game run at their average cost, then to
//!   older stock at its average. Its result is the matched share of its total minus that cost.
//! - **Older stock** is the buys of earlier runs, as one lot. It is matched until
//!   [`STALE_MS`] after its newest buy; then it leaves the position and its cost is **stale**.
//! - The rest of a sell is a **sale with no known purchase** (mined, looted, or bought before
//!   the log began), and so is a sell of loose items: their size is not in the log.
//!
//! Whole numbers only. A share is rounded down and the remainder stays with the other part, so
//! no aUEC is lost or made: bought = matched cost + held + stale, and sold = matched + no known
//! purchase.

use super::store::Row;
use super::{Side, Unit};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;

/// Older stock is matched at most this long after its newest buy (30 days).
pub const STALE_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// What a sell that was not refused came to.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SellResult {
    /// Hundredths of an SCU with a known purchase.
    pub matched_quantity: u64,
    /// aUEC they were bought for.
    pub cost: u64,
    /// The part of the total that is a sale with no known purchase.
    pub other_sales: u64,
    /// The estimated trading result; `None` when nothing was matched.
    pub result: Option<i64>,
}

/// aUEC but for the two counts.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Sums {
    /// Every row, the refused ones too.
    pub trades: u32,
    pub refused: u32,
    pub bought: u64,
    pub sold: u64,
    /// The estimated trading result.
    pub result: i64,
    /// Sales with no known purchase: in `sold`, not in `result`.
    pub other_sales: u64,
}

/// One game run: the rows of one Game.log.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Session {
    pub run_ms: i64,
    pub sums: Sums,
}

/// A commodity bought and not seen sold.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Held {
    pub commodity: String,
    /// Hundredths of an SCU, and what they were bought for.
    pub quantity: u64,
    pub cost: u64,
    /// The same of older stock that left the position.
    pub stale_quantity: u64,
    pub stale_cost: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Channel {
    pub channel: String,
    pub sums: Sums,
    pub held_cost: u64,
    pub stale_cost: u64,
    /// By commodity id; only those with something held or stale.
    pub held: Vec<Held>,
    /// Newest first.
    pub sessions: Vec<Session>,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Ledger {
    /// One for each row given, in the same order; `None` for a buy and a refused row.
    pub results: Vec<Option<SellResult>>,
    /// By name.
    pub channels: Vec<Channel>,
}

/// How many, nothing of them.
impl fmt::Debug for Ledger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ledger({})", self.results.len())
    }
}

/// `whole * part / of`, rounded down (`part <= of`).
fn share(whole: u64, part: u64, of: u64) -> u64 {
    if part == of {
        return whole;
    }
    // At most `whole`, so the cast keeps the value.
    (u128::from(whole) * u128::from(part) / u128::from(of)) as u64
}

#[derive(Default)]
struct Lot {
    quantity: u64,
    cost: u64,
    newest_ms: i64,
}

impl Lot {
    fn add(&mut self, o: Lot) {
        if o.quantity == 0 {
            return;
        }
        self.newest_ms = if self.quantity == 0 {
            o.newest_ms
        } else {
            self.newest_ms.max(o.newest_ms)
        };
        self.quantity += o.quantity;
        self.cost += o.cost;
    }

    /// Up to `want` of it, and its cost.
    fn take(&mut self, want: u64) -> (u64, u64) {
        let quantity = want.min(self.quantity);
        let cost = share(self.cost, quantity, self.quantity);
        self.quantity -= quantity;
        self.cost -= cost;
        (quantity, cost)
    }
}

/// One commodity of one channel.
#[derive(Default)]
struct Position {
    run_ms: Option<i64>,
    /// The buys of `run_ms`.
    own: Lot,
    older: Lot,
    stale: Lot,
}

impl Position {
    /// It is `now`, in the game run `run_ms` (`None`: in no run of the log).
    fn at(&mut self, now: i64, run_ms: Option<i64>) {
        if self.run_ms != run_ms {
            self.run_ms = run_ms;
            self.older.add(std::mem::take(&mut self.own));
        }
        if now.saturating_sub(self.older.newest_ms) > STALE_MS {
            self.stale.add(std::mem::take(&mut self.older));
        }
    }

    fn sell(&mut self, r: &Row) -> SellResult {
        let (own, own_cost) = self.own.take(r.quantity);
        let (older, older_cost) = self.older.take(r.quantity - own);
        let (matched, cost) = (own + older, own_cost + older_cost);
        let income = share(r.total, matched, r.quantity);
        SellResult {
            matched_quantity: matched,
            cost,
            other_sales: r.total - income,
            result: (matched > 0).then_some(income as i64 - cost as i64),
        }
    }
}

impl Sums {
    fn add(&mut self, r: &Row, sold: Option<&SellResult>) {
        self.trades += 1;
        if r.refused() {
            self.refused += 1;
        } else if let Some(s) = sold {
            self.sold += r.total;
            self.other_sales += s.other_sales;
            self.result += s.result.unwrap_or(0);
        } else {
            self.bought += r.total;
        }
    }
}

/// Works `rows` out, in any order; held stock is looked at as of `now_ms` (wall time, Unix ms).
/// Quantities and totals must be ones [`super::store::TradeStore::rows`] gives.
pub fn ledger(rows: &[Row], now_ms: i64) -> Ledger {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    // A buy and a sell in one millisecond: what is sold was bought.
    order.sort_by_key(|&i| (rows[i].t_ms, rows[i].side == Side::Sell));

    let mut results = vec![None; rows.len()];
    let mut positions: BTreeMap<(&str, &str), Position> = BTreeMap::new();
    let mut runs: BTreeMap<&str, BTreeMap<i64, Sums>> = BTreeMap::new();
    let mut totals: BTreeMap<&str, Sums> = BTreeMap::new();
    for i in order {
        let r = &rows[i];
        if !r.refused() {
            results[i] = match (r.side, r.unit) {
                (Side::Sell, Unit::Item) => Some(SellResult {
                    matched_quantity: 0,
                    cost: 0,
                    other_sales: r.total,
                    result: None,
                }),
                (side, _) => {
                    let p = positions.entry((&r.channel, &r.commodity)).or_default();
                    p.at(r.t_ms, Some(r.run_ms));
                    if side == Side::Sell {
                        Some(p.sell(r))
                    } else {
                        p.own.add(Lot {
                            quantity: r.quantity,
                            cost: r.total,
                            newest_ms: r.t_ms,
                        });
                        None
                    }
                }
            };
        }
        let sold = results[i].as_ref();
        totals.entry(&r.channel).or_default().add(r, sold);
        let run = runs.entry(&r.channel).or_default().entry(r.run_ms);
        run.or_default().add(r, sold);
    }

    let mut channels: Vec<Channel> = totals
        .into_iter()
        .map(|(name, sums)| Channel {
            channel: name.to_owned(),
            sums,
            held_cost: 0,
            stale_cost: 0,
            held: Vec::new(),
            sessions: runs
                .remove(name)
                .into_iter()
                .flatten()
                .rev()
                .map(|(run_ms, sums)| Session { run_ms, sums })
                .collect(),
        })
        .collect();
    for ((channel, commodity), mut p) in positions {
        p.at(now_ms, None);
        if p.older.quantity + p.stale.quantity == 0 {
            continue;
        }
        if let Some(c) = channels.iter_mut().find(|c| c.channel == channel) {
            c.held_cost += p.older.cost;
            c.stale_cost += p.stale.cost;
            c.held.push(Held {
                commodity: commodity.to_owned(),
                quantity: p.older.quantity,
                cost: p.older.cost,
                stale_quantity: p.stale.quantity,
                stale_cost: p.stale.cost,
            });
        }
    }
    Ledger { results, channels }
}

#[cfg(test)]
mod tests;
