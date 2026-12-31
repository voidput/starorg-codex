//! What the Plugins list, the audit and the diagnostics say of the relay in its slot: the cases
//! of the built-in relay's row (`plugins/relay/tests.rs`). The relay host is the app's own over
//! stand-ins for the connection, the keyring and the settings; the plugin is a quiet one.

use starorg_relay::{Mode, Status as S};

use super::*;
use crate::contract::relay::{RelayBackend, RelayLinkRequest, RelayStatus};
use crate::contract::types::{CmdResult, TokenStoreKind};
use crate::relay::RelayDeps;
use crate::relay::fake::{self, FakeAuth, FakeRelay, TOKEN};
use crate::telemetry::RelayFeed;
use crate::tokens::{DeleteError, Slot, TokenStore};

const RELAY: &str = "wss://relay.example.org";
const PASSWORD: &str = "CANARY-room-pass-4711";
const ROOM: &str = "CANARY-room";
const MEMBER: &str = "CANARY-member";
const IDLE: &str = "Not sharing. Nothing is sent";
const SHARING: &str = "Sharing with relay.example.org: ship, pilot";

/// The plugin installed and on, with the game's stream on.
fn on(deps: RelayDeps) -> RelayApp {
    let dir = tempfile::tempdir().unwrap();
    let a = app_around(RelayHost::in_slot(deps, true), RELAY_SLOTS, dir);
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.game_streams();
    a
}

fn fakes() -> (RelayApp, FakeRelay) {
    let relay = FakeRelay::default();
    let a = on(fake::deps(&relay, Arc::new(FakeAuth::default())));
    (a, relay)
}

fn settings(enabled: bool) -> RelaySettings {
    RelaySettings {
        enabled,
        address: RELAY.into(),
        room: ROOM.into(),
        member_name: Some(MEMBER.into()),
        groups: Selection::none().with(Group::Ship).with(Group::Pilot),
        team: false,
        ..RelaySettings::default()
    }
}

impl RelayApp {
    fn game_streams(&self) {
        self.relay.note_telemetry_on(true);
        self.relay.feed(RelayFeed::Link(true));
        self.relay.join_starts();
    }
    fn save(&self, settings: RelaySettings, password: Option<&str>) {
        self.relay
            .set_settings(RelaySettingsRequest {
                settings,
                password: password.map(str::to_owned),
            })
            .unwrap();
    }
    fn sign_in(&self) {
        let token = TOKEN.into();
        self.relay.paste_token(RelayTokenRequest { token }).unwrap();
    }
    fn set_up(&self) {
        self.save(settings(false), Some(PASSWORD));
        self.sign_in();
    }
    fn start_sharing(&self, on: bool) {
        let settings = RelaySettings {
            enabled: on,
            ..self.relay.settled_status().settings
        };
        self.save(settings, None);
    }
    fn line(&self) -> String {
        self.row().activity.unwrap_or_default()
    }
    fn reads(&self, want: &str) {
        until(want, || self.line().contains(want));
    }
    fn end(self) {
        self.relay.shutdown();
        self.app.rt.shutdown();
    }
}

#[test]
fn the_rows_line_follows_start_and_stop_sharing() {
    let (a, relay) = fakes();
    a.set_up();
    assert_eq!(a.row().state, PluginStateInfo::Running);
    assert_eq!(a.line(), IDLE);
    assert_eq!(relay.seen().spawned, 0, "set up is not started");
    a.start_sharing(true);
    until("shared", || a.line() == SHARING);
    assert_eq!(relay.seen().spawned, 1);
    // Stop sharing: the sign-in, the password and the choices stay.
    a.start_sharing(false);
    until("not shared", || a.line() == IDLE);
    let st = a.relay.settled_status();
    assert!(!a.relay.is_running() && st.sign_in.signed_in && st.door.is_some());
    // Sign out switches sharing off: signing in later starts nothing.
    a.start_sharing(true);
    a.reads(SHARING);
    a.relay.sign_out().unwrap();
    a.reads(IDLE);
    a.sign_in();
    a.game_streams();
    a.relay.sign_in().unwrap();
    assert_eq!((a.line().as_str(), relay.seen().spawned), (IDLE, 2));
    // The plugin's own switch while sharing: stopped by the time it answers.
    a.start_sharing(true);
    a.reads(SHARING);
    a.switch(false);
    assert!(!a.relay.is_running() && !a.row().enabled);
    a.game_streams();
    assert_eq!(relay.seen().spawned, 3);
    a.end();
}

