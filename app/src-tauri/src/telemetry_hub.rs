//! The telemetry bridge's shared latest state (docs/plans/specs/sc-telemetry-port.md, step D2):
//! the second consumer of the stream beside the webview [`crate::telemetry::Sink`], a port of
//! sc-telemetry `server.py` `Hub` (commit 9d74f91).
//!
//! [`crate::telemetry::TelemetryHost`] feeds it every frame and link change of the stream it
//! runs (the game, the mock generator or a replay, at the UI rate,
//! [`starorg_telemetry::frames::UI_HZ`]), the Game.log reader's view and new events, and the
//! alerts it delivered ([`BridgeHub::push_alerts`]; none while Notifications is Off). The
//! bridge's routes ([`crate::bridge`]) read it: [`BridgeHub::snapshot`] for `/api/snapshot`
//! and the `/events` stream, [`BridgeHub::wait_change`] to wake on a change, the rest for the
//! smaller routes.
//!
//! Nothing here is sent anywhere, written or logged. The frame is kept as the game sent it:
//! masking the wallet and player-name fields before serving is the routes' job. The Game.log
//! view is kept without its People part (no handle is ever held here). Events carry ids of
//! this process, a type and typed fields only (class names, counts, a zone kind): never an
//! entity id, an address or a handle.

use serde::Serialize;
use serde_json::{Map, Value};
use starorg_telemetry::alerts::{Alert, Severity};
use starorg_telemetry::context::{ContextTracker, ContextView, FrameEvents};
use starorg_telemetry::gamelog::{EventData, GameLogView, LogEvent};
use starorg_telemetry::live::LinkStatus;
use starorg_telemetry::shipcaps::ShipCaps;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Events kept, newest first (sc-telemetry `Hub.events`).
pub const HUB_EVENTS_MAX: usize = 50;
/// Alerts kept for the bridge, newest first (sc-telemetry `AlertService.recent`).
pub const HUB_ALERTS_MAX: usize = 50;
/// No frame for longer than this (seconds), or a status other than streaming: stale.
pub const HUB_STALE_S: f64 = starorg_telemetry::controls::STALE_S;
/// Frame times kept for the rate (`hz` counts the last [`HZ_WINDOW_S`]).
const RATE_MAX: usize = 100;
const HZ_WINDOW_S: f64 = 2.0;
/// Numbers above this are the game's "no value" marker (FLT_MAX).
pub const SENTINEL_ABS: f64 = 1e30;

/// The source's status strings.
pub mod status {
    pub const STARTING: &str = "starting";
    pub const CONNECTING: &str = "connecting";
    pub const WAITING: &str = "connected, waiting for frames";
    pub const STREAMING: &str = "streaming";
    pub const ENDED: &str = "stream ended";
}

/// The sample series: name and dotted path into the frame (sc-telemetry `SERIES`).
pub const SERIES: [(&str, &str); 8] = [
    ("speed", "vehicle.state.flight.instruments.speed"),
    ("g", "vehicle.state.flight.instruments.g_meter.current"),
    ("heart_rate", "actor.vitals.heart_rate"),
    ("shield", "vehicle.state.shields.level"),
    ("boost", "vehicle.state.flight.instruments.boost.reserves"),
    (
        "vsi",
        "vehicle.state.flight.instruments.vertical_speed_indicator",
    ),
    ("hydrogen", "vehicle.state.flight.instruments.hydrogen_fuel"),
    ("hull", "vehicle.state.health"),
];

/// One event of the list: a frame's game event (`GAME_EVENT_TYPE_...`) or a Game.log event
/// (`SESSION_JOIN`, `QT_ARRIVED`...), with the typed fields the source gives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HubEvent {
    /// Increases by one per event of this process (never reused, also across streams).
    pub id: u64,
    /// Unix seconds.
    pub t: f64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// `class`, `self`, `count`, `classes`, `kind` (sc-telemetry's names).
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

/// One alert as the bridge serves it (sc-telemetry `AlertService._public`, plus the rules it
/// supersedes): in `/api/alerts` `recent` and in the `alert` events of `/events`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HubAlert {
    /// 1, 2, 3... per process ([`BridgeHub::boot`] tells processes apart).
    pub id: u64,
    pub rule: String,
    pub severity: Severity,
    pub text: String,
    /// Set only with "In app + sound" and speech on (the app's own delivery choice).
    pub speech: Option<String>,
    /// Set only with "In app + sound".
    pub sound: Option<String>,
    /// Unix seconds, 3 places.
    pub t: f64,
    pub value: Option<f64>,
    pub test: bool,
    pub boot: String,
    pub supersedes: Vec<String>,
    /// What the stream plays for it (the PC's choices, or those set apart for the stream; set
    /// only with "In app + sound"), for the stream overlay's alert sounds (`crate::overlay::project::overlay_sound`, which never passes on the words).
    /// Not part of the bridge's JSON.
    #[serde(skip)]
    pub plan: Option<starorg_telemetry::alerts::SoundPlan>,
}

/// The rules each default rule supersedes (overrides never change it).
fn supersedes_of(rule: &str) -> Vec<String> {
    static MAP: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    MAP.get_or_init(|| {
        starorg_telemetry::alerts::defaults()
            .into_iter()
            .map(|r| (r.id, r.supersedes))
            .collect()
    })
    .get(rule)
    .cloned()
    .unwrap_or_default()
}

