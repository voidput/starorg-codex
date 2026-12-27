//! Between runs of the app and while the game is closed (docs/plans/specs/telemetry-relay.md,
//! "Relaunch and a closed game"):
//!
//! - **At launch nothing joins a room by itself.** Sharing and See my team left on when the app
//!   last closed are switched off before anything can start ([`RelayHost::settle_launch`]) and
//!   kept as `[relay] resume`; the window asks "Reconnect?" ([`RelayAsk`]). Unless `[relay]
//!   on_start = "reconnect"`, the choice for the behaviour before 2.2.
//! - **What is checked before asking** ([`RelayHost::check_ask`]): only whether the relay
//!   server answers (`GET /healthz`: no token, no room, no name) and whether a sign-in for it is
//!   kept on this PC (the keyring; nothing sent). The relay's protocol has no way to ask whether
//!   a room is open without joining it (a `hello` joins, and the room sees it), so the question
//!   never says the room is open. After Reconnect, a refusal "wrong room or password" turns it
//!   into "the room has closed, or its password changed" ([`RelayAskCheck::Closed`]).
//! - **The game-closed clock** ([`LeaveClock`]): with sharing or See my team on and no live game
//!   stream (the link the relay host already follows; no process scan of its own), after
//!   `[relay] leave_after_min` minutes the room is left as Stop sharing leaves it (the sign-in is
//!   kept) and what was on is kept as `resume`; when the game comes back the window asks again.
//!   The game coming back first cancels it; "Stay connected" cancels it for this time the game
//!   is closed. A run that never saw the game starts it at the click. Monotonic time only.
//!
//! A short loss of the network while the game runs is not this: the publisher's own backoff
//! goes on as before, and it ends with the publisher when the clock leaves the room.

use super::*;
use crate::contract::relay::{RelayAnswer, RelayAsk, RelayAskCheck, RelayAskWhy, RelayLeave};
use starorg_core::config::{RelayOnStart, RelayResume};

/// How often the clock's own thread looks (the status shows whole minutes).
const LEAVE_EVERY: Duration = Duration::from_secs(1);

/// The game-closed clock: when the game went away, and whether the user asked to stay. Pure:
/// every time comes in from the caller (monotonic [`Instant`]s), so tests pass their own.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LeaveClock {
    since: Option<Instant>,
    stayed: bool,
}

impl LeaveClock {
    /// The game is not there from `now`; a clock already running keeps its start.
    pub fn start(&mut self, now: Instant) {
        if self.since.is_none() {
            *self = Self {
                since: Some(now),
                stayed: false,
            };
        }
    }

    /// The game is back, or nothing is on any more: no clock.
    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    /// "Stay connected": no leaving for this time the game is closed.
    pub fn stay(&mut self) {
        if self.since.is_some() {
            self.stayed = true;
        }
    }

    /// Counting down (started, not stayed).
    pub fn running(&self) -> bool {
        self.since.is_some() && !self.stayed
    }

    pub fn stayed(&self) -> bool {
        self.since.is_some() && self.stayed
    }

    /// The time left at `now` with `after` (`None`: never leave), while it runs.
    pub fn left(&self, now: Instant, after: Option<Duration>) -> Option<Duration> {
        let since = self.since.filter(|_| !self.stayed)?;
        Some(after?.saturating_sub(now.saturating_duration_since(since)))
    }

    /// The room is to be left at `now`.
    pub fn due(&self, now: Instant, after: Option<Duration>) -> bool {
        self.left(now, after) == Some(Duration::ZERO)
    }
}

/// The question as the host keeps it.
#[derive(Debug, Clone)]
pub(super) struct Ask {
    why: RelayAskWhy,
    check: RelayAskCheck,
    room: String,
    host: String,
    resume: RelayResume,
    reason: Option<String>,
    signed_in: bool,
}

/// The host's part of it, in [`State`].
#[derive(Debug, Default)]
pub(super) struct Session {
    pub(super) leave: LeaveClock,
    /// `[relay] leave_after_min` as last reconciled (`None`: never).
    leave_after: Option<Duration>,
    /// Sharing or See my team is switched on, as last reconciled.
    switches_on: bool,
    /// The app left the room by itself after this many minutes without the game.
    left: Option<u32>,
    ask: Option<Ask>,
    /// Counts the checks: one that comes back after another started is dropped.
    ask_gen: u64,
    /// After Reconnect: a refusal of the room turns into "the room has closed".
    watch_refusal: bool,
    /// The clock's thread runs.
    driver: bool,
}

