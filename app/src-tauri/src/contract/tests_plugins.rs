//! Plugins list contract tests: samples for the four commands and the event (from the real
//! host over the mock's scripted plugins), the TS mirror's unions and command list, and the
//! commands over IPC. Synthetic values only; the host itself is tested in
//! `starorg-plugin-host`.

use super::mock::MockBackend;
use super::open::OpenScreen;
use super::plugin_links::*;
use super::plugins::*;
use super::tests::{app_src, names, ts_union};
use serde_json::{Value, json};

fn row<'a>(l: &'a PluginList, id: &str) -> &'a PluginInfo {
    l.plugins.iter().find(|p| p.id == id).expect(id)
}

fn set(b: &MockBackend, id: &str, enabled: bool, confirm: bool) -> PluginSetResult {
    b.plugin_set_enabled(PluginSetRequest {
        id: id.into(),
        enabled,
        confirm,
    })
    .unwrap()
}

/// Plugins samples, merged into samples.gen.json by `tests::samples`.
pub(super) fn plugin_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let list = b.plugins_list().unwrap();
    let confirm = set(&b, "tools.starorg.telemetry", false, false);
    let setup = set(&b, "tools.starorg.telemetry", true, false);
    let refused = set(&b, "com.example.lights", true, false);
    let mcp_on = set(&b, "tools.starorg.mcp", true, false);
    let retry = b
        .plugin_retry(PluginIdRequest {
            id: "com.example.overlay".into(),
        })
        .unwrap();
    let option = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "compact".into(),
            on: true,
            value: None,
        })
        .unwrap();
    let audit = b.plugins_audit().unwrap();
    vec![
        ("plugin_set_option", json!(option)),
        ("plugins_list", json!(list)),
        ("plugins_event", json!(list)),
        ("plugin_set_enabled", json!(mcp_on)),
        ("plugin_set_enabled_needs_confirm", json!(confirm)),
        ("plugin_set_enabled_needs_setup", json!(setup)),
        ("plugin_set_enabled_refused", json!(refused)),
        ("plugin_retry", json!(retry)),
        ("plugins_audit", json!(audit)),
        ("plugins_list_packages", json!(packages_list(&list))),
        ("plugin_review", json!(review(None))),
        ("plugin_review_update", json!(review(Some("1.1.0")))),
        ("plugin_review_private", json!(private_review())),
        ("plugin_review_new_maker", json!(new_maker_review())),
        ("private_keys", json!(private_keys())),
        ("plugin_link_event", json!(PLUGIN_LINK_EVENT)),
        ("plugin_link_pending", json!(Some(link_question()))),
        (
            "plugin_link_pending_off",
            json!(PluginLinkPending::Off {
                ticket: 4,
                id: "tools.starorg.private1".into(),
                plugin: "Private plugin 1".into(),
                own_id: Some("org.example.notes".into()),
            }),
        ),
        (
            "plugin_link_pending_page",
            json!(PluginLinkPending::Page {
                id: "tools.starorg.private1".into()
            }),
        ),
        (
            "plugin_link_pending_ignored",
            json!(PluginLinkPending::Ignored),
        ),
        ("plugin_link_pending_none", json!(None::<PluginLinkPending>)),
        (
            "plugin_link_answer",
            json!(PluginLinkAnswered {
                page: Some("tools.starorg.private1".into())
            }),
        ),
        ("plugin_links", json!(links_and_buttons())),
        (
            "plugin_open",
            json!(PluginOpened {
                screen: Some(OpenScreen::Mining)
            }),
        ),
        ("plugin_open_web", json!(PluginOpened { screen: None })),
        ("plugin_values", json!(value_sources())),
        (
            "plugins_kept_data",
            json!(PluginKeptData {
                items: vec![PluginKeptItem {
                    id: "com.example.oldfeed".into(),
                    bytes: 3 << 20,
                }],
            }),
        ),
    ]
}

/// One of each kind, and a plugin that is not installed.
fn value_sources() -> Vec<PluginValueSource> {
    let def = |name: &str, kind| PluginValueDef {
        name: name.into(),
        kind,
    };
    let number = PluginValueKind::Number {
        unit: "s".into(),
        min: 0.0,
        max: 3600.0,
    };
    let keys = vec!["IDLE".into(), "BUSY".into()];
    vec![
        PluginValueSource {
            id: "com.example.feed".into(),
            slug: "feed".into(),
            name: "Feed".into(),
            installed: true,
            values: vec![
                def("done", PluginValueKind::Count),
                def("mode", PluginValueKind::State { keys }),
                def("note", PluginValueKind::Text { max_chars: 32 }),
                def("queue", number),
                def("ready", PluginValueKind::Bool),
            ],
        },
        PluginValueSource {
            id: "com.example.other".into(),
            slug: "other".into(),
            name: "Other".into(),
            installed: false,
            values: Vec::new(),
        },
    ]
}

