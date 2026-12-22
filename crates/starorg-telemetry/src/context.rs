//! Debounced game context: what the player is doing (offline, loading, menu, on foot, EVA,
//! pilot, gunner, crew), in which kind of vehicle and master mode. A port of sc-telemetry's
//! `context.py` (same owner, MIT), itself a port of the OpenDeck plugin's `context.js`.
//!
//! - [`context_of`]: one frame read as a [`Context`]. Not live: `offline`; `game.state`
//!   `GAME_STATE_LOADING` / `GAME_STATE_FRONT_END`: `loading` / `menu`; no actor yet:
//!   `loading`; a vehicle, a crew role or a turret: the seat's role; else `eva` or `onfoot` by
//!   locomotion. The crew role known for a vehicle sticks while `crew_role` reads
//!   `UNSPECIFIED` for a few frames after taking a seat.
//! - [`ContextTracker`]: a new reading must hold [`HOLD_S`] before it is committed, going
//!   offline [`OFFLINE_HOLD_S`] (a short gap should not bounce the screen); leaving offline,
//!   loading or menu applies at once. Within [`FAST_S`] of a seat, spawn or death event of the
//!   frame ([`FrameEvents`]) a strong reading in the event's direction commits at once.
//! - [`FrameEvents`]: the frame's own game events (`events.events[].type`) as new events with
//!   increasing ids. The game repeats one event on about three frames in a row: an occurrence
//!   is new only beyond what the previous frame carried.
//!
//! Pure and clock-injected (`now` in Unix seconds). Nothing here keeps an entity id: the ship
//! is a class name, or the entity name with its trailing id cut off, letters, digits, `_` and
//! `-` only. Whether the current game build sends frame events at all is not verified; without
//! them the tracker works on the plain hold.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// A new context must be stable this long (seconds) before it is committed.
pub const HOLD_S: f64 = 1.5;
/// Going offline waits longer: a short gap should not bounce the screen.
pub const OFFLINE_HOLD_S: f64 = 5.0;
/// After an enter or leave seat event (and spawn, death), strong readings commit at once for
/// this long.
pub const FAST_S: f64 = 2.0;
/// Frame events kept (newest first).
pub const EVENTS_MAX: usize = 50;

const FAST_EVENTS: [&str; 6] = [
    "ACTOR_ENTER_SEAT",
    "ACTOR_LEAVE_SEAT",
    "ACTOR_SPAWN",
    "ACTOR_RESPAWN",
    "ACTOR_DEAD",
    "ACTOR_DOWNED",
];
const CLEAR_ROLE_EVENTS: [&str; 4] = [
    "ACTOR_LEAVE_SEAT",
    "ACTOR_SPAWN",
    "ACTOR_RESPAWN",
    "ACTOR_DEAD",
];

/// What the player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Offline,
    Loading,
    Menu,
    Onfoot,
    Eva,
    Pilot,
    Gunner,
    Crew,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Offline => "offline",
            Mode::Loading => "loading",
            Mode::Menu => "menu",
            Mode::Onfoot => "onfoot",
            Mode::Eva => "eva",
            Mode::Pilot => "pilot",
            Mode::Gunner => "gunner",
            Mode::Crew => "crew",
        }
    }

    fn seated(self) -> bool {
        matches!(self, Mode::Pilot | Mode::Gunner | Mode::Crew)
    }

    /// Not in the game world: leaving one applies at once.
    fn idle(self) -> bool {
        matches!(self, Mode::Offline | Mode::Loading | Mode::Menu)
    }

    fn role(s: &str) -> Option<Mode> {
        match s {
            "PILOT" => Some(Mode::Pilot),
            "GUNNER" => Some(Mode::Gunner),
            "CREW" => Some(Mode::Crew),
            _ => None,
        }
    }
}

/// One reading: the mode, and in a vehicle its type (`ship`, `ground`, `gravlev`, `boat`), its
/// class and its master mode (`nav`, `scm`, `stealth`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Context {
    pub mode: Mode,
    pub vehicle_type: Option<String>,
    pub ship: Option<String>,
    pub master: Option<String>,
}

impl Context {
    fn of(mode: Mode) -> Self {
        Self {
            mode,
            vehicle_type: None,
            ship: None,
            master: None,
        }
    }
}

/// The committed context and since when (Unix seconds; `None` before the first commit).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextView {
    pub mode: Mode,
    pub vehicle_type: Option<String>,
    pub ship: Option<String>,
    pub master: Option<String>,
    pub since: Option<f64>,
}