/// Passes of the plugin host, and Live telemetry going off and on, start nothing the user did
/// not start, and take up again what they did.
#[test]
fn the_plugin_host_never_starts_a_share() {
    let (a, relay) = fakes();
    a.set_up();
    let telemetry = |on: bool| {
        let host = a.app.rt.host();
        host.set_enabled(TELEMETRY_ID, on, true);
        a.relay.set_telemetry_on(on);
        host.refresh();
        host.retry(RELAY_ID);
        host.sync();
        a.relay.join_starts();
    };
    for on in [false, true, false, true] {
        telemetry(on);
    }
    until("open again", || a.relay.on());
    a.game_streams();
    a.reads(IDLE);
    assert_eq!(relay.seen().spawned, 0);
    a.start_sharing(true);
    a.reads(SHARING);
    telemetry(false);
    until("it waits", || {
        matches!(a.row().state, PluginStateInfo::Waiting { .. })
    });
    assert!(!a.relay.is_running());
    telemetry(true);
    until("open again", || a.relay.on());
    a.game_streams();
    a.reads(SHARING);
    assert_eq!(relay.seen().spawned, 2);
    // The game's stream ends: the line says what it waits for.
    a.relay.feed(RelayFeed::Ended);
    a.reads("waiting for Live telemetry");
    assert!(!a.relay.is_running());
    a.end();
}

#[test]
fn the_rows_line_follows_the_connection() {
    let (a, relay) = fakes();
    a.set_up();
    a.start_sharing(true);
    a.reads(SHARING);
    let reason = || "CANARY-reason".to_string();
    for (status, says) in [
        (S::Connecting, "connecting to relay.example.org"),
        (S::Waiting, "to let you in"),
        (S::Replaced, "another connection of your account took over"),
        (S::NeedsSignIn, "sign in again"),
        (S::Refused { reason: reason() }, "refused the connection"),
        (
            S::Unreachable {
                reason: reason(),
                retry_in_s: 4,
            },
            "cannot reach relay.example.org",
        ),
    ] {
        relay.set_status(status);
        a.reads(says);
        assert!(!a.line().contains("CANARY"));
    }
    // And back: "refused" while data goes out again would be wrong.
    relay.set_status(S::Connected {
        room: ROOM.into(),
        member: Some(MEMBER.into()),
        members: None,
    });
    until("shared again", || a.line() == SHARING);
    a.end();
}

/// Screens read the status all the time; the row must not miss a change because of it.
#[test]
fn a_status_read_at_the_same_moment_does_not_leave_the_line_behind() {
    let (a, _relay) = fakes();
    a.set_up();
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while !stop.load(Ordering::SeqCst) {
                    a.relay.status();
                    std::thread::sleep(Duration::from_micros(200));
                }
            });
        }
        // The readers end also when a wait below fails.
        struct Ends<'a>(&'a AtomicBool);
        impl Drop for Ends<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _ends = Ends(&stop);
        for _ in 0..40 {
            a.start_sharing(true);
            until("shared", || a.line() == SHARING);
            a.relay.sign_out().unwrap();
            until("not shared", || a.line() == IDLE);
            a.sign_in();
        }
    });
    a.end();
}

