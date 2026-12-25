//! The lowest altitude a quantum drive may engage at, per planet or moon: an estimate from
//! the streamed build's game data (docs/telemetry-qt-floor.md).
//!
//! The game refuses quantum travel below a global minimum altitude
//! (`minimumAltitudeForQuantum`) and while the air is thicker than a pressure limit
//! (`maximumAtmosphericPressureForQuantum`); both values come from the build's own data. The
//! app's `game-bodies` dataset already models where each body's air falls to that limit
//! (`atmosphere.model.quantumPressureAltitude`, an estimate: the pressure law was read out of
//! the executable and never checked in flight). The floor of a body is the higher of the two.
//!
//! Nothing here is game data: [`QtFloors::from_game_bodies`] reads the dataset of the user's
//! own build at run time (cached data only), so the floors follow each patch on their own.
//!
//! A frame names its place as a hierarchy, outer to inner (system, star, planet or moon,
//! station or zone), each with an `id` (`Example1b`) and a `display_name`.
//! [`QtFloors::floor_of`] takes the innermost entry whose `id` is a body's star map record
//! (`StarMapObject.Example1b`) and, only when no id matches, the innermost entry whose display
//! name is a body's name. A gas giant's figure is not shown: the air model is not meaningful
//! for a body without a surface, so the innermost body being a gas giant (a station names the
//! gas giant it orbits) gives no floor.
//!
//! [`QtHold`] keeps the last matched body for [`HOLD_MS`] across frames that name none, so a
//! frame now and then without the location block does not blank the readout or the alert.

use serde::Serialize;
use serde_json::Value;

/// One body of [`QtFloors`].
#[derive(Debug, Clone, PartialEq)]
pub struct QtBody {
    /// The star map record without its type prefix, lower case (`example1b`).
    pub id: String,
    /// The body's name from the star map, lower case (`example moon`).
    pub name: Option<String>,
    /// The name to show (`Example Moon`).
    pub label: String,
    /// Metres above the radius where the modelled pressure falls to the quantum ceiling (0:
    /// never above it). `None`: the dataset has no model for the body.
    pub air_m: Option<f64>,
    /// `gasGiant`: no floor is given at it (nor at anything it is the innermost body of).
    pub gas_giant: bool,
}

/// The floors of one build.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QtFloors {
    /// `minimumAltitudeForQuantum`, metres; `None` when the build's data lacks it.
    pub min_m: Option<f64>,
    pub bodies: Vec<QtBody>,
}

/// The floor of the body the player is at, as the frame carries it to the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QtFloor {
    /// The body's key ([`QtBody::id`]); not sent to the UI. The alert engine starts over on a
    /// new body with it ([`crate::alerts::AlertEngine::set_qt_floor`]).
    #[serde(skip)]
    pub id: String,
    /// The body's name (the frame's own display name when it has one).
    pub body: String,
    /// Metres: the higher of `min_m` and `air_m`. An estimate.
    pub floor_m: f64,
    /// Where the modelled air gets thin enough; `None` without a model.
    pub air_m: Option<f64>,
    /// The global minimum altitude; `None` when the build's data lacks it.
    pub min_m: Option<f64>,
}

fn fold(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
        .filter(|x| x.is_finite() && *x >= 0.0)
}

