//! H5: registry, seal, graph errors, start order.

use std::sync::Arc;

use starorg_plugin_api::{Plugin, PluginId, Version};
use starorg_signals::Family;

use crate::registry::{PluginOrigin, Registry, SealError};
use crate::testing::{Log, Scripted, manifest};

fn id(s: &str) -> PluginId {
    PluginId::parse(s).unwrap()
}

fn reg(plugins: &[Arc<Scripted>]) -> Registry {
    let mut r = Registry::new();
    for p in plugins {
        r.register_builtin(p.clone() as Arc<dyn Plugin>);
    }
    r
}

fn errors(r: Registry) -> Vec<SealError> {
    match r.seal() {
        Ok(_) => panic!("sealed, but should not"),
        Err(e) => e.0,
    }
}

#[test]
fn a_four_node_graph_starts_providers_first_in_registration_order() {
    let log = Log::default();
    // Registered dependents first: d needs b and c, b needs a, c needs a; e is optional-only.
    let d = Scripted::plain("d", &["b", "c"], false, &log);
    let c = Scripted::plain("c", &["a"], false, &log);
    let b = Scripted::plain("b", &["a"], false, &log);
    let a = Scripted::plain("a", &[], false, &log);
    let sealed = reg(&[d, c, b, a]).seal().unwrap();
    let order: Vec<&str> = sealed.order().iter().map(|i| i.as_str()).collect();
    assert_eq!(
        order,
        [
            "com.example.a",
            "com.example.c",
            "com.example.b",
            "com.example.d"
        ]
    );
}

