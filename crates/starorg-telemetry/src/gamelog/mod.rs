//! Game.log signals (experimental): what the telemetry API does not give, read from the
//! channel's own `Game.log` on this computer. A Rust port of sc-telemetry's `gamelog.py` and
//! the local part of `people.py` (same owner, MIT; `docs/telemetry/gamelog-signals.md` and
//! `people-and-lookup.md` there).
//!
//! - **Session**: build, channel, shard and region, star system, login queue, backend hub
//!   link, disconnects ([`session`]). Server address, port and session ids are never kept.
//! - **Signals** ([`signals`]): ships streamed in nearby (class names only), quantum route and
//!   arrivals, HUD zone notices (armistice, monitored space, jurisdiction), leaving the pilot
//!   seat, vehicles destroyed nearby, corpse item lists, spawns / respawns, refinery work
//!   orders completed, the ATC you last called (a place hint, [`signals::AtcHint`]) and the
//!   injuries the HUD reported, per body part ([`injuries`]).
//! - **People** ([`people`], its own switch): handles named in Game.log lines, grouped by how
//!   they relate to you (crew, party, party?, nearby). Memory only, for the current Game.log;
//!   never in events, the Activity log or the diagnostics text. No network lookup.
//! - **Missions** ([`missions`], its own switch): contracts accepted, shared and finished, a
//!   [`LineHook`] over the same lines; the runs that end go to a capped file
//!   ([`missions::store`]) through the host. The game's mission id never leaves that module.
//! - **Trades** ([`trades`]): commodity buy and sell requests with their amounts, off until asked for, in memory
//!   and in no view or event.
//! - **Usage** ([`usage`]): time at the menu and in Arena Commander, launches, matches and
//!   flights, for the long-term totals the host keeps with the join history.
//!
//! All of it is the game's unofficial debug logging: formats change between patches, and a
//! line we do not recognise is skipped. [`tail::Tail`] follows the file (only new bytes, a
//! bounded read per poll, rotation and truncation detected). Tests use synthetic lines with
//! fake ids and handles only.

pub mod injuries;
pub mod marks;
pub mod missions;
pub mod mock;
pub mod people;
pub mod redact;
pub mod session;
pub mod signals;
pub mod stints;
pub mod tail;
pub mod trades;
pub mod usage;
pub mod watch;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_marks;
#[cfg(test)]
mod tests_port;
#[cfg(test)]
mod tests_tap;

use serde::Serialize;
use std::collections::VecDeque;

pub use people::PeopleView;
pub use session::SessionView;
pub use signals::SignalsView;
pub use stints::{LeftReason, Stint};

/// Events kept (oldest dropped first).
pub const EVENTS_CAP: usize = 200;

/// What a [`LogEvent`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// `Log started`: the game was (re)started.
    LogStarted,
    SessionJoin,
    SessionShardChange,
    /// Back at the main menu.
    SessionLeave,
    /// A loading screen for a star system (or the main menu) closed.
    SessionSystem,
    SessionQueue,
    SessionHubDown,
    SessionHubUp,
    /// You disconnected (quit, exit to menu).
    SessionDisconnect,
    /// The connection dropped.
    SessionDropped,
    /// Ships streamed in near you (first sighting; bursts become one event).
    NearbyShip,
    /// You picked a quantum destination.
    QtRoute,
    QtArrived,
    Zone,
    VehicleReleased,
    VehicleDestroyed,
    /// A corpse's item list near you (no owner in the line).
    CorpseItems,
    /// The first spawn of a session (login).
    Spawned,
    Respawned,
    /// A HUD notice: refinery work is ready to collect at a station (the station only; which
    /// order finished is not in the log).
    RefineryDone,
    /// A HUD notice: an injury to one body part, its severity and treatment tier (your own;
    /// [`injuries`]).
    Injury,
}

