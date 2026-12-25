//! Binding engine goldens (D9, D10, D11): a scripted list of signal changes and clock ticks in,
//! the frames and releases the mock devices received out. Mock devices and synthetic values
//! only; nothing here comes from a real session.
//!
//! Each `tests/fixtures/bindings/*.json` holds `units` (mock units to plug), `table` (a
//! `[devices]` table as TOML), `steps` and `out`. Regenerate `out` with
//! `UPDATE_GOLDEN=1 cargo test -p starorg-plugin-host --test bindings_golden`, then read the
//! diff: every changed line is a change in what a light shows.
//!
//! A step: `at` (ms on the engine's clock) and any of `provider` (`"running"` or `"off"`),
//! `set` (`[signal, value, source]` triples, one bus batch), `table` (a new `[devices]` table),
//! `unplug` / `plug` (a unit name), `shutdown`. After each step the engine steps and the
//! registry is flushed. In `out`, a frame lists only the outputs that are not `release`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value as Json, json};
use starorg_devices::mock::{MockEvent, MockTransport};
use starorg_devices::{OutputState, Registry};
use starorg_plugin_host::bindings::engine::sample;
use starorg_plugin_host::bindings::{Bindings, HoldPort, Provider, store};
use starorg_signals::{Kind, SignalId, Source, State, Value};

const OWNER: &str = "com.example.lights";

struct Holds(Mutex<Vec<bool>>);

