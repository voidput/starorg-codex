//! Made-up members only.

use super::*;
use serde_json::{Value, json};

const T0: i64 = 1_800_000_000_000;

/// A book on a live connection, driven by relay-side messages at seconds since its start.
struct Rig {
    book: Book,
    t0: Instant,
}

impl Rig {
    fn new() -> Self {
        let mut book = Book::default();
        book.connecting();
        book.welcomed(Some("Zed"), Some("1".into()), true);
        Self {
            book,
            t0: Instant::now(),
        }
    }

    fn at(&self, s: f64) -> Instant {
        self.t0 + Duration::from_secs_f64(s)
    }

    fn say(&mut self, s: f64, msg: &Value) {
        self.raw(s, &msg.to_string());
    }

    fn raw(&mut self, s: f64, msg: &str) {
        let at = self.at(s);
        self.book.take(msg, at);
    }

    fn snap(&mut self, s: f64, members: Value) {
        self.say(
            s,
            &json!({"op":"snap","now":T0 + (s * 1000.0) as i64,"room":{"owner":"9"},"members":members}),
        );
    }

    /// A `state` stamped by the relay at `s`.
    fn state(&mut self, s: f64, member: &str, by: &str, kind: &str, data: Value) {
        self.say(
            s,
            &json!({"op":"state","member":member,"by":by,"kind":kind,
                    "ts":T0 + (s * 1000.0) as i64,"data":data}),
        );
    }

    fn team(&self, s: f64) -> Team {
        self.book.team(self.at(s))
    }

    fn row(&self, s: f64, name: &str) -> Member {
        let t = self.team(s);
        t.members
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} is not shown"))
            .clone()
    }
}

fn in_ship(hull: f64) -> Value {
    json!({"shared":["ship","pilot","location"],
        "vehicle":{"state":{"class_name":"RSI_Perseus_877605340580","health":hull,
            "shields":{"level":0.5},
            "flight":{"instruments":{"hydrogen_fuel":0.8,"quantum_fuel":0.6}}}},
        "actor":{"vitals":{"health":{"current":80.0,"max":100.0},"oxygen":{"current":0.9,"max":1.0}}}})
}

fn on_foot(health: f64) -> Value {
    json!({"shared":["ship","pilot"],
        "actor":{"vitals":{"health":{"current":health,"max":100.0}}}})
}

fn with_life(health: f64, state: &str, age: f64) -> Value {
    let mut f = on_foot(health);
    f["actor"]["life"] = json!({"state": state, "age_s": age});
    f
}

fn kinds(frame: &Value) -> Value {
    json!({"frame":{"ts":T0,"data":frame}})
}

#[test]
fn a_stuffed_snap_keeps_only_the_allowlist() {
    let mut r = Rig::new();
    let mut frame = in_ship(0.75);
    frame["player"] = json!({"handle":"CANARY-handle"});
    frame["killer"] = json!("CANARY-killer");
    frame["vehicle"]["state"]["owner"] = json!("CANARY-owner");
    frame["vehicle"]["position"] = json!({"x":"CANARY-x"});
    frame["actor"]["life"] = json!({"state":"downed","age_s":4,"by":"CANARY-by","weapon":"CANARY-weapon","place":"CANARY-lifeplace"});
    let msg = json!({"op":"snap","now":T0,"extra":"CANARY-top",
        "room":{"owner":"CANARY-9","admit":"approve","perms":{"x":"CANARY-perm"},"invites":3,
            "people":[{"id":"CANARY-id","name":"CANARY-person","rank":"host","online":true}],
            "waiting":[{"id":"2","name":"CANARY-waiting"}],
            "priority":{"topic":"targets","id":"some_handle","by":"CANARY-sub","name":"Mara","ts":T0}},
        "members":{"Mara":{
            "frame":{"ts":T0,"data":frame,"by":"CANARY-frameby"},
            "signals":{"ts":T0,"data":{"own_ship":{"display":"RSI Perseus","source":"CANARY-src"},
                "zone":{"text":"Area18","kind":"CANARY-kind"},"armistice":true,
                "nearby":[{"display":"CANARY-nearby"}]}},
            "session":{"ts":T0,"data":{"system":"Stanton","shard":"CANARY-shard"}},
            "help":{"ts":T0,"data":{"v":1,"ttl_s":120,"place":"Area18","system":"Stanton","pos":"CANARY-pos"}},
            "contract":{"ts":T0,"data":{"x":"CANARY-unknownkind"}}}},
        "topics":{"contacts":[{"id":"some_handle","own":true,"by":"3","data":{"status":"hostile","note":"CANARY-contact"}}],
            "targets":[{"id":"CANARY-other","data":{"status":"friendly"}},
                {"id":"some_handle","by":"3","name":"CANARY-author","data":{"status":"hostile","note":"CANARY-note"}}],
            "standing":[{"id":"p:x","data":{"name":"CANARY-kos"}}]},
        "logs":[{"stream":"CANARY-log"}]});
    r.say(0.0, &msg);
    let t = r.team(1.0);
    let text = serde_json::to_string(&t).unwrap();
    assert!(!text.contains("CANARY"), "{text}");
    let m = &t.members[0];
    assert_eq!((m.name.as_str(), m.row), ("Mara", Row::Ship));
    assert_eq!(m.ship_class.as_deref(), Some("RSI_Perseus"));
    assert_eq!(m.ship.as_deref(), Some("RSI Perseus"));
    assert_eq!((m.hull, m.shield), (Some(0.75), Some(0.5)));
    assert_eq!((m.health, m.oxygen), (Some(0.8), Some(0.9)));
    assert_eq!((m.life, m.life_age_s), (Some(Life::Downed), Some(5)));
    assert_eq!(m.place.as_deref(), Some("Area18"));
    assert_eq!(m.system.as_deref(), Some("Stanton"));
    assert_eq!(m.armistice, Some(true));
    let h = m.help.as_ref().unwrap();
    assert_eq!((h.age_s, h.left_s), (1, 119));
    let target = t.target.unwrap();
    assert_eq!(target.id, "some_handle");
    assert_eq!(target.status, Some(TargetStatus::Hostile));
    assert_eq!(target.by.as_deref(), Some("Mara"));

    // The same through single ops, and through the debug forms.
    let mut r = Rig::new();
    r.snap(0.0, json!({}));
    r.state(0.0, "Mara", "CANARY-9", "frame", frame);
    r.state(0.0, "Mara", "3", "chat", json!({"x":"CANARY-chat"}));
    r.say(
        0.0,
        &json!({"op":"put","topic":"contacts","items":[{"id":"CANARY"}]}),
    );
    r.say(
        0.0,
        &json!({"op":"room","owner":"9","people":[{"name":"CANARY"}]}),
    );
    let t = r.team(0.0);
    assert!(!serde_json::to_string(&t).unwrap().contains("CANARY"));
    let dump = format!("{t:?} {:?} {:?}", t.members[0], r.book);
    for name in ["Mara", "Perseus", "CANARY"] {
        assert!(!dump.contains(name), "{dump}");
    }
}