/// This process's alert id series: start time (ms, hex) and the low bits of the process id
/// (sc-telemetry `AlertService.boot`).
fn boot_id() -> String {
    format!(
        "{:x}{:04x}",
        (now_s() * 1000.0) as u64,
        std::process::id() & 0xffff
    )
}

/// The current vehicle's capabilities from game data (`capabilities.caps` is what both
/// consumers read).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HubCapabilities {
    pub class: String,
    pub caps: ShipCaps,
}

/// sc-telemetry `Hub.snapshot()` without the parts the routes add (session, signals; people
/// is never served). Owned: built under the lock, serialised outside it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HubSnapshot {
    /// The change counter at this snapshot ([`BridgeHub::wait_change`]); not served.
    #[serde(skip)]
    pub seq: u64,
    pub status: String,
    pub source: String,
    pub hz: f64,
    pub frames_total: u64,
    pub age_s: Option<f64>,
    pub stale: bool,
    /// Newest first.
    pub events: Vec<HubEvent>,
    /// The latest frame as the game sent it, kept while stale (check `stale`). Unmasked.
    pub frame: Option<Arc<Value>>,
    pub capabilities: Option<HubCapabilities>,
    /// `t` (Unix s) and every [`SERIES`] value of the live frame (`null` while stale).
    pub sample: Map<String, Value>,
    pub context: ContextView,
    /// Dotted paths (list items by index) of the frame's numbers above [`SENTINEL_ABS`].
    pub sentinels: Vec<String>,
    /// The Game.log reader's view (no People part); `None` while it does not run. Not served
    /// as is: the routes build the public session and signals from it.
    #[serde(skip)]
    pub gamelog: Option<Arc<GameLogView>>,
    /// Since when (Unix s) the game says you are downed ([`BridgeHub::downed_since`]). Not
    /// served as is: the routes build the public medical view from it.
    #[serde(skip)]
    pub downed_since: Option<f64>,
}

/// Events that end the downed flag: a new body, or another session (sc-telemetry
/// `medical.py` `CLEAR_EVENTS`, plus this app's own Game.log spawn events).
const DOWNED_CLEARED_BY: &[&str] = &[
    "ACTOR_DEAD",
    "ACTOR_RESPAWN",
    "ACTOR_SPAWN",
    "SESSION_JOIN",
    "SESSION_SHARD_CHANGE",
    "SESSION_LEAVE",
    "SPAWNED",
    "RESPAWNED",
];

struct State {
    seq: u64,
    status: String,
    source: String,
    frame: Option<Arc<Value>>,
    sentinels: Vec<String>,
    last_frame_s: Option<f64>,
    frames_total: u64,
    rate: VecDeque<f64>,
    events: VecDeque<HubEvent>,
    next_id: u64,
    frame_events: FrameEvents,
    context: ContextTracker,
    gamelog: Option<Arc<GameLogView>>,
    /// Set by the game's `ACTOR_DOWNED`, kept until one of [`DOWNED_CLEARED_BY`] or a new
    /// stream.
    downed_since: Option<f64>,
    /// Newest first, at most [`HUB_ALERTS_MAX`]; kept across streams, as the ids are.
    alerts: VecDeque<HubAlert>,
    alert_id: u64,
    boot: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            seq: 0,
            status: status::STARTING.into(),
            source: String::new(),
            frame: None,
            sentinels: Vec::new(),
            last_frame_s: None,
            frames_total: 0,
            rate: VecDeque::new(),
            events: VecDeque::new(),
            next_id: 0,
            frame_events: FrameEvents::default(),
            context: ContextTracker::default(),
            gamelog: None,
            downed_since: None,
            alerts: VecDeque::new(),
            alert_id: 0,
            boot: boot_id(),
        }
    }
}

impl State {
    fn changed(&mut self) {
        self.seq += 1;
    }

    fn age(&self, now: f64) -> Option<f64> {
        self.last_frame_s.map(|t| (now - t).max(0.0))
    }

    fn streaming(&self) -> bool {
        self.status.starts_with(status::STREAMING)
    }

    /// The frame only while the stream is healthy (sc-telemetry `live_frame`).
    fn live_frame(&self, now: f64) -> Option<&Arc<Value>> {
        let fresh = self.age(now).is_some_and(|a| a <= HUB_STALE_S);
        self.frame.as_ref().filter(|_| fresh && self.streaming())
    }

    fn add_event(
        &mut self,
        kind: String,
        t: f64,
        detail: Option<String>,
        fields: Map<String, Value>,
    ) {
        let name = kind.strip_prefix("GAME_EVENT_TYPE_").unwrap_or(&kind);
        if name == "ACTOR_DOWNED" {
            self.downed_since.get_or_insert(t);
        } else if DOWNED_CLEARED_BY.contains(&name) {
            self.downed_since = None;
        }
        self.next_id += 1;
        self.events.push_front(HubEvent {
            id: self.next_id,
            t,
            kind,
            detail,
            fields,
        });
        self.events.truncate(HUB_EVENTS_MAX);
    }

    /// The context advanced to `now` (going stale has no frame of its own).
    fn context_at(&mut self, now: f64) -> ContextView {
        let frame = self.live_frame(now).cloned();
        let live = frame.is_some();
        let events = self.frame_events.events().to_vec();
        self.context
            .update(frame.as_deref(), live, &events, now)
            .context
    }
}

/// The hub. Cheap to clone (shared state).
#[derive(Clone, Default)]
pub struct BridgeHub {
    inner: Arc<(Mutex<State>, Condvar)>,
}

