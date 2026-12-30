//! A host without the relay (a build without the `relay` feature): it starts nothing, asks no
//! relay or sign-in endpoint, never opens the keyring or `config.toml` for the relay and
//! leaves what a build with the relay kept as it was. Stand-ins only, counted.

use super::fake::{self, FakeAuth, FakeRelay, TOKEN};
use super::*;
use crate::contract::types::TokenStoreKind;
use crate::tokens::MemoryStore;
use std::sync::atomic::AtomicU32;

const RELAY: &str = "wss://relay.example.org";
const PASSWORD: &str = "synthetic-room-pass-4711";
/// No call outside the host: (spawned, keyring, config, marks, auth, browser, renew threads).
const NONE: (u32, u32, u32, u32, u32, u32, u32) = (0, 0, 0, 0, 0, 0, 0);
const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef";

/// Counts every keyring call.
struct CountingStore {
    inner: Arc<MemoryStore>,
    calls: AtomicU32,
}

impl TokenStore for CountingStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), crate::tokens::DeleteError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.delete(slot)
    }
}

/// Counts every `[relay]` read and write.
struct CountingConfig {
    inner: Arc<MemoryConfig>,
    calls: AtomicU32,
}

impl RelayConfigStore for CountingConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.save(prefs)
    }
}

/// Counts every read and write of the signed-out marks (a file in the app's data folder).
struct CountingMarks {
    inner: Arc<MemorySignedOut>,
    calls: AtomicU32,
}

impl SignedOutStore for CountingMarks {
    fn load(&self) -> Result<Vec<String>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.load()
    }
    fn save(&self, origins: &[String]) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.save(origins)
    }
}

/// Counts every sign-in and renewal (each one a network request in the app).
#[derive(Default)]
struct CountingAuth {
    inner: FakeAuth,
    calls: AtomicU32,
}

impl RelayAuth for CountingAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.sign_in(relay, open, cancel)
    }
    fn refresh(&self, relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.refresh(relay, token)
    }
}

struct Off {
    host: RelayHost,
    relay: FakeRelay,
    tokens: Arc<CountingStore>,
    config: Arc<CountingConfig>,
    marks: Arc<CountingMarks>,
    auth: Arc<CountingAuth>,
    opened: Arc<AtomicU32>,
    kept_tokens: Arc<MemoryStore>,
    kept_config: Arc<MemoryConfig>,
    kept_marks: Arc<MemorySignedOut>,
}

impl Off {
    /// Every call the host made outside itself.
    fn calls(&self) -> (u32, u32, u32, u32, u32, u32, u32) {
        (
            self.relay.seen().spawned,
            self.tokens.calls.load(Ordering::SeqCst),
            self.config.calls.load(Ordering::SeqCst),
            self.marks.calls.load(Ordering::SeqCst),
            self.auth.calls.load(Ordering::SeqCst),
            self.opened.load(Ordering::SeqCst),
            self.host.inner.renews.load(Ordering::SeqCst),
        )
    }
}

/// A build with the relay saved everything sharing needs (settings, room password, sign-in)
/// and shared; then a build without it starts over the same `config.toml` and keyring.
fn off_over_a_ready_setup() -> Off {
    let kept_tokens = Arc::new(MemoryStore::default());
    let kept_config = Arc::new(MemoryConfig::default());
    let kept_marks = Arc::new(MemorySignedOut::default());
    let relay = FakeRelay::default();
    let with = RelayHost::with_availability(
        RelayDeps {
            config: kept_config.clone(),
            tokens: kept_tokens.clone(),
            signed_out: kept_marks.clone(),
            ..fake::deps(&relay, Arc::new(FakeAuth::default()))
        },
        true,
    );
    with.note_telemetry_on(true);
    with.feed(RelayFeed::Link(true));
    with.join_starts();
    with.set_settings(RelaySettingsRequest {
        settings: RelaySettings {
            enabled: true,
            address: RELAY.into(),
            room: "alpha".into(),
            member_name: None,
            groups: Selection::none().with(Group::Ship),
            team: true,
            ..RelaySettings::default()
        },
        password: Some(PASSWORD.into()),
    })
    .unwrap();
    with.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    })
    .unwrap();
    assert!(with.is_running(), "the setup shares with the relay on");
    // A relay signed out of once, kept in the marks.
    kept_marks.save(&["wss://old.example.org".into()]).unwrap();
    with.shutdown();

    let relay = FakeRelay::default();
    let tokens = Arc::new(CountingStore {
        inner: kept_tokens.clone(),
        calls: AtomicU32::new(0),
    });
    let config = Arc::new(CountingConfig {
        inner: kept_config.clone(),
        calls: AtomicU32::new(0),
    });
    let marks = Arc::new(CountingMarks {
        inner: kept_marks.clone(),
        calls: AtomicU32::new(0),
    });
    let auth = Arc::new(CountingAuth::default());
    let opened = Arc::new(AtomicU32::new(0));
    let o = opened.clone();
    let host = RelayHost::with_availability(
        RelayDeps {
            config: config.clone(),
            tokens: tokens.clone(),
            signed_out: marks.clone(),
            spawn: relay.spawn(),
            auth: auth.clone(),
            browser: Arc::new(move |_| {
                o.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }),
        },
        false,
    );
    Off {
        host,
        relay,
        tokens,
        config,
        marks,
        auth,
        opened,
        kept_tokens,
        kept_config,
        kept_marks,
    }
}

