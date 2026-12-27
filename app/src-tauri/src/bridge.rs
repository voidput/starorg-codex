//! The telemetry bridge's routes (docs/plans/specs/sc-telemetry-port.md, steps D4 and D8): a
//! port of sc-telemetry `server.py`'s read-only HTTP API (commit 9d74f91) for the two local
//! key-deck clients (the OpenDeck plugin and Edge Dash), served by `starorg-bridge` on
//! `127.0.0.1` only, over the [`BridgeHub`] the stream host feeds.
//!
//! Off by default. The server listens only while Live telemetry and the `[bridge]` switch are
//! both on and a channel can stream
//! ([`crate::contract::telemetry::TelemetryBackend::telemetry_bridge_sync`]), on the
//! `[bridge]` port, never another one (a taken port is an error, the bridge stays off). It
//! stops when either switch goes off and when the app quits.
//!
//! What is served (every route `GET`, every answer JSON unless noted):
//! - `/events`: a `text/event-stream` of unnamed snapshot events (the `/api/snapshot` body)
//!   on every change and at least once a second (a client reconnects after 5 s of silence),
//!   plus named `alert` events (`{"seq", "kind": "toast", "alert"}`, toasts only) while
//!   Notifications is not Off.
//! - `/api/snapshot`, `/api/session` (the public view: never an address or session id),
//!   `/api/signals` (classes and counts, never an entity id), `/api/history` (4 samples a
//!   second for 180 s, all eight series), `/api/actions` and `/api/action-states` (with an
//!   `ETag`), `/api/control-states`, `/api/context`, `/api/medical` (the downed flag and the
//!   injuries last reported: [`public_medical`]), `/api/ship`, `/api/ships`,
//!   `/api/alerts`, `/api/missions` (step M8: only `server.health`, for the OpenDeck
//!   "server health" key; no contract, run, cooldown or wallet value), `/api/refinery` (the
//!   player's refinery orders: station, due time and status; never the note or the ores),
//!   `/api/timers` (the hangar cycle, the countdowns started by hand and the vault door).
//! - `POST /api/trigger` (D7): a key press, refused unless "Allow key presses from the bridge"
//!   and "Allow game actions" are both on, through the same gate as the Live telemetry
//!   screen ([`Ctx::trigger`] has the whole ladder). A dangerous action is refused (`409`)
//!   unless the user approved that exact action in Settings and the client confirmed it.
//!   Every accepted press is one Activity line (action name, status, HTTP code; nothing the
//!   client sent beyond a valid action name). Refusals are too, except that after one the
//!   next ones for [`REFUSED_WINDOW`] are counted into one summary line ([`RefusedLines`]).
//!
//! Every frame served is masked first ([`mask_frame`]): the wallet balance and the player
//! name never carry a value, whatever the client. Everything else in the frame is served as
//! the game sends it (decision 5), including the tracked mission's text, the ship's and
//! seat's names (which can end in an entity id) and the shard ids in `game.debug`
//! ([`FRAME_SERVED_AS_SENT`]). The People roster is never served (`people` is always
//! `null`). Not served, so `404`: see [`NOT_SERVED`] (the private session,
//! People, `/api/missions/ship`, stats, the dashboard pages, shield faces and every
//! alert-changing route). `GET /` answers a short static page ([`ROOT_PAGE`]) that says what
//! the bridge is and lists the routes programs use: no data, no script, a strict CSP.
//!
//! Nothing here writes a file or sends anything off this PC; the only requests noted in
//! Activity are key presses.

use crate::contract::telemetry::TelemetryBackend;
use crate::telemetry_hub::{BridgeHub, HUB_ALERTS_MAX, HubCapabilities, SERIES};
use serde_json::{Map, Value, json};
use starorg_bridge::{
    BridgeError, BridgeServer, Config, Reply, Request, Router, SseEvent, SseSender, etag_of,
};
use starorg_telemetry::alerts::{self, AlertSettings, Notifications};
use starorg_telemetry::gamelog::GameLogView;
use starorg_telemetry::shipcaps::ShipCaps;
use starorg_telemetry::trigger::{self, MAX_HOLD_MS, STATUS_PREFIX};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

/// The backend the routes read through (game data, the alert settings). Weak: the server
/// never keeps the backend alive.
pub type BackendRef = Weak<dyn TelemetryBackend + Send + Sync>;

/// A snapshot event goes out at least this often, changed or not (sc-telemetry's heartbeat).
pub const HEARTBEAT: Duration = Duration::from_secs(1);
/// `/api/history` sample spacing (sc-telemetry `SAMPLE_HZ` 4).
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
/// `/api/history` length, seconds (sc-telemetry `HISTORY_S`).
pub const HISTORY_S: usize = 180;
const HISTORY_MAX: usize = 4 * HISTORY_S;
/// How long a ship class's capabilities are kept before game data is asked again.
const CAPS_TTL: Duration = Duration::from_secs(10);
/// A non-empty action list is kept this long (sc-telemetry `ACTIONS_CACHE_S`).
const ACTIONS_TTL: Duration = Duration::from_secs(30);
/// An empty or failed action list is kept this long, so repeated asks do not each call the
/// game.
const ACTIONS_EMPTY_TTL: Duration = Duration::from_secs(5);
/// How long the Notifications choice is kept for filtering `ALERT` events out of snapshots
/// (it is read from `config.toml`).
const NOTIFICATIONS_TTL: Duration = Duration::from_secs(1);
/// Refused key presses after the first are counted, not listed, for this long; then one
/// summary line goes to Activity. Every accepted press keeps its own line.
pub const REFUSED_WINDOW: Duration = Duration::from_secs(10);
/// Largest `POST /api/trigger` body (sc-telemetry `TRIGGER_BODY_MAX`; a press is ~60 bytes).
pub const TRIGGER_BODY_MAX: usize = 1024;
/// How often the event pump looks at its stop flag while nothing changes.
const STOP_POLL: Duration = Duration::from_millis(200);

/// Fields of `actor.state` removed from every frame served (decision 5): the wallet balance
/// and the player's own handle.
pub const MASKED: [&str; 2] = ["uec_balance", "player_name"];

