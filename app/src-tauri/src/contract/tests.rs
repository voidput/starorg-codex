//! Contract tests: the TS mirror matches the Rust shapes, commands work over IPC, and the mock
//! behaves like the spec says the real backend will.

use super::mock::{MOCK_STRING_COUNT, MockBackend};
use super::*;
use serde_json::{Value, json};
use std::path::PathBuf;

pub(super) fn app_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/lib/contract")
}

fn live() -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    }
}

fn hotfix() -> ChannelRef {
    ChannelRef {
        channel: "HOTFIX".into(),
        ..live()
    }
}

fn noop(_: JobProgress) {}

fn set_up(b: &MockBackend) {
    b.setup(SetupRequest {
        install: "inst-7f3a".into(),
        channels: vec![
            ChannelConsent {
                channel: "LIVE".into(),
                consent: true,
                switch_language: false,
            },
            ChannelConsent {
                channel: "HOTFIX".into(),
                consent: true,
                switch_language: false,
            },
            ChannelConsent {
                channel: "PTU".into(),
                consent: false,
                switch_language: false,
            },
        ],
        preset: Preset::Recommended,
        fix_known_bugs: true,
        component_tag_placement: TagPlacement::Prefix,
    })
    .unwrap();
}

fn query(search: &str) -> StringsQuery {
    StringsQuery {
        target: live(),
        search: search.into(),
        sources: vec![],
        categories: vec![],
        changed_only: false,
        sort: StringSort::Key,
        offset: 0,
        limit: 3,
        groups: vec![],
        manufacturers: vec![],
        sizes: vec![],
        group_by: GroupBy::Type,
    }
}

/// One sample of every response, in a fixed scripted state. Keys are command names.
fn samples() -> Value {
    let b = MockBackend::default();
    let first_overview = b.overview().unwrap();
    let discovered = b.discover_installs(false).unwrap();
    let picked = b.pick_install_folder().unwrap();
    let plan = b
        .plan_setup(SetupRequest {
            install: "inst-7f3a".into(),
            channels: vec![
                ChannelConsent {
                    channel: "LIVE".into(),
                    consent: true,
                    switch_language: false,
                },
                ChannelConsent {
                    channel: "PTU".into(),
                    consent: true,
                    switch_language: true,
                },
            ],
            preset: Preset::Recommended,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
    set_up(&b);
    let setup_result =
        json!({ "install": "inst-7f3a", "set_up": ["LIVE", "HOTFIX"], "skipped": ["PTU"] });
    let mut events = std::sync::Mutex::new(Vec::new());
    let record = |p: JobProgress| events.lock().unwrap().push(p);
    let applied = b
        .apply(
            ApplyRequest {
                target: live(),
                dry_run: false,
                auto: None,
            },
            &record,
        )
        .unwrap();
    let event = events.get_mut().unwrap().first().cloned().unwrap();
    b.apply(
        ApplyRequest {
            target: live(),
            dry_run: false,
            auto: None,
        },
        &noop,
    )
    .unwrap();
    let ov = b
        .set_override(OverrideRequest {
            target: live(),
            key: "item_NameSYN_Cooler_S2_00001".into(),
            value: "My cooler".into(),
        })
        .unwrap();
    let rejected = b
        .set_override(OverrideRequest {
            target: live(),
            key: "item_NameSYN_Cooler_S2_00001".into(),
            value: "Open <EM4>tag".into(),
        })
        .unwrap();
    let user_patch = b
        .add_user_patch(NewPatch {
            target: live(),
            title: "Sample label fix".into(),
            description: "Synthetic user patch.".into(),
            key: "ui_SYN_Label_00007".into(),
            op: LocOp::Replace,
            find: Some("Label".into()),
            value: "Sign".into(),
        })
        .unwrap();
    let exported = b
        .export_user_patch(PatchRef {
            target: live(),
            id: user_patch.id.clone(),
        })
        .unwrap();
    let mut settings = b.get_settings().unwrap();
    settings.network.starorg = true;
    settings.starorg.push_blueprints = true;
    settings.starorg.pull_blueprints = true;
    settings.starorg.pull_fleet = true;
    let settings = b.save_settings(settings).unwrap();
    let (fleet_dry, fleet_import, fleet_match, fleet_saved, fleet_clear, fleet_view) =
        fleet_samples(&b);
    let err = b
        .apply(
            ApplyRequest {
                target: ChannelRef {
                    channel: "PTU".into(),
                    ..live()
                },
                dry_run: false,
                auto: None,
            },
            &noop,
        )
        .unwrap_err();
    let mut v = json!({
        "contract": CONTRACT_VERSION,
        "job_event": JOB_EVENT,
        "error": err,
        "overview_first_run": first_overview,
        "overview": b.overview().unwrap(),
        "discover_installs": discovered,
        "pick_install_folder": picked,
        "plan_setup": plan,
        "setup": setup_result,
        "channel_status": b.channel_status(live()).unwrap(),
        "apply": applied,
        "job_progress": event,
        "list_backups": b.list_backups(live()).unwrap(),
        "backup_now": b.backup_now(hotfix()).unwrap(),
        "remove_changes": b.remove_changes(RemoveRequest { target: hotfix(), allow_foreign: false }).unwrap(),
        "profile_schema": b.profile_schema().unwrap(),
        "list_overrides": b.list_overrides(live()).unwrap(),
        "add_user_patch": user_patch,
        "export_user_patch": exported,
        "build_preview": b.build_preview(PreviewRequest { target: live(), profile: None, preset: Some(Preset::Everything), component_tag_placement: TagPlacement::Prefix }).unwrap(),
        "get_profile": b.get_profile(live()).unwrap(),
        "query_strings": b.query_strings(query("cooler")).unwrap(),
        "query_strings_by_size": b.query_strings(StringsQuery { group_by: GroupBy::Size, sizes: vec![2], sort: StringSort::Group, ..query("cooler") }).unwrap(),
        "read_string_groups": b.read_string_groups(hotfix()).unwrap(),
        "string_detail": b.string_detail(KeyRequest { target: live(), key: "vehicle_DescSYN_Ship_00000".into() }).unwrap(),
        "set_override": ov,
        "set_override_rejected": rejected,
        "list_patches": b.list_patches(live()).unwrap(),
        "activity": b.activity(5).unwrap(),
        "get_settings": settings,
        "list_characters": b.list_characters(live()).unwrap(),
        "owned_blueprints": b.owned_blueprints(CharacterRequest { target: live(), character: "1000000000001".into() }).unwrap(),
        "import_smart_citizen": b.import_smart_citizen(ImportRequest { target: live(), character: "1000000000002".into(), dry_run: true, reuse_last: false, replace: false }).unwrap(),
        "starorg_status": b.starorg_login("LIVE".into()).unwrap(),
        "starorg_pull": b.starorg_pull(StarOrgPullRequest { channel: "LIVE".into(), character: "1000000000001".into() }).unwrap(),
        "starorg_push": b.starorg_push("LIVE".into()).unwrap(),
        "patch_detail": b.patch_detail(PatchRef { target: live(), id: "syn-moved-key".into() }).unwrap(),
        "export_diagnostics": b.export_diagnostics().unwrap(),
        "save_diagnostics": b.save_diagnostics().unwrap(),
        "hooks_status": b.hooks_status().unwrap(),
        "doctor": b.doctor().unwrap(),
    });
    v["rescan_logs"] = json!(
        b.rescan_logs(RescanRequest {
            target: live(),
            dry_run: true,
            replace: false
        })
        .unwrap()
    );
    v["reset_character"] = json!(
        b.reset_character(ResetCharacterRequest {
            target: live(),
            character: "1000000000001".into(),
            before: None,
            dry_run: true
        })
        .unwrap()
    );
    v["set_blueprint_owned"] = json!(
        MockBackend::default()
            .set_blueprint_owned(SetBlueprintOwnedRequest {
                target: live(),
                character: "1000000000001".into(),
                blueprint: "BP_CRAFT_SYN_Test_Sniper".into(),
                owned: true
            })
            .unwrap()
    );
    // Separate inserts: one json! with every sample hits the macro recursion limit.
    for (k, x) in [
        ("fleet_view", json!(fleet_view)),
        ("fleet_import", json!(fleet_dry)),
        ("fleet_import_applied", json!(fleet_import)),
        ("fleet_match", json!(fleet_match)),
        ("save_ship_names", json!(fleet_saved)),
        ("fleet_clear", json!(fleet_clear)),
    ] {
        v[k] = x;
    }
    // From a fresh mock: the TS mock seeds its owned sets from this sample.
    let fresh = MockBackend::default();
    v["blueprint_finder"] = json!(
        fresh
            .blueprint_finder(BlueprintFinderRequest {
                install: live().install,
                channels: vec![]
            })
            .unwrap()
    );
    v["blueprint_finder_live"] = json!(
        fresh
            .blueprint_finder(BlueprintFinderRequest {
                install: live().install,
                channels: vec!["LIVE".into()]
            })
            .unwrap()
    );
    v["starorg_sync"] = json!(b.starorg_sync("LIVE".into()).unwrap());
    v["set_starorg_guild"] = json!(
        b.set_starorg_guild(StarOrgGuildRequest {
            channel: "LIVE".into(),
            guild: "100000000000000001".into(),
        })
        .unwrap()
    );
    // Outside json! (its recursion limit).
    v["query_strings_by_owner"] = json!(
        b.query_strings(StringsQuery {
            sort: StringSort::Owner,
            ..query("ui_SYN")
        })
        .unwrap()
    );
    let (off, available, failed) = update_samples();
    v["update_status"] = json!(off);
    v["check_for_updates"] = json!(available);
    v["check_for_updates_failed"] = json!(failed);
    v["check_for_updates_store"] = json!(store_update_sample());
    for (k, x) in super::tests_dev::dev_samples() {
        v[k] = x;
    }
    v["open_link"] = json!(b.open_link(ExternalLink::Support).unwrap());
    v["open_lab"] = json!(b.open_lab(lab_ship("LIVE", "AEGS_Gladius")).unwrap());
    // Every synthetic loot item with a Lab page, by lower-case class: the TS mock answers these.
    let lab_items: std::collections::BTreeMap<String, LabTarget> =
        super::mock_loot::mock_loot_items()
            .into_iter()
            .filter_map(|i| {
                let t = super::mock_loot::mock_lab_item(&i.class_name)?;
                Some((i.class_name.to_lowercase(), t))
            })
            .collect();
    let palette = |channel: &str, query: &str| {
        b.palette_search(PaletteSearchRequest {
            target: Some(ChannelRef {
                channel: channel.into(),
                ..live()
            }),
            query: query.into(),
            limit: 5,
        })
        .unwrap()
    };
    v["palette_search"] = json!(palette("LIVE", "syn"));
    v["palette_search_not_set_up"] = json!(palette("NONE", "syn"));
    v["lab_item"] = json!(lab_items.values().next());
    v["lab_items"] = json!(lab_items);
    // Open links (contract/open.rs): the event's payload is the link `open_pending_link` returns.
    v["open_link_event"] = json!(super::open::OPEN_LINK_EVENT);
    v["open_pending_link"] = json!(Some(super::open::OpenLink {
        screen: super::open::OpenScreen::Blueprints,
        q: "P8-AR Rifle".into(),
    }));
    v["open_pending_link_none"] = json!(None::<super::open::OpenLink>);
    // Its event has no payload; the list is made up.
    v["fleet_link_event"] = json!(super::open::FLEET_LINK_EVENT);
    v["open_pending_fleet_link"] = json!(Some(super::open::FleetLink {
        ships: vec!["Kestrel Kite".into(), "2x Orbit Works Lantern".into()],
    }));
    v["open_pending_fleet_link_none"] = json!(None::<super::open::FleetLink>);
    for (k, x) in super::tests_telemetry::telemetry_samples() {
        v[k] = x;
    }
    for (k, x) in super::tests_assets::asset_samples() {
        v[k] = x;
    }
    let (mcp_off, mcp_on) = mcp_samples();
    v["mcp_status"] = json!(mcp_off);
    v["set_mcp_enabled"] = json!(mcp_on);
    v["set_mcp_design_drafts"] = json!(McpStatus {
        design_drafts: true,
        ..mcp_off
    });
    v["obtain_status"] = json!(b.obtain_status().unwrap());
    let r = MockBackend::default();
    set_up(&r);
    v["patch_news_not_read"] = json!(r.patch_news(live()).unwrap());
    v["read_game_data"] = json!(
        r.read_game_data(ReadGameDataRequest { target: live() })
            .unwrap()
    );
    v["patch_news"] = json!(r.patch_news(live()).unwrap());
    v["patch_news_no_earlier"] = json!(PatchNews::of("5.0.0.60112", None));
    let (token_off, token_on, fetched) = uex_samples();
    v["uex_token_status"] = json!(token_off);
    v["set_uex_token"] = json!(token_on);
    v["fetch_uex"] = json!(fetched);
    let (off, on, report) = dumpers_samples();
    v["dumpers_status"] = json!(off);
    v["set_dumpers_key"] = json!(on);
    v["dumpers_sync"] = json!(report);
    for (k, x) in shop_samples() {
        v[k] = x;
    }
    for (k, x) in commodity_samples()
        .into_iter()
        .chain(super::tests_loot::loot_samples())
        .chain(super::tests_loot::wikelo_samples())
        .chain(super::tests_loot::plan_materials_samples())
        .chain(super::tests_relay::relay_samples())
        .chain(super::tests_lan::lan_samples())
        .chain(super::tests_overlay::overlay_samples())
        .chain(super::tests_game_overlay::game_overlay_samples())
        .chain(super::tests_hotkeys::hotkey_samples())
        .chain(super::tests_plugins::plugin_samples())
        .chain(super::tests_devices::device_samples())
        .chain(super::tests_joysticks::joystick_samples())
        .chain(super::nav::tests::nav_samples())
        .chain(super::tests_trade_log::trade_log_samples())
        .chain(super::tests_settings_backup::settings_backup_samples())
        .chain(super::tests_packs::packs_samples())
        .chain(super::cockpit::tests::cockpit_samples())
        .chain(super::design_drafts::tests::design_draft_samples())
        .chain(super::design_draft_live::tests::live_samples())
        .chain(super::refinery::tests::refinery_samples())
        .chain(super::timers::tests::timers_samples())
        .chain(super::app_switches::tests::app_switch_samples())
    {
        v[k] = x;
    }
    let m = MockBackend::default();
    v["memory_status"] = json!(m.memory_status().unwrap());
    v["set_memory_limit"] = json!(
        m.set_memory_limit(MemoryLimitRequest { gb: Some(6.0) })
            .unwrap()
    );
    let (storage, cleared) = storage_samples();
    v["storage_status"] = json!(storage);
    v["storage_clear_assets"] = json!(cleared);
    let o = MockBackend::default();
    let listed = o.storage_old_caches().unwrap();
    v["storage_old_caches"] = json!(listed);
    v["storage_clean_old_caches"] = json!(o.storage_clean_old_caches(confirm(&listed)).unwrap());
    for (k, x) in patch_repo_samples() {
        v[k] = x;
    }
    let w = MockBackend::default();
    v["window_settings"] = json!(w.window_settings().unwrap());
    v["set_window_settings"] = json!(
        w.set_window_settings(WindowSettingsRequest {
            close_to_tray: true,
            minimize_to_tray: false,
            start_minimized: true,
            start_to_taskbar: false,
        })
        .unwrap()
    );
    v["autostart_status"] = json!(w.autostart_status().unwrap());
    v["set_autostart"] = json!(w.set_autostart(AutostartRequest { on: true }).unwrap());
    v
}

/// Patch repos on a fresh mock: the list, a waiting update's review, the Add dialog's
/// review, and Copy to own patches.
fn patch_repo_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    set_up(&b);
    let review = b
        .review_patch_repo(RepoKeyRequest {
            key: "someorg/synthetic-pack".into(),
        })
        .unwrap();
    let preview = b
        .preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/OtherOrg/org-names.git".into(),
            token: None,
        })
        .unwrap();
    let added = b
        .add_patch_repo(RepoCommitRequest {
            key: preview.key.clone(),
            commit: preview.commit.clone(),
        })
        .unwrap();
    let copied = b
        .copy_patch_to_own(PatchRef {
            target: live(),
            id: "someorg/synthetic-pack/syn-short-labels".into(),
        })
        .unwrap();
    vec![
        (
            "list_patch_repos",
            json!(MockBackend::default().list_patch_repos().unwrap()),
        ),
        ("review_patch_repo", json!(review)),
        ("preview_patch_repo", json!(preview)),
        ("add_patch_repo", json!(added)),
        ("copy_patch_to_own", json!(copied)),
        (
            "list_patches_with_repos",
            json!(b.list_patches(live()).unwrap()),
        ),
    ]
}

