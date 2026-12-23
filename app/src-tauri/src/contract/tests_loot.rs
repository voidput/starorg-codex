//! Loot screen contract tests: samples for `loot_list` and `loot_detail`, the TS mirror's
//! unions, the mock's states, IPC, and the mock's data file for the TS mock
//! (`mock-loot.gen.json`).

use super::Backend;
use super::mock::MockBackend;
use super::mock_loot;
use super::tests::{app_src, ipc, names, ts_union};
use super::types::*;
use serde_json::{Value, json};

fn live() -> ChannelRef {
    ChannelRef {
        install: "inst-7f3a".into(),
        channel: "LIVE".into(),
    }
}

/// LIVE set up and its game data read (the mock's loot is `ready` then).
fn read_live(b: &MockBackend) {
    b.setup(SetupRequest {
        install: "inst-7f3a".into(),
        channels: vec![ChannelConsent {
            channel: "LIVE".into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Recommended,
        fix_known_bugs: true,
        component_tag_placement: TagPlacement::Prefix,
    })
    .unwrap();
    b.read_game_data(ReadGameDataRequest { target: live() })
        .unwrap();
}

fn list(b: &MockBackend, target: Option<ChannelRef>, view: LootView) -> LootList {
    b.loot_list(LootListRequest { target, view }).unwrap()
}

/// Ungrouped: one group, every row likeliest first.
fn detail(b: &MockBackend, view: LootView, id: &str) -> LootDetail {
    filtered(b, view, id, None)
}

fn filtered(b: &MockBackend, view: LootView, id: &str, filter: Option<&str>) -> LootDetail {
    ask(b, view, id, filter, Some(LootGroupBy::None), None)
}

fn ask(
    b: &MockBackend,
    view: LootView,
    id: &str,
    filter: Option<&str>,
    group_by: Option<LootGroupBy>,
    groups: Option<&[&str]>,
) -> LootDetail {
    b.loot_detail(LootDetailRequest {
        target: Some(live()),
        view,
        id: id.into(),
        filter: filter.map(str::to_string),
        group_by,
        groups: groups.map(|g| g.iter().map(|k| k.to_string()).collect()),
        sources: None,
    })
    .unwrap()
}

fn from_sources(b: &MockBackend, view: LootView, id: &str, sources: &[LootSource]) -> LootDetail {
    b.loot_detail(LootDetailRequest {
        target: Some(live()),
        view,
        id: id.into(),
        filter: None,
        group_by: Some(LootGroupBy::None),
        groups: None,
        sources: Some(sources.to_vec()),
    })
    .unwrap()
}

#[test]
fn loot_tokens_carried_by_named_foes_and_lying_loose() {
    let b = MockBackend::default();
    read_live(&b);
    let low = detail(&b, LootView::Items, "syn_access_token_low");
    let kinds: Vec<(LootDropKind, &str)> = rows(&low)
        .iter()
        .map(|r| (r.kind, r.group.as_str()))
        .collect();
    assert!(
        kinds.iter().any(|(k, _)| *k == LootDropKind::Loose),
        "{kinds:?}"
    );
    let carried: Vec<&LootDrop> = rows(&low)
        .into_iter()
        .filter(|r| r.kind == LootDropKind::Carried)
        .collect();
    // ZebraClub (base) and OrchidRing; the HighTier foe carries the high token only.
    assert_eq!(carried.len(), 2, "{kinds:?}");
    assert!(carried.iter().all(|r| (r.odds - 0.5).abs() < 1e-9));
    // The gang sits in the tree (two rows) or, alone, in the row's name.
    let at = |r: &&&LootDrop, gang: &str| r.group.contains(gang) || r.name.contains(gang);
    assert!(carried.iter().any(|r| at(&r, "Zebra Club Syndicate")));
    assert!(carried.iter().any(|r| at(&r, "Orchid Ring")));
    let high = detail(&b, LootView::Items, "syn_access_token_high");
    assert!(
        rows(&high)
            .iter()
            .any(|r| r.kind == LootDropKind::Carried && (r.odds - 1.0).abs() < 1e-9)
    );
    // The source switches split them.
    let npcs = from_sources(
        &b,
        LootView::Items,
        "syn_access_token_low",
        &[LootSource::Npcs],
    );
    assert_eq!(npcs.total, 2);
    let loose = from_sources(
        &b,
        LootView::Items,
        "syn_access_token_low",
        &[LootSource::Loose],
    );
    assert!(rows(&loose).iter().all(|r| r.kind == LootDropKind::Loose));
    assert_eq!(loose.total + npcs.total, low.total);
    // The token's summary counts its loose spots.
    let items = list(&b, Some(live()), LootView::Items);
    let row = items
        .rows
        .iter()
        .find(|r| r.id == "syn_access_token_low")
        .unwrap();
    assert_eq!(row.loose, loose.total);
    // The foe's row lists what it carries by its name.
    let foe = items_of_foe(&b);
    assert!(
        foe.iter().any(|r| r.kind == LootDropKind::Carried),
        "{foe:?}"
    );
}

fn is_gear_row(r: &LootSummary) -> bool {
    starorg_mcp::loot::is_gear(&r.id)
}

fn items_of_foe(b: &MockBackend) -> Vec<LootDrop> {
    let areas = list(b, Some(live()), LootView::Areas);
    let foe = areas
        .rows
        .iter()
        .find(|r| is_gear_row(r) && r.name.contains("Orchid Ring"))
        .unwrap_or_else(|| {
            panic!(
                "{:?}",
                areas
                    .rows
                    .iter()
                    .map(|r| (&r.path, &r.name))
                    .collect::<Vec<_>>()
            )
        });
    rows(&detail(b, LootView::Areas, &foe.id))
        .into_iter()
        .cloned()
        .collect()
}

fn rows(d: &LootDetail) -> Vec<&LootDrop> {
    d.rows().collect()
}

/// The loot keys of `samples.gen.json` (`samples()` in tests.rs adds them).
pub(super) fn loot_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let missing = list(&b, Some(live()), LootView::Areas);
    read_live(&b);
    let areas = list(&b, Some(live()), LootView::Areas);
    let items = list(&b, Some(live()), LootView::Items);
    // The view's default grouping and groups (areas by container, items by place).
    let area = ask(&b, LootView::Areas, &areas.rows[0].id, None, None, None);
    let item = ask(&b, LootView::Items, &items.rows[0].id, None, None, None);
    // An NPC's worn gear (by slot, with its links) and its body loot (linking back).
    let gear = ask(&b, LootView::Areas, ACE_GEAR, None, None, None);
    let body = ask(
        &b,
        LootView::Areas,
        "npc:LootTable_Actor_AcePilot",
        None,
        None,
        None,
    );
    vec![
        ("loot_list_missing", json!(missing)),
        ("loot_list", json!(areas)),
        ("loot_detail", json!(area)),
        ("loot_detail_item", json!(item)),
        ("loot_detail_gear", json!(gear)),
        ("loot_detail_body", json!(body)),
    ]
}

const ACE_GEAR: &str = "gear:PU_Human_Enemy_GroundCombat_NPC_GenericCriminal_AcePilot";

#[test]
fn loot_worn_gear_rows_by_faction_with_links() {
    use starorg_mcp::loot::{GEAR_KIND, is_gear};
    let b = MockBackend::default();
    read_live(&b);
    let areas = list(&b, Some(live()), LootView::Areas);
    assert_eq!(areas.gear, LootDataState::Ready);
    let gear: Vec<String> = areas
        .rows
        .iter()
        .filter(|r| is_gear(&r.id))
        .map(|r| {
            let mut p = r.path.clone();
            p.push(r.name.clone());
            p.join(" > ")
        })
        .collect();
    // By faction (two or more rows), a role level only inside a faction with several; the
    // two grunts are one row; the Nine Tails soldier alone names its faction; no test actor.
    assert_eq!(
        gear,
        [
            "NPCs (worn gear) > Elite enemy access token (Orchid Ring)",
            "NPCs (worn gear) > Grunt 02 (Nine Tails)",
            "NPCs (worn gear) > Civilians > Levski 01",
            "NPCs (worn gear) > Civilians > Levski 02",
            "NPCs (worn gear) > Criminals > Ace pilot",
            "NPCs (worn gear) > Criminals > Grunt 01",
            // Named carries sit under the gang their name says (from the string table).
            "NPCs (worn gear) > Zebra Club Syndicate > Elite enemy access token",
            "NPCs (worn gear) > Zebra Club Syndicate > Elite enemy access token high tier",
        ],
        "{gear:?}"
    );
    let d = ask(&b, LootView::Areas, ACE_GEAR, None, None, None);
    let labels: Vec<&str> = d.groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, ["Undersuit", "Helmet", "Torso", "Primary weapon"]);
    assert!(d.rows().all(|r| r.kind == LootDropKind::Worn));
    let npc = d.npc.as_ref().unwrap();
    assert_eq!(
        npc.body_loot.as_ref().unwrap().id,
        "npc:LootTable_Actor_AcePilot"
    );
    assert_eq!(npc.faction.as_deref(), Some("Criminals"));
    // The grunts: both classes, the gated ration with its note, the grunt table linking back.
    let grunt = areas
        .rows
        .iter()
        .find(|r| is_gear(&r.id) && r.name == "Grunt 01")
        .unwrap();
    let d = detail(&b, LootView::Areas, &grunt.id);
    assert_eq!(d.npc.as_ref().unwrap().classes.len(), 2);
    let ration = d.rows().find(|r| r.id == "syn_food_ration_chili").unwrap();
    assert_eq!(ration.note.as_deref(), Some("if AI/NpcClass/Heavy"));
    let body = detail(&b, LootView::Areas, "npc:V3LootTable_Actor_Grunt");
    // (The elite foes share the grunt table: their rows link there too.)
    let worn = body.npc.unwrap().worn_gear;
    assert!(worn.iter().any(|l| l.id == grunt.id), "{worn:?}");
    // By item: the helmet is worn by the grunts, under the worn-gear kind.
    let it = ask(
        &b,
        LootView::Items,
        "syn_armour_helmet_ash",
        None,
        None,
        None,
    );
    assert!(it.group(GEAR_KIND).is_some(), "{:?}", it.groups);
    // The jacket item-tags lacks: listed by its loadout name, no record.
    let items = list(&b, Some(live()), LootView::Items);
    let jacket = items
        .rows
        .iter()
        .find(|r| r.id == "syn_nt_jacket_01")
        .unwrap();
    assert_eq!(jacket.name, "Nine Tails Jacket");
    assert!(detail(&b, LootView::Items, &jacket.id).record.is_none());
}

