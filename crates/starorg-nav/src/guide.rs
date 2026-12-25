//! From one point on a body to another: how far, which way, how much higher.
//!
//! North is the body's +z axis, the one it turns about, and a bearing runs clockwise from it: 90 is
//! east, the way the ground moves. That the ship's compass counts the same way is **assumed** and
//! has to be checked in the game (spec, step 0b).

use crate::Vec3;
use serde::Serialize;

/// Within this many metres along the ground there is no useful bearing.
pub const AT_PLACE: f64 = 50.0;

/// The way to a destination on the same body.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Guidance {
    /// Along the ground (the body's radius), metres.
    pub distance: f64,
    /// Compass bearing to set off on, 0 to 360. `None` at the place, over a pole, or when the
    /// destination is exactly on the other side of the body.
    pub bearing: Option<f64>,
    /// Destination's height less yours, metres.
    pub climb: f64,
}

impl Guidance {
    /// Degrees to turn from `heading`: positive is right, -180 to 180.
    pub fn turn(&self, heading: f64) -> Option<f64> {
        Some(signed(self.bearing? - heading))
    }

    /// Seconds to go at this speed over the ground (m/s) and heading; `None` when not getting nearer.
    pub fn eta(&self, heading: f64, ground_speed: f64) -> Option<f64> {
        let closing = ground_speed * self.turn(heading)?.to_radians().cos();
        (closing > 1.0).then(|| self.distance / closing)
    }
}

/// Degrees folded into -180 to 180.
pub fn signed(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

/// North and east at a point (unit vector from the centre); `None` over a pole.
fn compass(up: Vec3) -> Option<(Vec3, Vec3)> {
    // Under a metre from the axis on a body of 1,000 km.
    if up.x().hypot(up.y()) < 1e-6 {
        return None;
    }
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).unit()?;
    Some((up.cross(east), east))
}

/// The way from `from` to `to`, both in the frame of a body of this radius. `None` when either is
/// at its centre.
pub fn guide(from: Vec3, to: Vec3, radius: f64) -> Option<Guidance> {
    let (a, b) = (from.unit()?, to.unit()?);
    let (sin, cos) = (a.cross(b).len(), a.dot(b));
    let distance = radius * sin.atan2(cos);
    // `sin` is 0 on the exact other side too, where every way is as good.
    let bearing = compass(a)
        .filter(|_| distance > AT_PLACE && sin > 1e-9)
        .map(|(north, east)| {
            b.dot(east)
                .atan2(b.dot(north))
                .to_degrees()
                .rem_euclid(360.0)
        });
    Some(Guidance {
        distance,
        bearing,
        climb: to.len() - from.len(),
    })
}

/// `from` moved `metres` over the ground on `heading`, and `climb` metres up. Stays put over a pole.
pub fn step(from: Vec3, radius: f64, heading: f64, metres: f64, climb: f64) -> Vec3 {
    let Some(up) = from.unit() else {
        return from;
    };
    let height = from.len() + climb;
    let Some((north, east)) = compass(up).filter(|_| radius > 0.0) else {
        return up * height;
    };
    let (s, c) = heading.to_radians().sin_cos();
    let (sa, ca) = (metres / radius).sin_cos();
    (up * ca + (north * c + east * s) * sa) * height
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = 1_000_000.0;

    fn at(lat: f64, lon: f64, alt: f64) -> Vec3 {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        Vec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()) * (R + alt)
    }

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn bearings_run_clockwise_from_north() {
        let deg = R.to_radians();
        for (to, want) in [
            (at(1.0, 0.0, 0.0), 0.0),
            (at(0.0, 1.0, 0.0), 90.0),
            (at(-1.0, 0.0, 0.0), 180.0),
            (at(0.0, -1.0, 0.0), 270.0),
        ] {
            let g = guide(at(0.0, 0.0, 300.0), to, R).unwrap();
            near(g.distance, deg, 0.01);
            near(signed(g.bearing.unwrap() - want), 0.0, 1e-9);
            near(g.climb, -300.0, 0.01);
        }
    }

    #[test]
    fn turn_left_or_right_and_time_to_go() {
        let g = guide(at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), R).unwrap();
        near(g.turn(350.0).unwrap(), 10.0, 1e-9);
        near(g.turn(20.0).unwrap(), -20.0, 1e-9);
        near(g.eta(0.0, 100.0).unwrap(), g.distance / 100.0, 1e-6);
        assert_eq!(g.eta(180.0, 100.0), None, "flying away");
        assert_eq!(g.eta(0.0, 0.0), None, "standing still");
    }

    #[test]
    fn no_bearing_where_there_is_none() {
        let here = at(10.0, 20.0, 0.0);
        let g = guide(here, at(10.0, 20.0, 40.0), R).unwrap();
        assert_eq!(g.bearing, None);
        near(g.climb, 40.0, 0.01);
        assert_eq!(guide(here, here * -1.0, R).unwrap().bearing, None);
        let pole = Vec3::new(0.0, 0.0, R);
        assert_eq!(guide(pole, here, R).unwrap().bearing, None);
        assert_eq!(guide(Vec3::default(), here, R), None);
    }

    #[test]
    fn flying_the_bearing_arrives() {
        for (from, to) in [
            (at(12.0, 34.0, 900.0), at(20.0, 40.0, 100.0)),
            (at(-60.0, 179.0, 0.0), at(-55.0, -170.0, 0.0)),
            (at(85.0, 0.0, 0.0), at(80.0, 150.0, 0.0)),
        ] {
            let g = guide(from, to, R).unwrap();
            // In one go along the great circle...
            let one = step(from, R, g.bearing.unwrap(), g.distance, g.climb);
            assert!(one.distance(to) < 0.1, "{}", one.distance(to));
            // ...and in short hops, each on the bearing of its moment.
            let mut p = from;
            for left in (0..100).rev() {
                let g = guide(p, to, R).unwrap();
                let Some(b) = g.bearing else { break };
                p = step(p, R, b, g.distance / f64::from(left + 1), 0.0);
            }
            assert!(guide(p, to, R).unwrap().distance < AT_PLACE + 1.0);
        }
    }
}
