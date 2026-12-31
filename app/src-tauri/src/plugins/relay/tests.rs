//! The relay's row over the real relay host: stand-ins for the publisher, the keyring and the
//! settings, and once the real sign-in and publisher against a small relay on 127.0.0.1. No
//! other host is contacted; every name, token and password is synthetic.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_plugin_api::{PluginState, WaitCause};
use starorg_plugin_host::{PluginStatus, SetOutcome};
use starorg_relay::Status as S;

use super::super::{PluginRuntime, RELAY_ID, TELEMETRY_ID, TELEMETRY_MANIFEST, app_registry};
use super::*;
use crate::contract::Backend;
use crate::contract::mock::MockBackend;
use crate::contract::relay::{
    RelayBackend, RelayGroups, RelaySettings, RelaySettingsRequest, RelayTokenRequest,
};
use crate::relay::fake::{self, FakeAuth, FakeRelay, TOKEN};
use crate::relay::{MemoryConfig, NetAuth, RelayConfigStore, RelayDeps, RelayHost, tauri_spawn};
use crate::telemetry::RelayFeed;
use crate::tokens::{DeleteError, Slot, TokenStore};

const RELAY: &str = "wss://relay.example.org";
const PASSWORD: &str = "CANARY-room-pass-4711";
const ROOM: &str = "CANARY-room";
const MEMBER: &str = "CANARY-member";

/// Live telemetry as the host sees it: running while the flag is set.
struct Telemetry(Arc<AtomicBool>);

impl Plugin for Telemetry {
    fn manifest(&self) -> &'static str {
        TELEMETRY_MANIFEST
    }
    fn enabled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.0.store(on, Ordering::SeqCst);
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }
    fn start(&self, _: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }
    fn stop(&self, _: StopReason) {}
}

struct App {
    b: Arc<MockBackend>,
    rt: PluginRuntime,
    telemetry: Arc<AtomicBool>,
}

/// One run of the app over `deps`: the backend, its plugin host attached as `crate::run` does.
fn app(deps: RelayDeps, available: bool) -> App {
    let host = RelayHost::with_availability(deps, available);
    let b = Arc::new(MockBackend::default().with_relay_host(host));
    let telemetry = Arc::new(AtomicBool::new(true));
    let link = BackendLink::default();
    let mut r = app_registry();
    r.register_builtin(Arc::new(Telemetry(telemetry.clone())));
    r.register_builtin(Arc::new(RelayPlugin::new(link.clone(), available)));
    let rt = PluginRuntime::new(r, starorg_signals::Bus::new(), link);
    let shared: Arc<dyn Backend> = b.clone();
    rt.attach(Arc::downgrade(&shared));
    // The weak link needs the backend only: `App::b` keeps it.
    App { b, rt, telemetry }
}

fn settings(enabled: bool) -> RelaySettings {
    RelaySettings {
        enabled,
        address: RELAY.into(),
        room: ROOM.into(),
        member_name: Some(MEMBER.into()),
        groups: RelayGroups {
            ship: true,
            pilot: true,
            ..RelayGroups::none()
        },
        team: false,
        ..RelaySettings::default()
    }
}

impl App {
    fn h(&self) -> &RelayHost {
        self.b.relay_host()
    }

    fn save(&self, settings: RelaySettings, password: Option<&str>) {
        self.b
            .set_relay_settings(RelaySettingsRequest {
                settings,
                password: password.map(str::to_owned),
            })
            .unwrap();
    }

    fn sign_in(&self) {
        self.b
            .relay_paste_token(RelayTokenRequest {
                token: TOKEN.into(),
            })
            .unwrap();
    }

    /// Everything filled in, sharing not started.
    fn set_up(&self) {
        self.save(settings(false), Some(PASSWORD));
        self.sign_in();
    }

    fn game_streams(&self) {
        self.h().note_telemetry_on(true);
        self.h().feed(RelayFeed::Link(true));
        self.h().join_starts();
    }

    /// The row once every change is through, without asking for a pass: the relay must have.
    fn row(&self) -> PluginStatus {
        self.rt.host().sync();
        let l = self.rt.host().list();
        l.plugins.into_iter().find(|p| p.id == RELAY_ID).unwrap()
    }

    /// `off`, `running`, `unavailable`, a reason's code, or `needs <provider>`.
    fn state(&self) -> String {
        match self.row().state {
            PluginState::Waiting(WaitCause::Own(r)) => {
                assert_eq!(r.fix.as_ref().map(|f| f.as_str()), Some(RELAY_SETUP));
                r.code
            }
            PluginState::Waiting(WaitCause::Provider { id, .. }) => format!("needs {id}"),
            // The plugin is on and sharing is not started.
            PluginState::Running if !self.h().facts().settings.enabled => "idle".into(),
            s => s.name().into(),
        }
    }

