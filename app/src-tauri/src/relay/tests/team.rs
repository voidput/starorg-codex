//! See my team, the player's own life state and Need help (docs/plans/specs/relay-party-fleet.md)
//! over stand-ins. Made-up people only.

use super::*;
use starorg_relay::team::Book;
use std::sync::atomic::AtomicU32;

const NAME: &str = "CANARYname";
const SHIP: &str = "CANARY_ship";
const PLACE: &str = "CANARY place";
const TARGET: &str = "CANARY_target";

/// One teammate in a ship and one called target.
fn planted() -> Team {
    let at = starorg_relay::team::Instant::now();
    let mut b = Book::default();
    b.connecting();
    b.welcomed(Some("Zed"), None, true);
    b.take(
        &json!({"op": "snap", "now": 1000,
            "room": {"owner": "9", "priority": {"topic": "targets", "id": TARGET, "name": NAME, "ts": 1000}},
            "members": {NAME: {
                "frame": {"ts": 1000, "data": {"shared": ["ship", "location"],
                    "vehicle": {"state": {"class_name": SHIP, "health": 0.5}}}},
                "signals": {"ts": 1000, "data": {"zone": {"text": PLACE}}}}}})
        .to_string(),
        at,
    );
    let t = b.team(at);
    assert_eq!(t.members[0].name, NAME);
    t
}

fn with_team(enabled: bool, groups: Selection, team: bool) -> RelaySettings {
    RelaySettings {
        team,
        ..settings(enabled, RELAY, "alpha", groups)
    }
}

/// Set up, the game streaming, with these switches; a teammate is in the room.
fn seeing(enabled: bool, groups: Selection, team: bool) -> (RelayHost, FakeRelay, Arc<AtomicU32>) {
    let (h, relay, _) = host();
    ready(&h);
    relay.seen().team = planted();
    let told = Arc::new(AtomicU32::new(0));
    let t = told.clone();
    h.set_team_emitter(Arc::new(move || {
        t.fetch_add(1, Ordering::SeqCst);
    }));
    save(&h, with_team(enabled, groups, team), None);
    relay.seen().modes.clear();
    h.drop_publisher();
    h.reconcile();
    (h, relay, told)
}

fn last_mode(relay: &FakeRelay) -> Option<Mode> {
    relay.seen().modes.last().copied()
}

fn hp(x: f64) -> RelayFeed {
    RelayFeed::Frame(Arc::new(
        json!({"actor": {"vitals": {"health": {"current": x, "max": 100.0}}}}),
    ))
}

#[test]
fn the_switches_choose_the_connection() {
    for (enabled, groups, team, want) in [
        (true, ship(), false, Some(Mode::Publish)),
        (true, ship(), true, Some(Mode::PublishReceive)),
        (false, ship(), true, Some(Mode::View)),
        // Started, and no group sends: only the team.
        (true, Selection::none(), true, Some(Mode::View)),
        (false, ship(), false, None),
        (true, Selection::none(), false, None),
    ] {
        let (h, relay, _) = seeing(enabled, groups, team);
        let what = format!("sharing {enabled} {groups:?} team {team}");
        assert_eq!(last_mode(&relay), want, "{what}");
        assert_eq!(h.is_running(), want.is_some(), "{what}");
        let st = h.settled_status();
        assert_eq!(st.team.on, team, "{what}");
        assert_eq!(
            st.team.mode,
            match want {
                Some(Mode::View) => RelayTeamMode::View,
                Some(Mode::PublishReceive) => RelayTeamMode::PubRecv,
                _ => RelayTeamMode::Off,
            },
            "{what}"
        );
        assert_eq!(
            h.team().team.count,
            u32::from(want.is_some_and(Mode::receives)),
            "{what}"
        );
        // What sharing lacks is said the same as ever.
        assert_eq!(
            st.blocked_by.is_empty(),
            enabled && groups.sends_anything(),
            "{what}: {:?}",
            st.blocked_by
        );
    }
}

