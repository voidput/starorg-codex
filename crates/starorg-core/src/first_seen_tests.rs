use super::*;

/// A synthetic index: an untrusted oldest build (`1.0`), two 4.10 builds, then PTU and LIVE
/// 5.0 builds; contracts are not published for builds 1 and 3.
fn sample() -> String {
    r#"{
      "_schema": "first-seen@1",
      "_source": "test",
      "_assumptions": [],
      "builds": [
        {"build": "1.0.100.1", "version": "1.0", "channel": null, "patch": null},
        {"build": "4.10.150.2", "version": "4.10", "channel": null, "patch": null},
        {"build": "4.10.160.3", "version": "4.10", "channel": "LIVE", "patch": "4.10.0"},
        {"build": "5.0.170.4", "version": "5.0", "channel": "PTU", "patch": "5.0.0"},
        {"build": "5.0.171.5", "version": "5.0", "channel": "PTU", "patch": "5.0.0"},
        {"build": "5.0.172.6", "version": "5.0", "channel": "LIVE", "patch": "5.0.0"}
      ],
      "kinds": {
        "blueprints": {"dataset": "game-blueprints.json", "builds": [0, 1, 2, 3, 4, 5], "baseline": 0, "entries": {
          "aaaaaaaa-0000-0000-0000-000000000001": [0, 2],
          "aaaaaaaa-0000-0000-0000-000000000002": [3, 5],
          "aaaaaaaa-0000-0000-0000-000000000003": [4, null],
          "aaaaaaaa-0000-0000-0000-000000000004": [1, 2, 3]
        }},
        "contracts": {"dataset": "game-contracts.json", "builds": [2, 4, 5], "baseline": 2, "entries": {
          "cccccccc-0000-0000-0000-000000000001": [2, 2],
          "cccccccc-0000-0000-0000-000000000002": [4, 5]
        }},
        "missions": {"dataset": "x", "builds": [99], "baseline": 99, "entries": {}}
      }
    }"#
    .to_string()
}

fn index() -> Index {
    Index::parse(sample().as_bytes()).unwrap().unwrap()
}

const BP1: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const BP2: &str = "aaaaaaaa-0000-0000-0000-000000000002";
const BP3: &str = "aaaaaaaa-0000-0000-0000-000000000003";
const BP4: &str = "aaaaaaaa-0000-0000-0000-000000000004";
const C1: &str = "cccccccc-0000-0000-0000-000000000001";
const C2: &str = "cccccccc-0000-0000-0000-000000000002";

fn with_index() -> FirstSeen {
    FirstSeen {
        index: Some(index()),
        local: Local::default(),
    }
}

#[test]
fn parses_and_counts() {
    let ix = index();
    assert_eq!(ix.builds.len(), 6);
    assert_eq!(ix.len(Kind::Blueprints), 4);
    assert_eq!(ix.len(Kind::Contracts), 2);
    assert!(!ix.is_empty());
}

/// Baseline entries say "or earlier", and never with the oldest build's untrusted `1.0`:
/// the next build in version order with a real version stands in.
#[test]
fn baseline_is_at_or_before_a_real_version() {
    let a = with_index().added(Kind::Blueprints, BP1).unwrap();
    assert!(a.at_or_before);
    assert_eq!(a.version, "4.10");
    assert_eq!(a.live.as_deref(), Some("4.10.160.3"));
    assert!(!a.ptu_only);
    // Contracts' baseline is a 4.10 build with a real version.
    let c = with_index().added(Kind::Contracts, C1).unwrap();
    assert!(c.at_or_before);
    assert_eq!(c.version, "4.10");
}

#[test]
fn added_in_ptu_then_live() {
    let a = with_index().added(Kind::Blueprints, BP2).unwrap();
    assert_eq!(
        a,
        AddedIn {
            version: "5.0".into(),
            build: "5.0.170.4".into(),
            at_or_before: false,
            live: Some("5.0.172.6".into()),
            ptu_only: false,
            removed: None,
            earlier: None,
            origin: Origin::Index,
        }
    );
    let p = with_index().added(Kind::Blueprints, BP3).unwrap();
    assert!(p.ptu_only);
    assert_eq!(p.live, None);
}

