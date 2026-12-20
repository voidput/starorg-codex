//! Live cooldown timers (experimental, "Missions"; docs/plans/specs/sc-telemetry-port.md, step
//! M5): when a contract you finished comes back on the board, from your last own run of it. A
//! port of sc-telemetry's `missions.load_cooldowns` / `MissionsState._cooldowns` (9d74f91).
//! Pure: no file, no clock, no network; the host hands in the runs, the open contracts, the
//! game data's contracts and the user's overrides.
//!
//! - **One row per contract**, from its last own run (a contract someone else shared gives you
//!   no cooldown). Hidden while the contract runs again, and for good after a once-only
//!   contract was completed. A row stays [`SHOW_MS`] past its latest time; at most [`CAP`].
//! - **Basis** ([`CooldownBasis`]), in this order:
//!   - `gamedata`: the contract's personal cooldown plus its respawn time, each with its
//!     variation, from the streamed channel's game data (in process). Earliest
//!     `max(0, cooldown - var) + max(0, respawn - var)`, latest `cooldown + var + respawn + var`.
//!   - `config`: the packaged file ([`PACKAGED_JSON`], two contracts) or the user's
//!     `[mission_cooldowns]` in `config.toml` ([`CONFIG_TABLE`]).
//!   - `observed`: no timer known, but at least [`OBSERVED_MIN_SAMPLES`] gaps from one of your
//!     runs' end to your next accept of the same contract: the shortest one. Earliest only.
//!   - `none`: nothing known.
//! - **Layers** ([`CooldownTable::build`]): packaged, then game data (a packaged shortest gap
//!   seen in play raises game data's earliest, never past its latest), then the user's
//!   entries, which win outright for the two bounds.
//! - **The latest time is the firm bound; the earliest is an estimate** (decision 15): the two
//!   sources disagree on whether a contract can come back before its base time, so a row
//!   never says "available" from the earliest time alone.
//! - **Abandoned runs** use the contract's abandon cooldown. Game data has none yet (step M1),
//!   so an abandoned run's row is `observed` (enough samples) or `none`, never the completed
//!   run's timer.
//! - **No time limits** either (step M1): nothing here uses one.

use super::{ActiveMission, MissionResult, MissionRun};
use serde::Serialize;
use starorg_core::model::Contract;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The packaged overrides: contracts whose timer game data lacks or gets wrong.
pub const PACKAGED_JSON: &str = include_str!("../../../data/mission_cooldowns.default.json");
/// The `config.toml` table of the user's overrides: `Name = { cooldown_min = 6, latest_min = 17 }`.
pub const CONFIG_TABLE: &str = "mission_cooldowns";
/// End-to-next-accept gaps needed before an `observed` time is offered.
pub const OBSERVED_MIN_SAMPLES: usize = 3;
/// A row stays this long after its latest time (or its earliest, or the end).
pub const SHOW_MS: i64 = 3 * 3600 * 1000;
/// Rows at most.
pub const CAP: usize = 8;
/// Longest contract name an override may have (characters).
const NAME_MAX: usize = 120;
/// Overrides read from one source at most.
const OVERRIDES_MAX: usize = 1000;

/// Where a cooldown's times come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CooldownBasis {
    /// The contract's personal cooldown and respawn time in game data.
    Gamedata,
    /// The packaged file or the user's `[mission_cooldowns]` in `config.toml`.
    Config,
    /// The shortest gap seen between your runs of it (at least three).
    Observed,
    /// Nothing known: no time is shown.
    #[default]
    None,
}

/// A contract's timer, minutes from its end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Timer {
    pub basis: CooldownBasis,
    /// The earliest it can be back: an estimate.
    pub earliest_min: f64,
    /// The latest it is back: the firm bound (`None`: the earliest is all that is known).
    pub latest_min: Option<f64>,
    /// After an abandon (game data has none yet: step M1).
    pub abandon_min: Option<f64>,
    pub abandon_latest_min: Option<f64>,
    /// Offered once: never back after it was completed.
    pub once_only: bool,
}

