//! Task S8 (plugin-sandbox spec section 5): the manifest keys of a sandboxed plugin, their
//! closed value sets, and the ceiling check of a package against its slot stub (the
//! `capability_above_the_ceiling` and `trusted_or_frames_key` rows of section 16's
//! hostile-package table, at the manifest level). All ids are made up.

use starorg_plugin_api::{
    CeilingError, Manifest, Party, Rule, SecretGrant, SharedGrant, Trusted, UserOriginGrant,
    within_ceiling,
};

const ID: &str = "tools.starorg.relay";

fn text(party: &str, caps: &str) -> String {
    format!(
        "[plugin]\nid = \"{ID}\"\nname = \"Relay\"\ndescription = \"Made up.\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n{party}\n[capabilities]\n{caps}"
    )
}

fn parse(caps: &str) -> Manifest {
    Manifest::parse(&text("", caps)).unwrap_or_else(|e| panic!("{caps}: {e}"))
}

fn refused(caps: &str) -> (String, Rule) {
    let e = Manifest::parse(&text("", caps))
        .err()
        .unwrap_or_else(|| panic!("{caps}: parsed, but should be refused"));
    (e.key, e.rule)
}

/// The stub of the slot as S9 will write it: the ceiling.
const STUB: &str = "signals = [\"ship.*\", \"identity.shard\"]\n\
                    signal_sources = [\"game\"]\n\
                    shared = [\"frame\", \"signals\", \"session\", \"help\"]\n\
                    user_origin = [\"ws\", \"auth\"]\nsign_in = true\n\
                    secrets = [\"token\", \"door\"]\nteam = true\n\
                    storage = \"64KiB\"\n";

#[test]
fn the_counts_move_with_the_new_keys() {
    // 26 before S8; `shared`, `user_origin` and `secrets` each have a rule of their own.
    // `sign_in` and `team` are true or false and break only `Type`.
    assert_eq!(Rule::ALL.len(), 29);
    // No new trusted name: the sandbox keys are their own keys, not `trusted` entries.
    assert_eq!(Trusted::ALL.len(), 13);
    assert_eq!(SharedGrant::ALL.len(), 4);
    assert_eq!(UserOriginGrant::ALL.len(), 2);
    assert_eq!(SecretGrant::ALL.len(), 2);
}

#[test]
fn every_value_of_every_closed_set_parses() {
    let m = parse(STUB);
    let c = &m.capabilities;
    assert_eq!(c.shared, SharedGrant::ALL);
    assert_eq!(c.user_origin, UserOriginGrant::ALL);
    assert!(c.sign_in);
    assert_eq!(c.secrets, SecretGrant::ALL);
    assert!(c.team);
    for (g, name) in SharedGrant::ALL
        .iter()
        .map(|g| g.as_str())
        .zip(["frame", "signals", "session", "help"])
    {
        assert_eq!(g, name);
    }
    assert_eq!(
        UserOriginGrant::ALL.map(UserOriginGrant::as_str),
        ["ws", "auth"]
    );
    assert_eq!(SecretGrant::ALL.map(SecretGrant::as_str), ["token", "door"]);
}

#[test]
fn absent_and_false_mean_none() {
    let none = parse("");
    let c = &none.capabilities;
    assert!(c.shared.is_empty() && c.user_origin.is_empty() && c.secrets.is_empty());
    assert!(!c.sign_in && !c.team);
    let off = parse("sign_in = false\nteam = false\n");
    assert_eq!(off.capabilities, none.capabilities);
}

#[test]
fn unknown_values_in_each_closed_set_are_refused() {
    for (caps, key, rule) in [
        ("shared = [\"raw\"]", "capabilities.shared", Rule::Shared),
        ("shared = [\"Frame\"]", "capabilities.shared", Rule::Shared),
        ("shared = [\"frame \"]", "capabilities.shared", Rule::Shared),
        ("shared = [\"\"]", "capabilities.shared", Rule::Shared),
        (
            "user_origin = [\"http\"]",
            "capabilities.user_origin",
            Rule::UserOrigin,
        ),
        (
            "user_origin = [\"wss\"]",
            "capabilities.user_origin",
            Rule::UserOrigin,
        ),
        (
            "secrets = [\"password\"]",
            "capabilities.secrets",
            Rule::Secrets,
        ),
        (
            "secrets = [\"TOKEN\"]",
            "capabilities.secrets",
            Rule::Secrets,
        ),
    ] {
        assert_eq!(refused(caps), (key.to_string(), rule), "{caps}");
    }
}

