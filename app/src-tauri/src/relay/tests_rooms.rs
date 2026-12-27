//! Room ids and "my rooms" (relay/session.rs, `starorg_relay::rooms`; the relay side is not
//! released yet): the question after a relaunch asks `GET /rooms` when signed in, says what it
//! found, joins nothing before a click, and the id from the welcome goes into the next hello.
//! Stand-ins only: no socket, no keyring, no network.

use super::fake::{FakeAuth, FakeRelay, TOKEN};
use super::tests_session::{Pc, earlier_run, relaunch, settings};
use super::*;
use crate::contract::relay::{RelayAnswer, RelayAskCheck};
use starorg_relay::{MyRoom, MyRooms, RoomId, WelcomeRoom};

const ID: &str = "0123456789abcdef0123456789abcdef";
const OTHER_ID: &str = "ffffffffffffffffffffffffffffffff";
const ORIGIN: &str = "https://relay.example.org";

fn room(id: &str, name: &str, online: u32) -> MyRoom {
    MyRoom {
        id: RoomId::parse(id).unwrap(),
        name: name.into(),
        online,
        rank: "member".into(),
        host: false,
        managed: false,
    }
}

/// The app starts again with a relay that answers `GET /rooms` with `rooms`.
fn relaunch_with(pc: &Pc, rooms: Option<MyRooms>) -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
    let auth = Arc::new(FakeAuth::default());
    *lock(&auth.rooms) = rooms;
    let (h, relay, auth) = pc.launch_with(auth);
    h.settle_launch();
    h.sync_telemetry_on(|| true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    (h, relay, auth)
}

fn check(h: &RelayHost) -> RelayAskCheck {
    h.settled_status().ask.expect("the question").check
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_old_relay_is_asked_as_today() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    // 404 on /rooms: the healthz question, word for word as before.
    let (h, relay, auth) = relaunch_with(&pc, Some(MyRooms::NotSupported));
    assert_eq!(check(&h), RelayAskCheck::Answers);
    assert_eq!(*lock(&auth.asked), [ORIGIN.to_string()]);
    assert_eq!(lock(&auth.rooms_asked).len(), 1);
    assert_eq!(relay.seen().spawned, 0);
    // Its welcome has no id: nothing is kept, and the hello carries none.
    h.answer(RelayAnswer::Reconnect).unwrap();
    relay.seen().welcome = Some(WelcomeRoom::default());
    relay.set_status(Status::Connected {
        room: "test125".into(),
        member: None,
        members: None,
    });
    h.join_starts();
    assert_eq!(relay.seen().room_ids, [None]);
    assert_eq!(pc.prefs().room_id, None);
}

#[test]
fn the_room_listed_with_its_id_is_open_and_reconnect_names_it() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, auth) = relaunch_with(
        &pc,
        Some(MyRooms::Listed(vec![
            room(OTHER_ID, "elsewhere", 9),
            room(ID, "test125", 3),
        ])),
    );
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Open);
    assert_eq!(ask.online, Some(3));
    // The list was enough: no healthz, the token went to this relay only, nothing joined.
    assert!(lock(&auth.asked).is_empty());
    assert_eq!(
        *lock(&auth.rooms_asked),
        [(ORIGIN.to_string(), Some(ORIGIN.to_string()))]
    );
    assert_eq!(relay.seen().spawned, 0);
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().room_ids, [Some(ID.to_string())]);
}

#[test]
fn listed_by_name_without_a_kept_id_is_open_and_the_welcome_id_is_kept() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    let (h, relay, _) = relaunch_with(&pc, Some(MyRooms::Listed(vec![room(ID, "test125", 2)])));
    assert_eq!(check(&h), RelayAskCheck::Open);
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().room_ids, [None]);
    relay.seen().welcome = Some(WelcomeRoom {
        cap: true,
        id: RoomId::parse(ID),
    });
    relay.set_status(Status::Connected {
        room: "test125".into(),
        member: None,
        members: None,
    });
    until("the kept id", || pc.prefs().room_id.as_deref() == Some(ID));
    h.join_starts();
    // Keeping it started no new connection.
    h.reconcile();
    assert_eq!(relay.seen().spawned, 1);
}

#[test]
fn another_room_of_the_name_is_said_and_joining_it_drops_the_old_id() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, _) = relaunch_with(
        &pc,
        Some(MyRooms::Listed(vec![room(OTHER_ID, "test125", 4)])),
    );
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::OtherRoom);
    assert!(!ask.refused);
    assert_eq!(relay.seen().spawned, 0);
    // The user's choice: that room, by its name alone.
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().room_ids, [None]);
    assert_eq!(pc.prefs().room_id, None);
}

