//! Resolved control states: `action_state_map.json` + one raw frame -> what each mapped
//! action's button shows (a port of sc-telemetry `controlstate.py`, itself a port of the
//! OpenDeck plugin's `actionstate.js`; docs/telemetry/action-state-map.md there).
//!
//! - The map is embedded byte for byte from sc-telemetry (`data/action_state_map.json`, 35
//!   groups, 100 mapped actions, 25 stateless patterns) and parsed into a typed model.
//! - Pure: map + frame + ship capabilities in, plain views out. Reading state never sends an
//!   action, and nothing here does I/O.
//! - The source carries a JavaScript emulation layer (truthiness, `String()`, junk-tolerant
//!   map reading) only to stay byte-identical with `actionstate.js`. That layer is not ported
//!   (sc-telemetry port decision 8): the typed map rejects junk at parse time, and parity is
//!   held by golden vectors generated once from `actionstate.js` (`golden.json`, tests). Only
//!   the number formatting a label needs is kept ([`number_text`], [`to_fixed`]).
//! - `caution` marks the state the pilot normally does not want (gear down in flight, doors
//!   open, shields off). It outranks `lit`: the tone a button gets is
//!   caution > lit > state tone (warn / crit) > pending (warn) > muted.
//! - Resolution order: no frame -> `NO DATA`; no vehicle (for a vehicle path or a
//!   capability-gated action) -> `NO SHIP`; game data says the ship lacks the capability ->
//!   `NO <CAP>`; field absent -> the group's `absent_label` or `N/A`; else the state's label.
//!   A gated action stays pressable: the label is information, not a lock (decision 10).

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

/// The map, exactly as sc-telemetry ships it (commit 9d74f91).
pub const MAP_JSON: &str = include_str!("../../data/action_state_map.json");

/// Longest button text, in characters.
pub const TEXT_MAX: usize = 24;

/// Operator modes the game answers OK to even on ships without the hardware: gated by game
/// data ([`CapLookup`]). `v_set_flight_mode` is never gated.
pub const MODE_CAP: &[(&str, &str)] = &[
    ("v_set_mining_mode", "mining"),
    ("v_set_salvage_mode", "salvage"),
    ("v_set_refuel_mode", "refuel"),
    ("v_set_scan_mode", "scan"),
    ("v_set_quantum_mode", "quantum"),
    ("v_set_guns_mode", "guns"),
];

/// Path roots that need a vehicle (`^(vehicle|weapons|turret|force_feedback)\.`).
const VEHICLE_ROOTS: &[&str] = &["vehicle.", "weapons.", "turret.", "force_feedback."];

const ANNUNCIATOR_PREFIX: &str = "ANNUNCIATOR_STATE_";
const MASTER_PREFIX: &str = "VEHICLE_MASTER_MODE_";
const MASTER_PATH: &str = "vehicle.state.master_mode.mode";

fn ann_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "NOMINAL" => "NOM",
        "OFF" => "OFF",
        "MINOR_ON" => "MINOR",
        "MINOR_FLASHING" => "MINOR!",
        "MAJOR_ON" => "MAJOR",
        "MAJOR_FLASHING" => "MAJOR!",
        _ => return None,
    })
}

/// The capability an operator-mode action needs, if any.
pub fn mode_cap(action: &str) -> Option<&'static str> {
    MODE_CAP.iter().find(|(a, _)| *a == action).map(|(_, c)| *c)
}

// ---- the map -----------------------------------------------------------------------------

/// `action_state_map.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionStateMap {
    #[serde(rename = "$comment")]
    pub comment: String,
    pub version: u32,
    pub groups: Vec<Group>,
    /// Actions (or `prefix*` globs) that have no state to show.
    pub stateless: Vec<String>,
    pub semantics: BTreeMap<String, String>,
}

/// How a group's field is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bool,
    Enum,
    /// `{enabled, active}`: active -> ON, enabled only -> ARMED, else OFF.
    Availability,
    Annunciator,
    Value,
    /// Any element of a `[*]` fan-out is `true`.
    AnyBool,
}

