//! Planets and moons, and how far each has turned.
//!
//! The game files say where a body is and how long one turn takes, not where the turn stands. That
//! comes from a clock counted from a fixed moment plus an offset per body (`data/turn-offsets.json`,
//! from StarOrg Lab). The clock was checked at Hurston, Crusader, Arial and Aberdeen (0.01 to 0.14
//! degrees off on 2026-12-23, though other readings of that day at Hurston are up to 0.34 off, see
//! `tests/readings.rs`); the other offsets are unchecked. A pilot who stands at a known place
//! can correct a body ([`Clock::correct`]).

use crate::{Vec3, signed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// 2020-01-01 00:00 UTC in milliseconds since 1970: the moment the turn clock counts from.
pub const TURN_EPOCH_MS: i64 = 1_577_836_800_000;

/// Farthest off its circle a reading may be and still correct a body, metres (the Lab's limit).
pub const CORRECT_LIMIT: f64 = 4_000.0;

static OFFSETS: LazyLock<BTreeMap<String, f64>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/turn-offsets.json")).expect("turn-offsets.json")
});

/// A planet or moon, from the game's data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// The game's code (`Stanton1b`), as in the Lab's map.
    pub id: String,
    pub name: String,
    /// Star system (`Stanton`). A `/showlocation` line does not name it.
    pub system: String,
    /// Centre, system frame, metres.
    pub pos: Vec3,
    /// Metres.
    pub radius: f64,
    /// Hours for one turn; `None`: it does not turn.
    pub spin_hours: Option<f64>,
    /// Radius of the zone that turns with the body, metres.
    pub grid: f64,
}

/// Latitude and longitude in degrees, height over the body's radius in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
}

pub fn lat_lon(local: Vec3, radius: f64) -> LatLon {
    let d = local.len();
    if d <= 0.0 {
        return LatLon {
            lat: 0.0,
            lon: 0.0,
            alt: -radius,
        };
    }
    LatLon {
        lat: (local.z() / d).clamp(-1.0, 1.0).asin().to_degrees(),
        lon: local.y().atan2(local.x()).to_degrees(),
        alt: d - radius,
    }
}

/// The body whose turning zone holds a point: the smallest zone when several do.
pub fn host_of<'a>(point: Vec3, system: &str, bodies: &'a [Body]) -> Option<&'a Body> {
    bodies
        .iter()
        .filter(|b| b.system == system && point.distance(b.pos) < b.grid)
        .min_by(|a, b| a.grid.total_cmp(&b.grid))
}

/// Why a reading cannot correct a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectError {
    /// The body does not turn, or the place or reading is on its axis.
    NoTurn,
    /// The reading is more than [`CORRECT_LIMIT`] off every spot the place passes through.
    NotThere,
}

/// How far each body has turned at a moment, with the pilot's own corrections.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Clock {
    /// Degrees to add to the clock, by body id.
    corrections: BTreeMap<String, f64>,
}

impl Clock {
    /// Degrees the body has turned at `at_ms` (milliseconds since 1970), 0 to 360. 0 for a body
    /// that does not turn; `None` for one whose turn nobody knows.
    pub fn turn(&self, body: &Body, at_ms: i64) -> Option<f64> {
        let Some(hours) = spin(body) else {
            return Some(0.0);
        };
        let own = self.corrections.get(&body.id).copied();
        let offset = OFFSETS.get(&body.id).copied();
        if own.is_none() && offset.is_none() {
            return None;
        }
        let turns = (at_ms - TURN_EPOCH_MS) as f64 / (hours * 3_600_000.0);
        let base = offset.unwrap_or(0.0) + own.unwrap_or(0.0);
        Some((base + (turns - turns.floor()) * 360.0).rem_euclid(360.0))
    }

    /// A system position read at `at_ms`, in the body's own frame.
    pub fn to_local(&self, body: &Body, pos: Vec3, at_ms: i64) -> Option<Vec3> {
        Some((pos - body.pos).rotate_z(-self.turn(body, at_ms)?))
    }

    /// Where a point of the body's own frame is in the system at `at_ms`.
    pub fn to_system(&self, body: &Body, local: Vec3, at_ms: i64) -> Option<Vec3> {
        Some(body.pos + local.rotate_z(self.turn(body, at_ms)?))
    }

    /// "I am here": the pilot stands at `place` (body frame) and read `pos` at `at_ms`. Sets the
    /// body's correction and returns how many degrees the turn moved.
    pub fn correct(
        &mut self,
        body: &Body,
        place: Vec3,
        pos: Vec3,
        at_ms: i64,
    ) -> Result<f64, CorrectError> {
        if spin(body).is_none() {
            return Err(CorrectError::NoTurn);
        }
        let read = pos - body.pos;
        let (r, p) = (read.x().hypot(read.y()), place.x().hypot(place.y()));
        // Not `<`: a figure that is not a number is refused too.
        if !(r >= 1.0 && p >= 1.0) {
            return Err(CorrectError::NoTurn);
        }
        if (r - p).hypot(read.z() - place.z()) > CORRECT_LIMIT {
            return Err(CorrectError::NotThere);
        }
        let is = (read.y().atan2(read.x()) - place.y().atan2(place.x())).to_degrees();
        // A body with no offset has no clock turn: count from a correction of nothing.
        let own = self.corrections.get(&body.id).copied().unwrap_or(0.0);
        let mut plain = self.clone();
        plain.corrections.insert(body.id.clone(), own);
        let was = plain.turn(body, at_ms).unwrap_or(0.0);
        let moved = signed(is - was);
        self.corrections
            .insert(body.id.clone(), signed(own + moved));
        Ok(moved)
    }