/// See my team never makes up for what a connection needs.
#[test]
fn the_team_needs_all_that_a_connection_needs() {
    type Undo = fn(&RelayHost);
    let cases: Vec<(&str, Undo)> = vec![
        ("telemetry off", |h| h.set_telemetry_on(false)),
        ("the stream ended", |h| h.feed(RelayFeed::Ended)),
        ("signed out", |h| {
            h.sign_out().unwrap();
        }),
        ("the plugin off", |h| h.set_plugin(false).unwrap()),
        ("See my team off", |h| {
            save(h, with_team(false, ship(), false), None);
        }),
        ("no password", |h| {
            save(h, with_team(false, ship(), true), Some(""));
        }),
        ("another relay", |h| {
            let mut s = with_team(false, ship(), true);
            s.address = "wss://other.example.org".into();
            save(h, s, None);
        }),
        ("another room", |h| {
            let mut s = with_team(false, ship(), true);
            s.room = "bravo".into();
            save(h, s, None);
        }),
        ("a join link", |h| {
            h.accept_join(&join_link("https://other.example.org", "bravo"))
                .unwrap();
        }),
        ("app exit", |h| h.shutdown()),
    ];
    for enabled in [false, true] {
        for (what, undo) in &cases {
            let (h, _, told) = seeing(enabled, ship(), true);
            assert_eq!(h.team().team.count, 1, "{what}");
            let before = told.load(Ordering::SeqCst);
            undo(&h);
            // Stops_empty_the_team: nothing is left to ask for, and the window was told.
            if !(enabled && *what == "See my team off") {
                assert!(!h.is_running(), "{what}");
            }
            let t = h.team();
            assert_eq!(t.team, Team::default(), "{what}");
            assert!(told.load(Ordering::SeqCst) > before, "{what}: not told");
        }
    }
}

#[test]
fn stop_sharing_ends_the_card_and_goes_on_seeing() {
    let (h, relay, _) = seeing(true, ship(), true);
    assert_eq!(last_mode(&relay), Some(Mode::PublishReceive));
    save(&h, with_team(false, ship(), true), None);
    assert_eq!(last_mode(&relay), Some(Mode::View));
    // Start again; then without the team.
    save(&h, with_team(true, ship(), true), None);
    assert_eq!(last_mode(&relay), Some(Mode::PublishReceive));
    save(&h, with_team(true, ship(), false), None);
    assert_eq!(last_mode(&relay), Some(Mode::Publish));
    assert_eq!(h.team().team, Team::default());
    // A group's switch while only seeing the team starts nothing anew.
    save(&h, with_team(false, ship(), true), None);
    let spawned = relay.seen().spawned;
    save(&h, with_team(false, ship().with(Group::Pilot), true), None);
    assert_eq!(relay.seen().spawned, spawned);
}

/// A player who only watches the team (See my team on, not sharing) is in the room: the status
/// and the `relay` event say `connected` (no member name), so the part conditions
/// (lib/designer/partConditions.ts, `publisher.state === 'connected'`) count them in. The real
/// publisher says so for a view (starorg_relay's `a_view_never_sends_state`); this is the host
/// passing it on unchanged.
#[test]
fn watching_the_team_only_reads_as_connected() {
    let (h, relay, _) = seeing(false, ship(), true);
    assert_eq!(last_mode(&relay), Some(Mode::View));
    let events = Arc::new(Mutex::new(Vec::<RelayEvent>::new()));
    let e = events.clone();
    h.set_emitter(Arc::new(move |ev| lock(&e).push(ev)));
    let st = h.settled_status();
    assert_eq!(st.team.mode, RelayTeamMode::View);
    assert!(
        matches!(&st.publisher, Status::Connected { member: None, .. }),
        "{:?}",
        st.publisher
    );
    assert_eq!(
        serde_json::to_value(&st.publisher).unwrap()["state"],
        "connected"
    );
    // The event the overlay windows read (`factsFromRelay`) says the same.
    relay.set_status(Status::Connected {
        room: "alpha".into(),
        member: None,
        members: None,
    });
    until("a connected event while only watching", || {
        lock(&events)
            .iter()
            .any(|ev| matches!(ev.publisher, Status::Connected { member: None, .. }))
    });
}