fn now_s() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn round(v: f64, places: i32) -> f64 {
    let p = 10f64.powi(places);
    (v * p).round() / p
}

/// A number at a dotted path, `None` when absent, not a number, a sentinel or NaN (rounded to
/// 4 places, sc-telemetry `_num`).
pub fn sample_value(frame: &Value, path: &str) -> Option<f64> {
    let v = path
        .split('.')
        .try_fold(frame, |v, k| v.as_object()?.get(k))?;
    let x = v.as_f64()?;
    (x.is_finite() && x.abs() <= SENTINEL_ABS).then(|| round(x, 4))
}

/// Every [`SERIES`] value of `frame` (`None`: all null), with `t`.
pub fn sample(frame: Option<&Value>, t: f64) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("t".into(), Value::from(round(t, 3)));
    for (name, path) in SERIES {
        let v = frame.and_then(|f| sample_value(f, path));
        m.insert(name.into(), v.map_or(Value::Null, Value::from));
    }
    m
}

/// Dotted paths (`a.b.0.c`) of every number in `frame` above [`SENTINEL_ABS`] (sc-telemetry
/// `sentinel_paths`).
pub fn sentinel_paths(frame: &Value) -> Vec<String> {
    fn walk(v: &Value, path: &str, out: &mut Vec<String>) {
        let join = |k: &str| {
            if path.is_empty() {
                k.to_owned()
            } else {
                format!("{path}.{k}")
            }
        };
        match v {
            Value::Object(m) => m.iter().for_each(|(k, x)| walk(x, &join(k), out)),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .for_each(|(i, x)| walk(x, &join(&i.to_string()), out)),
            Value::Number(n) if n.as_f64().is_some_and(|x| x.abs() > SENTINEL_ABS) => {
                out.push(path.to_owned());
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(frame, "", &mut out);
    out
}

/// The source's status for a link state (`streaming` is set by the first frame).
pub fn status_of(link: &LinkStatus) -> String {
    match link {
        LinkStatus::Disabled => status::ENDED.into(),
        LinkStatus::Connecting => status::CONNECTING.into(),
        LinkStatus::Connected => status::WAITING.into(),
        LinkStatus::GameNotRunning => "disconnected (UNAVAILABLE) - retrying".into(),
        LinkStatus::Unreachable { .. } => "disconnected (UNKNOWN) - retrying".into(),
        LinkStatus::PassphraseRefused { .. } | LinkStatus::NoPassphraseYet => {
            "disconnected (UNAUTHENTICATED) - retrying".into()
        }
        // Not retried: the stream needs a schema first.
        LinkStatus::NoSchema { .. } => "error (no schema)".into(),
    }
}

/// A Game.log event as the source names it: `SESSION_JOIN`, `QT_ARRIVED`... with its typed
/// fields (`self` for whether a quantum arrival is yours).
pub fn log_event_parts(ev: &LogEvent) -> (String, Map<String, Value>) {
    let kind = serde_json::to_value(ev.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_ascii_uppercase))
        .unwrap_or_else(|| "?".into());
    let mut f = Map::new();
    match &ev.data {
        Some(EventData::QtArrived { class, own }) => {
            f.insert("class".into(), Value::from(class.clone()));
            f.insert("self".into(), Value::Bool(*own));
        }
        Some(EventData::NearbyShip {
            count,
            class,
            classes,
        }) => {
            f.insert("count".into(), Value::from(*count));
            f.insert(
                "class".into(),
                class.clone().map_or(Value::Null, Value::from),
            );
            f.insert("classes".into(), Value::from(classes.clone()));
        }
        Some(EventData::Zone { kind }) => {
            f.insert("kind".into(), Value::from(kind.clone()));
        }
        Some(EventData::CorpseItems { count }) => {
            f.insert("count".into(), Value::from(*count));
        }
        // The station as `text` (sc-telemetry's own field name for it).
        Some(EventData::RefineryDone { count, station }) => {
            f.insert("count".into(), Value::from(*count));
            f.insert("text".into(), Value::from(station.clone()));
        }
        // The player's own body, like the vitals the frame already serves: the severity, the
        // part's key and the tier (never the notice's own words).
        Some(EventData::Injury {
            severity,
            part,
            tier,
            ..
        }) => {
            f.insert("severity".into(), Value::from(severity.clone()));
            f.insert("part".into(), Value::from(part.clone()));
            f.insert("tier".into(), tier.map_or(Value::Null, Value::from));
        }
        // Package C's typed fields are for the session card only: the bridge's events stay as
        // they were.
        Some(EventData::Respawned { .. })
        | Some(EventData::VehicleDestroyed { .. })
        | Some(EventData::Arena { .. })
        | None => {}
    }
    (kind, f)
}

impl BridgeHub {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.lock();
        f(&mut s);
        s.changed();
        drop(s);
        self.inner.1.notify_all();
    }

    /// A new stream from `source` (`grpc 127.0.0.1:<port>`, `mock`, `replay <name>`): what the
    /// last one held goes (frame, rate, totals, context, the Game.log view and the events);
    /// event ids go on counting. The alerts stay (they belong to the process, not a stream).
    pub fn begin(&self, source: &str, status: &str) {
        self.update(|s| {
            let next_id = s.next_id;
            let alerts = std::mem::take(&mut s.alerts);
            let boot = std::mem::take(&mut s.boot);
            *s = State {
                seq: s.seq,
                next_id,
                status: status.into(),
                source: source.into(),
                alerts,
                alert_id: s.alert_id,
                boot,
                ..State::default()
            };
        });
    }

    /// Alerts the app delivered (none come while Notifications is Off): each gets the next id,
    /// joins the alert list and, as `ALERT`, the event list (sc-telemetry `_alert_event`).
    /// A Game.log event's sound (`sound_only`) is not an alert and is left out, and an alert
    /// about a teammate (`local_only`) never leaves the app's own windows.
    pub fn push_alerts(&self, alerts: &[Alert]) {
        let served = |a: &&Alert| !a.sound_only && !a.local_only;
        if !alerts.iter().any(|a| served(&a)) {
            return;
        }
        self.update(|s| {
            for a in alerts.iter().filter(served) {
                s.alert_id += 1;
                let t = round(a.at_ms as f64 / 1000.0, 3);
                let mut f = Map::new();
                f.insert("rule".into(), Value::from(a.rule.clone()));
                f.insert(
                    "severity".into(),
                    serde_json::to_value(a.severity).unwrap_or(Value::Null),
                );
                if a.test {
                    f.insert("test".into(), Value::Bool(true));
                }
                s.add_event("ALERT".into(), t, Some(a.text.clone()), f);
                let item = HubAlert {
                    id: s.alert_id,
                    rule: a.rule.clone(),
                    severity: a.severity,
                    text: a.text.clone(),
                    speech: a.speech.clone(),
                    sound: a.sound.clone(),
                    t,
                    value: a.value.map(|v| round(v, 4)),
                    test: a.test,
                    boot: s.boot.clone(),
                    supersedes: supersedes_of(&a.rule),
                    plan: a.stream_plan.clone(),
                };
                s.alerts.push_front(item);
            }
            s.alerts.truncate(HUB_ALERTS_MAX);
        });
    }

    /// The alerts kept, newest first.
    pub fn alerts(&self) -> Vec<HubAlert> {
        self.lock().alerts.iter().cloned().collect()
    }

    /// Alerts with an id above `seen`, oldest first (what an open event stream has not had).
    pub fn alerts_since(&self, seen: u64) -> Vec<HubAlert> {
        let s = self.lock();
        s.alerts
            .iter()
            .rev()
            .filter(|a| a.id > seen)
            .cloned()
            .collect()
    }

    /// The newest alert id (0 before the first).
    pub fn alert_last_id(&self) -> u64 {
        self.lock().alert_id
    }

    /// This process's alert id series.
    pub fn boot(&self) -> String {
        self.lock().boot.clone()
    }

    /// The [`sample`] now, `None` before the stream's first frame (sc-telemetry's sampler
    /// records only once anything has streamed; nulls while stale).
    pub fn sample_now(&self) -> Option<Map<String, Value>> {
        let now = now_s();
        let s = self.lock();
        s.last_frame_s?;
        Some(sample(s.live_frame(now).map(|f| &**f), now))
    }

    /// A link change of the running stream.
    pub fn set_link(&self, link: &LinkStatus) {
        let st = status_of(link);
        self.update(|s| s.status = st);
    }

    /// The stream ended (stopped, no stream wanted any more): the last frame stays, stale.
    pub fn end(&self) {
        self.update(|s| s.status = status::ENDED.into());
    }

    /// A frame of the running stream, now.
    pub fn push_frame(&self, raw: &Value) {
        self.push_frame_at(raw, now_s());
    }

    /// A frame at `now` (Unix s): the status goes to streaming, the frame's new game events
    /// (one per occurrence beyond what the previous frame carried) join the list.
    pub fn push_frame_at(&self, raw: &Value, now: f64) {
        let sentinels = sentinel_paths(raw);
        self.update(|s| {
            for e in s.frame_events.push(raw, now) {
                s.add_event(e.kind, now, None, Map::new());
            }
            s.status = status::STREAMING.into();
            s.frame = Some(Arc::new(raw.clone()));
            s.sentinels = sentinels;
            s.frames_total += 1;
            s.last_frame_s = Some(now);
            s.rate.push_back(now);
            while s.rate.len() > RATE_MAX {
                s.rate.pop_front();
            }
            s.context_at(now);
        });
    }

    /// The Game.log reader's view (its People part dropped here) and its events new since the
    /// last call (oldest first). `None`: the reader stopped.
    pub fn set_gamelog(&self, view: Option<&GameLogView>, new: &[LogEvent]) {
        let view = view.map(|v| {
            let mut v = v.clone();
            v.people = None;
            v.events.clear();
            Arc::new(v)
        });
        let now = now_s();
        self.update(|s| {
            s.gamelog = view;
            for e in new {
                let (kind, fields) = log_event_parts(e);
                let detail = (!e.detail.is_empty()).then(|| e.detail.clone());
                let t = e.t_ms.map_or(now, |t| t as f64 / 1000.0);
                s.add_event(kind, t, detail, fields);
            }
        });
    }

    /// Since when (Unix s) the game says you are downed: set by a frame's `ACTOR_DOWNED`, kept
    /// until a death, a spawn or respawn, another session or a new stream. The game sends no
    /// "revived" event, so after a revive by another player it stays set until one of those.
    pub fn downed_since(&self) -> Option<f64> {
        self.lock().downed_since
    }

    /// The running stream's source (`grpc ...`, `mock`, `replay <name>`).
    pub fn source(&self) -> String {
        self.lock().source.clone()
    }

    /// The change counter: moves on every frame, link change and Game.log update.
    pub fn seq(&self) -> u64 {
        self.lock().seq
    }

    /// Wait until the counter is past `seen` or `timeout` passed; the counter then.
    pub fn wait_change(&self, seen: u64, timeout: Duration) -> u64 {
        let g = self.lock();
        let (g, _) = self
            .inner
            .1
            .wait_timeout_while(g, timeout, |s| s.seq <= seen)
            .unwrap_or_else(PoisonError::into_inner);
        g.seq
    }

    /// Frames a second over the last 2 s, one decimal.
    pub fn hz(&self) -> f64 {
        Self::hz_at(&self.lock(), now_s())
    }

    fn hz_at(s: &State, now: f64) -> f64 {
        let n = s.rate.iter().filter(|t| **t > now - HZ_WINDOW_S).count();
        round(n as f64 / HZ_WINDOW_S, 1)
    }

    /// The frame while the stream is healthy (`None` once stale or ended).
    pub fn live_frame(&self) -> Option<Arc<Value>> {
        self.lock().live_frame(now_s()).cloned()
    }

    /// The current vehicle's `class_name` (from the latest frame, stale or not).
    pub fn vehicle_class(&self) -> Option<String> {
        let s = self.lock();
        s.frame
            .as_deref()
            .and_then(starorg_telemetry::controls::class_name)
            .map(str::to_owned)
    }

    /// The debounced context, advanced to now.
    pub fn context(&self) -> ContextView {
        self.lock().context_at(now_s())
    }

    /// Newest first.
    pub fn events(&self) -> Vec<HubEvent> {
        self.lock().events.iter().cloned().collect()
    }

    /// The Game.log reader's view (no People part), `None` while it does not run.
    pub fn gamelog(&self) -> Option<Arc<GameLogView>> {
        self.lock().gamelog.clone()
    }

    /// Every mapped action resolved against the live frame (`NO DATA` while stale), with the
    /// vehicle's capabilities from `caps`.
    pub fn control_states(
        &self,
        caps: impl FnOnce(&str) -> Option<ShipCaps>,
    ) -> starorg_telemetry::controls::ControlStatesView {
        use starorg_telemetry::controls;
        let (frame, age) = {
            let s = self.lock();
            let now = now_s();
            // A frame of an ended stream is never live, whatever its age.
            let frame = s.frame.clone().filter(|_| s.streaming());
            (frame, s.age(now))
        };
        let ship = frame
            .as_deref()
            .and_then(controls::class_name)
            .and_then(caps);
        controls::view(
            controls::embedded(),
            frame.as_deref().zip(age.or(Some(f64::INFINITY))),
            ship.as_ref().map(|c| c as &dyn controls::CapLookup),
        )
    }

    /// Everything at once, now; `caps` looks the vehicle's class up in game data (called
    /// outside the lock).
    pub fn snapshot(&self, caps: impl FnOnce(&str) -> Option<ShipCaps>) -> HubSnapshot {
        self.snapshot_at(now_s(), caps)
    }

    pub fn snapshot_at(
        &self,
        now: f64,
        caps: impl FnOnce(&str) -> Option<ShipCaps>,
    ) -> HubSnapshot {
        let mut snap = {
            let mut s = self.lock();
            let context = s.context_at(now);
            let age = s.age(now);
            let live = s.live_frame(now).cloned();
            HubSnapshot {
                seq: s.seq,
                status: s.status.clone(),
                source: s.source.clone(),
                hz: Self::hz_at(&s, now),
                frames_total: s.frames_total,
                age_s: age.map(|a| round(a, 1)),
                stale: age.is_none_or(|a| a > HUB_STALE_S) || !s.streaming(),
                events: s.events.iter().cloned().collect(),
                frame: s.frame.clone(),
                capabilities: None,
                sample: sample(live.as_deref(), now),
                context,
                sentinels: s.sentinels.clone(),
                gamelog: s.gamelog.clone(),
                downed_since: s.downed_since,
            }
        };
        let class = snap
            .frame
            .as_deref()
            .and_then(starorg_telemetry::controls::class_name)
            .map(str::to_owned);
        snap.capabilities = class.and_then(|class| {
            let caps = caps(&class)?;
            Some(HubCapabilities { class, caps })
        });
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use starorg_telemetry::context::Mode;
    use starorg_telemetry::gamelog::EventKind;

    /// A synthetic frame: a ship of a made-up class, some values, `events` game events.
    fn frame(speed: f64, events: &[&str]) -> Value {
        json!({
            "game": {"state": "GAME_STATE_IN_GAME"},
            "actor": {"state": {"crew_role": "ACTOR_CREW_ROLE_PILOT"},
                      "vitals": {"heart_rate": 72.123456}},
            "vehicle": {"state": {
                "name": "TEST_Ship_100000000001", "class_name": "TEST_Ship",
                "type": "VEHICLE_TYPE_SPACESHIP", "health": 1.0,
                "flight": {"instruments": {"speed": speed, "boost": {"reserves": 3.4028235e38},
                           "g_meter": {"current": 1.5}}},
                "weapons": [{"heat": 0.1}, {"heat": 3.4028235e38}]}},
            "events": {"events": events.iter().map(|t| json!({"type": t})).collect::<Vec<_>>()}
        })
    }

    fn log_event(seq: u64, kind: EventKind, data: Option<EventData>) -> LogEvent {
        LogEvent {
            seq,
            kind,
            t_ms: Some(1_000_000),
            detail: "test detail".into(),
            data,
        }
    }

    #[test]
    fn a_new_hub_is_starting_stale_and_empty() {
        let h = BridgeHub::default();
        let s = h.snapshot_at(100.0, |_| None);
        assert_eq!(s.status, "starting");
        assert!(s.stale && s.frame.is_none() && s.age_s.is_none());
        assert_eq!(s.frames_total, 0);
        assert_eq!(s.hz, 0.0);
        assert!(s.events.is_empty() && s.sentinels.is_empty());
        assert_eq!(s.context.mode, Mode::Offline);
        assert!(s.sample["speed"].is_null() && s.sample["t"] == json!(100.0));
    }

    #[test]
    fn statuses_follow_the_link_and_the_first_frame() {
        let h = BridgeHub::default();
        h.begin("grpc 127.0.0.1:2942", status::CONNECTING);
        assert_eq!(h.snapshot(|_| None).source, "grpc 127.0.0.1:2942");
        h.set_link(&LinkStatus::Connected);
        assert_eq!(h.snapshot(|_| None).status, "connected, waiting for frames");
        h.push_frame(&frame(10.0, &[]));
        let s = h.snapshot(|_| None);
        assert_eq!(s.status, "streaming");
        assert!(!s.stale);
        h.set_link(&LinkStatus::GameNotRunning);
        let s = h.snapshot(|_| None);
        assert_eq!(s.status, "disconnected (UNAVAILABLE) - retrying");
        assert!(s.stale, "not streaming");
        assert!(s.frame.is_some(), "the last frame stays for display");
        assert!(status_of(&LinkStatus::Unreachable { reason: "x".into() }).ends_with("- retrying"));
        h.end();
        assert_eq!(h.snapshot(|_| None).status, "stream ended");
    }

    #[test]
    fn frames_count_rate_age_and_go_stale() {
        let h = BridgeHub::default();
        h.begin("mock", status::STREAMING);
        for i in 0..20 {
            h.push_frame_at(&frame(10.0 + i as f64, &[]), 1000.0 + i as f64 * 0.1);
        }
        let s = h.snapshot_at(1001.95, |_| None);
        assert_eq!(s.frames_total, 20);
        assert_eq!(s.hz, 10.0);
        assert!(s.age_s.is_some_and(|a| a <= 0.1), "{:?}", s.age_s);
        assert!(!s.stale);
        assert_eq!(s.sample["speed"], json!(29.0));
        assert_eq!(s.sample["heart_rate"], json!(72.1235), "4 places");
        assert!(s.sample["boost"].is_null(), "a sentinel is no value");
        assert_eq!(s.sample["hull"], json!(1.0));
        // Over 3 s without a frame: stale, the sample empties, the frame stays.
        let s = h.snapshot_at(1006.0, |_| None);
        assert!(s.stale && s.frame.is_some());
        assert!(s.sample["speed"].is_null());
        assert_eq!(s.hz, 0.0);
    }

    #[test]
    fn sentinels_are_listed_by_dotted_path() {
        let p = sentinel_paths(&frame(1.0, &[]));
        assert_eq!(
            p,
            [
                "vehicle.state.flight.instruments.boost.reserves",
                "vehicle.state.weapons.1.heat"
            ]
        );
        let h = BridgeHub::default();
        h.push_frame_at(&frame(1.0, &[]), 10.0);
        assert_eq!(h.snapshot_at(10.0, |_| None).sentinels, p);
    }

    #[test]
    fn frame_events_are_deduplicated_and_ids_never_go_back() {
        let h = BridgeHub::default();
        h.begin("mock", status::STREAMING);
        let dead = "GAME_EVENT_TYPE_ACTOR_DEAD";
        // The game repeats one event on a few frames: one event.
        for i in 0..3 {
            h.push_frame_at(&frame(1.0, &[dead]), 10.0 + i as f64 * 0.1);
        }
        h.push_frame_at(&frame(1.0, &[]), 10.4);
        h.push_frame_at(&frame(1.0, &[dead, dead]), 10.5);
        let ev = h.events();
        assert_eq!(ev.len(), 3);
        assert_eq!(ev.iter().map(|e| e.id).collect::<Vec<_>>(), [3, 2, 1]);
        assert!(ev.iter().all(|e| e.kind == dead && e.fields.is_empty()));
        // A new stream: the list starts over, the ids go on.
        h.begin("mock", status::STREAMING);
        assert!(h.events().is_empty());
        h.push_frame_at(&frame(1.0, &[dead]), 20.0);
        assert_eq!(h.events()[0].id, 4);
        // At most 50, newest first.
        for i in 0..120 {
            let t = if i % 2 == 0 { &[][..] } else { &[dead][..] };
            h.push_frame_at(&frame(1.0, t), 21.0 + i as f64);
        }
        let ev = h.events();
        assert_eq!(ev.len(), HUB_EVENTS_MAX);
        assert!(ev.windows(2).all(|w| w[0].id > w[1].id));
    }

    /// The downed flag: set by the game's event (the first time is kept), ended by a death, a
    /// spawn, another session or a new stream; it does not depend on the event list's length.
    #[test]
    fn downed_is_kept_until_a_new_body_or_session() {
        let h = BridgeHub::default();
        h.begin("mock", status::STREAMING);
        assert_eq!(h.downed_since(), None);
        h.push_frame_at(&frame(1.0, &["GAME_EVENT_TYPE_ACTOR_DOWNED"]), 10.0);
        h.push_frame_at(&frame(1.0, &[]), 10.5);
        h.push_frame_at(&frame(1.0, &["ACTOR_DOWNED"]), 11.0);
        assert_eq!(h.downed_since(), Some(10.0));
        assert_eq!(h.snapshot_at(11.0, |_| None).downed_since, Some(10.0));
        // Other events, more than the list keeps, do not end it.
        for i in 0..2 * HUB_EVENTS_MAX {
            let t = if i % 2 == 0 {
                &[][..]
            } else {
                &["GAME_EVENT_TYPE_ACTOR_ENTER_SEAT"][..]
            };
            h.push_frame_at(&frame(1.0, t), 12.0 + i as f64);
        }
        assert_eq!(h.downed_since(), Some(10.0));
        for end in [
            "GAME_EVENT_TYPE_ACTOR_DEAD",
            "GAME_EVENT_TYPE_ACTOR_RESPAWN",
            "ACTOR_SPAWN",
        ] {
            h.push_frame_at(&frame(1.0, &["ACTOR_DOWNED"]), 500.0);
            h.push_frame_at(&frame(1.0, &[]), 500.5);
            assert!(h.downed_since().is_some(), "{end}");
            h.push_frame_at(&frame(1.0, &[end]), 501.0);
            assert_eq!(h.downed_since(), None, "{end}");
            h.push_frame_at(&frame(1.0, &[]), 501.5);
        }
        for (n, end) in [
            EventKind::SessionJoin,
            EventKind::SessionShardChange,
            EventKind::SessionLeave,
            EventKind::Spawned,
            EventKind::Respawned,
        ]
        .into_iter()
        .enumerate()
        {
            h.push_frame_at(&frame(1.0, &["ACTOR_DOWNED"]), 600.0 + n as f64);
            h.push_frame_at(&frame(1.0, &[]), 600.5 + n as f64);
            assert!(h.downed_since().is_some(), "{end:?}");
            h.set_gamelog(None, &[log_event(n as u64 + 1, end, None)]);
            assert_eq!(h.downed_since(), None, "{end:?}");
        }
        // A Game.log event of another kind leaves it; a new stream ends it.
        h.push_frame_at(&frame(1.0, &["ACTOR_DOWNED"]), 700.0);
        h.set_gamelog(None, &[log_event(9, EventKind::Zone, None)]);
        assert_eq!(h.downed_since(), Some(700.0));
        h.begin("mock", status::STREAMING);
        assert_eq!(h.downed_since(), None);
    }

    #[test]
    fn game_log_events_carry_source_names_and_typed_fields_only() {
        let h = BridgeHub::default();
        let evs = [
            log_event(1, EventKind::SessionJoin, None),
            log_event(
                2,
                EventKind::QtArrived,
                Some(EventData::QtArrived {
                    class: "TEST_Ship".into(),
                    own: true,
                }),
            ),
            log_event(
                3,
                EventKind::NearbyShip,
                Some(EventData::NearbyShip {
                    count: 2,
                    class: None,
                    classes: vec!["TEST_A".into(), "TEST_B".into()],
                }),
            ),
            log_event(
                4,
                EventKind::Zone,
                Some(EventData::Zone {
                    kind: "armistice".into(),
                }),
            ),
        ];
        h.set_gamelog(None, &evs);
        let ev = h.events();
        assert_eq!(
            ev.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["ZONE", "NEARBY_SHIP", "QT_ARRIVED", "SESSION_JOIN"]
        );
        let j = serde_json::to_value(&ev).unwrap();
        assert_eq!(
            j[2],
            json!({"id": 2, "t": 1000.0, "type": "QT_ARRIVED", "detail": "test detail",
                   "class": "TEST_Ship", "self": true})
        );
        assert_eq!(j[1]["count"], json!(2));
        assert_eq!(j[1]["classes"], json!(["TEST_A", "TEST_B"]));
        assert_eq!(j[0]["kind"], json!("armistice"));
        assert!(j[3].get("class").is_none());
        // A refinery notice: its count and the station as `text`, nothing else.
        let (kind, f) = log_event_parts(&log_event(
            5,
            EventKind::RefineryDone,
            Some(EventData::RefineryDone {
                count: 2,
                station: "Mock Station Two".into(),
            }),
        ));
        assert_eq!(kind, "REFINERY_DONE");
        assert_eq!(
            Value::Object(f),
            json!({"count": 2, "text": "Mock Station Two"})
        );
    }

    #[test]
    fn the_session_card_fields_do_not_reach_the_bridge_events() {
        for (kind, data) in [
            (EventKind::Respawned, EventData::Respawned { died: true }),
            (
                EventKind::VehicleDestroyed,
                EventData::VehicleDestroyed {
                    class: "TEST_Ship".into(),
                    own: true,
                    soft: false,
                },
            ),
            (
                EventKind::SessionSystem,
                EventData::Arena {
                    mode: "EA_TestMode".into(),
                    map: Some("EA_TestMap".into()),
                },
            ),
        ] {
            let with = log_event_parts(&log_event(1, kind, Some(data)));
            assert_eq!(with, log_event_parts(&log_event(1, kind, None)));
            assert!(with.1.is_empty());
        }
    }

    #[test]
    fn the_game_log_view_is_kept_without_people() {
        let mut log = starorg_telemetry::gamelog::GameLog::new(true);
        for l in starorg_telemetry::gamelog::mock::session_lines(1_000_000, true) {
            log.fold_line(&l);
        }
        let view = log.view("mock", true, 0);
        assert!(view.people.is_some(), "the fixture lists people");
        let h = BridgeHub::default();
        h.set_gamelog(Some(&view), &[]);
        let kept = h.gamelog().unwrap();
        assert!(kept.people.is_none() && kept.events.is_empty());
        h.set_gamelog(None, &[]);
        assert!(h.gamelog().is_none());
    }

    #[test]
    fn context_and_capabilities_come_from_the_frame() {
        let h = BridgeHub::default();
        h.begin("mock", status::STREAMING);
        h.push_frame_at(&frame(1.0, &[]), 50.0);
        let s = h.snapshot_at(50.0, |class| {
            (class == "TEST_Ship").then(|| ShipCaps {
                mining: true,
                ..ShipCaps::default()
            })
        });
        assert_eq!(s.context.mode, Mode::Pilot);
        assert_eq!(s.context.ship.as_deref(), Some("TEST_Ship"));
        let caps = s.capabilities.unwrap();
        assert!(caps.class == "TEST_Ship" && caps.caps.mining);
        let j = serde_json::to_value(h.snapshot_at(50.0, |_| None)).unwrap();
        assert!(j["capabilities"].is_null(), "unknown class");
        assert!(j.get("seq").is_none() && j.get("gamelog").is_none());
        for k in [
            "status",
            "source",
            "hz",
            "frames_total",
            "age_s",
            "stale",
            "events",
            "frame",
            "sample",
            "context",
            "sentinels",
        ] {
            assert!(j.get(k).is_some(), "{k}");
        }
        // Long without a frame: offline once its hold has passed (from the first read that
        // saw it stale).
        assert_eq!(h.snapshot_at(70.0, |_| None).context.mode, Mode::Pilot);
        assert_eq!(h.snapshot_at(76.0, |_| None).context.mode, Mode::Offline);
        assert_eq!(h.vehicle_class().as_deref(), Some("TEST_Ship"));
    }

    #[test]
    fn control_states_need_a_live_streaming_frame() {
        let h = BridgeHub::default();
        let v = h.control_states(|_| None);
        assert!(v.stale && v.frame_age_s.is_none());
        h.begin("mock", status::STREAMING);
        h.push_frame(&frame(1.0, &[]));
        let v = h.control_states(|_| None);
        assert!(!v.stale, "{:?}", v.frame_age_s);
        h.end();
        assert!(h.control_states(|_| None).stale, "an ended stream");
    }

    #[test]
    fn alerts_get_ids_of_the_process_and_outlive_a_new_stream() {
        let a = |rule: &str, at_ms: u64| Alert {
            rule: rule.into(),
            severity: Severity::Critical,
            text: format!("{rule} text"),
            speech: None,
            sound: None,
            value: Some(0.123456),
            at_ms,
            test: false,
            plan: None,
            pc_sound: false,
            stream_plan: None,
            sound_only: false,
            local_only: false,
        };
        let h = BridgeHub::default();
        let boot = h.boot();
        assert!(boot.len() > 4 && boot.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(h.alert_last_id(), 0);
        let seq = h.seq();
        h.push_alerts(&[]);
        assert_eq!(h.seq(), seq, "nothing pushed, nothing changed");
        h.push_alerts(&[a("health_low", 2_000_500), a("boost_low", 2_001_000)]);
        assert!(h.seq() > seq);
        let list = h.alerts();
        assert_eq!(list.iter().map(|x| x.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(list[1].t, 2000.5);
        assert_eq!(list[1].value, Some(0.1235));
        assert!(list.iter().all(|x| x.boot == boot));
        // `supersedes` from the default rules.
        let health_low = starorg_telemetry::alerts::defaults()
            .into_iter()
            .find(|r| r.id == "health_low")
            .unwrap();
        assert_eq!(list[1].supersedes, health_low.supersedes);
        assert_eq!(
            h.alerts_since(1).iter().map(|x| x.id).collect::<Vec<_>>(),
            [2]
        );
        assert_eq!(h.events()[0].kind, "ALERT");
        // A new stream: the events go, the alerts and their ids stay.
        h.begin("mock", status::STREAMING);
        assert!(h.events().is_empty());
        assert_eq!(h.alerts().len(), 2);
        assert_eq!(h.boot(), boot);
        h.push_alerts(&[a("boost_low", 3_000_000)]);
        assert_eq!(h.alert_last_id(), 3);
        for i in 0..60 {
            h.push_alerts(&[a("boost_low", 4_000_000 + i)]);
        }
        assert_eq!(h.alerts().len(), HUB_ALERTS_MAX);
    }

    #[test]
    fn a_sample_only_once_a_frame_came() {
        let h = BridgeHub::default();
        assert!(h.sample_now().is_none());
        h.begin("mock", status::STREAMING);
        h.push_frame(&frame(12.0, &[]));
        let s = h.sample_now().unwrap();
        assert_eq!(s["speed"], json!(12.0));
    }

    #[test]
    fn a_change_wakes_a_waiter() {
        let h = BridgeHub::default();
        let seen = h.seq();
        assert_eq!(h.wait_change(seen, Duration::from_millis(10)), seen);
        let h2 = h.clone();
        let t = std::thread::spawn(move || h2.wait_change(seen, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(50));
        h.set_link(&LinkStatus::Connecting);
        assert!(t.join().unwrap() > seen);
    }
}
