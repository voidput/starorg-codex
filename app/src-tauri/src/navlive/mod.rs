//! Live navigation (docs/plans/specs/nav-game-overlay.md, step 3): the Navigation plugin's own
//! state and threads, while it is on.
//!
//! - [`NavHost`] keeps one destination and the last fix ([`starorg_nav::live::Live`]), in memory.
//!   The commands ([`crate::contract::nav`]) and the plugin's threads share it.
//! - One thread reads telemetry through the plugin's own subscriptions and publishes `nav.*`.
//! - One thread reads the clipboard ([`clipboard`]), only while the player allowed it **and** a game
//!   runs on this PC.
//!
//! **The position stays here.** It is never written to a file, a log or the diagnostics report; it
//! goes with the plugin's switch. The only thing saved is the player's corrections: degrees per
//! planet or moon. `nav.*` signals are identity class, so no stream overlay, relay, light or other
//! plugin gets them; the player's own screens, the game overlay and paired devices do when the
//! player says so, each by its own switch ([`Show`]).

pub mod clipboard;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use starorg_nav::live::{FixError, HereError, Live, Lost, NEAR, Reading, View};
use starorg_nav::places::Destination;
use starorg_nav::{Clock, Motion, Quality, Vec3, atlas};
use starorg_plugin_api::{PluginCtx, Storage};
use starorg_signals::{Batch, Publisher, SignalId, Source, State, Subscription, Value};

use clipboard::Reader;

/// The plugin's options (`plugins/nav/plugin.toml`). All off by default.
pub const OPT_CLIPBOARD: &str = "clipboard";
pub const OPT_SCREENS: &str = "screens";
pub const OPT_DEVICES: &str = "devices";
pub const OPT_OVERLAY: &str = "overlay";
/// The choice of how near ends guidance by itself (`plugins/nav/plugin.toml`), "2 km" by default.
pub const OPT_ARRIVE: &str = "arrive";

/// Metres of a value of [`OPT_ARRIVE`]; `None`: Off. A value this build does not know is the
/// default, as [`starorg_nav::live::STOP_M`]. Only for ending guidance: "You are there" is
/// [`starorg_nav::live::ARRIVED_M`] whatever this says.
pub fn arrive_m(choice: Option<&str>) -> Option<f64> {
    match choice {
        Some("Off") => None,
        Some("500 m") => Some(500.0),
        Some("1 km") => Some(1_000.0),
        Some("5 km") => Some(5_000.0),
        _ => Some(starorg_nav::live::STOP_M),
    }
}

/// Where the player's position may be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// The cockpit and the display window on this PC.
    Screens,
    /// The LAN view's paired devices.
    Devices,
    /// The game overlay: the window over the game on this PC (crate::game_overlay).
    Overlay,
}

impl Show {
    /// The plugin's option that allows it.
    pub const fn option(self) -> &'static str {
        match self {
            Show::Screens => OPT_SCREENS,
            Show::Devices => OPT_DEVICES,
            Show::Overlay => OPT_OVERLAY,
        }
    }
}

/// What the clipboard reader does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Clipboard {
    /// The option is off, or the plugin is.
    #[default]
    Off,
    /// Allowed; no game runs, so nothing is read.
    Waiting,
    Reading,
    /// Allowed, but this desktop has no way to read it (Linux without wl-clipboard, xclip or xsel).
    Missing,
}

/// The storage key of the corrections.
const CORRECTIONS: &str = "corrections";
/// How often the state is looked at and `nav.*` published.
const TICK: Duration = Duration::from_millis(250);
/// How often it is checked whether a game runs.
const GAME_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Inner {
    live: Live,
    clipboard: Clipboard,
    /// Why the last line read gave no fix.
    note: Option<FixError>,
    /// Where corrections are kept; `None`: in memory only (tests, the mock).
    store: Option<Storage>,
}

/// See the module's text.
#[derive(Default)]
pub struct NavHost {
    inner: Mutex<Inner>,
}