/// [`context_of`]'s answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub ctx: Context,
    /// May commit at once inside an event's window (weak: a vehicle with no crew role yet).
    pub strong: bool,
    /// The vehicle's entity name (kept in memory only, for the role memo; never shown).
    pub vehicle_name: String,
    /// The role to remember for this vehicle, if any.
    pub role: Option<Mode>,
}

/// The role last known for a vehicle (by its entity name).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Memo {
    pub role: Option<Mode>,
    pub vehicle_name: String,
}

fn get<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |v, k| v.as_object()?.get(k))
}

/// The part after `prefix`, or "" when `v` is not a string with it.
fn tail<'a>(v: Option<&'a Value>, prefix: &str) -> &'a str {
    v.and_then(Value::as_str)
        .and_then(|s| s.strip_prefix(prefix))
        .unwrap_or("")
}

fn nonempty(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// `TEST_Ship_100000000001` -> `TEST_Ship` (an id of 6 digits or more; 8-digit ids exist).
pub fn strip_entity_id(s: &str) -> &str {
    if let Some(i) = s.rfind('_') {
        let d = &s[i + 1..];
        if d.len() >= 6 && d.bytes().all(|b| b.is_ascii_digit()) {
            return &s[..i];
        }
    }
    s
}

/// `class_name`, else the entity name without its id; letters, digits, `_` and `-` only, at
/// most 48 characters.
pub fn ship_class_of(vs: &Value) -> Option<String> {
    let raw = nonempty(vs.get("class_name"))
        .unwrap_or_else(|| strip_entity_id(vs.get("name").and_then(Value::as_str).unwrap_or("")));
    let s: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(48)
        .collect();
    (!s.is_empty()).then_some(s)
}

/// `vehicle.state.type` as `ship`, `ground`, `gravlev` or `boat` (OXE `_VEHICLE_TYPES`).
pub fn vehicle_type_of(vs: &Value) -> Option<String> {
    let t = match tail(vs.get("type"), "VEHICLE_TYPE_") {
        "SPACESHIP" => "ship",
        "GROUND" => "ground",
        "GRAVLEV" => "gravlev",
        "BOAT" => "boat",
        _ => return None,
    };
    Some(t.to_owned())
}

/// One frame read as a context. `memo`: the role carried from the previous frame, used while
/// the same vehicle stays present.
pub fn context_of(frame: Option<&Value>, live: bool, memo: &Memo) -> Reading {
    let plain = |mode| Reading {
        ctx: Context::of(mode),
        strong: true,
        vehicle_name: String::new(),
        role: None,
    };
    if !live {
        return plain(Mode::Offline);
    }
    match tail(frame.and_then(|f| get(f, "game.state")), "GAME_STATE_") {
        "LOADING" => return plain(Mode::Loading),
        "FRONT_END" => return plain(Mode::Menu),
        _ => {}
    }
    let Some(frame) = frame.filter(|f| f.get("actor").is_some_and(Value::is_object)) else {
        return plain(Mode::Loading);
    };
    let st = get(frame, "actor.state").filter(|v| v.is_object());
    let loco = tail(
        st.and_then(|s| s.get("locomotion")),
        "ACTOR_LOCOMOTION_STATE_",
    );
    let crew_role = Mode::role(tail(
        st.and_then(|s| s.get("crew_role")),
        "ACTOR_CREW_ROLE_",
    ));
    let vs = get(frame, "vehicle.state").filter(|v| v.is_object());
    let turret = frame.get("turret").is_some_and(Value::is_object);
    if vs.is_some() || crew_role.is_some() || turret {
        let vehicle_name = vs.map_or(String::new(), |v| {
            nonempty(v.get("name"))
                .or_else(|| nonempty(v.get("class_name")))
                .unwrap_or("?")
                .to_owned()
        });
        let own = if turret {
            Some(Mode::Gunner)
        } else {
            crew_role
        };
        let strong = own.is_some();
        let mut role = own;
        if role.is_none() && memo.role.is_some() && memo.vehicle_name == vehicle_name {
            // Sticky: crew_role reads UNSPECIFIED for a few frames after taking a seat.
            role = memo.role;
        }
        let role = role.unwrap_or(Mode::Crew);
        let ctx = Context {
            mode: role,
            vehicle_type: vs.and_then(vehicle_type_of),
            ship: vs.and_then(ship_class_of),
            master: vs.and_then(|v| {
                let m = match tail(get(v, "master_mode.mode"), "VEHICLE_MASTER_MODE_") {
                    "NAVIGATION" => "nav",
                    "SCM" => "scm",
                    "STEALTH" => "stealth",
                    _ => return None,
                };
                Some(m.to_owned())
            }),
        };
        return Reading {
            ctx,
            strong,
            vehicle_name,
            role: (strong || Some(role) == memo.role).then_some(role),
        };
    }
    Reading {
        ctx: Context::of(if loco == "EVA" {
            Mode::Eva
        } else {
            Mode::Onfoot
        }),
        strong: matches!(loco, "EVA" | "ON_FOOT"),
        vehicle_name: String::new(),
        role: None,
    }
}

/// One game event of the frames, with the id [`FrameEvents`] gave it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameEvent {
    pub id: u64,
    /// Unix seconds when it was first seen.
    pub t: f64,
    /// The game's type, e.g. `GAME_EVENT_TYPE_ACTOR_DEAD` (`?` without one).
    #[serde(rename = "type")]
    pub kind: String,
}

