//! The app's one publisher on the signal bus (spec: `docs/plans/specs/v2-signals.md`, P1).
//!
//! `TelemetryHost` tells this feed what it already tells the bridge hub: a stream began, its
//! link changed, a frame came, it went stale, it stopped. The feed turns that into batches
//! (`starorg_telemetry::publish`) and hands them to the bus. Nothing reads the bus yet.
//!
//! Alerts have two readers. The bus's `alert.*` (plugins, lights, the stream overlay's panels)
//! read `N/A` while Notifications is Off. The user's own screens read [`SignalFeed::screens`]
//! instead, which always says what the rules see.
//!
//! Locks: the feed has one small mutex of its own and the bus has one. Neither runs outside
//! code while held, and neither is held while the other side's `state` lock is wanted, so a
//! call from under `TelemetryHost`'s state lock is as safe as a push to the bridge hub.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value as Json;
use starorg_signals::frames::FramePair;
use starorg_signals::{Batch, Bus, Epoch, Family, Publisher, Source};
use starorg_telemetry::alerts::Alert;
use starorg_telemetry::frames::Frame;
use starorg_telemetry::gamelog::missions::MissionsView;
use starorg_telemetry::gamelog::missions::cooldowns::MissionCooldowns;
use starorg_telemetry::live::LinkStatus;
use starorg_telemetry::publish::{self, FRAME_FAMILIES, Link};
use starorg_telemetry::sent::{LastSent, Seat, Sent, Ticket};
use starorg_telemetry::shields::{Recharge, RechargeTracker, ShieldTable};
use starorg_telemetry::trigger::TriggerStatus;

/// Every family but `nav.*`, which is the Navigation plugin's ([`crate::navlive`]).
const FAMILIES: [Family; 7] = [
    Family::Control,
    Family::Ship,
    Family::Alert,
    Family::Mission,
    Family::Game,
    Family::Identity,
    Family::Actor,
];

pub struct SignalFeed {
    bus: Bus,
    publisher: Publisher,
    /// `alert.*` for the user's own screens, whatever Notifications says; `NoData` in a replay.
    screens: Bus,
    screens_pub: Publisher,
    cut: Mutex<Cut>,
}

/// The stream the feed publishes for.
struct Cut {
    /// `TelemetryHost`'s session number. An event of another session is dropped.
    session: u64,
    /// `None`: no stream (never begun, or stopped).
    epoch: Option<Epoch>,
    /// The same stream's epoch on [`SignalFeed::screens`].
    screens_epoch: Option<Epoch>,
    source: Source,
    /// The channel's name (`LIVE`), never a path.
    channel: Option<String>,
    /// The Game.log reader's armistice flag; `None` while it does not run.
    log_armistice: Option<bool>,
    /// The frame signals were cleared and no frame came since.
    cleared: bool,
    /// How far the jump under way is.
    jump: publish::JumpProgress,
    /// When the shield faces recharge. What it measured of a ship outlives a stream of the same
    /// source and channel, and is never written down.
    recharge: RechargeTracker,
    /// What was last sent from the seat the player is in, for switches the game does not report.
    /// In memory only; a gap in the stream, its end and a new one forget it.
    sent: LastSent,
}

impl Default for SignalFeed {
    fn default() -> Self {
        let bus = Bus::new();
        let publisher = bus
            .publisher("telemetry", &FAMILIES)
            .expect("a new bus has no publisher");
        let screens = Bus::new();
        let screens_pub = screens
            .publisher("telemetry", &[Family::Alert])
            .expect("a new bus has no publisher");
        SignalFeed {
            bus,
            publisher,
            screens,
            screens_pub,
            cut: Mutex::new(Cut {
                session: 0,
                epoch: None,
                screens_epoch: None,
                source: Source::Game,
                channel: None,
                log_armistice: None,
                cleared: true,
                jump: publish::JumpProgress::default(),
                recharge: RechargeTracker::default(),
                sent: LastSent::default(),
            }),
        }
    }
}

/// `game.link` for a link status. A failed attempt that is retried reads `connecting`, as the
/// stream is still wanted; one that is not retried reads `ended`.
pub fn link_of(status: &LinkStatus) -> Link {
    match status {
        LinkStatus::Connected => Link::Waiting,
        LinkStatus::Connecting
        | LinkStatus::GameNotRunning
        | LinkStatus::Unreachable { .. }
        | LinkStatus::PassphraseRefused { .. }
        | LinkStatus::NoPassphraseYet => Link::Connecting,
        LinkStatus::Disabled | LinkStatus::NoSchema { .. } => Link::Ended,
    }
}

