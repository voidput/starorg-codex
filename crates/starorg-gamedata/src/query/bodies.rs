//! A planet's or moon's size, gravity and air for the Mining tab (ours): the parts of
//! `game-bodies` it shows, joined to a `game-mining-spawns` location by its star map record
//! (`StarMapObject.Stanton1`).
//!
//! Pressure is read from the files; the surface density is `game-bodies`'s modelled
//! estimate. Neither says how fast a ship can fly there.

use super::mined::SpawnPlace;
use serde::{Deserialize, Serialize};

/// The parts of `game-bodies` this reads.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameBodies {
    /// Metres above the surface a ship must be before quantum travel, on every body.
    pub quantum_minimum_altitude: Option<f64>,
    pub bodies: Vec<BodyIn>,
    /// The planet resource library with the bodies whose planet file places each resource.
    pub planet_resources: Vec<PlanetResourceIn>,
}

/// One `planetResources[]` row.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanetResourceIn {
    /// The library's name (`gold`, or a plant's).
    pub name: Option<String>,
    /// False for the harvestable plants.
    pub minable: Option<bool>,
    /// `bodies[].key` of the bodies that place it.
    pub bodies: Vec<String>,
}

/// One `bodies[]` row.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BodyIn {
    /// The planet container's file name (`stanton1`).
    pub key: String,
    /// Display name.
    pub name: Option<String>,
    pub system: Option<String>,
    pub starmap_record: Option<String>,
    pub gas_giant: bool,
    /// Metres.
    pub radius: Option<f64>,
    /// m/s^2, negative (towards the centre).
    pub gravity: Option<f64>,
    pub atmosphere: AtmosphereIn,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AtmosphereIn {
    /// Metres above the radius.
    pub height: Option<f64>,
    /// Standard atmospheres.
    pub pressure: Option<f64>,
    pub model: Option<ModelIn>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelIn {
    /// kg/m^3: an estimate.
    pub surface_density: Option<f64>,
    /// Metres above the radius where the modelled pressure falls to the quantum ceiling.
    pub quantum_pressure_altitude: Option<f64>,
}

/// What a Mining place shows of its body. Every field is `None` when the data does not say.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlaceBody {
    /// Metres: `game-bodies` `radius`, else the star map size (`locations[].bodySize`).
    pub radius: Option<f64>,
    /// m/s^2, as a positive number.
    pub gravity: Option<f64>,
    /// Surface pressure, standard atmospheres (read from the files; 0: no air).
    pub pressure: Option<f64>,
    /// Top of the air, metres above the radius.
    pub atmosphere_height: Option<f64>,
    /// Air density at the surface, kg/m^3: an estimate (`game-bodies` `atmosphere.model`).
    pub surface_density: Option<f64>,
    /// Metres to climb above the surface before quantum travel: the minimum altitude, or
    /// where the air gets thin enough when that is higher (an estimate: the air part is
    /// modelled). `None` when the data has no minimum altitude.
    pub quantum_altitude: Option<f64>,
    pub gas_giant: bool,
}

/// The body of a spawn location: the `game-bodies` row with its star map record, else the
/// location's star map size as the radius alone. `None` for a place with neither (belts,
/// Lagrange points), and with neither dataset field there.
pub fn place_body(bodies: Option<&GameBodies>, place: Option<&SpawnPlace>) -> Option<PlaceBody> {
    let place = place?;
    let joined = place.starmap_record.as_deref().and_then(|record| {
        bodies?
            .bodies
            .iter()
            .find(|b| b.starmap_record.as_deref() == Some(record))
    });
    match joined {
        Some(b) => Some(PlaceBody {
            radius: b.radius.or(place.body_size),
            gravity: b.gravity.map(f64::abs),
            pressure: b.atmosphere.pressure,
            atmosphere_height: b.atmosphere.height,
            surface_density: b.atmosphere.model.as_ref().and_then(|m| m.surface_density),
            quantum_altitude: bodies.and_then(|d| d.quantum_minimum_altitude).map(|min| {
                let air = b
                    .atmosphere
                    .model
                    .as_ref()
                    .and_then(|m| m.quantum_pressure_altitude);
                min.max(air.unwrap_or(0.0))
            }),
            gas_giant: b.gas_giant,
        }),
        None => place.body_size.map(|r| PlaceBody {
            radius: Some(r),
            ..PlaceBody::default()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bodies() -> GameBodies {
        serde_json::from_value(json!({"_schema": "game-bodies@1", "quantumMinimumAltitude": 2000.0, "bodies": [
            {"key": "stanton1", "starmapRecord": "StarMapObject.Stanton1", "radius": 1000000.0,
             "gravity": -9.81, "atmosphere": {"height": 80000.0, "pressure": 0.9, "stateSource": "template",
             "model": {"scaleHeight": 8786.4, "surfaceDensity": 0.9831, "quantumPressureAltitude": 7125.0, "curve": []}}},
            {"key": "stanton2c", "starmapRecord": "StarMapObject.Stanton2c", "radius": 313000.0,
             "gravity": -2.4, "atmosphere": {"pressure": 0.0, "stateSource": "inline"}}
        ], "summary": {"bodies": 2}}))
        .unwrap()
    }

    fn place(v: serde_json::Value) -> SpawnPlace {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_body_joins_by_its_star_map_record() {
        let hurston = place(
            json!({"key": "Stanton1", "starmapRecord": "StarMapObject.Stanton1", "bodySize": 999000.0}),
        );
        let b = place_body(Some(&bodies()), Some(&hurston)).unwrap();
        assert_eq!(
            b,
            PlaceBody {
                radius: Some(1e6),
                gravity: Some(9.81),
                pressure: Some(0.9),
                atmosphere_height: Some(80_000.0),
                surface_density: Some(0.9831),
                // The air is thin enough only at 7,125 m: above the 2,000 m minimum.
                quantum_altitude: Some(7125.0),
                gas_giant: false,
            }
        );
        // No air: pressure 0, no model.
        let yela = place(json!({"key": "Stanton2c", "starmapRecord": "StarMapObject.Stanton2c"}));
        let y = place_body(Some(&bodies()), Some(&yela)).unwrap();
        assert_eq!(
            (y.pressure, y.surface_density, y.atmosphere_height),
            (Some(0.0), None, None)
        );
        // No air: the minimum altitude alone.
        assert_eq!(y.quantum_altitude, Some(2000.0));
    }

    #[test]
    fn without_a_body_the_star_map_size_is_the_radius() {
        let p = place(
            json!({"key": "Stanton1", "starmapRecord": "StarMapObject.Stanton1", "bodySize": 999000.0}),
        );
        let only_size = PlaceBody {
            radius: Some(999_000.0),
            ..PlaceBody::default()
        };
        assert_eq!(
            place_body(None, Some(&p)),
            Some(only_size.clone()),
            "no game-bodies"
        );
        let other = place(
            json!({"key": "Pyro1", "starmapRecord": "StarMapObject.Pyro1", "bodySize": 999000.0}),
        );
        assert_eq!(
            place_body(Some(&bodies()), Some(&other)),
            Some(only_size),
            "no row joins"
        );
    }

    #[test]
    fn a_belt_has_no_body() {
        let belt = place(json!({"key": "Stanton2c_Belt"}));
        assert_eq!(place_body(Some(&bodies()), Some(&belt)), None);
        assert_eq!(
            place_body(Some(&bodies()), None),
            None,
            "location not in the data"
        );
    }
}