#[test]
fn a_room_not_listed_is_closed_and_nothing_tries_it() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, _) = relaunch_with(&pc, Some(MyRooms::Listed(vec![])));
    assert_eq!(check(&h), RelayAskCheck::NotListed);
    assert!(h.answer(RelayAnswer::Reconnect).is_err(), "no join attempt");
    h.reconcile();
    assert_eq!(relay.seen().spawned, 0);
    let s = h.answer(RelayAnswer::Dismiss).unwrap();
    assert!(s.ask.is_none() && !s.settings.enabled && !s.settings.team);
    let p = pc.prefs();
    assert_eq!(p.room, "test125");
    assert!(p.room_id.is_none() && !p.resume.any());
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn a_sign_in_the_relay_does_not_take_asks_for_a_new_one() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    let (h, relay, _) = relaunch_with(&pc, Some(MyRooms::SignIn));
    assert_eq!(check(&h), RelayAskCheck::SignIn);
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn retry_after_is_waited_for() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    let (h, relay, auth) = relaunch_with(&pc, Some(MyRooms::Busy(Some(Duration::from_secs(30)))));
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Unreachable);
    assert_eq!(ask.retry_in_s, Some(30));
    // Try again before its time asks nothing.
    *lock(&auth.rooms) = Some(MyRooms::Listed(vec![room(ID, "test125", 1)]));
    h.answer(RelayAnswer::TryAgain).unwrap();
    h.join_starts();
    assert_eq!(lock(&auth.rooms_asked).len(), 1);
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Unreachable);
    assert!(ask.retry_in_s.is_some_and(|s| s <= 30));
    h.advance(Duration::from_secs(31));
    h.answer(RelayAnswer::TryAgain).unwrap();
    h.join_starts();
    assert_eq!(lock(&auth.rooms_asked).len(), 2);
    assert_eq!(check(&h), RelayAskCheck::Open);
    assert_eq!(relay.seen().spawned, 0);
    // A 5xx or a network error: unreachable, with Try again, as today.
    let (h2, _, _) = relaunch_with(&Pc::new(), None);
    drop(h2);
    let pc2 = Pc::new();
    earlier_run(&pc2, false);
    let (h3, _, _) = relaunch_with(
        &pc2,
        Some(MyRooms::Unreachable("the relay answered HTTP 503".into())),
    );
    let ask = h3.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Unreachable);
    assert_eq!(ask.reason.as_deref(), Some("the relay answered HTTP 503"));
}

#[test]
fn another_room_refused_by_the_relay_stops_until_the_user_chooses() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, _) = relaunch_with(&pc, Some(MyRooms::Listed(vec![room(ID, "test125", 1)])));
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().room_ids, [Some(ID.to_string())]);
    relay.seen().close_code = Some(starorg_relay::rooms::OTHER_ROOM);
    relay.set_status(Status::Refused {
        reason: starorg_relay::rooms::OTHER_ROOM_REASON.into(),
    });
    until("another room", || {
        h.settled_status()
            .ask
            .is_some_and(|a| a.check == RelayAskCheck::OtherRoom && a.refused)
    });
    // Nothing retries by itself.
    h.reconcile();
    assert_eq!(relay.seen().retries, 0);
    assert_eq!(relay.seen().spawned, 1);
    // Try again is not offered for it; "Join this room": by name, a new connection.
    let s = h.answer(RelayAnswer::TryAgain).unwrap();
    assert_eq!(s.ask.unwrap().check, RelayAskCheck::OtherRoom);
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().room_ids, [Some(ID.to_string()), None]);
    assert_eq!(pc.prefs().room_id, None);
}

#[test]
fn dismissing_another_room_refused_switches_off() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, _) = relaunch_with(&pc, Some(MyRooms::Listed(vec![room(ID, "test125", 1)])));
    h.answer(RelayAnswer::Reconnect).unwrap();
    relay.seen().close_code = Some(starorg_relay::rooms::OTHER_ROOM);
    relay.set_status(Status::Refused {
        reason: starorg_relay::rooms::OTHER_ROOM_REASON.into(),
    });
    until("another room", || h.settled_status().ask.is_some());
    let s = h.answer(RelayAnswer::Dismiss).unwrap();
    assert!(s.ask.is_none() && !s.settings.enabled);
    assert!(!h.is_running());
}

#[test]
fn the_id_is_dropped_when_the_room_or_the_relay_changes() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, _, _) = pc.launch();
    // The member name or a group: kept.
    h.set_settings(RelaySettingsRequest {
        settings: RelaySettings {
            member_name: Some("Zed".into()),
            ..settings(false, false)
        },
        password: None,
    })
    .unwrap();
    assert_eq!(pc.prefs().room_id.as_deref(), Some(ID));
    h.set_settings(RelaySettingsRequest {
        settings: RelaySettings {
            room: "test126".into(),
            ..settings(false, false)
        },
        password: None,
    })
    .unwrap();
    assert_eq!(pc.prefs().room_id, None);
    pc.set(|p| p.room_id = Some(ID.into()));
    h.set_settings(RelaySettingsRequest {
        settings: RelaySettings {
            address: "wss://relay.example.net".into(),
            ..settings(false, false)
        },
        password: None,
    })
    .unwrap();
    assert_eq!(pc.prefs().room_id, None);
}

#[test]
fn a_token_of_another_relay_is_never_sent_to_list_rooms() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    // The settings now name another relay; the kept sign-in is for the first one.
    pc.set(|p| p.address = "https://relay.example.net".into());
    let (h, relay, auth) = relaunch_with(&pc, Some(MyRooms::Listed(vec![room(ID, "test125", 1)])));
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Answers);
    assert!(!ask.signed_in);
    assert!(lock(&auth.rooms_asked).is_empty());
    assert_eq!(
        *lock(&auth.asked),
        ["https://relay.example.net".to_string()]
    );
    assert_eq!(relay.seen().spawned, 0);
    let _ = TOKEN;
}

#[test]
fn nothing_new_is_sent_without_a_click_but_the_list_at_the_question() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    pc.set(|p| p.room_id = Some(ID.into()));
    let (h, relay, auth) = relaunch_with(&pc, Some(MyRooms::Listed(vec![room(ID, "test125", 2)])));
    for _ in 0..3 {
        h.feed(RelayFeed::Link(false));
        h.feed(RelayFeed::Link(true));
        h.join_starts();
        h.reconcile();
    }
    assert_eq!(
        lock(&auth.rooms_asked).len(),
        1,
        "one list, at the question"
    );
    assert!(lock(&auth.asked).is_empty());
    assert_eq!(relay.seen().spawned, 0);
    assert!(relay.seen().frames.is_empty());
    let _ = relaunch;
}
