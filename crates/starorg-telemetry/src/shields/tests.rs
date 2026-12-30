//! Made-up ships, shields and frames.
use super::*;
use crate::frames::Snapshot;
use serde_json::{Value, json};

const T0: u64 = 1_000_000;

fn shield(name: &str, size: i64, damaged: f64, downed: f64) -> Component {
    serde_json::from_value(json!({
        "recordName": format!("EntityClassDefinition.{name}"), "category": "shields", "size": size,
        "stats": {"DamagedRegenDelay": damaged, "DownedRegenDelay": downed}
    }))
    .unwrap()
}

fn vessel(name: &str, shields: &[&str]) -> Ship {
    let shields: Vec<Value> = shields.iter().map(|s| json!({"item": s})).collect();
    serde_json::from_value(json!({
        "recordName": format!("EntityClassDefinition.{name}"), "loadout": {"shields": shields}
    }))
    .unwrap()
}

fn table() -> ShieldTable {
    ShieldTable::build(
        &[
            shield("TEST_Stock", 2, 10.0, 19.5),
            shield("TEST_Quick", 2, 5.0, 9.0),
            shield("TEST_TwinA", 2, 7.0, 13.0),
            shield("TEST_TwinB", 2, 7.1, 15.0),
            shield("TEST_Small", 1, 6.0, 12.0),
        ],
        &[
            vessel("TEST_Ship", &["TEST_Stock", "TEST_Stock"]),
            vessel("TEST_Mixed", &["TEST_Stock", "TEST_Quick"]),
            vessel("TEST_Odd", &["TEST_Stock", "TEST_Gone"]),
            vessel("TEST_Bare", &[]),
        ],
    )
    .unwrap()
}

/// A made-up ship streaming 20 frames a second.
struct Rig {
    tracker: RechargeTracker,
    table: Option<ShieldTable>,
    t: u64,
    class: &'static str,
    name: &'static str,
    seat: &'static str,
    faces: Vec<f64>,
    /// `None`: the mean of the faces.
    level: Option<f64>,
    on: Value,
    shld: &'static str,
    hit: bool,
    hull: f64,
}

impl Rig {
    fn new(faces: &[f64]) -> Self {
        let mut r = Rig {
            tracker: RechargeTracker::default(),
            table: Some(table()),
            t: T0,
            class: "TEST_Ship",
            name: "Test One",
            seat: "TEST_Ship_Seat_Pilot",
            faces: faces.to_vec(),
            level: None,
            on: json!({"shield_generators": true, "shield_emitters": true}),
            shld: "NOMINAL",
            hit: false,
            hull: 1.0,
        };
        r.run(2.0);
        r
    }

    fn step(&mut self) -> Vec<Recharge> {
        let level = self
            .level
            .unwrap_or(self.faces.iter().sum::<f64>() / self.faces.len().max(1) as f64);
        let raw = json!({
        "actor": {"state": {"seat_name": self.seat}},
        "vehicle": {"state": {
            "name": self.name, "class_name": self.class, "health": self.hull,
            "shields": {"level": level, "faces": self.faces},
            "power": self.on,
            "annunciators": {
                "shld": format!("ANNUNCIATOR_STATE_{}", self.shld),
                "hit": if self.hit { "ANNUNCIATOR_STATE_MAJOR_FLASHING" } else { "ANNUNCIATOR_STATE_NOMINAL" },
            }}}});
        self.feed(raw)
    }

    fn feed(&mut self, raw: Value) -> Vec<Recharge> {
        let f = Frame {
            seq: 1,
            received_ms: self.t,
            snapshot: Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        };
        self.t += 50;
        self.tracker.step(&f, self.table.as_ref())
    }

    /// `s` seconds of frames as they are now; the last answer.
    fn run(&mut self, s: f64) -> Vec<Recharge> {
        let mut last = Vec::new();
        for _ in 0..(s * 20.0).round() as usize {
            last = self.step();
        }
        last
    }

