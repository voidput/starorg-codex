//! Task S8 (plugin-sandbox spec section 5): the manifest keys of a sandboxed plugin, their
//! closed value sets, and the ceiling check of a package against its slot stub (the
//! `capability_above_the_ceiling` and `trusted_or_frames_key` rows of section 16's
//! hostile-package table, at the manifest level). All ids are made up.

use starorg_plugin_api::manifest::{
    LinkParamKind, MAX_LINK_LABEL, MAX_LINKS, OpenTarget, USER_SERVER_HOST, ValueKind, net_entry,
};
use starorg_plugin_api::{
    CeilingError, ContentGrant, LogGrant, Manifest, Party, Rule, SecretGrant, TokenBody, Trusted,
    names_its_sign_in, within_ceiling, within_private_maximum,
};
use starorg_signals::Unit;

const ID: &str = "tools.starorg.demo";

fn text(party: &str, caps: &str) -> String {
    format!(
        "[plugin]\nid = \"{ID}\"\nname = \"Demo\"\ndescription = \"Made up.\"\n\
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
                    sign_in = true\nsecrets = [\"token\"]\n\
                    storage = \"64KiB\"\n";

#[test]
fn the_counts_move_with_the_new_keys() {
    // `secrets`, `log`, `data`, `values`, `content`, `memory`, `[sign_in]`, `user_server`,
    // `links` and `opens` each have a rule of their own; `sign_in` is true or false and breaks only `Type`.
    assert_eq!(Rule::ALL.len(), 36);
    // No new trusted name: the sandbox keys are their own keys, not `trusted` entries.
    assert_eq!(Trusted::ALL.len(), 13);
    assert_eq!(SecretGrant::ALL.len(), 1);
}

#[test]
fn every_value_of_every_closed_set_parses() {
    let m = parse(STUB);
    let c = &m.capabilities;
    assert!(c.sign_in);
    assert_eq!(c.secrets, SecretGrant::ALL);
    assert_eq!(SecretGrant::ALL.map(SecretGrant::as_str), ["token"]);
}

#[test]
fn absent_and_false_mean_none() {
    let none = parse("");
    let c = &none.capabilities;
    assert!(c.secrets.is_empty());
    assert!(!c.sign_in && !c.user_server);
    let off = parse("sign_in = false\nuser_server = false\n");
    assert_eq!(off.capabilities, none.capabilities);
}

#[test]
fn unknown_values_in_each_closed_set_are_refused() {
    for (caps, key, rule) in [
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
            "secrets = [\"token\", \"token\"]",
            "capabilities.secrets",
            Rule::Secrets,
        ),
        ("secrets = []", "capabilities.secrets", Rule::Secrets),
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
        ("secret = true", "capabilities.secret", Rule::UnknownKey),
    ] {
        assert_eq!(refused(caps), (key.to_string(), rule), "{caps}");
    }
}

/// Task S9b: one level of the log, named by its exact word.
#[test]
fn log_is_one_of_three_levels() {
    assert_eq!(parse("").capabilities.log, None);
    for (level, name) in LogGrant::ALL.into_iter().zip(["events", "redacted", "raw"]) {
        let m = parse(&format!("log = \"{name}\""));
        assert_eq!(m.capabilities.log, Some(level));
        assert_eq!(level.as_str(), name);
    }
    for bad in ["\"all\"", "\"Raw\"", "\"\"", "\"events,raw\""] {
        assert_eq!(
            refused(&format!("log = {bad}")),
            ("capabilities.log".into(), Rule::Log),
            "{bad}"
        );
    }
    for bad in ["true", "[\"events\"]", "1"] {
        assert_eq!(
            refused(&format!("log = {bad}")),
            ("capabilities.log".into(), Rule::Type),
            "{bad}"
        );
    }
    // Old logs have no key.
    assert_eq!(refused("log_history = true").1, Rule::UnknownKey);
    assert_eq!(
        refused("net_ws = [\"live.example.org\"]").1,
        Rule::UnknownKey
    );
}

/// Task S9b: a host, or a host and a path prefix.
#[test]
fn net_takes_a_host_and_a_path_prefix() {
    let long = format!("hooks.example.com/{}/", "p".repeat(126));
    for ok in [
        "api.example.org",
        "hooks.example.com/in/abc/",
        "hooks.example.com/A-b_c.~1/",
        long.as_str(),
    ] {
        let m = parse(&format!("net = [\"{ok}\"]"));
        assert_eq!(m.capabilities.net, [ok]);
    }
    let too_long = format!("hooks.example.com/{}/", "p".repeat(127));
    for bad in [
        "hooks.example.com/",
        "hooks.example.com/in",
        "hooks.example.com//",
        "hooks.example.com/a//b/",
        "hooks.example.com/a/../b/",
        "hooks.example.com/a..b/",
        "hooks.example.com/./",
        "hooks.example.com/%2e/",
        "hooks.example.com/a?b/",
        "hooks.example.com/a#b/",
        "hooks.example.com/a b/",
        "hooks.example.com/\u{e9}/",
        "hooks.example.com/a\\\\b/",
        "/in/abc/",
        "localhost/in/",
        "127.0.0.1/in/",
        "*.example.com/in/",
        "hooks.example.com:443/in/",
        "https://hooks.example.com/in/",
        too_long.as_str(),
    ] {
        assert_eq!(
            refused(&format!("net = [\"{bad}\"]")),
            ("capabilities.net".into(), Rule::Net),
            "{bad}"
        );
    }
    let many = |n: usize| {
        let hosts: Vec<_> = (0..n).map(|i| format!("\"h{i}.example.org\"")).collect();
        format!("net = [{}]", hosts.join(", "))
    };
    assert_eq!(parse(&many(48)).capabilities.net.len(), 48);
    assert_eq!(refused(&many(49)).1, Rule::Net);
}

#[test]
fn links_and_what_they_carry() {
    let m = parse(
        "links = true\n[links.show]\nlabel = \"Show the notes\"\nopens_page = true\n\
         [links.add]\nlabel = \"Add a note\"\n\
         [links.add.params.text]\ntype = \"text\"\nmax_length = 40\nrequired = true\n\
         [links.add.params.count]\ntype = \"number\"\nmin = -1\nmax = 2.5\n\
         [links.add.params.loud]\ntype = \"bool\"\n\
         [links.add.params.kind]\ntype = \"choice\"\nchoices = [\"a\", \"B-2\"]\n",
    );
    let names: Vec<_> = m.links.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["add", "show"]);
    assert!(m.links[1].opens_page && !m.links[0].opens_page);
    let params: Vec<_> = (m.links[0].params.iter())
        .map(|p| (p.name.as_str(), p.required, p.kind.clone()))
        .collect();
    let choices = vec!["a".to_string(), "B-2".to_string()];
    assert_eq!(
        params,
        [
            ("text", true, LinkParamKind::Text { max_chars: 40 }),
            (
                "count",
                false,
                LinkParamKind::Number {
                    min: -1.0,
                    max: 2.5
                }
            ),
            ("loud", false, LinkParamKind::Bool),
            ("kind", false, LinkParamKind::Choice { choices }),
        ],
        "in the manifest's order"
    );
}

#[test]
fn parameters_keep_the_order_they_are_written_in() {
    let names = |rest: &str| -> Vec<String> {
        let m = parse(&format!(
            "links = true\n[links.add]\nlabel = \"Add\"\n{rest}"
        ));
        m.links[0].params.iter().map(|p| p.name.clone()).collect()
    };
    let table = |n: &str| format!("[links.add.params.{n}]\ntype = \"bool\"\n");
    assert_eq!(
        names(&["z", "b", "m", "a"].map(table).concat()),
        ["z", "b", "m", "a"]
    );
    assert_eq!(
        names("params = { z = { type = \"bool\" }, a = { type = \"bool\" } }"),
        ["z", "a"]
    );
    assert_eq!(
        names("params.z.type = \"bool\"\nparams.a.type = \"bool\"\nparams.z.required = true"),
        ["z", "a"]
    );
}

/// A label stands in quotes beside the app's words.
#[test]
fn a_label_is_made_of_letters_digits_and_a_few_signs() {
    let caps = |label: &str| {
        let label = toml::Value::String(label.into());
        [
            format!("links = true\n[links.a]\nlabel = {label}"),
            format!("opens = true\n[opens.a]\nlabel = {label}\nscreen = \"mining\""),
        ]
    };
    for ok in [
        "Add a note (2), it's 50% + more: a/b & c - ok?!",
        "Notiz hinzufügen",
        "メモを追加",
        "أضف ملاحظة",
        "Добавить",
        "7",
    ] {
        for caps in caps(ok) {
            parse(&caps);
        }
    }
    for bad in [
        "a\" b",
        "a\u{201D} b",
        "a\u{2033} b",
        "a\u{02BA} b",
        "a\u{02EE} b",
        "a\u{05F4} b",
        "a\u{FF02} b",
        "a\u{300D} b",
        "a\u{A78C}\u{A78C} b",
        "a'' b",
        "a` b",
        "a\u{202E}b",
        "a\u{200F}b",
        "a\u{2069}b",
        "a\u{200B}b",
        "a\u{00A0}b",
        "a\tb",
        "a\u{0301}b",
        "\u{3164}",
        "\u{115F}\u{1160}",
        "\u{FFA0}",
        "\u{2800}",
        "- -",
        "a <b>",
        "a \u{2713}",
        "",
    ] {
        let [link, open] = caps(bad);
        assert_eq!(refused(&link).1, Rule::Links, "{bad:?}");
        assert_eq!(refused(&open).1, Rule::Opens, "{bad:?}");
    }
}

#[test]
fn a_link_table_outside_the_rules_is_refused() {
    let link = |rest: &str| format!("links = true\n[links.add]\nlabel = \"Add\"\n{rest}");
    let param = |rest: &str| link(&format!("[links.add.params.a]\n{rest}"));
    let many = |n: usize, one: &dyn Fn(usize) -> String| (0..n).map(one).collect::<String>();
    let long = "x".repeat(MAX_LINK_LABEL + 1);
    for (caps, rule) in [
        // The table without the capability.
        ("[links.add]\nlabel = \"Add\"".to_string(), Rule::Links),
        ("links = true\n[links.add]\n".into(), Rule::Missing),
        (
            "links = true\n[links.Add]\nlabel = \"Add\"".into(),
            Rule::Links,
        ),
        (
            "links = true\n[links.1a]\nlabel = \"Add\"".into(),
            Rule::Links,
        ),
        (
            "links = true\n[links.\"a/b\"]\nlabel = \"Add\"".into(),
            Rule::Links,
        ),
        (
            format!("links = true\n[links.a]\nlabel = \"{long}\""),
            Rule::Links,
        ),
        (
            "links = true\n[links.a]\nlabel = \"a\\u202Eb\"".into(),
            Rule::Links,
        ),
        (
            "links = true\n[links.a]\nlabel = 'a\" b'".into(),
            Rule::Links,
        ),
        (
            "links = true\n[links.a]\nlabel = \"a\u{201D} b\"".into(),
            Rule::Links,
        ),
        (link("url = \"x\""), Rule::UnknownKey),
        (
            link("opens_page = true\n[links.add.params.a]\ntype = \"bool\""),
            Rule::Links,
        ),
        (param("type = \"url\""), Rule::Links),
        (param("required = true"), Rule::Missing),
        (param("type = \"text\"\nmax_length = 201"), Rule::Links),
        (param("type = \"text\"\nmax_length = 0"), Rule::Links),
        (param("type = \"text\"\nmin = 1"), Rule::UnknownKey),
        (param("type = \"number\"\nmin = 1"), Rule::Missing),
        (param("type = \"number\"\nmin = 1\nmax = 1"), Rule::Links),
        (param("type = \"number\"\nmin = 1\nmax = inf"), Rule::Links),
        (param("type = \"number\"\nmin = nan\nmax = 1"), Rule::Links),
        (param("type = \"choice\""), Rule::Missing),
        (param("type = \"choice\"\nchoices = []"), Rule::Links),
        (param("type = \"choice\"\nchoices = [\"a b\"]"), Rule::Links),
        (
            many(MAX_LINKS + 1, &|n| format!("[links.l{n}]\nlabel = \"L\"\n")).replacen(
                "[links",
                "links = true\n[links",
                1,
            ),
            Rule::Links,
        ),
        (
            link(&many(9, &|n| {
                format!("[links.add.params.p{n}]\ntype = \"bool\"\n")
            })),
            Rule::Links,
        ),
    ] {
        assert_eq!(refused(&caps).1, rule, "{caps}");
    }
}

#[test]
fn an_open_is_a_fixed_https_address_or_a_screen() {
    let open = |target: &str| format!("opens = true\n[opens.a]\nlabel = \"Go\"\n{target}");
    let target = |t: &str| parse(&open(t)).opens[0].target.clone();
    let web = |host: &str, path: &str| OpenTarget::Web {
        host: host.into(),
        path: path.into(),
    };
    assert_eq!(
        target("url = \"https://example.org\""),
        web("example.org", "/")
    );
    let deep = target("url = \"https://docs.example.org/a/b.html\"");
    assert_eq!(deep, web("docs.example.org", "/a/b.html"));
    assert_eq!(
        target("screen = \"mining\""),
        OpenTarget::Screen("mining".into())
    );
    for bad in [
        "",
        "url = \"https://example.org\"\nscreen = \"mining\"",
        "screen = \"settings\"",
        "screen = \"Mining\"",
        "url = \"http://example.org/\"",
        "url = \"HTTPS://example.org/\"",
        "url = \"starorg-codex://open/mining\"",
        "url = \"file:///etc/passwd\"",
        "url = \"https://user@example.org/\"",
        "url = \"https://example.org:8443/\"",
        "url = \"https://127.0.0.1/\"",
        "url = \"https://localhost/\"",
        "url = \"https://*.example.org/\"",
        "url = \"https://example.org/a?b=c\"",
        "url = \"https://example.org/#a\"",
        "url = \"https://example.org/a%2Fb\"",
        "url = \"https://example.org/../a\"",
        "url = \"https://example.org/a b\"",
        "url = 'https://example.org\\@example.com/'",
    ] {
        assert_eq!(refused(&open(bad)).1, Rule::Opens, "{bad}");
    }
    let off = "[opens.a]\nlabel = \"Go\"\nscreen = \"mining\"";
    assert_eq!(refused(off).1, Rule::Opens);
}

#[test]
fn links_and_opens_have_a_ceiling() {
    let above = |key| Err(CeilingError::AboveCeiling(key));
    let link = parse("links = true\n[links.a]\nlabel = \"A\"");
    let open = |t: &str| parse(&format!("opens = true\n[opens.a]\nlabel = \"A\"\n{t}"));
    let web = |url: &str| open(&format!("url = \"{url}\""));
    assert_eq!(
        within_ceiling(&link, &parse("")),
        above("capabilities.links")
    );
    assert_eq!(within_ceiling(&link, &parse("links = true")), Ok(()));
    let screen = open("screen = \"loot\"");
    assert_eq!(
        within_ceiling(&screen, &parse("")),
        above("capabilities.opens")
    );
    // A screen of the app needs no naming, an address does.
    assert_eq!(within_ceiling(&screen, &parse("opens = true")), Ok(()));
    let docs = web("https://docs.example.org/a/");
    assert_eq!(
        within_ceiling(&docs, &parse("opens = true")),
        above("opens")
    );
    for ok in [
        "https://docs.example.org/a/",
        "https://docs.example.org/a/b",
    ] {
        assert_eq!(within_ceiling(&web(ok), &docs), Ok(()), "{ok}");
    }
    for no in [
        "https://docs.example.org/",
        "https://docs.example.org/ab",
        "https://example.org/a/",
    ] {
        assert_eq!(within_ceiling(&web(no), &docs), above("opens"), "{no}");
    }
}

/// A package may ask the ceiling's entry or a longer prefix, and a level up to the ceiling's.
#[test]
fn net_and_log_ceilings() {
    let stub =
        parse("net = [\"api.example.org\", \"hooks.example.com/in/abc/\"]\nlog = \"redacted\"");
    for ok in [
        "net = [\"api.example.org\"]",
        "net = [\"api.example.org/v1/\"]",
        "net = [\"hooks.example.com/in/abc/\", \"hooks.example.com/in/abc/d/\"]",
        "log = \"events\"",
        "log = \"redacted\"",
        "",
    ] {
        assert_eq!(within_ceiling(&parse(ok), &stub), Ok(()), "{ok}");
    }
    for (above, key) in [
        ("net = [\"hooks.example.com\"]", "capabilities.net"),
        ("net = [\"hooks.example.com/in/\"]", "capabilities.net"),
        ("net = [\"hooks.example.com/in/abcd/\"]", "capabilities.net"),
        ("net = [\"hooks.example.com/IN/abc/\"]", "capabilities.net"),
        ("net = [\"api.example.com\"]", "capabilities.net"),
        ("net = [\"a.api.example.org\"]", "capabilities.net"),
        ("log = \"raw\"", "capabilities.log"),
    ] {
        assert_eq!(
            within_ceiling(&parse(above), &stub),
            Err(CeilingError::AboveCeiling(key)),
            "{above}"
        );
    }
    assert_eq!(
        within_ceiling(&parse("log = \"events\""), &parse("")),
        Err(CeilingError::AboveCeiling("capabilities.log"))
    );
}

#[test]
fn a_package_equal_to_or_below_the_stub_is_within() {
    let stub = parse(STUB);
    assert_eq!(within_ceiling(&stub, &stub), Ok(()));
    for caps in [
        "",
        "signals = [\"ship.*\"]\nsecrets = [\"token\"]\nstorage = \"1KiB\"\n",
        "signal_sources = [\"game\"]\nsign_in = true\n",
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
    let narrow = parse("storage = \"1KiB\"\n");
    for (caps, key) in [
        ("sign_in = true", "capabilities.sign_in"),
        ("secrets = [\"token\"]", "capabilities.secrets"),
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
        CeilingError::AboveCeiling("capabilities.secrets").to_string(),
        "capabilities.secrets asks for more than this slot allows"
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
    let other = Manifest::parse(&text("", STUB).replace(ID, "tools.starorg.demo2")).unwrap();
    assert_eq!(within_ceiling(&other, &stub), Err(CeilingError::OtherId));
    let squatter = Manifest::parse(&text("", "").replace(ID, "com.example.demo")).unwrap();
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

/// The keys of plugin-sandbox spec 22.9.2, 22.10, 22.11 and 22.12, and their ceiling.
#[test]
fn data_values_content_and_memory() {
    let m = parse(
        "data = \"200MiB\"\ndata_schema = 3\nvalues = 4\ncontent = [\"overlays\", \"mfds\", \"looks\"]\n\
         memory = \"64MiB\"\n",
    );
    let c = &m.capabilities;
    assert_eq!((c.data, c.data_schema), (Some(200 << 20), 3));
    assert_eq!((c.values, c.memory), (Some(4), Some(64 << 20)));
    use ContentGrant::{Looks, Mfds, Overlays};
    assert_eq!(c.content, [Looks, Mfds, Overlays], "in one order");
    assert!(!c.is_content_only());
    assert_eq!(parse("data = \"10240MiB\"").capabilities.data_schema, 1);
    assert_eq!(parse("").capabilities.data, None);
    for (caps, only) in [
        ("content = [\"looks\"]", true),
        ("", false),
        ("content = [\"looks\"]\nopens = true", true),
        ("opens = true", false),
        ("content = [\"looks\"]\nlinks = true", false),
        ("content = [\"looks\"]\nmemory = \"1MiB\"", false),
        ("content = [\"looks\"]\nstorage = \"1KiB\"", false),
    ] {
        assert_eq!(parse(caps).capabilities.is_content_only(), only, "{caps}");
    }
    for (caps, key, rule) in [
        ("data = \"10241MiB\"", "data", Rule::Data),
        ("data = \"0MiB\"", "data", Rule::Data),
        ("data = 5", "data", Rule::Type),
        ("data_schema = 1", "data_schema", Rule::Data),
        (
            "data = \"1MiB\"\ndata_schema = 0",
            "data_schema",
            Rule::Data,
        ),
        (
            "data = \"1MiB\"\ndata_schema = 2147483648",
            "data_schema",
            Rule::Data,
        ),
        ("values = 0", "values", Rule::Values),
        ("values = 33", "values", Rule::Values),
        ("values = \"4\"", "values", Rule::Type),
        ("content = []", "content", Rule::Content),
        ("content = [\"sounds\"]", "content", Rule::Content),
        ("memory = \"65MiB\"", "memory", Rule::Memory),
    ] {
        assert_eq!(
            refused(caps),
            (format!("capabilities.{key}"), rule),
            "{caps}"
        );
    }
    let stub = parse(
        "data = \"100MiB\"\nvalues = 2\ncontent = [\"looks\", \"mfds\"]\nmemory = \"32MiB\"\n",
    );
    assert_eq!(within_ceiling(&stub, &stub), Ok(()));
    assert_eq!(within_ceiling(&parse(""), &stub), Ok(()));
    for (caps, key) in [
        ("data = \"101MiB\"", "capabilities.data"),
        ("values = 3", "capabilities.values"),
        ("content = [\"panels\"]", "capabilities.content"),
        ("content = [\"overlays\"]", "capabilities.content"),
        ("memory = \"33MiB\"", "capabilities.memory"),
    ] {
        for ceiling in [&stub, &parse("")] {
            assert_eq!(
                within_ceiling(&parse(caps), ceiling),
                Err(CeilingError::AboveCeiling(key)),
                "{caps}"
            );
        }
    }
}

/// `stale_after`, for every kind.
#[test]
fn a_value_says_how_long_it_counts() {
    let of = |line: &str| format!("values = 1\n[values.done]\nkind = \"count\"\n{line}");
    assert_eq!(parse(&of("")).values[0].stale_after, None);
    assert_eq!(
        parse(&of("stale_after = 86400")).values[0].stale_after,
        Some(86400)
    );
    for (line, rule) in [
        ("stale_after = 0", Rule::Values),
        ("stale_after = 86401", Rule::Values),
        ("stale_after = -1", Rule::Values),
        ("stale_after = \"30\"", Rule::Type),
        ("stale_after = 1.5", Rule::Type),
    ] {
        let want = ("values.done.stale_after".to_string(), rule);
        assert_eq!(refused(&of(line)), want, "{line}");
    }
}

/// `[values.<name>]` (plugin-sandbox spec 22.11): the closed list of kinds, their limits, and
/// the count that goes with them.
#[test]
fn values_are_declared_by_kind() {
    let four = "values = 5\n[values.queue]\nkind = \"number\"\nunit = \"s\"\nmin = 0\nmax = 3600.5\n\
                [values.mode]\nkind = \"state\"\nkeys = [\"IDLE\", \"BUSY_2\"]\n\
                [values.note]\nkind = \"text\"\nmax_chars = 32\n\
                [values.ready]\nkind = \"bool\"\n[values.2nd]\nkind = \"count\"\n";
    let m = parse(four);
    let names: Vec<&str> = m.values.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["2nd", "mode", "note", "queue", "ready"]);
    let kind = |name: &str| &m.values.iter().find(|v| v.name == name).unwrap().kind;
    assert_eq!(
        kind("queue"),
        &ValueKind::Number {
            unit: Unit::Seconds,
            min: 0.0,
            max: 3600.5
        }
    );
    assert_eq!(kind("note"), &ValueKind::Text { max_chars: 32 });
    assert_eq!(kind("2nd"), &ValueKind::Count);
    // The app's own manifest says a ceiling: a count and no table.
    assert!(parse("values = 8").values.is_empty());

    let one = |table: &str| format!("values = 1\n[values.a]\n{table}");
    for (table, key, rule) in [
        ("kind = \"pulse\"", "values.a.kind", Rule::Values),
        ("kind = \"alert\"", "values.a.kind", Rule::Values),
        ("kind = \"time\"", "values.a.kind", Rule::Values),
        ("kind = \"ratios\"", "values.a.kind", Rule::Values),
        ("unit = \"s\"", "values.a.kind", Rule::Missing),
        ("kind = \"bool\"\nmin = 1", "values.a.min", Rule::UnknownKey),
        (
            "kind = \"number\"\nunit = \"parsec\"\nmin = 0\nmax = 1",
            "values.a.unit",
            Rule::Values,
        ),
        ("kind = \"number\"\nmin = 0", "values.a.max", Rule::Missing),
        (
            "kind = \"number\"\nmin = 1\nmax = 1",
            "values.a.max",
            Rule::Values,
        ),
        (
            "kind = \"number\"\nmin = 0\nmax = inf",
            "values.a.max",
            Rule::Values,
        ),
        ("kind = \"state\"", "values.a.keys", Rule::Missing),
        ("kind = \"state\"\nkeys = []", "values.a.keys", Rule::Values),
        (
            "kind = \"state\"\nkeys = [\"on\"]",
            "values.a.keys",
            Rule::Values,
        ),
        (
            "kind = \"state\"\nkeys = [\"A\", \"A\"]",
            "values.a.keys",
            Rule::Values,
        ),
        (
            "kind = \"state\"\nkeys = [\"A\",\"B\",\"C\",\"D\",\"E\",\"F\",\"G\",\"H\",\"I\"]",
            "values.a.keys",
            Rule::Values,
        ),
        (
            "kind = \"state\"\nkeys = [\"ABCDEFGHIJKLMNOPQ\"]",
            "values.a.keys",
            Rule::Values,
        ),
        (
            "kind = \"text\"\nmax_chars = 49",
            "values.a.max_chars",
            Rule::Values,
        ),
    ] {
        assert_eq!(refused(&one(table)), (key.to_string(), rule), "{table}");
    }
    for name in ["Up", "a-b", "a.b", "", "abcdefghijklmnopqrstuvwxy"] {
        let caps = format!("values = 1\n[values.\"{name}\"]\nkind = \"bool\"");
        assert_eq!(refused(&caps).1, Rule::Values, "{name:?}");
    }
    // The count and the tables say the same.
    for caps in [
        "values = 2\n[values.a]\nkind = \"bool\"",
        "actions = false\n[values.a]\nkind = \"bool\"",
    ] {
        assert_eq!(
            refused(caps),
            ("values".to_string(), Rule::Values),
            "{caps}"
        );
    }
}

// --- Private plugins (spec 22.15) ------------------------------------------------------------

/// Hosts anybody can have a place on, for these tests.
fn shared_host(host: &str) -> bool {
    host == "shared.example.com"
}

fn private(manifest: &Manifest) -> Result<(), CeilingError> {
    within_private_maximum(manifest, shared_host)
}

/// The most a private plugin may ask for.
const PRIVATE_ALL: &str = "net = [\"api.example.org\", \"shared.example.com/in/abc/\"]\n\
                           log = \"redacted\"\nsign_in = true\nsecrets = [\"token\"]\n\
                           storage = \"1MiB\"\ndata = \"10240MiB\"\nmemory = \"16MiB\"\n\
                           [sign_in]\nhost = \"api.example.org\"\nlogin = \"/auth/login\"\n\
                           token = \"/auth/token\"\ntoken_body = \"form\"\n";

fn with_depends(depends: &str, caps: &str) -> Manifest {
    let text = text("", caps).replace("[capabilities]", &format!("{depends}\n[capabilities]"));
    Manifest::parse(&text).unwrap_or_else(|e| panic!("{depends} {caps}: {e}"))
}

const TELEMETRY: &str = "[depends]\nrequires = [\"tools.starorg.telemetry\"]";

#[test]
fn private_maximum_table() {
    assert_eq!(private(&with_depends(TELEMETRY, PRIVATE_ALL)), Ok(()));
    assert_eq!(private(&parse("")), Ok(()));
    for (caps, key) in [
        ("storage = \"1025KiB\"", "capabilities.storage"),
        ("memory = \"17MiB\"", "capabilities.memory"),
        ("signals = [\"ship.*\"]", "capabilities.signals"),
        ("actions = true", "capabilities.actions"),
        (
            "hid = [{ vendor = 0x046D, usage_page = 0xFF00, feature_reports = [2] }]",
            "capabilities.hid",
        ),
    ] {
        assert_eq!(
            private(&parse(caps)),
            Err(CeilingError::AboveCeiling(key)),
            "{caps}"
        );
    }
    for (caps, key) in [
        ("publish = [\"ship.*\"]", "capabilities.publish"),
        ("frames = [\"raw\"]", "capabilities.frames"),
        ("trusted = [\"game-log\"]", "capabilities.trusted"),
        ("screen = true", "capabilities.screen"),
        (
            "signal_sources = [\"game\", \"replay\"]",
            "capabilities.signal_sources",
        ),
    ] {
        assert_eq!(
            private(&parse(caps)),
            Err(CeilingError::NeverInAPackage(key)),
            "{caps}"
        );
    }
    for (depends, key) in [
        (
            "[depends]\nrequires = [\"tools.starorg.other\"]",
            "depends.requires",
        ),
        (
            "[depends]\noptional = [\"tools.starorg.telemetry\"]",
            "depends.optional",
        ),
        (
            "[depends]\nrequires = [\"tools.starorg.telemetry\"]\nholds = true",
            "depends.holds",
        ),
    ] {
        assert_eq!(
            private(&with_depends(depends, "")),
            Err(CeilingError::AboveCeiling(key)),
            "{depends}"
        );
    }
    let server = Manifest::parse(&text("", "").replace("[\"sink\"]", "[\"server\"]")).unwrap();
    assert_eq!(
        private(&server),
        Err(CeilingError::AboveCeiling("plugin.kind"))
    );
    // `party` gives nothing.
    let first = Manifest::parse(&text("party = \"first\"", "actions = true")).unwrap();
    assert!(private(&first).is_err());
}

/// Every kind of content and the most values any package has; and a few switches of its own.
#[test]
fn private_content_values_and_options() {
    for caps in [
        "content = [\"looks\", \"panels\", \"mfds\", \"overlays\"]",
        "content = [\"overlays\"]",
        "values = 32",
    ] {
        assert_eq!(private(&parse(caps)), Ok(()), "{caps}");
    }
    let option = |key: &str, ty: &str| format!("[settings.{key}]\nlabel = \"Made up\"\n{ty}\n");
    let off = "type = \"bool\"\ndefault = false";
    let many = |n: usize| {
        (0..n)
            .map(|i| option(&format!("o{i}"), off))
            .collect::<String>()
    };
    assert_eq!(private(&parse(&many(8))), Ok(()));
    for settings in [
        many(9),
        option("one", "type = \"bool\"\ndefault = true"),
        option("one", "type = \"string\"\ndefault = \"x\""),
        option("one", "type = \"int\"\ndefault = 1"),
        option("one", "type = \"enum\"\noptions = [\"a\"]\ndefault = \"a\""),
        // Its place's own switches.
        option("sharing", off),
        option("enabled", off),
    ] {
        assert_eq!(
            private(&parse(&settings)),
            Err(CeilingError::AboveCeiling("settings")),
            "{settings}"
        );
    }
}

#[test]
fn raw_is_never_private() {
    for (level, want) in [
        ("events", Ok(())),
        ("redacted", Ok(())),
        ("raw", Err(CeilingError::AboveCeiling("capabilities.log"))),
    ] {
        let m = with_depends(TELEMETRY, &format!("log = \"{level}\""));
        assert_eq!(private(&m), want, "{level}");
    }
}

#[test]
fn net_count_and_shared_host_rules() {
    let net = |entries: &str| private(&parse(&format!("net = [{entries}]")));
    let no = Err(CeilingError::AboveCeiling("capabilities.net"));
    assert_eq!(net("\"a.example.org\", \"b.example.org\""), Ok(()));
    assert_eq!(
        net("\"a.example.org\", \"b.example.org\", \"c.example.org\""),
        no
    );
    assert_eq!(net("\"shared.example.com\""), no);
    assert_eq!(net("\"a.example.org\", \"shared.example.com\""), no);
    assert_eq!(net("\"shared.example.com/in/abc/\""), Ok(()));
    // The manifest itself takes no address, wildcard or name of this computer.
    for bad in [
        "*.example.org",
        "192.0.2.7",
        "localhost",
        "example.org:8443",
    ] {
        assert_eq!(refused(&format!("net = [\"{bad}\"]")).1, Rule::Net, "{bad}");
    }
}

/// `[sign_in]` with `more` after its three required places.
fn signs_in(net: &str, more: &str) -> String {
    format!(
        "net = [{net}]\nsign_in = true\n[sign_in]\nhost = \"api.example.org\"\n\
         login = \"/in/abc/login\"\ntoken = \"/in/abc/token\"\n{more}"
    )
}

#[test]
fn sign_in_table() {
    const NET: &str = "\"api.example.org/in/abc/\", \"other.example.org\"";
    let form = "token_body = \"form\"";
    let m = parse(&signs_in(NET, form));
    let at = m.sign_in.as_ref().unwrap();
    assert_eq!(at.host, "api.example.org");
    assert_eq!(
        (at.login.as_str(), at.token.as_str()),
        ("/in/abc/login", "/in/abc/token")
    );
    assert_eq!(
        (at.callback.as_str(), at.token_body),
        ("/cb", TokenBody::Form)
    );
    assert_eq!(private(&m), Ok(()));
    let longest = format!("/{}", "~".repeat(63));
    for path in ["/", "/api/demo/callback", &longest] {
        let m = parse(&signs_in(
            NET,
            &format!("callback = \"{path}\"\ntoken_body = \"json\""),
        ));
        let at = m.sign_in.unwrap();
        assert_eq!(
            (at.callback.as_str(), at.token_body),
            (path, TokenBody::Json)
        );
    }

    let rule = |key: &str| (key.to_string(), Rule::SignIn);
    for path in [
        "",
        "cb",
        "/a?b",
        "/a#b",
        "/a b",
        "/é",
        "/a\u{7}",
        &format!("/{}", "a".repeat(64)),
    ] {
        let more = format!("callback = {path:?}\n{form}").replace("\\u{7}", "\\u0007");
        assert_eq!(
            refused(&signs_in(NET, &more)),
            rule("sign_in.callback"),
            "{path:?}"
        );
    }
    assert_eq!(
        refused(&signs_in(NET, "token_body = \"xml\"")),
        rule("sign_in.token_body")
    );
    assert_eq!(
        refused(&signs_in(NET, "")),
        ("sign_in.token_body".into(), Rule::Missing)
    );
    assert_eq!(
        refused(&signs_in(NET, &format!("{form}\nport = 80"))).1,
        Rule::UnknownKey
    );
    // Only to a host of `net`, and under what `net` has of it.
    assert_eq!(
        refused(&signs_in("\"other.example.org\"", form)),
        rule("sign_in.host")
    );
    assert_eq!(
        refused(&signs_in("\"api.example.org/in/abcd/\"", form)),
        rule("sign_in.login")
    );
    for path in [
        "in/abc/login",
        "https://other.example.org/",
        "/in/abc/../login",
        "/in/abc//login",
        "/in/abc/login?next=1",
        "/in/abc/%2e%2e/login",
        "/in/abc/..;/login",
        "/in/abc/login#x",
        "/login",
    ] {
        for (key, good) in [
            ("sign_in.login", "/in/abc/login"),
            ("sign_in.token", "/in/abc/token"),
        ] {
            let caps = signs_in(NET, form).replace(good, path);
            assert_eq!(refused(&caps), rule(key), "{path}");
        }
    }
    // Not without the capability.
    let caps = signs_in(NET, form);
    assert_eq!(
        refused(&caps.replace("sign_in = true\n", "")),
        rule("sign_in")
    );
    // A slot's stub may ask without it; a private package has nowhere to go then.
    for caps in ["sign_in = true", "secrets = [\"token\"]"] {
        assert_eq!(private(&parse(caps)), Ok(()));
        assert_eq!(
            names_its_sign_in(&parse(caps)),
            Err(CeilingError::NoSignInHost)
        );
    }
    assert_eq!(names_its_sign_in(&m), Ok(()));
    assert_eq!(names_its_sign_in(&parse("")), Ok(()));
}

/// A sign-in at the server the user enters, with `more` under `[capabilities]`.
fn at_the_users(more: &str) -> String {
    format!(
        "sign_in = true\nuser_server = true\n{more}\n[sign_in]\nlogin = \"/auth/login\"\n\
         token = \"/auth/token\"\ntoken_body = \"json\""
    )
}

/// `user_server` (spec 22.15.13): the package cannot name the server, and says so.
#[test]
fn a_server_the_user_enters() {
    let m = parse(&at_the_users("secrets = [\"token\"]"));
    assert!(m.capabilities.user_server && m.capabilities.net.is_empty());
    assert_eq!(m.sign_in.as_ref().unwrap().host, USER_SERVER_HOST);
    assert_eq!((private(&m), names_its_sign_in(&m)), (Ok(()), Ok(())));

    let rule = |key: &str, rule| (key.to_string(), rule);
    let capability = rule("capabilities.user_server", Rule::UserServer);
    assert_eq!(refused("user_server = true"), capability);
    assert_eq!(refused("user_server = true\nsign_in = false"), capability);
    assert_eq!(
        refused("user_server = \"api.example.org\"\nsign_in = true"),
        rule("capabilities.user_server", Rule::Type)
    );
    // No host beside it, not even its own stand-in, and still one without it.
    for host in ["api.example.org", USER_SERVER_HOST] {
        let caps = at_the_users("net = [\"api.example.org\"]")
            .replace("[sign_in]", &format!("[sign_in]\nhost = \"{host}\""));
        assert_eq!(refused(&caps), rule("sign_in.host", Rule::UserServer));
    }
    let without =
        |on: &str| at_the_users("net = [\"api.example.org\"]").replace("user_server = true", on);
    for on in ["", "user_server = false"] {
        assert_eq!(refused(&without(on)), rule("sign_in.host", Rule::Missing));
    }
    // The paths are held to the same grammar.
    for bad in ["auth", "/a/../b", "/a?b", "//a", "https://api.example.org/"] {
        let caps = at_the_users("").replace("/auth/login", bad);
        assert_eq!(refused(&caps), rule("sign_in.login", Rule::SignIn), "{bad}");
    }
    // Without a table there is no place to sign in at.
    let bare = parse("sign_in = true\nuser_server = true");
    assert_eq!(names_its_sign_in(&bare), Err(CeilingError::NoSignInHost));
}

/// Nobody names the stand-in as a host, with the capability or without.
#[test]
fn the_stand_in_is_no_host() {
    for entry in [
        USER_SERVER_HOST.to_string(),
        format!("{USER_SERVER_HOST}/a/"),
    ] {
        assert_eq!(net_entry(&entry), None);
        let net = format!("net = [\"{entry}\"]");
        for caps in [net.clone(), at_the_users(&net)] {
            assert_eq!(
                refused(&caps),
                ("capabilities.net".to_string(), Rule::Net),
                "{caps}"
            );
        }
    }
    let button = format!(
        "opens = true\n[opens.a]\nlabel = \"Made up\"\nurl = \"https://{USER_SERVER_HOST}/a\""
    );
    assert_eq!(refused(&button).1, Rule::Opens);
}

/// One of the two hosts a private plugin may have, and never for a plugin of the official list.
#[test]
fn a_users_server_counts_as_a_host_and_is_for_private_plugins_alone() {
    let one = parse(&at_the_users("net = [\"api.example.org\"]"));
    assert_eq!(private(&one), Ok(()));
    let two = "net = [\"api.example.org\", \"id.example.org\"]";
    assert_eq!(
        private(&parse(&at_the_users(two))),
        Err(CeilingError::AboveCeiling("capabilities.net"))
    );
    assert_eq!(private(&parse(two)), Ok(()));
    let asks = parse(&at_the_users(""));
    for stub in [&parse(STUB), &asks] {
        assert_eq!(
            within_ceiling(&asks, stub),
            Err(CeilingError::AboveCeiling("capabilities.user_server"))
        );
    }
}