impl SignalFeed {
    /// The bus the feed fills.
    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    /// The `alert.*` signals of the user's own screens (`contract::signals::view`); no other
    /// family is ever in it.
    pub fn screens(&self) -> &Bus {
        &self.screens
    }

    fn cut(&self) -> MutexGuard<'_, Cut> {
        self.cut.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new stream: every signal starts again and `game.link` reads `starting`.
    pub fn begin(&self, session: u64, source: Source, channel: Option<&str>, at_ms: u64) {
        let mut c = self.cut();
        let epoch = self.publisher.begin(source, at_ms);
        // A recording or another channel may hold another build's shields.
        let mut recharge = match c.source == source && c.channel.as_deref() == channel {
            true => std::mem::take(&mut c.recharge),
            false => RechargeTracker::default(),
        };
        recharge.stop();
        let mut sent = std::mem::take(&mut c.sent);
        sent.forget();
        *c = Cut {
            session,
            epoch: Some(epoch),
            screens_epoch: Some(self.screens_pub.begin(source, at_ms)),
            source,
            channel: channel.map(str::to_owned),
            log_armistice: None,
            cleared: true,
            jump: publish::JumpProgress::default(),
            recharge,
            sent,
        };
        self.publisher.publish(
            epoch,
            source,
            at_ms,
            publish::link_batch(Link::Starting, c.channel.as_deref()),
        );
    }

    fn clear(&self, c: &mut Cut, epoch: Epoch, link: Link, at_ms: u64) {
        c.sent.forget();
        if !c.cleared {
            self.publisher.frames_stale(epoch, &FRAME_FAMILIES, at_ms);
            if let Some(e) = c.screens_epoch {
                self.screens_pub.frames_stale(e, &[Family::Alert], at_ms);
            }
            c.cleared = true;
        }
        self.publisher.publish(
            epoch,
            c.source,
            at_ms,
            publish::link_batch(link, c.channel.as_deref()),
        );
    }

    /// The link changed. Only `Connected` keeps what the last frame said.
    pub fn link(&self, session: u64, status: &LinkStatus, at_ms: u64) {
        let mut c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        let link = link_of(status);
        if link == Link::Waiting {
            // Frames may already flow (a status after a frame): do not take them back.
            if c.cleared {
                self.publisher.publish(
                    epoch,
                    c.source,
                    at_ms,
                    publish::link_batch(link, c.channel.as_deref()),
                );
            }
        } else {
            self.clear(&mut c, epoch, link, at_ms);
        }
    }

    /// The Game.log armistice flag for frames without a location block.
    pub fn log_armistice(&self, session: u64) -> Option<bool> {
        let c = self.cut();
        c.log_armistice.filter(|_| c.session == session)
    }

    /// How much of the jump under way is done, after this frame; call it once a frame.
    pub fn jump(
        &self,
        session: u64,
        ship: Option<&starorg_telemetry::frames::Ship>,
    ) -> Option<f64> {
        let mut c = self.cut();
        if c.session != session {
            return None;
        }
        c.jump.step(ship)
    }

    /// When each shield face of the ship starts to recharge, after this frame; call it with every
    /// frame (the same one twice changes nothing). `table`: the build's shields.
    pub fn recharge(
        &self,
        session: u64,
        frame: &Frame,
        table: Option<&ShieldTable>,
    ) -> Vec<Recharge> {
        let mut c = self.cut();
        if c.session != session {
            return Vec::new();
        }
        c.recharge.step(frame, table)
    }

    /// What was last sent from the seat of this frame; call it once a frame.
    pub fn sent(&self, session: u64, seat: Option<Seat>) -> Sent {
        let mut c = self.cut();
        if c.session != session {
            return Sent::default();
        }
        c.sent.step(seat)
    }

    /// Before a press goes to the game: what [`Self::press_answered`] wants back. `None` for an
    /// action whose state the game reports or that has none.
    pub fn press_begins(&self, action: &str) -> Option<Ticket> {
        self.cut().sent.begin(action)
    }

    /// The game's answer to that press (`None`: none came): what was last sent reaches every
    /// screen at once, not with the next frame.
    pub fn press_answered(
        &self,
        ticket: Ticket,
        action: &str,
        status: Option<&TriggerStatus>,
        at_ms: u64,
    ) {
        let mut c = self.cut();
        if !c.sent.answer(ticket, action, status) {
            return;
        }
        if let Some(epoch) = c.epoch {
            let batch = publish::sent_batch(c.sent.sent());
            self.publisher.publish(epoch, c.source, at_ms, batch);
        }
    }