    /// Weapon fire on one face: the hit lamp comes on with it for a moment.
    fn hit(&mut self, face: usize, level: f64) -> Vec<Recharge> {
        self.faces[face] = level;
        self.hit = true;
        let r = self.step();
        self.hit = false;
        r
    }

    /// A clean recharge of `face` after `wait` seconds.
    fn recharge(&mut self, face: usize, wait: f64) {
        self.hit(face, 0.5);
        self.run(wait - 0.05);
        for x in [0.52, 0.8, 1.0] {
            self.faces[face] = x;
            self.step();
        }
    }
}

const NONE: Recharge = Recharge::None;

#[test]
fn a_hit_starts_that_face_and_no_other() {
    let mut r = Rig::new(&[1.0; 4]);
    // Not at once: it could still be the power going.
    assert_eq!(r.hit(1, 0.8), [NONE; 4]);
    assert_eq!(r.run(0.4), [NONE; 4]);
    assert_eq!(r.run(0.1), [NONE, Recharge::Counting(10), NONE, NONE]);
    assert_eq!(r.run(3.0), [NONE, Recharge::Counting(7), NONE, NONE]);
    // Another face has a timer of its own.
    r.hit(3, 0.9);
    assert_eq!(
        r.run(1.0),
        [NONE, Recharge::Counting(6), NONE, Recharge::Counting(9)]
    );
}

#[test]
fn another_drop_restarts_and_a_rise_ends() {
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.8);
    assert_eq!(r.run(6.0)[0], Recharge::Counting(4));
    assert_eq!(r.hit(0, 0.7)[0], Recharge::Counting(10));
    assert_eq!(r.run(2.0)[0], Recharge::Counting(8));
    r.faces[0] = 0.72;
    assert_eq!(r.step()[0], NONE);
    assert_eq!(r.run(1.0)[0], NONE);
}

#[test]
fn from_nothing_it_is_at_least_the_downed_time_then_waiting() {
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(2, 0.0);
    assert_eq!(r.run(0.5)[2], Recharge::AtLeast(19));
    assert_eq!(r.run(18.5)[2], Recharge::AtLeast(1));
    assert_eq!(r.run(0.6)[2], Recharge::Waiting);
    assert_eq!(
        r.run(30.0)[2],
        Recharge::Waiting,
        "never negative, never again"
    );
    // Something else is going on by then.
    assert_eq!(r.run(31.0)[2], NONE);
}

#[test]
fn a_damaged_face_waits_too_when_its_time_is_up() {
    let mut r = Rig::new(&[1.0]);
    r.hit(0, 0.4);
    assert_eq!(r.run(9.9)[0], Recharge::Counting(1));
    assert_eq!(r.run(0.2)[0], Recharge::Waiting);
}

#[test]
fn switched_off_shields_start_nothing() {
    for faces in [1, 4] {
        // The levels fall first, then the lamp goes dark, then the switches say so.
        let mut r = Rig::new(&vec![1.0; faces]);
        let fall = |r: &mut Rig, n: usize| {
            for _ in 0..n {
                r.faces
                    .iter_mut()
                    .for_each(|x| *x = (*x - 0.02_f64).max(0.0));
                assert!(r.step().iter().all(|x| *x == NONE), "{faces} faces");
            }
        };
        fall(&mut r, 2);
        r.shld = "OFF";
        fall(&mut r, 6);
        r.on = json!({"shield_generators": false, "shield_emitters": false});
        fall(&mut r, 60);
        assert!(r.run(60.0).iter().all(|x| *x == NONE), "0 for a minute");
        // Back on: they charge from nothing by themselves.
        r.on = json!({"shield_generators": true, "shield_emitters": true});
        r.shld = "NOMINAL";
        r.step();
        r.faces.iter_mut().for_each(|x| *x = 0.1);
        assert!(r.run(5.0).iter().all(|x| *x == NONE));
    }
}

