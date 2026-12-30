//! Signed statement tests (task S5, `docs/plans/specs/plugin-sandbox.md` section 16). Fixtures:
//! `tests/fixtures/statement-v1/` and `tests/fixtures/package-v1/` (made-up, see their READMEs).

use crate::package::{PackageError, PluginKeys, read_package, sha256};
use crate::statement::{StatementRefused, expected, take_statement, verify_statement};
use starorg_core::source::plugin_index::{
    AtBuild, IndexEntry, IndexId, IndexState, IndexVersion, RawStatement, StatementError,
    parse_index,
};
use starorg_plugin_api::Version;

const PACKAGE: &[u8] =
    include_bytes!("../tests/fixtures/package-v1/com.example.lights-1.2.0.scplugin");
const PACKAGE_SIG: &[u8] =
    include_bytes!("../tests/fixtures/package-v1/com.example.lights-1.2.0.scplugin.sig");
const PACKAGE_KEY: &str = include_str!("../tests/fixtures/package-v1/plugin-key.pub");
const UPDATER_KEY: &str = include_str!("../tests/fixtures/package-v1/updater-key.pub");
const STATEMENT_KEY: &str = include_str!("../tests/fixtures/statement-v1/statement-key.pub");
const S1: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s1.json");
const S1_SIG: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s1.json.sig");
const S2: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s2.json");
const S2_SIG: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s2.json.sig");
const S2_OTHER: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s2-other.json");
const S2_OTHER_SIG: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s2-other.json.sig");
const WRONG_KIND: &[u8] = include_bytes!("../tests/fixtures/statement-v1/wrong-kind.json");
const WRONG_KIND_SIG: &[u8] = include_bytes!("../tests/fixtures/statement-v1/wrong-kind.json.sig");

/// The two plugin keys, current and spare: the package's and the statements'.
fn keys() -> PluginKeys {
    PluginKeys::new(&[PACKAGE_KEY, STATEMENT_KEY], UPDATER_KEY).unwrap()
}

fn lights() -> IndexId {
    IndexId::parse("com.example.lights").unwrap()
}

fn raw(json: &[u8], sig: &[u8]) -> RawStatement {
    RawStatement {
        id: lights(),
        json: json.to_vec(),
        signature: sig.to_vec(),
    }
}

#[test]
fn a_signed_statement_verifies_and_parses() {
    let s = verify_statement(S2, S2_SIG, &keys(), &lights()).unwrap();
    assert_eq!(s.counter, 2);
    assert_eq!(s.min_version, IndexVersion::new(1, 3, 0));
    assert_eq!(s.lifted, [5]);
    // Without the key that signed it: not a plugin key.
    let only_package_key = PluginKeys::new(&[PACKAGE_KEY], UPDATER_KEY).unwrap();
    assert_eq!(
        verify_statement(S2, S2_SIG, &only_package_key, &lights()),
        Err(StatementRefused::Signature(PackageError::UnknownKey))
    );
    // Read for another plugin: refused after the signature.
    let other = IndexId::parse("com.example.other").unwrap();
    assert_eq!(
        verify_statement(S2, S2_SIG, &keys(), &other),
        Err(StatementRefused::Statement(StatementError::WrongId))
    );
    // One changed byte.
    let mut changed = S2.to_vec();
    if let Some(b) = changed.iter_mut().find(|b| **b == b'3') {
        *b = b'0';
    }
    assert_eq!(
        verify_statement(&changed, S2_SIG, &keys(), &lights()),
        Err(StatementRefused::Signature(PackageError::BadSignature))
    );
    assert_eq!(
        verify_statement(S2, b"", &keys(), &lights()),
        Err(StatementRefused::Signature(PackageError::Unsigned))
    );
}

/// Section 16: a package signature never passes for a statement, nor a signed file of another
/// kind; the old state is kept.
#[test]
fn statement_with_a_package_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = IndexState::default();
    take_statement(&mut state, &raw(S1, S1_SIG), &keys()).unwrap();
    state.save(tmp.path()).unwrap();
    let before = state.clone();
    for (json, sig, want) in [
        // The package and its own valid signature, offered as the statement.
        (
            PACKAGE,
            PACKAGE_SIG,
            StatementRefused::Statement(StatementError::BadJson),
        ),
        // A statement with the package's signature.
        (
            S2,
            PACKAGE_SIG,
            StatementRefused::Signature(PackageError::BadSignature),
        ),
        // A validly signed JSON file whose kind is not the statement's.
        (
            WRONG_KIND,
            WRONG_KIND_SIG,
            StatementRefused::Statement(StatementError::WrongKind),
        ),
    ] {
        let got = take_statement(&mut state, &raw(json, sig), &keys());
        assert_eq!(got, Err(want));
        assert_eq!(state, before);
        let text = want.to_string();
        assert!(
            text.contains("statement") || text.contains("signed"),
            "{text}"
        );
    }
    assert_eq!(IndexState::load(tmp.path()).unwrap(), before);
}