#[test]
fn loot_on_the_mock_is_missing_until_the_game_data_is_read() {
    let b = MockBackend::default();
    assert_eq!(
        list(&b, Some(live()), LootView::Items).state,
        LootDataState::Missing
    );
    assert_eq!(
        detail(&b, LootView::Areas, "caves/loot_caves_unoccupied").state,
        LootDataState::Missing
    );
    read_live(&b);
    assert_eq!(
        list(&b, None, LootView::Areas).state,
        LootDataState::Missing
    );
    let areas = list(&b, Some(live()), LootView::Areas);
    assert_eq!(areas.state, LootDataState::Ready);
    assert_eq!(areas.build.as_deref(), Some(mock_loot::MOCK_LOOT_BUILD));
    // The test preset is not listed; generic loot is last, under Other.
    assert!(areas.rows.iter().all(|r| !r.id.starts_with("test_")));
    assert_eq!(areas.rows.last().unwrap().group, "Other");
    assert!(areas.rows.len() >= 10);
    let items = list(&b, Some(live()), LootView::Items);
    assert!(items.rows.len() >= 40, "{}", items.rows.len());
    // The placeholder-named piece reads from its class name.
    assert!(
        items.rows.iter().any(|r| r.name == "SYN Armour Legs Storm"),
        "{:?}",
        items.rows.iter().map(|r| &r.name).collect::<Vec<_>>()
    );
    // A catalogue item links to its record; its areas are likeliest first.
    let guns: Vec<&LootSummary> = items
        .rows
        .iter()
        .filter(|r| r.group == "FPS weapons")
        .collect();
    assert!(guns.len() >= 2);
    for gun in guns {
        let d = detail(&b, LootView::Items, &gun.id);
        assert!(d.record.as_ref().unwrap().guid.starts_with("54000000-"));
        assert!(rows(&d).windows(2).all(|w| w[0].odds >= w[1].odds));
        assert_eq!(d.total, gun.count);
        assert!((rows(&d)[0].odds - gun.best).abs() < 1e-12);
    }
    // A rack holds a gun (fixed) and the ration lies loose in caves.
    let racks = detail(&b, LootView::Areas, "lootgeneration_slotpreset_kareah");
    assert_eq!(
        rows(&racks)[0].kind,
        LootDropKind::Fixed,
        "{:?}",
        racks.groups
    );
    let ration = detail(&b, LootView::Items, "syn_food_ration_berry");
    assert!(ration.rows().any(|r| r.kind == LootDropKind::Loose));
    // Unknown ids answer an empty detail.
    let none = detail(&b, LootView::Areas, "nowhere");
    assert!(none.entry.is_none() && none.groups.is_empty());
}