#[test]
fn mock_patch_repos_add_review_accept_remove() {
    let b = MockBackend::default();
    set_up(&b);
    let v = b.list_patch_repos().unwrap();
    assert!(v.download);
    assert_eq!(v.repos[0].key, "official");
    assert!(v.repos[0].official && v.repos[0].declared_name.is_none());
    let added = &v.repos[1];
    assert!(added.candidate.is_some() && !added.skipped.is_empty());
    // The official copy is one row with the built-in's id; the opt-in patch starts off.
    let list = b.list_patches(live()).unwrap();
    let pair = list.iter().find(|p| p.id == "syn-typo-cargo").unwrap();
    assert!(pair.replaces_builtin && pair.origin == PatchOrigin::Repo);
    let pure = list
        .iter()
        .find(|p| p.id == "official/syn-pure-ore")
        .unwrap();
    assert!(!pure.enabled && !pure.default_on);
    // Switching it on lists it in `patches_enabled`; off again, in neither list.
    let on = b
        .set_patch_enabled(PatchToggle {
            target: live(),
            id: pure.id.clone(),
            enabled: true,
            option: None,
        })
        .unwrap();
    assert!(on.enabled);
    let p = b.get_profile(live()).unwrap();
    assert_eq!(p.patches_enabled, ["official/syn-pure-ore"]);
    b.set_patch_enabled(PatchToggle {
        target: live(),
        id: pure.id.clone(),
        enabled: false,
        option: None,
    })
    .unwrap();
    let p = b.get_profile(live()).unwrap();
    assert!(p.patches_enabled.is_empty() && p.patches_disabled.is_empty());
    // Accept names the commit shown; another one is refused.
    let review = b
        .review_patch_repo(RepoKeyRequest {
            key: added.key.clone(),
        })
        .unwrap();
    assert_eq!(review.diff.changed, 1);
    let wrong = RepoCommitRequest {
        key: added.key.clone(),
        commit: "5".repeat(40),
    };
    assert_eq!(
        b.accept_patch_repo(wrong).unwrap_err().code,
        ErrorCode::Stale
    );
    let v = b
        .accept_patch_repo(RepoCommitRequest {
            key: added.key.clone(),
            commit: review.commit.clone(),
        })
        .unwrap();
    assert!(v.repos[1].candidate.is_none());
    // Add: off at first; a repo with no pin cannot be switched on.
    let pre = b
        .preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/a/b".into(),
            token: None,
        })
        .unwrap();
    assert_eq!(
        b.preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/voidput/starorg-codex-patches".into(),
            token: None,
        })
        .unwrap_err()
        .code,
        ErrorCode::Invalid
    );
    let v = b
        .add_patch_repo(RepoCommitRequest {
            key: pre.key.clone(),
            commit: pre.commit.clone(),
        })
        .unwrap();
    assert!(!v.repos.iter().find(|r| r.key == "a/b").unwrap().enabled);
    // An access token makes a listed repo private; it is in no view and no debug text.
    let token = format!("github_pat_{}", "Zq7_".repeat(20));
    let req = RepoTokenRequest {
        key: "a/b".into(),
        token: Some(token.clone()),
    };
    assert!(!format!("{req:?}").contains(&token));
    // Review fix (11): read from the window, never written back out.
    assert!(!serde_json::to_string(&req).unwrap().contains(&token));
    let url_req = RepoUrlRequest {
        url: "https://github.com/a/b".into(),
        token: Some(token.clone()),
    };
    assert!(!serde_json::to_string(&url_req).unwrap().contains(&token));
    let back: RepoTokenRequest =
        serde_json::from_value(json!({ "key": "a/b", "token": token })).unwrap();
    assert_eq!(back.token.as_deref(), Some(token.as_str()));
    let v = b.set_patch_repo_token(req).unwrap();
    assert!(v.repos.iter().find(|r| r.key == "a/b").unwrap().private);
    assert!(!json!(v).to_string().contains(&token));
    for (key, token) in [("a/b", "ghp_x"), ("official", token.as_str())] {
        assert!(
            b.set_patch_repo_token(RepoTokenRequest {
                key: key.into(),
                token: Some(token.into()),
            })
            .is_err()
        );
    }
    // Test answers in a sentence that holds no token; a bad one is refused without repeating it.
    let said = b
        .test_patch_repo_token(RepoTokenRequest {
            key: "a/b".into(),
            token: None,
        })
        .unwrap();
    assert!(said.contains("a/b") && !said.contains("Zq7_"), "{said}");
    let e = b
        .test_patch_repo_token(RepoTokenRequest {
            key: "a/b".into(),
            token: Some("ghp_secretclassic".into()),
        })
        .unwrap_err();
    assert!(!e.message.contains("ghp_secretclassic"), "{}", e.message);
    // Remove drops the repo and its switches; the official one cannot be removed.
    b.set_patch_enabled(PatchToggle {
        target: live(),
        id: "someorg/synthetic-pack/syn-short-ships".into(),
        enabled: false,
        option: None,
    })
    .unwrap();
    let v = b
        .remove_patch_repo(RepoKeyRequest {
            key: added.key.clone(),
        })
        .unwrap();
    assert!(v.repos.iter().all(|r| r.key != added.key));
    assert!(b.get_profile(live()).unwrap().patches_disabled.is_empty());
    assert!(
        b.remove_patch_repo(RepoKeyRequest {
            key: "official".into()
        })
        .is_err()
    );
    // Master switch off: Fetch says so.
    let mut st = b.get_settings().unwrap();
    st.patch_repos.download = false;
    b.save_settings(st).unwrap();
    assert_eq!(
        b.preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/c/d".into(),
            token: None,
        })
        .unwrap_err()
        .code,
        ErrorCode::NetworkOff
    );
}

/// Settings > Storage and help on the mock: with a played sound in the asset cache, then cleared.
fn storage_samples() -> (StorageStatus, StorageStatus) {
    let m = MockBackend::default();
    m.asset_state().cached.push(("sound:1".into(), 48_000_000));
    let before = m.storage_status().unwrap();
    let after = m.storage_clear_assets().unwrap();
    (before, after)
}

/// "Clean up old game data caches" with every listed row confirmed.
fn confirm(o: &OldCaches) -> CleanOldCachesRequest {
    CleanOldCachesRequest {
        folders: o
            .rows
            .iter()
            .map(|r| OldCacheRef {
                channel: r.channel.clone(),
                folder: r.folder.clone(),
            })
            .collect(),
    }
}

#[test]
fn old_caches_on_the_mock_are_listed_then_cleaned_into_activity() {
    let m = MockBackend::default();
    let before = m.storage_old_caches().unwrap();
    assert_eq!(before.rows.len(), 3);
    assert!(before.installs_known);
    assert_eq!(
        before.bytes,
        before.rows.iter().map(|r| r.bytes).sum::<u64>()
    );
    // Only what was confirmed goes.
    let mut two = confirm(&before);
    two.folders.pop();
    two.folders.push(OldCacheRef {
        channel: "LIVE".into(),
        folder: "4.10.200.58746-00000000".into(),
    });
    let partial = MockBackend::default()
        .storage_clean_old_caches(two)
        .unwrap();
    assert_eq!(
        (partial.removed, partial.unconfirmed, partial.not_old),
        (2, 1, 1)
    );
    let c = m.storage_clean_old_caches(confirm(&before)).unwrap();
    assert_eq!((c.removed, c.bytes, c.skipped), (3, before.bytes, 0));
    assert!(!c.storage.cache_overridden);
    assert!(m.storage_old_caches().unwrap().rows.is_empty());
    assert!(m.activity(50).unwrap().iter().any(|e| {
        e.message
            .starts_with("Clean up old game data caches: removed 3")
    }));
}

#[test]
fn storage_on_the_mock_lists_every_area_and_clears_assets() {
    let (s, c) = storage_samples();
    let ids: Vec<_> = s.areas.iter().map(|a| a.id).collect();
    assert_eq!(
        ids,
        [
            StorageAreaId::GameData,
            StorageAreaId::WhereToGet,
            StorageAreaId::Uex,
            StorageAreaId::AssetExports,
            StorageAreaId::Temporary,
            StorageAreaId::Telemetry,
            StorageAreaId::TelemetryRecordings,
            StorageAreaId::TelemetrySessions,
            StorageAreaId::TelemetryMissions,
            StorageAreaId::TelemetrySounds,
            StorageAreaId::TradeLog,
            StorageAreaId::Backups,
        ]
    );
    let assets = |s: &StorageStatus| {
        s.areas
            .iter()
            .find(|a| a.id == StorageAreaId::AssetExports)
            .unwrap()
            .bytes
    };
    assert_eq!(assets(&s), 48_000_000);
    assert_eq!(assets(&c), 0);
    assert_eq!(s.cache_bytes - c.cache_bytes, 48_000_000);
    assert_eq!(s.cap_bytes, starorg_core::storage::DEFAULT_CAP);
    assert_eq!(s.backup_keep_newest, 5);
    let backups = s
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::Backups)
        .unwrap();
    assert!(!backups.in_cache);
    let recs = s
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::TelemetryRecordings)
        .unwrap();
    assert!(!recs.in_cache);
    assert_eq!(recs.files, 2, "the mock's two synthetic recordings");
    let sessions = s
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::TelemetrySessions)
        .unwrap();
    assert!(
        !sessions.in_cache && sessions.files == 2,
        "the join history and the long-term totals beside it"
    );
    let missions = s
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::TelemetryMissions)
        .unwrap();
    assert!(
        !missions.in_cache && missions.files == 0,
        "nothing written yet"
    );
    let trades = s
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::TradeLog)
        .unwrap();
    assert!(!trades.in_cache && trades.files == 1 && trades.bytes > 0);
    assert_eq!(
        s.total_bytes,
        s.cache_bytes + backups.bytes + recs.bytes + sessions.bytes + missions.bytes + trades.bytes
    );
}

#[test]
fn window_settings_are_off_by_default_and_round_trip_on_the_mock() {
    let b = MockBackend::default();
    let s = b.window_settings().unwrap();
    assert!(!s.close_to_tray && !s.minimize_to_tray && !s.start_minimized);
    // No window in tests: an empty tray slot counts as available.
    assert!(s.tray_available);
    let req = WindowSettingsRequest {
        close_to_tray: false,
        minimize_to_tray: true,
        start_minimized: false,
        start_to_taskbar: false,
    };
    let s = b.set_window_settings(req).unwrap();
    assert!(s.minimize_to_tray && !s.close_to_tray && !s.start_minimized);
    assert_eq!(b.window_settings().unwrap(), s);
    // A request from before "On the taskbar" has no such key: the tray, as it was.
    let old: WindowSettingsRequest = serde_json::from_value(
        json!({"close_to_tray": false, "minimize_to_tray": false, "start_minimized": true}),
    )
    .unwrap();
    assert!(!old.start_to_taskbar);
}

#[test]
fn start_with_the_pc_round_trips_on_the_mock() {
    let b = MockBackend::default();
    let s = b.autostart_status().unwrap();
    assert!(s.available && s.state == AutostartState::Off && s.command.is_none());
    let s = b.set_autostart(AutostartRequest { on: true }).unwrap();
    assert_eq!((s.state, s.command), (AutostartState::On, s.this));
    assert_eq!(json!(AutostartState::OffInSystem), json!("off-in-system"));
    assert_eq!(json!(AutostartState::OtherCopy), json!("other-copy"));
}

#[test]
fn ui_scale_defaults_to_100_takes_the_steps_and_refuses_the_rest() {
    // Saved settings from before the key: 100%.
    let old =
        json!({"theme": "dark", "accent": "cyan", "palette": "void", "reduce_effects": false});
    let a: Appearance = serde_json::from_value(old).unwrap();
    assert_eq!(a.ui_scale, DEFAULT_UI_SCALE);
    assert_eq!(ui_scale_or_default(130), 100);
    assert_eq!(ui_scale_or_default(175), 175);
    let b = MockBackend::default();
    let mut s = b.get_settings().unwrap();
    assert_eq!(s.appearance.ui_scale, 100);
    for p in UI_SCALES {
        s.appearance.ui_scale = p;
        assert_eq!(b.save_settings(s.clone()).unwrap().appearance.ui_scale, p);
    }
    for p in [0, 79, 1001, 120, 300] {
        s.appearance.ui_scale = p;
        let e = b.save_settings(s.clone()).unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid);
    }
    assert_eq!(b.get_settings().unwrap().appearance.ui_scale, 200);
}

#[test]
fn memory_limit_round_trip_on_the_mock() {
    let b = MockBackend::default();
    let s = b.memory_status().unwrap();
    // 32 GB machine: 1.5 .. 30 GB in 0.5 GB steps, default 5 GB; fits = under the 90% stop.
    assert_eq!(
        (s.min_gb, s.max_gb, s.step_gb, s.default_gb),
        (1.5, 30.0, 0.5, 5.0)
    );
    assert_eq!(s.stop_percent, 90);
    assert!(s.note.is_none());
    assert!(s.is_default && s.limit_gb == 5.0);
    let fits = |s: &MemoryStatus, id: &str| s.estimates.iter().find(|e| e.id == id).unwrap().fits;
    assert!(fits(&s, "mcp-ships") && !fits(&s, "model-full"));
    let s = b
        .set_memory_limit(MemoryLimitRequest { gb: Some(7.8) })
        .unwrap();
    // Full (7 GB) fits at 8 GB (stop 7.2 GB), not at 7.5 GB (stop 6.75 GB).
    assert_eq!(s.limit_gb, 8.0);
    assert!(!s.is_default && fits(&s, "model-full") && !fits(&s, "model-full-capital"));
    let s = b
        .set_memory_limit(MemoryLimitRequest { gb: Some(7.5) })
        .unwrap();
    assert!(!fits(&s, "model-full"));
    assert_eq!(
        b.set_memory_limit(MemoryLimitRequest { gb: Some(0.2) })
            .unwrap()
            .limit_gb,
        1.5
    );
    assert_eq!(
        b.set_memory_limit(MemoryLimitRequest { gb: Some(99.0) })
            .unwrap()
            .limit_gb,
        30.0
    );
    let s = b.set_memory_limit(MemoryLimitRequest { gb: None }).unwrap();
    assert!(s.is_default && s.limit_gb == 5.0);
    assert!(
        b.activity(5)
            .unwrap()
            .iter()
            .any(|e| e.message.contains("Memory limit"))
    );
}

/// Off as every start leaves it, and a running status with fixed values (a real run has a
/// random port and token).
fn mcp_samples() -> (McpStatus, McpStatus) {
    let b = MockBackend::default();
    let off = b.mcp_status().unwrap();
    let url = "http://127.0.0.1:41237/mcp";
    let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let on = McpStatus {
        running: true,
        url: Some(url.into()),
        token: Some(token.into()),
        started: Some("2026-11-14T21:30:05.000Z".into()),
        error: None,
        channels: vec!["LIVE".into(), "PTU".into()],
        claude_code: Some(crate::mcp::claude_code_config(url)),
        claude_desktop: Some(crate::mcp::claude_desktop_config(url, token)),
        stdio: crate::mcp::STDIO_COMMAND.into(),
        setup_prompt: Some(starorg_mcp::setup::http_prompt(url)),
        stdio_prompt: starorg_mcp::setup::STDIO_PROMPT.into(),
        chat_prompt: starorg_mcp::setup::CHAT_PROMPT.into(),
        design_drafts: false,
        requests: vec![McpRequest {
            time: "2026-11-14T21:31:02.114Z".into(),
            method: Some("tools/call".into()),
            tool: Some("how_to_obtain".into()),
            status: 200,
            ok: true,
            millis: 412,
        }],
        refused: 1,
    };
    (off, on)
}

#[test]
fn mcp_server_is_off_by_default_and_runs_on_loopback() {
    let b = MockBackend::default();
    let off = b.mcp_status().unwrap();
    assert!(!off.running && off.url.is_none() && off.token.is_none());
    assert_eq!(off.stdio, "starorg-codex mcp");
    let on = b.set_mcp_enabled(McpToggle { enabled: true }).unwrap();
    assert!(on.running, "{:?}", on.error);
    assert!(on.url.as_deref().unwrap().starts_with("http://127.0.0.1:"));
    assert!(
        b.activity(5)
            .unwrap()
            .iter()
            .any(|e| e.job == Some(JobKind::Mcp) && e.message.contains("started"))
    );
    // An assistant's cockpit drafts: a saved switch of its own, off, kept across this one.
    assert!(!on.design_drafts);
    let st = b.set_mcp_design_drafts(McpToggle { enabled: true });
    assert!(st.unwrap().design_drafts);
    let off = b.set_mcp_enabled(McpToggle { enabled: false }).unwrap();
    assert!(!off.running && off.design_drafts);
    assert!(
        b.activity(5)
            .unwrap()
            .iter()
            .any(|e| e.job == Some(JobKind::Mcp) && e.message.contains("stopped"))
    );
}

/// Import the mock fleet file (dry run, then for real), settle one row, turn ship names on
/// with a group and a rename, then clear the fleet.
fn fleet_samples(
    b: &MockBackend,
) -> (
    FleetImportReport,
    FleetImportReport,
    FleetView,
    FleetView,
    FleetView,
    FleetView,
) {
    let import = |dry_run| {
        b.fleet_import(FleetImportRequest {
            target: live(),
            source: FleetSource::File,
            dry_run,
            merge: false,
            prune: false,
        })
        .unwrap()
    };
    let dry = import(true);
    let real = import(false);
    let matched = b
        .fleet_match(FleetMatchRequest {
            target: live(),
            name: "Starlance".into(),
            hull: None,
        })
        .unwrap();
    let mut s = matched.settings.clone();
    s.enabled = true;
    s.groups.push(ShipGroup {
        id: "combat".into(),
        name: "Combat".into(),
    });
    s.ships[0].group = Some("combat".into());
    s.ships[1].name = Some("Rusty".into());
    let saved = b
        .save_ship_names(SaveShipNamesRequest {
            target: live(),
            scope: ShipNamesScope::Shared,
            settings: s,
        })
        .unwrap();
    let view = b
        .fleet_view(FleetViewRequest {
            target: live(),
            read_game_data: false,
        })
        .unwrap();
    let cleared = b.fleet_clear(hotfix()).unwrap();
    // Leave the fleet in place for the samples after this one.
    b.fleet_import(FleetImportRequest {
        target: live(),
        source: FleetSource::File,
        dry_run: false,
        merge: true,
        prune: false,
    })
    .unwrap();
    (dry, real, matched, saved, cleared, view)
}

/// Update samples on their own mock (the switch is on there): off and never checked, an
/// available release, a repo that cannot be seen.
fn update_samples() -> (UpdateStatus, UpdateStatus, UpdateStatus) {
    let b = MockBackend::default();
    let off = b.update_status().unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.check_updates = true;
    b.save_settings(s).unwrap();
    let available = b
        .check_for_updates(UpdateCheckRequest { force: false })
        .unwrap();
    b.set_update_prefs(UpdatePrefs {
        repo: "someone/private-fork".into(),
        include_prereleases: false,
    })
    .unwrap();
    let failed = b
        .check_for_updates(UpdateCheckRequest { force: true })
        .unwrap();
    (off, available, failed)
}

/// The Microsoft Store build after the Store said an update is waiting (the other Store
/// states are the plain `update_status` with `install: "store"`).
fn store_update_sample() -> UpdateStatus {
    use crate::update::{StoreAnswer, mock::store_updater};
    let s = store_updater(StoreAnswer::Waiting)
        .check(true, false)
        .unwrap();
    assert_eq!(s.check, UpdateCheck::StoreUpdate);
    s
}