impl HoldPort for Holds {
    fn set_hold(&self, on: bool) -> Result<(), String> {
        self.0.lock().unwrap().push(on);
        Ok(())
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bindings")
}

fn value(id: SignalId, v: &Json) -> Value {
    if let Some(s) = v.as_str() {
        return match s {
            "no_data" => Value::NoData,
            "no_ship" => Value::NoShip,
            "n/a" => Value::NotAvailable,
            _ => panic!("unknown value {s}"),
        };
    }
    let o = v.as_object().expect("a value is a word or an object");
    if let Some(k) = o.get("state").and_then(Json::as_str) {
        let Kind::State { keys } = id.def().kind else {
            panic!("{id} has no states")
        };
        let key = keys
            .iter()
            .copied()
            .find(|x| *x == k)
            .unwrap_or_else(|| panic!("{id} has no state {k}"));
        return Value::State(State {
            key,
            on: o.get("on").and_then(Json::as_bool),
            caution: o.get("caution").and_then(Json::as_bool).unwrap_or(false),
            pending: o.get("pending").and_then(Json::as_bool).unwrap_or(false),
        });
    }
    if let Some(b) = o.get("bool").and_then(Json::as_bool) {
        return Value::Bool(b);
    }
    if let Some(n) = o.get("number").and_then(Json::as_f64) {
        return Value::Number(n);
    }
    if let Some(n) = o.get("count").and_then(Json::as_u64) {
        return Value::Count(n as u32);
    }
    if let Some(a) = o.get("alert").and_then(Json::as_bool) {
        return Value::Alert {
            active: a,
            value: None,
        };
    }
    if let Some(t) = o.get("text").and_then(Json::as_str) {
        return Value::Text(t.into());
    }
    panic!("unknown value {v}");
}

fn source(s: &str) -> Source {
    match s {
        "game" => Source::Game,
        "replay" => Source::Replay,
        "mock" => Source::Mock,
        _ => panic!("unknown source {s}"),
    }
}

fn state_text(s: &OutputState) -> String {
    match s {
        OutputState::Release => "release".into(),
        OutputState::Off => "off".into(),
        OutputState::Colour(c) => c.to_string(),
        OutputState::Level(l) => format!("level {l}"),
        OutputState::Text(t) => format!("text {t}"),
    }
}

fn table(text: &str) -> store::DevicesTable {
    let p: toml::Table = text.parse().expect("table is TOML");
    let (t, w) = store::load(&p).expect("table loads");
    assert!(w.is_empty(), "{w:?}");
    t
}

fn run(fixture: &Json) -> Json {
    let t = MockTransport::new();
    let now = Arc::new(AtomicU64::new(0));
    let c = now.clone();
    let clock: starorg_devices::MsClock = Arc::new(move || c.load(Ordering::SeqCst));
    // The write cap is not what these goldens are about: its clock moves a second on every
    // read, so a token is always there.
    let cap_ms = Arc::new(AtomicU64::new(0));
    let cap: starorg_devices::MsClock = Arc::new(move || cap_ms.fetch_add(1_000, Ordering::SeqCst));
    let registry = Registry::with_clock(Arc::new(t.clone()), cap);
    registry.add_driver(t.driver(OWNER)).unwrap();
    let holds = Arc::new(Holds(Mutex::new(Vec::new())));
    let mut b = Bindings::new(registry.clone(), holds.clone(), clock);
    let mut units: BTreeMap<String, String> = BTreeMap::new();
    for u in fixture["units"].as_array().unwrap() {
        let name = u.as_str().unwrap();
        let path = match name {
            "panel" => t.plug_panel(),
            "strip" => t.plug_strip(),
            _ => panic!("unknown unit {name}"),
        };
        units.insert(name.to_string(), path);
    }
    registry.scan().unwrap();
    registry.flush();
    for path in units.values() {
        t.take(path);
    }
    b.devices_changed();
    b.set_table(table(fixture["table"].as_str().unwrap()));
    let mut out = Vec::new();
    let mut holds_seen = 0;
    for (i, step) in fixture["steps"].as_array().unwrap().iter().enumerate() {
        now.store(step["at"].as_u64().unwrap(), Ordering::SeqCst);
        if let Some(text) = step.get("table").and_then(Json::as_str) {
            b.set_table(table(text));
        }
        if let Some(u) = step.get("unplug").and_then(Json::as_str) {
            t.unplug(&units[u]);
            registry.scan().unwrap();
            b.devices_changed();
        }
        if let Some(u) = step.get("plug").and_then(Json::as_str) {
            t.replug(&units[u]);
            registry.scan().unwrap();
            b.devices_changed();
        }
        if let Some(p) = step.get("provider").and_then(Json::as_str) {
            b.set_provider(match p {
                "running" => Provider::Running,
                "off" => Provider::NotRunning,
                _ => panic!("unknown provider state {p}"),
            });
        }
        if let Some(set) = step.get("set").and_then(Json::as_array) {
            let at = step["at"].as_u64().unwrap();
            let samples: Vec<_> = set
                .iter()
                .map(|e| {
                    let id = SignalId::of(e[0].as_str().unwrap()).expect("known signal");
                    let v = value(id, &e[1]);
                    (id, sample(v, source(e[2].as_str().unwrap()), at))
                })
                .collect();
            b.on_samples(&samples);
        }
        if step.get("shutdown").is_some() {
            b.shutdown();
        }
        b.step();
        registry.flush();
        let hs = holds.0.lock().unwrap().clone();
        for h in &hs[holds_seen..] {
            out.push(json!({ "step": i, "hold": h }));
        }
        holds_seen = hs.len();
        for (name, path) in &units {
            for e in t.take(path) {
                match e {
                    MockEvent::Frame(f) => {
                        let lit: BTreeMap<String, String> = f
                            .iter()
                            .filter(|(_, s)| *s != OutputState::Release)
                            .map(|(o, s)| (o.clone(), state_text(s)))
                            .collect();
                        out.push(json!({ "step": i, "unit": name, "frame": lit }));
                    }
                    MockEvent::Release => {
                        out.push(json!({ "step": i, "unit": name, "release": true }))
                    }
                    _ => {}
                }
            }
        }
    }
    registry.shutdown();
    Json::Array(out)
}

fn check(name: &str) {
    let path = fixtures().join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut fixture: Json = serde_json::from_str(&text).unwrap();
    let got = run(&fixture);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fixture["out"] = got;
        let mut s = serde_json::to_string_pretty(&fixture).unwrap();
        s.push('\n');
        std::fs::write(&path, s).unwrap();
        return;
    }
    assert_eq!(
        got, fixture["out"],
        "{name}: run with UPDATE_GOLDEN=1 and read the diff"
    );
}

#[test]
fn golden_defaults_priority_maps_and_blink() {
    check("defaults_priority_blink");
}

#[test]
fn golden_idle_sources_provider_and_release() {
    check("idle_sources_release");
}
