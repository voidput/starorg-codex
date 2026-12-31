//! The real package of the Telemetry relay plugin, from its own repository, in the real slot and
//! engine, with a relay on 127.0.0.1 (docs/plans/specs/plugin-sandbox.md, task S13). Ignored: the
//! two repositories are built apart. Every value is made up.
//!
//! ```sh
//! (cd starorg-codex-relay && cargo xtask pack)
//! STARORG_RELAY_PLUGIN=/path/to/tools.starorg.relay-2.0.0.scplugin \
//!     cargo test -p starorg-codex-app --no-default-features --features lan,overlay,relay-plugin \
//!     --lib real:: -- --ignored --nocapture
//! ```

use std::sync::PoisonError;

use serde_json::{Value, json};
use starorg_relay::{Status, TeamLink};

use super::super::super::super::relay::tests::{
    Relay, Say, another_token, browser_comes_back, sharing,
};
use super::*;
use crate::contract::relay::RelayAnswer;
use crate::relay::fake::TOKEN;
use crate::telemetry::RelayFeed;

const ROOM_ID: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "made-up-room-pass";

/// The package as it was packed.
fn packed() -> Vec<u8> {
    let path = std::env::var_os("STARORG_RELAY_PLUGIN").expect("STARORG_RELAY_PLUGIN");
    std::fs::read(path).unwrap()
}

/// The package as this app takes it. It asks for the app release that brings its slot, so before
/// that release its `min_app` line, and nothing else, is written anew.
fn for_this_app(bytes: Vec<u8>) -> (String, Vec<u8>) {
    let package = Package::unsigned(&bytes, key_id()).unwrap();
    let version = package.version().to_string();
    let files: Vec<(String, Vec<u8>)> = package.files().map(|(n, b)| (n, b.to_vec())).collect();
    let text = |name: &str| {
        let (_, b) = files.iter().find(|(n, _)| n == name).unwrap();
        String::from_utf8(b.clone()).unwrap()
    };
    let manifest = text("plugin.toml");
    let min = manifest.lines().find(|l| l.starts_with("min_app = "));
    let min = min.unwrap().to_string();
    let app = env!("CARGO_PKG_VERSION");
    let numbers = |v: &str| -> Vec<u32> { v.split('.').map(|n| n.parse().unwrap()).collect() };
    let asked = min.split('"').nth(1).unwrap();
    if numbers(asked) <= numbers(app) {
        return (version, bytes);
    }
    println!("the package needs app {asked}, this is {app}: min_app is changed for this test");
    let manifest = manifest.replace(&min, &format!("min_app = \"{app}\""));
    let members: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| match n.as_str() {
            "plugin.toml" => ("plugin.toml", manifest.as_bytes()),
            n => (n, b.as_slice()),
        })
        .collect();
    (version, zip_of(&members))
}

struct Real {
    app: RelayApp,
    server: Relay,
    browser: Arc<Mutex<Vec<String>>>,
    settings: RelaySettings,
}

impl Real {
    /// Installed and switched on, with the relay's address confirmed. Nothing is shared.
    fn new() -> Real {
        let browser = Arc::new(Mutex::new(Vec::new()));
        let opened = browser.clone();
        let app = relay_app_with(
            RELAY_SLOTS,
            Arc::new(move |url| {
                opened
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(url.to_string());
                Ok(())
            }),
        );
        let (version, package) = for_this_app(packed());
        app.list(&[(&version, &package)], &[]);
        app.install(&package);
        app.switch(true);
        app.open();
        let server = Relay::new();
        let settings = RelaySettings {
            enabled: false,
            member_name: Some("Test Pilot".into()),
            ..sharing(&server.address())
        };
        let r = Real {
            app,
            server,
            browser,
            settings,
        };
        r.host().note_telemetry_on(true);
        r.host().feed(RelayFeed::Link(true));
        r.save(|_| {}, Some(PASSWORD));
        r.host().confirm_address(false, true).unwrap();
        r
    }

