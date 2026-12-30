//! Made-up sticks, product ids and binds only.

use std::collections::{BTreeMap, BTreeSet};

use super::actionmaps::{self, TableError};
use super::flight::{Input, Move, Way};
use super::gamelog::{self, Session};
use super::order::*;
use super::*;

const NAMES: [&str; 8] = [
    "Example Grip Left",
    "Example Grip Right",
    "Example Pedals",
    "Example Button Box",
    "Example Throttle",
    "Example Wheel",
    "Example Panel A",
    "Example Panel B",
];

fn guid(n: usize) -> String {
    format!("{n:04X}1D50-0000-0000-0000-504944564944")
}

fn product(n: usize) -> String {
    format!("{}  {{{}}}", NAMES[n], guid(n))
}

fn stick(n: usize) -> Stick {
    Stick::parse(&product(n)).unwrap()
}

/// A controls file: `sticks[i]` is in slot i+1; `binds[i]` are the binds of slot i+1.
fn xml(sticks: &[Option<usize>], binds: &[Vec<String>]) -> String {
    let mut s = String::from(
        "<ActionMaps>\r\n <ActionProfiles version=\"1\" optionsVersion=\"2\" rebindVersion=\"2\" profileName=\"default\">\r\n  \
         <options type=\"keyboard\" instance=\"1\" Product=\"Example Keyboard  {6F1D2B61-D5A0-11CF-BFC7-444553540000}\"/>\r\n",
    );
    for (i, p) in sticks.iter().enumerate() {
        match p {
            Some(p) => s.push_str(&format!(
                "  <options type=\"joystick\" instance=\"{}\" Product=\"{}\">\r\n   <flight_view exponent=\"1\"/>\r\n  </options>\r\n",
                i + 1,
                product(*p)
            )),
            None => s.push_str(&format!(
                "  <options type=\"joystick\" instance=\"{}\"/>\r\n",
                i + 1
            )),
        }
    }
    s.push_str("  <actionmap name=\"seat_general\">\r\n");
    for (i, b) in binds.iter().enumerate() {
        for action in b {
            s.push_str(&format!(
                "   <action name=\"{action}\">\r\n    <rebind input=\"kb1_x\"/>\r\n    <rebind input=\"js{n}_button1\"/>\r\n    <rebind input=\"js{n}_ \"/>\r\n   </action>\r\n",
                n = i + 1
            ));
        }
    }
    s.push_str("  </actionmap>\r\n </ActionProfiles>\r\n</ActionMaps>\r\n");
    s
}

/// The binds of stick `n`: `many` made-up actions of its own.
fn binds(n: usize, many: usize) -> Vec<String> {
    (0..many).map(|i| format!("v_example_{n}_{i}")).collect()
}

const START: i64 = 1_800_000_000_000;

fn session(sticks: &[usize]) -> Session {
    Session {
        start_ms: START,
        end_ms: START + 3_600_000,
        sticks: sticks
            .iter()
            .enumerate()
            .map(|(i, n)| (i as u32 + 1, stick(*n)))
            .collect(),
    }
}

/// The game runs, has `sticks` in its slots, and saved its file in this session with the binds
/// of `held[i]` in slot i+1.
fn facts(sticks: &[usize], held: &[usize]) -> Facts {
    let names: Vec<_> = sticks.iter().map(|n| Some(*n)).collect();
    let b: Vec<_> = held.iter().map(|n| binds(*n, 10 + n)).collect();
    Facts {
        table: Some(actionmaps::parse(xml(&names, &b).as_bytes())),
        table_ms: Some(START + 60_000),
        session: Some(session(sticks)),
        running: true,
        saved: None,
    }
}

fn saved(sticks: &[usize]) -> Saved {
    save(&facts(sticks, sticks), 1_800_000_000).unwrap()
}

/// `sticks` now and the order 0, 1, 2, ... saved, the binds not moved.
fn moved(sticks: &[usize]) -> Facts {
    let before: Vec<usize> = (0..sticks.len()).collect();
    Facts {
        saved: Some(saved(&before)),
        ..facts(sticks, &before)
    }
}

// --------------------------------------------------------------------------------------
// The files
// --------------------------------------------------------------------------------------

#[test]
fn a_stick_is_a_name_and_a_product_id() {
    let s = Stick::parse(" Example  Grip\tLeft  {00011d50-0000-0000-0000-504944564944} ").unwrap();
    assert_eq!(s.name, "Example Grip Left");
    assert_eq!(s.guid, guid(1));
    // No GUID, or something else in braces: all of it is the name.
    for name in [
        "Example Grip",
        "Grip {left}",
        "Grip }{",
        "{x}",
        "Grüße 操縦桿 <&>",
    ] {
        assert_eq!(
            Stick::parse(name),
            Some(Stick {
                name: name.into(),
                guid: String::new()
            })
        );
    }
    assert_eq!(Stick::parse("  \t "), None);
    assert_eq!(Stick::parse("a\u{0}b\u{7}c").unwrap().name, "a b c");
    assert_eq!(Stick::parse(&"x".repeat(5000)).unwrap().name.len(), 120);
}

