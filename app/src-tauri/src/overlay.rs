//! Stream overlay (docs/plans/specs/obs-overlay.md): small transparent pages of Live telemetry
//! for OBS Browser Sources on the same PC, served by a second `starorg-bridge` server on
//! `127.0.0.1:<port>` (8768 unless changed). Read-only: there is no `POST` route and nothing
//! here can reach a game action.
//!
//! In every shipped build ([`OVERLAY_AVAILABLE`], the `overlay` cargo feature, in the app
//! crate's `default`), off until the user turns it on. In a build without the feature
//! (`--no-default-features`) the host never opens a socket, `overlay_status` says
//! `available: false`, the window shows no overlay control. The code and its tests build and
//! run either way.
//!
//! When available, the server listens only while the `[overlay]` switch and Live telemetry are
//! on (no game or stream needed: OBS pages stay connected and draw nothing while idle). It
//! stops when either goes, and when the app quits. A port that is taken is an error, never a
//! fallback port (the OBS URL must not move).
//!
//! Live telemetry's background stream is held for the overlay only while at least one page has
//! its event stream open ([`OverlayHost::wants_stream`]), by LAN view's rule
//! ([`crate::stream_hold`]): the first page asks the backend's sync at once, the last one
//! leaving asks after [`crate::stream_hold::RELEASE_GRACE`], so an OBS source that reconnects
//! (a scene switch, a refresh) does not stop and restart the stream.
//!
//! What a page gets ([`project`]: built by allowlist, per overlay's privacy switches):
//! - `GET /o/<id>`: the overlay page (the same bytes for every id; the page reads its id from
//!   the path); `GET /o/<id>/events`: its event stream; `GET /o/<id>/probe`: `204`;
//! - the overlay entry's own built files ([`crate::served_assets`]: exact routes only).
//!
//! Every answer carries the overlay's CSP and three more security headers; the server's own
//! refusals are an empty HTML page (nothing readable can show on stream). No CORS header on
//! any answer, no token in any URL: the guard (Host, Origin, `Sec-Fetch-Site`) and the
//! loopback bind keep everything else out (the spec's "Do we need a token? No").

pub mod alert_text;
pub mod designs;
pub mod obs;
pub mod panels;
pub mod project;
pub mod views;

#[cfg(test)]
mod panels_tests;
#[cfg(test)]
mod tests;

use crate::contract::overlay::{
    OverlayConnected, OverlayEvent, OverlayState, OverlayStatus, OverlayViewInfo,
};
use crate::contract::telemetry::TelemetryBackend;
use crate::lan::assets::RemoteAssets;
use crate::telemetry_hub::{BridgeHub, HubAlert};
use serde_json::{Value, json};
use starorg_bridge::{
    BridgeError, BridgeServer, Config, ErrorBody, Reply, Router, SseEvent, SseSender,
};
use starorg_telemetry::alerts::Severity;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use views::{View, ViewConfig};

/// The stream overlay is part of this build: the `overlay` feature, in this crate's `default`,
/// so true in every shipped build. The server still listens only while the user's `[overlay]`
/// switch is on.
pub const OVERLAY_AVAILABLE: bool = cfg!(feature = "overlay");

/// What an overlay command answers in a build without the stream overlay.
pub const NOT_AVAILABLE: &str = "The stream overlay is not part of this build.";

pub fn not_available() -> crate::contract::types::AppError {
    crate::contract::types::AppError::new(
        crate::contract::types::ErrorCode::NotImplemented,
        NOT_AVAILABLE,
    )
}

/// The overlay page's entry (and its key in Vite's manifest).
pub const ENTRY: &str = "overlay.html";
/// At most this often a `bar` goes to a page (4 a second), and only when it changed.
pub const BAR_INTERVAL: Duration = Duration::from_millis(250);
/// Missions and session are read at most this often (and sent only when they changed).
pub const SLOW_INTERVAL: Duration = Duration::from_secs(2);
/// A comment line goes to each page at least this often.
pub const HEARTBEAT: Duration = Duration::from_secs(15);
/// Sample data turns itself off after this long.
pub const SAMPLE_MAX: Duration = Duration::from_secs(5 * 60);
/// Event streams in all, and per overlay id.
pub const MAX_STREAMS: usize = 8;
pub const STREAMS_PER_ID: usize = 4;
/// Open connections in all.
pub const MAX_CONNECTIONS: usize = 16;
/// The browser's own reconnect wait (`retry:`).
pub const RETRY_MS: u32 = 2000;
/// Test alert ids start above this (2^52: above any real id, exact in JavaScript).
pub const TEST_ALERT_BASE: u64 = 1 << 52;
/// Test alerts waiting for the next pump tick at most (a burst of presses).
pub const TEST_ALERTS_QUEUED: usize = 8;

/// The overlay's `Content-Security-Policy`.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
font-src 'self'; img-src 'self'; connect-src 'self'; media-src 'self' blob:; base-uri 'none'; \
form-action 'none'; frame-ancestors 'none'";

/// The headers on every answer (`X-Content-Type-Options: nosniff` the server always adds).
pub fn security_headers() -> Vec<(&'static str, String)> {
    vec![
        ("Content-Security-Policy", CSP.to_owned()),
        ("Referrer-Policy", "no-referrer".to_owned()),
        ("Cross-Origin-Resource-Policy", "same-origin".to_owned()),
    ]
}