    fn until(&self, want: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        while self.state() != want {
            assert!(Instant::now() < end, "{want}: still {}", self.state());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Start sharing or Stop sharing, as the row and the Sharing page do.
    fn share(&self, on: bool) {
        let settings = RelaySettings {
            enabled: on,
            ..self.h().settled_status().settings
        };
        self.save(settings, None);
    }

    /// The plugin's own switch.
    fn switch(&self, on: bool) -> SetOutcome {
        self.rt.host().set_enabled(RELAY_ID, on, false).outcome
    }

    /// The plugin stays on; sharing is started or not.
    fn agree(&self, on: bool) {
        assert!(self.row().enabled);
        assert_eq!(self.h().settled_status().settings.enabled, on);
    }
}

fn fakes() -> (App, FakeRelay) {
    let relay = FakeRelay::default();
    let a = app(fake::deps(&relay, Arc::new(FakeAuth::default())), true);
    (a, relay)
}

#[test]
fn the_row_follows_start_and_stop_sharing() {
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    assert_eq!(a.state(), "idle");
    assert_eq!(
        a.row().activity.as_deref(),
        Some("Not sharing. Nothing is sent")
    );
    assert_eq!(relay.seen().spawned, 0, "set up is not started");
    a.share(true);
    a.until("running");
    a.agree(true);
    assert_eq!(relay.seen().spawned, 1);
    assert_eq!(
        a.row().activity.as_deref(),
        Some("Sharing with relay.example.org: ship, pilot")
    );
    // Stop sharing: the sign-in, the password and the choices stay.
    a.share(false);
    a.until("idle");
    a.agree(false);
    let st = a.h().settled_status();
    assert!(!a.h().is_running() && st.sign_in.signed_in && st.door.is_some());
}

/// The plugin's switch: off by default, also for a 1.x file; on shows the parts and starts
/// nothing; off stops sharing at once and keeps everything the user filled in.
#[test]
fn the_plugin_switch_never_starts_sharing_and_off_stops_it() {
    let relay = FakeRelay::default();
    let reads = Arc::new(AtomicU32::new(0));
    let base = fake::deps(&relay, Arc::new(FakeAuth::default()));
    let (config, tokens) = (base.config.clone(), base.tokens.clone());
    let restart = || {
        app(
            RelayDeps {
                config: config.clone(),
                tokens: Arc::new(Counting(tokens.clone(), reads.clone())),
                ..fake::deps(&relay, Arc::new(FakeAuth::default()))
            },
            true,
        )
    };
    let a = restart();
    a.set_up();
    drop(a);
    // As 1.x left it: everything there and on, no plugin key and no consent.
    let mut old = settings(true).prefs();
    (old.plugin, old.consent) = (false, 0);
    config.save(&old).unwrap();
    reads.store(0, Ordering::SeqCst);
    let a = restart();
    a.h().settle_update();
    a.h().settle_left_on();
    a.game_streams();
    a.rt.host().refresh();
    assert_eq!(a.row().state, PluginState::Off);
    let st = a.h().settled_status();
    assert!(st.available && !st.plugin && !st.settings.enabled && st.was_on);
    assert_eq!(st.host.as_deref(), Some("relay.example.org"));
    // Every command but an accepted link is refused, and nothing was read.
    assert!(a.b.relay_sign_in().is_err() && a.b.relay_sign_out().is_err());
    assert!(
        a.b.relay_paste_token(RelayTokenRequest {
            token: TOKEN.into()
        })
        .is_err()
    );
    let start = RelaySettingsRequest {
        settings: settings(true),
        password: None,
    };
    assert!(a.b.set_relay_settings(start).is_err());
    a.b.relay_retry().unwrap();
    a.b.relay_cancel_sign_in().unwrap();
    assert_eq!((reads.load(Ordering::SeqCst), relay.seen().spawned), (0, 0));

    // On: the parts, the sign-in and password as they were, sharing off.
    assert_eq!(a.switch(true), SetOutcome::Done);
    a.until("idle");
    let st = a.h().settled_status();
    assert!(st.plugin && st.was_on && st.sign_in.signed_in && st.door.is_some());
    a.game_streams();
    a.agree(false);
    assert_eq!(relay.seen().spawned, 0);
    a.share(true);
    a.until("running");
    // Off while sharing: stopped by the time the switch answers.
    assert_eq!(a.switch(false), SetOutcome::Done);
    assert!(!a.h().is_running());
    a.until("off");
    reads.store(0, Ordering::SeqCst);
    a.game_streams();
    a.b.relay_status().unwrap();
    drop(a);
    let a = restart();
    a.h().settle_left_on();
    a.game_streams();
    a.until("off");
    assert_eq!((reads.load(Ordering::SeqCst), relay.seen().spawned), (0, 1));
    // On again: kept, and still not sharing.
    a.switch(true);
    a.until("idle");
    let st = a.h().settled_status();
    assert!(st.sign_in.signed_in && st.door.is_some() && st.settings.groups.pilot);
    assert_eq!(st.settings.room, ROOM);
    assert_eq!(relay.seen().spawned, 1);
}

/// A join link while the plugin is off says it turns it on, and starts nothing.
#[test]
fn a_join_link_turns_the_plugin_on_and_nothing_else() {
    const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef";
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    let link = || crate::contract::relay::RelayLinkRequest { link: LINK.into() };
    assert!(
        !a.b.relay_parse_link(link())
            .unwrap()
            .join
            .unwrap()
            .turns_plugin_on
    );
    a.switch(false);
    let j = a.b.relay_parse_link(link()).unwrap().join.unwrap();
    assert!(j.turns_plugin_on && !j.turns_sharing_off);
    a.until("off");
    let st = a.b.relay_accept_join(link()).unwrap();
    assert!(st.plugin && !st.settings.enabled && st.settings.room == "alpha");
    assert!(st.door.is_some() && st.sign_in.signed_in);
    a.until("idle");
    a.game_streams();
    assert_eq!(relay.seen().spawned, 0);
}

/// The row never opens the keyring by itself.
#[test]
fn an_unread_keyring_is_never_opened_for_the_row() {
    let relay = FakeRelay::default();
    let reads = Arc::new(AtomicU32::new(0));
    let deps = fake::deps(&relay, Arc::new(FakeAuth::default()));
    let tokens = deps.tokens.clone();
    let a = app(
        RelayDeps {
            tokens: Arc::new(Counting(tokens, reads.clone())),
            ..deps
        },
        true,
    );
    a.rt.host().refresh();
    assert_eq!(a.state(), "idle");
    assert_eq!(reads.load(Ordering::SeqCst), 0);
}

struct Counting(Arc<dyn TokenStore>, Arc<AtomicU32>);

impl TokenStore for Counting {
    fn get(
        &self,
        slot: Slot,
    ) -> Result<Option<(String, crate::contract::types::TokenStoreKind)>, String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.get(slot)
    }
    fn set(&self, slot: Slot, t: &str) -> Result<crate::contract::types::TokenStoreKind, String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.set(slot, t)
    }
    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.delete(slot)
    }
}

