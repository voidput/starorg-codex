//! Joystick slots contract tests: one sample per state of the page (from the real comparison
//! over made-up files), the TS mirror, the commands over IPC, and that no stick name leaves
//! the page. Synthetic values only.

use super::joysticks::*;
use super::mock::MockBackend;
use super::mock_joysticks::SCENES;
use super::tests::{app_src, names, ts_union};
use super::types::{ChannelRef, ErrorCode};
use crate::joysticks::flight::{Move, Way};
use crate::joysticks::order::{Block, Gap, RowState, State};
use serde_json::{Value, json};

fn live() -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    }
}

fn at(scene: &str) -> (MockBackend, JoystickSlots) {
    let b = MockBackend::default();
    b.joysticks_set_switch(true).unwrap();
    b.set_joystick_scene(scene);
    let v = read(&b);
    (b, v)
}

fn read(b: &MockBackend) -> JoystickSlots {
    b.joystick_slots(JoystickSlotsRequest { channel: live() })
        .unwrap()
}

/// Merged into samples.gen.json by `tests::samples`: the browser mock's `?joysticks=` states.
pub(super) fn joystick_samples() -> Vec<(&'static str, Value)> {
    let scenes: serde_json::Map<String, Value> = SCENES
        .iter()
        .map(|s| ((*s).to_owned(), json!(at(s).1)))
        .collect();
    vec![
        ("joystick_slots", json!(at("moved").1)),
        ("joystick_slots_save", json!(at("same").1)),
        ("joystick_slots_scenes", Value::Object(scenes)),
    ]
}

#[test]
fn every_state_gap_and_block_has_a_scene() {
    let seen: Vec<JoystickSlots> = SCENES.iter().map(|s| at(s).1).collect();
    for s in ALL_STATES {
        assert!(seen.iter().any(|v| v.state == s), "{s:?}");
    }
    for g in ALL_GAPS {
        assert!(seen.iter().any(|v| v.gap == Some(g)), "{g:?}");
    }
    for b in ALL_BLOCKS {
        assert!(seen.iter().any(|v| v.blocks.contains(&b)), "{b:?}");
    }
    for r in ALL_ROWS {
        assert!(
            seen.iter().any(|v| v.rows.iter().any(|x| x.state == r)),
            "{r:?}"
        );
    }
    // Lines only when sticks moved and nothing is in the way.
    for v in &seen {
        assert_eq!(
            v.commands.is_empty(),
            !(v.state == State::Moved && v.blocks.is_empty()),
            "{v:?}"
        );
    }
    assert_eq!(at("moved").1.commands, ["pp_resortdevices joystick 1 2"]);
    assert_eq!(at("ring").1.commands.len(), 2);
}

const ALL_STATES: [State; 9] = [
    State::NotEnoughData,
    State::NoSavedOrder,
    State::Matches,
    State::BindsMoved,
    State::Moved,
    State::Followed,
    State::Missing,
    State::Duplicate,
    State::NewStick,
];
const ALL_GAPS: [Gap; 6] = [
    Gap::NoControlsFile,
    Gap::ControlsUnreadable,
    Gap::ControlsProfiles,
    Gap::NoSession,
    Gap::NoSticks,
    Gap::LogOlder,
];
const ALL_BLOCKS: [Block; 6] = [
    Block::Twins,
    Block::GameNotRunning,
    Block::ControlsOlder,
    Block::SourcesDisagree,
    Block::TooFewBinds,
    Block::BindsUnclear,
];
const ALL_ROWS: [RowState; 9] = [
    RowState::Unchecked,
    RowState::Same,
    RowState::Moved,
    RowState::New,
    RowState::Duplicate,
    RowState::Twin,
    RowState::Missing,
    RowState::Empty,
    RowState::BindsOnly,
];

const ALL_MOVES: [Move; 6] = [
    Move::Pitch,
    Move::Yaw,
    Move::Roll,
    Move::StrafeLateral,
    Move::StrafeVertical,
    Move::Throttle,
];

#[test]
fn six_moves_or_none_without_a_controls_file() {
    for s in SCENES {
        let v = at(s).1;
        let moves: Vec<Move> = v.flight.iter().map(|r| r.mv).collect();
        match v.gap {
            Some(Gap::NoControlsFile | Gap::ControlsUnreadable | Gap::ControlsProfiles) => {
                assert!(moves.is_empty(), "{s}")
            }
            _ => assert_eq!(moves, ALL_MOVES, "{s}"),
        }
    }
}

#[test]
fn off_reads_and_saves_nothing() {
    let b = MockBackend::default();
    for e in [
        b.joystick_slots(JoystickSlotsRequest { channel: live() }),
        b.joystick_slots_save(JoystickSaveRequest {
            channel: live(),
            stamp: String::new(),
        }),
    ] {
        assert_eq!(e.unwrap_err().message, "Joystick slots is off.");
    }
}

#[test]
fn saves_only_the_order_that_was_shown() {
    let (b, v) = at("none");
    assert_eq!(v.state, State::NoSavedOrder);
    let save = |b: &MockBackend, stamp: &str| {
        b.joystick_slots_save(JoystickSaveRequest {
            channel: live(),
            stamp: stamp.into(),
        })
    };
    assert_eq!(save(&b, "other").unwrap_err().code, ErrorCode::Stale);
    assert_eq!(read(&b).state, State::NoSavedOrder);
    let saved = save(&b, &v.stamp).unwrap();
    assert_eq!(saved.state, State::Matches);
    assert!(saved.saved_at.is_some());
    assert_eq!(read(&b).state, State::Matches);
    // Not while the files disagree.
    let (b, v) = at("justmoved");
    assert!(!v.can_save);
    assert!(save(&b, &v.stamp).is_err());
}

