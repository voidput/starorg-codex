//! Long-term play totals (docs/plans/specs/telemetry-xeon-port.md, package D): time at the
//! main menu and in Arena Commander, launches and matches from Game.log, and seat time and
//! flights per ship from the live frames and Game.log. A port of sc-telemetry's `statsdb.py`
//! (`seat_time`, `ship_uses`) and `missions.py` (`on_ship`, `_new_session`, `_enter_arena`,
//! `_leave_pu`), kept as one small JSON file instead of a database.
//!
//! - [`LogTracker`] (pure, inside [`super::GameLog`]): the menu runs from `Log started` or a
//!   leave (back at the menu, a disconnect) to the next join or arena entry; the arena from an
//!   `EA_` loading screen or a `<Join Match>` line (each `Join Match` is a new match) to the
//!   next leave or join. Times are log times. An interval still open is reported up to the
//!   log's last line at every [`LogTracker::drain`] (the store keeps only what is new); one
//!   longer than [`SPAN_MAX_MS`] is dropped whole. A seat release (`ClearDriver`, the
//!   `VehicleReleased` event) is one flight of that class as pilot.
//! - [`SeatClock`] (pure): on each live frame with a ship class and a seat of pilot, gunner or
//!   crew, the time since the previous such frame, when it is over 0 and at most
//!   [`SEAT_GAP_MAX_MS`], goes to that (class, role, seat) row. Live frames of the game only:
//!   never the mock generator, never a replay (the host decides).
//! - [`Store`]: `<data>/telemetry/sessions/usage.json` beside the join history, at most
//!   [`MAX_SHIPS`] rows and [`MAX_FILE_BYTES`] (the least used rows go first), written through a
//!   temporary file and a rename at most once a minute ([`SAVE_EVERY_MS`]) and when the stream
//!   ends. A file that does not parse is set aside as [`BAD_NAME`]; one of a newer format is
//!   shown, never written. Reading the same Game.log again adds nothing: per log (its
//!   `Log started` text) the store keeps how far it counted. Nothing before `since_ms` (the
//!   file's start, or the last Clear) is counted. No player name, balance, amount or shard id.

use super::{EventKind, LogEvent};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One interval longer than this is dropped (a log left open for days is not play time).
pub const SPAN_MAX_MS: i64 = 24 * 3600 * 1000;
/// Two seated frames further apart than this add nothing (sc-telemetry's 5 s).
pub const SEAT_GAP_MAX_MS: i64 = 5_000;
/// Ship rows kept at most (the least used go first).
pub const MAX_SHIPS: usize = 300;
/// The file stays under this (the least used rows go first).
pub const MAX_FILE_BYTES: usize = 256 << 10;
/// Logs whose counted position is remembered (the oldest go first).
pub const MAX_LOGS: usize = 64;
/// Changes are written at most this often (and when the stream ends).
pub const SAVE_EVERY_MS: i64 = 60_000;
/// The file's name (beside the join history's `history.json`).
pub const FILE_NAME: &str = "usage.json";
/// Where a file that cannot be read is set aside (before a new one is written).
pub const BAD_NAME: &str = "usage.json.bad";
/// The file format written (a newer one is left alone).
pub const FORMAT: u32 = 1;
/// Longest class or seat text kept (characters).
const TEXT_MAX: usize = 64;

/// Time in one ship class, in one role and seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShipUse {
    /// The game's class name (`MOCK_Fighter`).
    pub class: String,
    /// `pilot`, `gunner` or `crew`.
    pub role: String,
    /// The seat's label (`Copilot`, `Turret Top`); `None` when the frame gave none.
    pub seat: Option<String>,
    pub seconds: f64,
    /// Times you left the pilot seat of this class (on its pilot row only).
    pub flights: u32,
}

/// The totals as served.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// When the file started, or was last cleared (wall time, Unix ms).
    pub since_ms: Option<i64>,
    /// Game starts (`Log started`) seen by the live reader.
    pub launches: u32,
    pub menu_s: f64,
    pub arena_s: f64,
    pub arena_matches: u32,
    pub ships: Vec<ShipUse>,
}

/// What an interval is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Menu,
    Arena,
}

