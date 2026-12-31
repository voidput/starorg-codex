//! Screen designs on a paired device (docs/plans/specs/telemetry-lan-view.md, "Screens on
//! devices"): two reads, both only while the PC's own switch for that device is on
//! ([`super::devices::Device::screens`]; read again at every request, `403 screens_off`).
//!
//! - `cockpit_signals` with `{"ids": [...]}`: the latest values of the signals the open screen
//!   needs, by allowlist ([`may_see`]). Identity-class signals (the balance, the handle, the
//!   shard, the place) are not in the backend's answer at all; CrimeStat, the place words and
//!   jurisdictions of Game.log (so its "last event" text too, which names one) and the user's log
//!   watches are held back here, and the alert summaries are counted without the CrimeStat alerts.
//!   A test runs the same game with and without what is held back: the answers must be equal. The
//!   bus's own sequence number moves with held-back values, so it is not sent either. An id that
//!   is not served is left out, without a word why.
//! - `cockpit_screens`: with `{}` the user's own screen designs (id, name, shapes, page count);
//!   with `{"id"}` that one design with the user's panels and looks it names, and the header row
//!   set for devices ([`header`]); with `{"header": true}` the header row alone, for a ready-made
//!   screen. Panels and looks are rebuilt from
//!   the field names in [`FIELDS`] and [`crate::designer::panel_overlay::project_look`]. The
//!   ready-made screens are in the page itself; a content pack's screen is not offered (the user
//!   duplicates it to have it on a device). Fields of the file this build does not know, the
//!   panel overlay sources and everything else in the layouts file stay on the PC.
//!
//! Read-only: nothing here writes, and nothing here can press. A design's action names are words
//! to the PC: a press goes through [`super::actions`] like any other, which checks the name the
//! device sends and never looks at a design. Each route has a rate per device ([`Rate`], `429`).

use super::{Core, body_json, lock, unauthorized};
use crate::contract::cockpit::{CockpitDoc, MAX_LAYOUTS, header_ref};
use crate::designer::panel_overlay::{
    CRIME_STAT_SIGNALS, PanelPrivacy, TEAM_KINDS, clean_text, project_look, served_values,
};
use crate::designer::rules::removed_char;
use serde_json::{Map, Value, json};
use starorg_lan::{Reply, Request};
use starorg_signals::{Class, Family, SignalId};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Their routes. Neither is a command of the app: `telemetry_signals` and `cockpit_layouts_get`
/// themselves have no route.
pub const SCREENS_ROUTE: &str = "/api/c/cockpit_screens";
pub const SIGNALS_ROUTE: &str = "/api/c/cockpit_signals";
/// Signal ids one request may name: more than the catalogue has, and that many of its longest
/// fit [`super::BODY_MAX`] (a test checks both).
pub const MAX_IDS: usize = 400;
/// Requests one device may send in [`RATE_WINDOW`]: values (the page asks 5 times a second) and
/// screens (each one reads the layouts file). Counted per device, so with room for each window it
/// may have open.
pub const SIGNALS_PER_SECOND: usize = 10 * super::STREAMS_PER_DEVICE;
pub const SCREENS_PER_SECOND: usize = 2 * super::STREAMS_PER_DEVICE;
pub const RATE_WINDOW: Duration = Duration::from_secs(1);

/// The answered requests of the last [`RATE_WINDOW`] per device and route. Memory only.
#[derive(Default)]
pub struct Rate {
    per: HashMap<(String, &'static str), VecDeque<Instant>>,
}

impl Rate {
    /// Whether one more may be answered now (then it is counted).
    pub fn admit(&mut self, device: &str, route: &'static str, max: usize, now: Instant) -> bool {
        let q = self.per.entry((device.to_owned(), route)).or_default();
        while q
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= RATE_WINDOW)
        {
            q.pop_front();
        }
        let ok = q.len() < max;
        if ok {
            q.push_back(now);
        }
        ok
    }

    /// The device was removed.
    pub fn forget(&mut self, device: &str) {
        self.per.retain(|(d, _), _| d != device);
    }

    pub fn clear(&mut self) {
        self.per.clear();
    }
}

