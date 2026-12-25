//! Day and night at a spot: is it light, until when, and when it changes next.
//!
//! The star stands at its system's centre and bodies do not move along an orbit in the game files, so
//! only the body's turn matters ([`Clock::turn`]). The same method as StarOrg Lab's map. An error of the
//! turn that puts a place kilometres off (0.34 degrees) moves a sunset at Hurston by 8 seconds.
//!
//! Left out: hills, height above the ground, twilight and a planet standing between its moon and the
//! star. **No sunrise or sunset has been timed in the game yet**, so these are worked-out times.

use crate::{Body, Clock, Vec3, lat_lon, signed};
use serde::Serialize;

/// The star's height has to swing by this much each way (sine of about 1 degree) for a sunrise to be
/// one.
const MIN_SWING: f64 = 0.02;

/// The light at one spot at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Daylight {
    /// Height of the star over a level horizon, degrees; below 0 is night.
    pub height: f64,
    /// Local time by the star on a 24-hour face: 12 is its highest.
    pub local_hours: f64,
    pub light: bool,
    /// The next sunrise and sunset, milliseconds since 1970. `None` where the star stays up or down,
    /// and at a pole.
    pub next: Option<Next>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Next {
    pub rise_ms: i64,
    pub set_ms: i64,
}

impl Daylight {
    /// When the light changes next: sunset by day, sunrise by night.
    pub fn changes_ms(&self) -> Option<i64> {
        self.next.map(|n| n.rise_ms.min(n.set_ms))
    }
}

/// The light at `loc` (the body's own frame) at `at_ms`. `None` when nobody knows the body's turn.
pub fn daylight(body: &Body, clock: &Clock, loc: Vec3, at_ms: i64) -> Option<Daylight> {
    let star = (Vec3::default() - body.pos).rotate_z(-clock.turn(body, at_ms)?);
    let (sun, spot) = (lat_lon(star, 0.0), lat_lon(loc, body.radius));
    let up = star.unit()?.dot(loc.unit()?).clamp(-1.0, 1.0);
    // Degrees the spot is past its noon. The body turns east, so this grows.
    let past_noon = signed(spot.lon - sun.lon);
    let half_day = -(spot.lat.to_radians().tan() * sun.lat.to_radians().tan());
    let day_ms = body.spin_hours.filter(|h| *h > 0.0)? * 3_600_000.0;
    // Close to a pole the star runs along the horizon: a time there would mean nothing.
    let swing = spot.lat.to_radians().cos() * sun.lat.to_radians().cos();
    let next = (half_day.abs() < 1.0 && swing > MIN_SWING).then(|| {
        let half = half_day.acos().to_degrees();
        let when = |to: f64| at_ms + ((to - past_noon).rem_euclid(360.0) / 360.0 * day_ms) as i64;
        Next {
            rise_ms: when(-half),
            set_ms: when(half),
        }
    });
    Some(Daylight {
        height: up.asin().to_degrees(),
        local_hours: (12.0 + past_noon / 15.0).rem_euclid(24.0),
        light: up > 0.0,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas;

    const NOW: i64 = 1_798_200_000_000;

    #[test]
    fn half_of_every_body_is_lit_and_the_times_are_right() {
        let clock = Clock::default();
        let mut lit = 0;
        for p in &atlas().places {
            let b = &atlas().bodies[p.body];
            let d = daylight(b, &clock, p.loc, NOW).unwrap();
            lit += usize::from(d.light);
            assert_eq!(d.light, d.height > 0.0);
            let Some(n) = d.next else { continue };
            // By day the sunset comes first, by night the sunrise.
            assert_eq!(d.light, n.set_ms < n.rise_ms, "{p:?} {d:?}");
            for (ms, noon_side) in [(n.rise_ms, -6.0), (n.set_ms, 6.0)] {
                assert!((NOW..NOW + 100 * 3_600_000).contains(&ms));
                let then = daylight(b, &clock, p.loc, ms).unwrap();
                assert!(then.height.abs() < 0.01, "{p:?} {then:?}");
                // Light on the noon side of it, dark on the other.
                let step = (-noon_side * 10_000.0) as i64;
                assert!(daylight(b, &clock, p.loc, ms + step).unwrap().light);
                assert!(!daylight(b, &clock, p.loc, ms - step).unwrap().light);
            }
        }
        let share = lit as f64 / atlas().places.len() as f64;
        assert!((0.3..0.7).contains(&share), "{share}");
    }

    #[test]
    fn noon_is_under_the_star() {
        let (clock, b) = (Clock::default(), atlas().body("Nyx1").unwrap());
        let star = (Vec3::default() - b.pos).unit().unwrap() * b.radius;
        let under = clock.to_local(b, b.pos + star, NOW).unwrap();
        let d = daylight(b, &clock, under, NOW).unwrap();
        assert!((d.local_hours - 12.0).abs() < 1e-6 && (d.height - 90.0).abs() < 0.01);
        // A quarter of a day to sunset, from there.
        let left = d.changes_ms().unwrap() - NOW;
        assert!((left as f64 - 2.48 * 900_000.0).abs() < 1_000.0, "{left}");
        let d = daylight(b, &clock, under * -1.0, NOW).unwrap();
        assert!(!d.light && (d.local_hours.min(24.0 - d.local_hours)) < 1e-6);
    }

    #[test]
    fn a_pole_of_a_tilted_view_never_changes() {
        // The star well above the equator: the north pole stays lit, the south pole dark.
        let mut b = atlas().body("Nyx1").unwrap().clone();
        b.pos = Vec3::new(-1.0e10, 0.0, -5.0e9);
        let clock = Clock::default();
        for (z, light) in [(1.0, true), (-1.0, false)] {
            let loc = Vec3::new(1_000.0, 0.0, z * b.radius);
            let d = daylight(&b, &clock, loc, NOW).unwrap();
            assert_eq!((d.light, d.next), (light, None));
        }
    }
}
