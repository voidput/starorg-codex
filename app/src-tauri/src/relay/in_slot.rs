//! Tests: a relay host in the slot over a test's stand-ins. The tests of the relay host
//! (`relay/tests*.rs`, `relay/tests/team.rs`) run on it in a `relay-plugin` build and on the
//! built-in relay's in every other, so what the host decides is checked in both under the same
//! names. The connection to the plugin, its real stores and the plugin itself have their tests in
//! `plugins/sandbox/relay`; `ported.rs` there has every old name and where it is now.

use super::super::fake::{self, FakeAuth, FakeRelay};
use super::super::tests as t;
use super::*;
use starorg_core::appdirs::AppDirs;
use starorg_plugin_net::{Policy, SystemResolver};

/// The test's settings, with the secrets kept per address as [`SlotConfig`] says it.
struct ByAddress(Arc<dyn RelayConfigStore>);

impl RelayConfigStore for ByAddress {
    fn load(&self) -> Result<RelayPrefs, String> {
        self.0.load()
    }
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        self.0.save(prefs)
    }
    fn secrets_by_address(&self) -> bool {
        true
    }
}

/// The test's relay server; a token is renewed by the plugin, not by the app.
struct PluginRenews(Arc<dyn RelayAuth>);

impl RelayAuth for PluginRenews {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        self.0.sign_in(relay, open, cancel)
    }
    fn refresh(&self, _: &RelayAddress, _: &ClientToken) -> Result<TokenGrant, String> {
        panic!("the app renewed a token")
    }
    fn renews(&self) -> bool {
        false
    }
    fn answers(&self, relay: &RelayAddress) -> Result<(), String> {
        self.0.answers(relay)
    }
    fn my_rooms(&self, relay: &RelayAddress, token: &ClientToken) -> starorg_relay::MyRooms {
        self.0.my_rooms(relay, token)
    }
}

impl RelayHost {
    /// The plugin is installed, on, and its launch was settled: a test settles it itself.
    pub(crate) fn in_slot(deps: RelayDeps, available: bool) -> RelayHost {
        let dir = tempfile::tempdir().unwrap();
        // Of the slot's own settings only the confirmed addresses are asked for here: none.
        let config = Arc::new(SlotConfig::new(AppDirs::under(dir.path())));
        let link = Link::new(Arc::new(SystemResolver), |_| Policy {
            confirmed: starorg_plugin_net::Confirmed::PUBLIC_ONLY,
            own_ports: Vec::new(),
            strict: false,
        });
        let deps = RelayDeps {
            config: Arc::new(ByAddress(deps.config)),
            auth: Arc::new(PluginRenews(deps.auth)),
            ..deps
        };
        let host = Self::with_slot(deps, available, link, config);
        if available {
            let side = host.inner.slot.as_ref().unwrap();
            *lock(&side.gate) = Gate {
                open: true,
                settled: true,
                package: Some(PackageState::Ready),
            };
            side.config.set_open(true);
            host.inner.plugin.store(true, Ordering::SeqCst);
        }
        host
    }
}

// --- A token the plugin renewed ---------------------------------------------------------------
// The renewal itself is the plugin's; what the host does with the new token is here, against the
// same cases as the app's own renewals (`relay/tests.rs`, built without `relay-plugin`).

fn sharing_over(
    signed_out: Arc<dyn SignedOutStore>,
) -> (
    RelayHost,
    FakeRelay,
    Arc<FakeAuth>,
    Arc<crate::tokens::MemoryStore>,
) {
    let (relay, auth) = (FakeRelay::default(), Arc::new(FakeAuth::default()));
    let tokens = Arc::new(crate::tokens::MemoryStore::default());
    let h = t::on(RelayDeps {
        tokens: tokens.clone(),
        signed_out,
        ..fake::deps(&relay, auth.clone())
    });
    t::ready(&h);
    h.reconcile();
    assert!(h.is_running());
    (h, relay, auth, tokens)
}

fn sharing() -> (
    RelayHost,
    FakeRelay,
    Arc<FakeAuth>,
    Arc<crate::tokens::MemoryStore>,
) {
    sharing_over(Arc::new(MemorySignedOut::default()))
}

fn renewed(relay: &RelayAddress) -> ClientToken {
    ClientToken::parse(t::RENEWED).unwrap().for_relay(relay)
}

fn kept(tokens: &crate::tokens::MemoryStore) -> Option<String> {
    tokens.get(Slot::RelayToken).unwrap().map(|(text, _)| text)
}

/// Longer ago than [`LINK_GRACE`].
fn link_lost(h: &RelayHost) {
    let mut s = h.state();
    s.live = false;
    s.lost_at = Some(
        Instant::now()
            .checked_sub(LINK_GRACE + Duration::from_secs(1))
            .expect("an instant before the grace time"),
    );
}

