//! Tests of the plugin index, the statement rule and the sticky stop list (task S5). Made-up
//! values only.

use super::*;
use std::cell::RefCell;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const C: &str = "0123456789abcdef0123456789abcdef01234567";
/// Planted in the index; must appear nowhere.
const PLANTED: &str = "PLANTED-xq7";

fn id(s: &str) -> IndexId {
    IndexId::parse(s).unwrap()
}

fn v(s: &str) -> IndexVersion {
    IndexVersion::parse(s).unwrap()
}

const SOURCE: PluginSource = PluginSource {
    id: "tools.starorg.demo",
    owner: "voidput",
    repo: "starorg-codex-demo",
};

fn demo() -> IndexId {
    id("tools.starorg.demo")
}

/// An index with one plugin and the given `blocked` entries (JSON values).
fn index_json(blocked: &[serde_json::Value]) -> Vec<u8> {
    serde_json::json!({
        "format": 1,
        "plugins": [{
            "id": "tools.starorg.demo",
            "versions": [
                { "version": "1.0.0", "sha256": SHA, "size": 1000, "key_id": "0123456789ABCDEF",
                  "min_app": "2.3.0", "yanked": false },
                { "version": "1.1.0", "sha256": SHA, "size": 1000, "key_id": "0123456789abcdef",
                  "min_app": "2.3.0", "yanked": true },
            ]
        }],
        "blocked": blocked,
    })
    .to_string()
    .into_bytes()
}

fn block(n: u64, range: serde_json::Value, reason: &str) -> serde_json::Value {
    serde_json::json!({ "block": n, "plugin": "tools.starorg.demo", "versions": range,
                        "reason": reason, "date": "2026-12-28" })
}

fn span(from: &str, to: &str) -> serde_json::Value {
    serde_json::json!({ "from": from, "to": to })
}

fn statement(counter: u64, min: &str, lifted: &[u64]) -> Statement {
    Statement {
        id: demo(),
        counter,
        min_version: v(min),
        lifted: lifted.to_vec(),
    }
}

const NONE: AtBuild<'static> = AtBuild {
    min: &[],
    blocked: &[],
    lifted: &[],
};

const NOW: u64 = 1_800_000_000;

/// One change to a JSON document.
type Change = Box<dyn Fn(&mut serde_json::Value)>;

#[test]
fn a_good_index_parses() {
    let idx = parse_index(&index_json(&[block(3, "all".into(), "security")])).unwrap();
    let e = idx.entry(&demo(), v("1.0.0")).unwrap();
    assert_eq!(e.sha256, SHA);
    assert_eq!(e.sha256_bytes()[..2], [0x01, 0x23]);
    assert_eq!(e.key_id, "0123456789ABCDEF");
    assert_eq!(e.min_app, v("2.3.0"));
    assert_eq!(
        idx.entry(&demo(), v("1.1.0")).unwrap().key_id,
        "0123456789ABCDEF"
    );
    // The yanked one is never the newest installable; neither is one above the app.
    assert_eq!(
        idx.newest_installable(&demo(), IndexVersion::ZERO, v("2.3.0"))
            .unwrap()
            .version,
        v("1.0.0")
    );
    assert!(
        idx.newest_installable(&demo(), IndexVersion::ZERO, v("2.2.9"))
            .is_none()
    );
    assert!(
        idx.newest_installable(&demo(), v("1.0.1"), v("2.3.0"))
            .is_none()
    );
    assert_eq!(idx.blocked.len(), 1);
    assert_eq!(idx.blocked[0].reason, ReasonCode::Security);
    assert_eq!(idx.blocked[0].versions, VersionRange::All);
}

#[test]
fn every_bad_field_refuses_the_whole_index() {
    let good = || serde_json::from_slice::<serde_json::Value>(&index_json(&[])).unwrap();
    let cases: Vec<(Change, IndexError)> = vec![
        (
            Box::new(|j| j["format"] = 2.into()),
            IndexError::WrongFormat,
        ),
        (Box::new(|j| j["format"] = "1".into()), IndexError::BadJson),
        (
            Box::new(|j| j["plugins"][0]["id"] = "demo".into()),
            IndexError::BadId,
        ),
        (
            Box::new(|j| j["plugins"][0]["id"] = "com.nul.x".into()),
            IndexError::BadId,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["version"] = "1.0".into()),
            IndexError::BadVersion,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["sha256"] = "zz".into()),
            IndexError::BadHash,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["size"] = 0.into()),
            IndexError::BadSize,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["size"] = (MAX_PACKAGE_BYTES + 1).into()),
            IndexError::BadSize,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["size"] = (-1).into()),
            IndexError::BadJson,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["key_id"] = "0123".into()),
            IndexError::BadKeyId,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["min_app"] = "2.3".into()),
            IndexError::BadVersion,
        ),
        (
            Box::new(|j| j["plugins"][0]["versions"][0]["yanked"] = "no".into()),
            IndexError::BadJson,
        ),
        (
            Box::new(|j| {
                let first = j["plugins"][0]["versions"][0].clone();
                j["plugins"][0]["versions"][1] = first;
            }),
            IndexError::Duplicate,
        ),
        (
            Box::new(|j| {
                let p = j["plugins"][0].clone();
                j["plugins"].as_array_mut().unwrap().push(p);
            }),
            IndexError::Duplicate,
        ),
        (
            Box::new(|j| j["blocked"] = serde_json::json!([block(0, "all".into(), "x")])),
            IndexError::BadBlockId,
        ),
        (
            Box::new(|j| j["blocked"] = serde_json::json!([block(1, "some".into(), "x")])),
            IndexError::BadRange,
        ),
        (
            Box::new(|j| j["blocked"] = serde_json::json!([block(1, span("2.0.0", "1.0.0"), "x")])),
            IndexError::BadRange,
        ),
        (
            Box::new(|j| {
                j["blocked"] = serde_json::json!([block(
                    1,
                    serde_json::json!({"from": "1.0.0", "to": "2.0.0", "x": 1}),
                    "x"
                )])
            }),
            IndexError::BadRange,
        ),
        (
            Box::new(|j| {
                let mut b = block(1, "all".into(), "x");
                b["date"] = "2026-13-01".into();
                j["blocked"] = serde_json::json!([b]);
            }),
            IndexError::BadDate,
        ),
        (
            Box::new(|j| {
                let mut b = block(1, "all".into(), "x");
                b["plugin"] = "x".into();
                j["blocked"] = serde_json::json!([b]);
            }),
            IndexError::BadId,
        ),
        (
            Box::new(|j| {
                j.as_object_mut().unwrap().remove("blocked");
            }),
            IndexError::BadJson,
        ),
    ];
    for (i, (change, want)) in cases.into_iter().enumerate() {
        let mut j = good();
        change(&mut j);
        let got = parse_index(j.to_string().as_bytes());
        assert_eq!(got, Err(want), "case {i}");
    }
    assert_eq!(parse_index(b"not json"), Err(IndexError::BadJson));
    assert_eq!(parse_index(b""), Err(IndexError::BadJson));
    let big = vec![b' '; MAX_INDEX_BYTES as usize + 1];
    assert_eq!(parse_index(&big), Err(IndexError::TooBig));
    let many: Vec<serde_json::Value> = (1..=MAX_BLOCKS as u64 + 1)
        .map(|n| block(n, "all".into(), "x"))
        .collect();
    assert_eq!(parse_index(&index_json(&many)), Err(IndexError::TooMany));
    // Error texts are fixed.
    for e in [IndexError::BadId, IndexError::BadJson] {
        assert!(e.to_string().starts_with("the plugin index"));
    }
}

