use super::*;

/// The notice texts of real logs (4.10.191 to 5.0.205), as the game writes them.
const REAL: [&str; 6] = [
    "Minor Injury Detected - Head - Tier 3 Treatment Required : ",
    "Minor Injury Detected - Left arm - Tier 3 Treatment Required : ",
    "Moderate Injury Detected - Right leg - Tier 2 Treatment Required : ",
    "Severe Injury Detected - Torso - Tier 1 Treatment Required : ",
    "Severe Injury Detected - Left leg - Tier 1 Treatment Required : ",
    "Moderate Injury Detected - Right arm - Tier 2 Treatment Required : ",
];

fn n(text: &str) -> Notice {
    parse_notice(text).unwrap_or_else(|| panic!("not read: {text:?}"))
}

#[test]
fn real_notices_are_read() {
    let want = [
        (Severity::Minor, Part::Head, 3),
        (Severity::Minor, Part::LeftArm, 3),
        (Severity::Moderate, Part::RightLeg, 2),
        (Severity::Severe, Part::Torso, 1),
        (Severity::Severe, Part::LeftLeg, 1),
        (Severity::Moderate, Part::RightArm, 2),
    ];
    for (text, (sev, part, tier)) in REAL.iter().zip(want) {
        let got = n(text);
        assert_eq!((got.severity, got.part, got.tier), (sev, part, Some(tier)));
    }
    let t = n(REAL[1]);
    assert_eq!(
        (t.severity_text.as_str(), t.part_text.as_str()),
        ("Minor", "Left arm")
    );
    assert_eq!(n(REAL[3]).line(), "Severe injury: torso. Tier 1 treatment");
    assert_eq!(
        n(REAL[1]).line(),
        "Minor injury: left arm. Tier 3 treatment"
    );
}

#[test]
fn spacing_case_and_the_colon_do_not_matter() {
    for text in [
        "severe injury detected - LEFT ARM - tier 1 treatment required",
        "Severe Injury Detected-Left arm-Tier 1 Treatment Required:",
        "  Severe   Injury Detected  -   Left   arm  -  Tier 1 Treatment Required  :  ",
        "Severe Injury Detected – Left arm – Tier 1 Treatment Required : ",
        "SEVERE INJURY DETECTED - LEFTARM - TIER1 TREATMENT REQUIRED",
    ] {
        let got = n(text);
        assert_eq!(
            (got.severity, got.part, got.tier),
            (Severity::Severe, Part::LeftArm, Some(1)),
            "{text:?}"
        );
    }
    // Any one digit.
    assert_eq!(
        n("Minor Injury Detected - Head - Tier 7 Treatment Required").tier,
        Some(7)
    );
    // No tier at all: still an injury.
    let t = n("Minor Injury Detected - Head");
    assert_eq!((t.part, t.tier), (Part::Head, None));
    assert_eq!(t.line(), "Minor injury: head");
}

#[test]
fn an_unknown_severity_or_part_is_kept_as_text() {
    let t = n("Critical Injury Detected - Tail - Tier 1 Treatment Required : ");
    assert_eq!(t.severity, Severity::Other);
    assert_eq!(t.severity_text, "Critical");
    assert_eq!(t.part, Part::Other);
    assert_eq!(t.part_text, "Tail");
    assert_eq!(t.line(), "Critical injury: tail. Tier 1 treatment");
    let t = n("Severe Injury Detected - Left   wing - Tier 1 Treatment Required : ");
    assert_eq!((t.part, t.part_text.as_str()), (Part::Other, "Left wing"));
}

#[test]
fn other_notices_are_not_injuries() {
    for text in [
        "Entering Armistice Zone - Combat Prohibited: ",
        "A Refinery Work Order has been Completed at Mock Station: ",
        "Injury Detected - Head - Tier 1 Treatment Required : ",
        "Very Severe Injury Detected - Head - Tier 1 Treatment Required : ",
        "Severe Injury Detected - Head - Tier 12 Treatment Required : ",
        "Severe Injury Detected - Head - Tier X Treatment Required : ",
        "Severe Injury Detected Head Tier 1",
        "Severe Injury Detected - <b>Head</b> - Tier 1 Treatment Required : ",
        "Severe Injury Detected -  - Tier 1 Treatment Required : ",
        "Severe Injury Detected - A part with a name much longer than any real one - Tier 1",
        "",
    ] {
        assert_eq!(parse_notice(text), None, "{text:?}");
    }
}