#[test]
fn power_lost_during_a_wait_clears_it() {
    for power in [
        json!({"shield_generators": true, "shield_emitters": false}),
        json!({"shield_generators": false, "shield_emitters": true}),
        // A build that does not say.
        json!({}),
    ] {
        let mut r = Rig::new(&[1.0; 4]);
        r.hit(0, 0.5);
        assert_ne!(r.run(2.0)[0], NONE);
        let on = std::mem::replace(&mut r.on, power);
        assert_eq!(r.step()[0], NONE);
        r.on = on;
        assert_eq!(r.run(5.0)[0], NONE);
    }
}

#[test]
fn tuning_starts_nothing() {
    // Three faces give, one takes: the overall level reads full again a moment later.
    let mut r = Rig::new(&[1.0; 4]);
    for _ in 0..20 {
        for i in [0, 1, 3] {
            r.faces[i] -= 0.02;
        }
        assert_eq!(r.step(), [NONE; 4]);
    }
    r.level = Some(1.0);
    assert_eq!(r.run(3.0), [NONE; 4]);
    // 0.6 is full for these now; a hit on one still counts.
    r.level = Some(0.97);
    r.hit(0, 0.5);
    assert_eq!(r.run(1.0), [Recharge::Counting(9), NONE, NONE, NONE]);
}

#[test]
fn power_moved_between_two_faces_starts_nothing() {
    // One gives while the other is full already: only a missing sign of a hit tells.
    let mut r = Rig::new(&[1.0; 2]);
    for _ in 0..20 {
        r.faces[1] -= 0.02;
        assert_eq!(r.step(), [NONE; 2]);
    }
    assert_eq!(r.run(3.0), [NONE; 2]);
    // The same with the hit lamp lit by something else: the full level takes it back.
    let mut r = Rig::new(&[1.0; 2]);
    r.hit(1, 0.8);
    assert_ne!(r.run(1.0)[1], NONE);
    r.level = Some(1.0);
    assert_eq!(r.run(1.0)[1], NONE);
}

#[test]
fn power_moved_between_faces_under_fire_starts_nothing() {
    // The hit lamp is lit by a hit on another face; the overall level is far from full.
    for (faces, from, to, steps) in [(4, 1, 0, 1), (4, 1, 0, 10), (2, 1, 0, 1), (2, 1, 0, 10)] {
        let mut r = Rig::new(&vec![0.7; faces]);
        r.hit = true;
        r.run(0.5);
        for _ in 0..steps {
            r.faces[from] -= 0.2 / steps as f64;
            r.faces[to] += 0.2 / steps as f64;
            assert!(r.step().iter().all(|x| *x == NONE));
        }
        let after = r.run(3.0);
        assert!(after.iter().all(|x| *x == NONE), "{faces} faces, {steps}");
    }
    // To a face that recharges already.
    let mut r = Rig::new(&[0.6, 0.7, 1.0, 1.0]);
    r.hit = true;
    for _ in 0..5 {
        r.faces[0] += 0.005;
        r.step();
    }
    r.faces[0] += 0.205;
    r.faces[1] -= 0.2;
    r.step();
    assert_eq!(r.run(3.0), [NONE; 4]);
    // It ends a countdown of the face that gave.
    let mut r = Rig::new(&[0.7; 4]);
    r.hit(1, 0.6);
    assert_ne!(r.run(2.0)[1], NONE);
    r.faces[1] -= 0.2;
    r.faces[3] += 0.2;
    assert_eq!(r.step(), [NONE; 4]);
}

#[test]
fn a_hit_counts_while_another_face_recharges_by_as_much() {
    let mut r = Rig::new(&[0.5, 1.0, 1.0, 1.0]);
    // The game raises a face in every second or third frame.
    for i in 0..10 {
        r.faces[0] += 0.0095;
        if i == 5 {
            r.hit(1, 1.0 - 0.0096);
        } else {
            r.step();
        }
        r.run(0.05 * f64::from(1 + i % 2));
    }
    assert_eq!(r.step()[1], Recharge::Counting(10));
}