/// Frame fields sc-telemetry's own spec marks private that the bridge still serves as the
/// game sends them (decision 5 masks only [`MASKED`]; the OpenDeck plugin reads the mission,
/// shard and ship name keys). The docs list them; a test pins that they are served.
pub const FRAME_SERVED_AS_SENT: [&str; 6] = [
    "/vehicle/state/name",
    "/actor/state/seat_name",
    "/actor/state/tracked_contract",
    "/game/debug/shard_id",
    "/game/debug/shard_name",
    "/header/game_time_unix_ms",
];

/// The hub's event type for an alert.
const ALERT_EVENT: &str = "ALERT";

/// The `GET` routes served (`/events` is the event stream).
pub const SERVED: &[&str] = &[
    "/events",
    "/api/snapshot",
    "/api/session",
    "/api/signals",
    "/api/history",
    "/api/actions",
    "/api/action-states",
    "/api/control-states",
    "/api/context",
    "/api/medical",
    "/api/ship",
    "/api/ships",
    "/api/alerts",
    "/api/missions",
    "/api/refinery",
    "/api/timers",
];

/// The `POST` route served (a key press; refused unless the user allowed key presses).
pub const TRIGGER_PATH: &str = "/api/trigger";

/// sc-telemetry routes that are not served here (they answer `404`).
pub const NOT_SERVED: &[&str] = &[
    "/missions",
    "/stats",
    "/favicon.ico",
    "/api/session/private",
    "/api/people",
    "/api/people/settings",
    "/api/people/cache",
    "/api/missions/ship",
    "/api/stats",
    "/api/shield-faces",
    "/api/alerts/rules",
    "/api/alerts/test",
    "/api/alerts/mute",
    "/api/alerts/audio",
    "/api/alerts/audio-client",
];

/// `GET /`: what someone who opens the bridge's address in a browser sees. Static text the app
/// wrote (no port, no telemetry, no script or style), served with [`Reply::html`]'s strict
/// headers. The test `root_page_is_static_and_lists_routes` keeps the route list in step with
/// the router.
pub const ROOT_PAGE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="light dark">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>StarOrg Codex telemetry bridge</title>
</head>
<body>
<h1>StarOrg Codex telemetry bridge</h1>
<p>This is the StarOrg Codex telemetry bridge on this PC. It serves your Live telemetry to programs on this computer, such as Stream Deck keys and dashboards. There is nothing to use here in a browser, and this page shows no data.</p>
<p>Only programs on this PC can reach it. It runs while Live telemetry and the bridge are both on: StarOrg Codex, Settings > Add-ons > Telemetry bridge.</p>
<h2>Endpoints programs use</h2>
<ul>
<li><code>GET /events</code>: live updates (server-sent events)</li>
<li><code>GET /api/snapshot</code>: the latest state</li>
<li><code>GET /api/session</code>, <code>/api/signals</code>, <code>/api/history</code>, <code>/api/actions</code>, <code>/api/action-states</code>, <code>/api/control-states</code>, <code>/api/context</code>, <code>/api/medical</code>, <code>/api/ship</code>, <code>/api/ships?class=</code>, <code>/api/alerts</code>, <code>/api/missions</code>, <code>/api/refinery</code>, <code>/api/timers</code></li>
<li><code>POST /api/trigger</code>: key presses, refused unless allowed in Settings</li>
</ul>
<p>Documentation: <a href="https://github.com/voidput/starorg-codex/blob/main/docs/telemetry-bridge.md">docs/telemetry-bridge.md</a></p>
</body>
</html>
"#;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn round(v: f64, places: i32) -> f64 {
    let p = 10f64.powi(places);
    (v * p).round() / p
}

/// Unix ms to Unix seconds (3 places), as sc-telemetry's times are.
fn secs(ms: Option<i64>) -> Option<f64> {
    ms.map(|m| round(m as f64 / 1000.0, 3))
}

/// Removes [`MASKED`] from a frame (in place). The hub's own frame is never touched: callers
/// mask their serialised copy.
pub fn mask_frame(frame: &mut Value) {
    if let Some(st) = frame
        .pointer_mut("/actor/state")
        .and_then(Value::as_object_mut)
    {
        for k in MASKED {
            st.remove(k);
        }
    }
}

/// sc-telemetry `gamelog.public_view` from the Game.log view: no server address, port or
/// session id ever (codex never keeps them), times in Unix seconds. `null` while the reader
/// does not run.
pub fn public_session(g: Option<&GameLogView>, now_ms: i64) -> Value {
    let Some(g) = g else {
        return Value::Null;
    };
    let s = &g.session;
    json!({
        "channel": s.channel,
        "build": s.build,
        "shard": s.shard,
        "region_code": s.region_code,
        "region_name": s.region_name,
        "location_id": null,
        "system": s.system,
        "joined_at": secs(s.joined_ms),
        "log_started_at": s.log_started,
        "queue_name": s.queue_name,
        "queue_position": s.queue_position,
        "queue_eta_s": s.queue_eta_s,
        "queue_at": secs(s.queue_at_ms),
        "hub": s.hub,
        "hub_status": s.hub_status,
        "hub_at": secs(s.hub_at_ms),
        "disconnects": s.disconnects,
        "last_disconnect_reason": s.last_disconnect_reason,
        "last_disconnect_cause": s.last_disconnect_cause,
        "last_disconnect_at": secs(s.last_disconnect_at_ms),
        "last_disconnect_uptime_s": s.last_disconnect_uptime_s,
        "last_disconnect_expected": s.last_disconnect_expected,
        "last_load_s": s.last_load_s,
        "login_s": s.login_s,
        "shard_short": s.shard_short,
        "source": g.source,
        "log_found": g.found,
        "has_server_address": false,
        "has_session_ids": false,
        "log_age_s": g
            .log_written_ms
            .map(|w| round((now_ms - w).max(0) as f64 / 1000.0, 1)),
    })
}

