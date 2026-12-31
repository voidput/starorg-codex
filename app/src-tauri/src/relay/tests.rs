//! The relay host over stand-ins: no socket, no browser, no keyring, no network.

use super::fake::{self, EXPIRED, FakeAuth, FakeRelay, TOKEN};
use super::*;
use crate::contract::types::{ChannelRef, TokenStoreKind};
use crate::telemetry::{Sink, TelemetryHost};
use starorg_telemetry::live::{LinkStatus, LiveEvent};

pub(super) const RELAY: &str = "wss://relay.example.org";
const ORIGIN: &str = "https://relay.example.org";
pub(super) const PASSWORD: &str = "synthetic-room-pass-4711";
const INVITE: &str = "0123456789abcdef0123456789abcdef";

fn join_link(relay: &str, room: &str) -> String {
    format!(
        "starorg-codex://relay/join?v=1&relay={}&room={room}&invite={INVITE}",
        relay.replace(':', "%3A").replace('/', "%2F")
    )
}

/// A host with the relay available, whatever the build (the `relay` feature): the one in the slot
/// in a `relay-plugin` build.
pub(super) fn on(deps: RelayDeps) -> RelayHost {
    made(deps, true)
}

pub(super) fn made(deps: RelayDeps, available: bool) -> RelayHost {
    #[cfg(feature = "relay-plugin")]
    return RelayHost::in_slot(deps, available);
    #[cfg(not(feature = "relay-plugin"))]
    RelayHost::with_availability(deps, available)
}

pub(super) fn host() -> (RelayHost, FakeRelay, Arc<FakeAuth>) {
    let relay = FakeRelay::default();
    let auth = Arc::new(FakeAuth::default());
    (on(fake::deps(&relay, auth.clone())), relay, auth)
}

pub(super) fn ship() -> Selection {
    Selection::none().with(Group::Ship)
}

pub(super) fn settings(
    enabled: bool,
    address: &str,
    room: &str,
    groups: Selection,
) -> RelaySettings {
    RelaySettings {
        enabled,
        address: address.into(),
        room: room.into(),
        member_name: None,
        groups,
        team: false,
        ..RelaySettings::default()
    }
}

pub(super) fn save(h: &RelayHost, s: RelaySettings, password: Option<&str>) -> RelayStatus {
    h.set_settings(RelaySettingsRequest {
        settings: s,
        password: password.map(str::to_string),
    })
    .unwrap()
}

/// Every condition of a share, then the given step undone.
pub(super) fn ready(h: &RelayHost) {
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    // Its start thread is done before anything else happens (it reads every condition and
    // may start a publisher: a test that changes them next must not race it).
    h.join_starts();
    save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
}

fn settle() {
    std::thread::sleep(Duration::from_millis(80));
}

pub(super) fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn everything_off_by_default() {
    let (h, relay, _) = host();
    let s = h.settled_status();
    assert_eq!(s.settings, RelaySettings::default());
    assert!(!s.settings.enabled && s.settings.address.is_empty());
    assert_eq!(s.settings.groups, Selection::none());
    assert_eq!(s.publisher, Status::Off);
    assert!(!s.sign_in.signed_in && s.door.is_none() && s.preview.is_none());
    assert_eq!(
        s.blocked_by,
        [
            RelayBlock::TelemetryOff,
            RelayBlock::NotLive,
            RelayBlock::RelayOff,
            RelayBlock::NoAddress,
            RelayBlock::NoRoom,
            RelayBlock::NoGroups,
        ]
    );
    assert_eq!(s.groups.len(), 6);
    assert!(s.groups.iter().all(|g| !g.on && !g.sends));
    h.reconcile();
    assert!(!h.is_running());
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn all_conditions_start_and_each_missing_one_stops() {
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running(), "{:?}", h.settled_status().blocked_by);
    assert_eq!(relay.seen().spawned, 1);
    assert!(h.settled_status().blocked_by.is_empty());
    until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });

    // The truth table: each condition missing on its own means no publisher.
    type Undo = fn(&RelayHost);
    let cases: Vec<(&str, RelayBlock, Undo)> = vec![
        ("telemetry off", RelayBlock::TelemetryOff, |h| {
            h.set_telemetry_on(false)
        }),
        ("stream ended", RelayBlock::NotLive, |h| {
            h.feed(RelayFeed::Ended)
        }),
        ("relay off", RelayBlock::RelayOff, |h| {
            save(h, settings(false, RELAY, "alpha", ship()), None);
        }),
        ("no address", RelayBlock::NoAddress, |h| {
            save(h, settings(true, "", "alpha", ship()), None);
        }),
        ("no room", RelayBlock::NoRoom, |h| {
            save(h, settings(true, RELAY, "", ship()), None);
        }),
        ("no password", RelayBlock::NoDoor, |h| {
            save(h, settings(true, RELAY, "alpha", ship()), Some(""));
        }),
        ("signed out", RelayBlock::SignedOut, |h| {
            h.sign_out().unwrap();
        }),
        ("no groups", RelayBlock::NoGroups, |h| {
            save(h, settings(true, RELAY, "alpha", Selection::none()), None);
        }),
        ("only groups that send nothing", RelayBlock::NoGroups, |h| {
            let g = Selection::none()
                .with(Group::Crime)
                .with(Group::Contract)
                .with(Group::Flight);
            save(h, settings(true, RELAY, "alpha", g), None);
        }),
    ];
    for (name, block, undo) in cases {
        let (h, relay, _) = host();
        ready(&h);
        h.reconcile();
        assert!(h.is_running(), "{name}: ready");
        undo(&h);
        h.reconcile();
        settle();
        assert!(!h.is_running(), "{name}: still running");
        assert!(
            h.settled_status().blocked_by.contains(&block),
            "{name}: {:?}",
            h.settled_status().blocked_by
        );
        assert_eq!(h.settled_status().publisher, Status::Off, "{name}");
        // And from scratch, with only that condition missing, nothing ever starts.
        let (h2, relay2, _) = host();
        ready(&h2);
        undo(&h2);
        h2.reconcile();
        settle();
        assert!(!h2.is_running(), "{name}: started without it");
        assert_eq!(relay2.seen().spawned, 1, "{name}: only before the undo");
        drop(relay);
    }
}

/// A one-shot gate: once armed, the next [`Gate::pass`] reports that it was entered and
/// waits until released.
#[derive(Default)]
struct Gate(Mutex<Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>>);

impl Gate {
    /// Arms the gate: returns (entered, release).
    fn arm(&self) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *lock(&self.0) = Some((entered_tx, release_rx));
        (entered_rx, release_tx)
    }

    fn pass(&self) {
        let armed = lock(&self.0).take();
        if let Some((entered, release)) = armed {
            entered.send(()).unwrap();
            release.recv().unwrap();
        }
    }
}

/// A [`MemoryConfig`] whose next `load` (once armed) waits at a [`Gate`]: it holds a
/// reconcile between its read of the stream state and its start.
#[derive(Default)]
struct GatedConfig {
    inner: MemoryConfig,
    gate: Gate,
}

impl GatedConfig {
    fn arm(&self) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        self.gate.arm()
    }
}

impl RelayConfigStore for GatedConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        self.gate.pass();
        self.inner.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        self.inner.save(prefs)
    }
}

#[test]
fn a_stop_during_a_reconcile_in_flight_is_never_undone() {
    // A reconcile already past its look at the stream (a Link start thread, a settings save)
    // must not start a publisher after the stream ended or the switch went off meanwhile.
    type Stop = fn(&RelayHost);
    let stops: Vec<(&str, Option<Stop>)> = vec![
        ("nothing changed", None),
        ("stream ended", Some(|h| h.feed(RelayFeed::Ended))),
        ("telemetry off", Some(|h| h.note_telemetry_on(false))),
        ("app closing", Some(|h| h.shutdown())),
    ];
    for (name, stop) in stops {
        let relay = FakeRelay::default();
        let config = Arc::new(GatedConfig::default());
        let h = on(RelayDeps {
            config: config.clone(),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        });
        ready(&h);
        h.reconcile();
        assert!(h.is_running(), "{name}: ready");
        assert_eq!(relay.seen().spawned, 1, "{name}");
        // No publisher, every condition still holds: a reconcile now starts one.
        h.drop_publisher();
        let (entered, release) = config.arm();
        let me = h.clone();
        let in_flight = std::thread::spawn(move || me.reconcile());
        entered.recv().unwrap();
        // Nothing else can start one meanwhile (the start thread of `ready` is joined).
        let before = relay.seen().spawned;
        // The reconcile has seen the stream live and telemetry on; now the stop lands.
        if let Some(stop) = stop {
            stop(&h);
        }
        release.send(()).unwrap();
        in_flight.join().unwrap();
        if name == "nothing changed" {
            assert!(h.is_running(), "{name}: the gate itself stops nothing");
            assert_eq!(relay.seen().spawned, 2, "{name}");
            continue;
        }
        assert!(!h.is_running(), "{name}: started after the stop");
        assert_eq!(
            relay.seen().spawned,
            before,
            "{name}: no start after the stop"
        );
    }
}

#[test]
fn only_a_change_counts_as_an_input() {
    // The status poll and a stream that says "connected" again must not keep a reconcile in
    // flight reading again.
    let (h, _, _) = host();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let before = h.state().inputs;
    for _ in 0..3 {
        h.note_telemetry_on(true);
        h.feed(RelayFeed::Link(true));
    }
    assert_eq!(h.state().inputs, before);
    h.note_telemetry_on(false);
    assert_eq!(h.state().inputs, before + 1);
}

#[test]
fn shutdown_is_for_good() {
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    h.shutdown();
    assert!(!h.is_running());
    // Everything that would start sharing, after the app began to close.
    h.reconcile();
    h.feed(RelayFeed::Link(false));
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    h.set_telemetry_on(true);
    save(&h, settings(true, RELAY, "bravo", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    h.retry();
    assert!(!h.is_running(), "sharing started after shutdown");
    assert_eq!(relay.seen().spawned, 1);
}

/// Every condition of a share but the live stream.
fn ready_but_the_stream(h: &RelayHost) {
    h.note_telemetry_on(true);
    save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
}

#[test]
fn a_link_fed_after_its_stream_stopped_never_restarts_sharing() {
    // The stream's thread passed its session check with the game connected, then the stream
    // was stopped before its `Link(true)` reached the relay (the tap runs outside the
    // telemetry lock). That late link must not mark the stream live or start a publisher.
    let (h, relay, _) = host();
    ready_but_the_stream(&h);
    let tele = TelemetryHost::default();
    let (entered_tx, entered) = std::sync::mpsc::channel::<()>();
    let (release, release_rx) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(Some((entered_tx, release_rx)));
    let tap = h.tap();
    tele.set_relay_tap(Arc::new(move |stream, f| {
        if matches!(f, RelayFeed::Link(true)) {
            let armed = lock(&gate).take();
            if let Some((entered, release)) = armed {
                entered.send(()).unwrap();
                release.recv().unwrap();
            }
        }
        tap(stream, f)
    }));
    let sink = quiet();
    let session = tele.test_live_game(target(), &sink);
    let (t, sk) = (tele.clone(), sink.clone());
    let stream = std::thread::spawn(move || {
        t.test_forward(&sk, session, LiveEvent::Status(LinkStatus::Connected))
    });
    entered.recv().unwrap();
    // The stream stops (its task aborted, `Ended` fed) while its link is on the way.
    tele.stop();
    release.send(()).unwrap();
    assert!(stream.join().unwrap(), "the session check had passed");
    h.join_starts();
    assert!(!h.is_running(), "a late link restarted sharing");
    assert!(!h.settled_status().live);
    assert_eq!(relay.seen().spawned, 0);
}

#[test]
fn nothing_of_an_ended_stream_reaches_the_next_one() {
    let (h, relay, _) = host();
    ready_but_the_stream(&h);
    let tap = h.tap();
    tap(1, RelayFeed::Link(true));
    h.join_starts();
    assert!(h.is_running());
    tap(1, RelayFeed::Ended);
    assert!(!h.is_running());
    // Late inputs of stream 1 (and older): dropped, never kept for a later publisher.
    let frame = serde_json::json!({"vehicle": {"state": {"class_name": "RSI_Perseus"}}});
    for n in [0, 1] {
        tap(n, RelayFeed::Link(true));
        tap(n, RelayFeed::Link(false));
        tap(n, RelayFeed::Frame(Arc::new(frame.clone())));
        tap(
            n,
            RelayFeed::GameLog(
                serde_json::json!({"zone": {"text": "Area18"}}),
                serde_json::json!({"system": "Stanton"}),
            ),
        );
    }
    h.join_starts();
    assert!(!h.is_running());
    let s = h.settled_status();
    assert!(!s.live && s.preview.is_none());
    assert_eq!(relay.seen().spawned, 1);
    // The next stream shares again, without anything of the old one.
    tap(2, RelayFeed::Link(true));
    h.join_starts();
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 2);
    assert!(relay.seen().frames.is_empty() && relay.seen().signals.is_empty());
}

/// A [`MemoryConfig`] that, while `churn` is set, changes an input of `host` at every read:
/// a reconcile never sees a settled view.
#[derive(Default)]
struct ChurningConfig {
    inner: MemoryConfig,
    churn: AtomicBool,
    host: std::sync::OnceLock<RelayHost>,
}

impl RelayConfigStore for ChurningConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        if self.churn.load(Ordering::Relaxed)
            && let Some(h) = self.host.get()
        {
            h.state().inputs += 1;
        }
        self.inner.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        self.inner.save(prefs)
    }
}

