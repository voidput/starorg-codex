//! The relay host with a sandboxed plugin behind it (docs/plans/specs/plugin-sandbox.md section
//! 9, "The session has a gate", and docs/plans/specs/relay-plugin.md): only with the feature
//! `relay-plugin`.
//!
//! The settings, the consent, the group filter, the sign-in, the reconnect question and the
//! leave clock are the ones of the built-in relay, over `[relay_plugin]` and secrets of their
//! own. What differs is who speaks to the relay ([`crate::plugins::sandbox::relay`]) and the
//! **gate**: [`RelayHost::on`] is true only while the plugin's package may run, its switch is on
//! and it has not failed. While the gate is closed nothing here sends, asks, or opens the keyring.

use super::*;
use crate::contract::relay_slot::RelayAddressNeed;
use crate::plugins::sandbox::relay::Link;
use crate::plugins::sandbox::relay::store::SlotConfig;
use starorg_plugin_host::sandbox::PackageState;
use std::sync::OnceLock;

#[cfg(test)]
#[path = "in_slot.rs"]
mod in_slot;

/// What the relay host has with a sandboxed plugin.
pub struct Side {
    link: Arc<Link>,
    config: Arc<SlotConfig>,
    gate: Mutex<Gate>,
    /// What 2.0 to 2.2 left on this PC. Once, by [`crate::plugins::sandbox::relay`].
    old: OnceLock<old::OldRelay>,
}

#[derive(Default)]
struct Gate {
    /// As the plugin's slot last said.
    open: bool,
    /// The launch was settled: by the first opening, or by finding the gate closed before one.
    settled: bool,
    package: Option<PackageState>,
}

/// Ends a hold of [`State::holds`], also after a panic.
struct Hold<'a>(&'a RelayHost);

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.state().holds -= 1;
    }
}

impl RelayHost {
    /// A host whose connection is the plugin's behind `link`. Its gate is closed.
    pub fn with_slot(
        deps: RelayDeps,
        available: bool,
        link: Arc<Link>,
        config: Arc<SlotConfig>,
    ) -> Self {
        let side = Side {
            link: link.clone(),
            config,
            gate: Mutex::default(),
            old: OnceLock::new(),
        };
        let host = Self::made(deps, available, false, Some(side));
        // Weak: the link is the host's.
        let (renewed, forgotten) = (Arc::downgrade(&host.inner), Arc::downgrade(&host.inner));
        link.set_host(
            Box::new(move |new, relay, old| {
                if let Some(inner) = renewed.upgrade() {
                    Self { inner }.plugin_renewed(new, relay, old);
                }
            }),
            Box::new(move |token| {
                if let Some(inner) = forgotten.upgrade() {
                    Self { inner }.plugin_forgot(token);
                }
            }),
        );
        host
    }

    /// The connection to the sandboxed plugin; `None`: a host without one.
    pub fn slot(&self) -> Option<&Arc<Link>> {
        self.inner.slot.as_ref().map(|s| &s.link)
    }

    pub(super) fn about_to(&self, why: Why, by_user: bool) {
        use starorg_plugin_api::wasm::StopReason as R;
        if let Some(link) = self.slot() {
            let reason = match why {
                Why::Switch => R::ModeChange,
                Why::Settings => R::SettingsChange,
                Why::Groups => R::GroupOff,
                Why::SignIn => R::SignInChange,
                Why::TryAgain => R::TryAgain,
                Why::Session => R::HostSession,
            };
            link.about_to(reason, by_user);
        }
    }

    /// Settles `[relay]` for a later start of 2.0 to 2.2, at every start; the rest waits for the
    /// user ([`old`]).
    pub fn set_old(&self, old: old::OldRelay) {
        let Some(side) = &self.inner.slot else {
            return;
        };
        if let Some((level, line)) = old.settle() {
            self.state().note(level, line);
        }
        let _ = side.old.set(old);
    }

    pub(super) fn old_relay(&self) -> Option<&old::OldRelay> {
        self.inner.slot.as_ref()?.old.get()
    }

    /// As the plugin's slot last said it.
    pub(super) fn package(&self) -> Option<PackageState> {
        lock(&self.inner.slot.as_ref()?.gate).package
    }

