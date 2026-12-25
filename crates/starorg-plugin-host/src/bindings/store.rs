//! Stored bindings: the `[devices]` table of `profile.toml` (spec section 8, task D8).
//!
//! - Closed kind (threat model R29): in P3 a binding joins a signal to an output and nothing
//!   else. A key that names an action, an input or another kind ([`ACTION_KEYS`]) anywhere
//!   in `[devices]`, at any depth, fails the whole load; it is never kept and never skipped
//!   silently.
//! - Format 1 is an allowlist at every level (table, device, binding, rule, when): a key it
//!   does not list is dropped with a warning and never written back.
//! - Limits on read: 32 devices, 256 bindings a device, 16 rules a map, labels 64 characters.
//!   An entry over a limit or of a wrong type is skipped with a warning; the rest loads. A
//!   skipped entry is written back with its listed keys only, so no user data of this format
//!   is lost by a save. A second device with an id already listed is skipped the same way.
//! - Sparse on write: a key at its default is not written, a device with no bindings and no
//!   options is removed, an empty `[devices]` is removed.
//! - `format`: the version of this table. A higher one loads read-only and is never written.

use std::str::FromStr;

use starorg_devices::{DeviceId, OutputId, Rgb8};
use starorg_signals::{Source, Sources};

/// The `format` this build reads and writes.
pub const DEVICES_FORMAT: i64 = 1;
pub const MAX_DEVICES: usize = 32;
pub const MAX_BINDINGS: usize = 256;
pub const MAX_RULES: usize = 16;
pub const MAX_LABEL: usize = 64;

/// Keys that would make an entry something other than signal to output (R29). Refused at any
/// depth of `[devices]`.
pub const ACTION_KEYS: &[&str] = &[
    "action", "actions", "press", "input", "inputs", "kind", "trigger", "hold_ms",
];

/// The keys format 1 knows, per level. Anything else is dropped with a warning.
const TABLE_KEYS: &[&str] = &["format", "device"];
const DEVICE_KEYS: &[&str] = &["id", "label", "idle", "accept", "binding"];
const BINDING_KEYS: &[&str] = &["output", "signal", "enabled", "priority", "map"];
const RULE_KEYS: &[&str] = &["when", "show", "blink"];
const WHEN_KEYS: &[&str] = &["state", "below", "at_least"];

/// What a device shows while the game is not running or the stream is not up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Idle {
    /// The device's own colours (default).
    #[default]
    Release,
    /// Dark.
    Off,
}

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    /// A state key, for example `DOWN`.
    State(String),
    Caution,
    /// N/A, NO DATA, NO SHIP.
    NoValue,
    /// An alert is active.
    Active,
    Below(f64),
    AtLeast(f64),
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Colour(Rgb8),
    Off,
    Release,
    /// Nothing to say now: the next binding on the output decides.
    Pass,
    /// The signal's value, scaled to the output's steps.
    Level,
    /// The signal's value or label, cut to the output's width.
    Text,
}

/// 1 Hz and 2 Hz, 50 % on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Blink {
    #[default]
    None,
    Slow,
    Fast,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub when: When,
    pub show: Show,
    pub blink: Blink,
}

/// One signal on one output. `signal` is kept as written: an id this build does not know is
/// skipped by the engine and kept in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub output: OutputId,
    pub signal: String,
    pub enabled: bool,
    /// `None`: the signal's default.
    pub priority: Option<i16>,
    /// `None`: the signal's defaults.
    pub map: Option<Vec<Rule>>,
}

