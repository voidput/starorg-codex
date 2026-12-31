//! The rebuilding parser of a sandboxed plugin's `team` action (spec section 10, task S6).
//! Made-up members only.

use crate::team_input::{PLACE_MAX, Refused, SHIP_MAX, rebuild};
use serde_json::{Value, json};
use starorg_plugin_api::wasm::{self, Action, MAX_ANSWER, MAX_TEAM, TeamInput};
use starorg_share::team::{AGE_MAX_S, Row, SquadType, TeamLink};

/// A `team` action as the plugin would send it, through the strict parser of S3.
fn parse(mut v: Value) -> Result<TeamInput, wasm::WasmError> {
    v["t"] = json!("team");
    match Action::parse(v.to_string().as_bytes())? {
        Action::Team(t) => Ok(t),
        _ => unreachable!("a team action"),
    }
}

fn member(name: &str) -> Value {
    json!({"name": name, "me": false, "host": false, "row": "ship",
        "shared": {"ship": true, "pilot": true, "flight": false, "location": true},
        "lead": false})
}

/// Where one of a member's six shares is.
type ShareField = fn(&mut wasm::Member) -> &mut Option<f32>;

/// A small valid team: three members, two squads.
fn base() -> Value {
    json!({
        "link": "live", "me": "Ava", "count": 3,
        "members": [member("Ava"), member("Bo"), member("Cy")],
        "fleet": [2, 0, 1],
        "squads": [
            {"id": "alpha", "name": "Alpha", "type": "flight"},
            {"id": "bravo", "name": "Bravo", "type": "ground", "parent": "alpha"}
        ],
        "pulses": {"downs": 0, "deads": 0, "helps": 0}
    })
}

fn input(v: Value) -> TeamInput {
    parse(v).unwrap()
}

/// The longest JSON number of an `f32` from 0 to 1 (15 characters; a search over that range
/// found none longer).
fn longest_ratio() -> f32 {
    f32::from_bits(897_988_542)
}

/// The largest team a plugin can send that the rebuild keeps as it is: 12 members out of 64,
/// 16 squads, every text at its cap in the bytes that cost most in JSON (a name and a class of
/// `"`, which JSON escapes to two bytes; other text of four-byte characters), every optional
/// present, every number at its longest.
fn full() -> TeamInput {
    let name = "\"".repeat(32);
    let wide = |n: usize| "\u{1F680}".repeat(n);
    let sid = |i: usize| format!("s{i:02}{}", "a".repeat(59));
    let r = longest_ratio();
    let members: Vec<Value> = (0..12)
        .map(|i| {
            json!({
                "name": name, "me": false, "host": false, "row": "not_shared",
                "life": "downed", "life_age_s": AGE_MAX_S, "stale_s": AGE_MAX_S,
                "shared": {"ship": false, "pilot": false, "flight": false, "location": false},
                "ship_class": "\"".repeat(64), "ship": wide(SHIP_MAX),
                "hull": r, "shield": r, "fuel_h": r, "fuel_q": r, "health": r, "oxygen": r,
                "place": wide(PLACE_MAX), "system": wide(PLACE_MAX), "armistice": false,
                "help": {"age_s": AGE_MAX_S, "left_s": 300,
                    "place": wide(PLACE_MAX), "system": wide(PLACE_MAX)},
                "squad": sid(i), "lead": false
            })
        })
        .collect();
    let squads: Vec<Value> = (0..16)
        .map(|i| {
            json!({"id": sid(i), "name": wide(40), "type": "logistics",
                "parent": sid((i + 1) % 16), "members": 64, "lead": name})
        })
        .collect();
    input(json!({
        "link": "unsupported", "me": name, "count": 64,
        "members": members, "fleet": (0..12).collect::<Vec<u8>>(),
        "target": {"id": "t".repeat(64), "status": "priority", "by": name, "age_s": AGE_MAX_S},
        "squads": squads, "my_squad": sid(15),
        "pulses": {"downs": u32::MAX, "deads": u32::MAX, "helps": u32::MAX}
    }))
}

/// What spec section 7 states as the measured size of a full team.
const FULL_TEAM_BYTES: usize = 30_577;