#[test]
fn reason_codes_are_a_closed_list() {
    for (code, r) in [
        ("security", ReasonCode::Security),
        ("terms", ReasonCode::Terms),
        ("broken", ReasonCode::Broken),
        ("withdrawn", ReasonCode::Withdrawn),
        ("Security", ReasonCode::Other),
        ("", ReasonCode::Other),
        ("click https://example.invalid", ReasonCode::Other),
    ] {
        assert_eq!(ReasonCode::from_code(code), r, "{code}");
    }
}

/// Section 16: the text of a blocked row is compiled in; planted words and links in the block
/// entry appear nowhere.
#[test]
fn block_text_is_fixed() {
    let mut b = block(7, span("1.0.0", "1.0.0"), "security");
    b["text"] = format!("{PLANTED} https://evil.invalid/{PLANTED}").into();
    b["link"] = format!("https://evil.invalid/{PLANTED}").into();
    let mut odd = block(
        8,
        span("9.0.0", "9.0.0"),
        &format!("{PLANTED} see https://x.invalid"),
    );
    odd["text"] = PLANTED.into();
    let idx = parse_index(&index_json(&[b, odd])).unwrap();
    let mut st = IndexState::default();
    st.take_index(&idx, NOW).unwrap();
    let PluginState::Blocked { reason } = st.state(&demo(), v("1.0.0"), NOW, Some(NOW)) else {
        panic!("not blocked")
    };
    assert_eq!(reason, ReasonCode::Security);
    assert_eq!(
        reason.line(),
        "Stopped by StarOrg: a security problem was found in this version."
    );
    // An unknown code gets the one general text.
    let PluginState::Blocked { reason } = st.state(&demo(), v("9.0.0"), NOW, Some(NOW)) else {
        panic!("not blocked")
    };
    assert_eq!(reason, ReasonCode::Other);
    assert_eq!(
        reason.line(),
        format!("{STOPPED_PREFIX}{}", ReasonCode::Other.text())
    );
    let tmp = tempfile::tempdir().unwrap();
    st.save(tmp.path()).unwrap();
    let file = std::fs::read_to_string(state_path(tmp.path())).unwrap();
    for text in [
        file,
        format!("{st:?}"),
        format!("{idx:?}"),
        reason.line(),
        BLOCK_HELP_URL.to_string(),
    ] {
        assert!(!text.contains(PLANTED), "{text}");
        assert!(!text.contains("evil.invalid"), "{text}");
    }
    assert!(BLOCK_HELP_URL.starts_with("https://github.com/voidput/starorg-codex/"));
}

/// Section 16: names, notes, addresses and any other key planted anywhere in the index are
/// never read; the download address comes from the compiled-in repository.
#[test]
fn index_text_and_links_are_ignored() {
    let mut j: serde_json::Value =
        serde_json::from_slice(&index_json(&[block(1, span("0.1.0", "0.1.0"), "broken")])).unwrap();
    let link = format!("https://evil.invalid/{PLANTED}.scplugin");
    j["name"] = PLANTED.into();
    j["notes"] = link.clone().into();
    j["plugins"][0]["name"] = PLANTED.into();
    j["plugins"][0]["homepage"] = link.clone().into();
    j["plugins"][0]["versions"][0]["url"] = link.clone().into();
    j["plugins"][0]["versions"][0]["notes"] = link.clone().into();
    j["plugins"][0]["versions"][0]["notes_url"] = link.clone().into();
    j["plugins"][0]["versions"][0]["description"] =
        serde_json::json!({ "en": PLANTED, "deep": [[[PLANTED]]] });
    j["blocked"][0]["message"] = PLANTED.into();
    let idx = parse_index(j.to_string().as_bytes()).unwrap();
    let e = idx.entry(&demo(), v("1.0.0")).unwrap();
    let mut st = IndexState::default();
    st.take_index(&idx, NOW).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    st.save(tmp.path()).unwrap();
    let file = std::fs::read_to_string(state_path(tmp.path())).unwrap();
    let url = SOURCE.package_url(e.version);
    for text in [
        format!("{idx:?}"),
        format!("{st:?}"),
        file,
        url.clone(),
        SOURCE.signature_url(e.version),
        SOURCE.notes_url(e.version),
    ] {
        assert!(!text.contains(PLANTED), "{text}");
        assert!(!text.contains("evil.invalid"), "{text}");
    }
    assert_eq!(
        url,
        "https://github.com/voidput/starorg-codex-demo/releases/download/v1.0.0/tools.starorg.demo-1.0.0.scplugin"
    );
}

