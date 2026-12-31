//! Between runs of the app and while the game is closed (docs/plans/specs/telemetry-relay.md,
//! "Relaunch and a closed game"):
//!
//! - **At launch nothing joins a room by itself.** Sharing and See my team left on when the app
//!   last closed are switched off before anything can start ([`RelayHost::settle_launch`]) and
//!   kept as `[relay] resume`; the window asks "Reconnect?" ([`RelayAsk`]). Unless `[relay]
//!   on_start = "reconnect"`, the choice for the behaviour before 2.1.
//! - **What is checked before asking** ([`RelayHost::check_ask`]), never a `hello` (that joins,
//!   and the room sees it). Signed in to a relay with room ids: `GET /rooms` with the token (to
//!   that relay only), the account's own open rooms: open with the id from last time, another
//!   room of that name now, or not listed (closed, or put out). Otherwise, also on an older
//!   relay (404): only whether the relay server answers (`GET /healthz`: no token, no room, no
//!   name), and the question never says the room is open. After Reconnect, a refusal "wrong
//!   room or password" reads "the room has closed, or its password changed"
//!   ([`RelayAskCheck::Closed`]); close 4409 reads "another room has this name now".
//!   **The relay side of room ids is not released yet** (`starorg_relay::rooms`).
//! - **The room id** (`[relay] room_id`) comes from the relay's `welcome` and is sent in the
//!   next `hello`; it is dropped when the address or the room changes, and when the user
//!   chooses the other room of that name.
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
    online: Option<u32>,
    /// The relay's `Retry-After` ends then.
    retry_at: Option<Instant>,
    refused: bool,
}

impl Ask {
    fn new(why: RelayAskWhy, check: RelayAskCheck, room: &str, host: &str) -> Self {
        Self {
            why,
            check,
            room: starorg_relay::display_label(room).unwrap_or_default(),
            host: host.to_string(),
            resume: RelayResume::default(),
            reason: None,
            signed_in: true,
            online: None,
            retry_at: None,
            refused: false,
        }
    }
}

/// What the check found ([`RelayHost::check_ask`]).
enum Found {
    Healthz(Result<(), String>),
    Rooms(starorg_relay::MyRooms),
    /// The relay's `Retry-After` still runs: nothing was asked.
    Wait(Instant),
}