#[test]
fn a_full_team_is_measured_and_fits() {
    assert_eq!(serde_json::to_string(&longest_ratio()).unwrap().len(), 15);
    let t = full();
    let size = serde_json::to_vec(&t).unwrap().len();
    assert_eq!(
        size, FULL_TEAM_BYTES,
        "update spec section 7 with the new number"
    );
    assert!(size <= MAX_TEAM);
    // The action around it fits an answer, with room for the other actions.
    let mut v = serde_json::to_value(&t).unwrap();
    v["t"] = json!("team");
    assert!(v.to_string().len() <= MAX_ANSWER / 4);
    let out = rebuild(&t).unwrap();
    // Kept as sent: every text at its cap is within it.
    assert_eq!(out.team.members.len(), 12);
    assert_eq!(out.team.squads.len(), 16);
    let m = &out.team.members[0];
    assert_eq!(m.name, "\"".repeat(32));
    assert_eq!(m.ship.as_deref().map(|s| s.chars().count()), Some(SHIP_MAX));
    assert_eq!(
        m.help
            .as_ref()
            .and_then(|h| h.place.as_deref())
            .map(|s| s.chars().count()),
        Some(PLACE_MAX)
    );
    assert_eq!(out.team.squads[0].name.chars().count(), 40);
    assert!(out.team.members.iter().all(|m| m.squad.is_some()));
    assert!(out.team.my_squad.is_some());
    // The ring of parents is cut at the squad that closes it, the last.
    assert_eq!(out.team.squads[15].parent, None);
    assert_eq!(out.team.squads[15].depth, 0);
    assert_eq!(out.team.squads[0].depth, 15);
}

#[test]
fn a_valid_team_is_rebuilt() {
    let mut v = base();
    v["members"][0]["life"] = json!("down");
    v["members"][0]["life_age_s"] = json!(12);
    v["members"][0]["hull"] = json!(0.0);
    v["members"][0]["shield"] = json!(1.0);
    v["members"][0]["ship_class"] = json!("RSI_Perseus");
    v["members"][0]["squad"] = json!("bravo");
    v["members"][0]["lead"] = json!(true);
    v["members"][1]["squad"] = json!("bravo");
    v["members"][1]["row"] = json!("left");
    v["target"] = json!({"id": "c:1", "status": "hostile", "by": "Bo", "age_s": 4});
    v["my_squad"] = json!("bravo");
    v["pulses"] = json!({"downs": 1, "deads": 2, "helps": 3});
    let out = rebuild(&input(v)).unwrap();
    let t = &out.team;
    assert_eq!(
        (t.link, t.count, t.me.as_deref()),
        (TeamLink::Live, 3, Some("Ava"))
    );
    assert_eq!(t.fleet, vec![2, 0, 1]);
    assert_eq!(t.members[0].hull, Some(0.0));
    assert_eq!(t.members[0].ship_class.as_deref(), Some("RSI_Perseus"));
    assert_eq!(t.members[1].row, Row::Left);
    assert_eq!(
        (t.members[0].squad.as_deref(), t.members[0].lead),
        (Some("bravo"), true)
    );
    assert_eq!(t.squads[1].kind, SquadType::Ground);
    assert_eq!(
        (t.squads[1].parent.as_deref(), t.squads[1].depth),
        (Some("alpha"), 1)
    );
    assert_eq!(t.my_squad.as_deref(), Some("bravo"));
    assert_eq!(t.target.as_ref().map(|x| x.age_s), Some(4));
    assert_eq!(
        (out.pulses.downs, out.pulses.deads, out.pulses.helps),
        (1, 2, 3)
    );
}