#[test]
fn loot_npc_bodies_are_areas_and_item_sources() {
    use starorg_mcp::loot::{NPC_KIND, is_npc};
    let b = MockBackend::default();
    read_live(&b);
    let areas = list(&b, Some(live()), LootView::Areas);
    let npcs: Vec<String> = areas
        .rows
        .iter()
        .filter(|r| is_npc(&r.id))
        .map(|r| {
            let mut p = r.path.clone();
            p.push(r.name.clone());
            p.join(" > ")
        })
        .collect();
    // The template is no NPC; one-NPC groups sit right under the kind.
    assert_eq!(
        npcs,
        [
            "NPCs (body loot) > Ace pilot",
            "NPCs (body loot) > Mendo Ren",
            // An actor table no NPC uses still lists what it rolls.
            "NPCs (body loot) > Ground combat > Elite access token",
            "NPCs (body loot) > Ground combat > Grunt",
            "NPCs (body loot) > Ground combat > Soldier",
            "NPCs (body loot) > Ground combat > Soldier (with council scrip)",
        ]
    );
    // By slot: the council-scrip variant's unique item, by class, half the time.
    let d = ask(
        &b,
        LootView::Areas,
        "npc:V3LootTable_Actor_Soldier_CouncilScrip",
        None,
        None,
        None,
    );
    let labels: Vec<&str> = d.groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, ["Unique item", "Ammo", "Sidearm"], "{labels:?}");
    let unique = d.groups[0].rows.as_ref().unwrap();
    assert_eq!(unique.len(), 1);
    assert_eq!(unique[0].id, "syn_food_ration_mint");
    assert!((unique[0].odds - 0.5).abs() < 1e-12);
    // The pilot's always-filled slot reads without the archetype words.
    let d = ask(
        &b,
        LootView::Areas,
        "npc:LootTable_Actor_AcePilot",
        None,
        None,
        None,
    );
    assert_eq!(d.groups[0].label, "Rations");
    // By item: the NPCs are drop places of their own kind.
    let d = ask(
        &b,
        LootView::Items,
        "syn_food_ration_mint",
        None,
        None,
        None,
    );
    assert!(
        d.groups.iter().any(|g| g.label == NPC_KIND),
        "{:?}",
        d.groups
    );
}

