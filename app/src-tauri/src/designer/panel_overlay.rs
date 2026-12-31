//! A panel served to the stream overlay (docs/plans/specs/v2-panel-designer.md 7): an allowlist
//! projection of the stored panel document (not a second full parser; TypeScript's `parsePanel`
//! is the editor's), the look it is drawn in, and the values its page may get.
//!
//! - Elements: the 28 kinds, each with its named fields only; `at` whole numbers on the 24 by 24
//!   grid (inside its stack for a stack's children); formats, tones, roles, alignments, edges,
//!   sweeps, directions from the fixed lists; text cleaned and capped; `show` and stack `when`
//!   rules validated by the Rust twin ([`super::rules`]); an element whose rule or binding fails
//!   is left out. 48 elements an arrangement, 3 levels, 8 cases, 16 lamps, 16 `map` entries,
//!   8 tones.
//! - **Buttons become state lamps**: their state signal and label only; the action is never
//!   served, and the overlay has no route that presses.
//! - Unknown kinds are placeholders (their place only).
//! - One scan budget a panel ([`SCAN_BUDGET`]): every element, case, lamp, map entry and tone
//!   looked at counts, kept or not, so a hostile document costs a bounded time.
//! - Bindings: catalogue ids only; an element bound to an id this build lacks keeps its place as a
//!   placeholder. **Identity-class signals are never served**: an element bound
//!   to one keeps its place and reads "Not shown here" on the page. One exception, the player's
//!   own screen over the game only ([`PanelPrivacy::position`]): the two Navigation parts are
//!   kept and may get `nav.*`, where the player is, when the answer holds it (it does only with
//!   Navigation's "Show my position over the game" on). A stream never sets it. The same goes for
//!   the server the player is on ([`SERVER_IDS`], [`PanelPrivacy::server`]): over the game only.
//! - [`served_ids`]: the signals a source's stream may carry, the panel's own bindings and rule
//!   reads, minus identity-class ones, minus what the source's privacy switches keep back (CrimeStat
//!   off by default), plus `game.link` (stale state). With CrimeStat off the alert summaries leave
//!   its alerts out ([`served_values`]).
//!
//! Pure; tests in this file.

use super::rules::{self, removed_char, valid_signal_id};
use serde_json::{Map, Value as Json, json};
use starorg_signals::{Class, Kind, Severity, SignalId, Unit};
use std::collections::{BTreeMap, BTreeSet};

pub const GRID: i64 = 24;
pub const MAX_ELEMENTS: usize = 48;
pub const MAX_DEPTH: usize = 3;
pub const MAX_CASES: usize = 8;
pub const MAX_LAMPS: usize = 16;
pub const MAX_MAP: usize = 16;
pub const MAX_TONES: usize = 8;
const SCAN: usize = 1000;
/// Entries of one panel looked at in all, every arrangement included.
pub const SCAN_BUDGET: usize = 20_000;

/// The fixed slots a panel overlay source may take (routes are exact: `/p/<slot>`).
pub const PANEL_SLOTS: [&str; 8] = [
    "panel-1", "panel-2", "panel-3", "panel-4", "panel-5", "panel-6", "panel-7", "panel-8",
];

pub fn is_panel_slot(id: &str) -> bool {
    PANEL_SLOTS.contains(&id)
}

const FORMATS: [&str; 10] = [
    "int",
    "1dp",
    "percent",
    "distance",
    "speed",
    "heading",
    "duration",
    "clock",
    "credits_delta",
    "text",
];
const TONES: [&str; 4] = ["ok", "warn", "danger", "dim"];
const ALIGNS: [&str; 3] = ["start", "center", "end"];
const ROLES: [&str; 3] = ["title", "label", "note"];
const DIRS: [&str; 2] = ["right", "up"];
const EDGES: [&str; 5] = ["box", "top", "bottom", "left", "right"];
const CONTEXTS: [&str; 6] = ["foot", "ship", "ground", "quantum", "mining", "salvage"];
/// The seats of `needs.seat` (panel.ts `SEATS`), in their order.
const SEATS: [&str; 3] = ["pilot", "gunner", "crew"];
const SHAPES: [&str; 5] = ["strip", "wide", "desk", "tall", "column"];
/// Signals the CrimeStat privacy switch keeps back (as the preset overlays' `crime_stat`).
/// `alert.fired` counts every alert, a CrimeStat one too, and a counter cannot leave one out.
pub const CRIME_STAT_SIGNALS: [&str; 4] = [
    "game.crime_stat",
    "alert.crimestat_raised",
    "alert.crimestat_high",
    "alert.fired",
];
/// The alert summaries: worked out again without the CrimeStat alerts while its switch is off.
pub const ALERT_COUNT: &str = "alert.active.count";
pub const ALERT_SEVERITY: &str = "alert.active.severity";