impl QtFloors {
    /// The floors from a `game-bodies` document (`game-bodies@1`). `None` when it lists no
    /// body with a floor (no minimum altitude and no model anywhere).
    pub fn from_game_bodies(doc: &Value) -> Option<Self> {
        let min_m = finite(doc.get("quantumMinimumAltitude"));
        let bodies: Vec<QtBody> = doc
            .get("bodies")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|b| {
                        let record = b.get("starmapRecord").and_then(Value::as_str)?;
                        let id = record.rsplit('.').next().unwrap_or(record).trim();
                        let name = b
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let air_m = finite(b.pointer("/atmosphere/model/quantumPressureAltitude"));
                        if id.is_empty() || (min_m.is_none() && air_m.is_none()) {
                            return None;
                        }
                        Some(QtBody {
                            id: id.to_lowercase(),
                            name: name.map(fold),
                            label: name.unwrap_or(id).to_owned(),
                            air_m,
                            gas_giant: b.get("gasGiant").and_then(Value::as_bool) == Some(true),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        bodies
            .iter()
            .any(|b| !b.gas_giant)
            .then_some(Self { min_m, bodies })
    }

    /// The floor of the innermost body the frame's place names, `None` when it names none
    /// (deep space, a build without the location block, a body the data does not know) or
    /// that body is a gas giant.
    pub fn floor_of(&self, frame: &Value) -> Option<QtFloor> {
        match self.place_of(frame) {
            Place::Floor(f) => Some(f),
            Place::GasGiant | Place::Unknown => None,
        }
    }

    fn place_of(&self, frame: &Value) -> Place {
        let Some(hierarchy) = frame
            .pointer("/actor/state/location/hierarchy")
            .and_then(Value::as_array)
        else {
            return Place::Unknown;
        };
        // Ids across the whole place first, innermost first; display names only after.
        let by_id = hierarchy.iter().rev().find_map(|n| {
            let id = str_of(n, "id")?;
            let b = self.bodies.iter().find(|b| b.id.eq_ignore_ascii_case(id))?;
            Some((b, str_of(n, "display_name")))
        });
        let found = by_id.or_else(|| {
            hierarchy.iter().rev().find_map(|n| {
                let shown = str_of(n, "display_name")?;
                Some((self.body_named(shown)?, Some(shown)))
            })
        });
        let Some((body, shown)) = found else {
            return Place::Unknown;
        };
        if body.gas_giant {
            return Place::GasGiant;
        }
        Place::Floor(QtFloor {
            id: body.id.clone(),
            body: shown
                .map(|s| s.chars().take(48).collect())
                .unwrap_or_else(|| body.label.clone()),
            floor_m: self.min_m.unwrap_or(0.0).max(body.air_m.unwrap_or(0.0)),
            air_m: body.air_m,
            min_m: self.min_m,
        })
    }
}

fn str_of<'a>(n: &'a Value, k: &str) -> Option<&'a str> {
    n.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

impl QtFloors {
    /// The body whose name is `shown`: a plain case-insensitive compare first (no allocation),
    /// folding spaces and non-ASCII case only when that finds none.
    fn body_named(&self, shown: &str) -> Option<&QtBody> {
        let named = |want: &str, b: &QtBody| b.name.as_deref() == Some(want);
        self.bodies
            .iter()
            .find(|b| {
                b.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(shown))
            })
            .or_else(|| {
                let want = fold(shown);
                self.bodies.iter().find(|b| named(&want, b))
            })
    }
}

/// What a frame's place says about the floor.
enum Place {
    Floor(QtFloor),
    /// The place names a gas giant as its body: a real answer, no floor.
    GasGiant,
    /// No body named (no location block, deep space, a body the data does not know).
    Unknown,
}

/// How long [`QtHold`] keeps the last body across frames that name none.
pub const HOLD_MS: u64 = 4_000;

/// The floor of the last matched body, kept for [`HOLD_MS`] across frames that name no body.
/// Dropped at once on another vehicle, on leaving the vehicle, during quantum travel, when the
/// altitude goes away (no reference body), on a gas giant and when time runs backwards (a
/// replay seek).
#[derive(Debug, Default, Clone)]
pub struct QtHold {
    last: Option<(QtFloor, u64, String)>,
}

impl QtHold {
    pub fn clear(&mut self) {
        self.last = None;
    }