    /// The plugin is not installed.
    pub(super) fn no_package(&self) -> bool {
        self.package() == Some(PackageState::NotInstalled)
    }

    /// Why a join link cannot be followed yet; `None`: it can, or nobody knows yet.
    pub fn missing_plugin(&self) -> Option<RelayLinkRefusal> {
        let side = self.inner.slot.as_ref()?;
        match lock(&side.gate).package? {
            PackageState::Ready => None,
            PackageState::NotInstalled => Some(RelayLinkRefusal::needs_plugin()),
            other => Some(RelayLinkRefusal::plugin_not_ready(&other.text())),
        }
    }

    /// What the plugin's slot is now: its package, and may the relay be used (the package may
    /// run, the switch is on, it has not failed). Said at every pass of the plugin host, under
    /// its lock: never waits for the keyring, and opening goes on on a thread of its own.
    pub fn set_gate(&self, package: PackageState, open: bool) {
        let Some(side) = &self.inner.slot else {
            return;
        };
        let (was, unsettled, before) = {
            let mut g = lock(&side.gate);
            let unsettled = !open && !g.settled && self.available();
            g.settled |= unsettled;
            (
                std::mem::replace(&mut g.open, open),
                unsettled,
                g.package.replace(package),
            )
        };
        let none = |p| p == PackageState::NotInstalled;
        if before.is_some_and(none) != none(package) {
            // The team parts of every window say whether the plugin is there.
            self.tell_team();
        }
        let blocked = |p| matches!(p, PackageState::BlockedByStarorg(_));
        if blocked(package) && !before.is_some_and(blocked) && self.available() {
            // Also one that was blocked before this backend was there to hear of it.
            if was {
                self.close_gate("the plugin is blocked");
            }
            // Said again with every read of the stop list, so also after a write that failed.
            let _ = self.plugin_consent_ended();
            return;
        }
        match (was, open) {
            (false, true) => self.open_gate(),
            (true, false) => self.close_gate("the plugin may not run now"),
            _ => {}
        }
        if unsettled {
            self.settle_off();
        }
    }

    /// The launch with a plugin that may not run: what was left on goes off, with nothing to
    /// reconnect to. When the plugin may run later, nothing is asked and nothing starts by
    /// itself.
    fn settle_off(&self) {
        if let Some(side) = &self.inner.slot
            && let Err(e) = side.config.end_consent()
        {
            self.left_on(&e);
        }
    }

    fn wants_open(&self) -> bool {
        let side = self.inner.slot.as_ref();
        side.is_some_and(|s| lock(&s.gate).open)
    }

    fn open_gate(&self) {
        if !self.available() {
            return;
        }
        let me = self.clone();
        let started = std::thread::Builder::new()
            .name("starorg-relay-open".into())
            .spawn(move || me.opened());
        #[cfg(test)]
        if let Ok(t) = started {
            lock(&self.inner.starts).push(t);
        }
        #[cfg(not(test))]
        drop(started);
    }

    fn opened(&self) {
        let Some(side) = &self.inner.slot else {
            return;
        };
        let hold = {
            let mut s = self.state();
            if s.closed || !self.wants_open() || self.on() {
                return;
            }
            side.config.set_open(true);
            self.inner.plugin.store(true, Ordering::SeqCst);
            s.inputs += 1;
            // Nothing starts before the launch is settled.
            s.holds += 1;
            Hold(self)
        };
        self.drop_cache();
        let settled = std::mem::replace(&mut lock(&side.gate).settled, true);
        if !settled {
            self.settle_launch();
            if !self.on() {
                // Closed in the middle of it: what it did not switch off would start at the next
                // opening.
                self.settle_off();
            }
        }
        drop(hold);
        self.reconcile();
        if !settled {
            self.settle_left_on();
        }
        self.changed();
    }

    /// The connection goes at once, with a sign-in under way, the question and the clock.
    /// Nothing is written.
    fn close_gate(&self, why: &str) {
        let Some(side) = &self.inner.slot else {
            return;
        };
        side.config.set_open(false);
        let stopped = {
            let mut s = self.state();
            self.inner.plugin.store(false, Ordering::SeqCst);
            s.cancel.store(true, Ordering::Relaxed);
            s.signin_error = None;
            s.inputs += 1;
            self.session_closed(&mut s);
            self.stop_locked(&mut s, why)
        };
        // Not by waiting for a keyring prompt; what stays is not read and goes at the opening.
        if let Ok(mut c) = self.inner.secrets.try_lock() {
            let token_writes = c.token_writes + 1;
            *c = SecretCache {
                token_writes,
                ..SecretCache::default()
            };
        }
        if stopped {
            self.emit(Status::Off, 0);
        }
        self.tell_ask();
    }