#[test]
fn caps_hold() {
    let mut r = Rig::new();
    let mut m = serde_json::Map::new();
    m.insert("N".repeat(1_000_000), kinds(&in_ship(0.5)));
    for n in 0..100_000 {
        m.insert(format!("Pilot{n:06}"), json!({}));
    }
    r.snap(0.0, Value::Object(m));
    let t = r.team(0.0);
    assert_eq!((t.count, t.members.len()), (64, SHOWN_MAX));
    assert_eq!(t.fleet.len(), SHOWN_MAX);
    // Full: one more is not taken in, one of the held still is.
    r.state(0.0, "Extra", "3", "frame", in_ship(0.1));
    r.state(0.0, "Pilot000003", "3", "frame", in_ship(0.1));
    assert_eq!(r.team(0.0).count, 64);
    assert_eq!(r.row(0.0, "Pilot000003").hull, Some(0.1));

    // Names: the relay's label rule; an invisible character is shown, never dropped.
    let mut r = Rig::new();
    r.snap(
        0.0,
        json!({"a\nb":{},"   ":{},"":{},"x\u{202e}y":{},"Mara\u{200b}":{},"Mara":{}, "long".repeat(9):{}}),
    );
    let mut names: Vec<String> = r.team(0.0).members.into_iter().map(|m| m.name).collect();
    names.sort();
    assert_eq!(names, ["Mara", "Mara\u{fffd}", "x\u{fffd}y"]);

    // Numbers out of range or of another type, text with control and bidi characters.
    let mut f = in_ship(1.5);
    f["vehicle"]["state"]["shields"]["level"] = json!("0.5");
    f["vehicle"]["state"]["class_name"] = json!("has space");
    f["vehicle"]["state"]["flight"]["instruments"] =
        json!({"hydrogen_fuel":3.4e38,"quantum_fuel":-0.5});
    f["actor"]["vitals"] =
        json!({"health":{"current":101,"max":100},"oxygen":{"current":0,"max":0}});
    f["actor"]["life"] = json!({"state":"zombie","age_s":1});
    r.state(0.0, "Mara", "3", "frame", f);
    r.state(
        0.0,
        "Mara",
        "3",
        "signals",
        json!({"own_ship":{"display":format!("A\u{202e}B\u{7}C{}", "x".repeat(500))},"zone":{"text":["a"]},"armistice":"yes"}),
    );
    let m = r.row(0.0, "Mara");
    assert_eq!(m.row, Row::Ship);
    assert_eq!(
        (m.hull, m.shield, m.fuel_h, m.fuel_q, m.health, m.oxygen),
        (None, None, None, None, None, None)
    );
    assert!(m.ship_class.is_none() && m.life.is_none() && m.place.is_none());
    assert!(m.armistice.is_none());
    let ship = m.ship.unwrap();
    assert!(
        ship.starts_with("ABCx") && ship.chars().count() == 48,
        "{ship}"
    );
    // A little over 1 is rounding.
    r.state(0.0, "Mara", "3", "frame", in_ship(1.0005));
    assert_eq!(r.row(0.0, "Mara").hull, Some(1.0));

    // A kind of 20 KiB changes nothing.
    let mut big = in_ship(0.2);
    big["pad"] = json!("x".repeat(20 * 1024));
    r.state(0.0, "Mara", "3", "frame", big);
    assert_eq!(r.row(0.0, "Mara").hull, Some(1.0));
}

