//! Content pack contract tests: samples for every command, the TS mirror's unions and command
//! list, the flow over the mock (preview, install, switches, remove with what dangles), the
//! commands over IPC, an export of a state seeded with secrets, and the CLI and MCP crates
//! carrying none of it. Synthetic values only; the container itself is tested in
//! `crate::packs::tests`.

use super::mock::MockBackend;
use super::mock_packs::{SAMPLE_ID, sample_files};
use super::packs::*;
use super::relay::RelayBackend;
use super::telemetry::TelemetryBackend;
use super::tests::{app_src, names, ts_union};
use super::types::ErrorCode;
use serde_json::{Value, json};
use starorg_core::telemetry::sounds::SoundChoice;

/// Ids given at install are random: fixed ones for the samples.
fn fixed_ids(mut v: Value) -> Value {
    fn walk(v: &mut Value, n: &mut usize) {
        match v {
            Value::Object(m) => {
                if m.contains_key("kind")
                    && m.get("id").is_some_and(Value::is_string)
                    && (m.contains_key("file") || m.contains_key("text"))
                {
                    *n += 1;
                    m.insert("id".into(), json!(format!("{:016x}", 0xd0c0 + *n)));
                }
                for x in m.values_mut() {
                    walk(x, n);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, n)),
            _ => {}
        }
    }
    let mut n = 0;
    walk(&mut v, &mut n);
    v
}

fn previewed(b: &MockBackend) -> PackPreview {
    b.packs_preview_file()
        .unwrap()
        .expect("the mock picks its sample")
}

fn installed(b: &MockBackend) -> PacksStatus {
    let p = previewed(b);
    b.packs_install(PackInstallRequest {
        token: p.token,
        replace: false,
    })
    .unwrap()
}