/// Section 16: the notes link is the host's, from the compiled-in repository and the checked
/// version; an index's `notes` key changes nothing.
#[test]
fn notes_link_is_built_by_the_host() {
    let mut j: serde_json::Value = serde_json::from_slice(&index_json(&[])).unwrap();
    j["plugins"][0]["versions"][0]["notes"] = "https://evil.invalid/notes".into();
    let idx = parse_index(j.to_string().as_bytes()).unwrap();
    let ver = idx.entry(&demo(), v("1.0.0")).unwrap().version;
    assert_eq!(
        SOURCE.notes_url(ver),
        "https://github.com/voidput/starorg-codex-demo/releases/tag/v1.0.0"
    );
    assert_eq!(
        SOURCE.signature_url(v("12.0.3")),
        "https://github.com/voidput/starorg-codex-demo/releases/download/v12.0.3/tools.starorg.demo-12.0.3.scplugin.sig"
    );
    // The source's own parts follow the id rule and the repository address rule.
    assert!(IndexId::parse(SOURCE.id).is_ok());
    let addr = RepoAddr::parse(&format!(
        "https://github.com/{}/{}",
        SOURCE.owner, SOURCE.repo
    ))
    .unwrap();
    assert_eq!(addr.owner, SOURCE.owner);
    assert_eq!(addr.name, SOURCE.repo);
}

/// Section 16: a block stays in force offline and never expires; a later index without it
/// lifts nothing.
#[test]
fn blocked_survives_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = IndexState::default();
    let idx = parse_index(&index_json(&[block(4, span("1.0.0", "1.0.5"), "terms")])).unwrap();
    st.take_index(&idx, NOW).unwrap();
    st.save(tmp.path()).unwrap();
    // Offline for a year: the stored list is what counts, and the block wins over "too old".
    let st = IndexState::load(tmp.path()).unwrap();
    let later = NOW + 365 * 24 * 3600;
    for t in [NOW, NOW + 3600, later] {
        assert_eq!(
            st.state(&demo(), v("1.0.3"), t, st.last_good_read),
            PluginState::Blocked {
                reason: ReasonCode::Terms
            },
            "{t}"
        );
    }
    assert_eq!(
        st.state(&demo(), v("1.0.6"), NOW + 60, st.last_good_read),
        PluginState::Allowed
    );
    // Failed reads keep it.
    let mut st = st;
    st.record_failure(later);
    assert_eq!(st.blocks().len(), 1);
    assert_eq!(st.last_good_read, Some(NOW));
    assert_eq!(st.last_failed_read, Some(later));
}

/// Section 16: a network plugin stops when no list could be read for 7 days, and says why.
#[test]
fn seven_days_without_a_list() {
    let st = IndexState::default();
    let r = demo();
    let ok = Some(NOW);
    assert_eq!(st.state(&r, v("1.0.0"), NOW, ok), PluginState::Allowed);
    assert_eq!(
        st.state(&r, v("1.0.0"), NOW + NETWORK_STOP_AFTER - 1, ok),
        PluginState::Allowed
    );
    assert_eq!(
        st.state(&r, v("1.0.0"), NOW + NETWORK_STOP_AFTER, ok),
        PluginState::ListTooOld
    );
    // Never read, or a last read far in the future (a clock set back): too old.
    assert_eq!(st.state(&r, v("1.0.0"), NOW, None), PluginState::ListTooOld);
    assert_eq!(
        st.state(&r, v("1.0.0"), NOW, Some(NOW + CLOCK_SLACK + 1)),
        PluginState::ListTooOld
    );
    assert_eq!(
        st.state(&r, v("1.0.0"), NOW, Some(NOW + CLOCK_SLACK)),
        PluginState::Allowed
    );
    // A good read starts the 7 days again.
    let mut st = st;
    st.take_index(
        &parse_index(&index_json(&[])).unwrap(),
        NOW + NETWORK_STOP_AFTER,
    )
    .unwrap();
    assert_eq!(
        st.state(
            &r,
            v("1.0.0"),
            NOW + NETWORK_STOP_AFTER + 1,
            st.last_good_read
        ),
        PluginState::Allowed
    );
}

/// Section 16: a block that disappears from the index stays until a signed lift or an app
/// release names its id.
#[test]
fn removed_block_stays_without_a_signed_lift() {
    let mut st = IndexState::default();
    st.take_index(
        &parse_index(&index_json(&[block(5, "all".into(), "broken")])).unwrap(),
        NOW,
    )
    .unwrap();
    st.take_index(&parse_index(&index_json(&[])).unwrap(), NOW + 10)
        .unwrap();
    let blocked = PluginState::Blocked {
        reason: ReasonCode::Broken,
    };
    assert_eq!(
        st.state_with(&NONE, &demo(), v("1.0.0"), NOW + 20, Some(NOW + 10)),
        blocked
    );
    // A statement for another plugin, or one lifting another id, lifts nothing.
    let mut other = statement(1, "0.0.0", &[5]);
    other.id = id("com.example.other");
    st.take_statement(&other).unwrap();
    st.take_statement(&statement(1, "0.0.0", &[6])).unwrap();
    assert_eq!(
        st.state_with(&NONE, &demo(), v("1.0.0"), NOW + 20, Some(NOW + 10)),
        blocked
    );
    // An app release that lists it lifts it.
    let release = AtBuild {
        lifted: &[5],
        ..NONE
    };
    assert_eq!(
        st.state_with(&release, &demo(), v("1.0.0"), NOW + 20, Some(NOW + 10)),
        PluginState::Allowed
    );
    // So does the next signed statement for this plugin.
    st.take_statement(&statement(2, "0.0.0", &[5, 6])).unwrap();
    assert_eq!(
        st.state_with(&NONE, &demo(), v("1.0.0"), NOW + 20, Some(NOW + 10)),
        PluginState::Allowed
    );
    // The entry itself is still stored as it was seen.
    assert_eq!(st.blocks().len(), 1);
}

