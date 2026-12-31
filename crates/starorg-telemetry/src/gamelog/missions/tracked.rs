//! The tracked contract (step M6): the game's own `actor.state.tracked_contract` in a raw
//! frame, laid over the open contracts Game.log names (sc-telemetry `_overlay_tracked`).
//! Game.log has no track or untrack line, so a live frame is the only source.
//!
//! Per row `tracked` is three-valued:
//! - `true`: this row is the one the frame's details name;
//! - `false`: nothing is tracked, there is no frame, or the details name another contract;
//! - `None` (`null`): the game tracks a contract but its details are missing or name
//!   nothing, so no row can be matched (one open contract is still no proof: no guess); or
//!   several open rows have its title and nothing tells which (only those rows are `None`).
//!
//! A row is found by its title (what has worked so far). Of several with that title it is the
//! one with the frame's contract id, else the only one that names the current objective. Only when no title matches is the
//! frame's `contract_id` compared with the row keys ([`key_of`] of it): that it equals
//! Game.log's mission id is not verified, so such a match is [`TrackedMatch::IdUnverified`]. The
//! id is only hashed here; it is never kept or shown. Details naming a title no open row has
//! put a synthesised row (key `tracked`) in front, with no giver (the frame's giver can be a
//! player). The details' objective, objective counts
//! and end time replace the row's own; the game's end time beats a game data limit
//! ([`MissionLimitBasis::Game`]).

use super::{ActiveMission, MissionLimitBasis, MissionsView, cap, clean_title, key_of};
use serde::Serialize;
use serde_json::Value;

/// Key of the row made from the frame's details when no open contract matches.
pub const SYNTH_KEY: &str = "tracked";

/// How the tracked row was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackedMatch {
    /// The details' title equals the row's title.
    Title,
    /// Only the details' contract id matched the row's key: that the game's contract id is
    /// Game.log's mission id is not verified.
    IdUnverified,
    /// No open contract matched: a row was made from the details.
    Synthesised,
}

/// The tracked contract as the latest frame tells it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TrackedContract {
    /// The frame carries a tracked contract at all.
    pub present: bool,
    /// ...with details (often only a revision number comes).
    pub has_details: bool,
    /// The details' title, markup removed.
    pub title: Option<String>,
    /// The current objective's text.
    pub objective: Option<String>,
    /// Only with a total above 0.
    pub objectives_completed: Option<u32>,
    pub objectives_total: Option<u32>,
    /// When the game ends it, Unix ms.
    pub ends_at_ms: Option<i64>,
    /// How the tracked row was found; `None`: no row is marked.
    pub matched: Option<TrackedMatch>,
}

/// `actor.state.tracked_contract` of a raw frame, if it is there.
pub fn tracked_of(frame: &Value) -> Option<&Value> {
    frame.pointer("/actor/state/tracked_contract")
}

/// A proto uint32 / int64 from frame JSON (int64 can come as a string) -> a number >= 0.
fn uint(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && *f < i64::MAX as f64)
                    .map(|f| f.trunc() as i64)
            })
            .filter(|n| *n >= 0),
        Value::String(s) => s.trim().parse::<i64>().ok().filter(|n| *n >= 0),
        _ => None,
    }
}

/// An objective whatever its count says: `Deliver 3/8 SCU:` is `deliver 8 scu`.
fn uncounted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut digits = String::new();
    let mut it = s.trim().trim_end_matches(':').trim().chars().peekable();
    while let Some(c) = it.next() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if c == '/' && !digits.is_empty() && it.peek().is_some_and(char::is_ascii_digit) {
            digits.clear();
            continue;
        }
        out.push_str(&digits);
        digits.clear();
        out.extend(c.to_lowercase());
    }
    out + &digits
}