/// `labels`: `[off, on]` for two-state kinds, key -> label for enums.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Labels {
    List(Vec<String>),
    Map(BTreeMap<String, String>),
}

/// Which state is the unwanted one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CautionWhen {
    On,
    Off,
}

/// `caution_unless: {path, equals}`: no caution while the frame value at `path` equals
/// `equals` (strict: same JSON type, numbers by value).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CautionUnless {
    pub path: String,
    /// `None` when the key is missing (then the rule is ignored); `Some(Null)` for `null`.
    #[serde(default, deserialize_with = "present")]
    pub equals: Option<Value>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// `sub: {path, false_label}`: appends ` · LABEL` (and marks the state pending) while the
/// frame value at `path` is `false` (`NAV · SPOOLING`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sub {
    pub path: String,
    pub false_label: String,
}

/// What an action does to its group's state (`semantics` in the map).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Semantic {
    Toggle,
    On,
    Off,
    Cycle,
    Show,
}

/// `active_when`: a bool compares `on`, a string compares the enum key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ActiveWhen {
    Bool(bool),
    Key(String),
}

/// One action's entry in a group.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ActionSpec {
    Semantic(Semantic),
    ActiveWhen { active_when: ActiveWhen },
}

/// One group: a telemetry field and the actions that change it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    #[serde(default)]
    pub path: Option<String>,
    /// Path per master mode (key = mode minus `VEHICLE_MASTER_MODE_`).
    #[serde(default)]
    pub path_by_master: Option<BTreeMap<String, String>>,
    /// Read when `path` is missing or null.
    #[serde(default)]
    pub alt_path: Option<String>,
    pub kind: Kind,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub labels: Option<Labels>,
    /// Enum keys that count as "on".
    #[serde(default)]
    pub on: Option<Vec<String>>,
    #[serde(default)]
    pub invert: bool,
    #[serde(default)]
    pub caution: Option<CautionWhen>,
    #[serde(default)]
    pub caution_unless: Option<CautionUnless>,
    /// In map order.
    #[serde(deserialize_with = "ordered_actions")]
    pub actions: Vec<(String, ActionSpec)>,
    #[serde(default)]
    pub sub: Option<Sub>,
    #[serde(default)]
    pub absent_label: Option<String>,
    #[serde(default)]
    pub known_issue: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The field was seen changing in real recordings (the action-to-field link itself is
    /// inferred from names for all but `v_lights`).
    pub verified: bool,
}

fn ordered_actions<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, ActionSpec)>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Vec<(String, ActionSpec)>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object of action name -> spec")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some((k, v)) = m.next_entry::<String, ActionSpec>()? {
                out.push((k, v));
            }
            Ok(out)
        }
    }
    d.deserialize_map(V)
}

impl ActionStateMap {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// `stateless` glob: `prefix*` or an exact name.
pub fn glob_match(pat: &str, name: &str) -> bool {
    match pat.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pat == name,
    }
}

/// The map indexed by action name (map order kept).
#[derive(Debug, Clone)]
pub struct Index {
    pub map: ActionStateMap,
    /// (action name, group index, action index in the group), map order.
    entries: Vec<(String, usize, usize)>,
    by_name: HashMap<String, usize>,
}

impl Index {
    /// Every mapped action that no `stateless` pattern covers.
    pub fn new(map: ActionStateMap) -> Self {
        let mut entries = Vec::new();
        let mut by_name = HashMap::new();
        for (gi, g) in map.groups.iter().enumerate() {
            for (ai, (name, _)) in g.actions.iter().enumerate() {
                if map.stateless.iter().any(|p| glob_match(p, name)) {
                    continue;
                }
                // a later group with the same action wins, like the source's dict
                match by_name.get(name) {
                    Some(&i) => entries[i] = (name.clone(), gi, ai),
                    None => {
                        by_name.insert(name.clone(), entries.len());
                        entries.push((name.clone(), gi, ai));
                    }
                }
            }
        }
        Self {
            map,
            entries,
            by_name,
        }
    }