#[test]
fn the_med_bed_line_gives_its_true_parts_only() {
    // The real shape (4.10.197 and before), with a made-up actor and bed.
    let line = "[Notice] <MED BED HEAL> Actor: Test_Player (Non-Authoritative CLIENT: Test_Player) | [CEntityComponentMedBed::HandleComponentEvent:1101] | -> Perform surgery event Success, med bed name: Bed_Mock_01, vehicle name: none, head: true torso: false leftArm: true rightArm: false leftLeg: false rightLeg: TRUE [Team_ActorFeatures][Actor]";
    assert_eq!(
        healed_parts(line),
        Some(vec![Part::Head, Part::LeftArm, Part::RightLeg])
    );
    let none = line.replace("true", "false").replace("TRUE", "false");
    assert_eq!(healed_parts(&none), Some(vec![]));
    assert_eq!(healed_parts("[Notice] <MED BED HEAL> something else"), None);
    assert_eq!(healed_parts("head: true torso: true"), None);
}

#[test]
fn one_row_per_part_latest_wins_and_worst_first() {
    let mut s = Injuries::default();
    let t0 = 1_000_000;
    assert!(s.notice(n(REAL[1]), Some(t0)));
    assert!(s.notice(n(REAL[3]), Some(t0 + 1000)));
    // The same notice again soon: no news, no second row; its last time moves.
    assert!(!s.notice(n(REAL[1]), Some(t0 + 2000)));
    let v = s.view(Some(t0 + 2000));
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].part, "torso");
    assert_eq!(v[0].severity, "severe");
    assert_eq!(
        (v[1].part.as_str(), v[1].first_ms, v[1].last_ms),
        ("left_arm", Some(t0), Some(t0 + 2000))
    );
    // A new severity for a part replaces it (and is news), keeping its first time.
    assert!(s.notice(
        n("Severe Injury Detected - Left arm - Tier 1 Treatment Required : "),
        Some(t0 + 3000)
    ));
    let v = s.view(Some(t0 + 3000));
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].part.as_str(), v[0].tier), ("left_arm", Some(1)));
    assert_eq!(v[0].first_ms, Some(t0));
    let sum = s.summary(Some(t0 + 3000));
    assert_eq!(sum.text, "L ARM T1 · TORSO T1");
    assert_eq!((sum.count, sum.worst), (2, Some(Severity::Severe)));
    // The same notice again after a while is news (a new hit) but still one row.
    assert!(s.notice(
        n("Severe Injury Detected - Left arm - Tier 1 Treatment Required : "),
        Some(t0 + 3000 + AGAIN_MS + 1)
    ));
    assert_eq!(s.view(None).len(), 2);
}

#[test]
fn rows_age_out_heal_and_clear() {
    let mut s = Injuries::default();
    let t0 = 5_000_000;
    s.notice(n(REAL[0]), Some(t0));
    s.notice(n(REAL[2]), Some(t0 + 60_000));
    assert_eq!(s.summary(Some(t0 + INJURY_MAX_MS)).count, 2);
    // The head is too old now; the leg not yet.
    let sum = s.summary(Some(t0 + INJURY_MAX_MS + 1));
    assert_eq!(sum.text, "R LEG T2");
    assert_eq!(sum.worst, Some(Severity::Moderate));
    // An aged part reported again starts over (first time is the new one).
    assert!(s.notice(n(REAL[0]), Some(t0 + INJURY_MAX_MS + 2)));
    let head = s.view(Some(t0 + INJURY_MAX_MS + 2));
    let head = head.iter().find(|v| v.part == "head").unwrap();
    assert_eq!(head.first_ms, Some(t0 + INJURY_MAX_MS + 2));
    // A med bed treats the parts it marks true.
    assert!(s.heal(&[Part::RightLeg, Part::Torso]));
    assert!(!s.heal(&[Part::Torso]));
    assert_eq!(s.summary(None).text, "HEAD T3");
    assert!(s.clear());
    assert!(!s.clear());
    assert_eq!(s.summary(None), Summary::default());
}

#[test]
fn an_unknown_part_has_its_own_row_and_words() {
    let mut s = Injuries::default();
    s.notice(
        n("Critical Injury Detected - Tail - Tier 1 Treatment Required"),
        Some(1),
    );
    s.notice(
        n("Critical Injury Detected - Wing - Tier 2 Treatment Required"),
        Some(2),
    );
    s.notice(n(REAL[0]), Some(3));
    let sum = s.summary(None);
    assert_eq!(sum.text, "OTHER T1 · OTHER T2 · HEAD T3");
    assert_eq!(sum.worst, Some(Severity::Other));
    let v = s.view(None);
    assert_eq!(
        (v[0].part.as_str(), v[0].part_text.as_str()),
        ("other", "Tail")
    );
    assert_eq!(v[0].severity_text, "Critical");
}