/// New events (newest first) since `last_id` -> (their types without `GAME_EVENT_TYPE_`, the
/// new last id). The first call only sets the baseline; ids going back (a restart) too.
pub fn new_events(events: &[FrameEvent], last_id: Option<u64>) -> (Vec<String>, Option<u64>) {
    let mx = events.iter().map(|e| e.id).max().unwrap_or(0);
    let Some(last) = last_id.filter(|l| mx >= *l) else {
        return (Vec::new(), Some(mx));
    };
    let types = events
        .iter()
        .filter(|e| e.id > last)
        .map(|e| {
            e.kind
                .strip_prefix("GAME_EVENT_TYPE_")
                .unwrap_or(&e.kind)
                .to_owned()
        })
        .collect();
    (types, Some(mx))
}

/// The frames' game events as a list of new events (sc-telemetry `server.py` `Hub.push`).
#[derive(Debug, Clone, Default)]
pub struct FrameEvents {
    prev: BTreeMap<String, u32>,
    last_id: u64,
    /// Newest first, at most [`EVENTS_MAX`].
    list: Vec<FrameEvent>,
}

impl FrameEvents {
    /// The events `frame` adds (oldest first), seen at `now`.
    pub fn push(&mut self, frame: &Value, now: f64) -> Vec<FrameEvent> {
        let mut cur: BTreeMap<String, u32> = BTreeMap::new();
        if let Some(list) = get(frame, "events.events").and_then(Value::as_array) {
            for e in list {
                // Type names only: a type is an enum name, never free text.
                let t: String = nonempty(e.get("type"))
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .take(64)
                    .collect();
                let t = if t.is_empty() { "?".to_owned() } else { t };
                *cur.entry(t).or_default() += 1;
            }
        }
        let mut new = Vec::new();
        for (t, n) in &cur {
            for _ in 0..n.saturating_sub(self.prev.get(t).copied().unwrap_or(0)) {
                self.last_id += 1;
                new.push(FrameEvent {
                    id: self.last_id,
                    t: now,
                    kind: t.clone(),
                });
            }
        }
        self.prev = cur;
        for e in &new {
            self.list.insert(0, e.clone());
        }
        self.list.truncate(EVENTS_MAX);
        new
    }

    /// Newest first.
    pub fn events(&self) -> &[FrameEvent] {
        &self.list
    }
}

/// What [`ContextTracker::update`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub changed: bool,
    pub context: ContextView,
    pub previous: Option<Context>,
}

/// Hysteresis around [`context_of`]. [`ContextTracker::update`] is cheap and idempotent: call
/// it on every frame and on every read (going offline has no frame of its own).
#[derive(Debug, Clone)]
pub struct ContextTracker {
    hold_s: f64,
    fast_s: f64,
    offline_hold_s: f64,
    committed: Option<Context>,
    committed_at: f64,
    candidate: Option<Context>,
    candidate_since: f64,
    memo: Memo,
    last_event_id: Option<u64>,
    fast_until: f64,
    /// The fast window is for seated readings (after entering a seat), else for the others.
    fast_seated: bool,
    left_seat_until: f64,
}