    /// The mapped action names, map order.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(n, _, _)| n.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The group and spec of a mapped action.
    pub fn get(&self, name: &str) -> Option<(&Group, &ActionSpec)> {
        let &(_, gi, ai) = self.entries.get(*self.by_name.get(name)?)?;
        let g = &self.map.groups[gi];
        Some((g, &g.actions[ai].1))
    }

    /// Whether the map lists the action as having no state.
    pub fn is_stateless(&self, name: &str) -> bool {
        self.map.stateless.iter().any(|p| glob_match(p, name))
    }
}

/// The embedded map, parsed once.
pub fn embedded() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        Index::new(
            ActionStateMap::parse(MAP_JSON).expect("the embedded action_state_map.json parses"),
        )
    })
}

// ---- reading a frame ---------------------------------------------------------------------

/// What a path finds: nothing (JS `undefined`), one value, or a `[*]` fan-out.
#[derive(Debug, Clone, PartialEq)]
pub enum Got<'a> {
    Missing,
    One(Cow<'a, Value>),
    Many(Vec<Got<'a>>),
}

impl Got<'_> {
    fn value(&self) -> Option<&Value> {
        match self {
            Got::One(v) => Some(v),
            _ => None,
        }
    }

    fn is_missing_or_null(&self) -> bool {
        matches!(self, Got::Missing) || matches!(self.value(), Some(Value::Null))
    }
}

fn index_of(p: &str) -> Option<usize> {
    let ok =
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'));
    ok.then(|| p.parse().ok()).flatten()
}

/// Dotted path into a frame: object keys, array indexes and `length`; `a.b[*].c` fans out
/// over every element of `b`.
pub fn get_path<'a>(obj: &'a Value, path: &str) -> Got<'a> {
    if path.is_empty() {
        return Got::Missing;
    }
    let parts: Vec<&str> = path.split('.').collect();
    let mut cur = obj;
    for (i, p) in parts.iter().enumerate() {
        if !(cur.is_object() || cur.is_array()) {
            return Got::Missing;
        }
        if let Some(name) = p.strip_suffix("[*]") {
            let Some(Value::Array(list)) = child(cur, name) else {
                return Got::Missing;
            };
            let rest = parts[i + 1..].join(".");
            return Got::Many(
                list.iter()
                    .map(|x| {
                        if rest.is_empty() {
                            Got::One(Cow::Borrowed(x))
                        } else {
                            get_path(x, &rest)
                        }
                    })
                    .collect(),
            );
        }
        if let (Value::Array(a), "length") = (cur, *p) {
            return if i + 1 == parts.len() {
                Got::One(Cow::Owned(Value::from(a.len())))
            } else {
                Got::Missing
            };
        }
        match child(cur, p) {
            Some(v) => cur = v,
            None => return Got::Missing,
        }
    }
    Got::One(Cow::Borrowed(cur))
}

fn child<'a>(cur: &'a Value, p: &str) -> Option<&'a Value> {
    match cur {
        Value::Object(o) => o.get(p),
        Value::Array(a) => a.get(index_of(p)?),
        _ => None,
    }
}

fn strip<'s>(v: &'s str, prefix: Option<&str>) -> &'s str {
    match prefix {
        Some(p) if !p.is_empty() => v.strip_prefix(p).unwrap_or(v),
        _ => v,
    }
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|s| !s.is_empty())
}

/// The telemetry path a group reads right now (`path_by_master` picks by NAV / SCM; `None`
/// when no path applies).
pub fn group_path<'g>(g: &'g Group, f: &Value) -> Option<&'g str> {
    if let Some(pbm) = &g.path_by_master {
        let got = get_path(f, MASTER_PATH);
        let key = match got.value()? {
            Value::String(s) => strip(s, Some(MASTER_PREFIX)).to_owned(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        return pbm.get(&key).map(String::as_str).filter(|s| !s.is_empty());
    }
    non_empty(&g.path)
}

fn read_group<'a>(g: &Group, f: &'a Value) -> Got<'a> {
    let v = group_path(g, f).map_or(Got::Missing, |p| get_path(f, p));
    match non_empty(&g.alt_path) {
        Some(alt) if v.is_missing_or_null() => get_path(f, alt),
        _ => v,
    }
}