impl Session {
    pub(super) fn new() -> Self {
        Self {
            leave_after: minutes(starorg_core::config::RelayLeaveAfter::default().get()),
            ..Self::default()
        }
    }

    /// Something was switched on by a click (or Reconnect): the question and "left the room"
    /// are answered.
    fn switched_on(&mut self) {
        self.ask = None;
        self.left = None;
    }
}

fn minutes(m: Option<u32>) -> Option<Duration> {
    m.map(|m| Duration::from_secs(u64::from(m) * 60))
}

/// Why the app left a room by itself (the Activity line of the stop).
fn left_why(mins: u32) -> String {
    format!("the game was closed for {mins} minutes")
}

impl RelayHost {
    /// The clock's time: monotonic. Tests move it with [`Self::advance`].
    pub(crate) fn now(&self) -> Instant {
        #[cfg(test)]
        {
            Instant::now()
                + Duration::from_millis(self.inner.skew.load(std::sync::atomic::Ordering::SeqCst))
        }
        #[cfg(not(test))]
        {
            Instant::now()
        }
    }

    /// Tests: the clock goes on by `d` (nothing sleeps).
    #[cfg(test)]
    pub(crate) fn advance(&self, d: Duration) {
        self.inner.skew.fetch_add(
            u64::try_from(d.as_millis()).unwrap_or(u64::MAX),
            std::sync::atomic::Ordering::SeqCst,
        );
    }