/// Typed fields of some [`LogEvent`]s beside the detail text (sc-telemetry's event fields), for
/// rules that match on what happened instead of the wording. Class names and counts only:
/// never an entity id, an address or a handle.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventData {
    /// A quantum arrival: the ship's class, and whether it is yours.
    QtArrived { class: String, own: bool },
    /// New ships nearby: how many, the class when it is one ship, the classes (first ten).
    NearbyShip {
        count: u32,
        class: Option<String>,
        classes: Vec<String>,
    },
    /// A zone notice: `armistice`, `monitored`, `ungoverned`, `jurisdiction` or `other`.
    Zone { kind: String },
    /// A corpse's item list: how many items.
    CorpseItems { count: u32 },
    /// A respawn: `died` when a corpse list near you came just before it (the only death rule:
    /// a corpse list alone is not yours).
    Respawned { died: bool },
    /// A vehicle destroyed (`level [a] -> [b]`): its class, whether it is a ship you flew,
    /// `soft` for `b == 1` (disabled; `b >= 2` is lost).
    VehicleDestroyed {
        class: String,
        own: bool,
        soft: bool,
    },
    /// An Arena Commander loading screen (`<rules>` starts with `EA_`): the mode and the map
    /// tokens as the log writes them (`EA_FreeFlight`).
    Arena { mode: String, map: Option<String> },
    /// Refinery work ready to collect: how many orders (1 for the singular notice) and the
    /// station as the notice names it.
    RefineryDone { count: u32, station: String },
    /// An injury notice: `severity` (`minor`, `moderate`, `severe`, `other`), `part` (`head`,
    /// `torso`, `left_arm`, `right_arm`, `left_leg`, `right_leg`, `other`), the part in words
    /// (`left arm`; the notice's own for `other`) and the treatment tier when it has one.
    Injury {
        severity: String,
        part: String,
        part_text: String,
        tier: Option<u32>,
    },
}

/// One line of the Events panel. Never carries an entity id, an address or a handle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogEvent {
    /// Increases by one per event of this reader (stable key for the UI).
    pub seq: u64,
    pub kind: EventKind,
    /// Log time, Unix ms (`None` for a line without a time stamp).
    pub t_ms: Option<i64>,
    pub detail: String,
    /// Typed fields for some kinds ([`EventData`]); `None` for the others.
    pub data: Option<EventData>,
}

/// What the Events and People panels show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameLogView {
    /// `game_log`, or `mock` (synthetic lines, the mock backend).
    pub source: String,
    /// Game.log is there and was read.
    pub found: bool,
    /// New Game.log files seen since the reader started (the game rewrites it on every start).
    pub rotations: u32,
    /// Log time of the last time-stamped line, Unix ms.
    pub last_line_ms: Option<i64>,
    /// When Game.log was last written (its modification time, Unix ms; `None` for the mock or
    /// no file): the log's age says whether the game is still writing.
    pub log_written_ms: Option<i64>,
    pub session: SessionView,
    pub signals: SignalsView,
    /// Oldest first, at most [`EVENTS_CAP`].
    pub events: Vec<LogEvent>,
    /// `None` while the People switch is off (no handle is even kept then).
    pub people: Option<PeopleView>,
    /// The shard stint you are on now ([`stints`]); `None` off a shard.
    pub stint: Option<Stint>,
    /// The join history's revision (the host's [`stints::Store`]): when it moves, the
    /// Sessions panel reads the list again. 0 from [`GameLog::view`].
    pub sessions_rev: u64,
    /// The long-term totals' revision (the host's [`usage::Store`]): when it moves, the Stats
    /// tab reads `telemetry_usage` again. 0 from [`GameLog::view`].
    pub usage_rev: u64,
}

/// An event before it gets its number (what the session and signal folds return).
#[derive(Debug, Clone, PartialEq)]
pub struct Ev {
    pub kind: EventKind,
    pub t: Option<i64>,
    pub detail: String,
    pub data: Option<EventData>,
}

pub(crate) fn ev(kind: EventKind, t: Option<i64>, detail: impl Into<String>) -> Ev {
    Ev {
        kind,
        t,
        detail: detail.into(),
        data: None,
    }
}

impl Ev {
    pub(crate) fn with(mut self, data: EventData) -> Self {
        self.data = Some(data);
        self
    }
}

/// Whether an entity is a ship you flew this Game.log (a seat release, the telemetry
/// vehicle, a route line adopted for it). The ids stay inside the reader: a [`LineHook`] can
/// ask, never list them.
pub struct OwnShipTest<'a>(&'a signals::SignalsState);