// ---- number text -------------------------------------------------------------------------

/// A finite number as text, the shortest form that reads back (`3`, `0.5`, `1e-7`, `1e+21`;
/// `-0` reads `0`), as a JavaScript `String(number)` would write it.
pub fn number_text(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if v < 0.0 { "-" } else { "" };
    let e = format!("{:e}", v.abs());
    let (mant, exp) = e.split_once('e').expect("LowerExp has an exponent");
    let exp: i32 = exp.parse().expect("LowerExp exponent is a number");
    let ds: String = mant.chars().filter(|c| *c != '.').collect();
    let k = ds.len() as i32;
    let n = exp + 1; // value = 0.<ds> * 10^n
    let body = if k <= n && n <= 21 {
        format!("{ds}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &ds[..n as usize], &ds[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{ds}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let mant = if k == 1 {
            ds.clone()
        } else {
            format!("{}.{}", &ds[..1], &ds[1..])
        };
        format!("{mant}e{}{}", if e >= 0 { '+' } else { '-' }, e.abs())
    };
    format!("{sign}{body}")
}

/// `v` with `d` decimals, rounding the exact binary value half away from zero (`12.25` ->
/// `12.3`), like JavaScript's `toFixed`; a negative value keeps its sign (`-0.0`).
pub fn to_fixed(v: f64, d: usize) -> String {
    if !v.is_finite() || v.abs() >= 1e21 {
        return number_text(v);
    }
    // 1100 decimals hold the exact value of every f64 (at most 1074 fraction digits).
    let exact = format!("{:.1100}", v.abs());
    let (int, frac) = exact.split_once('.').expect("fixed form has a point");
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().take(d)).collect();
    if frac.as_bytes()[d] >= b'5' {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - d;
    let mut s = String::from_utf8(digits[..int_len].to_vec()).expect("ascii digits");
    if d > 0 {
        s.push('.');
        s.push_str(std::str::from_utf8(&digits[int_len..]).expect("ascii digits"));
    }
    if v < 0.0 { format!("-{s}") } else { s }
}

/// Nearest integer, ties toward +infinity (JavaScript `Math.round`).
fn round_half_up(x: f64) -> f64 {
    let r = x.floor();
    if x - r >= 0.5 { r + 1.0 } else { r }
}

/// A value label: `format` with `{v}` / `{v:.Nf}` placeholders, or one decimal without one.
pub fn fmt_value(format: Option<&str>, v: f64) -> String {
    let Some(fmt) = format.filter(|f| !f.is_empty()) else {
        return number_text(round_half_up(v * 10.0) / 10.0);
    };
    let mut out = String::new();
    let mut rest = fmt;
    while let Some(i) = rest.find("{v") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 2..];
        if let Some(after) = tail.strip_prefix('}') {
            out.push_str(&number_text(v));
            rest = after;
            continue;
        }
        let spec = tail.strip_prefix(":.").and_then(|t| {
            let n = t.bytes().take_while(u8::is_ascii_digit).count();
            let after = t[n..].strip_prefix("f}")?;
            (n > 0).then(|| (t[..n].parse::<usize>().ok(), after))
        });
        match spec {
            Some((Some(d), after)) => {
                out.push_str(&to_fixed(v, d));
                rest = after;
            }
            _ => {
                out.push_str("{v");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---- state -------------------------------------------------------------------------------

/// Colour class of a button. Text is always present; the tone only adds to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// The action matches the current state.
    Lit,
    Muted,
    /// No state: no data, no ship, field absent, capability missing.
    Na,
    Warn,
    Crit,
    /// A state the pilot normally does not want.
    Caution,
}

/// A group's state in one frame (`None` from [`state_for`] = unknown).
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub on: Option<bool>,
    pub key: Option<String>,
    pub label: String,
    /// Annunciator tone (`warn` / `crit`).
    pub tone: Option<Tone>,
    /// `sub` reports the state is still settling (`NAV · SPOOLING`).
    pub pending: bool,
    /// Kind `value`: the number.
    pub value: Option<f64>,
}