/// The `game.*` signals a device may see; a signal added to the catalogue later is not served
/// until it is named here.
const GAME: &[&str] = &[
    "game.link",
    "game.running",
    "game.channel",
    "game.mode",
    "game.in_ship",
    "game.on_foot",
    "game.locomotion",
    "game.armistice",
    "game.perf.fps",
    "game.perf.frame_time",
    "game.perf.gpu_time",
    "game.net.ping",
    "game.net.packet_loss",
    "game.net.server_fps",
    "game.log.contract_accepted",
    "game.log.contract_completed",
    "game.log.contract_failed",
    "game.log.contract_shared",
    "game.log.blueprint_received",
    "game.log.spawned",
    "game.log.respawned",
    "game.log.ship_destroyed",
    "game.log.ship_lost",
    "game.log.quantum_routed",
    "game.log.quantum_arrived",
    "game.log.armistice_entered",
    "game.log.armistice_left",
    "game.log.monitored_entered",
    "game.log.monitored_left",
    "game.log.refinery_done",
    "game.log.session_joined",
    "game.log.session_left",
    "game.log.disconnected",
    "game.log.atc_called",
    "game.log.in_session",
    "game.log.session_time",
    "game.log.queue_position",
    "game.log.ships_nearby",
    "game.log.disconnects",
    // The player's own injuries, like the vitals: body parts and tiers from a fixed list.
    "game.log.injuries",
    "game.log.injuries.count",
    "game.log.injuries.worst",
    // Not game.log.last_event: "Jurisdiction changed (2)" is one of its texts.
];

/// Whether a device may have this signal's value.
pub fn may_see(id: SignalId) -> bool {
    let (def, name) = (id.def(), id.as_str());
    // The way to a destination: in the values only while Navigation's own switch for devices is
    // on (`telemetry_signals_device`).
    if def.family == Family::Nav {
        return true;
    }
    if def.class != Class::Plain || CRIME_STAT_SIGNALS.contains(&name) {
        return false;
    }
    match def.family {
        // The hangar and zone timers: built-in names, or an own countdown by its length.
        Family::Control
        | Family::Ship
        | Family::Alert
        | Family::Mission
        | Family::Actor
        | Family::Timers => true,
        Family::Game => GAME.contains(&name.strip_suffix(".since").unwrap_or(name)),
        _ => false,
    }
}

/// The ids asked for that a device may see, plus `game.link`. `None`: not a list of ids.
fn wanted(args: &Value) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::from(["game.link".to_owned()]);
    let list = match args.get("ids") {
        None | Some(Value::Null) => return Some(out),
        Some(v) => v.as_array().filter(|a| a.len() <= MAX_IDS)?,
    };
    for v in list {
        if let Some(id) = SignalId::of(v.as_str()?).filter(|id| may_see(*id)) {
            out.insert(id.as_str().to_owned());
        }
    }
    Some(out)
}

/// `telemetry_signals` as a device gets it: only the values asked for that it may see.
pub fn signals(
    all: &crate::contract::signals::TelemetrySignals,
    args: &Value,
) -> Result<Value, &'static str> {
    let ids = wanted(args).ok_or("bad_body")?;
    let values: BTreeMap<String, Value> = served_values(&all.values, &ids, PanelPrivacy::default());
    Ok(json!({ "version": all.version, "at_ms": all.at_ms, "values": values }))
}

