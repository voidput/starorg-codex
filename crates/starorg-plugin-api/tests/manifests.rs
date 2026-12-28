//! Manifest fixtures (spec task H2): one good manifest per kind, one bad manifest per rule.
//!
//! A bad fixture starts with `# expect: <key> <Rule>`; the parser must refuse it with that
//! rule and name that key. All ids and texts are synthetic.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use starorg_plugin_api::{
    FrameName, Manifest, Party, PluginKind, Rule, SettingType, SettingValue, Trusted, Version,
};
use starorg_signals::{Family, SignalId, Source};

fn dir(which: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(which)
}

fn files(which: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir(which))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn good(name: &str) -> Manifest {
    let text = std::fs::read_to_string(dir("good").join(name)).unwrap();
    Manifest::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn every_good_fixture_parses_and_every_kind_has_one() {
    let mut kinds = BTreeSet::new();
    for (name, text) in files("good") {
        let m = Manifest::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        kinds.extend(m.kinds.iter().copied());
    }
    for kind in [
        PluginKind::Provider,
        PluginKind::Sink,
        PluginKind::Device,
        PluginKind::Server,
    ] {
        assert!(kinds.contains(&kind), "no good fixture of kind {kind:?}");
    }
}

#[test]
fn every_bad_fixture_is_refused_with_its_rule_and_key() {
    let mut seen = BTreeSet::new();
    for (name, text) in files("bad") {
        let first = text.lines().next().unwrap();
        let expect = first
            .strip_prefix("# expect: ")
            .unwrap_or_else(|| panic!("{name}: first line must be `# expect: <key> <Rule>`"));
        let (key, rule) = expect.rsplit_once(' ').unwrap();
        let e = Manifest::parse(&text)
            .err()
            .unwrap_or_else(|| panic!("{name}: parsed, but should be refused"));
        assert_eq!(format!("{:?}", e.rule), rule, "{name}: {e}");
        assert_eq!(e.key, key, "{name}: {e}");
        assert!(!e.why.is_empty(), "{name}");
        if !key.is_empty() {
            assert!(e.to_string().starts_with(key), "{name}: {e}");
        }
        seen.insert(e.rule);
    }
    for rule in Rule::ALL {
        assert!(seen.contains(&rule), "no bad fixture for {rule:?}");
    }
}

#[test]
fn the_sink_fixture_reads_as_written() {
    let m = good("sink.toml");
    assert_eq!(m.id.as_str(), "com.example.lights");
    assert_eq!(m.name, "Example lights");
    assert_eq!(m.version, Version::new(0, 1, 0));
    assert_eq!(m.api, "1");
    assert_eq!(m.kinds, [PluginKind::Sink]);
    assert!(m.experimental);
    assert!(!m.session_only);
    assert_eq!(m.min_app, Some(Version::new(2, 0, 0)));
    assert!(!m.fits_app(Version::new(1, 12, 0)));
    assert!(m.fits_app(Version::new(2, 0, 0)));
    assert_eq!(m.party, Some(Party::Third));
    assert_eq!(
        m.depends
            .requires
            .iter()
            .map(|i| i.as_str())
            .collect::<Vec<_>>(),
        ["com.example.feed"]
    );
    assert_eq!(m.depends.optional.len(), 1);
    assert!(m.depends.holds);
    let caps = &m.capabilities;
    assert!(caps.signal_sources.has(Source::Game));
    assert!(caps.signal_sources.has(Source::Replay));
    assert!(!caps.signal_sources.has(Source::Mock));
    assert_eq!(caps.net, ["api.example.com"]);
    assert_eq!(caps.storage, Some(64 * 1024));
    // Wildcards expand; identity comes in only by its exact id.
    let ids: Vec<&str> = caps.selector().ids().iter().map(|i| i.as_str()).collect();
    assert!(ids.contains(&"control.gear"));
    assert!(ids.contains(&"identity.shard"));
    assert!(
        caps.selector()
            .ids()
            .iter()
            .filter(|i| i.as_str().starts_with("identity."))
            .count()
            == 1
    );
    assert!(caps.publish.is_empty() && caps.frames.is_empty() && caps.trusted.is_empty());
}

#[test]
fn the_other_fixtures_read_as_written() {
    let p = good("provider.toml");
    assert_eq!(
        p.capabilities.publish,
        [Family::Control, Family::Ship, Family::Identity]
    );
    assert_eq!(p.capabilities.trusted, [Trusted::Install, Trusted::AppData]);
    assert!(p.capabilities.signal_sources.has(Source::Game));
    assert!(!p.capabilities.signal_sources.has(Source::Replay));

    let d = good("device.toml");
    assert_eq!(d.capabilities.hid.len(), 1);
    assert_eq!(d.capabilities.hid[0].vendor, 0xffff);
    assert_eq!(d.capabilities.hid[0].usage_page, 0xff00);
    assert_eq!(d.capabilities.hid[0].feature_reports, [2]);
    assert_eq!(d.settings.len(), 1);
    let b = &d.settings[0];
    assert_eq!(
        (b.key.as_str(), b.ty, b.min, b.max),
        ("brightness", SettingType::Int, Some(0), Some(3))
    );
    assert_eq!(b.default, SettingValue::Int(2));
    assert_eq!(b.help.as_deref(), Some("0 is off."));

    let s = good("server.toml");
    assert!(s.session_only);
    assert_eq!(s.capabilities.frames, [FrameName::BridgeV1]);
    assert_eq!(
        s.settings.iter().map(|f| f.ty).collect::<Vec<_>>(),
        [
            SettingType::Bool,
            SettingType::Enum,
            SettingType::Port,
            SettingType::String
        ]
    );
}

#[test]
fn every_trusted_name_and_every_family_parse() {
    for t in Trusted::ALL {
        let text = format!(
            "[plugin]\nid = \"com.example.t\"\nname = \"T\"\ndescription = \"T.\"\n\
             version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
             [capabilities]\ntrusted = [\"{}\"]\n",
            t.as_str()
        );
        assert_eq!(Manifest::parse(&text).unwrap().capabilities.trusted, [t]);
    }
    for f in Family::ALL {
        let text = format!(
            "[plugin]\nid = \"com.example.t\"\nname = \"T\"\ndescription = \"T.\"\n\
             version = \"1.0.0\"\napi = \"1\"\nkind = [\"provider\"]\n\
             [capabilities]\npublish = [\"{}.*\"]\n",
            f.prefix()
        );
        assert_eq!(Manifest::parse(&text).unwrap().capabilities.publish, [f]);
    }
}

#[test]
fn every_exact_identity_id_can_be_named() {
    for id in SignalId::all().filter(|i| i.as_str().starts_with("identity.")) {
        let text = format!(
            "[plugin]\nid = \"com.example.t\"\nname = \"T\"\ndescription = \"T.\"\n\
             version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
             [capabilities]\nsignals = [\"{id}\"]\n"
        );
        let m = Manifest::parse(&text).unwrap();
        assert_eq!(m.capabilities.selector().ids(), [id]);
    }
}

#[test]
fn id_hint_names_a_broken_manifest() {
    let text = std::fs::read_to_string(dir("bad").join("api-two.toml")).unwrap();
    assert_eq!(Manifest::id_hint(&text).as_deref(), Some("com.example.bad"));
    assert_eq!(Manifest::id_hint("[plugin"), None);
}

/// The three built-in manifests as the sibling specs sketch them (v2-telemetry-plugin.md
/// section 2, v2-bridge-and-mcp-plugins.md sections 2.1 and 3.1), with the `description`
/// this spec requires. H11 embeds the real ones; this keeps the shapes in step until then.
#[test]
fn the_sibling_specs_built_in_shapes_parse() {
    let head = |id: &str, kind: &str| {
        format!(
            "[plugin]\nid = \"{id}\"\nname = \"N\"\ndescription = \"D.\"\nversion = \"1.0.0\"\n\
             api = \"1\"\nkind = {kind}\n"
        )
    };
    let telemetry = head("tools.starorg.telemetry", "[\"provider\"]")
        + "[depends]\nrequires = []\n[capabilities]\n\
           publish = [\"control.*\", \"ship.*\", \"alert.*\", \"mission.*\", \"game.*\", \"identity.*\"]\n\
           frames = []\n\
           trusted = [\"install\", \"user-cfg\", \"game-log\", \"game-exe\", \"game-port\", \"app-data\", \"game-data\"]\n";
    let bridge = head("tools.starorg.bridge", "[\"sink\", \"server\"]")
        + "[depends]\nrequires = [\"tools.starorg.telemetry\"]\nholds = true\n[capabilities]\n\
           signals = []\nsignal_sources = [\"game\", \"replay\", \"mock\"]\nnet = []\n\
           frames = [\"bridge-v1\"]\ntrusted = [\"listen-loopback\", \"press\", \"services\"]\n";
    let mcp = head("tools.starorg.mcp", "[\"server\"]")
        + "session_only = true\n[depends]\n[capabilities]\nsignals = []\nnet = []\nframes = []\n\
           trusted = [\"listen-loopback\", \"game-data\", \"app-data\"]\n";
    for text in [telemetry, bridge, mcp.clone()] {
        Manifest::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    }
    assert!(Manifest::parse(&mcp).unwrap().session_only);
}

/// `party` may be left out: the host then treats a built-in as first party.
#[test]
fn party_is_optional() {
    assert_eq!(good("provider.toml").party, None);
}

/// `screen` (threat model T19) parses as a yes/no; every manifest without it, the fixtures
/// included, reads as before with `screen` off.
#[test]
fn screen_parses_and_existing_manifests_leave_it_off() {
    let head = "[plugin]\nid = \"com.example.s\"\nname = \"S\"\ndescription = \"S.\"\n\
                version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n";
    assert!(
        Manifest::parse(&format!("{head}screen = true\n"))
            .unwrap()
            .capabilities
            .screen
    );
    assert!(
        !Manifest::parse(&format!("{head}screen = false\n"))
            .unwrap()
            .capabilities
            .screen
    );
    let e = Manifest::parse(&format!("{head}screen = \"yes\"\n")).unwrap_err();
    assert_eq!(
        (e.key.as_str(), e.rule),
        ("capabilities.screen", Rule::Type)
    );
    for (name, text) in files("good") {
        let m = Manifest::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!m.capabilities.screen, "{name}");
    }
}
