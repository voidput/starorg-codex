//! The saved order against what the game has now, and the swaps that put the binds back.
//!
//! What `pp_resortdevices joystick A B` does (seen in saved `actionmaps.xml` files before and
//! after): the binds of slots A and B trade places, and the game saves that. The sticks keep
//! the slots the game gave them. So when a stick has moved from slot 1 to slot 2, its binds are
//! still on slot 1 and have to follow it to slot 2. With more than two sticks in a ring the
//! order of the lines matters.
//!
//! A swap is offered only while everything needed for it is known ([`Block`] lists what can be
//! missing). To know where the binds are, the saved order keeps a mark per bind ([`Saved`]):
//! stick names alone cannot tell "moved, not yet swapped" from "already swapped", and a second
//! swap would undo the first.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::Stick;
use super::actionmaps::{Table, TableError};
use super::gamelog::Session;

/// How much later than the log's last write the controls file may be before the log counts as
/// older. The game writes both while it closes.
const SLACK_MS: i64 = 120_000;

/// A stick saved with fewer binds than this says nothing about where its binds are: one bind
/// made again on another stick would look like a swap.
const FEW: usize = 3;

/// The order the user saved as good for one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub schema: u32,
    /// Unix seconds.
    pub saved_at: u64,
    pub slots: Vec<SavedSlot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSlot {
    pub slot: u32,
    pub name: String,
    pub guid: String,
    /// A 32-bit mark per bind the slot had, never the bind itself.
    pub marks: BTreeSet<u32>,
}

pub const SCHEMA: u32 = 1;

impl Saved {
    /// `None` for a file another version wrote, or one with a slot or a stick that makes no sense.
    pub fn checked(self) -> Option<Saved> {
        let slots: BTreeSet<u32> = self.slots.iter().map(|s| s.slot).collect();
        let ok = self.schema == SCHEMA
            && !self.slots.is_empty()
            && slots.len() == self.slots.len()
            && slots.iter().all(|s| (1..=super::SLOT_MAX).contains(s));
        ok.then_some(self)
    }

    fn sticks(&self) -> BTreeMap<u32, Stick> {
        self.slots
            .iter()
            .map(|s| {
                let stick = Stick {
                    name: s.name.clone(),
                    guid: s.guid.clone(),
                };
                (s.slot, stick)
            })
            .collect()
    }
}

/// Everything read for one channel.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `None`: the file is not there.
    pub table: Option<Result<Table, TableError>>,
    /// When the game last wrote the controls file, Unix ms.
    pub table_ms: Option<i64>,
    /// `None`: no `Game.log`, or nothing in it.
    pub session: Option<Session>,
    /// The game runs on this channel now.
    pub running: bool,
    pub saved: Option<Saved>,
}

/// The one answer of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The files do not say which stick is where ([`Gap`] says what is missing).
    NotEnoughData,
    NoSavedOrder,
    /// Every stick is in its saved slot.
    Matches,
    /// Every stick is in its saved slot, but the binds of one or more are on other slots.
    BindsMoved,
    /// The same sticks in other slots.
    Moved,
    /// The same sticks in other slots, and their binds are already there with them.
    Followed,
    Missing,
    /// A stick is there more often than in the saved order.
    Duplicate,
    NewStick,
}

/// What is missing for an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    NoControlsFile,
    ControlsUnreadable,
    ControlsProfiles,
    NoSession,
    /// `Game.log` is there and names no stick.
    NoSticks,
    /// The controls file was changed after the session in `Game.log` ended.
    LogOlder,
}

/// Why sticks moved and no swap is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    /// Two sticks have the same name and product id.
    Twins,
    GameNotRunning,
    /// The game has not saved its controls since this session started.
    ControlsOlder,
    /// The controls file and `Game.log` name different sticks for a slot.
    SourcesDisagree,
    /// The sticks that moved had too few binds when the order was saved to find them again.
    TooFewBinds,
    /// The binds are neither where they were saved nor where the sticks are now.
    BindsUnclear,
}