/// The stop holds from the press on, also while a reconcile sits in a keyring prompt.
#[test]
fn see_my_team_off_stops_before_the_wait() {
    let (h, _, _) = seeing(false, ship(), true);
    assert!(h.is_running());
    let one = lock(&h.inner.reconciling);
    let me = h.clone();
    let t = std::thread::spawn(move || {
        save(&me, with_team(false, ship(), false), None);
    });
    until("the connection dropped", || !h.is_running());
    assert_eq!(h.team().team, Team::default());
    drop(one);
    t.join().unwrap();
    assert!(!h.is_running());
}

#[test]
fn the_switch_is_kept_and_never_set_by_another_way() {
    // A join link sets neither; the plugin off and Sign out keep it.
    let (h, relay, _) = host();
    ready(&h);
    h.accept_join(&join_link(ORIGIN, "alpha")).unwrap();
    assert!(!h.settled_status().settings.team);
    assert!(relay.seen().modes.iter().all(|m| *m == Mode::Publish));
    let (h, _, _) = seeing(false, ship(), true);
    h.sign_out().unwrap();
    assert!(h.settled_status().settings.team && !h.is_running());
    h.set_plugin(false).unwrap();
    h.set_plugin(true).unwrap();
    assert!(h.settled_status().settings.team && !h.is_running());
    // A link to the same room keeps it, another room turns it off.
    h.accept_join(&join_link(ORIGIN, "alpha")).unwrap();
    assert!(h.settled_status().settings.team);
    h.accept_join(&join_link(ORIGIN, "bravo")).unwrap();
    assert!(!h.settled_status().settings.team);
}

#[test]
fn status_and_logs_name_nobody() {
    let (h, relay, _) = seeing(true, ship(), true);
    save(&h, with_team(false, ship(), true), None);
    until("a look at the connection", || {
        !matches!(h.settled_status().publisher, Status::Off)
    });
    relay.set_status(Status::Unreachable {
        reason: "the relay did not answer".into(),
        retry_in_s: 1,
    });
    settle();
    let status = serde_json::to_string(&h.settled_status()).unwrap();
    let dump = format!("{:?} {:?} {:?}", h.settled_status(), h.team(), h.facts());
    save(&h, with_team(false, ship(), false), None);
    let lines: Vec<String> = h.take_log().into_iter().map(|(_, m)| m).collect();
    assert!(
        lines
            .iter()
            .any(|l| l == "Telemetry relay: seeing the team of relay.example.org")
            && lines
                .iter()
                .any(|l| l.starts_with("Telemetry relay: stopped seeing the team of")),
        "{lines:?}"
    );
    for text in [status, dump, lines.join("\n")] {
        assert!(!text.contains("CANARY"), "{text}");
    }
    // What was asked for has it.
    let (h, _, _) = seeing(false, ship(), true);
    assert!(serde_json::to_string(&h.team()).unwrap().contains(NAME));
}

/// The event goes out on a change, and what happened to a teammate only as its kind.
#[test]
fn a_change_is_told_without_the_team() {
    let (h, relay, told) = seeing(false, ship(), true);
    let kinds: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let k = kinds.clone();
    h.set_on_teammate(Arc::new(move |kind| lock(&k).push(kind)));
    let before = told.load(Ordering::SeqCst);
    relay.seen().team_changed = true;
    until("the event", || told.load(Ordering::SeqCst) == before + 1);
    settle();
    assert_eq!(told.load(Ordering::SeqCst), before + 1, "once");
    assert!(lock(&kinds).is_empty());
    relay.seen().pulses = Pulses {
        downs: 2,
        deads: 0,
        helps: 1,
    };
    until("the alerts", || lock(&kinds).len() == 2);
    settle();
    assert_eq!(*lock(&kinds), ["team_down", "team_help"]);
}