/// `samples.gen.json` is what the TS types are checked against (`samples.check.ts`).
/// Regenerate with `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app`.
/// Objects with sorted keys, whatever serde_json's `preserve_order` feature says (starorg-data
/// turns it on for the whole build).
pub(super) fn sorted(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            let b: std::collections::BTreeMap<String, Value> =
                m.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            Value::Object(b.into_iter().collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// The same line, or the same key with a fraction that differs by less than a billionth: `sin`
/// and `cos` give other last digits on Windows (the navigation samples).
fn same_sample_line(a: &str, b: &str) -> bool {
    fn split(line: &str) -> Option<(&str, f64)> {
        let at = line.rfind(' ').map_or(0, |i| i + 1);
        let number = line[at..].trim_end_matches(',');
        let n = number.parse().ok().filter(|_| number.contains('.'))?;
        Some((&line[..at], n))
    }
    a == b
        || a.ends_with(',') == b.ends_with(',')
            && matches!((split(a), split(b)), (Some((ka, x)), Some((kb, y)))
                if ka == kb && (x - y).abs() <= 1e-9 * x.abs().max(y.abs()))
}

#[test]
fn sample_lines_forgive_only_the_last_digits() {
    let line = "    \"alt\": 1998.7225642419653,";
    assert!(same_sample_line(line, line));
    assert!(same_sample_line(line, "    \"alt\": 1998.7225642418489,"));
    assert!(!same_sample_line(line, "    \"alt\": 1998.7226,"));
    assert!(!same_sample_line(line, "    \"alt\": 1998.7225642418489"));
    assert!(!same_sample_line(line, "    \"lat\": 1998.7225642419653,"));
    assert!(!same_sample_line("  \"n\": 3,", "  \"n\": 4,"));
    assert!(!same_sample_line("  \"v\": \"2.0\"", "  \"v\": \"2.1\""));
}

#[test]
fn samples_match_the_committed_file() {
    let path = app_src().join("samples.gen.json");
    let text = serde_json::to_string_pretty(&sorted(samples())).unwrap() + "\n";
    if std::env::var_os("UPDATE_CONTRACT_SAMPLES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let differs = committed
        .lines()
        .zip(text.lines())
        .enumerate()
        .find(|(_, (a, b))| !same_sample_line(a, b))
        .map(|(i, (a, b))| format!("line {}: file {a:?}, now {b:?}", i + 1));
    assert!(
        differs.is_none() && committed.lines().count() == text.lines().count(),
        "{} is out of date ({}): run UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app, then npm run check",
        path.display(),
        differs.as_deref().unwrap_or("one is longer")
    );
}

/// The words of stale statuses as the CLI says them (core `apply::explain_stale`), for cases
/// covering every reason: `app/tests/stale.test.ts` checks that `staleExplain` in
/// `messages.ts` says exactly the same for each.
fn stale_cases() -> Value {
    use starorg_core::apply::{STALE_OBTAIN, STALE_OLD_OUTPUT, StaleDetail, explain_stale};
    use starorg_core::patch::PatchChanges;
    let full = StaleDetail {
        build_was: Some(13_150_002),
        build_now: Some(13_172_004),
        game_was: Some("4.10.0".into()),
        game_now: Some("4.10.1".into()),
        output_version_was: 18,
        output_version_now: 20,
        whats_new: starorg_core::output_notes(18, 20)
            .into_iter()
            .map(str::to_string)
            .collect(),
        patches: Some(PatchChanges {
            added: 2,
            changed: 1,
            removed: 1,
        }),
        owned_was: Some(12),
        owned_now: 14,
        ..Default::default()
    };
    let bare = StaleDetail {
        output_version_was: 20,
        output_version_now: 20,
        ..Default::default()
    };
    let capped = StaleDetail {
        output_version_was: 1,
        output_version_now: 20,
        whats_new: vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()],
        whats_new_more: 17,
        ..Default::default()
    };
    let unread = StaleDetail {
        game_files_unread: true,
        ..bare.clone()
    };
    let same_owned = StaleDetail {
        owned_was: Some(5),
        owned_now: 5,
        patches: Some(PatchChanges::default()),
        ..bare.clone()
    };
    let downgrade = StaleDetail {
        output_version_was: 21,
        ..bare.clone()
    };
    let cases: Vec<(Vec<&str>, &StaleDetail)> = vec![
        (vec!["enhancer update"], &full),
        (vec!["enhancer update"], &capped),
        (vec!["enhancer update"], &downgrade),
        (vec!["build", "enhancer update"], &full),
        (vec!["build"], &bare),
        (vec!["game data"], &bare),
        (vec!["game data"], &unread),
        (vec!["profile"], &full),
        (vec!["build", "profile", "patches", "overrides"], &full),
        (vec!["ship names"], &bare),
        (vec!["patches"], &full),
        (vec!["patches"], &bare),
        (vec!["patches"], &same_owned),
        (vec!["owned blueprints"], &full),
        (vec!["owned blueprints"], &bare),
        (vec!["owned blueprints"], &same_owned),
        (vec![STALE_OBTAIN], &bare),
        (vec!["build", STALE_OBTAIN], &full),
        (vec![STALE_OLD_OUTPUT], &bare),
        (vec!["cache", "owned"], &full),
        (vec!["something new"], &bare),
    ];
    Value::Array(
        cases
            .into_iter()
            .map(|(reasons, d)| {
                let reasons: Vec<String> = reasons.into_iter().map(String::from).collect();
                json!({
                    "reasons": reasons,
                    "detail": d,
                    "expected": explain_stale(&reasons, d),
                })
            })
            .collect(),
    )
}

#[test]
fn stale_words_match_the_committed_file() {
    let path = app_src().join("stale.gen.json");
    let text = serde_json::to_string_pretty(&stale_cases()).unwrap() + "\n";
    if std::env::var_os("UPDATE_CONTRACT_SAMPLES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == text,
        "{} is out of date: run UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app, then npm test",
        path.display()
    );
}

/// The contract's detail has the core's fields, so the CLI and the app read the same data.
#[test]
fn stale_detail_mirrors_the_core() {
    let core = starorg_core::apply::StaleDetail {
        build_now: Some(3),
        patches: Some(starorg_core::patch::PatchChanges {
            added: 1,
            changed: 0,
            removed: 0,
        }),
        ..Default::default()
    };
    let ours = real::convert::stale_detail(&core);
    assert_eq!(
        serde_json::to_value(&ours).unwrap(),
        serde_json::to_value(&core).unwrap()
    );
}

pub(super) fn names<T: serde::Serialize>(all: &[T]) -> Vec<String> {
    all.iter()
        .map(|v| {
            serde_json::to_value(v)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

/// `export type X = 'a' | 'b';` from types.ts, as the list of members.
pub(super) fn ts_union(ts: &str, name: &str) -> Vec<String> {
    let start = format!("export type {name} =");
    let at = ts
        .find(&start)
        .unwrap_or_else(|| panic!("types.ts has no `{start}`"));
    let rest = &ts[at + start.len()..];
    let end = rest.find(';').unwrap();
    rest[..end]
        .split('|')
        .map(|s| s.trim().trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[test]
fn ts_unions_list_every_variant() {
    let ts = std::fs::read_to_string(app_src().join("types.ts")).unwrap();
    use ErrorCode as E;
    let cases: Vec<(&str, Vec<String>)> = vec![
        (
            "ErrorCode",
            names(&[
                E::Invalid,
                E::NotFound,
                E::NeedsDecision,
                E::Busy,
                E::NetworkOff,
                E::Cancelled,
                E::NotImplemented,
                E::Internal,
                E::DevDisabled,
                E::Stale,
            ]),
        ),
        (
            "Language",
            names(&[Language::English, Language::Other, Language::Unknown]),
        ),
        (
            "CacheState",
            names(&[CacheState::Fresh, CacheState::Missing, CacheState::Stale]),
        ),
        (
            "FoundBy",
            names(&[
                FoundBy::Config,
                FoundBy::GameDir,
                FoundBy::Prefix,
                FoundBy::LugConfig,
                FoundBy::DefaultPrefix,
                FoundBy::Lutris,
                FoundBy::LauncherLog,
                FoundBy::CommonPath,
                FoundBy::Scan,
                FoundBy::Manual,
            ]),
        ),
        (
            "JobKind",
            names(&[
                JobKind::Discover,
                JobKind::Extract,
                JobKind::Apply,
                JobKind::Remove,
                JobKind::Restore,
                JobKind::Import,
                JobKind::Sync,
                JobKind::Hook,
                JobKind::Dev,
                JobKind::Mcp,
                JobKind::Uex,
            ]),
        ),
        (
            "JobPhase",
            names(&[
                JobPhase::Running,
                JobPhase::Done,
                JobPhase::Failed,
                JobPhase::Cancelled,
            ]),
        ),
        (
            "Preset",
            names(&[Preset::Recommended, Preset::Minimal, Preset::Everything]),
        ),
        (
            "ApplyResult",
            names(&[
                ApplyResult::Applied,
                ApplyResult::UpToDate,
                ApplyResult::Skipped,
                ApplyResult::Failed,
                ApplyResult::DryRun,
                ApplyResult::NeedsSetup,
                ApplyResult::NeedsDecision,
                ApplyResult::Removed,
                ApplyResult::Restored,
                ApplyResult::NothingToDo,
            ]),
        ),
        (
            "BackupReason",
            names(&[
                BackupReason::PreExisting,
                BackupReason::BeforeApply,
                BackupReason::BeforeRestore,
                BackupReason::Manual,
            ]),
        ),
        (
            "FileOrigin",
            names(&[FileOrigin::Ours, FileOrigin::Foreign, FileOrigin::None]),
        ),
        (
            "CategoryId",
            names(&[
                CategoryId::Ships,
                CategoryId::Components,
                CategoryId::ShipWeapons,
                CategoryId::FpsWeapons,
                CategoryId::Missiles,
                CategoryId::Missions,
                CategoryId::Obtain,
            ]),
        ),
        (
            "TagKind",
            names(&[TagKind::Components, TagKind::ShipWeapons, TagKind::Missiles]),
        ),
        (
            "OwnedMode",
            names(&[OwnedMode::Auto, OwnedMode::Any, OwnedMode::Character]),
        ),
        ("OverrideRule", names(&OverrideRule::ALL)),
        (
            "LocOp",
            names(&[LocOp::Set, LocOp::Append, LocOp::Prepend, LocOp::Replace]),
        ),
        (
            "TagStyle",
            names(&[TagStyle::Short, TagStyle::Medium, TagStyle::Long]),
        ),
        (
            "TagSeparator",
            names(&[
                TagSeparator::Dash,
                TagSeparator::None,
                TagSeparator::Space,
                TagSeparator::Underscore,
                TagSeparator::Dot,
                TagSeparator::Slash,
                TagSeparator::Pipe,
            ]),
        ),
        (
            "TagEnclosing",
            names(&[
                TagEnclosing::Square,
                TagEnclosing::Round,
                TagEnclosing::Curly,
                TagEnclosing::Angle,
                TagEnclosing::None,
            ]),
        ),
        (
            "TagPlacement",
            names(&[TagPlacement::Prefix, TagPlacement::Suffix]),
        ),
        (
            "StringSource",
            names(&[
                StringSource::Unmodified,
                StringSource::Enhanced,
                StringSource::Patched,
                StringSource::Edited,
            ]),
        ),
        (
            "StringSort",
            names(&[
                StringSort::Key,
                StringSort::KeyDesc,
                StringSort::Category,
                StringSort::Source,
                StringSort::Group,
                StringSort::Owner,
            ]),
        ),
        (
            "OwnerField",
            names(&[
                OwnerField::Name,
                OwnerField::ShortName,
                OwnerField::Description,
                OwnerField::Title,
                OwnerField::Career,
                OwnerField::Role,
            ]),
        ),
        (
            "OwnerKind",
            names(&[
                OwnerKind::Ship,
                OwnerKind::GroundVehicle,
                OwnerKind::Component,
                OwnerKind::ShipWeapon,
                OwnerKind::FpsWeapon,
                OwnerKind::Missile,
                OwnerKind::Mission,
                OwnerKind::Reputation,
                OwnerKind::Manufacturer,
                OwnerKind::Named,
                OwnerKind::Key,
            ]),
        ),
        (
            "GroupBy",
            names(&[
                GroupBy::None,
                GroupBy::Type,
                GroupBy::Manufacturer,
                GroupBy::Size,
            ]),
        ),
        (
            "GroupState",
            names(&[GroupState::Exact, GroupState::Approximate]),
        ),
        (
            "Layer",
            names(&[
                Layer::Stock,
                Layer::Generated,
                Layer::Patch,
                Layer::Override,
            ]),
        ),
        (
            "PatchState",
            names(&[
                PatchState::Applies,
                PatchState::NotNeeded,
                PatchState::TargetChanged,
                PatchState::NothingToAdd,
                PatchState::Missing,
                PatchState::OutOfRange,
                PatchState::Conflict,
                PatchState::Disabled,
                PatchState::NoData,
                PatchState::Retired,
                PatchState::Checking,
                PatchState::Overridden,
            ]),
        ),
        (
            "PatchOrigin",
            names(&[PatchOrigin::BuiltIn, PatchOrigin::User, PatchOrigin::Repo]),
        ),
        (
            "RepoCheckReason",
            names(&[
                RepoCheckReason::Start,
                RepoCheckReason::Screen,
                RepoCheckReason::Manual,
            ]),
        ),
        (
            "RepoDiffKind",
            names(&[
                RepoDiffKind::New,
                RepoDiffKind::Removed,
                RepoDiffKind::Changed,
            ]),
        ),
        ("ShopCategory", names(&ShopCategory::ALL)),
        (
            "CommodityDataState",
            names(&[
                CommodityDataState::Ready,
                CommodityDataState::NotRead,
                CommodityDataState::Outdated,
                CommodityDataState::NoChannel,
            ]),
        ),
        (
            "MiningGrade",
            names(&[MiningGrade::Easy, MiningGrade::Medium, MiningGrade::Hard]),
        ),
        (
            "MiningCurveSource",
            names(&[
                MiningCurveSource::Base,
                MiningCurveSource::Override,
                MiningCurveSource::Unknown,
            ]),
        ),
        (
            "MiningTool",
            names(&[
                MiningTool::Hand,
                MiningTool::Roc,
                MiningTool::Ship,
                MiningTool::Unknown,
            ]),
        ),
        (
            "ShopDataState",
            names(&[ShopDataState::Ready, ShopDataState::Missing]),
        ),
        (
            "LogLevel",
            names(&[LogLevel::Info, LogLevel::Warn, LogLevel::Error]),
        ),
        ("Theme", names(&[Theme::System, Theme::Dark, Theme::Light])),
        (
            "Accent",
            names(&[
                Accent::Cyan,
                Accent::Green,
                Accent::Amber,
                Accent::Orange,
                Accent::Rose,
                Accent::Violet,
            ]),
        ),
        ("Palette", names(&[Palette::Void, Palette::Black])),
        (
            "BlueprintKind",
            names(&[
                BlueprintKind::ShipComponent,
                BlueprintKind::ShipWeapon,
                BlueprintKind::FpsWeapon,
                BlueprintKind::Armor,
                BlueprintKind::FpsAmmo,
                BlueprintKind::MissionItem,
                BlueprintKind::Other,
            ]),
        ),
        (
            "AddedOrigin",
            names(&[AddedOrigin::Index, AddedOrigin::Local]),
        ),
        (
            "CharacterMode",
            names(&[
                CharacterMode::Auto,
                CharacterMode::Manual,
                CharacterMode::Union,
            ]),
        ),
        (
            "StarOrgEnv",
            names(&[StarOrgEnv::Production, StarOrgEnv::Dev]),
        ),
        (
            "SyncDirection",
            names(&[SyncDirection::Pull, SyncDirection::Push]),
        ),
        (
            "TokenStoreKind",
            names(&[TokenStoreKind::Keyring, TokenStoreKind::File]),
        ),
        (
            "HookKind",
            names(&[HookKind::Prelaunch, HookKind::Postexit]),
        ),
        (
            "NameStyle",
            names(&[
                NameStyle::None,
                NameStyle::Numeric,
                NameStyle::GroupLetter,
                NameStyle::Symbol,
            ]),
        ),
        ("RestMode", names(&[RestMode::Stock, RestMode::Numbered])),
        (
            "ShipNamesScope",
            names(&[
                ShipNamesScope::Shared,
                ShipNamesScope::Channel,
                ShipNamesScope::Off,
            ]),
        ),
        (
            "FleetFormat",
            names(&[
                FleetFormat::XplorJson,
                FleetFormat::XplorCsv,
                FleetFormat::Text,
            ]),
        ),
        (
            "CheckLevel",
            names(&[
                CheckLevel::Ok,
                CheckLevel::Info,
                CheckLevel::Warn,
                CheckLevel::Error,
            ]),
        ),
        (
            "UpdateInstall",
            names(&[
                UpdateInstall::InApp,
                UpdateInstall::DownloadOnly,
                UpdateInstall::Store,
            ]),
        ),
        (
            "UpdateProblem",
            names(&[
                UpdateProblem::NotVisible,
                UpdateProblem::RateLimited,
                UpdateProblem::Offline,
                UpdateProblem::BadResponse,
            ]),
        ),
        (
            "NoteKind",
            names(&[NoteKind::Heading, NoteKind::Item, NoteKind::Text]),
        ),
        (
            "PatchNewsState",
            names(&[
                PatchNewsState::NotRead,
                PatchNewsState::NotKept,
                PatchNewsState::NoEarlier,
                PatchNewsState::Ready,
            ]),
        ),
        ("PatchWhat", names(&[PatchWhat::Ship, PatchWhat::Blueprint])),
        (
            "PatchRowState",
            names(&[
                PatchRowState::Changed,
                PatchRowState::Added,
                PatchRowState::Removed,
            ]),
        ),
        (
            "PatchPart",
            names(&[
                PatchPart::Name,
                PatchPart::Stats,
                PatchPart::Loadout,
                PatchPart::Recipe,
                PatchPart::Sources,
                PatchPart::Price,
            ]),
        ),
    ];
    for (name, want) in cases {
        assert_eq!(ts_union(&ts, name), want, "types.ts union {name}");
    }
    // Tagged unions: the `state` tags.
    let tags = |v: Vec<Value>| -> Vec<String> {
        v.iter()
            .map(|x| x["state"].as_str().unwrap().to_string())
            .collect()
    };
    let apply_states = tags(vec![
        serde_json::to_value(ApplyState::Applied).unwrap(),
        serde_json::to_value(ApplyState::Stale { reasons: vec![] }).unwrap(),
        serde_json::to_value(ApplyState::ChangedByAnotherTool { tool: None }).unwrap(),
        serde_json::to_value(ApplyState::NotApplied).unwrap(),
    ]);
    assert_eq!(ts_union(&ts, "ApplyStateName"), apply_states);
    let hook_states = tags(vec![
        serde_json::to_value(HookState::Absent).unwrap(),
        serde_json::to_value(HookState::Current).unwrap(),
        serde_json::to_value(HookState::Outdated).unwrap(),
        serde_json::to_value(HookState::Broken { why: String::new() }).unwrap(),
        serde_json::to_value(HookState::Missing).unwrap(),
    ]);
    assert_eq!(ts_union(&ts, "HookStateName"), hook_states);
    let kinds: Vec<String> = [
        FleetSource::File,
        FleetSource::Text {
            text: String::new(),
        },
        FleetSource::Last,
        FleetSource::StarOrg,
    ]
    .iter()
    .map(|v| {
        serde_json::to_value(v).unwrap()["kind"]
            .as_str()
            .unwrap()
            .to_string()
    })
    .collect();
    assert_eq!(ts_union(&ts, "FleetSourceKind"), kinds);
    let release = match update_samples().1.check {
        UpdateCheck::Available { release } => release,
        other => panic!("{other:?}"),
    };
    let update_states = tags(vec![
        serde_json::to_value(UpdateCheck::NotChecked).unwrap(),
        serde_json::to_value(UpdateCheck::UpToDate).unwrap(),
        serde_json::to_value(UpdateCheck::Available { release }).unwrap(),
        serde_json::to_value(UpdateCheck::Failed {
            problem: UpdateProblem::Offline,
            message: String::new(),
        })
        .unwrap(),
        serde_json::to_value(UpdateCheck::StoreUpdate).unwrap(),
    ]);
    assert_eq!(ts_union(&ts, "UpdateCheckState"), update_states);
}

#[test]
fn ship_names_contract_matches_the_core() {
    use starorg_core::fleet::store;
    let Some(src) = core_src("fleet/store.rs") else {
        eprintln!("core fleet sources not in this checkout: drift check skipped");
        return;
    };
    let b = MockBackend::default();
    let v = b
        .fleet_view(FleetViewRequest {
            target: live(),
            read_game_data: false,
        })
        .unwrap();
    let mut want: Vec<String> = rust_fields(&src, "ShipNames")
        .into_iter()
        .filter(|f| f != "schema" && f != "extra")
        .collect();
    want.sort();
    assert_eq!(json_keys(&serde_json::to_value(&v.settings).unwrap()), want);
    let mut entry: Vec<String> = rust_fields(&src, "ShipEntry")
        .into_iter()
        .filter(|f| f != "extra")
        .collect();
    entry.sort();
    let e = ShipEntry {
        hull: "h".into(),
        group: None,
        name: None,
        short: None,
    };
    assert_eq!(json_keys(&serde_json::to_value(&e).unwrap()), entry);
    // Enum values are the core's serde names.
    let core_styles = [
        store::Style::None,
        store::Style::Numeric,
        store::Style::GroupLetter,
        store::Style::Symbol,
    ];
    let ours = [
        NameStyle::None,
        NameStyle::Numeric,
        NameStyle::GroupLetter,
        NameStyle::Symbol,
    ];
    assert_eq!(names(&core_styles), names(&ours));
    assert_eq!(
        names(&[
            store::Scope::Shared,
            store::Scope::Channel,
            store::Scope::Off
        ]),
        names(&[
            ShipNamesScope::Shared,
            ShipNamesScope::Channel,
            ShipNamesScope::Off
        ])
    );
    assert_eq!(
        names(&[store::Rest::Stock, store::Rest::Numbered]),
        names(&[RestMode::Stock, RestMode::Numbered])
    );
    // Hull fields are a subset of the core's catalogue fields.
    let cat = rust_fields(&core_src("fleet/catalog.rs").unwrap(), "Hull");
    let h = serde_json::to_value(&v.catalog[0]).unwrap();
    for k in json_keys(&h) {
        assert!(cat.contains(&k), "FleetHull.{k} not in fleet::Hull");
    }
}

#[test]
fn fleet_import_dry_run_writes_nothing_and_new_hulls_join_the_order() {
    let b = MockBackend::default();
    let view = || {
        b.fleet_view(FleetViewRequest {
            target: live(),
            read_game_data: false,
        })
        .unwrap()
    };
    let req = |source, dry_run, merge| FleetImportRequest {
        target: live(),
        source,
        dry_run,
        merge,
        prune: false,
    };
    let r = b.fleet_import(req(FleetSource::File, true, false)).unwrap();
    assert!(r.dry_run && r.hulls.len() == 4, "{r:?}");
    assert_eq!(r.ambiguous[0].name, "Talon", "Mk I and Mk II both fit");
    assert_eq!(r.unmatched[0].name, "Starlance");
    let kite = r
        .hulls
        .iter()
        .find(|h| h.hull == "vehicle_NameKSTL_Kite")
        .unwrap();
    assert_eq!(
        (kite.count, kite.names.clone()),
        (2, vec!["Needle".to_string()])
    );
    let v = view();
    assert!(v.owned.is_empty() && v.settings.ships.is_empty());

    let r = b
        .fleet_import(req(FleetSource::File, false, false))
        .unwrap();
    assert_eq!(r.added_to_order, 4);
    let v = view();
    assert_eq!(v.owned.len(), 4);
    assert_eq!(v.settings.ships.len(), 4);
    assert!(!v.settings.enabled, "import never turns ship names on");
    // Pasted text, merged: counts are the larger, the order list only grows.
    let r = b
        .fleet_import(req(
            FleetSource::Text {
                text: "3x Kestrel Kite\nVolmar Moth\n".into(),
            },
            false,
            true,
        ))
        .unwrap();
    assert_eq!(r.format, FleetFormat::Text);
    assert_eq!(r.added_to_order, 1);
    let v = view();
    assert_eq!(
        v.owned
            .iter()
            .find(|h| h.hull == "vehicle_NameKSTL_Kite")
            .unwrap()
            .count,
        3
    );
    assert_eq!(v.settings.ships.len(), 5);
    // Hand match of the ambiguous row.
    let v = b
        .fleet_match(FleetMatchRequest {
            target: live(),
            name: "Talon".into(),
            hull: Some("vehicle_NameKSTL_Talon_Mk2".into()),
        })
        .unwrap();
    assert!(v.pending.iter().all(|p| p.name != "Talon"));
    assert_eq!(v.settings.ships.len(), 6);
    // Bad renames are refused before anything is saved.
    let mut s = v.settings.clone();
    s.ships[0].name = Some("<EM4>x".into());
    let e = b
        .save_ship_names(SaveShipNamesRequest {
            target: live(),
            scope: ShipNamesScope::Shared,
            settings: s,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    // Off for HOTFIX leaves LIVE's list alone.
    let off = b
        .save_ship_names(SaveShipNamesRequest {
            target: hotfix(),
            scope: ShipNamesScope::Off,
            settings: v.settings.clone(),
        })
        .unwrap();
    assert_eq!(off.scope, ShipNamesScope::Off);
    assert_eq!(view().scope, ShipNamesScope::Shared);
}

#[test]
fn fleet_import_prune_drops_ships_the_new_fleet_lacks() {
    let b = MockBackend::default();
    let view = || {
        b.fleet_view(FleetViewRequest {
            target: live(),
            read_game_data: false,
        })
        .unwrap()
    };
    let req = |text: &str, dry_run, merge, prune| FleetImportRequest {
        target: live(),
        source: FleetSource::Text { text: text.into() },
        dry_run,
        merge,
        prune,
    };
    b.fleet_import(FleetImportRequest {
        target: live(),
        source: FleetSource::File,
        dry_run: false,
        merge: false,
        prune: false,
    })
    .unwrap();
    let v = view();
    assert_eq!(v.settings.ships.len(), 4);
    let kite = "vehicle_NameKSTL_Kite";
    let mut s = v.settings.clone();
    s.ships.iter_mut().find(|e| e.hull == kite).unwrap().name = Some("Needle".into());
    b.save_ship_names(SaveShipNamesRequest {
        target: live(),
        scope: ShipNamesScope::Shared,
        settings: s,
    })
    .unwrap();

    let list = "Kestrel Kite\nVolmar Moth\n";
    // Dry run: lists what would go, writes nothing.
    let r = b.fleet_import(req(list, true, false, true)).unwrap();
    assert!(r.prune);
    assert_eq!(r.removed_from_order.len(), 3, "{r:?}");
    assert!(r.removed_from_order.iter().all(|x| x.hull != kite));
    assert_eq!(view().settings.ships.len(), 4);
    // Refused: with merge, or when nothing matched (it would empty My ships).
    let e = b.fleet_import(req(list, true, true, true)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    let e = b
        .fleet_import(req("Nothing Like A Ship\n", false, false, true))
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert_eq!(view().settings.ships.len(), 4);

    let r = b.fleet_import(req(list, false, false, true)).unwrap();
    assert_eq!((r.removed_from_order.len(), r.added_to_order), (3, 1));
    let v = view();
    let hulls: Vec<_> = v.settings.ships.iter().map(|e| e.hull.as_str()).collect();
    assert_eq!(hulls.len(), 2);
    assert_eq!(hulls[0], kite, "ships that stay keep their place");
    let k = &v.settings.ships[0];
    assert_eq!(k.name.as_deref(), Some("Needle"), "and their rename");
    assert_eq!(v.owned.len(), 2);
    // Without prune the report says so.
    let r = b.fleet_import(req(list, true, false, false)).unwrap();
    assert!(!r.prune && r.removed_from_order.is_empty());
}

#[test]
fn open_pending_link_over_ipc_is_null_until_a_link_arrives() {
    assert_eq!(ipc("open_pending_link", json!({})), Ok(Value::Null));
    assert_eq!(ipc("open_pending_fleet_link", json!({})), Ok(Value::Null));
}

#[test]
fn ts_client_lists_every_command() {
    let ts = std::fs::read_to_string(app_src().join("client.ts")).unwrap();
    let start = ts
        .find("export const COMMANDS = [")
        .expect("client.ts has COMMANDS");
    let rest = &ts[start..];
    let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
    let listed: Vec<&str> = body
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(listed, COMMAND_NAMES);
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/contract/mod.rs"),
    )
    .unwrap();
    for name in COMMAND_NAMES {
        assert!(
            src.contains(&format!("$crate::contract::{name},"))
                || src.contains(&format!("$crate::contract::dev::{name},"))
                || src.contains(&format!("$crate::contract::assets::{name},"))
                || src.contains(&format!("$crate::contract::telemetry::{name},"))
                || src.contains(&format!("$crate::contract::relay::{name},"))
                || src.contains(&format!("$crate::contract::open::{name},"))
                || src.contains(&format!("$crate::contract::lan::{name},"))
                || src.contains(&format!("$crate::contract::overlay::{name},"))
                || src.contains(&format!("$crate::contract::game_overlay::{name},"))
                || src.contains(&format!("$crate::contract::hotkeys::{name},"))
                || src.contains(&format!("$crate::contract::plugins::{name},"))
                || src.contains(&format!("$crate::contract::plugin_links::{name},"))
                || src.contains(&format!("$crate::contract::devices::{name},"))
                || src.contains(&format!("$crate::contract::joysticks::{name},"))
                || src.contains(&format!("$crate::contract::nav::{name},"))
                || src.contains(&format!("$crate::contract::settings_backup::{name},"))
                || src.contains(&format!("$crate::contract::trade_log::{name},"))
                || src.contains(&format!("$crate::contract::packs::{name},"))
                || src.contains(&format!("$crate::contract::cockpit::{name},"))
                || src.contains(&format!("$crate::contract::design_drafts::{name},"))
                || src.contains(&format!("$crate::contract::design_draft_live::{name},"))
                || src.contains(&format!("$crate::contract::refinery::{name},"))
                || src.contains(&format!("$crate::contract::timers::{name},"))
                || src.contains(&format!("$crate::contract::app_switches::{name},")),
            "{name} missing from contract_handler!"
        );
    }
}

// ---------------------------------------------------------------------------------------
// Over IPC
// ---------------------------------------------------------------------------------------

pub(super) fn ipc(cmd: &str, body: Value) -> Result<Value, Value> {
    ipc_on(MockBackend::default(), cmd, body)
}

/// [`ipc`] on the given mock backend.
pub(super) fn ipc_on(b: MockBackend, cmd: &str, body: Value) -> Result<Value, Value> {
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
    let app = crate::builder(
        mock_builder(),
        crate::commands::DiscoveryConfig::default(),
        BackendState::new(b),
    )
    .build(mock_context(noop_assets()))
    .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    get_ipc_response(
        &webview,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|r| r.deserialize::<Value>().unwrap())
}

#[test]
fn overview_over_ipc_is_first_run_with_synthetic_installs() {
    let v = ipc("overview", json!({})).unwrap();
    assert_eq!(v["contract"], CONTRACT_VERSION);
    assert_eq!(v["first_run"], true);
    assert_eq!(
        v["installs"][0]["channels"][0]["status"]["state"],
        "changed-by-another-tool"
    );
}

#[test]
fn query_strings_over_ipc_takes_a_snake_case_req() {
    let v = ipc(
        "query_strings",
        json!({ "req": serde_json::to_value(query("")).unwrap() }),
    )
    .unwrap();
    assert_eq!(v["all"], MOCK_STRING_COUNT);
    assert_eq!(v["rows"].as_array().unwrap().len(), 3);
}

#[test]
fn errors_cross_ipc_as_app_error() {
    let e = ipc("apply", json!({ "req": { "target": { "install": "inst-7f3a", "channel": "LIVE" }, "dry_run": false } })).unwrap_err();
    assert_eq!(e["code"], "needs-decision");
    assert!(
        e["detail"]
            .as_str()
            .unwrap()
            .contains("starorg-codex setup")
    );
}

// ---------------------------------------------------------------------------------------
// Mock behaviour the UI relies on
// ---------------------------------------------------------------------------------------

#[test]
fn setup_asks_when_the_language_is_not_english() {
    let b = MockBackend::default();
    let e = b
        .setup(SetupRequest {
            install: "inst-7f3a".into(),
            channels: vec![ChannelConsent {
                channel: "PTU".into(),
                consent: true,
                switch_language: false,
            }],
            preset: Preset::Minimal,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NeedsDecision);
    assert!(b.overview().unwrap().first_run);
}

#[test]
fn first_apply_pins_the_foreign_file_and_restore_needs_a_mismatch_flag() {
    let b = MockBackend::default();
    set_up(&b);
    assert!(!b.overview().unwrap().first_run);
    let r = b
        .apply(
            ApplyRequest {
                target: live(),
                dry_run: false,
                auto: None,
            },
            &noop,
        )
        .unwrap();
    assert_eq!(r.result, ApplyResult::Applied);
    let list = b.list_backups(live()).unwrap();
    let f = list
        .offers
        .restore_foreign
        .clone()
        .expect("foreign restore offered");
    assert!(f.build_mismatch);
    assert_eq!(f.tool.as_deref(), Some("Smart Citizen"));
    assert!(list.offers.undo_last_apply.is_none());
    let e = b
        .restore_backup(RestoreRequest {
            target: live(),
            backup: f.backup.clone(),
            allow_build_mismatch: false,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NeedsDecision);
    b.restore_backup(RestoreRequest {
        target: live(),
        backup: f.backup,
        allow_build_mismatch: true,
    })
    .unwrap();
    // A second apply over our own output makes "undo last apply" available.
    b.apply(
        ApplyRequest {
            target: live(),
            dry_run: false,
            auto: None,
        },
        &noop,
    )
    .unwrap();
    b.apply(
        ApplyRequest {
            target: live(),
            dry_run: false,
            auto: None,
        },
        &noop,
    )
    .unwrap();
    assert!(
        b.list_backups(live())
            .unwrap()
            .offers
            .undo_last_apply
            .is_some()
    );
}

#[test]
fn apply_reports_progress_steps_in_order() {
    let b = MockBackend::default();
    set_up(&b);
    let seen = std::sync::Mutex::new(Vec::new());
    b.apply(
        ApplyRequest {
            target: live(),
            dry_run: true,
            auto: None,
        },
        &|p| seen.lock().unwrap().push((p.step, p.phase)),
    )
    .unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.first(), Some(&(1, JobPhase::Running)));
    assert_eq!(seen.last(), Some(&(5, JobPhase::Done)));
}

#[test]
fn rejected_override_names_the_rule_and_reset_restores() {
    let b = MockBackend::default();
    let key = "item_NameSYN_Cooler_S2_00001";
    let r = b
        .set_override(OverrideRequest {
            target: live(),
            key: key.into(),
            value: "Cooler (mine)  |  50%".into(),
        })
        .unwrap();
    assert!(r.accepted);
    let pct = b
        .set_override(OverrideRequest {
            target: live(),
            key: key.into(),
            value: "50% off".into(),
        })
        .unwrap();
    assert_eq!(pct.rule, Some(OverrideRule::PercentRule));
    assert_eq!(r.detail.unwrap().row.source, StringSource::Edited);
    let bad = b
        .set_override(OverrideRequest {
            target: live(),
            key: key.into(),
            value: "a\nb".into(),
        })
        .unwrap();
    assert!(!bad.accepted);
    assert_eq!(bad.rule, Some(OverrideRule::ControlCharacter));
    let d = b
        .reset_override(KeyRequest {
            target: live(),
            key: key.into(),
        })
        .unwrap();
    assert!(d.override_value.is_none());
}

#[test]
fn strings_query_filters_and_pages_the_whole_table() {
    let b = MockBackend::default();
    let mut q = query("");
    q.changed_only = true;
    q.limit = 50;
    let p = b.query_strings(q.clone()).unwrap();
    assert!(p.total > 0 && p.total < p.all);
    assert!(p.rows.iter().all(|r| r.source != StringSource::Unmodified));
    q.offset = p.total - 1;
    assert_eq!(b.query_strings(q).unwrap().rows.len(), 1);
}

/// Strings owners: every page row has an owner (a readable-key fallback when nothing owns
/// the key), search matches owner names, the owner sort puts owned keys first, and a shared
/// key lists every owner in its detail.
#[test]
fn strings_rows_carry_readable_owners() {
    let b = MockBackend::default();
    let p = b
        .query_strings(StringsQuery {
            limit: 1000,
            ..query("")
        })
        .unwrap();
    assert!(p.rows.iter().all(|r| r.owner.is_some()));
    let ui_page = b.query_strings(query("ui_SYN")).unwrap();
    let ui = &ui_page.rows[0];
    let o = ui.owner.as_deref().unwrap();
    assert_eq!((o.kind, o.field, ui.owners), (OwnerKind::Key, None, 0));
    assert_eq!(o.name, starorg_core::groups::owners::pretty_key(&ui.key));
    // Only the owner says "Sample Rifle": the key and text do not.
    let hits = b.query_strings(query("sample rifle 1")).unwrap();
    assert!(hits.total > 0);
    assert!(hits.rows.iter().all(|r| {
        let o = r.owner.as_deref().unwrap();
        o.kind == OwnerKind::FpsWeapon && o.field == Some(OwnerField::Description)
    }));
    // Owned keys first, A-Z by owner name.
    let sorted = b
        .query_strings(StringsQuery {
            sort: StringSort::Owner,
            limit: 50,
            ..query("")
        })
        .unwrap();
    let names: Vec<String> = sorted
        .rows
        .iter()
        .map(|r| r.owner.as_deref().unwrap().name.to_lowercase())
        .collect();
    assert!(names.windows(2).all(|w| w[0] <= w[1]), "{names:?}");
    assert!(sorted.rows.iter().all(|r| r.owners > 0));
    // A shared ship-weapon key lists both owners, primary first.
    let lasers = b
        .query_strings(StringsQuery {
            limit: 50,
            ..query("SYN_Laser")
        })
        .unwrap();
    let shared = lasers.rows.iter().find(|r| r.owners > 1).unwrap();
    let d = b
        .string_detail(KeyRequest {
            target: live(),
            key: shared.key.clone(),
        })
        .unwrap();
    assert_eq!(d.owners.len() as u32, shared.owners);
    assert_eq!(Some(&d.owners[0]), shared.owner.as_deref());
    assert!(d.owners[1].name.ends_with("Turret"));
    // Search finds a key by a secondary owner too.
    let turrets = b
        .query_strings(StringsQuery {
            limit: 50,
            ..query("repeater 10 turret")
        })
        .unwrap();
    assert!(turrets.total > 0);
    assert!(turrets.rows.iter().all(|r| r.owners > 1));
}

/// Addendum 8.4: one group per row, tree counts follow the facet rule, a parent selects its
/// children, the flat modes end with "none".
#[test]
fn strings_groups_follow_the_facet_rule() {
    let b = MockBackend::default();
    set_up(&b);
    let mut q = query("");
    q.limit = 1000;
    let p = b.query_strings(q.clone()).unwrap();
    assert_eq!(p.group_state, GroupState::Exact);
    let leaves: u32 = p
        .groups
        .iter()
        .filter(|g| {
            !p.groups
                .iter()
                .any(|c| c.parent.as_deref() == Some(g.id.as_str()))
        })
        .map(|g| g.count)
        .sum();
    assert_eq!(leaves, p.total, "leaf counts add up to the rows");
    let node = |p: &StringsPage, id: &str| p.groups.iter().find(|g| g.id == id).cloned().unwrap();
    let comps = node(&p, "components");
    assert!(comps.count > 0 && comps.enhanced > 0);
    assert_eq!(
        comps.count,
        p.groups
            .iter()
            .filter(|g| g.parent.as_deref() == Some("components"))
            .map(|g| g.count)
            .sum::<u32>()
    );
    // Zero-count groups stay in the tree (dimmed in the UI).
    assert_eq!(node(&p, "blueprints").count, 0);

    // Selecting a parent filters to its children; the tree counts do not change.
    q.groups = vec!["components".into()];
    let sel = b.query_strings(q.clone()).unwrap();
    assert_eq!(sel.total, comps.count);
    assert!(sel.rows.iter().all(|r| r.group.starts_with("components/")));
    assert_eq!(sel.groups, p.groups);
    // A leaf and a manufacturer together; the source facet reflects the group filter.
    q.groups = vec!["components/coolers".into()];
    q.manufacturers = vec!["SYNA".into()];
    let both = b.query_strings(q.clone()).unwrap();
    assert!(both.total > 0);
    assert!(
        both.rows
            .iter()
            .all(|r| r.group == "components/coolers" && r.manufacturer.as_deref() == Some("SYNA"))
    );
    assert_eq!(
        both.sources.iter().map(|s| s.count).sum::<u32>(),
        both.total
    );

    // Manufacturer mode: flat, "none" last; its counts ignore the manufacturer filter only.
    q.group_by = GroupBy::Manufacturer;
    let m = b.query_strings(q.clone()).unwrap();
    assert_eq!(m.groups.last().unwrap().id, "none");
    assert!(m.groups.iter().all(|g| g.parent.is_none()));
    let syna = m.groups.iter().find(|g| g.id == "SYNA").unwrap();
    assert_eq!(syna.count, both.total);
    assert!(m.groups.iter().any(|g| g.id == "SYNC" && g.count > 0));

    // Size mode and sort by group.
    q = query("");
    q.group_by = GroupBy::Size;
    q.sort = StringSort::Group;
    q.sizes = vec![0];
    q.limit = 5;
    let s = b.query_strings(q).unwrap();
    assert!(s.rows.iter().all(|r| r.size.is_none()));
    assert_eq!(s.groups.last().unwrap().id, "none");
    assert_eq!(s.groups.first().unwrap().id, "1");

    // None: no tree.
    let mut q = query("");
    q.group_by = GroupBy::None;
    assert!(b.query_strings(q).unwrap().groups.is_empty());

    // HOTFIX starts approximate until the pass runs.
    let mut q = query("");
    q.target = hotfix();
    assert_eq!(
        b.query_strings(q.clone()).unwrap().group_state,
        GroupState::Approximate
    );
    assert_eq!(b.read_string_groups(hotfix()).unwrap(), GroupState::Exact);
    assert_eq!(b.query_strings(q).unwrap().group_state, GroupState::Exact);
}

/// The TS mock assigns groups with the same table (`mockGroup` in mock.ts).
#[test]
fn mock_groups_match_the_ts_table() {
    let ts = std::fs::read_to_string(app_src().join("mock.ts")).unwrap();
    for (cat, i) in [
        ("components", 16),
        ("items", 40),
        ("ui", 24),
        ("ship-weapons", 0),
    ] {
        let (g, m, s) = super::mock::mock_group(cat, i);
        let line = format!(
            "// pin: {cat} {i} -> {g} {} {}",
            m.unwrap_or("-"),
            s.map(|s| s.to_string()).unwrap_or("-".into())
        );
        assert!(ts.contains(&line), "mock.ts lacks `{line}`");
    }
}

#[test]
fn starorg_push_is_the_union_of_ticked_characters() {
    let b = MockBackend::default();
    assert_eq!(
        b.starorg_login("LIVE".into()).unwrap_err().code,
        ErrorCode::NetworkOff
    );
    let mut s = b.get_settings().unwrap();
    s.network.starorg = true;
    b.save_settings(s).unwrap();
    let st = b.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected);
    // Pilot_A owns 6, Alt_B owns 4 with one in common: union = 9.
    assert_eq!(st.push_count, 9);
    let st = b
        .set_sync_characters(SyncCharactersRequest {
            channel: "LIVE".into(),
            ticked: vec!["1000000000002".into()],
        })
        .unwrap();
    assert_eq!(st.push_count, 4);
    let st = b
        .set_sync_characters(SyncCharactersRequest {
            channel: "LIVE".into(),
            ticked: vec![],
        })
        .unwrap();
    assert_eq!(st.push_count, 0);
}

#[test]
fn preview_follows_profile_switches() {
    let b = MockBackend::default();
    let mut p = b.preset_profile(Preset::Recommended).unwrap();
    let with = b
        .build_preview(PreviewRequest {
            target: live(),
            profile: Some(p.clone()),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
    assert!(with[0].result.contains("--- STATS ---"));
    p.ships = false;
    let without = b
        .build_preview(PreviewRequest {
            target: live(),
            profile: Some(p),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
    assert_eq!(without[0].result, without[0].original);
}

#[test]
fn preview_has_where_to_get_samples_that_follow_mode_and_lines() {
    let b = MockBackend::default();
    let get = |p: &Profile| {
        b.build_preview(PreviewRequest {
            target: live(),
            profile: Some(p.clone()),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap()
        .into_iter()
        .filter(|i| i.category == "obtain-hints")
        .collect::<Vec<_>>()
    };
    let mut p = b.preset_profile(Preset::Recommended).unwrap();
    let s = get(&p);
    assert_eq!(s.len(), 2, "{s:?}");
    let (gun, ore) = (&s[0].result, &s[1].result);
    // After the stats block; Normal: header, no odds, no shops (off by default).
    let stats = gun.find("--- STATS ---").unwrap();
    let block = gun.find("<EM3>WHERE TO GET</EM3>").unwrap();
    assert!(stats < block, "{gun}");
    assert!(
        gun.contains("<EM4>Loot:</EM4> Weapons rack (Rare) at Bunkers"),
        "{gun}"
    );
    assert!(!gun.contains('%') && !gun.contains("Center Mass"), "{gun}");
    assert!(gun.contains("<EM4>Craft:</EM4>") && gun.contains("Synthetic Recovery [BP]"));
    assert!(
        gun.contains("<EM4>Carried by:</EM4> Zebra Club, Orchid Ring +2"),
        "{gun}"
    );
    assert!(ore.contains("<EM4>Mined:</EM4> Lyria") && ore.contains("<EM4>Quality:</EM4>"));
    // Short: one Get: line.
    p.obtain_mode = ObtainMode::Short;
    let s = get(&p);
    assert!(
        s[0].result
            .contains("<EM4>Get:</EM4> Loot (Rare) · Carried by NPCs · Craft [BP] · Reward")
    );
    assert!(!s[0].result.contains("WHERE TO GET"));
    // Detailed with shops: odds and shop names, never prices.
    p.obtain_mode = ObtainMode::Detailed;
    p.obtain_shops = true;
    let s = get(&p);
    assert!(
        s[0].result
            .contains("<EM4>Buy:</EM4> Center Mass (Area18, Stanton)")
    );
    assert!(s[0].result.contains("21%") && !s[0].result.contains("aUEC"));
    // Line toggles: loot off leaves the line out; every line off drops the sample.
    p.lines_off = vec!["obtain.loot".into()];
    assert!(!get(&p)[0].result.contains("Loot:"));
    p.lines_off = starorg_core::enhance::obtain::LINES
        .iter()
        .map(|l| format!("obtain.{l}"))
        .collect();
    assert!(get(&p).is_empty());
    p.lines_off.clear();
    p.obtain = false;
    assert!(get(&p).is_empty());
}

#[test]
fn obtain_schema_lines_are_the_core_lines() {
    let s = MockBackend::default().profile_schema().unwrap();
    let c = s
        .categories
        .iter()
        .find(|c| c.id == CategoryId::Obtain)
        .unwrap();
    let want: Vec<String> = starorg_core::enhance::obtain::LINES
        .iter()
        .map(|l| format!("{}.{l}", starorg_core::enhance::obtain::LINE_CATEGORY))
        .collect();
    let got: Vec<String> = c.lines.iter().map(|l| l.key.clone()).collect();
    assert_eq!(got, want);
}

/// No key, then saved; one "Sync now" with the switch on.
fn dumpers_samples() -> (DumpersStatus, DumpersStatus, DumpersSyncReport) {
    let b = MockBackend::default();
    let off = b.dumpers_status().unwrap();
    let on = b
        .set_dumpers_key(DumpersKeyRequest {
            key: Some(format!("tp_{}", "0".repeat(48))),
        })
        .unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    b.save_settings(s).unwrap();
    (off, on, b.dumpers_sync().unwrap())
}

/// Token not set, then saved; "Fetch now" with the switch on (the mock writes nothing).
fn uex_samples() -> (UexTokenStatus, UexTokenStatus, ObtainStatus) {
    let b = MockBackend::default();
    let off = b.uex_token_status().unwrap();
    let on = b
        .set_uex_token(UexTokenRequest {
            token: Some("sample-token".into()),
        })
        .unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    (off, on, b.fetch_uex().unwrap())
}

/// The Shops screen before "Fetch now" (`missing`), after it, one shop's items, and every
/// shop's (the TS mock serves `shop_items` from that list).
fn shop_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let req = || ShopInventoryRequest {
        target: Some(live()),
    };
    let missing = b.shop_inventory(req()).unwrap();
    let search_missing = b
        .shop_item_search(ShopItemSearchRequest {
            target: Some(live()),
            query: "hornet".into(),
            key: None,
        })
        .unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    b.fetch_uex().unwrap();
    let ready = b.shop_inventory(req()).unwrap();
    let first = ready.systems[0].locations[0].shops[0].id;
    let items = b
        .shop_items(ShopItemsRequest {
            target: Some(live()),
            terminal: first,
        })
        .unwrap();
    // After "Read game data" on LIVE: ship items link too.
    set_up(&b);
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    let linked = b.shop_inventory(req()).unwrap();
    let search = b
        .shop_item_search(ShopItemSearchRequest {
            target: Some(live()),
            query: "hornet".into(),
            key: None,
        })
        .unwrap();
    use super::mock_shops::{mock_all_items, mock_item_catalogue};
    vec![
        ("shop_item_search_missing", json!(search_missing)),
        ("shop_item_search", json!(search)),
        ("shop_item_catalogue", json!(mock_item_catalogue(false))),
        (
            "shop_item_catalogue_linked",
            json!(mock_item_catalogue(true)),
        ),
        ("shop_inventory_missing", json!(missing)),
        ("shop_inventory", json!(ready)),
        ("shop_inventory_linked", json!(linked)),
        ("shop_items", json!(items)),
        ("shop_items_all", json!(mock_all_items(false))),
        ("shop_items_all_linked", json!(mock_all_items(true))),
    ]
}

/// The Commodities screen: before "Read game data" (`not-read`), after it without and with
/// the UEX files, and every resource's detail both ways (the TS mock serves
/// `commodity_detail` from those lists).
fn commodity_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let req = || CommodityListRequest {
        target: Some(live()),
    };
    let not_read = b.commodity_list(req()).unwrap();
    set_up(&b);
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    let ready = b.commodity_list(req()).unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    b.fetch_uex().unwrap();
    let priced = b.commodity_list(req()).unwrap();
    let detail = b
        .commodity_detail(CommodityDetailRequest {
            target: Some(live()),
            id: "ResourceType.Raw_Fixtanium".into(),
        })
        .unwrap();
    let mining_not_read = MockBackend::default()
        .mining_list(MiningListRequest {
            target: Some(live()),
        })
        .unwrap();
    let mining = b
        .mining_list(MiningListRequest {
            target: Some(live()),
        })
        .unwrap();
    let mineral = b
        .mining_detail(MiningDetailRequest {
            target: Some(live()),
            id: "ResourceType.Raw_Fixtanium".into(),
        })
        .unwrap();
    use super::mock_commodities::{MOCK_SCANS, mock_all_details, mock_all_minerals};
    let scans: Vec<MiningScan> = MOCK_SCANS
        .iter()
        .map(|n| {
            b.mining_scan(MiningScanRequest {
                target: Some(live()),
                signature: *n,
            })
            .unwrap()
        })
        .collect();
    vec![
        ("mining_list_not_read", json!(mining_not_read)),
        ("mining_list", json!(mining)),
        ("mining_detail", json!(mineral)),
        ("mining_details_all", json!(mock_all_minerals())),
        ("mining_scans", json!(scans)),
        ("commodity_list_not_read", json!(not_read)),
        ("commodity_list", json!(ready)),
        ("commodity_list_priced", json!(priced)),
        ("commodity_detail", json!(detail)),
        ("commodity_details_all", json!(mock_all_details(false))),
        (
            "commodity_details_all_priced",
            json!(mock_all_details(true)),
        ),
    ]
}

#[test]
fn mining_on_the_mock_places_quality_physics_and_estimate() {
    let b = MockBackend::default();
    let req = || MiningListRequest {
        target: Some(live()),
    };
    assert_eq!(
        b.mining_list(MiningListRequest { target: None })
            .unwrap()
            .state,
        CommodityDataState::NoChannel
    );
    assert_eq!(
        b.mining_list(req()).unwrap().state,
        CommodityDataState::NotRead
    );
    set_up(&b);
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    let l = b.mining_list(req()).unwrap();
    assert_eq!(l.state, CommodityDataState::Ready);
    assert!(l.physics && l.lasers_read);
    let names: Vec<&str> = l.minerals.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Fixtanium (Raw)",
            "Mockite (Ore)",
            "Stubbite",
            "Synthium (Ore)"
        ]
    );
    let detail = |id: &str| {
        b.mining_detail(MiningDetailRequest {
            target: Some(live()),
            id: id.into(),
        })
        .unwrap()
        .mineral
        .unwrap()
    };
    let f = detail("ResourceType.Raw_Fixtanium");
    // The Nyx override applies to the Nyx row only; the others are the base curve.
    let nyx = f.places.iter().find(|p| p.location == "Nyx1").unwrap();
    assert_eq!(nyx.quality.override_location.as_deref(), Some("Nyx System"));
    assert!(
        f.places
            .iter()
            .filter(|p| p.location != "Nyx1")
            .all(|p| p.quality.override_location.is_none())
    );
    // A Lagrange point: system not known, so the curve is not known either; its scale is
    // below 1.
    let lag = f
        .places
        .iter()
        .find(|p| p.location == "Lagrange_B")
        .unwrap();
    assert_eq!(lag.quality.source, MiningCurveSource::Unknown);
    assert!(lag.system.is_none() && !lag.quality.full_scale);
    assert_eq!(lag.place, "Lagrange B");
    let p = &f.places[0];
    assert_eq!(p.difficulty.as_ref().unwrap().grade, MiningGrade::Hard);
    assert_eq!(p.recommendation.tool, MiningTool::Ship);
    assert!(p.recommendation.estimate);
    assert_eq!(p.recommendation.options[0].power, Some(3600.0));
    assert_eq!(p.recommendation.options[1].power, Some(12_600.0));
    assert_eq!(p.companions, ["Synthium (Ore)"]);
    assert!(p.rock_mass.is_none());
    let m = detail("Ore_Mockite");
    assert_eq!(m.places[0].recommendation.tool, MiningTool::Roc);
    assert_eq!(
        m.places[0].difficulty.as_ref().unwrap().grade,
        MiningGrade::Medium
    );
    let s = detail("ResourceType.Stubbite");
    assert!(s.places.is_empty() && s.spots.len() == 2);
    assert_eq!(s.kinds, ["hand"]);
    assert!(
        b.mining_detail(MiningDetailRequest {
            target: Some(live()),
            id: "nope".into(),
        })
        .unwrap()
        .mineral
        .is_none()
    );
}

#[test]
fn commodities_on_the_mock_list_summaries_and_detail_on_request() {
    let b = MockBackend::default();
    let none = b
        .commodity_list(CommodityListRequest { target: None })
        .unwrap();
    assert_eq!(none.state, CommodityDataState::NoChannel);
    let req = || CommodityListRequest {
        target: Some(live()),
    };
    let unread = b.commodity_list(req()).unwrap();
    assert_eq!(unread.state, CommodityDataState::NotRead);
    assert!(unread.commodities.is_empty());
    set_up(&b);
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    let l = b.commodity_list(req()).unwrap();
    assert_eq!(l.state, CommodityDataState::Ready);
    assert!(!l.market.loaded);
    // Placeholders are left out; groups read as words.
    assert!(l.commodities.iter().all(|c| c.group != "Heat Placeholder"));
    let ore = l
        .commodities
        .iter()
        .find(|c| c.id == "ResourceType.Ore_Synthium")
        .unwrap();
    assert_eq!(
        (ore.group.as_str(), ore.subgroup.as_deref()),
        ("Metal", Some("Unrefined Ores"))
    );
    assert!(ore.raw && !ore.volatile);
    let d = |id: &str| {
        b.commodity_detail(CommodityDetailRequest {
            target: Some(live()),
            id: id.into(),
        })
        .unwrap()
        .commodity
        .unwrap()
    };
    let raw = d("ResourceType.Raw_Fixtanium");
    assert_eq!(raw.refined.as_ref().unwrap().name, "Fixtanium");
    assert!(raw.volatility.is_some() && raw.damage.len() == 1);
    let mined = raw.mined.as_ref().unwrap();
    assert_eq!(mined[0].belts.len(), 4);
    assert!(!raw.market.loaded);
    let stub = d("Stubbite");
    assert_eq!(stub.mined.as_ref().unwrap()[0].spots.len(), 2);
    let refined = d("ResourceType.Synthium");
    assert!(refined.mined.is_none());
    assert_eq!(refined.raw_sources[0].id, "ResourceType.Ore_Synthium");
    // After "Fetch now": prices on both sides.
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    b.fetch_uex().unwrap();
    let h = d("ResourceType.Hydrogen");
    assert!(h.market.loaded);
    // Levski Admin (112) is not on LIVE: left out.
    assert_eq!(h.market.sell[0].price, 105.0);
    assert_eq!(h.market.buy[0].price, 92.0);
    assert!(
        b.commodity_detail(CommodityDetailRequest {
            target: Some(live()),
            id: "Nope".into()
        })
        .unwrap()
        .commodity
        .is_none()
    );
}

#[test]
fn shops_on_the_mock_group_categorise_and_link() {
    let b = MockBackend::default();
    let req = ShopInventoryRequest { target: None };
    let d = b.shop_inventory(req.clone()).unwrap();
    assert_eq!(d.state, ShopDataState::Missing);
    assert!(d.systems.is_empty() && d.folder.is_some());
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    b.fetch_uex().unwrap();
    let d = b.shop_inventory(req).unwrap();
    assert_eq!(d.state, ShopDataState::Ready);
    assert_eq!(d.fetched.as_deref(), Some(super::mock::MOCK_UEX_FETCHED));
    let systems: Vec<&str> = d.systems.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(systems, ["Nyx", "Pyro", "Stanton"]);
    assert_eq!(d.shop_count, 7);
    let all: Vec<&ShopSummary> = d
        .systems
        .iter()
        .flat_map(|s| s.locations.iter().flat_map(|l| l.shops.iter()))
        .collect();
    let dumper = all.iter().find(|s| s.name == "Dumper's GrimHEX").unwrap();
    assert_eq!(dumper.location, "Grim HEX, Yela, Crusader");
    let cats: Vec<ShopCategory> = dumper.categories.iter().map(|c| c.category).collect();
    assert_eq!(
        cats,
        [
            ShopCategory::ShipWeapons,
            ShopCategory::Missiles,
            ShopCategory::ShipComponents,
            ShopCategory::Mining
        ]
    );
    assert!(all.iter().any(|s| s.not_on_live));
    let items = b
        .shop_items(ShopItemsRequest {
            target: None,
            terminal: dumper.id,
        })
        .unwrap();
    assert_eq!(items.items.len(), dumper.items);
    // Before the channel's game data is read only item-tags links: Dumper's sells ship items,
    // so its ship guns, missiles and components do not link yet; every row has its category.
    assert!(!d.ship_items);
    assert!(items.items.iter().all(|i| i.record.is_none()
        || !matches!(
            i.category,
            ShopCategory::ShipWeapons | ShopCategory::Missiles | ShopCategory::ShipComponents
        )));
    set_up(&b);
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    let d = b
        .shop_inventory(ShopInventoryRequest {
            target: Some(live()),
        })
        .unwrap();
    assert!(d.ship_items);
    let items = b
        .shop_items(ShopItemsRequest {
            target: Some(live()),
            terminal: dumper.id,
        })
        .unwrap();
    // Catalogue rows link to their record; the extra repeater does not, and is a ship gun.
    let rep = items
        .items
        .iter()
        .find(|i| i.name == "SYN-9 Repeater")
        .unwrap();
    assert!(rep.record.is_none() && rep.category == ShopCategory::ShipWeapons);
    let linked = items.items.iter().filter(|i| i.record.is_some()).count();
    assert_eq!(linked, items.items.len() - 1);
    assert!(
        items
            .items
            .iter()
            .filter(|i| i.record.is_some())
            .all(|i| i.price_sell.is_some())
    );
    // A missile's UEX name lacks the kind word.
    assert!(items.items.iter().any(|i| i.uex_name.is_some()));
    assert!(
        b.shop_items(ShopItemsRequest {
            target: None,
            terminal: 1
        })
        .unwrap()
        .shop
        .is_none()
    );
}

#[test]
fn shop_item_search_on_the_mock_lists_shops_cheapest_first() {
    let b = MockBackend::default();
    let req = |query: &str, key: Option<&str>| ShopItemSearchRequest {
        target: None,
        query: query.into(),
        key: key.map(str::to_string),
    };
    // No UEX files: the same `missing` as the shop list.
    let r = b.shop_item_search(req("hornet", None)).unwrap();
    assert_eq!(r.state, ShopDataState::Missing);
    assert!(r.items.is_empty() && r.item.is_none());
    let mut s = b.get_settings().unwrap();
    s.network.uex = true;
    b.save_settings(s).unwrap();
    b.fetch_uex().unwrap();
    let r = b.shop_item_search(req("hornet pistol", None)).unwrap();
    assert_eq!(r.state, ShopDataState::Ready);
    let best = r.item.as_ref().unwrap();
    assert_eq!(best.name, "Hornet Pistol");
    assert_eq!(best.category, ShopCategory::FpsWeapons);
    assert!(best.record.is_some());
    let shops: Vec<&str> = r.offers.iter().map(|o| o.shop.as_str()).collect();
    assert_eq!(shops.len(), 3);
    assert!(
        r.offers
            .windows(2)
            .all(|w| w[0].price_buy <= w[1].price_buy),
        "{shops:?}"
    );
    assert_eq!(best.min_buy, r.offers[0].price_buy);
    // Dumper's pays for ship guns: `bought_at` and `max_sell`.
    let r = b.shop_item_search(req("ember repeater s1", None)).unwrap();
    let it = r.item.unwrap();
    assert!(it.bought_at >= 1 && it.max_sell.is_some());
    assert!(
        r.offers
            .iter()
            .any(|o| o.terminal == 101 && o.price_sell.is_some())
    );
    // `key` keeps the picked item while the query lists others.
    let other = b.shop_item_search(req("repeater", None)).unwrap();
    assert!(other.items.len() > 1);
    let second = other.items[1].key.clone();
    let r = b.shop_item_search(req("repeater", Some(&second))).unwrap();
    assert_eq!(r.item.unwrap().key, second);
}

#[test]
fn read_game_data_on_the_mock_needs_setup_and_freshens_the_cache() {
    let b = MockBackend::default();
    let e = b
        .read_game_data(ReadGameDataRequest { target: live() })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NeedsDecision);
    set_up(&b);
    let s = b
        .read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
    assert_eq!(s.cache, CacheState::Fresh);
    assert_eq!(
        ipc("read_game_data", json!({ "req": { "target": live() } })).unwrap_err()["code"],
        "needs-decision"
    );
}

#[test]
fn uex_on_the_mock_needs_its_switch_and_never_returns_the_token() {
    let b = MockBackend::default();
    let e = b.fetch_uex().unwrap_err();
    assert_eq!(e.code, ErrorCode::NetworkOff);
    assert!(!b.obtain_status().unwrap().shops_ready);
    let (off, on, fetched) = uex_samples();
    assert_eq!(
        off,
        UexTokenStatus {
            set: false,
            store: None
        }
    );
    assert!(on.set);
    assert!(!json!(on).to_string().contains("sample-token"));
    assert!(fetched.shops_ready);
    // An empty token removes it; spaces inside are refused.
    assert!(
        !b.set_uex_token(UexTokenRequest {
            token: Some("  ".into())
        })
        .unwrap()
        .set
    );
    assert_eq!(
        b.set_uex_token(UexTokenRequest {
            token: Some("a b".into())
        })
        .unwrap_err()
        .code,
        ErrorCode::Invalid
    );
    // Over IPC: the request takes `token`, the status never has one.
    assert_eq!(
        ipc("set_uex_token", json!({ "req": { "token": "t-1" } })).unwrap(),
        json!({ "set": true, "store": "keyring" })
    );
    assert_eq!(
        ipc("fetch_uex", json!({})).unwrap_err()["code"],
        "network-off"
    );
}

#[test]
fn obtain_status_lists_the_uex_files_without_reading_them() {
    let dir = std::env::temp_dir().join(format!("starorg-uex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let st = super::real::obtain_status_in(&dir);
    assert!(!st.shops_ready && !st.prices_ready);
    assert_eq!(st.files.len(), 3);
    assert!(st.files.iter().all(|f| !f.present && f.modified.is_none()));
    // Terminals and item prices: the shops line can work, the sell line not yet.
    for f in ["uex-terminals.json", "uex-item-prices.json"] {
        std::fs::write(dir.join(f), "not json").unwrap();
    }
    let st = super::real::obtain_status_in(&dir);
    assert!(st.shops_ready && !st.prices_ready, "{st:?}");
    for f in super::real::UEX_FILES {
        std::fs::write(dir.join(f), "not json").unwrap();
    }
    let st = super::real::obtain_status_in(&dir);
    assert!(st.shops_ready && st.prices_ready, "{st:?}");
    assert!(st.files.iter().all(|f| f.modified.is_some()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preview_shows_marker_colours_and_the_colour_test() {
    let b = MockBackend::default();
    let mut p = b.preset_profile(Preset::Recommended).unwrap();
    let get = |p: &Profile, key: &str| {
        b.build_preview(PreviewRequest {
            target: live(),
            profile: Some(p.clone()),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap()
        .into_iter()
        .find(|i| i.key == key)
    };
    // Recommended colours the [Owned] marker (owned_em 4, as in the core preset).
    let desc = get(&p, "mission_DescSYN_Recovery").unwrap();
    assert!(
        desc.result
            .contains("\\n- Sample Rifle <EM4>[Owned]</EM4>\\n- Sample Pistol\\n")
    );
    assert!(get(&p, "mG_ContractsMgr_Select").is_none());
    p.mission.owned_em = 0;
    let desc = get(&p, "mission_DescSYN_Recovery").unwrap();
    assert!(
        desc.result
            .contains("\\n- Sample Rifle [Owned]\\n- Sample Pistol\\n")
    );
    p.mission.owned_em = 4;
    p.mission.missing_marker = true;
    p.mission.missing_em = 2;
    p.colour_test = true;
    let desc = get(&p, "mission_DescSYN_Recovery").unwrap();
    assert!(
        desc.result
            .contains("- Sample Rifle <EM4>[Owned]</EM4>\\n- Sample Pistol <EM2>[Missing]</EM2>"),
        "{}",
        desc.result
    );
    let t = get(&p, "mG_ContractsMgr_Select").unwrap();
    assert!(t.result.ends_with("<EM5>EM5</EM5>"));
}

#[test]
fn hotfix_says_it_shares_lives_blueprints() {
    let b = MockBackend::default();
    set_up(&b);
    let v = b.list_characters(hotfix()).unwrap();
    assert_eq!(v.shared_with.as_deref(), Some("LIVE"));
    assert_eq!(b.list_characters(live()).unwrap().shared_with, None);
    assert_eq!(shared_with("PTU"), None);
    assert_eq!(shared_with("HOTFIX").as_deref(), Some("LIVE"));
}

#[test]
fn preview_title_shows_bp_owned_when_it_is_on() {
    let b = MockBackend::default();
    let mut p = b.preset_profile(Preset::Recommended).unwrap();
    let title = |p: &Profile| {
        b.build_preview(PreviewRequest {
            target: live(),
            profile: Some(p.clone()),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap()
        .into_iter()
        .find(|i| i.key == "mission_TitleSYN_Recovery")
        .unwrap()
        .result
    };
    p.mission.title_blueprint = true;
    p.mission.title_owned = false;
    assert!(title(&p).contains("[BP]"));
    p.mission.title_owned = true;
    let t = title(&p);
    assert!(t.contains("[BP Owned]") && !t.contains("[BP]"), "{t}");
}

/// The preview's per-faction title tag and its MISSION DETAILS name the same two factions,
/// guild first, and the affinity line sits under the company that is paid it.
#[test]
fn preview_rep_title_and_details_agree() {
    let b = MockBackend::default();
    let mut p = b.preset_profile(Preset::Recommended).unwrap();
    let item = |p: &Profile, key: &str| {
        b.build_preview(PreviewRequest {
            target: live(),
            profile: Some(p.clone()),
            preset: None,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap()
        .into_iter()
        .find(|i| i.key == key)
        .unwrap()
        .result
    };
    p.mission.title_reputation = true;
    p.mission.title_rep_factions = true;
    p.mission.rep_affinity = true;
    assert!(item(&p, "mission_TitleSYN_Recovery").contains("[100 / 150 Rep]"));
    let d = item(&p, "mission_DescSYN_Recovery");
    assert!(
        d.contains(
            "Reputation (Sample Guild):</EM4> 100\\n<EM4>Reputation (Sample Company):</EM4> 150\\n\
             <EM4>Affinity (Sample Company):</EM4> 50"
        ),
        "{d}"
    );
    p.mission.title_rep_factions = false;
    p.mission.rep_affinity = false;
    assert!(item(&p, "mission_TitleSYN_Recovery").contains("[150 Rep]"));
    assert!(!item(&p, "mission_DescSYN_Recovery").contains("Affinity"));
}

#[test]
fn starorg_pull_and_push_need_a_connection_and_respect_q22() {
    let b = MockBackend::default();
    let pull = || {
        b.starorg_pull(StarOrgPullRequest {
            channel: "LIVE".into(),
            character: "1000000000002".into(),
        })
    };
    assert_eq!(pull().unwrap_err().code, ErrorCode::NetworkOff);
    let mut s = b.get_settings().unwrap();
    s.network.starorg = true;
    b.save_settings(s).unwrap();
    assert_eq!(pull().unwrap_err().code, ErrorCode::NeedsDecision);
    b.starorg_login("LIVE".into()).unwrap();
    // Each kind needs its "What to sync" switch.
    assert_eq!(pull().unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(
        b.starorg_push("LIVE".into()).unwrap_err().code,
        ErrorCode::Invalid
    );
    let mut s = b.get_settings().unwrap();
    s.starorg.pull_blueprints = true;
    s.starorg.push_blueprints = true;
    b.save_settings(s).unwrap();
    assert!(b.starorg_status("LIVE".into()).unwrap().connected);
    // Pull writes into the one chosen character (union, never delete).
    let r = pull().unwrap();
    assert_eq!(r.direction, SyncDirection::Pull);
    assert_eq!(r.added.len(), 2);
    assert_eq!(r.already, 1);
    let alt = b
        .owned_blueprints(CharacterRequest {
            target: live(),
            character: "1000000000002".into(),
        })
        .unwrap();
    assert_eq!(alt.len(), 6);
    let main = b
        .owned_blueprints(CharacterRequest {
            target: live(),
            character: "1000000000001".into(),
        })
        .unwrap();
    assert_eq!(main.len(), 6, "pull never spreads across alts");
    // Push sends the union of ticked characters: Pilot_A 6 + Alt_B now 6, 1 shared = 11.
    assert_eq!(b.starorg_push("LIVE".into()).unwrap().sent, 11);
    b.set_sync_characters(SyncCharactersRequest {
        channel: "LIVE".into(),
        ticked: vec!["1000000000001".into()],
    })
    .unwrap();
    assert_eq!(b.starorg_push("LIVE".into()).unwrap().sent, 6);
}

#[test]
fn starorg_environment_switch_signs_out_and_sync_follows_the_switches() {
    let b = MockBackend::default();
    let mut s = b.get_settings().unwrap();
    assert_eq!(s.starorg, StarOrgSettings::default());
    assert!(s.starorg.import_game_log && !s.starorg.push_blueprints);
    s.network.starorg = true;
    let s = b.save_settings(s).unwrap();
    let st = b.starorg_login("LIVE".into()).unwrap();
    assert_eq!(st.host, "starorg.tools");
    assert_eq!(st.guilds.len(), 2);
    assert_eq!(st.token_store, Some(TokenStoreKind::Keyring));
    // Nothing on: "Sync now" refuses, the hangar too.
    assert_eq!(
        b.starorg_sync("LIVE".into()).unwrap_err().code,
        ErrorCode::Invalid
    );
    let hangar = FleetImportRequest {
        target: live(),
        source: FleetSource::StarOrg,
        dry_run: true,
        merge: true,
        prune: false,
    };
    assert_eq!(
        b.fleet_import(hangar.clone()).unwrap_err().code,
        ErrorCode::Invalid
    );
    let mut on = s.clone();
    on.starorg.pull_fleet = true;
    on.starorg.push_blueprints = true;
    b.save_settings(on.clone()).unwrap();
    assert!(b.fleet_import(hangar).unwrap().total > 0);
    let run = b.starorg_sync("LIVE".into()).unwrap();
    assert_eq!(run.reports.len(), 1);
    assert_eq!(run.reports[0].direction, SyncDirection::Push);
    assert!(run.fleet.is_some() && run.skipped.is_empty());
    // Another org.
    let st = b
        .set_starorg_guild(StarOrgGuildRequest {
            channel: "LIVE".into(),
            guild: "100000000000000002".into(),
        })
        .unwrap();
    assert_eq!(st.guild.as_deref(), Some("Other Test Org"));
    assert!(
        b.set_starorg_guild(StarOrgGuildRequest {
            channel: "LIVE".into(),
            guild: "nope".into(),
        })
        .is_err()
    );
    // Dev: signed out, other host.
    on.starorg.environment = StarOrgEnv::Dev;
    b.save_settings(on).unwrap();
    let st = b.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none());
    assert_eq!(st.host, "dev.starorg.tools");
    assert_eq!(st.environment, StarOrgEnv::Dev);
}

#[test]
fn diagnostics_are_redacted() {
    let b = MockBackend::default();
    let d = b.export_diagnostics().unwrap();
    assert!(d.redacted > 0);
    for leak in ["/home/pilot", "1000000000001", "Pilot_A", "pilot_a_discord"] {
        assert!(!d.text.contains(leak), "diagnostics leak {leak}");
    }
    assert!(d.text.contains("<geid>"));
}

#[test]
fn apply_records_the_applied_build_and_last_apply() {
    let b = MockBackend::default();
    set_up(&b);
    assert!(b.channel_status(live()).unwrap().last_apply.is_none());
    b.apply(
        ApplyRequest {
            target: live(),
            dry_run: false,
            auto: None,
        },
        &noop,
    )
    .unwrap();
    let c = b.channel_status(live()).unwrap();
    assert_eq!(c.applied_build.as_ref(), Some(&c.build));
    let last = c.last_apply.unwrap();
    assert_eq!(last.result, ApplyResult::Applied);
    assert!(last.changed > 0);
    let d = b
        .patch_detail(PatchRef {
            target: live(),
            id: "syn-moved-key".into(),
        })
        .unwrap();
    assert_eq!(d.patch.state, PatchState::TargetChanged);
    assert!(!d.examples.is_empty());
}

/// Apply when the game closes (spec apply-on-game-close): the overview follows the mock's
/// running flag (what the app watches), an automatic apply keeps the game-running guard, and
/// once the game is gone it is the usual apply plus "Applied automatically (game closed)".
#[test]
fn automatic_apply_waits_for_the_game_and_says_why_it_ran() {
    let b = MockBackend::default();
    set_up(&b);
    let running = |b: &MockBackend| {
        b.overview().unwrap().installs[0]
            .channels
            .iter()
            .find(|c| c.channel == "LIVE")
            .unwrap()
            .game_running
    };
    let auto = |b: &MockBackend| {
        b.apply(
            ApplyRequest {
                target: live(),
                dry_run: false,
                auto: Some(AutoApply::GameClosed),
            },
            &noop,
        )
        .unwrap()
    };
    b.set_game_running(&live(), true);
    assert!(running(&b));
    let r = auto(&b);
    assert_eq!(r.result, ApplyResult::Skipped, "never while the game runs");
    assert!(b.channel_status(live()).unwrap().last_apply.is_none());
    let log = b.activity(5).unwrap();
    assert!(
        log.iter().any(|e| e.job.is_none()
            && e.message
                .starts_with("LIVE: Automatic apply (game closed) skipped")),
        "{log:?}"
    );

    b.set_game_running(&live(), false);
    assert!(!running(&b));
    let r = auto(&b);
    assert_eq!(r.result, ApplyResult::Applied);
    let log = b.activity(5).unwrap();
    let line = log
        .iter()
        .find(|e| e.message == "LIVE: Applied automatically (game closed)")
        .unwrap_or_else(|| panic!("{log:?}"));
    assert_eq!(line.job, None, "not a second apply row in Backups");

    // A queued apply that does not run still leaves one Activity line (no job, nothing written).
    let before = b.channel_status(live()).unwrap();
    b.note_auto_apply(AutoApplyNote {
        target: live(),
        trigger: AutoApply::GameClosed,
        kind: AutoApplyNoteKind::NothingToApply,
    })
    .unwrap();
    let e = &b.activity(1).unwrap()[0];
    assert_eq!(
        e.message,
        "LIVE: Nothing to apply automatically (game closed): already up to date"
    );
    assert_eq!(e.job, None);
    assert_eq!(b.channel_status(live()).unwrap(), before, "nothing written");
    let v = ipc(
        "note_auto_apply",
        json!({ "req": { "target": live(), "trigger": "game-closed", "kind": "another-tool" } }),
    )
    .unwrap();
    assert!(v.is_null(), "over IPC too");
    assert!(
        b.note_auto_apply(AutoApplyNote {
            target: ChannelRef {
                install: live().install,
                channel: "NOPE".into()
            },
            trigger: AutoApply::GameClosed,
            kind: AutoApplyNoteKind::AnotherTool,
        })
        .is_err(),
        "an unknown channel is refused"
    );
}

#[test]
fn auto_apply_words_say_what_happened() {
    assert_eq!(
        AutoApply::AppStart.activity("PTU", ApplyResult::UpToDate, None),
        "PTU: Nothing to apply automatically (app started): already up to date"
    );
    assert_eq!(
        AutoApply::GameUpdated.activity("LIVE", ApplyResult::Failed, Some("disk full")),
        "LIVE: Automatic apply (game updated) failed: disk full; not tried again for these changes while the app runs"
    );
    // A skip is not an attempt: the app tries again at the next trigger, so no "not again".
    assert_eq!(
        AutoApply::GameClosed.activity(
            "LIVE",
            ApplyResult::Skipped,
            Some("the launcher is installing")
        ),
        "LIVE: Automatic apply (game closed) skipped: the launcher is installing"
    );
    assert_eq!(
        AutoApply::GameClosed.note("LIVE", AutoApplyNoteKind::NothingToApply),
        "LIVE: Nothing to apply automatically (game closed): already up to date"
    );
    assert!(
        AutoApply::AppStart
            .note("PTU", AutoApplyNoteKind::AnotherTool)
            .starts_with("PTU: Not applied automatically (app started): another tool's text file")
    );
    let s: Settings = serde_json::from_value({
        let mut v = serde_json::to_value(MockBackend::default().get_settings().unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("auto_apply");
        v
    })
    .unwrap();
    assert!(!s.auto_apply, "missing in older settings = off");
    let r: ApplyRequest =
        serde_json::from_value(json!({ "target": live(), "dry_run": false })).unwrap();
    assert_eq!(r.auto, None, "missing = a click");
}

#[test]
fn apply_skips_while_the_game_runs_and_says_why() {
    let b = MockBackend::default();
    set_up(&b);
    b.set_game_running(&live(), true);
    let r = b
        .apply(
            ApplyRequest {
                target: live(),
                dry_run: false,
                auto: None,
            },
            &noop,
        )
        .unwrap();
    assert_eq!(r.result, ApplyResult::Skipped);
    assert!(r.reason.as_deref().unwrap().contains("running"));
    assert!(b.channel_status(live()).unwrap().last_apply.is_none());
    let rm = b
        .remove_changes(RemoveRequest {
            target: live(),
            allow_foreign: true,
        })
        .unwrap();
    assert_eq!(rm.result, ApplyResult::Skipped);
}

#[test]
fn remove_asks_before_deleting_another_tools_file() {
    let b = MockBackend::default();
    let r = b
        .remove_changes(RemoveRequest {
            target: live(),
            allow_foreign: false,
        })
        .unwrap();
    assert_eq!(r.result, ApplyResult::NeedsDecision);
    assert!(r.reason.unwrap().contains("Smart Citizen"));
    assert!(b.channel_status(live()).unwrap().foreign_file);
    let r = b
        .remove_changes(RemoveRequest {
            target: live(),
            allow_foreign: true,
        })
        .unwrap();
    assert_eq!(r.result, ApplyResult::Removed);
    assert!(!b.channel_status(live()).unwrap().foreign_file);
}

#[test]
fn cancel_stops_an_apply_before_it_writes() {
    let b = std::sync::Arc::new(MockBackend::default());
    set_up(&b);
    let b2 = b.clone();
    let e = b
        .apply(
            ApplyRequest {
                target: live(),
                dry_run: false,
                auto: None,
            },
            &move |p: JobProgress| {
                if p.step == 2 && p.phase == JobPhase::Running {
                    b2.cancel_job(p.job).unwrap();
                }
            },
        )
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);
    assert!(b.channel_status(live()).unwrap().last_apply.is_none());
}

#[test]
fn user_patch_add_export_delete_import_round_trip() {
    let b = MockBackend::default();
    let p = b
        .add_user_patch(NewPatch {
            target: live(),
            title: "Fix sample label".into(),
            description: String::new(),
            key: "ui_SYN_Label_00007".into(),
            op: LocOp::Set,
            find: None,
            value: "Sign 7".into(),
        })
        .unwrap();
    assert_eq!(p.origin, PatchOrigin::User);
    assert_eq!(p.state, PatchState::Applies);
    let r = PatchRef {
        target: live(),
        id: p.id.clone(),
    };
    let x = b.export_user_patch(r.clone()).unwrap();
    assert!(x.text.contains("op = \"set\"") && x.file_name.ends_with(".patch.toml"));
    let left = b.delete_user_patch(r.clone()).unwrap();
    assert!(!left.iter().any(|v| v.id == p.id));
    let back = b.import_user_patch(live()).unwrap();
    assert_eq!(back.id, p.id);
    let builtin = PatchRef {
        target: live(),
        id: "syn-typo-cargo".into(),
    };
    assert_eq!(
        b.delete_user_patch(builtin).unwrap_err().code,
        ErrorCode::Invalid
    );
}

#[test]
fn fix_known_bugs_off_disables_every_built_in_patch() {
    let b = MockBackend::default();
    b.setup(SetupRequest {
        install: "inst-7f3a".into(),
        channels: vec![ChannelConsent {
            channel: "HOTFIX".into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Minimal,
        fix_known_bugs: false,
        component_tag_placement: TagPlacement::Prefix,
    })
    .unwrap();
    let p = b.get_profile(hotfix()).unwrap();
    let ids: Vec<String> = b
        .list_patches(hotfix())
        .unwrap()
        .into_iter()
        // An official copy that replaces a built-in keeps its id and switch.
        .filter(|p| p.origin == PatchOrigin::BuiltIn || p.replaces_builtin)
        .map(|p| p.id)
        .collect();
    assert_eq!(p.patches_disabled, ids);
}

#[test]
fn setup_writes_the_chosen_component_tag_placement() {
    let b = MockBackend::default();
    let req = |placement| SetupRequest {
        install: "inst-7f3a".into(),
        channels: vec![ChannelConsent {
            channel: "HOTFIX".into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Recommended,
        fix_known_bugs: true,
        component_tag_placement: placement,
    };
    // The review counts the same profile setup writes.
    assert_eq!(
        b.plan_setup(req(TagPlacement::Suffix))
            .unwrap()
            .channels
            .len(),
        1
    );
    b.setup(req(TagPlacement::Suffix)).unwrap();
    let p = b.get_profile(hotfix()).unwrap();
    assert_eq!(p.tags.components.placement, TagPlacement::Suffix);
    // Only the component tags move; the rest is the preset, which the profile still names
    // (the placement is not part of a preset).
    assert_eq!(p.tags.ship_weapons.placement, TagPlacement::Prefix);
    assert_eq!(p.preset, Some(Preset::Recommended));
    let mut back = p.clone();
    back.tags.components.placement = TagPlacement::Prefix;
    assert_eq!(back, super::schema::preset_profile(Preset::Recommended));

    // An older caller leaves the field out: prefix, the preset unchanged.
    let old: SetupRequest = serde_json::from_value(json!({
        "install": "inst-7f3a",
        "channels": [{ "channel": "LIVE", "consent": true, "switch_language": false }],
        "preset": "recommended",
        "fix_known_bugs": true,
    }))
    .unwrap();
    assert_eq!(old.component_tag_placement, TagPlacement::Prefix);
    b.setup(old).unwrap();
    let live_p = b.get_profile(live()).unwrap();
    assert_eq!(live_p, super::schema::preset_profile(Preset::Recommended));
}

#[test]
fn wizard_preview_follows_the_component_tag_placement() {
    let b = MockBackend::default();
    let name = |placement| {
        let v: PreviewRequest = serde_json::from_value(json!({
            "target": live(),
            "profile": null,
            "preset": "recommended",
            "component_tag_placement": placement,
        }))
        .unwrap();
        b.build_preview(v)
            .unwrap()
            .into_iter()
            .find(|i| i.key == "item_NameSYN_Cooler_S2")
            .unwrap()
            .result
    };
    let before = name("prefix");
    let after = name("suffix");
    assert!(before.starts_with('['), "{before}");
    assert!(
        after.starts_with("Sample Cooler") && after.ends_with(']'),
        "{after}"
    );
    // Left out: prefix.
    let old: PreviewRequest = serde_json::from_value(json!({
        "target": live(),
        "profile": null,
        "preset": "recommended",
    }))
    .unwrap();
    assert_eq!(old.component_tag_placement, TagPlacement::Prefix);
}

#[test]
fn schema_lines_name_only_known_categories() {
    let s = MockBackend::default().profile_schema().unwrap();
    for c in &s.categories {
        let prefix = serde_json::to_value(c.id)
            .unwrap()
            .as_str()
            .unwrap()
            .replace('-', "_");
        for l in &c.lines {
            assert!(l.key.starts_with(&format!("{prefix}.")), "{}", l.key);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Drift against the real core (M1/M2). Reads the core sources; runs once they are in the
// workspace (or point STARORG_CORE_SRC at a checkout's crates/starorg-core/src).
// ---------------------------------------------------------------------------------------

fn core_src(file: &str) -> Option<String> {
    let dir = std::env::var_os("STARORG_CORE_SRC")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/starorg-core/src")
        });
    std::fs::read_to_string(dir.join(file)).ok()
}

/// `pub <field>:` names inside `pub struct <name> {`.
fn rust_fields(src: &str, name: &str) -> Vec<String> {
    let at = src
        .find(&format!("pub struct {name} {{"))
        .unwrap_or_else(|| panic!("no struct {name}"));
    let body = &src[at..at + src[at..].find("\n}").unwrap()];
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("pub "))
        .filter_map(|l| l.split_once(':').map(|(f, _)| f.trim().to_string()))
        .filter(|f| !f.contains(' '))
        .collect()
}

fn json_keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

#[test]
fn contract_matches_core_names() {
    let (Some(validate), Some(profile), Some(patch), Some(apply)) = (
        core_src("validate.rs"),
        core_src("enhance/profile.rs"),
        core_src("patch.rs"),
        core_src("apply.rs"),
    ) else {
        eprintln!("core M1/M2 sources not in this checkout: drift check skipped");
        return;
    };
    // Override rules: M1 `Rule::name()`.
    let core_rules: Vec<String> = validate
        .lines()
        .filter(|l| l.trim_start().starts_with("Rule::") && l.contains("=> \""))
        .map(|l| l.split('"').nth(1).unwrap().to_string())
        .collect();
    assert_eq!(names(&OverrideRule::ALL), core_rules);
    // Profile fields: M2 `Profile`, `Tags`, `Mission`, `TagStyle` (+ ours: preset, patches).
    let b = MockBackend::default();
    let p = serde_json::to_value(b.preset_profile(Preset::Recommended).unwrap()).unwrap();
    let mut want = rust_fields(&profile, "Profile");
    want.extend([
        "preset".to_string(),
        "patches_disabled".to_string(),
        "patches_enabled".to_string(),
    ]);
    want.sort();
    assert_eq!(json_keys(&p), want, "Profile");
    let mut tags = rust_fields(&profile, "Tags");
    tags.sort();
    assert_eq!(json_keys(&p["tags"]), tags, "Tags");
    let mut mission = rust_fields(&profile, "Mission");
    mission.sort();
    assert_eq!(json_keys(&p["mission"]), mission, "Mission");
    let mut style = rust_fields(&profile, "TagStyle");
    style.sort();
    assert_eq!(json_keys(&p["tags"]["components"]), style, "TagStyle");
    // Patch states: every M1 EntryState is a PatchState.
    let at = patch.find("pub enum EntryState {").unwrap();
    let body = &patch[at..at + patch[at..].find('}').unwrap()];
    for v in body
        .lines()
        .map(str::trim)
        .filter(|l| l.ends_with(',') && !l.starts_with("//"))
    {
        let kebab: String = v
            .trim_end_matches(',')
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                if c.is_uppercase() && i > 0 {
                    vec!['-', c.to_ascii_lowercase()]
                } else {
                    vec![c.to_ascii_lowercase()]
                }
            })
            .collect();
        assert!(
            serde_json::from_value::<PatchState>(json!(kebab)).is_ok(),
            "PatchState lacks {kebab}"
        );
    }
    // Apply outcomes: M1 `Outcome` = our ApplyResult.
    let at = apply.find("pub enum Outcome {").unwrap();
    let body = &apply[at..at + apply[at..].find('}').unwrap()];
    let n = body.lines().filter(|l| l.trim().ends_with(',')).count();
    assert_eq!(n, 10, "M1 Outcome has {n} variants; ApplyResult has 10");
    // Report fields the UI needs are in M1's Report.
    for f in ["recovered", "owned", "reason", "warnings", "duration_ms"] {
        assert!(
            rust_fields(&apply, "Report").iter().any(|x| x == f),
            "Report.{f}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// Updates (docs/updates.md)
// ---------------------------------------------------------------------------------------

#[test]
fn update_check_over_ipc_needs_the_switch_and_takes_a_req() {
    // Fresh mock: switch off. The start-up check is a quiet no-op; "Check now" says why not.
    let quiet = ipc("check_for_updates", json!({ "req": { "force": false } })).unwrap();
    assert_eq!(quiet["enabled"], false);
    assert_eq!(quiet["check"]["state"], "not-checked");
    let e = ipc("check_for_updates", json!({ "req": { "force": true } })).unwrap_err();
    assert_eq!(e["code"], "network-off");
    assert_eq!(
        ipc("install_update", json!({})).unwrap_err()["code"],
        "network-off"
    );
    let st = ipc("update_status", json!({})).unwrap();
    assert_eq!(st["prefs"]["repo"], "voidput/starorg-codex");
    assert_eq!(
        ipc("skip_update", json!({ "version": "0.2.0" })).unwrap()["skipped_version"],
        "0.2.0"
    );
}

fn lab_ship(channel: &str, record: &str) -> LabRequest {
    LabRequest {
        channel: channel.into(),
        target: LabTarget::Ship {
            page: LabShipPage::TimeToKill,
            record: record.into(),
        },
    }
}

#[test]
fn open_lab_builds_the_address_in_rust() {
    assert_eq!(
        lab_ship("LIVE", "AEGS_Gladius").url().as_deref(),
        Some("https://lab.starorg.tools/ttk.html?channel=live&ship=AEGS_Gladius")
    );
    let open = |req: Value| ipc("open_lab", json!({ "req": req }));
    for ok in [
        json!({ "channel": "LIVE", "target": { "kind": "ship", "page": "missiles", "record": "AEGS_Gladius" } }),
        json!({ "channel": "PTU", "target": { "kind": "ship", "page": "fire-targets", "record": "AEGS_Gladius" } }),
        json!({ "channel": "LIVE", "target": { "kind": "ore", "ore": "gold_ore" } }),
        json!({ "channel": "LIVE", "target": { "kind": "place", "system": "Stanton", "record": "Mock1_Harbor" } }),
        json!({ "channel": "PTU", "target": { "kind": "system", "system": "Pyro" } }),
        json!({ "channel": "LIVE", "target": { "kind": "missile", "record": "MISL_S02_IR_TEST" } }),
        json!({ "channel": "PTU", "target": { "kind": "armor", "slot": "core", "record": "syn_core_01" } }),
        json!({ "channel": "LIVE", "target": { "kind": "fps-weapon", "slot": "sidearm", "record": "syn_pistol_01" } }),
    ] {
        assert_eq!(open(ok.clone()).unwrap(), Value::Null, "{ok}");
    }
    // Another channel, an odd id, an unknown page, an address of the webview's own.
    for bad in [
        json!({ "channel": "EPTU", "target": { "kind": "ore", "ore": "gold_ore" } }),
        json!({ "channel": "LIVE", "target": { "kind": "ore", "ore": "gold&x=1" } }),
        json!({ "channel": "LIVE", "target": { "kind": "ship", "page": "home", "record": "AEGS_Gladius" } }),
        json!({ "channel": "LIVE", "target": { "kind": "url", "url": "https://example.com" } }),
        json!({ "channel": "EPTU", "target": { "kind": "system", "system": "Pyro" } }),
        json!({ "channel": "LIVE", "target": { "kind": "place", "system": "Stanton", "record": "a&b=c" } }),
        // The Lab lists guided missiles only, and an item needs its slot.
        json!({ "channel": "LIVE", "target": { "kind": "missile", "record": "RCKT_S02_TEST" } }),
        json!({ "channel": "LIVE", "target": { "kind": "armor", "record": "syn_core_01" } }),
        json!({ "channel": "LIVE", "target": { "kind": "armor", "slot": "core", "record": "a\"b" } }),
        json!({ "channel": "EPTU", "target": { "kind": "fps-weapon", "slot": "primary", "record": "syn_rifle_01" } }),
        // Nothing else fits in: the title, the step or the player's name.
        json!({ "channel": "LIVE", "target": { "kind": "place", "system": "Stanton", "record": "Mock1_Harbor", "title": "x" } }),
    ] {
        assert!(open(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn patch_news_waits_for_the_game_data_and_compares_live_only() {
    let b = MockBackend::default();
    set_up(&b);
    assert_eq!(b.patch_news(live()).unwrap(), PatchNews::not_read());
    for t in [live(), hotfix()] {
        if b.read_game_data(ReadGameDataRequest { target: t }).is_err() {
            continue;
        }
    }
    let r = b.patch_news(live()).unwrap();
    assert_eq!(r.state, PatchNewsState::Ready);
    assert_eq!(r.build.as_deref(), Some("4.10.200.58746"));
    assert_eq!(r.from.as_deref(), Some("4.9.141.51240"));
    assert_eq!(r.rows[0].what, PatchWhat::Ship);
    let other = b.patch_news(hotfix()).unwrap();
    assert!(matches!(
        other.state,
        PatchNewsState::NoEarlier | PatchNewsState::NotRead
    ));
    assert!(other.rows.is_empty());
}

#[test]
fn palette_search_finds_each_kind_from_cached_data_only() {
    let b = MockBackend::default();
    let ask = |query: &str, target: Option<ChannelRef>| {
        b.palette_search(PaletteSearchRequest {
            target,
            query: query.into(),
            limit: 3,
        })
        .unwrap()
    };
    // Nothing set up: said, not an error, and no build data in the answer.
    let none = ask("a", None);
    assert_eq!(none.game_data, PaletteDataState::NotSetUp);
    assert!(none.groups.is_empty());
    set_up(&b);
    let hull = &b
        .fleet_view(FleetViewRequest {
            target: live(),
            read_game_data: true,
        })
        .unwrap()
        .catalog[0];
    let r = ask(hull.name.trim(), Some(live()));
    assert_eq!(r.game_data, PaletteDataState::Ready);
    let ships = &r.groups[0];
    assert_eq!(ships.kind, HitKind::Ship);
    assert_eq!(
        ships.hits[0].target,
        HitTarget::Ship {
            hull: hull.hull.clone()
        }
    );
    for q in ["mission", "laser", "a", "e r"] {
        let r = ask(q, Some(live()));
        assert!(r.groups.iter().all(|g| g.hits.len() <= 3), "{q}");
        assert!(
            r.groups.iter().all(|g| g.kind != HitKind::Record),
            "game records need Developer mode"
        );
    }
}

#[test]
fn open_link_takes_only_allowlisted_links() {
    assert_eq!(ExternalLink::Support.url(), "https://discord.gg/GCkYhbFYNq");
    assert_eq!(
        ExternalLink::Donate.url(),
        "https://buymeacoffee.com/zedwil"
    );
    // links.ts shows the same URLs (display only; Rust opens them).
    let ts = std::fs::read_to_string(app_src().join("../links.ts")).unwrap();
    assert_eq!(
        ExternalLink::Patreon.url(),
        "https://www.patreon.com/cw/StarOrgTools"
    );
    assert_eq!(ExternalLink::Uex.url(), "https://uexcorp.space");
    // The one non-web link: the Store app's fixed Downloads and updates page.
    assert_eq!(
        ExternalLink::StoreUpdates.url(),
        "ms-windows-store://downloadsandupdates"
    );
    // Activity says where it opened: the Store app is not a browser.
    assert_eq!(
        ExternalLink::StoreUpdates.opened_text(),
        "Opened the Microsoft Store app"
    );
    assert_eq!(
        ExternalLink::Support.opened_text(),
        "Opened the Support link in the browser"
    );
    for l in [
        ExternalLink::Support,
        ExternalLink::Donate,
        ExternalLink::Patreon,
        ExternalLink::Uex,
        ExternalLink::StoreUpdates,
        ExternalLink::PluginBlocks,
        ExternalLink::RelayReleases,
    ] {
        assert!(
            l.url().starts_with("https://") || l == ExternalLink::StoreUpdates,
            "{l:?}"
        );
        assert!(
            ts.contains(&format!("url: '{}'", l.url())),
            "{l:?} not in links.ts"
        );
    }
    assert_eq!(
        ipc("open_link", json!({ "link": "support" })).unwrap(),
        Value::Null
    );
    assert_eq!(
        ipc("open_link", json!({ "link": "donate" })).unwrap(),
        Value::Null
    );
    assert_eq!(
        ipc("open_link", json!({ "link": "patreon" })).unwrap(),
        Value::Null
    );
    assert_eq!(
        ipc("open_link", json!({ "link": "uex" })).unwrap(),
        Value::Null
    );
    assert_eq!(
        ipc("open_link", json!({ "link": "store-updates" })).unwrap(),
        Value::Null
    );
    // The designs repository: nothing opens while its address is empty, and the window has the
    // same (empty) address, so it offers no link.
    assert_eq!(ExternalLink::Designs.url(), DESIGNS_REPO_URL);
    assert!(DESIGNS_REPO_URL.is_empty() || DESIGNS_REPO_URL.starts_with("https://github.com/"));
    assert!(ts.contains(&format!("DESIGNS_REPO_URL: string = '{DESIGNS_REPO_URL}'")));
    assert_eq!(
        ipc("open_link", json!({ "link": "designs" })).is_ok(),
        !DESIGNS_REPO_URL.is_empty()
    );
    // Never a URL, never an unknown name.
    for bad in [
        json!({ "link": "https://example.com" }),
        json!({ "link": "discord" }),
        json!({ "url": "https://example.com" }),
        json!({}),
    ] {
        assert!(ipc("open_link", bad.clone()).is_err(), "{bad}");
    }
    let b = MockBackend::default();
    b.open_link(ExternalLink::Donate).unwrap();
    let log = b.activity(1).unwrap();
    assert!(
        log[0].message.contains("buymeacoffee.com/zedwil"),
        "{log:?}"
    );
}

#[test]
fn mock_update_flow_finds_skips_and_refuses_to_install() {
    let (_, available, failed) = update_samples();
    let UpdateCheck::Available { release } = &available.check else {
        panic!("{:?}", available.check)
    };
    // Stable only by default: the beta and the draft are not offered.
    assert_eq!(release.version, "0.2.0");
    assert_eq!(available.current_version, crate::update::mock::MOCK_VERSION);
    assert!(
        release
            .notes
            .iter()
            .all(|n| !n.text.contains('<') && !n.text.contains("onerror")),
        "{:?}",
        release.notes
    );
    let UpdateCheck::Failed { problem, message } = &failed.check else {
        panic!("{:?}", failed.check)
    };
    assert_eq!(*problem, UpdateProblem::NotVisible);
    assert!(message.contains("private"));

    let b = MockBackend::default();
    let mut s = b.get_settings().unwrap();
    s.network.check_updates = true;
    b.save_settings(s).unwrap();
    b.set_update_prefs(UpdatePrefs {
        repo: crate::update::DEFAULT_REPO.into(),
        include_prereleases: true,
    })
    .unwrap();
    let pre = b
        .check_for_updates(UpdateCheckRequest { force: false })
        .unwrap();
    let UpdateCheck::Available { release } = &pre.check else {
        panic!()
    };
    assert_eq!(release.version, "0.2.1-beta.1");
    b.open_release_page().unwrap();
    assert_eq!(b.install_update().unwrap_err().code, ErrorCode::Internal);
    let skipped = b.skip_update(release.version.clone()).unwrap();
    assert_eq!(skipped.skipped_version.as_deref(), Some("0.2.1-beta.1"));
}

#[test]
fn blueprint_finder_merges_channels_with_their_own_owners() {
    let b = MockBackend::default();
    let req = |channels: &[&str]| BlueprintFinderRequest {
        install: live().install,
        channels: channels.iter().map(|c| c.to_string()).collect(),
    };
    let all = b.blueprint_finder(req(&[])).unwrap();
    let chans: Vec<(&str, Option<u32>)> = all
        .channels
        .iter()
        .map(|c| (c.channel.as_str(), c.catalog))
        .collect();
    assert_eq!(
        chans,
        vec![("LIVE", Some(39)), ("HOTFIX", None), ("PTU", Some(39))]
    );
    assert_eq!(
        all.characters.len(),
        4,
        "three characters and the unattributed set"
    );
    let row = |f: &BlueprintFinder, n: &str| f.rows.iter().find(|r| r.name == n).cloned().unwrap();
    let rifle = row(&all, "Synthetic Rifle Mk1");
    let mut owners: Vec<(String, String)> = rifle
        .owners
        .iter()
        .map(|o| (o.channel.clone(), o.character.clone()))
        .collect();
    owners.sort();
    assert_eq!(owners.len(), 4, "LIVE x2, HOTFIX, PTU: {owners:?}");
    assert_eq!(rifle.channels, vec!["LIVE", "PTU"]);
    assert_eq!(row(&all, "PTU Prototype Shield").channels, vec!["PTU"]);
    assert_eq!(row(&all, "Sample Crate").channels, vec!["LIVE"]);
    // A log name two blueprints have: an ambiguous name row; both are "maybe owned".
    let visor: Vec<&BlueprintRow> = all
        .rows
        .iter()
        .filter(|r| r.name == "Sample Visor")
        .collect();
    assert_eq!(visor.len(), 3);
    let name_row = visor.iter().find(|r| r.record.is_none()).unwrap();
    assert_eq!(
        (name_row.candidates.len(), name_row.owners[0].ambiguous),
        (2, true)
    );
    assert_eq!(name_row.kind, BlueprintKind::Armor);
    assert!(
        visor
            .iter()
            .filter(|r| r.record.is_some())
            .all(|r| r.owners.is_empty() && r.maybe.len() == 1)
    );
    // Earn it: rows point into one mission table, each entry with its channels; a sure
    // pool of several is not "guaranteed" for one blueprint; a name row's missions are not
    // known.
    assert_eq!(all.missions.len(), 5);
    let mk2 = row(&all, "Synthetic Rifle Mk2");
    let titles: Vec<Option<&str>> = mk2
        .earn
        .iter()
        .map(|e| all.missions[e.mission as usize].title.as_deref())
        .collect();
    assert_eq!(
        titles,
        vec![
            Some("Eliminate the Sample Warlord"),
            Some("Recover the Cargo near [Location]")
        ]
    );
    assert_eq!(
        (mk2.earn[0].odds.as_str(), mk2.earn[0].award),
        ("Guaranteed", BlueprintAward::GuaranteedPool)
    );
    assert_eq!(
        (mk2.earn[1].odds.as_str(), mk2.earn[1].award),
        ("30%", BlueprintAward::Chance)
    );
    assert_eq!(mk2.earn[0].channels, vec!["LIVE", "PTU"]);
    // Every faction the mission changes, guild first, the rival's loss last.
    let bounty = &all.missions[mk2.earn[0].mission as usize];
    assert_eq!(
        bounty.reputation,
        vec!["Guild Synthetic Mercenary", "Synthetic Security Bureau"]
    );
    let changes: Vec<(&str, &str, bool)> = bounty
        .rep_changes
        .iter()
        .map(|r| (r.name.as_str(), r.amount.as_str(), r.affinity))
        .collect();
    assert_eq!(
        changes,
        vec![
            ("Guild Synthetic Mercenary", "+300", false),
            ("Synthetic Security Bureau", "+250", false),
            ("Synthetic Security Bureau", "+50", true),
            ("Synthetic Rival", "−900", false),
        ]
    );
    // LIVE's missions do not award the Mk1; PTU's trial does (a pool of one).
    let mk1 = row(&all, "Synthetic Rifle Mk1");
    assert_eq!(mk1.earn_read, vec!["LIVE", "PTU"]);
    assert_eq!(
        (
            mk1.earn.len(),
            mk1.earn[0].award,
            mk1.earn[0].channels.clone()
        ),
        (1, BlueprintAward::Guaranteed, vec!["PTU".to_string()])
    );
    assert!(name_row.earn.is_empty() && name_row.earn_read.is_empty());
    assert!(row(&all, "Sample Crate").earn.is_empty());
    // The unattributed set shows as its own owner.
    assert_eq!(all.characters.last().unwrap().id, "unattributed");
    assert_eq!(
        row(&all, "Test Scattergun S1").owners[0].character,
        "unattributed"
    );
    // One channel: only its owners.
    let live_only = b.blueprint_finder(req(&["live"])).unwrap();
    assert_eq!(live_only.channels.len(), 1);
    assert!(
        live_only
            .rows
            .iter()
            .flat_map(|r| &r.owners)
            .all(|o| o.channel == "LIVE")
    );
    assert!(
        live_only
            .rows
            .iter()
            .all(|r| r.name != "PTU Prototype Shield")
    );
    // An import lands in the finder for that channel and character only.
    b.import_smart_citizen(ImportRequest {
        target: live(),
        character: "1000000000003".into(),
        dry_run: false,
        reuse_last: false,
        replace: false,
    })
    .unwrap();
    let after = b.blueprint_finder(req(&["LIVE"])).unwrap();
    let legs = row(&after, "Sample Armor Legs");
    assert_eq!(legs.owners.len(), 1);
    assert_eq!(
        (
            legs.owners[0].character.as_str(),
            legs.owners[0].sources[0].as_str()
        ),
        ("1000000000003", "import:smart-citizen")
    );
    assert_eq!(
        b.blueprint_finder(req(&["NOPE"])).unwrap_err().code,
        ErrorCode::NotFound
    );
}

/// "I own this" in the mock: marked once, kept by a re-scan with Replace, gone with a reset;
/// only a window of the PC may ask for it.
#[test]
fn a_blueprint_marked_by_hand_in_the_mock() {
    let b = MockBackend::default();
    let live = ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    };
    let ask = |blueprint: &str, owned| {
        b.set_blueprint_owned(SetBlueprintOwnedRequest {
            target: live.clone(),
            character: "1000000000001".into(),
            blueprint: blueprint.into(),
            owned,
        })
    };
    let owners = || {
        b.blueprint_finder(BlueprintFinderRequest {
            install: live.install.clone(),
            channels: vec!["LIVE".into()],
        })
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.name == "Test Sniper")
        .unwrap()
        .owners
    };
    let count = || b.list_characters(live.clone()).unwrap().characters[0].owned;
    let was = count();
    assert_eq!(ask("bp-nope", true).unwrap_err().code, ErrorCode::NotFound);
    let r = ask("BP_CRAFT_SYN_Test_Sniper", true).unwrap();
    assert!(r.changed && r.owned);
    assert!(!ask("BP_CRAFT_SYN_Test_Sniper", true).unwrap().changed);
    assert_eq!(count(), was + 1);
    b.rescan_logs(RescanRequest {
        target: live.clone(),
        dry_run: false,
        replace: true,
    })
    .unwrap();
    let o = owners();
    assert_eq!((o.len(), o[0].sources[0].as_str()), (1, "manual"));
    assert!(o[0].acquired.is_none() && o[0].marked.is_some());
    b.reset_character(ResetCharacterRequest {
        target: live.clone(),
        character: "1000000000001".into(),
        before: None,
        dry_run: false,
    })
    .unwrap();
    assert!(owners().is_empty());
    for l in ["telemetry-display", "telemetry-display-2"] {
        assert!(!crate::display::display_may_call(l, "set_blueprint_owned"));
    }
}

/// The mock's official sample patch has two options: switching one stores `<qid>#<option>`
/// (as the real backend does) and the list shows it; an unknown option is refused.
#[test]
fn a_patch_option_switches_in_the_mock() {
    let b = MockBackend::default();
    let live = ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    };
    let list = b.list_patches(live.clone()).unwrap();
    let p = list
        .iter()
        .find(|p| !p.options.is_empty())
        .expect("a sample patch with options")
        .clone();
    let mark = p.options.iter().find(|o| !o.default).unwrap().id.clone();
    let np = b
        .set_patch_enabled(PatchToggle {
            target: live.clone(),
            id: p.id.clone(),
            enabled: true,
            option: Some(mark.clone()),
        })
        .unwrap();
    assert!(np.options.iter().find(|o| o.id == mark).unwrap().enabled);
    let prof = b.get_profile(live.clone()).unwrap();
    assert!(prof.patches_enabled.contains(&format!("{}#{mark}", p.id)));
    let e = b
        .set_patch_enabled(PatchToggle {
            target: live,
            id: p.id,
            enabled: true,
            option: Some("nope".into()),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}
