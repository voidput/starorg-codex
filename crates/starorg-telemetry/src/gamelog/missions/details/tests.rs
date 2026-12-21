//! Details and rewards from game data (sc-telemetry `tests/test_codex.py`, the in-process
//! version). Invented contracts, pools, blueprints and names only.

use super::super::MissionsState;
use super::*;
use starorg_core::enhance::owned::{NoneOwned, OwnedList};
use starorg_core::model::{
    Blueprint, BlueprintPool, BlueprintPoolEntry, BlueprintReward, CrimeStat, ItemReward,
    ReputationReward, ReputationStanding,
};

fn wait(minutes: f64, variation: f64) -> Option<Wait> {
    Some(Wait { minutes, variation })
}

fn rep(faction: &str, amount: f64, on_success: bool) -> ReputationReward {
    ReputationReward {
        faction: Some(faction.into()),
        faction_name_key: None,
        amount,
        on_success,
        on_failure: !on_success,
        scope: None,
    }
}

fn contract(name: &str) -> Contract {
    Contract {
        debug_name: name.into(),
        id: "c1".into(),
        ..Contract::default()
    }
}

fn gd(contracts: Vec<Contract>) -> GameData {
    GameData {
        contracts,
        reputation_standings: vec![ReputationStanding {
            name: "ReputationStanding_Test_Rank2".into(),
            record_name: "ReputationStanding.ReputationStanding_Test_Rank2".into(),
            min_reputation: Some(800.0),
            ..ReputationStanding::default()
        }],
        ..GameData::default()
    }
}

#[test]
fn details_from_game_data() {
    let mut c = contract("Bounty_Test_01");
    c.cooldown = wait(45.0, 5.0);
    c.respawn = wait(5.0, 0.0);
    c.crime_stat = Some(CrimeStat { min: 0.0, max: 2.0 });
    c.min_standing = Some("ReputationStanding_Test_Rank2".into());
    c.reputation = vec![
        rep("factionreputation_test_small", 10.0, true),
        rep("x.FactionReputation_Test_Big", 400.0, true),
        rep("factionreputation_test_fail", -50.0, false),
    ];
    c.once_only = true;
    c.systems = vec!["Stanton".into(), String::new()];
    c.item_rewards = vec![
        ItemReward {
            item: "a".into(),
            name_key: None,
            amount: 1.0,
        },
        ItemReward {
            item: "b".into(),
            name_key: None,
            amount: 1.0,
        },
    ];
    let ix = MissionsIndex::build(&gd(vec![c]), None);
    // Game.log's casing differs from game data's.
    let d = ix.details_for("bounty_test_01").expect("details");
    assert_eq!(
        d.cooldown_min,
        Some(MinutesRange {
            min: 40.0,
            max: 50.0
        })
    );
    assert_eq!(d.respawn_min, Some(MinutesRange { min: 5.0, max: 5.0 }));
    assert_eq!(d.crime_stat, Some(CrimeStatRange { min: 0.0, max: 2.0 }));
    assert_eq!(
        d.min_standing,
        Some(StandingNeed {
            name: "ReputationStanding_Test_Rank2".into(),
            label: None,
            min_reputation: Some(800.0),
        })
    );
    let rep: Vec<(&str, f64)> = d
        .reputation
        .iter()
        .map(|r| (r.faction.as_str(), r.amount))
        .collect();
    // Record name order, not size: the order MISSION DETAILS uses.
    assert_eq!(
        rep,
        [
            ("factionreputation_test_small", 10.0),
            ("factionreputation_test_big", 400.0)
        ]
    );
    assert!(!d.reputation[0].label.is_empty());
    assert!(d.once_only);
    assert_eq!(d.systems, ["Stanton"]);
    assert_eq!(d.item_rewards, 2);
    assert_eq!(ix.counts(), (1, 0));
}