/// What the commands answer with.
#[derive(Debug, Clone)]
pub struct Now {
    pub view: View,
    pub clipboard: Clipboard,
    pub note: Option<FixError>,
    /// Degrees by body id.
    pub corrections: Vec<(String, f64)>,
}

impl NavHost {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn now(&self, at_ms: i64) -> Now {
        let mut i = self.inner();
        Now {
            view: i.live.view(at_ms),
            clipboard: i.clipboard,
            note: i.note,
            corrections: i
                .live
                .corrections()
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
        }
    }

    pub fn clipboard(&self) -> Clipboard {
        self.inner().clipboard
    }

    /// The turn clock with the player's corrections.
    pub fn clock(&self) -> Clock {
        self.inner().live.clock().clone()
    }

    /// Whether the destination was taken.
    pub fn set_dest(&self, dest: Option<Destination>) -> bool {
        self.inner().live.set_dest(dest)
    }

    /// A `/showlocation` position read at `at_ms`; `system` as in [`Live::fix`].
    pub fn fix(&self, pos: Vec3, at_ms: i64, system: Option<&str>) -> Result<(), FixError> {
        let mut i = self.inner();
        let r = i.live.fix(pos, at_ms, system).map(|_| ());
        i.note = r.err();
        r
    }

    pub fn here(&self, place: &Destination, now_ms: i64) -> Result<f64, HereError> {
        let mut i = self.inner();
        let moved = i.live.here(place, now_ms)?;
        save(&i);
        Ok(moved)
    }

    pub fn forget_correction(&self, body: &str) -> bool {
        let mut i = self.inner();
        let had = i.live.forget_correction(body);
        if had {
            save(&i);
        }
        had
    }

    pub fn forget_fix(&self) {
        let mut i = self.inner();
        i.live.forget_fix();
        i.note = None;
    }

    /// The plugin starts: the saved corrections, and nothing else.
    fn begin(&self, store: Option<Storage>) {
        let clock = store
            .as_ref()
            .and_then(|s| s.get(CORRECTIONS).ok().flatten())
            .and_then(|t| serde_json::from_str::<Clock>(&t).ok())
            .filter(|c| c.corrections().values().all(|v| v.is_finite()))
            .unwrap_or_default();
        *self.inner() = Inner {
            live: Live::new(clock),
            store,
            ..Inner::default()
        };
    }

    /// The plugin stops: where the player is and wants to go is forgotten.
    fn end(&self) {
        *self.inner() = Inner::default();
    }
}

/// Only the degrees per body. A failed save leaves them in force for this run.
fn save(i: &Inner) {
    if let (Some(s), Ok(text)) = (&i.store, serde_json::to_string(i.live.clock())) {
        let _ = s.set(CORRECTIONS, &text);
    }
}

fn now_ms() -> i64 {
    i64::try_from(crate::telemetry::now_ms()).unwrap_or(i64::MAX)
}

/// The plugin's threads. Dropping it stops them and forgets the position.
pub struct Running {
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
    host: Arc<NavHost>,
}

/// What the threads ask the PC; tests hand in their own.
pub struct Pc {
    pub game_runs: fn() -> bool,
    pub clipboard: fn() -> Option<Box<dyn Reader>>,
}

impl Default for Pc {
    fn default() -> Self {
        Pc {
            game_runs: || {
                starorg_core::running::scan()
                    .iter()
                    .any(|s| s.exe == starorg_core::running::Exe::Game)
            },
            clipboard: clipboard::open,
        }
    }
}

