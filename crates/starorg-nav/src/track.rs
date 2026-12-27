//! Where the pilot is between two fixes: the last fix, moved on by heading and speed.
//!
//! The game tells no position, so this drifts. Heading is where the nose points: a ship sliding
//! sideways goes somewhere else, and wind and a coarse compass add to it. So the estimate is
//! trusted by how far it has flown, not by its age: a parked ship's fix stays good.

use crate::Vec3;
use crate::guide::step;
use serde::{Deserialize, Serialize};

/// Flown farther than this since the fix, the estimate is poor: ask for a new one. A choice, not a
/// measurement.
pub const POOR_AFTER_M: f64 = 60_000.0;

/// Moved less than this since the fix still counts as the fix.
pub const FIX_WITHIN_M: f64 = 100.0;

/// Longest gap between two readings that is flown over, milliseconds. After a longer one nobody
/// knows what the ship did in it.
pub const MAX_GAP_MS: i64 = 5_000;

/// How far to trust the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// The pilot's own reading, and not moved since.
    Fix,
    Estimate,
    Poor,
}

/// One telemetry reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// Compass heading, degrees.
    pub heading: f64,
    /// Speed in all, m/s.
    pub speed: f64,
    /// Upward speed, m/s.
    pub vertical: f64,
}

impl Motion {
    /// Speed over the ground, m/s.
    pub fn ground_speed(&self) -> f64 {
        (self.speed.powi(2) - self.vertical.powi(2)).max(0.0).sqrt()
    }

    fn is_finite(&self) -> bool {
        self.heading.is_finite() && self.speed.is_finite() && self.vertical.is_finite()
    }
}

/// The point on one body since a fix.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    at: Vec3,
    radius: f64,
    fix_ms: i64,
    /// The last reading: it holds until the next one.
    last: Option<(i64, Motion)>,
    flown: f64,
    gap: bool,
}

impl Track {
    /// A fix at `local` (the body's frame) taken at `fix_ms`.
    pub fn new(local: Vec3, radius: f64, fix_ms: i64) -> Self {
        Self {
            at: local,
            radius,
            fix_ms,
            last: None,
            flown: 0.0,
            gap: false,
        }
    }

    /// A telemetry reading at `at_ms`. Older ones than the last, and broken ones, are ignored.
    pub fn motion(&mut self, at_ms: i64, m: Motion) {
        if !m.is_finite() || at_ms < self.fix_ms {
            return;
        }
        let Some((then, was)) = self.last else {
            self.gap |= at_ms - self.fix_ms > MAX_GAP_MS && m.speed > 1.0;
            self.last = Some((at_ms, m));
            return;
        };
        let ms = at_ms - then;
        if ms <= 0 {
            return;
        }
        if ms > MAX_GAP_MS {
            self.gap |= was.speed > 1.0 || m.speed > 1.0;
        } else {
            let s = ms as f64 / 1000.0;
            let metres = was.ground_speed() * s;
            self.at = step(self.at, self.radius, was.heading, metres, was.vertical * s);
            self.flown += was.speed.abs() * s;
        }
        self.last = Some((at_ms, m));
    }

    /// The point now, in the body's frame.
    pub fn at(&self) -> Vec3 {
        self.at
    }

    pub fn fix_ms(&self) -> i64 {
        self.fix_ms
    }

    pub fn quality(&self) -> Quality {
        if self.gap || self.flown > POOR_AFTER_M {
            Quality::Poor
        } else if self.flown > FIX_WITHIN_M {
            Quality::Estimate
        } else {
            Quality::Fix
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::guide;

    const R: f64 = 1_000_000.0;
    const START: Vec3 = Vec3::new(R, 0.0, 0.0);

    fn m(heading: f64, speed: f64, vertical: f64) -> Motion {
        Motion {
            heading,
            speed,
            vertical,
        }
    }

    #[test]
    fn flies_on_from_the_fix() {
        let mut t = Track::new(START, R, 1_000);
        assert_eq!(t.quality(), Quality::Fix);
        for i in 0..=100 {
            t.motion(1_000 + i * 200, m(90.0, 500.0, 300.0));
        }
        // 20 s at 400 m/s over the ground, climbing 300 m/s.
        let g = guide(START, t.at(), R).unwrap();
        assert!((g.distance - 8_000.0).abs() < 1.0, "{g:?}");
        assert!((g.bearing.unwrap() - 90.0).abs() < 0.01);
        assert!((g.climb - 6_000.0).abs() < 1.0);
        assert_eq!(t.quality(), Quality::Estimate);
    }

    #[test]
    fn parked_stays_a_fix_and_far_flown_is_poor() {
        let mut t = Track::new(START, R, 0);
        for i in 0..=3_600 {
            t.motion(i * 1_000, m(10.0, 0.0, 0.0));
        }
        assert_eq!((t.quality(), t.at()), (Quality::Fix, START));
        for i in 3_601..=3_670 {
            t.motion(i * 1_000, m(10.0, 1_000.0, 0.0));
        }
        assert_eq!(t.quality(), Quality::Poor);
    }

    #[test]
    fn a_gap_in_flight_is_poor_and_not_flown_over() {
        let mut t = Track::new(START, R, 0);
        t.motion(0, m(0.0, 800.0, 0.0));
        t.motion(60_000, m(0.0, 800.0, 0.0));
        assert_eq!((t.quality(), t.at()), (Quality::Poor, START));
        // Telemetry that starts long after the fix, already flying.
        let mut t = Track::new(START, R, 0);
        t.motion(60_000, m(0.0, 800.0, 0.0));
        assert_eq!(t.quality(), Quality::Poor);
    }

    #[test]
    fn old_and_broken_readings_change_nothing() {
        let mut t = Track::new(START, R, 1_000);
        t.motion(0, m(0.0, 800.0, 0.0));
        t.motion(1_000, m(f64::NAN, 800.0, 0.0));
        assert_eq!(t, Track::new(START, R, 1_000));
        // More climb than speed (rounding): no ground speed, not a broken number.
        assert_eq!(m(0.0, 10.0, 10.1).ground_speed(), 0.0);
    }
}
