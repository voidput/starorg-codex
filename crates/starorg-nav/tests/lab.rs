//! The same answers as StarOrg Lab, on samples made by the Lab's own code (`fixtures/lab.json`):
//! a place marked on its map and a place in the app must be the same spot.

use serde::Deserialize;
use starorg_nav::{Body, Clock, Vec3, lat_lon, parse::showlocation, signed};

#[derive(Deserialize)]
struct Fixture {
    bodies: Vec<Sample>,
    parse: Vec<Text>,
}

#[derive(Deserialize)]
struct Sample {
    id: String,
    system: String,
    pos: Vec3,
    radius: f64,
    spin_hours: f64,
    local: Vec3,
    lat_lon: Ll,
    at: Vec<At>,
}

#[derive(Deserialize)]
struct Ll {
    lat: f64,
    lon: f64,
    alt: f64,
}

#[derive(Deserialize)]
struct At {
    ms: i64,
    turn: f64,
    pos: Vec3,
    turn_from: f64,
}

#[derive(Deserialize)]
struct Text {
    text: String,
    pos: Option<Vec3>,
}

fn fixture() -> Fixture {
    serde_json::from_str(include_str!("fixtures/lab.json")).unwrap()
}

#[test]
fn bodies_turn_as_on_the_labs_map() {
    let f = fixture();
    assert_eq!(f.bodies.len(), 28);
    for s in f.bodies {
        let b = Body {
            name: s.id.clone(),
            id: s.id,
            system: s.system,
            pos: s.pos,
            radius: s.radius,
            spin_hours: Some(s.spin_hours),
            grid: s.radius * 1.5,
        };
        let ll = lat_lon(s.local, s.radius);
        assert!((ll.lat - s.lat_lon.lat).abs() < 1e-9, "{}", b.id);
        assert!((ll.lon - s.lat_lon.lon).abs() < 1e-9, "{}", b.id);
        assert!((ll.alt - s.lat_lon.alt).abs() < 1e-3, "{}", b.id);
        for at in s.at {
            let mut c = Clock::default();
            let turn = c.turn(&b, at.ms).unwrap();
            assert!(signed(turn - at.turn).abs() < 1e-6, "{} {turn}", b.id);
            let local = c.to_local(&b, at.pos, at.ms).unwrap();
            assert!(local.distance(s.local) < 0.1, "{} {local:?}", b.id);
            let moved = c.correct(&b, s.local, at.pos, at.ms).unwrap();
            assert!(moved.abs() < 1e-5, "{} {moved}", b.id);
            assert!(signed(at.turn_from - turn).abs() < 1e-5, "{}", b.id);
        }
    }
}

#[test]
fn the_games_line_reads_the_same() {
    for t in fixture().parse {
        assert_eq!(showlocation(&t.text), t.pos, "{}", t.text);
    }
}