    fn host(&self) -> &RelayHost {
        &self.app.relay
    }

    fn save(&self, change: impl FnOnce(&mut RelaySettings), password: Option<&str>) {
        let mut settings = self.settings.clone();
        change(&mut settings);
        let password = password.map(str::to_string);
        self.host()
            .set_settings(RelaySettingsRequest { settings, password })
            .unwrap();
        self.host().join_starts();
    }

    /// The whole browser sign-in; the relay gives `token`.
    fn sign_in(&self, token: &str) {
        self.server.answer(200, &grant(token));
        std::thread::scope(|s| {
            let signed = s.spawn(|| self.host().sign_in());
            browser_comes_back(&self.browser, "made-up-code");
            assert!(signed.join().unwrap().unwrap().sign_in.signed_in);
        });
    }

    /// The messages of connection `no`, the hello first.
    fn got(&self, no: usize) -> Vec<Value> {
        let texts = self.server.texts_of(no);
        texts
            .iter()
            .map(|t| serde_json::from_str(t).unwrap())
            .collect()
    }

    /// Waits for the hello of connection `no` and gives it.
    fn hello(&self, no: usize) -> Value {
        until("the hello", || !self.server.texts_of(no).is_empty());
        self.got(no).remove(0)
    }

    fn welcome(&self) {
        let caps = ["room_id", "recv", "help"];
        self.server.say(Say::Text(
            json!({"op": "welcome", "v": 2, "caps": caps, "room": "alpha", "room_id": ROOM_ID,
                "role": "pub", "id": "7", "name": "Test Pilot", "exp": 4_102_444_800u64,
                "limits": {"msg": 65536, "rate": 60, "kinds": 16}})
            .to_string(),
        ));
        until("connected", || {
            matches!(self.status(), Status::Connected { .. })
        });
    }

    fn status(&self) -> Status {
        self.host().settled_status().publisher
    }

    fn frame(&self, health: f64) {
        let f = json!({"vehicle": {"state": {"class_name": "RSI_Perseus", "health": health}},
            "player": {"handle": "Canary_Handle"}});
        self.host().feed(RelayFeed::Frame(Arc::new(f)));
    }

    fn team(&self) -> starorg_relay::Team {
        self.host().team().team
    }

    fn says(&self, v: &Value) {
        self.server.say(Say::Text(v.to_string()));
    }

    /// It never failed, and nothing it asked for was refused as a rule of the interface.
    fn is_well(&self) {
        assert_eq!(self.app.row().state, PluginStateInfo::Running);
        let counts = self.app.control().counts();
        assert_eq!(
            (counts.dropped_answers, counts.overruns, counts.bad_events),
            (0, 0, 0),
            "{counts:?}"
        );
        assert_eq!((counts.no_room, counts.dropped_events), (0, 0));
        let refused: Vec<_> = counts.denied.keys().collect();
        println!("denied: {:?}", counts.denied);
        // A close that holds is told once more to the fresh instance that asks.
        assert!(
            refused.iter().all(|d| **d == ("relay", "final_close")),
            "{refused:?}"
        );
        let log: String = (self.host().take_log().into_iter())
            .map(|(_, l)| l + "\n")
            .collect();
        for planted in [TOKEN, PASSWORD, "Test Pilot", "Perseus", "Mara", "alpha"] {
            assert!(!log.contains(planted), "{planted}");
        }
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        self.app.app.rt.shutdown();
    }
}

impl RelayApp {
    fn control(&self) -> Control {
        let slots = self.app.store.plugins();
        slots[0].control().unwrap()
    }
}

fn grant(token: &str) -> String {
    json!({"token": token, "exp": 4_102_444_800u64}).to_string()
}

/// A client token of the test account that ends in `left` seconds.
fn ends_in(left: u64) -> String {
    use base64::Engine as _;
    let part = |v: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
    let head = TOKEN.split('.').next().unwrap();
    let claims = json!({"sub": "100000000000000001", "name": "Test Pilot", "iat": 1,
        "exp": now() + left, "auth": 1, "typ": "client"});
    format!("{head}.{}.bWFkZS11cA", part(claims))
}