    pub fn set_log_armistice(&self, session: u64, armistice: Option<bool>) {
        let mut c = self.cut();
        if c.session == session {
            c.log_armistice = armistice;
        }
    }

    /// One frame: both frame classes, its batch and `game.link = streaming`, as one cut.
    /// `mask` is the bridge's own masking (`bridge::mask_frame`); `screens`: the alerts of the
    /// user's own screens (none in a replay).
    pub fn frame(
        &self,
        session: u64,
        raw: Arc<Json>,
        mask: fn(&mut Json),
        mut batch: Batch,
        screens: Option<Batch>,
        at_ms: u64,
    ) {
        let mut c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        let mut masked = (*raw).clone();
        mask(&mut masked);
        self.publisher.frame(
            epoch,
            c.source,
            FramePair {
                raw,
                bridge_v1: Arc::new(masked),
            },
        );
        batch.append(publish::link_batch(Link::Streaming, c.channel.as_deref()));
        // A press may have been answered since this batch was built.
        if c.sent.seated() {
            batch.append(publish::sent_batch(c.sent.sent()));
        }
        self.publisher.publish(epoch, c.source, at_ms, batch);
        if let (Some(e), Some(b)) = (c.screens_epoch, screens) {
            self.screens_pub.publish(e, c.source, at_ms, b);
        }
        c.cleared = false;
    }

    /// No frame for too long: the frame signals read `NoData`, `game.link` reads `stale`.
    pub fn stale(&self, session: u64, at_ms: u64) {
        let mut c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        if !c.cleared {
            self.clear(&mut c, epoch, Link::Stale, at_ms);
        }
    }

    /// Alerts that did not come with a frame (Game.log events, a contract that is back):
    /// `told` for the bus, `seen` for the user's own screens.
    pub fn alerts(&self, session: u64, told: &[Alert], seen: &[Alert], at_ms: u64) {
        let c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        let mut batch = Batch::new();
        publish::alert_pulses(&mut batch, told);
        if !batch.is_empty() {
            self.publisher.publish(epoch, c.source, at_ms, batch);
        }
        let mut batch = Batch::new();
        publish::alert_pulses(&mut batch, seen);
        if let Some(e) = c.screens_epoch.filter(|_| !batch.is_empty()) {
            self.screens_pub.publish(e, c.source, at_ms, batch);
        }
    }

    /// What the Game.log missions fold holds now ("Missions" on): `mission.*`, built by
    /// [`publish::mission_batch`] from the view and cooldowns the panels read. No new parsing.
    pub fn missions(
        &self,
        session: u64,
        missions: Option<&MissionsView>,
        cooldowns: Option<&MissionCooldowns>,
        at_ms: u64,
    ) {
        let c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        let batch = publish::mission_batch(missions, cooldowns, at_ms as i64);
        self.publisher.publish(epoch, c.source, at_ms, batch);
    }

    /// The `game.log.*` signals of the reader whose stop flag is `stop`: dropped once it is set
    /// (looked at under the feed's lock, so nothing of a stopped reader comes after
    /// [`Self::log_off`]).
    pub fn log(&self, session: u64, stop: &AtomicBool, batch: Batch, at_ms: u64) {
        let c = self.cut();
        let Some(epoch) = c.epoch.filter(|_| c.session == session) else {
            return;
        };
        if !stop.load(Ordering::SeqCst) {
            self.publisher.publish(epoch, c.source, at_ms, batch);
        }
    }

    /// The Game.log reader stopped (its stop flag is set).
    pub fn log_off(&self, session: u64, at_ms: u64) {
        let c = self.cut();
        if let Some(epoch) = c.epoch.filter(|_| c.session == session) {
            self.publisher
                .publish(epoch, c.source, at_ms, publish::log_off_batch());
        }
    }

    /// The stream stopped: every signal goes back to its first value, then `game.link` reads
    /// `ended`. Whatever is still on its way from the stopped stream is dropped.
    pub fn stop(&self, at_ms: u64) {
        let mut c = self.cut();
        c.sent.forget();
        let Some(epoch) = c.epoch.take() else {
            return;
        };
        self.publisher.stale(epoch, &FAMILIES, at_ms);
        if let Some(e) = c.screens_epoch.take() {
            self.screens_pub.stale(e, &[Family::Alert], at_ms);
        }
        self.publisher.publish(
            epoch,
            c.source,
            at_ms,
            publish::link_batch(Link::Ended, None),
        );
        c.cleared = true;
        c.log_armistice = None;
    }
}