    /// Who is told that the question or the leave clock changed (the window reads the status).
    pub fn set_ask_emitter(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.inner.on_ask) = Some(f);
    }

    pub(super) fn tell_ask(&self) {
        let f = lock(&self.inner.on_ask).clone();
        if let Some(f) = f {
            f();
        }
        self.changed();
    }

    /// At launch, before anything else may start (the first relay step in `lib.rs`): with
    /// "Ask before reconnecting" (the default) sharing and See my team left on are switched
    /// off and kept as `resume`, and the question opens with a check of the relay. With
    /// "Reconnect by myself" what `resume` holds is switched on again. Reads and writes
    /// `config.toml` only; the check runs on its own thread.
    pub fn settle_launch(&self) {
        if !self.on() {
            return;
        }
        let ask = self.change(|| {
            let p = self.load_prefs();
            let on = RelayResume {
                share: p.enabled,
                team: p.team,
            };
            match p.on_start {
                RelayOnStart::Ask => {
                    let resume = if on.any() { on } else { p.resume };
                    if !resume.any() {
                        return None;
                    }
                    if !askable(&p) {
                        // Nothing to name: no question, and nothing kept for one.
                        let off = RelayPrefs {
                            team: false,
                            resume: RelayResume::default(),
                            ..p.clone().switched(false)
                        };
                        if self.deps().config.save(&off).is_err() {
                            self.mask_left_on();
                        }
                        return None;
                    }
                    if on.any() {
                        let off = RelayPrefs {
                            team: false,
                            resume,
                            ..p.clone().switched(false)
                        };
                        if self.deps().config.save(&off).is_err() {
                            // Left on in the file: this run reads it as off all the same.
                            self.mask_left_on();
                        }
                        self.state().note(
                            LogLevel::Info,
                            format!(
                                "Telemetry relay: {} was on when the app closed; nothing joins \
                                 until you answer",
                                what(resume)
                            ),
                        );
                    }
                    Some(resume)
                }
                RelayOnStart::Reconnect => {
                    if p.resume.any() && askable(&p) {
                        let _ = self.deps().config.save(&restored(&p));
                    }
                    None
                }
            }
        });
        if let Some(resume) = ask {
            self.open_ask(resume, RelayAskWhy::Launch);
        }
    }

    /// `config.toml` could not be switched off at launch: this run reads sharing and See my team
    /// as off until the user's own save ([`Inner::masked`]).
    fn mask_left_on(&self) {
        self.inner.masked.store(true, Ordering::SeqCst);
        self.state().note(
            LogLevel::Warn,
            "Telemetry relay: config.toml could not be saved at start; sharing and See my team \
             stay off in this run until you start them"
                .into(),
        );
    }

    /// Open the question for `resume` and check the relay on a thread of its own.
    fn open_ask(&self, resume: RelayResume, why: RelayAskWhy) {
        let p = self.load_prefs();
        let Ok(relay) = RelayAddress::parse_setting(&p.address) else {
            return;
        };
        let generation = {
            let mut s = self.state();
            if s.closed {
                return;
            }
            s.asking.ask_gen += 1;
            s.asking.left = None;
            s.asking.ask = Some(Ask {
                why,
                check: RelayAskCheck::Checking,
                room: starorg_relay::display_label(&p.room).unwrap_or_default(),
                host: relay.host().to_string(),
                resume,
                reason: None,
                signed_in: false,
            });
            s.asking.ask_gen
        };
        self.tell_ask();
        self.spawn_check(generation);
    }

    fn spawn_check(&self, generation: u64) {
        let me = self.clone();
        let t = std::thread::Builder::new()
            .name("starorg-relay-check".into())
            .spawn(move || me.check_ask(generation));
        #[cfg(test)]
        if let Ok(t) = t {
            lock(&self.inner.starts).push(t);
        }
        #[cfg(not(test))]
        drop(t);
    }

    /// What the question may say: the relay server answers (`GET /healthz`, nothing about the
    /// player in it) and a sign-in for it is kept on this PC. Never a `hello`: that would join.
    fn check_ask(&self, generation: u64) {
        if !self.on() {
            return;
        }
        let p = self.load_prefs();
        let Ok(relay) = RelayAddress::parse_setting(&p.address) else {
            return;
        };
        let answer = self.deps().auth.answers(&relay);
        let signed_in = self.token_for(&relay).is_some();
        {
            let mut s = self.state();
            if s.asking.ask_gen != generation {
                return;
            }
            let Some(a) = s.asking.ask.as_mut() else {
                return;
            };
            if a.check == RelayAskCheck::Closed {
                return;
            }
            a.signed_in = signed_in;
            match answer {
                Ok(()) => {
                    a.check = RelayAskCheck::Answers;
                    a.reason = None;
                }
                Err(e) => {
                    a.check = RelayAskCheck::Unreachable;
                    a.reason = Some(e);
                }
            }
        }
        self.tell_ask();
    }

    /// `relay_answer`.
    pub fn answer(&self, answer: RelayAnswer) -> CmdResult<RelayStatus> {
        self.need_on()?;
        match answer {
            RelayAnswer::StayConnected => {
                self.state().asking.leave.stay();
                self.state().note(
                    LogLevel::Info,
                    "Telemetry relay: staying in the room while the game is closed".into(),
                );
                self.tell_ask();
            }
            RelayAnswer::NotNow => {
                let had = self.state().asking.ask.take().is_some();
                if had {
                    self.state().note(
                        LogLevel::Info,
                        "Telemetry relay: not reconnected; asked again at the next start".into(),
                    );
                }
                self.tell_ask();
            }
            RelayAnswer::TryAgain => {
                let generation = {
                    let mut s = self.state();
                    s.asking.ask_gen += 1;
                    let generation = s.asking.ask_gen;
                    match s.asking.ask.as_mut() {
                        Some(a) if a.check != RelayAskCheck::Closed => {
                            a.check = RelayAskCheck::Checking;
                            a.reason = None;
                            Some(generation)
                        }
                        _ => None,
                    }
                };
                if let Some(g) = generation {
                    self.tell_ask();
                    self.spawn_check(g);
                }
            }
            RelayAnswer::Reconnect => {
                let resume = {
                    let s = self.state();
                    match &s.asking.ask {
                        Some(a) if a.check != RelayAskCheck::Closed => Some(a.resume),
                        _ => None,
                    }
                };
                let Some(resume) = resume else {
                    return Err(err(ErrorCode::Invalid, "There is nothing to reconnect to."));
                };
                self.change(|| {
                    let p = self.load_prefs();
                    let next = restored(&RelayPrefs { resume, ..p });
                    self.deps().config.save(&next).map_err(|e| {
                        err(ErrorCode::Internal, format!("config.toml not saved: {e}"))
                    })?;
                    let mut s = self.state();
                    s.asking.switched_on();
                    s.asking.watch_refusal = true;
                    s.note(
                        LogLevel::Info,
                        format!("Telemetry relay: reconnecting ({})", what(resume)),
                    );
                    Ok::<_, AppError>(())
                })?;
                self.tell_ask();
            }
            RelayAnswer::Dismiss => {
                let closed = {
                    let mut s = self.state();
                    s.asking.watch_refusal = false;
                    s.asking.left = None;
                    s.asking
                        .ask
                        .take()
                        .is_some_and(|a| a.check == RelayAskCheck::Closed)
                };
                if closed {
                    // As Stop sharing: the sign-in and the room name stay.
                    self.change_stopping(RelayBlock::RelayOff.describe(), || {
                        let p = self.load_prefs();
                        let off = RelayPrefs {
                            team: false,
                            resume: RelayResume::default(),
                            ..p.switched(false)
                        };
                        self.deps().config.save(&off).map_err(|e| {
                            err(ErrorCode::Internal, format!("config.toml not saved: {e}"))
                        })
                    })?;
                }
                self.tell_ask();
            }
        }
        Ok(self.command_status())
    }

    /// The question and the clock for the status.
    pub(super) fn session_status(&self, s: &State) -> (Option<RelayAsk>, Option<RelayLeave>) {
        let ask = s.asking.ask.as_ref().map(|a| RelayAsk {
            why: a.why,
            check: a.check,
            room: a.room.clone(),
            host: a.host.clone(),
            share: a.resume.share,
            team: a.resume.team,
            reason: a.reason.clone(),
            signed_in: a.signed_in,
        });
        let after_min = s
            .asking
            .leave_after
            .map(|d| u32::try_from(d.as_secs() / 60).unwrap_or(u32::MAX));
        let leave = if let Some(m) = s.asking.left {
            Some(RelayLeave::Left { after_min: m })
        } else if s.asking.leave.stayed() && s.asking.switches_on {
            Some(RelayLeave::Stayed)
        } else {
            match (
                s.asking.switches_on,
                s.asking.leave.left(self.now(), s.asking.leave_after),
                after_min,
            ) {
                // Whole seconds, rounded up: a clock just started reads the full time.
                (true, Some(left), Some(after_min)) => Some(RelayLeave::Counting {
                    left_s: u64::try_from(left.as_millis().div_ceil(1000)).unwrap_or(u64::MAX),
                    after_min,
                }),
                _ => None,
            }
        };
        (ask, leave)
    }

    /// A reconcile read `prefs` (under the state lock): the clock follows the switches and the
    /// stream. Switched on without the game (a click, Reconnect, a launch that reconnects by
    /// itself): it starts now.
    pub(super) fn session_reconciled(&self, s: &mut State, prefs: &RelayPrefs) {
        let on = prefs.enabled || prefs.team;
        s.asking.switches_on = on;
        s.asking.leave_after = minutes(prefs.leave_after.get());
        if on {
            s.asking.left = None;
            if !s.live {
                s.asking.leave.start(self.now());
                self.drive_leave(s);
            }
        } else {
            s.asking.leave.cancel();
        }
    }

    /// The live link went (`Link(false)`) or the stream ended: the clock starts.
    pub(super) fn game_gone(&self, s: &mut State) {
        if s.asking.switches_on {
            s.asking.leave.start(self.now());
            self.drive_leave(s);
        }
    }

    /// The live link is back. Returns whether the app left the room by itself before: the
    /// caller asks (or reconnects, with "Reconnect by myself") off the stream's thread.
    pub(super) fn game_back(&self, s: &mut State) -> bool {
        s.asking.leave.cancel();
        s.asking.left.is_some()
    }

    /// After [`Self::game_back`]: the question, or with "Reconnect by myself" what was on
    /// switched on again.
    pub(super) fn after_game_back(&self) {
        let p = self.load_prefs();
        if !p.resume.any() || !askable(&p) {
            self.state().asking.left = None;
            self.tell_ask();
            return;
        }
        match p.on_start {
            RelayOnStart::Ask => self.open_ask(p.resume, RelayAskWhy::GameBack),
            RelayOnStart::Reconnect => {
                self.change(|| {
                    let p = self.load_prefs();
                    if p.resume.any() && self.deps().config.save(&restored(&p)).is_ok() {
                        let mut s = self.state();
                        s.asking.switched_on();
                        s.note(
                            LogLevel::Info,
                            format!(
                                "Telemetry relay: the game is back; reconnecting by itself ({})",
                                what(p.resume)
                            ),
                        );
                    }
                });
                self.tell_ask();
            }
        }
    }

    /// A status the publisher reported, under the state lock: after Reconnect, a refusal of the
    /// room is the room gone (or its password changed). `true`: the question changed.
    pub(super) fn session_saw(&self, s: &mut State, st: &Status, room: &str, host: &str) -> bool {
        if !s.asking.watch_refusal {
            return false;
        }
        match st {
            Status::Connected { .. } => {
                s.asking.watch_refusal = false;
                false
            }
            Status::Refused { reason } if reason.contains("wrong room") => {
                s.asking.watch_refusal = false;
                s.asking.ask_gen += 1;
                s.asking.ask = Some(Ask {
                    why: RelayAskWhy::Launch,
                    check: RelayAskCheck::Closed,
                    room: starorg_relay::display_label(room).unwrap_or_default(),
                    host: host.to_string(),
                    resume: RelayResume::default(),
                    reason: None,
                    signed_in: true,
                });
                true
            }
            _ => false,
        }
    }

    /// A save by the user's own hand (`before` to `after`): a switch turned on, or another
    /// relay or room, answers the question; the kept `resume` is dropped then.
    pub(super) fn session_saved(&self, before: &RelayPrefs, after: &mut RelayPrefs) {
        let turned_on = (after.enabled && !before.enabled) || (after.team && !before.team);
        let moved = before.address != after.address || before.room != after.room;
        if turned_on || moved {
            after.resume = RelayResume::default();
            let had = {
                let mut s = self.state();
                let had = s.asking.ask.is_some() || s.asking.left.is_some();
                s.asking.switched_on();
                s.asking.watch_refusal = false;
                had
            };
            if had {
                self.tell_ask();
            }
        }
    }

    /// Sign out or a join link: nothing to ask about any more.
    pub(super) fn session_forget(&self) {
        let had = {
            let mut s = self.state();
            let had = s.asking.ask.is_some() || s.asking.left.is_some();
            s.asking.switched_on();
            s.asking.watch_refusal = false;
            had
        };
        if had {
            self.tell_ask();
        }
    }

    /// Start the clock's thread unless it runs (tests drive the clock with [`Self::leave_tick`]
    /// themselves unless they ask for it).
    fn drive_leave(&self, s: &mut State) {
        if s.asking.driver || !s.asking.leave.running() || s.asking.leave_after.is_none() {
            return;
        }
        #[cfg(test)]
        if !self.inner.leave_driver.load(Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        s.asking.driver = std::thread::Builder::new()
            .name("starorg-relay-leave".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(LEAVE_EVERY);
                    if !me.leave_tick(me.now()) {
                        return;
                    }
                }
            })
            .is_ok();
    }

    /// One look of the clock at `now`; `false` once there is nothing more to count (its thread
    /// ends). When it is due the room is left as Stop sharing leaves it.
    pub(crate) fn leave_tick(&self, now: Instant) -> bool {
        let mins = {
            let mut s = self.state();
            if s.closed || !s.asking.switches_on {
                s.asking.leave.cancel();
            }
            if !s.asking.leave.running() || s.asking.leave_after.is_none() {
                s.asking.driver = false;
                return false;
            }
            if !s.asking.leave.due(now, s.asking.leave_after) {
                return true;
            }
            s.asking.leave.cancel();
            s.asking.driver = false;
            s.asking
                .leave_after
                .map_or(0, |d| u32::try_from(d.as_secs() / 60).unwrap_or(u32::MAX))
        };
        self.leave_room(mins);
        false
    }

    /// Leave the room because the game was closed for `mins` minutes: sharing and See my team
    /// off (the publisher dropped at once), what was on kept as `resume`, the sign-in kept.
    fn leave_room(&self, mins: u32) {
        let why = left_why(mins);
        let left = self.change_stopping(&why, || {
            // The game came back meanwhile: nothing to leave.
            if self.state().live {
                return false;
            }
            let p = self.load_prefs();
            let resume = RelayResume {
                share: p.enabled,
                team: p.team,
            };
            if !resume.any() {
                return false;
            }
            let off = RelayPrefs {
                team: false,
                resume,
                ..p.switched(false)
            };
            match self.deps().config.save(&off) {
                Ok(()) => {
                    let mut s = self.state();
                    s.asking.left = Some(mins);
                    s.note(
                        LogLevel::Info,
                        format!(
                            "Telemetry relay: left the room ({why}); the relay sign-in is kept"
                        ),
                    );
                    true
                }
                Err(e) => {
                    self.state().note(
                        LogLevel::Warn,
                        format!("Telemetry relay: could not leave the room by itself: {e}"),
                    );
                    false
                }
            }
        });
        if left {
            self.tell_ask();
        }
    }
}

