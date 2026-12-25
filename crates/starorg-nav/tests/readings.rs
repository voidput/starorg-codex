//! Readings taken in the game (StarOrg Lab's `fieldSamples.json`, 2026-12-23) against the baked
//! places: the whole way from a `/showlocation` position to "so far from Everus Harbor".
//!
//! All were taken near a low-orbit station of Hurston or Crusader. None on the ground, and none at
//! another body: those turn offsets stay unchecked (spec, step 0b).
//!
//! **The clock is good to some kilometres, not to metres.** At Hurston the readings fall behind it,
//! by 0.06 degrees at 16:12 and 0.31 to 0.34 at 17:15 to 17:20: up to 6.3 km at Everus Harbor. Why
//! is open: the Lab's fit gives 2.4841 hours a turn where the game files say 2.48, or the log's times
//! are late. The bound below holds what was seen; a pilot's correction takes it out.

use serde::Deserialize;
use starorg_nav::{Clock, Vec3, atlas};

#[derive(Deserialize)]
struct Reading {
    id: String,
    ms: i64,
    pos: Vec3,
    body: String,
    place: String,
    /// Metres to the place, as the Lab worked it out.
    distance: f64,
}

#[test]
fn a_reading_lands_where_the_pilot_was() {
    let all: Vec<Reading> = serde_json::from_str(include_str!("fixtures/readings.json")).unwrap();
    assert_eq!(all.len(), 6);
    let a = atlas();
    for r in all {
        let body = a.body(&r.body).unwrap();
        let system = &body.system;
        let host = starorg_nav::body::host_of(r.pos, system, &a.bodies).unwrap();
        assert_eq!(host.id, body.id, "{}", r.id);
        let at = Clock::default().to_local(body, r.pos, r.ms).unwrap();
        let place = a.places.iter().find(|p| p.name == r.place).unwrap();
        let d = at.distance(place.loc);
        println!("{} {} {d:.0} m, Lab {:.0} m", r.id, r.place, r.distance);
        // The Lab placed the station by the reading itself, so the difference is the clock's error.
        assert!((d - r.distance).abs() < 6_500.0, "{}: {d}", r.id);
        // The one reading taken close to its station.
        if r.id == "G1" {
            assert!((d - r.distance).abs() < 100.0, "{d}");
        }
    }
}