#[test]
fn optional_edges_never_order_a_start() {
    let log = Log::default();
    let a_text = "[plugin]\nid = \"com.example.a\"\nname = \"a\"\ndescription = \"S.\"\n\
                  version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
                  [depends]\noptional = [\"com.example.b\"]\n";
    let a = Scripted::new(a_text.into(), &log);
    let b = Scripted::plain("b", &[], false, &log);
    let sealed = reg(&[a, b]).seal().unwrap();
    let order: Vec<&str> = sealed.order().iter().map(|i| i.as_str()).collect();
    assert_eq!(order, ["com.example.a", "com.example.b"]);
}

#[test]
fn a_cycle_is_found_over_requires_and_optional_together() {
    let log = Log::default();
    let a = Scripted::plain("a", &["b"], false, &log);
    let b_text = "[plugin]\nid = \"com.example.b\"\nname = \"b\"\ndescription = \"S.\"\n\
                  version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
                  [depends]\noptional = [\"com.example.a\"]\n";
    let b = Scripted::new(b_text.into(), &log);
    assert_eq!(
        errors(reg(&[a, b])),
        [SealError::Cycle(vec![
            id("com.example.a"),
            id("com.example.b"),
            id("com.example.a")
        ])]
    );
}

#[test]
fn an_unknown_dependency_is_named() {
    let log = Log::default();
    let a = Scripted::plain("a", &["ghost"], false, &log);
    assert_eq!(
        errors(reg(&[a])),
        [SealError::UnknownId {
            id: id("com.example.a"),
            dep: id("com.example.ghost")
        }]
    );
}

#[test]
fn a_duplicate_id_is_refused() {
    let log = Log::default();
    let a1 = Scripted::plain("a", &[], false, &log);
    let a2 = Scripted::plain("a", &[], false, &log);
    assert_eq!(
        errors(reg(&[a1, a2])),
        [SealError::DuplicateId(id("com.example.a"))]
    );
}

#[test]
fn two_owners_of_one_family_are_refused() {
    let log = Log::default();
    let caps = |f: &str| format!("[capabilities]\npublish = [\"{f}\"]\n");
    let a = Scripted::new(
        manifest(
            "com.example.a",
            "provider",
            &[],
            false,
            &caps("control.*\", \"ship.*"),
        ),
        &log,
    );
    let b = Scripted::new(
        manifest("com.example.b", "provider", &[], false, &caps("ship.*")),
        &log,
    );
    assert_eq!(
        errors(reg(&[a, b])),
        [SealError::TwoOwners {
            family: Family::Ship,
            a: id("com.example.a"),
            b: id("com.example.b")
        }]
    );
}

#[test]
fn built_in_only_keys_and_ids_are_refused_for_a_loaded_plugin() {
    let log = Log::default();
    let extra = "[capabilities]\npublish = [\"game.*\"]\nframes = [\"raw\"]\n\
         trusted = [\"install\", \"net-user-address\"]\n";
    let loaded = Scripted::new(
        manifest("com.example.loaded", "provider", &[], false, extra),
        &log,
    );
    let squatter = Scripted::plain("x", &[], false, &log);
    let squatter_text = squatter
        .manifest()
        .replace("com.example.x", "tools.starorg.telemetry");
    let squatter = Scripted::new(squatter_text, &log);
    let old_squatter = Scripted::plain("y", &[], false, &log);
    let old_text = old_squatter
        .manifest()
        .replace("com.example.y", "com.voidput.telemetry");
    let old_squatter = Scripted::new(old_text, &log);
    let mut r = Registry::new();
    r.register(loaded.clone(), PluginOrigin::Loaded);
    r.register(squatter, PluginOrigin::Loaded);
    r.register(old_squatter, PluginOrigin::Loaded);
    let e = errors(r);
    let lid = id("com.example.loaded");
    assert_eq!(
        e,
        [
            SealError::BuiltInOnly {
                id: lid.clone(),
                key: "publish"
            },
            SealError::BuiltInOnly {
                id: lid.clone(),
                key: "frames"
            },
            SealError::BuiltInOnly {
                id: lid,
                key: "trusted"
            },
            SealError::BadManifest {
                id: "tools.starorg.telemetry".into(),
                why: "ids starting with tools.starorg. are built-in only".into()
            },
            SealError::BadManifest {
                id: "com.voidput.telemetry".into(),
                why: "ids starting with com.voidput. are built-in only".into()
            },
        ]
    );
    // The same manifest, built in, is fine.
    let mut r = Registry::new();
    r.register_builtin(loaded);
    assert!(r.seal().is_ok());
}

#[test]
fn kind_rules_and_bad_manifests_are_reported_with_every_other_problem() {
    let log = Log::default();
    let device = Scripted::new(
        manifest(
            "com.example.dev",
            "device",
            &[],
            false,
            "[capabilities]\nsignals = [\"control.*\"]\n",
        ),
        &log,
    );
    let holder = Scripted::new(manifest("com.example.holder", "sink", &[], true, ""), &log);
    let broken = Scripted::new("[plugin]\nid = \"com.example.broken\"\n".into(), &log);
    let garbage = Scripted::new("not toml [".into(), &log);
    let lonely = Scripted::plain("lonely", &["ghost"], false, &log);
    let e = errors(reg(&[device, holder, broken, garbage, lonely]));
    assert_eq!(e.len(), 5, "{e:?}");
    assert!(
        matches!(&e[0], SealError::KindRule { id, why } if id == "com.example.dev" && why.starts_with("capabilities.signals"))
    );
    assert!(
        matches!(&e[1], SealError::KindRule { id, why } if id == "com.example.holder" && why.starts_with("depends.holds"))
    );
    assert!(
        matches!(&e[2], SealError::BadManifest { id, why } if id == "com.example.broken" && why.starts_with("plugin.name"))
    );
    assert!(matches!(&e[3], SealError::BadManifest { id, .. } if id == "#3"));
    assert!(matches!(&e[4], SealError::UnknownId { .. }));
    let text = crate::registry::SealErrors(e).to_string();
    assert_eq!(text.lines().count(), 5);
}

#[test]
fn min_app_is_checked_when_the_app_version_is_known() {
    let log = Log::default();
    let text = Scripted::plain("a", &[], false, &log).manifest().replace(
        "kind = [\"provider\"]",
        "kind = [\"provider\"]\nmin_app = \"2.0.0\"",
    );
    let a = Scripted::new(text, &log);
    let mut r = Registry::for_app(Version::new(1, 12, 0));
    r.register_builtin(a.clone());
    assert!(matches!(
        &errors(r)[..],
        [SealError::BadManifest { why, .. }] if why.contains("needs a newer app")
    ));
    let mut r = Registry::for_app(Version::new(2, 0, 0));
    r.register_builtin(a);
    assert!(r.seal().is_ok());
}

#[test]
fn an_empty_registry_seals() {
    let sealed = Registry::new().seal().unwrap();
    assert!(sealed.order().is_empty());
}

/// A built-in is what its manifest says (first party when silent); a loaded plugin is third
/// party even when its manifest claims to be first.
#[test]
fn party_follows_the_origin() {
    use starorg_plugin_api::Party;
    let b = PluginOrigin::BuiltIn;
    assert_eq!(b.party(None), Party::First);
    assert_eq!(b.party(Some(Party::First)), Party::First);
    assert_eq!(b.party(Some(Party::Third)), Party::Third);
    let l = PluginOrigin::Loaded;
    assert_eq!(l.party(None), Party::Third);
    assert_eq!(l.party(Some(Party::First)), Party::Third);
}

/// `screen` (threat model T19): a third-party plugin never gets it, loaded or built in; a
/// first-party built-in is told it is not in this version. Nothing seals with it.
#[test]
fn screen_is_refused_for_a_third_party_and_not_available_to_a_first_party() {
    let log = Log::default();
    let with_screen = |short: &str, party: &str| {
        let text = Scripted::plain(short, &[], false, &log).manifest().replace(
            "kind = [\"provider\"]",
            &format!("kind = [\"provider\"]\nparty = \"{party}\""),
        ) + "[capabilities]\nscreen = true\n";
        Scripted::new(text, &log)
    };
    let loaded = with_screen("loaded", "first");
    let third = with_screen("third", "third");
    let first = with_screen("first", "first");
    let mut r = Registry::new();
    r.register(loaded, PluginOrigin::Loaded);
    r.register_builtin(third);
    r.register_builtin(first.clone());
    let e = errors(r);
    assert_eq!(
        e,
        [
            SealError::NeverThirdParty {
                id: id("com.example.loaded"),
                key: "screen"
            },
            SealError::NeverThirdParty {
                id: id("com.example.third"),
                key: "screen"
            },
            SealError::NotInThisVersion {
                id: id("com.example.first"),
                key: "screen"
            },
        ]
    );
    assert_eq!(
        e[0].to_string(),
        "com.example.loaded: capabilities.screen is never given to a third-party plugin"
    );
    assert_eq!(
        e[2].to_string(),
        "com.example.first: capabilities.screen is not available in this version"
    );
    // `screen = false` is the same as leaving it out.
    let text = first.manifest().replace("screen = true", "screen = false");
    let mut r = Registry::new();
    r.register_builtin(Scripted::new(text, &log));
    assert!(r.seal().is_ok());
}

/// The sandbox keys (plugin-sandbox spec section 5, rule 1, task S8), after the pattern of
/// `screen`: one case per key and origin. A first-party built-in seals with every key; a
/// loaded plugin is refused for each, whatever party its manifest claims; a built-in whose
/// manifest says `party = "third"` is refused too.
#[test]
fn sandbox_keys_are_for_first_party_built_ins_only() {
    let log = Log::default();
    let keys: [(&str, &str); 7] = [
        ("signal_sources", "signal_sources = [\"game\", \"replay\"]"),
        (
            "shared",
            "shared = [\"frame\", \"signals\", \"session\", \"help\"]",
        ),
        ("user_origin", "user_origin = [\"ws\", \"auth\"]"),
        ("sign_in", "sign_in = true"),
        ("secrets", "secrets = [\"token\", \"door\"]"),
        ("team", "team = true"),
        ("log", "log = \"events\""),
    ];
    let with = |short: &str, party: Option<&str>, line: &str| {
        let mut text = Scripted::plain(short, &[], false, &log)
            .manifest()
            .to_string();
        if let Some(party) = party {
            text = text.replace(
                "kind = [\"provider\"]",
                &format!("kind = [\"provider\"]\nparty = \"{party}\""),
            );
        }
        Scripted::new(text + "[capabilities]\n" + line + "\n", &log)
    };
    for (n, (key, line)) in keys.iter().enumerate() {
        // Built in, first party (stated or silent): sealed.
        for party in [None, Some("first")] {
            let mut r = Registry::new();
            r.register_builtin(with(&format!("b{n}"), party, line));
            assert!(r.seal().is_ok(), "{key} built in, {party:?}");
        }
        // Loaded, whatever it claims; built in but third party: refused by name.
        for (origin, party) in [
            (PluginOrigin::Loaded, None),
            (PluginOrigin::Loaded, Some("first")),
            (PluginOrigin::Loaded, Some("third")),
            (PluginOrigin::BuiltIn, Some("third")),
        ] {
            let short = format!("p{n}");
            let mut r = Registry::new();
            r.register(with(&short, party, line), origin);
            let e = errors(r);
            assert_eq!(
                e,
                [SealError::FirstPartyOnly {
                    id: id(&format!("com.example.{short}")),
                    key,
                }],
                "{key} {origin:?} {party:?}"
            );
        }
    }
    // All seven at once on a loaded plugin: one error each, in manifest order.
    let all: Vec<&str> = keys.iter().map(|(_, l)| *l).collect();
    let mut r = Registry::new();
    r.register(
        with("all", Some("first"), &all.join("\n")),
        PluginOrigin::Loaded,
    );
    let e = errors(r);
    let want: Vec<SealError> = keys
        .iter()
        .map(|(key, _)| SealError::FirstPartyOnly {
            id: id("com.example.all"),
            key,
        })
        .collect();
    assert_eq!(e, want);
    assert_eq!(
        e[1].to_string(),
        "com.example.all: capabilities.shared is for StarOrg's own built-in plugins only"
    );
}

/// What a loaded plugin may still say: `signal_sources = ["game"]` is the default written out,
/// and `false` is the same as leaving `sign_in` and `team` out (as `screen = false`).
#[test]
fn sandbox_keys_at_their_default_are_not_a_grant() {
    let log = Log::default();
    let text = Scripted::plain("quiet", &[], false, &log)
        .manifest()
        .to_string()
        + "[capabilities]\nsignal_sources = [\"game\"]\nsign_in = false\nteam = false\n";
    let mut r = Registry::new();
    r.register(Scripted::new(text, &log), PluginOrigin::Loaded);
    assert!(r.seal().is_ok());
}

fn private_slot(id: &str, caps: &str) -> Result<Vec<PluginOrigin>, Vec<SealError>> {
    let log = Log::default();
    let telemetry = Scripted::new(
        manifest("tools.starorg.telemetry", "provider", &[], false, ""),
        &log,
    );
    let text = format!(
        "[plugin]\nid = \"{id}\"\nname = \"Private plugin 1\"\ndescription = \"S.\"\n\
         version = \"0.0.0\"\napi = \"1\"\nkind = [\"sink\"]\nparty = \"first\"\n\
         [depends]\nrequires = [\"tools.starorg.telemetry\"]\n[capabilities]\n{caps}\n"
    );
    let mut r = reg(&[telemetry]);
    r.register_private(Scripted::new(text, &log) as Arc<dyn Plugin>);
    match r.seal() {
        Ok(s) => Ok(s.nodes.iter().map(|n| n.origin()).collect()),
        Err(e) => Err(e.0),
    }
}

/// Spec 22.15: the row is the app's, what runs in it is not, so the window groups it with what
/// StarOrg does not run, whatever the stub says; and the stub holds no more than a private
/// plugin may have.
#[test]
fn a_private_slot_reads_as_third_party() {
    use starorg_plugin_api::Party;
    let most = "log = \"redacted\"\nsign_in = true\nsecrets = [\"token\"]\nstorage = \"1MiB\"\n\
                data = \"10240MiB\"";
    assert_eq!(
        private_slot("tools.starorg.private1", most).unwrap(),
        [PluginOrigin::BuiltIn, PluginOrigin::PrivateSlot]
    );
    for stated in [None, Some(Party::First), Some(Party::Third)] {
        assert_eq!(PluginOrigin::PrivateSlot.party(stated), Party::Third);
    }
    assert_eq!(PluginOrigin::PrivateSlot.tier(), "Private");
    for (id, caps) in [
        ("tools.starorg.private1", "log = \"raw\""),
        ("tools.starorg.private1", "team = true"),
        ("tools.starorg.private1", "user_origin = [\"ws\"]"),
        ("tools.starorg.other", "storage = \"1MiB\""),
        ("com.example.other", "storage = \"1MiB\""),
    ] {
        let got = private_slot(id, caps).unwrap_err();
        assert!(
            matches!(&got[..], [SealError::PrivateSlot { .. }]),
            "{id} {caps}: {got:?}"
        );
    }
}
