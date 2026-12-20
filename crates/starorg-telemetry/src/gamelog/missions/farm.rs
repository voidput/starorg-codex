//! Farming (experimental, "Missions"; docs/plans/specs/telemetry-xeon-port.md, package B): the
//! contracts you run again and again, the farm session's earnings, and the "contract is back"
//! tracker. Ported from the OpenXeonEdge missions plugin (`sc-missions/parse.py`: `farm_rows`,
//! `ready_alerts`, the quiet rule of `build_payload`) and sc-telemetry's `_earnings`
//! (`sctelemetry/missions.py`), same owner; written fresh. Pure: no file, no clock, no network.
//!
//! - **Farm session**: your own runs (never one someone else shared), newest first; a run
//!   joins while the idle gap from its end to the next newer run's accept (to now for the
//!   newest; to the newer run's end when it has no accept time) is at most
//!   [`SESSION_GAP_MS`]. An open contract of yours keeps the newest gap open.
//! - **Value of a run**: not complete is 0; complete is its measured payout, else the
//!   contract's median payout ([`FarmSession::estimated`]), else unknown
//!   ([`FarmSession::partial`]). Payouts are memory only ([`super::wallet::Payouts`]).
//! - **Farm rows**: a contract completed at least [`FARM_MIN_RUNS`] times since the farm
//!   session's start (the last [`FARM_WINDOW_MS`] without a session), that is open again or on
//!   cooldown. Most runs first, then title; at most [`FARM_ROWS`].
//! - **Quiet** (OXE `build_payload`): not on a Persistent Universe server, or no contract
//!   touched on this visit and none open. The UI hides the farm and the cooldowns then, and no
//!   ready alert fires.
//! - **Ready tracker** ([`ReadyTracker`]): each stage of each cooldown of a farm row is
//!   reported once, and only when certain (`up`, or `maybe` with no latest time). The first
//!   check only stores what it sees, so nothing replays.

use super::cooldowns::MissionCooldown;
/// The stage of a cooldown (defined beside [`super::cooldowns::ready_stage`]).
pub use super::cooldowns::{ReadyStage, ready_stage};
use super::{ActiveMission, MissionPlace, MissionResult, MissionRun};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// The same contract completed this often since the farm session's start: farmed (OXE
/// `sc-missions/parse.py` `FARM_MIN_RUNS`).
pub const FARM_MIN_RUNS: u32 = 2;
/// Farm rows at most (OXE `MAX_FARM`).
pub const FARM_ROWS: usize = 4;
/// Idle longer than this between two runs: a new farm session (sc-telemetry
/// `SESSION_GAP_S`).
pub const SESSION_GAP_MS: i64 = 30 * 60_000;
/// aUEC per hour needs a farm session at least this long (sc-telemetry `RATE_MIN_SPAN_S`).
pub const RATE_MIN_SPAN_MS: i64 = 15 * 60_000;
/// Without a farm session, runs this recent count for the rows (OXE `FARM_WINDOW_S`).
pub const FARM_WINDOW_MS: i64 = 3 * 3600 * 1000;
/// Runs listed per farm row, newest first.
pub const LAST_RUNS: usize = 5;
/// Contracts the ready tracker remembers at most (past it, only the current rows stay).
const SEEN_CAP: usize = 256;

/// One completed run of a farm row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FarmRun {
    pub ended_ms: i64,
    pub dur_s: Option<f64>,
    /// Its measured payout (memory only); `None` when none was seen.
    pub auec: Option<i64>,
}

/// One farmed contract.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FarmRow {
    /// The open contract's key, else its last run's ([`super::key_of`]).
    pub key: String,
    /// The contract's debug name.
    pub contract: String,
    pub title: String,
    /// Completed, your own, since the farm session's start.
    pub runs: u32,
    /// The median of the payouts measured for it this app run (memory only).
    pub typical_auec: Option<i64>,
    /// How many payouts that median comes from.
    pub typical_samples: u32,
    /// Open again now: since its accept.
    pub running_since_ms: Option<i64>,
    /// On cooldown (not open): its last end and the cooldown's bounds.
    pub last_end_ms: Option<i64>,
    pub earliest_ms: Option<i64>,
    pub latest_ms: Option<i64>,
    /// Newest first, at most [`LAST_RUNS`].
    pub last_runs: Vec<FarmRun>,
}

/// The chain of runs with short idle gaps that ends now (or at the newest run).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FarmSession {
    /// The smallest accept (or end) time in the chain.
    pub start_ms: i64,
    /// Runs in the chain (any result).
    pub runs: u32,
    /// The known values summed; `None` while no completed run has a value.
    pub earned: Option<i64>,
    /// Some completed run has no value at all.
    pub partial: bool,
    /// Some value is the contract's median, not a measured payout.
    pub estimated: bool,
    /// aUEC per hour; `None` under [`RATE_MIN_SPAN_MS`] or without `earned`.
    pub rate_h: Option<i64>,
}