/// sc-telemetry `SignalsState.public()`: zone, armistice, jurisdiction, nearby ship classes
/// with counts and times, your own ship's class. Never an entity id. `null` while the reader
/// does not run.
pub fn public_signals(g: Option<&GameLogView>) -> Value {
    let Some(g) = g else {
        return Value::Null;
    };
    let s = &g.signals;
    let nearby: Vec<Value> = s
        .nearby
        .iter()
        .map(|n| {
            json!({
                "class": n.class,
                "display": n.display,
                "count": n.count,
                "first_seen": secs(n.first_ms),
                "last_seen": secs(n.last_ms),
            })
        })
        .collect();
    json!({
        "zone": s.zone.as_ref().map(|z| json!({
            "kind": z.kind,
            "text": z.text,
            "since": secs(z.since_ms),
        })),
        "armistice": s.armistice,
        "jurisdiction": s.jurisdiction,
        "nearby": nearby,
        "nearby_count": s.nearby_count,
        "nearby_classes": s.nearby_classes,
        "own_ship": s.own_ship.as_ref().map(|o| json!({
            "class": o.class,
            "display": o.display,
            "source": o.source,
        })),
    })
}

/// Body parts in the order `/api/medical` lists them (head first).
const MEDICAL_PARTS: [&str; 6] = [
    "head",
    "torso",
    "left_arm",
    "right_arm",
    "left_leg",
    "right_leg",
];
/// An injury is `stale` this long (seconds) after its last notice (sc-telemetry
/// `INJURY_STALE_S`).
const INJURY_STALE_S: f64 = 1800.0;

/// sc-telemetry `MedicalState.view()`: `{downed, downed_since, injuries}`. Both parts are
/// "last reported", not "current": the game sends no healed or revived signal.
///
/// - `downed`: the hub's flag ([`BridgeHub::downed_since`]).
/// - `injuries`: the Game.log reader's ([`starorg_telemetry::gamelog::injuries`]), one per
///   body part in body order, each `{part, severity, tier, since, stale}` with `since` the
///   time of its last notice. `null` while the reader does not run: unknown, not "none". A
///   part or severity outside sc-telemetry's lists, or a notice without a tier, is left out.
pub fn public_medical(downed_since: Option<f64>, g: Option<&GameLogView>, now_ms: i64) -> Value {
    let injuries = g.map(|g| {
        let mut rows: Vec<(usize, Value)> = g
            .signals
            .injuries
            .iter()
            .filter_map(|i| {
                let at = MEDICAL_PARTS.iter().position(|p| *p == i.part)?;
                let tier = i.tier?;
                if !matches!(i.severity.as_str(), "minor" | "moderate" | "severe") {
                    return None;
                }
                let stale = i
                    .last_ms
                    .is_some_and(|t| (now_ms - t) as f64 / 1000.0 > INJURY_STALE_S);
                Some((
                    at,
                    json!({
                        "part": i.part,
                        "severity": i.severity,
                        "tier": tier,
                        "since": secs(i.last_ms),
                        "stale": stale,
                    }),
                ))
            })
            .collect();
        rows.sort_by_key(|(at, _)| *at);
        rows.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
    });
    json!({
        "downed": downed_since.is_some(),
        "downed_since": downed_since.map(|t| round(t, 3)),
        "injuries": injuries,
    })
}

/// sc-telemetry `AlertService.rules_summary()` of the rules as the user has them.
pub fn rules_summary(settings: &AlertSettings) -> Vec<Value> {
    let (rules, _) = alerts::apply_overrides(&alerts::defaults(), &settings.overrides);
    rules
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "kind": r.trigger.kind(),
                "enabled": r.enabled,
                "severity": r.severity,
                "scope": r.scope,
                "verified": r.verified,
                "description": r.description,
                "message": r.message,
                "speech": r.speech,
            })
        })
        .collect()
}

/// The embedded action-to-state map, verbatim, and its `ETag`.
fn action_map() -> &'static (Value, String) {
    static MAP: OnceLock<(Value, String)> = OnceLock::new();
    MAP.get_or_init(|| {
        let v: Value = serde_json::from_str(starorg_telemetry::controls::MAP_JSON)
            .expect("the embedded action_state_map.json parses");
        let tag = etag_of(&v);
        (v, tag)
    })
}

/// An open event stream and the newest alert id when it opened: only later alerts reach it
/// as toasts (the earlier ones are in its first snapshot's events).
struct Client {
    tx: SseSender,
    since_alert: u64,
}

/// What every route and the event pump share.
struct Ctx {
    hub: BridgeHub,
    backend: BackendRef,
    /// (Unix s, sample), oldest first.
    history: Mutex<VecDeque<(f64, Map<String, Value>)>>,
    /// The last class looked up, its capabilities and when.
    caps: Mutex<Option<(String, Option<ShipCaps>, Instant)>>,
    /// The last `/api/actions` body, when, and how long it is kept.
    actions: Mutex<Option<(Instant, Duration, Value)>>,
    /// Open event streams.
    clients: Mutex<Vec<Client>>,
    /// Whether Notifications is not Off, and when that was read.
    notifications: Mutex<Option<(Instant, bool)>>,
    /// Refused key press lines held back from Activity.
    refused: Mutex<RefusedLines>,
}

/// Refused key press lines for Activity: the first refusal is written, later ones within
/// [`REFUSED_WINDOW`] are only counted, and the count goes out as one summary line once the
/// window is over. A web page in the browser can send refused requests as fast as it likes;
/// this keeps them from pushing the user's real history out of Activity.
#[derive(Debug, Default)]
pub struct RefusedLines {
    /// Start of the window in which refusals are only counted.
    since: Option<Instant>,
    held: u32,
}

impl RefusedLines {
    /// A refusal at `now`: `true` when its own line is written, `false` when it is counted.
    pub fn note(&mut self, now: Instant) -> bool {
        match self.since {
            Some(t) if now.saturating_duration_since(t) < REFUSED_WINDOW => {
                self.held = self.held.saturating_add(1);
                false
            }
            _ => {
                self.since = Some(now);
                self.held = 0;
                true
            }
        }
    }

    /// The summary line due at `now` (or at once with `force`, when the server stops). After
    /// a summary the window starts again, so a flood that goes on gives one line per window.
    pub fn flush(&mut self, now: Instant, force: bool) -> Option<String> {
        self.flush_count(now, force).map(refused_summary)
    }