#[test]
fn a_collision_counts_without_the_hit_lamp() {
    let mut r = Rig::new(&[1.0; 4]);
    r.faces[0] = 0.9;
    r.hull = 0.99;
    assert_eq!(r.run(1.0)[0], Recharge::Counting(10));
}

#[test]
fn the_first_frames_of_a_ship_start_nothing() {
    let mut r = Rig::new(&[1.0; 4]);
    r.tracker = RechargeTracker::default();
    r.step();
    r.hit(0, 0.3);
    assert_eq!(r.run(5.0), [NONE; 4]);
}

#[test]
fn a_gap_a_jump_back_and_a_stop_clear_it() {
    for ms in [GAP_MS as i64 + 100, -60_000] {
        let mut r = Rig::new(&[1.0; 4]);
        r.hit(0, 0.5);
        assert_ne!(r.run(1.0)[0], NONE);
        r.t = r.t.saturating_add_signed(ms);
        assert_eq!(r.run(4.0)[0], NONE, "{ms}");
    }
    // A short one does not.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.5);
    r.run(1.0);
    r.t += 700;
    assert_eq!(r.step()[0], Recharge::Counting(9));
    r.tracker.stop();
    assert_eq!(r.step()[0], NONE);
}

#[test]
fn another_ship_seat_or_number_of_faces_clears_it() {
    let changes: [fn(&mut Rig); 4] = [
        |r| r.class = "TEST_Mixed",
        |r| r.name = "Test Two",
        |r| r.seat = "TEST_Ship_Seat_Copilot",
        |r| r.faces = vec![0.5, 1.0],
    ];
    for change in changes {
        let mut r = Rig::new(&[1.0; 4]);
        r.hit(0, 0.5);
        assert_ne!(r.run(1.0)[0], NONE);
        change(&mut r);
        assert!(r.run(4.0).iter().all(|x| *x == NONE));
    }
    // Out of the ship: no faces at all, and nothing left on the way back in.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.5);
    r.run(1.0);
    assert!(r.feed(json!({"actor": {}})).is_empty());
    assert_eq!(r.run(4.0)[0], NONE);
}

#[test]
fn without_game_data_the_first_recharge_teaches() {
    for (class, table) in [
        ("TEST_Ship", None),
        ("TEST_Mixed", Some(table())),
        ("TEST_Unknown", Some(table())),
    ] {
        let mut r = Rig::new(&[1.0; 4]);
        (r.class, r.table) = (class, table);
        r.run(2.0);
        r.hit(0, 0.5);
        assert_eq!(r.run(3.0)[0], NONE, "{class}: no number yet");
        r.run(5.0);
        r.faces[0] = 1.0;
        r.step();
        // Learned: 8.05 s. From nothing nothing is known still.
        r.hit(0, 0.5);
        assert_eq!(r.run(1.0)[0], Recharge::Counting(8), "{class}");
        r.hit(0, 0.0);
        assert_eq!(r.run(1.0)[0], NONE, "{class}");
    }
}

#[test]
fn a_measured_wait_replaces_the_stock_one_for_that_ship_only() {
    let mut r = Rig::new(&[1.0; 4]);
    r.recharge(0, 8.5);
    r.hit(1, 0.5);
    assert_eq!(r.run(0.5)[1], Recharge::Counting(8));
    // No shield of this size waits 8.5 s: the stock one's time from nothing, as an estimate.
    r.hit(2, 0.0);
    assert_eq!(r.run(0.5)[2], Recharge::Estimate(19));
    r.name = "Test Two";
    r.faces = vec![1.0; 4];
    r.run(2.0);
    r.hit(0, 0.5);
    assert_eq!(r.run(0.5)[0], Recharge::Counting(10));
}

#[test]
fn the_downed_time_is_only_taken_from_a_shield_that_fits() {
    let downed = |wait: f64| {
        let mut r = Rig::new(&[1.0; 4]);
        r.recharge(0, wait);
        r.hit(1, 0.0);
        r.run(0.5)[1]
    };
    assert_eq!(downed(10.2), Recharge::AtLeast(19), "the stock one");
    assert_eq!(downed(5.0), Recharge::AtLeast(8), "the one of 5 s");
    assert_eq!(downed(7.05), Recharge::Estimate(19), "two fit and differ");
    assert_eq!(downed(6.0), Recharge::Estimate(19), "another size");
}