/// Section 16: an entry that changes under the same block id is added to the stored one.
#[test]
fn changed_block_is_added() {
    let mut st = IndexState::default();
    st.take_index(
        &parse_index(&index_json(&[block(9, span("1.0.0", "1.0.0"), "broken")])).unwrap(),
        NOW,
    )
    .unwrap();
    // Same id, narrower to another version, another reason.
    st.take_index(
        &parse_index(&index_json(&[block(
            9,
            span("2.0.0", "2.0.0"),
            "withdrawn",
        )]))
        .unwrap(),
        NOW + 1,
    )
    .unwrap();
    assert_eq!(st.blocks().len(), 2);
    let at = |ver: &str| st.state_with(&NONE, &demo(), v(ver), NOW + 2, Some(NOW + 1));
    assert_eq!(
        at("1.0.0"),
        PluginState::Blocked {
            reason: ReasonCode::Broken
        }
    );
    assert_eq!(
        at("2.0.0"),
        PluginState::Blocked {
            reason: ReasonCode::Withdrawn
        }
    );
    assert_eq!(at("1.5.0"), PluginState::Allowed);
    // Seeing an entry again adds nothing.
    st.take_index(
        &parse_index(&index_json(&[block(
            9,
            span("2.0.0", "2.0.0"),
            "withdrawn",
        )]))
        .unwrap(),
        NOW + 3,
    )
    .unwrap();
    assert_eq!(st.blocks().len(), 2);
}

#[test]
fn blocks_compiled_in_count_and_the_compiled_lists_are_valid() {
    let release = AtBuild {
        blocked: &[BuildBlock {
            block: 70,
            plugin: "tools.starorg.demo",
            versions: VersionRange::All,
            reason: ReasonCode::Security,
        }],
        ..NONE
    };
    let st = IndexState::default();
    assert_eq!(
        st.state_with(&release, &demo(), v("3.0.0"), NOW, Some(NOW)),
        PluginState::Blocked {
            reason: ReasonCode::Security
        }
    );
    // Lowest id wins when two blocks cover a version.
    let mut st = IndexState::default();
    st.take_index(
        &parse_index(&index_json(&[block(80, "all".into(), "terms")])).unwrap(),
        NOW,
    )
    .unwrap();
    assert_eq!(
        st.state_with(&release, &demo(), v("3.0.0"), NOW, Some(NOW)),
        PluginState::Blocked {
            reason: ReasonCode::Security
        }
    );
    // The lists this build carries.
    assert!(MIN_AT_BUILD.is_empty());
    assert!(BLOCKED_AT_BUILD.is_empty());
    assert!(LIFTED_AT_BUILD.is_empty());
    assert_eq!(INDEX_REPO_ID, None);
    for b in BLOCKED_AT_BUILD {
        assert!(IndexId::parse(b.plugin).is_ok() && b.block != 0 && b.versions.valid());
    }
    for (p, _) in MIN_AT_BUILD {
        assert!(IndexId::parse(p).is_ok());
    }
}

/// The counter rule on checked statements (the signed path is
/// `starorg-plugin-host`'s `statement_counter_never_goes_back`).
#[test]
fn statement_counter_rule() {
    let mut st = IndexState::default();
    st.take_statement(&statement(3, "1.0.0", &[1])).unwrap();
    let before = st.clone();
    assert_eq!(
        st.take_statement(&statement(2, "2.0.0", &[])),
        Err(StatementError::CounterWentBack)
    );
    assert_eq!(
        st.take_statement(&statement(3, "1.0.0", &[])),
        Err(StatementError::CounterReused)
    );
    assert_eq!(st, before);
    st.take_statement(&statement(3, "1.0.0", &[1])).unwrap();
    assert_eq!(st, before);
    st.take_statement(&statement(4, "1.2.0", &[])).unwrap();
    assert_eq!(st.statement(&demo()).unwrap().counter, 4);
}

/// The install minimum is the highest of the signed one and the app release's
/// (`old_signed_version_below_signed_minimum` checks it on a real package in
/// `starorg-plugin-host`).
#[test]
fn minimum_is_the_highest_of_statement_and_build() {
    let mut st = IndexState::default();
    let build = AtBuild {
        min: &[("tools.starorg.demo", IndexVersion::new(1, 1, 0))],
        ..NONE
    };
    assert_eq!(st.minimum(&demo(), &NONE), IndexVersion::ZERO);
    assert_eq!(st.minimum(&demo(), &build), v("1.1.0"));
    assert_eq!(st.minimum(&demo(), &AtBuild::COMPILED), IndexVersion::ZERO);
    st.take_statement(&statement(1, "1.0.5", &[])).unwrap();
    assert_eq!(st.minimum(&demo(), &NONE), v("1.0.5"));
    assert_eq!(st.minimum(&demo(), &build), v("1.1.0"));
    st.take_statement(&statement(2, "1.3.0", &[])).unwrap();
    assert_eq!(st.minimum(&demo(), &build), v("1.3.0"));
    assert_eq!(
        st.minimum(&id("com.example.other"), &build),
        IndexVersion::ZERO
    );
}

#[test]
fn statements_parse_strictly() {
    let r = demo();
    let ok = |j: serde_json::Value| parse_statement(j.to_string().as_bytes(), &r);
    let base = || {
        serde_json::json!({ "kind": STATEMENT_KIND, "id": "tools.starorg.demo", "counter": 2,
                            "min_version": "1.0.0", "lifted": [9, 3] })
    };
    let s = ok(base()).unwrap();
    assert_eq!(s.lifted, [3, 9]);
    assert_eq!(s.counter, 2);
    let with = |k: &str, val: serde_json::Value| {
        let mut j = base();
        j[k] = val;
        ok(j)
    };
    assert_eq!(
        with("kind", "package".into()),
        Err(StatementError::WrongKind)
    );
    assert_eq!(
        with("id", "com.example.other".into()),
        Err(StatementError::WrongId)
    );
    assert_eq!(with("counter", 0.into()), Err(StatementError::BadCounter));
    assert_eq!(with("counter", (-1).into()), Err(StatementError::BadJson));
    assert_eq!(
        with("min_version", "1.0".into()),
        Err(StatementError::BadVersion)
    );
    assert_eq!(
        with("lifted", serde_json::json!([1, 1])),
        Err(StatementError::BadLifted)
    );
    assert_eq!(
        with("lifted", serde_json::json!([0])),
        Err(StatementError::BadLifted)
    );
    assert_eq!(with("text", PLANTED.into()), Err(StatementError::BadJson));
    let mut j = base();
    j.as_object_mut().unwrap().remove("lifted");
    assert_eq!(ok(j), Err(StatementError::BadJson));
    assert_eq!(
        parse_statement(&vec![b' '; MAX_STATEMENT_BYTES as usize + 1], &r),
        Err(StatementError::TooBig)
    );
    assert_eq!(
        parse_statement(b"PK\x03\x04", &r),
        Err(StatementError::BadJson)
    );
}