    /// [`RefusedLines::flush`]'s count only, for a caller that words its own summary (LAN
    /// view's per-device lines).
    pub fn flush_count(&mut self, now: Instant, force: bool) -> Option<u32> {
        let t = self.since?;
        if !force && now.saturating_duration_since(t) < REFUSED_WINDOW {
            return None;
        }
        let n = std::mem::take(&mut self.held);
        if n == 0 {
            self.since = None;
            return None;
        }
        self.since = (!force).then_some(now);
        Some(n)
    }
}

/// The Activity line for refused key presses that were counted, not listed.
pub fn refused_summary(n: u32) -> String {
    let what = if n == 1 { "press" } else { "presses" };
    format!(
        "Telemetry bridge: {n} more key {what} refused (counted, not listed one by one, within {} s)",
        REFUSED_WINDOW.as_secs()
    )
}

impl Ctx {
    fn new(hub: BridgeHub, backend: BackendRef) -> Self {
        Self {
            hub,
            backend,
            history: Mutex::default(),
            caps: Mutex::default(),
            actions: Mutex::default(),
            clients: Mutex::default(),
            notifications: Mutex::default(),
            refused: Mutex::default(),
        }
    }

    /// One Activity line of a key press request. A refused one (`warn`) goes through
    /// [`RefusedLines`]; an accepted one is always written.
    fn press_activity(&self, line: &str, warn: bool) {
        if warn && !lock(&self.refused).note(Instant::now()) {
            return;
        }
        if let Some(b) = self.backend() {
            b.telemetry_bridge_activity(line, warn);
        }
    }

    /// Writes the refused-presses summary when one is due (`force`: now, the server stops).
    fn flush_refused(&self, force: bool) {
        let line = lock(&self.refused).flush(Instant::now(), force);
        if let (Some(line), Some(b)) = (line, self.backend()) {
            b.telemetry_bridge_activity(&line, true);
        }
    }

    /// [`Ctx::notifications_on`], read at most once per [`NOTIFICATIONS_TTL`].
    fn notifications_on_cached(&self) -> bool {
        if let Some((at, on)) = *lock(&self.notifications)
            && at.elapsed() < NOTIFICATIONS_TTL
        {
            return on;
        }
        let on = self.notifications_on();
        *lock(&self.notifications) = Some((Instant::now(), on));
        on
    }

    fn backend(&self) -> Option<Arc<dyn TelemetryBackend + Send + Sync>> {
        self.backend.upgrade()
    }

    fn caps(&self, class: &str) -> Option<ShipCaps> {
        if let Some((c, caps, at)) = &*lock(&self.caps)
            && c == class
            && at.elapsed() < CAPS_TTL
        {
            return *caps;
        }
        let caps = self.backend().and_then(|b| b.telemetry_ship_caps(class));
        *lock(&self.caps) = Some((class.to_owned(), caps, Instant::now()));
        caps
    }

    /// The alert settings, `None` without a backend.
    fn alert_settings(&self) -> Option<crate::contract::telemetry::TelemetryAlerts> {
        self.backend().and_then(|b| b.telemetry_alerts().ok())
    }

    fn notifications_on(&self) -> bool {
        self.alert_settings()
            .is_some_and(|v| v.settings.notifications != Notifications::Off)
    }