/// Sandboxed plugins as a build with some slots serves them: one that runs with an update
/// waiting, one that is blocked, a file the official list does not have, and an empty slot.
/// Made up: the real rows are tested in `plugins/sandbox/`.
pub(super) fn packages_list(from: &PluginList) -> PluginList {
    let waiting = |code: &str, text: &str| PluginStateInfo::Waiting {
        cause: PluginWaitCause::Own {
            reason: PluginReason {
                code: code.into(),
                text: text.into(),
                fix: None,
            },
        },
    };
    let plugin = |id: &str, name: &str, package: PluginPackage| PluginInfo {
        id: id.into(),
        name: name.into(),
        description: "A made-up sandboxed plugin.".into(),
        version: "0.0.0".into(),
        enabled: package.installed.is_some(),
        state: match package.state.as_str() {
            "ready" => PluginStateInfo::Running,
            "not_installed" => PluginStateInfo::Off,
            code => waiting(code, &package.text),
        },
        activity: (package.state == "ready").then(|| "Connected".into()),
        kinds: vec!["sink".into()],
        experimental: false,
        requires: Vec::new(),
        optional: Vec::new(),
        used_by: Vec::new(),
        held_by: Vec::new(),
        grants: Vec::new(),
        setup: None,
        note: None,
        options: Vec::new(),
        package: Some(package),
        ..from.plugins[0].clone()
    };
    let installed = |listed: bool| PluginInstalled {
        version: "1.1.0".into(),
        sha256: "3f".repeat(32),
        key_id: "0123456789ABCDEF".into(),
        origin: if listed {
            PluginPackageOrigin::Index
        } else {
            PluginPackageOrigin::File
        },
        listed,
        installed_at: "2026-12-29T12:00:00Z".into(),
        update: None,
        not_offered: false,
        yanked: false,
        grants: vec!["net:api.example.org".into()],
        log: None,
        memory: None,
        content: PluginContentCounts::default(),
        data: None,
        saved_bytes: 0,
    };
    let package = |state: &str, text: &str, installed| PluginPackage {
        state: state.into(),
        text: text.into(),
        sent_today: 0,
        sent_per_day: 4 << 20,
        signed_in: false,
        sign_in_phase: PluginSignInPhase::None,
        installed,
    };
    let feed = PluginInstalled {
        update: Some("1.2.0".into()),
        grants: [
            "content:looks+panels+overlays",
            "data:209715200",
            "log:events",
            "net:api.example.org",
        ]
        .map(Into::into)
        .to_vec(),
        log: Some(PluginLogLevel {
            now: PluginLogPick::Events,
            asked: PluginLogPick::Redacted,
        }),
        memory: Some(32 << 20),
        content: PluginContentCounts {
            looks: 1,
            panels: 2,
            mfds: 0,
            overlays: 1,
        },
        data: Some(PluginData {
            used: 12 << 20,
            limit: 50 << 20,
            asked: 200 << 20,
            state: PluginDataState::Ok,
        }),
        saved_bytes: (12 << 20) + 300,
        ..installed(true)
    };
    PluginList {
        packages: Some(PluginPackagesInfo {
            from_file: true,
            list_unreadable: false,
            stop_list_damaged: false,
        }),
        plugins: vec![
            plugin(
                "com.example.feed",
                "Example feed",
                PluginPackage {
                    sent_today: 48_200,
                    ..package("ready", "", Some(feed))
                },
            ),
            plugin(
                "com.example.stopped",
                "Example stopped",
                package(
                    "blocked_by_starorg",
                    "Stopped by StarOrg: security problem",
                    Some(installed(true)),
                ),
            ),
            plugin(
                "com.example.fromfile",
                "Example from a file",
                package(
                    "ready",
                    "",
                    Some(PluginInstalled {
                        yanked: true,
                        ..installed(false)
                    }),
                ),
            ),
            plugin(
                "com.example.empty",
                "Example not installed",
                package("not_installed", "not installed", None),
            ),
        ],
        ..from.clone()
    }
}

/// A review of the empty slot, or the update of `previous`.
fn review(previous: Option<&str>) -> PluginReview {
    let line = |kind: &str, text: &str, more| PluginReviewLine {
        kind: kind.into(),
        text: text.into(),
        more,
    };
    let level = |pick, text: Option<&str>, louder: Option<&str>| PluginReviewLevel {
        pick,
        text: text.map(Into::into),
        louder: louder.map(Into::into),
    };
    let louder = "This plugin can send what happens in your game to api.example.org.";
    let first = previous.is_none();
    PluginReview {
        ticket: 1,
        id: if first {
            "com.example.empty"
        } else {
            "com.example.feed"
        }
        .into(),
        name: if first {
            "Example not installed"
        } else {
            "Example feed"
        }
        .into(),
        version: if first { "1.0.0" } else { "1.2.0" }.into(),
        sha256: "a7".repeat(32),
        key_id: "0123456789ABCDEF".into(),
        origin: PluginPackageOrigin::File,
        standing: "published".into(),
        standing_text: "Published version".into(),
        previous: previous.map(Into::into),
        replaces_unpublished: false,
        lines: vec![
            line("net", "Internet: sends to api.example.org", false),
            line("storage", "Saved values: up to 64 KiB on this PC", !first),
        ],
        dropped: if first {
            Vec::new()
        } else {
            vec!["memory".into()]
        },
        content: vec![PluginReviewContent {
            kind: "panels".into(),
            name: "status".into(),
            change: if first { "new" } else { "changed" }.into(),
            document: Some("{\"format\":1,\"name\":\"Status\"}".into()),
        }],
        levels: if first {
            vec![
                level(PluginLogPick::Off, None, None),
                level(
                    PluginLogPick::Events,
                    Some("Reads what happens in your game, without the text of the log"),
                    Some(louder),
                ),
            ]
        } else {
            Vec::new()
        },
        louder: (!first).then(|| louder.into()),
        private: None,
    }
}

const PRIVATE_KEY_ID: &str = "00112233445566FF";

/// A file signed with a key of the user's. The words are the app's own; the real ones are tested
/// in `plugins/sandbox/`.
fn private_review() -> PluginReview {
    let own = review(None);
    PluginReview {
        id: "tools.starorg.private1".into(),
        name: "Private plugin 1".into(),
        key_id: PRIVATE_KEY_ID.into(),
        origin: PluginPackageOrigin::Private,
        standing: "private".into(),
        standing_text: format!(
            "Private plugin. StarOrg has not seen or checked this file. It is signed with the \
             key \"my key\" ({PRIVATE_KEY_ID}), which you trust."
        ),
        content: Vec::new(),
        private: Some(PrivateReviewInfo {
            own_id: "org.example.bridge".into(),
            label: "my key".into(),
            new_maker: None,
            removed_before: false,
            same_version: false,
            options: Vec::new(),
        }),
        ..own
    }
}

/// The same file on a PC that does not know its maker's key yet.
fn new_maker_review() -> PluginReview {
    let known = private_review();
    PluginReview {
        standing_text: format!(
            "Private plugin. StarOrg has not seen or checked this file. It is the first one from \
             this maker on this PC (key {PRIVATE_KEY_ID}). Only install it if you trust whoever \
             gave it to you."
        ),
        private: known.private.map(|p| PrivateReviewInfo {
            label: p.own_id.clone(),
            new_maker: Some(["0123 4567 89ab cdef"; 4].join(" ")),
            ..p
        }),
        ..known
    }
}

fn private_keys() -> PrivateKeys {
    PrivateKeys {
        state: PrivateKeysState::Ok,
        text: String::new(),
        nobodys_data: false,
        max_keys: 4,
        keys: vec![PrivateKeyInfo {
            key_id: PRIVATE_KEY_ID.into(),
            label: "my key".into(),
            added_at: "2026-12-29T12:00:00Z".into(),
        }],
        plugins: vec![PrivatePluginInfo {
            slot: "tools.starorg.private1".into(),
            own_id: "org.example.bridge".into(),
            key_id: PRIVATE_KEY_ID.into(),
            installed: true,
        }],
    }
}