fn list_label(labels: Option<&Labels>, i: usize) -> String {
    match labels {
        Some(Labels::List(l)) => l.get(i).cloned().unwrap_or_else(|| "undefined".into()),
        _ => ["OFF", "ON"][i].into(),
    }
}

/// Group + frame -> its state, or `None` when the field is absent or unknown.
pub fn state_for(g: &Group, f: &Value) -> Option<State> {
    if f.is_null() {
        return None;
    }
    let v = read_group(g, f);
    let list = match &g.labels {
        Some(l @ Labels::List(_)) => Some(l),
        _ => None,
    };
    let pair = |on: bool| State {
        on: Some(on),
        key: Some(if on { "ON" } else { "OFF" }.into()),
        label: list_label(list, usize::from(on)),
        tone: None,
        pending: false,
        value: None,
    };
    let mut st = match g.kind {
        Kind::Bool => {
            let Some(Value::Bool(b)) = v.value() else {
                return None;
            };
            pair(if g.invert { !b } else { *b })
        }
        Kind::Enum => {
            let Some(Value::String(s)) = v.value() else {
                return None;
            };
            let key = strip(s, g.prefix.as_deref());
            if key.is_empty() || key == "UNSPECIFIED" {
                return None;
            }
            let label = match &g.labels {
                Some(Labels::Map(m)) => m.get(key).cloned(),
                _ => None,
            };
            State {
                on: g.on.as_ref().map(|on| on.iter().any(|k| k == key)),
                key: Some(key.to_owned()),
                label: label.unwrap_or_else(|| key.replace('_', " ")),
                tone: None,
                pending: false,
                value: None,
            }
        }
        Kind::Availability => {
            let Some(Value::Object(o)) = v.value() else {
                return None;
            };
            let (en, ac) = (o.get("enabled"), o.get("active"));
            if !matches!(en, Some(Value::Bool(_))) && !matches!(ac, Some(Value::Bool(_))) {
                return None;
            }
            let en = en == Some(&Value::Bool(true));
            let ac = ac == Some(&Value::Bool(true));
            if g.invert {
                pair(!en)
            } else {
                let key = if ac {
                    "ON"
                } else if en {
                    "ARMED"
                } else {
                    "OFF"
                };
                let label = match (key, list) {
                    ("ON", Some(_)) => list_label(list, 1),
                    ("OFF", Some(_)) => list_label(list, 0),
                    _ => key.into(),
                };
                State {
                    on: Some(en || ac),
                    key: Some(key.into()),
                    label,
                    tone: None,
                    pending: false,
                    value: None,
                }
            }
        }
        Kind::Annunciator => {
            let Some(Value::String(s)) = v.value() else {
                return None;
            };
            let key = strip(s, Some(ANNUNCIATOR_PREFIX));
            if key.is_empty() || key == "UNSPECIFIED" {
                return None;
            }
            State {
                on: Some(key != "OFF"),
                key: Some(key.to_owned()),
                label: ann_label(key).map_or_else(|| key.replace('_', " "), str::to_owned),
                tone: if key.starts_with("MAJOR") {
                    Some(Tone::Crit)
                } else if key.starts_with("MINOR") {
                    Some(Tone::Warn)
                } else {
                    None
                },
                pending: false,
                value: None,
            }
        }
        Kind::Value => {
            // finite and below 1e30: the game's FLT_MAX sentinel means "absent"
            let n = v
                .value()
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite() && n.abs() < 1e30)?;
            State {
                on: None,
                key: None,
                label: fmt_value(g.format.as_deref(), n),
                tone: None,
                pending: false,
                value: Some(n),
            }
        }
        Kind::AnyBool => {
            let Got::Many(items) = &v else {
                return None;
            };
            pair(items.iter().any(|x| x.value() == Some(&Value::Bool(true))))
        }
    };
    if let Some(sub) = &g.sub
        && !sub.path.is_empty()
        && !sub.false_label.is_empty()
        && get_path(f, &sub.path).value() == Some(&Value::Bool(false))
    {
        st.label = format!("{} · {}", st.label, sub.false_label);
        st.pending = true;
    }
    Some(st)
}