/// Plain text: removed characters gone, white space collapsed, at most `max` characters.
pub fn clean_text(v: &Json, max: usize) -> Option<String> {
    let s = v.as_str()?;
    let mut out = String::new();
    let mut space = false;
    for c in s.chars().take(max * 8 + 64) {
        if removed_char(c) || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    let t: String = out.chars().take(max).collect();
    let t = t.trim().to_owned();
    (!t.is_empty()).then_some(t)
}

fn pick(o: &Map<String, Json>, k: &str, list: &[&str]) -> Option<Json> {
    o.get(k)
        .and_then(Json::as_str)
        .filter(|s| list.contains(s))
        .map(|s| Json::String(s.to_owned()))
}

fn num_in(o: &Map<String, Json>, k: &str, lo: f64, hi: f64, whole: bool) -> Option<Json> {
    let n = o.get(k)?.as_f64()?;
    (n.is_finite() && n >= lo && n <= hi && (!whole || n.fract() == 0.0)).then(|| json!(n + 0.0))
}

fn rect(v: Option<&Json>, within: [i64; 4]) -> Option<[i64; 4]> {
    let a = v?.as_array().filter(|a| a.len() == 4)?;
    let mut r = [0i64; 4];
    for (i, x) in a.iter().enumerate() {
        let f = x.as_f64()?;
        // The range before the cast: a huge number saturates, then the sums below overflow.
        if f.fract() != 0.0 || !(0.0..=GRID as f64).contains(&f) {
            return None;
        }
        r[i] = f as i64;
    }
    let [x, y, w, h] = r;
    let [bx, by, bw, bh] = within;
    (w >= 1 && h >= 1 && x >= bx && y >= by && x + w <= bx + bw && y + h <= by + bh).then_some(r)
}

fn overlaps(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The server the player is on (`crate::contract::server_values`): no signals, and served only to
/// the overlay over the game ([`PanelPrivacy::server`]).
pub const SERVER_IDS: [&str; 9] = [
    "pc.shard",
    "pc.region",
    "pc.server",
    "pc.region.code",
    "pc.shard.number",
    "pc.shard.id",
    "pc.channel",
    "pc.server.time",
    "pc.queue.eta",
];

/// What an element is bound to.
enum Bound {
    /// A catalogue id or one of [`SERVER_IDS`]; `identity`: its element keeps its place, its value
    /// is never served (but see [`Ctx::reads_bound`]).
    Known { id: &'static str, identity: bool },
    /// Shaped like an id, but not one of this build's.
    Unknown,
}

fn binding(v: Option<&Json>) -> Option<Bound> {
    let s = v?.as_str()?;
    if !valid_signal_id(s) {
        return None;
    }
    if let Some(id) = SERVER_IDS.into_iter().find(|id| *id == s) {
        return Some(Bound::Known { id, identity: true });
    }
    Some(match SignalId::of(s) {
        Some(i) => Bound::Known {
            id: i.as_str(),
            identity: i.def().class == Class::Identity,
        },
        None => Bound::Unknown,
    })
}

fn map(o: &Map<String, Json>, cx: &mut Ctx) -> Option<Json> {
    let m = o.get("map")?.as_object()?;
    let mut out = Map::new();
    for (k, v) in m.iter().take(SCAN) {
        if out.len() >= MAX_MAP || !cx.scan() {
            break;
        }
        if k.len() > 64 || !rules::is_clean_text(k, 64) || k == "__proto__" || k == "constructor" {
            continue;
        }
        if let Some(t) = clean_text(v, 24) {
            out.insert(k.clone(), Json::String(t));
        }
    }
    (!out.is_empty()).then_some(Json::Object(out))
}

fn tones(o: &Map<String, Json>, cx: &mut Ctx) -> Option<Json> {
    let list = o.get("tones")?.as_array()?;
    let mut out = Vec::new();
    for t in list.iter().take(SCAN) {
        if out.len() >= MAX_TONES || !cx.scan() {
            break;
        }
        let Some(t) = t.as_object() else { continue };
        let Some(tone) = pick(t, "tone", &TONES) else {
            continue;
        };
        let ops: Vec<&str> = ["above", "below", "between", "is"]
            .into_iter()
            .filter(|k| t.contains_key(*k))
            .collect();
        if ops.len() != 1 {
            continue;
        }
        let mut leaf = Map::new();
        leaf.insert("signal".into(), json!("x.x"));
        leaf.insert(ops[0].into(), t[ops[0]].clone());
        let Ok(r) = rules::validate(&Json::Object(leaf)) else {
            continue;
        };
        let mut j = rules::to_json(&r);
        let jo = j.as_object_mut().unwrap();
        jo.remove("signal");
        jo.insert("tone".into(), tone);
        out.push(j);
    }
    (!out.is_empty()).then_some(Json::Array(out))
}

struct Ctx {
    count: usize,
    signals: BTreeSet<String>,
    /// The signals above in the order they were added: a refused element takes its own back.
    added: Vec<&'static str>,
    /// What is left of [`SCAN_BUDGET`]; never given back.
    budget: usize,
    /// The source shows teammates.
    teammates: bool,
    /// A teammates' part was kept.
    team: bool,
    /// The Navigation parts are kept ([`PanelPrivacy::position`]).
    position: bool,
    /// [`PanelPrivacy::server`].
    server: bool,
}

impl Ctx {
    fn scan(&mut self) -> bool {
        let left = self.budget > 0;
        self.budget = self.budget.saturating_sub(1);
        left
    }

    fn reads(&mut self, id: &'static str) {
        if !self.signals.contains(id) {
            self.signals.insert(id.to_owned());
            self.added.push(id);
        }
    }

    /// The signals a (valid) rule reads, those a page may get.
    fn rule_reads(&mut self, r: &rules::Rule) {
        let mut ids = Vec::new();
        rules::signals(r, &mut ids);
        for id in ids.iter().filter_map(|id| SignalId::of(id)) {
            self.reads_bound(id.as_str(), id.def().class == Class::Identity);
        }
    }

    /// A bound signal: read unless it is identity class, but `nav.*` where the source shows the
    /// player's position ([`PanelPrivacy::position`]) and [`SERVER_IDS`] where it shows the server
    /// ([`PanelPrivacy::server`]). An estimated figure brings `nav.quality`,
    /// which says whether it is marked "≈" (`values.ts` `readSignal`).
    fn reads_bound(&mut self, id: &'static str, identity: bool) {
        let own =
            (self.position && id.starts_with("nav.")) || (self.server && SERVER_IDS.contains(&id));
        if !identity || own {
            self.reads(id);
            if estimated(id) {
                self.reads("nav.quality");
            }
        }
    }

    fn mark(&self) -> (usize, usize) {
        (self.count, self.added.len())
    }

    fn undo(&mut self, (count, added): (usize, usize)) {
        self.count = count;
        for id in self.added.drain(added..) {
            self.signals.remove(id);
        }
    }
}

fn text_field(o: &Map<String, Json>, k: &str, max: usize, out: &mut Map<String, Json>) {
    if let Some(t) = o.get(k).and_then(|v| clean_text(v, max)) {
        out.insert(k.into(), Json::String(t));
    }
}

fn flag(o: &Map<String, Json>, k: &str, out: &mut Map<String, Json>) {
    if let Some(Json::Bool(b)) = o.get(k) {
        out.insert(k.into(), json!(b));
    }
}

/// "Flash on a hit" (hitPart.ts), with the signals that tell one ship and seat from another.
fn hit(o: &Map<String, Json>, cx: &mut Ctx, out: &mut Map<String, Json>) {
    flag(o, "hit", out);
    if o.get("hit") == Some(&Json::Bool(true)) {
        for id in HIT_SIGNALS {
            if let Some(id) = SignalId::of(id) {
                cx.reads(id.as_str());
            }
        }
    }
}

/// The objects of a list, a scan's worth at most.
fn objects<'a>(
    o: &'a Map<String, Json>,
    k: &str,
) -> impl Iterator<Item = &'a Map<String, Json>> + use<'a> {
    o.get(k)
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .take(SCAN)
        .filter_map(Json::as_object)
}

/// An item bound to one signal, with its label; `None` when it names none of this build's.
fn bound_item(io: &Map<String, Json>, cx: &mut Ctx) -> Option<Map<String, Json>> {
    let Some(Bound::Known { id, identity }) = binding(io.get("signal")) else {
        return None;
    };
    cx.reads_bound(id, identity);
    let mut m = Map::new();
    m.insert("signal".into(), json!(id));
    text_field(io, "label", 24, &mut m);
    Some(m)
}

/// A second signal of an element (a peak, a goal, a time).
fn second(o: &Map<String, Json>, k: &str, cx: &mut Ctx, out: &mut Map<String, Json>) {
    if let Some(Bound::Known { id, identity }) = binding(o.get(k)) {
        cx.reads_bound(id, identity);
        out.insert(k.into(), json!(id));
    }
}

/// Limits on a scale: numbers with a tone.
fn marks(o: &Map<String, Json>, k: &str, cx: &mut Ctx) -> Option<Json> {
    let mut out = Vec::new();
    for m in objects(o, k) {
        if out.len() >= MAX_MARKS || !cx.scan() {
            break;
        }
        let Some(at) = num_in(m, "at", -1e9, 1e9, false) else {
            continue;
        };
        let mut j = Map::new();
        j.insert("at".into(), at);
        if let Some(t) = pick(m, "tone", &TONES) {
            j.insert("tone".into(), t);
        }
        out.push(Json::Object(j));
    }
    (!out.is_empty()).then_some(Json::Array(out))
}

/// Items with a `when` rule: read by `read`, their rules' signals noted only for those kept.
fn ruled(
    o: &Map<String, Json>,
    k: &str,
    max: usize,
    cx: &mut Ctx,
    read: impl Fn(&Map<String, Json>, Json) -> Option<Map<String, Json>>,
) -> Vec<Json> {
    let mut out = Vec::new();
    for io in objects(o, k) {
        if out.len() >= max || !cx.scan() {
            break;
        }
        let Some(when) = io.get("when").and_then(|w| rules::validate(w).ok()) else {
            continue;
        };
        if let Some(m) = read(io, rules::to_json(&when)) {
            cx.rule_reads(&when);
            out.push(Json::Object(m));
        }
    }
    out
}

/// A name and a state as one message, within a banner's length.
fn clip(s: &str) -> String {
    s.chars().take(BANNER_CHARS).collect()
}

fn placeholder(at: [i64; 4], wanted: &str) -> Json {
    json!({ "at": at, "kind": "placeholder", "wanted": wanted })
}

/// The kinds with a text size, and the sizes (panel.ts `SIZED_KINDS`, `SIZES`).
const SIZED: [&str; 27] = [
    "readout",
    "text",
    "bar",
    "gauge",
    "tape",
    "compass",
    "lamp",
    "lamps",
    "shield",
    "timer",
    "list",
    "levels",
    "dial",
    "steps",
    "progress",
    "chart",
    "banner",
    "clock",
    "ship",
    "guns",
    "nav_strip",
    "nav_radar",
    "timers",
    "daylight",
    "body",
    "jump_view",
    "qt_floor",
];

/// The instruments' and controls' caps (panel.ts `MAX_*`).
/// Guns with signals of their own (guns.ts `GUN_SLOTS`).
const GUN_SLOTS: usize = 8;
/// Shield faces with signals of their own (shieldRecharge.ts `FACE_SLOTS`).
const FACE_SLOTS: usize = starorg_telemetry::shields::FACE_SLOTS;
/// What the body figure reads (body.ts `BODY_SIGNALS`): the injuries Game.log reported.
const BODY_SIGNALS: [&str; 2] = ["game.log.injuries", "game.log.injuries.count"];
/// What a hit's flash reads beside its level (hitPart.ts `HIT_SIGNALS`).
const HIT_SIGNALS: [&str; 3] = ["ship.class", "game.mode", "game.link"];
/// What the jump view reads (jumpView.ts `JUMP_SIGNALS`): the drive's state and figures.
const JUMP_SIGNALS: [&str; 7] = [
    "ship.quantum.state",
    "ship.quantum.spool",
    "ship.quantum.calibration",
    "ship.quantum.eta",
    "ship.quantum.distance",
    "ship.quantum.progress",
    "ship.quantum.destination_kind",
];
/// What the climb height reads of the bus (qtFloorPart.ts `QT_FLOOR_SIGNALS`). The floor itself is
/// this PC's own (`pc.qt.*`) and never served: elsewhere the part reads "Not shown here".
const QT_FLOOR_SIGNALS: [&str; 8] = [
    "ship.altitude",
    "ship.vehicle_type",
    "control.master_mode",
    "control.operator_mode",
    "ship.quantum.state",
    "ship.quantum.spool",
    "ship.fuel.hydrogen",
    "ship.fuel.quantum",
];
/// The jump view's portal shapes (jumpView.ts `JUMP_STYLES`): the look's, a plain ring, a maker's.
const JUMP_STYLES: [&str; 19] = [
    "auto",
    "ring",
    "aegis",
    "anvil",
    "drake",
    "esperia",
    "gatac",
    "kruger",
    "mirai",
    "origin",
    "rsi",
    "misc",
    "aopoa",
    "argo",
    "banu",
    "consolidated",
    "crusader",
    "greycat",
    "greys",
];
const MAX_LEVELS: usize = 6;
const MAX_MARKS: usize = 4;
const MAX_STEPS: usize = 8;
const MAX_LINES: usize = 3;
const MAX_BANNERS: usize = 6;
const MAX_SHIP_MARKS: usize = 6;
const MAX_STATES: usize = 8;
const BANNER_CHARS: usize = 40;
const SESSION_SIGNAL: &str = "mission.session.play_time";
const SIZES: [&str; 3] = ["m", "l", "xl"];
/// The parts that show a relay's teammates (docs/plans/specs/relay-party-fleet.md): other
/// people's data. A paired device never gets them, a stream overlay only with its source's
/// Teammates switch on ([`project_panel_with`]).
pub const TEAM_KINDS: [&str; 5] = ["party", "squad", "fleet", "target", "help"];

/// How much of a teammate a part shows, and its rows at most (panel.ts `TEAM_SIZES`,
/// `MAX_TEAM_ROWS`).
const TEAM_SIZES: [&str; 3] = ["full", "compact", "strip"];
const MAX_TEAM_ROWS: f64 = 12.0;

/// A teammates' part, only for a source that shows them.
fn team_part(
    kind: &str,
    o: &Map<String, Json>,
    mut out: Map<String, Json>,
    cx: &mut Ctx,
) -> Option<Json> {
    if !cx.teammates {
        return None;
    }
    if let Some(s) = o.get("show") {
        let r = rules::validate(s).ok()?;
        cx.rule_reads(&r);
        out.insert("show".into(), rules::to_json(&r));
    }
    out.insert("kind".into(), json!(kind));
    if matches!(kind, "party" | "fleet")
        && let Some(v) = pick(o, "size", &TEAM_SIZES)
    {
        out.insert("size".into(), v);
    }
    if !matches!(kind, "target" | "squad")
        && let Some(v) = num_in(o, "max", 1.0, MAX_TEAM_ROWS, true)
    {
        out.insert("max".into(), v);
    }
    flag(o, "hide_empty", &mut out);
    // "Leave me out of the list": the party's own row only.
    // "Leave me out of the list" and the squad options (docs/plans/specs/relay-squads.md): the
    // party's own. A stream gets no squads (overlay/panels.rs `stream_team`): there it draws flat.
    if kind == "party" {
        for k in ["hide_me", "squads", "my_squad_first", "my_squad_only"] {
            flag(o, k, &mut out);
        }
    }
    text_field(o, "label", 24, &mut out);
    cx.team = true;
    Some(Json::Object(out))
}

fn element(o: &Map<String, Json>, at: [i64; 4], depth: usize, cx: &mut Ctx) -> Option<Json> {
    let kind = o.get("kind").and_then(Json::as_str).unwrap_or("");
    let mut out = Map::new();
    out.insert("at".into(), json!(at));
    if TEAM_KINDS.contains(&kind) {
        return team_part(kind, o, out, cx);
    }
    let known = [
        "readout",
        "text",
        "bar",
        "gauge",
        "tape",
        "compass",
        "lamp",
        "lamps",
        "shield",
        "spark",
        "timer",
        "list",
        "button",
        "stack",
        "frame",
        "levels",
        "dial",
        "steps",
        "progress",
        "chart",
        "banner",
        "clock",
        "ship",
        "toggle",
        "selector",
        "stepper",
        "page",
        "guns",
        "sounds",
        "app_switch",
        "map",
        "wheel",
        "nav_strip",
        "nav_radar",
        "timers",
        "daylight",
        "body",
        "jump_view",
        "qt_floor",
        "emotes",
        "logbook",
        "pages",
        "wheel_menu",
    ];
    if !known.contains(&kind) {
        // The wanted name as the TS side reads it (a short lower-case word), else "?".
        let wanted = if kind.len() <= 32
            && kind.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && kind
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            kind
        } else {
            "?"
        };
        return Some(placeholder(at, wanted));
    }
    if let Some(s) = o.get("show") {
        let r = rules::validate(s).ok()?;
        cx.rule_reads(&r);
        out.insert("show".into(), rules::to_json(&r));
    }
    if SIZED.contains(&kind)
        && let Some(v) = pick(o, "size", &SIZES)
    {
        out.insert("size".into(), v);
    }
    match kind {
        "button" if o.get("states").is_some() => {
            // Its states as words that come and go: rules and labels, never an action.
            let name = o.get("label").and_then(|v| clean_text(v, 24));
            let items = ruled(o, "states", MAX_STATES, cx, |s, when| {
                let label = clean_text(s.get("label")?, 24)?;
                let text = match &name {
                    Some(n) => clip(&format!("{n}: {label}")),
                    None => label,
                };
                let mut m = Map::new();
                m.insert("when".into(), when);
                m.insert("text".into(), json!(text));
                // Not a warning unless it says so.
                m.insert(
                    "tone".into(),
                    pick(s, "tone", &TONES).unwrap_or_else(|| json!("dim")),
                );
                Some(m)
            });
            if items.is_empty() {
                out.insert("kind".into(), json!("text"));
                out.insert(
                    "text".into(),
                    json!(name.unwrap_or_else(|| "Button".into())),
                );
                out.insert("role".into(), json!("label"));
                return Some(Json::Object(out));
            }
            out.insert("kind".into(), json!("banner"));
            out.insert("items".into(), Json::Array(items));
            if let Some(n) = name {
                out.insert("calm".into(), json!(n));
            }
        }
        "toggle" => {
            let when = rules::validate(o.get("when")?).ok()?;
            cx.rule_reads(&when);
            let name = o
                .get("label")
                .and_then(|v| clean_text(v, 24))
                .unwrap_or_else(|| "Switch".into());
            out.insert("kind".into(), json!("banner"));
            out.insert(
                "items".into(),
                json!([{ "when": rules::to_json(&when), "text": clip(&format!("{name}: on")), "tone": "dim" }]),
            );
            out.insert("calm".into(), json!(clip(&format!("{name}: off"))));
        }
        "selector" | "wheel" => {
            // The choices (a wheel's slices) as phases, the one in force lit.
            let steps = ruled(o, "items", MAX_STATES, cx, |s, when| {
                let mut m = Map::new();
                m.insert("label".into(), json!(clean_text(s.get("label")?, 24)?));
                m.insert("when".into(), when);
                Some(m)
            });
            if steps.len() < 2 {
                out.insert("kind".into(), json!("text"));
                let l = o.get("label").and_then(|v| clean_text(v, 24));
                out.insert("text".into(), json!(l.unwrap_or_else(|| "Choice".into())));
                out.insert("role".into(), json!("label"));
                return Some(Json::Object(out));
            }
            out.insert("kind".into(), json!("steps"));
            out.insert("steps".into(), Json::Array(steps));
            text_field(o, "label", 24, &mut out);
        }
        "stepper" => {
            let label = o.get("label").and_then(|v| clean_text(v, 24));
            match binding(o.get("signal")) {
                Some(Bound::Known { id, identity }) => {
                    cx.reads_bound(id, identity);
                    out.insert("kind".into(), json!("readout"));
                    out.insert("signal".into(), json!(id));
                    text_field(o, "unit", 12, &mut out);
                    if let Some(v) = pick(o, "format", &FORMATS) {
                        out.insert("format".into(), v);
                    }
                    if let Some(l) = label {
                        out.insert("label".into(), json!(l));
                    }
                }
                _ => {
                    out.insert("kind".into(), json!("text"));
                    out.insert(
                        "text".into(),
                        json!(label.unwrap_or_else(|| "Value".into())),
                    );
                    out.insert("role".into(), json!("label"));
                }
            }
        }
        // Where the player is, over the game only ([`PanelPrivacy::position`]). Its signals are
        // identity class: [`served_ids`] and the design's `may_serve` let them pass only there.
        "nav_strip" | "nav_radar" | "daylight" if cx.position => {
            out.insert("kind".into(), json!(kind));
            if kind == "nav_strip" {
                flag(o, "plain", &mut out);
            }
            let ids = match kind {
                "nav_strip" => NAV_STRIP_SIGNALS.to_vec(),
                "daylight" => DAYLIGHT_SIGNALS.to_vec(),
                _ => nav_radar_signals(),
            };
            for id in ids {
                if let Some(id) = SignalId::of(id) {
                    cx.reads(id.as_str());
                }
            }
        }
        // Its slices press or turn pages, in rings nobody can open there.
        "wheel_menu" => return None,
        // Pages are the window's: an overlay shows one panel. The alert sounds are the app's.
        // Where the contract is never reaches a stream, nor does a key that hints at it; nor does
        // where the player is, or a part made to show it.
        // So are the keys of the emotes: nothing presses there and none has a state to show.
        "page" | "pages" | "sounds" | "emotes" | "map" | "nav_strip" | "nav_radar" | "daylight" => {
            return None;
        }
        // What the app does is the player's own business, and nothing presses there.
        "app_switch" => return None,
        // Contracts and history stay in the windows of the PC.
        "logbook" => return None,
        "levels" => {
            let mut items = Vec::new();
            for io in objects(o, "items") {
                if items.len() >= MAX_LEVELS || !cx.scan() {
                    break;
                }
                let Some(mut m) = bound_item(io, cx) else {
                    continue;
                };
                if let Some(t) = tones(io, cx) {
                    m.insert("tones".into(), t);
                }
                items.push(Json::Object(m));
            }
            if items.is_empty() {
                return None;
            }
            out.insert("kind".into(), json!("levels"));
            out.insert("items".into(), Json::Array(items));
            if let Some(v) = pick(o, "style", &["nested", "row", "columns"]) {
                out.insert("style".into(), v);
            }
            hit(o, cx, &mut out);
        }
        "steps" => {
            let steps = ruled(o, "steps", MAX_STEPS, cx, |s, when| {
                let mut m = Map::new();
                m.insert("label".into(), json!(clean_text(s.get("label")?, 24)?));
                m.insert("when".into(), when);
                if let Some(t) = pick(s, "tone", &TONES) {
                    m.insert("tone".into(), t);
                }
                Some(m)
            });
            if steps.len() < 2 {
                return None;
            }
            out.insert("kind".into(), json!("steps"));
            out.insert("steps".into(), Json::Array(steps));
            text_field(o, "label", 24, &mut out);
            flag(o, "trail", &mut out);
        }
        "chart" => {
            let mut items = Vec::new();
            for io in objects(o, "items") {
                if items.len() >= MAX_LINES || !cx.scan() {
                    break;
                }
                if let Some(m) = bound_item(io, cx) {
                    items.push(Json::Object(m));
                }
            }
            if items.is_empty() {
                return None;
            }
            out.insert("kind".into(), json!("chart"));
            out.insert("items".into(), Json::Array(items));
            if let Some(v) = num_in(o, "window_s", 30.0, 3600.0, true) {
                out.insert("window_s".into(), v);
            }
            flag(o, "area", &mut out);
            if let Some(m) = marks(o, "limits", cx) {
                out.insert("limits".into(), m);
            }
        }
        "banner" => {
            let items = ruled(o, "items", MAX_BANNERS, cx, |s, when| {
                let mut m = Map::new();
                m.insert("when".into(), when);
                m.insert(
                    "text".into(),
                    json!(clean_text(s.get("text")?, BANNER_CHARS)?),
                );
                text_field(s, "note", BANNER_CHARS, &mut m);
                if let Some(t) = pick(s, "tone", &TONES) {
                    m.insert("tone".into(), t);
                }
                Some(m)
            });
            if items.is_empty() {
                return None;
            }
            out.insert("kind".into(), json!("banner"));
            out.insert("items".into(), Json::Array(items));
            text_field(o, "calm", BANNER_CHARS, &mut out);
        }
        "clock" => {
            out.insert("kind".into(), json!("clock"));
            if let Some(z) = pick(o, "zone", &["local", "utc", "session"]) {
                if z == "session"
                    && let Some(id) = SignalId::of(SESSION_SIGNAL)
                {
                    cx.reads(id.as_str());
                }
                out.insert("zone".into(), z);
            }
            flag(o, "seconds", &mut out);
            text_field(o, "label", 24, &mut out);
        }
        "button" => {
            // A state lamp: the state signal and the label; never the action.
            out.insert("kind".into(), json!("lamp"));
            let label = o.get("label").and_then(|v| clean_text(v, 24));
            let Some(Bound::Known { id, identity }) = binding(o.get("state")) else {
                // No state to show: the label alone, as words.
                out.insert("kind".into(), json!("text"));
                out.insert(
                    "text".into(),
                    json!(label.unwrap_or_else(|| "Button".into())),
                );
                out.insert("role".into(), json!("label"));
                return Some(Json::Object(out));
            };
            cx.reads_bound(id, identity);
            out.insert("signal".into(), json!(id));
            if let Some(l) = label {
                out.insert("label".into(), json!(l));
            }
        }
        // Its source is fixed (guns.ts): the file only says how many rows.
        // The hangar and zone timers: plain, worked out with Live telemetry off (timersPart.ts).
        "timers" => {
            out.insert("kind".into(), json!("timers"));
            if let Some(v) = num_in(o, "rows", 1.0, (TIMER_SLOTS + 1) as f64, true) {
                out.insert("rows".into(), v);
            }
            flag(o, "started", &mut out);
            for id in timers_signals() {
                cx.reads(id);
            }
        }
        "guns" => {
            out.insert("kind".into(), json!("guns"));
            if let Some(v) = num_in(o, "rows", 1.0, GUN_SLOTS as f64, true) {
                out.insert("rows".into(), v);
            }
            let slots = (1..=GUN_SLOTS)
                .flat_map(|n| [format!("ship.gun{n}.name"), format!("ship.gun{n}.state")]);
            for id in slots.chain(["ship.guns.total".to_owned()]) {
                if let Some(id) = SignalId::of(&id) {
                    cx.reads(id.as_str());
                }
            }
        }
        // The body figure: its source is fixed (body.ts `BODY_SIGNALS`), the file says nothing more.
        "body" => {
            out.insert("kind".into(), json!("body"));
            for id in BODY_SIGNALS {
                if let Some(id) = SignalId::of(id) {
                    cx.reads(id.as_str());
                }
            }
        }
        // The jump view: its source is fixed (jumpView.ts `JUMP_SIGNALS`); the file names the portal at most.
        "jump_view" => {
            out.insert("kind".into(), json!("jump_view"));
            if let Some(v) = pick(o, "style", &JUMP_STYLES) {
                out.insert("style".into(), v);
            }
            for id in JUMP_SIGNALS {
                if let Some(id) = SignalId::of(id) {
                    cx.reads(id.as_str());
                }
            }
        }
        // The climb height to quantum travel: a fixed source (qtFloorPart.ts), nothing of its own.
        "qt_floor" => {
            out.insert("kind".into(), json!("qt_floor"));
            for id in QT_FLOOR_SIGNALS {
                if let Some(id) = SignalId::of(id) {
                    cx.reads(id.as_str());
                }
            }
        }
        "text" => {
            out.insert("kind".into(), json!("text"));
            let t = o.get("text").and_then(|v| clean_text(v, 120))?;
            out.insert("text".into(), json!(t));
            for (k, l) in [("role", &ROLES[..]), ("align", &ALIGNS[..])] {
                if let Some(v) = pick(o, k, l) {
                    out.insert(k.into(), v);
                }
            }
        }
        "frame" => {
            out.insert("kind".into(), json!("frame"));
            if let Some(v) = pick(o, "edge", &EDGES) {
                out.insert("edge".into(), v);
            }
        }
        "lamps" => {
            out.insert("kind".into(), json!("lamps"));
            let mut items = Vec::new();
            for it in o
                .get("items")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .take(SCAN)
            {
                if items.len() >= MAX_LAMPS || !cx.scan() {
                    break;
                }
                let Some(io) = it.as_object() else { continue };
                let Some(Bound::Known { id, identity }) = binding(io.get("signal")) else {
                    continue;
                };
                cx.reads_bound(id, identity);
                let mut m = Map::new();
                m.insert("signal".into(), json!(id));
                text_field(io, "label", 24, &mut m);
                if let Some(mp) = map(io, cx) {
                    m.insert("map".into(), mp);
                }
                items.push(Json::Object(m));
            }
            if items.is_empty() {
                return None;
            }
            out.insert("items".into(), Json::Array(items));
            if let Some(c) = num_in(o, "columns", 1.0, 8.0, true) {
                out.insert("columns".into(), c);
            }
        }
        "stack" => {
            if depth >= MAX_DEPTH {
                return None;
            }
            out.insert("kind".into(), json!("stack"));
            let mut cases = Vec::new();
            for c in o
                .get("cases")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .take(SCAN)
            {
                if cases.len() >= MAX_CASES || !cx.scan() {
                    break;
                }
                let Some(co) = c.as_object() else { continue };
                let Some(when) = co.get("when").and_then(|w| rules::validate(w).ok()) else {
                    continue;
                };
                cx.rule_reads(&when);
                let els = list(co.get("elements"), at, depth + 1, cx);
                cases.push(json!({ "when": rules::to_json(&when), "elements": els }));
            }
            if cases.is_empty() {
                return None;
            }
            out.insert("cases".into(), Json::Array(cases));
            if o.contains_key("else") {
                out.insert(
                    "else".into(),
                    Json::Array(list(o.get("else"), at, depth + 1, cx)),
                );
            }
        }
        _ => {
            // The kinds bound to one signal.
            out.insert("kind".into(), json!(kind));
            let (id, identity) = match binding(o.get("signal"))? {
                Bound::Known { id, identity } => (id, identity),
                // Its place, which the page says needs a newer version.
                Bound::Unknown => return Some(placeholder(at, kind)),
            };
            cx.reads_bound(id, identity);
            out.insert("signal".into(), json!(id));
            match kind {
                "readout" => {
                    if let Some(v) = pick(o, "format", &FORMATS) {
                        out.insert("format".into(), v);
                    }
                    text_field(o, "unit", 12, &mut out);
                    text_field(o, "label", 24, &mut out);
                    if let Some(v) = pick(o, "align", &ALIGNS) {
                        out.insert("align".into(), v);
                    }
                    if let Some(m) = map(o, cx) {
                        out.insert("map".into(), m);
                    }
                    if let Some(t) = tones(o, cx) {
                        out.insert("tones".into(), t);
                    }
                }
                "bar" | "gauge" => {
                    text_field(o, "label", 24, &mut out);
                    flag(o, "bipolar", &mut out);
                    hit(o, cx, &mut out);
                    if let Some(t) = tones(o, cx) {
                        out.insert("tones".into(), t);
                    }
                    if kind == "bar" {
                        if let Some(v) = pick(o, "dir", &DIRS) {
                            out.insert("dir".into(), v);
                        }
                    } else if let Some(s) = o
                        .get("sweep")
                        .and_then(Json::as_i64)
                        .filter(|s| [180, 240, 270].contains(s))
                    {
                        out.insert("sweep".into(), json!(s));
                    }
                }
                "tape" => {
                    if let Some(v) = num_in(o, "step", 0.1, 10_000.0, false) {
                        out.insert("step".into(), v);
                    }
                    if let Some(v) = num_in(o, "span", 1.0, 100_000.0, false) {
                        out.insert("span".into(), v);
                    }
                }
                "lamp" => {
                    text_field(o, "label", 24, &mut out);
                    if let Some(m) = map(o, cx) {
                        out.insert("map".into(), m);
                    }
                }
                "dial" => {
                    text_field(o, "label", 24, &mut out);
                    text_field(o, "unit", 12, &mut out);
                    if let Some(v) = pick(o, "format", &FORMATS) {
                        out.insert("format".into(), v);
                    }
                    let (lo, hi) = (
                        num_in(o, "min", -1e9, 1e9, false),
                        num_in(o, "max", -1e9, 1e9, false),
                    );
                    // Ends the wrong way round are none.
                    let ok = match (
                        lo.as_ref().and_then(Json::as_f64),
                        hi.as_ref().and_then(Json::as_f64),
                    ) {
                        (Some(a), Some(b)) => a < b,
                        _ => true,
                    };
                    for (k, v) in [("min", lo), ("max", hi)] {
                        if let Some(v) = v.filter(|_| ok) {
                            out.insert(k.into(), v);
                        }
                    }
                    if let Some(t) = tones(o, cx) {
                        out.insert("tones".into(), t);
                    }
                    if let Some(m) = marks(o, "marks", cx) {
                        out.insert("marks".into(), m);
                    }
                    second(o, "peak", cx, &mut out);
                }
                "progress" => {
                    text_field(o, "label", 24, &mut out);
                    text_field(o, "done_text", 24, &mut out);
                    if let Some(v) = num_in(o, "goal", 0.0, 1e9, false)
                        .filter(|v| v.as_f64().is_some_and(|x| x > 0.0))
                    {
                        out.insert("goal".into(), v);
                    }
                    second(o, "goal_signal", cx, &mut out);
                    second(o, "time", cx, &mut out);
                    if let Some(v) = pick(o, "style", &["ring", "bar"]) {
                        out.insert("style".into(), v);
                    }
                    if let Some(t) = tones(o, cx) {
                        out.insert("tones".into(), t);
                    }
                }
                "ship" => {
                    second(o, "hull", cx, &mut out);
                    let mut items = Vec::new();
                    for io in objects(o, "marks") {
                        if items.len() >= MAX_SHIP_MARKS || !cx.scan() {
                            break;
                        }
                        if let Some(m) = bound_item(io, cx) {
                            items.push(Json::Object(m));
                        }
                    }
                    if !items.is_empty() {
                        out.insert("marks".into(), Json::Array(items));
                    }
                }
                "shield" => {
                    if let Some(Json::Bool(b)) = o.get("total") {
                        out.insert("total".into(), json!(b));
                    }
                    // When the faces recharge: shown unless the file says no (shieldRecharge.ts).
                    let recharge = o.get("recharge").and_then(Json::as_bool);
                    if let Some(b) = recharge {
                        out.insert("recharge".into(), json!(b));
                    }
                    if recharge != Some(false)
                        && out.get("signal").and_then(Json::as_str) == Some("ship.shield.faces")
                    {
                        for n in 1..=FACE_SLOTS {
                            for part in ["recharge", "recharge_in"] {
                                if let Some(id) = SignalId::of(&format!("ship.face{n}.{part}")) {
                                    cx.reads(id.as_str());
                                }
                            }
                        }
                    }
                }
                "spark" => {
                    if let Some(v) = num_in(o, "window_s", 10.0, 3600.0, true) {
                        out.insert("window_s".into(), v);
                    }
                }
                "timer" => {
                    text_field(o, "label", 24, &mut out);
                    text_field(o, "done_text", 24, &mut out);
                }
                "list" => {
                    if let Some(v) = num_in(o, "rows", 1.0, 12.0, true) {
                        out.insert("rows".into(), v);
                    }
                }
                _ => {}
            }
        }
    }
    Some(Json::Object(out))
}

fn list(v: Option<&Json>, within: [i64; 4], depth: usize, cx: &mut Ctx) -> Vec<Json> {
    let mut out: Vec<Json> = Vec::new();
    let mut places: Vec<[i64; 4]> = Vec::new();
    for e in v.and_then(Json::as_array).into_iter().flatten().take(SCAN) {
        if cx.count >= MAX_ELEMENTS || !cx.scan() {
            break;
        }
        let Some(o) = e.as_object() else { continue };
        let Some(at) = rect(o.get("at"), within) else {
            continue;
        };
        if places.iter().any(|q| overlaps(*q, at)) {
            continue;
        }
        let mark = cx.mark();
        cx.count += 1;
        let Some(p) = element(o, at, depth, cx) else {
            cx.undo(mark);
            continue;
        };
        places.push(at);
        out.push(p);
    }
    out
}

/// A panel projected for an overlay page, and the (non-identity) signals it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Projected {
    pub panel: Json,
    pub signals: BTreeSet<String>,
    /// It has a teammates' part (never without `teammates`).
    pub team: bool,
}

