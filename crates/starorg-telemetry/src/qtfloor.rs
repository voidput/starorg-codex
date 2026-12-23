//! The lowest altitude a quantum drive may engage at, per planet or moon: an estimate from
//! the streamed build's game data (docs/telemetry-qt-floor.md).
//!
//! The game refuses quantum travel below a global minimum altitude
//! (`minimumAltitudeForQuantum`, 2,000 m on LIVE 5.0) and while the air is thicker than a
//! pressure ceiling (`maximumAtmosphericPressureForQuantum`, 0.4 atm). The app's own
//! `game-bodies` dataset already models where each body's air falls to that ceiling
//! (`atmosphere.model.quantumPressureAltitude`, an estimate: the pressure law was read out of
//! the executable and never checked in flight). The floor of a body is the higher of the two.
//!
//! Nothing here is game data: [`QtFloors::from_game_bodies`] reads the dataset of the user's
//! own build at run time (cached data only), so the floors follow each patch on their own.
//!
//! A frame names its place as a hierarchy, outer to inner (system, star, planet or moon,
//! station or zone), each with an `id` (`Stanton2b`) and a `display_name` (`Daymar`).
//! [`QtFloors::floor_of`] takes the innermost entry that is a body: by `id` against the star
//! map record (`StarMapObject.Stanton2b`), else by display name against the body's name.
//! A gas giant has no floor: nobody lands there, and its modelled air puts the floor 100 km and
//! more up, a "climb" that would only be noise at its orbital stations. The innermost body
//! being a gas giant (a station names its gas giant) hides the floor.

use serde::Serialize;
use serde_json::Value;

/// One body of [`QtFloors`].
#[derive(Debug, Clone, PartialEq)]
pub struct QtBody {
    /// The star map record without its type prefix, lower case (`stanton2b`).
    pub id: String,
    /// The body's name from the star map, lower case (`daymar`).
    pub name: Option<String>,
    /// The name to show (`Daymar`).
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
        let hierarchy = frame
            .pointer("/actor/state/location/hierarchy")
            .and_then(Value::as_array)?;
        let (body, shown) = hierarchy.iter().rev().find_map(|n| self.body_at(n))?;
        if body.gas_giant {
            return None;
        }
        let floor_m = self.min_m.unwrap_or(0.0).max(body.air_m.unwrap_or(0.0));
        Some(QtFloor {
            body: shown
                .map(|s| s.chars().take(48).collect())
                .unwrap_or_else(|| body.label.clone()),
            floor_m,
            air_m: body.air_m,
            min_m: self.min_m,
        })
    }

    /// The body one hierarchy entry names, with the entry's own display name.
    fn body_at<'a>(&'a self, n: &'a Value) -> Option<(&'a QtBody, Option<&'a str>)> {
        let id = n.get("id").and_then(Value::as_str).map(str::trim);
        let shown = n
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let by_id = id
            .filter(|s| !s.is_empty())
            .and_then(|id| self.bodies.iter().find(|b| b.id.eq_ignore_ascii_case(id)));
        let body = by_id.or_else(|| {
            let want = fold(shown?);
            self.bodies
                .iter()
                .find(|b| b.name.as_deref() == Some(want.as_str()))
        })?;
        Some((body, shown))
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