    /// The floor `frame` gets from `floors`, holding the last body over gaps.
    pub fn floor(
        &mut self,
        floors: Option<&QtFloors>,
        frame: &crate::frames::Frame,
    ) -> Option<QtFloor> {
        let Some(floors) = floors else {
            self.last = None;
            return None;
        };
        let t = frame.received_ms;
        let vehicle = frame.snapshot.ship.as_ref().and_then(|s| {
            s.name
                .as_deref()
                .or(s.class_name.as_deref())
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .or_else(|| Some("?".to_owned()))
        });
        let traveling = frame
            .snapshot
            .ship
            .as_ref()
            .and_then(|s| s.quantum.as_ref())
            .is_some_and(|q| q.state == crate::frames::QuantumState::Traveling);
        let keep = vehicle
            .as_ref()
            .filter(|_| !traveling && altitude_of(&frame.raw).is_some());
        match floors.place_of(&frame.raw) {
            Place::Floor(f) => {
                self.last = keep.map(|v| (f.clone(), t, v.clone()));
                Some(f)
            }
            Place::GasGiant => {
                self.last = None;
                None
            }
            Place::Unknown => {
                self.last = self
                    .last
                    .take()
                    .filter(|(_, at, v)| keep == Some(v) && t >= *at && t - *at <= HOLD_MS);
                self.last.as_ref().map(|(f, _, _)| f.clone())
            }
        }
    }
}

/// The altitude the floor is compared with: the frame's `altitude`, else `radar_altitude`
/// (above the ground), as the snapshot reads it; `None` with no reference body.
pub fn altitude_of(frame: &Value) -> Option<f64> {
    let ins = frame.pointer("/vehicle/state/flight/instruments")?;
    ["altitude", "radar_altitude"].iter().find_map(|k| {
        ins.get(*k)
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite() && x.abs() <= 1e30)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::Frame;
    use serde_json::json;

    /// Synthetic bodies: the numbers are made up, not the game's.
    fn doc() -> Value {
        json!({"_schema": "game-bodies@1", "quantumMinimumAltitude": 2000, "bodies": [
            {"key": "mock1", "name": "Mock Prime", "starmapRecord": "StarMapObject.Mock1",
             "atmosphere": {"model": {"quantumPressureAltitude": 6100}}},
            {"key": "mock1a", "name": "Mock  Moon", "starmapRecord": "StarMapObject.Mock1a",
             "atmosphere": {"model": {"quantumPressureAltitude": 300}}},
            {"key": "mock1b", "name": "Bare Rock", "starmapRecord": "StarMapObject.Mock1b",
             "atmosphere": {"pressure": 0}},
            {"key": "mock2", "name": "Mock Giant", "starmapRecord": "StarMapObject.Mock2", "gasGiant": true,
             "atmosphere": {"model": {"quantumPressureAltitude": 117000}}},
            {"key": "mock2a", "name": "Giant Moon", "starmapRecord": "StarMapObject.Mock2a",
             "atmosphere": {"model": {"quantumPressureAltitude": 900}}},
            {"key": "skybox", "atmosphere": {}}
        ]})
    }

    fn at(path: &[(&str, &str)]) -> Value {
        let h: Vec<Value> = path
            .iter()
            .map(|(id, name)| json!({"id": id, "display_name": name}))
            .collect();
        json!({"actor": {"state": {"location": {"hierarchy": h}}}})
    }

    #[test]
    fn reads_the_dataset() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        assert_eq!(f.min_m, Some(2000.0));
        assert_eq!(
            f.bodies.len(),
            5,
            "a row without a star map record is skipped"
        );
        assert!(f.bodies[3].gas_giant && !f.bodies[4].gas_giant);
        assert_eq!(f.bodies[1].name.as_deref(), Some("mock moon"));
        assert_eq!(f.bodies[2].air_m, None);
        assert_eq!(QtFloors::from_game_bodies(&json!({"bodies": []})), None);
        // No minimum and no model: nothing to say.
        assert_eq!(
            QtFloors::from_game_bodies(&json!({"bodies": [{"starmapRecord": "StarMapObject.X"}]})),
            None
        );
    }

    #[test]
    fn the_floor_is_the_higher_of_air_and_minimum() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        let p = f
            .floor_of(&at(&[
                ("MockSystem", "Mock System"),
                ("Mock1", "Mock Prime"),
            ]))
            .unwrap();
        assert_eq!((p.body.as_str(), p.floor_m), ("Mock Prime", 6100.0));
        // Thin air: the minimum governs.
        let m = f.floor_of(&at(&[("Mock1a", "Mock Moon")])).unwrap();
        assert_eq!(
            (m.floor_m, m.air_m, m.min_m),
            (2000.0, Some(300.0), Some(2000.0))
        );
        // No air model: the minimum alone.
        assert_eq!(f.floor_of(&at(&[("Mock1b", "")])).unwrap().floor_m, 2000.0);
        assert_eq!(
            f.floor_of(&at(&[("Mock1b", "")])).unwrap().body,
            "Bare Rock"
        );
    }