impl Binding {
    /// A binding made in one click: defaults, no map.
    pub fn new(output: OutputId, signal: &str) -> Binding {
        Binding {
            output,
            signal: signal.to_string(),
            enabled: true,
            priority: None,
            map: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceEntry {
    pub id: DeviceId,
    pub label: Option<String>,
    pub idle: Idle,
    /// Sources whose values light this device. Default: the game only.
    pub accept: Sources,
    pub bindings: Vec<Binding>,
    /// Bindings skipped on load, written back as they were.
    skipped: Vec<toml::Value>,
}

impl DeviceEntry {
    pub fn new(id: DeviceId) -> DeviceEntry {
        DeviceEntry {
            id,
            label: None,
            idle: Idle::Release,
            accept: Sources::GAME,
            bindings: Vec::new(),
            skipped: Vec::new(),
        }
    }
}

/// The `[devices]` table.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DevicesTable {
    pub format: i64,
    pub devices: Vec<DeviceEntry>,
    /// Written by a newer build (`format` above [`DEVICES_FORMAT`]) or unreadable `format`:
    /// shown, never written.
    pub read_only: bool,
    skipped: Vec<toml::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    /// R29: an entry that is not signal to output.
    #[error("device {device}{}: `{key}` is not allowed: a binding joins a signal to a light and nothing else", .binding.map(|b| format!(", binding {b}")).unwrap_or_default())]
    ActionEntry {
        device: usize,
        binding: Option<usize>,
        key: String,
    },
    #[error("[devices] is not a table")]
    NotATable,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("these lights were set up in a newer version and cannot be changed here")]
pub struct ReadOnly;

/// An [`ACTION_KEYS`] key anywhere under `v`, at any depth.
fn action_key_in(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::Table(t) => action_key(t),
        toml::Value::Array(a) => a.iter().find_map(action_key_in),
        _ => None,
    }
}

fn action_key(t: &toml::Table) -> Option<String> {
    ACTION_KEYS
        .iter()
        .find(|k| t.contains_key(**k))
        .map(|k| (*k).to_string())
        .or_else(|| t.values().find_map(action_key_in))
}

/// The keys of `t` that `allowed` does not list, sorted.
fn unknown(t: &toml::Table, allowed: &[&str]) -> Vec<String> {
    t.keys()
        .filter(|k| !allowed.contains(&k.as_str()))
        .cloned()
        .collect()
}

/// `v` with only the keys format 1 knows, at every level below a device or a binding: what a
/// skipped entry is written back as.
fn prune(v: &toml::Value, allowed: &[&str]) -> toml::Value {
    let Some(t) = v.as_table() else {
        return v.clone();
    };
    let mut out = toml::Table::new();
    for (k, x) in t {
        if !allowed.contains(&k.as_str()) {
            continue;
        }
        let x = match (
            allowed == DEVICE_KEYS,
            allowed == BINDING_KEYS,
            k.as_str(),
            x,
        ) {
            (true, _, "binding", toml::Value::Array(a)) => {
                toml::Value::Array(a.iter().map(|b| prune(b, BINDING_KEYS)).collect())
            }
            (_, true, "map", toml::Value::Array(a)) => {
                toml::Value::Array(a.iter().map(|r| prune(r, RULE_KEYS)).collect())
            }
            _ if allowed == RULE_KEYS && k == "when" => prune(x, WHEN_KEYS),
            _ => x.clone(),
        };
        out.insert(k.clone(), x);
    }
    toml::Value::Table(out)
}

fn one_line(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn source_name(s: Source) -> &'static str {
    match s {
        Source::Game => "game",
        Source::Replay => "replay",
        Source::Mock => "mock",
    }
}

const SOURCES: [Source; 3] = [Source::Game, Source::Replay, Source::Mock];

fn parse_when(v: &toml::Value) -> Result<When, String> {
    let num = |v: &toml::Value| match v {
        toml::Value::Float(f) if f.is_finite() => Ok(*f),
        toml::Value::Integer(i) => Ok(*i as f64),
        _ => Err("a number".to_string()),
    };
    match v {
        toml::Value::String(s) => match s.as_str() {
            "caution" => Ok(When::Caution),
            "no_value" => Ok(When::NoValue),
            "active" => Ok(When::Active),
            "any" => Ok(When::Any),
            _ => Err(format!("unknown when {s:?}")),
        },
        toml::Value::Table(t) if t.len() == 1 => {
            let (k, v) = t.iter().next().expect("one entry");
            match (k.as_str(), v) {
                ("state", toml::Value::String(s)) if !s.is_empty() && one_line(s, 32) => {
                    Ok(When::State(s.clone()))
                }
                ("below", v) => num(v).map(When::Below),
                ("at_least", v) => num(v).map(When::AtLeast),
                _ => Err(format!("unknown when {k:?}")),
            }
        }
        _ => Err("when is a word or a one-key table".into()),
    }
}

fn when_value(w: &When) -> toml::Value {
    let one = |k: &str, v: toml::Value| {
        let mut t = toml::Table::new();
        t.insert(k.into(), v);
        toml::Value::Table(t)
    };
    match w {
        When::State(s) => one("state", toml::Value::String(s.clone())),
        When::Caution => "caution".into(),
        When::NoValue => "no_value".into(),
        When::Active => "active".into(),
        When::Any => "any".into(),
        When::Below(f) => one("below", toml::Value::Float(*f)),
        When::AtLeast(f) => one("at_least", toml::Value::Float(*f)),
    }
}

fn parse_show(s: &str) -> Result<Show, String> {
    Ok(match s {
        "off" => Show::Off,
        "release" => Show::Release,
        "pass" => Show::Pass,
        "level" => Show::Level,
        "text" => Show::Text,
        c => Show::Colour(Rgb8::from_str(c).map_err(|_| format!("unknown show {c:?}"))?),
    })
}

fn show_text(s: Show) -> String {
    match s {
        Show::Colour(c) => c.to_string(),
        Show::Off => "off".into(),
        Show::Release => "release".into(),
        Show::Pass => "pass".into(),
        Show::Level => "level".into(),
        Show::Text => "text".into(),
    }
}

fn parse_rule(v: &toml::Value) -> Result<Rule, String> {
    let t = v.as_table().ok_or("a rule is a table")?;
    if let Some(k) = t
        .keys()
        .find(|k| !["when", "show", "blink"].contains(&k.as_str()))
    {
        return Err(format!("unknown rule key {k:?}"));
    }
    let when = parse_when(t.get("when").ok_or("a rule needs when")?)?;
    let show = parse_show(
        t.get("show")
            .and_then(toml::Value::as_str)
            .ok_or("a rule needs show")?,
    )?;
    let blink = match t.get("blink").map(|b| b.as_str()) {
        None => Blink::None,
        Some(Some("none")) => Blink::None,
        Some(Some("slow")) => Blink::Slow,
        Some(Some("fast")) => Blink::Fast,
        Some(_) => return Err("blink is none, slow or fast".into()),
    };
    Ok(Rule { when, show, blink })
}

fn parse_binding(t: &toml::Table) -> Result<Binding, String> {
    let output = t
        .get("output")
        .and_then(toml::Value::as_str)
        .and_then(OutputId::new)
        .ok_or("output is missing or not an output id")?;
    let signal = t
        .get("signal")
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 64 && s.is_ascii() && one_line(s, 64))
        .ok_or("signal is missing or not an id")?
        .to_string();
    let enabled = match t.get("enabled") {
        None => true,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => return Err("enabled is true or false".into()),
    };
    let priority = match t.get("priority") {
        None => None,
        Some(toml::Value::Integer(i)) => {
            Some(i16::try_from(*i).map_err(|_| "priority is out of range".to_string())?)
        }
        Some(_) => return Err("priority is a whole number".into()),
    };
    let map = match t.get("map") {
        None => None,
        Some(toml::Value::Array(a)) => {
            if a.len() > MAX_RULES {
                return Err(format!("map has {} rules (at most {MAX_RULES})", a.len()));
            }
            Some(a.iter().map(parse_rule).collect::<Result<Vec<_>, _>>()?)
        }
        Some(_) => return Err("map is a list of rules".into()),
    };
    Ok(Binding {
        output,
        signal,
        enabled,
        priority,
        map,
    })
}