#[test]
fn hostile_text_never_breaks_the_book() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": kinds(&in_ship(0.5))}));
    let deep = format!(
        r#"{{"op":"state","member":"Mara","kind":"frame","ts":1,"data":{}{}}}"#,
        "[".repeat(60_000),
        "]".repeat(60_000)
    );
    for bad in [
        "",
        "null",
        "[]",
        "not json",
        r#"{"op":5}"#,
        r#"{"op":"state"}"#,
        r#"{"op":"state","member":7,"kind":"frame","data":{}}"#,
        r#"{"op":"state","member":"Mara","kind":"frame","ts":NaN,"data":{}}"#,
        r#"{"op":"state","member":"Mara","kind":"frame","data":"text"}"#,
        r#"{"op":"state","member":"Mara","kind":"help","data":{"v":1,"ttl_s":-5}}"#,
        r#"{"op":"put","topic":"targets","items":{"a":1}}"#,
        r#"{"op":"room","owner":[1],"priority":7}"#,
        r#"{"op":"bye"}"#,
        deep.as_str(),
    ] {
        r.raw(0.0, bad);
        assert_eq!(r.row(0.0, "Mara").hull, Some(0.5), "{:.60}", bad);
    }
    // Times at the ends of the range neither overflow nor keep a row alive.
    for ts in [
        "-9223372036854775808",
        "9223372036854775807",
        "1e400",
        "\"x\"",
    ] {
        r.raw(
            0.0,
            &format!(
                r#"{{"op":"state","member":"Mara","kind":"frame","ts":{ts},"data":{}}}"#,
                in_ship(0.4)
            ),
        );
        let _ = r.team(0.0);
        assert_eq!(r.row(100.0, "Mara").row, Row::Stale, "{ts}");
    }
    for now in ["-9223372036854775808", "9223372036854775807", "null"] {
        r.raw(
            0.0,
            &format!(r#"{{"op":"snap","now":{now},"members":{{"Mara":{{}}}}}}"#),
        );
        assert_eq!(r.team(1.0).count, 1, "{now}");
    }
}

#[test]
fn not_shared_is_never_zero() {
    let mut r = Rig::new();
    r.snap(0.0, json!({}));
    let mut f = in_ship(0.4);
    f["shared"] = json!(["pilot"]);
    r.state(0.0, "Mara", "3", "frame", f.clone());
    let m = r.row(0.0, "Mara");
    assert_eq!((m.row, m.hull, m.shield), (Row::Foot, None, None));
    assert!(!m.shared.ship && m.shared.pilot && m.ship_class.is_none());
    f["shared"] = json!(["location"]);
    f["actor"]["life"] = json!({"state":"dead"});
    r.state(0.0, "Mara", "3", "frame", f);
    let m = r.row(0.0, "Mara");
    assert_eq!((m.row, m.health, m.life), (Row::NotShared, None, None));
    // A real 0 is 0.
    let mut f = in_ship(0.0);
    f["vehicle"]["state"]["shields"]["level"] = json!(0);
    r.state(0.0, "Mara", "3", "frame", f);
    let m = r.row(0.0, "Mara");
    assert_eq!((m.hull, m.shield), (Some(0.0), Some(0.0)));
    // The place only with the location group.
    r.state(
        0.0,
        "Mara",
        "3",
        "signals",
        json!({"zone":{"text":"Area18"}}),
    );
    assert_eq!(r.row(0.0, "Mara").place.as_deref(), Some("Area18"));
    r.state(0.0, "Mara", "3", "frame", on_foot(80.0));
    assert_eq!(r.row(0.0, "Mara").place, None);
}

#[test]
fn a_destroyed_ship_keeps_no_hull() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": kinds(&in_ship(0.3))}));
    r.state(
        0.0,
        "Mara",
        "3",
        "signals",
        json!({"own_ship":{"display":"RSI Perseus"}}),
    );
    assert_eq!(r.row(0.0, "Mara").ship.as_deref(), Some("RSI Perseus"));
    r.state(1.0, "Mara", "3", "frame", on_foot(80.0));
    let m = r.row(1.0, "Mara");
    assert_eq!(m.row, Row::Foot);
    assert_eq!((m.hull, m.shield, m.fuel_h), (None, None, None));
    assert!(m.ship.is_none() && m.ship_class.is_none());
}

#[test]
fn health_zero_is_down_never_dead() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": kinds(&on_foot(80.0))}));
    // An app without the life field: since it was first seen here.
    r.state(2.0, "Mara", "3", "frame", on_foot(0.0));
    r.state(6.0, "Mara", "3", "frame", on_foot(0.0));
    let m = r.row(9.0, "Mara");
    assert_eq!((m.life, m.life_age_s), (Some(Life::Down), Some(7)));
    assert_eq!(m.health, Some(0.0));
    r.state(10.0, "Mara", "3", "frame", on_foot(40.0));
    assert_eq!(r.row(10.0, "Mara").life, None);
    // Told by the member's app.
    r.state(11.0, "Mara", "3", "frame", with_life(0.0, "dead", 30.0));
    let m = r.row(12.0, "Mara");
    assert_eq!((m.life, m.life_age_s), (Some(Life::Dead), Some(31)));
    // An age that cannot be is left out of the count.
    r.state(12.0, "Mara", "3", "frame", with_life(0.0, "downed", 1e12));
    assert_eq!(r.row(12.0, "Mara").life_age_s, Some(0));
}