#[test]
fn reputation_rows_follow_the_mission_details_rule() {
    // Company before guild in the record, a second (scope) entry for the company, and a
    // rival's loss larger than any gain.
    let mut c = contract("Board_Test_01");
    c.reputation = vec![
        rep("factionreputation_rival_syn", -9000.0, true),
        rep("factionreputation_lawful_synco", 175.0, true),
        rep("factionreputation_guild_synthetic", 150.0, true),
        rep("factionreputation_lawful_synco", 400.0, true),
    ];
    let ix = MissionsIndex::build(&gd(vec![c]), None);
    let d = ix.details_for("Board_Test_01").expect("details");
    let rep: Vec<(&str, f64)> = d
        .reputation
        .iter()
        .map(|r| (r.faction.as_str(), r.amount))
        .collect();
    // One row per faction (its first gain), guild first, the loss last.
    assert_eq!(
        rep,
        [
            ("factionreputation_guild_synthetic", 150.0),
            ("factionreputation_lawful_synco", 175.0),
            ("factionreputation_rival_syn", -9000.0)
        ]
    );
    assert!(d.reputation.iter().all(|r| !r.affinity));
}

#[test]
fn reputation_rows_split_standing_and_affinity() {
    // The company's affinity entry listed before its standing; a second faction paid in the
    // affinity scope only.
    let scoped = |f: &str, a: f64, scope: &str| ReputationReward {
        scope: Some(scope.into()),
        ..rep(f, a, true)
    };
    let mut c = contract("Board_Test_01");
    c.reputation = vec![
        scoped(
            "factionreputation_lawful_synco",
            50.0,
            "reputationscope_affinity",
        ),
        scoped(
            "factionreputation_lawful_synco",
            400.0,
            "factionreputationscope",
        ),
        rep("factionreputation_guild_synthetic", 150.0, true),
        scoped(
            "factionreputation_lawful_synaff",
            25.0,
            "reputationscope_affinity",
        ),
    ];
    let ix = MissionsIndex::build(&gd(vec![c]), None);
    let d = ix.details_for("Board_Test_01").expect("details");
    let rep: Vec<(&str, f64, bool)> = d
        .reputation
        .iter()
        .map(|r| (r.faction.as_str(), r.amount, r.affinity))
        .collect();
    assert_eq!(
        rep,
        [
            ("factionreputation_guild_synthetic", 150.0, false),
            ("factionreputation_lawful_synaff", 25.0, true),
            ("factionreputation_lawful_synco", 400.0, false),
            ("factionreputation_lawful_synco", 50.0, true),
        ]
    );
}

#[test]
fn no_details_when_game_data_has_none_or_odd_values() {
    assert_eq!(
        MissionsIndex::build(&gd(vec![contract("Bounty_Test_01")]), None)
            .details_for("Bounty_Test_01"),
        None
    );
    let mut bad = contract("Bounty_Test_01");
    bad.cooldown = wait(-1.0, 0.0);
    bad.respawn = wait(f64::NAN, 0.0);
    bad.crime_stat = Some(CrimeStat {
        min: f64::NAN,
        max: 1.0,
    });
    bad.reputation = vec![rep("x", 0.0, true), rep("y", 5.0, false)];
    bad.systems = vec![String::new()];
    assert_eq!(
        MissionsIndex::build(&gd(vec![bad]), None).details_for("Bounty_Test_01"),
        None
    );
    let mut unknown = contract("Bounty_Test_01");
    unknown.min_standing = Some("Unknown_Rank".into());
    let d = MissionsIndex::build(&gd(vec![unknown]), None)
        .details_for("Bounty_Test_01")
        .unwrap();
    assert_eq!(
        d.min_standing,
        Some(StandingNeed {
            name: "Unknown_Rank".into(),
            label: None,
            min_reputation: None
        })
    );
    assert_eq!(MissionsIndex::default().details_for("anything"), None);
}

