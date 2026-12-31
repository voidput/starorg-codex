//! A relaunch and a closed game (relay/session.rs): nothing joins a room without a click of
//! this run, the question checks only the relay server, and the game-closed clock leaves the
//! room as Stop sharing does. Stand-ins only: no socket, no keyring, no network; the clock is
//! moved with `RelayHost::advance`, nothing sleeps for it.

use super::fake::{self, FakeAuth, FakeRelay, TOKEN};
use super::*;
use crate::contract::relay::{RelayAnswer, RelayAskCheck, RelayAskWhy, RelayLeave};
use starorg_core::config::{RelayLeaveAfter, RelayOnStart, RelayResume};

const RELAY: &str = "wss://relay.example.org";
const ORIGIN: &str = "https://relay.example.org";
const PASSWORD: &str = "synthetic-room-pass-4711";

/// One PC's stores, kept across "launches" of the app.
pub(super) struct Pc {
    config: Arc<dyn RelayConfigStore>,
    tokens: Arc<dyn TokenStore>,
    signed_out: Arc<dyn SignedOutStore>,
}

impl Pc {
    pub(super) fn new() -> Self {
        let d = fake::deps(&FakeRelay::default(), Arc::new(FakeAuth::default()));
        Self {
            config: d.config,
            tokens: d.tokens,
            signed_out: d.signed_out,
        }
    }

    /// The app starts on this PC: a new host over the same stores.
    pub(super) fn launch(&self) -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
        self.launch_with(Arc::new(FakeAuth::default()))
    }

    pub(super) fn launch_with(&self, auth: Arc<FakeAuth>) -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
        let relay = FakeRelay::default();
        let deps = RelayDeps {
            config: self.config.clone(),
            tokens: self.tokens.clone(),
            signed_out: self.signed_out.clone(),
            spawn: relay.spawn(),
            auth: auth.clone(),
            browser: Arc::new(|_| Ok(())),
        };
        (super::tests::on(deps), relay, auth)
    }

    pub(super) fn prefs(&self) -> RelayPrefs {
        self.config.load().unwrap()
    }

    pub(super) fn set(&self, f: impl FnOnce(&mut RelayPrefs)) {
        let mut p = self.prefs();
        f(&mut p);
        self.config.save(&p).unwrap();
    }
}

pub(super) fn settings(enabled: bool, team: bool) -> RelaySettings {
    RelaySettings {
        enabled,
        address: RELAY.into(),
        room: "test125".into(),
        member_name: None,
        groups: Selection::none().with(Group::Ship),
        team,
        ..RelaySettings::default()
    }
}

fn save(h: &RelayHost, s: RelaySettings) -> RelayStatus {
    h.set_settings(RelaySettingsRequest {
        settings: s,
        password: None,
    })
    .unwrap()
}

fn live(h: &RelayHost, on: bool) {
    h.feed(RelayFeed::Link(on));
    h.join_starts();
}

/// A run in which the user set everything up and started sharing (and See my team), with the
/// game streaming: as a user who clicked in an earlier run.
pub(super) fn earlier_run(pc: &Pc, team: bool) {
    let (h, relay, _) = pc.launch();
    h.note_telemetry_on(true);
    live(&h, true);
    h.set_settings(RelaySettingsRequest {
        settings: settings(true, team),
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    h.reconcile();
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 1);
    h.shutdown();
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The app starts: the launch step, Live telemetry on, then the game's stream.
pub(super) fn relaunch(pc: &Pc) -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
    let (h, relay, auth) = pc.launch();
    h.settle_launch();
    h.sync_telemetry_on(|| true);
    live(&h, true);
    h.join_starts();
    (h, relay, auth)
}

#[test]
fn a_relaunch_joins_nothing_and_asks_after_checking_only_the_relay() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    assert!(pc.prefs().sharing() && pc.prefs().team);

    let (h, relay, auth) = relaunch(&pc);
    h.reconcile();
    // Nothing connected: no publisher, no hello, nothing sent to the room.
    assert!(!h.is_running());
    assert_eq!(relay.seen().spawned, 0);
    assert!(relay.seen().frames.is_empty() && relay.seen().modes.is_empty());
    // Both switches off in the file, what was on kept, the room and the groups as they were.
    let p = pc.prefs();
    assert!(!p.enabled && p.consent == 0 && !p.team);
    assert_eq!(
        p.resume,
        RelayResume {
            share: true,
            team: true
        }
    );
    assert_eq!(p.room, "test125");
    assert!(p.groups.ship);
    // The only request: whether the relay server answers.
    assert_eq!(*lock(&auth.asked), [ORIGIN.to_string()]);
    assert_eq!(*lock(&auth.refreshed), 0);
    let s = h.settled_status();
    let ask = s.ask.expect("the question");
    assert_eq!(ask.why, RelayAskWhy::Launch);
    assert_eq!(ask.check, RelayAskCheck::Answers);
    assert_eq!(
        (ask.room.as_str(), ask.host.as_str()),
        ("test125", "relay.example.org")
    );
    assert!(ask.share && ask.team && ask.signed_in);
    // The settings show both off; the room stays filled in.
    assert!(!s.settings.enabled && !s.settings.team);
    assert_eq!(s.settings.room, "test125");
    assert_eq!(s.publisher, Status::Off);
    // The question waits: time passing joins nothing.
    h.advance(Duration::from_secs(3600));
    assert!(!h.leave_tick(h.now()));
    h.reconcile();
    assert_eq!(relay.seen().spawned, 0);
    assert!(h.settled_status().ask.is_some());
}