/// Starts the threads for one start of the plugin.
pub fn start(host: Arc<NavHost>, ctx: PluginCtx, pc: Pc) -> Result<Running, String> {
    let telemetry = Telemetry::new(&ctx)?;
    let publisher = ctx.publisher("nav.*").map_err(|e| e.to_string())?;
    host.begin(ctx.storage().ok());
    let mut run = Running {
        stop: Arc::default(),
        threads: Vec::new(),
        host: host.clone(),
    };
    let thread = |name: &str, f: Box<dyn FnOnce() + Send>| {
        std::thread::Builder::new()
            .name(name.into())
            .spawn(f)
            .map_err(|_| "the app could not start a thread; try again".to_string())
    };
    let (h, stop, c) = (host.clone(), run.stop.clone(), ctx.clone());
    run.threads.push(thread(
        "starorg-nav",
        Box::new(move || guide(&h, &c, telemetry, &publisher, &stop)),
    )?);
    let stop = run.stop.clone();
    run.threads.push(thread(
        "starorg-nav-clip",
        Box::new(move || watch(&host, &ctx, &pc, &stop)),
    )?);
    Ok(run)
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        self.host.end();
    }
}

/// Telemetry as this plugin may read it: from a running game only, never a replay.
struct Telemetry {
    /// The first one is waited on: it is what changes most.
    subs: Vec<Subscription>,
    heading: Value,
    speed: Value,
    vertical: Value,
    jumping: bool,
    counts: HashMap<SignalId, u64>,
    started: bool,
}

const MOVES: [&str; 3] = ["ship.speed", "ship.heading", "ship.vertical_speed"];
const JUMP: &str = "ship.quantum.state";
/// Game.log's news that the player is somewhere else now.
const NEWS: [(&str, Lost); 5] = [
    ("game.log.quantum_arrived", Lost::Jump),
    ("game.log.respawned", Lost::Respawn),
    ("game.log.spawned", Lost::Respawn),
    ("game.log.session_joined", Lost::Respawn),
    ("game.log.session_left", Lost::Respawn),
];

impl Telemetry {
    fn new(ctx: &PluginCtx) -> Result<Telemetry, String> {
        let subs = MOVES
            .into_iter()
            .chain([JUMP])
            .chain(NEWS.map(|(id, _)| id))
            .map(|id| ctx.subscribe(id).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        Ok(Telemetry {
            subs,
            heading: Value::NoData,
            speed: Value::NoData,
            vertical: Value::NoData,
            jumping: false,
            counts: HashMap::new(),
            started: false,
        })
    }

    /// Waits up to `wait` for a change, then says what is known now: a reading, and whether the
    /// player was moved away.
    fn next(&mut self, wait: Duration) -> (Option<Reading>, Option<Lost>) {
        let mut lost = None;
        // What was counted before this plugin started is not news.
        let first = !std::mem::replace(&mut self.started, true);
        for (n, sub) in self.subs.iter().enumerate() {
            for (id, s) in sub.changes(if n == 0 { wait } else { Duration::ZERO }) {
                match id.as_str() {
                    "ship.heading" => self.heading = s.value,
                    "ship.speed" => self.speed = s.value,
                    "ship.vertical_speed" => self.vertical = s.value,
                    JUMP => {
                        self.jumping = matches!(s.value, Value::State(st) if st.key == "traveling");
                    }
                    name => {
                        let Value::Pulse { count } = s.value else {
                            continue;
                        };
                        let why = NEWS.iter().find(|(n, _)| *n == name).map(|(_, w)| *w);
                        let was = self.counts.insert(id, count).unwrap_or(0);
                        if count > was && !first {
                            lost = why;
                        }
                    }
                }
            }
        }
        if self.jumping {
            lost = Some(Lost::Jump);
        }
        (self.reading(), lost)
    }

    fn reading(&self) -> Option<Reading> {
        match (&self.heading, &self.speed) {
            (Value::NoShip, _) | (_, Value::NoShip) => Some(Reading::OnFoot),
            (Value::Number(heading), Value::Number(speed)) => Some(Reading::Ship(Motion {
                heading: *heading,
                speed: *speed,
                vertical: match self.vertical {
                    Value::Number(v) => v,
                    _ => 0.0,
                },
            })),
            _ => None,
        }
    }
}

/// The guidance thread.
fn guide(
    host: &NavHost,
    ctx: &PluginCtx,
    mut telemetry: Telemetry,
    publisher: &Publisher,
    stop: &AtomicBool,
) {
    let epoch = publisher.begin(Source::Game, crate::telemetry::now_ms());
    telemetry.next(Duration::ZERO);
    let mut sent = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        let from = Instant::now();
        let (reading, lost) = telemetry.next(TICK);
        let at = now_ms();
        // The player's choice, live: read every turn.
        let arrive = arrive_m(ctx.choice(OPT_ARRIVE).as_deref());
        let view = {
            let mut i = host.inner();
            i.live.set_stop(arrive);
            if let Some(why) = lost {
                i.live.lose(why, at);
            }
            if let Some(r) = reading {
                i.live.reading(at, r);
            }
            let sun = i.live.dest().and_then(|d| sun_at(d, i.live.clock(), at));
            (i.live.view(at), sun)
        };
        let (view, sun) = view;
        let mut values = signals(&view, at);
        values.extend(sun_signals(sun.as_ref()));
        if values != sent {
            let mut batch = Batch::new();
            for (id, v) in &values {
                batch.set(*id, v.clone());
            }
            publisher.publish(epoch, Source::Game, crate::telemetry::now_ms(), batch);
            sent = values;
        }
        // A change every frame must not turn into a turn every frame.
        std::thread::sleep(TICK.saturating_sub(from.elapsed()));
    }
    publisher.end(epoch, crate::telemetry::now_ms());
}