#[test]
fn twice_empty_and_wrong_types_are_refused() {
    for (caps, key, rule) in [
        (
            "shared = [\"help\", \"help\"]",
            "capabilities.shared",
            Rule::Shared,
        ),
        ("shared = []", "capabilities.shared", Rule::Shared),
        (
            "user_origin = [\"ws\", \"ws\"]",
            "capabilities.user_origin",
            Rule::UserOrigin,
        ),
        (
            "user_origin = []",
            "capabilities.user_origin",
            Rule::UserOrigin,
        ),
        ("secrets = []", "capabilities.secrets", Rule::Secrets),
        ("shared = \"frame\"", "capabilities.shared", Rule::Type),
        ("shared = [1]", "capabilities.shared", Rule::Type),
        ("user_origin = true", "capabilities.user_origin", Rule::Type),
        (
            "secrets = [[\"token\"]]",
            "capabilities.secrets",
            Rule::Type,
        ),
        ("sign_in = 1", "capabilities.sign_in", Rule::Type),
        (
            "sign_in = [\"browser\"]",
            "capabilities.sign_in",
            Rule::Type,
        ),
        ("team = \"true\"", "capabilities.team", Rule::Type),
        ("teams = true", "capabilities.teams", Rule::UnknownKey),
    ] {
        assert_eq!(refused(caps), (key.to_string(), rule), "{caps}");
    }
}

#[test]
fn a_package_equal_to_or_below_the_stub_is_within() {
    let stub = parse(STUB);
    assert_eq!(within_ceiling(&stub, &stub), Ok(()));
    for caps in [
        "",
        "shared = [\"frame\"]\nuser_origin = [\"ws\"]\n",
        "signals = [\"ship.*\"]\nsecrets = [\"token\"]\nstorage = \"1KiB\"\n",
        "signal_sources = [\"game\"]\nsign_in = true\nteam = true\n",
    ] {
        assert_eq!(within_ceiling(&parse(caps), &stub), Ok(()), "{caps}");
    }
}

/// Section 16, hostile packages: `capability_above_the_ceiling`. One case per key the stub
/// bounds; each names the key and nothing of either manifest.
#[test]
fn capability_above_the_ceiling() {
    let stub = parse(STUB);
    for (caps, key) in [
        ("signals = [\"control.*\"]", "capabilities.signals"),
        ("signals = [\"identity.handle\"]", "capabilities.signals"),
        ("net = [\"api.example.com\"]", "capabilities.net"),
        ("storage = \"65KiB\"", "capabilities.storage"),
        ("actions = true", "capabilities.actions"),
        (
            "[[capabilities.hid]]\nvendor = 1\nusage_page = 2\nfeature_reports = [3]",
            "capabilities.hid",
        ),
    ] {
        assert_eq!(
            within_ceiling(&parse(caps), &stub),
            Err(CeilingError::AboveCeiling(key)),
            "{caps}"
        );
    }
    // Each sandbox key above a narrower stub.
    let narrow = parse(
        "shared = [\"signals\"]\nuser_origin = [\"ws\"]\nsecrets = [\"token\"]\nstorage = \"1KiB\"\n",
    );
    for (caps, key) in [
        ("shared = [\"frame\"]", "capabilities.shared"),
        ("shared = [\"signals\", \"help\"]", "capabilities.shared"),
        ("user_origin = [\"auth\"]", "capabilities.user_origin"),
        ("sign_in = true", "capabilities.sign_in"),
        ("secrets = [\"door\"]", "capabilities.secrets"),
        ("team = true", "capabilities.team"),
        ("storage = \"2KiB\"", "capabilities.storage"),
    ] {
        assert_eq!(
            within_ceiling(&parse(caps), &narrow),
            Err(CeilingError::AboveCeiling(key)),
            "{caps}"
        );
    }
    // Storage asked of a stub with none.
    assert_eq!(
        within_ceiling(&parse("storage = \"1B\""), &parse("")),
        Err(CeilingError::AboveCeiling("capabilities.storage"))
    );
    // Kinds and dependencies are bounded too.
    let kinds = Manifest::parse(
        &text("", "").replace("kind = [\"sink\"]", "kind = [\"sink\", \"server\"]"),
    )
    .unwrap();
    assert_eq!(
        within_ceiling(&kinds, &stub),
        Err(CeilingError::AboveCeiling("plugin.kind"))
    );
    let needs = Manifest::parse(&format!(
        "{}[depends]\nrequires = [\"tools.starorg.telemetry\"]\n",
        text("", "").replace("[capabilities]\n", "")
    ))
    .unwrap();
    assert_eq!(
        within_ceiling(&needs, &stub),
        Err(CeilingError::AboveCeiling("depends.requires"))
    );
    // `optional` and `holds` are bounded on their own, not by `requires`.
    let depends = |deps: &str| {
        Manifest::parse(&format!(
            "{}[depends]\n{deps}",
            text("", "").replace("[capabilities]\n", "")
        ))
        .unwrap_or_else(|e| panic!("{deps}: {e}"))
    };
    let requires_only = depends("requires = [\"tools.starorg.telemetry\"]\n");
    assert_eq!(within_ceiling(&requires_only, &requires_only), Ok(()));
    for (deps, key) in [
        (
            "optional = [\"tools.starorg.telemetry\"]\n",
            "depends.optional",
        ),
        (
            "requires = [\"tools.starorg.telemetry\"]\nholds = true\n",
            "depends.holds",
        ),
    ] {
        assert_eq!(
            within_ceiling(&depends(deps), &requires_only),
            Err(CeilingError::AboveCeiling(key)),
            "{deps}"
        );
    }
    // The default source, the game, above a stub that has only the replay.
    assert_eq!(
        within_ceiling(&parse(""), &parse("signal_sources = [\"replay\"]")),
        Err(CeilingError::AboveCeiling("capabilities.signal_sources"))
    );
    // A hid entry must match one stub entry in vendor and usage page, its reports a subset.
    let hid = |vendor: u32, page: u32, reports: &str| {
        parse(&format!(
            "[[capabilities.hid]]\nvendor = {vendor}\nusage_page = {page}\n\
             feature_reports = [{reports}]"
        ))
    };
    let hid_stub = hid(1, 2, "3");
    assert_eq!(within_ceiling(&hid(1, 2, "3"), &hid_stub), Ok(()));
    for (package, what) in [
        (hid(1, 2, "3, 4"), "more reports"),
        (hid(9, 2, "3"), "another vendor"),
        (hid(1, 9, "3"), "another usage page"),
    ] {
        assert_eq!(
            within_ceiling(&package, &hid_stub),
            Err(CeilingError::AboveCeiling("capabilities.hid")),
            "{what}"
        );
    }
    assert_eq!(
        CeilingError::AboveCeiling("capabilities.shared").to_string(),
        "capabilities.shared asks for more than this slot allows"
    );
}

