//! Made-up members only.

use super::*;

fn member(name: &str) -> Member {
    Member {
        life: Some(Life::Down),
        life_age_s: Some(10),
        stale_s: Some(20),
        help: Some(Help {
            age_s: 5,
            left_s: 30,
            place: Some("Planted Place".into()),
            system: Some("Planted System".into()),
        }),
        squad: Some("alpha".into()),
        lead: true,
        ..Member::blank(name.into(), Row::Foot)
    }
}

fn team() -> Team {
    Team {
        link: TeamLink::Live,
        me: Some("Zed".into()),
        count: 2,
        members: vec![member("Ava"), Member::blank("Bo".into(), Row::Waiting)],
        fleet: vec![1, 0],
        target: Some(Target {
            id: "t1".into(),
            status: Some(TargetStatus::Hostile),
            by: Some("Ava".into()),
            age_s: 7,
        }),
        squads: vec![Squad {
            id: "alpha".into(),
            name: "Alpha Wing".into(),
            kind: SquadType::Flight,
            parent: None,
            depth: 0,
            members: Some(4),
            lead: Some("Ava".into()),
        }],
        my_squad: Some("alpha".into()),
    }
}

/// The JSON the window reads keeps today's shape: every field, `null` for one not known.
#[test]
fn the_shape_the_window_reads() {
    let t = Team {
        members: vec![Member::blank("Ava".into(), Row::Left)],
        ..Team::default()
    };
    let text = serde_json::to_string(&t).unwrap();
    assert_eq!(
        text,
        r#"{"link":"off","me":null,"count":0,"members":[{"name":"Ava","me":false,"host":false,"row":"left","life":null,"life_age_s":null,"stale_s":null,"shared":{"ship":false,"pilot":false,"flight":false,"location":false},"ship_class":null,"ship":null,"hull":null,"shield":null,"fuel_h":null,"fuel_q":null,"health":null,"oxygen":null,"place":null,"system":null,"armistice":null,"help":null,"squad":null,"lead":false}],"fleet":[],"target":null,"squads":[],"my_squad":null}"#
    );
    let q = serde_json::to_string(&team().squads[0]).unwrap();
    assert_eq!(
        q,
        r#"{"id":"alpha","name":"Alpha Wing","type":"flight","parent":null,"depth":0,"members":4,"lead":"Ava"}"#
    );
}

#[test]
fn debug_prints_counts_only() {
    let t = team();
    let all = format!(
        "{t:?} {:?} {:?} {:?} {:?} {:?}",
        t.members[0],
        t.members[0].help,
        t.target,
        t.squads[0],
        Pulses::default()
    );
    for planted in ["Ava", "Zed", "Planted", "Alpha", "alpha", "t1"] {
        assert!(!all.contains(planted), "{planted} in {all}");
    }
    assert!(all.contains("2 members"), "{all}");
}

#[test]
fn text_rules() {
    assert_eq!(shown_name("a\u{202e}b"), "a\u{FFFD}b");
    assert_eq!(
        squad_name("  Alpha \t\n  Wing ").as_deref(),
        Some("Alpha Wing")
    );
    assert_eq!(squad_name("a\u{200b}b").as_deref(), Some("a\u{FFFD}b"));
    assert_eq!(squad_name(&"x".repeat(100)).map(|s| s.len()), Some(40));
    assert_eq!(squad_name(" \u{7} "), None);
    assert_eq!(
        shown_text(" a\u{7}b\u{2066} ", 64).as_deref(),
        Some("ab\u{FFFD}")
    );
    assert_eq!(
        shown_text(&"é".repeat(100), 48).map(|s| s.chars().count()),
        Some(48)
    );
    assert_eq!(shown_text("\u{1}\u{2}", 10), None);
    assert!(is_class("RSI_Perseus") && !is_class("RSI Perseus") && !is_class(""));
    assert!(!is_class(&"A".repeat(65)) && is_class(&"A".repeat(64)));
    assert!(is_squad_id("s.1:a-b_C") && is_squad_id(&"a".repeat(62)));
    assert!(!is_squad_id(&"a".repeat(63)) && !is_squad_id("") && !is_squad_id("a b"));
    assert!(is_entry_id(&"a".repeat(64)) && !is_entry_id(&"a".repeat(65)));
    assert_eq!(SquadType::of(Some("ground")), SquadType::Ground);
    assert_eq!(SquadType::of(Some("bogus")), SquadType::Flight);
    assert_eq!(SquadType::of(None), SquadType::Flight);
}

