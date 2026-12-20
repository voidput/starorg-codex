//! Wallet changes and contract payouts (experimental, "Missions"; docs/plans/specs/
//! sc-telemetry-port.md, step M7): a port of sc-telemetry's `MissionsState.on_balance`,
//! `downsample` and the session wallet block (9d74f91). **Memory only** (decision 15): nothing
//! here is written to a file; a second switch for kept sums is not built.
//!
//! - **The balance itself never leaves this module.** [`Wallet`] keeps the last sample only to
//!   work out the next change; its `Debug` hides it, and no view, file, log line, Activity
//!   line or diagnostic carries it. Only changes (income, spent, net) and payouts go out.
//! - **Samples** come from live frames (`actor.state.uec_balance`, [`balance_of`]). A balance of
//!   0 or less is an unset field, never a sample. The first sample is only a baseline. A pause
//!   in the samples loses nothing: the next one carries the whole change.
//! - **Sums per session** (one server connection, as the missions session): income, spent,
//!   net and a net series ([`SERIES_RAW_CAP`] changes kept, at most [`SERIES_POINTS`] served by
//!   [`downsample`]). A new session starts the sums at 0; the last sample stays the baseline.
//!   `partial` says the sums miss part of the session (no sample yet, or the first one came
//!   more than [`PARTIAL_LATE_MS`] after the session began, e.g. the reader started late).
//! - **Payouts**: a rise from [`PAYOUT_BEFORE_MS`] before to [`PAYOUT_AFTER_MS`] after a
//!   completed run's end is that run's payout: the latest such run of your own (never one
//!   someone else shared), each run once. When the latest one is already paid, the rise is
//!   plain income (it is not handed down to an older unpaid run). A rise that came before
//!   the run's end line was read waits up to [`PENDING_MS`] for it (Game.log is read every
//!   half second, frames come faster).
//! - Run end times are log times and samples wall times, both Unix ms.

use super::{MissionResult, MissionRun};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// A rise this long before a completed run's end can be its payout.
pub const PAYOUT_BEFORE_MS: i64 = 5_000;
/// A rise up to this long after a completed run's end can be its payout.
pub const PAYOUT_AFTER_MS: i64 = 120_000;
/// Net changes remembered per session (the first point always stays).
pub const SERIES_RAW_CAP: usize = 4000;
/// Points served: the first, the last, and each bucket's lowest and highest.
pub const SERIES_POINTS: usize = 120;
/// Changes this close together are one step of the series.
pub const BURST_MS: i64 = 2_000;
/// The first sample this long after the session began: the sums are partial.
pub const PARTIAL_LATE_MS: i64 = 180_000;
/// A rise with no completed run yet waits this long for a late end line.
pub const PENDING_MS: i64 = 30_000;
/// Rises waiting for an end line, at most.
const PENDING_CAP: usize = 8;
/// While a sample came this recently, the series is drawn on to now.
pub const SAMPLE_FRESH_MS: i64 = 60_000;