/// Passes, telemetry going off and on, and a new app start change no switch and start nothing.
#[test]
fn the_host_never_starts_a_share_by_itself() {
    let relay = FakeRelay::default();
    let deps = || fake::deps(&relay, Arc::new(FakeAuth::default()));
    let first = deps();
    let (config, tokens) = (first.config.clone(), first.tokens.clone());
    let a = app(first, true);
    a.game_streams();
    a.set_up();
    for on in [false, true, false, true] {
        a.telemetry.store(on, Ordering::SeqCst);
        a.h().set_telemetry_on(on);
        a.rt.host().refresh();
        a.rt.host().retry(RELAY_ID);
    }
    assert_eq!((a.state().as_str(), relay.seen().spawned), ("idle", 0));
    // Started, then telemetry off: it stops, keeps its switch and shares again with it, as
    // the Sharing screen does today.
    a.share(true);
    a.until("running");
    a.telemetry.store(false, Ordering::SeqCst);
    a.h().set_telemetry_on(false);
    a.rt.host().refresh();
    assert_eq!(a.state(), format!("needs {TELEMETRY_ID}"));
    assert!(!a.h().is_running());
    a.agree(true);
    a.telemetry.store(true, Ordering::SeqCst);
    a.h().set_telemetry_on(true);
    a.rt.host().refresh();
    a.until("running");
    assert_eq!(relay.seen().spawned, 2);
    // The game's stream ends: nothing is sent, and the row says what it waits for.
    a.h().feed(RelayFeed::Ended);
    a.until("waiting_for_game");
    let restart = || {
        app(
            RelayDeps {
                config: config.clone(),
                tokens: tokens.clone(),
                ..deps()
            },
            true,
        )
    };
    // A restart with sharing on: on again with the game's stream, not before.
    drop(a);
    let a = restart();
    a.h().settle_left_on();
    assert_eq!(
        (a.state().as_str(), relay.seen().spawned),
        ("waiting_for_game", 2)
    );
    a.game_streams();
    a.until("running");
    assert_eq!(relay.seen().spawned, 3);
    // Stopped, then a restart: it stays stopped.
    a.share(false);
    drop(a);
    let a = restart();
    a.h().settle_left_on();
    a.game_streams();
    a.rt.host().refresh();
    assert_eq!((a.state().as_str(), relay.seen().spawned), ("idle", 3));
}