/// Section 16, hostile packages: `trusted_or_frames_key`. Refused in a package whatever the
/// stub says, even a stub that has the key itself.
#[test]
fn trusted_or_frames_key() {
    let generous = parse(&format!(
        "{STUB}publish = [\"game.*\"]\nframes = [\"raw\", \"bridge-v1\"]\n\
         trusted = [\"net-user-address\", \"services\"]\nscreen = true\n"
    ));
    for (caps, key) in [
        ("frames = [\"raw\"]", "capabilities.frames"),
        ("frames = [\"bridge-v1\"]", "capabilities.frames"),
        ("trusted = [\"net-user-address\"]", "capabilities.trusted"),
        ("trusted = [\"services\"]", "capabilities.trusted"),
        ("publish = [\"game.*\"]", "capabilities.publish"),
        ("screen = true", "capabilities.screen"),
        (
            "signal_sources = [\"game\", \"replay\"]",
            "capabilities.signal_sources",
        ),
        ("signal_sources = [\"mock\"]", "capabilities.signal_sources"),
    ] {
        let e = Err(CeilingError::NeverInAPackage(key));
        assert_eq!(within_ceiling(&parse(caps), &generous), e, "{caps}");
        assert_eq!(within_ceiling(&parse(caps), &parse(STUB)), e, "{caps}");
    }
    assert_eq!(
        CeilingError::NeverInAPackage("capabilities.frames").to_string(),
        "capabilities.frames is never given to a plugin package"
    );
}

/// Section 16, hostile packages: `wrong_id`, at the manifest level.
#[test]
fn another_id_is_refused() {
    let stub = parse(STUB);
    let other = Manifest::parse(&text("", STUB).replace(ID, "tools.starorg.relay2")).unwrap();
    assert_eq!(within_ceiling(&other, &stub), Err(CeilingError::OtherId));
    let squatter = Manifest::parse(&text("", "").replace(ID, "com.example.relay")).unwrap();
    assert_eq!(within_ceiling(&squatter, &stub), Err(CeilingError::OtherId));
}

/// A package's `party` gives it nothing: the ceiling ignores it either way.
#[test]
fn party_in_a_package_is_ignored() {
    let stub = Manifest::parse(&text("party = \"first\"", STUB)).unwrap();
    for party in ["party = \"first\"", "party = \"third\"", ""] {
        let p = Manifest::parse(&text(party, STUB)).unwrap();
        assert_eq!(within_ceiling(&p, &stub), Ok(()), "{party}");
        let above = Manifest::parse(&text(party, "actions = true\n")).unwrap();
        assert_eq!(
            within_ceiling(&above, &stub),
            Err(CeilingError::AboveCeiling("capabilities.actions")),
            "{party}"
        );
    }
    assert_eq!(stub.party, Some(Party::First));
}