fn link_question() -> PluginLinkPending {
    let value = |name: &str, text: &str| PluginLinkValue {
        name: name.into(),
        text: text.into(),
    };
    PluginLinkPending::Ask {
        ticket: 3,
        id: "tools.starorg.private1".into(),
        plugin: "Private plugin 1".into(),
        own_id: Some("org.example.notes".into()),
        link: "add_note".into(),
        label: "Add a note".into(),
        values: vec![
            value("note", "Meet at the test station"),
            value("count", "2"),
        ],
        opens_page: false,
    }
}

fn links_and_buttons() -> PluginLinks {
    let param = |name: &str, required, kind| PluginLinkParam {
        name: name.into(),
        required,
        kind,
    };
    let link = |name: &str, label: &str, params: Vec<PluginLinkParam>| PluginLink {
        name: name.into(),
        label: label.into(),
        opens_page: params.is_empty(),
        always: false,
        params,
    };
    let choices = vec!["short".into(), "long".into()];
    PluginLinks {
        file: "7a".repeat(32),
        links: vec![
            link(
                "add_note",
                "Add a note",
                vec![
                    param("note", true, PluginLinkParamKind::Text { max_length: 80 }),
                    param(
                        "count",
                        false,
                        PluginLinkParamKind::Number {
                            min: 0.0,
                            max: 99.0,
                        },
                    ),
                    param("kind", false, PluginLinkParamKind::Choice { choices }),
                    param("loud", false, PluginLinkParamKind::Bool),
                ],
            ),
            link("show", "Show the notes", Vec::new()),
        ],
        opens: vec![
            PluginOpen {
                name: "manual".into(),
                label: "Read the manual".into(),
                address: Some("docs.example.org/notes".into()),
                screen: None,
            },
            PluginOpen {
                name: "mining".into(),
                label: "Where to mine".into(),
                address: None,
                screen: Some(OpenScreen::Mining),
            },
        ],
    }
}

/// The TypeScript side has the same commands, answers and screen names, and the plugin crate the
/// same screens.
#[test]
fn plugin_links_are_mirrored() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib");
    let ts = std::fs::read_to_string(src.join("contract/pluginlinks.ts")).unwrap();
    let answers = [
        PluginLinkAnswer::Cancel,
        PluginLinkAnswer::Open,
        PluginLinkAnswer::Always,
    ];
    assert_eq!(ts_union(&ts, "PluginLinkAnswer"), names(&answers));
    let list = PLUGIN_LINK_COMMAND_NAMES
        .iter()
        .map(|n| format!("'{n}'"))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(
        ts.contains(&format!("PLUGIN_LINK_COMMANDS = [{list}]")),
        "{list}"
    );
    assert!(ts.contains(&format!("PLUGIN_LINK_EVENT = '{PLUGIN_LINK_EVENT}'")));
    for n in PLUGIN_LINK_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
        for window in ["telemetry-display", crate::game_overlay::LABEL] {
            assert!(!crate::display::display_may_call(window, n), "{n}");
        }
    }
    let labels = std::fs::read_to_string(src.join("openlink.ts")).unwrap();
    let ours = OpenScreen::ALL.map(|s| (s.name(), s.label()));
    assert_eq!(ours, starorg_plugin_api::manifest::OPEN_SCREENS);
    for (name, label) in ours {
        assert!(labels.contains(&format!("  {name}: '{label}',")), "{name}");
    }
}

/// A build without the feature `sandbox`, which the plain mock stands for: the list says nothing of any, and every command
/// for them answers so. No display and no overlay window may call one.
#[test]
fn without_sandboxed_plugins_nothing_is_said_of_them() {
    let b = MockBackend::default();
    let l = json!(b.plugins_list().unwrap());
    assert!(l.get("packages").is_none());
    assert!((l["plugins"].as_array().unwrap().iter()).all(|p| p.get("package").is_none()));
    let id = json!({ "id": "com.example.feed" });
    for (command, req) in [
        ("plugin_review_index", id.clone()),
        ("plugin_review_file", Value::Null),
        ("plugin_review_cancel", json!({ "ticket": 1 })),
        ("plugin_install", json!({ "ticket": 1 })),
        (
            "plugin_set_log",
            json!({ "id": "com.example.feed", "log": "raw" }),
        ),
        (
            "plugin_set_data_limit",
            json!({ "id": "com.example.feed", "bytes": 1 }),
        ),
        ("plugin_delete_data", id.clone()),
        ("plugin_start_empty", id.clone()),
        ("plugin_sign_in", id.clone()),
        ("plugin_sign_out", id.clone()),
        (
            "plugin_uninstall",
            json!({ "id": "com.example.feed", "saved": "keep" }),
        ),
        ("plugins_remove_all", Value::Null),
        ("plugins_repair_stop_list", Value::Null),
        ("plugins_kept_data", Value::Null),
        ("plugin_delete_kept", id),
        ("private_keys", Value::Null),
        ("private_keys_retry", Value::Null),
        ("private_key_add", json!({ "key": "x", "label": "x" })),
        (
            "private_key_remove",
            json!({ "key_id": "0123456789ABCDEF", "saved": "keep" }),
        ),
        ("private_keys_start_anew", json!({ "saved": "keep" })),
        ("plugin_links", json!({ "id": "com.example.feed" })),
        (
            "plugin_link_ask_again",
            json!({ "id": "com.example.feed", "name": "show" }),
        ),
        (
            "plugin_open",
            json!({ "id": "com.example.feed", "name": "show", "file": "" }),
        ),
    ] {
        let e = super::tests::ipc(command, json!({ "req": req })).unwrap_err();
        assert_eq!(e["code"], "invalid", "{command}");
        assert_eq!(
            e["message"], "not available in this version of the app",
            "{command}"
        );
        for window in ["telemetry-display", crate::game_overlay::LABEL] {
            assert!(!crate::display::display_may_call(window, command));
        }
    }
    // Whose live values there are: nobody's, for the windows that draw panels.
    let none = super::tests::ipc("plugin_values", json!({})).unwrap();
    assert_eq!(none, json!([]));
    assert!(crate::display::display_may_call(
        "telemetry-display",
        "plugin_values"
    ));
    assert!(!crate::display::display_may_call(
        crate::game_overlay::LABEL,
        "plugin_values"
    ));
    // An uninstall without an answer about the saved data is no request.
    let none = json!({"req": {"id": "com.example.feed"}});
    assert!(super::tests::ipc("plugin_uninstall", none).is_err());
}