#[test]
fn every_condition_held_still_starts_nothing_without_the_relay() {
    let o = off_over_a_ready_setup();
    let h = &o.host;
    assert!(!h.available());
    h.set_telemetry_on(true);
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    let schema = starorg_telemetry::mock::schema();
    let st = starorg_telemetry::mock::MockGame::default().state;
    let f = crate::telemetry::mock_frame(&schema, 1, 0.5, &st);
    h.feed(RelayFeed::Frame(Arc::new(f.raw)));
    h.feed(RelayFeed::GameLog(
        json!({"armistice": true}),
        json!({"system": "Stanton"}),
    ));
    h.reconcile();
    assert!(!h.is_running());
    assert_eq!(
        o.calls(),
        NONE,
        "(spawned, keyring, config, marks, auth, browser, renew threads)"
    );
    let seen = o.relay.seen();
    assert!(seen.frames.is_empty() && seen.signals.is_empty() && seen.sessions.is_empty());
}

#[test]
fn no_command_signs_in_reads_the_keyring_or_changes_anything_without_the_relay() {
    let o = off_over_a_ready_setup();
    let h = &o.host;
    let refused = |r: CmdResult<RelayStatus>| {
        let e = r.expect_err("refused");
        assert_eq!(e.code, ErrorCode::NotImplemented);
        assert_eq!(e.message, NOT_AVAILABLE);
    };
    refused(h.sign_in());
    refused(h.paste_token(RelayTokenRequest {
        token: TOKEN.into(),
    }));
    refused(h.sign_out());
    refused(h.accept_join(LINK));
    refused(h.set_settings(RelaySettingsRequest {
        settings: RelaySettings::default(),
        password: Some(String::new()),
    }));
    let s = h.retry();
    assert!(!s.available);
    let s = h.cancel_sign_in();
    assert!(!s.available);
    let check = h.parse_link(LINK);
    assert!(check.join.is_none());
    assert_eq!(check.refused.unwrap().reason, "not_available");
    let s = h.status();
    assert_eq!(s, RelayStatus::unavailable());
    assert!(!s.sign_in.signed_in && s.groups.is_empty());
    assert!(!h.is_running());
    assert_eq!(
        o.calls(),
        NONE,
        "(spawned, keyring, config, marks, auth, browser, renew threads)"
    );
    // What the build with the relay kept is still there, unused.
    assert!(o.kept_tokens.get(Slot::RelayToken).unwrap().is_some());
    assert!(o.kept_tokens.get(Slot::RelayDoor).unwrap().is_some());
    let prefs = o.kept_config.load().unwrap();
    assert!(prefs.enabled);
    assert_eq!(prefs.room, "alpha");
    assert_eq!(o.kept_marks.load().unwrap(), vec!["wss://old.example.org"]);
}

/// What `crate::run` does with the relay at start, in its order, and what a window, the Plugins
/// list or the game may ask for later: over a setup left on (plugin, sharing, See my team, the
/// consent) nothing is read, sent or changed.
#[test]
fn the_start_and_every_later_step_do_nothing_without_the_relay() {
    let o = off_over_a_ready_setup();
    let before = RelayPrefs {
        plugin: true,
        team: true,
        ..o.kept_config.load().unwrap()
    };
    assert!(before.sharing(), "left on, with the consent");
    o.kept_config.save(&before).unwrap();
    let h = &o.host;
    h.settle_launch();
    h.sync_telemetry_on(|| true);
    h.settle_update();
    h.settle_left_on();
    h.feed(RelayFeed::Link(true));
    h.join_starts();
    assert!(!h.on() && !h.is_running());
    let facts = h.facts();
    assert!(!facts.plugin && facts.host.is_none() && facts.blocked_by.is_empty());
    assert_eq!(h.team(), RelayTeam::default());
    for e in [
        h.set_plugin(true).unwrap_err(),
        h.set_plugin(false).unwrap_err(),
        h.team_for_window().unwrap_err(),
        h.need_help(true).unwrap_err(),
        h.answer(RelayAnswer::Reconnect).unwrap_err(),
        h.answer(RelayAnswer::TryAgain).unwrap_err(),
    ] {
        assert_eq!(e.code, ErrorCode::NotImplemented);
    }
    assert_eq!(h.status(), RelayStatus::unavailable());
    h.set_telemetry_on(false);
    h.shutdown();
    assert_eq!(
        o.calls(),
        NONE,
        "(spawned, keyring, config, marks, auth, browser, renew threads)"
    );
    assert!(h.take_log().is_empty(), "nothing to say about it");
    assert_eq!(o.kept_config.load().unwrap(), before);
    assert_eq!(o.kept_marks.load().unwrap(), vec!["wss://old.example.org"]);
    assert!(o.kept_tokens.get(Slot::RelayToken).unwrap().is_some());
    assert!(o.kept_tokens.get(Slot::RelayDoor).unwrap().is_some());
}