/// `MissionCooldowns.farm`: the farm session, the farm rows and whether the page stays quiet.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MissionFarm {
    pub session: Option<FarmSession>,
    pub rows: Vec<FarmRow>,
    /// Not on a Persistent Universe server, or nothing touched on this visit and nothing open.
    pub quiet: bool,
}

/// The median of `v` (the mean of the two middle values for an even count), rounded.
fn median(v: &mut [i64]) -> Option<i64> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        ((v[n / 2 - 1] as f64 + v[n / 2] as f64) / 2.0).round() as i64
    })
}

/// The farm at `now_ms` (wall clock). `runs`: the finished runs (any order; the history
/// file's and the fold's, one per key), `active`: the open contracts, `cooldowns`: the
/// cooldown rows ([`super::cooldowns::view`]), `payouts`: measured payouts by run key,
/// `place` and `visit_touched`: the fold's.
pub fn farm(
    runs: &[MissionRun],
    active: &[ActiveMission],
    cooldowns: &[MissionCooldown],
    payouts: &BTreeMap<String, i64>,
    place: MissionPlace,
    visit_touched: u32,
    now_ms: i64,
) -> MissionFarm {
    let quiet = place != MissionPlace::Pu || (visit_touched == 0 && active.is_empty());
    let mut own: Vec<&MissionRun> = runs
        .iter()
        .filter(|r| !r.shared && r.ended_ms.is_some())
        .collect();
    own.sort_by_key(|r| r.ended_ms);

    // The median payout per contract (measured this app run).
    let mut paid: HashMap<&str, Vec<i64>> = HashMap::new();
    for r in &own {
        if let (Some(c), Some(a)) = (r.contract.as_deref(), payouts.get(&r.key)) {
            paid.entry(c).or_default().push(*a);
        }
    }
    let typical: HashMap<&str, (i64, u32)> = paid
        .into_iter()
        .filter_map(|(c, mut v)| Some((c, (median(&mut v)?, v.len() as u32))))
        .collect();

    let session = session(&own, active, payouts, &typical, now_ms);
    let since = session
        .as_ref()
        .map_or(now_ms - FARM_WINDOW_MS, |s| s.start_ms);

    // Completed own runs per contract since `since`, newest first.
    let mut done: BTreeMap<&str, Vec<&MissionRun>> = BTreeMap::new();
    for r in own.iter().rev() {
        if r.result == MissionResult::Complete
            && r.ended_ms.is_some_and(|e| e >= since)
            && let Some(c) = r.contract.as_deref()
        {
            done.entry(c).or_default().push(r);
        }
    }
    let mut rows: Vec<FarmRow> = done
        .into_iter()
        .filter(|(_, rs)| rs.len() as u32 >= FARM_MIN_RUNS)
        .filter_map(|(c, rs)| {
            let run = active
                .iter()
                .find(|m| !m.shared && m.contract.as_deref() == Some(c));
            let wait = cooldowns.iter().find(|w| w.contract == c);
            let (key, title) = match (run, wait) {
                (Some(m), _) => (m.key.clone(), m.title.clone()),
                (None, Some(w)) => (w.key.clone(), w.title.clone()),
                (None, None) => return None,
            };
            let wait = wait.filter(|_| run.is_none());
            let (typical_auec, typical_samples) =
                typical.get(c).map_or((None, 0), |(m, n)| (Some(*m), *n));
            Some(FarmRow {
                key,
                contract: c.to_owned(),
                title,
                runs: rs.len() as u32,
                typical_auec,
                typical_samples,
                running_since_ms: run.and_then(|m| m.accepted_ms),
                last_end_ms: wait.map(|w| w.last_end_ms),
                earliest_ms: wait.and_then(|w| w.earliest_ms),
                latest_ms: wait.and_then(|w| w.latest_ms),
                last_runs: rs
                    .iter()
                    .take(LAST_RUNS)
                    .filter_map(|r| {
                        Some(FarmRun {
                            ended_ms: r.ended_ms?,
                            dur_s: r.dur_s,
                            auec: payouts.get(&r.key).copied(),
                        })
                    })
                    .collect(),
            })
        })
        .collect();
    rows.sort_by(|a, b| b.runs.cmp(&a.runs).then_with(|| a.title.cmp(&b.title)));
    rows.truncate(FARM_ROWS);
    MissionFarm {
        session,
        rows,
        quiet,
    }
}

