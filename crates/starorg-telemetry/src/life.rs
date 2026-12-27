//! The player's own life state (docs/plans/specs/relay-party-fleet.md, section 6): ok, down,
//! incapacitated or dead, for the card a relay shows teammates.
//!
//! - **Health 0 means down or dead, not dead**: the current game build shows it through an
//!   incapacitation and sends no event. So it reads [`Life::Down`], after [`DEBOUNCE_S`];
//!   [`Life::Dead`] and [`Life::Downed`] come only from the game's own events
//!   (`ACTOR_DEAD`, `ACTOR_DOWNED`; not seen in a current build).
//! - Any of these clears it: health above 0, a spawn or respawn (the frame's event or the
//!   Game.log line), no actor for [`NO_ACTOR_S`], the end of the stream. A shorter gap holds
//!   the state: a respawn was seen to drop the actor for 0.7 s.
//! - Never an input: corpse item lines (they name no owner), vehicle destroyed lines, the heart
//!   rate, the emergency services toast. Nothing says who or what did it, or where.
//!
//! Pure and clock-injected (`now` in seconds of any rising clock).

use crate::context::FrameEvents;
use serde::Serialize;
use serde_json::Value;

/// Health must read 0 this long (seconds) before it counts.
pub const DEBOUNCE_S: f64 = 0.5;
/// No actor in the frames for this long clears the state.
pub const NO_ACTOR_S: f64 = 60.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    #[default]
    Ok,
    /// Health reads 0: incapacitated or dead, the frame does not say which.
    Down,
    /// The game said incapacitated.
    Downed,
    /// The game said dead.
    Dead,
}

impl Life {
    /// The name a frame carries it under; none for [`Life::Ok`] (the field is absent).
    pub fn name(self) -> Option<&'static str> {
        match self {
            Life::Ok => None,
            Life::Down => Some("down"),
            Life::Downed => Some("downed"),
            Life::Dead => Some("dead"),
        }
    }
}

#[derive(Debug, Default)]
pub struct LifeTracker {
    life: Life,
    /// When the state began.
    since: f64,
    /// Health 0 since, while it does not count yet.
    zero: Option<f64>,
    /// No actor since.
    gone: Option<f64>,
    events: FrameEvents,
}

impl LifeTracker {
    /// One raw frame.
    pub fn frame(&mut self, frame: &Value, now: f64) -> Life {
        let events = self.events.push(frame, now);
        let has = |name: &str| {
            events
                .iter()
                .any(|e| e.kind.strip_prefix("GAME_EVENT_TYPE_").unwrap_or(&e.kind) == name)
        };
        match health(frame) {
            Health::Above => {
                self.gone = None;
                self.clear();
            }
            Health::Zero => {
                self.gone = None;
                let t = *self.zero.get_or_insert(now);
                if self.life == Life::Ok && now - t >= DEBOUNCE_S {
                    self.set(Life::Down, t);
                }
            }
            Health::Unknown => {
                self.gone = None;
                self.zero = None;
            }
            Health::NoActor => {
                self.zero = None;
                if now - *self.gone.get_or_insert(now) >= NO_ACTOR_S {
                    self.clear();
                }
            }
        }
        if has("ACTOR_SPAWN") || has("ACTOR_RESPAWN") {
            self.clear();
        }
        // The game's word wins; dead over incapacitated in the same frame.
        if has("ACTOR_DEAD") {
            match self.life {
                Life::Ok | Life::Downed => self.set(Life::Dead, now),
                Life::Down => self.life = Life::Dead,
                Life::Dead => {}
            }
        } else if has("ACTOR_DOWNED") {
            match self.life {
                Life::Ok => self.set(Life::Downed, now),
                Life::Down => self.life = Life::Downed,
                Life::Downed | Life::Dead => {}
            }
        }
        self.life
    }

    /// Game.log says the player spawned or respawned.
    pub fn spawned(&mut self) {
        self.clear();
    }

    /// The stream ended.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn life(&self) -> Life {
        self.life
    }

    /// Whole seconds since the state began (none while ok).
    pub fn age_s(&self, now: f64) -> Option<u32> {
        (self.life != Life::Ok).then(|| (now - self.since).max(0.0) as u32)
    }

    fn set(&mut self, life: Life, since: f64) {
        self.life = life;
        self.since = since;
    }

    fn clear(&mut self) {
        self.life = Life::Ok;
        self.zero = None;
    }
}

enum Health {
    NoActor,
    /// An actor without a health this build can read.
    Unknown,
    Zero,
    Above,
}

