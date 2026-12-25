//! Snapshots of two tables of the binding engine (D9): the nearest-colour table for 2-bit RGB
//! and the defaults table, so a change to either is a visible diff. Regenerate with
//! `UPDATE_GOLDEN=1 cargo test -p starorg-plugin-host --test bindings_tables`.

use std::path::Path;

use serde_json::{Value as Json, json};
use starorg_devices::{ColourDepth, OutputKind, OutputState, Rgb8};
use starorg_plugin_host::bindings::engine::{default_priority, default_shown};
use starorg_plugin_host::bindings::{Blink, Show, colour};
use starorg_signals::{SignalId, State, Value};

fn golden(name: &str, got: Json) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/bindings")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let mut s = serde_json::to_string_pretty(&got).unwrap();
        s.push('\n');
        std::fs::write(&path, s).unwrap();
        return;
    }
    let want: Json = serde_json::from_str(
        &std::fs::read_to_string(&path).expect("golden file; run with UPDATE_GOLDEN=1"),
    )
    .unwrap();
    assert_eq!(
        got, want,
        "{name}: run with UPDATE_GOLDEN=1 and read the diff"
    );
}

fn text(s: &OutputState) -> String {
    match s {
        OutputState::Colour(c) => c.to_string(),
        OutputState::Off => "off".into(),
        other => format!("{other:?}"),
    }
}

#[test]
fn nearest_colour_for_two_bit_rgb() {
    const L: [u8; 4] = [0, 85, 170, 255];
    let depth = ColourDepth::Rgb {
        bits: 2,
        levels: L.to_vec(),
    };
    // Every colour the output can show maps to itself (black is "off").
    let mut targets = serde_json::Map::new();
    for r in L {
        for g in L {
            for b in L {
                let c = Rgb8::new(r, g, b);
                targets.insert(c.to_string(), text(&colour::map(&depth, c)).into());
            }
        }
    }
    // A fixed list of inputs: the default colours, midpoints, dim colours that must not go
    // dark.
    let inputs = [
        "#00ff00", "#ffbf00", "#ff0000", "#ffffff", "#40c000", "#2a2a2a", "#2b2b2b", "#808080",
        "#7f7f7f", "#d4d4d4", "#010000", "#000001", "#0a1414", "#141414", "#ff8000", "#8000ff",
        "#3cb371", "#1e90ff", "#ffd700", "#000000",
    ];
    let mut mapped = serde_json::Map::new();
    for i in inputs {
        let c: Rgb8 = i.parse().unwrap();
        mapped.insert(i.into(), text(&colour::map(&depth, c)).into());
    }
    golden(
        "nearest_colour_2bit.json",
        json!({ "targets": targets, "inputs": mapped }),
    );
}

fn show_text(s: Show, b: Blink) -> String {
    let show = match s {
        Show::Colour(c) => c.to_string(),
        Show::Off => "off".into(),
        Show::Release => "release".into(),
        Show::Pass => "pass".into(),
        Show::Level => "level".into(),
        Show::Text => "text".into(),
    };
    match b {
        Blink::None => show,
        Blink::Slow => format!("{show}, slow blink"),
        Blink::Fast => format!("{show}, fast blink"),
    }
}

#[test]
fn the_defaults_table() {
    let led = OutputKind::Indicator {
        colour: ColourDepth::Rgb {
            bits: 8,
            levels: vec![0, 255],
        },
    };
    let bar = OutputKind::Level { steps: 8 };
    let txt = OutputKind::Text { chars: 6 };
    let st = |key: &'static str, on: Option<bool>, caution: bool| {
        Value::State(State {
            key,
            on,
            caution,
            pending: false,
        })
    };
    let alert = |active| Value::Alert {
        active,
        value: None,
    };
    let cases: Vec<(&str, &str, Value, &OutputKind)> = vec![
        (
            "control state, on",
            "control.gear",
            st("DOWN", Some(true), false),
            &led,
        ),
        (
            "control state, off",
            "control.gear",
            st("UP", Some(false), false),
            &led,
        ),
        (
            "control state with caution",
            "control.gear",
            st("DEPLOYING", None, true),
            &led,
        ),
        (
            "control state, no on/off reading",
            "control.master_mode",
            st("NAV", None, false),
            &led,
        ),
        (
            "lamp state",
            "ship.lamp.pwr",
            st("major", None, false),
            &led,
        ),
        ("no data", "control.gear", Value::NoData, &led),
        ("no ship", "control.gear", Value::NoShip, &led),
        ("N/A", "alert.hull_half", Value::NotAvailable, &led),
        (
            "alert active, info",
            "alert.qt_available",
            alert(true),
            &led,
        ),
        ("alert active, warn", "alert.hull_half", alert(true), &led),
        (
            "alert active, critical",
            "alert.missile_incoming",
            alert(true),
            &led,
        ),
        (
            "alert not active",
            "alert.missile_incoming",
            alert(false),
            &led,
        ),
        (
            "alert pulse",
            "alert.you_died",
            Value::Pulse { count: 2 },
            &led,
        ),
        ("yes/no, yes", "game.armistice", Value::Bool(true), &led),
        ("yes/no, no", "game.armistice", Value::Bool(false), &led),
        ("number on a light", "ship.hull", Value::Number(0.5), &led),
        ("number on a level", "ship.hull", Value::Number(0.5), &bar),
        (
            "count on a level",
            "ship.countermeasures.decoy",
            Value::Count(3),
            &bar,
        ),
        (
            "state on a level",
            "control.gear",
            st("DOWN", Some(true), false),
            &bar,
        ),
        ("number on a text", "ship.hull", Value::Number(0.5), &txt),
        (
            "state on a text",
            "control.master_mode",
            st("SCM", None, false),
            &txt,
        ),
        (
            "text on a text",
            "game.locomotion",
            Value::Text("walk".into()),
            &txt,
        ),
    ];
    let rows: Vec<Json> = cases
        .into_iter()
        .map(|(case, id, v, kind)| {
            let id = SignalId::of(id).unwrap();
            let s = default_shown(id, &v, kind);
            json!({
                "case": case,
                "signal": id.as_str(),
                "shows": show_text(s.show, s.blink),
                "priority": default_priority(id),
            })
        })
        .collect();
    golden("defaults.snapshot.json", Json::Array(rows));
}

/// A user's map on a yes/no signal names `ON` and `OFF`, the words a text output shows for it.
#[test]
fn a_map_on_a_yes_no_signal_answers_to_on_and_off() {
    use starorg_plugin_host::bindings::engine::map_shown;
    use starorg_plugin_host::bindings::{Rule, When};
    use starorg_signals::Value;
    let green = Show::Colour(starorg_devices::Rgb8::new(0, 255, 0));
    let rules = [
        Rule {
            when: When::State("ON".into()),
            show: green,
            blink: Blink::None,
        },
        Rule {
            when: When::State("OFF".into()),
            show: Show::Off,
            blink: Blink::None,
        },
    ];
    assert_eq!(map_shown(&rules, &Value::Bool(true)).show, green);
    assert_eq!(map_shown(&rules, &Value::Bool(false)).show, Show::Off);
    assert_eq!(map_shown(&rules, &Value::NoData).show, Show::Pass);
}