/// Loads `[devices]` from a profile table. No table: an empty one. Warnings name entries by
/// position, never by serial.
pub fn load(profile: &toml::Table) -> Result<(DevicesTable, Vec<String>), LoadError> {
    let mut warnings = Vec::new();
    let Some(v) = profile.get("devices") else {
        return Ok((
            DevicesTable {
                format: DEVICES_FORMAT,
                ..DevicesTable::default()
            },
            warnings,
        ));
    };
    let t = v.as_table().ok_or(LoadError::NotATable)?;
    let raw_devices: Vec<toml::Value> = match t.get("device") {
        None => Vec::new(),
        Some(toml::Value::Array(a)) => a.clone(),
        Some(_) => {
            warnings.push("devices.device is not a list: nothing loaded".into());
            Vec::new()
        }
    };
    // R29 first, over every entry at any depth, so a refused entry is never half loaded.
    for (k, x) in t {
        if k == "device" {
            continue;
        }
        if let Some(key) = ACTION_KEYS
            .iter()
            .find(|a| **a == k.as_str())
            .map(|a| (*a).to_string())
            .or_else(|| action_key_in(x))
        {
            return Err(LoadError::ActionEntry {
                device: 0,
                binding: None,
                key,
            });
        }
    }
    for (d, dev) in raw_devices.iter().enumerate() {
        let Some(dt) = dev.as_table() else { continue };
        for (k, x) in dt {
            let found = if ACTION_KEYS.contains(&k.as_str()) {
                Some(k.clone())
            } else if k == "binding" {
                None
            } else {
                action_key_in(x)
            };
            if let Some(key) = found {
                return Err(LoadError::ActionEntry {
                    device: d + 1,
                    binding: None,
                    key,
                });
            }
        }
        match dt.get("binding") {
            Some(toml::Value::Array(bs)) => {
                for (b, bv) in bs.iter().enumerate() {
                    if let Some(key) = action_key_in(bv) {
                        return Err(LoadError::ActionEntry {
                            device: d + 1,
                            binding: Some(b + 1),
                            key,
                        });
                    }
                }
            }
            Some(other) => {
                if let Some(key) = action_key_in(other) {
                    return Err(LoadError::ActionEntry {
                        device: d + 1,
                        binding: None,
                        key,
                    });
                }
            }
            None => {}
        }
    }
    let (format, read_only) = match t.get("format") {
        None => (DEVICES_FORMAT, false),
        Some(toml::Value::Integer(f)) if *f >= 1 => (*f, *f > DEVICES_FORMAT),
        Some(_) => {
            warnings.push("devices.format is not a version: read only".into());
            (DEVICES_FORMAT, true)
        }
    };
    if format > DEVICES_FORMAT {
        warnings.push(format!(
            "devices.format {format} is newer than this build reads ({DEVICES_FORMAT}): read only"
        ));
    }
    let mut table = DevicesTable {
        format,
        read_only,
        ..DevicesTable::default()
    };
    for k in unknown(t, TABLE_KEYS) {
        warnings.push(format!("devices.{k} dropped: not a key this version knows"));
    }
    for (d, dev) in raw_devices.into_iter().enumerate() {
        let n = d + 1;
        if table.devices.len() == MAX_DEVICES {
            warnings.push(format!("device {n} skipped: at most {MAX_DEVICES} devices"));
            table.skipped.push(prune(&dev, DEVICE_KEYS));
            continue;
        }
        match parse_device(&dev, n, &mut warnings) {
            // One entry per device: a second one with the same id (a shared profile) is
            // skipped, so the engine never sees two.
            Ok(e) if table.devices.iter().any(|x| x.id == e.id) => {
                warnings.push(format!(
                    "device {n} skipped: the same device as an earlier entry"
                ));
                table.skipped.push(prune(&dev, DEVICE_KEYS));
            }
            Ok(e) => table.devices.push(e),
            Err(why) => {
                warnings.push(format!("device {n} skipped: {why}"));
                table.skipped.push(prune(&dev, DEVICE_KEYS));
            }
        }
    }
    Ok((table, warnings))
}