/// The light at the destination (`nav.sun*`): from the game's data for a level horizon, so it needs
/// no fix. Rise and set to the second, so a turn of the thread does not send them again.
#[derive(Debug, Clone, PartialEq)]
pub struct Sun {
    pub light: bool,
    /// The next sunrise and sunset; `None` where the light never changes there.
    pub next: Option<(i64, i64)>,
    /// One day there, seconds.
    pub day_s: Option<f64>,
}

/// `None`: no body of that name, or nobody knows its turn.
pub fn sun_at(d: &Destination, clock: &Clock, at_ms: i64) -> Option<Sun> {
    let body = atlas().body(&d.body)?;
    let l = starorg_nav::daylight(body, clock, d.loc, at_ms)?;
    let second = |ms: i64| ms.div_euclid(1000) * 1000;
    Some(Sun {
        light: l.light,
        next: l.next.map(|n| (second(n.rise_ms), second(n.set_ms))),
        day_s: body
            .spin_hours
            .filter(|h| *h > 0.0)
            .map(|h| (h * 3600.0).round()),
    })
}

/// `nav.sun*`: N/A without a destination or where nobody knows the light.
fn sun_signals(sun: Option<&Sun>) -> Vec<(SignalId, Value)> {
    let next = sun.and_then(|s| s.next);
    [
        (
            "nav.sun",
            sun.map_or(Value::NotAvailable, |s| {
                Value::State(State::key(if s.light { "light" } else { "dark" }))
            }),
        ),
        (
            "nav.sun.rise",
            next.map_or(Value::NotAvailable, |n| Value::TimeMs(n.0)),
        ),
        (
            "nav.sun.set",
            next.map_or(Value::NotAvailable, |n| Value::TimeMs(n.1)),
        ),
        (
            "nav.sun.day",
            sun.and_then(|s| s.day_s)
                .map_or(Value::NotAvailable, Value::Number),
        ),
    ]
    .into_iter()
    .filter_map(|(id, v)| Some((SignalId::of(id)?, v)))
    .collect()
}

