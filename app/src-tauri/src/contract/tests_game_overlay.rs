//! Game overlay contract tests: samples for the commands and the event, the TS mirror's names,
//! and the settings' patch. What the host does is tested beside it (game_overlay/host_tests.rs).

use super::game_overlay::*;
use super::mock::MockBackend;
use super::types::ErrorCode;
use crate::game_overlay::Route;
use crate::game_overlay::arrange::{ArrangeEnd, ArrangePhase};
use crate::game_overlay::plan::NotShown;
use serde_json::{Map, Value, json};
use starorg_core::config::GameOverlayPrefs;

fn patch(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

/// Every state the page draws, by name: the browser mock's `&gameoverlay=` scenes.
fn scenes() -> Map<String, Value> {
    let base = GameOverlayStatus {
        prefs: GameOverlayPrefs {
            enabled: true,
            design: Some("overlay-1".into()),
            ..Default::default()
        },
        state: GameOverlayState::Waiting,
        reason: None,
        route: Some(Route::LayerShell),
        can_front: false,
        rule_installed: None,
        monitor_missing: false,
        preview_left_s: None,
        command: super::mock_game_overlay::MOCK_COMMAND.into(),
        error: None,
        arrange: None,
        arrange_draft: None,
    };
    let arranging = |phase, idle_left_s| GameOverlayStatus {
        state: GameOverlayState::Arrange,
        arrange: Some(GameOverlayArrange {
            session: 7,
            slot: "overlay-1".into(),
            phase,
            idle_left_s,
        }),
        ..base.clone()
    };
    let waiting = |reason| GameOverlayStatus {
        reason: Some(reason),
        ..base.clone()
    };
    let none = |reason| GameOverlayStatus {
        route: None,
        ..waiting(reason)
    };
    let kde = |reason, rule| GameOverlayStatus {
        route: Some(Route::KwinRule),
        rule_installed: Some(rule),
        ..waiting(reason)
    };
    use NotShown as N;
    let list = [
        (
            "off",
            GameOverlayStatus::idle(Default::default(), true, base.command.clone()),
        ),
        ("telemetry-off", waiting(N::TelemetryOff)),
        (
            "no-design",
            GameOverlayStatus {
                prefs: GameOverlayPrefs {
                    enabled: true,
                    ..Default::default()
                },
                ..waiting(N::NoDesign)
            },
        ),
        ("library-missing", none(N::LibraryMissing)),
        ("library-missing-kde", kde(N::LibraryMissing, false)),
        ("library-too-old", none(N::LibraryTooOld)),
        ("desktop-cannot", none(N::DesktopCannot)),
        ("rule", kde(N::GameNotRunning, true)),
        ("game-not-running", waiting(N::GameNotRunning)),
        (
            "game-not-in-front",
            GameOverlayStatus {
                can_front: true,
                route: Some(Route::Plain),
                ..waiting(N::GameNotInFront)
            },
        ),
        ("hidden", waiting(N::Hidden)),
        ("opening", waiting(N::Opening)),
        ("nothing-to-show", waiting(N::NothingToShow)),
        ("page-failed", waiting(N::PageFailed)),
        ("stopped", waiting(N::Stopped)),
        (
            "error",
            GameOverlayStatus {
                error: Some("No monitor was found.".into()),
                ..waiting(N::Error)
            },
        ),
        (
            "shown",
            GameOverlayStatus {
                state: GameOverlayState::Shown,
                ..base.clone()
            },
        ),
        (
            "monitor-missing",
            GameOverlayStatus {
                state: GameOverlayState::Shown,
                prefs: GameOverlayPrefs {
                    monitor_name: Some("MOCK-GONE".into()),
                    monitor_x: Some(5120),
                    monitor_y: Some(0),
                    ..base.prefs.clone()
                },
                monitor_missing: true,
                ..base.clone()
            },
        ),
        ("arrange", arranging(ArrangePhase::On, Some(24))),
        ("arrange-saving", arranging(ArrangePhase::Saving, None)),
        (
            "arrange-draft",
            GameOverlayStatus {
                state: GameOverlayState::Shown,
                arrange_draft: Some("overlay-1".into()),
                ..base.clone()
            },
        ),
        (
            "preview",
            GameOverlayStatus {
                state: GameOverlayState::Preview,
                preview_left_s: Some(18),
                ..base
            },
        ),
    ];
    list.into_iter()
        .map(|(k, s)| (k.to_owned(), json!(s)))
        .collect()
}

fn fov_req() -> GameFovRequest {
    serde_json::from_value(json!({"channel": {"install": "mock", "channel": "LIVE"}})).unwrap()
}

/// Merged into samples.gen.json by `tests::samples`.
pub(super) fn game_overlay_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let status = json!(b.game_overlay_status().unwrap());
    let set = json!(
        b.game_overlay_set(patch(json!({"enabled": true, "design": "overlay-1"})))
            .unwrap()
    );
    vec![
        ("game_overlay_status", status),
        ("game_overlay_set", set),
        ("game_overlay_scenes", Value::Object(scenes())),
        (
            "game_overlay_fov",
            json!(b.game_overlay_fov(fov_req()).unwrap()),
        ),
        ("game_overlay_event", json!(GAME_OVERLAY_EVENT)),
        ("game_overlay_page_event", json!(GAME_OVERLAY_PAGE_EVENT)),
    ]
}

