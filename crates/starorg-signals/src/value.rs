//! What a signal can read as.

use std::sync::Arc;

use crate::catalogue::{Kind, SignalDef};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// No stream, a stale stream, or a source this subscriber did not ask for.
    NoData,
    /// The signal needs a vehicle and the player is in none.
    NoShip,
    /// "N/A": this build or ship does not have the field, or the rule is switched off.
    NotAvailable,
    Bool(bool),
    State(State),
    Number(f64),
    Count(u32),
    Ratios(Arc<[f32]>),
    /// An alert level. `value` is the number that the rule read, when it has one.
    Alert {
        active: bool,
        value: Option<f64>,
    },
    /// A counter that only goes up. Set with [`Batch::pulse`](crate::Batch::pulse).
    Pulse {
        count: u64,
    },
    /// Unix milliseconds.
    TimeMs(i64),
    Text(Arc<str>),
}

/// No display text and no colour: those are the binding engine's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// One of the catalogue's keys for the signal.
    pub key: &'static str,
    /// Two-state groups only.
    pub on: Option<bool>,
    /// A state the pilot normally does not want.
    pub caution: bool,
    /// Still settling (gear moving, a lamp flashing, a mode spooling).
    pub pending: bool,
}

impl State {
    pub const fn key(key: &'static str) -> State {
        State {
            key,
            on: None,
            caution: false,
            pending: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Game,
    Replay,
    Mock,
}

/// A set of sources. A subscriber only sees samples from the sources it listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources(u8);

impl Sources {
    /// The default: a replay or the mock generator lights nothing unless asked.
    pub const GAME: Sources = Sources(1);
    pub const ALL: Sources = Sources(0b111);

    pub const fn only(source: Source) -> Sources {
        Sources(1 << source as u8)
    }

    #[must_use]
    pub const fn with(self, source: Source) -> Sources {
        Sources(self.0 | 1 << source as u8)
    }

    pub const fn has(self, source: Source) -> bool {
        self.0 & (1 << source as u8) != 0
    }
}

impl Default for Sources {
    fn default() -> Self {
        Sources::GAME
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub value: Value,
    /// Bus sequence number of the batch that last changed it.
    pub seq: u64,
    /// Unix milliseconds of that batch.
    pub at_ms: u64,
    pub source: Source,
}

/// What a signal reads with no stream, and what a subscriber reads for a source it did not
/// ask for. `game.link` and `game.running` are the only signals that never read `NoData`.
pub(crate) fn initial(def: &SignalDef) -> Value {
    match def.id {
        "game.link" => Value::State(State::key("off")),
        "game.running" => Value::Bool(false),
        _ => Value::NoData,
    }
}

/// Fits a published value to its signal: numbers are clamped and rounded to the catalogue's
/// step (so jitter in the fourth decimal is not a change), text and lists are cut to their
/// limits. `None`: the value is of the wrong kind for the signal, which is a programming
/// error in the publisher.
pub(crate) fn fit(def: &SignalDef, value: Value) -> Option<Value> {
    Some(match (value, &def.kind) {
        (v @ (Value::NoData | Value::NoShip | Value::NotAvailable), _) => v,
        (v @ Value::Bool(_), Kind::Bool) => v,
        (Value::State(s), Kind::State { keys }) => {
            let key = keys.iter().copied().find(|k| *k == s.key)?;
            Value::State(State { key, ..s })
        }
        (Value::Number(n), Kind::Number { min, max, step, .. }) => {
            if !n.is_finite() {
                return Some(Value::NotAvailable);
            }
            Value::Number(round(clamp(n, *min, *max), *step))
        }
        (v @ Value::Count(_), Kind::Count) => v,
        (Value::Ratios(r), Kind::Ratios { max_len }) => Value::Ratios(
            r.iter()
                .take(usize::from(*max_len))
                .map(|x| {
                    if x.is_finite() {
                        (x.clamp(0.0, 1.0) * 100.0).round() / 100.0
                    } else {
                        0.0
                    }
                })
                .collect(),
        ),
        (Value::Alert { active, value }, Kind::AlertLevel { .. }) => Value::Alert {
            active,
            value: value.filter(|v| v.is_finite()),
        },
        (v @ Value::TimeMs(_), Kind::TimeMs) => v,
        (Value::Text(t), Kind::Text { max_chars }) => {
            let max = usize::from(*max_chars);
            if t.chars().count() <= max {
                Value::Text(t)
            } else {
                Value::Text(t.chars().take(max).collect::<String>().into())
            }
        }
        // A pulse is counted by the bus, never set.
        _ => return None,
    })
}

fn clamp(n: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    let n = min.map_or(n, |m| n.max(m));
    max.map_or(n, |m| n.min(m))
}

fn round(n: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return n;
    }
    let k = (n / step).round();
    // A step below 1 divides by its inverse: 82 / 100 is 0.82, where 82 * 0.01 is not.
    let v = if step < 1.0 {
        k / (1.0 / step).round()
    } else {
        k * step
    };
    // "+ 0.0" turns -0.0 into 0.0, so the two do not read as a change.
    v + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SignalId;

    fn def(id: &str) -> &'static SignalDef {
        SignalId::of(id).unwrap().def()
    }

    #[test]
    fn numbers_round_to_the_step_and_clamp() {
        let hull = def("ship.hull");
        assert_eq!(fit(hull, Value::Number(0.4999)), Some(Value::Number(0.5)));
        assert_eq!(
            fit(hull, Value::Number(0.5001)),
            fit(hull, Value::Number(0.4999))
        );
        assert_eq!(fit(hull, Value::Number(7.0)), Some(Value::Number(1.0)));
        assert_eq!(
            fit(hull, Value::Number(f64::NAN)),
            Some(Value::NotAvailable)
        );
        let alt = def("ship.altitude");
        assert_eq!(fit(alt, Value::Number(1234.0)), Some(Value::Number(1230.0)));
        assert_eq!(fit(alt, Value::Number(-0.1)), Some(Value::Number(0.0)));
    }

    #[test]
    fn a_wrong_kind_or_key_is_refused() {
        assert_eq!(fit(def("ship.hull"), Value::Bool(true)), None);
        assert_eq!(
            fit(def("control.gear"), Value::State(State::key("SIDEWAYS"))),
            None
        );
        assert!(fit(def("control.gear"), Value::State(State::key("DOWN"))).is_some());
        assert_eq!(fit(def("alert.you_died"), Value::Pulse { count: 9 }), None);
    }

    #[test]
    fn text_and_lists_are_cut_to_their_limits() {
        let long: Arc<str> = "x".repeat(200).into();
        let Some(Value::Text(t)) = fit(def("game.channel"), Value::Text(long)) else {
            panic!("text");
        };
        assert_eq!(t.chars().count(), 24);
        let faces: Arc<[f32]> = vec![0.5; 20].into();
        let Some(Value::Ratios(r)) = fit(def("ship.shield.faces"), Value::Ratios(faces)) else {
            panic!("ratios");
        };
        assert_eq!(r.len(), 8);
    }

    #[test]
    fn the_absent_values_fit_every_signal() {
        for id in SignalId::all() {
            for v in [Value::NoData, Value::NoShip, Value::NotAvailable] {
                assert_eq!(fit(id.def(), v.clone()), Some(v));
            }
        }
    }
}