#[test]
fn a_reconcile_whose_inputs_never_settle_ends_and_stops() {
    let relay = FakeRelay::default();
    let config = Arc::new(ChurningConfig::default());
    let h = on(RelayDeps {
        config: config.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    assert!(config.host.set(h.clone()).is_ok());
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    h.take_log();
    config.churn.store(true, Ordering::Relaxed);
    h.reconcile();
    assert!(!h.is_running(), "acted on a view that was never current");
    assert!(
        h.take_log()
            .iter()
            .any(|(l, m)| *l == LogLevel::Warn && m.contains("kept changing"))
    );
    config.churn.store(false, Ordering::Relaxed);
    h.reconcile();
    assert!(h.is_running(), "the next settled reconcile shares again");
}

#[test]
fn nothing_starts_unless_every_condition_holds_from_the_start() {
    // The same table, but the missing condition was never there: no publisher at all.
    type Build = fn(&RelayHost);
    let builds: Vec<(&str, Build)> = vec![
        ("telemetry off", |h| {
            h.feed(RelayFeed::Link(true));
            save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
        }),
        ("not live", |h| {
            h.note_telemetry_on(true);
            save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
        }),
        ("relay off", |h| {
            h.note_telemetry_on(true);
            h.feed(RelayFeed::Link(true));
            save(h, settings(false, RELAY, "alpha", ship()), Some(PASSWORD));
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
        }),
        ("no token", |h| {
            h.note_telemetry_on(true);
            h.feed(RelayFeed::Link(true));
            save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
        }),
        ("no door", |h| {
            h.note_telemetry_on(true);
            h.feed(RelayFeed::Link(true));
            save(h, settings(true, RELAY, "alpha", ship()), None);
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
        }),
        ("token of another relay", |h| {
            h.note_telemetry_on(true);
            h.feed(RelayFeed::Link(true));
            save(
                h,
                settings(false, "wss://other.example.org", "alpha", ship()),
                None,
            );
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
            save(h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
        }),
        ("no group", |h| {
            h.note_telemetry_on(true);
            h.feed(RelayFeed::Link(true));
            save(
                h,
                settings(true, RELAY, "alpha", Selection::none()),
                Some(PASSWORD),
            );
            h.paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
        }),
    ];
    for (name, build) in builds {
        let (h, relay, _) = host();
        build(&h);
        h.reconcile();
        settle();
        assert!(!h.is_running(), "{name}");
        assert_eq!(relay.seen().spawned, 0, "{name}");
    }
}

#[test]
fn a_short_link_loss_keeps_sharing_and_changes_go_to_the_running_publisher() {
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    h.feed(RelayFeed::Link(false));
    h.reconcile();
    assert!(h.is_running(), "within the grace time");
    h.feed(RelayFeed::Link(true));
    // A group switched on goes to the same publisher; no new connection.
    save(
        &h,
        settings(true, RELAY, "alpha", ship().with(Group::Pilot)),
        None,
    );
    assert_eq!(relay.seen().spawned, 1);
    assert!(relay.seen().selections.contains(&ship().with(Group::Pilot)));
    // Another room is another connection.
    save(&h, settings(true, RELAY, "bravo", ship()), Some(PASSWORD));
    assert_eq!(relay.seen().spawned, 2);
    h.shutdown();
    assert!(!h.is_running());
}

#[test]
fn live_frames_reach_the_publisher_and_the_preview_is_filtered() {
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    let frame = serde_json::json!({
        "player": {"handle": "Secret_Handle_X"},
        "actor": {"state": {"uec_balance": "15001986"}},
        "vehicle": {"id": 111222333444u64, "state": {"class_name": "RSI_Perseus_877605340580", "health": 0.75}}
    });
    h.feed(RelayFeed::Frame(Arc::new(frame.clone())));
    h.feed(RelayFeed::GameLog(
        serde_json::json!({"own_ship": {"display": "RSI Perseus"}, "zone": {"text": "Area18"}, "armistice": true}),
        serde_json::json!({"system": "Stanton"}),
    ));
    assert_eq!(relay.seen().frames, vec![frame]);
    let p = h.settled_status().preview.unwrap();
    assert_eq!(
        p.frame.unwrap(),
        serde_json::json!({"shared": ["ship"], "vehicle": {"state": {"class_name": "RSI_Perseus", "health": 0.75}}})
    );
    assert_eq!(
        p.signals.unwrap(),
        serde_json::json!({"own_ship": {"display": "RSI Perseus"}})
    );
    assert_eq!(p.session, None, "location is off");
    // The stream ends: the preview has nothing, the publisher is gone.
    h.feed(RelayFeed::Ended);
    assert!(!h.is_running());
    assert!(h.settled_status().preview.is_none());
}

#[test]
fn accept_join_turns_nothing_on_and_keeps_the_invite_only_in_the_keyring() {
    let (h, relay, _) = host();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    let link = join_link("https://relay.example.org", "alpha");
    let check = h.parse_link(&link);
    let j = check.join.unwrap();
    assert_eq!(
        (j.relay.as_str(), j.host.as_str(), j.room.as_str()),
        (ORIGIN, "relay.example.org", "alpha")
    );
    assert!(j.has_invite && j.sends.is_empty() && !j.signed_in && j.replaces.is_none());
    assert!(!format!("{j:?}").contains(INVITE));
    // Parsing changed nothing.
    assert_eq!(h.settled_status().settings, RelaySettings::default());

    let s = h.accept_join(&link).unwrap();
    assert!(!s.settings.enabled, "the switch stays off");
    assert_eq!(s.settings.groups, Selection::none(), "no group is chosen");
    assert_eq!(s.settings.address, ORIGIN);
    assert_eq!(s.settings.room, "alpha");
    assert_eq!(s.door, Some(RelayDoorKind::Invite));
    assert!(!s.sign_in.signed_in, "a link never signs in");
    assert!(s.blocked_by.contains(&RelayBlock::RelayOff));
    assert!(s.blocked_by.contains(&RelayBlock::NoGroups));
    let text = serde_json::to_string(&s).unwrap() + &format!("{s:?}");
    assert!(!text.contains(INVITE), "{text}");
    assert!(
        !h.take_log()
            .iter()
            .any(|(_, l)| l.contains(INVITE) || l.contains("alpha"))
    );
    settle();
    assert_eq!(relay.seen().spawned, 0);

    // With sharing already on and signed in, a link for another relay still sends nothing
    // there: the token stays with the relay it belongs to, the groups as they were.
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    assert_eq!(relay.seen().spawned, 1);
    let other = join_link("https://other.example.org", "bravo");
    let j = h.parse_link(&other).join.unwrap();
    assert_eq!(j.replaces.as_deref(), Some(ORIGIN));
    assert_eq!(j.sends, vec![Group::Ship]);
    assert!(j.turns_sharing_off);
    let s = h.accept_join(&other).unwrap();
    assert_eq!(s.settings.groups, ship());
    assert!(!s.settings.enabled, "another relay: sharing is turned off");
    assert!(!h.is_running());
    assert!(s.blocked_by.contains(&RelayBlock::SignedOut));
    assert_eq!(s.sign_in.token_relay.as_deref(), Some(ORIGIN));
    assert_eq!(relay.seen().spawned, 1);

    // A bad link changes nothing and says why.
    let r = h.parse_link("starorg-codex://relay/join?v=1&relay=http%3A%2F%2Fevil.example.org&room=a&invite=0123456789abcdef0123456789abcdef");
    assert_eq!(r.refused.unwrap().reason, "bad_relay");
    assert!(h.accept_join("https://relay.example.org/#room=a").is_err());
}

#[test]
fn a_join_link_for_another_room_on_the_same_relay_never_sends_there() {
    // Sharing on, signed in to this relay: a link for another room of it would otherwise
    // restart the publisher into that room at once. It turns sharing off instead.
    let (h, relay, _) = host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 1);
    let other_room = join_link("https://relay.example.org", "bravo");
    let j = h.parse_link(&other_room).join.unwrap();
    assert!(j.replaces.is_none(), "same relay");
    assert!(j.turns_sharing_off, "the dialog says sharing turns off");
    let s = h.accept_join(&other_room).unwrap();
    assert!(!s.settings.enabled);
    assert_eq!(s.settings.room, "bravo");
    assert_eq!(s.settings.groups, ship(), "the groups stay");
    assert!(s.sign_in.signed_in, "the sign-in stays");
    assert_eq!(s.door, Some(RelayDoorKind::Invite));
    assert_eq!(s.blocked_by, vec![RelayBlock::RelayOff]);
    assert!(!h.is_running());
    settle();
    assert_eq!(relay.seen().spawned, 1, "no publisher for the new room");
    let log: Vec<String> = h.take_log().into_iter().map(|(_, l)| l).collect();
    assert!(
        log.iter()
            .any(|l| l.contains("sharing was turned off until you turn it on")),
        "{log:?}"
    );
    // The user turns it on for the new room: only then is it shared there.
    save(&h, settings(true, RELAY, "bravo", ship()), None);
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 2);

    // The same relay and room again (a fresh invite): sharing stays as it is.
    let same = join_link("https://relay.example.org", "bravo");
    assert!(!h.parse_link(&same).join.unwrap().turns_sharing_off);
    assert!(h.accept_join(&same).unwrap().settings.enabled);

    // With sharing off, a link never turns anything off or on.
    save(&h, settings(false, RELAY, "bravo", ship()), None);
    let j = h.parse_link(&join_link("https://relay.example.org", "charlie"));
    assert!(!j.join.unwrap().turns_sharing_off);
}

/// A [`MemoryConfig`] whose saves fail while `fail` is set.
#[derive(Default)]
struct FlakyConfig {
    inner: MemoryConfig,
    fail: AtomicBool,
}

impl RelayConfigStore for FlakyConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        self.inner.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        if self.fail.load(Ordering::Relaxed) {
            return Err("disk full".into());
        }
        self.inner.save(prefs)
    }
}

#[test]
fn a_failed_save_still_leaves_the_publisher_matching_the_keyring() {
    let flaky_host = || {
        let relay = FakeRelay::default();
        let config = Arc::new(FlakyConfig::default());
        let h = on(RelayDeps {
            config: config.clone(),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        });
        ready(&h);
        h.reconcile();
        assert!(h.is_running());
        config.fail.store(true, Ordering::Relaxed);
        (h, relay)
    };
    // The password is removed, then config.toml cannot be saved: sharing stops anyway.
    let (h, relay) = flaky_host();
    let e = h
        .set_settings(RelaySettingsRequest {
            settings: settings(true, RELAY, "alpha", ship()),
            password: Some(String::new()),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(!h.is_running(), "still sharing without the room password");
    assert!(h.settled_status().blocked_by.contains(&RelayBlock::NoDoor));
    assert_eq!(relay.seen().spawned, 1);

    // A join link for the same room replaces the password with its invite, then the save
    // fails: the publisher does not stay on the old password.
    let (h, relay) = flaky_host();
    assert!(
        h.accept_join(&join_link("https://relay.example.org", "alpha"))
            .is_err()
    );
    assert_eq!(h.settled_status().door, Some(RelayDoorKind::Invite));
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 2, "the old password stayed in use");
}

/// A [`TokenStore`] that counts reads.
#[derive(Default)]
struct CountingStore {
    inner: crate::tokens::MemoryStore,
    gets: Mutex<u32>,
}

impl TokenStore for CountingStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        *lock(&self.gets) += 1;
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        self.inner.delete(slot)
    }
}

/// A [`TokenStore`] whose next room-password write and next token delete (each once armed)
/// are done, then wait at a [`Gate`]: the command that made them has not reconciled yet. Its
/// next read (once armed) waits before it reads: a keyring unlock prompt left open.
#[derive(Default)]
struct GatedStore {
    inner: crate::tokens::MemoryStore,
    set_door: Gate,
    delete_token: Gate,
    get: Gate,
}

impl TokenStore for GatedStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.get.pass();
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        let r = self.inner.set(slot, token);
        if slot == Slot::RelayDoor {
            self.set_door.pass();
        }
        r
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        let r = self.inner.delete(slot);
        if slot == Slot::RelayToken {
            self.delete_token.pass();
        }
        r
    }
}

/// A [`MemoryConfig`] whose next save (once armed) is done, then waits at a [`Gate`].
#[derive(Default)]
struct SaveGatedConfig {
    inner: MemoryConfig,
    gate: Gate,
}

impl RelayConfigStore for SaveGatedConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        self.inner.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        let r = self.inner.save(prefs);
        self.gate.pass();
        r
    }
}

/// A host over a [`GatedStore`] and a [`SaveGatedConfig`] whose publishers note any start
/// while the token is gone or sharing is off (`bad`).
fn gated_host() -> (
    RelayHost,
    FakeRelay,
    Arc<GatedStore>,
    Arc<SaveGatedConfig>,
    Arc<AtomicBool>,
) {
    let relay = FakeRelay::default();
    let tokens = Arc::new(GatedStore::default());
    let config = Arc::new(SaveGatedConfig::default());
    let bad = Arc::new(AtomicBool::new(false));
    let spawn = relay.spawn();
    let (t, c, b) = (tokens.clone(), config.clone(), bad.clone());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        config: config.clone(),
        spawn: Arc::new(move |cfg, token, sel| {
            let signed_out = t.inner.get(Slot::RelayToken).unwrap().is_none();
            let off = !c.inner.load().unwrap().enabled;
            if signed_out || off {
                b.store(true, Ordering::Relaxed);
            }
            spawn(cfg, token, sel)
        }),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    (h, relay, tokens, config, bad)
}