#[test]
fn loot_rows_carry_tree_paths_and_details_filter() {
    let b = MockBackend::default();
    read_live(&b);
    let areas = list(&b, Some(live()), LootView::Areas);
    let at = |id: &str| areas.rows.iter().find(|r| r.id == id).unwrap();
    let path = |id: &str| {
        let r = at(id);
        let mut p = r.path.clone();
        p.push(r.name.clone());
        p.join(" > ")
    };
    assert_eq!(
        path("caves/loot_caves_occupied_sand_pyro"),
        "Caves > Occupied > Sand Pyro"
    );
    assert_eq!(path("caves/loot_caves_unoccupied"), "Caves > Unoccupied");
    assert_eq!(
        path("distributioncentre_multiconfig_cargowing"),
        "Distribution centres > Cargo wing > General"
    );
    assert_eq!(
        path("v3slotpreset_distributioncentres_highsecurity"),
        "Distribution centres > High security"
    );
    assert_eq!(
        path("lootgeneration_multislotpreset_kareah"),
        "Security Post Kareah > General (multi)"
    );
    // Alone in its place: a top-level row.
    assert_eq!(
        path("lootgeneration_slotpreset_ugfs"),
        "Underground facilities"
    );
    let items = list(&b, Some(live()), LootView::Items);
    assert!(items.rows.iter().all(|r| r.path.len() <= 2));
    assert!(items.rows.iter().any(|r| r.path.len() == 2));

    // The filter: every word, still likeliest first; `all` counts every drop.
    let id = "caves/loot_caves_occupied_rock";
    let full = detail(&b, LootView::Areas, id);
    let f = filtered(&b, LootView::Areas, id, Some("pathfinder"));
    let fr = rows(&f);
    assert!(!fr.is_empty() && fr.len() < rows(&full).len());
    assert!(fr.iter().all(|r| r.name.contains("Pathfinder")));
    assert_eq!((f.total, f.all), (fr.len(), full.total));
    assert!(fr.windows(2).all(|w| w[0].odds >= w[1].odds));
    let n = filtered(&b, LootView::Areas, id, Some("zzz"));
    assert!(n.entry.is_some() && n.groups.is_empty() && n.total == 0);
    // An area drop names where it sits in the tree.
    let gun = &items
        .rows
        .iter()
        .find(|r| r.group == "FPS weapons")
        .unwrap()
        .id;
    let d = detail(&b, LootView::Items, gun);
    assert!(
        d.rows()
            .any(|r| r.group.contains(starorg_mcp::loot::PATH_SEP)),
        "{:?}",
        d.groups
    );
}