/// One thing the log tracker saw, tagged with its log (`Log started` text).
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// The game started (`t`: the line's log time).
    Launch { log: String, t: i64 },
    /// Time at the menu or in the arena (log times); an open one is reported again, longer.
    Span {
        log: String,
        kind: Span,
        start_ms: i64,
        end_ms: i64,
    },
    /// An Arena Commander match started.
    Match { log: String, t: i64 },
    /// You left the pilot seat of `class`.
    Flight { log: String, class: String, t: i64 },
}

/// Folds Game.log's session events into [`Piece`]s. Memory only.
#[derive(Debug, Default)]
pub struct LogTracker {
    /// The current log's `Log started` text (nothing is counted before one is read).
    log: Option<String>,
    open: Option<(Span, i64)>,
    last_t: Option<i64>,
    /// `Log started` carries no time stamp in the real log: the launch and the menu start at the
    /// next time-stamped line.
    pending_launch: bool,
    out: Vec<Piece>,
}

impl LogTracker {
    /// A line was read (before its session events, if any).
    pub fn saw(&mut self, t: Option<i64>) {
        let Some(t) = t else { return };
        self.last_t = Some(self.last_t.map_or(t, |l| l.max(t)));
        if self.pending_launch {
            self.launch(t);
        }
    }

    fn launch(&mut self, t: i64) {
        self.pending_launch = false;
        if let Some(log) = &self.log {
            self.out.push(Piece::Launch {
                log: log.clone(),
                t,
            });
        }
        self.start(Span::Menu, Some(t));
    }

    fn close(&mut self, t: Option<i64>) {
        let Some((kind, start)) = self.open.take() else {
            return;
        };
        if let (Some(log), Some(end)) = (&self.log, t.or(self.last_t)) {
            push_span(&mut self.out, log, kind, start, end);
        }
    }

    fn start(&mut self, kind: Span, t: Option<i64>) {
        if self.open.is_some_and(|(k, _)| k == kind) {
            return;
        }
        self.close(t);
        self.open = t.map(|t| (kind, t));
    }

    fn enter_arena(&mut self, t: Option<i64>, new_match: bool) {
        let in_arena = self.open.is_some_and(|(k, _)| k == Span::Arena);
        if in_arena && !new_match {
            return;
        }
        self.close(t);
        self.open = t.map(|t| (Span::Arena, t));
        if let (Some(log), Some(t)) = (&self.log, t) {
            self.out.push(Piece::Match {
                log: log.clone(),
                t,
            });
        }
    }

    /// The events of one session line; `log_started`: the session's `Log started` text after it.
    pub fn session(&mut self, evs: &[LogEvent], log_started: Option<&str>) {
        for e in evs {
            let t = e.t_ms;
            match e.kind {
                EventKind::LogStarted => {
                    self.close(self.last_t);
                    self.log = log_started.map(str::to_owned);
                    match t {
                        Some(t) => self.launch(t),
                        None => self.pending_launch = true,
                    }
                }
                EventKind::SessionJoin | EventKind::SessionShardChange => {
                    // A match server's shard id is not a join of the PU.
                    if e.kind == EventKind::SessionShardChange
                        && self.open.is_some_and(|(k, _)| k == Span::Arena)
                    {
                        continue;
                    }
                    self.close(t);
                }
                EventKind::SessionSystem
                    if matches!(e.data, Some(super::EventData::Arena { .. })) =>
                {
                    self.enter_arena(t, false);
                }
                EventKind::SessionSystem if e.detail == "Main menu" => self.start(Span::Menu, t),
                EventKind::SessionLeave
                | EventKind::SessionDisconnect
                | EventKind::SessionDropped => self.start(Span::Menu, t),
                _ => {}
            }
        }
    }

    /// A `<Join Match>` line (an Arena Commander match): a new match starts.
    pub fn join_match(&mut self, t: Option<i64>) {
        self.enter_arena(t, true);
    }

