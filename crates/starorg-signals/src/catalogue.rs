//! The signal catalogue: every id the bus can carry, with its kind and class.
//!
//! Rules (spec section 2):
//!
//! 1. An id is never renamed and never reused. A signal that goes away is marked `retired`.
//! 2. Kind and class never change for an id, except that a class may go from `Identity` to
//!    `Plain`.
//! 3. `verified` is information, not contract.
//! 4. A wildcard never matches an `Identity` signal ([`crate::Selector`]).
//!
//! `tests/catalogue.rs` holds these against a committed golden file.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::table::TABLE;

/// Goes up when signals are added or retired. Every signal carries the version that added it.
pub const CATALOGUE_VERSION: u32 = 10;

/// The first segment of an id. Each family has one publisher at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Control,
    Ship,
    Alert,
    Mission,
    Game,
    Identity,
    /// The player's own body and the air around it (catalogue version 2).
    Actor,
    /// The way to a destination (catalogue version 6). Tells where the player is: every signal
    /// is [`Class::Identity`]. Published by the Navigation plugin, not by telemetry.
    Nav,
    /// The hangar and zone timers (catalogue version 7). Published by the app's timers, which
    /// run with Live telemetry off; worked out from this PC's clock alone.
    Timers,
}

impl Family {
    pub const ALL: [Family; 9] = [
        Family::Control,
        Family::Ship,
        Family::Alert,
        Family::Mission,
        Family::Game,
        Family::Identity,
        Family::Actor,
        Family::Nav,
        Family::Timers,
    ];

    /// The id prefix without the dot: `control`.
    pub const fn prefix(self) -> &'static str {
        match self {
            Family::Control => "control",
            Family::Ship => "ship",
            Family::Alert => "alert",
            Family::Mission => "mission",
            Family::Game => "game",
            Family::Identity => "identity",
            Family::Actor => "actor",
            Family::Nav => "nav",
            Family::Timers => "timers",
        }
    }

    pub(crate) const fn bit(self) -> u16 {
        1 << self as u16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Plain,
    /// Can name a person, an account or a place in time. Needs its own grant, by exact id.
    Identity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warn,
    Critical,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warn => "warn",
            Severity::Critical => "critical",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    None,
    MetersPerSecond,
    Meters,
    Degrees,
    G,
    /// 0..1.
    Ratio,
    Percent,
    Seconds,
    Milliseconds,
    FramesPerSecond,
    Credits,
    BeatsPerMinute,
    Celsius,
    /// Air density.
    KilogramsPerCubicMeter,
}

impl Unit {
    /// The closed list, as `gen-signals.ts` has it.
    pub const ALL: [Unit; 14] = [
        Unit::None,
        Unit::MetersPerSecond,
        Unit::Meters,
        Unit::Degrees,
        Unit::G,
        Unit::Ratio,
        Unit::Percent,
        Unit::Seconds,
        Unit::Milliseconds,
        Unit::FramesPerSecond,
        Unit::Credits,
        Unit::BeatsPerMinute,
        Unit::Celsius,
        Unit::KilogramsPerCubicMeter,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Unit::None => "",
            Unit::MetersPerSecond => "m/s",
            Unit::Meters => "m",
            Unit::Degrees => "deg",
            Unit::G => "G",
            Unit::Ratio => "ratio",
            Unit::Percent => "%",
            Unit::Seconds => "s",
            Unit::Milliseconds => "ms",
            Unit::FramesPerSecond => "fps",
            Unit::Credits => "credits",
            Unit::BeatsPerMinute => "bpm",
            Unit::Celsius => "°C",
            Unit::KilogramsPerCubicMeter => "kg/m³",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    /// One of a closed list of keys ("UP", "DOWN").
    State {
        keys: &'static [&'static str],
    },
    Number {
        unit: Unit,
        min: Option<f64>,
        max: Option<f64>,
        step: f64,
    },
    Count,
    /// A short list of 0..1 values (shield faces).
    Ratios {
        max_len: u8,
    },
    /// Holds while a rule's condition holds.
    AlertLevel {
        severity: Severity,
    },
    /// Fires and is over. The value is a counter that only goes up.
    AlertPulse {
        severity: Severity,
    },
    /// A counter that only goes up, with no rule behind it.
    Pulse,
    /// Unix milliseconds.
    TimeMs,
    Text {
        max_chars: u16,
    },
}

impl Kind {
    /// Numbers and ratio lists are rate capped per subscription; everything else is
    /// delivered at once.
    pub const fn rate_capped(&self) -> bool {
        matches!(self, Kind::Number { .. } | Kind::Ratios { .. })
    }

    pub const fn is_pulse(&self) -> bool {
        matches!(self, Kind::AlertPulse { .. } | Kind::Pulse)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalDef {
    /// `control.gear`: lower case segments joined by dots; the first is the family.
    pub id: &'static str,
    pub family: Family,
    pub kind: Kind,
    pub class: Class,
    /// Catalogue version that added it.
    pub since: u32,
    /// False: never seen changing in a real session.
    pub verified: bool,
    /// Reads `NoShip` outside a vehicle.
    pub needs_ship: bool,
    /// Catalogue version that retired it; it reads `NotAvailable` from then on.
    pub retired: Option<u32>,
}

impl SignalDef {
    /// Read from Game.log, not from a frame (a stream that goes stale leaves it).
    pub fn from_log(&self) -> bool {
        self.id.starts_with("game.log.")
    }
}

/// Every signal, in catalogue order. The order is append-only.
pub fn signals() -> &'static [SignalDef] {
    TABLE
}

/// A signal of the catalogue. Cheap to copy; can only be made from a known id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SignalId(u16);

impl SignalId {
    pub fn of(id: &str) -> Option<SignalId> {
        static INDEX: OnceLock<HashMap<&'static str, u16>> = OnceLock::new();
        INDEX
            .get_or_init(|| {
                TABLE
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (d.id, i as u16))
                    .collect()
            })
            .get(id)
            .copied()
            .map(SignalId)
    }

    pub fn all() -> impl Iterator<Item = SignalId> {
        (0..TABLE.len() as u16).map(SignalId)
    }

    pub fn def(self) -> &'static SignalDef {
        &TABLE[self.0 as usize]
    }

    pub fn as_str(self) -> &'static str {
        self.def().id
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

impl std::fmt::Display for SignalId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_round_trips() {
        for id in SignalId::all() {
            assert_eq!(SignalId::of(id.as_str()), Some(id));
        }
        assert_eq!(SignalId::of("control.nope"), None);
        assert_eq!(SignalId::of(""), None);
    }
}
