//! The session summary (experimental, "Missions"; docs/plans/specs/telemetry-xeon-port.md,
//! package C): one card's numbers and a timeline of this session, ported from sc-telemetry's
//! session block and `_event` feed (`sctelemetry/missions.py`) and the OpenXeonEdge event
//! kinds, same owner; written fresh. Memory only: nothing here is written to a file.
//!
//! - **Session**: the missions fold's (one server connection, an arena match, or the menu
//!   before the first one). A new session starts every number and the timeline over.
//! - **Counts**: distinct shards, deaths (only a respawn after a corpse list near you,
//!   [`super::super::EventData::Respawned`]), blueprints received (`Received Blueprint:` toasts,
//!   once per name and log time), own ships lost (`level [a] -> [b]` with `b >= 2`) and
//!   disabled (`b == 1`); another player's ship never counts.
//! - **Last place**: the last location inventory opened on this shard
//!   (`<RequestLocationInventory> ... Location[...]`); a shard change or a leave clears it.
//! - **Timeline**: join, shard, accept, end, income, spend, disconnect (unexpected only),
//!   blueprint, death, ship, arena and refinery entries, newest first, at most [`TIMELINE_CAP`]. Wallet
//!   changes of one kind and text within [`BURST_MS`] are one entry with the amounts summed.
//!   Accept and end entries are kept only while on a Persistent Universe server.
//! - **Arena** ([`ArenaInfo`]): the mode and map of an Arena Commander match, from its loading
//!   screen's `EA_` tokens ([`pretty_ea`], [`arena_map`]). The log carries no score, kills or
//!   wave for the local player, so none is shown.

use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};

/// Timeline entries kept (oldest dropped first).
pub const TIMELINE_CAP: usize = 60;
/// Wallet changes of one kind this close together are one entry (sc-telemetry
/// `WALLET_BURST_S`).
pub const BURST_MS: i64 = 2_000;
/// Blueprint names served (newest first).
pub const BLUEPRINT_NAMES: usize = 3;
/// Longest entry text, place or blueprint name kept (characters).
pub const TEXT_MAX: usize = 70;
/// Longest blueprint name or place read from a line (characters).
pub const NAME_MAX: usize = 60;
/// The per-hour rate needs this much play (ms).
pub const RATE_MIN_PLAY_MS: i64 = 15 * 60_000;

/// What a timeline entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineKind {
    Join,
    Shard,
    Accept,
    End,
    Income,
    Spend,
    Disconnect,
    Blueprint,
    Death,
    Ship,
    Arena,
    /// Refinery work ready to collect at a station (Game.log's HUD notice).
    Refinery,
}

/// One timeline entry. `auec` only for income and spend (memory only, never the balance).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimelineEntry {
    /// Log time (wall time for wallet changes), Unix ms.
    pub t_ms: Option<i64>,
    pub kind: TimelineKind,
    pub text: String,
    pub auec: Option<i64>,
}

/// An Arena Commander match in progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArenaInfo {
    /// `Free Flight` ([`pretty_ea`] of the mode token); `None` before its loading screen.
    pub mode: Option<String>,
    /// The map without its mode suffix, in words.
    pub map: Option<String>,
    pub since_ms: Option<i64>,
    pub deaths: u32,
    pub ships_lost: u32,
}

/// The session card's numbers (`MissionsView::summary`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SessionSummary {
    /// Seconds from the session's start to now (to the log's last line when the game is
    /// closed); `None` without a start.
    pub play_s: Option<f64>,
    /// `wallet.net` per hour; `None` under 15 minutes of play or without a net.
    pub rate_h: Option<i64>,
    /// Distinct shards this session.
    pub shards: u32,
    /// Unexpected disconnects (`session.counts.dropped`).
    pub disconnects: u32,
    pub deaths: u32,
    pub blueprints: u32,
    /// Newest first, at most [`BLUEPRINT_NAMES`], each once. Memory only.
    pub blueprint_names: Vec<String>,
    pub ships_lost: u32,
    pub ships_disabled: u32,
    pub last_place: Option<String>,
    pub arena: Option<ArenaInfo>,
    /// Newest first, at most [`TIMELINE_CAP`].
    pub timeline: Vec<TimelineEntry>,
}

/// `EA_FreeFlight` -> `Free Flight`, `EA_Jericho_Station` -> `Jericho Station` (sc-telemetry
/// `pretty_ea`): `EA_` cut, `_` and camel case split into words. `None` when nothing is left.
pub fn pretty_ea(code: &str) -> Option<String> {
    let s = code.strip_prefix("EA_").unwrap_or(code).replace('_', " ");
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c.is_ascii_uppercase()
            && prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            out.push(' ');
        }
        out.push(c);
        prev = Some(c);
    }
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (!words.is_empty()).then(|| words.chars().take(TEXT_MAX).collect())
}