impl Default for ContextTracker {
    fn default() -> Self {
        Self::new(HOLD_S, FAST_S, OFFLINE_HOLD_S)
    }
}

impl ContextTracker {
    pub fn new(hold_s: f64, fast_s: f64, offline_hold_s: f64) -> Self {
        Self {
            hold_s,
            fast_s,
            offline_hold_s,
            committed: None,
            committed_at: 0.0,
            candidate: None,
            candidate_since: 0.0,
            memo: Memo::default(),
            last_event_id: None,
            fast_until: 0.0,
            fast_seated: false,
            left_seat_until: 0.0,
        }
    }

    /// Everything starts over (a new stream).
    pub fn reset(&mut self) {
        *self = Self::new(self.hold_s, self.fast_s, self.offline_hold_s);
    }

    /// The committed context; `offline` with no `since` before the first update.
    pub fn view(&self) -> ContextView {
        let c = self
            .committed
            .clone()
            .unwrap_or_else(|| Context::of(Mode::Offline));
        ContextView {
            mode: c.mode,
            vehicle_type: c.vehicle_type,
            ship: c.ship,
            master: c.master,
            since: self
                .committed
                .is_some()
                .then(|| (self.committed_at * 1000.0).round() / 1000.0),
        }
    }

    /// Read `frame` (`live`: the stream is delivering frames) with the frames' events
    /// (newest first, [`FrameEvents::events`]) at `now`.
    pub fn update(
        &mut self,
        frame: Option<&Value>,
        live: bool,
        events: &[FrameEvent],
        now: f64,
    ) -> Update {
        let (types, last) = new_events(events, self.last_event_id);
        self.last_event_id = last;
        for t in &types {
            if FAST_EVENTS.contains(&t.as_str()) {
                self.fast_until = now + self.fast_s;
                self.fast_seated = t == "ACTOR_ENTER_SEAT";
            }
            if CLEAR_ROLE_EVENTS.contains(&t.as_str()) {
                self.memo = Memo::default();
            }
            if t == "ACTOR_LEAVE_SEAT" {
                self.left_seat_until = now + self.fast_s;
            }
        }
        let r = context_of(frame, live, &self.memo);
        if !r.vehicle_name.is_empty() {
            let keep = if self.memo.vehicle_name == r.vehicle_name {
                self.memo.role
            } else {
                None
            };
            self.memo = Memo {
                role: r.role.or(keep),
                vehicle_name: r.vehicle_name.clone(),
            };
        } else if r.ctx.mode != Mode::Offline {
            self.memo = Memo::default();
        }
        let cand = r.ctx;
        let prev = self.committed.clone();
        if prev.as_ref().is_none_or(|p| p.mode.idle()) {
            if Some(&cand) != prev.as_ref() {
                // Offline, loading or menu -> anything applies at once, except going offline,
                // which waits out its hold.
                if prev.is_none() || cand.mode != Mode::Offline {
                    return self.commit(cand, now, prev);
                }
            } else {
                self.candidate = None;
                return self.same(prev);
            }
        }
        if Some(&cand) == prev.as_ref() {
            self.candidate = None;
            return self.same(prev);
        }
        // Just left a seat: the lagging SEATED locomotion must not hold the context there.
        let strong = r.strong || (now < self.left_seat_until && !cand.mode.seated());
        // The fast path: one commit per event, in the event's direction, never to an idle mode.
        let fast = strong
            && now < self.fast_until
            && !cand.mode.idle()
            && self.fast_seated == cand.mode.seated();
        if fast {
            self.fast_until = 0.0;
            return self.commit(cand, now, prev);
        }
        if self.candidate.as_ref() != Some(&cand) {
            self.candidate = Some(cand);
            self.candidate_since = now;
        } else {
            let hold = if cand.mode == Mode::Offline {
                self.offline_hold_s
            } else {
                self.hold_s
            };
            if now - self.candidate_since >= hold - 1e-9 {
                return self.commit(cand, now, prev);
            }
        }
        self.same(prev)
    }

    fn commit(&mut self, cand: Context, now: f64, prev: Option<Context>) -> Update {
        self.committed = Some(cand);
        self.committed_at = now;
        self.candidate = None;
        Update {
            changed: true,
            context: self.view(),
            previous: prev,
        }
    }

    fn same(&self, prev: Option<Context>) -> Update {
        Update {
            changed: false,
            context: self.view(),
            previous: prev,
        }
    }
}

#[cfg(test)]
mod tests;