/// The stored panel projected by allowlist, without the teammates' parts; `None` when it is not a
/// version 1 panel.
pub fn project_panel(v: &Json) -> Option<Projected> {
    project_panel_with(v, false)
}

/// [`project_panel`], with the teammates' parts when `teammates` says so.
pub fn project_panel_with(v: &Json, teammates: bool) -> Option<Projected> {
    project_panel_for(
        v,
        PanelPrivacy {
            teammates,
            ..PanelPrivacy::default()
        },
    )
}

/// [`project_panel`] for a source with these switches: the teammates' parts with `teammates`, the
/// Navigation parts with `position`. CrimeStat is the served values' business.
pub fn project_panel_for(v: &Json, privacy: PanelPrivacy) -> Option<Projected> {
    let teammates = privacy.teammates;
    let o = v.as_object()?;
    if o.get("format").and_then(Json::as_str) != Some("starorg-codex-panel")
        || o.get("version").and_then(Json::as_u64) != Some(1)
    {
        return None;
    }
    let mut cx = Ctx {
        count: 0,
        signals: BTreeSet::new(),
        added: Vec::new(),
        budget: SCAN_BUDGET,
        teammates,
        team: false,
        position: privacy.position,
        server: privacy.server,
    };
    let grid = [0, 0, GRID, GRID];
    let mut out = Map::new();
    out.insert("format".into(), json!("starorg-codex-panel"));
    out.insert("version".into(), json!(1));
    out.insert(
        "name".into(),
        json!(
            o.get("name")
                .and_then(|v| clean_text(v, 40))
                .unwrap_or_else(|| "Panel".into())
        ),
    );
    text_field(o, "title", 40, &mut out);
    // The size the page draws at comes from the source; the panel's own size is kept for its ratio.
    let size = o
        .get("size")
        .and_then(|s| s.get("default"))
        .and_then(Json::as_array)
        .filter(|a| a.len() == 2)
        .and_then(|a| {
            let w = a[0].as_u64().filter(|w| (1..=24).contains(w))?;
            let h = a[1].as_u64().filter(|h| (1..=24).contains(h))?;
            Some(json!({"default": [w, h], "min": [w, h], "max": [w, h]}))
        });
    out.insert(
        "size".into(),
        size.unwrap_or_else(|| json!({"default": [8, 6], "min": [8, 6], "max": [8, 6]})),
    );
    if let Some(n) = o.get("needs").and_then(Json::as_object) {
        let wanted: BTreeSet<&str> = n
            .get("context")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .take(SCAN)
            .filter_map(Json::as_str)
            .collect();
        let ctx: Vec<Json> = CONTEXTS
            .into_iter()
            .filter(|c| wanted.contains(c))
            .map(|c| json!(c))
            .collect();
        let seats: BTreeSet<&str> = n
            .get("seat")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .take(SCAN)
            .filter_map(Json::as_str)
            .collect();
        let seat: Vec<Json> = SEATS
            .into_iter()
            .filter(|s| seats.contains(s))
            .map(|s| json!(s))
            .collect();
        if !ctx.is_empty() {
            let mut m = Map::new();
            m.insert("context".into(), Json::Array(ctx));
            if !seat.is_empty() {
                m.insert("seat".into(), Json::Array(seat));
            }
            text_field(n, "empty", 40, &mut m);
            out.insert("needs".into(), Json::Object(m));
        }
    }
    out.insert(
        "elements".into(),
        Json::Array(list(o.get("elements"), grid, 1, &mut cx)),
    );
    if let Some(sh) = o.get("shapes").and_then(Json::as_object) {
        let mut m = Map::new();
        for s in SHAPES {
            if let Some(els) = sh.get(s).and_then(|x| x.get("elements")) {
                cx.count = 0;
                m.insert(
                    s.into(),
                    json!({ "elements": list(Some(els), grid, 1, &mut cx) }),
                );
            }
        }
        if !m.is_empty() {
            out.insert("shapes".into(), Json::Object(m));
        }
    }
    Some(Projected {
        panel: Json::Object(out),
        signals: cx.signals,
        team: cx.team,
    })
}