/// The map token without its trailing `_<mode>` (sc-telemetry `_arena_map`: 5.0 names the map
/// `EA_JerichoStation_FreeFlight`).
pub fn arena_map<'a>(map: &'a str, mode: Option<&str>) -> &'a str {
    match mode.map(|m| m.strip_prefix("EA_").unwrap_or(m)) {
        Some(m) if !m.is_empty() => map
            .strip_suffix(m)
            .and_then(|h| h.strip_suffix('_'))
            .filter(|h| !h.is_empty() && *h != "EA")
            .unwrap_or(map),
        _ => map,
    }
}

/// A place or blueprint name for the card: underscores to spaces, at most [`NAME_MAX`].
pub fn display_name(raw: &str) -> String {
    raw.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NAME_MAX)
        .collect()
}

#[derive(Debug, Clone, Default)]
struct Arena {
    mode: Option<String>,
    map: Option<String>,
    since: Option<i64>,
    deaths: u32,
    ships_lost: u32,
}

/// The summary's state in the missions fold. Memory only; its `Debug` prints counts only.
#[derive(Clone, Default)]
pub struct Summary {
    shards: BTreeSet<String>,
    deaths: u32,
    /// (name, log time), oldest first.
    blueprints: Vec<(String, Option<i64>)>,
    ships_lost: u32,
    ships_disabled: u32,
    last_place: Option<String>,
    arena: Option<Arena>,
    /// Oldest first.
    timeline: VecDeque<TimelineEntry>,
}

impl std::fmt::Debug for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Summary")
            .field("shards", &self.shards.len())
            .field("blueprints", &self.blueprints.len())
            .field("timeline", &self.timeline.len())
            .finish_non_exhaustive()
    }
}

impl Summary {
    /// A new session: everything starts over.
    pub fn new_session(&mut self) {
        *self = Self::default();
    }

    fn push(&mut self, t: Option<i64>, kind: TimelineKind, text: &str, auec: Option<i64>) {
        self.timeline.push_back(TimelineEntry {
            t_ms: t,
            kind,
            text: text.chars().take(TEXT_MAX).collect(),
            auec,
        });
        while self.timeline.len() > TIMELINE_CAP {
            self.timeline.pop_front();
        }
    }

    /// A join (`moved`: a hop from another shard of the PU) to `shard` (its id).
    pub fn joined(&mut self, shard: &str, t: Option<i64>, moved: bool) {
        self.last_place = None;
        let short = super::super::session::parse_shard(shard)
            .2
            .unwrap_or_else(|| shard.to_owned());
        self.shards.insert(shard.to_owned());
        if moved {
            self.push(t, TimelineKind::Shard, &format!("Moved to {short}"), None);
        } else {
            self.push(t, TimelineKind::Join, &format!("Joined {short}"), None);
        }
    }

    /// Off the shard (menu, disconnect, a match): no last place.
    pub fn left(&mut self) {
        self.last_place = None;
        self.arena = None;
    }

    /// An unexpected disconnect (`detail`: the event's text).
    pub fn dropped(&mut self, t: Option<i64>, detail: &str) {
        self.push(
            t,
            TimelineKind::Disconnect,
            &format!("Dropped: {detail}"),
            None,
        );
    }

    /// An Arena Commander match starts (after the fold's new session).
    pub fn arena(&mut self, t: Option<i64>) {
        self.arena = Some(Arena {
            since: t,
            ..Arena::default()
        });
    }

    /// An arena loading screen: its mode and map tokens.
    pub fn arena_mode(&mut self, t: Option<i64>, mode: &str, map: Option<&str>) {
        let a = self.arena.get_or_insert_with(|| Arena {
            since: t,
            ..Arena::default()
        });
        a.mode = pretty_ea(mode);
        a.map = map.and_then(|m| pretty_ea(arena_map(m, Some(mode))));
        let text = match (&a.mode, &a.map) {
            (Some(m), Some(p)) => format!("Arena Commander: {m} · {p}"),
            (Some(m), None) => format!("Arena Commander: {m}"),
            _ => "Arena Commander".to_owned(),
        };
        self.push(t, TimelineKind::Arena, &text, None);
    }

    pub fn accepted(&mut self, t: Option<i64>, title: &str) {
        self.push(t, TimelineKind::Accept, &format!("Accepted: {title}"), None);
    }

    pub fn ended(&mut self, t: Option<i64>, result: super::MissionResult, title: &str) {
        use super::MissionResult as R;
        let word = match result {
            R::Complete => "Complete",
            R::Fail => "Failed",
            R::Abandon => "Abandoned",
            R::Withdrawn => "Withdrawn",
            R::Expired => "Expired",
        };
        self.push(t, TimelineKind::End, &format!("{word}: {title}"), None);
    }

