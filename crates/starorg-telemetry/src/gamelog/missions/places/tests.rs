//! Invented places and texts, but for the star systems and the few real names whose own trouble
//! is tested (planets named like a company).

use super::*;
use crate::gamelog::missions::details::ContractDetails;
use crate::gamelog::missions::{MissionsState, tracked};
use serde_json::json;

fn stock() -> StockIni {
    StockIni::parse(
        b"a=Buy a key here or elsewhere.\\nthen fetch it\n\
          b=a windfall for the crew\n\
          c=Something in bloom\n\
          t_bounty=Bounty: ~mission(TargetName|Last)\n\
          t_haul=Haul to ~mission(Location)\n"
            .to_vec(),
    )
}

fn index() -> PlaceIndex {
    let l = |name: &str, record: &str, kind: &str, system: Option<&str>| json!({"displayName": name, "recordName": format!("StarMapObject.{record}"), "type": kind, "system": system});
    let map = json!({"locations": [
        l("Mock Harbor", "Mock1_Harbor", "Manmade", Some("Stanton")),
        l("Mock Harbor Clinic", "Mock1_Clinic", "Manmade", Some("Stanton")),
        l("Mock\u{a0}Facility SM-1", "Mock_SM1", "Outpost", Some("Stanton")),
        l("Mock Facility SM-13", "Mock_SM13", "Outpost", Some("Stanton")),
        l("Tester's Rest", "Mock_Rest", "Outpost", Some("Pyro")),
        l("\"The Mock Pit\"", "Mock_Pit", "Outpost", Some("Pyro")),
        l("Mock Gateway", "Gate_S", "Manmade", Some("Stanton")),
        l("Mock Gateway", "Gate_P", "Manmade", Some("Pyro")),
        l("Mock Depot", "Depot_1", "Outpost", Some("Stanton")),
        l("Mock Depot", "Depot_2", "Outpost", Some("Stanton")),
        l("Mock Relay", "Relay", "Outpost", Some("Stanton")),
        l("Mock Relay", "Relay_Any", "Manmade", None),
        l("Salvage", "Salvage", "Manmade", None),
        l("Mock Post Nine", "Mock2 _PostNine", "Outpost", Some("Stanton")),
        l("Elsewhere", "Else", "Outpost", Some("Stanton")),
        l("Windfall", "Wind", "Outpost", Some("Pyro")),
        l("Fetch", "Fetch", "Outpost", Some("Pyro")),
        l("Trilo", "Short", "Outpost", Some("Pyro")),
        l("Hurston", "Stanton1", "Planet", Some("Stanton")),
        l("Magda", "Stanton1d", "Moon", Some("Stanton")),
        l("Bloom", "Pyro3", "Planet", Some("Pyro")),
        l("Mock I", "MockI", "Planet", Some("Pyro")),
        l("Mockworld", "Mock2", "Planet", Some("Stanton")),
        l("Stanton", "StantonStar", "Star", None),
        l("", "Nameless", "Outpost", Some("Stanton")),
        l("OM1", "TooShort", "NavPoint", Some("Stanton")),
    ]});
    let contract = |name: &str, title: &str| Contract {
        debug_name: name.into(),
        title_key: Some(format!("@{title}")),
        ..Contract::default()
    };
    PlaceIndex::build(
        &map,
        &stock(),
        &[
            contract("Mock_Bounty", "t_bounty"),
            contract("Mock_Haul", "t_haul"),
        ],
    )
    .unwrap()
}

fn records(text: &str, systems: &[&str]) -> Vec<String> {
    let systems: Vec<String> = systems.iter().map(|s| (*s).to_owned()).collect();
    index()
        .find(text, &systems)
        .into_iter()
        .map(|p| p.record)
        .collect()
}

#[test]
fn whole_words_any_case_and_the_longest_name() {
    let one = index().find("Go to MOCK HARBOR.", &[]);
    assert_eq!(
        one,
        [ContractPlace {
            name: "Mock Harbor".into(),
            record: "Mock1_Harbor".into(),
            system: "Stanton".into()
        }]
    );
    assert_eq!(
        records("Reach the Mock Harbor clinic", &[]),
        ["Mock1_Clinic"]
    );
    assert_eq!(
        records("Reach  Mock\u{a0}Facility SM-13", &[]),
        ["Mock_SM13"]
    );
    assert_eq!(records("Reach Mock Facility SM-1", &[]), ["Mock_SM1"]);
    assert_eq!(records("Meet at Tester\u{2019}s Rest!", &[]), ["Mock_Rest"]);
    assert_eq!(records("The Mock Pit's under attack", &[]), ["Mock_Pit"]);
    for none in [
        "Mock Harborside",
        "Mock Facility SM-134",
        "Mock Facility SM-1-B",
        "New-Mock Harbor",
        "HH_Mock Harbor_01",
        "Clear Liberated Stronghold Olivia",
        "",
    ] {
        assert_eq!(records(none, &[]), [""; 0], "{none}");
    }
}