    /// sc-telemetry `Hub.snapshot()`, masked, with the public session and signals; `people`
    /// is always `null`. While Notifications is Off the `ALERT` events are left out, as
    /// `/api/alerts` leaves out its alerts.
    fn snapshot(&self) -> Value {
        let mut snap = self.hub.snapshot(|c| self.caps(c));
        if snap.events.iter().any(|e| e.kind == ALERT_EVENT) && !self.notifications_on_cached() {
            snap.events.retain(|e| e.kind != ALERT_EVENT);
        }
        let gamelog = snap.gamelog.clone();
        let mut v = serde_json::to_value(&snap).unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            if let Some(f) = o.get_mut("frame") {
                mask_frame(f);
            }
            o.insert(
                "session".into(),
                public_session(gamelog.as_deref(), now_ms()),
            );
            o.insert("signals".into(), public_signals(gamelog.as_deref()));
            o.insert(
                "medical".into(),
                public_medical(snap.downed_since, gamelog.as_deref(), now_ms()),
            );
            o.insert("people".into(), Value::Null);
        }
        v
    }

    fn history(&self) -> Value {
        let h = lock(&self.history);
        let t: Vec<f64> = h.iter().map(|(t, _)| *t).collect();
        let mut series = Map::new();
        for (name, _) in SERIES {
            let col: Vec<Value> = h
                .iter()
                .map(|(_, s)| s.get(name).cloned().unwrap_or(Value::Null))
                .collect();
            series.insert(name.into(), Value::Array(col));
        }
        json!({
            "interval_s": SAMPLE_INTERVAL.as_secs_f64(),
            "t": t,
            "series": series,
        })
    }

    fn sample(&self) {
        let Some(s) = self.hub.sample_now() else {
            return;
        };
        let t = s.get("t").and_then(Value::as_f64).unwrap_or_default();
        let mut row = s;
        row.remove("t");
        let mut h = lock(&self.history);
        h.push_back((t, row));
        while h.len() > HISTORY_MAX {
            h.pop_front();
        }
    }

    /// sc-telemetry `/api/actions`: the game's triggerable actions (kept 30 s once the game
    /// lists some; an empty or failed answer is kept 5 s), the dangerous ones, `keybind`
    /// always `null` (decision 19).
    fn actions(&self) -> Value {
        if let Some((at, ttl, v)) = &*lock(&self.actions)
            && at.elapsed() < *ttl
        {
            return v.clone();
        }
        let v = self.actions_now();
        let full = v["actions"].as_array().is_some_and(|a| !a.is_empty());
        let ttl = if full { ACTIONS_TTL } else { ACTIONS_EMPTY_TTL };
        *lock(&self.actions) = Some((Instant::now(), ttl, v.clone()));
        v
    }

    /// The action list as the game gives it now (no cache).
    fn actions_now(&self) -> Value {
        let dangerous = crate::telemetry::dangerous();
        let Some(b) = self.backend() else {
            return json!({"actions": [], "dangerous": dangerous, "source": "none"});
        };
        match b.telemetry_actions() {
            Ok(a) => {
                let list: Vec<Value> = a
                    .actions
                    .iter()
                    .map(|x| {
                        json!({
                            "action_name": x.action_name,
                            "category": x.category,
                            "holdable": x.holdable,
                            "keybind": null,
                        })
                    })
                    .collect();
                // The synthetic stream's list is sc-telemetry's "fake" one.
                let source = if a.source == "mock" {
                    "fake"
                } else {
                    &a.source
                };
                let mut v = json!({"actions": list, "dangerous": a.dangerous, "source": source});
                if let Some(e) = &a.error {
                    v["error"] = Value::from(e.clone());
                }
                v
            }
            Err(e) => json!({
                "actions": [],
                "dangerous": dangerous,
                "source": "none",
                "error": e.message,
            }),
        }
    }

    fn ship(&self) -> Value {
        let class = self.hub.vehicle_class();
        let capabilities = class.as_deref().and_then(|c| {
            Some(HubCapabilities {
                class: c.to_owned(),
                caps: self.caps(c)?,
            })
        });
        json!({"class": class, "capabilities": capabilities, "gamedata": null})
    }

    fn ships(&self, req: &Request) -> Reply {
        let Some(class) = req.query_param("class") else {
            let classes = self
                .backend()
                .map(|b| b.telemetry_ship_classes())
                .unwrap_or_default();
            return Reply::json(200, &json!({"classes": classes, "gamedata": null}));
        };
        match self.caps(&class) {
            Some(caps) => Reply::json(
                200,
                &json!({
                    "class": class,
                    "capabilities": HubCapabilities { class: class.clone(), caps },
                    "gamedata": null,
                }),
            ),
            None => Reply::json(
                404,
                &json!({"class": class, "capabilities": null, "gamedata": null}),
            ),
        }
    }

    /// sc-telemetry `/api/alerts` (D8): recent alerts newest first (`?n=`, at most 50), the
    /// rules whose condition holds now (only with a live frame), the rules summary and this
    /// process's alert id series. Nothing recent or active while Notifications is Off.
    fn alerts(&self, req: &Request) -> Value {
        let n = req
            .query_param("n")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(HUB_ALERTS_MAX)
            .min(HUB_ALERTS_MAX);
        let view = self.alert_settings();
        let notifications = view
            .as_ref()
            .map_or(Notifications::Off, |v| v.settings.notifications);
        let on = notifications != Notifications::Off;
        let recent: Vec<Value> = if on {
            self.hub
                .alerts()
                .into_iter()
                .take(n)
                .filter_map(|a| serde_json::to_value(a).ok())
                .collect()
        } else {
            Vec::new()
        };
        let mut active = match &view {
            Some(v) if on && self.hub.live_frame().is_some() => v.active.clone(),
            _ => Vec::new(),
        };
        active.sort();
        let rules = view
            .as_ref()
            .map(|v| rules_summary(&v.settings))
            .unwrap_or_default();
        json!({
            "recent": recent,
            "active": active,
            "rules": rules,
            "boot": self.hub.boot(),
            "notifications": notifications,
        })
    }

    /// sc-telemetry `/api/missions` cut down to `server.health` (spec step M8): `{"available":
    /// true, "server": {"health": {...}}}` while "Missions" runs, else `{"available": false}`
    /// (the OpenDeck key shows N/A). The health holds a level, a score, up to three short
    /// reasons and counts; nothing else of the missions view is served.
    fn missions(&self) -> Value {
        match self
            .backend()
            .and_then(|b| b.telemetry_host().missions_health())
        {
            Some(h) => json!({"available": true, "server": {"health": h}}),
            None => json!({"available": false}),
        }
    }

    /// `POST /api/trigger` (sc-telemetry `server.py` `/api/trigger`, spec step D7). The
    /// Host/Origin guard (`403 FORBIDDEN`), the media type (`415`) and the size (`413`,
    /// 1024 bytes) are checked by the server before this runs ([`trigger_refused`] notes
    /// them). Then, in order:
    /// - `400 BAD_REQUEST`: not JSON, not an object, `action_name` not 1-64 of a-z 0-9 _,
    ///   `hold_ms` not null or an integer 1-10000;
    /// - `403 FORBIDDEN`: "Allow key presses from the bridge" is off (or the app is not
    ///   ready);
    /// - `409 CONFIRM_REQUIRED`: a dangerous action the user did not approve in Settings,
    ///   or an approved one without `"confirm": true` (a client's confirm alone never
    ///   counts);
    /// - the shared gate: "Allow game actions" off `403 FORBIDDEN`; not listed by the game
    ///   `200 UNKNOWN_ACTION`; not holdable `200 HOLD_NOT_ALLOWED`; the last press of this
    ///   action still waiting for the game (any client) or answered under 1 s ago
    ///   `429 RATE_LIMITED`;
    /// - the call failed (game gone, no stream, timeout) `502 BRIDGE_ERROR`;
    /// - else `200` with the game's answer (`TRIGGER_GAME_ACTION_STATUS_<NAME>`).
    ///
    /// Every answer is `{"status", "message"}`. Every accepted press (`200`) is one Activity
    /// line; refusals go through [`RefusedLines`] (the first written, the rest counted).
    fn trigger(&self, req: &Request) -> Reply {
        let backend = self.backend();
        let mut hold: Option<u32> = None;
        let reply = |http: u16, status: &str, message: &str, name: Option<&str>, hold| {
            self.press_activity(&trigger_line(name, hold, status, http), http != 200);
            Reply::json(http, &json!({"status": status, "message": message}))
        };
        let body: Value = match serde_json::from_slice(req.body()) {
            Ok(v) => v,
            Err(_) => return reply(400, "BAD_REQUEST", "body is not valid JSON", None, None),
        };
        let Some(o) = body.as_object() else {
            return reply(400, "BAD_REQUEST", "body must be a JSON object", None, None);
        };
        let name = match o.get("action_name").and_then(Value::as_str) {
            Some(n) if trigger::valid_action_name(n) => n.to_owned(),
            _ => {
                return reply(
                    400,
                    "BAD_REQUEST",
                    "action_name must match ^[a-z0-9_]+$ (1-64 chars)",
                    None,
                    None,
                );
            }
        };
        let n = Some(name.as_str());
        match o.get("hold_ms") {
            None | Some(Value::Null) => {}
            Some(v) => match v.as_u64().and_then(|h| u32::try_from(h).ok()) {
                Some(h) if (1..=MAX_HOLD_MS).contains(&h) => hold = Some(h),
                _ => {
                    return reply(
                        400,
                        "BAD_REQUEST",
                        "hold_ms must be an integer 1..10000 or null",
                        n,
                        None,
                    );
                }
            },
        }
        let confirm = o.get("confirm") == Some(&Value::Bool(true));
        let Some(b) = &backend else {
            return reply(
                403,
                "FORBIDDEN",
                "the app is not ready for key presses",
                n,
                hold,
            );
        };
        let prefs = b.telemetry_bridge_prefs();
        if !prefs.allow_triggers {
            return reply(
                403,
                "FORBIDDEN",
                "key presses from the bridge are off in the app's Settings",
                n,
                hold,
            );
        }
        let dangerous = trigger::is_dangerous(&name);
        if dangerous {
            let approved = prefs.approved.contains(&name);
            if !approved {
                return reply(
                    409,
                    "CONFIRM_REQUIRED",
                    &format!(
                        "{name} is destructive and not approved for the bridge; approve it in \
                         the app's Settings first"
                    ),
                    n,
                    hold,
                );
            }
            if !confirm {
                return reply(
                    409,
                    "CONFIRM_REQUIRED",
                    &format!("{name} is destructive; resend with \"confirm\": true"),
                    n,
                    hold,
                );
            }
        }
        let r = b.telemetry_bridge_press(&name, hold, dangerous && confirm);
        if let Some(o) = &r.outcome {
            let status = format!("{STATUS_PREFIX}{}", o.status.as_str());
            return reply(200, &status, &o.message, n, hold);
        }
        if let Some(refused) = &r.refused {
            let (http, status, message) = gate_refusal(refused);
            return reply(http, &status, message, n, hold);
        }
        let e = r.error.as_deref().unwrap_or("the game did not answer");
        reply(502, "BRIDGE_ERROR", e, n, hold)
    }

    /// One `alert` event (sc-telemetry's feed item: `{"seq", "kind": "toast", "alert"}`).
    fn alert_event(a: &crate::telemetry_hub::HubAlert) -> SseEvent {
        let body = json!({"seq": a.id, "kind": "toast", "alert": a});
        SseEvent::named("alert", &body.to_string())
    }
}