fn person(name: &str) -> Value {
    json!({"name": name})
}

/// Sign-in, hello and welcome, frames while sharing, the group filter, Stop sharing.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn from_the_sign_in_to_stop_sharing() {
    let r = Real::new();
    r.frame(0.9);
    assert_eq!(r.server.conns(), 0, "nothing before a sign-in and Start");
    r.sign_in(TOKEN);
    let asked = r.server.requests();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("POST /auth/exchange "));
    std::thread::sleep(ms(400));
    assert_eq!(r.server.conns(), 0, "nothing before Start sharing");

    r.save(|s| s.enabled = true, None);
    let hello = r.hello(1);
    assert_eq!(
        hello,
        json!({"op": "hello", "v": 2, "role": "pub", "room": "alpha", "pass": PASSWORD,
            "name": "Test Pilot", "token": TOKEN})
    );
    r.welcome();
    let Status::Connected { room, member, .. } = r.status() else {
        panic!()
    };
    assert_eq!(
        (room.as_str(), member.as_deref()),
        ("alpha", Some("Test Pilot"))
    );

    r.frame(0.75);
    let healths = |r: &Real| -> Vec<Value> {
        let got = r.got(1);
        let frames = got.iter().filter(|m| m["kind"] == "frame");
        frames
            .map(|m| m["data"]["vehicle"]["state"]["health"].clone())
            .collect()
    };
    until("a frame", || healths(&r).last() == Some(&json!(0.75)));
    r.frame(0.5);
    until("the next", || healths(&r).last() == Some(&json!(0.5)));
    let all = r.server.texts().join(" ");
    assert!(all.contains("RSI_Perseus"));
    assert!(!all.contains("Canary"), "only the chosen groups");

    // Stop sharing: the socket goes, and what comes later stays here.
    let before = r.server.texts().len();
    r.save(|s| s.enabled = false, None);
    until("the socket is gone", || r.server.open() == 0);
    r.frame(0.25);
    std::thread::sleep(ms(1500));
    let after = r.server.texts();
    assert!(!after[before..].join(" ").contains("0.25"));
    assert_eq!((r.server.conns(), r.status()), (1, Status::Off));
    assert!(r.host().settled_status().sign_in.signed_in);
    r.is_well();
}

/// 64 members with every topic and 1024 squad entries in a `snap` of nearly 4 MiB, twice.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn a_team_with_full_squads() {
    let r = Real::new();
    r.sign_in(TOKEN);
    r.save(|s| (s.enabled, s.team) = (true, true), None);
    r.hello(1);
    r.welcome();
    let snap = full_room(now() * 1000);
    let size = snap.to_string().len();
    assert!((3_900_000..4 << 20).contains(&size), "{size}");
    let began = Instant::now();
    r.says(&snap);
    let control = r.app.control();
    let starts = control.counts().starts;
    until("the team, or another instance", || {
        r.team().count == 64 || control.counts().starts > starts
    });
    let counts = control.counts();
    assert_eq!(counts.starts, starts, "stopped over it: {counts:?}");
    println!("a snap of {size} bytes to the team: {:?}", began.elapsed());
    let t = r.team();
    assert_eq!(
        (t.link, t.members.len(), t.squads.len()),
        (TeamLink::Live, 12, 16)
    );
    assert!(t.members.iter().any(|m| m.squad.is_some()));
    r.is_well();
    // Again soon, inside the same 10 s of run time.
    std::thread::sleep(ms(500));
    r.says(&full_room(now() * 1000));
    std::thread::sleep(ms(3000));
    assert_eq!(r.team().count, 64);

    // Someone leaves: a row for a while, and out of the count at once.
    r.says(
        &json!({"op": "snap", "now": now() * 1000, "room": {"owner": "9"},
        "members": {"Test Pilot": {}, "Mara": {}}}),
    );
    until("a small room", || r.team().count == 2);
    r.says(&json!({"op": "bye", "member": "Mara"}));
    until("one left", || r.team().count == 1);
    assert_eq!(r.team().members.len(), 2);

    // Stop sharing with See my team on: a view, which sends its hello and nothing else.
    r.save(|s| (s.enabled, s.team) = (false, true), None);
    let hello = r.hello(2);
    assert_eq!(hello["role"], "view");
    assert_eq!(r.team().count, 0, "the old picture went with the instance");
    r.welcome();
    r.says(
        &json!({"op": "snap", "now": now() * 1000, "room": {"owner": "9"},
        "members": {"Mara": {}, "Bo": {}}}),
    );
    until("the team again", || r.team().count == 2);
    r.frame(0.5);
    std::thread::sleep(ms(1500));
    assert_eq!(r.server.texts_of(2).len(), 1);
    r.save(|s| (s.enabled, s.team) = (false, false), None);
    until("gone", || r.server.open() == 0);
    assert_eq!(r.team().count, 0);
    r.is_well();
}