impl OwnShipTest<'_> {
    /// `entity`: `CLASS_<id>` as Game.log writes it, or the bare id.
    pub fn is_own(&self, entity: &str) -> bool {
        let id = split_entity(entity).map_or(entity, |(_, id)| id);
        self.0.is_own_id(id)
    }
}

/// A second fold over the same Game.log ([`missions::SharedMissions`]): it sees every line that is
/// not a session line (signal lines included, before the signals fold them), the events of
/// every session line, and every reset of the log. Return `true` when its own state changed
/// (the view is sent again).
pub trait LineHook: Send + std::fmt::Debug {
    /// A non-session line: its body (time stamp cut off), its log time, the own-ship test.
    fn line(&mut self, body: &str, t_ms: Option<i64>, own: &OwnShipTest<'_>) -> bool;
    /// The events of one session line (numbered, as the Events panel gets them); a session line
    /// without an event is not passed on.
    fn session(&mut self, events: &[LogEvent]) -> bool;
    /// The events of one signal line (respawns, vehicles destroyed...), as the Events panel
    /// gets them; called after [`Self::line`] saw the same line. Default: nothing.
    fn signal(&mut self, _events: &[LogEvent]) -> bool {
        false
    }
    /// A new Game.log (rotation, truncation, file gone): start over.
    fn reset(&mut self);
}

/// One line of Game.log as the game wrote it, for a [`LineTap`]: only this module makes one, and
/// `Debug` prints its length, never its text.
#[derive(Clone, PartialEq, Eq)]
pub struct RawLine {
    text: std::sync::Arc<str>,
    start: bool,
    learned: std::sync::Arc<redact::Learned>,
}

impl RawLine {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Is it of the log's start, where the game describes the PC it runs on? That goes from the
    /// first line, or `Log started on`, up to the first line of a login or a loaded level. The
    /// game stamps those lines too, so a time stamp does not tell them apart.
    pub fn is_start(&self) -> bool {
        self.start
    }

    /// The line without what [`redact::redact`] removes, with what the log said up to it.
    pub fn clean(&self, known: &redact::Known) -> Option<redact::CleanLine> {
        redact::redact(&self.text, known, &self.learned)
    }

    /// The first `max` bytes at most, ending between two characters; `None`: it is no longer.
    pub fn cut(&self, max: usize) -> Option<RawLine> {
        (self.text.len() > max).then(|| RawLine {
            text: self.text[..self.text.floor_char_boundary(max)].into(),
            start: self.start,
            learned: self.learned.clone(),
        })
    }
}

impl std::fmt::Debug for RawLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RawLine({} bytes)", self.text.len())
    }
}

/// Every line of the log as it was read, for a reader outside this crate (a sandboxed plugin
/// with the `log` grant). It changes nothing the log keeps. Called on the reader's thread: it
/// must not wait, and its `Debug` must not print a line.
pub trait LineTap: Send + std::fmt::Debug {
    /// One complete line without its line end, its own time stamp (`None`: it has none), and
    /// the events it made.
    fn line(&mut self, line: &RawLine, t_ms: Option<i64>, events: &[LogEvent]);
    /// The lines of one read are all in. `events`: those of no single line (ships nearby that
    /// were held until now).
    fn end(&mut self, events: &[LogEvent]);
    /// Another log starts: a new file, a cut one, or the file is gone.
    fn reset(&mut self);
}

/// Everything read from one Game.log: folds lines, keeps the bounded event list.
#[derive(Debug)]
pub struct GameLog {
    session: session::SessionState,
    signals: signals::SignalsState,
    people: Option<people::PeopleState>,
    stints: stints::Tracker,
    usage: usage::LogTracker,
    /// `None`: nobody asked for them, no amount is read.
    trades: Option<trades::Trades>,
    /// Time of this log's first stamped line.
    first_t: Option<i64>,
    events: VecDeque<LogEvent>,
    seq: u64,
    version: u64,
    last_t: Option<i64>,
    /// Game.log's modification time, Unix ms (from the tail).
    written_ms: Option<i64>,
    /// A line that spans two reads.
    partial: Vec<u8>,
    hook: Option<Box<dyn LineHook>>,
    tap: Option<Box<dyn LineTap>>,
    /// What happened, as counts and times (the `game.log.*` signals).
    marks: marks::Marks,
    place: Option<marks::LogPlace>,
    /// The last jurisdiction entered on this shard (only to tell that it changed).
    jurisdiction: Option<String>,
    watches: watch::Watches,
    /// Still in the log's start ([`RawLine::is_start`]); kept with and without a tap.
    in_start: bool,
    /// For [`RawLine::clean`]; kept with and without a tap, which may come after the login.
    learned: std::sync::Arc<redact::Learned>,
}