    pub(super) fn drop_cache(&self) {
        let mut c = lock(&self.inner.secrets);
        let token_writes = c.token_writes + 1;
        *c = SecretCache {
            token_writes,
            ..SecretCache::default()
        };
    }

    /// The user switched the plugin off: sharing is off too, with nothing to reconnect to. The
    /// rest stays as it is.
    pub fn plugin_switched_off(&self) {
        let Some(side) = &self.inner.slot else {
            return;
        };
        if std::mem::replace(&mut lock(&side.gate).open, false) {
            self.close_gate("the plugin was turned off");
        }
        if let Err(e) = side.config.sharing_off() {
            self.left_on(&e);
        }
    }

    /// Stop sharing while the gate is closed: nothing is sent now, and nothing is when it opens.
    pub(super) fn stop_closed(&self) -> CmdResult<()> {
        let Some(side) = self.inner.slot.as_ref().filter(|_| self.available()) else {
            return self.need_on();
        };
        self.change_stopping(RelayBlock::RelayOff.describe(), || {
            side.config.sharing_off()
        })
        .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")))
    }

    /// The consent was for the code that was installed: an update, a block, a changed file or a
    /// removal ends it. Sharing and See my team are off with nothing to reconnect to. May be said
    /// again as long as a block stands. Called while the plugin files are held: it never waits
    /// for the plugin host or the keyring. An error: the file still has it, and only this run
    /// reads it as off, so no other code may take the plugin's place.
    pub fn plugin_consent_ended(&self) -> Result<(), String> {
        let Some(side) = &self.inner.slot else {
            return Ok(());
        };
        if std::mem::replace(&mut lock(&side.gate).open, false) {
            self.close_gate("the plugin was changed or stopped");
        }
        match side.config.end_consent() {
            Ok(false) => {}
            Ok(true) => self.state().note(
                LogLevel::Info,
                "Telemetry relay: the plugin was changed or stopped; sharing and See my team are \
                 off until you start them again"
                    .into(),
            ),
            Err(e) => {
                self.left_on(&e);
                return Err(e);
            }
        }
        Ok(())
    }

    /// The file still has it on: this run reads it as off ([`Inner::masked`]).
    fn left_on(&self, why: &str) {
        self.inner.masked.store(true, Ordering::SeqCst);
        self.state().note(
            LogLevel::Warn,
            format!(
                "Telemetry relay: config.toml could not be saved ({why}); sharing and See my \
                 team stay off in this run until you start them"
            ),
        );
    }

    /// The plugin was removed: its secrets for every address go, and the room id.
    pub fn plugin_removed(&self) -> Result<(), String> {
        let Some(side) = &self.inner.slot else {
            return Ok(());
        };
        let ended = self.plugin_consent_ended();
        self.drop_cache();
        let forgotten = side.config.forget_all(&*self.deps().tokens);
        ended
            .map_err(|e| format!("config.toml not saved: {e}"))
            .and(forgotten)
    }

    /// The user accepted a join link while the plugin is off: its address and room are saved
    /// first, so that switching the plugin on can only ever connect to them, never to the room
    /// before. The invite follows with [`Self::accept_join`], once the plugin is on. An error
    /// changes nothing.
    pub fn join_before_on(&self, link: &str) -> CmdResult<()> {
        let Some(side) = &self.inner.slot else {
            return Ok(());
        };
        if !self.available() {
            return Err(not_available());
        }
        if let Some(refused) = self.missing_plugin() {
            return Err(err(ErrorCode::Invalid, refused.message));
        }
        let j = starorg_relay::parse_join_link(link)
            .map_err(|e| err(ErrorCode::Invalid, e.to_string()))?;
        self.change(|| {
            side.config.join(|p| {
                if leaves_room(p, &j) {
                    p.room_id = None;
                    p.team = false;
                }
                p.address = j.relay.origin().to_string();
                p.room.clone_from(&j.room);
            })
        })
        .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")))
    }