#[test]
fn the_own_life_state_goes_into_the_frame() {
    let (h, relay, _) = seeing(true, ship(), true);
    let last = || relay.seen().frames.last().cloned().unwrap();
    let raw = json!({"actor": {"vitals": {"health": {"current": 80.0, "max": 100.0}}}});
    h.feed(RelayFeed::Frame(Arc::new(raw.clone())));
    assert_eq!(last(), raw, "untouched while ok");
    h.feed(hp(0.0));
    std::thread::sleep(Duration::from_millis(600));
    h.feed(hp(0.0));
    let life = last()["actor"]["life"].clone();
    assert_eq!(life["state"], "down");
    // Whole seconds of the real clock: a slow machine sleeps longer.
    assert!(life["age_s"].is_u64(), "{life}");
    assert_eq!(life.as_object().unwrap().len(), 2, "{life}");
    // The gap of a respawn holds it, the Game.log line ends it.
    h.feed(RelayFeed::Frame(Arc::new(json!({}))));
    assert_eq!(last()["actor"]["life"]["state"], "down");
    h.feed(RelayFeed::Spawned);
    h.feed(RelayFeed::Frame(Arc::new(json!({}))));
    assert_eq!(last(), json!({}));
    // The game's own word; health above 0 clears it.
    let mut dead = json!({"actor": {"vitals": {"health": {"current": 0.0, "max": 100.0}}},
        "events": {"events": [{"type": "GAME_EVENT_TYPE_ACTOR_DEAD", "killer": NAME}]}});
    h.feed(RelayFeed::Frame(Arc::new(dead.clone())));
    assert_eq!(last()["actor"]["life"]["state"], "dead");
    let sent = starorg_relay::frame_data(&last(), &ship().with(Group::Pilot)).unwrap();
    assert!(!sent.to_string().contains("CANARY"), "{sent}");
    // Tracked whatever is shared: sharing started while dead sends it.
    save(&h, with_team(false, ship(), false), None);
    dead["events"] = json!(null);
    h.feed(RelayFeed::Frame(Arc::new(dead)));
    save(&h, with_team(true, ship(), true), None);
    assert_eq!(last()["actor"]["life"]["state"], "dead");
    // See my team off: sharing sends what it always sent.
    save(&h, with_team(true, ship(), false), None);
    assert_eq!(last_mode(&relay), Some(Mode::Publish));
    assert!(last()["actor"]["life"].is_null());
    h.feed(hp(0.0));
    assert!(last()["actor"]["life"].is_null());
    save(&h, with_team(true, ship(), true), None);
    // The stream's end forgets it; a frame's own `life` is never passed on.
    h.feed(RelayFeed::Ended);
    let mut fake = raw;
    fake["actor"]["life"] = json!({"state": "dead", "by": NAME});
    h.feed(RelayFeed::Frame(Arc::new(fake)));
    assert!(!format!("{:?}", h.settled_status().preview).contains(NAME));
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    assert!(last()["actor"]["life"].is_null(), "{}", last());
}

#[test]
fn help_only_by_a_press() {
    // Not sharing: refused, also while only the team is seen.
    for team in [false, true] {
        let (h, relay, _) = seeing(false, ship(), team);
        assert!(h.need_help(true).is_err());
        assert!(!h.team().help.ready);
        assert!(relay.seen().helps.is_empty());
    }
    let (h, relay, _) = seeing(true, ship(), false);
    h.feed(RelayFeed::GameLog(
        json!({"zone": {"text": "Area18", "pos": [1, 2]}, "armistice": true}),
        json!({"system": "Stanton", "shard": "CANARY"}),
    ));
    h.feed(hp(0.0));
    settle();
    assert!(
        relay.seen().helps.is_empty(),
        "nothing but the press sets it"
    );
    let key = h.team().help;
    assert!(key.ready && key.left_s.is_none());
    assert_eq!(key.place.as_deref(), Some("Area18"));
    let t = h.need_help(true).unwrap();
    assert!(t.help.left_s.is_some_and(|s| (118..=120).contains(&s)));
    {
        let s = relay.seen();
        let call = s.helps[0].as_ref().unwrap();
        assert_eq!(
            (call.place(), call.system()),
            (Some("Area18"), Some("Stanton"))
        );
    }
    // Taken back at once; the next call waits.
    assert_eq!(h.need_help(false).unwrap().help.left_s, None);
    assert!(relay.seen().helps[1].is_none());
    let e = h.need_help(true).unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    assert_eq!(relay.seen().helps.len(), 2);
    // The place is in no log line and no status.
    let lines = format!("{:?}{:?}", h.take_log(), h.team());
    assert!(!lines.contains("Area18"), "{lines}");
    // The plugin off: refused.
    h.set_plugin(false).unwrap();
    assert!(h.need_help(true).is_err() && h.team() == RelayTeam::default());
}