/// One packaged or user entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Override {
    pub earliest_min: f64,
    pub latest_min: Option<f64>,
}

/// Overrides by contract debug name.
pub type Overrides = BTreeMap<String, Override>;

fn minutes(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().filter(|m| m.is_finite() && *m >= 0.0)
}

/// `{"contracts": {Name: {"cooldown_min", "latest_min"?}}}` (the packaged file), or the
/// `Name -> entry` table itself (`[mission_cooldowns]` in `config.toml`). Entries without a
/// usable `cooldown_min` are skipped; a `latest_min` below it is raised to it.
pub fn overrides_from_json(v: &serde_json::Value) -> Overrides {
    let table = v
        .get("contracts")
        .and_then(serde_json::Value::as_object)
        .or_else(|| v.as_object());
    let Some(table) = table else {
        return Overrides::new();
    };
    table
        .iter()
        .filter(|(k, _)| !k.is_empty() && !k.starts_with('_') && k.chars().count() <= NAME_MAX)
        .filter_map(|(k, e)| {
            let earliest = minutes(e.get("cooldown_min")?)?;
            let latest = e
                .get("latest_min")
                .and_then(minutes)
                .map(|l| l.max(earliest));
            Some((
                k.clone(),
                Override {
                    earliest_min: earliest,
                    latest_min: latest,
                },
            ))
        })
        .take(OVERRIDES_MAX)
        .collect()
}

/// The packaged overrides ([`PACKAGED_JSON`]).
pub fn packaged() -> Overrides {
    serde_json::from_str(PACKAGED_JSON)
        .map(|v| overrides_from_json(&v))
        .unwrap_or_default()
}

/// Timers from game data's contracts, by debug name (the first of a name wins, names compared
/// without case). Only contracts with a cooldown, a respawn time or once-only.
pub fn gamedata_timers(contracts: &[Contract]) -> BTreeMap<String, Timer> {
    let pos = |x: f64| if x.is_finite() && x > 0.0 { x } else { 0.0 };
    let mut seen = HashSet::new();
    let mut out = BTreeMap::new();
    for c in contracts {
        if c.debug_name.is_empty() || !seen.insert(c.debug_name.to_ascii_lowercase()) {
            continue;
        }
        let (pc, pv) = c
            .cooldown
            .map_or((0.0, 0.0), |w| (pos(w.minutes), pos(w.variation)));
        let (rt, rv) = c
            .respawn
            .map_or((0.0, 0.0), |w| (pos(w.minutes), pos(w.variation)));
        let latest = pc + pv + rt + rv;
        if latest <= 0.0 && !c.once_only {
            continue;
        }
        out.insert(
            c.debug_name.clone(),
            Timer {
                basis: CooldownBasis::Gamedata,
                earliest_min: (pc - pv).max(0.0) + (rt - rv).max(0.0),
                latest_min: Some(latest),
                // Step M1 adds the abandon cooldown to the model.
                abandon_min: None,
                abandon_latest_min: None,
                once_only: c.once_only,
            },
        );
    }
    out
}

/// Every contract's timer after the three layers, looked up without case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CooldownTable {
    timers: HashMap<String, Timer>,
    /// Timers that came from game data (after the layers).
    pub gamedata: usize,
    /// Timers from the packaged file or the user's entries.
    pub config: usize,
}