    /// The kinds of address on the user's own network that they allow the relay in Settings to
    /// be at. For that address only.
    pub fn confirm_address(&self, private: bool, loopback: bool) -> CmdResult<RelayStatus> {
        self.need_on()?;
        let prefs = self.load_prefs();
        let relay = RelayAddress::parse_setting(&prefs.address)
            .map_err(|_| err(ErrorCode::Invalid, "Enter the relay address first."))?;
        if let Some(side) = &self.inner.slot {
            side.config
                .confirm(relay.origin(), (private, loopback))
                .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")))?;
        }
        Ok(self.retry())
    }

    /// The kinds of address the saved relay needs the user's word for, by a lookup of its name.
    /// None for a name that cannot be looked up: the connection says so itself.
    pub fn check_address(&self) -> CmdResult<RelayAddressNeed> {
        self.need_on()?;
        let (Ok(relay), Some(link)) = (
            RelayAddress::parse_setting(&self.load_prefs().address),
            self.slot(),
        ) else {
            return Ok(RelayAddressNeed::default());
        };
        let (private, loopback) = link
            .needs(&relay)
            .map_err(|why| err(ErrorCode::Invalid, format!("Relay address: {why}.")))?;
        Ok(RelayAddressNeed {
            origin: relay.origin().to_string(),
            private,
            loopback,
        })
    }

    /// [`Self::confirm_address`] for what the user was shown: never for an address saved since.
    /// What was allowed for this address before stays.
    pub fn allow_address(&self, shown: &RelayAddressNeed) -> CmdResult<RelayStatus> {
        self.need_on()?;
        let now = RelayAddress::parse_setting(&self.load_prefs().address);
        if now.is_ok_and(|r| r.origin() != shown.origin) {
            return Err(err(
                ErrorCode::Stale,
                "The relay address was changed. Look at it again.",
            ));
        }
        let before = self.inner.slot.as_ref().map(|s| {
            let (c, _) = s.config.network(&shown.origin);
            (c.private, c.loopback)
        });
        let (private, loopback) = before.unwrap_or_default();
        self.confirm_address(private || shown.private, loopback || shown.loopback)
    }

    /// The plugin renewed `old` for `relay`: kept only while `old` is still the sign-in, as a
    /// renewal of the app's own ([`Self::renew`]).
    fn plugin_renewed(&self, new: &ClientToken, relay: &RelayAddress, old: &ClientToken) {
        if !self.on() {
            return;
        }
        let stored = self.store_token_if(new, relay, false, |_, kept| {
            kept.is_some_and(|k| k.token == *old)
        });
        let mut s = self.state();
        match stored {
            Ok(false) => s.note(
                LogLevel::Info,
                format!(
                    "Telemetry relay: renewed sign-in to {} dropped (signed out or replaced meanwhile)",
                    relay.host()
                ),
            ),
            Ok(true) => {
                s.inputs += 1;
                s.signin_error = None;
                if let Some(run) = s.run.as_mut().filter(|r| r.token == *old) {
                    run.token = new.clone();
                }
                if s.lines
                    .note(LinkLine::Renewed, relay.host(), Instant::now())
                {
                    s.note(
                        LogLevel::Info,
                        format!("Telemetry relay: sign-in to {} renewed", relay.host()),
                    );
                }
            }
            Err(e) => {
                if let Some(run) = s.run.as_mut().filter(|r| r.token == *old) {
                    run.token = new.clone();
                }
                s.note(
                    LogLevel::Warn,
                    format!("Telemetry relay: renewed sign-in not kept: {}", e.message),
                );
            }
        }
    }

    /// The plugin has no more use for `token`, the one it was given.
    fn plugin_forgot(&self, token: &ClientToken) {
        self.change(|| {
            let kept = Self::kept_in(&mut |slot| self.read_slot(slot));
            if kept.is_some_and(|k| k.token == *token) && self.delete_slot(Slot::RelayToken).is_ok()
            {
                self.state().note(
                    LogLevel::Info,
                    "Telemetry relay: the relay ended the sign-in; it was removed".into(),
                );
            }
        });
    }
}
