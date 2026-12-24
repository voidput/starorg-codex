//! A panel served to the stream overlay (docs/plans/specs/v2-panel-designer.md 7): an allowlist
//! projection of the stored panel document (not a second full parser; TypeScript's `parsePanel`
//! is the editor's), the look it is drawn in, and the values its page may get.
//!
//! - Elements: the 15 kinds, each with its named fields only; `at` whole numbers on the 24 by 24
//!   grid (inside its stack for a stack's children); formats, tones, roles, alignments, edges,
//!   sweeps, directions from the fixed lists; text cleaned and capped; `show` and stack `when`
//!   rules validated by the Rust twin ([`super::rules`]); an element whose rule or binding fails
//!   is left out. 48 elements an arrangement, 3 levels, 8 cases, 16 lamps, 16 `map` entries,
//!   8 tones.
//! - **Buttons become state lamps**: their state signal and label only; the action is never
//!   served, and the overlay has no route that presses.
//! - Unknown kinds are placeholders (their place only).
//! - Bindings: catalogue ids only. **Identity-class signals are never served**: an element bound
//!   to one keeps its place and reads "Not shown here" on the page.
//! - [`served_ids`]: the signals a source's stream may carry, the panel's own bindings and rule
//!   reads, minus identity-class ones, minus what the source's privacy switches keep back (CrimeStat
//!   off by default), plus `game.link` (stale state).
//!
//! Pure; tests in this file.

use super::rules::{self, removed_char, valid_signal_id};
use serde_json::{Map, Value as Json, json};
use starorg_signals::{Class, SignalId};
use std::collections::{BTreeMap, BTreeSet};