#[test]
fn two_generators_first_value_wins_and_fields_merge() {
    let mut a = contract("Bounty_Test_01");
    a.cooldown = wait(30.0, 0.0);
    let mut b = contract("BOUNTY_TEST_01");
    b.cooldown = wait(60.0, 0.0);
    b.once_only = true;
    let d = MissionsIndex::build(&gd(vec![a, b]), None)
        .details_for("Bounty_Test_01")
        .unwrap();
    assert_eq!(
        d,
        ContractDetails {
            cooldown_min: Some(MinutesRange {
                min: 30.0,
                max: 30.0
            }),
            once_only: true,
            ..ContractDetails::default()
        }
    );
}

fn bp(short: &str, id: &str, produces: &str) -> Blueprint {
    Blueprint {
        record_name: format!("CraftingBlueprintRecord.{short}"),
        id: id.into(),
        produces: Some(produces.into()),
        ..Blueprint::default()
    }
}

fn reward_data() -> GameData {
    let mut c = contract("Salvage_Test_Easy");
    c.blueprint_rewards = vec![BlueprintReward {
        pool: "Pool_Test_A".into(),
        chance: Some(0.5),
    }];
    let mut c2 = contract("salvage_test_easy");
    c2.blueprint_rewards = vec![
        BlueprintReward {
            pool: "pool_test_a".into(),
            chance: None,
        },
        BlueprintReward {
            pool: "Pool_Test_B".into(),
            chance: None,
        },
    ];
    let mut d = gd(vec![c, c2, contract("Plain_Test")]);
    d.blueprints = vec![
        bp("BP_Test_Rifle", "id-rifle", "Test_Rifle"),
        bp("BP_Test_Pistol", "id-pistol", "Test_Pistol"),
        bp("BP_Test_Armor", "id-armor", "Test_Armor"),
        bp("BP_Test_Armor_Alt", "id-armor-alt", "Test_Armor"),
    ];
    let pool = |name: &str, bps: &[&str]| BlueprintPool {
        name: name.into(),
        blueprints: bps
            .iter()
            .map(|b| BlueprintPoolEntry {
                blueprint: (*b).into(),
                weight: None,
            })
            .collect(),
    };
    d.blueprint_pools = vec![
        pool("Pool_Test_A", &["BP_Test_Rifle", "BP_Test_Pistol"]),
        pool(
            "Pool_Test_B",
            &["bp_test_rifle", "BP_Test_Armor", "BP_Missing"],
        ),
    ];
    d
}

#[test]
fn rewards_count_owned_and_list_missing_names() {
    let ix = MissionsIndex::build(&reward_data(), None);
    assert_eq!(ix.counts(), (0, 1));
    // Owned by id; by a name no other blueprint shares; a shared name is unsure.
    let mut owned = OwnedList::from_names(["Test Pistol", "Test Armor"]);
    owned.ids.insert("id-rifle".into());
    let r = ix.rewards_for("SALVAGE_TEST_EASY", &owned).unwrap();
    assert_eq!(
        r,
        ContractRewards {
            total: 3,
            owned: 2,
            unsure: 1,
            missing: vec![],
            owned_known: true,
        }
    );
    // Nothing known: every one is missing, and the UI is told the set is not known.
    let r = ix.rewards_for("Salvage_Test_Easy", &NoneOwned).unwrap();
    assert_eq!(r.owned, 0);
    assert_eq!(r.missing, ["Test Rifle", "Test Pistol", "Test Armor"]);
    assert!(!r.owned_known);
    assert_eq!(ix.rewards_for("Plain_Test", &NoneOwned), None);
    assert_eq!(ix.rewards_for("Unknown", &NoneOwned), None);
}