fn parse_device(
    v: &toml::Value,
    n: usize,
    warnings: &mut Vec<String>,
) -> Result<DeviceEntry, String> {
    let t = v.as_table().ok_or("not a table")?;
    let id: DeviceId = t
        .get("id")
        .and_then(toml::Value::as_str)
        .ok_or("id is missing")?
        .parse()
        .map_err(|_| "id is not a device id".to_string())?;
    let label = match t.get("label") {
        None => None,
        Some(toml::Value::String(s)) if one_line(s, MAX_LABEL) => Some(s.clone()),
        Some(_) => return Err(format!("label is not one line of at most {MAX_LABEL}")),
    };
    let idle = match t.get("idle").map(|v| v.as_str()) {
        None => Idle::Release,
        Some(Some("release")) => Idle::Release,
        Some(Some("off")) => Idle::Off,
        Some(_) => return Err("idle is release or off".into()),
    };
    let accept = match t.get("accept") {
        None => Sources::GAME,
        Some(toml::Value::Array(a)) if !a.is_empty() => {
            let mut s: Option<Sources> = None;
            for v in a {
                let src = SOURCES
                    .into_iter()
                    .find(|x| Some(source_name(*x)) == v.as_str())
                    .ok_or("accept lists game, replay or mock")?;
                s = Some(match s {
                    None => Sources::only(src),
                    Some(s) => s.with(src),
                });
            }
            s.expect("non-empty")
        }
        Some(_) => return Err("accept lists game, replay or mock".into()),
    };
    let mut entry = DeviceEntry {
        label,
        idle,
        accept,
        ..DeviceEntry::new(id)
    };
    match t.get("binding") {
        None => {}
        Some(toml::Value::Array(bs)) => {
            for (b, bv) in bs.iter().enumerate() {
                let m = b + 1;
                if entry.bindings.len() == MAX_BINDINGS {
                    warnings.push(format!(
                        "device {n} binding {m} skipped: at most {MAX_BINDINGS} bindings"
                    ));
                    entry.skipped.push(prune(bv, BINDING_KEYS));
                    continue;
                }
                match bv
                    .as_table()
                    .ok_or_else(|| "not a table".to_string())
                    .and_then(parse_binding)
                {
                    Ok(b) => {
                        if let Some(bt) = bv.as_table() {
                            for k in unknown(bt, BINDING_KEYS) {
                                warnings.push(format!(
                                    "device {n} binding {m}: {k} dropped: not a key this version knows"
                                ));
                            }
                        }
                        entry.bindings.push(b)
                    }
                    Err(why) => {
                        warnings.push(format!("device {n} binding {m} skipped: {why}"));
                        entry.skipped.push(prune(bv, BINDING_KEYS));
                    }
                }
            }
        }
        Some(_) => return Err("binding is not a list".into()),
    }
    for k in unknown(t, DEVICE_KEYS) {
        warnings.push(format!(
            "device {n}: {k} dropped: not a key this version knows"
        ));
    }
    Ok(entry)
}