/// The server's limits and headers on `port`.
pub fn server_config(port: u16) -> Config {
    let mut c = Config::new(port);
    c.max_connections = MAX_CONNECTIONS;
    c.max_streams = MAX_STREAMS;
    c.max_head = 8 << 10;
    c.read_timeout = Duration::from_secs(10);
    c.request_timeout = Duration::from_secs(10);
    c.write_timeout = Duration::from_secs(10);
    c.stream_queue = 64;
    c.default_headers = security_headers();
    c.stream_cache_control = "no-store";
    c.error_body = ErrorBody::EmptyHtml;
    c
}

/// Why a port cannot be the overlay's: below 1024, the game's telemetry port, the bridge's or
/// LAN view's (all read at call time).
pub fn overlay_port_problem(
    port: u16,
    live_port: u16,
    bridge_port: u16,
    lan_port: u16,
) -> Option<String> {
    if port < 1024 {
        return Some(format!(
            "Port {port} is reserved by the system; pick 1024 to 65535."
        ));
    }
    if port == live_port {
        return Some(format!(
            "Port {port} is the game's telemetry port; pick another one."
        ));
    }
    if port == bridge_port {
        return Some(format!(
            "Port {port} is the telemetry bridge's port; pick another one."
        ));
    }
    if port == lan_port {
        return Some(format!("Port {port} is LAN view's port; pick another one."));
    }
    None
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The backend the pump reads missions, game data and the Notifications choice through.
/// Weak: the server never keeps it alive.
pub type BackendRef = crate::bridge::BackendRef;
/// Where [`OverlayEvent`]s go (the app emits them to the window).
pub type OverlayEmit = Arc<dyn Fn(OverlayEvent) + Send + Sync>;
/// Run when the overlay starts or stops wanting the live stream (the app: the backend's
/// `telemetry_bridge_sync`; [`crate::stream_hold`]).
pub type OverlayHold = crate::stream_hold::Hold;

/// What the pump last sent one page, so it sends only changes.
struct Client {
    id: String,
    tx: SseSender,
    link: Option<&'static str>,
    bar: Option<Value>,
    mission: Option<Value>,
    session: Option<Value>,
    config_rev: u64,
    /// The newest alert id when the page opened: only later alerts reach it.
    since_alert: u64,
}

/// The inputs the slow reads give (refreshed at most every [`SLOW_INTERVAL`]).
#[derive(Default)]
struct Slow {
    at: Option<Instant>,
    mission: Option<project::MissionIn>,
    session: project::SessionIn,
    notifications_on: bool,
    places: Option<Vec<String>>,
}

/// What the routes, the pump and the app's commands share.
struct Core {
    available: bool,
    hub: BridgeHub,
    backend: Mutex<Option<BackendRef>>,
    emit: Mutex<Option<OverlayEmit>>,
    assets: Mutex<Option<Arc<dyn RemoteAssets>>>,
    /// `[overlay.views]` as saved; [`OverlayHost::set_views`] replaces it.
    views: Mutex<toml::Table>,
    /// Moves on every views change (pages get a `config` event).
    views_rev: AtomicU64,
    clients: Mutex<Vec<Client>>,
    /// Open event streams, and what runs when the overlay starts or stops wanting the live
    /// stream (the first page, and the last one leaving after the grace). Set after every
    /// change of `clients` ([`Core::pages_now`]).
    hold: crate::stream_hold::StreamHold,
    /// Sample data on since, as an instant and in Unix ms (`None`: off).
    sample: Mutex<Option<(Instant, i64)>>,
    /// Test alerts waiting for the pump: (only this overlay, the alert).
    tests: Mutex<Vec<(Option<String>, HubAlert)>>,
    test_seq: AtomicU64,
    /// The ship class display name last looked up: (class, name).
    class_name: Mutex<Option<(String, Option<String>)>>,
    build: Mutex<String>,
    /// Pages with an open event stream: preset overlays', panel sources', overlay designs'.
    pages: Mutex<[usize; 3]>,
    /// Panel overlay sources' pages (overlay/panels.rs).
    panel_pages: panels::PanelPages,
    /// Overlay designs' pages (overlay/designs.rs).
    design_pages: designs::DesignPages,
    /// Tests: run before the next server's pump ([`OverlayHost::hold_next_pump`]).
    #[cfg(test)]
    pump_hold: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Core {
    fn backend(&self) -> Option<Arc<dyn TelemetryBackend + Send + Sync>> {
        lock(&self.backend).as_ref().and_then(|w| w.upgrade())
    }

    /// `n` pages have their event stream open now (`clients` just changed; called under its lock,
    /// so two changes never set their counts the wrong way round).
    fn pages_now(&self, n: usize) {
        self.count_pages(|p| p[0] = n);
    }

    /// The same for panel sources' pages (called under their own lock).
    fn panel_pages_now(&self, n: usize) {
        self.count_pages(|p| p[1] = n);
    }

    /// The same for overlay designs' pages (called under their own lock).
    fn design_pages_now(&self, n: usize) {
        self.count_pages(|p| p[2] = n);
    }

    /// The hold is set under the count's lock: the sum it gets is never an older one.
    fn count_pages(&self, set: impl FnOnce(&mut [usize; 3])) {
        let mut p = lock(&self.pages);
        set(&mut p);
        self.hold.set(p.iter().sum());
    }

    /// Open pages in all: preset overlays', panel sources' and overlay designs'.
    fn pages(&self) -> usize {
        lock(&self.pages).iter().sum()
    }

    fn emit(&self) {
        let e = lock(&self.emit).clone();
        if let Some(e) = e {
            e(OverlayEvent {
                streams: self.pages() as u32,
                sample: lock(&self.sample).is_some(),
            });
        }
    }

    fn view(&self, id: &str) -> Option<View> {
        views::find(&lock(&self.views), id)
    }

    fn sample_on(&self) -> bool {
        let mut s = lock(&self.sample);
        if s.is_some_and(|(at, _)| at.elapsed() >= SAMPLE_MAX) {
            *s = None;
            drop(s);
            self.emit();
            return false;
        }
        s.is_some()
    }

    /// When sample data was turned on (Unix ms; `None`: off).
    fn sample_since_ms(&self) -> Option<i64> {
        lock(&self.sample).map(|(_, ms)| ms)
    }

    fn hello(&self, v: &View) -> SseEvent {
        SseEvent::named(
            "hello",
            &json!({
                "v": 1,
                "build": *lock(&self.build),
                "overlay": config_json(v),
            })
            .to_string(),
        )
    }

    /// The ship class's display name from game data (looked up once per class).
    fn class_display(&self, class: Option<&str>) -> Option<String> {
        let class = class?;
        let mut g = lock(&self.class_name);
        if let Some((c, n)) = g.as_ref()
            && c == class
        {
            return n.clone();
        }
        let n = self
            .backend()
            .and_then(|b| b.telemetry_ship_display_name(class));
        *g = Some((class.to_owned(), n.clone()));
        n
    }
}

fn config_json(v: &View) -> Value {
    json!({
        "id": v.id,
        "widgets": v.config.widgets.names(),
        "cosmetics": v.config.cosmetics,
        "sound": v.config.plays_sound(),
    })
}

/// The link state a page draws by: `idle` draws nothing.
pub(crate) fn link_of(hub: &BridgeHub, sample: bool) -> &'static str {
    if sample {
        return "sample";
    }
    if hub.live_frame().is_none() {
        "idle"
    } else if hub.source().starts_with("replay") {
        "replay"
    } else {
        "streaming"
    }
}

/// `GET /o/<id>/events`.
fn open_events(core: &Core, id: &str, tx: SseSender) -> Result<(), Reply> {
    let Some(v) = core.view(id) else {
        return Err(empty(404));
    };
    let mut clients = lock(&core.clients);
    clients.retain(|c| !c.tx.is_closed());
    if clients.iter().filter(|c| c.id == id).count() >= STREAMS_PER_ID {
        return Err(empty(503).header("Retry-After", "2"));
    }
    let _ = tx.send(&SseEvent::retry(RETRY_MS));
    let _ = tx.send(&core.hello(&v));
    clients.push(Client {
        id: id.to_owned(),
        tx,
        link: None,
        bar: None,
        mission: None,
        session: None,
        config_rev: core.views_rev.load(Ordering::SeqCst),
        // Under the clients lock. The pump reads the newest id before it looks at the pages
        // and sends only alerts up to it: one raised after this read is newer than both, so it
        // reaches this page.
        since_alert: core.hub.alert_last_id(),
    });
    core.pages_now(clients.len());
    drop(clients);
    core.emit();
    Ok(())
}

/// An empty HTML page with `status` (transparent where OBS draws it).
fn empty(status: u16) -> Reply {
    Reply::new(status)
        .header("Content-Type", "text/html; charset=utf-8")
        .body(starorg_bridge::EMPTY_HTML)
}

/// A file read once, on the first request (a voice line the overlay plays), then kept.
fn lazy_route(r: Router, a: Arc<dyn RemoteAssets>, f: crate::served_assets::Lazy) -> Router {
    let cell: Arc<std::sync::OnceLock<Option<Arc<Vec<u8>>>>> = Arc::default();
    let cache = if f.immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    let route = f.route.clone();
    r.get(&route, move |_| {
        match cell.get_or_init(|| a.get(&f.path).map(|(b, _)| Arc::new(b))) {
            Some(b) => Reply::new(200)
                .header("Content-Type", &f.content_type)
                .header("Cache-Control", cache)
                .body(b.as_ref().clone()),
            None => empty(404),
        }
    })
}

fn routes(core: &Arc<Core>) -> Router {
    let mut r = Router::new();
    let page = lock(&core.assets)
        .clone()
        .and_then(|a| crate::served_assets::page(a.as_ref(), ENTRY));
    let version = env!("CARGO_PKG_VERSION");
    *lock(&core.build) = match &page {
        Some(p) => format!("{version}+{}", p.manifest_hash),
        None => version.to_owned(),
    };
    let html = page.as_ref().map(|p| p.html.clone());
    for id in views::all_ids() {
        let (c, h) = (core.clone(), html.clone());
        r = r.get(&format!("/o/{id}"), move |_| match (&h, c.view(id)) {
            (Some(h), Some(_)) => Reply::new(200)
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Cache-Control", "no-store")
                .body(h.as_ref().clone()),
            _ => empty(404),
        });
        let c = core.clone();
        r = r.sse(&format!("/o/{id}/events"), move |_, tx| {
            open_events(&c, id, tx)
        });
        r = r.get(&format!("/o/{id}/probe"), |_| Reply::new(204));
    }
    let assets = lock(&core.assets).clone();
    for f in page.as_ref().map(|p| p.lazy.clone()).unwrap_or_default() {
        let Some(a) = assets.clone() else { break };
        r = lazy_route(r, a, f);
    }
    for f in page.map(|p| p.files).unwrap_or_default() {
        let cache = if f.immutable {
            "public, max-age=31536000, immutable"
        } else {
            "no-store"
        };
        let (bytes, ct) = (f.bytes.clone(), f.content_type.clone());
        r = r.get(&f.route, move |_| {
            Reply::new(200)
                .header("Content-Type", &ct)
                .header("Cache-Control", cache)
                .body(bytes.as_ref().clone())
        });
    }
    // Panel overlay sources (overlay/panels.rs), after the preset page's files: a chunk both
    // pages share is routed once.
    let assets = lock(&core.assets).clone();
    let r = panels::routes(core, r, assets.as_deref());
    designs::routes(core, r, assets)
}

/// Reads the slow inputs: missions, session, the Notifications choice, game data's place list.
fn read_slow(core: &Core, sample: bool) -> Slow {
    let mut s = Slow {
        at: Some(Instant::now()),
        ..Slow::default()
    };
    if sample {
        // Anchored to when sample data was turned on, so its countdown counts down.
        s.mission = Some(project::sample_mission(
            core.sample_since_ms().unwrap_or_else(now_ms),
        ));
        s.session = project::sample_session();
        s.notifications_on = true;
        return s;
    }
    let Some(b) = core.backend() else {
        return s;
    };
    s.notifications_on = b
        .telemetry_alerts()
        .is_ok_and(|a| a.settings.notifications != starorg_telemetry::alerts::Notifications::Off);
    s.places = b.telemetry_place_names();
    let view = b.telemetry_missions().ok().flatten();
    let index = view.as_ref().and_then(|_| b.telemetry_missions_index());
    let known = |c: &str| index.as_ref().is_some_and(|i| i.title_for(c).is_some());
    s.mission = view.as_ref().and_then(|v| project::mission_in(v, &known));
    s.session = project::session_in(view.as_ref(), core.hub.gamelog().as_deref());
    s
}

/// The event pump: link state, `bar` at most every [`BAR_INTERVAL`] and only on change,
/// every new alert (through the Notifications gate and each overlay's filter), missions and
/// session on change, `config` after a views change, a comment every [`HEARTBEAT`]. Holds
/// no route and no way to press anything. `seen_alert` and `seen_hub` are the hub's state from
/// before the server took its first page ([`start`]), so nothing a page could see is skipped
/// however late this thread starts.
fn pump(core: Arc<Core>, stop: Arc<AtomicBool>, mut seen_alert: u64, mut seen_hub: u64) {
    let mut slow = Slow::default();
    let mut slow_sample = false;
    let mut last_beat = Instant::now();
    // A named event, not a comment: `EventSource` hides comments from the page, and the page's
    // own reconnect loop needs to see the stream is alive (35 s without anything: reconnect).
    let beat = SseEvent::named("beat", "{}");
    let started = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let tick = Instant::now();
        seen_hub = core.hub.wait_change(seen_hub, BAR_INTERVAL);
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // Read before the look at the pages: an alert raised after it is newer than every page's
        // baseline (`open_events` reads it under the clients lock), so it reaches a page that
        // opens meanwhile on the next round.
        let last = core.hub.alert_last_id();
        if lock(&core.clients).is_empty() {
            // Nobody to show them to: real and test alerts both lapse (no late burst).
            seen_alert = last;
            lock(&core.tests).clear();
            std::thread::sleep(BAR_INTERVAL.saturating_sub(tick.elapsed()));
            continue;
        }
        let sample = core.sample_on();
        if slow.at.is_none_or(|a| a.elapsed() >= SLOW_INTERVAL) || sample != slow_sample {
            slow = read_slow(&core, sample);
            slow_sample = sample;
        }
        let link = link_of(&core.hub, sample);
        // The frame, parsed once per tick (`None` while idle).
        let frame = if sample { None } else { core.hub.live_frame() };
        let snap = frame
            .as_deref()
            .map(starorg_telemetry::frames::Snapshot::from_json);
        let mode = core.hub.context().mode.as_str();
        let class = frame
            .as_deref()
            .and_then(starorg_telemetry::controls::class_name)
            .map(str::to_owned);
        let class = core.class_display(class.as_deref());
        // New real alerts (none while sample data is on: no mixing), then test alerts.
        let mut fresh: Vec<(Option<String>, HubAlert)> = Vec::new();
        if last != seen_alert {
            if !sample && slow.notifications_on {
                // The hub lists newest first; the page puts each card in front, so send
                // oldest first and the newest ends nearest the corner. Up to `last`: a newer
                // one goes next round (it is not seen yet).
                let mut new = core.hub.alerts_since(seen_alert);
                new.retain(|a| a.id <= last);
                new.sort_by_key(|a| a.id);
                fresh.extend(new.into_iter().map(|a| (None, a)));
            }
            seen_alert = last;
        }
        fresh.append(&mut lock(&core.tests));
        let views_rev = core.views_rev.load(Ordering::SeqCst);
        let views_now = lock(&core.views).clone();
        let t = started.elapsed().as_secs_f64();
        let beat_due = last_beat.elapsed() >= HEARTBEAT;
        if beat_due {
            last_beat = Instant::now();
        }
        let mut clients = lock(&core.clients);
        let before = clients.len();
        clients.retain_mut(|c| {
            if c.tx.is_closed() {
                return false;
            }
            let Some(v) = views::find(&views_now, &c.id) else {
                // A custom slot was removed: its pages are closed (they reconnect and get 404).
                return false;
            };
            let cfg = &v.config;
            let mut out: Vec<SseEvent> = Vec::new();
            if c.config_rev != views_rev {
                c.config_rev = views_rev;
                out.push(SseEvent::named("config", &config_json(&v).to_string()));
                // Switches may have changed what is served: send everything again.
                c.bar = None;
                c.mission = None;
                c.session = None;
            }
            if c.link != Some(link) {
                c.link = Some(link);
                out.push(SseEvent::named("state", &json!({"link": link}).to_string()));
            }
            if cfg.widgets.ship() {
                // The maker id only for an overlay whose saved accent is the ship maker's.
                let maker = cfg.cosmetics.accent == views::Accent::Maker;
                let bar = if sample {
                    Some(project::sample_frame(t, &cfg.privacy, maker))
                } else {
                    snap.as_ref().map(|s| {
                        project::overlay_frame(s, Some(mode), class.as_deref(), &cfg.privacy, maker)
                    })
                };
                // Only the elements (no whole bar): no title keys (class, name, place, CrimeStat).
                let bar = if cfg.widgets.bar {
                    bar
                } else {
                    bar.map(project::elements_only)
                };
                if let Some(b) = bar
                    && c.bar.as_ref() != Some(&b)
                {
                    out.push(SseEvent::named("bar", &b.to_string()));
                    c.bar = Some(b);
                }
            }
            if cfg.widgets.alerts {
                for (only, a) in &fresh {
                    // By id alone, as the bridge does: a hub alert (a `test` one too) from before
                    // the page opened is skipped; the overlay's own test cards
                    // (`OverlayHost::test_alert`) have ids from TEST_ALERT_BASE, above any hub
                    // id, so they always pass.
                    if only.as_deref().is_some_and(|o| o != c.id) || a.id <= c.since_alert {
                        continue;
                    }
                    if let Some(mut x) = project::overlay_alert(a, &cfg.alerts, &cfg.privacy) {
                        // Its sound only on an overlay that plays them, and only with the card:
                        // an alert this overlay does not show is never heard either.
                        if cfg.plays_sound()
                            && let Some(snd) = a.plan.as_ref().and_then(project::overlay_sound)
                        {
                            x["sound"] = snd;
                        }
                        out.push(SseEvent::named("alert", &x.to_string()));
                    }
                }
            }
            if cfg.widgets.mission {
                let m = if link == "idle" {
                    None
                } else {
                    Some(project::overlay_mission(
                        slow.mission.as_ref(),
                        &cfg.privacy,
                        slow.places.as_deref(),
                    ))
                };
                if let Some(m) = m
                    && c.mission.as_ref() != Some(&m)
                {
                    out.push(SseEvent::named("mission", &m.to_string()));
                    c.mission = Some(m);
                }
            }
            if cfg.widgets.session && link != "idle" {
                let s = project::overlay_session(&slow.session, &cfg.privacy);
                if c.session.as_ref() != Some(&s) {
                    out.push(SseEvent::named("session", &s.to_string()));
                    c.session = Some(s);
                }
            }
            if beat_due {
                out.push(beat.clone());
            }
            out.iter().all(|e| c.tx.send(e).is_ok())
        });
        let changed = clients.len() != before;
        if changed {
            core.pages_now(clients.len());
        }
        drop(clients);
        if changed {
            core.emit();
        }
        std::thread::sleep(BAR_INTERVAL.saturating_sub(tick.elapsed()));
    }
}