/// `[relay] enabled` left in a file with no password, invite or sign-in on this PC: nobody can
/// tell that the user started sharing, so it goes off, and setting it up starts nothing.
#[test]
fn a_switch_left_on_without_anything_behind_it_goes_off() {
    for address in [RELAY, "", "not an address"] {
        let relay = FakeRelay::default();
        let deps = fake::deps(&relay, Arc::new(FakeAuth::default()));
        let mut s = settings(true);
        s.address = address.into();
        deps.config.save(&s.prefs()).unwrap();
        let a = app(deps, true);
        a.h().settle_left_on();
        a.until("idle");
        a.agree(false);
        a.game_streams();
        a.set_up();
        assert_eq!(relay.seen().spawned, 0, "{address}");
    }
    // One piece of the user's own setup is enough to believe the switch.
    let (a, relay) = fakes();
    a.save(settings(true), Some(PASSWORD));
    a.h().settle_left_on();
    a.agree(true);
    assert_eq!(a.state(), "signed_out");
    assert_eq!(relay.seen().spawned, 0);
}

/// Sharing left on in 1.x (no consent of this version): never resumes by itself, whatever
/// streams, and is asked about once. The sign-in, password and choices stay, so one start is
/// enough; a restart of this version then goes on.
#[test]
fn sharing_left_on_before_the_update_waits_for_the_user() {
    let relay = FakeRelay::default();
    let deps = || fake::deps(&relay, Arc::new(FakeAuth::default()));
    let first = deps();
    let (config, tokens) = (first.config.clone(), first.tokens.clone());
    let restart = || {
        app(
            RelayDeps {
                config: config.clone(),
                tokens: tokens.clone(),
                ..deps()
            },
            true,
        )
    };
    let a = app(first, true);
    a.set_up();
    drop(a);
    // As 1.x left it: on, with everything there.
    let mut old = settings(true).prefs();
    old.consent = 0;
    config.save(&old).unwrap();

    // The stream comes first (the bridge started it before the check): still nothing.
    let a = restart();
    a.game_streams();
    a.until("idle");
    assert_eq!(relay.seen().spawned, 0);
    a.h().settle_update();
    a.h().settle_left_on();
    a.h().settle_update();
    a.game_streams();
    a.agree(false);
    let st = a.h().settled_status();
    assert!(st.was_on && st.sign_in.signed_in && st.door.is_some() && st.settings.groups.ship);
    let log = a.h().take_log();
    let told: Vec<_> = log
        .iter()
        .filter(|(_, l)| l.contains("before the update"))
        .collect();
    assert_eq!(told.len(), 1, "{log:?}");
    assert!(told[0].1.contains("relay.example.org"));
    assert_eq!(relay.seen().spawned, 0);
    // Still asked after a restart, if it was not answered.
    drop(a);
    let a = restart();
    a.h().settle_update();
    a.game_streams();
    assert!(a.h().settled_status().was_on);
    assert!(a.h().take_log().is_empty());
    // One start; the question is gone.
    a.share(true);
    a.until("running");
    assert!(!a.h().settled_status().was_on);
    // This version's own restart goes on as before.
    drop(a);
    let a = restart();
    a.h().settle_update();
    a.h().settle_left_on();
    a.game_streams();
    a.until("running");
    // "Not now" is any save.
    config.save(&old).unwrap();
    let a = restart();
    a.h().settle_update();
    a.save(settings(false), None);
    assert!(!a.h().settled_status().was_on);
}

/// Sign out switches sharing off: signing in later starts nothing, from any screen.
#[test]
fn a_sign_in_after_a_sign_out_starts_nothing() {
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    a.b.relay_sign_out().unwrap();
    a.until("idle");
    a.agree(false);
    a.sign_in();
    a.game_streams();
    a.b.relay_sign_in().unwrap();
    assert_eq!((a.state().as_str(), relay.seen().spawned), ("idle", 1));
}

/// Another address: sharing stops and stays off, and the new relay is given nothing of the
/// old one, neither then nor once sharing is started there.
#[test]
fn a_new_address_stops_sharing_and_gets_nothing_of_the_old_one() {
    #[derive(Default)]
    struct Log(Mutex<Vec<(String, String, bool)>>);
    let log = Arc::new(Log::default());
    let relay = FakeRelay::default();
    let (inner, seen) = (relay.spawn(), log.clone());
    let deps = RelayDeps {
        spawn: Arc::new(move |c, t, s| {
            seen.0.lock().unwrap().push((
                c.relay.origin().to_string(),
                match &c.door {
                    starorg_relay::Door::Password(p) => p.expose_secret().to_string(),
                    starorg_relay::Door::Invite(_) => "invite".into(),
                },
                t.is_for(&c.relay),
            ));
            inner(c, t, s)
        }),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    };
    let a = app(deps, true);
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    let mut moved = settings(true);
    moved.address = "wss://other.example.net".into();
    a.save(moved.clone(), None);
    assert!(!a.h().is_running());
    a.until("idle");
    a.agree(false);
    let st = a.h().settled_status();
    assert!(st.door.is_none() && !st.sign_in.signed_in);
    // Filled in for the new relay: still off until it is started.
    moved.enabled = false;
    a.save(moved, Some("the-other-pass"));
    a.sign_in();
    assert_eq!(relay.seen().spawned, 1);
    a.share(true);
    a.until("running");
    assert_eq!(
        *log.0.lock().unwrap(),
        [
            (
                "https://relay.example.org".to_string(),
                PASSWORD.to_string(),
                true
            ),
            (
                "https://other.example.net".to_string(),
                "the-other-pass".to_string(),
                true
            ),
        ]
    );
}