#[test]
fn reconnect_turns_on_what_was_on_with_the_same_groups() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    let (h, relay, _) = relaunch(&pc);
    assert_eq!(relay.seen().spawned, 0);
    let s = h.answer(RelayAnswer::Reconnect).unwrap();
    assert!(s.ask.is_none());
    assert!(s.settings.enabled && s.settings.team);
    assert_eq!(s.settings.groups, Selection::none().with(Group::Ship));
    assert!(h.is_running());
    assert_eq!(relay.seen().modes, [Mode::PublishReceive]);
    let p = pc.prefs();
    assert!(p.sharing() && p.team && !p.resume.any());
    // Nothing to reconnect to any more.
    assert!(h.answer(RelayAnswer::Reconnect).is_err());
}

#[test]
fn reconnect_restores_see_my_team_alone() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    pc.set(|p| {
        *p = RelayPrefs {
            team: true,
            ..p.clone().switched(false)
        }
    });
    let (h, relay, _) = relaunch(&pc);
    let ask = h.settled_status().ask.unwrap();
    assert!(!ask.share && ask.team);
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert_eq!(relay.seen().modes, [Mode::View]);
    assert!(!pc.prefs().enabled);
}

#[test]
fn not_now_keeps_everything_off_this_run_and_asks_at_the_next_launch() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    let (h, relay, _) = relaunch(&pc);
    let s = h.answer(RelayAnswer::NotNow).unwrap();
    assert!(s.ask.is_none() && !s.settings.enabled);
    assert_eq!(s.settings.room, "test125");
    // The game coming and going in this run asks nothing and joins nothing.
    live(&h, false);
    live(&h, true);
    h.reconcile();
    assert_eq!(relay.seen().spawned, 0);
    assert!(h.settled_status().ask.is_none());
    h.shutdown();

    let (h2, relay2, _) = relaunch(&pc);
    assert!(h2.settled_status().ask.is_some());
    assert_eq!(relay2.seen().spawned, 0);
    // Start sharing by the user's own click answers it, and joins.
    save(&h2, settings(true, false));
    assert!(h2.settled_status().ask.is_none());
    assert!(h2.is_running());
    assert!(!pc.prefs().resume.any());
}

#[test]
fn an_unreachable_relay_is_said_and_try_again_asks_again() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    // This launch's sign-in stand-in finds no relay.
    let fake = Arc::new(FakeAuth::default());
    let (h, relay, _) = pc.launch_with(fake.clone());
    *lock(&fake.unreachable) = Some("cannot reach the relay (connection failed)".into());
    h.settle_launch();
    h.join_starts();
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.check, RelayAskCheck::Unreachable);
    assert_eq!(
        ask.reason.as_deref(),
        Some("cannot reach the relay (connection failed)")
    );
    *lock(&fake.unreachable) = None;
    let s = h.answer(RelayAnswer::TryAgain).unwrap();
    assert!(matches!(
        s.ask.as_ref().map(|a| a.check),
        Some(RelayAskCheck::Checking | RelayAskCheck::Answers)
    ));
    h.join_starts();
    assert_eq!(
        h.settled_status().ask.unwrap().check,
        RelayAskCheck::Answers
    );
    assert_eq!(lock(&fake.asked).len(), 2);
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn reconnect_by_myself_keeps_the_old_behaviour() {
    let pc = Pc::new();
    earlier_run(&pc, true);
    pc.set(|p| p.on_start = RelayOnStart::Reconnect);
    let (h, relay, auth) = relaunch(&pc);
    h.reconcile();
    assert!(h.is_running());
    assert_eq!(relay.seen().modes, [Mode::PublishReceive]);
    assert!(h.settled_status().ask.is_none());
    assert!(lock(&auth.asked).is_empty());
}