#[test]
fn the_mock_shows_every_state() {
    let b = MockBackend::default();
    let l = b.plugins_list().unwrap();
    assert_eq!(l.api, "1");
    assert_eq!(l.error, None);
    let state = |id: &str| row(&l, id).state.clone();
    match state("tools.starorg.telemetry") {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Own { reason },
        } => {
            assert_eq!(reason.code, "pick_channel");
            assert_eq!(reason.fix.as_deref(), Some("telemetry"));
        }
        s => panic!("{s:?}"),
    }
    match state("tools.starorg.bridge") {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                id, state, reason, ..
            },
        } => {
            assert_eq!(id, "tools.starorg.telemetry");
            assert_eq!(state, PluginProviderState::Waiting);
            assert_eq!(reason.unwrap().text, "pick a channel");
        }
        s => panic!("{s:?}"),
    }
    assert_eq!(state("tools.starorg.mcp"), PluginStateInfo::Off);
    assert!(matches!(
        state("com.example.overlay"),
        PluginStateInfo::Failed { .. }
    ));
    assert_eq!(
        state("com.example.lights"),
        PluginStateInfo::Unavailable {
            why: PluginUnavailable::NotInThisBuild,
            provider: None
        }
    );
    assert_eq!(state("com.example.clock"), PluginStateInfo::Running);
    assert_eq!(state("com.example.panel"), PluginStateInfo::Running);
    assert_eq!(row(&l, "com.example.clock").held_by, ["com.example.panel"]);
    // Start order: the provider before its dependents.
    let ids: Vec<&str> = l.plugins.iter().map(|p| p.id.as_str()).collect();
    let pos = |id| ids.iter().position(|x| *x == id).unwrap();
    assert!(pos("tools.starorg.telemetry") < pos("tools.starorg.bridge"));
    assert!(pos("com.example.clock") < pos("com.example.panel"));
    let t = row(&l, "tools.starorg.telemetry");
    assert_eq!(t.tier, "Built-in");
    assert_eq!(t.setup.as_deref(), Some("telemetry"));
    assert_eq!(
        t.note.as_deref(),
        Some("The telemetry line is removed from USER.cfg.")
    );
    assert_eq!(t.used_by[0].name, "Telemetry bridge");
    assert!(row(&l, "tools.starorg.mcp").session_only);
    // The two groups: the app's own, and integrations with others (examples: no party stated).
    assert_eq!(t.party, PluginParty::First);
    assert_eq!(row(&l, "tools.starorg.dumpers").party, PluginParty::Third);
    assert_eq!(row(&l, "com.example.clock").party, PluginParty::First);
    // Dumper's Repo: off until the backend is attached and its switch is on.
    assert!(!row(&l, "tools.starorg.dumpers").enabled);
}

/// Dumper's Repo's switch is `network.dumpers`: the list's switch saves the setting, a saved
/// setting moves the switch, and while it is off "Sync now" is refused (`network-off`) with
/// the key kept.
#[test]
fn dumpers_repo_is_the_network_switch() {
    use super::Backend;
    use super::types::{DumpersKeyRequest, ErrorCode};
    let b = builtins();
    let id = "tools.starorg.dumpers";
    let on = |b: &MockBackend| row(&b.plugins_list().unwrap(), id).enabled;
    assert!(!on(&b), "off by default");
    b.set_dumpers_key(DumpersKeyRequest {
        key: Some(format!("tp_{}", "c".repeat(48))),
    })
    .unwrap();
    assert_eq!(b.dumpers_sync().unwrap_err().code, ErrorCode::NetworkOff);
    let r = set(&b, id, true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.get_settings().unwrap().network.dumpers);
    assert_eq!(row(&r.list, id).state, PluginStateInfo::Running);
    assert_eq!(b.dumpers_sync().unwrap().added, 3);
    // Settings, then the list: one value.
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = false;
    b.save_settings(s).unwrap();
    assert!(!on(&b));
    assert_eq!(b.dumpers_sync().unwrap_err().code, ErrorCode::NetworkOff);
    assert!(b.dumpers_status().unwrap().key_set, "off keeps the key");
    // 2.1's switch on: the plugin reads on.
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    b.save_settings(s).unwrap();
    assert!(on(&b));
}

#[test]
fn switching_a_provider_off_asks_first_and_pauses_on_confirm() {
    let b = MockBackend::default();
    let r = set(&b, "com.example.clock", false, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsConfirm);
    assert_eq!(r.pauses[0].id, "com.example.panel");
    assert_eq!(
        row(&r.list, "com.example.clock").state,
        PluginStateInfo::Running
    );
    let r = set(&b, "com.example.clock", false, true);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    let panel = row(&r.list, "com.example.panel");
    assert!(panel.enabled, "a paused dependent keeps its switch");
    assert!(matches!(
        &panel.state,
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                state: PluginProviderState::Off,
                ..
            }
        }
    ));
    let r = set(&b, "com.example.clock", true, false);
    assert_eq!(
        row(&r.list, "com.example.panel").state,
        PluginStateInfo::Running
    );
    // Telemetry cannot be switched on in one click.
    let r = set(&b, "tools.starorg.telemetry", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsSetup);
    assert_eq!(r.setup.as_deref(), Some("telemetry"));
}

#[test]
fn the_audit_names_ids_and_counts_only() {
    let b = MockBackend::default();
    set(&b, "tools.starorg.mcp", true, false);
    set(&b, "tools.starorg.mcp", false, false);
    let a = b.plugins_audit().unwrap();
    assert!(
        a.entries
            .iter()
            .any(|e| e.plugin == "tools.starorg.mcp" && e.kind == "started")
    );
    for e in &a.entries {
        assert_eq!(e.at, "2026-12-23T04:26:40Z");
        assert!(e.count >= 1);
    }
}