#[test]
fn spoiled_and_impossible_waits_teach_nothing() {
    let next = |r: &mut Rig| {
        r.faces = vec![1.0; 4];
        r.run(2.0);
        r.hit(3, 0.5);
        r.run(0.5)[3]
    };
    // Too short and too long.
    for wait in [2.0, 15.5] {
        let mut r = Rig::new(&[1.0; 4]);
        r.recharge(0, wait);
        assert_eq!(next(&mut r), Recharge::Counting(10), "{wait}");
    }
    // Hit again: the wait counts from the last hit.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.8);
    r.run(3.0);
    r.recharge(0, 8.5);
    assert_eq!(next(&mut r), Recharge::Counting(8));
    // The power went and came back.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.5);
    r.run(3.0);
    r.shld = "OFF";
    r.step();
    r.shld = "NOMINAL";
    r.run(4.0);
    assert_eq!(next(&mut r), Recharge::Counting(10));
    // A gap.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.5);
    r.run(3.0);
    r.t += 2_000;
    r.run(3.0);
    assert_eq!(next(&mut r), Recharge::Counting(10));
    // From nothing: not the wait after a hit.
    let mut r = Rig::new(&[1.0; 4]);
    r.hit(0, 0.0);
    r.run(12.0);
    r.faces[0] = 0.1;
    r.step();
    assert_eq!(next(&mut r), Recharge::Counting(10));
}

#[test]
fn power_moved_to_a_waiting_face_teaches_nothing() {
    // From all the others alike, or from one of them, more than arrives.
    for give in [&[1, 2, 3][..], &[2][..]] {
        let mut r = Rig::new(&[1.0; 4]);
        r.hit(0, 0.5);
        r.run(6.0);
        for i in give {
            r.faces[*i] -= 0.1;
        }
        r.faces[0] += 0.05;
        assert_eq!(r.step()[0], NONE);
        r.run(5.0);
        assert!(r.tracker.learned.is_empty(), "{give:?}");
    }
}

#[test]
fn another_shield_on_the_same_ship_replaces_what_was_measured() {
    let next = |r: &mut Rig, level: f64| {
        r.faces = vec![1.0; 4];
        r.run(2.0);
        r.hit(3, level);
        let shown = r.run(0.5)[3];
        // Full again at once: not a wait of its own.
        r.faces = vec![1.0; 4];
        r.step();
        shown
    };
    let mut r = Rig::new(&[1.0; 4]);
    for _ in 0..5 {
        r.recharge(0, 10.2);
    }
    assert_eq!(next(&mut r, 0.5), Recharge::Counting(10));
    // One wait that does not fit: no number, neither after a hit nor from nothing.
    r.recharge(0, 5.0);
    assert_eq!(next(&mut r, 0.5), NONE);
    assert_eq!(next(&mut r, 0.0), NONE);
    // A second one: the new shield.
    r.recharge(0, 5.0);
    assert_eq!(next(&mut r, 0.5), Recharge::Counting(5));
    assert_eq!(next(&mut r, 0.0), Recharge::AtLeast(8));
    // One odd wait and then the usual one: nothing changed.
    r.recharge(0, 9.0);
    assert_eq!(next(&mut r, 0.5), NONE);
    r.recharge(0, 5.0);
    assert_eq!(next(&mut r, 0.5), Recharge::Counting(5));
}