#[test]
fn stale_by_relay_time() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": kinds(&in_ship(0.5)), "Bo": {}}));
    assert_eq!(r.row(14.0, "Mara").row, Row::Ship);
    assert_eq!(r.row(14.0, "Bo").row, Row::Waiting);
    let m = r.row(16.0, "Mara");
    assert_eq!((m.row, m.stale_s, m.hull), (Row::Stale, Some(16), None));
    assert_eq!(r.row(16.0, "Bo").row, Row::Stale);
    // The relay's stamp counts, not the arrival: a frame that is already old is stale.
    r.say(
        20.0,
        &json!({"op":"state","member":"Mara","kind":"frame","ts":T0,"data":in_ship(0.4)}),
    );
    assert_eq!(r.row(20.0, "Mara").row, Row::Stale);
    // Stamps ahead of the clock move it by 5 s at most, all together.
    for _ in 0..50 {
        r.say(
            21.0,
            &json!({"op":"state","member":"Mara","kind":"frame","ts":T0 + 10_000_000,"data":in_ship(0.4)}),
        );
    }
    assert_eq!(r.row(35.0, "Mara").row, Row::Ship);
    assert_eq!(r.row(37.0, "Mara").row, Row::Stale);
}

#[test]
fn help_expires_by_relay_time() {
    let call = |ttl: u64| json!({"v":1,"ttl_s":ttl,"place":"Area18"});
    let mut r = Rig::new();
    r.snap(
        0.0,
        json!({"Mara": {"help":{"ts":T0 - 100_000,"data":call(120)}},
                       "Bo": {"help":{"ts":T0 - 200_000,"data":call(120)}}}),
    );
    let h = r.row(5.0, "Mara").help.unwrap();
    assert_eq!((h.age_s, h.left_s), (105, 15));
    assert!(r.row(21.0, "Mara").help.is_none());
    assert!(r.row(0.0, "Bo").help.is_none());
    r.state(30.0, "Mara", "3", "help", call(60));
    assert!(r.row(31.0, "Mara").help.is_some());
    // Cancelled.
    r.state(32.0, "Mara", "3", "help", json!({}));
    assert!(r.row(32.0, "Mara").help.is_none());
    for bad in [
        call(29),
        call(301),
        json!({"v":2,"ttl_s":60}),
        json!({"ttl_s":60}),
        json!("help"),
    ] {
        r.state(33.0, "Mara", "3", "help", bad.clone());
        assert!(r.row(33.0, "Mara").help.is_none(), "{bad}");
    }
}

#[test]
fn members_come_and_go() {
    let mut r = Rig::new();
    // Nothing before the first snap.
    r.state(0.0, "Mara", "3", "frame", in_ship(0.5));
    assert_eq!(
        (r.team(0.0).count, r.team(0.0).link),
        (0, TeamLink::Connecting)
    );
    r.snap(0.0, json!({"Mara": kinds(&in_ship(0.5)), "Zed": {}}));
    let t = r.team(0.0);
    assert_eq!((t.count, t.link), (2, TeamLink::Live));
    assert_eq!(t.me.as_deref(), Some("Zed"));
    assert!(r.row(0.0, "Zed").me && !r.row(0.0, "Mara").me);
    r.say(1.0, &json!({"op":"bye","member":"Mara"}));
    r.say(1.0, &json!({"op":"bye","member":"Nobody"}));
    let m = r.row(2.0, "Mara");
    assert_eq!((m.row, m.hull, r.team(2.0).count), (Row::Left, None, 1));
    assert!(r.team(62.0).members.iter().all(|m| m.name != "Mara"));
    // Back again: one row.
    r.state(3.0, "Mara", "3", "frame", in_ship(0.5));
    assert_eq!(r.row(3.0, "Mara").row, Row::Ship);
    assert_eq!(r.team(3.0).members.len(), 2);
    // A snap replaces everything.
    r.snap(4.0, json!({"Bo": {}}));
    let names: Vec<_> = r.team(4.0).members.into_iter().map(|m| m.name).collect();
    assert_eq!(names, ["Bo"]);
    // Twelve who left at most.
    for n in 0..40 {
        r.state(5.0, &format!("P{n}"), "3", "session", json!({}));
        r.say(5.0, &json!({"op":"bye","member":format!("P{n}")}));
    }
    assert!(r.book.left.len() <= SHOWN_MAX);
}

#[test]
fn only_the_host_fact_of_the_room() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": {}, "Bo": {}}));
    assert!(!r.row(0.0, "Mara").host);
    r.state(0.0, "Mara", "9", "frame", in_ship(0.5));
    r.state(0.0, "Bo", "8", "frame", in_ship(0.5));
    assert!(r.row(0.0, "Mara").host && !r.row(0.0, "Bo").host);
    r.say(1.0, &json!({"op":"room","owner":"8"}));
    assert!(!r.row(1.0, "Mara").host && !r.row(1.0, "Bo").host);
    r.state(2.0, "Bo", "8", "frame", in_ship(0.5));
    assert!(r.row(2.0, "Bo").host);
    // No owner known: nobody without a `by` is the host.
    r.say(3.0, &json!({"op":"room"}));
    r.say(
        3.0,
        &json!({"op":"state","member":"Bo","kind":"session","data":{}}),
    );
    assert!(!r.row(3.0, "Bo").host);
}