pub const GRID: i64 = 24;
pub const MAX_ELEMENTS: usize = 48;
pub const MAX_DEPTH: usize = 3;
pub const MAX_CASES: usize = 8;
pub const MAX_LAMPS: usize = 16;
pub const MAX_MAP: usize = 16;
pub const MAX_TONES: usize = 8;
const SCAN: usize = 1000;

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
const SHAPES: [&str; 5] = ["strip", "wide", "desk", "tall", "column"];
/// Signals the CrimeStat privacy switch keeps back (as the preset overlays' `crime_stat`).
pub const CRIME_STAT_SIGNALS: [&str; 3] = [
    "game.crime_stat",
    "alert.crimestat_raised",
    "alert.crimestat_high",
];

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
        if f.fract() != 0.0 || !f.is_finite() {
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

/// A catalogue id this build knows, never of identity class; else `None` (`Some(false)` for an
/// identity one: the element keeps its place, its value is never served).
fn binding(v: Option<&Json>) -> Option<(String, bool)> {
    let s = v?.as_str()?;
    if !valid_signal_id(s) {
        return None;
    }
    let identity = SignalId::of(s).is_some_and(|i| i.def().class == Class::Identity);
    Some((s.to_owned(), identity))
}

fn map(o: &Map<String, Json>) -> Option<Json> {
    let m = o.get("map")?.as_object()?;
    let mut out = Map::new();
    for (k, v) in m.iter().take(SCAN) {
        if out.len() >= MAX_MAP {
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

fn tones(o: &Map<String, Json>) -> Option<Json> {
    let list = o.get("tones")?.as_array()?;
    let mut out = Vec::new();
    for t in list.iter().take(SCAN) {
        if out.len() >= MAX_TONES {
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
}

fn text_field(o: &Map<String, Json>, k: &str, max: usize, out: &mut Map<String, Json>) {
    if let Some(t) = o.get(k).and_then(|v| clean_text(v, max)) {
        out.insert(k.into(), Json::String(t));
    }
}

fn element(v: &Json, within: [i64; 4], depth: usize, cx: &mut Ctx) -> Option<Json> {
    let o = v.as_object()?;
    let at = rect(o.get("at"), within)?;
    let kind = o.get("kind").and_then(Json::as_str).unwrap_or("");
    let mut out = Map::new();
    out.insert("at".into(), json!(at));
    let known = [
        "readout", "text", "bar", "gauge", "tape", "compass", "lamp", "lamps", "shield", "spark",
        "timer", "list", "button", "stack", "frame",
    ];
    if !known.contains(&kind) {
        out.insert("kind".into(), json!("placeholder"));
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
        out.insert("wanted".into(), json!(wanted));
        return Some(Json::Object(out));
    }
    if let Some(s) = o.get("show") {
        let r = rules::validate(s).ok()?;
        let mut ids = Vec::new();
        rules::signals(&r, &mut ids);
        for id in ids {
            if binding(Some(&json!(id))).is_some_and(|(_, ident)| !ident) {
                cx.signals.insert(id);
            }
        }
        out.insert("show".into(), rules::to_json(&r));
    }
    let bind = |k: &str, out: &mut Map<String, Json>, cx: &mut Ctx| -> Option<()> {
        let (id, identity) = binding(o.get(k))?;
        if !identity {
            cx.signals.insert(id.clone());
        }
        out.insert(k.into(), json!(id));
        Some(())
    };
    match kind {
        "button" => {
            // A state lamp: the state signal and the label; never the action.
            out.insert("kind".into(), json!("lamp"));
            let label = o.get("label").and_then(|v| clean_text(v, 24));
            if bind("state", &mut out, cx).is_none() {
                // No state to show: the label alone, as words.
                out.insert("kind".into(), json!("text"));
                out.insert(
                    "text".into(),
                    json!(label.unwrap_or_else(|| "Button".into())),
                );
                out.insert("role".into(), json!("label"));
                return Some(Json::Object(out));
            }
            let s = out.remove("state").unwrap();
            out.insert("signal".into(), s);
            if let Some(l) = label {
                out.insert("label".into(), json!(l));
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
                if items.len() >= MAX_LAMPS {
                    break;
                }
                let Some(io) = it.as_object() else { continue };
                let Some((id, identity)) = binding(io.get("signal")) else {
                    continue;
                };
                if !identity {
                    cx.signals.insert(id.clone());
                }
                let mut m = Map::new();
                m.insert("signal".into(), json!(id));
                text_field(io, "label", 24, &mut m);
                if let Some(mp) = map(io) {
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
                if cases.len() >= MAX_CASES {
                    break;
                }
                let Some(co) = c.as_object() else { continue };
                let Some(when) = co.get("when").and_then(|w| rules::validate(w).ok()) else {
                    continue;
                };
                let mut ids = Vec::new();
                rules::signals(&when, &mut ids);
                for id in ids {
                    if binding(Some(&json!(id))).is_some_and(|(_, i)| !i) {
                        cx.signals.insert(id);
                    }
                }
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
            bind("signal", &mut out, cx)?;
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
                    if let Some(m) = map(o) {
                        out.insert("map".into(), m);
                    }
                    if let Some(t) = tones(o) {
                        out.insert("tones".into(), t);
                    }
                }
                "bar" | "gauge" => {
                    text_field(o, "label", 24, &mut out);
                    if let Some(t) = tones(o) {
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
                    if let Some(m) = map(o) {
                        out.insert("map".into(), m);
                    }
                }
                "shield" => {
                    if let Some(Json::Bool(b)) = o.get("total") {
                        out.insert("total".into(), json!(b));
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
        if cx.count >= MAX_ELEMENTS {
            break;
        }
        cx.count += 1;
        let before = (cx.count, cx.signals.clone());
        let Some(p) = element(e, within, depth, cx) else {
            (cx.count, cx.signals) = (before.0 - 1, before.1);
            continue;
        };
        let at = rect(p.get("at"), within).unwrap_or([0, 0, 0, 0]);
        if places.iter().any(|q| overlaps(*q, at)) {
            (cx.count, cx.signals) = (before.0 - 1, before.1);
            continue;
        }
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
}

/// The stored panel projected by allowlist; `None` when it is not a version 1 panel.
pub fn project_panel(v: &Json) -> Option<Projected> {
    let o = v.as_object()?;
    if o.get("format").and_then(Json::as_str) != Some("starorg-codex-panel")
        || o.get("version").and_then(Json::as_u64) != Some(1)
    {
        return None;
    }
    let mut cx = Ctx {
        count: 0,
        signals: BTreeSet::new(),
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
        let ctx: Vec<Json> = n
            .get("context")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| {
                c.as_str()
                    .filter(|c| CONTEXTS.contains(c))
                    .map(|c| json!(c))
            })
            .collect();
        if !ctx.is_empty() {
            let mut m = Map::new();
            m.insert("context".into(), Json::Array(ctx));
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
    for g in ["colour", "shape", "type", "effects", "frame", "variants"] {
        let Some(go) = o.get(g).and_then(Json::as_object) else {
            continue;
        };
        let mut m = Map::new();
        for (k, v) in go.iter().take(32) {
            if k.len() > 24 || !k.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                continue;
            }
            if k == "rail_colors" {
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
}

/// The signals a source's stream may carry: the panel's reads (never identity class), minus what
/// the privacy switches keep back, plus `game.link`.
pub fn served_ids(p: &Projected, privacy: PanelPrivacy) -> BTreeSet<String> {
    let mut s: BTreeSet<String> = p
        .signals
        .iter()
        .filter(|id| SignalId::of(id).is_some_and(|i| i.def().class != Class::Identity))
        .filter(|id| privacy.crime_stat || !CRIME_STAT_SIGNALS.contains(&id.as_str()))
        .cloned()
        .collect();
    s.insert("game.link".into());
    s
}

/// The values a page gets: only the served ids, from the (already identity-free) answer.
pub fn served_values(
    values: &BTreeMap<String, Json>,
    ids: &BTreeSet<String>,
) -> BTreeMap<String, Json> {
    values
        .iter()
        .filter(|(k, _)| ids.contains(*k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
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
    let p = project_panel(panels.get(&src.panel)?)?;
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
        let served = served_values(&vals, &ids);
        assert_eq!(
            served.keys().collect::<Vec<_>>(),
            vec!["ship.speed"],
            "nothing unbound, nothing of identity"
        );
    }

    #[test]
    fn crime_stat_waits_for_its_switch() {
        let p = project_panel(&panel(
            json!([{"kind": "readout", "at": [0, 0, 24, 24], "signal": "game.crime_stat"}]),
        ))
        .unwrap();
        assert!(!served_ids(&p, PanelPrivacy::default()).contains("game.crime_stat"));
        assert!(served_ids(&p, PanelPrivacy { crime_stat: true }).contains("game.crime_stat"));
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
    fn looks_and_sources() {
        let l = project_look(&json!({"format": "starorg-codex-look", "version": 1, "name": "N", "colour": {"bg": "#000000", "evil": "url(x)"}, "frame": {"rail_colors": ["#112233", "javascript:1"]}, "script": 1})).unwrap();
        assert_eq!(l["colour"]["bg"], "#000000");
        assert!(l["colour"].get("evil").is_none());
        assert_eq!(l["frame"]["rail_colors"], json!(["#112233"]));
        assert!(l.get("script").is_none());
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
}