/// Spec section 16, `stuffed_team`: caps hold or the message is refused, and the serialised
/// team holds none of the planted strings.
#[test]
fn stuffed_team() {
    // 100 000 members: refused by the strict parse (size) and by the rebuild (count).
    let many: Vec<Value> = (0..100_000).map(|i| member(&format!("m{i}"))).collect();
    let mut v = base();
    v["members"] = json!(many);
    assert!(parse(v).is_err());
    let mut t = input(base());
    t.members = (0..100_000).map(|_| t.members[0].clone()).collect();
    assert_eq!(rebuild(&t), Err(Refused::Members));
    t.members.truncate(13);
    assert_eq!(rebuild(&t), Err(Refused::Members));
    t.members.truncate(12);
    t.count = 12;
    assert!(rebuild(&t).is_ok());
    for count in [65, 100_000, u32::MAX] {
        t.count = count;
        assert_eq!(rebuild(&t), Err(Refused::Count));
    }
    // A count below the members sent: refused, the window never shows 0 over 12 rows.
    for count in [0, 11] {
        t.count = count;
        assert_eq!(rebuild(&t), Err(Refused::Count), "{count}");
    }
    let mut v = base();
    v["count"] = json!(2);
    assert_eq!(rebuild(&input(v.clone())), Err(Refused::Count));
    // Who just left is a row and not in the count.
    v["members"][2]["row"] = json!("left");
    assert_eq!(rebuild(&input(v.clone())).unwrap().team.count, 2);
    v["count"] = json!(1);
    assert_eq!(rebuild(&input(v)), Err(Refused::Count));

    // A 1 MB name: too large to parse, and too large when built directly; over 32 bytes it
    // breaks the name rule.
    let mut v = base();
    v["members"][0]["name"] = json!("PLANTED".repeat(150_000));
    assert!(parse(v).is_err());
    let mut t = input(base());
    t.members[0].name = "PLANTED".repeat(150_000);
    assert_eq!(rebuild(&t), Err(Refused::TooLarge));
    t.members[0].name = "a".repeat(33);
    assert_eq!(rebuild(&t), Err(Refused::Name));
    t.members[0].name = "PLANTED\u{7}".into();
    assert_eq!(rebuild(&t), Err(Refused::Name));

    // NaN, infinity and shares out of range refuse in each of the six shares; JSON cannot
    // carry NaN at all.
    let shares: [(&str, ShareField); 6] = [
        ("hull", |m| &mut m.hull),
        ("shield", |m| &mut m.shield),
        ("fuel_h", |m| &mut m.fuel_h),
        ("fuel_q", |m| &mut m.fuel_q),
        ("health", |m| &mut m.health),
        ("oxygen", |m| &mut m.oxygen),
    ];
    for (field, at) in shares {
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.001, 1.001] {
            let mut t = input(base());
            if let Some(m) = t.members.get_mut(1) {
                *at(m) = Some(x);
            }
            assert_eq!(rebuild(&t), Err(Refused::Share), "{field} {x}");
        }
    }
    let mut v = base();
    v["members"][0]["hull"] = json!(2.0);
    assert_eq!(rebuild(&input(v)), Err(Refused::Share));

    // Unknown enum values refuse the whole message.
    for (at, field, bad) in [
        ("members", "row", "flying"),
        ("members", "life", "zombie"),
        ("squads", "type", "bogus"),
    ] {
        let mut v = base();
        v[at][0][field] = json!(bad);
        assert!(parse(v).is_err(), "{field}");
    }
    let mut v = base();
    v["link"] = json!("open");
    assert!(parse(v).is_err());
    let mut v = base();
    v["target"] = json!({"id": "c1", "status": "angry", "age_s": 0});
    assert!(parse(v).is_err());

    // 17 and 10 000 squads.
    for n in [17, 10_000] {
        let mut t = input(base());
        t.squads = (0..n)
            .map(|i| wasm::Squad {
                id: format!("q{i}"),
                name: "Q".into(),
                kind: wasm::SquadType::Flight,
                parent: None,
                members: None,
                lead: None,
            })
            .collect();
        assert_eq!(rebuild(&t), Err(Refused::Squads), "{n}");
    }

    // A squad's number is kept between the rows shown of it and the room's count; its lead is a
    // name like any other. A plugin that sends neither is read as before.
    let mut v = base();
    v["squads"] = json!([{"id": "a", "name": "A", "type": "flight"}]);
    v["members"][0]["squad"] = json!("a");
    let count = v["count"].as_u64().unwrap();
    let q = rebuild(&input(v.clone())).unwrap().team.squads.remove(0);
    assert_eq!((q.members, q.lead), (None, None));
    let mut told = |members: Value| {
        v["squads"][0]["members"] = members;
        rebuild(&input(v.clone())).unwrap().team.squads[0].members
    };
    assert_eq!(told(json!(1)), Some(1));
    assert_eq!(told(json!(count)), Some(count as u32));
    assert_eq!(told(json!(0)), None);
    assert_eq!(told(json!(count + 1)), None);
    v["squads"][0]["lead"] = json!("Mara\u{202E}");
    let t = rebuild(&input(v.clone())).unwrap().team;
    assert!(!t.squads[0].lead.as_ref().unwrap().contains('\u{202E}'));
    v["squads"][0]["lead"] = json!("");
    assert_eq!(rebuild(&input(v)), Err(Refused::Name));

    // A sent depth is an unknown field.
    let mut v = base();
    v["squads"][0]["depth"] = json!(0);
    assert!(parse(v).is_err());

    // A parent loop is cut at the squad that closes it; a squad that is its own parent, or
    // names one that is not listed, is top level.
    let mut v = base();
    v["squads"] = json!([
        {"id": "a", "name": "A", "type": "flight", "parent": "b"},
        {"id": "b", "name": "B", "type": "flight", "parent": "a"},
        {"id": "c", "name": "C", "type": "flight", "parent": "c"},
        {"id": "d", "name": "D", "type": "flight", "parent": "PLANTEDPARENT"},
        {"id": "e", "name": "E", "type": "flight", "parent": "a"}
    ]);
    let t = rebuild(&input(v)).unwrap().team;
    let p: Vec<(Option<&str>, u8)> = t
        .squads
        .iter()
        .map(|q| (q.parent.as_deref(), q.depth))
        .collect();
    assert_eq!(
        p,
        vec![
            (Some("b"), 1),
            (None, 0),
            (None, 0),
            (None, 0),
            (Some("a"), 2)
        ]
    );
    assert!(!serde_json::to_string(&t).unwrap().contains("PLANTED"));

    // Two leads in one squad: the first keeps it. A member in a squad that is not listed is in
    // none and leads nothing, also one who calls for help.
    let mut v = base();
    for (i, squad) in ["alpha", "alpha", "PLANTEDSQUAD"].into_iter().enumerate() {
        v["members"][i]["squad"] = json!(squad);
        v["members"][i]["lead"] = json!(true);
    }
    v["members"][2]["help"] = json!({"age_s": 1, "left_s": 60});
    v["my_squad"] = json!("PLANTEDMINE");
    let t = rebuild(&input(v)).unwrap().team;
    let s: Vec<(Option<&str>, bool)> = t
        .members
        .iter()
        .map(|m| (m.squad.as_deref(), m.lead))
        .collect();
    assert_eq!(
        s,
        vec![(Some("alpha"), true), (Some("alpha"), false), (None, false)]
    );
    assert!(t.members[2].help.is_some());
    assert!(t.my_squad.is_none());
    let text = serde_json::to_string(&t).unwrap();
    assert!(!text.contains("PLANTED"), "{text}");
    // A help call carries no squad name of its own: an unknown field.
    let mut v = base();
    v["members"][0]["help"] = json!({"age_s": 1, "left_s": 60, "squad": "PLANTEDHELPSQUAD"});
    assert!(parse(v).is_err());

    // Squad ids: grammar and uniqueness refuse; a name empty once cleaned refuses.
    let long = "a".repeat(63);
    for bad in ["", "a b", "a/b", long.as_str(), "\u{e9}"] {
        let mut v = base();
        v["squads"][0]["id"] = json!(bad);
        assert_eq!(rebuild(&input(v)), Err(Refused::SquadId), "{bad:?}");
    }
    let mut v = base();
    v["squads"][1]["id"] = json!("alpha");
    assert_eq!(rebuild(&input(v)), Err(Refused::SquadId));
    let mut v = base();
    v["squads"][0]["name"] = json!(" \u{7}\u{1b} ");
    assert_eq!(rebuild(&input(v)), Err(Refused::SquadName));
    // A squad name is cleaned and cut by `squad_name`: hidden characters made visible, 40
    // characters at most.
    let mut v = base();
    v["squads"][0]["name"] = json!(format!("A\u{202e}{}", "x".repeat(100)));
    let t = rebuild(&input(v)).unwrap().team;
    let n = &t.squads[0].name;
    assert_eq!(n.chars().count(), 40);
    assert!(n.starts_with("A\u{FFFD}x"), "{n:?}");
    assert!(!n.contains('\u{202e}'));

    // Planted text in `me` and in a target's `by`: over the name rule it refuses, hidden
    // characters are made visible.
    for field in ["me", "by"] {
        for (bad, refused) in [
            ("PLANTED_PLANTED_PLANTED_PLANTED_X", true),
            ("PLANTED\u{1b}[2J", true),
            ("\u{0}", true),
            ("   ", true),
            ("Ava\u{202e}\u{2066}\u{200b}", false),
        ] {
            let mut v = base();
            if field == "me" {
                v["me"] = json!(bad);
            } else {
                v["target"] = json!({"id": "c1", "by": bad, "age_s": 0});
            }
            let out = rebuild(&input(v));
            if refused {
                assert_eq!(out, Err(Refused::Name), "{field} {bad:?}");
            } else {
                let text = serde_json::to_string(&out.unwrap().team).unwrap();
                for c in ['\u{202e}', '\u{2066}', '\u{200b}'] {
                    assert!(!text.contains(c), "{field}");
                }
                assert!(text.contains("Ava\u{FFFD}\u{FFFD}\u{FFFD}"), "{field}");
            }
        }
    }

    // Control and bidi characters in free text are dropped or made visible; text is cut; ages
    // and the time a call has left are capped.
    let mut v = base();
    v["members"][0]["ship"] = json!(format!("Ship\u{7}\u{1b}\u{202e}{}", "x".repeat(200)));
    v["members"][0]["place"] = json!("Place\u{2028}\u{0}");
    v["members"][0]["system"] = json!("Sys\u{202e}\u{7}");
    v["members"][0]["help"] = json!({"age_s": 4_000_000_000u32, "left_s": 100_000,
        "place": "\u{202e}Here", "system": "\u{7}"});
    v["members"][0]["life_age_s"] = json!(u32::MAX);
    v["members"][0]["stale_s"] = json!(86_401);
    v["target"] = json!({"id": "c1", "age_s": u32::MAX});
    let t = rebuild(&input(v)).unwrap().team;
    let m = &t.members[0];
    assert_eq!(m.ship.as_deref().map(|s| s.chars().count()), Some(SHIP_MAX));
    assert!(
        m.ship
            .as_deref()
            .is_some_and(|s| s.starts_with("Ship\u{FFFD}x"))
    );
    assert_eq!(m.place.as_deref(), Some("Place\u{FFFD}"));
    assert_eq!(m.system.as_deref(), Some("Sys\u{FFFD}"));
    let h = m.help.as_ref().unwrap();
    assert_eq!((h.age_s, h.left_s), (AGE_MAX_S, 300));
    assert_eq!(
        (h.place.as_deref(), h.system.as_deref()),
        (Some("\u{FFFD}Here"), None)
    );
    assert_eq!(
        (m.life_age_s, m.stale_s),
        (Some(AGE_MAX_S), Some(AGE_MAX_S))
    );
    assert_eq!(t.target.as_ref().map(|x| x.age_s), Some(AGE_MAX_S));
    let text = serde_json::to_string(&t).unwrap();
    for c in ['\u{7}', '\u{1b}', '\u{0}', '\u{202e}', '\u{2028}'] {
        assert!(!text.contains(c));
    }

    // A class outside printable ASCII, a target id outside the relay's rule, a repeated or
    // out-of-range fleet index: refused.
    let long = "A".repeat(65);
    for class in ["RSI Perseus", "", long.as_str(), "Kl\u{e4}sse", "a\u{7}"] {
        let mut v = base();
        v["members"][0]["ship_class"] = json!(class);
        assert_eq!(rebuild(&input(v)), Err(Refused::Class), "{class:?}");
    }
    let long = "t".repeat(65);
    for id in ["", "a b", long.as_str(), "<script>"] {
        let mut v = base();
        v["target"] = json!({"id": id, "age_s": 0});
        assert_eq!(rebuild(&input(v)), Err(Refused::TargetId), "{id:?}");
    }
    for fleet in [json!([0, 0]), json!([3]), json!([0, 1, 2, 255])] {
        let mut v = base();
        v["fleet"] = fleet;
        assert_eq!(rebuild(&input(v)), Err(Refused::Fleet));
    }
}

#[test]
fn refusals_name_no_value_and_debug_prints_counts() {
    let mut v = base();
    v["me"] = json!("PLANTED\u{7}");
    let e = rebuild(&input(v)).unwrap_err();
    assert!(!format!("{e} {e:?}").contains("PLANTED"));
    let out = rebuild(&input(base())).unwrap();
    let d = format!("{out:?}");
    assert!(!d.contains("Ava") && !d.contains("Alpha"), "{d}");
}