    /// Back to the plain clock for one body; whether it had a correction.
    pub fn forget(&mut self, body_id: &str) -> bool {
        self.corrections.remove(body_id).is_some()
    }

    pub fn corrections(&self) -> &BTreeMap<String, f64> {
        &self.corrections
    }
}

fn spin(body: &Body) -> Option<f64> {
    body.spin_hours.filter(|h| h.is_finite() && *h != 0.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn body(id: &str) -> Body {
        Body {
            id: id.into(),
            name: id.into(),
            system: "Stanton".into(),
            pos: Vec3::new(1.0e10, -2.0e9, 3.0e6),
            radius: 1_000_000.0,
            spin_hours: Some(2.48),
            grid: 1_400_000.0,
        }
    }

    const NOW: i64 = 1_798_200_000_000;

    #[test]
    fn a_parked_ship_keeps_its_point_as_the_body_turns() {
        let (c, b) = (Clock::default(), body("Nyx1"));
        let local = Vec3::new(700_000.0, -300_000.0, 648_000.0);
        for min in [0, 7, 90, 1000] {
            let at = NOW + min * 60_000;
            let sys = c.to_system(&b, local, at).unwrap();
            assert!(c.to_local(&b, sys, at).unwrap().distance(local) < 0.01);
        }
        // A quarter of a turn moves it a long way in the system.
        let later = NOW + (2.48 * 900_000.0) as i64;
        let moved = c
            .to_system(&b, local, NOW)
            .unwrap()
            .distance(c.to_system(&b, local, later).unwrap());
        assert!(moved > 1.0e6, "{moved}");
    }

    #[test]
    fn a_reading_at_a_known_place_corrects_the_body() {
        for id in ["Nyx1", "NoOffset"] {
            let b = body(id);
            let place = Vec3::new(800_000.0, 100_000.0, 591_600.0);
            // The body really is 1.5 degrees ahead of the clock.
            let mut real = Clock::default();
            real.corrections.insert(id.into(), 1.5);
            let read = real.to_system(&b, place, NOW).unwrap();

            let mut c = Clock::default();
            assert_eq!(c.turn(&b, NOW).is_none(), id == "NoOffset");
            assert!((c.correct(&b, place, read, NOW).unwrap() - 1.5).abs() < 1e-6);
            // It holds hours later, and a second reading changes nothing.
            let at = NOW + 5 * 3_600_000;
            let read = real.to_system(&b, place, at).unwrap();
            assert!(c.to_local(&b, read, at).unwrap().distance(place) < 1.0);
            assert!(c.correct(&b, place, read, at).unwrap().abs() < 1e-6);
            assert!(c.forget(id) && !c.forget(id));
        }
    }

    #[test]
    fn a_reading_elsewhere_corrects_nothing() {
        let (mut c, b) = (Clock::default(), body("Nyx1"));
        let place = Vec3::new(800_000.0, 100_000.0, 591_600.0);
        let far = c
            .to_system(&b, place + Vec3::new(0.0, 0.0, 5_000.0), NOW)
            .unwrap();
        assert_eq!(c.correct(&b, place, far, NOW), Err(CorrectError::NotThere));
        let pole = Vec3::new(0.0, 0.0, 1_000_000.0);
        assert_eq!(
            c.correct(&b, pole, b.pos + pole, NOW),
            Err(CorrectError::NoTurn)
        );
        let still = Body {
            spin_hours: None,
            ..b.clone()
        };
        assert_eq!(c.turn(&still, NOW), Some(0.0));
        assert_eq!(
            c.correct(&still, place, b.pos + place, NOW),
            Err(CorrectError::NoTurn)
        );
        assert!(c.corrections().is_empty());
    }

    #[test]
    fn the_smallest_zone_of_the_right_system_holds_a_point() {
        let planet = body("Stanton1");
        let moon = Body {
            pos: planet.pos + Vec3::new(1_300_000.0, 0.0, 0.0),
            grid: 300_000.0,
            ..body("Stanton1a")
        };
        let all = [planet.clone(), moon.clone()];
        let host = |p| host_of(p, "Stanton", &all).map(|b| b.id.as_str());
        assert_eq!(host(moon.pos), Some("Stanton1a"));
        assert_eq!(host(planet.pos), Some("Stanton1"));
        assert_eq!(host(Vec3::default()), None);
        assert_eq!(host_of(moon.pos, "Pyro", &all), None);
    }
}