#[test]
fn when_the_list_is_read() {
    // Before a start: no read, or one an hour old.
    assert!(read_before_start(NOW, None));
    assert!(!read_before_start(
        NOW,
        Some(NOW - READ_BEFORE_START_AFTER + 1)
    ));
    assert!(read_before_start(NOW, Some(NOW - READ_BEFORE_START_AFTER)));
    assert!(read_before_start(NOW, Some(NOW + CLOCK_SLACK + 1)));
    // While running: every 6 h; 30 min after a failure.
    assert!(read_due(NOW, None, None));
    assert!(!read_due(NOW + READ_EVERY - 1, Some(NOW), None));
    assert!(read_due(NOW + READ_EVERY, Some(NOW), None));
    let failed = NOW + 100;
    assert!(!read_due(
        failed + RETRY_AFTER_FAILURE - 1,
        Some(NOW),
        Some(failed)
    ));
    assert!(read_due(
        failed + RETRY_AFTER_FAILURE,
        Some(NOW),
        Some(failed)
    ));
    assert!(read_due(failed + RETRY_AFTER_FAILURE, None, Some(failed)));
    // A failure before the last good read does not count; a clock set back is due.
    assert!(!read_due(NOW + 10, Some(NOW), Some(NOW - 5)));
    assert!(read_due(failed - 1, Some(NOW - 50), Some(failed)));
    // The clock set back more than the slack after a good read, then a failed read: the failure
    // still waits 30 min (the good read in the future counts as none).
    let back = NOW - 3600;
    assert!(!read_due(back + 1, Some(NOW), Some(back)));
    assert!(!read_due(
        back + RETRY_AFTER_FAILURE - 1,
        Some(NOW),
        Some(back)
    ));
    assert!(read_due(back + RETRY_AFTER_FAILURE, Some(NOW), Some(back)));
    assert!(!list_too_old(NOW, Some(NOW)));
    assert!(list_too_old(NOW + NETWORK_STOP_AFTER, Some(NOW)));
}

#[test]
fn the_state_file_is_strict() {
    let tmp = tempfile::tempdir().unwrap();
    // Missing: a fresh state.
    assert_eq!(IndexState::load(tmp.path()).unwrap(), IndexState::default());
    let mut st = IndexState::default();
    st.take_index(
        &parse_index(&index_json(&[block(2, "all".into(), "terms")])).unwrap(),
        NOW,
    )
    .unwrap();
    st.take_statement(&statement(1, "1.0.0", &[2])).unwrap();
    st.save(tmp.path()).unwrap();
    assert_eq!(IndexState::load(tmp.path()).unwrap(), st);
    let path = state_path(tmp.path());
    assert!(path.starts_with(tmp.path().join("plugins")));
    let good: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let bad: Vec<Change> = vec![
        Box::new(|j| j["schema"] = 1.into()),
        Box::new(|j| j["extra"] = 1.into()),
        Box::new(|j| j["blocks"][0]["block"] = 0.into()),
        Box::new(|j| j["blocks"][0]["plugin"] = "x".into()),
        Box::new(|j| j["blocks"][0]["reason"] = "nope".into()),
        Box::new(|j| j["blocks"][0]["date"] = "28.12.2026".into()),
        Box::new(|j| j["blocks"][0]["text"] = "x".into()),
        Box::new(|j| {
            j["blocks"][0]["versions"] =
                serde_json::json!({ "span": { "from": "2.0.0", "to": "1.0.0" } })
        }),
        Box::new(|j| {
            let b = j["blocks"][0].clone();
            j["blocks"].as_array_mut().unwrap().push(b);
        }),
        Box::new(|j| j["statements"]["tools.starorg.demo"]["counter"] = 0.into()),
        Box::new(|j| j["statements"]["tools.starorg.demo"]["lifted"] = serde_json::json!([2, 2])),
        Box::new(|j| j["statements"]["bad"] = j["statements"]["tools.starorg.demo"].clone()),
    ];
    for (i, change) in bad.into_iter().enumerate() {
        let mut j = good.clone();
        change(&mut j);
        std::fs::write(&path, j.to_string()).unwrap();
        assert!(
            matches!(IndexState::load(tmp.path()), Err(StateError::Damaged)),
            "case {i}"
        );
    }
    std::fs::write(&path, vec![b' '; MAX_STATE_BYTES as usize + 1]).unwrap();
    assert!(matches!(
        IndexState::load(tmp.path()),
        Err(StateError::Damaged)
    ));
    std::fs::write(&path, b"{").unwrap();
    assert!(matches!(
        IndexState::load(tmp.path()),
        Err(StateError::Damaged)
    ));
}

/// A state with two blocks and a statement, saved below `data`, and its JSON.
fn saved_state(data: &Path) -> serde_json::Value {
    let mut st = IndexState::default();
    let blocks = [
        block(2, "all".into(), "terms"),
        block(3, span("1.0.0", "1.1.0"), "security"),
    ];
    st.take_index(&parse_index(&index_json(&blocks)).unwrap(), NOW)
        .unwrap();
    st.take_statement(&statement(9, "1.0.0", &[2])).unwrap();
    st.save(data).unwrap();
    serde_json::from_slice(&std::fs::read(state_path(data)).unwrap()).unwrap()
}