#[test]
fn reads_slots_and_counts_binds() {
    let t = actionmaps::parse(
        xml(
            &[Some(0), Some(1), None],
            &[binds(0, 4), binds(1, 2), vec![]],
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(
        t.sticks,
        BTreeMap::from([(1, stick(0)), (2, stick(1))]),
        "a slot without a product has no stick"
    );
    assert_eq!(
        t.counts,
        BTreeMap::from([(1, 4), (2, 2)]),
        "cleared binds and other devices do not count"
    );
    assert_eq!(t.marks[&1].len(), 4);
}

#[test]
fn reads_entities_and_odd_characters() {
    let x = "<?xml version=\"1.0\"?><!-- c --><ActionMaps><ActionProfiles profileName=\"default\">\
        <options type=\"joystick\" instance=\"3\" Product=\"A &amp; B &lt;&#x41;&gt; &quot;Ü&quot;\"/>\
        <actionmap name=\"m\"><action name=\"a\"><rebind input=\"js3_rctrl+button7\" multiTap=\"2\"/>\
        <rebind input=\"js0_x\"/><rebind input=\"js99_x\"/><rebind input=\"jsx_1\"/><rebind input=\"js\"/>\
        <rebind/></action></actionmap></ActionProfiles></ActionMaps>";
    for text in [x.to_owned(), format!("\u{feff}{x}")] {
        let t = actionmaps::parse(text.as_bytes()).unwrap();
        assert_eq!(t.sticks[&3].name, "A & B <A> \"Ü\"");
        assert_eq!(t.counts, BTreeMap::from([(3, 1)]));
    }
}

#[test]
fn the_same_product_twice_is_kept_twice() {
    let t = actionmaps::parse(xml(&[Some(0), Some(0)], &[]).as_bytes()).unwrap();
    assert_eq!(t.sticks.len(), 2);
    assert_eq!(t.sticks[&1], t.sticks[&2]);
}

#[test]
fn picks_the_default_profile_or_none() {
    let p = |name: &str, n: usize| {
        format!(
            "<ActionProfiles profileName=\"{name}\"><options type=\"joystick\" instance=\"1\" Product=\"{}\"/></ActionProfiles>",
            product(n)
        )
    };
    let doc = |b: String| actionmaps::parse(format!("<ActionMaps>{b}</ActionMaps>").as_bytes());
    let t = doc(p("other", 0) + &p("default", 1)).unwrap();
    assert_eq!(t.sticks[&1], stick(1));
    // One alone, whatever its name.
    assert_eq!(doc(p("mine", 2)).unwrap().sticks[&1], stick(2));
    assert_eq!(doc(p("a", 0) + &p("b", 1)), Err(TableError::Profiles));
    assert_eq!(
        doc(p("default", 0) + &p("default", 1)),
        Err(TableError::Profiles)
    );
}

#[test]
fn refuses_what_is_not_the_games_file() {
    let good = xml(&[Some(0)], &[binds(0, 2)]);
    let opt = |i: &str| {
        format!(
            "<ActionMaps><ActionProfiles><options type=\"joystick\"{i}/></ActionProfiles></ActionMaps>"
        )
    };
    let twice = "<ActionMaps><ActionProfiles><options type=\"joystick\" instance=\"1\"/>\
                 <options type=\"joystick\" instance=\"1\"/></ActionProfiles></ActionMaps>";
    let xxe = "<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///etc/hostname\">]><ActionMaps><ActionProfiles>\
               <options type=\"joystick\" instance=\"1\" Product=\"&x;\"/></ActionProfiles></ActionMaps>";
    let laughs =
        "<!DOCTYPE a [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]><ActionMaps/>";
    for bad in [
        String::new(),
        "not xml".into(),
        "<ActionMaps>".into(),
        "<ActionMaps/>".into(),
        "<Other><ActionProfiles/></Other>".into(),
        good[..good.len() / 2].into(),
        good.replace("</action>", ""),
        "<ActionMaps><ActionProfiles a=\"&nope;\"/></ActionMaps>".into(),
        opt(""),
        opt(" instance=\"0\""),
        opt(" instance=\"-1\""),
        opt(" instance=\"+1\""),
        opt(" instance=\"65\""),
        opt(" instance=\"99999999999\""),
        twice.into(),
        xxe.into(),
        laughs.into(),
    ] {
        assert_eq!(
            actionmaps::parse(bad.as_bytes()),
            Err(TableError::Unreadable),
            "{bad}"
        );
    }
    assert_eq!(
        actionmaps::parse(b"<ActionMaps>\xff\xfe</ActionMaps>"),
        Err(TableError::Unreadable)
    );
}

/// A file made to hurt ends in an answer, not in a crash or a long wait.
#[test]
fn a_deep_or_wide_file_is_answered() {
    let deep = format!("<ActionMaps>{}", "<a>".repeat(300_000));
    assert!(actionmaps::parse(deep.as_bytes()).is_err());
    let wide = format!("<ActionMaps>{}</ActionMaps>", "<a/>".repeat(500_000));
    assert!(actionmaps::parse(wide.as_bytes()).is_err());
}

// --------------------------------------------------------------------------------------
// What moves the ship
// --------------------------------------------------------------------------------------

/// The controls on sticks per move, of a file with `sticks` in slots 1, 2, ..., `extra` beside
/// them and `binds` (action, input) in the map of flying.
fn fly(sticks: &[usize], extra: &str, binds: &[(&str, &str)]) -> Vec<(Move, Vec<Input>)> {
    let mut s = String::from("<ActionMaps><ActionProfiles profileName=\"default\">");
    for (i, n) in sticks.iter().enumerate() {
        s += &format!(
            "<options type=\"joystick\" instance=\"{}\" Product=\"{}\"/>",
            i + 1,
            product(*n)
        );
    }
    s += extra;
    s += "<actionmap name=\"spaceship_movement\">";
    for (action, input) in binds {
        s += &format!("<action name=\"{action}\"><rebind input=\"{input}\"/></action>");
    }
    s += "</actionmap></ActionProfiles></ActionMaps>";
    flight_of(&s)
}

fn flight_of(xml: &str) -> Vec<(Move, Vec<Input>)> {
    let t = actionmaps::parse(xml.as_bytes()).unwrap();
    assert_eq!(t.flight.len(), 6);
    t.flight.into_iter().map(|r| (r.mv, r.inputs)).collect()
}

fn on(slot: u32, input: &str, way: Option<Way>, game_default: bool) -> Input {
    Input {
        slot,
        input: input.into(),
        way,
        inverted: false,
        saturation: None,
        game_default,
    }
}

fn of(all: &[(Move, Vec<Input>)], mv: Move) -> &[Input] {
    &all.iter().find(|(m, _)| *m == mv).unwrap().1
}

#[test]
fn a_file_without_the_flight_map_has_the_games_defaults() {
    let all = flight_of(&xml(&[Some(0), Some(1)], &[binds(0, 2)]));
    assert_eq!(
        all,
        [
            (Move::Pitch, vec![on(1, "y", None, true)]),
            (Move::Yaw, vec![on(1, "x", None, true)]),
            (Move::Roll, vec![on(1, "rotz", None, true)]),
            (
                Move::StrafeLateral,
                vec![
                    on(1, "hat1_left", Some(Way::Low), true),
                    on(1, "hat1_right", Some(Way::High), true)
                ]
            ),
            (
                Move::StrafeVertical,
                vec![
                    on(1, "button10", Some(Way::Low), true),
                    on(1, "button9", Some(Way::High), true)
                ]
            ),
            (Move::Throttle, vec![]),
        ]
    );
}

#[test]
fn a_player_without_a_stick_has_none_of_them() {
    for (_, inputs) in fly(
        &[],
        "",
        &[("v_pitch_up", "kb1_i"), ("v_yaw", "gp1_thumblx")],
    ) {
        assert!(inputs.is_empty(), "{inputs:?}");
    }
    // Slots without a stick, as the game writes them.
    for (_, inputs) in flight_of(&xml(&[None, None], &[])) {
        assert!(inputs.is_empty(), "{inputs:?}");
    }
}

#[test]
fn rebinds_on_several_sticks_replace_the_defaults() {
    let all = fly(
        &[0, 1, 2],
        "",
        &[
            ("v_pitch", "js2_y"),
            ("v_yaw", "js3_RotZ"),
            ("v_roll", "js1_ "),
            ("v_strafe_lateral", "js2_x"),
            ("v_strafe_left", "js2_ "),
            ("v_strafe_right", "js2_ "),
            ("v_strafe_vertical", "js3_slider2"),
            ("v_strafe_longitudinal", "js2_button3+z"),
            ("v_strafe_forward", "js3_button4"),
            // Not a stick: the game's own default stays beside it.
            ("v_strafe_up", "kb1_r"),
        ],
    );
    assert_eq!(of(&all, Move::Pitch), [on(2, "y", None, false)]);
    assert_eq!(of(&all, Move::Yaw), [on(3, "rotz", None, false)]);
    assert_eq!(of(&all, Move::Roll), [], "cleared, not the default");
    assert_eq!(of(&all, Move::StrafeLateral), [on(2, "x", None, false)]);
    assert_eq!(
        of(&all, Move::StrafeVertical),
        [
            on(3, "slider2", None, false),
            on(1, "button10", Some(Way::Low), true),
            on(1, "button9", Some(Way::High), true)
        ]
    );
    assert_eq!(
        of(&all, Move::Throttle),
        [
            on(2, "button3+z", None, false),
            on(3, "button4", Some(Way::High), false)
        ]
    );
}

#[test]
fn a_default_stays_beside_another_move_on_its_control() {
    let all = fly(
        &[0, 1],
        "",
        &[
            ("v_strafe_lateral", "js1_x"),
            ("v_afterburner", "js1_button9"),
        ],
    );
    assert_eq!(of(&all, Move::Yaw), [on(1, "x", None, true)]);
    assert_eq!(of(&all, Move::StrafeLateral)[0], on(1, "x", None, false));
    assert_eq!(
        of(&all, Move::StrafeVertical),
        [
            on(1, "button10", Some(Way::Low), true),
            on(1, "button9", Some(Way::High), true)
        ]
    );
    // Gone only when the game wrote down that it was cleared.
    let all = fly(
        &[0, 1],
        "",
        &[("v_strafe_lateral", "js1_x"), ("v_yaw", "js1_ ")],
    );
    assert_eq!(of(&all, Move::Yaw), []);
}

#[test]
fn an_axis_is_inverted_for_its_own_slot_and_move() {
    let xml = format!(
        "<ActionMaps><ActionProfiles>\
         <options type=\"joystick\" instance=\"1\" Product=\"{}\"><flight_move_yaw invert=\"1\"/>\
         <flight_move_roll invert=\"0\"/><flight_move_strafe_lateral invert=\"1\"/></options>\
         <options type=\"joystick\" instance=\"2\" Product=\"{}\"><flight_move_pitch exponent=\"2\" invert=\"1\"/>\
         <flight_strafe_longitudinal invert=\"1\"/></options>\
         <options type=\"gamepad\" instance=\"1\"><flight_move_roll invert=\"1\"/></options>\
         <actionmap name=\"spaceship_movement\"><action name=\"v_strafe_longitudinal\">\
         <rebind input=\"js2_y\"/></action></actionmap></ActionProfiles></ActionMaps>",
        product(0),
        product(1)
    );
    let all = flight_of(&xml);
    assert!(of(&all, Move::Yaw)[0].inverted);
    assert!(of(&all, Move::Throttle)[0].inverted);
    assert!(!of(&all, Move::Pitch)[0].inverted, "that is slot 2's");
    assert!(!of(&all, Move::Roll)[0].inverted, "0, and the gamepad's");
    assert!(
        of(&all, Move::StrafeLateral).iter().all(|i| !i.inverted),
        "a hat is no axis"
    );
}

#[test]
fn saturation_goes_with_the_axis_of_that_very_stick() {
    let block = |n: usize, s: &str| {
        format!(
            "<deviceoptions name=\"{}\"><option input=\"y\" deadzone=\"0.1\"/>\
             <option input=\"X\" saturation=\"{s}\"/></deviceoptions>",
            product(n)
        )
    };
    let yaw = |extra: &str| of(&fly(&[0, 1], extra, &[]), Move::Yaw)[0].saturation;
    assert_eq!(yaw(&block(0, "0.85000002")), Some(85));
    let pitch = fly(&[0, 1], &block(0, "0.85"), &[]);
    assert_eq!(of(&pitch, Move::Pitch)[0].saturation, None);
    assert_eq!(yaw(&block(1, "0.5")), None, "another stick's");
    // A rebound axis has that of the stick in its own slot, also with a button held.
    for bind in ["js2_x", "js2_button3+x"] {
        let on2 =
            |extra: &str| of(&fly(&[0, 1], extra, &[("v_yaw", bind)]), Move::Yaw)[0].saturation;
        assert_eq!(on2(&block(1, "0.5")), Some(50), "{bind}");
        assert_eq!(on2(&block(0, "0.5")), None, "{bind}: another stick's");
    }
    // All of the travel, or nothing that makes sense.
    for s in ["1", "0", "-0.5", "NaN", "inf", "1e300", "", "half"] {
        assert_eq!(yaw(&block(0, s)), None, "{s}");
    }
    assert_eq!(
        yaw(
            "<deviceoptions/><deviceoptions name=\"Mouse\"><option input=\"x\" saturation=\"0.5\"/></deviceoptions>"
        ),
        None
    );
}

#[test]
fn odd_flight_binds_are_left_out_and_never_too_many() {
    let mut binds: Vec<(&str, &str)> = vec![
        ("v_pitch", "js99_x"),
        ("v_pitch", "js"),
        ("v_pitch", ""),
        ("", "js1_z"),
        ("v_yaw", "js1_+"),
    ];
    let many: Vec<String> = (0..500).map(|i| format!("js2_button{i}")).collect();
    binds.extend(many.iter().map(|m| ("v_roll", m.as_str())));
    let long = format!("js2_{}", "Ü".repeat(3000));
    binds.push(("v_strafe_longitudinal", &long));
    binds.push(("v_strafe_lateral", "js2_x"));
    binds.push(("v_strafe_lateral", "js2_x"));
    let all = fly(&[0, 1], "", &binds);
    assert_eq!(of(&all, Move::Pitch), [on(1, "y", None, true)]);
    assert_eq!(of(&all, Move::Yaw), [on(1, "+", None, false)]);
    assert_eq!(of(&all, Move::Roll).len(), 12);
    assert_eq!(of(&all, Move::Throttle)[0].input.chars().count(), 40);
    assert_eq!(of(&all, Move::StrafeLateral)[0], on(2, "x", None, false));
    assert!(!of(&all, Move::StrafeLateral)[1..].contains(&on(2, "x", None, false)));
}

fn log_line(sec: u32, text: &str) -> String {
    format!("<2027-01-15T08:00:{sec:02}.500Z> {text}\r\n")
}

#[test]
fn reads_the_sticks_of_the_last_start() {
    let mut log = log_line(0, "BackupNameAttachment=\" Build(1)\"");
    log += &log_line(0, "Log started on Fri Jan 15 08:00:00 2027");
    log += &log_line(4, &format!("- Connected joystick0: {}", product(1)));
    log += &log_line(4, &format!("- Connected joystick1: {}", product(0)));
    log += &log_line(5, "[Notice] <Chat> x: - Connected joystick2: Not A Stick");
    log += "- Connected joystick3: no time stamp\r\n";
    log += &log_line(6, "- Connected joystick99: Too High");
    log += &log_line(6, "- Connected joystickX: No Number");
    log += &log_line(7, "other");
    let s = gamelog::parse(log.as_bytes(), START + 9).unwrap();
    assert_eq!(s.start_ms, START + 500);
    assert_eq!(
        s.sticks,
        BTreeMap::from([(1, stick(1)), (2, stick(0))]),
        "joystick0 is slot 1"
    );
    // A second start in one file counts alone.
    log += &log_line(30, "Log started on Fri Jan 15 08:00:30 2027");
    log += &log_line(31, &format!("- Connected joystick0: {}", product(2)));
    // Still naming them: no half list.
    assert!(gamelog::parse(log.as_bytes(), 0).unwrap().sticks.is_empty());
    // A line still being written is not read.
    let cut = format!("{log}<2027-01-15T08:00:32.500Z> - Connected joystick1: Exam");
    assert!(gamelog::parse(cut.as_bytes(), 0).unwrap().sticks.is_empty());
    log += &log_line(33, "other");
    let s = gamelog::parse(log.as_bytes(), 0).unwrap();
    assert_eq!(s.sticks, BTreeMap::from([(1, stick(2))]));
    assert_eq!(s.end_ms, s.start_ms, "never ends before it starts");
}

#[test]
fn a_log_that_says_nothing_is_no_session() {
    for log in [
        &b""[..],
        b"\n\n",
        b"no stamps\nat all\n",
        b"\xff\xfe<\n",
        b"<x> y\n",
    ] {
        assert_eq!(gamelog::parse(log, 1), None);
    }
    let s = gamelog::parse(log_line(1, "hello").as_bytes(), 1).unwrap();
    assert!(s.sticks.is_empty());
}

// --------------------------------------------------------------------------------------
// The states
// --------------------------------------------------------------------------------------

fn states(r: &Report) -> Vec<RowState> {
    r.rows.iter().map(|r| r.state).collect()
}

#[test]
fn no_saved_order_yet() {
    let r = report(&facts(&[0, 1, 2], &[0, 1, 2]));
    assert_eq!(r.state, State::NoSavedOrder);
    assert!(r.can_save && r.swaps.is_empty() && r.blocks.is_empty());
    assert_eq!(states(&r), [RowState::Unchecked; 3]);
    assert_eq!(
        r.rows.iter().map(|r| r.binds).collect::<Vec<_>>(),
        [Some(10), Some(11), Some(12)]
    );
}

#[test]
fn the_same_order_matches() {
    let mut f = moved(&[0, 1, 2]);
    let r = report(&f);
    assert_eq!(r.state, State::Matches);
    assert_eq!(states(&r), [RowState::Same; 3]);
    // Older controls that agree are fine for this answer, and so is a closed game.
    f.table_ms = Some(START - 86_400_000);
    f.running = false;
    assert_eq!(report(&f).state, State::Matches);
}

#[test]
fn the_same_sticks_with_binds_elsewhere() {
    // A swap saved in an earlier session, and the sticks are back in their own slots.
    let mut f = facts(&[0, 1, 2], &[1, 0, 2]);
    f.saved = Some(saved(&[0, 1, 2]));
    let r = report(&f);
    assert_eq!(r.state, State::BindsMoved);
    assert!(r.swaps.is_empty(), "only for slots that moved");
}

#[test]
fn not_enough_data() {
    let good = moved(&[1, 0]);
    let gap = |f: Facts| {
        let r = report(&f);
        assert_eq!(r.state, State::NotEnoughData);
        assert!(r.swaps.is_empty() && !r.can_save);
        assert!(states(&r).iter().all(|s| *s == RowState::Unchecked));
        assert_eq!(save(&f, 1), None);
        let read = matches!(f.table, Some(Ok(_)));
        assert!(
            r.rows.iter().all(|x| x.binds.is_some() == read),
            "unknown is not 0"
        );
        r.gap.unwrap()
    };
    let with = |t| Facts {
        table: t,
        ..good.clone()
    };
    assert_eq!(gap(with(None)), Gap::NoControlsFile);
    assert_eq!(
        gap(with(Some(Err(TableError::Unreadable)))),
        Gap::ControlsUnreadable
    );
    assert_eq!(
        gap(with(Some(Err(TableError::Profiles)))),
        Gap::ControlsProfiles
    );
    assert_eq!(
        gap(Facts {
            session: None,
            ..good.clone()
        }),
        Gap::NoSession
    );
    assert_eq!(
        gap(Facts {
            session: Some(session(&[])),
            ..good.clone()
        }),
        Gap::NoSticks
    );
    // Changed after the last session, with the game closed (a backup put back).
    let later = Facts {
        table_ms: Some(START + 7_200_000),
        running: false,
        ..good.clone()
    };
    assert_eq!(gap(later.clone()), Gap::LogOlder);
    assert_eq!(gap(Facts::default()), Gap::NoControlsFile);
    // While the game runs, a log whose file time lags is not older.
    assert_eq!(
        report(&Facts {
            running: true,
            ..later
        })
        .gap,
        None
    );
}

#[test]
fn missing_new_and_duplicate_sticks_never_get_a_swap() {
    let with = |now: &[usize]| {
        let mut f = facts(now, now);
        f.saved = Some(saved(&[0, 1, 2]));
        let r = report(&f);
        assert!(r.swaps.is_empty(), "{now:?}");
        r
    };
    let r = with(&[1, 2]);
    assert_eq!(r.state, State::Missing);
    assert_eq!(r.missing, [(1, stick(0))]);
    assert_eq!(
        states(&r),
        [RowState::Moved, RowState::Moved, RowState::Empty]
    );
    assert_eq!(r.rows[0].was, Some(2));
    let r = with(&[0, 1]);
    assert_eq!(states(&r)[2], RowState::Missing);

    let r = with(&[3, 0, 1, 2]);
    assert_eq!(r.state, State::NewStick);
    assert_eq!(states(&r)[0], RowState::New);

    // What a replayed plug-in event does: every stick several times.
    let r = with(&[2, 1, 2, 0, 1, 0]);
    assert_eq!(r.state, State::Duplicate);
    assert!(states(&r).iter().all(|s| *s == RowState::Duplicate));
    // Twice and another one gone: twice is what to fix first.
    assert_eq!(with(&[0, 0, 1]).state, State::Duplicate);
    // One gone and one new.
    let r = with(&[0, 1, 3]);
    assert_eq!(r.state, State::Missing);
    assert_eq!(r.missing, [(3, stick(2))]);
}

#[test]
fn two_of_one_model_cannot_be_told_apart() {
    let mut f = facts(&[0, 1, 0], &[0, 1, 2]);
    f.saved = save(&facts(&[0, 0, 1], &[0, 1, 2]), 1);
    let r = report(&f);
    assert_eq!(r.state, State::Moved);
    assert!(r.blocks.contains(&Block::Twins) && r.swaps.is_empty());
    assert_eq!(
        states(&r),
        [RowState::Same, RowState::Moved, RowState::Twin]
    );
    // In the same slots as saved it matches, as far as names tell.
    let mut f = facts(&[0, 0, 1], &[0, 1, 2]);
    f.saved = save(&f, 1);
    assert_eq!(report(&f).state, State::Matches);
    // One name with two product ids is two different sticks.
    let two = |a: &str, b: &str| {
        let s = |g: &str| Stick {
            name: "Example Grip".into(),
            guid: g.into(),
        };
        let mut f = moved(&[1, 0]);
        let sticks = BTreeMap::from([(1, s(b)), (2, s(a))]);
        if let Some(Ok(t)) = &mut f.table {
            t.sticks = sticks.clone();
        }
        f.session.as_mut().unwrap().sticks = sticks;
        let saved = f.saved.as_mut().unwrap();
        for (x, g) in saved.slots.iter_mut().zip([a, b]) {
            (x.name, x.guid) = ("Example Grip".into(), g.into());
        }
        report(&f)
    };
    assert_eq!(two(&guid(1), &guid(2)).swaps, [(1, 2)]);
    assert!(two(&guid(1), &guid(1)).swaps.is_empty());
}

#[test]
fn a_swap_needs_the_running_session_to_be_saved_and_both_files_to_agree() {
    let good = moved(&[1, 0, 2]);
    assert_eq!(report(&good).swaps, [(1, 2)]);
    assert_eq!(report(&good).blocks, []);
    let blocked = |f: Facts| {
        let r = report(&f);
        assert_eq!(r.state, State::Moved);
        assert!(r.swaps.is_empty());
        r.blocks
    };
    assert_eq!(
        blocked(Facts {
            running: false,
            ..good.clone()
        }),
        [Block::GameNotRunning]
    );
    for ms in [Some(START - 1), None] {
        assert_eq!(
            blocked(Facts {
                table_ms: ms,
                ..good.clone()
            }),
            [Block::ControlsOlder]
        );
    }
    // The game has just started: its file still has the old order.
    let mut f = moved(&[0, 1, 2]);
    f.session = Some(session(&[1, 0, 2]));
    f.table_ms = Some(START - 1);
    assert_eq!(
        blocked(f.clone()),
        [Block::ControlsOlder, Block::SourcesDisagree]
    );
    assert_eq!(save(&f, 1), None, "which order would that be?");
}

/// The reason the saved order keeps marks: the sticks' names are the same before and after the
/// swap, and offering it again would undo it.
#[test]
fn after_the_swap_it_is_not_offered_again() {
    let before = moved(&[1, 0, 2]);
    assert_eq!(report(&before).state, State::Moved);
    let mut after = facts(&[1, 0, 2], &[1, 0, 2]);
    after.saved = before.saved.clone();
    let r = report(&after);
    assert_eq!(r.state, State::Followed);
    assert!(r.swaps.is_empty() && r.can_save);
    // Saved again, that is the good order.
    after.saved = save(&after, 2);
    assert_eq!(report(&after).state, State::Matches);
}

/// The game writes its own defaults of slot 1 out when it moves them: more binds than before.
#[test]
fn binds_the_game_adds_and_a_few_edits_do_not_hide_them() {
    let mut f = moved(&[1, 0, 2]);
    let Some(Ok(t)) = &mut f.table else { panic!() };
    let one = t.marks.get_mut(&1).unwrap();
    one.extend([1, 2, 3, 4, 5, 6, 7]);
    let gone: Vec<u32> = one.iter().copied().filter(|m| *m > 7).take(4).collect();
    for g in gone {
        one.remove(&g);
    }
    assert_eq!(report(&f).swaps, [(1, 2)]);
}

#[test]
fn unclear_binds_never_get_a_swap() {
    // All of them changed.
    let mut f = moved(&[1, 0]);
    let Some(Ok(t)) = &mut f.table else { panic!() };
    t.marks = BTreeMap::from([(1, (0..20).collect()), (2, (20..40).collect())]);
    assert_eq!(report(&f).blocks, [Block::BindsUnclear]);
    // The same binds on both slots.
    let mut f = moved(&[1, 0]);
    let Some(Ok(t)) = &mut f.table else { panic!() };
    let all: BTreeSet<u32> = t.marks.values().flatten().copied().collect();
    t.marks = BTreeMap::from([(1, all.clone()), (2, all)]);
    assert_eq!(report(&f).blocks, [Block::BindsUnclear]);
    // On a slot with no stick (a swap saved while sticks were there twice).
    let mut f = moved(&[1, 0]);
    let Some(Ok(t)) = &mut f.table else { panic!() };
    let one = t.marks.remove(&1).unwrap();
    t.marks.insert(7, one);
    assert_eq!(report(&f).blocks, [Block::BindsUnclear]);
    // Too few binds to find again.
    let few = |now: &[usize]| {
        let names: Vec<_> = now.iter().map(|n| Some(*n)).collect();
        Facts {
            table: Some(actionmaps::parse(
                xml(&names, &[binds(0, 2), binds(1, 1)]).as_bytes(),
            )),
            ..facts(now, now)
        }
    };
    let mut f = few(&[1, 0]);
    f.saved = save(&few(&[0, 1]), 1);
    assert_eq!(report(&f).blocks, [Block::TooFewBinds]);
}

/// A button box without binds trades places with a stick: the stick's binds tell enough.
#[test]
fn a_stick_without_binds_is_worked_out_from_the_others() {
    let f = |now: &[usize], held: &[usize]| {
        let names: Vec<_> = now.iter().map(|n| Some(*n)).collect();
        let b: Vec<_> = held
            .iter()
            .map(|n| binds(*n, if *n == 0 { 0 } else { 9 }))
            .collect();
        Facts {
            table: Some(actionmaps::parse(xml(&names, &b).as_bytes())),
            ..facts(now, now)
        }
    };
    let good = save(&f(&[0, 1, 2], &[0, 1, 2]), 1);
    let mut now = f(&[1, 2, 0], &[0, 1, 2]);
    now.saved = good.clone();
    assert_eq!(report(&now).swaps.len(), 2);
    let mut done = f(&[1, 2, 0], &[1, 2, 0]);
    done.saved = good;
    assert_eq!(report(&done).state, State::Followed);
}

#[test]
fn binds_on_a_slot_without_a_stick_are_shown() {
    let mut f = moved(&[0, 1]);
    let Some(Ok(t)) = &mut f.table else { panic!() };
    t.counts.insert(7, 40);
    let r = report(&f);
    assert_eq!((r.rows[2].slot, r.rows[2].state), (7, RowState::BindsOnly));
}

// --------------------------------------------------------------------------------------
// The swaps
// --------------------------------------------------------------------------------------

/// The console command as the game does it: the binds of two slots trade places.
fn game_swaps(held: &mut [usize], line: &str) {
    let args = line.strip_prefix("pp_resortdevices joystick ").unwrap();
    let (a, b) = args.split_once(' ').unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    assert!(a < b, "{line}");
    held.swap(a - 1, b - 1);
}

/// xorshift: the same permutations every run.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn permutation(&mut self, n: usize) -> Vec<usize> {
        let mut p: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            p.swap(i, self.below(i + 1));
        }
        p
    }
}

