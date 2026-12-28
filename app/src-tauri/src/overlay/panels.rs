//! Panel overlay sources (docs/plans/specs/v2-panel-designer.md 7): one of the user's panels as
//! an OBS Browser Source, on the same server, guard and switch as the preset overlays.
//!
//! - `GET /p/<slot>`: the panel overlay page (`panel-overlay.html`, its own Vite entry; the same
//!   bytes for every slot); `GET /p/<slot>/events`: its event stream; `GET /p/<slot>/probe`: `204`.
//!   Slots are fixed (`panel-1`..`panel-8`, [`PANEL_SLOTS`]); a slot with no saved source answers 404.
//! - The stream: `hello` (the source's name and size, the panel projected by allowlist
//!   ([`crate::designer::panel_overlay::project_panel`]: buttons as state lamps, no action name),
//!   the look), `config` when the saved source, panel or look changed, `state` (the link), `values`
//!   (only the signals the panel reads, never identity-class ones, minus what the source's CrimeStat
//!   switch keeps back, plus `game.link`; from `telemetry_signals_served`, already identity-free,
//!   its alerts `N/A` while Notifications is Off), `beat`
//!   every second (the page tells a quiet stream from a stuck one by it).
//! - `team` (the relay's teammates, [`stream_team`]) goes only to a source with its Teammates switch
//!   on whose panel has a team part; for every other source the relay is not even asked. Never
//!   where they are, and never while Sample data is on (the page then draws its own made-up team).
//! - While the overlay's Sample data is on, `values` is made up from the catalogue
//!   ([`crate::designer::panel_overlay::sample_values`]) and the bus is not read.
//! - Read-only: no `POST` route, nothing here can reach a game action. Nothing is reachable while
//!   the overlay's switch is off (the server is not listening).
//!
//! The sources, panels and looks are read from the cockpit layouts document through the backend
//! (`telemetry_cockpit_doc`), once a round for every slot: when a page opens (at most every
//! [`OPEN_AGE`]) and every [`super::SLOW_INTERVAL`] after. They are projected again only when the
//! document changed.

use super::{Core, RETRY_MS, SLOW_INTERVAL, STREAMS_PER_ID, empty, link_of, lock, now_ms};
use crate::contract::cockpit::CockpitDoc;
use crate::contract::relay::RelayTeam;
use crate::designer::panel_overlay::{
    self, PANEL_SLOTS, PanelPrivacy, sample_values, served_ids, served_values,
};
use serde_json::{Value as Json, json};
use starorg_bridge::{Reply, Router, SseEvent, SseSender};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The panel overlay page's entry (and its key in Vite's manifest).
pub const ENTRY: &str = "panel-overlay.html";
/// Values go to a page at most this often (and only when they changed).
pub const VALUES_INTERVAL: Duration = Duration::from_millis(250);

/// A `beat` goes to each page this often.
pub const BEAT: Duration = Duration::from_secs(1);
/// A page that opens takes a document read less than this ago.
pub(super) const OPEN_AGE: Duration = Duration::from_millis(250);

/// What one source serves now: its page config, the signals its stream may carry and its
/// switches (not in the config: a page has no use for them).
#[derive(Clone, PartialEq)]
struct Served {
    config: Json,
    ids: BTreeSet<String>,
    privacy: PanelPrivacy,
    /// Its Teammates switch is on and its panel has a team part.
    team: bool,
}

type Slots = BTreeMap<String, Served>;

/// The document last read and what its sources serve.
#[derive(Default)]
struct Cache {
    at: Option<Instant>,
    doc: Option<CockpitDoc>,
    slots: Arc<Slots>,
}

struct Client {
    id: String,
    tx: SseSender,
    served: Served,
    values: Option<BTreeMap<String, Json>>,
    link: Option<&'static str>,
    team: Option<Json>,
}

/// Asks the relay for the teammates now.
type TeamSource = Box<dyn Fn() -> RelayTeam + Send + Sync>;

/// The pages of panel sources, apart from the preset overlays' (`Core::clients`).
#[derive(Default)]
pub struct PanelPages {
    clients: std::sync::Mutex<Vec<Client>>,
    cache: std::sync::Mutex<Cache>,
    team: std::sync::Mutex<Option<TeamSource>>,
}

impl super::OverlayHost {
    /// Where the teammates of a source with its Teammates switch on come from.
    pub fn set_team(&self, f: impl Fn() -> RelayTeam + Send + Sync + 'static) {
        *lock(&self.core.panel_pages.team) = Some(Box::new(f));
    }
}