/// The stop tests of the built-in relay (docs/plans/specs/relay-party-fleet.md, sections 4.3 and
/// 14) with the real plugin: the picture is empty when the change returns, the socket goes, and
/// nothing more is said on it.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn every_stop_empties_the_team() {
    type Stop = fn(&Real);
    let both = |r: &Real, change: fn(&mut RelaySettings), password: Option<&str>| {
        r.save(
            |s| {
                (s.enabled, s.team) = (true, true);
                change(s);
            },
            password,
        );
    };
    let stops: [(&str, Stop, usize); 10] = [
        ("both off", |r| r.save(|_| {}, None), 1),
        (
            "sign out",
            |r| {
                r.host().sign_out().unwrap();
            },
            1,
        ),
        ("the plugin off", |r| r.app.switch(false), 1),
        (
            "Live telemetry off",
            |r| {
                r.host().set_telemetry_on(false);
            },
            1,
        ),
        ("the stream ends", |r| r.host().feed(RelayFeed::Ended), 1),
        ("the app ends", |r| r.host().shutdown(), 1),
        (
            "another address",
            |r| {
                r.save(
                    |s| {
                        (s.enabled, s.team) = (true, true);
                        s.address = "wss://relay.example.org".into();
                    },
                    None,
                );
            },
            1,
        ),
        // These go on with a new connection.
        (
            "a group off",
            |r| {
                r.save(
                    |s| {
                        (s.enabled, s.team) = (true, true);
                        s.groups = Selection::none().with(Group::Ship);
                    },
                    None,
                );
            },
            2,
        ),
        (
            "another name",
            |r| {
                r.save(
                    |s| {
                        (s.enabled, s.team) = (true, true);
                        s.member_name = Some("Other Name".into());
                    },
                    None,
                );
            },
            2,
        ),
        (
            "another password",
            |r| {
                r.save(
                    |s| (s.enabled, s.team) = (true, true),
                    Some("another-made-up-pass"),
                );
            },
            2,
        ),
    ];
    for (what, stop, conns) in stops {
        let r = Real::new();
        r.sign_in(TOKEN);
        both(&r, |_| {}, None);
        r.hello(1);
        r.welcome();
        r.says(
            &json!({"op": "snap", "now": now() * 1000, "room": {"owner": "9"},
            "members": {"Mara": {}, "Bo": {}}}),
        );
        until("the team", || r.team().count == 2);
        stop(&r);
        assert_eq!(r.team().count, 0, "{what}");
        assert!(r.team().members.is_empty(), "{what}");
        let said = r.server.texts_of(1).len();
        r.frame(0.33);
        if conns == 2 {
            r.hello(2);
            assert_eq!(r.team().count, 0, "{what}: before the welcome");
        } else {
            until(what, || r.server.open() == 0);
            std::thread::sleep(ms(1300));
        }
        assert_eq!(r.server.conns(), conns, "{what}");
        assert_eq!(r.server.texts_of(1).len(), said, "{what}");
    }
}