/// No secret, room, name or word of the relay anywhere the plugin host shows or keeps.
#[test]
fn the_row_the_audit_and_the_diagnostics_name_nobody() {
    let (a, relay) = fakes();
    a.set_up();
    a.start_sharing(true);
    a.reads(SHARING);
    let mut text = String::new();
    let mut add = || {
        let host = a.app.rt.host();
        text += &format!("{:?}\n{:?}\n", host.list(), host.audit());
        text += &format!("{:?}\n{:?}\n", host.log_lines(), a.row());
        text += &crate::plugins::diagnostics_section(host);
    };
    add();
    relay.seen().close_code = Some(1008);
    let reason = || "CANARY-reason".to_string();
    relay.set_status(S::Refused { reason: reason() });
    a.reads("refused the connection");
    add();
    relay.set_status(S::Unreachable {
        reason: reason(),
        retry_in_s: 4,
    });
    a.reads("cannot reach");
    add();
    a.start_sharing(false);
    add();
    let log: String = a.relay.take_log().into_iter().map(|(_, l)| l).collect();
    assert!(text.contains("relay.example.org"), "the address is named");
    for word in ["CANARY", "Test Pilot", "100000000000000001", &TOKEN[..40]] {
        assert!(!text.contains(word), "{word}");
    }
    // Activity (and so a diagnostics report): the code, never the relay's own words.
    assert!(log.contains("(code 1008)"), "{log}");
    for word in ["CANARY", "Test Pilot", &TOKEN[..40]] {
        assert!(!log.contains(word), "{word}");
    }
    a.end();
}

/// `relay_accept_join` with this app's plugin host, as the real backend has it.
struct Joins<'a>(&'a RelayApp);

impl RelayBackend for Joins<'_> {
    fn relay_host(&self) -> &RelayHost {
        &self.0.relay
    }
    fn relay_telemetry_on(&self) -> bool {
        true
    }
    fn relay_turn_plugin_on(&self) -> CmdResult<()> {
        turn_on(&self.0.relay, self.0.app.rt.host())
    }
}

impl RelayApp {
    fn accepts(&self, link: &str) -> CmdResult<RelayStatus> {
        Joins(self).relay_accept_join(RelayLinkRequest { link: link.into() })
    }
}

/// The user agreed to the link's room: with See my team left on, switching the plugin on for it
/// connects neither to the room before nor to the new one.
#[test]
fn a_join_link_never_connects_to_the_room_before() {
    const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Fnew.example.net&room=other&invite=0123456789abcdef0123456789abcdef";
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    // Not installed: refused, and nothing is saved.
    assert!(a.accepts(LINK).is_err());
    a.install(&one);
    a.switch(true);
    a.open();
    a.share();
    let prefs = || relay_plugin_prefs(&Config::load(&a.dirs).unwrap());
    a.switch(false);
    assert!(prefs().team && !prefs().enabled);

    // No link: the plugin stays off, and nothing changes.
    let before = prefs();
    for bad in ["starorg-codex://relay/join?v=1", "https://example.org/", ""] {
        assert!(a.accepts(bad).is_err());
        assert!(!a.row().enabled && !a.relay.on(), "{bad}");
        assert_eq!(prefs(), before, "{bad}");
    }

    // The game runs, so a connection would start as soon as the gate opens.
    a.game_streams();
    a.relay.take_log();
    a.accepts(LINK).unwrap();
    a.open();
    let p = prefs();
    assert_eq!(
        (p.address.as_str(), p.room.as_str(), p.enabled, p.team),
        ("https://new.example.net", "other", false, false)
    );
    assert!(!p.resume.any() && p.room_id.is_none());
    assert!(a.relay.settled_status().door.is_some());
    assert!(!a.relay.is_running());
    let log = a.relay.take_log();
    assert!(
        !log.iter().any(|(_, l)| l.contains("relay.example.org")),
        "{log:?}"
    );
    a.end();
}

/// A join link while the plugin is off says that it turns it on, and starts nothing.
#[test]
fn a_join_link_turns_the_plugin_on_and_nothing_else() {
    const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef";
    let (a, relay) = fakes();
    a.set_up();
    assert!(!a.relay.parse_link(LINK).join.unwrap().turns_plugin_on);
    a.switch(false);
    let join = a.relay.parse_link(LINK).join.unwrap();
    assert!(join.turns_plugin_on && !join.turns_sharing_off);
    assert!(!a.row().enabled);
    a.accepts(LINK).unwrap();
    let st = a.relay.settled_status();
    assert!(a.row().enabled && !st.settings.enabled && !st.settings.team);
    assert_eq!(st.settings.room, "alpha");
    assert!(st.door.is_some() && st.sign_in.signed_in);
    a.game_streams();
    a.reads(IDLE);
    assert_eq!(relay.seen().spawned, 0);
    a.end();
}

struct Counting(Arc<dyn TokenStore>, Arc<std::sync::atomic::AtomicU32>);