#[test]
fn the_called_target_follows_its_entry() {
    let mut r = Rig::new();
    r.snap(0.0, json!({}));
    assert!(r.team(0.0).target.is_none());
    let room = |id: &str| json!({"op":"room","owner":"9","priority":{"topic":"targets","id":id,"name":"Mara","ts":T0}});
    r.say(0.0, &room("bad_one"));
    assert_eq!(r.team(65.0).target.unwrap().age_s, 65);
    let put = |id: &str, own: bool, status: &str| json!({"op":"put","topic":"targets","own":own,"items":[{"id":id,"data":{"status":status}}]});
    let status = |r: &Rig| r.team(1.0).target.unwrap().status;
    r.say(1.0, &put("other", false, "hostile"));
    r.say(1.0, &put("bad_one", true, "hostile"));
    assert_eq!(status(&r), None);
    r.say(1.0, &put("bad_one", false, "hostile"));
    assert_eq!(status(&r), Some(TargetStatus::Hostile));
    // The room says something else changed: the status stays.
    r.say(1.0, &room("bad_one"));
    assert_eq!(status(&r), Some(TargetStatus::Hostile));
    r.say(1.0, &put("bad_one", false, "CANARY"));
    assert_eq!(status(&r), None);
    r.say(1.0, &put("bad_one", false, "neutral"));
    r.say(1.0, &json!({"op":"del","topic":"targets","id":"bad_one"}));
    assert_eq!(status(&r), None);
    r.say(1.0, &room("has space"));
    assert!(r.team(1.0).target.is_none());
}

#[test]
fn order_of_party_and_fleet() {
    let mut r = Rig::new();
    r.snap(0.0, json!({}));
    r.state(0.0, "Zed", "1", "frame", in_ship(0.9));
    r.state(0.0, "Ann", "2", "frame", on_foot(50.0));
    r.state(0.0, "Bo", "3", "frame", in_ship(0.2));
    r.state(0.0, "Cy", "4", "frame", with_life(0.0, "dead", 1.0));
    r.state(0.0, "Dee", "5", "frame", with_life(0.0, "downed", 1.0));
    r.state(0.0, "Eli", "6", "frame", in_ship(9.0));
    r.state(0.0, "Flo", "7", "frame", json!({"shared":["location"]}));
    r.state(0.0, "Aaa", "8", "session", json!({}));
    r.say(0.0, &json!({"op":"bye","member":"Aaa"}));
    let t = r.team(0.0);
    let party: Vec<&str> = t.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        party,
        ["Dee", "Cy", "Zed", "Ann", "Bo", "Eli", "Flo", "Aaa"]
    );
    let fleet: Vec<&str> = t
        .fleet
        .iter()
        .map(|i| t.members[usize::from(*i)].name.as_str())
        .collect();
    assert_eq!(
        fleet,
        ["Dee", "Cy", "Bo", "Zed", "Eli", "Ann", "Flo", "Aaa"]
    );
    // Who is down is among the twelve, whatever the name.
    for n in 0..20 {
        r.state(0.0, &format!("A{n}"), "3", "frame", in_ship(0.9));
    }
    r.state(0.0, "Zz", "3", "frame", on_foot(0.0));
    let t = r.team(0.0);
    assert_eq!(t.members.len(), SHOWN_MAX);
    assert!(t.members[..2].iter().any(|m| m.name == "Zz"));
}

#[test]
fn only_a_change_seen_live_is_a_pulse() {
    let p = |r: &Rig| {
        let p = r.book.pulses();
        (p.downs, p.deads, p.helps)
    };
    let mut r = Rig::new();
    let call = json!({"v":1,"ttl_s":120});
    // What a snap holds, and the first word of someone who joins, is no change.
    r.snap(
        0.0,
        json!({"Mara": {"frame":{"ts":T0,"data":on_foot(0.0)},"help":{"ts":T0,"data":call}},
               "Bo": kinds(&on_foot(80.0)), "Zed": kinds(&on_foot(80.0))}),
    );
    r.state(1.0, "Mara", "3", "frame", on_foot(0.0));
    r.state(1.0, "Mara", "3", "help", call.clone());
    r.state(1.0, "New", "4", "frame", on_foot(0.0));
    assert_eq!(p(&r), (0, 0, 0));
    r.state(2.0, "Bo", "5", "frame", with_life(0.0, "down", 0.0));
    r.state(3.0, "Bo", "5", "frame", with_life(0.0, "downed", 1.0));
    assert_eq!(p(&r), (1, 0, 0));
    r.state(4.0, "Bo", "5", "frame", with_life(0.0, "dead", 0.0));
    r.state(5.0, "Bo", "5", "frame", with_life(0.0, "dead", 1.0));
    r.state(5.0, "Bo", "5", "help", call.clone());
    assert_eq!(p(&r), (1, 1, 1));
    // The own row, under this name or another of the same account.
    r.state(6.0, "Zed", "1", "frame", on_foot(0.0));
    r.state(6.0, "Zed", "1", "help", call.clone());
    r.state(6.0, "Zed2", "1", "help", call);
    assert_eq!(p(&r), (1, 1, 1));
    // A new snap keeps the counters.
    r.snap(7.0, json!({}));
    assert_eq!(p(&r), (1, 1, 1));
}