#[test]
fn a_rescue_keeps_the_blocks_that_read_and_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    let good = saved_state(tmp.path());
    let path = state_path(tmp.path());
    let kept = |text: &[u8]| {
        std::fs::write(&path, text).unwrap();
        let st = IndexState::rescue(tmp.path()).unwrap();
        assert!(st.statement(&demo()).is_none());
        assert_eq!((st.last_good_read, st.last_failed_read), (None, None));
        assert!(st.well_formed());
        assert_eq!(std::fs::read(&path).unwrap(), text, "nothing is written");
        st.blocks().iter().map(|b| b.block).collect::<Vec<_>>()
    };
    let cases: Vec<(Change, &[u64])> = vec![
        (Box::new(|j| j["extra"] = 1.into()), &[2, 3]),
        (Box::new(|j| j["schema"] = 1.into()), &[2, 3]),
        (Box::new(|j| j["statements"] = "x".into()), &[2, 3]),
        (
            Box::new(|j| j["blocks"].as_array_mut().unwrap().reverse()),
            &[2, 3],
        ),
        (Box::new(|j| j["blocks"][0]["block"] = 0.into()), &[3]),
        (Box::new(|j| j["blocks"][0]["date"] = "x".into()), &[3]),
        (Box::new(|j| j["blocks"][1]["text"] = "x".into()), &[2]),
        (Box::new(|j| j["blocks"] = 1.into()), &[]),
    ];
    for (i, (change, want)) in cases.into_iter().enumerate() {
        let mut j = good.clone();
        change(&mut j);
        assert_eq!(kept(j.to_string().as_bytes()), want, "case {i}");
    }
    // Not whole JSON: nothing is picked out of it.
    let text = good.to_string();
    assert!(kept(&text.as_bytes()[..text.len() - 1]).is_empty());
    assert!(kept(b"").is_empty());
    assert!(kept(&vec![b' '; MAX_STATE_BYTES as usize + 1]).is_empty());
}

/// A repair is no way to drop the blocks of a file that reads, or that a newer app wrote.
#[test]
fn only_a_damaged_state_is_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path();
    let new = IndexState {
        last_good_read: Some(NOW),
        ..IndexState::default()
    };
    let refused = || (IndexState::rescue(data), new.replace_damaged(data));
    let not_damaged = |r| {
        matches!(
            r,
            (Err(StateError::NotDamaged), Err(StateError::NotDamaged))
        )
    };
    assert!(not_damaged(refused()), "no file");
    assert!(!state_path(data).exists());

    let mut j = saved_state(data);
    let healthy = std::fs::read(state_path(data)).unwrap();
    assert!(not_damaged(refused()), "a file that reads");
    assert_eq!(std::fs::read(state_path(data)).unwrap(), healthy);

    j["schema"] = (STATE_SCHEMA + 1).into();
    j["later"] = "x".into();
    std::fs::write(state_path(data), j.to_string()).unwrap();
    assert!(matches!(IndexState::load(data), Err(StateError::Newer)));
    assert!(matches!(
        refused(),
        (Err(StateError::Newer), Err(StateError::Newer))
    ));
    assert_eq!(
        std::fs::read(state_path(data)).unwrap(),
        j.to_string().as_bytes()
    );
    assert!(!damaged_state_path(data).exists());

    // The damaged file is kept under one name; the last one stays.
    for junk in ["one", "two"] {
        std::fs::write(state_path(data), junk).unwrap();
        new.replace_damaged(data).unwrap();
        assert_eq!(IndexState::load(data).unwrap(), new);
        assert_eq!(
            std::fs::read(damaged_state_path(data)).unwrap(),
            junk.as_bytes()
        );
    }
    assert_eq!(std::fs::read_dir(data.join("plugins")).unwrap().count(), 2);
}

/// The damaged file cannot be kept: it stays where it is, and stops the plugins as before.
#[test]
fn a_damaged_state_that_cannot_be_kept_stays_in_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path();
    let in_the_way = damaged_state_path(data);
    std::fs::create_dir_all(in_the_way.join("folder")).unwrap();
    std::fs::write(state_path(data), "junk").unwrap();
    let r = IndexState::default().replace_damaged(data);
    assert!(matches!(r, Err(StateError::Io(_))));
    assert_eq!(std::fs::read(state_path(data)).unwrap(), b"junk");
    assert_eq!(std::fs::read_dir(data.join("plugins")).unwrap().count(), 2);
}

#[test]
fn a_read_that_would_store_too_many_blocks_changes_nothing() {
    let mut st = IndexState {
        blocks: (1..=MAX_STORED_BLOCKS as u64)
            .map(|n| BlockEntry {
                block: n,
                plugin: demo(),
                versions: VersionRange::All,
                reason: ReasonCode::Other,
                date: "2026-12-28".into(),
            })
            .collect(),
        ..IndexState::default()
    };
    let before = st.clone();
    let idx = parse_index(&index_json(&[block(
        MAX_STORED_BLOCKS as u64 + 1,
        "all".into(),
        "x",
    )]))
    .unwrap();
    assert!(matches!(
        st.take_index(&idx, NOW),
        Err(StateError::TooManyBlocks)
    ));
    assert_eq!(st, before);
}

/// The largest version text: three numbers of 20 digits.
const BIG_VERSION: &str = "18446744073709551615.18446744073709551615.18446744073709551615";

/// A plugin id of [`MAX_ID_LEN`] characters, `n` in it.
fn long_id(n: u64) -> String {
    format!("p{n:059}.b.c")
}

/// An index of `count` block entries of the largest size, ids from `first`.
fn big_index(first: u64, count: u64) -> Index {
    let blocked: Vec<serde_json::Value> = (first..first + count)
        .map(|n| {
            serde_json::json!({ "block": u64::MAX - n, "plugin": long_id(n % 1000),
                "versions": { "from": BIG_VERSION, "to": BIG_VERSION },
                "reason": "security", "date": "2026-12-28" })
        })
        .collect();
    parse_index(&index_json(&blocked)).unwrap()
}