/// Every order of up to 6 sticks one, two, ... swaps away from the start, by trying them all.
fn distances(n: usize) -> BTreeMap<Vec<usize>, usize> {
    let start: Vec<usize> = (0..n).collect();
    let mut dist = BTreeMap::from([(start.clone(), 0)]);
    let mut todo = std::collections::VecDeque::from([start]);
    while let Some(p) = todo.pop_front() {
        let d = dist[&p];
        for a in 0..n {
            for b in a + 1..n {
                let mut q = p.clone();
                q.swap(a, b);
                if !dist.contains_key(&q) {
                    dist.insert(q.clone(), d + 1);
                    todo.push_back(q);
                }
            }
        }
    }
    dist
}

/// From the files to the console lines and back: after them every stick has the binds it had in
/// the saved order, with the fewest swaps there can be (compared with trying them all).
#[test]
fn the_swaps_give_every_stick_its_binds_back_with_the_fewest_lines() {
    let mut rng = Rng(0x5EED_1234_5678_9ABC);
    for n in 2..=6 {
        let dist = distances(n);
        for _ in 0..60 {
            let now = rng.permutation(n);
            let r = report(&moved(&now));
            let mut held: Vec<usize> = (0..n).collect();
            for s in &r.swaps {
                game_swaps(&mut held, &command(*s));
            }
            assert_eq!(held, now, "each slot holds the binds of the stick in it");
            assert_eq!(r.swaps.len(), dist[&now], "{now:?}");
            assert!(r.swaps.len() < n);
            // And the page agrees that they are done.
            let mut after = facts(&now, &held);
            after.saved = Some(saved(&(0..n).collect::<Vec<_>>()));
            let want = if r.swaps.is_empty() {
                State::Matches
            } else {
                State::Followed
            };
            assert_eq!(report(&after).state, want);
        }
    }
    // Eight sticks, every slot the game has: fewest is sticks minus rings.
    for _ in 0..200 {
        let now = rng.permutation(8);
        let r = report(&moved(&now));
        let mut held: Vec<usize> = (0..8).collect();
        for s in &r.swaps {
            game_swaps(&mut held, &command(*s));
        }
        assert_eq!(held, now);
        let (mut seen, mut rings) = ([false; 8], 0);
        for i in 0..8 {
            if !seen[i] {
                rings += 1;
                let mut j = i;
                while !std::mem::replace(&mut seen[j], true) {
                    j = now[j];
                }
            }
        }
        assert_eq!(r.swaps.len(), 8 - rings);
    }
}