#[test]
fn one_frame_at_health_zero_is_nothing() {
    let mut r = Rig::new();
    r.snap(0.0, json!({"Mara": kinds(&on_foot(80.0))}));
    r.state(1.0, "Mara", "3", "frame", on_foot(0.0));
    assert_eq!(r.row(1.0, "Mara").life, None);
    r.state(2.0, "Mara", "3", "frame", on_foot(80.0));
    assert_eq!(r.row(2.0, "Mara").life, None);
    assert_eq!(r.book.pulses().downs, 0);
    // It holds: down since the first frame at 0, told once.
    r.state(3.0, "Mara", "3", "frame", on_foot(0.0));
    r.state(4.0, "Mara", "3", "frame", on_foot(0.0));
    r.state(5.0, "Mara", "3", "frame", on_foot(0.0));
    let m = r.row(5.0, "Mara");
    assert_eq!((m.life, m.life_age_s), (Some(Life::Down), Some(2)));
    assert_eq!(r.book.pulses().downs, 1);
}

#[test]
fn a_member_cannot_keep_the_alert_sounding() {
    let mut r = Rig::new();
    r.snap(
        0.0,
        json!({"Mara": kinds(&on_foot(80.0)), "Bo": kinds(&on_foot(80.0))}),
    );
    let call = json!({"v":1,"ttl_s":30});
    for n in 0..10 {
        let s = 1.0 + f64::from(n) * 2.0;
        r.state(s, "Mara", "3", "frame", with_life(0.0, "down", 0.0));
        r.state(s, "Mara", "3", "help", call.clone());
        // The row still shows it.
        let m = r.row(s, "Mara");
        assert!(m.life.is_some() && m.help.is_some());
        r.state(s + 1.0, "Mara", "3", "frame", on_foot(80.0));
        r.state(s + 1.0, "Mara", "3", "help", json!({}));
        // Leaving and coming back does not start it afresh.
        r.say(s + 1.0, &json!({"op":"bye","member":"Mara"}));
        r.state(s + 1.0, "Mara", "3", "frame", on_foot(80.0));
    }
    assert_eq!((r.book.pulses().downs, r.book.pulses().helps), (1, 1));
    // Another member is heard, and Mara again later.
    r.state(21.0, "Bo", "4", "frame", with_life(0.0, "down", 0.0));
    assert_eq!(r.book.pulses().downs, 2);
    r.state(32.0, "Mara", "3", "frame", with_life(0.0, "down", 0.0));
    assert_eq!(r.book.pulses().downs, 3);
}

#[test]
fn the_link_and_what_is_kept() {
    let mut r = Rig::new();
    assert_eq!(r.book.link(), TeamLink::Connecting);
    r.snap(0.0, json!({"Mara": kinds(&in_ship(0.5))}));
    r.book.lost();
    assert_eq!(r.team(1.0).link, TeamLink::Lost);
    assert_eq!(r.row(1.0, "Mara").hull, Some(0.5));
    assert_eq!(r.row(20.0, "Mara").row, Row::Stale);
    // Connecting again keeps it until the next snap; an op before that is dropped.
    r.book.connecting();
    r.book.welcomed(Some("Zed"), None, true);
    r.state(21.0, "Mara", "3", "frame", in_ship(0.1));
    assert_eq!(r.team(21.0).link, TeamLink::Lost);
    assert_eq!(r.row(21.0, "Mara").row, Row::Stale);
    r.snap(22.0, json!({}));
    assert_eq!((r.team(22.0).link, r.team(22.0).count), (TeamLink::Live, 0));
    // Turned away (removed from the room): nothing of it is kept.
    r.snap(23.0, json!({"Mara": {}}));
    r.book.turned_away();
    assert_eq!((r.team(23.0).link, r.team(23.0).count), (TeamLink::Off, 0));
    // A relay that cannot send to a publisher.
    r.book.connecting();
    r.book.welcomed(Some("Zed"), None, false);
    r.snap(24.0, json!({"Mara": {}}));
    assert_eq!(r.team(24.0).link, TeamLink::Unsupported);
    assert_eq!(r.team(24.0).count, 0);
    // Closed: empty for good, whatever comes.
    r.book.close();
    r.book.connecting();
    r.book.welcomed(Some("Zed"), None, true);
    r.snap(25.0, json!({"Mara": {}}));
    r.book.lost();
    assert_eq!(r.team(25.0), Team::default());
}

// ---- Squads (docs/plans/specs/relay-squads.md) ------------------------------------------------

fn squad(id: &str, name: &str, kind: &str, parent: &str) -> Value {
    json!({"id": format!("s:{id}"), "exp": T0 + 600_000,
        "data": {"kind": "squad", "name": name, "type": kind, "parent": parent}})
}

fn seat(name: &str, squad: &str, lead: bool) -> Value {
    json!({"id": format!("m:{}", slug(name)), "exp": T0 + 600_000,
        "data": {"kind": "member", "name": name, "squad": squad, "lead": lead}})
}

/// A room of four with the given squads topic.
fn squad_room(entries: Value) -> Rig {
    let mut r = Rig::new();
    let mut members = json!({});
    for n in ["Zed", "Mara", "Ibis", "Juno"] {
        members[n] = kinds(&on_foot(80.0));
    }
    r.say(
        0.0,
        &json!({"op":"snap","now":T0,"room":{"owner":"9"},"members":members,
            "topics":{"squads": entries}}),
    );
    r
}

fn squad_of(t: &Team, name: &str) -> Option<String> {
    t.members
        .iter()
        .find(|m| m.name == name)
        .unwrap()
        .squad
        .clone()
}