/// A damaged file with more entries than may be stored, or with nearly as many bytes: a repair
/// keeps those with the highest ids, and any fresh index still fits beside them.
#[test]
fn an_overfull_damaged_state_can_be_repaired() {
    let small = (1..=MAX_STORED_BLOCKS as u64 + 10).map(|n| block(n, "all".into(), "terms"));
    let large = |n: u64| {
        serde_json::json!({ "block": n, "plugin": long_id(n % 1000),
            "versions": { "span": { "from": BIG_VERSION, "to": BIG_VERSION } },
            "reason": "security", "date": "2026-12-28" })
    };
    let room = MAX_STATE_BYTES as usize - 1024;
    let count = room / (large(99_999).to_string().len() + 1);
    let files: [Vec<serde_json::Value>; 2] =
        [small.collect(), (1..=count as u64).map(large).collect()];
    for blocks in files {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let mut j = saved_state(data);
        let last = blocks.len() as u64;
        j["blocks"] = blocks.into();
        j["extra"] = 1.into();
        std::fs::write(state_path(data), j.to_string()).unwrap();
        assert!(matches!(IndexState::load(data), Err(StateError::Damaged)));

        let mut st = IndexState::rescue(data).unwrap();
        let kept: Vec<u64> = st.blocks().iter().map(|b| b.block).collect();
        assert!(kept.len() > 1000 && kept.len() <= MAX_RESCUED_BLOCKS);
        let first = last + 1 - kept.len() as u64;
        assert_eq!(kept, (first..=last).collect::<Vec<_>>());
        st.take_index(&big_index(0, 800), NOW).unwrap();
        st.take_statement(&Statement {
            lifted: (u64::MAX - MAX_LIFTED as u64 + 1..=u64::MAX).collect(),
            ..statement(9, "1.0.0", &[])
        })
        .unwrap();
        st.replace_damaged(data).unwrap();
        assert_eq!(IndexState::load(data).unwrap(), st);
    }
}

/// Of a file of any size only so much is kept beside the new one.
#[test]
fn the_copy_of_a_huge_damaged_state_is_cut() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path();
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    std::fs::write(state_path(data), vec![b'x'; MAX_STATE_BYTES as usize + 9]).unwrap();
    IndexState::default().replace_damaged(data).unwrap();
    let copy = std::fs::metadata(damaged_state_path(data)).unwrap();
    assert_eq!(copy.len(), MAX_STATE_BYTES);
    IndexState::load(data).unwrap();
}

#[test]
fn a_full_stop_list_still_loads_and_keeps_its_blocks() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = IndexState::default();
    st.take_index(
        &parse_index(&index_json(&[block(1, "all".into(), "security")])).unwrap(),
        NOW,
    )
    .unwrap();
    // Indexes without a key, each under the index cap, fill the store with the largest entries
    // until a read is refused for the file size, long before the entry count.
    let mut refused = false;
    for r in 0..40u64 {
        let before = st.clone();
        match st.take_index(&big_index(r * 600, 600), NOW + r + 1) {
            Ok(()) => {}
            Err(StateError::TooManyBlocks) => {
                assert_eq!(st, before);
                refused = true;
                break;
            }
            Err(e) => panic!("{e}"),
        }
    }
    assert!(refused);
    assert!(st.blocks().len() < MAX_STORED_BLOCKS);
    st.save(tmp.path()).unwrap();
    assert!(std::fs::metadata(state_path(tmp.path())).unwrap().len() <= MAX_STATE_BYTES);
    let loaded = IndexState::load(tmp.path()).unwrap();
    assert_eq!(loaded, st);
    assert_eq!(
        loaded.state_with(&NONE, &demo(), v("1.0.0"), NOW, Some(NOW)),
        PluginState::Blocked {
            reason: ReasonCode::Security
        }
    );
    // Statements cannot push it over either: refused with nothing changed, and it still loads.
    let mut no_room = false;
    for n in 0..400u64 {
        let before = st.clone();
        let s = Statement {
            id: id(&long_id(n)),
            counter: 1,
            min_version: v(BIG_VERSION),
            lifted: (u64::MAX - MAX_LIFTED as u64 + 1..=u64::MAX).collect(),
        };
        match st.take_statement(&s) {
            Ok(()) => {}
            Err(StatementError::NoRoom) => {
                assert_eq!(st, before);
                no_room = true;
                break;
            }
            Err(e) => panic!("{e}"),
        }
    }
    assert!(no_room);
    st.save(tmp.path()).unwrap();
    assert_eq!(IndexState::load(tmp.path()).unwrap(), st);
    // A state too big to load again is never written.
    let tmp2 = tempfile::tempdir().unwrap();
    let mut over = st.clone();
    while over.encode().is_ok() {
        let n = over.statements.len() as u64 + 1000;
        over.statements.insert(
            id(&long_id(n)),
            StatementRecord {
                counter: 1,
                min_version: v(BIG_VERSION),
                lifted: (u64::MAX - MAX_LIFTED as u64 + 1..=u64::MAX).collect(),
            },
        );
    }
    assert!(matches!(
        over.save(tmp2.path()),
        Err(StateError::TooManyBlocks)
    ));
    assert!(!state_path(tmp2.path()).exists());
}

#[test]
fn only_the_index_and_statement_paths_are_valid() {
    let r = demo();
    for ok in [
        INDEX_PATH.to_string(),
        statement_path(&r),
        statement_sig_path(&r),
    ] {
        assert!(valid_index_path(&ok), "{ok}");
    }
    for bad in [
        "",
        "/index.json",
        "index.json.sig",
        "statement/x.json",
        "statement/../index.json",
        "statement/tools.starorg.demo.json/x",
        "statement/tools.starorg.demo.sig",
        "statement/tools.starorg.demo",
        "Statement/tools.starorg.demo.json",
        "patches/x.patch.toml",
    ] {
        assert!(!valid_index_path(bad), "{bad}");
    }
}

/// An in-memory index repository.
struct Mem {
    id: u64,
    name: String,
    files: BTreeMap<String, Vec<u8>>,
    asked: RefCell<Vec<String>>,
}