impl CooldownTable {
    /// Packaged entries, then game data's (a packaged earliest raises game data's, never past
    /// its latest), then the user's (they win for both bounds; game data's once-only and
    /// abandon times stay).
    pub fn build(
        packaged: &Overrides,
        gamedata: &BTreeMap<String, Timer>,
        user: &Overrides,
    ) -> Self {
        let mut t: HashMap<String, Timer> = HashMap::new();
        for (k, o) in packaged {
            t.insert(k.to_ascii_lowercase(), config_timer(o));
        }
        for (k, g) in gamedata {
            let k = k.to_ascii_lowercase();
            let mut e = *g;
            if let Some(p) = t.get(&k) {
                let cap = e.latest_min.unwrap_or(f64::INFINITY);
                e.earliest_min = e.earliest_min.max(p.earliest_min.min(cap));
            }
            t.insert(k, e);
        }
        for (k, u) in user {
            let k = k.to_ascii_lowercase();
            let e = match t.get(&k) {
                Some(have) => {
                    let latest = u.latest_min.or(have.latest_min);
                    Timer {
                        basis: CooldownBasis::Config,
                        earliest_min: u.earliest_min,
                        latest_min: latest.map(|l| l.max(u.earliest_min)),
                        ..*have
                    }
                }
                None => config_timer(u),
            };
            t.insert(k, e);
        }
        let gamedata = t
            .values()
            .filter(|e| e.basis == CooldownBasis::Gamedata)
            .count();
        let config = t.len() - gamedata;
        Self {
            timers: t,
            gamedata,
            config,
        }
    }

    pub fn get(&self, contract: &str) -> Option<&Timer> {
        self.timers.get(&contract.to_ascii_lowercase())
    }

    pub fn len(&self) -> usize {
        self.timers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.timers.is_empty()
    }
}

fn config_timer(o: &Override) -> Timer {
    Timer {
        basis: CooldownBasis::Config,
        earliest_min: o.earliest_min,
        latest_min: o.latest_min,
        abandon_min: None,
        abandon_latest_min: None,
        once_only: false,
    }
}

/// One contract on cooldown, from your last own run of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MissionCooldown {
    /// The last run's key ([`super::key_of`]; never the game's id).
    pub key: String,
    /// The contract's debug name.
    pub contract: String,
    /// The last run's title, else the contract's name.
    pub title: String,
    /// When the last run ended (log time, Unix ms).
    pub last_end_ms: i64,
    pub result: MissionResult,
    /// The earliest it can be back (Unix ms): an estimate, never shown as "available".
    pub earliest_ms: Option<i64>,
    /// The latest it is back (Unix ms): the firm bound; `None` for `observed` and `none`, and
    /// for a timer with no latest time (a `config` entry with `cooldown_min` only).
    pub latest_ms: Option<i64>,
    pub basis: CooldownBasis,
}

/// `telemetry_mission_cooldowns`: the contracts you finished that are not back yet (or only
/// just are), soonest first. No mission id, handle, giver or amount.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MissionCooldowns {
    pub items: Vec<MissionCooldown>,
    /// Contracts with a timer from the streamed channel's game data (0: none loaded).
    pub gamedata_timers: u32,
    /// Contracts with a timer from the packaged file or `[mission_cooldowns]` in `config.toml`.
    pub config_timers: u32,
    /// Gaps an `observed` time needs ([`OBSERVED_MIN_SAMPLES`]).
    pub observed_min_samples: u32,
    /// The contracts you farm and the farm session ([`super::farm`]); set by the host after
    /// [`view`] (empty from it).
    pub farm: super::farm::MissionFarm,
}

/// How far a cooldown has run (OXE `sc-missions/parse.py` `ready_stage`). The earliest time is
/// an estimate, so `Maybe` reads "May be up", never "available".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadyStage {
    /// Past the earliest time (an estimate): it may be back.
    Maybe,
    /// Past the latest time (the firm bound): it is back.
    Up,
}

/// The stage of a cooldown at `now_ms`: none before `earliest_ms` (or with no earliest time),
/// [`ReadyStage::Maybe`] from it, [`ReadyStage::Up`] from `latest_ms` when there is one. A
/// running contract has no stage: the caller does not ask for one. Pure; the TS twin is
/// `readyStage` in `app/src/lib/missions.ts` (same vectors).
pub fn ready_stage(
    earliest_ms: Option<i64>,
    latest_ms: Option<i64>,
    now_ms: i64,
) -> Option<ReadyStage> {
    let earliest = earliest_ms?;
    if now_ms < earliest {
        return None;
    }
    Some(match latest_ms {
        Some(l) if now_ms >= l => ReadyStage::Up,
        _ => ReadyStage::Maybe,
    })
}

/// Unix ms `minutes` after `t`.
fn after(t: i64, minutes: f64) -> i64 {
    t.saturating_add((minutes * 60_000.0).round() as i64)
}