/// Every field name a design, a panel or a rule may have (app/src/lib/designer: designs.ts,
/// panel.ts, rules.ts, pageLogic.ts; a test compares the panel's). Any other is left out.
const FIELDS: &[&str] = &[
    // designs
    "kind",
    "id",
    "name",
    "made_for",
    "hints",
    "shape",
    "look",
    "follow_maker",
    "instrument",
    "pages",
    "panels",
    "panel",
    "forms",
    "p",
    "x",
    "y",
    "w",
    "h",
    "logic",
    "on",
    "rules",
    "page",
    "when",
    "default",
    "wait_ms",
    // designs: pages under a page, pages always there, several panels in one place
    "parent",
    "shared",
    "tabs", // shapes
    "strip",
    "wide",
    "desk",
    "tall",
    "column", // rules
    "all",
    "any",
    "signal",
    "is",
    "not",
    "above",
    "below",
    "between", // panels
    "format",
    "version",
    "title",
    "size",
    "min",
    "max",
    "needs",
    "context",
    "seat",
    "empty",
    "elements",
    "shapes",
    "at",
    "show",
    "unit",
    "label",
    "icon",
    "map",
    "tones",
    "tone",
    "align",
    "text",
    "role",
    "dir",
    "sweep",
    "step",
    "span",
    "drag",
    "items",
    "columns",
    "recharge",
    "total",
    "window_s",
    "done_text",
    "rows",
    "action",
    "state",
    "states",
    "enabled",
    // an indicator's own press: names of actions, which the page sends like any key's
    "press",
    "tap",
    "hold",
    "reason",
    "off",
    "minus",
    "plus",
    "go",
    "cases",
    "else",
    "edge",
    "style",
    "marks",
    "peak",
    "bipolar",
    "hit",
    "steps",
    "trail",
    "goal",
    "goal_signal",
    "time",
    "area",
    "limits",
    "note",
    "calm",
    "zone",
    "seconds",
    "hull",
    // nav_strip: words only
    "plain",
    // guns: the rows fill the box
    "fill",
    // timers: only the timers the player started
    "started",
    // app_switch: which one, a word. Its state is never sent: it is set on the PC
    "switch",
    // logbook: which list
    "of",
];
const TEXT_MAX: usize = 200;
const DEPTH_MAX: usize = 48;
/// Values one answer may hold.
const NODES_MAX: usize = 60_000;

/// Fields whose value is one of the page's own words or ids, never a text: anything else in one
/// is left out here, before the page's parser looks the word up.
const WORDS: &[&str] = &[
    "kind",
    "format",
    "made_for",
    "shape",
    "look",
    "icon",
    "style",
    "tone",
    "align",
    "role",
    "dir",
    "edge",
    "instrument",
    "switch",
    "of",
];
/// The user's words on a panel. What the user called a log watch stays on the PC, as its values
/// do, so these are left out where a watch is bound ([`names_watch`]).
const TEXTS: &[&str] = &[
    "label",
    "text",
    "note",
    "reason",
    "title",
    "map",
    "done_text",
];

fn is_word(s: &str) -> bool {
    valid_ref(s)
}

/// A string that is (or, cleaned, would be) a log watch's signal.
fn watch_id(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.chars()
            .filter(|c| !removed_char(*c) && !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase()
            .starts_with("game.log.watch")
    })
}

fn rule_reads_watch(v: &Value, depth: usize) -> bool {
    // Deeper than the rebuild goes: nothing of it is sent.
    depth <= DEPTH_MAX
        && match v {
            Value::String(_) => watch_id(v),
            Value::Array(a) => a.iter().any(|x| rule_reads_watch(x, depth + 1)),
            Value::Object(o) => o.values().any(|x| rule_reads_watch(x, depth + 1)),
            _ => false,
        }
}

/// Whether an element, an item or a case reads a log watch: bound to it in any field, or shown,
/// enabled or picked by a rule on one.
fn names_watch(o: &Map<String, Value>) -> bool {
    let rule = |v: Option<&Value>| v.is_some_and(|v| rule_reads_watch(v, 0));
    o.values().any(watch_id)
        || ["when", "show", "enabled"].iter().any(|k| rule(o.get(*k)))
        || o.get("press").is_some_and(|p| rule(p.get("enabled")))
        || ["cases", "states"].iter().any(|k| {
            o.get(*k)
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|c| rule(c.get("when"))))
        })
}

/// `v` made again from the names in [`FIELDS`]: cleaned short texts, finite numbers, true and
/// false. `hush`: it is part of something that reads a log watch, so [`TEXTS`] are left out. The
/// page's own parsers then check it as they check a file.
pub(super) fn rebuild(v: &Value, depth: usize, left: &mut usize, hush: bool) -> Option<Value> {
    if depth > DEPTH_MAX || *left == 0 {
        return None;
    }
    *left -= 1;
    Some(match v {
        Value::Null => return None,
        Value::Bool(_) | Value::Number(_) => v.clone(),
        Value::String(_) => json!(clean_text(v, TEXT_MAX)?),
        Value::Array(a) => Value::Array(
            a.iter()
                .filter_map(|x| rebuild(x, depth + 1, left, hush))
                .collect(),
        ),
        Value::Object(o) => {
            // A part that shows a relay's teammates: its place alone, for the device to say it is
            // not shown there.
            let team = o
                .get("kind")
                .and_then(Value::as_str)
                .is_some_and(|k| TEAM_KINDS.contains(&k));
            let hush = hush || names_watch(o);
            let mut m = Map::new();
            for (k, x) in o {
                let k = k.as_str();
                if !FIELDS.contains(&k)
                    || (team && !["kind", "at"].contains(&k))
                    || (hush && TEXTS.contains(&k))
                    || (WORDS.contains(&k) && x.as_str().is_some_and(|s| !is_word(s)))
                {
                    continue;
                }
                let y = match (k, x) {
                    // State key to words: the only object whose keys are not field names.
                    ("map", Value::Object(words)) => Some(Value::Object(
                        words
                            .iter()
                            .take(64)
                            .filter_map(|(a, b)| {
                                let a = clean_text(&json!(a), 64)?;
                                Some((a, json!(clean_text(b, TEXT_MAX)?)))
                            })
                            .collect(),
                    )),
                    _ => rebuild(x, depth + 1, left, hush),
                };
                if let Some(y) = y {
                    m.insert(k.to_owned(), y);
                }
            }
            Value::Object(m)
        }
    })
}