    /// Signal events: a seat release is a flight of its class.
    pub fn signal(&mut self, evs: &[LogEvent]) {
        for e in evs {
            if e.kind != EventKind::VehicleReleased {
                continue;
            }
            // `Left the pilot seat of <class with spaces>`: the class back with underscores.
            let Some(name) = e.detail.strip_prefix("Left the pilot seat of ") else {
                continue;
            };
            let class = name.replace(' ', "_");
            if let (Some(log), Some(t)) = (&self.log, e.t_ms)
                && !class.is_empty()
            {
                self.out.push(Piece::Flight {
                    log: log.clone(),
                    class: cap(&class),
                    t,
                });
            }
        }
    }

    /// The log ended (rotation, the file gone): an open interval ends at its last line.
    pub fn end_log(&mut self) {
        self.close(self.last_t);
        self.log = None;
        self.last_t = None;
        self.pending_launch = false;
    }

    /// What was seen since the last call, with the open interval up to the last line read.
    pub fn drain(&mut self) -> Vec<Piece> {
        let mut out = std::mem::take(&mut self.out);
        if let (Some((kind, start)), Some(log), Some(end)) = (self.open, &self.log, self.last_t) {
            push_span(&mut out, log, kind, start, end);
        }
        out
    }
}

fn push_span(out: &mut Vec<Piece>, log: &str, kind: Span, start_ms: i64, end_ms: i64) {
    if end_ms > start_ms && end_ms - start_ms <= SPAN_MAX_MS {
        out.push(Piece::Span {
            log: log.to_owned(),
            kind,
            start_ms,
            end_ms,
        });
    }
}

fn cap(s: &str) -> String {
    s.chars().take(TEXT_MAX).collect()
}

/// A ship row's key: class, role, seat.
pub type SeatKey = (String, String, Option<String>);

/// The seat time of live frames: the previous seated frame's time.
#[derive(Debug, Default)]
pub struct SeatClock {
    last: Option<i64>,
}

impl SeatClock {
    /// A live frame at `at_ms` (wall time) with its seat (`None`: not seated in a ship) ->
    /// the milliseconds to add to that seat's row, if any.
    pub fn frame(&mut self, at_ms: i64, seat: Option<&SeatKey>) -> Option<i64> {
        if seat.is_none() {
            self.last = None;
            return None;
        }
        let prev = self.last.replace(at_ms);
        prev.map(|p| at_ms - p)
            .filter(|d| *d > 0 && *d <= SEAT_GAP_MAX_MS)
    }