#[test]
fn the_row_follows_the_connection_and_every_state_has_a_next_step() {
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    for (status, code) in [
        (S::Connecting, "connecting"),
        (S::Waiting, "in_lobby"),
        (S::Replaced, "error_replaced"),
        (
            S::Refused {
                reason: "CANARY-reason".into(),
            },
            "error_refused",
        ),
        (
            S::Unreachable {
                reason: "CANARY-reason".into(),
                retry_in_s: 4,
            },
            "error_unreachable",
        ),
    ] {
        relay.set_status(status);
        a.until(code);
        a.agree(true);
    }
    // A room that is over is said in the app's own words.
    for reason in [
        "The room has ended.",
        "The relay needs a new permission for this room. Ask who runs it.",
    ] {
        relay.set_status(S::Refused {
            reason: reason.into(),
        });
        a.until("error_refused");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !format!("{:?}", a.row()).contains(reason) {
            assert!(std::time::Instant::now() < end, "{reason}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    // And back: a row that said "error" while data goes out again would be wrong.
    relay.set_status(S::Connected {
        room: ROOM.into(),
        member: Some(MEMBER.into()),
        members: None,
    });
    a.until("running");
    a.b.relay_sign_out().unwrap();
    a.until("idle");
    a.agree(false);
}

/// Screens read the status all the time; the row must not miss a change because of it.
#[test]
fn a_status_read_at_the_same_moment_does_not_leave_the_row_behind() {
    let (a, _relay) = fakes();
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    let stop = Arc::new(AtomicBool::new(false));
    let polls: Vec<_> = (0..3)
        .map(|_| {
            let (b, stop) = (a.b.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    b.relay_status().unwrap();
                    std::thread::sleep(Duration::from_micros(200));
                }
            })
        })
        .collect();
    for _ in 0..40 {
        a.b.relay_sign_out().unwrap();
        a.until("idle");
        a.sign_in();
        a.share(true);
        a.until("running");
    }
    stop.store(true, Ordering::SeqCst);
    for t in polls {
        t.join().unwrap();
    }
}

/// No secret, room, name or word of the relay anywhere the plugin host shows or keeps.
#[test]
fn the_row_the_audit_and_the_diagnostics_name_nobody() {
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    let mut text = String::new();
    let mut add = |a: &App| {
        text += &format!("{:?}\n{:?}\n", a.rt.host().list(), a.rt.host().audit());
        text += &format!("{:?}\n", a.rt.host().log_lines());
        text += &super::super::diagnostics_section(a.rt.host());
    };
    add(&a);
    relay.seen().close_code = Some(1008);
    for s in [
        S::Refused {
            reason: "CANARY-reason".into(),
        },
        S::Unreachable {
            reason: "CANARY-reason".into(),
            retry_in_s: 4,
        },
        S::NeedsSignIn,
    ] {
        relay.set_status(s.clone());
        if matches!(s, S::Refused { .. }) {
            a.until("error_refused");
        } else if matches!(s, S::Unreachable { .. }) {
            a.until("error_unreachable");
        }
        add(&a);
    }
    a.share(false);
    add(&a);
    let mut log = String::new();
    for (_, l) in a.h().take_log() {
        log += &l;
    }
    assert!(text.contains("relay.example.org"), "the address is named");
    for word in ["CANARY", "Test Pilot", "100000000000000001", &TOKEN[..40]] {
        assert!(!text.contains(word), "{word}");
    }
    // Activity (and so a diagnostics report): the code, never the relay's own words.
    assert!(log.contains("(code 1008)"), "{log}");
    for word in ["CANARY", PASSWORD, ROOM, MEMBER, "Test Pilot", &TOKEN[..40]] {
        assert!(!log.contains(word), "{word}");
    }
}

#[test]
fn without_the_relay_the_row_says_so_and_nothing_is_read() {
    struct NoConfig;
    impl RelayConfigStore for NoConfig {
        fn load(&self) -> Result<starorg_core::config::RelayPrefs, String> {
            panic!("[relay] read without the relay")
        }
        fn save(&self, _: &starorg_core::config::RelayPrefs) -> Result<(), String> {
            panic!("[relay] written without the relay")
        }
    }
    let relay = FakeRelay::default();
    let reads = Arc::new(AtomicU32::new(0));
    let deps = RelayDeps {
        config: Arc::new(NoConfig),
        tokens: Arc::new(Counting(
            Arc::new(crate::tokens::MemoryStore::default()),
            reads.clone(),
        )),
        ..fake::deps(&relay, Arc::new(FakeAuth::default()))
    };
    let a = app(deps, false);
    a.game_streams();
    a.h().settle_left_on();
    a.rt.host().refresh();
    let r = a.row();
    assert_eq!(
        r.state,
        PluginState::Unavailable(Unavailable::NotInThisBuild)
    );
    assert!(!r.enabled && r.setup.is_none());
    assert!(matches!(a.switch(true), SetOutcome::Refused(_)));
    assert_eq!((reads.load(Ordering::SeqCst), relay.seen().spawned), (0, 0));
}

/// The build's own list follows the feature: an available row, or none at all.
#[test]
fn the_shipped_row_follows_the_build() {
    let devices = crate::devices::DevicesRuntime::new(
        starorg_devices::Registry::new(Arc::new(crate::devices::NoDevices)),
        starorg_signals::Bus::new(),
    );
    let sealed = super::super::builtin_registry(&BackendLink::default(), &devices)
        .seal()
        .unwrap_or_else(|e| panic!("{e}"));
    let there = sealed.order().iter().any(|i| i.as_str() == RELAY_ID);
    assert_eq!(there, cfg!(feature = "relay"));
    for available in [true, false] {
        let p = RelayPlugin::new(BackendLink::default(), available);
        assert_eq!(p.availability() == Availability::Available, available);
    }
}

/// As `crate::run` at exit: the relay first, then the plugin host. Sharing stops once.
#[test]
fn at_exit_sharing_stops_once() {
    let (a, relay) = fakes();
    a.game_streams();
    a.set_up();
    a.share(true);
    a.until("running");
    a.h().take_log();
    a.h().shutdown();
    a.rt.shutdown();
    a.h().feed(RelayFeed::Link(true));
    a.h().join_starts();
    let stops = a.h().take_log();
    let stops: Vec<_> = stops
        .iter()
        .filter(|(_, l)| l.contains("stopped"))
        .collect();
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert_eq!(relay.seen().spawned, 1);
    assert!(a.h().settled_status().settings.enabled, "on next time");
}

/// Its manifest: no host of its own, the user's address as a built-in-only capability.
#[test]
fn the_manifest_says_where_it_connects() {
    use starorg_plugin_api::{Manifest, Trusted};
    let m = Manifest::parse(RELAY_MANIFEST).unwrap();
    assert_eq!(m.id.as_str(), RELAY_ID);
    assert!(m.capabilities.net.is_empty());
    assert_eq!(m.capabilities.trusted, [Trusted::NetUserAddress]);
    assert_eq!(m.depends.requires[0].as_str(), TELEMETRY_ID);
    assert!(!m.depends.holds && !m.session_only && m.min_app.is_none());
}

// ---- The real sign-in and publisher against a relay on 127.0.0.1 -------------------------------

/// What the small relay does next.
#[derive(Clone, Copy, PartialEq)]
enum Login {
    Allow,
    /// Discord said no: the browser comes back with an error.
    Deny,
    /// The relay does not let this account in (its answer to the code).
    Refuse,
}

struct Local {
    port: u16,
    login: Arc<Mutex<Login>>,
    /// The close code and reason after the hello; `None`: welcome.
    close: Arc<Mutex<Option<(u16, &'static str)>>>,
    refresh_ok: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Drop for Local {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn param(target: &str, name: &str) -> String {
    target
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix(&format!("{name}=")))
        .unwrap_or_default()
        .to_string()
}

fn local_relay() -> Local {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let me = Local {
        port,
        login: Arc::new(Mutex::new(Login::Allow)),
        close: Arc::default(),
        refresh_ok: Arc::default(),
        stop: Arc::default(),
    };
    let (login, close, refresh_ok, stop) = (
        me.login.clone(),
        me.close.clone(),
        me.refresh_ok.clone(),
        me.stop.clone(),
    );
    std::thread::spawn(move || {
        for s in l.incoming() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let Ok(s) = s else { continue };
            let (login, close, refresh_ok) = (login.clone(), close.clone(), refresh_ok.clone());
            std::thread::spawn(move || {
                serve(
                    s,
                    *login.lock().unwrap(),
                    &close,
                    refresh_ok.load(Ordering::SeqCst),
                )
            });
        }
    });
    me
}

fn serve(
    mut s: TcpStream,
    login: Login,
    close: &Mutex<Option<(u16, &'static str)>>,
    refresh_ok: bool,
) {
    use tungstenite::Message;
    use tungstenite::protocol::CloseFrame;
    let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
    let mut head = [0u8; 4096];
    let mut n = 0;
    while !String::from_utf8_lossy(&head[..n]).contains("\r\n\r\n") {
        match s.peek(&mut head) {
            Ok(0) | Err(_) => return,
            Ok(m) => n = m,
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let text = String::from_utf8_lossy(&head[..n]).to_string();
    if text.to_ascii_lowercase().contains("upgrade: websocket") {
        let Ok(mut ws) = tungstenite::accept(s) else {
            return;
        };
        if ws.read().is_err() {
            return;
        }
        let how = *close.lock().unwrap();
        if let Some((code, reason)) = how {
            let _ = ws.close(Some(CloseFrame {
                code: code.into(),
                reason: reason.into(),
            }));
        } else {
            let hi = serde_json::json!({"op":"welcome","v":2,"room":ROOM,"role":"pub","id":"1",
                "name":MEMBER,"exp":4_000_000_000u64,
                "limits":{"msg":65536,"rate":60,"kinds":16}});
            let _ = ws.send(Message::text(hi.to_string()));
        }
        while ws.read().is_ok() {}
        return;
    }
    let mut all = vec![0u8; 8192];
    let _ = s.read(&mut all);
    let target = text.split(' ').nth(1).unwrap_or_default().to_string();
    let grant = serde_json::json!({"token": TOKEN, "exp": 4_102_444_800u64,
        "refresh_until": 4_102_444_800u64, "id": "100000000000000001", "name": "Test Pilot"})
    .to_string();
    let (status, extra, body) = if target.starts_with("/auth/login?") {
        let back = match login {
            Login::Deny => "error=access_denied",
            _ => "code=one-time-code",
        };
        let to = format!(
            "http://127.0.0.1:{}/cb?{back}&state={}",
            param(&target, "port"),
            param(&target, "state")
        );
        ("302 Found", format!("Location: {to}\r\n"), String::new())
    } else if (target == "/auth/exchange" && login != Login::Refuse)
        || (target == "/auth/refresh" && refresh_ok)
    {
        ("200 OK", String::new(), grant)
    } else {
        (
            "401 Unauthorized",
            String::new(),
            r#"{"error":"no"}"#.into(),
        )
    };
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
}

/// The system browser: opens the login page and follows its redirect back to the app.
fn browser(url: &str) -> Result<(), String> {
    fn get(url: &str) -> String {
        let rest = url.strip_prefix("http://").expect("loopback only");
        let (host, path) = rest.split_once('/').unwrap();
        assert!(host.starts_with("127.0.0.1:"), "{host}");
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }
    let url = url.to_string();
    std::thread::spawn(move || {
        let page = get(&url);
        if let Some(to) = page.lines().find_map(|l| l.strip_prefix("Location: ")) {
            get(to.trim());
        }
    });
    Ok(())
}

#[test]
fn the_whole_path_against_a_relay_on_this_pc() {
    let relay = local_relay();
    let deps = RelayDeps {
        config: Arc::new(MemoryConfig::default()),
        spawn: tauri_spawn(),
        auth: Arc::new(NetAuth),
        browser: Arc::new(browser),
        ..fake::deps(&FakeRelay::default(), Arc::new(FakeAuth::default()))
    };
    let a = app(deps, true);
    a.game_streams();
    let mut s = settings(false);
    s.address = format!("ws://127.0.0.1:{}", relay.port);
    a.save(s.clone(), Some(PASSWORD));

    // Not allowed at Discord, then not let in by the relay: said, and asked again.
    *relay.login.lock().unwrap() = Login::Deny;
    let e = a.b.relay_sign_in().unwrap_err();
    assert!(e.message.contains("not allowed in the browser"), "{e:?}");
    *relay.login.lock().unwrap() = Login::Refuse;
    assert!(a.b.relay_sign_in().is_err());
    let st = a.h().settled_status();
    assert!(st.sign_in.error.is_some() && !st.sign_in.signed_in && !st.sign_in.in_progress);

    // Finished; started from the list; the relay lets us in.
    *relay.login.lock().unwrap() = Login::Allow;
    let st = a.b.relay_sign_in().unwrap();
    assert!(st.sign_in.signed_in && st.sign_in.error.is_none());
    assert_eq!(a.state(), "idle");
    a.share(true);
    a.until("running");
    a.agree(true);

    // A wrong password; the right one again needs no restart of anything.
    *relay.close.lock().unwrap() = Some((1008, "wrong password"));
    s.enabled = true;
    a.save(s.clone(), Some("not-the-password"));
    a.until("error_refused");
    *relay.close.lock().unwrap() = None;
    a.save(s.clone(), Some(PASSWORD));
    a.until("running");

    // The sign-in ends while sharing and cannot be renewed: sign in again, and it goes on.
    *relay.close.lock().unwrap() = Some((4401, "token expired"));
    a.b.relay_retry().unwrap();
    a.share(false);
    a.share(true);
    a.until("sign_in_expired");
    a.agree(true);
    *relay.close.lock().unwrap() = None;
    a.b.relay_sign_in().unwrap();
    a.until("running");

    // Sign out, and sign in again.
    a.b.relay_sign_out().unwrap();
    a.until("idle");
    a.b.relay_sign_in().unwrap();
    assert_eq!(a.state(), "idle");
    a.share(true);
    a.until("running");

    // The relay is gone.
    s.address = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("ws://127.0.0.1:{}", l.local_addr().unwrap().port())
    };
    a.save(s.clone(), Some(PASSWORD));
    a.until("idle");
    a.sign_in();
    a.share(true);
    a.until("error_unreachable");
    a.h().shutdown();
}

/// Cancelled and timed out: nothing is kept, and the next try works.
#[test]
fn a_sign_in_that_does_not_finish_leaves_the_way_open() {
    use crate::relay::{RelayAuth, SignInFail};
    struct Slow(AtomicBool, FakeAuth);
    impl RelayAuth for Slow {
        fn sign_in(
            &self,
            r: &starorg_relay::RelayAddress,
            open: &dyn Fn(&str) -> Result<(), String>,
            cancel: &dyn Fn() -> bool,
        ) -> Result<starorg_relay::TokenGrant, SignInFail> {
            if self.0.load(Ordering::SeqCst) {
                return self.1.sign_in(r, open, cancel);
            }
            let end = Instant::now() + Duration::from_millis(400);
            while Instant::now() < end {
                if cancel() {
                    return Err(SignInFail::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(SignInFail::Failed(
                starorg_relay::AuthError::Timeout.to_string(),
            ))
        }
        fn refresh(
            &self,
            r: &starorg_relay::RelayAddress,
            t: &starorg_relay::ClientToken,
        ) -> Result<starorg_relay::TokenGrant, String> {
            self.1.refresh(r, t)
        }
    }
    let auth = Arc::new(Slow(AtomicBool::new(false), FakeAuth::default()));
    let relay = FakeRelay::default();
    let a = app(
        RelayDeps {
            auth: auth.clone(),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        },
        true,
    );
    a.save(settings(false), Some(PASSWORD));
    let b = a.b.clone();
    let t = std::thread::spawn(move || b.relay_sign_in());
    while !a.b.relay_status().unwrap().sign_in.in_progress {
        std::thread::sleep(Duration::from_millis(5));
    }
    a.b.relay_cancel_sign_in().unwrap();
    assert!(t.join().unwrap().is_err());
    let st = a.h().settled_status().sign_in;
    assert!(!st.in_progress && !st.signed_in && st.error.is_none());
    let e = a.b.relay_sign_in().unwrap_err();
    assert!(e.message.contains("not finished in time"), "{e:?}");
    assert!(a.h().settled_status().sign_in.error.is_some());
    auth.0.store(true, Ordering::SeqCst);
    assert!(a.b.relay_sign_in().unwrap().sign_in.error.is_none());
    assert_eq!((a.state().as_str(), relay.seen().spawned), ("idle", 0));
}

/// See my team without sharing: the row says that nothing is sent, asks for what a connection
/// needs, and never for a kind of data.
#[test]
fn seeing_the_team_alone_has_its_own_row() {
    let relay = FakeRelay::default();
    let a = app(fake::deps(&relay, Arc::new(FakeAuth::default())), true);
    a.h().set_plugin(true).unwrap();
    a.save(
        RelaySettings {
            groups: RelayGroups::none(),
            team: true,
            ..settings(false)
        },
        Some(PASSWORD),
    );
    let f = a.h().facts();
    assert!(matches!(readiness_of(&f), Readiness::Blocked(_)), "{f:?}");
    a.sign_in();
    a.game_streams();
    let f = a.h().facts();
    assert_eq!(f.mode, Some(Mode::View));
    assert_eq!(readiness_of(&f), Readiness::Ready);
    assert_eq!(
        a.row().activity.as_deref(),
        Some("Seeing your team at relay.example.org. Nothing is sent")
    );
    // Sharing as well, then sharing alone.
    a.save(
        RelaySettings {
            team: true,
            ..settings(true)
        },
        None,
    );
    let text = a.row().activity.unwrap();
    assert!(
        text.starts_with("Sharing with relay.example.org: ")
            && text.ends_with(". Seeing your team"),
        "{text}"
    );
    a.save(settings(true), None);
    let text = a.row().activity.unwrap();
    assert!(!text.contains("team"), "{text}");
    assert!(!text.contains("CANARY"), "{text}");
}
