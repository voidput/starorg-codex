//! Global keys contract tests: samples, the settings' change, the commands over IPC.

use super::hotkeys::*;
use super::mock::MockBackend;
use super::types::ErrorCode;
use crate::hotkeys::{Action, Route, State};
use serde_json::{Map, Value, json};

/// Every state the card draws, by name: the browser mock's `&hotkeys=` scenes.
fn scenes() -> Map<String, Value> {
    let off = MockBackend::default().hotkeys_status().unwrap();
    let of = |route, state, error: Option<&str>| HotkeysStatus {
        enabled: state != State::Off,
        route: Some(route),
        state,
        error: error.map(str::to_owned),
        ..off.clone()
    };
    let mut taken = of(Route::Direct, State::On, None);
    taken.rows[0].error = Some("Another program has this key. Pick a different one.".into());
    taken.rows[2].key = None;
    let mut portal = of(Route::Portal, State::On, None);
    portal.can_configure = true;
    portal.rows[0].shown = Some("Ctrl+Alt+O".into());
    portal.rows[1].shown = Some("Meta+B".into());
    [
        ("none", off.clone()),
        ("off", of(Route::Direct, State::Off, None)),
        ("on", of(Route::Direct, State::On, None)),
        ("taken", taken),
        ("portal-off", of(Route::Portal, State::Off, None)),
        ("portal-asking", of(Route::Portal, State::Starting, None)),
        ("portal", portal),
        (
            "failed",
            of(
                Route::Portal,
                State::Failed,
                Some("The desktop let go of the keys. Try again."),
            ),
        ),
    ]
    .into_iter()
    .map(|(k, s)| (k.to_owned(), json!(s)))
    .collect()
}

/// Merged into samples.gen.json by `tests::samples`.
pub(super) fn hotkey_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    vec![
        ("hotkeys_status", json!(b.hotkeys_status().unwrap())),
        ("hotkeys_scenes", Value::Object(scenes())),
        ("hotkeys_event", json!(HOTKEYS_EVENT)),
        ("hotkey_event", json!(HOTKEY_EVENT)),
        ("hotkey_actions", json!(Action::ALL)),
    ]
}

fn set(b: &MockBackend, v: Value) -> super::types::CmdResult<HotkeysStatus> {
    b.hotkeys_set(serde_json::from_value(v).unwrap())
}

#[test]
fn off_until_set_and_a_change_is_all_or_nothing() {
    let b = MockBackend::default();
    let s = b.hotkeys_status().unwrap();
    assert_eq!((s.enabled, s.route, s.state), (false, None, State::Off));
    let s = set(
        &b,
        json!({"keys": {"overlay-toggle": "Alt+Ctrl+P", "overlay-build": ""}}),
    )
    .unwrap();
    assert!(!s.enabled, "a key does not turn it on");
    let keys: Vec<_> = s.rows.iter().map(|r| r.key.as_deref()).collect();
    assert_eq!(keys, [Some("Ctrl+Alt+P"), None, Some("Ctrl+Alt+E")]);
    let before = b.hotkeys_prefs();
    for bad in [
        json!({"enabled": true, "keys": {"overlay-build": "B"}}),
        json!({"keys": {"overlay-build": "Ctrl+Nothing"}}),
        // The same key twice, the second time as a default.
        json!({"keys": {"overlay-build": "Ctrl+Alt+E"}}),
        json!({"keys": {"overlay-build": "Ctrl+Alt+P"}}),
    ] {
        assert_eq!(
            set(&b, bad.clone()).unwrap_err().code,
            ErrorCode::Invalid,
            "{bad}"
        );
        assert_eq!(b.hotkeys_prefs(), before, "{bad}");
    }
    // Two without a key are no twins, and two keys may swap.
    set(&b, json!({"keys": {"overlay-editor": ""}})).unwrap();
    set(
        &b,
        json!({"keys": {"overlay-editor": "Ctrl+Alt+O", "overlay-toggle": "Ctrl+Alt+E"}}),
    )
    .unwrap();
    // Back to the defaults keeps nothing.
    set(&b, json!({"keys": {"overlay-toggle": null, "overlay-build": "Ctrl+Alt+B", "overlay-editor": null}})).unwrap();
    assert_eq!(b.hotkeys_prefs(), Default::default());
}

#[test]
fn a_no_in_the_desktops_window_turns_the_switch_off() {
    let b = MockBackend::default();
    set(&b, json!({"enabled": true, "keys": {"overlay-build": ""}})).unwrap();
    b.hotkeys_refused();
    let p = b.hotkeys_prefs();
    assert!(!p.enabled && p.keys.len() == 1);
}

#[test]
fn the_commands_answer_over_ipc() {
    let v = super::tests::ipc("hotkeys_set", json!({"req": {"enabled": true}})).unwrap();
    assert_eq!(v["enabled"], true);
    super::tests::ipc("hotkeys_configure", json!({})).unwrap();
    let v = super::tests::ipc("hotkeys_status", json!({})).unwrap();
    assert_eq!(v["rows"][0]["action"], "overlay-toggle");
}
