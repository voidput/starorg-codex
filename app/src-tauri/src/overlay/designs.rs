//! Overlay designs (docs/plans/specs/overlay-designer.md): a whole stream overlay the player made
//! in the Designer, as one OBS Browser Source, on the same server, guard and switch as the preset
//! overlays.
//!
//! - `GET /d/<slot>`: the design page (`design-overlay.html`, its own Vite entry; the same bytes for
//!   every slot); `GET /d/<slot>/events`: its event stream; `GET /d/<slot>/probe`: `204`. Slots are
//!   fixed (`overlay-1`..`overlay-8`, [`DESIGN_SLOTS`]); a slot with no saved design answers 404.
//! - The stream: `hello` and `config` (the design projected by allowlist,
//!   [`crate::designer::overlay_design::serve`]: no rule, no page logic, no action name), `view` (the
//!   link, the page, the parts on it that show now, and the values those parts read), `values` when
//!   only they changed, at most every [`super::panels::VALUES_INTERVAL`], `alert` (a card, with its sound when the
//!   design plays them) while the design's alerts part shows, `beat` every second.
//! - Which page and which parts show is worked out here, once for every page open on a slot.
//! - Read-only: no `POST` route, nothing here can reach a game action. Nothing is reachable while
//!   the overlay's switch is off (the server is not listening).
//!
//! The document is read as for panel sources (overlay/panels.rs): when a page opens and every
//! [`super::SLOW_INTERVAL`] after, projected again only when it changed.

use super::panels::{BEAT, OPEN_AGE, VALUES_INTERVAL};
use super::{
    Core, RETRY_MS, SLOW_INTERVAL, STREAMS_PER_ID, TEST_ALERTS_QUEUED, empty, link_of, lock,
    now_ms, project,
};
use crate::contract::cockpit::CockpitDoc;
use crate::contract::telemetry::TelemetryBackend;
use crate::designer::overlay_design::{
    self, DESIGN_SLOTS, Follow, Serving, View, is_live, serve, view_values,
};
use crate::designer::panel_overlay::sample_values;
use crate::overlay::views::{AlertFilter, Privacy};
use crate::telemetry_hub::BridgeHub;
use serde_json::{Value as Json, json};
use starorg_bridge::{Reply, Router, SseEvent, SseSender};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::telemetry_hub::HubAlert;

/// The design page's entry (and its key in Vite's manifest).
pub const ENTRY: &str = "design-overlay.html";

type Slots = BTreeMap<String, Serving>;

/// The document last read and what its designs serve.
#[derive(Default)]
struct Cache {
    at: Option<Instant>,
    doc: Option<CockpitDoc>,
    slots: Arc<Slots>,
}

struct Client {
    id: String,
    tx: SseSender,
    page: PageState,
}

/// What one open page was told, and what to tell it next. One rule for every host of a design: this
/// server's pages and the game overlay's window (crate::game_overlay).
pub struct PageState {
    config: Json,
    /// The link and view last sent; `None`: send both again.
    view: Option<(&'static str, View)>,
    values: BTreeMap<String, Json>,
    /// Alerts up to this id are from before the page opened.
    since_alert: u64,
}

impl PageState {
    /// A page that was told `config` (in its `hello`) and nothing else.
    pub fn new(config: Json, since_alert: u64) -> Self {
        Self {
            config,
            view: None,
            values: BTreeMap::new(),
            since_alert,
        }
    }

    /// One round: the messages (name, data) that bring the page to `v` with the values `read`, in
    /// order, and `fresh` as cards. Nothing when nothing changed.
    pub fn step<'a>(
        &mut self,
        s: &Serving,
        link: &'static str,
        v: &View,
        read: &BTreeMap<String, Json>,
        fresh: impl IntoIterator<Item = &'a HubAlert>,
    ) -> Vec<(&'static str, Json)> {
        let mut out = Vec::new();
        if self.config != s.config {
            out.push(("config", s.config.clone()));
            self.config = s.config.clone();
            self.view = None;
        }
        if self.view.as_ref().is_none_or(|(l, x)| *l != link || x != v) {
            // The view and its values in one event: a part never shows without its values.
            let mut j = v.to_json();
            j["link"] = json!(link);
            j["values"] = json!(read);
            out.push(("view", j));
            self.view = Some((link, v.clone()));
            self.values = read.clone();
        } else if self.values != *read {
            out.push(("values", json!({ "values": read })));
            self.values = read.clone();
        }
        let d = &s.design;
        if v.alerts(d) {
            let privacy = Privacy {
                crime_stat: d.privacy.crime_stat,
                ..Privacy::none()
            };
            let filter = AlertFilter::default();
            for a in fresh.into_iter().filter(|a| a.id > self.since_alert) {
                if let Some(mut x) = project::overlay_alert(a, &filter, &privacy) {
                    if d.plays_sound()
                        && let Some(snd) = a.plan.as_ref().and_then(project::overlay_sound)
                    {
                        x["sound"] = snd;
                    }
                    out.push(("alert", x));
                }
            }
        }
        out
    }
}