    #[test]
    fn the_innermost_body_wins_and_names_match_as_a_fallback() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        // A station under a moon under a planet: the moon.
        let p = f
            .floor_of(&at(&[
                ("MockSystem", "Mock System"),
                ("Mock1", "Mock Prime"),
                ("Mock1a", "Mock Moon"),
                ("RR_MOCK", "Mock Station"),
            ]))
            .unwrap();
        assert_eq!(p.body, "Mock Moon");
        // No id: matched by name (case and spaces folded).
        let n = f.floor_of(&at(&[("", "mock  prime")])).unwrap();
        assert_eq!(n.floor_m, 6100.0);
        // Ids are case-insensitive.
        assert!(f.floor_of(&at(&[("MOCK1A", "x")])).is_some());
    }

    #[test]
    fn a_gas_giant_has_no_floor_nor_its_stations_but_its_moons_do() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        assert_eq!(
            f.floor_of(&at(&[
                ("MockSystem", "Mock System"),
                ("Mock2", "Mock Giant")
            ])),
            None
        );
        // A station in its orbit names the gas giant as its innermost body.
        assert_eq!(
            f.floor_of(&at(&[
                ("Mock2", "Mock Giant"),
                ("RR_MOCK_LEO", "Mock Station")
            ])),
            None
        );
        // By name too.
        assert_eq!(f.floor_of(&at(&[("", "Mock Giant")])), None);
        // Its moon has its own floor.
        let m = f
            .floor_of(&at(&[("Mock2", "Mock Giant"), ("Mock2a", "Giant Moon")]))
            .unwrap();
        assert_eq!(m.floor_m, 2000.0);
        // Only gas giants: nothing to say.
        assert_eq!(
            QtFloors::from_game_bodies(&json!({"quantumMinimumAltitude": 2000,
                "bodies": [{"starmapRecord": "StarMapObject.G", "gasGiant": true}]})),
            None
        );
    }

    #[test]
    fn ids_anywhere_win_over_names() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        // The inner entry's display name is another body's name, but an outer entry's id is a
        // body: the id wins.
        let p = f
            .floor_of(&at(&[("Mock1", "Mock Prime"), ("RR_X", "Mock Moon")]))
            .unwrap();
        assert_eq!((p.id.as_str(), p.floor_m), ("mock1", 6100.0));
        // Extra spaces still match through the folding path.
        assert!(f.floor_of(&at(&[("", "  MOCK   prime ")])).is_some());
        assert_eq!(
            f.body_named("Mock Moon").map(|b| b.id.as_str()),
            Some("mock1a")
        );
        assert!(f.body_named("Mock Moo").is_none());
    }

    fn frame(t_ms: u64, ship: Option<(&str, f64)>, place: Option<&str>, state: &str) -> Frame {
        let mut raw = json!({});
        if let Some(p) = place {
            raw = at(&[("MockSystem", "Mock System"), (p, "")]);
        }
        if let Some((name, alt)) = ship {
            raw["vehicle"] = json!({"state": {"name": name,
                "flight": {"instruments": {"altitude": alt}},
                "quantum_travel": {"state": state}}});
        }
        Frame {
            seq: 0,
            received_ms: t_ms,
            snapshot: crate::frames::Snapshot::from_json(&raw),
            raw,
            qt_floor: None,
            qt_no_data: false,
            guns: Vec::new(),
        }
    }

    #[test]
    fn the_hold_bridges_frames_without_a_body_for_a_few_seconds() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        let mut h = QtHold::default();
        let idle = "QUANTUM_TRAVEL_STATE_IDLE";
        let ship = Some(("Mock Ship", 1500.0));
        assert_eq!(
            h.floor(Some(&f), &frame(0, ship, Some("Mock1"), idle))
                .unwrap()
                .floor_m,
            6100.0
        );
        // Every frame after without the location block: held up to HOLD_MS, then gone.
        assert!(h.floor(Some(&f), &frame(1_000, ship, None, idle)).is_some());
        assert!(
            h.floor(Some(&f), &frame(HOLD_MS, ship, None, idle))
                .is_some()
        );
        assert!(
            h.floor(Some(&f), &frame(HOLD_MS + 1, ship, None, idle))
                .is_none()
        );
        // Once gone it stays gone until a body is named again.
        assert!(
            h.floor(Some(&f), &frame(HOLD_MS + 2, ship, None, idle))
                .is_none()
        );
        // A body every 10th frame keeps the floor on every frame.
        let mut held = 0;
        for i in 0..100u64 {
            let place = (i % 10 == 0).then_some("Mock1");
            held += usize::from(
                h.floor(Some(&f), &frame(10_000 + i * 100, ship, place, idle))
                    .is_some(),
            );
        }
        assert_eq!(held, 100);
    }

    #[test]
    fn the_hold_drops_on_a_new_vehicle_on_foot_in_travel_without_altitude_and_on_seek() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        let idle = "QUANTUM_TRAVEL_STATE_IDLE";
        let ship = Some(("Mock Ship", 1500.0));
        let cases = [
            frame(500, Some(("Other Ship", 1500.0)), None, idle),
            frame(500, None, None, idle),
            frame(500, ship, None, "QUANTUM_TRAVEL_STATE_TRAVELING"),
            frame(500, Some(("Mock Ship", 3.4028235e38)), None, idle),
        ];
        for c in cases {
            let mut h = QtHold::default();
            assert!(
                h.floor(Some(&f), &frame(0, ship, Some("Mock1"), idle))
                    .is_some()
            );
            assert!(h.floor(Some(&f), &c).is_none());
            // And it is not back on the next frame either.
            assert!(h.floor(Some(&f), &frame(600, ship, None, idle)).is_none());
        }
        // A replay seek backwards.
        let mut h = QtHold::default();
        assert!(
            h.floor(Some(&f), &frame(5_000, ship, Some("Mock1"), idle))
                .is_some()
        );
        assert!(h.floor(Some(&f), &frame(4_000, ship, None, idle)).is_none());
        // A gas giant is a real answer: nothing held over it.
        let mut h = QtHold::default();
        assert!(
            h.floor(Some(&f), &frame(0, ship, Some("Mock1"), idle))
                .is_some()
        );
        assert!(
            h.floor(Some(&f), &frame(100, ship, Some("Mock2"), idle))
                .is_none()
        );
        assert!(h.floor(Some(&f), &frame(200, ship, None, idle)).is_none());
        // No data: nothing.
        assert!(
            h.floor(None, &frame(300, ship, Some("Mock1"), idle))
                .is_none()
        );
    }

    #[test]
    fn no_body_no_floor() {
        let f = QtFloors::from_game_bodies(&doc()).unwrap();
        assert_eq!(f.floor_of(&json!({})), None);
        assert_eq!(
            f.floor_of(&at(&[("MockSystem", "Mock System"), ("MockStar", "Mock")])),
            None
        );
        assert_eq!(f.floor_of(&at(&[])), None);
    }

    #[test]
    fn altitude_prefers_altitude_then_radar() {
        let ins = |v: Value| json!({"vehicle": {"state": {"flight": {"instruments": v}}}});
        assert_eq!(
            altitude_of(&ins(json!({"altitude": 1200.5, "radar_altitude": 80}))),
            Some(1200.5)
        );
        assert_eq!(altitude_of(&ins(json!({"radar_altitude": 80}))), Some(80.0));
        assert_eq!(
            altitude_of(&ins(
                json!({"altitude": 3.4028235e38, "radar_altitude": 3.4028235e38})
            )),
            None
        );
        assert_eq!(altitude_of(&json!({})), None);
    }
}