/// What one slot is, against the saved order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    /// Not compared: no saved order, or not enough data.
    Unchecked,
    Same,
    Moved,
    New,
    Duplicate,
    /// One of two sticks that look the same.
    Twin,
    /// Saved here, not there now.
    Missing,
    /// No stick now; the saved one is in another slot.
    Empty,
    /// Binds, and no stick now or in the saved order.
    BindsOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub slot: u32,
    pub now: Option<Stick>,
    pub saved: Option<Stick>,
    /// Where `now` was saved (moved only).
    pub was: Option<u32>,
    /// `None`: the controls file does not say.
    pub binds: Option<u32>,
    pub state: RowState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    pub gap: Option<Gap>,
    pub rows: Vec<Row>,
    /// Saved sticks that are not there, with their saved slot.
    pub missing: Vec<(u32, Stick)>,
    /// In the order to type them. Empty unless the state is [`State::Moved`] and `blocks` is.
    pub swaps: Vec<(u32, u32)>,
    pub blocks: Vec<Block>,
    /// Both files name the same sticks for the same slots; `None` while one says nothing.
    pub agree: Option<bool>,
    /// The order can be saved as good: both files are read and agree.
    pub can_save: bool,
}

type Sticks = BTreeMap<u32, Stick>;

fn count(sticks: &Sticks) -> BTreeMap<&Stick, usize> {
    let mut n = BTreeMap::new();
    for s in sticks.values() {
        *n.entry(s).or_default() += 1;
    }
    n
}

pub fn report(f: &Facts) -> Report {
    let table = f.table.as_ref().and_then(|t| t.as_ref().ok());
    let session = f.session.as_ref().filter(|s| !s.sticks.is_empty());
    let gap = match (&f.table, &f.session) {
        (None, _) => Some(Gap::NoControlsFile),
        (Some(Err(TableError::Unreadable)), _) => Some(Gap::ControlsUnreadable),
        (Some(Err(TableError::Profiles)), _) => Some(Gap::ControlsProfiles),
        (_, None) => Some(Gap::NoSession),
        (_, Some(s)) if s.sticks.is_empty() => Some(Gap::NoSticks),
        // While the game runs the log's own time can lag behind (Windows).
        (_, Some(s)) if !f.running && f.table_ms.is_some_and(|t| t > s.end_ms + SLACK_MS) => {
            Some(Gap::LogOlder)
        }
        _ => None,
    };
    let agree = table.zip(session).map(|(t, s)| t.sticks == s.sticks);
    // The log is what the game did at its last start; without it, what it last saved.
    let now: Sticks = session
        .map(|s| &s.sticks)
        .or(table.map(|t| &t.sticks))
        .cloned()
        .unwrap_or_default();
    let saved: Sticks = f.saved.as_ref().map(Saved::sticks).unwrap_or_default();

    let mut out = Report {
        state: State::NotEnoughData,
        gap,
        rows: Vec::new(),
        missing: Vec::new(),
        swaps: Vec::new(),
        blocks: Vec::new(),
        agree,
        can_save: gap.is_none() && agree == Some(true),
    };
    let checked = gap.is_none() && f.saved.is_some();
    if gap.is_none() {
        out.state = match (&f.saved, table) {
            (Some(s), Some(t)) => compare(f, s, t, &saved, &now, &mut out),
            _ => State::NoSavedOrder,
        };
    }
    out.rows = rows(table, &saved, &now, checked);
    out
}

fn compare(
    f: &Facts,
    saved: &Saved,
    table: &Table,
    before: &Sticks,
    now: &Sticks,
    out: &mut Report,
) -> State {
    let (n_before, n_now) = (count(before), count(now));
    for (stick, n) in &n_before {
        let there = n_now.get(stick).copied().unwrap_or(0);
        // Of two that look the same nobody can say which one is gone: the last ones are named.
        out.missing.extend(
            before
                .iter()
                .filter(|(_, s)| s == stick)
                .skip(there)
                .take(n.saturating_sub(there))
                .map(|(slot, s)| (*slot, s.clone())),
        );
    }
    out.missing.sort_by_key(|(slot, _)| *slot);
    if n_now
        .iter()
        .any(|(s, n)| *n > 1 && *n > n_before.get(s).copied().unwrap_or(0))
    {
        return State::Duplicate;
    }
    if !out.missing.is_empty() {
        return State::Missing;
    }
    if n_now.keys().any(|s| !n_before.contains_key(s)) {
        return State::NewStick;
    }

    // The same sticks from here on. Where each saved slot's stick is now:
    let twins = n_now.values().any(|n| *n > 1);
    let target: BTreeMap<u32, u32> = before
        .iter()
        .filter_map(|(slot, s)| Some((*slot, *now.iter().find(|(_, x)| *x == s)?.0)))
        .collect();
    let places = (!twins).then(|| Places::find(saved, table));
    if before == now {
        let elsewhere = places.is_some_and(|p| p.found.iter().any(|(s, at)| s != at));
        return if elsewhere {
            State::BindsMoved
        } else {
            State::Matches
        };
    }

    if twins {
        out.blocks.push(Block::Twins);
    }
    if !f.running {
        out.blocks.push(Block::GameNotRunning);
    }
    let start = f.session.as_ref().map_or(i64::MAX, |s| s.start_ms);
    if f.table_ms.is_none_or(|t| t < start) {
        out.blocks.push(Block::ControlsOlder);
    }
    if out.agree != Some(true) {
        out.blocks.push(Block::SourcesDisagree);
    }
    if let Some(p) = places {
        match p.plan(&target) {
            // Only believed when both files tell the same story.
            Plan::Followed if out.agree == Some(true) => {
                out.blocks.clear();
                return State::Followed;
            }
            Plan::Followed | Plan::Unclear => out.blocks.push(Block::BindsUnclear),
            Plan::TooFew => out.blocks.push(Block::TooFewBinds),
            Plan::Swaps(s) if out.blocks.is_empty() => out.swaps = s,
            Plan::Swaps(_) => {}
        }
    }
    State::Moved
}