/// `actor.state.uec_balance` of a frame (a 64-bit integer, a string in proto3 JSON) as a
/// number; `None` when absent or not a number. Hand it straight to the fold: never keep it.
pub fn balance_of(frame: &serde_json::Value) -> Option<i64> {
    let v = frame.get("actor")?.get("state")?.get("uec_balance")?;
    match v {
        serde_json::Value::String(s) => s.trim().parse().ok(),
        serde_json::Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

/// Thin `[t, v]` points to at most `limit`: the first, the last, and each bucket's lowest and
/// highest (in time order).
pub fn downsample(points: &[[i64; 2]], limit: usize) -> Vec<[i64; 2]> {
    if points.len() <= limit || points.len() < 3 {
        return points.to_vec();
    }
    let inner = &points[1..points.len() - 1];
    let buckets = (limit.saturating_sub(2) / 2).max(1);
    let size = inner.len() as f64 / buckets as f64;
    let mut out = vec![points[0]];
    for b in 0..buckets {
        let lo_i = (b as f64 * size) as usize;
        let hi_i = (((b + 1) as f64 * size) as usize).min(inner.len());
        if lo_i >= hi_i {
            continue;
        }
        let chunk = &inner[lo_i..hi_i];
        // The first lowest and the first highest, as Python's min / max pick them.
        let mut lo = 0;
        let mut hi = 0;
        for (i, p) in chunk.iter().enumerate() {
            if p[1] < chunk[lo][1] {
                lo = i;
            }
            if p[1] > chunk[hi][1] {
                hi = i;
            }
        }
        out.push(chunk[lo.min(hi)]);
        if lo != hi {
            out.push(chunk[lo.max(hi)]);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// The wallet of the current session as the view shows it: changes only, never the balance.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MissionWallet {
    /// Income minus spent (`None`: no sample in this session yet).
    pub net: Option<i64>,
    pub income: Option<i64>,
    pub spent: Option<i64>,
    /// The sums miss part of the session (no sample yet, or the first one came late).
    pub partial: bool,
    /// `[Unix ms, net]`, at most [`SERIES_POINTS`]; starts at 0.
    pub series: Vec<[i64; 2]>,
    /// Payouts of the runs that ended in this session (`None`: none measured).
    pub mission_income: Option<i64>,
    /// Payout per run key, for the runs of the view's `recent` list that have one.
    pub payouts: BTreeMap<String, i64>,
}

/// Wallet sums of one session. Memory only.
#[derive(Clone, Default)]
pub struct Wallet {
    /// The last sample (wall ms, balance): the baseline of the next change. Never served.
    last: Option<(i64, i64)>,
    first_ms: Option<i64>,
    income: i64,
    spent: i64,
    series: Vec<[i64; 2]>,
}

impl std::fmt::Debug for Wallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The balance is never printed, not even by a debug dump of the fold.
        f.debug_struct("Wallet")
            .field("sampled", &self.last.is_some())
            .field("first_ms", &self.first_ms)
            .field("income", &self.income)
            .field("spent", &self.spent)
            .field("series", &self.series.len())
            .finish()
    }
}

impl Wallet {
    /// A wallet sample at `now_ms` (wall clock). The change since the last sample, if any:
    /// `None` for the first one, no change, or a balance of 0 or less (an unset field).
    pub fn sample(&mut self, balance: i64, now_ms: i64) -> Option<i64> {
        if balance <= 0 {
            return None;
        }
        let prev = self.last.replace((now_ms, balance));
        // The first sample of this session (with or without a baseline from before it).
        self.first_ms.get_or_insert(now_ms);
        let (prev_ms, prev_bal) = prev?;
        // Saturating: an absurd balance in a frame never panics or wraps the sums.
        let delta = balance.saturating_sub(prev_bal);
        if delta == 0 {
            return None;
        }
        if delta < 0 {
            self.spent = self.spent.saturating_add(delta.saturating_neg());
        } else {
            self.income = self.income.saturating_add(delta);
        }
        let net = self.income.saturating_sub(self.spent);
        if self.series.is_empty() {
            self.series.push([prev_ms, net.saturating_sub(delta)]);
        }
        let many = self.series.len() > 1;
        match self.series.last_mut() {
            Some(p) if many && now_ms - p[0] <= BURST_MS => p[1] = net,
            _ => self.series.push([now_ms, net]),
        }
        if self.series.len() > SERIES_RAW_CAP + 1 {
            let extra = self.series.len() - SERIES_RAW_CAP - 1;
            self.series.drain(1..1 + extra);
        }
        Some(delta)
    }

    /// A new session: the sums start at 0, the last sample stays the baseline.
    pub fn new_session(&mut self) {
        let last = self.last.take();
        *self = Self {
            last,
            ..Self::default()
        };
    }

    /// A new Game.log (a new game launch): no baseline either.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// When the latest sample came (wall ms), if any.
    pub fn last_sample_ms(&self) -> Option<i64> {
        self.last.map(|(t, _)| t)
    }

    /// The view at `now_ms` (`None`: the series is not drawn on to now). `session_start_ms`:
    /// when the session began.
    pub fn view(&self, session_start_ms: Option<i64>, now_ms: Option<i64>) -> MissionWallet {
        let sampled = self.first_ms.is_some();
        let mut series = downsample(&self.series, SERIES_POINTS);
        if let (Some(now), Some(last), Some(&[t, v])) =
            (now_ms, self.last_sample_ms(), series.last())
            && now > t
            && now - last <= SAMPLE_FRESH_MS
        {
            series.push([now, v]);
        }
        let late = match (self.first_ms, session_start_ms) {
            (Some(f), Some(s)) => f - s > PARTIAL_LATE_MS,
            _ => false,
        };
        MissionWallet {
            net: sampled.then_some(self.income.saturating_sub(self.spent)),
            income: sampled.then_some(self.income),
            spent: sampled.then_some(self.spent),
            partial: !sampled || late,
            series,
            mission_income: None,
            payouts: BTreeMap::new(),
        }
    }
}

/// Payouts credited to runs, by run key. Memory only.
#[derive(Debug, Clone, Default)]
pub struct Payouts {
    paid: HashMap<String, i64>,
    /// Rises with no completed run in their window yet: (wall ms, amount), oldest first.
    pending: Vec<(i64, i64)>,
}

fn is_own_complete(r: &MissionRun) -> bool {
    r.result == MissionResult::Complete && !r.shared && r.ended_ms.is_some()
}

fn in_window(end: i64, t: i64) -> bool {
    end - PAYOUT_BEFORE_MS <= t && t <= end + PAYOUT_AFTER_MS
}

impl Payouts {
    /// A rise of `delta` at `now_ms`: credited to the latest own completed run whose window
    /// holds it, unless that run is already paid. The amount credited, if any.
    pub fn rise(&mut self, runs: &[MissionRun], now_ms: i64, delta: i64) -> Option<i64> {
        self.expire(now_ms);
        let best = runs
            .iter()
            .filter(|r| is_own_complete(r) && r.ended_ms.is_some_and(|e| in_window(e, now_ms)))
            .max_by_key(|r| r.ended_ms);
        match best {
            Some(r) if self.paid.contains_key(&r.key) => None,
            Some(r) => {
                self.paid.insert(r.key.clone(), delta);
                Some(delta)
            }
            None => {
                self.pending.push((now_ms, delta));
                if self.pending.len() > PENDING_CAP {
                    self.pending.remove(0);
                }
                None
            }
        }
    }

    /// Rises that waited longer than [`PENDING_MS`] at `now_ms` (wall clock) stay plain income.
    pub fn expire(&mut self, now_ms: i64) {
        self.pending.retain(|(t, _)| now_ms - *t <= PENDING_MS);
    }

    /// A run just ended: an own completed one takes the earliest waiting rise in its window
    /// (its end line was read after the rise came). The amount credited, if any.
    pub fn ended(&mut self, run: &MissionRun) -> Option<i64> {
        if !is_own_complete(run) || self.paid.contains_key(&run.key) {
            return None;
        }
        let end = run.ended_ms?;
        let i = self.pending.iter().position(|(t, _)| in_window(end, *t))?;
        let (_, amount) = self.pending.remove(i);
        self.paid.insert(run.key.clone(), amount);
        Some(amount)
    }

    /// The payout of run `key`, if one was measured.
    pub fn of(&self, key: &str) -> Option<i64> {
        self.paid.get(key).copied()
    }

    /// Every payout measured, by run key.
    pub fn all(&self) -> BTreeMap<String, i64> {
        self.paid.iter().map(|(k, v)| (k.clone(), *v)).collect()
    }

    /// Keep only the payouts of runs still held.
    pub fn retain_runs(&mut self, runs: &[MissionRun]) {
        if self.paid.is_empty() {
            return;
        }
        let keys: std::collections::HashSet<&str> = runs.iter().map(|r| r.key.as_str()).collect();
        self.paid.retain(|k, _| keys.contains(k.as_str()));
    }

    /// Payouts of the runs that ended at or after `start_ms` (all with `None`), summed.
    pub fn since(&self, runs: &[MissionRun], start_ms: Option<i64>) -> Option<i64> {
        let mut sum = None;
        for r in runs {
            if start_ms.is_some_and(|s| r.ended_ms.is_none_or(|e| e < s)) {
                continue;
            }
            if let Some(a) = self.of(&r.key) {
                let s = sum.get_or_insert(0i64);
                *s = s.saturating_add(a);
            }
        }
        sum
    }
}

#[cfg(test)]
mod tests;