/// A new reason needs a scene, and with it a text on the page.
#[test]
fn every_reason_has_a_scene() {
    let seen: std::collections::BTreeSet<String> = scenes()
        .values()
        .filter_map(|s| s["reason"].as_str().map(str::to_owned))
        .collect();
    let src = include_str!("../game_overlay/plan.rs");
    let body = src.split("pub enum NotShown {").nth(1).unwrap();
    let names: Vec<&str> = body[..body.find("\n}").unwrap()]
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| l.trim_end_matches(','))
        .collect();
    assert!(names.len() >= 13, "{names:?}");
    assert_eq!(seen.len(), names.len(), "{seen:?} {names:?}");
}

#[test]
fn off_until_set_and_a_patch_is_all_or_nothing() {
    let b = MockBackend::default();
    let st = b.game_overlay_status().unwrap();
    assert_eq!(
        (st.state, st.reason),
        (GameOverlayState::Off, Some(NotShown::Off))
    );
    assert!(!st.prefs.enabled && !st.prefs.crime_stat);
    for bad in [
        json!({"scale": 1.5, "opacity": 7}),
        json!({"design": "panel-1"}),
        json!({"fit": "stretch"}),
        json!({"enabled": "yes"}),
        json!({"sound": true}),
        json!({"scale": [1]}),
    ] {
        let e = b.game_overlay_set(patch(bad.clone())).unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{bad}");
        assert_eq!(b.game_overlay_prefs(), GameOverlayPrefs::default(), "{bad}");
    }
    let v = json!({"scale": 1.5, "monitor_name": "MOCK-WIDE", "monitor_x": 0, "monitor_y": -1080});
    let st = b.game_overlay_set(patch(v)).unwrap();
    assert_eq!(st.prefs.monitor_at(), Some((0, -1080)));
    let st = b
        .game_overlay_set(patch(json!({"monitor_x": null, "scale": null})))
        .unwrap();
    assert_eq!((st.prefs.monitor_at(), st.prefs.scale), (None, 1.0));
}

#[test]
fn the_commands_answer_over_ipc() {
    let v = super::tests::ipc("game_overlay_set", json!({"req": {"opacity": 0.6}})).unwrap();
    assert_eq!(v["prefs"]["opacity"], 0.6);
    let v = super::tests::ipc("game_overlay_hide", json!({"req": {"hidden": true}})).unwrap();
    assert_eq!(v["state"], "off");
    let v = super::tests::ipc("game_overlay_fov", json!({"req": fov_req()})).unwrap();
    // One number and nothing else of the game's settings file.
    assert_eq!(v, json!({"vertical": 72.49}));
    // The page's own command is of no use to the main window.
    let e = super::tests::ipc("game_overlay_ready", json!({})).unwrap_err();
    assert_eq!(e["code"], "invalid");
    // Nor are those of the window while it is arranged; its own need a host that runs.
    let beat = json!({"req": {"session": 1, "active": true, "draft": null}});
    let e = super::tests::ipc("game_overlay_arrange_beat", beat).unwrap_err();
    assert_eq!(e["message"], "This window cannot do this.");
    let v = super::tests::ipc("game_overlay_arrange_stop", json!({})).unwrap();
    assert_eq!(v["arrange"], json!(null));
    let begin = json!({"req": {"slot": "overlay-1", "kit": {}, "resume": false}});
    let e = super::tests::ipc("game_overlay_arrange", begin).unwrap_err();
    assert_eq!(e["code"], "invalid");
}