#[test]
fn loot_details_answer_group_headers_and_the_rows_asked_for() {
    let b = MockBackend::default();
    read_live(&b);
    let id = "caves/loot_caves_occupied_rock";
    // Areas: by container by default, best odds first; headers cover every drop.
    let d = ask(&b, LootView::Areas, id, None, None, None);
    assert_eq!(d.group_by, LootGroupBy::Container);
    assert!(d.groups.len() >= 2, "{:?}", d.groups);
    assert!(d.groups.windows(2).all(|w| w[0].best >= w[1].best));
    assert_eq!(d.groups.iter().map(|g| g.count).sum::<usize>(), d.all);
    assert!(d.groups[0].rows.is_some());
    // Opening one group answers its rows only.
    let last = d.groups.last().unwrap();
    let one = ask(
        &b,
        LootView::Areas,
        id,
        None,
        None,
        Some(&[last.key.as_str()]),
    );
    assert!(one.groups[0].rows.is_none() || one.groups.len() == 1);
    let got = one.group(&last.key).unwrap().rows.as_ref().unwrap();
    assert_eq!(got.len(), last.count);
    assert!(got.iter().all(|r| r.container == last.label));
    // A filter narrows the headers and opens the matching groups.
    let f = ask(&b, LootView::Areas, id, Some("pathfinder"), None, None);
    assert!(f.groups.iter().all(|g| g.rows.is_some()));
    assert_eq!(f.groups.iter().map(|g| g.count).sum::<usize>(), f.total);
    // Items: by place (the top of the area's tree path) by default.
    let items = list(&b, Some(live()), LootView::Items);
    let gun = items
        .rows
        .iter()
        .find(|r| r.group == "FPS weapons")
        .unwrap();
    let d = ask(&b, LootView::Items, &gun.id, None, None, None);
    assert_eq!(d.group_by, LootGroupBy::Place);
    let areas = list(&b, Some(live()), LootView::Areas);
    let places: std::collections::HashSet<String> = areas
        .rows
        .iter()
        .map(|r| r.path.first().unwrap_or(&r.group).clone())
        .collect();
    assert!(
        d.groups.iter().all(|g| places.contains(&g.label)),
        "{:?}",
        d.groups
    );
}

/// The TS slot order (`GEAR_SLOTS` in loot.ts) is the Rust one (`SLOTS`), which orders a
/// worn-gear row's groups.
#[test]
fn gear_slots_match_loot_ts() {
    let ts = std::fs::read_to_string(app_src().join("../loot.ts")).unwrap();
    let start = ts.find("export const GEAR_SLOTS = [").unwrap();
    let list = &ts[start..];
    let list = &list[list.find('[').unwrap() + 1..list.find(']').unwrap()];
    let got: Vec<&str> = list
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(got, starorg_mcp::loot::GEAR_SLOTS);
}

#[test]
fn loot_unions_match_types_ts() {
    let ts = std::fs::read_to_string(app_src().join("types.ts")).unwrap();
    for (name, want) in [
        (
            "LootDataState",
            names(&[
                LootDataState::Ready,
                LootDataState::Missing,
                LootDataState::Outdated,
            ]),
        ),
        ("LootView", names(&[LootView::Areas, LootView::Items])),
        (
            "LootDropKind",
            names(&[
                LootDropKind::Loot,
                LootDropKind::Fixed,
                LootDropKind::Loose,
                LootDropKind::Worn,
                LootDropKind::Carried,
            ]),
        ),
        (
            "LootSource",
            names(&[LootSource::Containers, LootSource::Loose, LootSource::Npcs]),
        ),
        (
            "LootGroupBy",
            names(&[
                LootGroupBy::Container,
                LootGroupBy::Place,
                LootGroupBy::None,
            ]),
        ),
    ] {
        assert_eq!(ts_union(&ts, name), want, "{name}");
    }
}