/// A user look for an overlay page: its groups' named tokens as short primitives only (the page
/// rebuilds it with `parseLook` and checks every token there).
pub fn project_look(v: &Json) -> Option<Json> {
    let o = v.as_object()?;
    if o.get("format").and_then(Json::as_str) != Some("starorg-codex-look")
        || o.get("version").and_then(Json::as_u64) != Some(1)
    {
        return None;
    }
    let mut out = Map::new();
    out.insert("format".into(), json!("starorg-codex-look"));
    out.insert("version".into(), json!(1));
    out.insert(
        "name".into(),
        json!(
            o.get("name")
                .and_then(|v| clean_text(v, 40))
                .unwrap_or_else(|| "Look".into())
        ),
    );
    let token = |v: &Json| -> Option<Json> {
        match v {
            Json::Bool(_) => Some(v.clone()),
            Json::Number(n) => n
                .as_f64()
                .filter(|f| f.is_finite() && f.abs() <= 1000.0)
                .map(|f| json!(f)),
            Json::String(s)
                if s.len() <= 24
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '#' || c == '_') =>
            {
                Some(v.clone())
            }
            _ => None,
        }
    };
    for g in [
        "colour", "shape", "type", "effects", "frame", "variants", "palette",
    ] {
        let Some(go) = o.get(g).and_then(Json::as_object) else {
            continue;
        };
        let mut m = Map::new();
        for (k, v) in go.iter().take(32) {
            if k.len() > 24 || !k.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                continue;
            }
            if k == "rail_colors" || k == "accents" {
                let cols: Vec<Json> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(6)
                    .filter_map(|c| token(c).filter(|c| c.is_string()))
                    .collect();
                m.insert(k.clone(), Json::Array(cols));
            } else if let Some(t) = token(v) {
                m.insert(k.clone(), t);
            }
        }
        out.insert(g.into(), Json::Object(m));
    }
    if let Some(f) = o
        .get("floor")
        .and_then(Json::as_str)
        .filter(|f| *f == "on" || *f == "off")
    {
        out.insert("floor".into(), json!(f));
    }
    Some(Json::Object(out))
}

/// A source's privacy switches (each off by default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanelPrivacy {
    pub crime_stat: bool,
    /// The team parts and the relay's teammates in them.
    pub teammates: bool,
    /// The Navigation parts are drawn, and `nav.*` passes where the answer holds it. Only the
    /// game overlay, the player's own screen, sets it; that answer holds `nav.*` only with
    /// Navigation's "Show my position over the game" on. No stream, LAN screen or relay has it.
    pub position: bool,
    /// The server the player is on ([`SERVER_IDS`]) passes where the answer holds it. As
    /// `position`: only the game overlay sets it, and only its answer holds it.
    pub server: bool,
}

/// The figures of `nav.*` that move on by themselves between two readings of the position, shown
/// with "≈" while `nav.quality` says so (`values.ts` `ESTIMATED`).
fn estimated(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("nav.") else {
        return false;
    };
    if let Some(near) = rest.strip_prefix("near") {
        let mut c = near.chars();
        return c.next().is_some_and(|d| d.is_ascii_digit())
            && matches!(c.as_str(), ".distance" | ".bearing");
    }
    matches!(
        rest,
        "distance" | "bearing" | "turn" | "eta" | "altitude_diff"
    )
}

/// What the heading strip reads (`nav.ts` `STRIP_SIGNALS`).
pub const NAV_STRIP_SIGNALS: [&str; 10] = [
    "nav.step",
    "nav.quality",
    "nav.dest",
    "nav.dest.body",
    "nav.distance",
    "nav.bearing",
    "nav.turn",
    "nav.eta",
    "nav.altitude_diff",
    "nav.heading",
];

/// What the light part reads (`daylightPart.ts` `DAYLIGHT_SIGNALS`).
pub const DAYLIGHT_SIGNALS: [&str; 7] = [
    "nav.step",
    "nav.dest",
    "nav.dest.body",
    "nav.sun",
    "nav.sun.rise",
    "nav.sun.set",
    "nav.sun.day",
];

/// Timers with signals of their own after the hangars (`timersPart.ts` `TIMER_SLOTS`).
const TIMER_SLOTS: usize = crate::timers::signals::NEXT_SLOTS;

/// What the Timers part reads (`timersPart.ts` `TIMERS_SIGNALS`).
pub fn timers_signals() -> Vec<&'static str> {
    let mut out = vec!["timers.hangar", "timers.hangar.at", "timers.count"];
    out.extend(
        SignalId::all()
            .map(SignalId::as_str)
            .filter(|id| id.starts_with("timers.next")),
    );
    out
}

/// What the planet radar reads (`nav.ts` `RADAR_SIGNALS`).
pub fn nav_radar_signals() -> Vec<&'static str> {
    let mut out = vec![
        "nav.step",
        "nav.quality",
        "nav.dest",
        "nav.dest.body",
        "nav.distance",
        "nav.bearing",
        "nav.heading",
    ];
    out.extend(
        SignalId::all()
            .map(SignalId::as_str)
            .filter(|id| id.starts_with("nav.near")),
    );
    out
}

/// A signal a source with these switches may carry: never identity class, but `nav.*` with
/// `position`; CrimeStat only with its switch.
pub fn may_serve(id: &str, privacy: PanelPrivacy) -> bool {
    if SERVER_IDS.contains(&id) {
        return privacy.server;
    }
    SignalId::of(id).is_some_and(|i| {
        i.def().class != Class::Identity || (privacy.position && i.as_str().starts_with("nav."))
    }) && (privacy.crime_stat || !CRIME_STAT_SIGNALS.contains(&id))
}

/// The signals a source's stream may carry: the panel's reads (never identity class), minus what
/// the privacy switches keep back, plus `game.link`.
pub fn served_ids(p: &Projected, privacy: PanelPrivacy) -> BTreeSet<String> {
    let mut s: BTreeSet<String> = p
        .signals
        .iter()
        .filter(|id| may_serve(id, privacy))
        .cloned()
        .collect();
    s.insert("game.link".into());
    s
}