/// The gate's refusal as the bridge answers it (sc-telemetry's statuses): HTTP code, status,
/// message.
pub fn gate_refusal(r: &crate::contract::telemetry::TelemetryRefusal) -> (u16, String, &str) {
    match r.reason.as_str() {
        "disabled" => (
            403,
            "FORBIDDEN".into(),
            "game actions are off in the app's Live telemetry settings",
        ),
        "not_listed" => (
            200,
            format!("{STATUS_PREFIX}UNKNOWN_ACTION"),
            r.message.as_str(),
        ),
        "hold_not_allowed" => (
            200,
            format!("{STATUS_PREFIX}HOLD_NOT_ALLOWED"),
            r.message.as_str(),
        ),
        "needs_confirm" => (409, "CONFIRM_REQUIRED".into(), r.message.as_str()),
        "in_flight" => (
            429,
            "RATE_LIMITED".into(),
            "bridge: previous call still pending",
        ),
        "debounced" => (429, "RATE_LIMITED".into(), "bridge debounce"),
        _ => (400, "BAD_REQUEST".into(), r.message.as_str()),
    }
}

/// The Activity line of one key press request: the action name only when it is a valid one
/// (never other text the client sent), the hold, the status and the HTTP code.
pub fn trigger_line(name: Option<&str>, hold_ms: Option<u32>, status: &str, http: u16) -> String {
    let name = name
        .filter(|n| trigger::valid_action_name(n))
        .unwrap_or("?");
    let hold = hold_ms
        .map(|h| format!(" (hold {h} ms)"))
        .unwrap_or_default();
    let status = status.strip_prefix(STATUS_PREFIX).unwrap_or(status);
    format!("Telemetry bridge: key press {name}{hold}: {status} ({http})")
}

/// A key press request the server refused before [`Ctx::trigger`] ran (the Host/Origin
/// guard, the media type, the size): its Activity line. Nothing it sent is read.
fn trigger_refused(ctx: &Ctx, r: &starorg_bridge::Refused) {
    if r.method != "POST" || r.path != TRIGGER_PATH {
        return;
    }
    let status = match r.status {
        403 => "FORBIDDEN",
        413 => "PAYLOAD_TOO_LARGE",
        415 => "UNSUPPORTED_MEDIA_TYPE",
        _ => "BAD_REQUEST",
    };
    ctx.press_activity(&trigger_line(None, None, status, r.status), true);
}

fn snapshot_event(ctx: &Ctx) -> SseEvent {
    SseEvent::data(&ctx.snapshot().to_string())
}