/// Is the button "lit" (its action matches the current state)?
pub fn lit_for(spec: &ActionSpec, st: &State) -> bool {
    match spec {
        ActionSpec::ActiveWhen {
            active_when: ActiveWhen::Bool(w),
        } => st.on == Some(*w),
        ActionSpec::ActiveWhen {
            active_when: ActiveWhen::Key(w),
        } => st.key.as_deref() == Some(w.as_str()),
        ActionSpec::Semantic(Semantic::Toggle | Semantic::On) => st.on == Some(true),
        ActionSpec::Semantic(Semantic::Off) => st.on == Some(false),
        ActionSpec::Semantic(Semantic::Cycle | Semantic::Show) => false,
    }
}

/// Strict equality of two JSON values (JavaScript `===`): same type, numbers by value
/// (`1` and `1.0` are equal), objects and arrays never.
pub fn strict_equals(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Null, Value::Null) => true,
        _ => false,
    }
}

/// `caution_unless`: the map's caution does not apply while the frame value equals `equals`.
pub fn caution_suppressed(g: &Group, frame: Option<&Value>) -> bool {
    let Some(CautionUnless {
        path,
        equals: Some(want),
    }) = &g.caution_unless
    else {
        return false;
    };
    let Some(f) = frame else { return false };
    get_path(f, path)
        .value()
        .is_some_and(|v| strict_equals(v, want))
}

/// A key's own highlighting choice (OpenDeck keys); the app uses [`Alert::Auto`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alert {
    /// The map's `caution` and its `caution_unless`.
    #[default]
    Auto,
    /// Caution while on, whatever the map says.
    On,
    /// Caution while off.
    Off,
    /// No highlighting.
    Never,
}

/// Is this state one the player normally does not want?
pub fn caution_for(g: &Group, st: &State, alert: Alert, frame: Option<&Value>) -> bool {
    let Some(on) = st.on else { return false };
    let want = match alert {
        Alert::On => Some(CautionWhen::On),
        Alert::Off => Some(CautionWhen::Off),
        Alert::Never => None,
        Alert::Auto if caution_suppressed(g, frame) => return false,
        Alert::Auto => g.caution,
    };
    match want {
        Some(CautionWhen::On) => on,
        Some(CautionWhen::Off) => !on,
        None => false,
    }
}

// ---- a group on its own ------------------------------------------------------------------

/// The path that decides whether a group needs a vehicle: the one it reads now, else its
/// plain path, else the first of its per-mode paths.
fn shown_path<'g>(g: &'g Group, f: &Value) -> &'g str {
    group_path(g, f)
        .or_else(|| non_empty(&g.path))
        .or_else(|| {
            g.path_by_master
                .as_ref()?
                .values()
                .next()
                .map(String::as_str)
        })
        .unwrap_or("")
}

fn has_vehicle(f: &Value) -> bool {
    matches!(f.get("vehicle"), Some(Value::Object(_) | Value::Array(_)))
}

fn reads_vehicle(path: &str) -> bool {
    VEHICLE_ROOTS.iter().any(|r| path.starts_with(r))
}

/// A group's state without an action: what the signal bus publishes for it. The same rules
/// as [`action_state`], minus what belongs to one button (lit, the capability gate, the
/// button text).
#[derive(Debug, Clone, PartialEq)]
pub enum GroupState {
    /// No frame.
    NoData,
    /// The group reads a vehicle field and the player is in none.
    NoShip,
    /// The frame has no usable value at the group's path.
    Absent,
    Known {
        state: State,
        /// The map's caution rule ([`Alert::Auto`]).
        caution: bool,
    },
}

