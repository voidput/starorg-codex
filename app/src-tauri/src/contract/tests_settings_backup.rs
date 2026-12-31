//! Settings backup contract tests: samples, the TS mirror, off refuses everything, a restore
//! needs what the player was shown, and no file or controller name leaves the window.

use super::joysticks::JoystickBackend;
use super::mock::MockBackend;
use super::settings_backup::*;
use super::tests::{app_src, names, ts_union};
use super::types::{ChannelRef, ErrorCode};
use crate::settings_backup::restore::Refusal;
use serde_json::{Value, json};

fn at(channel: &str) -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: channel.into(),
    }
}

fn on_mock() -> MockBackend {
    let b = MockBackend::default();
    b.settings_backup_set_switch(true).unwrap();
    b
}

fn list(b: &MockBackend, channel: &str) -> SettingsBackupList {
    b.settings_backup_list(SettingsBackupRequest {
        channel: at(channel),
    })
    .unwrap()
}

fn copy(b: &MockBackend, channel: &str, n: usize) -> SettingsCopyRef {
    let l = list(b, channel);
    SettingsCopyRef {
        channel: at(channel),
        set: l.sets[0].key.clone(),
        copy: l.sets[0].copies[n].id.clone(),
    }
}

fn compare(b: &MockBackend, from: &SettingsCopyRef, into: Option<&str>) -> SettingsComparison {
    b.settings_backup_compare(SettingsCompareRequest {
        from: from.clone(),
        into: into.map(String::from),
    })
    .unwrap()
}

/// Merged into samples.gen.json by `tests::samples`; the browser mock starts from them.
pub(super) fn settings_backup_samples() -> Vec<(&'static str, Value)> {
    let b = on_mock();
    let from = copy(&b, "LIVE", 1);
    let shown = compare(&b, &from, None);
    let lists: serde_json::Map<String, Value> = ["LIVE", "HOTFIX", "PTU"]
        .into_iter()
        .map(|c| (c.to_string(), json!(list(&b, c))))
        .collect();
    b.joysticks_set_switch(true).unwrap();
    b.set_joystick_scene("closed");
    vec![
        (
            "settings_backup_overview",
            json!(b.settings_backup_overview().unwrap()),
        ),
        ("settings_backup_list", json!(list(&b, "LIVE"))),
        ("settings_backup_lists", Value::Object(lists)),
        ("settings_backup_compare", json!(shown)),
        (
            "settings_backup_joysticks",
            json!(
                b.settings_backup_joysticks(SettingsBackupRequest {
                    channel: at("LIVE")
                })
                .unwrap()
            ),
        ),
        (
            "settings_backup_restore",
            json!(
                b.settings_backup_restore(SettingsRestoreRequest {
                    from,
                    into: None,
                    files: Some(vec![CONTROLS.into()]),
                    stamp: shown.stamp,
                })
                .unwrap()
            ),
        ),
        (
            "settings_backup_now",
            json!(
                b.settings_backup_now(SettingsBackupNowRequest {
                    channel: Some(at("LIVE"))
                })
                .unwrap()
            ),
        ),
    ]
}

#[test]
fn off_answers_nothing() {
    let b = MockBackend::default();
    let req = || SettingsBackupRequest {
        channel: at("LIVE"),
    };
    let from = || SettingsCopyRef {
        channel: at("LIVE"),
        set: "LIVE".into(),
        copy: "20261114-201000-app".into(),
    };
    let all = [
        b.settings_backup_overview().err(),
        b.settings_backup_list(req()).err(),
        b.settings_backup_now(SettingsBackupNowRequest { channel: None })
            .err(),
        b.settings_backup_compare(SettingsCompareRequest {
            from: from(),
            into: None,
        })
        .err(),
        b.settings_backup_restore(SettingsRestoreRequest {
            from: from(),
            into: None,
            files: None,
            stamp: String::new(),
        })
        .err(),
        b.settings_backup_delete(from()).err(),
        b.settings_backup_open(from()).err(),
        b.settings_backup_pick_folder().err(),
        b.settings_backup_forget_folder().err(),
        b.settings_backup_joysticks(req()).err(),
    ];
    assert_eq!(all.len(), SETTINGS_BACKUP_COMMAND_NAMES.len());
    for e in all {
        assert_eq!(e.unwrap().message, "Settings backup is off.");
    }
}