/// A running server and its pump. Dropping it stops both, frees the port and ends every page's
/// stream.
struct Live {
    port: u16,
    server: BridgeServer,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
    /// The panel sources' pump (overlay/panels.rs).
    panel_pump: Option<JoinHandle<()>>,
    /// The overlay designs' pump (overlay/designs.rs).
    design_pump: Option<JoinHandle<()>>,
    core: Arc<Core>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The server first: once it stopped, no request can add a page, so the cleared list
        // and the count of 0 stay true (both set under the clients lock, as everywhere).
        self.server.stop();
        let mut clients = lock(&self.core.clients);
        clients.clear();
        self.core.pages_now(0);
        drop(clients);
        self.core.panel_pages.clear(&self.core);
        self.core.design_pages.clear(&self.core);
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
        if let Some(p) = self.panel_pump.take() {
            let _ = p.join();
        }
        if let Some(p) = self.design_pump.take() {
            let _ = p.join();
        }
    }
}

fn start(core: &Arc<Core>, port: u16) -> Result<Live, BridgeError> {
    // Read before the server takes a page, not by the pump thread, which may start late.
    let (seen_alert, seen_hub) = (core.hub.alert_last_id(), core.hub.seq());
    let mut server = BridgeServer::start(server_config(port), routes(core))?;
    let stop = Arc::new(AtomicBool::new(false));
    let (c, s) = (core.clone(), stop.clone());
    #[cfg(test)]
    let hold = lock(&core.pump_hold).take();
    match std::thread::Builder::new()
        .name("overlay-pump".into())
        .spawn(move || {
            #[cfg(test)]
            if let Some(h) = hold {
                h();
            }
            pump(c, s, seen_alert, seen_hub)
        }) {
        Ok(h) => {
            let (c, s) = (core.clone(), stop.clone());
            let panel_pump = std::thread::Builder::new()
                .name("overlay-panel-pump".into())
                .spawn(move || panels::pump(c, s))
                .ok();
            let (c, s) = (core.clone(), stop.clone());
            let design_pump = std::thread::Builder::new()
                .name("overlay-design-pump".into())
                .spawn(move || designs::pump(c, s, seen_alert))
                .ok();
            Ok(Live {
                port,
                server,
                stop,
                pump: Some(h),
                panel_pump,
                design_pump,
                core: core.clone(),
            })
        }
        Err(source) => {
            server.stop();
            Err(BridgeError::Listen { port, source })
        }
    }
}