#[test]
fn removed_names_the_first_build_without_it() {
    let a = with_index().added(Kind::Blueprints, BP4).unwrap();
    assert_eq!(a.version, "4.10");
    assert!(!a.at_or_before);
    assert_eq!(a.removed.as_deref(), Some("5.0.171.5"));
}

/// A contract first seen after a gap in its kind's builds may date from the gap.
#[test]
fn a_gap_in_the_kind_builds_is_said() {
    let a = with_index().added(Kind::Contracts, C2).unwrap();
    assert_eq!(a.version, "5.0");
    assert_eq!(a.build, "5.0.171.5");
    assert_eq!(a.earlier.as_deref(), Some("5.0.170.4"));
}

#[test]
fn ids_match_in_any_case_and_missing_ids_are_unknown() {
    let fs = with_index();
    assert!(fs.added(Kind::Blueprints, &BP2.to_uppercase()).is_some());
    assert!(
        fs.added(Kind::Blueprints, "ffffffff-0000-0000-0000-000000000000")
            .is_none()
    );
    // A blueprint id is not looked up among contracts.
    assert!(fs.added(Kind::Contracts, BP2).is_none());
}

#[test]
fn other_schema_is_ignored_and_bad_shapes_refused() {
    let other = sample().replace("first-seen@1", "first-seen@2");
    assert_eq!(Index::parse(other.as_bytes()), Ok(None));
    assert_eq!(Index::parse(br#"{"builds": []}"#), Ok(None));
    assert!(Index::parse(b"not json").is_err());
    for (from, to) in [
        // An entry pointing past builds[].
        (r#"[4, null]"#, r#"[40, null]"#),
        // A build the kind lists past builds[].
        (r#""builds": [2, 4, 5]"#, r#""builds": [2, 4, 50]"#),
        // A baseline that is not the kind's first build.
        (r#""baseline": 2"#, r#""baseline": 4"#),
        // An entry without its first build.
        (r#"[3, 5]"#, r#"[null, 5]"#),
        // First LIVE before the first sighting.
        (r#"[3, 5]"#, r#"[3, 1]"#),
        // A build string that is not a version.
        (r#""5.0.172.6""#, r#""<b>""#),
        // An id that is not a plain id.
        (BP1, "a<b>"),
    ] {
        let bad = sample().replace(from, to);
        assert_ne!(bad, sample(), "{from}");
        assert!(Index::parse(bad.as_bytes()).is_err(), "{from} -> {to}");
    }
    let big = vec![b' '; MAX_BYTES as usize + 1];
    assert!(Index::parse(&big).is_err());
}

fn live(b: &str) -> LocalBuild {
    LocalBuild {
        build: b.into(),
        version: short_version(b),
        channel: "LIVE".into(),
    }
}

fn ptu(b: &str) -> LocalBuild {
    LocalBuild {
        channel: "PTU".into(),
        ..live(b)
    }
}

/// The first build recorded is only a baseline: nothing in it is claimed as added there.
#[test]
fn local_first_run_claims_nothing() {
    let mut l = Local::default();
    assert!(l.record(Kind::Blueprints, &live("5.0.200.1"), ["x-1", "X-2"]));
    assert!(!l.record(Kind::Blueprints, &live("5.0.200.1"), ["x-1", "x-2"]));
    let fs = FirstSeen {
        index: None,
        local: l,
    };
    let a = fs.added(Kind::Blueprints, "x-2").unwrap();
    assert!(a.at_or_before);
    assert_eq!(a.version, "5.0");
    assert_eq!(a.origin, Origin::Local);
}

#[test]
fn local_new_ids_ptu_then_live() {
    let mut l = Local::default();
    l.record(Kind::Contracts, &live("5.0.200.1"), ["c-1"]);
    l.record(Kind::Contracts, &ptu("5.1.210.2"), ["c-1", "c-2", "c-3"]);
    let fs = FirstSeen {
        index: None,
        local: l.clone(),
    };
    let a = fs.added(Kind::Contracts, "c-2").unwrap();
    assert!(!a.at_or_before);
    assert_eq!(a.version, "5.1");
    assert_eq!(a.build, "5.1.210.2");
    // No LIVE build read since: not claimed PTU only.
    assert!(!a.ptu_only);
    l.record(Kind::Contracts, &live("5.1.211.3"), ["c-1", "c-2"]);
    let fs = FirstSeen {
        index: None,
        local: l,
    };
    let a = fs.added(Kind::Contracts, "c-2").unwrap();
    assert_eq!(a.live.as_deref(), Some("5.1.211.3"));
    let b = fs.added(Kind::Contracts, "c-3").unwrap();
    assert!(b.ptu_only, "a LIVE build read later lacked it");
    // The other kind has no baseline yet: its first build is one.
    assert!(fs.added(Kind::Blueprints, "c-2").is_none());
}

#[test]
fn index_wins_then_local_then_nothing() {
    let mut local = Local::default();
    local.record(Kind::Blueprints, &live("5.0.172.6"), [BP2]);
    local.record(Kind::Blueprints, &live("5.1.300.1"), [BP2, "new-one"]);
    let fs = FirstSeen {
        index: Some(index()),
        local,
    };
    assert_eq!(
        fs.added(Kind::Blueprints, BP2).unwrap().origin,
        Origin::Index
    );
    let n = fs.added(Kind::Blueprints, "new-one").unwrap();
    assert_eq!((n.origin, n.version.as_str()), (Origin::Local, "5.1"));
    assert!(fs.added(Kind::Blueprints, "never-seen").is_none());
}

#[test]
fn earliest_of_a_mission_contracts() {
    let fs = with_index();
    let a = fs.earliest(Kind::Contracts, [C2, C1]).unwrap();
    assert!(a.at_or_before);
    let b = fs.earliest(Kind::Contracts, [C2, "unknown"]).unwrap();
    assert_eq!(b.build, "5.0.171.5");
    assert!(fs.earliest(Kind::Contracts, ["unknown"]).is_none());
}

#[test]
fn local_file_round_trips_and_bad_files_start_over() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join(LOCAL_FILE);
    let mut l = Local::default();
    l.record(Kind::Blueprints, &live("5.0.200.1"), ["x-1"]);
    l.save(&p).unwrap();
    assert_eq!(Local::load(&p), l);
    std::fs::write(&p, b"{").unwrap();
    assert_eq!(Local::load(&p), Local::default());
    // An index into builds that is not there.
    std::fs::write(
        &p,
        br#"{"schema":1,"builds":[],"kinds":{"blueprints":{"baseline":0,"ids":{}}}}"#,
    )
    .unwrap();
    assert_eq!(Local::load(&p), Local::default());
}

struct Mem(Result<Vec<u8>, String>);

impl IndexTransport for Mem {
    fn index(&self, _max: u64) -> Result<Vec<u8>, SourceError> {
        self.0.clone().map_err(SourceError::Unavailable)
    }
}

fn dirs(root: &Path) -> AppDirs {
    AppDirs {
        config: root.join("c"),
        data: root.join("d"),
        cache: root.join("k"),
    }
}

/// A good copy is stored; a failure or another schema keeps it; the cadence is a day after a
/// good answer and an hour after a failure.
#[test]
fn refresh_keeps_the_last_good_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let d = dirs(tmp.path());
    assert!(due(&d, 1_000));
    assert!(cached_index(&d).is_none());
    let r = refresh(&d, &Mem(Ok(sample().into_bytes())), 1_000).unwrap();
    assert_eq!(
        r,
        Refreshed::Stored {
            blueprints: 4,
            contracts: 2
        }
    );
    assert!(cached_index(&d).is_some());
    assert!(!due(&d, 1_000 + REFRESH_SECS - 1));
    assert!(due(&d, 1_000 + REFRESH_SECS));

    assert!(refresh(&d, &Mem(Err("offline".into())), 2_000).is_err());
    assert!(cached_index(&d).is_some(), "kept for offline");
    assert!(!due(&d, 2_000 + RETRY_SECS - 1));
    assert!(due(&d, 2_000 + RETRY_SECS));

    assert!(refresh(&d, &Mem(Ok(b"{\"_schema\":1".to_vec())), 3_000).is_err());
    let other = sample().replace("first-seen@1", "first-seen@9");
    assert_eq!(
        refresh(&d, &Mem(Ok(other.into_bytes())), 4_000),
        Ok(Refreshed::OtherSchema)
    );
    assert_eq!(cached_index(&d).unwrap().len(Kind::Blueprints), 4);
}