    /// The stream ended: the next frame starts over.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// The seat of a live frame for [`SeatClock`]: a ship class and a role of `pilot`, `gunner`
/// or `crew` (else `None`).
pub fn seat_key(class: Option<&str>, role: &str, seat: Option<&str>) -> Option<SeatKey> {
    let class = class.filter(|c| !c.is_empty())?;
    matches!(role, "pilot" | "gunner" | "crew").then(|| {
        (
            cap(class),
            role.to_owned(),
            seat.filter(|s| !s.is_empty()).map(cap),
        )
    })
}

/// How far one log was counted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct LogMark {
    log: String,
    /// Menu and arena time is counted up to here (log time).
    to_ms: i64,
    launch: bool,
    /// The newest match and flight counted (log time).
    match_ms: i64,
    flight_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Doc {
    #[serde(default)]
    format: u32,
    #[serde(flatten)]
    usage: Usage,
    /// Oldest first.
    #[serde(default)]
    logs: Vec<LogMark>,
}

/// The totals: a file in the data folder, or memory only (`dir` `None`: the mock).
#[derive(Debug)]
pub struct Store {
    dir: Option<PathBuf>,
    doc: Doc,
    loaded: bool,
    frozen: bool,
    set_aside: bool,
    /// Changed since the last write.
    dirty: bool,
    saved_ms: Option<i64>,
    clock: SeatClock,
    /// Bumped at every write and Clear (the Stats tab reads again).
    pub revision: u64,
    pub error: Option<String>,
}

impl Store {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            doc: Doc {
                format: FORMAT,
                ..Doc::default()
            },
            loaded: false,
            frozen: false,
            set_aside: false,
            dirty: false,
            saved_ms: None,
            clock: SeatClock::default(),
            revision: 0,
            error: None,
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE_NAME))
    }

    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Some(p) = self.path() else { return };
        match std::fs::read(&p) {
            Ok(b) => match serde_json::from_slice::<Doc>(&b) {
                Ok(d) => {
                    self.frozen = d.format > FORMAT;
                    if self.frozen {
                        self.error = Some(format!(
                            "{} was written by a newer version of the app (format {}); it is shown but not changed",
                            p.display(),
                            d.format
                        ));
                    }
                    self.doc = d;
                    self.doc.format = self.doc.format.max(FORMAT);
                }
                Err(e) => {
                    self.set_aside = true;
                    self.error = Some(format!(
                        "{} is not a usage file ({e}); it is kept as {BAD_NAME} when a new one is written",
                        p.display()
                    ));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => self.error = Some(format!("cannot read {}: {e}", p.display())),
        }
    }

    /// The totals now (what is not written yet included).
    pub fn usage(&mut self) -> Usage {
        self.load();
        self.doc.usage.clone()
    }

    /// The file starts counting at `now_ms` (wall time) if it has not yet.
    fn begin(&mut self, now_ms: i64) -> i64 {
        self.load();
        *self.doc.usage.since_ms.get_or_insert(now_ms)
    }

    fn mark(&mut self, log: &str) -> &mut LogMark {
        if let Some(i) = self.doc.logs.iter().position(|m| m.log == log) {
            return &mut self.doc.logs[i];
        }
        self.doc.logs.push(LogMark {
            log: log.to_owned(),
            ..LogMark::default()
        });
        let over = self.doc.logs.len().saturating_sub(MAX_LOGS);
        self.doc.logs.drain(..over);
        self.doc.logs.last_mut().expect("just pushed")
    }

    /// Count what the log tracker saw (`now_ms`: wall time, for a file that starts now). A
    /// piece before `since_ms` or already counted for its log adds nothing. True when anything
    /// changed.
    pub fn apply(&mut self, pieces: Vec<Piece>, now_ms: i64) -> bool {
        if pieces.is_empty() {
            return false;
        }
        let since = self.begin(now_ms);
        let mut changed = false;
        for p in pieces {
            match p {
                Piece::Launch { log, t } => {
                    let m = self.mark(&log);
                    if !m.launch && t > since {
                        m.launch = true;
                        self.doc.usage.launches += 1;
                        changed = true;
                    } else {
                        m.launch = true;
                    }
                }
                Piece::Span {
                    log,
                    kind,
                    start_ms,
                    end_ms,
                } => {
                    let m = self.mark(&log);
                    let from = start_ms.max(m.to_ms).max(since);
                    if end_ms > from {
                        m.to_ms = end_ms;
                        let s = (end_ms - from) as f64 / 1000.0;
                        match kind {
                            Span::Menu => self.doc.usage.menu_s += s,
                            Span::Arena => self.doc.usage.arena_s += s,
                        }
                        changed = true;
                    }
                }
                Piece::Match { log, t } => {
                    let m = self.mark(&log);
                    if t > m.match_ms && t > since {
                        m.match_ms = t;
                        self.doc.usage.arena_matches += 1;
                        changed = true;
                    }
                }
                Piece::Flight { log, class, t } => {
                    let m = self.mark(&log);
                    if t > m.flight_ms && t > since {
                        m.flight_ms = t;
                        self.pilot_row(&class).flights += 1;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.cap_rows();
            self.dirty = true;
        }
        changed
    }

    /// The class's pilot row with the most time (a new one without a seat when it has none).
    fn pilot_row(&mut self, class: &str) -> &mut ShipUse {
        let ships = &mut self.doc.usage.ships;
        let best = ships
            .iter()
            .enumerate()
            .filter(|(_, s)| s.class == class && s.role == "pilot")
            .max_by(|a, b| a.1.seconds.total_cmp(&b.1.seconds))
            .map(|(i, _)| i);
        let i = best.unwrap_or_else(|| {
            ships.push(ShipUse {
                class: class.to_owned(),
                role: "pilot".into(),
                seat: None,
                seconds: 0.0,
                flights: 0,
            });
            ships.len() - 1
        });
        &mut ships[i]
    }

    /// A live frame of the game at `at_ms` (wall time) with its seat ([`seat_key`]): the time
    /// since the previous seated frame goes to that row ([`SeatClock`]). True when time was added.
    pub fn frame(&mut self, at_ms: i64, seat: Option<SeatKey>) -> bool {
        let Some(ms) = self.clock.frame(at_ms, seat.as_ref()) else {
            return false;
        };
        let Some((class, role, seat)) = seat else {
            return false;
        };
        self.begin(at_ms);
        let ships = &mut self.doc.usage.ships;
        match ships
            .iter_mut()
            .find(|s| s.class == class && s.role == role && s.seat == seat)
        {
            Some(r) => r.seconds += ms as f64 / 1000.0,
            None => {
                ships.push(ShipUse {
                    class,
                    role,
                    seat,
                    seconds: ms as f64 / 1000.0,
                    flights: 0,
                });
                self.cap_rows();
            }
        }
        self.dirty = true;
        true
    }

    /// The least used rows go past [`MAX_SHIPS`].
    fn cap_rows(&mut self) {
        let ships = &mut self.doc.usage.ships;
        if ships.len() <= MAX_SHIPS {
            return;
        }
        sort_ships(ships);
        ships.truncate(MAX_SHIPS);
    }

    /// Write when changed and the last write is [`SAVE_EVERY_MS`] old (`now_ms`: wall time).
    pub fn tick(&mut self, now_ms: i64) {
        if self.dirty && self.saved_ms.is_none_or(|s| now_ms - s >= SAVE_EVERY_MS) {
            self.saved_ms = Some(now_ms);
            self.flush();
        }
    }

    /// Write what changed now (the stream ended, the reader stopped).
    pub fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.revision += 1;
        self.save();
    }

    /// The stream ended: the seat clock starts over and what changed is written.
    pub fn end_stream(&mut self) {
        self.clock.reset();
        self.flush();
    }

    /// Forget everything as of `now_ms` (wall time): counting starts again from then.
    pub fn clear(&mut self, now_ms: i64) {
        self.load();
        self.doc.usage = Usage {
            since_ms: Some(now_ms),
            ..Usage::default()
        };
        self.doc.logs.clear();
        self.clock.reset();
        self.dirty = false;
        self.revision += 1;
        self.save();
    }

    /// Synthetic totals (the mock backend; ignored with a folder).
    pub fn seed(&mut self, usage: Usage) {
        if self.dir.is_none() {
            self.loaded = true;
            self.doc.usage = usage;
            self.revision += 1;
        }
    }

    /// The bytes the file holds (or would hold, for the mock's storage row); 0 while nothing
    /// is counted (a fresh or cleared file).
    pub fn bytes(&mut self) -> u64 {
        self.load();
        let u = &self.doc.usage;
        if u.launches == 0
            && u.arena_matches == 0
            && u.menu_s == 0.0
            && u.arena_s == 0.0
            && u.ships.is_empty()
        {
            return 0;
        }
        serde_json::to_vec(&self.doc).map_or(0, |v| v.len() as u64)
    }

    fn save(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if self.frozen {
            return;
        }
        if self.set_aside {
            match std::fs::rename(dir.join(FILE_NAME), dir.join(BAD_NAME)) {
                Ok(()) => self.set_aside = false,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.set_aside = false,
                Err(e) => {
                    self.error = Some(format!(
                        "cannot set {} aside: {e}; it is not replaced",
                        dir.join(FILE_NAME).display()
                    ));
                    return;
                }
            }
        }
        let mut text = match serde_json::to_vec(&self.doc) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        while text.len() > MAX_FILE_BYTES && !self.doc.usage.ships.is_empty() {
            let ships = &mut self.doc.usage.ships;
            sort_ships(ships);
            let keep = ships.len() - (ships.len() / 10).max(1);
            ships.truncate(keep);
            text = serde_json::to_vec(&self.doc).unwrap_or_default();
        }
        self.error = super::stints::write_atomic(&dir, FILE_NAME, &text)
            .err()
            .map(|e| format!("cannot write {}: {e}", dir.join(FILE_NAME).display()));
    }
}

/// Most used first: seconds, then flights.
fn sort_ships(ships: &mut [ShipUse]) {
    ships.sort_by(|a, b| {
        b.seconds
            .total_cmp(&a.seconds)
            .then(b.flights.cmp(&a.flights))
    });
}

#[cfg(test)]
mod tests;