/// The teammates as a stream gets them: what the parts draw, field by field. No place, system or
/// armistice zone (a stream's viewers could look for them), no ship class name, and nothing of the
/// user's own Need help key.
fn stream_team(t: &RelayTeam) -> Json {
    let members: Vec<Json> = t
        .team
        .members
        .iter()
        .map(|m| {
            json!({
                "name": m.name, "me": m.me, "host": m.host, "row": m.row,
                "life": m.life, "life_age_s": m.life_age_s, "stale_s": m.stale_s,
                "shared": m.shared, "ship": m.ship, "hull": m.hull, "shield": m.shield,
                "fuel_h": m.fuel_h, "fuel_q": m.fuel_q, "health": m.health, "oxygen": m.oxygen,
                "help": m.help.as_ref().map(|h| json!({ "age_s": h.age_s, "left_s": h.left_s })),
            })
        })
        .collect();
    json!({
        "link": t.team.link, "me": t.team.me, "count": t.team.count, "members": members,
        "fleet": t.team.fleet, "target": t.team.target,
    })
}

impl PanelPages {
    /// Open event streams now.
    pub fn count(&self) -> usize {
        lock(&self.clients)
            .iter()
            .filter(|c| !c.tx.is_closed())
            .count()
    }

    /// The server stopped: no page is left ([`Core::panel_pages_now`] under the same lock).
    pub(super) fn clear(&self, core: &Core) {
        let mut clients = lock(&self.clients);
        clients.clear();
        core.panel_pages_now(0);
    }
}

fn project(doc: &CockpitDoc) -> Slots {
    panel_overlay::sources(&doc.overlays)
        .into_iter()
        .filter_map(|src| {
            let (config, projected) = panel_overlay::page_config(&src, &doc.panels, &doc.looks)?;
            let served = Served {
                config,
                ids: served_ids(&projected, src.privacy),
                privacy: src.privacy,
                team: src.privacy.teammates && projected.team,
            };
            Some((src.id, served))
        })
        .collect()
}

/// What every slot serves, from a document read at most `age` ago. The whole document is
/// compared, not its `rev` alone: a file put back by hand can carry an old number.
fn slots_now(core: &Core, age: Duration) -> Arc<Slots> {
    let mut c = lock(&core.panel_pages.cache);
    if c.at.is_none_or(|at| at.elapsed() >= age) {
        let doc = core.backend().and_then(|b| b.telemetry_cockpit_doc());
        if c.doc != doc {
            c.slots = Arc::new(doc.as_ref().map(project).unwrap_or_default());
            c.doc = doc;
        }
        c.at = Some(Instant::now());
    }
    c.slots.clone()
}

fn hello(core: &Core, config: &Json) -> SseEvent {
    SseEvent::named(
        "hello",
        &json!({ "v": 1, "build": *lock(&core.build), "source": config }).to_string(),
    )
}

/// `GET /p/<slot>/events`.
fn open_events(core: &Arc<Core>, id: &str, tx: SseSender) -> Result<(), Reply> {
    let Some(served) = slots_now(core, OPEN_AGE).get(id).cloned() else {
        return Err(empty(404));
    };
    let mut clients = lock(&core.panel_pages.clients);
    clients.retain(|c| !c.tx.is_closed());
    if clients.iter().filter(|c| c.id == id).count() >= STREAMS_PER_ID {
        return Err(empty(503).header("Retry-After", "2"));
    }
    let _ = tx.send(&SseEvent::retry(RETRY_MS));
    let _ = tx.send(&hello(core, &served.config));
    clients.push(Client {
        id: id.to_owned(),
        tx,
        served,
        values: None,
        link: None,
        team: None,
    });
    core.panel_pages_now(clients.len());
    drop(clients);
    core.emit();
    Ok(())
}