/// What a relay stuffs into a `snap` beyond the team's own fields is nowhere in the team, a value
/// that is not shared is not 0, and a call for help goes by the user's press with its four fields.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn a_stuffed_snap_and_a_call() {
    let r = Real::new();
    r.sign_in(TOKEN);
    r.save(|s| (s.enabled, s.team) = (true, true), None);
    r.hello(1);
    r.welcome();
    let t = now() * 1000;
    let planted = json!({"PLANTED": "PLANTED", "list": ["PLANTED"]});
    r.says(&json!({"op": "snap", "now": t, "PLANTED": planted,
        "room": {"owner": "9", "note": "PLANTED"}, "people": planted, "waiting": ["PLANTED"],
        "topics": {"contacts": [{"id": "PLANTED", "data": planted}], "PLANTED": [planted]},
        "members": {
            "Mara": {"PLANTED": planted, "contacts": {"ts": t, "data": planted},
                "frame": {"ts": t, "data": {"shared": ["pilot"], "player": {"handle": "PLANTED"},
                    "actor": {"vitals": {"health": {"current": 50, "max": 100}}},
                    "contacts": planted}}},
            "Bo": {"frame": {"ts": t, "data": {"shared": ["ship"], "missions": planted,
                "vehicle": {"state": {"class_name": "RSI_Perseus", "health": 0.0}}}}}}}));
    until("the team", || r.team().count == 2);
    let team = r.team();
    let of = |name: &str| team.members.iter().find(|m| m.name == name).unwrap();
    assert_eq!((of("Mara").hull, of("Bo").hull), (None, Some(0.0)));
    assert!(!serde_json::to_string(&team).unwrap().contains("PLANTED"));

    let calls = || -> Vec<Value> {
        let got = r.got(1);
        got.into_iter().filter(|m| m["kind"] == "help").collect()
    };
    r.frame(0.7);
    std::thread::sleep(ms(1300));
    assert!(calls().is_empty(), "nobody pressed");
    r.host().need_help(true).unwrap();
    until("the call", || !calls().is_empty());
    let fields = calls()[0]["data"].as_object().unwrap().clone();
    let known = ["v", "ttl_s", "place", "system"];
    assert!(
        fields.keys().all(|k| known.contains(&k.as_str())),
        "{fields:?}"
    );
    r.is_well();

    // Seeing the team alone: no call, and no word after the hello.
    r.save(|s| (s.enabled, s.team) = (false, true), None);
    r.hello(2);
    r.welcome();
    assert!(r.host().need_help(true).is_err());
    r.frame(0.2);
    std::thread::sleep(ms(1300));
    assert_eq!(r.server.texts_of(2).len(), 1);
}

/// The file a user picks, signed: `STARORG_RELAY_BUNDLE`, the zip with the package and its
/// signature, and `STARORG_RELAY_KEY`, the key line it is signed with. For a trial with a key
/// made for it, and for the release's own bundle.
#[test]
#[ignore = "needs STARORG_RELAY_BUNDLE and STARORG_RELAY_KEY"]
fn a_signed_bundle_through_the_dialog() {
    let bundle = std::env::var_os("STARORG_RELAY_BUNDLE").expect("STARORG_RELAY_BUNDLE");
    let key = std::env::var("STARORG_RELAY_KEY").expect("STARORG_RELAY_KEY");
    let with = |key: String| -> &'static [SlotDef] {
        let keys: &'static [&'static str] = Box::leak(Box::new([&*Box::leak(key.into())]));
        Box::leak(Box::new([SlotDef {
            keys,
            ..SANDBOX_SLOTS[0]
        }]))
    };
    let pick = |a: &RelayApp| a.app.desk.0.lock().unwrap().pick = Some(bundle.clone().into());

    // Another key's slot does not take it.
    let a = relay_app();
    pick(&a);
    assert!(a.app.plugin_review_file().is_err());
    a.app.rt.shutdown();

    let a = relay_app_with(with(key.trim().into()), Arc::new(|_| Ok(())));
    let bytes = std::fs::read(&bundle).unwrap();
    let package = starorg_plugin_host::bundle::read_bundle(&bytes)
        .unwrap()
        .package;
    let version = Package::unsigned(&package, key_id()).unwrap().version();
    a.list(&[(&version.to_string(), &package)], &[]);
    pick(&a);
    let review = a.app.plugin_review_file().unwrap().unwrap();
    a.app.answer(&[true]);
    a.app
        .plugin_install(PluginInstallRequest {
            ticket: review.ticket,
            log: None,
        })
        .unwrap();
    assert!(!a.row().enabled && !a.relay.on());
    a.switch(true);
    a.open();
    until("it runs", || a.control().counts().starts == 1);
    assert_eq!(a.row().state, PluginStateInfo::Running);
    a.app.rt.shutdown();
}