/// A dev folder beside the installed pack, and one that does not read.
fn with_dev(b: &MockBackend) {
    let dev = b.packs_store().root().join("dev");
    for (n, bytes) in sample_files() {
        let p = dev.join("my-look").join(&n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let bytes = if n == "pack.json" {
            String::from_utf8(bytes)
                .unwrap()
                .replace(SAMPLE_ID, "example.dev-look")
                .replace("Night flight", "Dev look")
                .into_bytes()
        } else {
            bytes
        };
        std::fs::write(p, bytes).unwrap();
    }
    std::fs::create_dir_all(dev.join("broken")).unwrap();
    std::fs::write(
        dev.join("broken/pack.json"),
        "{\n  \"format\": \"starorg-codex-pack\",\n  oops\n}",
    )
    .unwrap();
}

/// Content pack samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn packs_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let empty = b.packs_list().unwrap();
    let mut preview = previewed(&b);
    let token = preview.token.clone();
    preview.token = "0123456789abcdef0123456789abcdef".into();
    let sound_preview = b
        .packs_sound_data(PackSoundRef {
            pack: SAMPLE_ID.into(),
            alert: "missile_locked".into(),
            preview: Some(token.clone()),
        })
        .unwrap();
    let after = b
        .packs_install(PackInstallRequest {
            token,
            replace: false,
        })
        .unwrap();
    let mut again = previewed(&b);
    again.token = "fedcba9876543210fedcba9876543210".into();
    with_dev(&b);
    let listed = b.packs_list().unwrap();
    let kind_off = b
        .packs_set_kind(PackKindRequest {
            id: SAMPLE_ID.into(),
            kind: PackKind::Look,
            on: false,
        })
        .unwrap();
    b.packs_set_kind(PackKindRequest {
        id: SAMPLE_ID.into(),
        kind: PackKind::Look,
        on: true,
    })
    .unwrap();
    let plan = b
        .packs_remove_plan(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap();
    let docs = b
        .packs_documents(PackDocumentsRequest {
            kind: PackKind::Look,
        })
        .unwrap();
    // Export: one own sound chosen for an alert, and the callout voice a bundled pack.
    b.telemetry_sound_import().unwrap();
    let own = b.tele().sounds[0].0.clone();
    {
        let mut t = b.tele();
        t.alerts.sounds.rules.insert(
            "missile_locked".into(),
            SoundChoice::File {
                file: own.id.clone(),
            },
        );
        t.alerts.sounds.voice = Some("sedona".into());
    }
    let options = b.packs_export_options().unwrap();
    let exported = b
        .packs_export(PackExportRequest {
            id: "my.sounds".into(),
            name: "My sounds".into(),
            author: "Me".into(),
            license: "CC0-1.0".into(),
            about: String::new(),
            sounds: vec![PackExportPick {
                alert: "missile_locked".into(),
                source: PackExportSource::Own,
                file: Some(own.id),
                pack: None,
                data: None,
            }],
        })
        .unwrap();
    let removed = b
        .packs_remove(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap();
    vec![
        ("packs_list_empty", json!(empty)),
        ("packs_preview_file", fixed_ids(json!(Some(preview)))),
        ("packs_preview_installed", fixed_ids(json!(Some(again)))),
        ("packs_sound_data", json!(sound_preview)),
        ("packs_install", fixed_ids(json!(after))),
        ("packs_list", fixed_ids(json!(listed))),
        ("packs_set_kind", fixed_ids(json!(kind_off))),
        ("packs_remove_plan", json!(plan)),
        ("packs_documents", fixed_ids(json!(docs))),
        ("packs_export_options", json!(options)),
        ("packs_export", json!(exported)),
        ("packs_remove", fixed_ids(json!(removed))),
        ("packs_cancel_preview", json!(())),
    ]
}

#[test]
fn preview_writes_nothing_and_install_writes_only_the_store() {
    let b = MockBackend::default();
    let p = previewed(&b);
    assert_eq!(p.pack.info.id, SAMPLE_ID);
    assert_eq!(
        p.pack.kinds,
        vec![PackKind::Sounds, PackKind::Look, PackKind::Panel]
    );
    assert_eq!(p.pack.sounds.len(), 2);
    assert!(p.pack.docs.iter().all(|d| d.id.is_none()));
    assert_eq!((p.installed.clone(), p.same), (None, false));
    assert!(!b.packs_store().root().exists(), "a preview writes nothing");
    let sounds_before = b.tele().alerts.sounds.clone();
    let s = b
        .packs_install(PackInstallRequest {
            token: p.token.clone(),
            replace: false,
        })
        .unwrap();
    assert_eq!(s.packs.len(), 1);
    assert_eq!(s.packs[0].kinds_on, s.packs[0].kinds);
    assert_eq!(
        b.tele().alerts.sounds,
        sounds_before,
        "installing changes no setting"
    );
    // The token is used up.
    let e = b
        .packs_install(PackInstallRequest {
            token: p.token,
            replace: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale);
    // The same pack again: the preview says so and install refuses.
    let again = previewed(&b);
    assert!(again.same);
    assert_eq!(again.installed.as_deref(), Some("1.0.0"));
    let e = b
        .packs_install(PackInstallRequest {
            token: again.token,
            replace: true,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
}

#[test]
fn another_copy_of_an_installed_id_needs_a_decision() {
    let b = MockBackend::default();
    installed(&b);
    let mut c = crate::packs::read_bytes(super::mock_packs::sample_archive(), None).unwrap();
    c.info.pack_version = "1.1.0".into();
    c.sha256 = "other".into();
    let p = b.packs_hold(c, PackOrigin::File);
    assert_eq!(p.installed.as_deref(), Some("1.0.0"));
    let e = b
        .packs_install(PackInstallRequest {
            token: p.token.clone(),
            replace: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NeedsDecision);
    assert!(e.message.contains("replaces"), "{}", e.message);
    let s = b
        .packs_install(PackInstallRequest {
            token: p.token,
            replace: true,
        })
        .unwrap();
    assert_eq!(s.packs[0].info.pack_version, "1.1.0");
}

#[test]
fn sounds_and_documents_are_reached_by_id_only() {
    let b = MockBackend::default();
    let s = installed(&b);
    let d = b
        .packs_sound_data(PackSoundRef {
            pack: SAMPLE_ID.into(),
            alert: "hull_critical".into(),
            preview: None,
        })
        .unwrap();
    assert_eq!(d.mime, "audio/wav");
    for (pack, alert) in [
        (SAMPLE_ID, "../../etc/passwd"),
        ("../packs", "missile_locked"),
        (SAMPLE_ID, "oxygen_low"),
    ] {
        let e = b
            .packs_sound_data(PackSoundRef {
                pack: pack.into(),
                alert: alert.into(),
                preview: None,
            })
            .unwrap_err();
        assert!(
            matches!(e.code, ErrorCode::NotFound | ErrorCode::Invalid),
            "{e:?}"
        );
    }
    // Documents: switched-on kinds only, with the ids given at install, text as it came.
    let ids: Vec<String> = s.packs[0]
        .docs
        .iter()
        .filter(|d| d.kind == PackKind::Panel)
        .map(|d| d.id.clone().unwrap())
        .collect();
    let docs = b
        .packs_documents(PackDocumentsRequest {
            kind: PackKind::Panel,
        })
        .unwrap();
    assert_eq!(docs.iter().map(|d| d.id.clone()).collect::<Vec<_>>(), ids);
    let want = sample_files()
        .into_iter()
        .find(|(n, _)| n == "panels/speed.json")
        .unwrap()
        .1;
    assert_eq!(docs[0].text.as_bytes(), want.as_slice());
    b.packs_set_kind(PackKindRequest {
        id: SAMPLE_ID.into(),
        kind: PackKind::Panel,
        on: false,
    })
    .unwrap();
    assert!(
        b.packs_documents(PackDocumentsRequest {
            kind: PackKind::Panel
        })
        .unwrap()
        .is_empty()
    );
    let e = b
        .packs_set_kind(PackKindRequest {
            id: "no.such-pack".into(),
            kind: PackKind::Panel,
            on: true,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}

#[test]
fn dev_folders_list_as_local_with_their_errors_and_hand_over_documents() {
    let b = MockBackend::default();
    with_dev(&b);
    let s = b.packs_list().unwrap();
    assert!(s.packs.is_empty());
    assert_eq!(s.dev.len(), 1);
    assert!(s.dev[0].local && s.dev[0].origin.is_none());
    assert_eq!(s.dev_errors.len(), 1);
    assert_eq!(s.dev_errors[0].file, "broken");
    assert!(s.dev_errors[0].reason.contains("pack.json line 3"));
    let docs = b
        .packs_documents(PackDocumentsRequest {
            kind: PackKind::Look,
        })
        .unwrap();
    assert_eq!(docs.len(), 1);
    assert!(docs[0].local);
    assert_eq!(docs[0].id, "dev:example.dev-look:look:dim-red");
    let d = b
        .packs_sound_data(PackSoundRef {
            pack: "example.dev-look".into(),
            alert: "missile_locked".into(),
            preview: None,
        })
        .unwrap();
    assert_eq!(d.alert, "missile_locked");
}

#[test]
fn remove_marks_what_dangles_and_leaves_user_made_things() {
    let b = MockBackend::default();
    let s = installed(&b);
    let p = b.packs_store().get(SAMPLE_ID).unwrap();
    let look = s.packs[0]
        .docs
        .iter()
        .find(|d| d.kind == PackKind::Look)
        .unwrap();
    // A saved layout that uses the look (and a copy the user made), and settings that name
    // the pack.
    let layouts = format!(
        r#"{{"layouts":[{{"hints":{{"look":"{}"}}}}],"looks":{{"user-copy":{{"name":"Dim red (copy)"}}}}}}"#,
        look.id.as_ref().unwrap()
    );
    let mut sounds = b.tele().alerts.sounds.clone();
    sounds.voice = Some(SAMPLE_ID.into());
    sounds.rules.insert(
        "missile_locked".into(),
        SoundChoice::Voice {
            pack: SAMPLE_ID.into(),
        },
    );
    let d = dangling(&p, &sounds, Some(&layouts));
    assert_eq!(d.len(), 3, "{d:?}");
    assert!(d[0].contains("callout voice"));
    assert!(d[1].contains("default sound"));
    assert!(d[2].contains("look \"Dim red\""));
    // Nothing dangles with plain settings and no layouts.
    let plan = b
        .packs_remove_plan(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap();
    assert_eq!((plan.sounds, plan.looks, plan.panels), (2, 1, 1));
    assert!(plan.dangling.is_empty());
    // A bundled voice pack's id is not dangling when an installed copy of it goes.
    let mut p2 = p.clone();
    p2.id = "sedona".into();
    let mut s2 = sounds.clone();
    s2.voice = Some("sedona".into());
    assert!(dangling(&p2, &s2, None).is_empty());
    let settings_before = b.tele().alerts.sounds.clone();
    let after = b
        .packs_remove(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap();
    assert!(after.packs.is_empty());
    assert_eq!(b.tele().alerts.sounds, settings_before);
    let e = b
        .packs_remove(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}

/// Export of a state seeded with secrets finds none of them in the file (cockpit stage 4
/// list: handle, path, device name, token, session data).
#[test]
fn export_of_a_state_seeded_with_secrets_finds_none_of_them() {
    let b = MockBackend::default();
    b.telemetry_sound_import().unwrap();
    let own = b.tele().sounds[0].0.clone();
    b.telemetry_sound_rename(super::telemetry::TelemetrySoundRename {
        id: own.id.clone(),
        name: "SECRET_HANDLE_Pilot42 C:/Users/secret".into(),
    })
    .unwrap();
    let room = super::relay::RelaySettings {
        room: "SECRET_ROOM".into(),
        member_name: Some("SECRET_HANDLE_Pilot42".into()),
        ..Default::default()
    };
    let _ = b.set_relay_settings(super::relay::RelaySettingsRequest {
        settings: room,
        password: Some("SECRET_TOKEN_pw".into()),
    });
    {
        let mut t = b.tele();
        t.alerts.sounds.rules.insert(
            "missile_locked".into(),
            SoundChoice::File {
                file: own.id.clone(),
            },
        );
        t.alerts.sounds.voice = Some("sedona".into());
    }
    let opts = b.packs_export_options().unwrap();
    let mine = opts
        .sounds
        .iter()
        .find(|s| s.source == PackExportSource::Own)
        .unwrap();
    assert!(mine.ticked);
    assert_eq!(mine.alert, "missile_locked");
    let voice: Vec<_> = opts
        .sounds
        .iter()
        .filter(|s| s.source == PackExportSource::Voice)
        .collect();
    assert!(!voice.is_empty());
    assert!(
        voice.iter().all(|s| !s.ticked),
        "voice-plan callouts start unticked"
    );
    let out = b
        .packs_export(PackExportRequest {
            id: "my.sounds".into(),
            name: "My sounds".into(),
            author: "Me".into(),
            license: "CC0-1.0".into(),
            about: String::new(),
            sounds: vec![PackExportPick {
                alert: "missile_locked".into(),
                source: PackExportSource::Own,
                file: Some(own.id.clone()),
                pack: None,
                data: None,
            }],
        })
        .unwrap()
        .unwrap();
    assert_eq!(out.file_name, "my.sounds.codexpack");
    assert_eq!(out.sounds, 1);
    let path = b.packs.base().join("exports/my.sounds.codexpack");
    let zip = std::fs::read(&path).unwrap();
    let c = crate::packs::read_bytes(zip.clone(), None).unwrap();
    // Unpacked too: names, manifest and every byte.
    let mut all = zip;
    all.extend_from_slice(&c.manifest);
    for (s, bytes) in &c.sounds {
        all.extend_from_slice(s.alert.as_bytes());
        all.extend_from_slice(bytes);
    }
    let hay = String::from_utf8_lossy(&all);
    let base = b.packs.base().to_string_lossy().into_owned();
    for secret in [
        "SECRET_HANDLE",
        "SECRET_ROOM",
        "SECRET_TOKEN",
        "Users/secret",
        own.id.as_str(),
        base.as_str(),
        "starorg-codex-mock-packs",
    ] {
        assert!(!hay.contains(secret), "{secret} leaked into the export");
    }
    // A voice line needs a bundled pack that has that line.
    let e = b
        .packs_export(PackExportRequest {
            id: "my.voice".into(),
            name: "Voice".into(),
            author: String::new(),
            license: String::new(),
            about: String::new(),
            sounds: vec![PackExportPick {
                alert: "missile_locked".into(),
                source: PackExportSource::Voice,
                file: None,
                pack: Some("no-such-pack".into()),
                data: Some(String::new()),
            }],
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
}

#[test]
fn packs_over_ipc() {
    let v = super::tests::ipc_on(MockBackend::default(), "packs_list", json!({})).unwrap();
    assert_eq!(v["packs"], json!([]));
    let v =
        super::tests::ipc_on(MockBackend::default(), "packs_preview_folder", json!({})).unwrap();
    assert_eq!(v["origin"], json!("folder"));
    assert_eq!(v["pack"]["info"]["id"], json!(SAMPLE_ID));
    let e = super::tests::ipc_on(
        MockBackend::default(),
        "packs_install",
        json!({"req": {"token": "nope", "replace": false}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], json!("stale"));
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("packs.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "PackKind"),
        names(&[PackKind::Sounds, PackKind::Look, PackKind::Panel])
    );
    assert_eq!(
        ts_union(&ts, "PackOrigin"),
        names(&[PackOrigin::File, PackOrigin::Folder])
    );
    assert_eq!(
        ts_union(&ts, "PackExportSource"),
        names(&[PackExportSource::Own, PackExportSource::Voice])
    );
    let start = ts
        .find("export const PACKS_COMMANDS = [")
        .expect("packs.ts has PACKS_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, PACKS_COMMAND_NAMES);
    for n in PACKS_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

#[test]
fn nothing_pack_related_in_the_cli_or_mcp_server() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for krate in ["crates/starorg-cli", "crates/starorg-mcp"] {
        let mut stack = vec![root.join(krate).join("src")];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let s = std::fs::read_to_string(&p).unwrap();
                    assert!(
                        !s.contains("packs_") && !s.contains("codexpack"),
                        "{}",
                        p.display()
                    );
                }
            }
        }
    }
}

// ---- step 2: pack sounds in the alert sounds, and a pack as hostile input ----------------------

#[test]
fn a_preview_token_is_spent_by_install_or_cancel_and_cannot_be_guessed() {
    let b = MockBackend::default();
    let p = previewed(&b);
    // Guessed, or right but for another pack: nothing.
    for (tok, pack) in [("0".repeat(32), SAMPLE_ID), (p.token.clone(), "other.pack")] {
        let e = b
            .packs_sound_data(PackSoundRef {
                pack: pack.into(),
                alert: "missile_locked".into(),
                preview: Some(tok.clone()),
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
        let e = b
            .packs_install(PackInstallRequest {
                token: "0".repeat(32),
                replace: true,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Stale);
    }
    assert_eq!(p.token.len(), 32, "128 random bits");
    b.packs_cancel_preview(PackPreviewRef {
        token: p.token.clone(),
    })
    .unwrap();
    let e = b
        .packs_install(PackInstallRequest {
            token: p.token.clone(),
            replace: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale);
    assert!(
        b.packs_sound_data(PackSoundRef {
            pack: SAMPLE_ID.into(),
            alert: "missile_locked".into(),
            preview: Some(p.token),
        })
        .is_err()
    );
    // A token of another store (another backend) installs nothing here.
    let other = MockBackend::default();
    let q = previewed(&other);
    let e = b
        .packs_install(PackInstallRequest {
            token: q.token,
            replace: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale);
    assert!(b.packs_list().unwrap().packs.is_empty());
}

#[test]
fn two_previews_of_one_pack_install_once() {
    let b = MockBackend::default();
    let a = previewed(&b);
    let c = previewed(&b);
    b.packs_install(PackInstallRequest {
        token: a.token,
        replace: false,
    })
    .unwrap();
    // The second, taken before the first was added: the same bytes, refused.
    let e = b
        .packs_install(PackInstallRequest {
            token: c.token,
            replace: true,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert_eq!(b.packs_list().unwrap().packs.len(), 1);
}

fn alert_plan(b: &MockBackend, rule: &str) -> starorg_core::telemetry::sounds::SoundPlan {
    b.telemetry_alert_test(super::telemetry::TelemetryAlertTestRequest { rule: rule.into() })
        .unwrap()
        .plan
        .expect("a plan")
}

#[test]
fn a_pack_sound_plays_while_installed_and_falls_back_when_off_or_removed() {
    let b = MockBackend::default();
    {
        let mut t = b.tele();
        t.alerts.notifications = starorg_core::telemetry::Notifications::InAppSound;
        t.alerts.sounds.rules.insert(
            "hull_half".into(),
            SoundChoice::PackSound {
                pack: SAMPLE_ID.into(),
                sound: "missile_locked".into(),
            },
        );
    }
    // Not installed yet: the rule's default (its severity's tone), never silent.
    let p = alert_plan(&b, "hull_half");
    assert_eq!((p.file, p.tone.as_deref()), (None, Some("warn")));
    let settings = b.tele().alerts.clone();
    installed(&b);
    assert_eq!(b.tele().alerts, settings, "install changes no setting");
    let p = alert_plan(&b, "hull_half");
    let file = p.file.unwrap();
    assert_eq!(file, format!("pack:{SAMPLE_ID}:missile_locked"));
    // The window loads exactly that by ids.
    assert!(
        b.packs_sound_data(PackSoundRef {
            pack: SAMPLE_ID.into(),
            alert: "missile_locked".into(),
            preview: None,
        })
        .is_ok()
    );
    // Switched off: the default again; the choice is kept.
    b.packs_set_kind(PackKindRequest {
        id: SAMPLE_ID.into(),
        kind: PackKind::Sounds,
        on: false,
    })
    .unwrap();
    assert_eq!(alert_plan(&b, "hull_half").tone.as_deref(), Some("warn"));
    b.packs_set_kind(PackKindRequest {
        id: SAMPLE_ID.into(),
        kind: PackKind::Sounds,
        on: true,
    })
    .unwrap();
    // The remove dialog names it; removing (while a sound may still be playing) keeps settings.
    let plan = b
        .packs_remove_plan(PackRef {
            id: SAMPLE_ID.into(),
        })
        .unwrap();
    assert!(
        plan.dangling.iter().any(|d| d.contains("Hull half")),
        "{:?}",
        plan.dangling
    );
    b.packs_remove(PackRef {
        id: SAMPLE_ID.into(),
    })
    .unwrap();
    assert_eq!(b.tele().alerts, settings, "remove changes no setting");
    let p = alert_plan(&b, "hull_half");
    assert_eq!((p.file, p.tone.as_deref()), (None, Some("warn")));
    // A late load of the removed sound: not found (the player plays the fallback tone).
    let e = b
        .packs_sound_data(PackSoundRef {
            pack: SAMPLE_ID.into(),
            alert: "missile_locked".into(),
            preview: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}

#[test]
fn an_installed_voice_pack_is_a_callout_voice_and_saves_like_a_bundled_one() {
    use super::telemetry::*;
    let b = MockBackend::default();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/assets/voice/butler");
    let (mut c, _) = crate::packs::read_path(&dir).unwrap();
    // Under an id no bundled pack has, so it is the installed copy that speaks.
    c.info.id = "my_butler".into();
    let p = b.packs_hold(c, PackOrigin::Folder);
    b.packs_install(PackInstallRequest {
        token: p.token,
        replace: false,
    })
    .unwrap();
    let mut a = b.tele().alerts.clone();
    a.notifications = starorg_core::telemetry::Notifications::InAppSound;
    a.sounds.voice = Some("my_butler".into());
    a.sounds.info = SoundChoice::ToneSpeech {
        tone: "info".into(),
    };
    a.sounds.warn = SoundChoice::ToneSpeech {
        tone: "warn".into(),
    };
    b.telemetry_alerts_configure(a).unwrap();
    let plan = alert_plan(&b, "hull_half");
    assert_eq!(plan.voice.map(|v| v.pack).as_deref(), Some("my_butler"));
    // Removed: kept in the settings, spoken by this computer's voice.
    b.packs_remove(PackRef {
        id: "my_butler".into(),
    })
    .unwrap();
    assert_eq!(b.tele().alerts.sounds.voice.as_deref(), Some("my_butler"));
    let plan = alert_plan(&b, "hull_half");
    assert!(plan.voice.is_none() && plan.speech.is_some());
}

/// Whoever makes a pack picks its id: a choice kept from a removed pack would play the new
/// one's sounds, so the preview says which settings name the id before anything is added.
#[test]
fn a_preview_lists_the_settings_that_name_its_id_already() {
    let b = MockBackend::default();
    assert!(previewed(&b).named_by.is_empty());
    let sound = |s: &str| SoundChoice::PackSound {
        pack: SAMPLE_ID.into(),
        sound: s.into(),
    };
    {
        let mut t = b.tele();
        let s = &mut t.alerts.sounds;
        s.voice = Some(SAMPLE_ID.into());
        s.critical = sound("hull_critical");
        s.rules.insert("hull_half".into(), sound("missile_locked"));
        s.rules.insert("oxygen_low".into(), sound("oxygen_low"));
        s.rules.insert(
            "health_low".into(),
            SoundChoice::Voice {
                pack: SAMPLE_ID.into(),
            },
        );
        s.events.insert("qt_route".into(), sound("missile_locked"));
        s.rules.insert(
            "boost_low".into(),
            SoundChoice::PackSound {
                pack: "other.pack".into(),
                sound: "missile_locked".into(),
            },
        );
    }
    let n = previewed(&b).named_by;
    assert_eq!(n.len(), 3, "{n:?}");
    assert!(n[0].contains("callout voice") && n[0].contains("not a voice"));
    assert!(
        n[1].ends_with("play for the default critical sound, Hull half, Qt route."),
        "{}",
        n[1]
    );
    assert!(
        n[2].ends_with("stays for Health low, Oxygen low."),
        "{}",
        n[2]
    );
    // A voice pack: its recordings speak at once. A long list is cut.
    let mut c = crate::packs::read_bytes(super::mock_packs::sample_archive(), None).unwrap();
    c.info.sounds_kind = "voice".into();
    let mut s = b.tele().alerts.sounds.clone();
    s.rules.clear();
    for i in 0..9 {
        s.rules.insert(format!("rule_{i}"), sound("missile_locked"));
    }
    let n = named_by(&c, &s);
    assert!(n[0].contains("its recordings speak"), "{n:?}");
    assert!(n[1].ends_with("and 5 more."), "{n:?}");
}