pub fn group_state(g: &Group, frame: Option<&Value>) -> GroupState {
    let Some(f) = frame.filter(|f| !f.is_null()) else {
        return GroupState::NoData;
    };
    if !has_vehicle(f) && reads_vehicle(shown_path(g, f)) {
        return GroupState::NoShip;
    }
    match state_for(g, f) {
        Some(state) => {
            let caution = caution_for(g, &state, Alert::Auto, Some(f));
            GroupState::Known { state, caution }
        }
        None => GroupState::Absent,
    }
}

// ---- views -------------------------------------------------------------------------------

/// Ship capabilities from game data, by name (`mining`, `salvage`, ...). `None` = not known.
pub trait CapLookup {
    fn cap(&self, name: &str) -> Option<bool>;
}

impl CapLookup for BTreeMap<String, bool> {
    fn cap(&self, name: &str) -> Option<bool> {
        self.get(name).copied()
    }
}

impl CapLookup for HashMap<String, bool> {
    fn cap(&self, name: &str) -> Option<bool> {
        self.get(name).copied()
    }
}

/// Why a button shows no state.
pub mod reason {
    pub const NO_DATA: &str = "no data";
    pub const NO_SHIP: &str = "no ship";
    pub const ABSENT: &str = "absent";
}

/// What one action's button shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionView {
    /// At most [`TEXT_MAX`] characters.
    pub text: String,
    pub tone: Tone,
    pub lit: bool,
    pub caution: bool,
    /// The group's field was never seen changing in a recording.
    pub unverified: bool,
    /// Group id, empty for a gated action without a map entry.
    pub group: String,
    /// Two-state groups: on or off; `None` for values, cycles and unknown states.
    pub on: Option<bool>,
    /// `no data`, `no ship`, `no <cap>` or `absent`; `None` when the state is known.
    pub reason: Option<String>,
    /// The missing capability (`mining`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nocap: Option<String>,
}

/// The view of one action, or `None` when the action has no state mapping (and no
/// capability gate that applies).
pub fn action_state(
    index: &Index,
    name: &str,
    frame: Option<&Value>,
    caps: Option<&dyn CapLookup>,
    alert: Alert,
) -> Option<ActionView> {
    let m = index.get(name);
    let cap = mode_cap(name);
    let lacks = cap.is_some_and(|c| caps.and_then(|k| k.cap(c)) == Some(false));
    if m.is_none() && !lacks {
        return None;
    }
    let g = m.map(|(g, _)| g);
    let unverified = g.is_some_and(|g| !g.verified);
    let view = |text: &str, tone, lit, caution, on, reason: Option<String>| ActionView {
        text: text.chars().take(TEXT_MAX).collect(),
        tone,
        lit,
        caution,
        unverified,
        group: g.map(|g| g.id.clone()).unwrap_or_default(),
        on,
        reason,
        nocap: None,
    };
    let Some(f) = frame.filter(|f| !f.is_null()) else {
        return Some(view(
            "NO DATA",
            Tone::Na,
            false,
            false,
            None,
            Some(reason::NO_DATA.into()),
        ));
    };
    let path = g.map_or("", |g| shown_path(g, f));
    if !has_vehicle(f) && (cap.is_some() || reads_vehicle(path)) {
        return Some(view(
            "NO SHIP",
            Tone::Na,
            false,
            false,
            None,
            Some(reason::NO_SHIP.into()),
        ));
    }
    if lacks {
        let cap = cap.expect("lacks implies a capability");
        let mut v = view(
            &format!("NO {}", cap.to_uppercase()),
            Tone::Na,
            false,
            false,
            None,
            Some(format!("no {cap}")),
        );
        v.unverified = false;
        v.nocap = Some(cap.into());
        return Some(v);
    }
    let (g, spec) = m.expect("an unmapped action returned above");
    let Some(st) = state_for(g, f) else {
        let label = non_empty(&g.absent_label).unwrap_or("N/A");
        return Some(view(
            label,
            Tone::Na,
            false,
            false,
            None,
            Some(reason::ABSENT.into()),
        ));
    };
    let lit = lit_for(spec, &st);
    let caution = caution_for(g, &st, alert, Some(f));
    // an unwanted state outranks "lit": DOORS OPEN is amber even on the key that opened them
    let tone = if caution {
        Tone::Caution
    } else if lit {
        Tone::Lit
    } else if let Some(t) = st.tone {
        t
    } else if st.pending {
        Tone::Warn
    } else {
        Tone::Muted
    };
    Some(view(&st.label, tone, lit && !caution, caution, st.on, None))
}