impl TokenStore for Counting {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.get(slot)
    }
    fn set(&self, slot: Slot, t: &str) -> Result<TokenStoreKind, String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.set(slot, t)
    }
    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.delete(slot)
    }
}

#[test]
fn an_unread_keyring_is_never_opened_for_the_row() {
    let used = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let deps = fake::deps(&FakeRelay::default(), Arc::new(FakeAuth::default()));
    let tokens = Arc::new(Counting(deps.tokens.clone(), used.clone()));
    let a = on(RelayDeps { tokens, ..deps });
    // The game's stream alone may look for what a start needs; the row may not.
    let before = used.load(Ordering::SeqCst);
    for _ in 0..5 {
        a.app.rt.host().refresh();
        assert_eq!(a.line(), IDLE);
    }
    assert_eq!(used.load(Ordering::SeqCst), before);
    a.end();
}

/// Another address: sharing stops and stays off, and the new relay is given nothing of the old
/// one, neither then nor once sharing is started there.
#[test]
fn a_new_address_stops_sharing_and_gets_nothing_of_the_old_one() {
    let given = Arc::new(std::sync::Mutex::new(Vec::new()));
    let relay = FakeRelay::default();
    let (inner, seen) = (relay.spawn(), given.clone());
    let a = on(RelayDeps {
        spawn: Arc::new(move |c, t, s| {
            let door = match &c.door {
                starorg_relay::Door::Password(p) => p.expose_secret().to_string(),
                starorg_relay::Door::Invite(_) => "invite".into(),
            };
            let origin = c.relay.origin().to_string();
            seen.lock()
                .unwrap()
                .push((origin, door, t.is_for(&c.relay)));
            inner(c, t, s)
        }),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    });
    a.set_up();
    a.start_sharing(true);
    a.reads(SHARING);
    let mut moved = settings(true);
    moved.address = "wss://other.example.net".into();
    a.save(moved.clone(), None);
    assert!(!a.relay.is_running());
    a.reads(IDLE);
    let st = a.relay.settled_status();
    assert!(st.door.is_none() && !st.sign_in.signed_in);
    moved.enabled = false;
    a.save(moved, Some("the-other-pass"));
    a.sign_in();
    assert_eq!(relay.seen().spawned, 1);
    a.start_sharing(true);
    a.reads("Sharing with other.example.net");
    let row = |origin: &str, door: &str| (origin.to_string(), door.to_string(), true);
    assert_eq!(
        *given.lock().unwrap(),
        [
            row("https://relay.example.org", PASSWORD),
            row("https://other.example.net", "the-other-pass"),
        ]
    );
    a.end();
}

/// As `crate::run` at exit: the relay first, then the plugin host. Sharing stops once.
#[test]
fn at_exit_sharing_stops_once() {
    let (a, relay) = fakes();
    a.set_up();
    a.start_sharing(true);
    a.reads(SHARING);
    a.relay.take_log();
    a.relay.shutdown();
    a.app.rt.shutdown();
    a.relay.feed(RelayFeed::Link(true));
    a.relay.join_starts();
    let log = a.relay.take_log();
    let stops = log.iter().filter(|(_, l)| l.contains("stopped")).count();
    assert_eq!(stops, 1, "{log:?}");
    assert_eq!(relay.seen().spawned, 1);
    assert!(a.relay.settled_status().settings.enabled, "on next time");
}

/// See my team without sharing: the line says that nothing is sent, and never asks for a kind of
/// data.
#[test]
fn seeing_the_team_alone_has_its_own_line() {
    let (a, _relay) = fakes();
    let view = RelaySettings {
        groups: Selection::none(),
        team: true,
        ..settings(false)
    };
    a.save(view, Some(PASSWORD));
    let line = a.line();
    assert!(
        line.starts_with("still needed: ") && !line.contains("data"),
        "{line}"
    );
    a.sign_in();
    a.reads("Seeing your team at relay.example.org. Nothing is sent");
    assert_eq!(a.relay.facts().mode, Some(Mode::View));
    let both = RelaySettings {
        team: true,
        ..settings(true)
    };
    a.save(both, None);
    a.reads(&format!("{SHARING}. Seeing your team"));
    a.save(settings(true), None);
    until("sharing alone", || a.line() == SHARING);
    a.end();
}