/// What an [`OverlayHost::sync`] changed, for Activity (nothing about pages).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayChange {
    Started { port: u16 },
    Stopped { port: u16 },
    Failed { error: String },
}

impl OverlayChange {
    pub fn activity_line(&self) -> String {
        match self {
            Self::Started { port } => format!("Stream overlay: listening (127.0.0.1:{port})"),
            Self::Stopped { port } => format!("Stream overlay: stopped (127.0.0.1:{port})"),
            Self::Failed { error } => format!("Stream overlay: not started: {error}"),
        }
    }

    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}

#[derive(Default)]
struct Inner {
    live: Option<Live>,
    /// The last start failed: (text, port in use).
    error: Option<(String, bool)>,
    closed: bool,
}

/// Starts and stops the overlay server and keeps its views. Cheap to clone (shared state).
#[derive(Clone)]
pub struct OverlayHost {
    core: Arc<Core>,
    inner: Arc<Mutex<Inner>>,
    ops: Arc<Mutex<()>>,
}

impl OverlayHost {
    /// The app's host (available as the build says) over the telemetry hub.
    pub fn new(hub: BridgeHub) -> Self {
        Self::with_availability(hub, OVERLAY_AVAILABLE)
    }

    /// Available or not whatever the build (tests).
    pub fn with_availability(hub: BridgeHub, available: bool) -> Self {
        Self {
            core: Arc::new(Core {
                available,
                hub,
                backend: Mutex::default(),
                emit: Mutex::default(),
                assets: Mutex::default(),
                views: Mutex::default(),
                views_rev: AtomicU64::new(0),
                clients: Mutex::default(),
                hold: crate::stream_hold::StreamHold::new("overlay-stream-hold"),
                sample: Mutex::default(),
                tests: Mutex::default(),
                test_seq: AtomicU64::new(0),
                class_name: Mutex::default(),
                build: Mutex::new(env!("CARGO_PKG_VERSION").to_owned()),
                pages: Mutex::default(),
                panel_pages: panels::PanelPages::default(),
                design_pages: designs::DesignPages::default(),
                #[cfg(test)]
                pump_hold: Mutex::default(),
            }),
            inner: Arc::default(),
            ops: Arc::default(),
        }
    }