/// Need help says why it cannot call: a player who shares is never told to start sharing.
#[test]
fn need_help_says_why_it_cannot_call() {
    let (h, _, _) = seeing(false, ship(), true);
    assert_eq!(h.team().help.why_off, Some(HelpOff::NotSharing));
    let (h, relay, _) = seeing(true, ship(), false);
    assert_eq!(h.team().help.why_off, None);
    let connected = relay.status_now();
    for (status, off) in [
        (Status::Connecting, HelpOff::NotConnected),
        (Status::Waiting, HelpOff::NotConnected),
        (Status::Replaced, HelpOff::Replaced),
        (
            Status::Refused {
                reason: "wrong password".into(),
            },
            HelpOff::Refused,
        ),
        (connected, HelpOff::Unsupported),
    ] {
        relay.seen().no_help = off == HelpOff::Unsupported;
        relay.set_status(status);
        let key = h.team().help;
        assert!(!key.ready);
        assert_eq!(key.why_off, Some(off));
        let e = h.need_help(true).unwrap_err();
        assert_eq!(e.message, off.words());
        assert!(!e.message.contains("Start sharing"), "{}", e.message);
    }
    assert!(relay.seen().helps.is_empty());
    // Sharing switched on, but Live telemetry off: nothing is sent, and the key says so.
    relay.set_status(relay.status_now());
    h.set_telemetry_on(false);
    assert_eq!(h.team().help.why_off, Some(HelpOff::Blocked));
    // The plugin off: the empty answer says not sharing, as the field's doc does.
    assert_eq!(RelayTeam::default().help.why_off, Some(HelpOff::NotSharing));
}

/// While the app renews the sign-in by itself the player is not asked to sign in.
#[test]
#[cfg(not(feature = "relay-plugin"))]
fn need_help_asks_for_a_sign_in_only_once_the_renewal_failed() {
    let relay = FakeRelay::default();
    let auth = Arc::new(GatedAuth {
        inner: FakeAuth {
            refresh_ok: false,
            ..FakeAuth::default()
        },
        ..GatedAuth::default()
    });
    let h = on(RelayDeps {
        auth: auth.clone(),
        ..fake::deps(&relay, Arc::default())
    });
    ready(&h);
    h.reconcile();
    until("connected", || h.team().help.ready);
    let (entered, release) = auth.gate.arm();
    relay.set_status(Status::NeedsSignIn);
    // Before the watcher has looked, and with the renewal on its way.
    assert_eq!(h.team().help.why_off, Some(HelpOff::NotConnected));
    entered.recv().unwrap();
    assert_eq!(h.team().help.why_off, Some(HelpOff::NotConnected));
    release.send(()).unwrap();
    until("asked", || h.team().help.why_off == Some(HelpOff::SignIn));
    let e = h.need_help(true).unwrap_err();
    assert_eq!(e.message, HelpOff::SignIn.words());
}

#[test]
fn a_build_without_the_relay_has_no_team() {
    let relay = FakeRelay::default();
    let h = made(fake::deps(&relay, Arc::default()), false);
    relay.seen().team = planted();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.feed(hp(0.0));
    h.feed(RelayFeed::Spawned);
    assert_eq!(h.team(), RelayTeam::default());
    assert!(h.need_help(true).is_err());
    assert_eq!(relay.seen().spawned, 0);
    assert!(h.state().frame.is_none());
}