/// Options: the `bool` fields of `[settings]`, with their defaults until set; an unknown key is
/// refused and nothing changes.
#[test]
fn options_show_on_the_row_and_change_without_starting_anything() {
    let b = MockBackend::default();
    let l = b.plugins_list().unwrap();
    let p = row(&l, "com.example.panel");
    let keys: Vec<(&str, bool)> = p.options.iter().map(|o| (o.key.as_str(), o.on)).collect();
    assert_eq!(keys, [("compact", false), ("seconds", true)]);
    let state = p.state.clone();
    let l = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "seconds".into(),
            on: false,
            value: None,
        })
        .unwrap();
    let p = row(&l, "com.example.panel");
    assert!(p.options.iter().any(|o| o.key == "seconds" && !o.on));
    assert_eq!(p.state, state);
    let e = b
        .plugin_set_option(PluginOptionRequest {
            id: "com.example.panel".into(),
            key: "nope".into(),
            on: true,
            value: None,
        })
        .unwrap_err();
    assert_eq!(e.code, super::types::ErrorCode::Invalid);
    assert!(
        row(&b.plugins_list().unwrap(), "tools.starorg.mcp")
            .options
            .is_empty()
    );
}

/// A choice (an `enum` field): Navigation's stop distance, 2 km until picked, only its own values.
#[test]
fn a_choice_shows_its_values_and_takes_only_one_of_them() {
    let b = MockBackend::default().with_builtin_plugins();
    let nav = |l: &PluginList| {
        row(l, crate::plugins::NAV_ID)
            .options
            .iter()
            .find(|o| o.key == "arrive")
            .cloned()
            .unwrap()
    };
    let o = nav(&b.plugins_list().unwrap());
    assert_eq!(o.choices, ["Off", "500 m", "1 km", "2 km", "5 km"]);
    assert_eq!((o.value.as_deref(), o.on), (Some("2 km"), false));
    let set = |value: &str| {
        b.plugin_set_option(PluginOptionRequest {
            id: crate::plugins::NAV_ID.into(),
            key: "arrive".into(),
            on: false,
            value: Some(value.into()),
        })
    };
    assert_eq!(nav(&set("5 km").unwrap()).value.as_deref(), Some("5 km"));
    assert_eq!(
        set("3 km").unwrap_err().code,
        super::types::ErrorCode::Invalid
    );
    assert_eq!(nav(&set("Off").unwrap()).value.as_deref(), Some("Off"));
    let json = serde_json::to_value(&o).unwrap();
    assert_eq!(json["value"], "2 km");
    let l = b.plugins_list().unwrap();
    let clip = row(&l, crate::plugins::NAV_ID)
        .options
        .iter()
        .find(|o| o.key == "clipboard")
        .unwrap();
    let switch = serde_json::to_value(clip).unwrap();
    assert!(
        switch.get("choices").is_none() && switch.get("value").is_none(),
        "a switch as before: {switch}"
    );
}

#[test]
fn plugins_over_ipc() {
    let v = super::tests::ipc("plugins_list", json!({})).unwrap();
    assert_eq!(v["api"], json!("1"));
    let v = super::tests::ipc(
        "plugin_set_enabled",
        json!({"req": {"id": "tools.starorg.mcp", "enabled": true}}),
    )
    .unwrap();
    assert_eq!(v["outcome"], json!("done"));
    let v = super::tests::ipc(
        "plugin_retry",
        json!({"req": {"id": "com.example.overlay"}}),
    )
    .unwrap();
    assert!(v["plugins"].is_array());
    let v = super::tests::ipc("plugins_audit", json!({})).unwrap();
    assert!(v["entries"].is_array());
}