#[test]
fn a_restore_needs_what_was_shown_a_closed_game_and_can_be_undone() {
    let b = on_mock();
    let from = copy(&b, "LIVE", 4);
    let shown = compare(&b, &from, None);
    let put = |from: &SettingsCopyRef, stamp: &str| {
        b.settings_backup_restore(SettingsRestoreRequest {
            from: from.clone(),
            into: None,
            files: None,
            stamp: stamp.into(),
        })
    };
    assert_eq!(put(&from, "other").unwrap_err().code, ErrorCode::Stale);
    b.set_settings_game_running(true);
    assert_eq!(put(&from, &shown.stamp).unwrap_err().code, ErrorCode::Busy);
    b.set_settings_game_running(false);
    let r = put(&from, &shown.stamp).unwrap();
    assert!(!r.written.is_empty());
    assert!(
        compare(&b, &from, None)
            .files
            .iter()
            .all(|f| f.change == SettingsChange::Same)
    );
    let undo = r.before.unwrap();
    let back = compare(&b, &undo, None);
    assert_eq!(back.copy.reason, SettingsCopyReason::BeforeRestore);
    put(&undo, &back.stamp).unwrap();
    assert!(
        compare(&b, &from, None)
            .files
            .iter()
            .any(|f| f.change != SettingsChange::Same)
    );
}

#[test]
fn joystick_slots_gets_a_copy_only_with_both_on_and_the_game_closed() {
    let b = on_mock();
    let ask = || {
        b.settings_backup_joysticks(SettingsBackupRequest {
            channel: at("LIVE"),
        })
    };
    assert_eq!(ask().unwrap_err().message, "Joystick slots is off.");
    b.joysticks_set_switch(true).unwrap();
    b.set_joystick_scene("moved");
    assert_eq!(ask().unwrap(), None, "the game runs");
    b.set_joystick_scene("closed");
    let c = ask().unwrap().unwrap();
    assert_eq!(c.file, CONTROLS);
    assert!(
        compare(&b, &c.from, None)
            .files
            .iter()
            .any(|f| f.path == c.file)
    );
}

#[test]
fn over_ipc() {
    let v = super::tests::ipc_on(
        on_mock(),
        "settings_backup_list",
        json!({"req": {"channel": at("LIVE")}}),
    )
    .unwrap();
    assert_eq!(v["sets"][0]["key"], json!("LIVE"));
    let e = super::tests::ipc("settings_backup_overview", json!({})).unwrap_err();
    assert_eq!(e["message"], json!("Settings backup is off."));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    use SettingsChange as C;
    use SettingsCopyReason as R;
    let ts = std::fs::read_to_string(app_src().join("settingsbackup.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "SettingsCopyReason"),
        names(&[R::Start, R::Exit, R::App, R::Manual, R::BeforeRestore])
    );
    assert_eq!(
        ts_union(&ts, "SettingsChange"),
        names(&[C::Same, C::Replaced, C::Added])
    );
    for n in SETTINGS_BACKUP_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
        assert!(ts.contains(&format!("'{n}'")), "{n}");
        // The telemetry display window may not ask.
        assert!(
            !crate::display::display_may_call(crate::display::DISPLAY_LABEL, n),
            "{n}"
        );
    }
}

#[test]
fn every_refusal_says_what_happened_to_the_files() {
    for r in [
        Refusal::GameRunning,
        Refusal::Damaged,
        Refusal::NotInCopy,
        Refusal::Path,
        Refusal::Spelling,
        Refusal::Link,
        Refusal::Unreadable,
        Refusal::NoCopyBefore,
        Refusal::Stale,
        Refusal::Write(None),
        Refusal::Write(Some("actionmaps.xml")),
        Refusal::Half {
            before: Some("x".into()),
        },
        Refusal::Half { before: None },
    ] {
        let m = refused(&r, "PTU").message;
        assert!(
            m.contains("Nothing was changed.")
                || m.contains("Everything is as it was.")
                || m.contains("Before a restore")
                || m.contains("are left in the game's folder"),
            "{m}"
        );
    }
}

/// Privacy, by the code: what sends or serves data does not know the copies.
#[test]
fn nothing_that_sends_data_knows_the_copies() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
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
        "crates/starorg-cli",
        "app/src-tauri/src/bridge",
        "app/src-tauri/src/bridge.rs",
        "app/src-tauri/src/lan",
        "app/src-tauri/src/lan.rs",
        "app/src-tauri/src/relay.rs",
        "app/src-tauri/src/mcp.rs",
        "app/src-tauri/src/overlay",
        "app/src-tauri/src/overlay.rs",
        "app/src-tauri/src/contract/real/diag.rs",
    ] {
        let at = root.join(p);
        assert!(at.exists(), "{p}");
        files(&at, &mut senders);
    }
    for f in senders {
        let text = std::fs::read_to_string(&f).unwrap();
        for word in ["settings_backup", "SettingsBackup", "backups/settings"] {
            assert!(!text.contains(word), "{word} in {}", f.display());
        }
    }
}