#[test]
fn aging_adds_to_ages_and_takes_from_the_call() {
    let t = team();
    // Just arrived: as it was.
    assert!(aged(&t, 1_000, 1_000).as_ref() == Some(&t));
    // A clock before the arrival counts as the arrival.
    assert!(aged(&t, 5_000, 1_000).as_ref() == Some(&t));
    let a = aged(&t, 1_000, 13_999).unwrap();
    let m = &a.members[0];
    assert_eq!((m.life_age_s, m.stale_s), (Some(22), Some(32)));
    let h = m.help.as_ref().unwrap();
    assert_eq!((h.age_s, h.left_s), (17, 18));
    assert_eq!(a.target.as_ref().unwrap().age_s, 19);
    // What is not known stays not known.
    assert_eq!(a.members[1].life_age_s, None);
    assert!(a.members[1].help.is_none());
    // Nothing else changes.
    assert_eq!(a.squads, t.squads);
    assert_eq!((a.count, &a.fleet, &a.me), (t.count, &t.fleet, &t.me));
}

#[test]
fn a_call_with_no_time_left_is_gone_and_ages_are_capped() {
    let mut t = team();
    if let Some(h) = &mut t.members[0].help {
        h.left_s = 3;
    }
    let a = aged(&t, 0, 3_000).unwrap();
    assert!(a.members[0].help.is_none());
    let a = aged(&t, 0, 2_999).unwrap();
    assert_eq!(a.members[0].help.as_ref().map(|h| h.left_s), Some(1));
    t.members[0].life_age_s = Some(AGE_MAX_S);
    t.members[0].stale_s = Some(AGE_MAX_S - 1);
    let a = aged(&t, 0, 5_000).unwrap();
    assert_eq!(
        (a.members[0].life_age_s, a.members[0].stale_s),
        (Some(AGE_MAX_S), Some(AGE_MAX_S))
    );
}

/// The `stops_empty_the_team` case of the 20 s drop: by the host's clock from arrival, whatever
/// the message says.
#[test]
fn a_team_not_refreshed_for_20_s_is_dropped() {
    let mut t = team();
    t.link = TeamLink::Live;
    assert!(aged(&t, 100, 100 + DROP_AFTER_MS - 1).is_some());
    assert!(aged(&t, 100, 100 + DROP_AFTER_MS).is_none());
    assert!(aged(&t, 100, u64::MAX).is_none());
    // Young ages in the message change nothing.
    t.members[0].stale_s = Some(0);
    t.target = None;
    assert!(aged(&t, 0, DROP_AFTER_MS).is_none());
}

#[test]
fn the_first_team_sets_the_baseline() {
    let mut b = AlertBaseline::default();
    let p = |downs, deads, helps| Pulses {
        downs,
        deads,
        helps,
    };
    assert!(b.rise(p(5, 6, 7)).is_empty());
    assert!(b.rise(p(5, 6, 7)).is_empty());
    assert_eq!(b.rise(p(6, 6, 7)), vec![TeamAlert::Down]);
    assert_eq!(
        b.rise(p(7, 8, 9)),
        vec![TeamAlert::Down, TeamAlert::Dead, TeamAlert::Help]
    );
    // A fall is no alert; it is the new baseline.
    assert!(b.rise(p(0, 0, 0)).is_empty());
    assert_eq!(b.rise(p(0, 0, 1)), vec![TeamAlert::Help]);
    // A new instance starts again: its first team never alerts.
    let mut b = AlertBaseline::default();
    assert!(b.rise(p(u32::MAX, u32::MAX, u32::MAX)).is_empty());
    assert_eq!(
        [TeamAlert::Down, TeamAlert::Dead, TeamAlert::Help].map(TeamAlert::kind),
        ["team_down", "team_dead", "team_help"]
    );
}