#[test]
fn ts_mirror_lists_every_variant_and_command() {
    let ts = std::fs::read_to_string(app_src().join("plugins.ts")).unwrap();
    assert_eq!(
        ts_union(&ts, "PluginSetOutcome"),
        names(&[
            PluginSetOutcome::Done,
            PluginSetOutcome::NeedsConfirm,
            PluginSetOutcome::NeedsSetup,
            PluginSetOutcome::Refused,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginProviderState"),
        names(&[
            PluginProviderState::Off,
            PluginProviderState::Waiting,
            PluginProviderState::Failed,
            PluginProviderState::Unavailable,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginParty"),
        names(&[PluginParty::First, PluginParty::Third])
    );
    assert_eq!(
        ts_union(&ts, "PluginUnavailable"),
        names(&[
            PluginUnavailable::NotInThisBuild,
            PluginUnavailable::StoreBuild,
            PluginUnavailable::Platform,
            PluginUnavailable::Provider,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginPackageOrigin"),
        names(&[
            PluginPackageOrigin::Index,
            PluginPackageOrigin::File,
            PluginPackageOrigin::Private,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PrivateKeysState"),
        names(&[
            PrivateKeysState::Ok,
            PrivateKeysState::Unreadable,
            PrivateKeysState::NotOpened,
            PrivateKeysState::NoKeyring,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginSignInPhase"),
        names(&[
            PluginSignInPhase::None,
            PluginSignInPhase::Waiting,
            PluginSignInPhase::Refused,
            PluginSignInPhase::Failed,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginLogPick"),
        names(&[
            PluginLogPick::Off,
            PluginLogPick::Events,
            PluginLogPick::Redacted,
            PluginLogPick::Raw,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginDataState"),
        names(&[
            PluginDataState::Ok,
            PluginDataState::New,
            PluginDataState::Newer,
            PluginDataState::Damaged,
            PluginDataState::Unreadable,
        ])
    );
    assert_eq!(
        ts_union(&ts, "PluginSavedAnswer"),
        names(&[PluginSavedAnswer::Keep, PluginSavedAnswer::Delete])
    );
    let start = ts
        .find("export const PLUGIN_COMMANDS = [")
        .expect("plugins.ts has PLUGIN_COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, PLUGIN_COMMAND_NAMES);
    assert!(ts.contains(&format!("PLUGINS_EVENT = '{PLUGINS_EVENT}'")));
    for n in PLUGIN_COMMAND_NAMES {
        assert!(super::COMMAND_NAMES.contains(n), "{n}");
    }
}

/// The mock with the compiled-in plugins over it, shared and attached as `crate::run` does.
fn builtins() -> std::sync::Arc<MockBackend> {
    let b = std::sync::Arc::new(MockBackend::default().with_builtin_plugins());
    let shared: std::sync::Arc<dyn super::Backend> = b.clone();
    b.plugins_attach(std::sync::Arc::downgrade(&shared));
    b
}

#[test]
fn old_and_new_paths_agree() {
    use super::Backend;
    use super::telemetry::{TelemetryBackend, TelemetryBridgeSettings};
    use super::types::McpToggle;
    let b = builtins();
    let l = b.plugins_list().unwrap();
    let ids: Vec<&str> = l.plugins.iter().map(|p| p.id.as_str()).collect();
    let mut want = vec![
        "tools.starorg.telemetry",
        "tools.starorg.bridge",
        "tools.starorg.mcp",
        "tools.starorg.virpil",
        "tools.starorg.relay",
        "tools.starorg.joysticks",
        "tools.starorg.nav",
        "tools.starorg.settingsbackup",
        "tools.starorg.tradelog",
        "tools.starorg.devtools",
        "tools.starorg.dumpers",
    ];
    // No row for the relay in a build without it; with `relay-plugin` it is a slot, after the
    // built-ins.
    want.retain(|id| *id != "tools.starorg.relay" || cfg!(feature = "relay"));
    if cfg!(feature = "relay-plugin") {
        want.push("tools.starorg.relay");
    }
    assert_eq!(ids, want);
    // The mock starts with the relay plugin on, for the relay's own screens; config.toml's
    // default is off (tests/real_plugins.rs).
    let relay_on = |id: &str| crate::relay::RELAY_AVAILABLE && id == "tools.starorg.relay";
    assert!(
        l.plugins.iter().all(|p| p.enabled == relay_on(&p.id)),
        "all off by default"
    );
    // MCP: Settings' card switch, then the list.
    b.set_mcp_enabled(McpToggle { enabled: true }).unwrap();
    let mcp = |b: &MockBackend| row(&b.plugins_list().unwrap(), "tools.starorg.mcp").clone();
    assert!(mcp(&b).enabled);
    assert_eq!(mcp(&b).state, PluginStateInfo::Running);
    b.set_mcp_enabled(McpToggle { enabled: false }).unwrap();
    assert_eq!(mcp(&b).state, PluginStateInfo::Off);
    // And the list's switch, then the card.
    set(&b, "tools.starorg.mcp", true, false);
    assert!(b.mcp_status().unwrap().running);
    set(&b, "tools.starorg.mcp", false, false);
    assert!(!b.mcp_status().unwrap().running);
    // The bridge: the list's switch is `[bridge] enabled`.
    let r = set(&b, "tools.starorg.bridge", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.telemetry_bridge_prefs().enabled);
    assert!(matches!(
        &row(&r.list, "tools.starorg.bridge").state,
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider {
                state: PluginProviderState::Off,
                ..
            }
        }
    ));
    set(&b, "tools.starorg.bridge", false, false);
    assert!(!b.telemetry_bridge_prefs().enabled);
    // Settings' bridge section, then the list.
    b.telemetry_bridge_configure(TelemetryBridgeSettings {
        enabled: true,
        port: starorg_core::config::BRIDGE_PORT,
    })
    .unwrap();
    assert!(row(&b.plugins_list().unwrap(), "tools.starorg.bridge").enabled);
    // Live telemetry cannot be switched on from the list: it needs its setup.
    let r = set(&b, "tools.starorg.telemetry", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsSetup);
    assert_eq!(r.setup.as_deref(), Some("telemetry"));
    assert!(!b.telemetry_status().unwrap().settings.enabled);
    // On as Settings would leave it: the list follows, and switching it off there asks first
    // (the bridge pauses), then goes through Settings' own off path.
    b.tele().settings.enabled = true;
    let l = b.plugins_list().unwrap();
    assert!(row(&l, "tools.starorg.telemetry").enabled);
    let r = set(&b, "tools.starorg.telemetry", false, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsConfirm);
    assert_eq!(r.pauses[0].id, "tools.starorg.bridge");
    assert!(
        b.telemetry_status().unwrap().settings.enabled,
        "nothing changed"
    );
    let r = set(&b, "tools.starorg.telemetry", false, true);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(!b.telemetry_status().unwrap().settings.enabled);
    let bridge = row(&r.list, "tools.starorg.bridge");
    assert!(bridge.enabled, "a paused bridge keeps its switch");
    assert!(b.telemetry_bridge_prefs().enabled);
}

/// Developer tools' switch is Developer mode: the list's switch saves the setting, a saved
/// setting moves the switch, and its two export options are off until set.
#[test]
fn developer_tools_is_developer_mode() {
    use super::Backend;
    let b = builtins();
    let dev = |b: &MockBackend| row(&b.plugins_list().unwrap(), "tools.starorg.devtools").clone();
    let d = dev(&b);
    assert!(!d.enabled);
    assert_eq!(d.state, PluginStateInfo::Off);
    let opts: Vec<(&str, bool)> = d.options.iter().map(|o| (o.key.as_str(), o.on)).collect();
    assert_eq!(opts, [("model_exports", false), ("sound_exports", false)]);
    let r = set(&b, "tools.starorg.devtools", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(b.get_settings().unwrap().advanced.developer_mode);
    assert_eq!(dev(&b).state, PluginStateInfo::Running);
    let l = b
        .plugin_set_option(PluginOptionRequest {
            id: "tools.starorg.devtools".into(),
            key: "sound_exports".into(),
            on: true,
            value: None,
        })
        .unwrap();
    assert!(
        row(&l, "tools.starorg.devtools")
            .options
            .iter()
            .any(|o| o.key == "sound_exports" && o.on)
    );
    // Settings, then the list.
    let mut s = b.get_settings().unwrap();
    s.advanced.developer_mode = false;
    b.save_settings(s).unwrap();
    assert!(!dev(&b).enabled);
    assert!(!b.developer_mode());
}

#[test]
fn try_again_keeps_a_running_server_and_a_new_host_begins_with_mcp_off() {
    use super::Backend;
    let b = builtins();
    // "Try again" on a server that runs changes nothing (same server, same token).
    set(&b, "tools.starorg.mcp", true, false);
    let token = b.mcp_status().unwrap().token;
    assert!(token.is_some());
    let l = b.plugin_retry(PluginIdRequest {
        id: "tools.starorg.mcp".into(),
    });
    assert_eq!(
        row(&l.unwrap(), "tools.starorg.mcp").state,
        PluginStateInfo::Running
    );
    assert_eq!(b.mcp_status().unwrap().token, token);
    // A second host (a new app start) begins with MCP off.
    let again = builtins();
    assert!(!row(&again.plugins_list().unwrap(), "tools.starorg.mcp").enabled);
}

/// A plugin's own live values are in the answer for this PC's own windows alone: not on the bus,
/// and in no answer for anybody else (plugin-sandbox spec 22.11).
#[test]
fn plugin_values_are_on_no_bus_and_in_no_other_answer() {
    use super::telemetry::TelemetryBackend;
    const MARKER: &str = "made-up-plugin-text";
    let b = MockBackend::default();
    let id = "plugin.feed.note";
    let before = b.telemetry_signals().unwrap();
    assert_eq!(before.plugin_values, Some(Default::default()));
    let bus = b.telemetry_host().signal_bus().seq();
    *b.plugin_values.lock().unwrap() = (3, [(id.to_string(), json!(MARKER))].into());

    let own = b.telemetry_signals().unwrap();
    assert_eq!(own.plugin_values.as_ref().unwrap()[id], json!(MARKER));
    assert!(own.seq >= before.seq + 3, "the window sees that it changed");
    assert!(own.values.keys().all(|k| !k.starts_with("plugin.")));

    assert_eq!(b.telemetry_host().signal_bus().seq(), bus);
    assert!(starorg_signals::SignalId::of(id).is_none());
    let device = b.telemetry_signals_device().unwrap();
    let lan = crate::lan::screens::signals(&device, &json!({ "ids": [id, "ship.speed"] })).unwrap();
    let served = b.telemetry_signals_served().unwrap();
    let status = b.telemetry_status().unwrap();
    let host = b.plugins_host();
    for (who, text) in [
        ("a device", json!(device).to_string()),
        ("a device's own ask", lan.to_string()),
        ("the overlays", json!(served).to_string()),
        ("the status", json!(status).to_string()),
        ("the plugin list and log", {
            format!("{:?}{:?}{:?}", host.list(), host.audit(), host.log_lines())
        }),
    ] {
        assert!(!text.contains(MARKER), "{who}: a value");
        assert!(!text.contains("plugin."), "{who}: an id");
        assert!(!text.contains("plugin_values"), "{who}: the block");
    }
}

/// The same for this PC's own place, destination and quantum floor (`super::pc_values`): in the
/// answer for this PC's own windows alone.
#[test]
fn pc_values_are_on_no_bus_and_in_no_other_answer() {
    use super::telemetry::TelemetryBackend;
    const PLACE: &str = "Made-up Marker Station";
    const DESTINATION: &str = "Made-up Marker Moon";
    const FLOOR: f64 = 7_919_393.0;
    let b = MockBackend::default();
    let before = b.telemetry_signals().unwrap();
    let none = before.pc_values.as_ref().unwrap();
    assert!(!none.is_empty() && none.values().all(serde_json::Value::is_null));
    let bus = b.telemetry_host().signal_bus().seq();
    let frame = super::pc_values::test_frame(PLACE, DESTINATION, FLOOR);
    b.telemetry_host()
        .keep_for_tests(&frame, std::time::Duration::ZERO, None);

    let own = b.telemetry_signals().unwrap();
    let block = own.pc_values.as_ref().unwrap();
    assert!(block["pc.place"].as_str().unwrap().contains(PLACE));
    assert_eq!(block["pc.destination"], json!(DESTINATION));
    assert_eq!(block["pc.qt.floor"], json!(FLOOR));
    assert!(own.seq > before.seq, "the window sees that it changed");
    assert!(own.values.keys().all(|k| !k.starts_with("pc.")));

    let host = b.telemetry_host();
    assert_eq!(host.signal_bus().seq(), bus);
    for id in block.keys() {
        assert!(starorg_signals::SignalId::of(id).is_none(), "{id}");
    }
    let device = b.telemetry_signals_device().unwrap();
    let ask = json!({ "ids": ["pc.place", "ship.speed"] });
    let lan = crate::lan::screens::signals(&device, &ask).unwrap();
    // Not even from the one answer that has them.
    let lan_own = crate::lan::screens::signals(&own, &ask).unwrap();
    let served = b.telemetry_signals_served().unwrap();
    let on_bus = super::signals::view(host.signal_bus(), None, 0);
    for (who, text) in [
        ("a device", json!(device).to_string()),
        ("a device's own ask", lan.to_string()),
        ("a device's ask of the wrong answer", lan_own.to_string()),
        ("the overlays", json!(served).to_string()),
        ("the bus", json!(on_bus).to_string()),
        (
            "the status",
            json!(b.telemetry_status().unwrap()).to_string(),
        ),
    ] {
        for marker in [PLACE, DESTINATION, "7919393"] {
            assert!(!text.contains(marker), "{who}: a value");
        }
        assert!(!text.contains("\"pc."), "{who}: an id");
        assert!(!text.contains("pc_values"), "{who}: the block");
    }
}

/// The server the player is on (`super::server_values`): in the answer for this PC's own windows
/// and in what the overlay over the game is given, and in no other.
#[test]
fn the_server_is_only_on_the_players_own_screens() {
    use super::server_values::SERVER_IDS;
    use super::telemetry::TelemetryBackend;
    use serde_json::Value as Json;
    use std::collections::BTreeMap;
    const SHARD: &str = "MARK9Z \u{b7} 777";
    let b = MockBackend::default();
    let host = b.telemetry_host();
    let before = b.telemetry_signals().unwrap();
    let none = |v: &Option<BTreeMap<String, Json>>| {
        let v = v.as_ref().expect("always there");
        assert_eq!(v.len(), SERVER_IDS.len());
        assert!(v.values().all(Json::is_null), "{v:?}");
    };
    none(&before.server_values);
    let _log = super::server_values::test_on_server(host, "mock_mark9z_1_777");

    let on = |v: &BTreeMap<String, Json>| {
        for (id, want) in [
            ("pc.shard", SHARD),
            ("pc.region", "MARK9Z"),
            ("pc.server", "MARK9Z \u{b7} shard 777"),
            ("pc.region.code", "MARK9Z"),
            ("pc.shard.number", "777"),
            ("pc.shard.id", "mock_mark9z_1_777"),
            ("pc.channel", "LIVE"),
        ] {
            assert_eq!(v[id], json!(want), "{id}");
        }
        assert!(v["pc.server.time"].is_number());
        assert_eq!(v.len(), SERVER_IDS.len());
    };
    let own = b.telemetry_signals().unwrap();
    on(own.server_values.as_ref().unwrap());
    assert!(own.seq > before.seq, "the window sees that it changed");
    on(&b.telemetry_server_over_game());
    // Not among the signals, nor in the block that stays off the overlay over the game.
    assert!(!json!(own.values).to_string().contains("MARK9Z"));
    assert!(!json!(own.pc_values).to_string().contains("MARK9Z"));
    assert!(own.values.keys().all(|k| !k.starts_with("identity.")));

    let device = b.telemetry_signals_device().unwrap();
    let ask = {
        let mut ids = SERVER_IDS.to_vec();
        ids.extend(["identity.shard", "identity.shard_id", "ship.speed"]);
        json!({ "ids": ids })
    };
    let lan = crate::lan::screens::signals(&device, &ask).unwrap();
    // Not even from the one answer that has them.
    let lan_own = crate::lan::screens::signals(&own, &ask).unwrap();
    let served = b.telemetry_signals_served().unwrap();
    let on_bus = super::signals::view(host.signal_bus(), None, 0);
    let plugins = b.plugins_host();
    for (who, text) in [
        ("a device", json!(device).to_string()),
        ("a device's own ask", lan.to_string()),
        ("a device's ask of the wrong answer", lan_own.to_string()),
        ("the overlays", json!(served).to_string()),
        ("the bus", json!(on_bus).to_string()),
        ("Navigation over the game", {
            json!(b.telemetry_position_values(crate::navlive::Show::Overlay)).to_string()
        }),
        ("the plugin list and log", {
            format!(
                "{:?}{:?}{:?}",
                plugins.list(),
                plugins.audit(),
                plugins.log_lines()
            )
        }),
    ] {
        assert!(!text.to_uppercase().contains("MARK9Z"), "{who}: a value");
        assert!(!text.contains("\"pc."), "{who}: an id");
        assert!(!text.contains("server_values"), "{who}: the block");
    }
    host.stop();
    none(&b.telemetry_signals().unwrap().server_values);
}

/// The game overlay's window can be captured: it may not ask for the answer that has them.
#[test]
fn the_game_overlay_may_not_ask_for_the_signals() {
    let list = include_str!("../../game-overlay-commands.json");
    assert!(list.contains("game_overlay_ready"));
    assert!(!list.contains("telemetry_signals"));
}

/// What serves, streams or sends has no name for them: nothing there can read the map, nor ask for
/// the one answer that has them.
#[test]
fn nothing_that_sends_names_the_plugin_values() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut at: Vec<_> = [
        "lan",
        "lan.rs",
        "overlay",
        "overlay.rs",
        "game_overlay",
        "relay",
        "relay.rs",
        "bridge",
        "bridge.rs",
        "telemetry",
        "telemetry.rs",
        "devices",
        "mcp.rs",
        "../../../crates/starorg-mcp/src",
        "../../../crates/starorg-share/src",
        "../../../crates/starorg-telemetry/src",
    ]
    .iter()
    .map(|d| src.join(d))
    .collect();
    while let Some(p) = at.pop() {
        assert!(p.exists(), "{} moved: put its new place here", p.display());
        if p.is_dir() {
            at.extend(std::fs::read_dir(p).unwrap().map(|e| e.unwrap().path()));
        } else if p.extension().is_some_and(|x| x == "rs") {
            files.push(p);
        }
    }
    assert!(files.len() > 40);
    for f in files {
        // `plugin_values: None` (and the others' `None`) in a test's made-up answer is no read.
        let text = std::fs::read_to_string(&f).unwrap();
        let text = text.replace("plugin_values: None", "");
        let text = text.replace("pc_values: None", "");
        let text = text.replace("server_values: None", "");
        // The server the player is on: the overlay over the game alone, by its one way.
        // (A test may name it: some read what goes out while there is a server.)
        let test = f
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("tests"));
        if !test && !f.components().any(|c| c.as_os_str() == "game_overlay") {
            for word in [
                "server_values",
                "ServerValues",
                "SERVER_IDS",
                "telemetry_server_over_game",
                ".latest_server(",
            ] {
                assert!(!text.contains(word), "{} names {word}", f.display());
            }
        }
        for word in [
            "plugin_values",
            "PluginValues",
            // The user's own signing keys, and the ids of what they signed.
            "private_keys",
            "PrivateKeys",
            "PrivateReviewInfo",
            "plugin_review",
            "private.toml",
            "sandbox::values",
            // This PC's own place, destination and quantum floor (`super::pc_values`).
            "pc_values",
            "PcValues",
            ".latest_whereabouts(",
        ] {
            assert!(!text.contains(word), "{} names {word}", f.display());
        }
        // Tests may read the own windows' answer, to compare with what is sent.
        let name = f.file_name().unwrap().to_str().unwrap();
        if name.ends_with("tests.rs") || name == "signal_parity.rs" {
            continue;
        }
        let word = "telemetry_signals(";
        assert!(!text.contains(word), "{} calls {word}", f.display());
    }
}

/// The one way over the game is asked in one place, and nothing but the game overlay opens it.
#[test]
fn only_the_game_overlay_asks_for_the_server() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut asks, mut opens, mut reads) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = vec![src.clone()];
    while let Some(p) = at.pop() {
        if p.is_dir() {
            at.extend(std::fs::read_dir(p).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        let name = p.file_name().unwrap().to_str().unwrap();
        if !name.ends_with(".rs") || name.contains("tests") {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        // Without the file's own tests.
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
        let n = |w: &str| code.matches(w).count();
        let file = p.strip_prefix(&src).unwrap().to_str().unwrap();
        asks.extend(vec![
            file.replace('\\', "/");
            n(".telemetry_server_over_game(")
        ]);
        reads.extend(vec![file.replace('\\', "/"); n(".latest_server()")]);
        opens.extend(vec![file.replace('\\', "/"); n("server: true")]);
    }
    // Read for those two answers alone: no recording, log, report or file has a way to it.
    reads.retain(|f| f != "contract/server_values.rs");
    assert_eq!(reads, ["contract/telemetry.rs"; 2]);
    assert_eq!(asks, ["game_overlay/desk.rs"]);
    assert_eq!(opens, ["game_overlay/host.rs"]);
}