/// The leave clock after the game closed, and "Reconnect?" by its answer only.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn leaving_after_the_game() {
    let r = Real::new();
    r.sign_in(TOKEN);
    r.save(|s| (s.enabled, s.team) = (true, true), None);
    r.hello(1);
    r.welcome();
    r.host().feed(RelayFeed::Link(false));
    assert!(r.host().leave_tick(r.host().now()));
    r.host().advance(Duration::from_secs(11 * 60));
    assert!(!r.host().leave_tick(r.host().now()));
    until("the socket is gone", || r.server.open() == 0);
    assert!(r.host().settled_status().sign_in.signed_in);
    r.host().feed(RelayFeed::Link(true));
    until("asked", || r.host().settled_status().ask.is_some());
    std::thread::sleep(ms(400));
    assert_eq!(r.server.conns(), 1);
    r.host().answer(RelayAnswer::Reconnect).unwrap();
    let hello = r.hello(2);
    assert_eq!(hello["room_id"], ROOM_ID, "the room it was in");
    r.welcome();
    r.is_well();
}

/// 4409: the host's words, no other try, and the user's own action starts anew.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn another_room_of_the_name() {
    let r = Real::new();
    r.sign_in(TOKEN);
    r.save(|s| s.enabled = true, None);
    r.hello(1);
    r.server.say(Say::Close(4409, "PLANTED"));
    let refused = |r: &Real| match r.status() {
        Status::Refused { reason } => Some(reason),
        _ => None,
    };
    until("refused", || refused(&r).is_some());
    assert_eq!(
        refused(&r).unwrap(),
        starorg_relay::rooms::OTHER_ROOM_REASON
    );
    std::thread::sleep(ms(3500));
    assert_eq!(r.server.conns(), 1);
    assert!(r.server.requests().len() <= 2, "no renewal for it");
    r.is_well();
}

/// A token about to end is renewed before the hello, and 4401 is answered with one renewal.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn renewals() {
    let r = Real::new();
    let (short, second, third) = (ends_in(120), ends_in(86_400), another_token());
    r.sign_in(&short);
    r.server.answer(200, &grant(&second));
    r.save(|s| s.enabled = true, None);
    until("the renewed one", || {
        (1..=r.server.conns()).any(|n| r.got(n).first().is_some_and(|h| h["token"] == second))
    });
    let refreshes = |r: &Real| -> Vec<String> {
        let all = r.server.requests();
        let of = all
            .into_iter()
            .filter(|q| q.starts_with("POST /auth/refresh "));
        of.collect()
    };
    assert_eq!(refreshes(&r).len(), 1);
    assert!(refreshes(&r)[0].contains(&format!("Bearer {short}")));
    r.welcome();

    let conns = r.server.conns();
    r.server.answer(200, &grant(&third));
    r.server.say(Say::Close(4401, "token expired"));
    until("again", || r.server.conns() > conns);
    let last = r.server.conns();
    assert_eq!(r.hello(last)["token"], third);
    assert_eq!(refreshes(&r).len(), 2);
    r.welcome();

    // The relay takes it no more: the page asks for a sign-in, and nothing is tried.
    r.server.answer(401, "{}");
    let conns = r.server.conns();
    r.server.say(Say::Close(4401, "token expired"));
    until("asks", || r.status() == Status::NeedsSignIn);
    std::thread::sleep(ms(2500));
    assert_eq!(r.server.conns(), conns);
    assert_eq!(refreshes(&r).len(), 3);
    r.is_well();
}