/// The farm session: `own` in end order (own runs with an end time only).
fn session(
    own: &[&MissionRun],
    active: &[ActiveMission],
    payouts: &BTreeMap<String, i64>,
    typical: &HashMap<&str, (i64, u32)>,
    now_ms: i64,
) -> Option<FarmSession> {
    let open = active.iter().any(|m| !m.shared);
    let mut chain: Vec<&MissionRun> = Vec::new();
    for r in own.iter().rev() {
        let end = r.ended_ms?;
        let reference = match chain.last() {
            None => now_ms,
            Some(n) => n.accepted_ms.or(n.ended_ms).unwrap_or(now_ms),
        };
        if reference - end > SESSION_GAP_MS && !(chain.is_empty() && open) {
            break;
        }
        chain.push(r);
    }
    let newest_end = chain.first()?.ended_ms?;
    let start = chain
        .iter()
        .filter_map(|r| r.accepted_ms.or(r.ended_ms))
        .min()?;
    let (mut earned, mut partial, mut estimated) = (None::<i64>, false, false);
    for r in &chain {
        if r.result != MissionResult::Complete {
            continue;
        }
        let value = match payouts.get(&r.key) {
            Some(a) => Some(*a),
            None => {
                let t = r
                    .contract
                    .as_deref()
                    .and_then(|c| typical.get(c))
                    .map(|(m, _)| *m);
                estimated |= t.is_some();
                t
            }
        };
        match value {
            Some(v) => earned = Some(earned.unwrap_or(0).saturating_add(v)),
            None => partial = true,
        }
    }
    let span = newest_end - start;
    let rate_h = earned
        .filter(|_| span >= RATE_MIN_SPAN_MS)
        .map(|e| (e as f64 * 3_600_000.0 / span as f64).round() as i64);
    Some(FarmSession {
        start_ms: start,
        runs: chain.len() as u32,
        earned,
        partial,
        estimated,
        rate_h,
    })
}

/// One "contract is back" report: a farm row whose cooldown just reached a certain stage.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadyReport {
    /// The contract's debug name (the host names it by game data's title, else this; never
    /// the toast's title, which can name a player).
    pub contract: String,
    pub stage: ReadyStage,
}

/// Remembers, per farmed contract, the `(last end, stage)` pair last seen (OXE
/// `ready_alerts`), so each stage of each cooldown is reported once. Memory only.
#[derive(Debug, Default)]
pub struct ReadyTracker {
    seen: HashMap<String, (Option<i64>, Option<ReadyStage>)>,
    seeded: bool,
    /// What the stored pairs were built from: `(log, inputs)` of [`Self::settle`].
    epoch: Option<(u64, u64)>,
}

impl ReadyTracker {
    /// Before a check. `log` names the Game.log read (a rotation moves it), `inputs` the
    /// cooldown timers the rows were built with (new timers move it). While `settling` (a
    /// long log still caught up, backups still read into the run history) or when either
    /// moved, the tracker forgets, so the first settled check after only stores: a row that
    /// shows up or changes its times then is not reported as just back. True when a check
    /// may run now.
    pub fn settle(&mut self, log: u64, inputs: u64, settling: bool) -> bool {
        if settling || self.epoch != Some((log, inputs)) {
            self.reset();
            self.epoch = Some((log, inputs));
        }
        !settling
    }

    /// The farm rows that just came back at `now_ms` (wall clock). Only a certain stage is
    /// reported (`up`, or `maybe` when no latest time is known); the first check (after
    /// [`Self::new`](Default::default) or [`Self::reset`]) only stores the pairs; nothing is
    /// reported while the farm is quiet (and nothing is stored then either).
    pub fn check(&mut self, farm: &MissionFarm, now_ms: i64) -> Vec<ReadyReport> {
        if farm.quiet {
            return Vec::new();
        }
        let first = !self.seeded;
        self.seeded = true;
        let mut out = Vec::new();
        for row in &farm.rows {
            let stage = if row.running_since_ms.is_some() {
                None
            } else {
                ready_stage(row.earliest_ms, row.latest_ms, now_ms)
            };
            let mark = (row.last_end_ms, stage);
            let certain = match stage {
                Some(ReadyStage::Up) => true,
                Some(ReadyStage::Maybe) => row.latest_ms.is_none(),
                None => false,
            };
            let changed = self.seen.get(&row.contract) != Some(&mark);
            if certain
                && changed
                && !first
                && let Some(stage) = stage
            {
                out.push(ReadyReport {
                    contract: row.contract.clone(),
                    stage,
                });
            }
            self.seen.insert(row.contract.clone(), mark);
        }
        if self.seen.len() > SEEN_CAP {
            self.seen
                .retain(|c, _| farm.rows.iter().any(|r| &r.contract == c));
        }
        out
    }

    /// A new Game.log or reader: the next check only stores again.
    pub fn reset(&mut self) {
        self.seen.clear();
        self.seeded = false;
    }
}

#[cfg(test)]
mod tests;