/// The shortest end-to-next-accept gap of your runs of `contract` (`runs` in end order), once
/// there are [`OBSERVED_MIN_SAMPLES`] of them.
fn observed_gap(runs: &[&MissionRun], contract: &str) -> Option<i64> {
    let mine: Vec<(i64, i64)> = runs
        .iter()
        .filter(|r| !r.shared && r.contract.as_deref() == Some(contract))
        .filter_map(|r| Some((r.accepted_ms?, r.ended_ms?)))
        .collect();
    let gaps: Vec<i64> = mine
        .windows(2)
        .filter_map(|w| {
            let (end, next) = (w[0].1, w[1].0);
            (next > end).then_some(next - end)
        })
        .collect();
    (gaps.len() >= OBSERVED_MIN_SAMPLES)
        .then(|| gaps.into_iter().min())
        .flatten()
}

/// The cooldown rows at `now_ms` (wall clock) from the finished `runs` (any order; the history
/// file's and the fold's), the open contracts `active`, and the timers.
pub fn view(
    runs: &[MissionRun],
    active: &[ActiveMission],
    table: &CooldownTable,
    now_ms: i64,
) -> MissionCooldowns {
    let mut ended: Vec<&MissionRun> = runs.iter().filter(|r| r.ended_ms.is_some()).collect();
    ended.sort_by_key(|r| r.ended_ms);
    let mut last: BTreeMap<&str, &MissionRun> = BTreeMap::new();
    for r in &ended {
        if let (Some(c), false) = (r.contract.as_deref(), r.shared) {
            last.insert(c, r);
        }
    }
    let running: HashSet<&str> = active
        .iter()
        .filter_map(|m| m.contract.as_deref())
        .collect();
    let mut items = Vec::new();
    for (c, r) in last {
        if running.contains(c) {
            continue;
        }
        let Some(end) = r.ended_ms else { continue };
        let timer = table.get(c);
        if timer.is_some_and(|t| t.once_only) && r.result == MissionResult::Complete {
            continue; // done for good: nothing comes back
        }
        let bounds = timer.and_then(|t| {
            if r.result == MissionResult::Abandon {
                // The completed run's timer does not apply; the abandon one is not in game
                // data yet (step M1).
                Some((t.abandon_min?, t.abandon_latest_min, t.basis))
            } else {
                Some((t.earliest_min, t.latest_min, t.basis))
            }
        });
        let (earliest, latest, basis) = match bounds {
            // No latest known (a user entry with `cooldown_min` only): the earliest stays an
            // estimate and is never turned into the firm bound.
            Some((lo, hi, basis)) => (Some(after(end, lo)), hi.map(|h| after(end, h)), basis),
            None => match observed_gap(&ended, c) {
                Some(gap) => (Some(end + gap), None, CooldownBasis::Observed),
                None => (None, None, CooldownBasis::None),
            },
        };
        let shown_until = end.max(latest.or(earliest).unwrap_or(end));
        if now_ms - shown_until > SHOW_MS {
            continue;
        }
        items.push(MissionCooldown {
            key: r.key.clone(),
            contract: c.to_owned(),
            title: r.title.clone().unwrap_or_else(|| c.to_owned()),
            last_end_ms: end,
            result: r.result,
            earliest_ms: earliest,
            latest_ms: latest,
            basis,
        });
    }
    // Soonest first; rows with no time after them, the latest end first.
    items.sort_by(|a, b| match (a.earliest_ms, b.earliest_ms) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.contract.cmp(&b.contract)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b
            .last_end_ms
            .cmp(&a.last_end_ms)
            .then_with(|| a.contract.cmp(&b.contract)),
    });
    items.truncate(CAP);
    MissionCooldowns {
        items,
        gamedata_timers: table.gamedata as u32,
        config_timers: table.config as u32,
        observed_min_samples: OBSERVED_MIN_SAMPLES as u32,
        farm: super::farm::MissionFarm::default(),
    }
}

#[cfg(test)]
mod tests;