#[test]
fn the_table_reads_stock_shields_and_their_waits() {
    let t = table();
    let stock = Some(Delays {
        damaged: 10.0,
        downed: 19.5,
    });
    assert_eq!(t.stock("TEST_Ship"), stock);
    assert_eq!(t.stock("test_ship"), stock);
    for none in ["TEST_Mixed", "TEST_Odd", "TEST_Bare", "TEST_Unknown", ""] {
        assert_eq!(t.stock(none), None, "{none}");
    }
    assert!(ShieldTable::build(&[], &[vessel("TEST_Ship", &["TEST_Stock"])]).is_none());
    // Two records of a class that disagree.
    let t = ShieldTable::build(
        &[shield("A", 1, 5.0, 9.0), shield("B", 1, 6.0, 9.0)],
        &[
            vessel("X", &["A"]),
            vessel("X", &["B"]),
            vessel("Y", &["A"]),
            vessel("Y", &["A"]),
        ],
    )
    .unwrap();
    assert_eq!((t.stock("X"), t.stock("Y").is_some()), (None, true));
}

/// The owner's own recordings through the tracker; prints one block per ship class. Folders and
/// files are named by the environment, never by the repo:
///
/// ```sh
/// STARORG_RECORDINGS=<folder of *.jsonl> STARORG_SHIPS=<game-ships.json> \
///   STARORG_COMPONENTS=<game-ship-components.json> \
///   cargo test --release -p starorg-telemetry --lib shields -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs recordings and game data of a real install"]
fn replay_recordings() {
    use std::collections::BTreeMap;
    use std::io::BufRead;

    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
    let read = |k: &str| -> Value {
        serde_json::from_reader(std::io::BufReader::new(
            std::fs::File::open(var(k)).unwrap(),
        ))
        .unwrap()
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let components: Vec<Component> = list(&read("STARORG_COMPONENTS")["shields"])
        .iter()
        .map(|c| {
            serde_json::from_value(json!({"recordName": c["recordName"], "size": c["size"],
                "category": "shields", "stats": {
                    "DamagedRegenDelay": c["stats"]["DamagedRegenDelay"],
                    "DownedRegenDelay": c["stats"]["DownedRegenDelay"]}}))
            .unwrap()
        })
        .collect();
    let ships: Vec<Ship> = list(&read("STARORG_SHIPS")["vehicles"])
        .iter()
        .map(|s| {
            let items: Vec<Value> = list(&s["loadout"]["shields"])
                .iter()
                .map(|i| json!({"item": i["item"]}))
                .collect();
            serde_json::from_value(
                json!({"recordName": s["recordName"], "loadout": {"shields": items}}),
            )
            .unwrap()
        })
        .collect();
    let table = ShieldTable::build(&components, &ships).unwrap();

    #[derive(Default)]
    struct Seen {
        /// Falls of a face, whatever the cause.
        falls: usize,
        started: usize,
        errors: [Vec<f64>; 2],
        /// Ended without a recharge: the shields' power, the ship or the stream went, or doubt.
        cleared: usize,
        /// Of `started`: the shields lost power within 1.5 s, or the face rose within 2 s.
        wrong: usize,
        /// Recharges 4 to 30 s after the last fall, power on throughout, that nothing announced.
        silent: usize,
    }
    /// A shown wait: its last drop, its end as predicted, from nothing, its ship.
    type Open = Option<(u64, Option<f64>, bool, String)>;

    let mut files: Vec<_> = std::fs::read_dir(var("STARORG_RECORDINGS"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        // A merge of two others, and a cut of one, would count twice.
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            !name.contains('+') && !name.contains("sample")
        })
        .collect();
    files.sort();
    // Every frame, then at the pace the app gets a live stream.
    for pace in [0, 100] {
        let mut out: BTreeMap<String, Seen> = BTreeMap::new();
        let mut tracker = RechargeTracker::default();
        for path in &files {
            tracker.stop();
            let mut open: Vec<Open> = Vec::new();
            // Per face without the tracker: its level and last fall with power on since.
            let mut plain: Vec<(f64, Option<u64>)> = Vec::new();
            let mut last = 0;
            for line in std::io::BufReader::new(std::fs::File::open(path).unwrap()).lines() {
                let Ok(v) = serde_json::from_str::<Value>(&line.unwrap()) else {
                    continue;
                };
                let (Some(t), true) = (v["t"].as_f64(), v["frame"].is_object()) else {
                    continue;
                };
                let t = (t * 1000.0) as u64;
                if t < last + pace {
                    continue;
                }
                last = t;
                let raw = v["frame"].clone();
                let frame = Frame {
                    seq: 1,
                    received_ms: t,
                    snapshot: Snapshot::from_json(&raw),
                    raw,
                    qt_floor: None,
                    qt_no_data: false,
                    guns: Vec::new(),
                };
                let before = tracker.faces.clone();
                let shown = tracker.step(&frame, Some(&table));
                let class = frame
                    .snapshot
                    .ship
                    .as_ref()
                    .and_then(|s| s.class_name.clone())
                    .unwrap_or_default();
                let power = &frame.raw["vehicle"]["state"]["power"];
                let on = power["shield_generators"] == json!(true)
                    && power["shield_emitters"] == json!(true);
                let levels = frame
                    .snapshot
                    .ship
                    .as_ref()
                    .map_or(Vec::new(), |s| s.shield_faces.clone());
                if plain.len() != levels.len() || !on {
                    plain = levels.iter().map(|x| (*x, None)).collect();
                }
                open.resize(shown.len().max(open.len()), None);
                for (i, o) in open.iter_mut().enumerate() {
                    let face = tracker.faces.get(i).copied().unwrap_or_default();
                    let was = before.get(i).copied().unwrap_or_default();
                    let timer = face.timer.filter(|w| w.shown);
                    let ends = tracker.ends(&face, &class, Some(&table)).map(|e| e.0);
                    if let (Some(x), Some(p)) = (levels.get(i), plain.get_mut(i)) {
                        let seen = out.entry(class.clone()).or_default();
                        if *x < p.0 - STEP {
                            seen.falls += 1;
                            *p = (*x, Some(t));
                        } else if *x > p.0 + STEP {
                            let wait = p.1.map_or(0, |s| t - s);
                            if o.is_none() && (4_000..=30_000).contains(&wait) {
                                seen.silent += 1;
                            }
                            *p = (*x, None);
                        }
                    }
                    if let Some(w) = timer {
                        if o.is_none() {
                            out.entry(class.clone()).or_default().started += 1;
                        }
                        *o = Some((w.since, ends, w.downed, class.clone()));
                    } else if let Some((since, end, downed, of)) = o.take() {
                        let seen = out.entry(of).or_default();
                        let rose = face.level > was.level && shown.len() == before.len() && on;
                        seen.wrong +=
                            usize::from((rose && t - since < 2_000) || (!on && t - since < 1_500));
                        match end.filter(|_| rose) {
                            Some(end) => {
                                seen.errors[usize::from(downed)].push((t as f64 - end) / 1000.0);
                            }
                            None => seen.cleared += 1,
                        }
                    }
                }
            }
            for o in open.into_iter().flatten() {
                out.entry(o.3).or_default().cleared += 1;
            }
        }
        println!("\n== at least {pace} ms between frames");
        for (class, s) in out.iter_mut().filter(|(_, s)| s.falls > 0) {
            println!(
                "{class}: falls {}, countdowns {}, ended without a recharge {}, wrong {}, \
                 recharges not announced {}",
                s.falls, s.started, s.cleared, s.wrong, s.silent
            );
            for (what, e) in ["after a hit", "from nothing"].iter().zip(&mut s.errors) {
                e.sort_by(f64::total_cmp);
                let list: Vec<String> = e.iter().map(|x| format!("{x:+.2}")).collect();
                println!(
                    "   {what}: {} recharged, late by [{}] s",
                    e.len(),
                    list.join(" ")
                );
            }
        }
        let mut learned: Vec<_> = tracker
            .learned
            .iter()
            .map(|((_, class), w)| (class.clone().unwrap_or_default(), w.all.clone()))
            .collect();
        learned.sort_by(|a, b| a.0.cmp(&b.0));
        println!("measured (last {KEEP_WAITS} per ship): {learned:.2?}");
    }
}