fn routes(ctx: &Arc<Ctx>) -> Router {
    let c = ctx.clone();
    let events = move |_: &Request, tx: SseSender| {
        // Under the clients lock from the newest alert's id to the push: the pump reads the
        // new alerts before it takes the lock, so an alert raised meanwhile reaches this
        // stream once it is listed.
        let mut clients = lock(&c.clients);
        let since_alert = c.hub.alert_last_id();
        let _ = tx.send(&snapshot_event(&c));
        clients.push(Client { tx, since_alert });
        Ok(())
    };
    let c = ctx.clone();
    let snapshot = move |_: &Request| c.snapshot();
    let c = ctx.clone();
    let session =
        move |_: &Request| json!({"session": public_session(c.hub.gamelog().as_deref(), now_ms())});
    let c = ctx.clone();
    let signals = move |_: &Request| json!({"signals": public_signals(c.hub.gamelog().as_deref())});
    let c = ctx.clone();
    let history = move |_: &Request| c.history();
    let c = ctx.clone();
    let actions = move |req: &Request| Reply::json_etag(req, &c.actions());
    let action_states = |req: &Request| {
        let (v, tag) = action_map();
        Reply::json_with_tag(req, v, tag)
    };
    let c = ctx.clone();
    let control_states = move |_: &Request| {
        serde_json::to_value(c.hub.control_states(|cl| c.caps(cl))).unwrap_or(Value::Null)
    };
    let c = ctx.clone();
    let context = move |_: &Request| serde_json::to_value(c.hub.context()).unwrap_or(Value::Null);
    let c = ctx.clone();
    let medical = move |_: &Request| {
        public_medical(c.hub.downed_since(), c.hub.gamelog().as_deref(), now_ms())
    };
    let c = ctx.clone();
    let ship = move |_: &Request| c.ship();
    let c = ctx.clone();
    let ships = move |req: &Request| c.ships(req);
    let c = ctx.clone();
    let alerts = move |req: &Request| c.alerts(req);
    let c = ctx.clone();
    let missions = move |_: &Request| c.missions();
    let c = ctx.clone();
    let refinery = move |_: &Request| {
        let orders = c.backend().and_then(|b| b.telemetry_refinery_orders());
        crate::contract::refinery::bridge_view(orders, now_ms())
    };
    let c = ctx.clone();
    let timers = move |_: &Request| {
        let t = c.backend().and_then(|b| b.telemetry_timers());
        crate::contract::timers::bridge_view(t, now_ms())
    };
    let c = ctx.clone();
    let press = move |req: &Request| c.trigger(req);
    let c = ctx.clone();
    let refused = move |r: &starorg_bridge::Refused| trigger_refused(&c, r);
    Router::new()
        .get("/", |_| Reply::html(200, ROOT_PAGE))
        .sse("/events", events)
        .get_json("/api/snapshot", snapshot)
        .get_json("/api/session", session)
        .get_json("/api/signals", signals)
        .get_json("/api/history", history)
        .get("/api/actions", actions)
        .get("/api/action-states", action_states)
        .get_json("/api/control-states", control_states)
        .get_json("/api/context", context)
        .get_json("/api/medical", medical)
        .get_json("/api/ship", ship)
        .get("/api/ships", ships)
        .get_json("/api/alerts", alerts)
        .get_json("/api/missions", missions)
        .get_json("/api/refinery", refinery)
        .get_json("/api/timers", timers)
        .post_json(TRIGGER_PATH, TRIGGER_BODY_MAX, press)
        .on_refused(refused)
}

/// The event pump: one thread per running server. Wakes on every hub change (and at least
/// every [`SAMPLE_INTERVAL`]), keeps `/api/history`, and sends each open stream the new
/// alerts (toasts, only while Notifications is not Off) and a snapshot on a change or after
/// [`HEARTBEAT`]. Each event is encoded once for every client. `seen` and `alert_seen` are
/// the hub's state from before the server took its first client ([`start`]), so nothing a
/// client could see is skipped however late this thread starts.
fn pump(ctx: Arc<Ctx>, stop: Arc<AtomicBool>, mut seen: u64, mut alert_seen: u64) {
    let mut last_send = Instant::now();
    let mut next_sample = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let wait = next_sample
            .saturating_duration_since(Instant::now())
            .min(HEARTBEAT.saturating_sub(last_send.elapsed()))
            .min(STOP_POLL);
        let seq = ctx.hub.wait_change(seen, wait);
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        if now >= next_sample {
            ctx.sample();
            next_sample += SAMPLE_INTERVAL;
            if next_sample <= now {
                next_sample = now + SAMPLE_INTERVAL;
            }
        }
        ctx.flush_refused(false);
        let changed = seq != seen;
        seen = seq;
        let fresh = ctx.hub.alerts_since(alert_seen);
        if let Some(a) = fresh.last() {
            alert_seen = a.id;
        }
        if lock(&ctx.clients).is_empty() {
            continue;
        }
        let mut toasts = Vec::new();
        if !fresh.is_empty() && ctx.notifications_on() {
            toasts.extend(fresh.iter().map(|a| (a.id, Ctx::alert_event(a))));
        }
        let mut snap = None;
        if changed || last_send.elapsed() >= HEARTBEAT {
            snap = Some(snapshot_event(&ctx));
            last_send = Instant::now();
        }
        if toasts.is_empty() && snap.is_none() {
            continue;
        }
        lock(&ctx.clients).retain(|c| {
            toasts
                .iter()
                // Every toast is a hub alert with a hub id (a `test` one too), so the stream's
                // baseline covers each; the same check as the overlay's (`overlay::pump`).
                .filter(|(id, _)| *id > c.since_alert)
                .map(|(_, e)| e)
                .chain(snap.iter())
                .all(|e| c.tx.send(e).is_ok())
        });
    }
    ctx.flush_refused(true);
}

/// A running server and its pump. Dropping it stops both and frees the port.
struct Live {
    /// The port asked for (the bound one differs only for 0, in tests).
    requested: u16,
    server: BridgeServer,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.server.stop();
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
    }
}

/// Tests: runs on the pump's thread before the pump (a late start).
type PumpHold = Option<Box<dyn FnOnce() + Send>>;

fn start(
    hub: &BridgeHub,
    backend: BackendRef,
    port: u16,
    hold: PumpHold,
) -> Result<Live, BridgeError> {
    let ctx = Arc::new(Ctx::new(hub.clone(), backend));
    // Read before the server takes a client, not by the pump thread, which may start late.
    let (seen, alert_seen) = (hub.seq(), hub.alert_last_id());
    let mut server = BridgeServer::start(Config::new(port), routes(&ctx))?;
    let stop = Arc::new(AtomicBool::new(false));
    let (c, s) = (ctx.clone(), stop.clone());
    match std::thread::Builder::new()
        .name("bridge-pump".into())
        .spawn(move || {
            if let Some(h) = hold {
                h();
            }
            pump(c, s, seen, alert_seen)
        }) {
        Ok(h) => Ok(Live {
            requested: port,
            server,
            stop,
            pump: Some(h),
        }),
        Err(source) => {
            server.stop();
            Err(BridgeError::Listen { port, source })
        }
    }
}

/// The bridge server's state for Settings (Settings -> Advanced -> Experimental -> Telemetry bridge).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeStatus {
    /// Listening on `127.0.0.1:<port>`; `None` while off.
    pub port: Option<u16>,
    /// Why the last start failed (`Port 8765 is already in use...`); cleared by a start or
    /// by the switch going off.
    pub error: Option<String>,
    /// The last start failed because another program holds the port.
    pub port_in_use: bool,
    /// Open event streams.
    pub streams: usize,
}