/// The user looks at the page after some of the lines: it names the rest, not all of them again.
#[test]
fn after_some_of_the_lines_the_rest_is_offered() {
    let mut rng = Rng(0xABCD_EF01_2345_6789);
    for _ in 0..200 {
        let now = rng.permutation(5);
        let all = report(&moved(&now)).swaps;
        let mut held: Vec<usize> = (0..5).collect();
        for (i, s) in all.iter().enumerate() {
            game_swaps(&mut held, &command(*s));
            let mut f = facts(&now, &held);
            f.saved = Some(saved(&[0, 1, 2, 3, 4]));
            assert_eq!(report(&f).swaps.len(), all.len() - i - 1);
        }
    }
}

/// With sticks in a ring of three or more, the order of the lines is what makes them right:
/// backwards they give another result. (A trade of two is the same both ways.)
#[test]
fn a_ring_needs_its_lines_in_order() {
    let now = [1, 2, 0];
    let swaps = report(&moved(&now)).swaps;
    let run = |s: Vec<(u32, u32)>| {
        let mut held = vec![0, 1, 2];
        for x in s {
            game_swaps(&mut held, &command(x));
        }
        held
    };
    assert_eq!(run(swaps.clone()), now);
    assert_ne!(run(swaps.into_iter().rev().collect()), now);
}

