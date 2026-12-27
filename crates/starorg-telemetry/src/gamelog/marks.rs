//! What happened in Game.log as counts and times only ([`Mark`]): the source of the
//! `game.log.*` signals (docs/plans/specs/v2-signals.md, version 3). A mark says that something
//! happened and when: never a name, a place, a ship's class or a contract.

use super::signals::classify_zone;
use super::{EventData, EventKind, LogEvent};

/// One kind of event. The order is that of [`Mark::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    ContractAccepted,
    ContractCompleted,
    ContractFailed,
    ContractShared,
    BlueprintReceived,
    Spawned,
    Respawned,
    ShipDestroyed,
    ShipLost,
    QuantumRouted,
    QuantumArrived,
    ArmisticeEntered,
    ArmisticeLeft,
    MonitoredEntered,
    MonitoredLeft,
    JurisdictionChanged,
    RefineryDone,
    SessionJoined,
    SessionLeft,
    Disconnected,
    AtcCalled,
}

pub const MARKS: usize = 21;

impl Mark {
    pub const ALL: [Mark; MARKS] = [
        Mark::ContractAccepted,
        Mark::ContractCompleted,
        Mark::ContractFailed,
        Mark::ContractShared,
        Mark::BlueprintReceived,
        Mark::Spawned,
        Mark::Respawned,
        Mark::ShipDestroyed,
        Mark::ShipLost,
        Mark::QuantumRouted,
        Mark::QuantumArrived,
        Mark::ArmisticeEntered,
        Mark::ArmisticeLeft,
        Mark::MonitoredEntered,
        Mark::MonitoredLeft,
        Mark::JurisdictionChanged,
        Mark::RefineryDone,
        Mark::SessionJoined,
        Mark::SessionLeft,
        Mark::Disconnected,
        Mark::AtcCalled,
    ];