/// The game is up when it writes one of these: nothing about the PC is expected after them.
const START_ENDS: [&str; 7] = [
    "<Legacy login response>",
    "<AccountLoginCharacterStatus_Character>",
    "<AccountLoginQueueStatus>",
    "[LegacyLoginQueue] {",
    "<CLoginSession> [CompleteAuthentication]",
    "<Join PU> ",
    "Loading screen for ",
];

/// A line longer than this is not a log line we know: it is dropped.
pub const LINE_MAX: usize = 1 << 20;

impl GameLog {
    /// `people`: keep handles for the People panel (its own switch).
    pub fn new(people: bool) -> Self {
        Self {
            session: session::SessionState::default(),
            signals: signals::SignalsState::default(),
            people: people.then(people::PeopleState::default),
            stints: stints::Tracker::default(),
            usage: usage::LogTracker::default(),
            trades: None,
            first_t: None,
            events: VecDeque::new(),
            seq: 0,
            version: 0,
            last_t: None,
            written_ms: None,
            partial: Vec::new(),
            hook: None,
            tap: None,
            marks: marks::Marks::default(),
            place: None,
            jurisdiction: None,
            watches: watch::Watches::default(),
            in_start: true,
            learned: Default::default(),
        }
    }

    /// Bumped by every change; the host sends the view when it moved.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Install a second fold ([`LineHook`]); it starts from the next line.
    pub fn set_hook(&mut self, hook: Box<dyn LineHook>) {
        self.hook = Some(hook);
    }

    /// Set or remove the [`LineTap`]; it starts from the next line.
    pub fn set_tap(&mut self, tap: Option<Box<dyn LineTap>>) {
        self.tap = tap;
    }

    /// The events after number `seq`, oldest first.
    fn events_after(&self, seq: u64) -> Vec<LogEvent> {
        let from = self.events.partition_point(|e| e.seq <= seq);
        self.events.range(from..).cloned().collect()
    }

    /// The telemetry frame's own vehicle (`vehicle.state.name` / `class_name`), called per
    /// frame: a no-op unless it changed; both empty (on foot) keeps the last ship. The newer of
    /// this and Game.log's last seat release is your ship. True when it changed.
    pub fn set_telemetry_vehicle(&mut self, name: Option<&str>, class_name: Option<&str>) -> bool {
        let changed = self.signals.set_telemetry_vehicle(name, class_name);
        if changed {
            self.version += 1;
        }
        changed
    }

    /// Game.log's modification time (Unix ms), from the tail.
    pub fn set_written(&mut self, ms: Option<i64>) {
        self.written_ms = ms;
    }

    /// Game.log's modification time at the last poll (Unix ms; `None` for the synthetic lines
    /// or before the first poll).
    pub fn written_ms(&self) -> Option<i64> {
        self.written_ms
    }

    /// A new Game.log (rotation, truncation, file gone): everything starts over.
    pub fn reset(&mut self) {
        // The old file ended: a stint still open on it ends with it.
        self.stints.end_log();
        self.usage.end_log();
        if let Some(trades) = &mut self.trades {
            trades.new_log();
        }
        self.first_t = None;
        self.session = session::SessionState::default();
        self.signals.reset_log();
        if let Some(p) = &mut self.people {
            p.reset();
        }
        if let Some(h) = &mut self.hook {
            h.reset();
        }
        if let Some(tap) = &mut self.tap {
            tap.reset();
        }
        self.events.clear();
        self.marks.reset();
        self.watches.reset();
        self.place = None;
        self.jurisdiction = None;
        self.last_t = None;
        self.in_start = true;
        self.learned = Default::default();
        self.partial.clear();
        self.version += 1;
    }