fn binding_value(b: &Binding) -> toml::Value {
    let mut t = toml::Table::new();
    t.insert("output".into(), b.output.as_str().into());
    t.insert("signal".into(), b.signal.as_str().into());
    if !b.enabled {
        t.insert("enabled".into(), false.into());
    }
    if let Some(p) = b.priority {
        t.insert("priority".into(), i64::from(p).into());
    }
    if let Some(map) = &b.map {
        let rules = map
            .iter()
            .map(|r| {
                let mut rt = toml::Table::new();
                rt.insert("when".into(), when_value(&r.when));
                rt.insert("show".into(), show_text(r.show).into());
                match r.blink {
                    Blink::None => {}
                    Blink::Slow => {
                        rt.insert("blink".into(), "slow".into());
                    }
                    Blink::Fast => {
                        rt.insert("blink".into(), "fast".into());
                    }
                }
                toml::Value::Table(rt)
            })
            .collect();
        t.insert("map".into(), toml::Value::Array(rules));
    }
    toml::Value::Table(t)
}

impl DevicesTable {
    /// An empty table of this build's format.
    pub fn new() -> DevicesTable {
        DevicesTable {
            format: DEVICES_FORMAT,
            ..DevicesTable::default()
        }
    }

    pub fn device(&self, id: &DeviceId) -> Option<&DeviceEntry> {
        self.devices.iter().find(|d| &d.id == id)
    }

    /// Replaces `[devices]` in a profile table, sparse. Refused for a read-only table.
    pub fn write_into(&self, profile: &mut toml::Table) -> Result<(), ReadOnly> {
        if self.read_only {
            return Err(ReadOnly);
        }
        let mut devices: Vec<toml::Value> = Vec::new();
        for d in &self.devices {
            let mut t = toml::Table::new();
            t.insert("id".into(), d.id.to_string().into());
            if let Some(l) = &d.label {
                t.insert("label".into(), l.as_str().into());
            }
            if d.idle == Idle::Off {
                t.insert("idle".into(), "off".into());
            }
            if d.accept != Sources::GAME {
                let names: Vec<toml::Value> = SOURCES
                    .into_iter()
                    .filter(|s| d.accept.has(*s))
                    .map(|s| source_name(s).into())
                    .collect();
                t.insert("accept".into(), toml::Value::Array(names));
            }
            let mut bindings: Vec<toml::Value> = d.bindings.iter().map(binding_value).collect();
            bindings.extend(d.skipped.iter().cloned());
            if !bindings.is_empty() {
                t.insert("binding".into(), toml::Value::Array(bindings));
            }
            // A device with no bindings and no options is removed.
            if t.len() > 1 {
                devices.push(toml::Value::Table(t));
            }
        }
        devices.extend(self.skipped.iter().cloned());
        if devices.is_empty() {
            profile.remove("devices");
            return Ok(());
        }
        let mut t = toml::Table::new();
        t.insert("format".into(), DEVICES_FORMAT.into());
        if !devices.is_empty() {
            t.insert("device".into(), toml::Value::Array(devices));
        }
        profile.insert("devices".into(), toml::Value::Table(t));
        Ok(())
    }
}