/// A screen's, panel's or look's id.
pub(super) fn valid_ref(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The document's designs, the first of each id; as many as a file may hold.
fn designs(doc: &CockpitDoc) -> Vec<(&str, &Value)> {
    let mut seen = BTreeSet::new();
    doc.layouts
        .iter()
        .filter(|l| l["kind"] == "design")
        .filter_map(|l| Some((l["id"].as_str().filter(|id| valid_ref(id))?, l)))
        .filter(|(id, _)| seen.insert(*id))
        .take(MAX_LAYOUTS)
        .collect()
}

/// Pages of a design, as many as the app reads (designs.ts `MAX_PAGES`).
const PAGES_MAX: usize = 24;

fn pages(design: &Value) -> impl Iterator<Item = &Value> {
    design["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .take(PAGES_MAX)
}

/// The ready-made screens' ids start with this (app/src/lib/designer/builtins/designs.ts; the page
/// has them, the PC does not; a test reads the file).
pub(super) const READY_MADE: &str = "builtin-design-";

/// Whether a device can open this screen: a ready-made one or one of the user's. Not a pack's.
pub(super) fn offered(doc: Option<&CockpitDoc>, id: &str) -> bool {
    valid_ref(id)
        && (id.starts_with(READY_MADE)
            || doc.is_some_and(|d| designs(d).iter().any(|(i, _)| *i == id)))
}

/// The list: what the page needs to name a screen and to sort by this device's shape.
pub fn list(doc: &CockpitDoc) -> Value {
    let word = |v: &Value| v.as_str().is_some_and(is_word);
    let screens: Vec<Value> = designs(doc)
        .into_iter()
        .map(|(id, d)| {
            let shapes: Vec<&str> = ["strip", "wide", "desk", "tall", "column"]
                .into_iter()
                .filter(|s| pages(d).count() > 0 && pages(d).all(|p| p["forms"][*s].is_array()))
                .collect();
            json!({
                "id": id,
                "name": clean_text(&d["name"], 40).unwrap_or_else(|| "Screen".into()),
                "shape": rebuild(&d["hints"]["shape"], 0, &mut 1, false).filter(word),
                "made_for": rebuild(&d["made_for"], 0, &mut 1, false).filter(word),
                "shapes": shapes,
                "pages": pages(d).count(),
            })
        })
        .collect();
    json!({ "screens": screens })
}

/// The name of a paired device in the layouts file's `headers.by_window` (viewer.ts `win`).
pub(super) const DEVICE_WINDOW: &str = "device";

/// The header row of a device: the panel's id, and the panel when it is one of the user's. A
/// ready-made one is in the page itself; one of a pack or one that was deleted is no header.
pub fn header(doc: &CockpitDoc) -> Value {
    let mut left = NODES_MAX;
    let id = header_ref(doc, DEVICE_WINDOW).filter(|id| valid_ref(id));
    let panel = id
        .and_then(|id| doc.panels.get(id))
        .and_then(|p| rebuild(p, 0, &mut left, false));
    json!({ "header": id, "panel": panel })
}

/// One of the user's screens with the user's panels and looks it names, and the header row.
pub fn one(doc: &CockpitDoc, id: &str) -> Option<Value> {
    let (_, d) = designs(doc).into_iter().find(|(i, _)| *i == id)?;
    let mut left = NODES_MAX;
    let mut design = rebuild(d, 0, &mut left, false)?;
    design["id"] = json!(id);
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let mut panel_refs = BTreeSet::new();
    let mut look_refs = BTreeSet::from_iter(text(&d["hints"]["look"]));
    for p in pages(d) {
        look_refs.extend(text(&p["look"]));
        for x in p["panels"].as_array().into_iter().flatten().take(24) {
            panel_refs.extend(text(&x["panel"]));
            // Those behind a tab: five at most (designs.ts `MAX_TABS`).
            panel_refs.extend(
                x["tabs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(5)
                    .filter_map(text),
            );
        }
    }
    let mut panels = Map::new();
    for r in panel_refs.into_iter().filter(|r| valid_ref(r)) {
        if let Some(p) = doc
            .panels
            .get(&r)
            .and_then(|p| rebuild(p, 0, &mut left, false))
        {
            panels.insert(r, p);
        }
    }
    let mut looks = Map::new();
    for r in look_refs.into_iter().filter(|r| valid_ref(r)) {
        if let Some(l) = doc.looks.get(&r).and_then(project_look) {
            looks.insert(r, l);
        }
    }
    let head = header(doc);
    if let (Some(id), true) = (head["header"].as_str(), head["panel"].is_object()) {
        panels.insert(id.to_owned(), head["panel"].clone());
    }
    Some(json!({ "design": design, "panels": panels, "looks": looks, "header": head["header"] }))
}

/// `403 screens_off`, unless "Screens on this device" is on for it now.
fn gate(core: &Core, device: &str) -> Result<(), Reply> {
    match lock(&core.devices).get(device) {
        Some(d) if d.screens => Ok(()),
        Some(_) => Err(Reply::error(403, "screens_off")),
        None => Err(unauthorized()),
    }
}

/// What both routes ask first: the signature, then the device's switch, its rate, then the body.
fn asked(core: &Core, req: &Request, route: &'static str, max: usize) -> Result<Value, Reply> {
    let (device, sid) = core.authed(req)?;
    core.page_seen(&sid);
    gate(core, &device)?;
    if !lock(&core.reads).admit(&device, route, max, Instant::now()) {
        return Err(Reply::error(429, "rate_limited"));
    }
    body_json(req).ok_or_else(|| Reply::error(400, "bad_body"))
}

/// `POST /api/c/cockpit_signals`.
pub(super) fn values(core: &Core, req: &Request) -> Reply {
    let args = match asked(core, req, SIGNALS_ROUTE, SIGNALS_PER_SECOND) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let Some(b) = core.backend() else {
        return Reply::error(503, "unavailable");
    };
    let Ok(all) = b.telemetry_signals_device() else {
        return Reply::error(409, "failed");
    };
    match signals(&all, &args) {
        Ok(v) => Reply::json(200, &v),
        Err(code) => Reply::error(400, code),
    }
}

/// `POST /api/c/cockpit_screens`.
pub(super) fn screens(core: &Core, req: &Request) -> Reply {
    let args = match asked(core, req, SCREENS_ROUTE, SCREENS_PER_SECOND) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let id = match args.get("id") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if valid_ref(s) => Some(s.as_str()),
        Some(_) => return Reply::error(400, "bad_body"),
    };
    let Some(b) = core.backend() else {
        return Reply::error(503, "unavailable");
    };
    let doc = b.telemetry_cockpit_doc().unwrap_or_else(CockpitDoc::empty);
    match id {
        None if args.get("header") == Some(&Value::Bool(true)) => Reply::json(200, &header(&doc)),
        None => Reply::json(200, &list(&doc)),
        Some(id) => match one(&doc, id) {
            Some(v) => Reply::json(200, &v),
            None => Reply::error(404, "no_screen"),
        },
    }
}

/// Whether the rebuild knows the field: one of [`FIELDS`], or an option only a team part has. A
/// team part reaches a device as its place alone (`kind`, `at`), so those options are never sent
/// and are not in [`FIELDS`] on purpose.
#[cfg(test)]
pub(super) fn known_field(k: &str) -> bool {
    const TEAM_ONLY: &[&str] = &[
        "hide_empty",
        "hide_me",
        "squads",
        "my_squad_first",
        "my_squad_only",
    ];
    FIELDS.contains(&k) || TEAM_ONLY.contains(&k)
}