impl Mem {
    fn new(files: &[(&str, &[u8])]) -> Self {
        Mem {
            id: 77,
            name: format!("{INDEX_OWNER}/{INDEX_NAME}"),
            files: files
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_vec()))
                .collect(),
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl PluginIndexTransport for Mem {
    fn repo(&self, _: &RepoAddr) -> Result<RepoInfo, RepoError> {
        self.asked.borrow_mut().push("repo".into());
        Ok(RepoInfo {
            id: self.id,
            full_name: self.name.clone(),
        })
    }
    fn head_commit(&self, _: &RepoAddr) -> Result<CommitInfo, RepoError> {
        self.asked.borrow_mut().push("head".into());
        Ok(CommitInfo {
            sha: C.into(),
            date: String::new(),
        })
    }
    fn file(&self, _: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError> {
        assert_eq!(commit, C);
        assert!(valid_index_path(path), "{path}");
        self.asked.borrow_mut().push(path.into());
        let b = self
            .files
            .get(path)
            .cloned()
            .ok_or_else(|| RepoError::NotFound("gone".into()))?;
        if b.len() as u64 > max {
            return Err(RepoError::Refused("too big".into()));
        }
        Ok(b)
    }
}

#[test]
fn read_index_asks_only_with_a_pinned_id() {
    let idx = index_json(&[]);
    let m = Mem::new(&[(INDEX_PATH, &idx)]);
    let go = || Ok(());
    // No id compiled in: refused before any request.
    let e = read_index(&m, &index_addr(), INDEX_REPO_ID, &[demo()], &go).unwrap_err();
    assert!(matches!(e, RepoError::Refused(_)));
    assert!(m.asked.borrow().is_empty());
    // Another id: refused after the repository record only.
    let e = read_index(&m, &index_addr(), Some(78), &[demo()], &go).unwrap_err();
    assert!(matches!(e, RepoError::Refused(m) if m == "this is not the plugin index"));
    assert_eq!(*m.asked.borrow(), ["repo"]);
    // No statement: left out.
    m.asked.borrow_mut().clear();
    let read = read_index(&m, &index_addr(), Some(77), &[demo()], &go).unwrap();
    assert_eq!(read.repo_id, 77);
    assert_eq!(read.commit, C);
    assert!(read.statements.is_empty());
    assert_eq!(
        *m.asked.borrow(),
        [
            "repo",
            "head",
            INDEX_PATH,
            "statement/tools.starorg.demo.json"
        ]
    );
    // A statement without its signature: kept with an empty one (refused as unsigned later).
    let m = Mem::new(&[
        (INDEX_PATH, &idx),
        ("statement/tools.starorg.demo.json", b"{}"),
    ]);
    let read = read_index(&m, &index_addr(), Some(77), &[demo()], &go).unwrap();
    assert_eq!(read.statements.len(), 1);
    assert!(read.statements[0].signature.is_empty());
    assert!(format!("{:?}", read.statements[0]).contains("json_bytes: 2"));
    // A stop from the caller: nothing more is asked.
    let m = Mem::new(&[(INDEX_PATH, &idx)]);
    let stop = || Err("switched off".to_string());
    let e = read_index(&m, &index_addr(), Some(77), &[demo()], &stop).unwrap_err();
    assert!(matches!(e, RepoError::Stopped(_)));
    assert!(m.asked.borrow().is_empty());
    // A bad index: refused with a fixed text.
    let m = Mem::new(&[(INDEX_PATH, b"{\"format\": 1}")]);
    let e = read_index(&m, &index_addr(), Some(77), &[], &go).unwrap_err();
    assert!(matches!(e, RepoError::Refused(t) if t == IndexError::BadJson.to_string()));
}

#[test]
fn ids_and_versions_follow_the_plugin_api_rules() {
    for good in [
        "com.example.lights",
        "tools.starorg.demo",
        "org.example-1.a-b.c0",
    ] {
        assert_eq!(id(good).as_str(), good);
    }
    for bad in [
        "",
        "lights",
        "com.lights",
        "com..lights",
        "Com.example.lights",
        "com.-x.y",
        "com.example.con",
        "com.example.lpt1",
    ] {
        assert!(IndexId::parse(bad).is_err(), "{bad}");
    }
    assert!(IndexId::parse(&format!("com.example.{}", "a".repeat(53))).is_err());
    assert!(IndexId::parse("com.example.com10").is_ok());
    assert!(v("1.2.10") > v("1.2.9"));
    for bad in ["", "1.2", "01.2.3", "1.2.3-beta", "v1.2.3", " 1.2.3"] {
        assert!(IndexVersion::parse(bad).is_err(), "{bad}");
    }
    assert_eq!(serde_json::to_string(&v("1.2.3")).unwrap(), "\"1.2.3\"");
    assert!(serde_json::from_str::<IndexVersion>("\"1.2\"").is_err());
}

/// Spec 22.6: what a good read with a valid statement listed is kept for a file's review.
#[test]
fn the_listing_is_stored_for_the_ids_with_a_statement() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = IndexState::default();
    let index = parse_index(&index_json(&[])).unwrap();
    state.take_index(&index, NOW).unwrap();
    assert!(state.listing(&demo()).is_none(), "no valid statement");
    state.take_listing(&index, &[demo()], NOW).unwrap();
    // A later read without a valid statement changes nothing of it.
    state.take_index(&index, NOW + 9).unwrap();
    state.save(dir.path()).unwrap();
    let state = IndexState::load(dir.path()).unwrap();
    let l = state.listing(&demo()).unwrap();
    assert_eq!((l.read_at, l.versions.len()), (NOW, 2));
    assert!(l.entry(v("1.1.0")).unwrap().yanked);
    let newest = |app| l.newest_installable(IndexVersion::ZERO, v(app));
    assert_eq!(newest("2.3.0").unwrap().version, v("1.0.0"));
    assert!(newest("2.2.9").is_none());

    let mut state = state;
    state
        .take_listing(&Index::default(), &[demo()], NOW + 10)
        .unwrap();
    assert!(state.listing(&demo()).is_none(), "the id is gone");

    // A changed file does not read.
    let path = state_path(dir.path());
    let good = std::fs::read_to_string(&path).unwrap();
    for (from, to) in [
        (SHA.to_string(), SHA.to_ascii_uppercase()),
        ("\"0123456789ABCDEF\"".into(), "\"0123456789abcdef\"".into()),
        ("\"1.1.0\"".into(), "\"1.0.0\"".into()),
        ("\"read_at\"".into(), "\"at\"".into()),
    ] {
        let bad = good.replace(&from, &to);
        assert_ne!(bad, good);
        std::fs::write(&path, bad).unwrap();
        assert!(matches!(
            IndexState::load(dir.path()),
            Err(StateError::Damaged)
        ));
    }
}
