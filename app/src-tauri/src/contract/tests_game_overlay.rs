//! Game overlay contract tests: samples for the commands and the event, the TS mirror's names,
//! and the settings' patch. What the host does is tested beside it (game_overlay/host_tests.rs).

use super::game_overlay::*;
use super::mock::MockBackend;
use super::types::ErrorCode;
use crate::game_overlay::Route;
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
        ("needs-rule", kde(N::NeedsRule, false)),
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
    assert!(names.len() >= 14, "{names:?}");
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
    // The page's own command is of no use to the main window.
    let e = super::tests::ipc("game_overlay_ready", json!({})).unwrap_err();
    assert_eq!(e["code"], "invalid");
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
    for n in GAME_OVERLAY_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}