fn health(frame: &Value) -> Health {
    let Some(actor) = frame
        .get("actor")
        .filter(|a| a.as_object().is_some_and(|m| !m.is_empty()))
    else {
        return Health::NoActor;
    };
    let num = |k: &str| {
        actor
            .get("vitals")?
            .get("health")?
            .get(k)?
            .as_f64()
            .filter(|x| x.is_finite())
    };
    match (num("current"), num("max")) {
        (Some(c), Some(m)) if m > 0.0 => {
            if c > 0.0 {
                Health::Above
            } else {
                Health::Zero
            }
        }
        _ => Health::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hp(x: f64) -> Value {
        json!({"actor": {"vitals": {"health": {"current": x, "max": 100.0}, "heart_rate": 120}}})
    }

    fn with(mut f: Value, events: &[&str]) -> Value {
        let list: Vec<Value> = events
            .iter()
            .map(|e| json!({"type": format!("GAME_EVENT_TYPE_{e}")}))
            .collect();
        f["events"] = json!({ "events": list });
        f
    }

    #[test]
    fn health_zero_is_down_never_dead() {
        let mut t = LifeTracker::default();
        assert_eq!(t.frame(&hp(38.0), 0.0), Life::Ok);
        assert_eq!(t.frame(&hp(0.0), 1.0), Life::Ok);
        assert_eq!(t.frame(&hp(0.0), 1.4), Life::Ok);
        assert_eq!(t.frame(&hp(0.0), 1.5), Life::Down);
        for s in 2..600 {
            assert_eq!(t.frame(&hp(0.0), f64::from(s)), Life::Down);
        }
        assert_eq!(t.age_s(43.2), Some(42));
        // One frame at 0 is nothing.
        let mut t = LifeTracker::default();
        t.frame(&hp(0.0), 0.0);
        t.frame(&hp(5.0), 0.3);
        assert_eq!(t.frame(&hp(0.0), 0.6), Life::Ok);
        // In a seat too.
        let mut f = hp(0.0);
        f["vehicle"] = json!({"state": {"class_name": "X"}});
        t.frame(&f, 1.0);
        assert_eq!(t.frame(&f, 2.0), Life::Down);
    }

    #[test]
    fn the_games_events_name_it() {
        let mut t = LifeTracker::default();
        t.frame(&hp(0.0), 0.0);
        t.frame(&hp(0.0), 1.0);
        // Upgraded, the time goes on.
        assert_eq!(
            t.frame(&with(hp(0.0), &["ACTOR_DOWNED"]), 5.0),
            Life::Downed
        );
        assert_eq!(t.age_s(6.0), Some(6));
        // The game repeats an event on a few frames; dead starts the time again.
        t.frame(&with(hp(0.0), &["ACTOR_DOWNED"]), 5.1);
        assert_eq!(t.frame(&with(hp(0.0), &["ACTOR_DEAD"]), 10.0), Life::Dead);
        assert_eq!(t.age_s(12.0), Some(2));
        assert_eq!(t.frame(&with(hp(0.0), &["ACTOR_DOWNED"]), 13.0), Life::Dead);
        // Both in one frame: dead.
        let mut t = LifeTracker::default();
        assert_eq!(
            t.frame(&with(hp(0.0), &["ACTOR_DOWNED", "ACTOR_DEAD"]), 0.0),
            Life::Dead
        );
    }

    #[test]
    fn life_clears() {
        let down = || {
            let mut t = LifeTracker::default();
            t.frame(&hp(0.0), 0.0);
            assert_eq!(t.frame(&hp(0.0), 1.0), Life::Down);
            t
        };
        let mut t = down();
        assert_eq!(t.frame(&hp(12.0), 2.0), Life::Ok);
        assert_eq!(t.age_s(3.0), None);
        for e in ["ACTOR_SPAWN", "ACTOR_RESPAWN"] {
            assert_eq!(down().frame(&with(hp(0.0), &[e]), 2.0), Life::Ok, "{e}");
        }
        let mut t = down();
        t.spawned();
        assert_eq!(t.life(), Life::Ok);
        let mut t = down();
        t.reset();
        assert_eq!(t.life(), Life::Ok);
        // The respawn's short gap holds it; a minute without an actor does not.
        for none in [json!({}), json!({"actor": null}), json!({"actor": {}})] {
            let mut t = down();
            assert_eq!(t.frame(&none, 2.0), Life::Down);
            assert_eq!(t.frame(&none, 61.9), Life::Down);
            assert_eq!(t.frame(&none, 62.0), Life::Ok);
        }
        // A frame without a health it can read changes nothing.
        let mut t = down();
        let odd = json!({"actor": {"vitals": {"health": {"current": 0, "max": 0}}}});
        assert_eq!(t.frame(&odd, 2.0), Life::Down);
        assert_eq!(LifeTracker::default().frame(&odd, 0.0), Life::Ok);
    }

    #[test]
    fn corpse_bursts_are_not_a_death() {
        // The Game.log has one way in, `spawned`; a corpse line, a destroyed vehicle and the
        // emergency toast have none. A falling heart rate and other events change nothing.
        let mut t = LifeTracker::default();
        let mut f = with(hp(100.0), &["ACTOR_LEAVE_SEAT", "VEHICLE_DESTROYED"]);
        f["actor"]["vitals"]["heart_rate"] = json!(32);
        f["corpse_items"] = json!(9);
        for s in 0..20 {
            assert_eq!(t.frame(&f, f64::from(s)), Life::Ok);
        }
    }
}