/// The pages of overlay designs, apart from the preset overlays' and the panel sources'.
#[derive(Default)]
pub struct DesignPages {
    clients: Mutex<Vec<Client>>,
    cache: Mutex<Cache>,
    /// Test alerts waiting for the pump: (only this overlay, the alert).
    tests: Mutex<Vec<(Option<String>, HubAlert)>>,
}

impl DesignPages {
    /// Open event streams now.
    pub fn count(&self) -> usize {
        lock(&self.clients)
            .iter()
            .filter(|c| !c.tx.is_closed())
            .count()
    }

    /// The server stopped: no page is left ([`Core::design_pages_now`] under the same lock).
    pub(super) fn clear(&self, core: &Core) {
        let mut clients = lock(&self.clients);
        clients.clear();
        core.design_pages_now(0);
    }

    pub(super) fn test(&self, only: Option<&str>, a: &HubAlert) {
        let mut q = lock(&self.tests);
        if q.len() < TEST_ALERTS_QUEUED {
            q.push((only.map(str::to_owned), a.clone()));
        }
    }
}

fn project_doc(doc: &CockpitDoc) -> Slots {
    overlay_design::designs(&doc.overlay_designs)
        .into_iter()
        .map(|d| (d.id.clone(), serve(d, &doc.panels, &doc.looks)))
        .collect()
}

/// What every slot serves, from a document read at most `age` ago (as `panels::slots_now`).
fn slots_now(core: &Core, age: std::time::Duration) -> Arc<Slots> {
    let mut c = lock(&core.design_pages.cache);
    if c.at.is_none_or(|at| at.elapsed() >= age) {
        let doc = core.backend().and_then(|b| b.telemetry_cockpit_doc());
        if c.doc != doc {
            c.slots = Arc::new(doc.as_ref().map(project_doc).unwrap_or_default());
            c.doc = doc;
        }
        c.at = Some(Instant::now());
    }
    c.slots.clone()
}

/// `GET /d/<slot>/events`.
fn open_events(core: &Arc<Core>, id: &str, tx: SseSender) -> Result<(), Reply> {
    let slots = slots_now(core, OPEN_AGE);
    let Some(s) = slots.get(id) else {
        return Err(empty(404));
    };
    let mut clients = lock(&core.design_pages.clients);
    clients.retain(|c| !c.tx.is_closed());
    if clients.iter().filter(|c| c.id == id).count() >= STREAMS_PER_ID {
        return Err(empty(503).header("Retry-After", "2"));
    }
    let _ = tx.send(&SseEvent::retry(RETRY_MS));
    let hello = json!({ "v": 1, "build": *lock(&core.build), "design": s.config });
    let _ = tx.send(&SseEvent::named("hello", &hello.to_string()));
    clients.push(Client {
        id: id.to_owned(),
        tx,
        // Under the clients lock, as the preset overlays' (`super::open_events`).
        page: PageState::new(s.config.clone(), core.hub.alert_last_id()),
    });
    core.design_pages_now(clients.len());
    drop(clients);
    core.emit();
    Ok(())
}