/// How long to wait after a 429 without a `Retry-After`.
const BUSY_WAIT: Duration = Duration::from_secs(60);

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
    /// `GET /rooms` is not asked before this (the relay's `Retry-After`).
    rooms_not_before: Option<Instant>,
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
        self.about_to(Why::Session, false);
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
                resume,
                signed_in: false,
                ..Ask::new(why, RelayAskCheck::Checking, &p.room, relay.host())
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

    /// What the question may say, never by a `hello` (that would join). Signed in: the
    /// account's own open rooms (`GET /rooms`, the token to this relay only); an older relay
    /// (404), or no sign-in: whether the relay server answers (`GET /healthz`, nothing about the
    /// player in it).
    fn check_ask(&self, generation: u64) {
        if !self.on() {
            return;
        }
        let p = self.load_prefs();
        let Ok(relay) = RelayAddress::parse_setting(&p.address) else {
            return;
        };
        let token = self.token_for(&relay);
        let now = self.now();
        let wait = self.state().asking.rooms_not_before.filter(|t| *t > now);
        let auth = &self.deps().auth;
        let found = match (&token, wait) {
            (Some(_), Some(t)) => Found::Wait(t),
            (Some(t), None) => match auth.my_rooms(&relay, t) {
                starorg_relay::MyRooms::NotSupported => Found::Healthz(auth.answers(&relay)),
                r => Found::Rooms(r),
            },
            (None, _) => Found::Healthz(auth.answers(&relay)),
        };
        let room = starorg_relay::normalize_label(&p.room);
        let kept = p.room_id.as_deref().and_then(starorg_relay::RoomId::parse);
        {
            let mut s = self.state();
            if s.asking.ask_gen != generation {
                return;
            }
            if let Found::Rooms(starorg_relay::MyRooms::Busy(after)) = &found {
                s.asking.rooms_not_before = Some(now + after.unwrap_or(BUSY_WAIT));
            }
            let not_before = s.asking.rooms_not_before;
            let Some(a) = s.asking.ask.as_mut() else {
                return;
            };
            if a.check == RelayAskCheck::Closed {
                return;
            }
            a.signed_in = token.is_some();
            a.reason = None;
            a.online = None;
            a.retry_at = None;
            a.refused = false;
            let unreachable = |a: &mut Ask, reason: String, retry_at: Option<Instant>| {
                a.check = RelayAskCheck::Unreachable;
                a.reason = Some(reason);
                a.retry_at = retry_at;
            };
            match found {
                Found::Healthz(Ok(())) => a.check = RelayAskCheck::Answers,
                Found::Healthz(Err(e)) => unreachable(a, e, None),
                Found::Wait(t) => unreachable(a, BUSY_REASON.into(), Some(t)),
                Found::Rooms(r) => match r {
                    starorg_relay::MyRooms::Listed(rooms) => {
                        match rooms.iter().find(|r| Some(&r.name) == room.as_ref()) {
                            // No id kept yet (the first run with a relay that has them): the
                            // name is enough; the id comes with the next welcome.
                            Some(r) if kept.as_ref().is_none_or(|k| *k == r.id) => {
                                a.check = RelayAskCheck::Open;
                                a.online = Some(r.online);
                            }
                            Some(_) => a.check = RelayAskCheck::OtherRoom,
                            None => a.check = RelayAskCheck::NotListed,
                        }
                    }
                    starorg_relay::MyRooms::SignIn => a.check = RelayAskCheck::SignIn,
                    starorg_relay::MyRooms::Busy(_) => {
                        unreachable(a, BUSY_REASON.into(), not_before)
                    }
                    starorg_relay::MyRooms::Unreachable(e) => unreachable(a, e, None),
                    // Asked for `answers` above.
                    starorg_relay::MyRooms::NotSupported => a.check = RelayAskCheck::Answers,
                },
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
                        Some(a) if a.check != RelayAskCheck::Closed && !a.refused => {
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
                        Some(a) if !gone(a.check) => {
                            Some((a.resume, a.check == RelayAskCheck::OtherRoom))
                        }
                        _ => None,
                    }
                };
                let Some((resume, other)) = resume else {
                    return Err(err(ErrorCode::Invalid, "There is nothing to reconnect to."));
                };
                self.about_to(Why::Session, true);
                self.change(|| {
                    let p = self.load_prefs();
                    let mut next = restored(&RelayPrefs { resume, ..p });
                    // The user chose the room that has the name now: join it by name alone.
                    if other {
                        next.room_id = None;
                    }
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
                    // A room that is gone, or one the relay refused as another room (4409).
                    s.asking
                        .ask
                        .take()
                        .filter(|a| gone(a.check) || a.refused)
                        .map(|a| a.check)
                };
                if let Some(check) = closed {
                    self.about_to(Why::Session, false);
                    // As Stop sharing: the sign-in and the room name stay.
                    self.change_stopping(RelayBlock::RelayOff.describe(), || {
                        let p = self.load_prefs();
                        let off = RelayPrefs {
                            team: false,
                            resume: RelayResume::default(),
                            // A room that is not listed any more is gone with its id.
                            room_id: p
                                .room_id
                                .clone()
                                .filter(|_| check != RelayAskCheck::NotListed),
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
            online: a.online,
            retry_in_s: a
                .retry_at
                .map(|t| {
                    t.saturating_duration_since(self.now())
                        .as_millis()
                        .div_ceil(1000)
                })
                .map(|ms| u64::try_from(ms).unwrap_or(u64::MAX))
                .filter(|n| *n > 0),
            refused: a.refused,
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
                self.about_to(Why::Session, false);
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
    pub(super) fn session_saw(
        &self,
        s: &mut State,
        st: &Status,
        room: &str,
        host: &str,
        code: Option<u16>,
    ) -> bool {
        // Not the room from last time (close 4409), whenever it comes: the publisher waits;
        // the user chooses that room, or switches off.
        if matches!(st, Status::Refused { .. }) && code == Some(starorg_relay::rooms::OTHER_ROOM) {
            s.asking.watch_refusal = false;
            s.asking.ask_gen += 1;
            s.asking.ask = Some(Ask {
                refused: true,
                ..Ask::new(RelayAskWhy::Launch, RelayAskCheck::OtherRoom, room, host)
            });
            return true;
        }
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
                s.asking.ask = Some(Ask::new(
                    RelayAskWhy::Launch,
                    RelayAskCheck::Closed,
                    room,
                    host,
                ));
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
        if moved {
            // The id is the old room's: never sent for another relay or another name.
            after.room_id = None;
        }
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

    /// The plugin may not run: no question, no clock, no check that still counts.
    #[cfg(feature = "relay-plugin")]
    pub(super) fn session_closed(&self, s: &mut State) {
        s.asking.switched_on();
        s.asking.watch_refusal = false;
        s.asking.ask_gen += 1;
        s.asking.switches_on = false;
        s.asking.leave.cancel();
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

    /// Connected (under the state lock): the room's id from the `welcome` (only from a relay
    /// with the cap), when the running publisher does not have it yet. `Some`: save it.
    pub(super) fn session_welcomed(&self, s: &mut State) -> Option<(String, String, String)> {
        let run = s.run.as_ref()?;
        let id = run.port.welcome_room()?.id?;
        if run.key.room_id.as_ref() == Some(&id) {
            return None;
        }
        Some((
            run.key.origin.clone(),
            run.key.room.clone(),
            id.as_str().to_string(),
        ))
    }

    /// Keep `[relay] room_id` for `origin` and `room`, if they are still the settings.
    pub(super) fn store_room_id(&self, (origin, room, id): (String, String, String)) {
        let me = self.clone();
        let t = std::thread::Builder::new()
            .name("starorg-relay-room-id".into())
            .spawn(move || {
                me.change(|| {
                    let mut p = me.deps().config.load().unwrap_or_default();
                    let same = RelayAddress::parse_setting(&p.address)
                        .is_ok_and(|r| r.origin() == origin)
                        && starorg_relay::normalize_label(&p.room).as_deref()
                            == Some(room.as_str());
                    if !same {
                        return;
                    }
                    if p.room_id.as_deref() != Some(id.as_str()) {
                        p.room_id = Some(id.clone());
                        if me.deps().config.save(&p).is_err() {
                            return;
                        }
                    }
                    // Under the reconciling lock, with the file: the running publisher has the
                    // id now, so its own reconcile, next, starts nothing new.
                    let mut s = me.state();
                    if let Some(run) = s.run.as_mut()
                        && run.key.origin == origin
                        && run.key.room == room
                    {
                        run.key.room_id = starorg_relay::RoomId::parse(&id);
                    }
                });
            });
        #[cfg(test)]
        if let Ok(t) = t {
            lock(&self.inner.starts).push(t);
        }
        #[cfg(not(test))]
        drop(t);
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
        self.about_to(Why::Session, false);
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

/// What the check says while it waits for the relay's `Retry-After`.
const BUSY_REASON: &str = "the relay asks to wait before it is asked again";

/// The room is not there to reconnect to: Dismiss switches off.
fn gone(c: RelayAskCheck) -> bool {
    matches!(c, RelayAskCheck::Closed | RelayAskCheck::NotListed)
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