#[test]
fn annotate_adds_details_and_rewards_to_open_rows_it_knows() {
    let mut data = reward_data();
    data.contracts[0].cooldown = wait(15.0, 0.0);
    let ix = MissionsIndex::build(&data, None);
    let mut st = MissionsState::default();
    for (mid, contract) in [
        (
            "11111111-aaaa-4bbb-8ccc-000000000001",
            "Salvage_Test_Easy_2",
        ),
        ("22222222-aaaa-4bbb-8ccc-000000000002", "Other_Test_1"),
    ] {
        st.line(
            &format!(
                "[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [G], contract [{contract}], contractDefinitionId[x], objectiveId [y]"
            ),
            Some(1_767_261_600_000),
        );
    }
    let mut v = st.view();
    assert!(!v.game_data && v.active.iter().all(|a| !a.blueprint));
    ix.annotate(&mut v, &NoneOwned);
    assert!(v.game_data);
    let row = |c: &str| {
        v.active
            .iter()
            .find(|a| a.contract.as_deref() == Some(c))
            .unwrap()
    };
    let known = row("Salvage_Test_Easy");
    assert_eq!(
        known.details.as_ref().and_then(|d| d.cooldown_min),
        Some(MinutesRange {
            min: 15.0,
            max: 15.0
        })
    );
    assert_eq!(known.rewards.as_ref().map(|r| r.total), Some(3));
    assert!(known.blueprint);
    let other = row("Other_Test");
    assert!(other.details.is_none() && other.rewards.is_none() && !other.blueprint);
    // Rows get a copy: the index is not changed through them.
    assert_eq!(
        ix.details_for("Salvage_Test_Easy").unwrap().cooldown_min,
        Some(MinutesRange {
            min: 15.0,
            max: 15.0
        })
    );
}

#[test]
fn display_names_come_from_the_stock_strings() {
    let mut data = reward_data();
    data.blueprints[0].produces_name_key = Some("@item_test_rifle".into());
    data.reputation_standings[0].display_name_key = Some("@rep_test_rank2".into());
    data.contracts[0].min_standing = Some("ReputationStanding_Test_Rank2".into());
    let stock = StockIni::parse(
        b"item_test_rifle=Fancy Test Rifle\nrep_test_rank2=Test Rank Two\n".to_vec(),
    );
    let ix = MissionsIndex::build(&data, Some(&stock));
    let r = ix.rewards_for("Salvage_Test_Easy", &NoneOwned).unwrap();
    assert_eq!(r.missing[0], "Fancy Test Rifle");
    let d = ix.details_for("Salvage_Test_Easy").unwrap();
    assert_eq!(
        d.min_standing.and_then(|s| s.label).as_deref(),
        Some("Test Rank Two")
    );
}

#[test]
fn history_titles_come_from_game_data() {
    let mut a = contract("Bounty_Test_01");
    a.title_key = Some("@t_bounty".into());
    let mut b = contract("Haul_Test_01");
    b.title_key = Some("@t_haul".into());
    let c = contract("No_Title_01");
    let stock = StockIni::parse(
        b"t_bounty=<EM4>Bounty</EM4> near ~mission(Location|Address)\r\nt_haul=Haul Cargo\r\n"
            .to_vec(),
    );
    let ix = MissionsIndex::build(&gd(vec![a, b, c]), Some(&stock));
    assert_eq!(
        ix.title_for("bounty_test_01").as_deref(),
        Some("Bounty near [Location]")
    );
    assert_eq!(ix.title_for("No_Title_01"), None);
    let run = |contract: Option<&str>, title: Option<&str>| super::super::MissionRun {
        key: "aaaaaaaaaaaa".into(),
        contract: contract.map(str::to_owned),
        title: title.map(str::to_owned),
        mission_type: None,
        accepted_ms: None,
        ended_ms: Some(1),
        dur_s: None,
        result: super::super::MissionResult::Complete,
        shared: false,
    };
    let mut rows = vec![
        run(Some("Haul_Test_01"), None),
        run(Some("Haul_Test_01"), Some("In memory")),
        run(Some("No_Title_01"), None),
        run(None, None),
    ];
    ix.fill_titles(&mut rows);
    let titles: Vec<Option<&str>> = rows.iter().map(|r| r.title.as_deref()).collect();
    assert_eq!(titles, [Some("Haul Cargo"), Some("In memory"), None, None]);
}
