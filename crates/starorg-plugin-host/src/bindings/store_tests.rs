//! D8: stored bindings. Synthetic ids only.

use starorg_devices::{OutputId, Rgb8};
use starorg_signals::{Source, Sources};

use super::store::*;

fn profile(text: &str) -> toml::Table {
    text.parse().unwrap()
}

/// The spec's example (section 8), with the keys in the order this build writes them.
const EXAMPLE: &str = r##"schema = 4
preset = "recommended"

[devices]
format = 1

[[devices.device]]
id = "ffff:0001:ff00/SN-0001"
label = "Left panel"
idle = "off"
accept = ["game", "replay"]

[[devices.device.binding]]
output = "led.4"
signal = "control.gear"

[[devices.device.binding]]
output = "led.4"
signal = "alert.missile_incoming"
priority = 150
enabled = false
map = [
  { when = "active", show = "#ff0000", blink = "fast" },
  { when = { state = "DOWN" }, show = "#00ff00" },
  { when = { below = 25.0 }, show = "off" },
  { when = { at_least = 25 }, show = "level" },
  { when = "no_value", show = "release" },
  { when = "caution", show = "text", blink = "slow" },
  { when = "any", show = "pass" },
]
"##;

#[test]
fn the_example_loads_and_round_trips() {
    let (t, warnings) = load(&profile(EXAMPLE)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(t.format, 1);
    assert!(!t.read_only);
    let d = &t.devices[0];
    assert_eq!(d.id.to_string(), "ffff:0001:ff00/SN-0001");
    assert_eq!(d.label.as_deref(), Some("Left panel"));
    assert_eq!(d.idle, Idle::Off);
    assert_eq!(d.accept, Sources::GAME.with(Source::Replay));
    assert_eq!(d.bindings.len(), 2);
    assert_eq!(
        d.bindings[0],
        Binding::new(OutputId::new("led.4").unwrap(), "control.gear")
    );
    let b = &d.bindings[1];
    assert!(!b.enabled);
    assert_eq!(b.priority, Some(150));
    let map = b.map.as_ref().unwrap();
    assert_eq!(map.len(), 7);
    assert_eq!(
        map[0],
        Rule {
            when: When::Active,
            show: Show::Colour(Rgb8::new(255, 0, 0)),
            blink: Blink::Fast
        }
    );
    assert_eq!(map[1].when, When::State("DOWN".into()));
    assert_eq!(map[2].when, When::Below(25.0));
    assert_eq!(map[3].when, When::AtLeast(25.0));
    assert_eq!(map[3].show, Show::Level);
    assert_eq!(map[6].show, Show::Pass);
    // Written back: the same table.
    let mut out = profile("schema = 4\npreset = \"recommended\"\n");
    t.write_into(&mut out).unwrap();
    let (again, _) = load(&out).unwrap();
    assert_eq!(again, t);
    assert_eq!(out["devices"], {
        let mut p = profile(EXAMPLE);
        // `at_least = 25` is written as a float.
        p["devices"]["device"][0]["binding"][1]["map"][3]["when"]["at_least"] =
            toml::Value::Float(25.0);
        p["devices"].clone()
    });
}

#[test]
fn defaults_are_not_written_and_empty_entries_go() {
    let mut t = DevicesTable::new();
    let mut d = DeviceEntry::new("ffff:0002:ff00".parse().unwrap());
    d.bindings
        .push(Binding::new(OutputId::new("bar").unwrap(), "ship.hull"));
    t.devices.push(d);
    // A device with nothing set is removed.
    t.devices
        .push(DeviceEntry::new("ffff:0001:ff00/SN-0001".parse().unwrap()));
    let mut out = toml::Table::new();
    t.write_into(&mut out).unwrap();
    let text = toml::to_string(&out).unwrap();
    assert_eq!(
        text,
        "[devices]\nformat = 1\n\n[[devices.device]]\nid = \"ffff:0002:ff00\"\n\n[[devices.device.binding]]\noutput = \"bar\"\nsignal = \"ship.hull\"\n"
    );
    // Nothing left: the table goes.
    t.devices.clear();
    t.write_into(&mut out).unwrap();
    assert!(!out.contains_key("devices"));
    // No table: an empty one.
    let (empty, w) = load(&toml::Table::new()).unwrap();
    assert!(empty.devices.is_empty() && w.is_empty() && !empty.read_only);
}

#[test]
fn unknown_keys_are_dropped_with_a_warning_and_never_written() {
    let text = r#"
[devices]
format = 1
note = "dropped"
[[devices.device]]
id = "ffff:0002:ff00"
colour_scheme = 3
[[devices.device.binding]]
output = "bar"
signal = "ship.hull"
future = { a = 1 }
"#;
    let (t, w) = load(&profile(text)).unwrap();
    assert_eq!(
        w,
        [
            "devices.note dropped: not a key this version knows",
            "device 1 binding 1: future dropped: not a key this version knows",
            "device 1: colour_scheme dropped: not a key this version knows",
        ]
    );
    let mut out = toml::Table::new();
    t.write_into(&mut out).unwrap();
    assert!(out["devices"].get("note").is_none());
    assert!(out["devices"]["device"][0].get("colour_scheme").is_none());
    assert!(
        out["devices"]["device"][0]["binding"][0]
            .get("future")
            .is_none()
    );
}

/// Review finding (R29): an action below rule level, inside a skipped binding, or under a key
/// the format does not list loaded and was written back.
#[test]
fn an_action_key_anywhere_fails_the_load() {
    let cases = [
        // Below rule level.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"ship.shield\"\nmap = [{ when = { action = \"v_example\" }, show = \"off\" }]\n",
        // Inside a binding that would be skipped anyway.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.binding]]\noutput = \"LED 0\"\nsignal = \"ship.shield\"\nextra = { action = \"v_example\" }\n",
        // Under an unlisted key of the table and of a device.
        "[devices.later]\naction = \"v_example\"\n",
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\non_press = { action = \"v_example\" }\n",
    ];
    for c in cases {
        let text = format!("[devices]\nformat = 1\n{c}");
        let e = load(&profile(&text)).unwrap_err();
        assert!(matches!(e, LoadError::ActionEntry { .. }), "{c}: {e:?}");
    }
}

/// Review finding: two entries with one device id made the engine release the device every
/// step. The later one is skipped and kept.
#[test]
fn a_second_entry_for_one_device_is_skipped_and_kept() {
    let text = "[devices]\nformat = 1\n\
        [[devices.device]]\nid = \"ffff:0001:ff00\"\nidle = \"off\"\n\
        [[devices.device]]\nid = \"ffff:0001:ff00\"\nlabel = \"Copy\"\n";
    let (t, w) = load(&profile(text)).unwrap();
    assert_eq!(t.devices.len(), 1);
    assert_eq!(t.devices[0].idle, Idle::Off);
    assert_eq!(w, ["device 2 skipped: the same device as an earlier entry"]);
    let mut out = toml::Table::new();
    t.write_into(&mut out).unwrap();
    assert_eq!(out["devices"]["device"].as_array().unwrap().len(), 2);
}

#[test]
fn over_limit_and_wrong_type_entries_are_skipped_with_a_warning_and_kept() {
    let mut text = String::from("[devices]\nformat = 1\n");
    // Device 1: one good binding, one wrong type, one map over the limit, one bad output id.
    text.push_str("[[devices.device]]\nid = \"ffff:0001:ff00/SN-0001\"\n");
    text.push_str("[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"control.gear\"\n");
    text.push_str("[[devices.device.binding]]\noutput = \"led.1\"\nsignal = \"control.gear\"\npriority = \"high\"\n");
    let rules: Vec<String> = (0..MAX_RULES + 1)
        .map(|_| "{ when = \"any\", show = \"off\" }".to_string())
        .collect();
    text.push_str(&format!(
        "[[devices.device.binding]]\noutput = \"led.2\"\nsignal = \"control.gear\"\nmap = [{}]\n",
        rules.join(", ")
    ));
    text.push_str("[[devices.device.binding]]\noutput = \"LED 3\"\nsignal = \"control.gear\"\n");
    // Device 2: a label over 64 characters.
    text.push_str(&format!(
        "[[devices.device]]\nid = \"ffff:0002:ff00\"\nlabel = \"{}\"\n",
        "x".repeat(MAX_LABEL + 1)
    ));
    // Devices 3 to 35: with device 1, two more than the limit.
    for i in 0..=MAX_DEVICES {
        text.push_str(&format!(
            "[[devices.device]]\nid = \"ffff:{:04x}:ff00\"\nidle = \"off\"\n",
            0x100 + i
        ));
    }
    let (t, w) = load(&profile(&text)).unwrap();
    assert_eq!(t.devices.len(), MAX_DEVICES);
    assert_eq!(t.devices[0].bindings.len(), 1);
    assert_eq!(
        w,
        [
            "device 1 binding 2 skipped: priority is a whole number",
            "device 1 binding 3 skipped: map has 17 rules (at most 16)",
            "device 1 binding 4 skipped: output is missing or not an output id",
            "device 2 skipped: label is not one line of at most 64",
            "device 34 skipped: at most 32 devices",
            "device 35 skipped: at most 32 devices",
        ]
    );
    // A save writes every skipped entry back as it was: nothing is lost.
    let mut out = toml::Table::new();
    t.write_into(&mut out).unwrap();
    let before = profile(&text);
    let count = |p: &toml::Table| p["devices"]["device"].as_array().unwrap().len();
    assert_eq!(count(&out), count(&before));
    assert_eq!(
        out["devices"]["device"][0]["binding"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let skipped_label = out["devices"]["device"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"].as_str() == Some("ffff:0002:ff00"))
        .unwrap();
    assert_eq!(
        skipped_label["label"].as_str().unwrap().len(),
        MAX_LABEL + 1
    );
}

#[test]
fn an_entry_that_names_an_action_fails_to_parse() {
    let cases = [
        // In a binding.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"ship.shield\"\naction = \"v_example\"\n",
        // In a rule of a map.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"ship.shield\"\nmap = [{ when = { below = 0.2 }, press = \"v_example\" }]\n",
        // An input entry on a device.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.input]]\ninput = \"button.1\"\naction = \"v_example\"\n",
        // Another kind.
        "[[devices.device]]\nid = \"ffff:0001:ff00\"\n[[devices.device.binding]]\nkind = \"signal_to_action\"\nsignal = \"ship.shield\"\n",
        // At the table.
        "actions = []\n",
    ];
    for c in cases {
        let text = format!("[devices]\nformat = 1\n{c}");
        let e = load(&profile(&text)).unwrap_err();
        assert!(matches!(e, LoadError::ActionEntry { .. }), "{c}: {e:?}");
    }
    let e = load(&profile(&format!("[devices]\n{}", cases[0]))).unwrap_err();
    assert_eq!(
        e.to_string(),
        "device 1, binding 1: `action` is not allowed: a binding joins a signal to a light and nothing else"
    );
}

#[test]
fn a_newer_format_is_read_only() {
    let text = EXAMPLE.replace("format = 1", "format = 2");
    let (t, w) = load(&profile(&text)).unwrap();
    assert!(t.read_only);
    assert_eq!(t.devices.len(), 1);
    assert!(w[0].contains("newer"));
    let mut out = profile(&text);
    assert_eq!(t.write_into(&mut out), Err(ReadOnly));
    assert_eq!(out, profile(&text));
    // A format that is not a version: read only too.
    let (u, _) = load(&profile("[devices]\nformat = \"x\"\n")).unwrap();
    assert!(u.read_only);
}

/// Review finding: `format = 0` also printed "newer than this build reads".
#[test]
fn a_format_that_is_not_a_version_says_so_and_not_newer() {
    let (t, w) = load(&profile("[devices]\nformat = 0\n")).unwrap();
    assert!(t.read_only);
    assert_eq!(w, ["devices.format is not a version: read only"]);
}