/// `nav.*` for one moment. What nobody knows reads N/A.
fn signals(v: &View, at_ms: i64) -> Vec<(SignalId, Value)> {
    let mut out = Vec::new();
    let mut set = |id: &str, value: Value| {
        if let Some(id) = SignalId::of(id) {
            out.push((id, value));
        }
    };
    // Rounded as the bus does, so nothing is sent again for a change nobody sees.
    let number = |n: Option<f64>| {
        n.filter(|n| n.is_finite())
            .map_or(Value::NotAvailable, |n| Value::Number(n.round() + 0.0))
    };
    // A compass angle, 0 to 359: 359.5 and up round to 360, which is 0.
    let angle = |n: Option<f64>| match number(n) {
        Value::Number(n) => Value::Number(n.rem_euclid(360.0) + 0.0),
        other => other,
    };
    let text = |t: Option<&str>| t.map_or(Value::NotAvailable, |t| Value::Text(t.into()));
    set(
        "nav.quality",
        Value::State(State::key(match v.you.as_ref().map(|y| y.quality) {
            None => "none",
            Some(Quality::Fix) => "fix",
            Some(Quality::Estimate) => "estimate",
            Some(Quality::Poor) => "poor",
        })),
    );
    set("nav.step", Value::State(State::key(v.step.key())));
    set("nav.dest", text(v.dest.as_ref().map(|d| d.name.as_str())));
    let body = v.dest.as_ref().and_then(|d| atlas().body(&d.body));
    set("nav.dest.body", text(body.map(|b| b.name.as_str())));
    let w = v.way.as_ref();
    set("nav.distance", number(w.map(|w| w.distance)));
    set("nav.bearing", angle(w.and_then(|w| w.bearing)));
    set("nav.turn", number(w.and_then(|w| w.turn)));
    set("nav.eta", number(w.and_then(|w| w.eta)));
    set("nav.altitude_diff", number(w.map(|w| w.climb)));
    let age = v.you.as_ref().map(|y| (at_ms - y.fix_ms) as f64 / 1000.0);
    set("nav.fix_age", number(age));
    set("nav.heading", angle(v.heading));
    set("nav.speed", number(v.speed));
    for n in 0..NEAR {
        let p = v.near.get(n);
        let id = |field: &str| format!("nav.near{}.{field}", n + 1);
        set(&id("name"), text(p.map(|p| p.name)));
        set(&id("distance"), number(p.map(|p| p.distance)));
        set(&id("bearing"), angle(p.map(|p| p.bearing)));
    }
    out
}

/// The clipboard thread: a reader exists only while the option is on and a game runs.
fn watch(host: &NavHost, ctx: &PluginCtx, pc: &Pc, stop: &AtomicBool) {
    let mut reader: Option<Box<dyn Reader>> = None;
    let mut game: Option<(Instant, bool)> = None;
    // After a refusal the next try waits as long as the next look for a game.
    let mut missing = false;
    while !stop.load(Ordering::SeqCst) {
        let wanted = ctx.option(OPT_CLIPBOARD);
        let stale = game.is_none_or(|(at, _)| at.elapsed() >= GAME_EVERY);
        if !wanted {
            (game, missing) = (None, false);
        } else if stale {
            (game, missing) = (Some((Instant::now(), (pc.game_runs)())), false);
        }
        let runs = game.is_some_and(|(_, on)| on);
        if !wanted || !runs {
            reader = None;
        } else if reader.is_none() && !missing {
            reader = (pc.clipboard)();
            missing = reader.is_none();
        }
        host.inner().clipboard = match (wanted, runs, &reader) {
            (false, ..) => Clipboard::Off,
            (_, false, _) => Clipboard::Waiting,
            (.., Some(_)) => Clipboard::Reading,
            (.., None) => Clipboard::Missing,
        };
        let Some(r) = &mut reader else {
            std::thread::sleep(TICK);
            continue;
        };
        match r.next(TICK) {
            // The option may have gone off while this one waited.
            Ok(Some(pos)) if ctx.option(OPT_CLIPBOARD) => {
                let _ = host.fix(pos, now_ms(), None);
            }
            Ok(_) => {}
            Err(clipboard::Gone) => reader = None,
        }
    }
}

#[cfg(test)]
mod tests;