#[test]
fn a_renewed_token_after_a_sign_out_is_dropped() {
    let (h, relay, _, tokens) = sharing();
    let (_, addr, old) = t::running(&h);
    h.sign_out().unwrap();
    h.take_log();
    h.plugin_renewed(&renewed(&addr), &addr, &old);
    assert_eq!(kept(&tokens), None, "the renewal put the sign-in back");
    h.retry();
    let s = h.settled_status();
    assert!(!s.sign_in.signed_in && !h.is_running());
    assert_eq!(s.sign_in.error, None, "an error on a signed-out card");
    assert!(s.blocked_by.contains(&RelayBlock::SignedOut));
    assert_eq!(relay.seen().spawned, 1);
    let log = h.take_log();
    assert!(log.iter().any(|(_, l)| l.contains("dropped (signed out")));
    assert!(!log.iter().any(|(l, _)| *l == LogLevel::Warn), "{log:?}");
}

#[test]
fn a_renewed_token_of_a_replaced_sign_in_is_dropped() {
    let (h, _, _, tokens) = sharing();
    let (_, addr, old) = t::running(&h);
    h.paste_token(RelayTokenRequest {
        token: t::OTHER_ACCOUNT.into(),
    })
    .unwrap();
    h.plugin_renewed(&renewed(&addr), &addr, &old);
    assert!(kept(&tokens).unwrap().contains(t::OTHER_ACCOUNT));
    let other = ClientToken::parse(t::OTHER_ACCOUNT).unwrap();
    assert!(t::running(&h).2 == other.for_relay(&addr));
}

#[test]
fn a_renewed_token_is_kept_without_a_restart_and_leaves_the_marks() {
    let marks = Arc::new(t::CountingMarks::default());
    *lock(&marks.inner.0) = vec![
        t::origin_of(t::OTHER),
        ANY_RELAY.to_string(),
        format!("{LET_IN}{}", t::origin_of(t::RELAY)),
    ];
    let (h, relay, _, tokens) = sharing_over(marks.clone());
    let before = lock(&marks.inner.0).clone();
    let saves = marks.saves.load(Ordering::SeqCst);
    let (epoch, addr, old) = t::running(&h);
    h.plugin_renewed(&renewed(&addr), &addr, &old);
    h.reconcile();
    assert!(kept(&tokens).unwrap().contains(t::RENEWED));
    assert!(h.take_log().iter().any(|(_, l)| l.contains("renewed")));
    let (now, _, token) = t::running(&h);
    assert_eq!((now, relay.seen().spawned), (epoch, 1), "a restart for it");
    assert!(token == renewed(&addr));
    // It has it already: nothing is handed back to it.
    assert_eq!(relay.seen().tokens, 0);
    assert_eq!(*lock(&marks.inner.0), before);
    assert_eq!(marks.saves.load(Ordering::SeqCst), saves, "marks written");
}

#[test]
fn a_renewed_token_that_outlives_its_publisher_is_the_next_ones() {
    let (h, _, _, tokens) = sharing();
    let (epoch, addr, old) = t::running(&h);
    // Another room restarts the publisher before the host is told, on the token kept.
    t::save(
        &h,
        t::settings(true, t::RELAY, "beta", t::ship()),
        Some(t::PASSWORD),
    );
    let (next, _, _) = t::running(&h);
    assert_ne!(next, epoch, "not restarted");
    h.plugin_renewed(&renewed(&addr), &addr, &old);
    assert!(kept(&tokens).unwrap().contains(t::RENEWED));
    let (now, _, token) = t::running(&h);
    assert_eq!(now, next);
    assert!(token == renewed(&addr));
}

#[test]
fn a_renewed_token_kept_during_a_reconcile_reaches_what_it_starts() {
    let (h, _, _, tokens) = sharing();
    let (epoch, addr, old) = t::running(&h);
    // Kept right after the reconcile's read of the old one, before it acts.
    let once = Mutex::new(Some((h.clone(), renewed(&addr), addr.clone(), old)));
    *lock(&h.inner.after_eval) = Some(Arc::new(move || {
        if let Some((h, new, addr, old)) = lock(&once).take() {
            h.plugin_renewed(&new, &addr, &old);
        }
    }));
    t::save(
        &h,
        t::settings(true, t::RELAY, "beta", t::ship()),
        Some(t::PASSWORD),
    );
    *lock(&h.inner.after_eval) = None;
    assert!(kept(&tokens).unwrap().contains(t::RENEWED));
    let (next, _, token) = t::running(&h);
    assert_ne!(next, epoch, "not restarted");
    assert!(token == renewed(&addr), "started on the replaced token");
}

/// The relay asks for a sign-in: the app renews nothing itself, and the end of the game's stream
/// still stops the publisher in its time.
#[test]
fn the_app_renews_nothing_and_the_grace_time_ends() {
    let (h, relay, auth, _) = sharing();
    t::until("connected", || {
        matches!(h.settled_status().publisher, Status::Connected { .. })
    });
    relay.set_status(Status::NeedsSignIn);
    t::until("seen", || {
        h.settled_status().publisher == Status::NeedsSignIn
    });
    std::thread::sleep(WATCH_EVERY * 3);
    assert_eq!(h.inner.renews.load(Ordering::SeqCst), 0);
    assert_eq!(*lock(&auth.refreshed), 0);
    assert!(h.is_running());
    link_lost(&h);
    t::until("the grace time's stop", || !h.is_running());
    assert_eq!(h.inner.renews.load(Ordering::SeqCst), 0);
}