/// The panel routes, and the panel page's files not already served by the preset page.
pub(super) fn routes(
    core: &Arc<Core>,
    mut r: Router,
    assets: Option<&dyn crate::lan::assets::RemoteAssets>,
) -> Router {
    let page = assets.and_then(|a| crate::served_assets::page(a, ENTRY));
    let html = page.as_ref().map(|p| p.html.clone());
    for id in PANEL_SLOTS {
        let (c, h) = (core.clone(), html.clone());
        r = r.get(&format!("/p/{id}"), move |_| {
            match (&h, slots_now(&c, OPEN_AGE).contains_key(id)) {
                (Some(h), true) => Reply::new(200)
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(h.as_ref().clone()),
                _ => empty(404),
            }
        });
        let c = core.clone();
        r = r.sse(&format!("/p/{id}/events"), move |_, tx| {
            open_events(&c, id, tx)
        });
        r = r.get(&format!("/p/{id}/probe"), |_| Reply::new(204));
    }
    // Files shared with the preset page (a common chunk) are routed once.
    let taken: HashSet<String> = r.routes().into_iter().map(|(_, p)| p).collect();
    for f in page.map(|p| p.files).unwrap_or_default() {
        if taken.contains(&f.route) {
            continue;
        }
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
    r
}

/// The panel pages' pump: `config` when a source changed, `state`, `values` on change, `beat`.
pub(super) fn pump(core: Arc<Core>, stop: Arc<AtomicBool>) {
    let beat = SseEvent::named("beat", "{}");
    let mut last_beat = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let tick = Instant::now();
        if lock(&core.panel_pages.clients).is_empty() {
            // No page: the document is not kept.
            let mut c = lock(&core.panel_pages.cache);
            if c.at.is_some_and(|at| at.elapsed() >= SLOW_INTERVAL) {
                *c = Cache::default();
            }
            drop(c);
            std::thread::sleep(VALUES_INTERVAL);
            continue;
        }
        let slots = slots_now(&core, SLOW_INTERVAL);
        // Sample data on: the bus is not even read.
        let sample = core.sample_on().then(|| core.sample_since_ms()).flatten();
        let values = match sample {
            Some(since) => {
                let now = now_ms();
                sample_values((now - since).max(0) as f64 / 1000.0, now)
            }
            None => core
                .backend()
                .and_then(|b| b.telemetry_signals_served().ok())
                .map(|s| s.values)
                .unwrap_or_default(),
        };
        let link = link_of(&core.hub, sample.is_some());
        let beat_due = last_beat.elapsed() >= BEAT;
        if beat_due {
            last_beat = Instant::now();
        }
        // Asked only for a source that shows teammates, and not while sample data is on.
        let team = (sample.is_none() && slots.values().any(|s| s.team))
            .then(|| lock(&core.panel_pages.team).as_ref().map(|f| f()))
            .flatten()
            .map(|t| stream_team(&t));
        let mut clients = lock(&core.panel_pages.clients);
        let before = clients.len();
        clients.retain_mut(|c| {
            if c.tx.is_closed() {
                return false;
            }
            // The source was removed (or its panel is gone): the page closes and gets 404 on reconnect.
            let Some(now) = slots.get(&c.id) else {
                return false;
            };
            let mut out = Vec::new();
            if c.served != *now {
                if c.served.config != now.config {
                    out.push(SseEvent::named("config", &now.config.to_string()));
                }
                // Also when only a switch changed, which the config does not tell.
                c.served = now.clone();
                c.values = None;
                c.team = None;
            }
            if c.link != Some(link) {
                c.link = Some(link);
                out.push(SseEvent::named(
                    "state",
                    &json!({ "link": link }).to_string(),
                ));
                // The page drops its values while nothing streams: send them again.
                c.values = None;
                c.team = None;
            }
            let v = served_values(&values, &c.served.ids, c.served.privacy);
            if c.values.as_ref() != Some(&v) {
                out.push(SseEvent::named(
                    "values",
                    &json!({ "values": v }).to_string(),
                ));
                c.values = Some(v);
            }
            if c.served.team && c.team != team {
                if let Some(t) = &team {
                    out.push(SseEvent::named("team", &t.to_string()));
                }
                c.team = team.clone();
            }
            if beat_due {
                out.push(beat.clone());
            }
            out.iter().all(|e| c.tx.send(e).is_ok())
        });
        let changed = clients.len() != before;
        if changed {
            core.panel_pages_now(clients.len());
        }
        drop(clients);
        if changed {
            core.emit();
        }
        std::thread::sleep(VALUES_INTERVAL.saturating_sub(tick.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BackendRef, OverlayChange, OverlayHost};
    use crate::contract::cockpit::{CockpitBackend, CockpitDoc, CockpitLayoutsSave};
    use crate::lan::assets::MemoryAssets;
    use crate::telemetry_hub::BridgeHub;
    use serde_json::json;
    use starorg_signals::{Batch, SignalId, Source, Value};
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::Duration;

    const BALANCE: f64 = 987_654_321.0;

    fn assets() -> Arc<MemoryAssets> {
        let f = |p: &str, b: &str| (p.to_owned(), b.as_bytes().to_vec(), "x".to_owned());
        Arc::new(MemoryAssets(vec![
            f(
                crate::served_assets::MANIFEST,
                r#"{"overlay.html": {"file": "assets/o.js", "imports": ["_s.js"]}, "panel-overlay.html": {"file": "assets/p.js", "imports": ["_s.js"]}, "_s.js": {"file": "assets/s.js"}}"#,
            ),
            f("overlay.html", "<!doctype html><title>o</title>"),
            f("panel-overlay.html", "<!doctype html><title>p</title>"),
            f("assets/o.js", "o"),
            f("assets/p.js", "p"),
            f("assets/s.js", "s"),
        ]))
    }

    fn get(port: u16, path: &str) -> (u16, String) {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(c, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        let s = String::from_utf8_lossy(&out).into_owned();
        (s.split(' ').nth(1).unwrap().parse().unwrap(), s)
    }

    fn events(port: u16, path: &str, until: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(c, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
        let mut have = String::new();
        let mut buf = [0u8; 8192];
        while !have.contains(until) {
            let n = c.read(&mut buf).unwrap_or(0);
            assert!(n > 0, "stream ended before {until:?}; had {have}");
            have.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        have
    }

    fn id(s: &str) -> SignalId {
        SignalId::of(s).unwrap()
    }

    #[test]
    fn a_panel_source_serves_its_projection_and_only_its_own_values() {
        let b = Arc::new(crate::contract::mock::MockBackend::default());
        let mut doc = CockpitDoc::empty();
        doc.panels.insert(
            "p-1".into(),
            json!({"format": "starorg-codex-panel", "version": 1, "name": "Mine", "size": {"default": [8, 6]}, "elements": [
                {"kind": "readout", "at": [0, 0, 12, 12], "signal": "ship.speed"},
                {"kind": "readout", "at": [12, 0, 12, 12], "signal": "identity.balance"},
                {"kind": "button", "at": [0, 12, 12, 12], "action": "v_self_destruct", "label": "Lights", "state": "control.lights"}
            ]}),
        );
        doc.overlays.insert(
            "panel-1".into(),
            json!({"name": "Speed", "panel": "p-1", "look": "ops", "w": 640, "h": 360}),
        );
        b.cockpit_layouts_save(CockpitLayoutsSave { doc, base_rev: 0 })
            .unwrap();
        // Values on the bus: bound, unbound, the wallet, CrimeStat (unbound and off).
        let feed =
            crate::contract::telemetry::TelemetryBackend::telemetry_host(b.as_ref()).signal_feed();
        feed.begin(1, Source::Mock, None, 1_795_000_000_000);
        let mut batch = Batch::new();
        batch
            .set(id("ship.speed"), Value::Number(212.0))
            .set(id("ship.g"), Value::Number(1.5))
            .set(id("identity.balance"), Value::Number(BALANCE))
            .set(id("game.crime_stat"), Value::Count(47));
        feed.frame(
            1,
            Arc::new(json!({})),
            |_| {},
            batch,
            None,
            1_795_000_000_000,
        );

        let h = OverlayHost::with_availability(BridgeHub::default(), true);
        h.set_assets(assets());
        h.attach_backend(Arc::downgrade(&b) as BackendRef);
        let ch = h.sync(Some(0));
        assert!(
            matches!(ch.as_slice(), [OverlayChange::Started { .. }]),
            "{ch:?}"
        );
        let port = h.port().unwrap();
        assert_eq!(get(port, "/p/panel-1").0, 200);
        assert_eq!(get(port, "/p/panel-2").0, 404, "no source in that slot");
        assert_eq!(get(port, "/assets/p.js").0, 200);
        assert_eq!(
            get(port, "/assets/s.js").0,
            200,
            "the shared chunk is served once"
        );
        let got = events(port, "/p/panel-1/events", "event: values");
        let got = format!("{got}{}", {
            // The rest of the first values event.
            std::thread::sleep(Duration::from_millis(100));
            String::new()
        });
        assert!(got.contains("event: hello"), "{got}");
        assert!(got.contains("ship.speed"), "{got}");
        assert!(!got.contains("987654321"), "the wallet canary: {got}");
        assert!(!got.contains("\"ship.g\""), "an unbound signal: {got}");
        assert!(
            !got.contains("game.crime_stat"),
            "CrimeStat off and unbound: {got}"
        );
        assert!(
            !got.contains("v_self_destruct") && !got.contains("\"action\""),
            "no action name: {got}"
        );
        assert!(
            !got.contains("identity.balance\":"),
            "no identity value: {got}"
        );
        h.shutdown();
    }
}