    /// A `Received Blueprint:` toast: counted once per name and log time.
    pub fn blueprint(&mut self, t: Option<i64>, name: &str) -> bool {
        if self.blueprints.iter().any(|(n, bt)| n == name && *bt == t) {
            return false;
        }
        self.blueprints.push((name.to_owned(), t));
        self.push(
            t,
            TimelineKind::Blueprint,
            &format!("Blueprint: {name}"),
            None,
        );
        true
    }

    /// A respawn after a death near you.
    pub fn death(&mut self, t: Option<i64>) {
        self.deaths += 1;
        if let Some(a) = &mut self.arena {
            a.deaths += 1;
        }
        self.push(t, TimelineKind::Death, "Died and respawned", None);
    }

    /// Your own ship destroyed (`soft`: disabled).
    pub fn ship(&mut self, t: Option<i64>, class: &str, soft: bool) {
        let name = super::super::display_class(class);
        if soft {
            self.ships_disabled += 1;
            self.push(
                t,
                TimelineKind::Ship,
                &format!("Ship disabled: {name}"),
                None,
            );
        } else {
            self.ships_lost += 1;
            if let Some(a) = &mut self.arena {
                a.ships_lost += 1;
            }
            self.push(
                t,
                TimelineKind::Ship,
                &format!("Ship destroyed: {name}"),
                None,
            );
        }
    }

    /// Refinery work ready at `station` (`count` orders).
    pub fn refinery(&mut self, t: Option<i64>, count: u32, station: &str) {
        let text = if count == 1 {
            format!("Refinery order ready: {station}")
        } else {
            format!("{count} refinery orders ready: {station}")
        };
        self.push(t, TimelineKind::Refinery, &text, None);
    }

    /// The last location inventory opened on this shard.
    pub fn place(&mut self, place: &str) -> bool {
        let p = display_name(place);
        if p.is_empty() || self.last_place.as_deref() == Some(p.as_str()) {
            return false;
        }
        self.last_place = Some(p);
        true
    }

    /// A wallet change at `t` (wall ms): spent when negative; `payout`: the run title it was
    /// credited to, if any. Same kind and text within [`BURST_MS`]: one entry, summed.
    pub fn wallet(&mut self, t: i64, delta: i64, payout: Option<&str>) {
        let (kind, text) = if delta < 0 {
            (TimelineKind::Spend, "Spent".to_owned())
        } else {
            match payout {
                Some(title) => (TimelineKind::Income, format!("Payout: {title}")),
                None => (TimelineKind::Income, "Income".to_owned()),
            }
        };
        let amount = delta.saturating_abs();
        let text: String = text.chars().take(TEXT_MAX).collect();
        if let Some(last) = self.timeline.back_mut()
            && last.kind == kind
            && last.text == text
            && last.t_ms.is_some_and(|lt| (t - lt).abs() <= BURST_MS)
        {
            last.auec = Some(last.auec.unwrap_or(0).saturating_add(amount));
            return;
        }
        self.push(Some(t), kind, &text, Some(amount));
    }

    /// The card: `play_s` and the counts the fold keeps elsewhere come in.
    pub fn view(&self, play_s: Option<f64>, net: Option<i64>, disconnects: u32) -> SessionSummary {
        let rate_h = match (play_s, net) {
            (Some(p), Some(n)) if p * 1000.0 >= RATE_MIN_PLAY_MS as f64 => {
                Some((n as f64 / p * 3600.0).round() as i64)
            }
            _ => None,
        };
        let mut names: Vec<String> = Vec::new();
        for (n, _) in self.blueprints.iter().rev() {
            if names.len() >= BLUEPRINT_NAMES {
                break;
            }
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        let mut timeline: Vec<TimelineEntry> = self.timeline.iter().rev().cloned().collect();
        // Newest first by time (log and wall times mix); an entry without a time keeps its place
        // at the end of the ones before it.
        timeline.sort_by(|a, b| b.t_ms.unwrap_or(i64::MIN).cmp(&a.t_ms.unwrap_or(i64::MIN)));
        SessionSummary {
            play_s,
            rate_h,
            shards: self.shards.len() as u32,
            disconnects,
            deaths: self.deaths,
            blueprints: self.blueprints.len() as u32,
            blueprint_names: names,
            ships_lost: self.ships_lost,
            ships_disabled: self.ships_disabled,
            last_place: self.last_place.clone(),
            arena: self.arena.as_ref().map(|a| ArenaInfo {
                mode: a.mode.clone(),
                map: a.map.clone(),
                since_ms: a.since,
                deaths: a.deaths,
                ships_lost: a.ships_lost,
            }),
            timeline,
        }
    }
}

#[cfg(test)]
mod tests;