    /// Forget every person seen (the People panel's Clear). Your own handle is kept, so later
    /// lines naming you are still not listed as someone else.
    pub fn clear_people(&mut self) {
        if let Some(p) = &mut self.people {
            p.clear();
            self.version += 1;
        }
    }

    /// Every handle held in memory (yours and other people's), for the diagnostics redaction.
    pub fn handles(&self) -> Vec<String> {
        self.people
            .as_ref()
            .map(|p| p.all_names())
            .unwrap_or_default()
    }

    /// The user's watches, from the next line on.
    pub fn set_watches(&mut self, defs: &[starorg_core::telemetry::watches::LogWatch]) {
        self.watches.set(defs);
    }

    /// The shard's id the player is on now, and since when: `None` in the menu, after a disconnect
    /// until the next join, and in an arena match.
    pub fn server_now(&self) -> Option<(&str, Option<i64>)> {
        let on = self.place == Some(marks::LogPlace::Game);
        let shard = self.session.brief().shard.as_deref().filter(|_| on)?;
        Some((shard, self.session.shard_ms()))
    }

    /// The login queue's own estimate (s), while the player waits in it.
    pub fn queue_eta_s(&self) -> Option<i64> {
        self.session.brief().queue_eta_s
    }

    /// Counts, times and states only ([`marks`]): nothing of it names anything.
    pub fn log_now(&self) -> marks::LogNow {
        let s = self.session.brief();
        marks::LogNow {
            place: self.place,
            joined_ms: s
                .joined_ms
                .filter(|_| self.place == Some(marks::LogPlace::Game)),
            queue_position: s.queue_position,
            ships_nearby: self.signals.nearby_count(),
            disconnects: s.disconnects,
            injuries: self.signals.injuries_summary(self.last_t),
            marks: self.marks.clone(),
            watches: self.watches.now(),
        }
    }

    fn mark(&mut self, kept: &[LogEvent]) {
        use marks::LogPlace;
        for e in kept {
            if let Some(m) = marks::Mark::of(e) {
                self.marks.hit(m, e.t_ms);
            }
            self.place = match (e.kind, &e.data) {
                (EventKind::LogStarted, _) => None,
                (EventKind::SessionJoin, _) => Some(LogPlace::Game),
                // A match server's shard is not the Persistent Universe.
                (EventKind::SessionShardChange, _) if self.place != Some(LogPlace::Arena) => {
                    Some(LogPlace::Game)
                }
                (EventKind::SessionSystem, Some(EventData::Arena { .. })) => Some(LogPlace::Arena),
                (EventKind::SessionSystem, _) if e.detail == "Main menu" => Some(LogPlace::Menu),
                (
                    EventKind::SessionLeave
                    | EventKind::SessionDisconnect
                    | EventKind::SessionDropped,
                    _,
                ) => Some(LogPlace::Menu),
                _ => continue,
            };
            self.jurisdiction = None;
        }
    }

    /// Number and keep `evs`; returns them as kept.
    fn push(&mut self, evs: Vec<Ev>) -> Vec<LogEvent> {
        let mut out = Vec::with_capacity(evs.len());
        for e in evs {
            self.seq += 1;
            let le = LogEvent {
                seq: self.seq,
                kind: e.kind,
                t_ms: e.t,
                detail: e.detail,
                data: e.data,
            };
            out.push(le.clone());
            self.events.push_back(le);
            while self.events.len() > EVENTS_CAP {
                self.events.pop_front();
            }
            self.version += 1;
        }
        out
    }

    /// Raw bytes as read from the file: complete lines are folded, a partial last line waits
    /// for the next read.
    pub fn feed_bytes(&mut self, data: &[u8]) {
        let mut rest = data;
        while let Some(nl) = memchr::memchr(b'\n', rest) {
            let (line, tail) = rest.split_at(nl);
            rest = &tail[1..];
            if self.partial.is_empty() {
                self.fold_line(&String::from_utf8_lossy(line));
            } else {
                let mut l = std::mem::take(&mut self.partial);
                l.extend_from_slice(line);
                if l.len() <= LINE_MAX {
                    self.fold_line(&String::from_utf8_lossy(&l));
                }
            }
        }
        self.partial.extend_from_slice(rest);
        if self.partial.len() > LINE_MAX {
            // Not a log line; the rest of it is skipped as junk when the newline comes.
            self.partial.clear();
        }
    }