/// Where the binds of each saved slot are in the file now.
struct Places {
    /// Saved slot to the slot that holds its binds.
    found: BTreeMap<u32, u32>,
    /// Saved slots that had too few binds to tell.
    none: BTreeSet<u32>,
    /// A slot had binds and no slot, or more than one, fits.
    unclear: bool,
}

enum Plan {
    Swaps(Vec<(u32, u32)>),
    Followed,
    TooFew,
    Unclear,
}

impl Places {
    fn find(saved: &Saved, table: &Table) -> Places {
        let mut p = Places {
            found: BTreeMap::new(),
            none: BTreeSet::new(),
            unclear: false,
        };
        for s in &saved.slots {
            if s.marks.len() < FEW {
                p.none.insert(s.slot);
                continue;
            }
            // How many of its binds each slot has. A swap can add some (the game writes its
            // own defaults out) and binds are edited over time, so half is enough, but no
            // other slot may come near.
            let mut fits: Vec<(usize, u32)> = table
                .marks
                .iter()
                .map(|(slot, m)| (m.intersection(&s.marks).count(), *slot))
                .filter(|(n, _)| *n > 0)
                .collect();
            fits.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
            match fits.first() {
                Some((n, slot))
                    if n * 2 >= s.marks.len()
                        && fits.get(1).is_none_or(|(second, _)| second * 2 <= *n) =>
                {
                    if p.found.values().any(|at| at == slot) {
                        p.unclear = true;
                    }
                    p.found.insert(s.slot, *slot);
                }
                _ => p.unclear = true,
            }
        }
        p
    }

    /// `target`: saved slot to the slot its stick is in now.
    fn plan(&self, target: &BTreeMap<u32, u32>) -> Plan {
        let slots: BTreeSet<u32> = target.keys().copied().collect();
        if self.unclear || slots != target.values().copied().collect() {
            return Plan::Unclear;
        }
        let moved: Vec<(u32, u32)> = self
            .found
            .iter()
            .filter(|(s, _)| target.get(s) != Some(s))
            .map(|(s, at)| (*s, *at))
            .collect();
        if moved.is_empty() {
            return Plan::TooFew;
        }
        let home = |s: &u32, at: &u32| target.get(s) == Some(at);
        if self.found.iter().all(|(s, at)| home(s, at)) {
            return Plan::Followed;
        }
        // Slot to the saved slot whose binds it holds. A stick with no binds to tell by is
        // taken to be where it was, or in the one place left.
        let mut holds: BTreeMap<u32, u32> = self.found.iter().map(|(s, at)| (*at, *s)).collect();
        let mut rest = Vec::new();
        for s in &self.none {
            if holds.contains_key(s) {
                rest.push(*s);
            } else {
                holds.insert(*s, *s);
            }
        }
        let free: Vec<u32> = slots
            .iter()
            .copied()
            .filter(|s| !holds.contains_key(s))
            .collect();
        match (rest.as_slice(), free.as_slice()) {
            ([], []) => {}
            ([s], [at]) => {
                holds.insert(*at, *s);
            }
            _ => return Plan::Unclear,
        }
        if holds.keys().copied().collect::<BTreeSet<_>>() != slots {
            return Plan::Unclear;
        }
        let goal = holds.iter().map(|(at, s)| (*at, target[s])).collect();
        Plan::Swaps(swaps(goal))
    }
}