#[test]
fn a_reconcile_in_flight_never_starts_after_a_sign_out_or_sharing_off() {
    // A reconcile has read the settings and the token (all there) and is about to act; then
    // Sign out or Stop sharing writes, and is held before its own reconcile. The reconcile in
    // flight must not start a publisher on the token just deleted or with sharing just off.
    type Stop = fn(&RelayHost);
    let stops: Vec<(&str, Stop)> = vec![
        ("sign out", |h| {
            h.sign_out().unwrap();
        }),
        ("sharing off", |h| {
            save(h, settings(false, RELAY, "alpha", ship()), None);
        }),
    ];
    for (name, stop) in stops {
        let (h, relay, tokens, config, bad) = gated_host();
        ready(&h);
        h.reconcile();
        assert!(h.is_running(), "{name}: ready");
        h.drop_publisher();
        // The reconcile in flight: past its reads, before its act.
        let gate = Arc::new(Gate::default());
        let (evaluated, release_eval) = gate.arm();
        *lock(&h.inner.after_eval) = Some(Arc::new(move || gate.pass()));
        let me = h.clone();
        let in_flight = std::thread::spawn(move || me.reconcile());
        evaluated.recv().unwrap();
        *lock(&h.inner.after_eval) = None;
        // The stop, held right after its write.
        let (deleted, release_delete) = tokens.delete_token.arm();
        let (saved, release_save) = config.gate.arm();
        let me = h.clone();
        let stopping = std::thread::spawn(move || stop(&me));
        until(
            &format!("{name}: written or waiting for the reconcile"),
            || {
                deleted.try_recv().is_ok()
                    || saved.try_recv().is_ok()
                    || h.inner.waiting.load(Ordering::SeqCst) > 0
            },
        );
        release_eval.send(()).unwrap();
        in_flight.join().unwrap();
        // Let the write through whenever it comes (after the reconcile, with the fix).
        let _ = release_delete.send(());
        let _ = release_save.send(());
        stopping.join().unwrap();
        assert!(
            !bad.load(Ordering::Relaxed),
            "{name}: a publisher started after the stop was written"
        );
        assert!(!h.is_running(), "{name}: still running");
        drop(relay);
    }
}

#[test]
fn a_join_link_saved_late_never_undoes_a_stop_sharing() {
    // The join link of the room shared now is accepted; its invite goes to the keyring (slow,
    // it may prompt) while Stop sharing is saved. The link's copy of the settings, read
    // before, must not turn sharing back on.
    let (h, relay, tokens, config, _) = gated_host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let (written, release) = tokens.set_door.arm();
    let me = h.clone();
    let accept = std::thread::spawn(move || {
        me.accept_join(&join_link("https://relay.example.org", "alpha"))
    });
    written.recv().unwrap();
    let me = h.clone();
    let stop = std::thread::spawn(move || save(&me, settings(false, RELAY, "alpha", ship()), None));
    until("Stop sharing saved or waiting", || {
        !config.inner.load().unwrap().enabled || h.inner.waiting.load(Ordering::SeqCst) > 0
    });
    release.send(()).unwrap();
    accept.join().unwrap().unwrap();
    stop.join().unwrap();
    assert!(
        !config.inner.load().unwrap().enabled,
        "Stop sharing was undone"
    );
    assert!(!h.is_running(), "sharing again after Stop sharing");
    assert_eq!(h.settled_status().door, Some(RelayDoorKind::Invite));
    drop(relay);
}

#[test]
fn a_stop_never_waits_for_a_keyring_prompt_in_flight() {
    // Retry dropped the cached secrets; its reconcile now waits in the keyring's unlock prompt
    // (holding the reconciling lock). Stop sharing, Sign out, no group and Live telemetry off
    // stop the publisher at once anyway, and nothing restarts it once the prompt is answered.
    type Stop = fn(&RelayHost);
    let stops: Vec<(&str, Stop)> = vec![
        ("sharing off", |h| {
            save(h, settings(false, RELAY, "alpha", ship()), None);
        }),
        ("sign out", |h| {
            h.sign_out().unwrap();
        }),
        ("no group", |h| {
            save(h, settings(true, RELAY, "alpha", Selection::none()), None);
        }),
        ("password removed", |h| {
            save(h, settings(true, RELAY, "alpha", ship()), Some(""));
        }),
        ("telemetry off", |h| h.set_telemetry_on(false)),
    ];
    for (name, stop) in stops {
        let (h, relay, tokens, _, bad) = gated_host();
        ready(&h);
        h.reconcile();
        assert!(h.is_running(), "{name}: ready");
        let (prompt, answer) = tokens.get.arm();
        let me = h.clone();
        let retry = std::thread::spawn(move || me.retry());
        prompt.recv().unwrap();
        let me = h.clone();
        let stopping = std::thread::spawn(move || stop(&me));
        until(&format!("{name}: stopped while the prompt is open"), || {
            !h.is_running()
        });
        answer.send(()).unwrap();
        retry.join().unwrap();
        stopping.join().unwrap();
        assert!(!h.is_running(), "{name}: restarted");
        assert_eq!(relay.seen().spawned, 1, "{name}");
        assert!(!bad.load(Ordering::Relaxed), "{name}");
        assert_eq!(h.state().holds, 0, "{name}");
    }
}

#[test]
fn a_change_of_where_or_what_is_shared_never_waits_for_a_keyring_prompt_in_flight() {
    // As above, for the changes that move or narrow what is shared: the publisher stops at
    // once, before the wait, and never keeps sending under the old values while the prompt is
    // open. `restarts`: the new values hold every condition, so the publisher comes back.
    type Change = fn(&RelayHost);
    let changes: Vec<(&str, Change, bool)> = vec![
        (
            "address",
            |h| {
                save(
                    h,
                    settings(true, "wss://other.example.org", "alpha", ship()),
                    None,
                );
            },
            false,
        ),
        (
            "room",
            |h| {
                save(h, settings(true, RELAY, "bravo", ship()), None);
            },
            false,
        ),
        (
            "a group off",
            |h| {
                save(h, settings(true, RELAY, "alpha", ship()), None);
            },
            true,
        ),
        (
            "name in the room",
            |h| {
                let mut s = settings(true, RELAY, "alpha", ship().with(Group::Pilot));
                s.member_name = Some("Wingman".into());
                save(h, s, None);
            },
            true,
        ),
        (
            "new room password",
            |h| {
                save(
                    h,
                    settings(true, RELAY, "alpha", ship().with(Group::Pilot)),
                    Some("another-synthetic-pass"),
                );
            },
            true,
        ),
        (
            "join link to another room",
            |h| {
                h.accept_join(&join_link("https://relay.example.org", "bravo"))
                    .unwrap();
            },
            false,
        ),
        (
            "join link to this room",
            |h| {
                h.accept_join(&join_link("https://relay.example.org", "alpha"))
                    .unwrap();
            },
            true,
        ),
    ];
    for (name, change, restarts) in changes {
        let (h, relay, tokens, _, bad) = gated_host();
        ready(&h);
        // Two groups shared, so one can be turned off.
        save(
            &h,
            settings(true, RELAY, "alpha", ship().with(Group::Pilot)),
            None,
        );
        h.reconcile();
        assert!(h.is_running(), "{name}: ready");
        assert_eq!(relay.seen().spawned, 1, "{name}");
        let (prompt, answer) = tokens.get.arm();
        let me = h.clone();
        let retry = std::thread::spawn(move || me.retry());
        prompt.recv().unwrap();
        let me = h.clone();
        let changing = std::thread::spawn(move || change(&me));
        until(&format!("{name}: stopped while the prompt is open"), || {
            !h.is_running()
        });
        assert_eq!(
            relay.seen().spawned,
            1,
            "{name}: started while the prompt is open"
        );
        answer.send(()).unwrap();
        retry.join().unwrap();
        changing.join().unwrap();
        assert_eq!(h.is_running(), restarts, "{name}");
        assert_eq!(
            relay.seen().spawned,
            1 + u32::from(restarts),
            "{name}: started again on the new values only"
        );
        assert!(!bad.load(Ordering::Relaxed), "{name}");
        assert_eq!(h.state().holds, 0, "{name}");
    }
}

#[test]
fn the_end_of_the_grace_time_never_waits_for_a_keyring_prompt_in_flight() {
    let (h, relay, tokens, _, _) = gated_host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let (prompt, answer) = tokens.get.arm();
    let me = h.clone();
    let retry = std::thread::spawn(move || me.retry());
    prompt.recv().unwrap();
    // The link was lost longer ago than the grace time: the watcher stops it at once.
    {
        let mut s = h.state();
        s.live = false;
        s.lost_at = Some(
            Instant::now()
                .checked_sub(LINK_GRACE + Duration::from_secs(1))
                .expect("an instant before the grace time"),
        );
    }
    until("the grace time's stop while the prompt is open", || {
        !h.is_running()
    });
    answer.send(()).unwrap();
    retry.join().unwrap();
    assert!(!h.is_running(), "restarted on a link lost too long");
    assert_eq!(relay.seen().spawned, 1);
}

#[test]
fn the_status_poll_never_waits_for_a_keyring_prompt_in_flight() {
    let (h, _, tokens, _, _) = gated_host();
    ready(&h);
    h.reconcile();
    let (prompt, answer) = tokens.get.arm();
    let me = h.clone();
    let retry = std::thread::spawn(move || me.retry());
    prompt.recv().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let me = h.clone();
    let poll = std::thread::spawn(move || tx.send(me.status()).unwrap());
    let s = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the status waited for the keyring prompt");
    assert!(s.sign_in.checking, "the sign-in is being checked");
    assert!(!s.sign_in.signed_in);
    assert!(!s.blocked_by.contains(&RelayBlock::SignedOut));
    assert!(!s.blocked_by.contains(&RelayBlock::NoDoor));
    answer.send(()).unwrap();
    retry.join().unwrap();
    poll.join().unwrap();
    let s = h.settled_status();
    assert!(!s.sign_in.checking && s.sign_in.signed_in);
}

/// A [`TokenStore`] whose delete removes the entry, then fails (the keyring entry went, the
/// fallback file could not be removed).
#[derive(Default)]
struct HalfDeleteStore {
    inner: crate::tokens::MemoryStore,
}

impl TokenStore for HalfDeleteStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        self.inner.delete(slot)?;
        Err("token file: permission denied".into())
    }
}

#[test]
fn a_sign_out_that_fails_half_way_still_stops_on_the_token_gone() {
    let relay = FakeRelay::default();
    let h = on(RelayDeps {
        tokens: Arc::new(HalfDeleteStore::default()),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let e = h.sign_out().unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(!h.is_running(), "still sharing on a token no longer kept");
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in);
    assert!(s.blocked_by.contains(&RelayBlock::SignedOut));
    assert_eq!(relay.seen().spawned, 1);
}

/// A [`TokenStore`] whose deletes, while `refuse` is set, fail and keep the entry (a keyring
/// daemon that does not answer, then comes back with the token). Counts the deletes.
#[derive(Default)]
struct KeepingStore {
    inner: crate::tokens::MemoryStore,
    refuse: AtomicBool,
    deletes: std::sync::atomic::AtomicU32,
}

impl TokenStore for KeepingStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        self.deletes.fetch_add(1, Ordering::SeqCst);
        if self.refuse.load(Ordering::SeqCst) {
            return Err("keyring: platform failure: no reply".into());
        }
        self.inner.delete(slot)
    }
}

/// The keyring record of [`TOKEN`] for [`ORIGIN`], as the host keeps it.
fn token_record() -> String {
    serde_json::to_string(&TokenRecord {
        origin: ORIGIN.into(),
        token: TOKEN.into(),
    })
    .unwrap()
}

#[test]
fn a_sign_out_the_keyring_did_not_answer_is_never_undone() {
    let relay = FakeRelay::default();
    let config = Arc::new(MemoryConfig::default());
    let tokens = Arc::new(KeepingStore::default());
    let marks = Arc::new(MemorySignedOut::default());
    let start = || {
        on(RelayDeps {
            config: config.clone(),
            tokens: tokens.clone(),
            signed_out: marks.clone(),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        })
    };
    let h = start();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let kept = |t: &KeepingStore| t.inner.get(Slot::RelayToken).unwrap().is_some();

    // The keyring does not answer Sign out: said plainly, sharing stops all the same.
    tokens.refuse.store(true, Ordering::SeqCst);
    let e = h.sign_out().unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(e.message.contains("could not be removed"), "{}", e.message);
    assert!(!e.message.contains(TOKEN), "a secret in the error");
    assert!(!h.is_running());
    assert!(kept(&tokens), "the stand-in keyring kept it");
    assert!(
        h.take_log()
            .iter()
            .any(|(l, m)| *l == LogLevel::Warn && m.contains("could not be removed"))
    );

    // The keyring answers reads again, with the token: Retry reads it, and it is no sign-in.
    let deletes = tokens.deletes.load(Ordering::SeqCst);
    h.retry();
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in, "Retry undid the Sign out");
    assert!(s.blocked_by.contains(&RelayBlock::SignedOut));
    assert!(!h.is_running(), "sharing resumed on a token signed out of");
    assert!(
        tokens.deletes.load(Ordering::SeqCst) > deletes,
        "the removal was not tried again"
    );

    // The app starts again, the switch still on: still signed out, nothing shared.
    h.shutdown();
    let h = start();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    h.reconcile();
    assert!(
        !h.settled_status().sign_in.signed_in,
        "a restart undid the Sign out"
    );
    assert!(!h.is_running(), "sharing resumed after a restart");
    assert_eq!(relay.seen().spawned, 1);

    // The keyring answers deletes again: the next read removes it for good.
    tokens.refuse.store(false, Ordering::SeqCst);
    h.retry();
    assert!(!kept(&tokens), "the removal was not retried");

    // Only a new sign-in (or a pasted token) signs in again.
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    assert!(h.settled_status().sign_in.signed_in);
    // Signed in, not started.
    assert!(!h.is_running());
    save(&h, settings(true, RELAY, "alpha", ship()), None);
    assert!(h.is_running());
    assert!(!lock(&marks.0).iter().any(|m| m == ORIGIN || m == "*"));
}