/// The values a page gets: only the served ids, from the (already identity-free) answer. With the
/// CrimeStat switch off the alert summaries are worked out without its alerts, so they do not move
/// when one fires.
pub fn served_values(
    values: &BTreeMap<String, Json>,
    ids: &BTreeSet<String>,
    privacy: PanelPrivacy,
) -> BTreeMap<String, Json> {
    let mut out: BTreeMap<String, Json> = ids
        .iter()
        .filter_map(|k| values.get(k).map(|v| (k.clone(), v.clone())))
        .collect();
    if !privacy.crime_stat {
        summarise_alerts(&mut out, values, false);
    }
    out
}

/// Rewrites the alert summaries `out` holds from the alert levels in `values`; one that holds no
/// value (N/A, no data) stays as it is.
fn summarise_alerts(
    out: &mut BTreeMap<String, Json>,
    values: &BTreeMap<String, Json>,
    crime_stat: bool,
) {
    let count = out.get(ALERT_COUNT).is_some_and(Json::is_number);
    let severity = out
        .get(ALERT_SEVERITY)
        .is_some_and(|v| v.get("key").is_some());
    if !count && !severity {
        return;
    }
    let active: Vec<Severity> = values
        .iter()
        .filter(|(k, v)| {
            v["active"] == json!(true) && (crime_stat || !CRIME_STAT_SIGNALS.contains(&k.as_str()))
        })
        .filter_map(|(k, _)| match SignalId::of(k)?.def().kind {
            Kind::AlertLevel { severity } => Some(severity),
            _ => None,
        })
        .collect();
    if count {
        out.insert(ALERT_COUNT.into(), json!(active.len()));
    }
    if severity {
        let key = active.iter().max().map_or("none", |s| s.as_str());
        out.insert(ALERT_SEVERITY.into(), state(key, None));
    }
}

fn state(key: &str, on: Option<bool>) -> Json {
    json!({ "key": key, "on": on, "pending": false, "caution": false })
}

/// Made-up values for every plain signal (the overlay's Sample data), `t` seconds after it was
/// turned on: from the catalogue alone, never from the bus.
pub fn sample_values(t: f64, now_ms: i64) -> BTreeMap<String, Json> {
    let step = (t / 6.0).max(0.0) as usize;
    let wave = |period: f64, lo: f64, hi: f64| lo + (hi - lo) * (0.5 + 0.5 * (t / period).sin());
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let faces = [
        r2(wave(11.0, 0.05, 1.0)),
        r2(wave(13.0, 0.2, 1.0)),
        r2(wave(17.0, 0.1, 1.0)),
        r2(wave(19.0, 0.3, 1.0)),
    ];
    let levels: Vec<SignalId> = SignalId::all()
        .filter(|i| matches!(i.def().kind, Kind::AlertLevel { .. }))
        .collect();
    let mut out = BTreeMap::new();
    for (n, id) in SignalId::all()
        .filter(|i| i.def().class == Class::Plain)
        .enumerate()
    {
        let period = 7.0 + (n % 17) as f64;
        let v = match (id.as_str(), id.def().kind) {
            ("game.link", _) => state("streaming", None),
            // The faces' mean, so the two never contradict each other.
            ("ship.shield", _) => json!(r2(faces.iter().sum::<f64>() / 4.0)),
            // Words the body figure reads (injuries.rs `Summary`), and as many as they name.
            ("game.log.injuries", _) => json!("TORSO T1 · L ARM T3"),
            ("game.log.injuries.count", _) => json!(2),
            (_, Kind::Bool) => json!(true),
            (_, Kind::State { keys }) => {
                let i = (step + n) % keys.len();
                state(keys[i], (keys.len() == 2).then_some(i == 1))
            }
            (_, Kind::Number { unit, min, max, .. }) => {
                let (lo, hi) = match (min, max, unit) {
                    (Some(lo), Some(hi), _) => (lo + (hi - lo) * 0.1, hi),
                    (_, _, Unit::MetersPerSecond) => (80.0, 1180.0),
                    (_, _, Unit::Meters) => (300.0, 9000.0),
                    (_, _, Unit::G) => (0.4, 6.2),
                    _ => (5.0, 60.0),
                };
                let v = wave(period, lo, hi);
                json!(if hi > 10.0 { v.round() } else { r2(v) })
            }
            (_, Kind::Count) => json!(3),
            (_, Kind::Ratios { .. }) => json!(faces),
            // One at a time.
            (_, Kind::AlertLevel { .. }) => {
                json!({ "active": levels[step % levels.len()] == id, "value": null })
            }
            (_, Kind::AlertPulse { .. } | Kind::Pulse) => json!({ "count": step }),
            (_, Kind::TimeMs) => json!(now_ms - (t * 1000.0) as i64 + 25 * 60_000),
            (_, Kind::Text { .. }) => json!("Sample"),
        };
        out.insert(id.as_str().to_owned(), v);
    }
    let levels = out.clone();
    summarise_alerts(&mut out, &levels, true);
    out
}

/// Made-up `nav.*` for a Preview over the game (the twin of `mock-signals.ts` `mockWay`): flying to
/// a made-up place, worked out since the last reading. Only for a source with
/// [`PanelPrivacy::position`], and only while the player shows the position there.
pub fn nav_sample_values(t: f64) -> BTreeMap<String, Json> {
    let left = 9400.0 - (t * 45.0) % 8000.0;
    let turn = (18.0 * (t / 9.0).sin()).round();
    let heading = (t * 3.0).rem_euclid(360.0).round();
    let mut out = BTreeMap::from([
        ("nav.quality".to_owned(), state("estimate", None)),
        ("nav.step".to_owned(), state("fly", None)),
        ("nav.dest".to_owned(), json!("Sample Farmstead")),
        ("nav.dest.body".to_owned(), json!("Sample Moon")),
        ("nav.distance".to_owned(), json!(left.round())),
        (
            "nav.bearing".to_owned(),
            json!((heading + turn).rem_euclid(360.0)),
        ),
        ("nav.turn".to_owned(), json!(turn)),
        ("nav.eta".to_owned(), json!((left / 180.0).round())),
        (
            "nav.altitude_diff".to_owned(),
            json!(-(1500.0 + 800.0 * (t / 11.0).sin()).round()),
        ),
        ("nav.fix_age".to_owned(), json!((t % 180.0).round())),
        ("nav.heading".to_owned(), json!(heading)),
        (
            "nav.speed".to_owned(),
            json!((180.0 + 120.0 * (t / 7.0).sin()).round()),
        ),
    ]);
    let near = [
        ("Sample Outpost", 1400.0, 40.0),
        ("Sample Cave", 2600.0, 155.0),
        ("Sample Guild Hall", 3100.0, 250.0),
    ];
    for (i, (name, d, b)) in near.into_iter().enumerate() {
        out.insert(format!("nav.near{}.name", i + 1), json!(name));
        out.insert(format!("nav.near{}.distance", i + 1), json!(d));
        out.insert(format!("nav.near{}.bearing", i + 1), json!(b));
    }
    // Light at the made-up place: 36 minutes left, a day of 2.48 h (the light part, `daylight`).
    let now = crate::timers::now_ms() - (t * 1000.0) as i64;
    out.insert("nav.sun".to_owned(), state("light", Some(true)));
    out.insert("nav.sun.set".to_owned(), json!(now + 36 * 60_000));
    out.insert("nav.sun.rise".to_owned(), json!(now + 100 * 60_000));
    out.insert("nav.sun.day".to_owned(), json!((2.48f64 * 3600.0).round()));
    out.retain(|k, _| SignalId::of(k).is_some());
    out
}

/// One panel overlay source as saved in the layouts document's `overlays` map.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelSource {
    pub id: String,
    pub name: String,
    /// A user panel id.
    pub panel: String,
    /// A user look id or a built-in look id.
    pub look: String,
    pub w: u32,
    pub h: u32,
    pub privacy: PanelPrivacy,
}

fn id_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The sources saved in `overlays`, by slot; anything else is ignored.
pub fn sources(overlays: &BTreeMap<String, Json>) -> Vec<PanelSource> {
    let mut out = Vec::new();
    for (id, v) in overlays {
        if !is_panel_slot(id) {
            continue;
        }
        let Some(o) = v.as_object() else { continue };
        let Some(panel) = o.get("panel").and_then(Json::as_str).filter(|s| id_ok(s)) else {
            continue;
        };
        let look = o
            .get("look")
            .and_then(Json::as_str)
            .filter(|s| id_ok(s))
            .unwrap_or("hud");
        let dim = |k: &str, lo: u64, hi: u64, d: u32| {
            o.get(k)
                .and_then(Json::as_u64)
                .filter(|n| (lo..=hi).contains(n))
                .map_or(d, |n| n as u32)
        };
        out.push(PanelSource {
            id: id.clone(),
            name: o
                .get("name")
                .and_then(|v| clean_text(v, 40))
                .unwrap_or_else(|| "Panel overlay".into()),
            panel: panel.to_owned(),
            look: look.to_owned(),
            w: dim("w", 120, 3840, 480),
            h: dim("h", 40, 2160, 360),
            privacy: PanelPrivacy {
                crime_stat: o.get("crime_stat") == Some(&Json::Bool(true)),
                teammates: o.get("teammates") == Some(&Json::Bool(true)),
                // A stream: never where the player is, nor on which server.
                position: false,
                server: false,
            },
        });
    }
    out
}