#[test]
fn squads_in_the_fleet_views_order_with_their_members() {
    let r = squad_room(json!([
        squad("bravo", "Bravo", "flight", "alpha"),
        squad("alpha", "Alpha", "command", ""),
        squad("charlie", "Charlie", "ground", "alpha"),
        squad("able", "Able", "flight", "alpha"),
        squad("zulu", "Zulu", "logistics", ""),
        seat("Zed", "bravo", false),
        seat("Mara", "bravo", true),
        seat("Ibis", "alpha", true),
    ]));
    let t = r.team(1.0);
    let order: Vec<(&str, SquadType, Option<&str>, u8)> = t
        .squads
        .iter()
        .map(|q| (q.name.as_str(), q.kind, q.parent.as_deref(), q.depth))
        .collect();
    assert_eq!(
        order,
        [
            ("Alpha", SquadType::Command, None, 0),
            ("Able", SquadType::Flight, Some("alpha"), 1),
            ("Bravo", SquadType::Flight, Some("alpha"), 1),
            ("Charlie", SquadType::Ground, Some("alpha"), 1),
            ("Zulu", SquadType::Logistics, None, 0),
        ]
    );
    assert_eq!(t.my_squad.as_deref(), Some("bravo"));
    assert_eq!(squad_of(&t, "Mara").as_deref(), Some("bravo"));
    assert_eq!(squad_of(&t, "Juno"), None);
    let lead = |n: &str| t.members.iter().find(|m| m.name == n).unwrap().lead;
    assert!(lead("Mara") && lead("Ibis") && !lead("Zed"));
    // The wire form names the type `type`.
    let text = serde_json::to_string(&t.squads[0]).unwrap();
    assert!(text.contains(r#""type":"command""#), "{text}");
    assert!(format!("{t:?}").contains("5 squads"));
}

/// 20 in the room, 12 rows: a squad's number and its lead come from the whole room.
#[test]
fn a_squad_is_counted_before_the_rows_are_cut() {
    let mut r = Rig::new();
    let mut members = json!({"Zed": kinds(&on_foot(80.0))});
    let mut topic = vec![
        squad("alpha", "Alpha", "flight", ""),
        squad("bravo", "Bravo", "flight", ""),
        squad("empty", "Empty", "flight", ""),
        seat("Zed", "alpha", false),
        seat("Nobody here", "alpha", false),
    ];
    for i in 0..19 {
        let name = format!("Pilot {i:02}");
        members[&name] = kinds(&on_foot(80.0));
        let to = if i < 5 { "alpha" } else { "bravo" };
        topic.push(seat(&name, to, i == 18));
    }
    r.say(
        0.0,
        &json!({"op":"snap","now":T0,"room":{"owner":"9"},"members":members,
            "topics":{"squads": topic}}),
    );
    let t = r.team(1.0);
    assert_eq!((t.count, t.members.len()), (20, SHOWN_MAX));
    assert!(t.members.iter().all(|m| m.name != "Pilot 18"));
    let told: Vec<(&str, Option<u32>, Option<&str>)> = t
        .squads
        .iter()
        .map(|q| (q.id.as_str(), q.members, q.lead.as_deref()))
        .collect();
    assert_eq!(
        told,
        [
            ("alpha", Some(6), None),
            ("bravo", Some(14), Some("Pilot 18")),
            ("empty", Some(0), None),
        ]
    );
}

#[test]
fn broken_squad_data_puts_a_member_in_no_squad() {
    let big = "x".repeat(SQUAD_ENTRY_MAX);
    let r = squad_room(json!([
        // Unknown type: flight. No name, an empty name, data not an object, too large: skipped.
        squad("a", "  Alpha \u{202E}team\u{0007}   one  ", "navy", ""),
        squad("noname", "", "command", ""),
        {"id": "s:none", "data": {"type": "ground"}},
        {"id": "s:str", "data": "Alpha"},
        {"id": "s:big", "data": {"name": "Big", "pad": big}},
        {"id": "s:", "data": {"name": "Empty id"}},
        {"id": "s:bad id!", "data": {"name": "Bad id"}},
        // Missing parent, itself, a loop: top level.
        squad("orphan", "Orphan", "flight", "gone"),
        squad("self", "Self", "flight", "self"),
        squad("loop1", "Loop one", "flight", "loop2"),
        squad("loop2", "Loop two", "flight", "loop1"),
        // Seats: to a squad that is not there; with a wrong type; and for someone away.
        seat("Zed", "gone", false),
        {"id": "m:mara", "data": {"name": "Mara", "squad": 7}},
        {"id": "m:ibis", "data": {"name": "Ibis", "squad": "a", "lead": "yes"}},
        seat("Nobody here", "a", true),
        // Expired by the relay clock.
        {"id": "s:old", "exp": T0 - 1, "data": {"name": "Old"}},
        // Own entries are not shared ones.
        {"id": "s:own", "own": true, "data": {"name": "Own"}},
    ]));
    let t = r.team(1.0);
    let names: Vec<&str> = t.squads.iter().map(|q| q.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Alpha \u{FFFD}team one",
            "Loop one",
            "Loop two",
            "Orphan",
            "Self"
        ]
    );
    assert_eq!(t.squads[0].kind, SquadType::Flight);
    assert!(t.squads.iter().all(|q| q.parent.is_none() && q.depth == 0));
    assert_eq!(squad_of(&t, "Zed"), None);
    assert_eq!(squad_of(&t, "Mara"), None);
    assert_eq!(squad_of(&t, "Ibis").as_deref(), Some("a"));
    assert!(!t.members.iter().any(|m| m.lead), "lead only from true");
    assert_eq!(t.my_squad, None);
    // A name cut at 40 characters.
    let r = squad_room(json!([squad("a", &"é".repeat(60), "flight", "")]));
    assert_eq!(r.team(0.0).squads[0].name.chars().count(), SQUAD_NAME_MAX);
    // A topic of the wrong shape, or none: no squads, the team as ever.
    for topic in [json!({"x": 1}), json!("squads"), json!([1, 2, null])] {
        let r = squad_room(topic);
        let t = r.team(0.0);
        assert!(t.squads.is_empty() && t.members.len() == 4);
    }
}

#[test]
fn a_member_in_two_squads_sits_where_the_relay_page_put_them() {
    let r = squad_room(json!([
        squad("a", "Alpha", "flight", ""),
        squad("b", "Bravo", "flight", ""),
        {"id": "m:0-mara", "data": {"name": "Mara", "squad": "a"}},
        {"id": "m:mara", "data": {"name": "Mara", "squad": "b"}},
        {"id": "m:z-ibis", "data": {"name": "Ibis", "squad": "b"}},
        {"id": "m:y-ibis", "data": {"name": " Ibis ", "squad": "a"}},
        seat("Juno", "a", true),
        seat("Zed", "a", true),
    ]));
    let t = r.team(0.0);
    assert_eq!(
        squad_of(&t, "Mara").as_deref(),
        Some("b"),
        "the page's own id"
    );
    assert_eq!(
        squad_of(&t, "Ibis").as_deref(),
        Some("a"),
        "else the smallest id"
    );
    // One lead a squad, the first by name.
    let leads: Vec<&str> = t
        .members
        .iter()
        .filter(|m| m.lead)
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(leads, ["Juno"]);
}

#[test]
fn squads_follow_puts_dels_and_caps() {
    let mut list: Vec<Value> = (0..40)
        .map(|i| squad(&format!("q{i:02}"), &format!("Squad {i:02}"), "flight", ""))
        .collect();
    list.extend((0..200).map(|i| seat(&format!("Away {i}"), "q00", false)));
    list.push(seat("Zed", "q20", false));
    list.push(seat("Mara", "q01", false));
    let mut r = squad_room(Value::Array(list));
    let t = r.team(0.0);
    assert_eq!(t.squads.len(), SQUADS_SHOWN);
    assert_eq!(r.book.squads.len(), SQUADS_HELD);
    assert_eq!(r.book.seats.len(), SEATS_HELD);
    // Squad 20 is held but not shown; the seats past the cap were not taken.
    assert_eq!(t.my_squad, None);
    assert_eq!(squad_of(&t, "Mara"), None);
    // A del frees a place; a put fills it, changes a squad whole, seats a member.
    r.say(1.0, &json!({"op":"del","topic":"squads","id":"s:q00"}));
    r.say(1.0, &json!({"op":"del","topic":"squads","id":"m:away-0"}));
    r.say(
        1.0,
        &json!({"op":"put","topic":"squads","items":[
            squad("new", "New", "command", ""), seat("Mara", "new", true),
            squad("q01", "Renamed", "support", "new")]}),
    );
    let t = r.team(1.0);
    assert_eq!(t.squads[0].name, "New");
    assert_eq!(
        (t.squads[1].name.as_str(), t.squads[1].depth),
        ("Renamed", 1)
    );
    assert_eq!(squad_of(&t, "Mara").as_deref(), Some("new"));
    // A put that cannot be read takes the old one away.
    r.say(
        2.0,
        &json!({"op":"put","topic":"squads","id":"s:new","items":[{"id":"s:new","data":{"name":""}}]}),
    );
    let t = r.team(2.0);
    assert!(t.squads.iter().all(|q| q.id != "new"));
    assert_eq!(squad_of(&t, "Mara"), None);
    // Entries run out by the relay clock.
    assert!(r.team(700.0).squads.is_empty());
    // Another topic's entries change nothing.
    r.say(
        3.0,
        &json!({"op":"put","topic":"targets","items":[squad("x", "X", "flight", "")]}),
    );
    assert!(r.team(3.0).squads.iter().all(|q| q.id != "x"));
}

#[test]
fn a_stuffed_squads_topic_keeps_only_the_allowlist() {
    let r = squad_room(json!([
        {"id": "s:a", "by": "CANARY-by", "name": "CANARY-author",
            "data": {"kind": "CANARY-kind", "name": "Alpha", "type": "command", "parent": "", "note": "CANARY-note", "orders": ["CANARY-order"]}},
        {"id": "m:zed", "data": {"name": "Zed", "squad": "a", "lead": true, "role": "CANARY-role"}},
        {"id": "x:CANARY", "data": {"name": "CANARY-other"}},
    ]));
    let t = r.team(0.0);
    let text = serde_json::to_string(&t).unwrap();
    assert!(!text.contains("CANARY"), "{text}");
    assert_eq!(t.my_squad.as_deref(), Some("a"));
    let dump = format!("{t:?} {:?} {:?}", t.squads[0], r.book);
    assert!(!dump.contains("Alpha"), "{dump}");
}