/// One entry of the control-states list (the bridge's `/api/control-states` shape).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlState {
    pub action_name: String,
    pub group: String,
    pub text: String,
    pub tone: Tone,
    pub on: Option<bool>,
    pub lit: bool,
    pub caution: bool,
    pub verified: bool,
    /// False with no data, no ship, the field absent or the capability missing.
    pub available: bool,
    pub reason: Option<String>,
}

/// Every mapped action, map order.
pub fn control_states(
    index: &Index,
    frame: Option<&Value>,
    caps: Option<&dyn CapLookup>,
) -> Vec<ControlState> {
    index
        .actions()
        .filter_map(|name| {
            let v = action_state(index, name, frame, caps, Alert::Auto)?;
            Some(ControlState {
                action_name: name.to_owned(),
                group: v.group,
                text: v.text,
                tone: v.tone,
                on: v.on,
                lit: v.lit,
                caution: v.caution,
                verified: !v.unverified,
                available: v.reason.is_none(),
                reason: v.reason,
            })
        })
        .collect()
}

/// What the UI shows about a group besides its state: the `?` marker, notes, known issues.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupInfo {
    pub id: String,
    pub kind: Kind,
    pub verified: bool,
    pub note: Option<String>,
    pub known_issue: Option<String>,
}

/// Every group, map order.
pub fn group_infos(index: &Index) -> Vec<GroupInfo> {
    index
        .map
        .groups
        .iter()
        .map(|g| GroupInfo {
            id: g.id.clone(),
            kind: g.kind,
            verified: g.verified,
            note: g.note.clone(),
            known_issue: g.known_issue.clone(),
        })
        .collect()
}

// ---- the app's view ----------------------------------------------------------------------

/// No frame for longer than this: the states read `NO DATA` (sc-telemetry `STALE_S`).
pub const STALE_S: f64 = 3.0;

/// Every mapped action resolved against the latest frame, for the Actions panel (and the
/// bridge's `/api/control-states`, whose `controls` / `frame_age_s` / `stale` it keeps).
/// Asked for on its own, never pushed with each frame: it is several times a snapshot's size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlStatesView {
    pub controls: Vec<ControlState>,
    /// Map order: the `?` marker, notes and known issues per group.
    pub groups: Vec<GroupInfo>,
    /// Seconds since the latest frame, one decimal; `None` before the first.
    pub frame_age_s: Option<f64>,
    /// No frame, or none for over [`STALE_S`]: every state reads `NO DATA`.
    pub stale: bool,
    /// Game data knew the ship class (capability labels such as `NO MINING` need it).
    pub caps_known: bool,
}

/// The ship class of a frame (`vehicle.state.class_name`), if it names one.
pub fn class_name(frame: &Value) -> Option<&str> {
    frame
        .pointer("/vehicle/state/class_name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The view for the latest frame (`None` before the first) seen `age_s` seconds ago, with
/// the ship's capabilities when game data knows its class.
pub fn view(
    index: &Index,
    latest: Option<(&Value, f64)>,
    caps: Option<&dyn CapLookup>,
) -> ControlStatesView {
    let age = latest.map(|(_, a)| a.max(0.0));
    let frame = latest.filter(|(_, a)| *a <= STALE_S).map(|(f, _)| f);
    ControlStatesView {
        controls: control_states(index, frame, caps),
        groups: group_infos(index),
        frame_age_s: age.map(|a| (a * 10.0).round() / 10.0),
        stale: frame.is_none(),
        caps_known: caps.is_some(),
    }
}