/// What a [`BridgeHost::sync`] changed, for the Activity log (start, stop, a failed start;
/// never a request or a stream tick).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeChange {
    /// Listening on `127.0.0.1:<port>`.
    Started { port: u16 },
    /// Stopped listening on `127.0.0.1:<port>`.
    Stopped { port: u16 },
    /// A start failed (the text says why). Reported once per reason, not on every retry.
    Failed { error: String },
}

impl BridgeChange {
    /// The Activity line (only the loopback port; no shard, handle or address).
    pub fn activity_line(&self) -> String {
        match self {
            Self::Started { port } => {
                format!("Telemetry bridge: listening on 127.0.0.1:{port}")
            }
            Self::Stopped { port } => format!("Telemetry bridge: stopped (127.0.0.1:{port})"),
            Self::Failed { error } => format!("Telemetry bridge: not started: {error}"),
        }
    }
}

struct StartError {
    text: String,
    port_in_use: bool,
}

#[derive(Default)]
struct Inner {
    backend: Option<BackendRef>,
    live: Option<Live>,
    error: Option<StartError>,
    closed: bool,
    /// Tests: run before the next server's pump ([`BridgeHost::hold_next_pump`]).
    #[cfg(test)]
    pump_hold: PumpHold,
}

impl Inner {
    /// What runs before the next pump (tests only; nothing in the app).
    fn pump_hold(&mut self) -> PumpHold {
        #[cfg(test)]
        return self.pump_hold.take();
        #[cfg(not(test))]
        None
    }

    /// Take a running server out, noting it. The caller drops it after releasing the lock
    /// (stopping waits for open connections).
    #[must_use]
    fn stop(&mut self, out: &mut Vec<BridgeChange>) -> Option<Live> {
        let l = self.live.take()?;
        out.push(BridgeChange::Stopped {
            port: l.server.port(),
        });
        Some(l)
    }
}

/// Starts and stops the bridge server over one hub. Cheap to clone (shared state).
#[derive(Clone)]
pub struct BridgeHost {
    hub: BridgeHub,
    inner: Arc<Mutex<Inner>>,
    /// Held for a whole [`BridgeHost::sync`] or [`BridgeHost::refuse`], stopping included, so
    /// a second one cannot try the port before the first has freed it. `inner` itself is
    /// released before a server is stopped.
    ops: Arc<Mutex<()>>,
}

impl BridgeHost {
    pub fn new(hub: BridgeHub) -> Self {
        Self {
            hub,
            inner: Arc::default(),
            ops: Arc::default(),
        }
    }

    /// The backend the routes read through; until it is set, nothing starts (the app sets
    /// it at start-up, tests set their own).
    pub fn attach_backend(&self, backend: BackendRef) {
        lock(&self.inner).backend = Some(backend);
    }

    /// Tests: the next server's pump runs `hold` first (a pump thread that starts late).
    #[cfg(test)]
    pub fn hold_next_pump(&self, hold: impl FnOnce() + Send + 'static) {
        lock(&self.inner).pump_hold = Some(Box::new(hold));
    }

    /// `Some(port)`: listen there (kept when already listening on it, restarted on another
    /// port, tried again after a failure). `None`: stop. Returns what changed.
    pub fn sync(&self, want: Option<u16>) -> Vec<BridgeChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let Some(port) = want.filter(|_| !g.closed) else {
            let old = g.stop(&mut out);
            g.error = None;
            drop(g);
            // Stopping waits for open connections (up to 2 s): never under the lock, so
            // `status()` (the Settings poll) does not wait with it.
            drop(old);
            return out;
        };
        if g.live.as_ref().is_some_and(|l| l.requested == port) {
            return out;
        }
        let old = g.stop(&mut out);
        let Some(backend) = g.backend.clone() else {
            drop(g);
            drop(old);
            return out;
        };
        // Another port than the running one: the old server is still listening on its own
        // port while the new one starts, then goes outside the lock.
        let hold = g.pump_hold();
        match start(&self.hub, backend, port, hold) {
            Ok(l) => {
                out.push(BridgeChange::Started {
                    port: l.server.port(),
                });
                g.live = Some(l);
                g.error = None;
            }
            Err(e) => {
                let text = e.to_string();
                if g.error.as_ref().is_none_or(|old| old.text != text) {
                    out.push(BridgeChange::Failed {
                        error: text.clone(),
                    });
                }
                g.error = Some(StartError {
                    text,
                    port_in_use: matches!(e, BridgeError::PortInUse { .. }),
                });
            }
        }
        drop(g);
        drop(old);
        out
    }

    /// The bridge should listen but cannot, for a reason found before trying (a port from a
    /// hand-edited `config.toml` that Settings would refuse): stopped, shown as failed with
    /// `reason`, noted once.
    pub fn refuse(&self, reason: &str) -> Vec<BridgeChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let old = g.stop(&mut out);
        if !g.closed {
            if g.error.as_ref().is_none_or(|e| e.text != reason) {
                out.push(BridgeChange::Failed {
                    error: reason.to_owned(),
                });
            }
            g.error = Some(StartError {
                text: reason.to_owned(),
                port_in_use: false,
            });
        }
        drop(g);
        drop(old);
        out
    }

    /// The app quits: the server stops and never starts again.
    pub fn shutdown(&self) {
        let mut g = lock(&self.inner);
        g.closed = true;
        let old = g.live.take();
        drop(g);
        drop(old);
    }

    pub fn status(&self) -> BridgeStatus {
        let g = lock(&self.inner);
        BridgeStatus {
            port: g.live.as_ref().map(|l| l.server.port()),
            error: g.error.as_ref().map(|e| e.text.clone()),
            port_in_use: g.error.as_ref().is_some_and(|e| e.port_in_use),
            streams: g.live.as_ref().map_or(0, |l| l.server.open_streams()),
        }
    }

    /// Tests: the connections the running server counts as open (0 when none runs).
    #[cfg(test)]
    pub fn open_connections(&self) -> usize {
        lock(&self.inner)
            .live
            .as_ref()
            .map_or(0, |l| l.server.open_connections())
    }
}