/// The relay goes away and comes back: tried again by itself, the team lost and there again.
#[test]
#[ignore = "needs STARORG_RELAY_PLUGIN"]
fn relay_gone_and_back() {
    let mut r = Real::new();
    r.sign_in(TOKEN);
    r.save(|s| (s.enabled, s.team) = (true, true), None);
    r.hello(1);
    r.welcome();
    let small = json!({"op": "snap", "now": now() * 1000, "room": {"owner": "9"},
        "members": {"Mara": {}}});
    r.says(&small);
    until("the team", || r.team().count == 1);
    let port = r.server.port;
    r.server.end();
    until("unreachable", || {
        matches!(r.status(), Status::Unreachable { .. })
    });
    assert_eq!(r.team().link, TeamLink::Lost);
    std::thread::sleep(ms(2500));
    r.server = Relay::on(port);
    r.frame(0.6);
    // The same instance: the id it was given at its start, as the built-in relay has it.
    assert_eq!(r.hello(1)["token"], TOKEN);
    r.welcome();
    until("the frame it has", || {
        r.got(1).iter().any(|m| m["kind"] == "frame")
    });
    r.says(&small);
    until("live again", || r.team().link == TeamLink::Live);
    r.is_well();
}

/// The most a relay may send: 64 members, each kind near the size read at most, and a full squads
/// topic, in one message just under the 4 MiB a receiving socket takes.
fn full_room(t: u64) -> Value {
    let pad = |n: usize| "x".repeat(n);
    let mut members = serde_json::Map::new();
    for n in 0..64 {
        let frame = json!({"shared": ["ship", "pilot", "flight", "location"],
            "vehicle": {"state": {"class_name": "RSI_Perseus", "health": 0.5}},
            "actor": {"vitals": {"health": {"current": 50, "max": 100}}}, "pad": pad(15_000)});
        let signals = json!({"own_ship": {"display": "RSI Perseus"}, "zone": {"text": "Area18"},
            "pad": pad(15_000)});
        let session = json!({"system": "Stanton", "pad": pad(15_000)});
        let name = if n == 0 {
            "Test Pilot".into()
        } else {
            format!("Pilot{n:03}")
        };
        members.insert(
            name,
            json!({"frame": {"ts": t, "data": frame}, "signals": {"ts": t, "data": signals},
                "session": {"ts": t, "data": session}}),
        );
    }
    let mut squads = Vec::new();
    for n in 0..1024 {
        let (id, mut data) = match n {
            0..32 => (
                format!("s:q{n:02}"),
                json!({"kind": "squad", "name": format!("Squad {n}"), "type": "flight",
                    "parent": if n == 0 { String::new() } else { format!("q{:02}", n - 1) }}),
            ),
            32..96 => {
                let m = n - 32;
                let name = if m == 0 {
                    "Test Pilot".into()
                } else {
                    format!("Pilot{m:03}")
                };
                let mut data = person(&name);
                data["kind"] = json!("member");
                data["squad"] = json!(format!("q{:02}", m % 16));
                data["lead"] = json!(m < 16);
                (format!("m:{}", name.to_lowercase().replace(' ', "-")), data)
            }
            _ => (format!("m:away-{n}"), {
                let mut data = person(&format!("Away{n}"));
                data["kind"] = json!("member");
                data["squad"] = json!("q00");
                data
            }),
        };
        let size = data.to_string().len();
        data["pad"] = json!(pad(1024 - size - 9));
        squads.push(json!({"id": id, "exp": t + 600_000, "data": data}));
    }
    json!({"op": "snap", "now": t, "room": {"owner": "9"}, "members": members,
        "topics": {"squads": squads}})
}