/// A page's `hello` / `config`: the source (name, size), the user panel (projected), the look (a
/// built-in by its id, or the user's projected), and the signals the panel reads. `None`: the
/// panel is gone or not readable (the page draws nothing). Built-in panels are not served: the
/// designer copies one into the user's panels before making it an overlay.
pub fn page_config(
    src: &PanelSource,
    panels: &BTreeMap<String, Json>,
    looks: &BTreeMap<String, Json>,
) -> Option<(Json, Projected)> {
    let p = project_panel_with(panels.get(&src.panel)?, src.privacy.teammates)?;
    let look = match looks.get(&src.look).and_then(project_look) {
        Some(l) => json!({ "doc": l }),
        None => json!({ "builtin": src.look }),
    };
    Some((
        json!({ "id": src.id, "name": src.name, "w": src.w, "h": src.h, "panel": p.panel, "look": look }),
        p,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(elements: Json) -> Json {
        json!({"format": "starorg-codex-panel", "version": 1, "name": "T", "size": {"default": [8, 6]}, "elements": elements})
    }

    /// `needs` as panel.ts reads it: known activities and seats in their order, the rest left out;
    /// seats without an activity are no need. An old panel without seats is unchanged.
    #[test]
    fn needs_keep_known_activities_and_seats() {
        let mut v = panel(json!([]));
        v["needs"] = json!({"context": ["mining", "ship", "space"], "seat": ["crew", "pilot", "captain"], "empty": "Not here"});
        let p = project_panel(&v).unwrap();
        assert_eq!(
            p.panel["needs"],
            json!({"context": ["ship", "mining"], "seat": ["pilot", "crew"], "empty": "Not here"})
        );
        v["needs"] = json!({"context": ["ship"]});
        assert_eq!(
            project_panel(&v).unwrap().panel["needs"],
            json!({"context": ["ship"]})
        );
        v["needs"] = json!({"seat": ["pilot"]});
        assert!(project_panel(&v).unwrap().panel.get("needs").is_none());
    }

    #[test]
    fn a_button_becomes_its_state_lamp_and_no_action_is_ever_served() {
        let p = project_panel(&panel(json!([
            {"kind": "button", "at": [0, 0, 12, 12], "action": "v_self_destruct", "label": "Lights", "state": "control.lights"},
            {"kind": "button", "at": [12, 0, 12, 12], "action": "v_lights"},
        ])))
        .unwrap();
        let text = p.panel.to_string();
        assert!(
            !text.contains("v_self_destruct")
                && !text.contains("v_lights")
                && !text.contains("action"),
            "{text}"
        );
        assert_eq!(p.panel["elements"][0]["kind"], "lamp");
        assert_eq!(p.panel["elements"][0]["signal"], "control.lights");
        assert_eq!(p.panel["elements"][1]["kind"], "text");
    }

    #[test]
    fn an_indicators_press_is_never_served() {
        let press = json!({"tap": "v_lights", "hold": "v_starmap", "enabled": {"when": {"signal": "game.running", "is": true}, "reason": "Not now"}});
        let p = project_panel(&panel(json!([
            {"kind": "lamp", "at": [0, 0, 12, 12], "signal": "control.lights", "label": "Lights", "press": press},
            {"kind": "gauge", "at": [12, 0, 12, 12], "signal": "ship.hull", "press": press},
            {"kind": "lamps", "at": [0, 12, 24, 12], "items": [{"signal": "control.gear", "label": "Gear", "press": press}]},
        ])))
        .unwrap();
        let text = p.panel.to_string();
        for word in ["press", "v_lights", "v_starmap", "Not now"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
        // The indicators are drawn as ever.
        let kinds: Vec<_> = (0..3)
            .map(|i| p.panel["elements"][i]["kind"].clone())
            .collect();
        assert_eq!(kinds, ["lamp", "gauge", "lamps"]);
    }

    #[test]
    fn identity_bindings_keep_their_place_and_are_never_served() {
        let p = project_panel(&panel(json!([
            {"kind": "readout", "at": [0, 0, 12, 12], "signal": "identity.balance"},
            {"kind": "readout", "at": [12, 0, 12, 12], "signal": "ship.speed", "show": {"signal": "identity.shard", "is": "x"}},
        ])))
        .unwrap();
        assert_eq!(p.panel["elements"][0]["signal"], "identity.balance");
        let ids = served_ids(&p, PanelPrivacy::default());
        assert!(ids.contains("ship.speed"));
        assert!(!ids.iter().any(|i| i.starts_with("identity.")), "{ids:?}");
        // The wallet canary: a bus answer holding a balance never reaches the page.
        let mut vals = BTreeMap::new();
        vals.insert("identity.balance".to_owned(), json!(123456));
        vals.insert("ship.speed".to_owned(), json!(42));
        vals.insert("ship.g".to_owned(), json!(1.2));
        let served = served_values(&vals, &ids, PanelPrivacy::default());
        assert_eq!(
            served.keys().collect::<Vec<_>>(),
            vec!["ship.speed"],
            "nothing unbound, nothing of identity"
        );
    }

    /// Teammates' parts are in no stream, alone or inside a stack.
    #[test]
    fn sinks_refuse_the_parts() {
        let mut els: Vec<Json> = TEAM_KINDS
            .iter()
            .enumerate()
            .map(|(i, k)| json!({"kind": k, "at": [i * 4, 0, 4, 6], "label": "CANARY"}))
            .collect();
        els.push(json!({"kind": "stack", "at": [0, 6, 12, 12],
            "cases": [{"when": {"signal": "control.gear", "is": "DOWN"}, "elements": [
                {"kind": "help", "at": [0, 6, 12, 12], "label": "CANARY"}]}],
            "else": [
            {"kind": "party", "at": [0, 6, 12, 12], "label": "CANARY"},
            {"kind": "text", "at": [0, 6, 12, 12], "text": "Inside"}]}));
        els.push(json!({"kind": "text", "at": [0, 18, 6, 6], "text": "Kept"}));
        let p = project_panel(&panel(Json::Array(els))).unwrap();
        let text = p.panel.to_string();
        assert!(text.contains("Kept") && text.contains("Inside"), "{text}");
        assert!(!text.contains("CANARY"), "{text}");
        for k in TEAM_KINDS {
            assert!(!text.contains(&format!("\"{k}\"")), "{k}: {text}");
        }
    }

    /// With the source's Teammates switch on: the four parts, their named fields only.
    #[test]
    fn team_parts_wait_for_their_switch() {
        let v = panel(json!([
            {"kind": "party", "at": [0, 0, 12, 12], "size": "strip", "max": 5, "hide_empty": true, "hide_me": true, "squads": false, "my_squad_first": false, "my_squad_only": "yes", "label": "Wing", "script": "x"},
            {"kind": "fleet", "at": [12, 0, 12, 12], "size": "huge", "max": 99, "hide_me": true, "squads": false},
            {"kind": "squad", "at": [12, 12, 6, 6], "max": 3, "my_squad_only": true, "hide_empty": true},
            {"kind": "target", "at": [0, 12, 12, 12]},
            {"kind": "help", "at": [18, 12, 6, 12], "show": {"signal": "no", "above": "x"}},
        ]));
        let off = project_panel(&v).unwrap();
        assert!(!off.team);
        assert_eq!(off.panel["elements"], json!([]));
        let on = project_panel_with(&v, true).unwrap();
        assert!(on.team);
        assert_eq!(
            on.panel["elements"],
            json!([
                {"kind": "party", "at": [0, 0, 12, 12], "size": "strip", "max": 5.0, "hide_empty": true, "hide_me": true, "squads": false, "my_squad_first": false, "label": "Wing"},
                {"kind": "fleet", "at": [12, 0, 12, 12]},
                {"kind": "squad", "at": [12, 12, 6, 6], "hide_empty": true},
                {"kind": "target", "at": [0, 12, 12, 12]},
            ]),
            "named fields only (hide_me and the squad options: a party's only); a part whose rule fails is left out"
        );
        let src = |t: Json| {
            let o = json!({"panel": "p-1", "teammates": t});
            sources(&BTreeMap::from([("panel-1".to_owned(), o)])).remove(0)
        };
        assert!(src(json!(true)).privacy.teammates);
        for t in [json!(false), json!("true"), json!(1), Json::Null] {
            assert!(!src(t).privacy.teammates);
        }
    }

    #[test]
    fn crime_stat_waits_for_its_switch() {
        let p = project_panel(&panel(
            json!([{"kind": "readout", "at": [0, 0, 24, 24], "signal": "game.crime_stat"}]),
        ))
        .unwrap();
        assert!(!served_ids(&p, PanelPrivacy::default()).contains("game.crime_stat"));
        let on = PanelPrivacy {
            crime_stat: true,
            ..Default::default()
        };
        assert!(served_ids(&p, on).contains("game.crime_stat"));
    }

    #[test]
    fn hostile_panels() {
        let mut deep = json!({"signal": "ship.speed", "above": 1});
        for _ in 0..50 {
            deep = json!({"all": [deep]});
        }
        let many: Vec<Json> = (0..10_000)
            .map(|i| json!({"kind": "frame", "at": [i % 24, (i / 24) % 24, 1, 1]}))
            .collect();
        let mut els = vec![
            json!({"kind": "readout", "at": [0, 0, 4, 4], "signal": "ship.speed", "show": deep}),
            json!({"kind": "readout", "at": [4, 0, 4, 4], "signal": "<img src=x>"}),
            json!({"kind": "readout", "at": [8, 0, 4, 4], "signal": "ship.speed", "label": "A\u{202e}B\u{7}C", "icon": "skull", "format": "%s"}),
            json!({"kind": "hologram", "at": [12, 0, 4, 4], "script": "alert(1)"}),
            json!({"kind": "text", "at": [16, 0, 4, 4], "text": "<script>x</script>"}),
            json!({"kind": "readout", "at": [0.5, 0, 4, 4], "signal": "ship.speed"}),
            json!({"kind": "readout", "at": [20, 20, 8, 8], "signal": "ship.speed"}),
            // This PC's own values (contract/pc_values.rs): the part stays, its value never comes.
            json!({"kind": "text", "at": [0, 4, 4, 4], "text": "x", "show": {"signal": "pc.place", "is": "CANARY"}}),
            json!({"kind": "lamp", "at": [4, 4, 4, 4], "signal": "pc.qt.read"}),
            json!({"kind": "qt_floor", "at": [8, 4, 4, 4], "evil": "CANARY"}),
        ];
        els.extend(many);
        let p = project_panel(&panel(Json::Array(els))).unwrap();
        let e = p.panel["elements"].as_array().unwrap();
        assert!(e.len() <= MAX_ELEMENTS);
        // The 50-deep rule, the markup id, the half cell and the one past the grid are left out.
        let readouts: Vec<&Json> = e.iter().filter(|x| x["kind"] == "readout").collect();
        assert_eq!(readouts.len(), 1, "{readouts:?}");
        assert_eq!(readouts[0]["at"], json!([8, 0, 4, 4]));
        assert_eq!(
            readouts[0]["label"], "A B C",
            "controls and overrides go, as in TypeScript"
        );
        assert!(readouts[0].get("icon").is_none() && readouts[0].get("format").is_none());
        let ph = e.iter().find(|x| x["kind"] == "placeholder").unwrap();
        assert_eq!(ph["wanted"], "hologram");
        assert!(ph.get("script").is_none());
        // Markup stays words (the page renders text, never markup).
        assert!(e.iter().any(|x| x["text"] == "<script>x</script>"));
        let text = p.panel.to_string();
        assert!(!text.contains("<img") && !text.contains("alert(1)"));
        assert!(!text.contains("CANARY"), "no rule on this PC's own values");
        let ids = served_ids(&p, PanelPrivacy::default());
        assert!(!ids.iter().any(|i| i.starts_with("pc.")), "{ids:?}");
        let vals = BTreeMap::from([
            ("pc.place".to_owned(), json!("CANARY")),
            ("pc.qt.read".to_owned(), json!(true)),
            ("ship.speed".to_owned(), json!(42)),
        ]);
        let served = served_values(&vals, &ids, PanelPrivacy::default());
        assert_eq!(served.keys().collect::<Vec<_>>(), vec!["ship.speed"]);
        // Not a panel.
        assert!(project_panel(&json!({"format": "starorg-codex-panel", "version": 2})).is_none());
        assert!(project_panel(&json!([1, 2])).is_none());
    }

    #[test]
    fn stacks_rules_and_shapes() {
        let p = project_panel(&json!({
            "format": "starorg-codex-panel", "version": 1, "name": "S", "size": {"default": [6, 6]},
            "elements": [{"kind": "stack", "at": [0, 0, 24, 24], "cases": [{"when": {"signal": "control.gear", "is": "DOWN"}, "elements": [{"kind": "lamp", "at": [0, 0, 12, 12], "signal": "control.gear"}]}], "else": [{"kind": "bar", "at": [0, 0, 24, 6], "signal": "ship.fuel.hydrogen"}]}],
            "shapes": {"tall": {"elements": [{"kind": "readout", "at": [0, 0, 24, 24], "signal": "ship.g"}]}, "evil": {}}
        }))
        .unwrap();
        assert_eq!(
            p.signals.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["control.gear", "ship.fuel.hydrogen", "ship.g"]
        );
        assert!(p.panel["shapes"].get("evil").is_none());
    }

    #[test]
    fn a_text_size_comes_from_the_list_and_only_on_kinds_that_have_one() {
        let p = project_panel(&panel(json!([
            {"kind": "readout", "at": [0, 0, 8, 8], "signal": "ship.speed", "size": "xl"},
            {"kind": "readout", "at": [8, 0, 8, 8], "signal": "ship.speed", "size": "99px"},
            {"kind": "frame", "at": [16, 0, 8, 8], "size": "l"}
        ])))
        .unwrap();
        let e = p.panel["elements"].as_array().unwrap();
        assert_eq!(e[0]["size"], "xl");
        assert!(e[1].get("size").is_none() && e[2].get("size").is_none());
    }

    #[test]
    fn a_control_shows_its_states_and_no_action_is_ever_served() {
        let when = json!({"signal": "control.gear", "is": "DOWN"});
        let p = project_panel(&panel(json!([
            {"kind": "button", "at": [0, 0, 6, 6], "action": "v_act_base", "label": "Gear", "states": [
                {"when": when, "label": "DOWN", "action": "v_act_state", "look": "on"},
                {"when": {"signal": "identity.shard", "is": "x"}, "label": "UP", "action": "v_self_destruct"}
            ], "enabled": {"when": when, "reason": "v_act_reason"}},
            {"kind": "toggle", "at": [6, 0, 6, 6], "when": when, "on": "v_act_on", "off": "v_act_off", "label": "Lights"},
            {"kind": "selector", "at": [12, 0, 6, 6], "items": [
                {"label": "A", "action": "v_act_a", "when": when}, {"label": "B", "action": "v_act_b", "when": when}
            ]},
            {"kind": "stepper", "at": [18, 0, 6, 6], "minus": "v_act_minus", "plus": "v_act_plus", "signal": "ship.speed"},
            {"kind": "page", "at": [0, 6, 6, 6], "go": "next"},
            {"kind": "pages", "at": [12, 12, 6, 6], "go": "overview"},
            {"kind": "wheel_menu", "at": [0, 18, 6, 6], "items": [{"label": "Main", "page": "Main"}, {"label": "Ship", "items": [
                {"label": "Lights", "action": "v_lights", "when": {"signal": "control.lights", "is": "ON"}}]}]},
            {"kind": "sounds", "at": [12, 6, 6, 6], "label": "Alert sounds"},
            {"kind": "emotes", "at": [18, 6, 6, 6]},
            {"kind": "app_switch", "at": [12, 12, 6, 6], "switch": "relay", "label": "Relay"},
            {"kind": "logbook", "at": [12, 12, 6, 6], "of": "sessions"},
            {"kind": "map", "at": [0, 12, 12, 6], "label": "Go there"},
            {"kind": "button", "at": [6, 6, 6, 6], "action": "v_act_none", "states": "nope"},
            {"kind": "wheel", "at": [18, 12, 6, 6], "label": "Ship", "items": [
                {"label": "C", "action": "v_act_c", "when": when}, {"label": "D", "action": "v_act_d", "when": when},
                {"label": "E", "action": "emote_wave"}
            ]}
        ])))
        .unwrap();
        let text = p.panel.to_string();
        assert!(!text.contains("v_"), "{text}");
        let kinds: Vec<&str> = p.panel["elements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            ["banner", "banner", "steps", "readout", "text", "steps"]
        );
        assert!(!text.contains("emote_"), "{text}");
        assert_eq!(p.panel["elements"][0]["items"][0]["text"], "Gear: DOWN");
        assert_eq!(
            p.signals,
            ["control.gear", "ship.speed"].map(str::to_owned).into()
        );
    }

    #[test]
    fn instruments_keep_their_fields_by_allowlist_and_within_their_caps() {
        let rule = json!({"signal": "ship.speed", "above": 1});
        let many = |v: Json| Json::Array(vec![v; 1000]);
        let p = project_panel(&panel(json!([
            {"kind": "levels", "at": [0, 0, 6, 6], "items": many(json!({"signal": "ship.hull", "label": "Hull", "evil": 1})), "style": "columns"},
            {"kind": "dial", "at": [6, 0, 6, 6], "signal": "ship.g", "peak": "ship.g_peak", "min": 9, "max": 1, "marks": many(json!({"at": 6, "tone": "warn"}))},
            {"kind": "steps", "at": [12, 0, 6, 6], "steps": many(json!({"label": "S", "when": rule})), "trail": true},
            {"kind": "progress", "at": [18, 0, 6, 6], "signal": "ship.quantum.progress", "goal": 0, "goal_signal": "identity.balance", "time": "ship.quantum.eta"},
            {"kind": "chart", "at": [0, 6, 6, 6], "items": many(json!({"signal": "ship.shield"})), "window_s": 5, "limits": [{"at": "x"}]},
            {"kind": "banner", "at": [6, 6, 6, 6], "items": many(json!({"when": rule, "text": "Look <b>out</b>\u{202e}", "tone": "danger"})), "calm": "ok"},
            {"kind": "clock", "at": [12, 6, 6, 6], "zone": "session", "seconds": 1},
            {"kind": "ship", "at": [18, 6, 6, 6], "signal": "ship.shield.faces", "hull": "ship.hull", "marks": many(json!({"signal": "ship.lamp.misl"}))},
            {"kind": "steps", "at": [0, 12, 6, 6], "steps": [{"label": "One", "when": rule}]}
        ])))
        .unwrap();
        let e = p.panel["elements"].as_array().unwrap();
        assert_eq!(e.len(), 8, "one phase is no row of phases");
        assert_eq!(e[0]["items"].as_array().unwrap().len(), MAX_LEVELS);
        assert!(e[0]["items"][0].get("evil").is_none());
        assert!(e[1].get("min").is_none() && e[1].get("max").is_none());
        assert_eq!(e[1]["marks"].as_array().unwrap().len(), MAX_MARKS);
        assert_eq!(e[2]["steps"].as_array().unwrap().len(), MAX_STEPS);
        assert!(e[3].get("goal").is_none());
        assert_eq!(e[4]["items"].as_array().unwrap().len(), MAX_LINES);
        assert!(e[4].get("window_s").is_none() && e[4].get("limits").is_none());
        assert_eq!(e[5]["items"].as_array().unwrap().len(), MAX_BANNERS);
        assert!(!e[5].to_string().contains('\u{202e}'));
        assert!(e[6].get("seconds").is_none());
        assert_eq!(e[7]["marks"].as_array().unwrap().len(), MAX_SHIP_MARKS);
        assert!(!p.signals.contains("identity.balance"));
        for id in [
            "ship.g_peak",
            "mission.session.play_time",
            "ship.quantum.eta",
        ] {
            assert!(p.signals.contains(id), "{id}");
        }
    }

    /// Whatever a panel binds, a stream's list of signals has none of `nav.*`.
    #[test]
    fn where_the_player_is_reaches_no_stream() {
        let near = json!({"signal": "nav.step", "is": "arrived"});
        let p = project_panel(&panel(json!([
            {"kind": "nav_strip", "at": [0, 0, 12, 6], "size": "l", "show": {"signal": "ship.speed", "above": 1}},
            {"kind": "nav_radar", "at": [12, 0, 12, 6]},
            {"kind": "readout", "at": [0, 6, 6, 6], "signal": "nav.distance"},
            {"kind": "bar", "at": [6, 6, 6, 6], "signal": "nav.bearing"},
            {"kind": "timer", "at": [12, 6, 6, 6], "signal": "nav.eta"},
            {"kind": "list", "at": [18, 6, 6, 6], "signal": "nav.near1.name"},
            {"kind": "dial", "at": [0, 12, 6, 6], "signal": "ship.speed", "peak": "nav.speed"},
            {"kind": "banner", "at": [6, 12, 6, 6], "items": [{"when": near, "text": "There"}]},
            {"kind": "text", "at": [12, 12, 6, 6], "text": "x", "show": near},
            {"kind": "stack", "at": [0, 18, 24, 6], "cases": [
                {"when": near, "elements": [{"kind": "nav_strip", "at": [0, 18, 24, 6]}]}
            ]}
        ])))
        .unwrap();
        let text = p.panel.to_string();
        assert!(
            !text.contains("nav_strip") && !text.contains("nav_radar"),
            "{text}"
        );
        assert!(
            p.signals.iter().all(|id| !id.starts_with("nav.")),
            "{:?}",
            p.signals
        );
        for (crime_stat, teammates) in [(false, false), (true, true)] {
            let ids = served_ids(
                &p,
                PanelPrivacy {
                    crime_stat,
                    teammates,
                    position: false,
                    server: false,
                },
            );
            assert!(!ids.is_empty() && ids.iter().all(|id| !id.starts_with("nav.")));
        }
        assert!(
            SignalId::all()
                .filter(|id| id.as_str().starts_with("nav."))
                .all(|id| id.def().class == Class::Identity)
        );
    }

    /// The game overlay, the player's own screen: both Navigation parts are kept with their
    /// options, and they and a readout of the position read `nav.*`, the only identity class that
    /// passes. A stream keeps none of it.
    #[test]
    fn over_the_game_the_navigation_parts_are_kept_and_nothing_else_of_identity() {
        let own = PanelPrivacy {
            teammates: true,
            position: true,
            ..PanelPrivacy::default()
        };
        let p = project_panel_for(
            &panel(json!([
                {"kind": "nav_strip", "at": [0, 0, 12, 6], "size": "l", "plain": true, "turn": "x"},
                {"kind": "nav_radar", "at": [12, 0, 12, 6]},
                {"kind": "readout", "at": [0, 6, 6, 6], "signal": "identity.handle"},
                {"kind": "readout", "at": [6, 6, 6, 6], "signal": "ship.speed"},
                {"kind": "readout", "at": [12, 6, 6, 6], "signal": "nav.speed"},
            ])),
            own,
        )
        .unwrap();
        let els = p.panel["elements"].as_array().unwrap();
        assert_eq!(
            els[0],
            json!({"at": [0, 0, 12, 6], "kind": "nav_strip", "size": "l", "plain": true})
        );
        assert_eq!(els[1]["kind"], "nav_radar");
        let ids = served_ids(&p, own);
        for id in NAV_STRIP_SIGNALS.iter().copied().chain(nav_radar_signals()) {
            assert!(ids.contains(id), "{id}");
        }
        assert!(ids.contains("nav.near6.bearing") && ids.contains("ship.speed"));
        assert!(!ids.iter().any(|id| id.starts_with("identity.")), "{ids:?}");
        // The values, from an answer that holds the position: those it reads, nothing more.
        let mut values = sample_values(1.0, 0);
        values.extend(nav_sample_values(1.0));
        values.insert("identity.handle".into(), json!("CANARY"));
        let got = served_values(&values, &ids, own);
        assert!(got.contains_key("nav.distance") && got.contains_key("nav.speed"));
        assert!(!got.contains_key("nav.fix_age"), "read by no part");
        assert!(!serde_json::to_string(&got).unwrap().contains("CANARY"));
        // The same panel for a stream, whatever its other switches: no part, no value.
        let stream = PanelPrivacy {
            crime_stat: true,
            teammates: true,
            position: false,
            server: false,
        };
        let s = project_panel_for(
            &panel(json!([{"kind": "nav_strip", "at": [0, 0, 12, 6]}])),
            stream,
        )
        .unwrap();
        assert!(!s.panel.to_string().contains("nav_"));
        assert!(
            served_ids(&s, stream)
                .iter()
                .all(|id| !id.starts_with("nav."))
        );
        assert!(
            served_values(&values, &served_ids(&s, stream), stream)
                .keys()
                .all(|k| !k.starts_with("nav."))
        );
    }

    /// A figure that may be an estimate brings `nav.quality` along, so it keeps its "≈" over the
    /// game without a Navigation part beside it; a stream gets neither.
    #[test]
    fn an_estimated_figure_reads_the_quality_too() {
        for id in SignalId::all().map(SignalId::as_str) {
            let want = id.starts_with("nav.")
                && (["distance", "bearing", "turn", "eta", "altitude_diff"]
                    .iter()
                    .any(|f| id == format!("nav.{f}"))
                    || (id.starts_with("nav.near")
                        && (id.ends_with(".distance") || id.ends_with(".bearing"))));
            assert_eq!(estimated(id), want, "{id}");
        }
        let own = PanelPrivacy {
            position: true,
            ..PanelPrivacy::default()
        };
        let one = |signal: &str, privacy: PanelPrivacy| {
            let p = project_panel_for(
                &panel(json!([{"kind": "readout", "at": [0, 0, 6, 6], "signal": signal}])),
                privacy,
            )
            .unwrap();
            served_ids(&p, privacy)
        };
        for id in ["nav.distance", "nav.turn", "nav.eta", "nav.near3.bearing"] {
            let ids = one(id, own);
            assert!(
                ids.contains(id) && ids.contains("nav.quality"),
                "{id}: {ids:?}"
            );
            assert!(
                one(id, PanelPrivacy::default())
                    .iter()
                    .all(|x| !x.starts_with("nav.")),
                "{id} on a stream"
            );
        }
        let ids = one("nav.fix_age", own);
        assert!(!ids.contains("nav.quality"), "{ids:?}");
    }

    /// A stream source as saved can never ask for the position, whatever its file says.
    #[test]
    fn a_saved_stream_source_never_shows_the_position() {
        let doc = BTreeMap::from([(
            "panel-1".to_owned(),
            json!({"panel": "p-1", "teammates": true, "crime_stat": true, "position": true}),
        )]);
        let src = sources(&doc);
        assert!(src[0].privacy.teammates && !src[0].privacy.position);
    }

    /// The light at a place is where the player goes: kept over the game with the position shown,
    /// never on a stream. The timers are plain and reach a stream with their options.
    #[test]
    fn the_light_part_is_kept_like_navigation_and_the_timers_reach_a_stream() {
        let doc = panel(json!([
            {"kind": "daylight", "at": [0, 0, 12, 6], "size": "l"},
            {"kind": "timers", "at": [12, 0, 12, 12], "rows": 3, "started": true, "x": 1},
        ]));
        let s = project_panel(&doc).unwrap();
        let els = s.panel["elements"].as_array().unwrap();
        assert_eq!(els.len(), 1, "{els:?}");
        assert_eq!(
            els[0],
            json!({"at": [12, 0, 12, 12], "kind": "timers", "rows": 3.0, "started": true})
        );
        assert!(s.signals.iter().all(|id| id.starts_with("timers.")));
        assert!(s.signals.contains("timers.next6.at") && s.signals.contains("timers.hangar"));
        let own = PanelPrivacy {
            position: true,
            ..PanelPrivacy::default()
        };
        let g = project_panel_for(&doc, own).unwrap();
        assert_eq!(g.panel["elements"][0]["kind"], "daylight");
        let ids = served_ids(&g, own);
        for id in DAYLIGHT_SIGNALS {
            assert!(ids.contains(id), "{id}");
        }
        let mut values = sample_values(1.0, 0);
        values.extend(nav_sample_values(1.0));
        let got = served_values(&values, &ids, own);
        assert_eq!(got["nav.sun"]["key"], "light");
        assert!(got.contains_key("nav.sun.set") && got.contains_key("timers.next1.name"));
        // Too many rows: left out, not cut.
        let big = project_panel(&panel(
            json!([{"kind": "timers", "at": [0, 0, 24, 24], "rows": 9}]),
        ))
        .unwrap();
        assert!(big.panel["elements"][0].get("rows").is_none());
    }

    #[test]
    fn the_made_up_way_is_all_navigation_and_in_the_catalogue() {
        let v = nav_sample_values(30.0);
        assert!(v.len() >= 20);
        for k in v.keys() {
            let id = SignalId::of(k).unwrap_or_else(|| panic!("{k}"));
            assert_eq!(id.def().class, Class::Identity, "{k}");
        }
        assert_eq!(v["nav.step"]["key"], "fly");
    }

    #[test]
    fn the_body_figure_is_served_with_the_injuries_it_reads() {
        let p = project_panel(&panel(json!([
            {"kind": "body", "at": [0, 0, 12, 24], "size": "l", "evil": 1},
        ])))
        .unwrap();
        assert_eq!(
            p.panel["elements"][0],
            json!({"kind": "body", "at": [0, 0, 12, 24], "size": "l"})
        );
        let want: BTreeSet<String> = ["game.log.injuries", "game.log.injuries.count", "game.link"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(served_ids(&p, PanelPrivacy::default()), want);
        // Sample data names parts the figure knows, as many as it counts.
        let v = sample_values(0.0, 0);
        assert_eq!(v["game.log.injuries"], json!("TORSO T1 · L ARM T3"));
        assert_eq!(v["game.log.injuries.count"], json!(2));
    }

    #[test]
    fn the_jump_view_is_served_with_the_drive_it_reads() {
        let p = project_panel(&panel(json!([
            {"kind": "jump_view", "at": [0, 0, 24, 24], "size": "l", "style": "drake", "evil": 1},
        ])))
        .unwrap();
        assert_eq!(
            p.panel["elements"][0],
            json!({"kind": "jump_view", "at": [0, 0, 24, 24], "size": "l", "style": "drake"})
        );
        // A shape this build does not know: the default (the look's), not the word.
        let q = project_panel(&panel(json!([
            {"kind": "jump_view", "at": [0, 0, 6, 6], "style": "nope"},
        ])))
        .unwrap();
        assert!(q.panel["elements"][0].get("style").is_none());
        let mut want: BTreeSet<String> = JUMP_SIGNALS.iter().map(|s| s.to_string()).collect();
        want.insert("game.link".into());
        assert_eq!(served_ids(&p, PanelPrivacy::default()), want);
    }

    #[test]
    fn a_hit_s_flash_is_drawn_and_reads_the_ship_the_seat_and_the_link() {
        let with = |hit: Json| {
            project_panel(&panel(json!([
                {"kind": "bar", "at": [0, 0, 6, 6], "signal": "ship.hull", "hit": hit},
                {"kind": "gauge", "at": [6, 0, 6, 6], "signal": "ship.shield", "hit": hit},
                {"kind": "levels", "at": [12, 0, 6, 6], "items": [{"signal": "ship.hull"}], "hit": hit},
            ])))
            .unwrap()
        };
        let p = with(json!(true));
        for i in 0..3 {
            assert_eq!(p.panel["elements"][i]["hit"], true);
        }
        let want =
            |ids: &[&str]| -> BTreeSet<String> { ids.iter().map(|s| s.to_string()).collect() };
        let levels = ["ship.hull", "ship.shield"];
        assert_eq!(p.signals, want(&[&levels[..], &HIT_SIGNALS[..]].concat()));
        // Off, or no yes or no: nothing more is read.
        assert_eq!(with(json!(false)).signals, want(&levels));
        let bad = with(json!("yes"));
        assert!(bad.panel["elements"][0].get("hit").is_none());
        assert_eq!(bad.signals, want(&levels));
    }

    #[test]
    fn the_guns_by_name_are_served_with_their_signals() {
        let p = project_panel(&panel(json!([
            {"kind": "guns", "at": [0, 0, 12, 24], "rows": 4, "size": "l", "evil": 1},
            {"kind": "guns", "at": [12, 0, 12, 24], "rows": 99},
        ])))
        .unwrap();
        assert_eq!(
            p.panel["elements"][0],
            json!({"kind": "guns", "at": [0, 0, 12, 24], "rows": 4.0, "size": "l"})
        );
        assert!(p.panel["elements"][1].get("rows").is_none());
        let mut want: BTreeSet<String> = (1..=8)
            .flat_map(|n| [format!("ship.gun{n}.name"), format!("ship.gun{n}.state")])
            .collect();
        want.extend(["ship.guns.total".into(), "game.link".into()]);
        assert_eq!(served_ids(&p, PanelPrivacy::default()), want);
    }

    #[test]
    fn the_shield_faces_are_served_with_their_recharge_unless_hidden() {
        let served = |el: Json| {
            let p = project_panel(&panel(json!([el]))).unwrap();
            (
                p.panel["elements"][0].clone(),
                served_ids(&p, PanelPrivacy::default()),
            )
        };
        let el = json!({"kind": "shield", "at": [0, 0, 12, 24], "signal": "ship.shield.faces"});
        let base: BTreeSet<String> = ["ship.shield.faces".into(), "game.link".into()].into();
        let mut want = base.clone();
        want.extend((1..=6).flat_map(|n| {
            [
                format!("ship.face{n}.recharge"),
                format!("ship.face{n}.recharge_in"),
            ]
        }));
        assert_eq!(served(el.clone()), (el.clone(), want.clone()));
        let mut hidden = el.clone();
        hidden["recharge"] = json!(false);
        assert_eq!(served(hidden.clone()), (hidden, base));
        // On is what it is without the option.
        let mut on = el;
        on["recharge"] = json!(true);
        assert_eq!(served(on.clone()), (on, want));
    }

    #[test]
    fn looks_and_sources() {
        let l = project_look(&json!({"format": "starorg-codex-look", "version": 1, "name": "N", "colour": {"bg": "#000000", "evil": "url(x)"}, "frame": {"rail_colors": ["#112233", "javascript:1"]}, "script": 1})).unwrap();
        assert_eq!(l["colour"]["bg"], "#000000");
        assert!(l["colour"].get("evil").is_none());
        assert_eq!(l["frame"]["rail_colors"], json!(["#112233"]));
        assert!(l.get("script").is_none());
        assert!(l.get("palette").is_none());
        // Several accents: the overlay's page and a paired device (lan/screens.rs) get them too.
        let l = project_look(&json!({"format": "starorg-codex-look", "version": 1, "name": "N", "frame": {"rail_size": 16}, "palette": {"accents": ["#5ec8f0", "javascript:1", "#e88ad0"], "spread": "parts", "rows": "on", "keys": "tint", "x-y": "z"}})).unwrap();
        assert_eq!(
            l["palette"],
            json!({"accents": ["#5ec8f0", "#e88ad0"], "spread": "parts", "rows": "on", "keys": "tint"})
        );
        assert_eq!(l["frame"]["rail_size"], 16.0);
        let mut ov = BTreeMap::new();
        ov.insert(
            "panel-1".to_owned(),
            json!({"name": "Speed", "panel": "p-1", "look": "ops", "w": 640, "h": 99999}),
        );
        ov.insert("custom-1".to_owned(), json!({"panel": "p-1"}));
        ov.insert("panel-2".to_owned(), json!({"panel": "../x"}));
        let s = sources(&ov);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].w, s[0].h), (640, 360));
        assert!(!s[0].privacy.crime_stat);
    }

    /// Security review: a number out of `i64`'s range passed the cast, then overflowed.
    #[test]
    fn a_place_out_of_the_grid_is_refused_whatever_its_size() {
        for at in [
            json!([1e300, 0, 1, 1]),
            json!([0, 0, 1e300, 1]),
            json!([-1e300, 0, 1, 1]),
            json!([9.2e18, 0, 9.2e18, 1]),
            json!([0, 24, 1, 1]),
        ] {
            let p = project_panel(&panel(json!([{"kind": "frame", "at": at}]))).unwrap();
            assert_eq!(p.panel["elements"], json!([]), "{at}");
        }
    }

    /// Security review: a stored panel under 1 MiB took seconds a projection (the signal set
    /// was cloned per scanned element, and a refused element gave its scan back).
    #[test]
    fn a_hostile_panel_under_the_file_cap_projects_quickly() {
        // Lamps that name hundreds of signals, then stacks full of elements that are refused.
        let items = |e: usize| -> Vec<Json> {
            (0..16)
                .map(|i| json!({"signal": format!("a.made_up_signal_{e}_{i}")}))
                .collect()
        };
        let mut els: Vec<Json> = (0..40)
            .map(|e| json!({"kind": "lamps", "at": [e % 24, e / 24, 1, 1], "items": items(e)}))
            .collect();
        let refused = vec![json!({}); 1000];
        let cases = vec![
            json!({"when": {"signal": "ship.speed", "above": 1}, "elements": refused});
            MAX_CASES
        ];
        els.extend((0..36).map(|_| json!({"kind": "stack", "at": [0, 9, 1, 1], "cases": cases})));
        let doc = panel(json!(els));
        let size = doc.to_string().len();
        assert!(size < 1024 * 1024, "{size}");
        let t = std::time::Instant::now();
        let p = project_panel(&doc).unwrap();
        let took = t.elapsed();
        assert!(took < std::time::Duration::from_millis(500), "{took:?}");
        assert!(
            p.signals.iter().all(|i| SignalId::of(i).is_some()),
            "made-up ids are not signals"
        );
    }

    /// An open alert summary must not tell that a CrimeStat alert is active.
    #[test]
    fn alert_summaries_leave_crime_stat_alerts_out_with_the_switch_off() {
        let p = project_panel(&panel(json!([
            {"kind": "readout", "at": [0, 0, 8, 8], "signal": "alert.active.count"},
            {"kind": "readout", "at": [8, 0, 8, 8], "signal": "alert.active.severity"},
            {"kind": "lamp", "at": [16, 0, 8, 8], "signal": "alert.fired"},
        ])))
        .unwrap();
        let level = |on: bool| json!({"active": on, "value": null});
        let state = |k: &str| json!({"key": k, "on": null, "pending": false, "caution": false});
        let bus = BTreeMap::from([
            ("alert.boost_low".to_owned(), level(true)),
            ("alert.hull_critical".to_owned(), level(false)),
            ("alert.crimestat_high".to_owned(), level(true)),
            ("alert.crimestat_raised".to_owned(), level(true)),
            ("alert.active.count".to_owned(), json!(3)),
            ("alert.active.severity".to_owned(), state("critical")),
            ("alert.fired".to_owned(), json!({"count": 7})),
        ]);
        let off = PanelPrivacy::default();
        let v = served_values(&bus, &served_ids(&p, off), off);
        assert_eq!(v["alert.active.count"], json!(1));
        assert_eq!(v["alert.active.severity"], state("warn"));
        assert!(
            !v.contains_key("alert.fired"),
            "a counter cannot leave them out"
        );
        assert!(!v.contains_key("alert.boost_low"), "not one of its signals");
        let on = PanelPrivacy {
            crime_stat: true,
            ..Default::default()
        };
        let v = served_values(&bus, &served_ids(&p, on), on);
        assert_eq!(v["alert.active.count"], json!(3));
        assert_eq!(v["alert.active.severity"], state("critical"));
        assert_eq!(v["alert.fired"], json!({"count": 7}));
    }

    #[test]
    fn only_catalogue_ids_bind_and_an_unknown_one_keeps_its_place() {
        let p = project_panel(&panel(json!([
            {"kind": "readout", "at": [0, 0, 8, 8], "signal": "ship.not_in_this_version"},
            {"kind": "readout", "at": [8, 0, 8, 8], "signal": "ship.speed"},
            {"kind": "lamps", "at": [16, 0, 8, 8], "items": [{"signal": "x.y"}, {"signal": "control.gear"}]},
        ])))
        .unwrap();
        assert_eq!(
            p.panel["elements"][0],
            json!({"at": [0, 0, 8, 8], "kind": "placeholder", "wanted": "readout"})
        );
        assert_eq!(p.panel["elements"][2]["items"].as_array().unwrap().len(), 1);
        assert_eq!(
            p.signals.iter().map(String::as_str).collect::<Vec<_>>(),
            ["control.gear", "ship.speed"]
        );
    }

    /// Everything looked at counts, kept or not, over every arrangement.
    #[test]
    fn the_scan_budget_is_one_for_the_whole_panel() {
        let refused: Vec<Json> = (0..SCAN)
            .map(|_| json!({"kind": "text", "at": [0, 0, 1, 1]}))
            .collect();
        let cases: Vec<Json> = (0..MAX_CASES)
            .map(|_| json!({"when": {"signal": "ship.speed", "above": 1}, "elements": refused}))
            .collect();
        let row = |n: i64| json!({"kind": "stack", "at": [n, 0, 1, 1], "cases": cases});
        let mut els: Vec<Json> = (0..3).map(row).collect();
        els.push(json!({"kind": "frame", "at": [5, 5, 1, 1]}));
        let p = project_panel(&panel(json!(els))).unwrap();
        let kinds: Vec<&Json> = p.panel["elements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["kind"])
            .collect();
        assert!(
            !kinds.contains(&&json!("frame")),
            "after the budget: {kinds:?}"
        );
    }

    #[test]
    fn sample_values_cover_every_plain_signal_and_no_identity_one() {
        for t in [0.0, 13.0, 299.0] {
            let v = sample_values(t, 1_795_000_000_000);
            let want: Vec<&str> = SignalId::all()
                .filter(|i| i.def().class == Class::Plain)
                .map(SignalId::as_str)
                .collect();
            assert_eq!(v.len(), want.len());
            assert!(want.iter().all(|i| v.contains_key(*i)));
            assert_eq!(v["alert.active.count"], json!(1));
        }
    }
}