/// Section 16: the highest counter seen is kept; a lower one, or the same one with other
/// content, is refused and the old state kept, across a restart too.
#[test]
fn statement_counter_never_goes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = IndexState::default();
    take_statement(&mut state, &raw(S2, S2_SIG), &keys()).unwrap();
    state.save(tmp.path()).unwrap();
    let mut state = IndexState::load(tmp.path()).unwrap();
    let before = state.clone();
    assert_eq!(
        take_statement(&mut state, &raw(S1, S1_SIG), &keys()),
        Err(StatementRefused::Statement(StatementError::CounterWentBack))
    );
    assert_eq!(
        take_statement(&mut state, &raw(S2_OTHER, S2_OTHER_SIG), &keys()),
        Err(StatementRefused::Statement(StatementError::CounterReused))
    );
    assert_eq!(state, before);
    let rec = state.statement(&lights()).unwrap();
    assert_eq!(rec.counter, 2);
    assert_eq!(rec.min_version, IndexVersion::new(1, 3, 0));
    // The same statement read again changes nothing.
    take_statement(&mut state, &raw(S2, S2_SIG), &keys()).unwrap();
    assert_eq!(state, before);
}

/// The index entry of the fixture package (1.2.0), with its real size and hash.
fn entry() -> IndexEntry {
    let hex: String = sha256(PACKAGE).iter().map(|b| format!("{b:02x}")).collect();
    let json = serde_json::json!({
        "format": 1,
        "plugins": [{ "id": "com.example.lights", "versions": [
            { "version": "1.2.0", "sha256": hex, "size": PACKAGE.len(),
              "key_id": "0123456789ABCDEF", "min_app": "2.3.0", "yanked": false }
        ]}],
        "blocked": [],
    });
    let idx = parse_index(json.to_string().as_bytes()).unwrap();
    idx.entry(&lights(), IndexVersion::new(1, 2, 0))
        .unwrap()
        .clone()
}

/// Section 16: an old, correctly signed version below the signed minimum is refused on a fresh
/// install, by the statement and by `MIN_AT_BUILD`.
#[test]
fn old_signed_version_below_signed_minimum() {
    let e = entry();
    let none = AtBuild {
        min: &[],
        blocked: &[],
        lifted: &[],
    };
    // A fresh PC that read statement 1 (minimum 1.0.0): 1.2.0 installs.
    let mut state = IndexState::default();
    take_statement(&mut state, &raw(S1, S1_SIG), &keys()).unwrap();
    let ok = expected(&lights(), &e, state.minimum(&lights(), &none), None).unwrap();
    assert_eq!(
        read_package(PACKAGE, PACKAGE_SIG, &ok, &keys())
            .unwrap()
            .version(),
        Version::new(1, 2, 0)
    );
    // Statement 2 raises the minimum to 1.3.0: the same signed package is refused.
    take_statement(&mut state, &raw(S2, S2_SIG), &keys()).unwrap();
    let want = expected(&lights(), &e, state.minimum(&lights(), &none), None).unwrap();
    assert_eq!(want.minimum, Version::new(1, 3, 0));
    assert_eq!(
        read_package(PACKAGE, PACKAGE_SIG, &want, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );
    // A fresh PC with only statement 1, in an app release whose MIN_AT_BUILD is 1.3.0.
    let mut fresh = IndexState::default();
    take_statement(&mut fresh, &raw(S1, S1_SIG), &keys()).unwrap();
    let release = AtBuild {
        min: &[("com.example.lights", IndexVersion::new(1, 3, 0))],
        ..none
    };
    let want = expected(&lights(), &e, fresh.minimum(&lights(), &release), None).unwrap();
    assert_eq!(
        read_package(PACKAGE, PACKAGE_SIG, &want, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );
    // And the version floor of installed.toml counts as well.
    let want = expected(
        &lights(),
        &e,
        IndexVersion::ZERO,
        Some(Version::new(1, 2, 1)),
    )
    .unwrap();
    assert_eq!(want.minimum, Version::new(1, 2, 1));
}

/// A block lifted by a signed statement only; the index's own word lifts nothing.
#[test]
fn a_signed_statement_lifts_its_block() {
    use starorg_core::source::plugin_index::{PluginState, ReasonCode};
    let json = serde_json::json!({
        "format": 1, "plugins": [],
        "blocked": [{ "block": 5, "plugin": "com.example.lights", "versions": "all",
                      "reason": "broken", "date": "2026-12-28", "lifted": true }],
    });
    let idx = parse_index(json.to_string().as_bytes()).unwrap();
    let mut state = IndexState::default();
    state.take_index(&idx, 1_800_000_000).unwrap();
    let at = |s: &IndexState| {
        s.state(
            &lights(),
            IndexVersion::new(1, 2, 0),
            1_800_000_100,
            Some(1_800_000_000),
        )
    };
    assert_eq!(
        at(&state),
        PluginState::Blocked {
            reason: ReasonCode::Broken
        }
    );
    take_statement(&mut state, &raw(S1, S1_SIG), &keys()).unwrap();
    assert_ne!(at(&state), PluginState::Allowed);
    take_statement(&mut state, &raw(S2, S2_SIG), &keys()).unwrap();
    assert_eq!(at(&state), PluginState::Allowed);
}