#[test]
fn a_room_refused_after_reconnect_reads_closed_and_dismiss_switches_off() {
    let pc = Pc::new();
    earlier_run(&pc, false);
    let (h, relay, _) = relaunch(&pc);
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert!(h.is_running());
    relay.set_status(Status::Refused {
        reason: "wrong room or password".into(),
    });
    until("the closed room", || {
        h.settled_status()
            .ask
            .is_some_and(|a| a.check == RelayAskCheck::Closed)
    });
    // No reconnect by itself, and Reconnect is not offered.
    assert!(h.answer(RelayAnswer::Reconnect).is_err());
    let s = h.answer(RelayAnswer::Dismiss).unwrap();
    assert!(s.ask.is_none() && !s.settings.enabled && !s.settings.team);
    assert_eq!(s.settings.room, "test125");
    assert!(s.sign_in.signed_in, "the sign-in is kept");
    assert!(!h.is_running());
    assert_eq!(relay.seen().spawned, 1);
}

/// A host sharing with the game streaming, in this run, by a click.
fn sharing(pc: &Pc, team: bool) -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
    let (h, relay, auth) = pc.launch();
    h.note_telemetry_on(true);
    live(&h, true);
    h.set_settings(RelaySettingsRequest {
        settings: settings(true, team),
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    h.reconcile();
    assert!(h.is_running());
    (h, relay, auth)
}

fn counting(h: &RelayHost) -> Option<(u64, u32)> {
    match h.settled_status().leave {
        Some(RelayLeave::Counting { left_s, after_min }) => Some((left_s, after_min)),
        _ => None,
    }
}

#[test]
fn the_game_closed_for_ten_minutes_leaves_the_room_and_keeps_the_sign_in() {
    let pc = Pc::new();
    let (h, relay, _) = sharing(&pc, true);
    assert!(counting(&h).is_none(), "no clock while the game streams");
    live(&h, false);
    assert_eq!(counting(&h), Some((600, 10)));
    h.advance(Duration::from_secs(3 * 60));
    assert!(h.leave_tick(h.now()));
    assert_eq!(counting(&h), Some((420, 10)));
    h.advance(Duration::from_secs(7 * 60 - 1));
    assert!(h.leave_tick(h.now()), "not before its time");
    assert!(pc.prefs().sharing());
    h.advance(Duration::from_secs(1));
    assert!(!h.leave_tick(h.now()));
    let s = h.settled_status();
    assert_eq!(s.leave, Some(RelayLeave::Left { after_min: 10 }));
    assert!(!s.settings.enabled && !s.settings.team);
    assert_eq!(s.settings.room, "test125");
    assert!(s.sign_in.signed_in, "only Sign out removes the sign-in");
    assert!(!h.is_running());
    let p = pc.prefs();
    assert_eq!(
        p.resume,
        RelayResume {
            share: true,
            team: true
        }
    );
    // The game comes back: the question, never a join.
    let before = relay.seen().spawned;
    live(&h, true);
    h.reconcile();
    assert_eq!(relay.seen().spawned, before);
    let ask = h.settled_status().ask.unwrap();
    assert_eq!(ask.why, RelayAskWhy::GameBack);
    assert!(ask.share && ask.team);
    assert!(h.settled_status().leave.is_none());
    h.answer(RelayAnswer::Reconnect).unwrap();
    assert!(h.is_running());
}

#[test]
fn the_game_back_in_time_cancels_the_clock_and_changes_nothing() {
    let pc = Pc::new();
    let (h, relay, _) = sharing(&pc, false);
    live(&h, false);
    h.advance(Duration::from_secs(9 * 60));
    assert!(h.leave_tick(h.now()));
    live(&h, true);
    h.reconcile();
    assert!(counting(&h).is_none());
    h.advance(Duration::from_secs(3600));
    assert!(!h.leave_tick(h.now()));
    assert!(pc.prefs().sharing());
    assert!(h.is_running());
    assert!(h.settled_status().ask.is_none());
    // The publisher of before, or one started again on the link: never a question.
    assert!(relay.seen().spawned >= 1);
}

#[test]
fn stay_connected_holds_for_this_time_the_game_is_closed_only() {
    let pc = Pc::new();
    let (h, _, _) = sharing(&pc, false);
    live(&h, false);
    let s = h.answer(RelayAnswer::StayConnected).unwrap();
    assert_eq!(s.leave, Some(RelayLeave::Stayed));
    h.advance(Duration::from_secs(3600));
    assert!(!h.leave_tick(h.now()));
    assert!(pc.prefs().sharing());
    // The next time the game is closed counts again.
    live(&h, true);
    live(&h, false);
    assert_eq!(counting(&h), Some((600, 10)));
}

#[test]
fn never_never_leaves_and_five_or_fifteen_count_their_own_time() {
    let pc = Pc::new();
    let (h, _, _) = sharing(&pc, false);
    save(
        &h,
        RelaySettings {
            leave_after_min: None,
            ..settings(true, false)
        },
    );
    assert_eq!(pc.prefs().leave_after, RelayLeaveAfter::NEVER);
    live(&h, false);
    assert!(h.settled_status().leave.is_none());
    h.advance(Duration::from_secs(86_400));
    assert!(!h.leave_tick(h.now()));
    assert!(pc.prefs().sharing());
    for (min, want) in [(5, 5), (15, 15), (3, 5), (40, 15)] {
        save(
            &h,
            RelaySettings {
                leave_after_min: Some(min),
                ..settings(true, false)
            },
        );
        assert_eq!(pc.prefs().leave_after.get(), Some(want), "{min}");
    }
    assert_eq!(counting(&h).map(|c| c.1), Some(15));
}

#[test]
fn a_run_that_never_saw_the_game_counts_from_the_click() {
    let pc = Pc::new();
    let (h, relay, _) = pc.launch();
    h.settle_launch();
    h.note_telemetry_on(true);
    save(&h, settings(false, false));
    h.set_settings(RelaySettingsRequest {
        settings: settings(false, false),
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    h.advance(Duration::from_secs(3600));
    // Start sharing now, with no game seen in this run.
    save(&h, settings(true, false));
    assert_eq!(counting(&h), Some((600, 10)));
    h.advance(Duration::from_secs(600));
    assert!(!h.leave_tick(h.now()));
    assert_eq!(
        h.settled_status().leave,
        Some(RelayLeave::Left { after_min: 10 })
    );
    assert!(!pc.prefs().enabled);
    assert_eq!(
        relay.seen().spawned,
        0,
        "nothing ever connected without the game"
    );
}

#[test]
fn the_backoff_does_not_outlive_the_leave() {
    let pc = Pc::new();
    let (h, relay, _) = sharing(&pc, false);
    // The relay is gone and the publisher is in its backoff.
    relay.set_status(Status::Unreachable {
        reason: "the relay did not answer".into(),
        retry_in_s: 8,
    });
    live(&h, false);
    h.advance(Duration::from_secs(600));
    assert!(!h.leave_tick(h.now()));
    assert!(!h.is_running(), "the publisher and its backoff are dropped");
    let spawned = relay.seen().spawned;
    // Neither the network nor the game coming back starts it again.
    h.retry();
    live(&h, true);
    h.reconcile();
    assert!(!h.is_running());
    assert_eq!(relay.seen().spawned, spawned);
}

#[test]
fn a_short_link_loss_reconnects_by_itself_as_before() {
    let pc = Pc::new();
    let (h, relay, _) = sharing(&pc, false);
    live(&h, false);
    live(&h, true);
    h.reconcile();
    assert!(h.is_running());
    assert!(h.settled_status().ask.is_none() && counting(&h).is_none());
    assert_eq!(relay.seen().spawned, 1);
}

#[test]
fn a_launch_with_nothing_left_on_asks_nothing_and_sends_nothing() {
    let pc = Pc::new();
    let (h, relay, auth) = relaunch(&pc);
    h.reconcile();
    assert!(h.settled_status().ask.is_none());
    assert!(lock(&auth.asked).is_empty(), "no request at all");
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn a_launch_that_cannot_save_the_switch_off_still_joins_nothing() {
    struct Stuck(Mutex<RelayPrefs>);
    impl RelayConfigStore for Stuck {
        fn load(&self) -> Result<RelayPrefs, String> {
            Ok(lock(&self.0).clone())
        }
        fn save(&self, _: &RelayPrefs) -> Result<(), String> {
            Err("read-only".into())
        }
    }
    let pc = Pc::new();
    earlier_run(&pc, true);
    let stuck = Pc {
        config: Arc::new(Stuck(Mutex::new(pc.prefs()))),
        tokens: pc.tokens.clone(),
        signed_out: pc.signed_out.clone(),
    };
    let (h, relay, _) = relaunch(&stuck);
    h.reconcile();
    assert!(!h.is_running());
    assert_eq!(relay.seen().spawned, 0);
    let s = h.settled_status();
    assert!(!s.settings.enabled && !s.settings.team);
}

/// The watcher keeps the room's id between a save's look at the file and its write.
#[test]
fn a_save_keeps_a_room_id_stored_meanwhile() {
    let pc = Pc::new();
    let (h, ..) = sharing(&pc, false);
    let seen = pc.prefs();
    assert_eq!(seen.room_id, None);
    pc.set(|p| p.room_id = Some("made-up-id".into()));
    h.save_settings(&seen, None, None, None).unwrap();
    assert_eq!(pc.prefs().room_id.as_deref(), Some("made-up-id"));

    let mut other = seen;
    other.room = "another".into();
    h.save_settings(&other, None, None, None).unwrap();
    assert_eq!(pc.prefs().room_id, None, "the id is the old room's");
}