    pub fn available(&self) -> bool {
        self.core.available
    }

    /// Tests: the next server's pump runs `hold` first (a pump thread that starts late).
    #[cfg(test)]
    pub fn hold_next_pump(&self, hold: impl FnOnce() + Send + 'static) {
        *lock(&self.core.pump_hold) = Some(Box::new(hold));
    }

    pub fn attach_backend(&self, b: BackendRef) {
        *lock(&self.core.backend) = Some(b);
    }

    pub fn set_emitter(&self, e: OverlayEmit) {
        *lock(&self.core.emit) = Some(e);
    }

    pub fn set_assets(&self, a: Arc<dyn RemoteAssets>) {
        *lock(&self.core.assets) = Some(a);
    }

    /// What runs when the overlay starts or stops wanting the live stream (a page's event
    /// stream opened first, or the last one closed and the grace ran out).
    pub fn set_on_hold(&self, f: OverlayHold) {
        self.core.hold.set_hook(f);
    }

    /// Tests: how long the stream is kept after the last page's stream closed.
    #[cfg(test)]
    pub fn set_release_grace(&self, d: Duration) {
        self.core.hold.set_grace(d);
    }

    /// Tests: the pages the hold counts (a closed stream leaves it at the pump's next tick).
    #[cfg(test)]
    pub fn held_pages(&self) -> usize {
        self.core.hold.count()
    }