#[test]
fn the_signed_out_marks_file_round_trips_and_a_broken_one_counts_as_signed_out() {
    let t = tempfile::tempdir().unwrap();
    let f = SignedOutFile {
        path: t.path().join("data").join("relay-signed-out.json"),
        backup: t.path().join("config").join("relay-signed-out.json"),
    };
    assert_eq!(f.load().unwrap(), Vec::<String>::new());
    f.save(&[ORIGIN.to_string()]).unwrap();
    assert_eq!(f.load().unwrap(), vec![ORIGIN.to_string()]);
    std::fs::write(&f.path, "{not json").unwrap();
    assert!(f.load().is_err());
    // A second copy that cannot be read counts the same.
    f.save(&[]).unwrap();
    std::fs::create_dir_all(f.backup.parent().unwrap()).unwrap();
    std::fs::write(&f.backup, "{not json").unwrap();
    assert!(f.load().is_err());
    // A host over marks that cannot be read: no kept token is a sign-in.
    struct Broken;
    impl SignedOutStore for Broken {
        fn load(&self) -> Result<Vec<String>, String> {
            Err("unreadable".into())
        }
        fn save(&self, _: &[String]) -> Result<(), String> {
            Err("read-only".into())
        }
    }
    let relay = FakeRelay::default();
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: Arc::new(Broken),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    save(&h, settings(false, RELAY, "alpha", ship()), None);
    tokens.set(Slot::RelayToken, &token_record()).unwrap();
    assert!(!h.settled_status().sign_in.signed_in);
    // A paste cannot clear marks it cannot save: an error, and still signed out.
    let e = h
        .paste_token(RelayTokenRequest {
            token: TOKEN.into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(!h.settled_status().sign_in.signed_in);
}

/// The marks file in a folder that can be read but not written (a read-only data folder),
/// the second copy in another folder.
#[cfg(unix)]
fn read_only_marks(t: &tempfile::TempDir) -> SignedOutFile {
    use std::os::unix::fs::PermissionsExt;
    let data = t.path().join("data");
    let f = SignedOutFile {
        path: data.join("relay-signed-out.json"),
        backup: t.path().join("config").join("relay-signed-out.json"),
    };
    f.save(&[]).unwrap();
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(f.save(&[]).is_err(), "the data folder is writable (root?)");
    f
}

#[cfg(unix)]
#[test]
fn a_sign_out_the_keyring_and_the_data_folder_both_refused_survives_a_restart() {
    let t = tempfile::tempdir().unwrap();
    let relay = FakeRelay::default();
    let config = Arc::new(MemoryConfig::default());
    let tokens = Arc::new(KeepingStore::default());
    let start = || {
        on(RelayDeps {
            config: config.clone(),
            tokens: tokens.clone(),
            signed_out: Arc::new(SignedOutFile {
                path: t.path().join("data").join("relay-signed-out.json"),
                backup: t.path().join("config").join("relay-signed-out.json"),
            }),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        })
    };
    let h = start();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let _ = read_only_marks(&t);
    tokens.refuse.store(true, Ordering::SeqCst);
    let e = h.sign_out().unwrap_err();
    // Kept in the second copy: the sign-out holds, so the promise is made.
    assert!(e.message.contains("will not be used"), "{}", e.message);
    assert!(!h.is_running());
    // The app starts again, the keyring still holds the token: never a sign-in.
    h.shutdown();
    let h = start();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    h.reconcile();
    assert!(
        !h.settled_status().sign_in.signed_in,
        "a restart undid the Sign out"
    );
    assert!(!h.is_running(), "sharing resumed after a restart");
    assert_eq!(relay.seen().spawned, 1);
    // A sign-in needs the first copy written again: refused while it cannot be.
    assert!(
        h.paste_token(RelayTokenRequest {
            token: TOKEN.into(),
        })
        .is_err()
    );
    assert!(!h.is_running());
    // The data folder is writable again: a new sign-in takes the relay out of both copies.
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            t.path().join("data"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    tokens.refuse.store(false, Ordering::SeqCst);
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    // Signed in, not started.
    assert!(!h.is_running());
    save(&h, settings(true, RELAY, "alpha", ship()), None);
    assert!(h.is_running());
    assert!(
        !t.path()
            .join("config")
            .join("relay-signed-out.json")
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn the_second_copy_keeps_sign_outs_only() {
    const X: &str = "https://other.example.org";
    let t = tempfile::tempdir().unwrap();
    let f = read_only_marks(&t);
    // A let-in is never kept by the second copy: what it names stays signed out.
    f.save_sign_out(&[
        ANY_RELAY.to_string(),
        format!("{LET_IN}{ORIGIN}"),
        X.to_string(),
    ])
    .unwrap();
    let m = f.load().unwrap();
    assert!(
        marked_out(&m, Some(ORIGIN)) && marked_out(&m, Some(X)),
        "{m:?}"
    );
    assert!(marked_out(&m, None));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        t.path().join("data"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
}

#[test]
fn the_marks_keep_every_other_relay_signed_out_when_one_signs_in_again() {
    const X: &str = "https://other.example.org";
    let mut marks = Vec::new();
    mark_out(&mut marks, X);
    assert!(marked_out(&marks, Some(X)) && !marked_out(&marks, Some(ORIGIN)));
    // Every relay: none let out, a relay not known too.
    mark_out(&mut marks, ANY_RELAY);
    assert!(marked_out(&marks, Some(ORIGIN)) && marked_out(&marks, None));
    // One signs in again: only that one is let out.
    mark_in(&mut marks, ORIGIN);
    assert!(!marked_out(&marks, Some(ORIGIN)));
    assert!(marked_out(&marks, Some(X)) && marked_out(&marks, None));
    assert!(marked_out(&marks, Some("https://third.example.org")));
    // Signed out of again: back in.
    mark_out(&mut marks, ORIGIN);
    assert!(marked_out(&marks, Some(ORIGIN)));
    // Without a mark for every relay, a sign-in just takes its own mark away.
    let mut marks = vec![X.to_string()];
    mark_in(&mut marks, ORIGIN);
    assert_eq!(marks, vec![X.to_string()]);
    mark_in(&mut marks, X);
    assert!(marks.is_empty());
}

/// Signed-out marks whose file cannot be read until it is written again.
#[derive(Default)]
struct UnreadableMarks {
    saved: Mutex<Option<Vec<String>>>,
}

impl SignedOutStore for UnreadableMarks {
    fn load(&self) -> Result<Vec<String>, String> {
        lock(&self.saved).clone().ok_or_else(|| "unreadable".into())
    }
    fn save(&self, origins: &[String]) -> Result<(), String> {
        *lock(&self.saved) = Some(origins.to_vec());
        Ok(())
    }
}

#[test]
fn a_sign_in_over_unreadable_marks_keeps_every_other_relay_signed_out() {
    const X: &str = "https://other.example.org";
    let relay = FakeRelay::default();
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let marks = Arc::new(UnreadableMarks::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    // The marks (which may have named X) cannot be read; the user signs in to this relay.
    ready(&h);
    h.reconcile();
    assert!(h.settled_status().sign_in.signed_in);
    assert!(h.is_running());
    let saved = lock(&marks.saved).clone().expect("written by the sign-in");
    assert!(
        saved.iter().any(|m| m == ANY_RELAY),
        "every other relay let in: {saved:?}"
    );
    // A keyring that held X's token through a Sign out the marks no longer name gives it back:
    // still signed out of X, and it is removed again.
    let x = RelayAddress::parse_setting(X).unwrap();
    let rec = serde_json::to_string(&TokenRecord {
        origin: x.origin().to_string(),
        token: TOKEN.into(),
    })
    .unwrap();
    tokens.set(Slot::RelayToken, &rec).unwrap();
    save(&h, settings(true, X, "alpha", ship()), Some(PASSWORD));
    h.retry();
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in, "X counted as signed in");
    assert!(s.sign_in.token_relay.is_none());
    assert!(
        tokens.get(Slot::RelayToken).unwrap().is_none(),
        "not removed again"
    );
    assert!(!h.is_running());
}

/// A host over the real keyring-or-file store, its keyring a stand-in
/// ([`crate::tokens::StandIn`]), with the relay ready and sharing.
fn over_keyring(
    there: bool,
    refuse: bool,
) -> (
    RelayHost,
    tempfile::TempDir,
    Arc<crate::tokens::KeyringOrFile>,
    Arc<MemorySignedOut>,
) {
    let t = tempfile::tempdir().unwrap();
    let store = Arc::new(crate::tokens::KeyringOrFile::with_keyring(
        t.path().join("starorg-tokens"),
        crate::tokens::StandIn::new(there, refuse),
    ));
    let marks = Arc::new(MemorySignedOut::default());
    let relay = FakeRelay::default();
    let h = on(RelayDeps {
        tokens: store.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    (h, t, store, marks)
}

#[test]
fn sign_out_without_any_keyring_service_is_done_and_marked() {
    let (h, _t, store, marks) = over_keyring(false, false);
    assert!(
        store.file_path(Slot::RelayToken).exists(),
        "kept in the file"
    );
    let s = h
        .sign_out()
        .expect("no keyring service: the file copy was all there was");
    assert!(!s.sign_in.signed_in);
    assert!(!h.is_running());
    assert!(!store.file_path(Slot::RelayToken).exists());
    assert!(lock(&marks.0).iter().any(|m| m == ORIGIN), "not marked");
}

#[test]
fn sign_out_over_a_refusing_keyring_is_an_error_removes_the_file_copy_and_is_marked() {
    let (h, _t, store, marks) = over_keyring(true, true);
    // A file copy from a run without a keyring, next to the keyring's.
    let p = store.file_path(Slot::RelayToken);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, token_record()).unwrap();
    let e = h.sign_out().unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(e.message.contains("could not be removed"), "{}", e.message);
    assert!(!e.message.contains(TOKEN), "a secret in the error");
    assert!(!h.is_running());
    assert!(!p.exists(), "the file copy was left behind");
    assert!(lock(&marks.0).iter().any(|m| m == ORIGIN), "not marked");
    // The keyring still holds it: never a sign-in.
    assert!(store.get(Slot::RelayToken).unwrap().is_some());
    h.retry();
    assert!(!h.settled_status().sign_in.signed_in);
    assert!(!h.is_running());
}

#[test]
fn the_status_poll_reads_the_keyring_once_not_every_second() {
    let relay = FakeRelay::default();
    let store = Arc::new(CountingStore::default());
    let h = on(RelayDeps {
        tokens: store.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let before = *lock(&store.gets);
    for _ in 0..10 {
        let s = h.settled_status();
        assert!(s.sign_in.signed_in);
        assert_eq!(s.door, Some(RelayDoorKind::Password));
    }
    assert_eq!(
        *lock(&store.gets),
        before,
        "the poll never opens the keyring"
    );
    // Writes go through the host, so the copy follows them without a read.
    assert!(!h.sign_out().unwrap().sign_in.signed_in);
    assert!(!h.settled_status().sign_in.signed_in);
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    assert!(h.settled_status().sign_in.signed_in);
    assert_eq!(*lock(&store.gets), before);
    // Retry reads it again, once per entry.
    h.retry();
    let after_retry = *lock(&store.gets);
    assert!(
        after_retry > before && after_retry <= before + 2,
        "{after_retry}"
    );
    h.status();
    assert_eq!(*lock(&store.gets), after_retry);
}

#[test]
fn secrets_stay_out_of_status_debug_log_and_config() {
    let t = tempfile::tempdir().unwrap();
    let dirs = starorg_core::appdirs::AppDirs::under(t.path());
    std::fs::create_dir_all(&dirs.config).unwrap();
    let relay = FakeRelay::default();
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = on(RelayDeps {
        config: Arc::new(TomlConfig(dirs.clone())),
        tokens: tokens.clone(),
        signed_out: Arc::new(MemorySignedOut::default()),
        spawn: relay.spawn(),
        auth: Arc::new(FakeAuth::default()),
        browser: Arc::new(|_| Ok(())),
    });
    // A new config.toml: the plugin is off until the user turns it on. In the slot the switch is
    // the package's (`the_relay_follows_its_slot`).
    #[cfg(not(feature = "relay-plugin"))]
    {
        assert!(!h.on());
        h.set_plugin(true).unwrap();
    }
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    h.accept_join(&join_link("https://relay.example.org", "alpha"))
        .unwrap();
    let s = h.settled_status();
    assert!(s.sign_in.signed_in);
    assert_eq!(s.sign_in.name.as_deref(), Some("Test Pilot"));
    assert_eq!(s.sign_in.expires, Some(4_102_444_800));
    let config = std::fs::read_to_string(dirs.config_toml()).unwrap();
    let mut texts = vec![
        serde_json::to_string(&s).unwrap(),
        format!("{s:?}"),
        format!("{:#?}", s.sign_in),
        config.clone(),
    ];
    texts.extend(h.take_log().into_iter().map(|(_, l)| l));
    let payload = TOKEN.split('.').nth(1).unwrap();
    for text in &texts {
        for secret in [TOKEN, payload, PASSWORD, INVITE] {
            assert!(
                !text.contains(secret),
                "a secret is in a saved or logged text"
            );
        }
    }
    assert!(
        config.contains("[relay]") && config.contains(ORIGIN),
        "{config}"
    );
    // The keyring has them, each with its relay.
    let (t, _) = tokens.get(Slot::RelayToken).unwrap().unwrap();
    assert!(t.contains(TOKEN) && t.contains(ORIGIN));
    let (d, _) = tokens.get(Slot::RelayDoor).unwrap().unwrap();
    assert!(d.contains(INVITE) && d.contains("alpha"));
    // Stopping keeps the sign-in; only Sign out removes the token.
    save(&h, settings(false, RELAY, "alpha", ship()), None);
    assert!(tokens.get(Slot::RelayToken).unwrap().is_some());
    assert!(h.settled_status().sign_in.signed_in);
    assert!(!h.sign_out().unwrap().sign_in.signed_in);
    assert!(tokens.get(Slot::RelayToken).unwrap().is_none());
}

#[test]
fn settings_are_checked_before_anything_is_saved() {
    let (h, _, _) = host();
    for (s, pw) in [
        (settings(true, "ws://relay.example.org", "a", ship()), None),
        (
            settings(true, "wss://relay.example.org/ws", "a", ship()),
            None,
        ),
        (settings(true, "relay.example.org", "a", ship()), None),
        (settings(true, RELAY, "a\u{202e}b", ship()), None),
        (settings(true, RELAY, &"a".repeat(33), ship()), None),
        (settings(true, "", "", ship()), Some(PASSWORD)),
    ] {
        let e = h
            .set_settings(RelaySettingsRequest {
                settings: s,
                password: pw.map(str::to_string),
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{}", e.message);
        assert!(!e.message.contains(PASSWORD));
    }
    assert_eq!(h.settled_status().settings, RelaySettings::default());
    // Spellings of one origin are saved as the origin.
    let s = save(
        &h,
        settings(false, " https://Relay.Example.org:443/ ", " alpha ", ship()),
        None,
    );
    assert_eq!(s.settings.address, ORIGIN);
    assert_eq!(s.settings.room, "alpha");
    assert_eq!(s.host.as_deref(), Some("relay.example.org"));
    // A member name follows the label rule.
    let mut x = settings(false, RELAY, "alpha", ship());
    x.member_name = Some("  ".into());
    assert_eq!(save(&h, x, None).settings.member_name, None);
}

#[test]
fn pasted_tokens_are_checked_and_bound_to_the_relay_in_settings() {
    let (h, _, _) = host();
    assert_eq!(
        h.paste_token(RelayTokenRequest {
            token: TOKEN.into()
        })
        .unwrap_err()
        .code,
        ErrorCode::Invalid,
        "no address yet"
    );
    save(&h, settings(false, RELAY, "alpha", ship()), None);
    for bad in ["", "abc", EXPIRED] {
        let e = h
            .paste_token(RelayTokenRequest { token: bad.into() })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid);
        assert!(!e.message.contains(EXPIRED));
    }
    let s = h
        .paste_token(RelayTokenRequest {
            token: format!("  Bearer {TOKEN}\n"),
        })
        .unwrap();
    assert!(s.sign_in.signed_in);
    assert_eq!(s.sign_in.token_relay.as_deref(), Some(ORIGIN));
    // Another address: the token is not for it.
    let s = save(
        &h,
        settings(false, "wss://other.example.org", "alpha", ship()),
        None,
    );
    assert!(!s.sign_in.signed_in);
    assert_eq!(s.sign_in.token_relay.as_deref(), Some(ORIGIN));
}

#[test]
fn browser_sign_in_opens_only_the_relays_login_page() {
    let relay = FakeRelay::default();
    let opened = Arc::new(Mutex::new(Vec::<String>::new()));
    let o = opened.clone();
    let h = on(RelayDeps {
        browser: Arc::new(move |u| {
            lock(&o).push(u.to_string());
            Ok(())
        }),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    assert_eq!(h.sign_in().unwrap_err().code, ErrorCode::Invalid);
    save(&h, settings(false, RELAY, "alpha", ship()), None);
    let s = h.sign_in().unwrap();
    assert!(s.sign_in.signed_in && !s.sign_in.in_progress);
    let urls = lock(&opened).clone();
    assert_eq!(urls.len(), 1);
    assert!(urls[0].starts_with("https://relay.example.org/auth/login?"));
    let log = h.take_log();
    assert!(
        log.iter()
            .any(|(_, l)| l.contains("signed in to relay.example.org"))
    );
    assert!(!log.iter().any(|(_, l)| l.contains(TOKEN)));
    // The Discord name stays out of Activity (diagnostics copy its last lines).
    assert!(
        !log.iter().any(|(_, l)| l.contains("Test Pilot")),
        "{log:?}"
    );
    // Sign out forgets it.
    assert!(!h.sign_out().unwrap().sign_in.signed_in);
}

/// A [`FakeAuth`] whose next sign-in or renewal (once armed) has its answer and then waits at
/// a [`Gate`]: the exchange is in flight.
#[derive(Default)]
struct GatedAuth {
    inner: FakeAuth,
    gate: Gate,
}

impl RelayAuth for GatedAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        let r = self.inner.sign_in(relay, open, cancel);
        self.gate.pass();
        r
    }

    fn refresh(&self, relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, String> {
        let r = self.inner.refresh(relay, token);
        self.gate.pass();
        r
    }
}

fn gated_auth_host() -> (
    RelayHost,
    FakeRelay,
    Arc<GatedAuth>,
    Arc<crate::tokens::MemoryStore>,
) {
    let relay = FakeRelay::default();
    let auth = Arc::new(GatedAuth::default());
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        auth: auth.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    (h, relay, auth, tokens)
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_in_flight_never_undoes_a_sign_out() {
    let (h, relay, auth, tokens) = gated_auth_host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let (epoch, addr, token) = {
        let s = h.state();
        let r = s.run.as_ref().unwrap();
        (r.epoch, r.relay.clone(), r.token.clone())
    };
    let (entered, release) = auth.gate.arm();
    let me = h.clone();
    let renewal = std::thread::spawn(move || me.renew(epoch, &addr, &token));
    entered.recv().unwrap();
    // The relay answered the renewal; Sign out lands before it is kept.
    h.sign_out().unwrap();
    release.send(()).unwrap();
    renewal.join().unwrap();
    assert!(
        tokens.get(Slot::RelayToken).unwrap().is_none(),
        "the renewal put the sign-in back"
    );
    h.retry();
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in);
    assert!(s.blocked_by.contains(&RelayBlock::SignedOut));
    assert!(!h.is_running());
    assert_eq!(
        relay.seen().tokens,
        0,
        "the renewed token went to no publisher"
    );
}

#[test]
fn a_sign_in_exchange_in_flight_never_undoes_a_sign_out() {
    let (h, relay, auth, tokens) = gated_auth_host();
    h.note_telemetry_on(true);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    let (entered, release) = auth.gate.arm();
    let me = h.clone();
    let sign_in = std::thread::spawn(move || me.sign_in());
    entered.recv().unwrap();
    h.sign_out().unwrap();
    release.send(()).unwrap();
    let e = sign_in.join().unwrap().unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);
    assert!(
        tokens.get(Slot::RelayToken).unwrap().is_none(),
        "the sign-in was kept after Sign out"
    );
    h.retry();
    assert!(!h.settled_status().sign_in.signed_in);
    assert_eq!(relay.seen().spawned, 0);
    // A sign-in with nothing in between is kept.
    assert!(h.sign_in().unwrap().sign_in.signed_in);
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn needs_sign_in_tries_one_renewal_then_asks() {
    // Renewal works: the new token goes to the running publisher.
    let (h, relay, auth) = host();
    ready(&h);
    h.reconcile();
    until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });
    relay.set_status(Status::NeedsSignIn);
    until("renewal", || *lock(&auth.refreshed) == 1);
    until("token passed on", || relay.seen().tokens == 1);
    until("renewal logged", || {
        h.status();
        h.take_log().iter().any(|(_, l)| l.contains("renewed"))
    });

    // Renewal fails: one try, then the user is asked.
    let relay = FakeRelay::default();
    let auth = Arc::new(FakeAuth {
        refresh_ok: false,
        ..FakeAuth::default()
    });
    let h = on(fake::deps(&relay, auth.clone()));
    ready(&h);
    h.reconcile();
    until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });
    relay.set_status(Status::NeedsSignIn);
    until("renewal", || *lock(&auth.refreshed) == 1);
    relay.set_status(Status::NeedsSignIn);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(*lock(&auth.refreshed), 1, "one try only");
    assert_eq!(h.settled_status().publisher, Status::NeedsSignIn);
    assert!(h.settled_status().sign_in.error.is_some());
    assert!(
        h.take_log()
            .iter()
            .any(|(_, l)| l.contains("sign in again"))
    );
}

/// A [`FakeAuth`] whose renewal notes whether a publisher of `host` still ran after the link's
/// grace time was over.
#[cfg(not(feature = "relay-plugin"))]
#[derive(Default)]
struct WatchingAuth {
    inner: FakeAuth,
    host: std::sync::OnceLock<RelayHost>,
    past_grace: AtomicBool,
}

#[cfg(not(feature = "relay-plugin"))]
impl RelayAuth for WatchingAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        self.inner.sign_in(relay, open, cancel)
    }

    fn refresh(&self, relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, String> {
        if let Some(h) = self.host.get() {
            let s = h.state();
            if s.run.is_some() && !s.live && s.lost_at.is_some_and(|t| t.elapsed() >= LINK_GRACE) {
                self.past_grace.store(true, Ordering::Relaxed);
            }
        }
        self.inner.refresh(relay, token)
    }
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn the_end_of_the_grace_time_stops_before_a_renewal_runs() {
    let relay = FakeRelay::default();
    let auth = Arc::new(WatchingAuth::default());
    let h = on(RelayDeps {
        auth: auth.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    assert!(auth.host.set(h.clone()).is_ok());
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    {
        // In one step for the watcher (it reads the publisher's status under the state lock):
        // the link was lost longer ago than the grace time, and the relay asks for a sign-in.
        let mut s = h.state();
        relay.set_status(Status::NeedsSignIn);
        s.live = false;
        s.lost_at = Some(
            Instant::now()
                .checked_sub(LINK_GRACE + Duration::from_secs(1))
                .expect("an instant before the grace time"),
        );
    }
    until("the grace time's stop", || !h.is_running());
    assert!(
        !auth.past_grace.load(Ordering::Relaxed),
        "a renewal ran with the publisher still up past the grace time"
    );
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_that_hangs_never_keeps_the_publisher_past_the_grace_time() {
    let (h, relay, auth, _) = gated_auth_host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    // The relay asks for a sign-in; the watcher's renewal reaches the relay and hangs there
    // (an HTTP request that takes its full timeout).
    let (entered, release) = auth.gate.arm();
    relay.set_status(Status::NeedsSignIn);
    entered.recv().unwrap();
    // Meanwhile the link was lost longer ago than the grace time.
    {
        let mut s = h.state();
        s.live = false;
        s.lost_at = Some(
            Instant::now()
                .checked_sub(LINK_GRACE + Duration::from_secs(1))
                .expect("an instant before the grace time"),
        );
    }
    until("the grace time's stop while the renewal hangs", || {
        !h.is_running()
    });
    release.send(()).unwrap();
}

#[test]
fn events_carry_the_publisher_status() {
    let (h, relay, _) = host();
    let got = Arc::new(Mutex::new(Vec::<RelayEvent>::new()));
    let g = got.clone();
    h.set_emitter(Arc::new(move |e| lock(&g).push(e)));
    ready(&h);
    h.reconcile();
    until("connected event", || {
        lock(&got)
            .iter()
            .any(|e| matches!(e.publisher, Status::Connected { .. }))
    });
    relay.set_status(Status::Refused {
        reason: "wrong room or password".into(),
    });
    until("refused event", || {
        lock(&got)
            .iter()
            .any(|e| matches!(e.publisher, Status::Refused { .. }))
    });
    assert!(
        h.take_log()
            .iter()
            .any(|(l, m)| *l == LogLevel::Warn && m.contains("refused"))
    );
    h.feed(RelayFeed::Ended);
    assert!(
        lock(&got)
            .iter()
            .any(|e| matches!(e.publisher, Status::Off))
    );
}

// -- the telemetry side: only the game's own live stream reaches the relay ----------------

fn quiet() -> Sink {
    Arc::new(|_| {})
}

fn target() -> ChannelRef {
    ChannelRef {
        install: "inst-test".into(),
        channel: "PTU".into(),
    }
}

#[test]
fn the_mock_stream_and_a_replay_are_never_published() {
    let (h, relay, _) = host();
    let tele = crate::contract::mock_telemetry::mock_host();
    tele.set_relay_tap(h.tap());
    // Everything but the live stream is ready.
    h.note_telemetry_on(true);
    save(
        &h,
        settings(true, RELAY, "alpha", ship().with(Group::Location)),
        Some(PASSWORD),
    );
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();

    tele.start_mock(target(), quiet());
    tele.set_gamelog(
        Some(crate::telemetry::GameLogSource::Mock),
        false,
        false,
        false,
    );
    std::thread::sleep(Duration::from_millis(600));
    assert!(!h.is_running(), "the mock is not the game");
    assert!(h.settled_status().preview.is_none());
    let name = tele.recordings()[0].name.clone();
    tele.start_replay(&name, quiet()).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    tele.stop();
    let seen = relay.seen();
    assert_eq!(seen.spawned, 0);
    assert!(seen.frames.is_empty() && seen.signals.is_empty() && seen.sessions.is_empty());
}

#[test]
fn the_games_own_stream_is_published_and_a_replay_ends_it() {
    let (h, relay, _) = host();
    let tele = TelemetryHost::default();
    tele.set_relay_tap(h.tap());
    h.note_telemetry_on(true);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();

    let sink = quiet();
    let session = tele.test_live_game(target(), &sink);
    assert!(tele.test_forward(&sink, session, LiveEvent::Status(LinkStatus::Connected)));
    until("started on the live link", || h.is_running());
    let schema = starorg_telemetry::mock::schema();
    let st = starorg_telemetry::mock::MockGame::default().state;
    let f = crate::telemetry::mock_frame(&schema, 2, 0.5, &st);
    assert!(tele.test_forward(&sink, session, LiveEvent::Frame(Box::new(f))));
    assert_eq!(relay.seen().frames.len(), 1);
    assert!(h.settled_status().preview.unwrap().frame.is_some());

    // A replay replaces the stream: sharing stops at once and nothing of it is fed.
    let rec = crate::contract::mock_telemetry::mock_host();
    rec.set_relay_tap(h.tap());
    let name = rec.recordings()[0].name.clone();
    rec.start_replay(&name, quiet()).unwrap();
    tele.stop();
    assert!(!h.is_running());
    std::thread::sleep(Duration::from_millis(300));
    rec.stop();
    assert_eq!(relay.seen().frames.len(), 1);
}

/// The server parts of a panel (`contract::server_values`) add nothing to what is shared: with
/// every group on and the log naming a shard, neither it nor its region is in what is sent.
#[test]
fn the_server_the_player_is_on_is_not_shared() {
    let (h, relay, _) = host();
    let b = crate::contract::mock::MockBackend::default();
    let tele = crate::contract::telemetry::TelemetryBackend::telemetry_host(&b);
    tele.set_relay_tap(h.tap());
    h.note_telemetry_on(true);
    let every = || Group::ALL.iter().fold(ship(), |s, g| s.with(*g));
    save(&h, settings(true, RELAY, "alpha", every()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    let (_log, session) = crate::contract::server_values::test_on_server(tele, "mock_mark9z_1_777");
    until("started on the live link", || h.is_running());
    let st = starorg_telemetry::mock::MockGame::default().state;
    let mut f = crate::telemetry::mock_frame(&starorg_telemetry::mock::schema(), 2, 0.5, &st);
    f.raw["game"]["debug"]["shard_id"] = json!("mock_mark9z_1_777");
    assert!(tele.test_forward(&quiet(), session, LiveEvent::Frame(Box::new(f))));
    until("the log's news", || !relay.seen().signals.is_empty());
    let seen = relay.seen();
    assert!(!seen.frames.is_empty());
    // The publisher is handed the frame as the game sent it; its filter makes what is sent.
    let sent: Vec<_> = seen
        .frames
        .iter()
        .map(|f| starorg_relay::frame_data(f, &every()).expect("a frame is sent"))
        .collect();
    let text = format!("{sent:?}{:?}{:?}", seen.signals, seen.sessions)
        + &format!("{:?}", h.settled_status().preview);
    for never in ["MARK9Z", "mark9z", "pc.", "server_values"] {
        assert!(!text.contains(never), "{never}: {text}");
    }
    tele.stop();
}

#[test]
fn gamelog_feed_carries_only_what_the_filter_reads() {
    let mut log = starorg_telemetry::gamelog::GameLog::new(true);
    for l in starorg_telemetry::gamelog::mock::session_lines(1_700_000_000_000, true) {
        log.fold_line(&l);
    }
    log.end_poll(1_700_000_000_000);
    let view = log.view("game_log", true, 0);
    let (signals, session) = gamelog_feed(&view);
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    for k in keys(&signals) {
        assert!(
            ["own_ship", "zone", "armistice"].contains(&k.as_str()),
            "{k}"
        );
    }
    assert!(keys(&session).iter().all(|k| k == "system"));
    if let Some(o) = signals.get("own_ship") {
        assert_eq!(keys(o), ["display"]);
    }
    // No handle of anyone the log names.
    let text = serde_json::to_string(&(signals, session)).unwrap();
    for p in view
        .people
        .iter()
        .flat_map(|p| serde_json::to_value(p).ok())
    {
        if let Some(list) = p.get("items").and_then(Value::as_array) {
            for person in list {
                if let Some(h) = person.get("handle").and_then(Value::as_str) {
                    assert!(!text.contains(h), "{h}");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Sign out's marks, its messages, and the renewal thread
// ---------------------------------------------------------------------------------------

pub(super) const OTHER: &str = "https://other.example.org";

/// The keyring record of [`TOKEN`] for the relay at `address`.
fn token_record_for(address: &str) -> String {
    let r = RelayAddress::parse_setting(address).unwrap();
    serde_json::to_string(&TokenRecord {
        origin: r.origin().to_string(),
        token: TOKEN.into(),
    })
    .unwrap()
}

pub(super) fn origin_of(address: &str) -> String {
    RelayAddress::parse_setting(address)
        .unwrap()
        .origin()
        .to_string()
}

/// A locked keyring as [`crate::tokens::KeyringOrFile`] sees it while `locked`: a read is
/// refused and reads as nothing, a delete is refused and keeps the entry.
#[derive(Default)]
struct LockedStore {
    inner: crate::tokens::MemoryStore,
    locked: AtomicBool,
}

impl TokenStore for LockedStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        if self.locked.load(Ordering::SeqCst) {
            return Ok(None);
        }
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err("keyring: the item is locked (synthetic)".into());
        }
        self.inner.delete(slot)
    }
}

#[test]
fn a_sign_out_over_a_token_whose_relay_was_never_read_is_never_undone() {
    let relay = FakeRelay::default();
    let tokens = Arc::new(LockedStore::default());
    let marks = Arc::new(MemorySignedOut::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    // The keyring holds a token for another relay; Settings name this one; the keyring is
    // locked, so the status reads nothing.
    tokens
        .inner
        .set(Slot::RelayToken, &token_record_for(OTHER))
        .unwrap();
    tokens.locked.store(true, Ordering::SeqCst);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    assert!(!h.settled_status().sign_in.signed_in);
    let e = h.sign_out().unwrap_err();
    assert!(!e.message.contains(TOKEN), "a secret in the error");
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    // Unlocked, Retry, Settings now name the other relay, every condition there.
    tokens.locked.store(false, Ordering::SeqCst);
    h.retry();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let s = save(&h, settings(true, OTHER, "alpha", ship()), Some(PASSWORD));
    assert!(!s.sign_in.signed_in, "Sign out undone for the other relay");
    assert!(!h.settled_status().sign_in.signed_in);
    assert!(!h.is_running(), "sharing on a token signed out of");
    assert_eq!(relay.seen().spawned, 0);
    assert!(
        tokens.inner.get(Slot::RelayToken).unwrap().is_none(),
        "not removed once the keyring answered"
    );
}

#[test]
fn a_sign_out_over_an_unread_token_removes_every_let_in() {
    let relay = FakeRelay::default();
    let tokens = Arc::new(LockedStore::default());
    // An earlier Sign out marked every relay; the other relay was signed in to again since.
    let marks = Arc::new(MemorySignedOut(Mutex::new(vec![
        ANY_RELAY.to_string(),
        format!("{LET_IN}{}", origin_of(OTHER)),
    ])));
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    // The keyring holds the other relay's token, is locked (reads as nothing, refuses the
    // delete), and Settings name this relay.
    tokens
        .inner
        .set(Slot::RelayToken, &token_record_for(OTHER))
        .unwrap();
    tokens.locked.store(true, Ordering::SeqCst);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    assert!(!h.settled_status().sign_in.signed_in);
    assert!(h.sign_out().is_err());
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    assert!(
        !m.iter().any(|m| m.starts_with(LET_IN)),
        "a let-in survived: {m:?}"
    );
    // Unlocked, Retry, Settings switched to the other relay, every condition there.
    tokens.locked.store(false, Ordering::SeqCst);
    h.retry();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let s = save(&h, settings(true, OTHER, "alpha", ship()), Some(PASSWORD));
    assert!(!s.sign_in.signed_in, "Sign out undone for the let-in relay");
    assert!(!h.is_running(), "sharing on a token signed out of");
    assert_eq!(relay.seen().spawned, 0);
}

/// A keyring that counts as absent for now (no session bus): reads as nothing, and a delete
/// answers done, while what it holds (another session's keyring) stays.
#[derive(Default)]
struct AbsentKeyring {
    inner: crate::tokens::MemoryStore,
    absent: AtomicBool,
}

impl TokenStore for AbsentKeyring {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        if self.absent.load(Ordering::SeqCst) {
            return Ok(None);
        }
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        if self.absent.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.inner.delete(slot)
    }
}

#[test]
fn a_sign_out_whose_token_read_as_nothing_removes_every_let_in() {
    let relay = FakeRelay::default();
    let tokens = Arc::new(AbsentKeyring::default());
    // An earlier Sign out marked every relay; the other relay was signed in to again since.
    let marks = Arc::new(MemorySignedOut(Mutex::new(vec![
        ANY_RELAY.to_string(),
        format!("{LET_IN}{}", origin_of(OTHER)),
    ])));
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    // The keyring holds the other relay's token but counts as absent: the status reads
    // nothing, and the delete answers done.
    tokens
        .inner
        .set(Slot::RelayToken, &token_record_for(OTHER))
        .unwrap();
    tokens.absent.store(true, Ordering::SeqCst);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    assert!(!h.settled_status().sign_in.signed_in);
    h.sign_out().unwrap();
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    assert!(
        !m.iter().any(|m| m.starts_with(LET_IN)),
        "a let-in survived: {m:?}"
    );
    // The keyring answers again, Retry, Settings switched to the other relay, every
    // condition there.
    tokens.absent.store(false, Ordering::SeqCst);
    h.retry();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let s = save(&h, settings(true, OTHER, "alpha", ship()), Some(PASSWORD));
    assert!(!s.sign_in.signed_in, "Sign out undone for the let-in relay");
    assert!(!h.is_running(), "sharing on a token signed out of");
    assert_eq!(relay.seen().spawned, 0);
}

/// A keyring for [`crate::tokens::KeyringOrFile`] that does not answer while `quiet` and
/// counts as absent then (no session bus: every call fails as "no keyring service"), while
/// what it holds stays for when it answers again.
#[derive(Default)]
struct QuietKeyring {
    kept: Mutex<Vec<(Slot, String)>>,
    quiet: AtomicBool,
}

impl QuietKeyring {
    fn no_service() -> keyring::Error {
        keyring::Error::PlatformFailure("no session bus (synthetic)".into())
    }
}

impl crate::tokens::Keyring for QuietKeyring {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        if self.quiet.load(Ordering::SeqCst) {
            return Err(Self::no_service());
        }
        lock(&self.kept)
            .iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, v)| v.clone())
            .ok_or(keyring::Error::NoEntry)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        if self.quiet.load(Ordering::SeqCst) {
            return Err(Self::no_service());
        }
        let mut kept = lock(&self.kept);
        kept.retain(|(s, _)| *s != slot);
        kept.push((slot, secret.to_string()));
        Ok(())
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        if self.quiet.load(Ordering::SeqCst) {
            return Err(Self::no_service());
        }
        lock(&self.kept).retain(|(s, _)| *s != slot);
        Ok(())
    }
    fn absent(&self, err: &keyring::Error) -> bool {
        self.quiet.load(Ordering::SeqCst) && matches!(err, keyring::Error::PlatformFailure(_))
    }
}

#[test]
fn a_sign_out_over_a_token_read_from_the_file_removes_every_let_in() {
    let relay = FakeRelay::default();
    let t = tempfile::tempdir().unwrap();
    let keyring = Arc::new(QuietKeyring::default());
    let store = Arc::new(crate::tokens::KeyringOrFile::with_keyring(
        t.path().join("starorg-tokens"),
        keyring.clone(),
    ));
    // The keyring holds the other relay's token but does not answer (counted absent); the
    // file holds this relay's. Both relays were let in since a mark for every relay.
    crate::tokens::Keyring::set(&*keyring, Slot::RelayToken, &token_record_for(OTHER)).unwrap();
    keyring.quiet.store(true, Ordering::SeqCst);
    let p = store.file_path(Slot::RelayToken);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, token_record_for(RELAY)).unwrap();
    let marks = Arc::new(MemorySignedOut(Mutex::new(vec![
        ANY_RELAY.to_string(),
        format!("{LET_IN}{}", origin_of(OTHER)),
        format!("{LET_IN}{}", origin_of(RELAY)),
    ])));
    let h = on(RelayDeps {
        tokens: store.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    assert!(
        h.settled_status().sign_in.signed_in,
        "the file's token is a sign-in"
    );
    // The delete answers done: the keyring counts as absent, the file is removed.
    h.sign_out().expect("a clean sign-out");
    assert!(!p.exists());
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    assert!(
        !m.iter().any(|m| m.starts_with(LET_IN)),
        "a let-in survived: {m:?}"
    );
    // The keyring answers again, Retry, Settings switched to the other relay, every
    // condition there.
    keyring.quiet.store(false, Ordering::SeqCst);
    h.retry();
    h.note_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let s = save(&h, settings(true, OTHER, "alpha", ship()), Some(PASSWORD));
    assert!(!s.sign_in.signed_in, "Sign out undone for the let-in relay");
    assert!(!h.is_running(), "sharing on a token signed out of");
    assert_eq!(relay.seen().spawned, 0);
    assert!(
        crate::tokens::Keyring::get(&*keyring, Slot::RelayToken).is_err(),
        "not removed once the keyring answered"
    );
}

#[test]
fn without_a_keyring_a_sign_in_after_a_sign_out_lets_its_relay_in_again() {
    let (h, _t, store, marks) = over_keyring(false, false);
    h.sign_out().expect("the file copy was all there was");
    assert!(!h.is_running());
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    assert!(m.iter().any(|m| m == ORIGIN), "{m:?}");
    // A new sign-in, kept in the file again: this relay is let in, the others stay out.
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    assert!(store.file_path(Slot::RelayToken).exists());
    let m = lock(&marks.0).clone();
    assert!(!m.iter().any(|m| m == ORIGIN), "{m:?}");
    assert!(m.contains(&format!("{LET_IN}{ORIGIN}")), "{m:?}");
    assert!(h.settled_status().sign_in.signed_in);
    // A restart reads it from the file: still a sign-in.
    h.retry();
    assert!(h.settled_status().sign_in.signed_in);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.reconcile();
    assert!(h.is_running(), "sharing again after the new sign-in");
    // And signs out cleanly again.
    h.sign_out().expect("signed out again");
    assert!(!h.is_running());
    assert!(!store.file_path(Slot::RelayToken).exists());
    assert!(!h.settled_status().sign_in.signed_in);
}

/// A [`crate::tokens::MemoryStore`] that notes the signed-out marks at each token delete.
struct MarksAtDelete {
    inner: crate::tokens::MemoryStore,
    marks: Arc<MemorySignedOut>,
    seen: Mutex<Vec<Vec<String>>>,
}

impl TokenStore for MarksAtDelete {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        if slot == Slot::RelayToken {
            lock(&self.seen).push(lock(&self.marks.0).clone());
        }
        self.inner.delete(slot)
    }
}

fn marks_at_delete_host(
    config: Arc<MemoryConfig>,
    tokens: Option<Arc<MarksAtDelete>>,
) -> (RelayHost, Arc<MarksAtDelete>, Arc<MemorySignedOut>) {
    let relay = FakeRelay::default();
    let tokens = tokens.unwrap_or_else(|| {
        Arc::new(MarksAtDelete {
            inner: crate::tokens::MemoryStore::default(),
            marks: Arc::new(MemorySignedOut::default()),
            seen: Mutex::default(),
        })
    });
    let marks = tokens.marks.clone();
    let h = on(RelayDeps {
        config,
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    (h, tokens, marks)
}

#[test]
fn sign_out_before_the_token_was_read_marks_every_relay_before_the_delete() {
    // Signed in; the app starts again and Sign out comes before anything read the token.
    let config = Arc::new(MemoryConfig::default());
    let (h, tokens, _) = marks_at_delete_host(config.clone(), None);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    h.shutdown();
    let (h, tokens, marks) = marks_at_delete_host(config, Some(tokens));
    h.sign_out().unwrap();
    let at = lock(&tokens.seen).last().cloned().expect("deleted");
    assert!(at.iter().any(|m| m == ANY_RELAY), "{at:?}");
    assert!(lock(&marks.0).iter().any(|m| m == ANY_RELAY));

    // Sign out right after Retry over a keyring that refuses the read and the delete.
    let relay = FakeRelay::default();
    let tokens = Arc::new(LockedStore::default());
    let marks = Arc::new(MemorySignedOut::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    tokens.locked.store(true, Ordering::SeqCst);
    h.retry();
    assert!(h.sign_out().is_err());
    let m = lock(&marks.0).clone();
    assert!(m.iter().any(|m| m == ANY_RELAY), "{m:?}");
}

#[test]
fn sign_out_marks_the_relay_of_the_kept_token_and_the_one_in_settings() {
    let (h, tokens, marks) = marks_at_delete_host(Arc::default(), None);
    tokens
        .inner
        .set(Slot::RelayToken, &token_record_for(OTHER))
        .unwrap();
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    // The status reads the token: it is for the other relay.
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in);
    assert_eq!(
        s.sign_in.token_relay.as_deref(),
        Some(origin_of(OTHER).as_str())
    );
    h.sign_out().unwrap();
    let at = lock(&tokens.seen).last().cloned().expect("deleted");
    for m in [&at, &*lock(&marks.0)] {
        assert!(m.contains(&origin_of(OTHER)), "{m:?}");
        assert!(m.contains(&origin_of(RELAY)), "{m:?}");
        assert!(!m.iter().any(|m| m == ANY_RELAY), "{m:?}");
    }
}

/// Signed-out marks that count their saves.
#[derive(Default)]
pub(super) struct CountingMarks {
    pub(super) inner: MemorySignedOut,
    pub(super) saves: std::sync::atomic::AtomicU32,
}

impl SignedOutStore for CountingMarks {
    fn load(&self) -> Result<Vec<String>, String> {
        self.inner.load()
    }
    fn save(&self, origins: &[String]) -> Result<(), String> {
        self.saves.fetch_add(1, Ordering::SeqCst);
        self.inner.save(origins)
    }
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_leaves_the_signed_out_marks_as_they_are() {
    let relay = FakeRelay::default();
    let marks = Arc::new(CountingMarks::default());
    let h = on(RelayDeps {
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    // Another relay signed out of (and so every relay but this one, let in again).
    *lock(&marks.inner.0) = vec![
        origin_of(OTHER),
        ANY_RELAY.to_string(),
        format!("{LET_IN}{}", origin_of(RELAY)),
    ];
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let before = lock(&marks.inner.0).clone();
    let saves = marks.saves.load(Ordering::SeqCst);
    let (epoch, addr, token) = {
        let s = h.state();
        let r = s.run.as_ref().unwrap();
        (r.epoch, r.relay.clone(), r.token.clone())
    };
    h.renew(epoch, &addr, &token);
    assert!(
        h.take_log().iter().any(|(_, l)| l.contains("renewed")),
        "not renewed"
    );
    assert_eq!(*lock(&marks.inner.0), before);
    assert_eq!(marks.saves.load(Ordering::SeqCst), saves, "marks written");
}

/// Signed-out marks that can be read but never saved (a read-only data folder).
#[derive(Default)]
struct ReadOnlyMarks(MemorySignedOut);

impl SignedOutStore for ReadOnlyMarks {
    fn load(&self) -> Result<Vec<String>, String> {
        self.0.load()
    }
    fn save(&self, _: &[String]) -> Result<(), String> {
        Err("read-only (synthetic)".into())
    }
}

#[test]
fn a_sign_out_whose_mark_cannot_be_saved_says_what_it_means() {
    // The token is gone as far as this session can tell, but nothing marks the sign-out: a
    // keyring the session cannot reach may hold it. No success without the mark.
    let relay = FakeRelay::default();
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: Arc::new(ReadOnlyMarks::default()),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    let e = h.sign_out().unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(e.message.contains("could not be saved"), "{}", e.message);
    assert!(e.message.contains("sign out again"), "{}", e.message);
    assert!(!e.message.contains(TOKEN), "a secret in the error");
    assert!(!h.settled_status().sign_in.signed_in);
    assert!(!h.is_running());
    assert!(tokens.get(Slot::RelayToken).unwrap().is_none());

    // The keyring keeps it and the mark cannot be saved: no promise that it is never used.
    let relay = FakeRelay::default();
    let tokens = Arc::new(KeepingStore::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: Arc::new(ReadOnlyMarks::default()),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    tokens.refuse.store(true, Ordering::SeqCst);
    let e = h.sign_out().unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(!e.message.contains("will not be used"), "{}", e.message);
    assert!(e.message.contains("restarts"), "{}", e.message);
    assert!(e.message.contains("by hand"), "{}", e.message);
    assert!(!e.message.contains(TOKEN), "a secret in the error");
    assert!(!h.is_running());
}

/// Signed-out marks whose reads fail while `fail` is set (a file another process holds).
#[derive(Default)]
struct FlakyMarks {
    inner: MemorySignedOut,
    fail: AtomicBool,
}

impl SignedOutStore for FlakyMarks {
    fn load(&self) -> Result<Vec<String>, String> {
        if self.fail.load(Ordering::SeqCst) {
            return Err("sharing violation (synthetic)".into());
        }
        self.inner.load()
    }
    fn save(&self, origins: &[String]) -> Result<(), String> {
        self.inner.save(origins)
    }
}

#[test]
fn marks_that_cannot_be_read_ignore_the_token_and_leave_it() {
    let relay = FakeRelay::default();
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let marks = Arc::new(FlakyMarks::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    tokens.set(Slot::RelayToken, &token_record()).unwrap();
    marks.fail.store(true, Ordering::SeqCst);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    assert!(
        !h.settled_status().sign_in.signed_in,
        "used over unreadable marks"
    );
    assert!(
        tokens.get(Slot::RelayToken).unwrap().is_some(),
        "a valid sign-in removed over a read error"
    );
    // The marks can be read again (and name nothing): the sign-in is there.
    marks.fail.store(false, Ordering::SeqCst);
    assert!(h.settled_status().sign_in.signed_in);
}

#[test]
fn a_failing_removal_is_tried_again_at_retry_not_at_each_status_poll() {
    let relay = FakeRelay::default();
    let tokens = Arc::new(KeepingStore::default());
    let marks = Arc::new(MemorySignedOut(Mutex::new(vec![ORIGIN.to_string()])));
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        signed_out: marks,
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    tokens.inner.set(Slot::RelayToken, &token_record()).unwrap();
    tokens.refuse.store(true, Ordering::SeqCst);
    save(&h, settings(true, RELAY, "alpha", ship()), Some(PASSWORD));
    for _ in 0..3 {
        assert!(!h.settled_status().sign_in.signed_in);
    }
    assert_eq!(
        tokens.deletes.load(Ordering::SeqCst),
        1,
        "a delete per poll"
    );
    h.retry();
    assert!(!h.settled_status().sign_in.signed_in);
    assert_eq!(
        tokens.deletes.load(Ordering::SeqCst),
        2,
        "not tried at Retry"
    );
}

/// The same account as [`TOKEN`], another signature: a renewed token.
pub(super) const RENEWED: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMDAwMDAwMDAwMDAwMDAwMDEiLCJuYW1lIjoiVGVzdCBQaWxvdCIsImlhdCI6MSwiZXhwIjo0MTAyNDQ0ODAwLCJhdXRoIjoxLCJ0eXAiOiJjbGllbnQifQ.c3ludGhldGljLXJlbmV3ZWQ";

/// A renewal that returns [`RENEWED`] (or fails, `ok: false`) and then waits at a [`Gate`]
/// (once armed): its answer is on the way.
#[cfg(not(feature = "relay-plugin"))]
struct RenewAuth {
    gate: Gate,
    ok: bool,
    refreshed: std::sync::atomic::AtomicU32,
}

#[cfg(not(feature = "relay-plugin"))]
impl RenewAuth {
    fn new(ok: bool) -> Arc<Self> {
        Arc::new(Self {
            gate: Gate::default(),
            ok,
            refreshed: Default::default(),
        })
    }
}

#[cfg(not(feature = "relay-plugin"))]
impl RelayAuth for RenewAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        FakeAuth::default().sign_in(relay, open, cancel)
    }

    fn refresh(&self, relay: &RelayAddress, _token: &ClientToken) -> Result<TokenGrant, String> {
        self.refreshed.fetch_add(1, Ordering::SeqCst);
        self.gate.pass();
        if !self.ok {
            return Err("synthetic: the relay refused the renewal".into());
        }
        Ok(TokenGrant {
            token: ClientToken::parse(RENEWED).unwrap().for_relay(relay),
            exp: 4_102_444_800,
            refresh_until: 4_102_444_800,
            id: "100000000000000001".into(),
            name: "Test Pilot".into(),
        })
    }
}

#[cfg(not(feature = "relay-plugin"))]
fn renew_host(
    ok: bool,
) -> (
    RelayHost,
    FakeRelay,
    Arc<RenewAuth>,
    Arc<crate::tokens::MemoryStore>,
) {
    let relay = FakeRelay::default();
    let auth = RenewAuth::new(ok);
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        auth: auth.clone(),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    (h, relay, auth, tokens)
}

pub(super) fn running(h: &RelayHost) -> (u64, RelayAddress, ClientToken) {
    let s = h.state();
    let r = s.run.as_ref().expect("a publisher");
    (r.epoch, r.relay.clone(), r.token.clone())
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_that_outlives_its_publisher_reaches_the_next_one() {
    let (h, relay, auth, tokens) = renew_host(true);
    let (epoch, addr, token) = running(&h);
    let (entered, release) = auth.gate.arm();
    let me = h.clone();
    let renewal = std::thread::spawn(move || me.renew(epoch, &addr, &token));
    entered.recv().unwrap();
    // A settings change restarts the publisher meanwhile, on the token kept (the old one).
    save(&h, settings(true, RELAY, "beta", ship()), Some(PASSWORD));
    let (next, addr, _) = running(&h);
    assert_ne!(next, epoch, "not restarted");
    release.send(()).unwrap();
    renewal.join().unwrap();
    let renewed = ClientToken::parse(RENEWED).unwrap().for_relay(&addr);
    let kept = tokens.get(Slot::RelayToken).unwrap().unwrap().0;
    assert!(kept.contains(RENEWED), "the renewal was not kept");
    let (epoch, _, now) = running(&h);
    assert_eq!(epoch, next);
    assert!(now == renewed, "the running publisher keeps the old token");
    assert_eq!(relay.seen().tokens, 1);
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_sends_nothing_once_its_publisher_is_gone() {
    let (h, _relay, auth, _) = renew_host(true);
    let (epoch, addr, token) = running(&h);
    h.sign_out().unwrap();
    h.renew(epoch, &addr, &token);
    assert_eq!(
        auth.refreshed.load(Ordering::SeqCst),
        0,
        "a request after Sign out"
    );
    let (h, _relay, auth, _) = renew_host(true);
    let (epoch, addr, token) = running(&h);
    h.drop_publisher();
    h.renew(epoch, &addr, &token);
    assert_eq!(
        auth.refreshed.load(Ordering::SeqCst),
        0,
        "a request after the stop"
    );
    assert!(!h.state().renewing);
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_failing_after_sign_out_leaves_the_card_signed_out() {
    let (h, _relay, auth, _) = renew_host(false);
    let (epoch, addr, token) = running(&h);
    let (entered, release) = auth.gate.arm();
    let me = h.clone();
    let renewal = std::thread::spawn(move || me.renew(epoch, &addr, &token));
    entered.recv().unwrap();
    h.sign_out().unwrap();
    h.take_log();
    release.send(()).unwrap();
    renewal.join().unwrap();
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in);
    assert_eq!(s.sign_in.error, None, "an error on a signed-out card");
    assert!(
        !h.take_log()
            .iter()
            .any(|(l, m)| *l == LogLevel::Warn || m.contains("sign in again")),
        "a warning on a signed-out card"
    );
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn never_two_renewals_at_once() {
    let (h, relay, auth, _) = renew_host(true);
    until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });
    // A renewal of an earlier publisher is still on its way.
    h.state().renewing = true;
    relay.set_status(Status::NeedsSignIn);
    until("seen", || {
        h.settled_status().publisher == Status::NeedsSignIn
    });
    assert_eq!(h.inner.renews.load(Ordering::SeqCst), 0, "a second renewal");
    assert!(!h.state().refresh_tried, "its one try used up");
    // That one is done: the next ask renews.
    h.state().renewing = false;
    relay.set_status(Status::NeedsSignIn);
    until("renewal", || auth.refreshed.load(Ordering::SeqCst) == 1);
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_renewal_kept_during_a_reconcile_reaches_the_publisher_it_starts() {
    let (h, _relay, auth, tokens) = renew_host(true);
    let (epoch, addr, token) = running(&h);
    let (entered, release) = auth.gate.arm();
    let me = h.clone();
    let renewal = std::thread::spawn(move || me.renew(epoch, &addr, &token));
    entered.recv().unwrap();
    // A settings change restarts the publisher; its reconcile reads the keyring (the old
    // token), and the renewal is kept right after that read, before it acts.
    let pending = Mutex::new(Some((release, renewal)));
    *lock(&h.inner.after_eval) = Some(Arc::new(move || {
        if let Some((release, renewal)) = lock(&pending).take() {
            release.send(()).unwrap();
            renewal.join().unwrap();
        }
    }));
    save(&h, settings(true, RELAY, "beta", ship()), Some(PASSWORD));
    *lock(&h.inner.after_eval) = None;
    let kept = tokens.get(Slot::RelayToken).unwrap().unwrap().0;
    assert!(kept.contains(RENEWED), "the renewal was not kept");
    let (next, addr, now) = running(&h);
    assert_ne!(next, epoch, "not restarted");
    assert!(
        now == ClientToken::parse(RENEWED).unwrap().for_relay(&addr),
        "the new publisher runs on the token replaced by the renewal"
    );
}

#[test]
#[cfg(not(feature = "relay-plugin"))]
fn a_sign_in_ask_during_another_renewal_is_renewed_once_that_one_is_done() {
    let (h, relay, auth, _) = renew_host(true);
    until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });
    // A renewal of an earlier publisher is on its way when this one asks (once: an edge).
    h.state().renewing = true;
    relay.set_status(Status::NeedsSignIn);
    until("seen", || {
        h.settled_status().publisher == Status::NeedsSignIn
    });
    assert_eq!(h.inner.renews.load(Ordering::SeqCst), 0, "a second renewal");
    assert!(
        !h.take_log()
            .iter()
            .any(|(_, l)| l.contains("sign in again")),
        "the user asked while the renewal waits"
    );
    // That one is done; the publisher asks nothing more: its own ask is renewed all the same.
    h.state().renewing = false;
    until("the waiting ask renewed", || {
        auth.refreshed.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn a_commands_answer_is_never_checking_because_a_poll_held_the_secrets() {
    let (h, _relay, _) = host();
    ready(&h);
    h.reconcile();
    // A status poll holds the secrets (a cached read) just when the command answers.
    let (held_tx, held) = std::sync::mpsc::channel();
    let (done_tx, done) = std::sync::mpsc::channel::<()>();
    let me = h.clone();
    let poll = std::thread::spawn(move || {
        let _c = lock(&me.inner.secrets);
        held_tx.send(()).unwrap();
        let _ = done.recv_timeout(Duration::from_millis(150));
    });
    held.recv().unwrap();
    // Sharing off: a save that writes config.toml only (no keyring read before the answer).
    let s = save(&h, settings(false, RELAY, "alpha", ship()), None);
    let _ = done_tx.send(());
    poll.join().unwrap();
    assert!(!s.sign_in.checking, "the command answered 'checking'");
    assert!(s.sign_in.signed_in);
    assert_eq!(s.door, Some(RelayDoorKind::Password));
}

#[test]
fn a_publisher_whose_watcher_cannot_start_is_never_made() {
    let (h, relay, _) = host();
    h.inner.no_watcher.store(true, Ordering::SeqCst);
    ready(&h);
    h.reconcile();
    assert_eq!(relay.seen().spawned, 0, "a publisher made unwatched");
    assert!(!h.is_running(), "a publisher runs unwatched");
    assert_eq!(h.settled_status().publisher, Status::Off);
    let log = h.take_log();
    assert!(
        log.iter()
            .any(|(l, m)| *l == LogLevel::Warn && m.contains("could not start the thread")),
        "{log:?}"
    );
    assert!(
        !log.iter().any(|(_, m)| m.contains("sharing with")),
        "logged as shared: {log:?}"
    );
    // Any reconcile tries again: once the thread can start, it shares, watched.
    h.reconcile();
    assert_eq!(relay.seen().spawned, 0);
    h.inner.no_watcher.store(false, Ordering::SeqCst);
    h.retry();
    assert!(h.is_running());
    assert_eq!(relay.seen().spawned, 1);
}

/// A client token of another account than [`TOKEN`] (synthetic, expires in 2100).
pub(super) const OTHER_ACCOUNT: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIyMDAwMDAwMDAwMDAwMDAwMDIiLCJuYW1lIjoiT3RoZXIgUGlsb3QiLCJpYXQiOjEsImV4cCI6NDEwMjQ0NDgwMCwiYXV0aCI6MSwidHlwIjoiY2xpZW50In0.c3ludGhldGljLW90aGVyLWFjY291bnQ";

#[test]
fn a_token_of_another_account_never_waits_behind_a_keyring_prompt_with_the_old_one_sending() {
    let (h, relay, tokens, _, _) = gated_host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    // The next keyring read is held in its unlock prompt; a token of another account is
    // pasted meanwhile.
    lock(&h.inner.secrets).token = None;
    let (prompt, answer) = tokens.get.arm();
    let me = h.clone();
    let paste = std::thread::spawn(move || {
        me.paste_token(RelayTokenRequest {
            token: OTHER_ACCOUNT.into(),
        })
    });
    prompt.recv().unwrap();
    assert!(
        !h.is_running(),
        "still sending as the old account behind the keyring prompt"
    );
    answer.send(()).unwrap();
    paste.join().unwrap().unwrap();
    let (_, addr, now) = running(&h);
    assert!(now == ClientToken::parse(OTHER_ACCOUNT).unwrap().for_relay(&addr));
    // A token of the same account keeps the publisher (no restart).
    let spawned = relay.seen().spawned;
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    let before = relay.seen().spawned;
    assert!(before > spawned, "another account again: restarted");
    h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    assert_eq!(relay.seen().spawned, before, "same account: restarted");
    assert!(h.is_running());
}

#[test]
fn another_account_pasted_during_a_reconcile_in_a_keyring_prompt_never_starts_the_old_one() {
    // No publisher runs; a reconcile is in flight, held in its keyring unlock prompt with the
    // old account's token about to be read. Another account's token is pasted meanwhile: the
    // reconcile must not start a publisher as the old account before the new token is written.
    let relay = FakeRelay::default();
    let tokens = Arc::new(GatedStore::default());
    let started: Arc<Mutex<Vec<ClientToken>>> = Arc::default();
    let spawn = relay.spawn();
    let seen = started.clone();
    let h = on(RelayDeps {
        tokens: tokens.clone(),
        spawn: Arc::new(move |cfg, token: ClientToken, sel| {
            lock(&seen).push(token.clone());
            spawn(cfg, token, sel)
        }),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    ready(&h);
    h.drop_publisher();
    lock(&started).clear();
    lock(&h.inner.secrets).token = None;
    let (prompt, answer) = tokens.get.arm();
    let me = h.clone();
    let in_flight = std::thread::spawn(move || me.reconcile());
    prompt.recv().unwrap();
    assert!(!h.is_running());
    let me = h.clone();
    let paste = std::thread::spawn(move || {
        me.paste_token(RelayTokenRequest {
            token: OTHER_ACCOUNT.into(),
        })
    });
    until("the paste waiting for the reconcile", || {
        h.inner.waiting.load(Ordering::SeqCst) > 0
    });
    answer.send(()).unwrap();
    in_flight.join().unwrap();
    paste.join().unwrap().unwrap();
    let (_, addr, now) = running(&h);
    let other = ClientToken::parse(OTHER_ACCOUNT).unwrap().for_relay(&addr);
    assert!(now == other, "not running as the pasted account");
    let started = lock(&started);
    assert!(
        started.iter().all(|t| *t == other),
        "a publisher started as the old account behind the keyring prompt"
    );
    assert_eq!(started.len(), 1);
}

#[test]
fn racing_live_telemetry_switches_end_as_the_switch_is_saved() {
    let (h, _relay, _) = host();
    ready(&h);
    h.reconcile();
    assert!(h.is_running());
    // A configure that saved "on" reads it back; a configure that saves "off" lands meanwhile.
    let saved_on = Arc::new(AtomicBool::new(true));
    let (read_tx, read) = std::sync::mpsc::channel();
    let (go_tx, go) = std::sync::mpsc::channel::<()>();
    let (me, cfg) = (h.clone(), saved_on.clone());
    let on = std::thread::spawn(move || {
        me.sync_telemetry_on(|| {
            let v = cfg.load(Ordering::SeqCst);
            read_tx.send(()).unwrap();
            go.recv().unwrap();
            v
        })
    });
    read.recv().unwrap();
    saved_on.store(false, Ordering::SeqCst);
    let (me, cfg) = (h.clone(), saved_on.clone());
    let off = std::thread::spawn(move || me.sync_telemetry_on(|| cfg.load(Ordering::SeqCst)));
    settle();
    go_tx.send(()).unwrap();
    on.join().unwrap();
    off.join().unwrap();
    assert!(!h.state().telemetry_on, "on, with the switch saved off");
    assert!(!h.is_running());
}

/// A relay that comes and goes: each kind of line once, then one count per window.
#[test]
fn a_flapping_relay_gives_a_summary_not_a_flood() {
    let mut l = LinkLines::default();
    let t = Instant::now();
    let s = Duration::from_secs;
    let mut lines = 0;
    for i in 0..60 {
        let at = t + s(i * 30);
        lines += u32::from(l.flush(at, false).is_some());
        lines += u32::from(l.note(LinkLine::Connected, "relay.example.org", at));
        lines += u32::from(l.note(LinkLine::Lost, "relay.example.org", at));
    }
    // Half an hour: the first two, and a summary at 10 and at 20 minutes.
    assert_eq!(lines, 4);
    let last = l.flush(t + s(1800), true).unwrap();
    assert!(
        last.contains("relay.example.org") && last.contains("connected 20"),
        "{last}"
    );
    assert!(l.flush(t + s(1800), true).is_none());
    // A quiet window starts over, and another relay is not counted with this one.
    assert!(l.note(LinkLine::Lost, "relay.example.org", t + s(1800)));
    assert!(l.flush(t + s(2500), false).is_none());
    assert!(l.note(LinkLine::Lost, "relay.example.org", t + s(2500)));
    assert!(l.note(LinkLine::Lost, "other.example.net", t + s(2501)));

    // The same through the host, up to the summary at the stop.
    let (h, relay, _) = host();
    ready(&h);
    settle();
    relay.seen().close_code = Some(1001);
    for i in 0..8u32 {
        relay.set_status(if i % 2 == 0 {
            Status::Unreachable {
                reason: format!("CANARY {i}"),
                retry_in_s: 1,
            }
        } else {
            Status::Connected {
                room: "alpha".into(),
                member: None,
                members: None,
            }
        });
        let end = Instant::now() + s(5);
        while h.settled_status().publisher != relay.status_now() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    save(&h, settings(false, RELAY, "alpha", ship()), None);
    let log: Vec<String> = h.take_log().into_iter().map(|(_, l)| l).collect();
    let n = |w: &str| log.iter().filter(|l| l.contains(w)).count();
    assert_eq!(n("connected to relay.example.org"), 1, "{log:?}");
    assert_eq!(n("closed the connection (code 1001)"), 1, "{log:?}");
    assert_eq!(n("connected 3 and lost 3 more times"), 1, "{log:?}");
    assert_eq!(n("CANARY"), 0, "{log:?}");
}

mod team;

/// Stop from a cockpit: only the switch changes. It works over an address that cannot be read,
/// and keeps what was saved after the cockpit last read the settings.
#[test]
fn stop_sharing_changes_the_switch_only() {
    let relay = FakeRelay::default();
    let config = Arc::new(MemoryConfig::default());
    let mut deps = fake::deps(&relay, Arc::new(FakeAuth::default()));
    deps.config = config.clone();
    let h = on(deps);
    ready(&h);
    let mut p = config.load().unwrap();
    assert!(p.enabled);
    p.address = "not an address".into();
    p.room = "another-room".into();
    p.team = true;
    config.save(&p).unwrap();
    h.stop_sharing().unwrap();
    let after = config.load().unwrap();
    assert!(!after.sharing());
    assert_eq!(after, p.switched(false));
    assert!(!h.is_running());
    // Again: nothing to do, nothing written.
    h.stop_sharing().unwrap();
    assert_eq!(config.load().unwrap(), after);
}