/// The design routes, and the design page's files not already served by another page.
pub(super) fn routes(
    core: &Arc<Core>,
    mut r: Router,
    assets: Option<Arc<dyn crate::lan::assets::RemoteAssets>>,
) -> Router {
    let page = assets
        .as_deref()
        .and_then(|a| crate::served_assets::page(a, ENTRY));
    let html = page.as_ref().map(|p| p.html.clone());
    for id in DESIGN_SLOTS {
        let (c, h) = (core.clone(), html.clone());
        r = r.get(&format!("/d/{id}"), move |_| {
            match (&h, slots_now(&c, OPEN_AGE).contains_key(id)) {
                (Some(h), true) => Reply::new(200)
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(h.as_ref().clone()),
                _ => empty(404),
            }
        });
        let c = core.clone();
        r = r.sse(&format!("/d/{id}/events"), move |_, tx| {
            open_events(&c, id, tx)
        });
        r = r.get(&format!("/d/{id}/probe"), |_| Reply::new(204));
    }
    // Files shared with the other overlay pages are routed once.
    let taken: HashSet<String> = r.routes().into_iter().map(|(_, p)| p).collect();
    for f in page.as_ref().map(|p| p.lazy.clone()).unwrap_or_default() {
        let Some(a) = assets.clone() else { break };
        if !taken.contains(&f.route) {
            r = super::lazy_route(r, a, f);
        }
    }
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

/// New alerts since `seen` (oldest first), up to `last`, none while Notifications is Off.
pub(crate) fn fresh_alerts(
    b: Option<&(dyn TelemetryBackend + Send + Sync)>,
    hub: &BridgeHub,
    seen: u64,
    last: u64,
) -> Vec<HubAlert> {
    use starorg_telemetry::alerts::Notifications;
    if last == seen {
        return Vec::new();
    }
    let on = b
        .and_then(|b| b.telemetry_alerts().ok())
        .is_some_and(|a| a.settings.notifications != Notifications::Off);
    if !on {
        return Vec::new();
    }
    let mut new = hub.alerts_since(seen);
    new.retain(|a| a.id <= last);
    new.sort_by_key(|a| a.id);
    new
}

/// The design pages' pump.
pub(super) fn pump(core: Arc<Core>, stop: Arc<AtomicBool>, mut seen_alert: u64) {
    let beat = SseEvent::named("beat", "{}");
    let mut last_beat = Instant::now();
    // Page logic's state by slot, while a page of it is open.
    let mut follows: BTreeMap<String, Follow> = BTreeMap::new();
    while !stop.load(Ordering::SeqCst) {
        let tick = Instant::now();
        // Before the look at the pages, as in `super::pump`.
        let last = core.hub.alert_last_id();
        let open: HashSet<String> = lock(&core.design_pages.clients)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        if open.is_empty() {
            // No page: the document is not kept, alerts lapse.
            seen_alert = last;
            follows.clear();
            lock(&core.design_pages.tests).clear();
            let mut c = lock(&core.design_pages.cache);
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
        let now = now_ms();
        let values = match sample {
            Some(since) => sample_values((now - since).max(0) as f64 / 1000.0, now),
            None => core
                .backend()
                .and_then(|b| b.telemetry_signals_served().ok())
                .map(|s| s.values)
                .unwrap_or_default(),
        };
        let link = link_of(&core.hub, sample.is_some());
        let mut fresh: Vec<(Option<String>, HubAlert)> = if sample.is_none() {
            fresh_alerts(core.backend().as_deref(), &core.hub, seen_alert, last)
                .into_iter()
                .map(|a| (None, a))
                .collect()
        } else {
            Vec::new()
        };
        seen_alert = last;
        fresh.append(&mut lock(&core.design_pages.tests));
        follows.retain(|id, _| open.contains(id));
        let mut views: BTreeMap<&str, (View, BTreeMap<String, Json>)> = BTreeMap::new();
        for (id, s) in slots.iter().filter(|(id, _)| open.contains(*id)) {
            let f = follows.remove(id).unwrap_or_default();
            let (f, v) = overlay_design::view(s, f, &values, is_live(link), now);
            follows.insert(id.clone(), f);
            let read = view_values(s, &v, &values);
            views.insert(id, (v, read));
        }
        let beat_due = last_beat.elapsed() >= BEAT;
        if beat_due {
            last_beat = Instant::now();
        }
        let mut clients = lock(&core.design_pages.clients);
        let before = clients.len();
        clients.retain_mut(|c| {
            if c.tx.is_closed() {
                return false;
            }
            // The design was removed: the page closes and gets 404 on reconnect.
            let Some(s) = slots.get(&c.id) else {
                return false;
            };
            // Its page opened after this round began: next round.
            let Some((v, read)) = views.get(c.id.as_str()) else {
                return true;
            };
            let mine = fresh
                .iter()
                .filter(|(only, _)| only.as_deref().is_none_or(|o| o == c.id))
                .map(|(_, a)| a);
            let mut out: Vec<SseEvent> = c
                .page
                .step(s, link, v, read, mine)
                .into_iter()
                .map(|(name, j)| SseEvent::named(name, &j.to_string()))
                .collect();
            if beat_due {
                out.push(beat.clone());
            }
            out.iter().all(|e| c.tx.send(e).is_ok())
        });
        let changed = clients.len() != before;
        if changed {
            core.design_pages_now(clients.len());
        }
        drop(clients);
        if changed {
            core.emit();
        }
        std::thread::sleep(VALUES_INTERVAL.saturating_sub(tick.elapsed()));
    }
}

#[cfg(test)]
#[path = "designs_tests.rs"]
mod tests;