/// `v` read as a `T` and written again.
fn again<T: serde::de::DeserializeOwned + serde::Serialize>(v: &Value) -> Value {
    let read: T = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"));
    json!(read)
}

/// The contract with the page, written by hand with the spec: every message goes through the types
/// unchanged.
#[test]
fn the_arrange_fixture_reads_into_the_types_and_back() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/game-overlay-arrange.json"
    ))
    .unwrap();
    type Read = fn(&Value) -> Value;
    let requests: [(&str, Read); 5] = [
        ("game_overlay_arrange", again::<GameOverlayArrangeRequest>),
        (
            "game_overlay_arrange_saved",
            again::<GameOverlayArrangeSavedRequest>,
        ),
        (
            "game_overlay_arrange_beat",
            again::<GameOverlayArrangeBeatRequest>,
        ),
        (
            "game_overlay_arrange_save",
            again::<GameOverlayArrangeSaveRequest>,
        ),
        (
            "game_overlay_arrange_end",
            again::<GameOverlayArrangeEndRequest>,
        ),
    ];
    let of = |v: &Value| v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]);
    assert_eq!(f["requests"].as_object().unwrap().len(), requests.len());
    for (name, read) in requests {
        assert!(GAME_OVERLAY_COMMAND_NAMES.contains(&name));
        for v in of(&f["requests"][name]) {
            assert_eq!(read(&v), v, "{name}");
        }
    }
    for v in of(&f["to_page"]) {
        assert_eq!(again::<ArrangePageMessage>(&v), v);
    }
    for v in of(&f["to_main"]) {
        assert_eq!(again::<GameOverlayArrangeMessage>(&v), v);
    }
    for v in of(&f["ends"]) {
        assert_eq!(again::<ArrangeEnd>(&v), v);
    }
    assert_eq!(f["ends"].as_array().unwrap().len(), 15);
    for v in of(&f["status"]) {
        assert_eq!(
            again::<Option<GameOverlayArrange>>(&v["arrange"]),
            v["arrange"]
        );
        assert_eq!(
            again::<Option<String>>(&v["arrange_draft"]),
            v["arrange_draft"]
        );
    }
    for bad in [
        json!({"ok": true}),
        json!({"ok": false, "slot": "overlay-1"}),
        json!({"ok": false, "why": "tired", "message": ""}),
    ] {
        assert!(serde_json::from_value::<ArrangeOutcome>(bad).is_err());
    }
}

#[test]
fn the_line_to_bind_is_quoted_for_its_system() {
    let c = |p| command_line(p, false);
    assert_eq!(
        c("/usr/bin/starorg-codex-app"),
        "/usr/bin/starorg-codex-app --overlay toggle"
    );
    assert_eq!(
        c("/home/x/My Apps/a.AppImage"),
        "'/home/x/My Apps/a.AppImage' --overlay toggle"
    );
    assert_eq!(c("/x/it's $HOME"), r"'/x/it'\''s $HOME' --overlay toggle");
    assert_eq!(
        command_line(r"\\?\C:\Program Files\S\a.exe", true),
        r#""C:\Program Files\S\a.exe" --overlay toggle"#
    );
}

#[test]
fn the_ts_mirror_names_the_same_commands_and_events() {
    let ts = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/contract/gameOverlay.ts"),
    )
    .unwrap();
    let start = ts.find("export const GAME_OVERLAY_COMMANDS = [").unwrap();
    let body = &ts[start..];
    let body = &body[body.find('[').unwrap() + 1..body.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, GAME_OVERLAY_COMMAND_NAMES);
    assert!(ts.contains(&format!("GAME_OVERLAY_EVENT = '{GAME_OVERLAY_EVENT}'")));
    assert!(ts.contains(&format!(
        "GAME_OVERLAY_PAGE_EVENT = '{GAME_OVERLAY_PAGE_EVENT}'"
    )));
    assert!(ts.contains(&format!(
        "GAME_OVERLAY_ARRANGE_EVENT = '{GAME_OVERLAY_ARRANGE_EVENT}'"
    )));
    for n in GAME_OVERLAY_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}