#[test]
fn a_saved_order_that_makes_no_sense_is_not_used() {
    let good = saved(&[0, 1]);
    assert!(good.clone().checked().is_some());
    let text = serde_json::to_string(&good).unwrap();
    assert_eq!(serde_json::from_str::<Saved>(&text).unwrap(), good);
    assert!(!text.contains("v_example"), "no bind in it");
    let with = |f: fn(&mut Saved)| {
        let mut s = good.clone();
        f(&mut s);
        s.checked()
    };
    assert_eq!(with(|s| s.schema = 2), None);
    assert_eq!(with(|s| s.slots.clear()), None);
    assert_eq!(with(|s| s.slots[0].slot = 0), None);
    assert_eq!(with(|s| s.slots[0].slot = s.slots[1].slot), None);
}

#[test]
fn the_stamp_follows_the_order_and_the_binds() {
    let a = stamp(&facts(&[0, 1], &[0, 1]));
    assert_eq!(a, stamp(&facts(&[0, 1], &[0, 1])));
    assert_ne!(a, stamp(&facts(&[1, 0], &[0, 1])));
    assert_ne!(a, stamp(&facts(&[0, 1], &[1, 0])));
}

#[test]
fn a_copy_is_good_only_with_the_saved_order_and_the_binds_at_home() {
    let s = saved(&[0, 1, 2]);
    let copy = |sticks: &[usize], held: &[usize]| {
        good_copy(&s, &facts(sticks, held).table.unwrap().unwrap())
    };
    assert!(copy(&[0, 1, 2], &[0, 1, 2]));
    assert!(!copy(&[1, 0, 2], &[0, 1, 2]), "another order");
    assert!(
        !copy(&[0, 1, 2], &[1, 0, 2]),
        "the binds of the wrong order"
    );
    assert!(!copy(&[0, 1], &[0, 1]), "a stick is missing");
}