    /// One Game.log line (CRLF and a UTF-8 BOM are fine).
    pub fn fold_line(&mut self, line: &str) {
        let line = line
            .trim_end_matches(['\r', '\n'])
            .trim_start_matches('\u{feff}');
        let before = self.seq;
        if self.in_start && START_ENDS.iter().any(|mark| line.contains(mark)) {
            self.in_start = false;
        }
        self.fold(line);
        redact::Learned::learn(&mut self.learned, line);
        if self.tap.is_some() {
            let events = self.events_after(before);
            let t = split_ts(line).0.and_then(parse_ts);
            if let Some(tap) = &mut self.tap {
                let line = RawLine {
                    text: line.into(),
                    start: self.in_start,
                    learned: self.learned.clone(),
                };
                tap.line(&line, t, &events);
            }
        }
    }

    fn fold(&mut self, line: &str) {
        let mut changed = false;
        if let Some(p) = &mut self.people {
            changed |= p.feed(line);
        }
        let (ts, body) = split_ts(line);
        let t = ts.and_then(parse_ts);
        if t.is_some() && t != self.last_t {
            self.last_t = t;
        }
        self.stints.saw(t);
        self.usage.saw(t);
        self.watches.line(body, t.or(self.last_t));
        self.first_t = self.first_t.or(t);
        if let Some(trades) = &mut self.trades {
            trades.line(body, t.or(self.last_t), self.first_t);
        }
        // Before the session fold: a disconnect line's node belongs to the stint it ends.
        if let Some(h) = stints::node_hash(body) {
            self.stints.node(h, t);
        }
        if let Some(evs) = self.session.apply(body, t) {
            self.stints.observe(&evs, &self.session, t);
            let started = evs.iter().any(|e| e.kind == EventKind::LogStarted);
            if started {
                self.in_start = true;
                self.learned = Default::default();
                // A new launch: identity, people and signals of the old one are history.
                if let Some(p) = &mut self.people {
                    p.reset();
                }
                self.signals.reset_log();
                self.marks.reset();
            } else if evs.iter().any(|e| {
                matches!(
                    e.kind,
                    EventKind::SessionJoin
                        | EventKind::SessionShardChange
                        | EventKind::SessionLeave
                )
            }) {
                self.signals.reset_shard();
                if evs.iter().any(|e| e.kind == EventKind::SessionLeave) {
                    self.signals.clear_injuries();
                }
                if let Some(p) = &mut self.people {
                    p.clear_nearby();
                }
            }
            self.version += 1;
            let kept = self.push(evs);
            self.mark(&kept);
            self.usage
                .session(&kept, self.session.view().log_started.as_deref());
            if !kept.is_empty()
                && let Some(h) = &mut self.hook
            {
                h.session(&kept);
            }
            return;
        }
        if missions::is_join_match(body) {
            self.usage.join_match(t);
            self.place = Some(marks::LogPlace::Arena);
        }
        if let Some(h) = &mut self.hook {
            changed |= h.line(body, t, &OwnShipTest(&self.signals));
        }
        let calls = self.signals.atc_calls();
        if let Some(evs) = self.signals.apply(body, t) {
            self.version += 1;
            let kept = self.push(evs);
            self.mark(&kept);
            if self.signals.atc_calls() != calls {
                self.marks.hit(marks::Mark::AtcCalled, t);
            }
            if let Some(j) = self.signals.jurisdiction()
                && self.jurisdiction.as_deref() != Some(j)
            {
                // The first one of a shard is where you are, not a change.
                if self.jurisdiction.replace(j.to_owned()).is_some() {
                    self.marks.hit(marks::Mark::JurisdictionChanged, t);
                }
            }
            self.usage.signal(&kept);
            if !kept.is_empty()
                && let Some(h) = &mut self.hook
            {
                h.signal(&kept);
            }
            return;
        }
        if changed {
            self.version += 1;
        }
    }