/// The settings name a relay and a room: the question can say where.
fn askable(p: &RelayPrefs) -> bool {
    RelayAddress::parse_setting(&p.address).is_ok()
        && starorg_relay::normalize_label(&p.room).is_some()
}

/// `p` with what `resume` holds switched on again (sharing with its consent, the same groups),
/// and `resume` gone.
fn restored(p: &RelayPrefs) -> RelayPrefs {
    let r = p.resume;
    let mut next = if r.share {
        p.clone().switched(true)
    } else {
        p.clone()
    };
    next.team = p.team || r.team;
    next.resume = RelayResume::default();
    next
}

/// "sharing", "See my team" or both, for Activity lines.
fn what(r: RelayResume) -> &'static str {
    match (r.share, r.team) {
        (true, true) => "sharing and See my team",
        (true, false) => "sharing",
        _ => "See my team",
    }
}

#[cfg(test)]
mod clock_tests {
    use super::LeaveClock;
    use std::time::{Duration, Instant};

    const TEN: Option<Duration> = Some(Duration::from_secs(600));

    #[test]
    fn counts_from_the_start_and_is_due_at_the_end() {
        let t0 = Instant::now();
        let mut c = LeaveClock::default();
        assert!(!c.running() && c.left(t0, TEN).is_none() && !c.due(t0, TEN));
        c.start(t0);
        assert_eq!(c.left(t0, TEN), Some(Duration::from_secs(600)));
        // A second start keeps the first one's time.
        c.start(t0 + Duration::from_secs(120));
        assert_eq!(
            c.left(t0 + Duration::from_secs(180), TEN),
            Some(Duration::from_secs(420))
        );
        assert!(!c.due(t0 + Duration::from_secs(599), TEN));
        assert!(c.due(t0 + Duration::from_secs(600), TEN));
        assert!(c.due(t0 + Duration::from_secs(3600), TEN));
        // A clock read before its start (another thread's earlier `now`) is not due.
        assert!(!c.due(t0 - Duration::from_secs(1), TEN));
    }

    #[test]
    fn never_is_never_due_and_cancel_and_stay_stop_it() {
        let t0 = Instant::now();
        let mut c = LeaveClock::default();
        c.start(t0);
        assert!(!c.due(t0 + Duration::from_secs(86_400), None));
        assert!(c.left(t0, None).is_none());
        c.stay();
        assert!(!c.running() && c.stayed());
        assert!(!c.due(t0 + Duration::from_secs(3600), TEN));
        // Stayed for this spell: a new start does not undo it until it is cancelled.
        c.start(t0 + Duration::from_secs(10));
        assert!(c.stayed());
        c.cancel();
        assert!(!c.stayed() && !c.running());
        c.start(t0 + Duration::from_secs(20));
        assert!(c.running());
        // Stay without a clock is nothing.
        let mut idle = LeaveClock::default();
        idle.stay();
        assert!(!idle.stayed() && !idle.running());
    }
}