    /// The overlay holds the live stream: listening, with at least one page's event stream
    /// open or the last one closed less than the grace ago ([`crate::stream_hold`]). Never in
    /// a build without the stream overlay (it never listens).
    pub fn wants_stream(&self) -> bool {
        self.port().is_some() && self.core.hold.held()
    }

    /// The saved views (`[overlay.views]`); open pages get a `config` event when they changed.
    pub fn set_views(&self, t: toml::Table) {
        let mut g = lock(&self.core.views);
        if *g != t {
            *g = t;
            self.core.views_rev.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// `Some(port)`: listen there (kept when already listening on it). `None`: stop. Never
    /// listens in a build without the stream overlay.
    pub fn sync(&self, want: Option<u16>) -> Vec<OverlayChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let want = want.filter(|_| !g.closed && self.core.available);
        let Some(port) = want else {
            let old = g.live.take();
            if let Some(l) = &old {
                out.push(OverlayChange::Stopped {
                    port: l.server.port(),
                });
            }
            g.error = None;
            drop(g);
            drop(old);
            *lock(&self.core.sample) = None;
            self.core.emit();
            return out;
        };
        if g.live.as_ref().is_some_and(|l| l.port == port) {
            return out;
        }
        if let Some(old) = g.live.take() {
            out.push(OverlayChange::Stopped {
                port: old.server.port(),
            });
            drop(old);
        }
        match start(&self.core, port) {
            Ok(l) => {
                out.push(OverlayChange::Started {
                    port: l.server.port(),
                });
                g.live = Some(l);
                g.error = None;
            }
            Err(e) => {
                let in_use = matches!(e, BridgeError::PortInUse { .. });
                let text = if in_use {
                    format!("Port {port} is already in use by another program.")
                } else {
                    format!("Could not listen on 127.0.0.1:{port}.")
                };
                if g.error.as_ref().is_none_or(|(t, _)| *t != text) {
                    out.push(OverlayChange::Failed {
                        error: text.clone(),
                    });
                }
                g.error = Some((text, in_use));
            }
        }
        drop(g);
        self.core.emit();
        out
    }

    /// It should listen but cannot (a refused port): stopped, shown with `reason`, noted once.
    pub fn refuse(&self, reason: &str) -> Vec<OverlayChange> {
        let _ops = lock(&self.ops);
        let mut out = Vec::new();
        let mut g = lock(&self.inner);
        let old = g.live.take();
        if let Some(l) = &old {
            out.push(OverlayChange::Stopped {
                port: l.server.port(),
            });
        }
        if !g.closed {
            if g.error.as_ref().is_none_or(|(t, _)| t != reason) {
                out.push(OverlayChange::Failed {
                    error: reason.to_owned(),
                });
            }
            g.error = Some((reason.to_owned(), false));
        }
        drop(g);
        drop(old);
        self.core.emit();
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

    /// The bound port while listening.
    pub fn port(&self) -> Option<u16> {
        lock(&self.inner).live.as_ref().map(|l| l.server.port())
    }

    /// Pages with an open event stream, panel sources' and overlay designs' included.
    pub fn open_streams(&self) -> usize {
        self.alert_pages() + self.core.panel_pages.count()
    }

    /// Pages with an open event stream that can show an alert card: the ready-made overlays' and
    /// the overlay designs'.
    pub fn alert_pages(&self) -> usize {
        self.preset_pages() + self.core.design_pages.count()
    }

    /// Pages of the ready-made overlays with an open event stream.
    fn preset_pages(&self) -> usize {
        lock(&self.core.clients)
            .iter()
            .filter(|c| !c.tx.is_closed())
            .count()
    }

    /// Sample data on or off (on: real values stop reaching every page; off by itself after
    /// [`SAMPLE_MAX`]).
    pub fn set_sample(&self, on: bool) {
        *lock(&self.core.sample) = on.then(|| (Instant::now(), now_ms()));
        self.core.emit();
    }

    pub fn sample(&self) -> bool {
        self.core.sample_on()
    }

    /// When sample data turns itself off (Unix ms).
    fn sample_ends_ms(&self) -> Option<i64> {
        let (at, _) = (*lock(&self.core.sample))?;
        let left = SAMPLE_MAX.saturating_sub(at.elapsed()).as_millis() as i64;
        Some(now_ms() + left)
    }

    /// One sample alert card for the pages of `id` (every overlay showing alerts: `None`).
    /// Nothing in the app's own alert list. It is the alert `rule` (the hull alert: `None`), and
    /// an overlay that plays alert sounds plays its sound as the stream's choices give it
    /// ([`test_plan`]), so the streamer can check that OBS mixes the page's audio.
    /// Nothing happens while no page is connected (no queue for a later page).
    pub fn test_alert(&self, id: Option<&str>, rule: Option<&str>) {
        if self.alert_pages() == 0 {
            return;
        }
        let rule = rule.unwrap_or(TEST_RULE);
        let (severity, plan) = test_plan(self.core.backend().as_deref(), rule);
        let n = self.core.test_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let a = test_card(n, rule, severity, plan);
        self.core.design_pages.test(id, &a);
        let mut q = lock(&self.core.tests);
        if q.len() < TEST_ALERTS_QUEUED {
            q.push((id.map(str::to_owned), a));
        }
    }

    /// The status for the app's card.
    pub fn status(&self, enabled: bool, port: u16, telemetry_on: bool) -> OverlayStatus {
        if !self.core.available {
            return OverlayStatus::unavailable();
        }
        let (bound, err) = {
            let g = lock(&self.inner);
            (g.live.as_ref().map(|l| l.server.port()), g.error.clone())
        };
        let state = match (&bound, &err) {
            _ if !enabled => OverlayState::Off,
            (Some(_), _) => OverlayState::Listening,
            (None, Some((_, true))) => OverlayState::PortInUse,
            _ if !telemetry_on => OverlayState::WaitingForTelemetry,
            (None, Some(_)) => OverlayState::Failed,
            (None, None) => OverlayState::Off,
        };
        let mut connected: BTreeMap<String, u32> = BTreeMap::new();
        for c in lock(&self.core.clients)
            .iter()
            .filter(|c| !c.tx.is_closed())
        {
            *connected.entry(c.id.clone()).or_default() += 1;
        }
        let url_port = bound.unwrap_or(port);
        let views = views::list(&lock(&self.core.views))
            .into_iter()
            .map(|v| view_info(&v, url_port, connected.get(&v.id).copied().unwrap_or(0)))
            .collect();
        OverlayStatus {
            available: true,
            enabled,
            port,
            state,
            error: err.map(|(t, _)| t),
            telemetry_on,
            no_channel: false,
            streams: connected.values().sum::<u32>()
                + (self.core.panel_pages.count() + self.core.design_pages.count()) as u32,
            max_streams: MAX_STREAMS as u32,
            streams_per_id: STREAMS_PER_ID as u32,
            sample: self.sample(),
            sample_ends_ms: self.sample_ends_ms(),
            views,
        }
    }
}

/// The alert a test card shows unless one is named.
const TEST_RULE: &str = "hull_critical";

/// The card "Test alert" shows for `rule`, number `n` of this process's.
pub(crate) fn test_card(
    n: u64,
    rule: &str,
    severity: Severity,
    plan: Option<starorg_telemetry::alerts::SoundPlan>,
) -> HubAlert {
    HubAlert {
        // Above any real id this process can reach in practice, so a page never collapses a test
        // card into a real one; below 2^53, so JavaScript reads every one exactly.
        id: TEST_ALERT_BASE + n,
        rule: rule.into(),
        severity,
        text: String::new(),
        speech: None,
        sound: None,
        t: now_ms() as f64 / 1000.0,
        value: (rule == TEST_RULE).then_some(0.23),
        test: true,
        boot: String::new(),
        supersedes: Vec::new(),
        plan,
    }
}

/// A made-up card without a sound, for a preview.
pub(crate) fn preview_card(n: u64) -> HubAlert {
    test_card(n, TEST_RULE, Severity::Critical, None)
}

/// The severity of a test card of `rule` and what it plays on an overlay with alert sounds: the
/// alert's sound as the stream's choices give it (a test plays even with Notifications off, as
/// the alert sounds settings' Test does; a silent choice is silent). The critical tone when the
/// choices cannot be read.
fn test_plan(
    b: Option<&(dyn TelemetryBackend + Send + Sync)>,
    rule: &str,
) -> (Severity, Option<starorg_telemetry::alerts::SoundPlan>) {
    use starorg_telemetry::alerts::{Notifications, SoundPlan};
    let critical = || {
        let plan = SoundPlan {
            tone: Some("critical".into()),
            speech: None,
            file: None,
            fallback_tone: "critical".into(),
            voice: None,
        };
        (Severity::Critical, Some(plan))
    };
    let Some(view) = b.and_then(|b| b.telemetry_alerts().ok()) else {
        return critical();
    };
    let mut settings = view.settings;
    settings.notifications = Notifications::InAppSound;
    crate::telemetry::alert_test(&settings, rule)
        .map_or_else(|_| critical(), |a| (a.severity, a.stream_plan))
}

/// One overlay as the app's card lists it.
pub fn view_info(v: &View, port: u16, connected: u32) -> OverlayViewInfo {
    let c = &v.config;
    OverlayViewInfo {
        id: v.id.clone(),
        name: v.name.clone(),
        from: v.from.clone(),
        custom: views::is_custom(&v.id),
        changed: v.changed,
        widgets: c.widgets,
        cosmetics: c.cosmetics,
        privacy: c.privacy,
        alerts: c.alerts,
        sound: c.sound,
        url: views::url(port, &v.id, c, false),
        url_with_options: views::url(port, &v.id, c, true),
        size: format!("{} x {}", c.cosmetics.w, c.cosmetics.h),
        shows: views::shows(c),
        sensitive: c
            .privacy
            .sensitive_on()
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        connected: OverlayConnected { pages: connected },
    }
}

/// What an overlay's config serialises to in `hello` and `config` (tests read it).
pub fn served_config(v: &View) -> Value {
    config_json(v)
}

/// A view's config by id from a saved table (tests and the contract).
pub fn view_config(saved: &toml::Table, id: &str) -> Option<ViewConfig> {
    views::find(saved, id).map(|v| v.config)
}