/// The fewest swaps that bring what slot `s` holds to slot `goal[s]`, in order: each one puts
/// at least one slot right, and the last one of a ring puts two right. `goal` is a permutation.
pub fn swaps(mut goal: BTreeMap<u32, u32>) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let slots: Vec<u32> = goal.keys().copied().collect();
    for s in slots {
        while goal[&s] != s {
            let to = goal[&s];
            out.push((s.min(to), s.max(to)));
            let other = goal[&to];
            goal.insert(to, to);
            goal.insert(s, other);
        }
    }
    out
}

/// One console line.
pub fn command((a, b): (u32, u32)) -> String {
    format!("pp_resortdevices joystick {a} {b}")
}

fn rows(table: Option<&Table>, saved: &Sticks, now: &Sticks, checked: bool) -> Vec<Row> {
    let binds = |slot: u32| table.map(|t| t.counts.get(&slot).copied().unwrap_or(0));
    let slots: BTreeSet<u32> = now
        .keys()
        .chain(saved.keys())
        .chain(table.iter().flat_map(|t| t.counts.keys()))
        .copied()
        .collect();
    let (n_saved, n_now) = (count(saved), count(now));
    slots
        .into_iter()
        .map(|slot| {
            let (here, was) = (now.get(&slot), saved.get(&slot));
            let n = |c: &BTreeMap<&Stick, usize>, s: &Stick| c.get(s).copied().unwrap_or(0);
            let state = match (here, was) {
                _ if !checked => RowState::Unchecked,
                (Some(h), _) if n(&n_now, h) > 1 && n(&n_now, h) > n(&n_saved, h) => {
                    RowState::Duplicate
                }
                (Some(h), Some(w)) if h == w => RowState::Same,
                (Some(h), _) if n(&n_saved, h) == 0 => RowState::New,
                (Some(h), _) if n(&n_saved, h) > 1 => RowState::Twin,
                (Some(_), _) => RowState::Moved,
                (None, Some(w)) if n(&n_now, w) < n(&n_saved, w) => RowState::Missing,
                (None, Some(_)) => RowState::Empty,
                (None, None) => RowState::BindsOnly,
            };
            let from = (state == RowState::Moved)
                .then(|| {
                    saved
                        .iter()
                        .find(|(_, s)| Some(*s) == here)
                        .map(|(n, _)| *n)
                })
                .flatten();
            Row {
                slot,
                now: here.cloned(),
                saved: was.cloned(),
                was: from,
                binds: binds(slot),
                state,
            }
        })
        .collect()
}

/// Names the order and the file the user was looking at: a save is for exactly that.
pub fn stamp(f: &Facts) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = &f.session {
        parts.push(s.start_ms.to_string());
        parts.extend(
            s.sticks
                .iter()
                .map(|(n, k)| format!("{n} {} {}", k.name, k.guid)),
        );
    }
    if let Some(Ok(t)) = &f.table {
        for (slot, m) in &t.marks {
            parts.push(format!("{slot} {m:?}"));
        }
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    format!("{:08x}", super::mark(&parts))
}

/// Whether a copy of the controls file (Settings backup) is from the good order: the saved sticks
/// are in their saved slots, and no stick's binds are on another slot.
pub fn good_copy(saved: &Saved, copy: &Table) -> bool {
    copy.sticks == saved.sticks()
        && Places::find(saved, copy)
            .found
            .iter()
            .all(|(slot, at)| slot == at)
}

/// The order as it is now, to save as good. `None` unless [`Report::can_save`].
pub fn save(f: &Facts, now_s: u64) -> Option<Saved> {
    if !report(f).can_save {
        return None;
    }
    let (table, session) = (f.table.as_ref()?.as_ref().ok()?, f.session.as_ref()?);
    Some(Saved {
        schema: SCHEMA,
        saved_at: now_s,
        slots: session
            .sticks
            .iter()
            .map(|(slot, s)| SavedSlot {
                slot: *slot,
                name: s.name.clone(),
                guid: s.guid.clone(),
                marks: table.marks.get(slot).cloned().unwrap_or_default(),
            })
            .collect(),
    })
}