#[test]
fn loot_commands_answer_over_ipc() {
    let r = ipc(
        "loot_list",
        json!({"req": {"target": {"install": "inst-7f3a", "channel": "LIVE"}, "view": "items"}}),
    )
    .unwrap();
    assert_eq!(r["state"], "missing");
    assert_eq!(r["view"], "items");
    let d = ipc(
        "loot_detail",
        json!({"req": {"target": null, "view": "areas", "id": "x"}}),
    )
    .unwrap();
    assert_eq!(d["state"], "missing");
    // With a filter too.
    let d = ipc(
        "loot_detail",
        json!({"req": {"target": null, "view": "areas", "id": "x", "filter": "gun"}}),
    )
    .unwrap();
    assert_eq!(d["all"], 0);
    // Grouping and the groups to open parse (a missing answer is the view's default, empty).
    let d = ipc(
        "loot_detail",
        json!({"req": {"target": null, "view": "items", "id": "x", "group_by": "none", "groups": ["all"]}}),
    )
    .unwrap();
    assert_eq!(d["group_by"], "place");
    assert_eq!(d["groups"], json!([]));
}

/// `mock-loot.gen.json`: every list and detail of the mock, read by the TS mock.
/// Regenerated with the samples (`UPDATE_CONTRACT_SAMPLES=1`).
#[test]
fn mock_loot_data_matches_the_committed_file() {
    let path = app_src().join("mock-loot.gen.json");
    let text = serde_json::to_string(&super::tests::sorted(mock_loot::gen_file())).unwrap() + "\n";
    if std::env::var_os("UPDATE_CONTRACT_SAMPLES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == text,
        "{} is out of date: run UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app",
        path.display()
    );
}

/// Samples of the Wikelo screen: before "Read game data", the list, and the Tiburon trade.
pub(super) fn wikelo_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let missing = b
        .wikelo_list(WikeloListRequest {
            target: Some(live()),
        })
        .unwrap();
    assert_eq!(missing.state, WikeloState::Missing);
    read_live(&b);
    let list = b
        .wikelo_list(WikeloListRequest {
            target: Some(live()),
        })
        .unwrap();
    assert_eq!(list.state, WikeloState::Ready);
    let tib = &list
        .trades
        .iter()
        .find(|t| t.title == "Tiburon? You want?")
        .unwrap()
        .id;
    let detail = b
        .wikelo_detail(WikeloDetailRequest {
            target: Some(live()),
            id: tib.clone(),
        })
        .unwrap();
    assert!(detail.trade.is_some());
    vec![
        ("wikelo_list_missing", json!(missing)),
        ("wikelo_list", json!(list)),
        ("wikelo_detail", json!(detail)),
    ]
}

/// Samples of the Blueprints page's Plan materials: before "Read game data", and every LIVE
/// mock blueprint plus a name row (no recipe) after it. The TS mock answers from these.
pub(super) fn plan_materials_samples() -> Vec<(&'static str, Value)> {
    let b = MockBackend::default();
    let ask = |b: &MockBackend, keys: Vec<String>| {
        b.blueprint_materials(BlueprintMaterialsRequest {
            target: Some(live()),
            keys,
        })
        .unwrap()
    };
    let missing = ask(&b, vec!["x".into()]);
    assert_eq!(missing.state, WikeloState::Missing);
    assert!(missing.blueprints.is_empty());
    read_live(&b);
    let mut keys: Vec<String> = super::mock_finder::catalog("LIVE")
        .unwrap()
        .iter()
        .map(|c| c.id.to_ascii_lowercase())
        .collect();
    keys.push("name:unknown blueprint".into());
    let all = ask(&b, keys.clone());
    assert_eq!(all.state, WikeloState::Ready);
    assert_eq!(all.blueprints.len(), keys.len());
    assert!(
        all.blueprints[..keys.len() - 1]
            .iter()
            .all(|c| c.need.is_some())
    );
    assert!(all.blueprints.last().unwrap().need.is_none());
    vec![
        ("blueprint_materials_missing", json!(missing)),
        ("blueprint_materials", json!(all)),
    ]
}