#[test]
fn over_ipc() {
    let b = MockBackend::default();
    b.joysticks_set_switch(true).unwrap();
    let v = super::tests::ipc_on(b, "joystick_slots", json!({"req": {"channel": live()}})).unwrap();
    assert_eq!(v["state"], json!("no_saved_order"));
    let e = super::tests::ipc(
        "joystick_slots_save",
        json!({"req": {"channel": live(), "stamp": ""}}),
    )
    .unwrap_err();
    assert_eq!(e["message"], json!("Joystick slots is off."));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("joysticks.ts")).unwrap();
    assert_eq!(ts_union(&ts, "JoystickState"), names(&ALL_STATES));
    assert_eq!(ts_union(&ts, "JoystickGap"), names(&ALL_GAPS));
    assert_eq!(ts_union(&ts, "JoystickBlock"), names(&ALL_BLOCKS));
    assert_eq!(ts_union(&ts, "JoystickRowState"), names(&ALL_ROWS));
    assert_eq!(ts_union(&ts, "JoystickMove"), names(&ALL_MOVES));
    assert_eq!(ts_union(&ts, "JoystickWay"), names(&[Way::Low, Way::High]));
    for n in JOYSTICK_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
        assert!(ts.contains(&format!("'{n}'")), "{n}");
        // The telemetry display window may not ask.
        assert!(
            !crate::display::display_may_call(crate::display::DISPLAY_LABEL, n),
            "{n}"
        );
    }
}

/// Privacy: with the page used, no stick name or product id is in anything else the app shows,
/// keeps for a report or serves.
#[test]
fn stick_names_stay_on_the_page() {
    use super::Backend;
    use super::plugins::{PluginBackend, PluginSetRequest};
    let b = std::sync::Arc::new(MockBackend::default().with_builtin_plugins());
    let shared: std::sync::Arc<dyn Backend> = b.clone();
    b.plugins_attach(std::sync::Arc::downgrade(&shared));
    let r = b
        .plugin_set_enabled(PluginSetRequest {
            id: crate::plugins::JOYSTICKS_ID.into(),
            enabled: true,
            confirm: false,
        })
        .unwrap();
    assert!(b.joysticks_switch(), "the list's switch is the plugin's");
    b.set_joystick_scene("moved");
    let v = read(&b);
    b.joystick_slots_save(JoystickSaveRequest {
        channel: live(),
        stamp: v.stamp.clone(),
    })
    .unwrap();
    let page = serde_json::to_string(&v).unwrap();
    assert!(page.contains("Example Grip Left") && page.contains("504944564944"));
    let elsewhere = [
        b.export_diagnostics().unwrap().text,
        serde_json::to_string(&r).unwrap(),
        serde_json::to_string(&b.plugins_list().unwrap()).unwrap(),
        serde_json::to_string(&b.plugins_audit().unwrap()).unwrap(),
    ];
    assert!(elsewhere[0].contains("tools.starorg.joysticks: running, switch on"));
    for text in elsewhere {
        for s in [
            "Example Grip",
            "Example Rudder",
            "Example Button",
            "504944564944",
        ] {
            assert!(!text.contains(s), "{s} in {text}");
        }
    }
}

/// Privacy, by the code: what sends or serves data does not know this module, and the module
/// has no way to log, write to the game folder, press a key or go online.
#[test]
fn nothing_that_sends_data_knows_joystick_slots() {
    let app = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = app.join("../..");
    fn files(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if p.is_dir() {
            for e in std::fs::read_dir(p).unwrap() {
                files(&e.unwrap().path(), out);
            }
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p.to_path_buf());
        }
    }
    let mut senders = Vec::new();
    for p in [
        "crates/starorg-bridge",
        "crates/starorg-lan",
        "crates/starorg-relay",
        "crates/starorg-mcp",
        "crates/starorg-net",
        "crates/starorg-signals",
        "crates/starorg-cli",
        "app/src-tauri/src/bridge",
        "app/src-tauri/src/bridge.rs",
        "app/src-tauri/src/lan",
        "app/src-tauri/src/lan.rs",
        "app/src-tauri/src/relay.rs",
        "app/src-tauri/src/mcp.rs",
        "app/src-tauri/src/overlay",
        "app/src-tauri/src/overlay.rs",
        "app/src-tauri/src/signal_feed.rs",
        "app/src-tauri/src/contract/real/diag.rs",
    ] {
        let at = root.join(p);
        assert!(at.exists(), "{p}");
        files(&at, &mut senders);
    }
    for f in senders {
        let text = std::fs::read_to_string(&f).unwrap().to_lowercase();
        for word in [
            "joystick_slots",
            "joysticks::",
            "joystickbackend",
            "actionmaps",
        ] {
            assert!(!text.contains(word), "{word} in {}", f.display());
        }
    }
    let mut own = Vec::new();
    files(&app.join("src/joysticks"), &mut own);
    files(&app.join("src/plugins/joysticks"), &mut own);
    own.push(app.join("src/contract/joysticks.rs"));
    own.push(app.join("src/contract/real/joysticks.rs"));
    own.retain(|f| !f.ends_with("tests.rs"));
    assert!(own.len() >= 7);
    for f in own {
        let text = std::fs::read_to_string(&f).unwrap();
        for word in [
            "self.log(",
            "println!",
            "eprintln!",
            "Press",
            "TcpStream",
            "starorg_net",
            "Command::new",
            "OpenOptions",
            "fs::write",
            "fs::rename",
            "fs::copy",
            "fs::remove",
        ] {
            assert!(!text.contains(word), "{word} in {}", f.display());
        }
    }
}