#[test]
fn only_a_name_of_one_place_within_the_contracts_systems() {
    assert_eq!(records("Go to Mock Gateway", &[]), [""; 0]);
    assert_eq!(records("Go to Mock Gateway", &["Pyro"]), ["Gate_P"]);
    assert_eq!(records("Go to Mock Gateway", &["pyro", "Stanton"]), [""; 0]);
    assert_eq!(records("Go to Mock Depot", &["Stanton"]), [""; 0]);
    // The one place is in another system: the words and game data disagree.
    assert_eq!(records("Go to Mock Harbor", &["Pyro"]), [""; 0]);
    // A second entry without a system could be anywhere.
    assert_eq!(records("Go to Mock Relay", &["Stanton"]), [""; 0]);
}

#[test]
fn ordinary_short_and_generic_names_are_no_places() {
    for none in [
        "Buy one Elsewhere",
        "Deliver to Windfall",
        "Fetch the crate",
        "Trilo needs you",
        "Remaining Salvage",
        "Deliveries in Stanton",
        "Reach OM1",
        "Defend Mock Post Nine",
    ] {
        assert_eq!(records(none, &[]), [""; 0], "{none}");
    }
}

#[test]
fn careful_bodies_count_only_as_a_location() {
    assert_eq!(records("Search the wreck on Hurston.", &[]), ["Stanton1"]);
    assert_eq!(records("Investigate above Magda", &[]), ["Stanton1d"]);
    assert_eq!(records("Land on Bloom", &[]), ["Pyro3"]);
    assert_eq!(records("Scan Mockworld for them", &[]), ["Mock2"]);
    for none in [
        "Meet C. Hurston",
        "Work for Hurston",
        "On Hurston Dynamics property",
        "Based on Hurston's word",
        "Eliminate Magda Tester",
        "Flowers on bloom",
        "On Mock I need you",
    ] {
        assert_eq!(records(none, &[]), [""; 0], "{none}");
    }
}

#[test]
fn several_places_in_text_order_each_once() {
    let text = "Tester's Rest, Mock Harbor, Tester's Rest, Mock Facility SM-1, The Mock Pit";
    assert_eq!(
        records(text, &[]),
        ["Mock_Rest", "Mock1_Harbor", "Mock_SM1"]
    );
}

#[test]
fn a_name_the_text_cap_may_have_cut_is_not_trusted() {
    let end = " Mock Facility SM-1";
    let full = format!("{}{end}", "x".repeat(TEXT_MAX - end.len()));
    assert_eq!(records(&full, &[]), [""; 0]);
    assert_eq!(records(&full[1..], &[]), ["Mock_SM1"]);
}

fn row(
    title: &str,
    objective: Option<&str>,
    contract: Option<&str>,
    systems: &[&str],
) -> Option<ContractMap> {
    let mut v = MissionsState::default().view();
    let frame = json!({"details": {"title": title, "current_objective": {"text": objective}}});
    tracked::overlay(&mut v, Some(&frame));
    v.active[0].contract = contract.map(str::to_owned);
    v.active[0].details = (!systems.is_empty()).then(|| ContractDetails {
        systems: systems.iter().map(|s| (*s).to_owned()).collect(),
        ..ContractDetails::default()
    });
    index().annotate(&mut v);
    v.active[0].map.clone()
}

#[test]
fn the_step_first_then_the_title_then_the_one_system() {
    let place = |m: Option<ContractMap>| m.unwrap().places[0].record.clone();
    let both = row(
        "Trouble at Mock Harbor",
        Some("Go to Tester's Rest"),
        None,
        &[],
    );
    assert_eq!(place(both), "Mock_Rest");
    let title = row(
        "Trouble at Mock Harbor",
        Some("Go to the site"),
        None,
        &["Stanton"],
    )
    .unwrap();
    assert_eq!((title.places.len(), title.system.as_deref()), (1, None));
    let system = row("Trouble", Some("Clear Stronghold Olivia"), None, &["Pyro"]).unwrap();
    assert_eq!(
        (system.places.len(), system.system.as_deref()),
        (0, Some("Pyro"))
    );
    assert_eq!(row("Trouble", None, None, &["Pyro", "Stanton"]), None);
    assert_eq!(row("Trouble", None, None, &["No&such"]), None);
    assert_eq!(row("Trouble", None, None, &[]), None);
}

#[test]
fn a_title_that_names_a_person_is_not_read() {
    assert_eq!(
        row("Bounty: Mock Harbor", None, Some("MOCK_bounty"), &[]),
        None
    );
    assert!(row("Haul to Mock Harbor", None, Some("Mock_Haul"), &[]).is_some());
    // The step still is.
    assert!(
        row(
            "Bounty: X",
            Some("Go to Mock Harbor"),
            Some("Mock_Bounty"),
            &[]
        )
        .is_some()
    );
}

#[test]
fn no_index_without_places() {
    for doc in [
        json!({}),
        json!({"locations": []}),
        json!({"locations": [{"displayName": 3}]}),
    ] {
        assert!(PlaceIndex::build(&doc, &stock(), &[]).is_none(), "{doc}");
    }
}