    /// End of a poll: queued nearby sightings (at most one event a second of `now_ms`, wall
    /// time) and a corpse list that got no line this poll.
    pub fn end_poll(&mut self, now_ms: i64) {
        let evs = self.signals.drain(now_ms);
        let kept = self.push(evs);
        if let Some(tap) = &mut self.tap {
            tap.end(&kept);
        }
    }

    /// Shard stints that ended since the last call (for the join history), oldest first.
    pub fn drain_stints(&mut self) -> Vec<Stint> {
        self.stints.drain()
    }

    /// Read commodity trades ([`trades`]) from the next line on, or stop and forget them.
    pub fn set_trades(&mut self, on: bool) {
        if on {
            self.trades.get_or_insert_default();
        } else {
            self.trades = None;
        }
    }

    /// The commodity trades seen; `None` while they are off. They hold amounts: ask the player
    /// before one leaves this PC.
    pub fn trades(&self) -> Option<&trades::Trades> {
        self.trades.as_ref()
    }

    /// What the long-term totals gained since the last call ([`usage::LogTracker::drain`]).
    pub fn drain_usage(&mut self) -> Vec<usage::Piece> {
        self.usage.drain()
    }

    /// One line on where the player is, as the app's `whereText` (app/src/lib/telemetry.ts) words
    /// it from the whole view: system, the route's start, the ATC last hailed, zone. `None` when
    /// the log told nothing yet. Reads a few fields, builds no view.
    pub fn where_line(&self) -> Option<String> {
        self.signals
            .where_line(self.session.brief().system.as_deref())
    }

    pub fn view(&self, source: &str, found: bool, rotations: u32) -> GameLogView {
        GameLogView {
            source: source.into(),
            found,
            rotations,
            last_line_ms: self.last_t,
            log_written_ms: self.written_ms,
            session: self.session.view(),
            signals: self.signals.view(self.last_t),
            events: self.events.iter().cloned().collect(),
            people: self.people.as_ref().map(people::PeopleState::view),
            stint: self.stints.current(),
            sessions_rev: 0,
            usage_rev: 0,
        }
    }
}

/// `<2026-11-21T12:34:56.789Z> body` -> (time stamp, body); a line without one is all body.
pub(crate) fn split_ts(line: &str) -> (Option<&str>, &str) {
    // The first line of a file can start with a byte order mark.
    let line = line.strip_prefix('\u{FEFF}').unwrap_or(line);
    if let Some(rest) = line.strip_prefix('<')
        && rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && let Some(end) = rest.find('>')
        && end <= 40
    {
        let body = &rest[end + 1..];
        return (Some(&rest[..end]), body.strip_prefix(' ').unwrap_or(body));
    }
    (None, line)
}

/// `2026-11-21T12:34:56.789Z` (UTC, as Game.log writes it) -> Unix ms.
pub fn parse_ts(ts: &str) -> Option<i64> {
    let b = ts.as_bytes();
    if !ts.is_ascii()
        || b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = &ts[r];
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let frac = ts[19..].strip_suffix('Z')?;
    let ms = match frac.strip_prefix('.') {
        None if frac.is_empty() => 0,
        None => return None,
        Some(f) if !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()) => {
            let f3: String = f.chars().chain("00".chars()).take(3).collect();
            f3.parse::<i64>().ok()?
        }
        Some(_) => return None,
    };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some((days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s) * 1000 + ms)
}

/// Days since 1970-01-01 (proleptic Gregorian; H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The text between `start` and the next `end` after it.
pub(crate) fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let at = s.find(start)? + start.len();
    let rest = &s[at..];
    Some(&rest[..rest.find(end)?])
}

/// `RSI_Perseus_000000000001` -> (`RSI_Perseus`, `000000000001`): a class name followed by an
/// entity id of six digits or more. `None` without one.
pub(crate) fn split_entity(ent: &str) -> Option<(&str, &str)> {
    let (cls, id) = ent.rsplit_once('_')?;
    let ok_cls = cls.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && cls.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let ok_id = id.len() >= 6 && id.bytes().all(|c| c.is_ascii_digit());
    (ok_cls && ok_id).then_some((cls, id))
}

/// Class name for people: underscores to spaces.
pub(crate) fn display_class(cls: &str) -> String {
    cls.split('_')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