/// Of the rows `same` (one title), the tracked one; `None`: nothing tells which.
fn one_of(
    active: &[ActiveMission],
    same: &[usize],
    id: Option<&str>,
    objective: Option<&str>,
) -> Option<usize> {
    if let [one] = same {
        return Some(*one);
    }
    if let Some(i) = same.iter().find(|i| Some(active[**i].key.as_str()) == id) {
        return Some(*i);
    }
    let want = uncounted(objective?);
    let mut hits = same.iter().filter(|i| {
        let a = &active[**i];
        let named = a.steps.iter().filter_map(|s| s.text.as_ref());
        named.chain(&a.objective).any(|t| uncounted(t) == want)
    });
    match (hits.next(), hits.next()) {
        (Some(i), None) => Some(*i),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> Option<&str> {
    v?.as_str().filter(|s| !s.trim().is_empty())
}

/// Lay `tracked` (the frame's `actor.state.tracked_contract`; `None`: no frame or none in
/// it) over the open contracts of `view`: marks the rows, may add a synthesised one in
/// front, and sets [`MissionsView::tracked_contract`].
pub fn overlay(view: &mut MissionsView, tracked: Option<&Value>) {
    let active = &mut view.active;
    let mut out = TrackedContract::default();
    for a in active.iter_mut() {
        a.tracked = Some(false);
    }
    let Some(tc) = tracked.filter(|v| v.is_object()) else {
        view.tracked_contract = out;
        return;
    };
    out.present = true;
    let Some(d) = tc.get("details").filter(|v| v.is_object()) else {
        for a in active.iter_mut() {
            a.tracked = None;
        }
        view.tracked_contract = out;
        return;
    };
    out.has_details = true;
    let raw_title = text(d.get("title"));
    let (want, bp) = match raw_title.map(clean_title) {
        Some((t, bp)) if !t.is_empty() => (Some(cap(&t)), bp),
        _ => (None, false),
    };
    let objective = d
        .get("current_objective")
        .and_then(|o| text(o.get("text")))
        .map(cap);
    let done = uint(d.get("objectives_completed")).and_then(|n| u32::try_from(n).ok());
    let total = uint(d.get("objectives_total"))
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    let ends = uint(d.get("ends_at_unix_ms")).filter(|n| *n > 0);
    out.title = want.clone();
    out.objective = objective.clone();
    out.objectives_completed = total.and(done);
    out.objectives_total = total;
    out.ends_at_ms = ends;
    let id_key = text(d.get("contract_id")).map(|c| key_of(c.trim()));
    if want.is_none() && id_key.is_none() {
        for a in active.iter_mut() {
            a.tracked = None;
        }
        view.tracked_contract = out;
        return;
    }
    let by_id = id_key
        .as_deref()
        .and_then(|k| active.iter().position(|a| a.key == k));
    let same: Vec<usize> = (0..active.len())
        .filter(|i| want.as_deref() == Some(active[*i].title.as_str()))
        .collect();
    let by_title = one_of(active, &same, id_key.as_deref(), objective.as_deref());
    if by_title.is_none() && !same.is_empty() {
        for i in same {
            active[i].tracked = None;
        }
        view.tracked_contract = out;
        return;
    }
    // The title wins when both match (sc-telemetry tries the id first; its match is the
    // unverified one).
    let (at, how) = match (by_title, by_id) {
        (Some(i), _) => (i, TrackedMatch::Title),
        (None, Some(i)) => (i, TrackedMatch::IdUnverified),
        (None, None) => {
            let Some(title) = want else {
                // An id no open row has and no title: nothing to show.
                view.tracked_contract = out;
                return;
            };
            active.insert(
                0,
                ActiveMission {
                    key: SYNTH_KEY.into(),
                    title,
                    contract: None,
                    mission_type: None,
                    // Never the frame's giver: for a player-made contract it is a player.
                    giver: None,
                    accepted_ms: None,
                    shared: false,
                    blueprint: bp,
                    objective: None,
                    objectives_done: None,
                    objectives_total: None,
                    steps: Vec::new(),
                    expires_ms: None,
                    expires_basis: MissionLimitBasis::None,
                    tracked: Some(true),
                    details: None,
                    rewards: None,
                    map: None,
                },
            );
            (0, TrackedMatch::Synthesised)
        }
    };
    for (i, a) in active.iter_mut().enumerate() {
        a.tracked = Some(i == at);
    }
    let row = &mut active[at];
    if objective.is_some() {
        row.objective = objective;
    }
    if let Some(t) = total {
        row.objectives_done = Some(done.unwrap_or(0));
        row.objectives_total = Some(t);
    }
    if let Some(e) = ends {
        row.expires_ms = Some(e);
        row.expires_basis = MissionLimitBasis::Game;
    }
    out.matched = Some(how);
    view.tracked_contract = out;
}

#[cfg(test)]
mod tests;