    /// The signal is `game.log.<key>`, its time `game.log.<key>.since`; the key is also the
    /// event sound's kind for those in `alerts::EVENT_SOUND_KINDS`.
    pub const fn key(self) -> &'static str {
        match self {
            Mark::ContractAccepted => "contract_accepted",
            Mark::ContractCompleted => "contract_completed",
            Mark::ContractFailed => "contract_failed",
            Mark::ContractShared => "contract_shared",
            Mark::BlueprintReceived => "blueprint_received",
            Mark::Spawned => "spawned",
            Mark::Respawned => "respawned",
            Mark::ShipDestroyed => "ship_destroyed",
            Mark::ShipLost => "ship_lost",
            Mark::QuantumRouted => "quantum_routed",
            Mark::QuantumArrived => "quantum_arrived",
            Mark::ArmisticeEntered => "armistice_entered",
            Mark::ArmisticeLeft => "armistice_left",
            Mark::MonitoredEntered => "monitored_entered",
            Mark::MonitoredLeft => "monitored_left",
            Mark::JurisdictionChanged => "jurisdiction_changed",
            Mark::RefineryDone => "refinery_done",
            Mark::SessionJoined => "session_joined",
            Mark::SessionLeft => "session_left",
            Mark::Disconnected => "disconnected",
            Mark::AtcCalled => "atc_called",
        }
    }

    /// The words of `game.log.last_event`: fixed ones, so the text can hold no name.
    pub const fn words(self) -> &'static str {
        match self {
            Mark::ContractAccepted => "Contract accepted",
            Mark::ContractCompleted => "Contract completed",
            Mark::ContractFailed => "Contract failed",
            Mark::ContractShared => "Contract shared with you",
            Mark::BlueprintReceived => "Blueprint received",
            Mark::Spawned => "Spawned",
            Mark::Respawned => "Respawned",
            Mark::ShipDestroyed => "Ship destroyed nearby",
            Mark::ShipLost => "Own ship lost",
            Mark::QuantumRouted => "Quantum route set",
            Mark::QuantumArrived => "Quantum arrival",
            Mark::ArmisticeEntered => "Armistice entered",
            Mark::ArmisticeLeft => "Armistice left",
            Mark::MonitoredEntered => "Monitored space entered",
            Mark::MonitoredLeft => "Monitored space left",
            Mark::JurisdictionChanged => "Jurisdiction changed",
            Mark::RefineryDone => "Refinery order done",
            Mark::SessionJoined => "Session joined",
            Mark::SessionLeft => "Session left",
            Mark::Disconnected => "Disconnected",
            Mark::AtcCalled => "ATC called",
        }
    }

    /// Read by the contracts fold ("Missions" on), not by the session and signal folds.
    pub const fn from_missions(self) -> bool {
        matches!(
            self,
            Mark::ContractAccepted
                | Mark::ContractCompleted
                | Mark::ContractFailed
                | Mark::ContractShared
                | Mark::BlueprintReceived
        )
    }

    /// What a kept event of the session and signal folds means, if anything. Jurisdictions and
    /// ATC calls are told by the reader (it compares, and there is no event).
    pub fn of(e: &LogEvent) -> Option<Mark> {
        Some(match (e.kind, &e.data) {
            (EventKind::Spawned, _) => Mark::Spawned,
            (EventKind::Respawned, _) => Mark::Respawned,
            // Disabled is not lost, and a line without a readable level says neither.
            (
                EventKind::VehicleDestroyed,
                Some(EventData::VehicleDestroyed {
                    own, soft: false, ..
                }),
            ) => {
                if *own {
                    Mark::ShipLost
                } else {
                    Mark::ShipDestroyed
                }
            }
            (EventKind::QtRoute, _) => Mark::QuantumRouted,
            (EventKind::QtArrived, Some(EventData::QtArrived { own: true, .. })) => {
                Mark::QuantumArrived
            }
            (EventKind::RefineryDone, _) => Mark::RefineryDone,
            (EventKind::SessionJoin, _) => Mark::SessionJoined,
            (EventKind::SessionLeave, _) => Mark::SessionLeft,
            (EventKind::SessionDisconnect | EventKind::SessionDropped, _) => Mark::Disconnected,
            (EventKind::Zone, _) => match classify_zone(&e.detail)? {
                (_, _, Some(true), _) => Mark::ArmisticeEntered,
                (_, _, Some(false), _) => Mark::ArmisticeLeft,
                ("monitored", ..) => Mark::MonitoredEntered,
                (_, text, ..) if text.to_ascii_lowercase().contains("monitored space") => {
                    Mark::MonitoredLeft
                }
                _ => return None,
            },
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slot {
    /// Since the reader started: only goes up.
    pub total: u64,
    /// In this Game.log.
    pub count: u32,
    /// Log time of the newest, Unix ms.
    pub last_ms: Option<i64>,
}

impl Slot {
    pub(crate) fn hit(&mut self, t: Option<i64>) {
        self.total += 1;
        self.count = self.count.saturating_add(1);
        self.last_ms = t.or(self.last_ms);
    }

    /// A new Game.log.
    pub(crate) fn reset(&mut self) {
        self.count = 0;
        self.last_ms = None;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    slots: [Slot; MARKS],
    last: Option<(Mark, u32, i64)>,
}

impl Marks {
    pub fn hit(&mut self, m: Mark, t: Option<i64>) {
        let s = &mut self.slots[m as usize];
        s.hit(t);
        if let Some(t) = t {
            self.last = Some((m, s.count, t));
        }
    }

    pub fn get(&self, m: Mark) -> Slot {
        self.slots[m as usize]
    }

    /// The newest event: which, its number in this Game.log, its log time.
    pub fn last(&self) -> Option<(Mark, u32, i64)> {
        self.last
    }

    pub fn reset(&mut self) {
        self.slots.iter_mut().for_each(Slot::reset);
        self.last = None;
    }
}

/// Where the player is, as far as Game.log says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogPlace {
    Menu,
    Game,
    Arena,
}

impl LogPlace {
    pub const fn key(self) -> &'static str {
        match self {
            LogPlace::Menu => "menu",
            LogPlace::Game => "game",
            LogPlace::Arena => "arena",
        }
    }
}

/// What the `game.log.*` signals are made of (`publish::LogSignals`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogNow {
    pub place: Option<LogPlace>,
    /// Log time of the join, while on a server.
    pub joined_ms: Option<i64>,
    pub queue_position: Option<u32>,
    pub ships_nearby: u32,
    pub disconnects: u32,
    /// The injuries shown now (aged ones left out): counts and words only.
    pub injuries: super::injuries::Summary,
    pub marks: Marks,
    pub watches: [Option<super::watch::WatchNow>; starorg_core::telemetry::watches::WATCHES],
}