#[test]
fn the_secret_helpers_refuse_without_the_relay() {
    let o = off_over_a_ready_setup();
    let h = &o.host;
    assert!(h.read_slot(Slot::RelayToken).is_none());
    assert!(h.write_slot(Slot::RelayToken, "x").is_err());
    assert!(h.delete_slot(Slot::RelayToken).is_err());
    let relay = RelayAddress::parse_setting(RELAY).unwrap();
    let token = ClientToken::parse(TOKEN).unwrap().for_relay(&relay);
    h.renew(1, &relay, &token);
    assert_eq!(
        o.calls(),
        NONE,
        "(spawned, keyring, config, marks, auth, browser, renew threads)"
    );
    assert!(o.kept_tokens.get(Slot::RelayToken).unwrap().is_some());
}

#[test]
fn an_app_host_follows_the_build_switch() {
    let relay = FakeRelay::default();
    let h = RelayHost::new(fake::deps(&relay, Arc::new(FakeAuth::default())));
    assert_eq!(h.available(), RELAY_AVAILABLE);
    assert_eq!(h.status().available, RELAY_AVAILABLE);
    assert_eq!(RELAY_AVAILABLE, cfg!(feature = "relay"));
}

#[test]
fn the_signed_out_marks_are_never_read_or_written_without_the_relay() {
    let o = off_over_a_ready_setup();
    let h = &o.host;
    let relay = RelayAddress::parse_setting(RELAY).unwrap();
    {
        let mut c = lock(&h.inner.secrets);
        // Counted as every relay signed out of, without opening the file.
        assert_eq!(h.signed_out_marks(&mut c), vec![ANY_RELAY.to_string()]);
        assert!(h.unmark_locked(&mut c, &relay).is_err());
    }
    assert!(h.forget_token(&o.kept_config.load().unwrap()).is_err());
    let token = ClientToken::parse(TOKEN).unwrap().for_relay(&relay);
    let stored = h.store_token_if(&token, &relay, true, |_, _| true);
    assert!(stored.is_err());
    assert_eq!(o.calls(), NONE);
    assert_eq!(o.kept_marks.load().unwrap(), vec!["wss://old.example.org"]);
    assert!(o.kept_tokens.get(Slot::RelayToken).unwrap().is_some());
}

/// A publisher that asks for a new sign-in at every look (a renewal is due).
struct AsksSignIn;

impl PublisherPort for AsksSignIn {
    fn close_code(&self) -> Option<u16> {
        None
    }
    fn set_frame(&self, _: Value) {}
    fn set_signals(&self, _: Value) {}
    fn set_session(&self, _: Value) {}
    fn set_selection(&self, _: Selection) {}
    fn set_token(&self, _: ClientToken) {}
    fn retry(&self) {}
    fn status(&self) -> Status {
        Status::NeedsSignIn
    }
    fn status_changed(&mut self) -> Option<Status> {
        Some(Status::NeedsSignIn)
    }
    fn frames_sent(&self) -> u64 {
        0
    }
    fn team(&self) -> Team {
        Team::default()
    }
    fn team_changed(&mut self) -> bool {
        true
    }
    fn team_pulses(&self) -> Pulses {
        Pulses {
            downs: 1,
            deads: 1,
            helps: 1,
        }
    }
    fn set_help(&self, _: Option<HelpCall>) {}
    fn help_ready(&self) -> bool {
        true
    }
}

#[test]
fn the_watcher_starts_no_renewal_thread_without_the_relay() {
    let o = off_over_a_ready_setup();
    let h = &o.host;
    let relay = RelayAddress::parse_setting(RELAY).unwrap();
    let token = ClientToken::parse(TOKEN).unwrap().for_relay(&relay);
    // Even a publisher somehow there and asking for a renewal: nothing is watched or renewed.
    h.state().run = Some(Run {
        epoch: 7,
        key: RunKey {
            origin: relay.origin().to_string(),
            room: "alpha".into(),
            door: Door::Password(Secret::new(PASSWORD.to_string())),
            member: None,
            mode: Mode::PublishReceive,
            room_id: None,
        },
        told: Pulses::default(),
        relay: relay.clone(),
        port: Box::new(AsksSignIn),
        token,
    });
    assert!(
        !h.watch_once(7, &mut Instant::now()),
        "watched without the relay"
    );
    h.watch(7);
    std::thread::sleep(WATCH_EVERY * 3);
    assert!(!h.state().refresh_tried);
    assert_eq!(o.calls(), NONE);
    h.state().run = None;
}
