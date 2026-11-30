//! Planets and moons: size, gravity and atmosphere (Rust only; see
//! `docs/datasets/game-bodies.md`).
//!
//! The DataCore names a body and gives it a star map `size`, but its physical definition
//! sits in the body's own object container, `Data/ObjectContainers/PU/system/<system>/
//! <body>.socpak` (a zip). Two entries are read:
//!
//! ```text
//! <body>.ale               CrChF chunk file; chunk type 0x11 is the planet definition as
//!                          JSON text: radius, gravity, atmosphere height, grid radius
//! <body>/pivot.entxml      CryXmlB: the planet entity, whose atmosphere component points
//!                          (by record id) at the DataCore atmosphere state and gas mix
//! ```
//!
//! The entity class (`EntityClassDefinition.ProceduralEntity`) supplies what a body does
//! not override. A container with no planet chunk (the system, star and skybox containers)
//! is not a body and is skipped silently.
//!
//! `atmosphere.model` is not read from any data file: it applies the pressure and density
//! law read out of the game executable to the values above. See [`ASSUMPTIONS`].

use crate::collate::compare_names;
use crate::cryxml::{XmlNode, find_cryxml, nodes_by_tag, parse_cryxml};
use crate::domain::{Domain, DomainError, ParseContext, field, files_matching};
use crate::domains::socpak::{zip_directory, zip_entry_data};
use crate::domains::starmap::{Location, build_locations};
use crate::entity::component;
use crate::helpers_world::last_segment;
use crate::records::{GameRecord, RecordSet, array, at, num, str_};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub static DOMAIN: Bodies = Bodies;

pub struct Bodies;

/// What the dataset rests on that the files do not state.
pub const ASSUMPTIONS: &[&str] = &[
    "Units: radius, gridRadius and gravityDecayAltitude are metres (the executable adds the radius to world positions in metres). gravity reads as m/s^2 and weather.maxWindSpeed as m/s; neither unit is stated anywhere. atmosphere.height is the file's AtmoHeight (kilometres, per the editor label 'Atmo Height (km)' in the executable) times 1000.",
    "atmosphere.pressure, temperature and humidity are the body's atmosphere state (a room-system state: the DataCore template the planet entity names, else the entity's own values, else the entity class default). Pressure is standard atmospheres and temperature kelvin: the executable multiplies pressure by 101325 and divides by 287.058 x temperature. That the state is the value at altitude 0 is inferred from how the pressure law uses it.",
    "atmosphere.model is derived, not read from a data file. It applies the law found by disassembling StarCitizen.exe (LIVE 4.10.201.48085): pressure(h) = pressure x exp(-h / scaleHeight), scaleHeight = height / ln(pressure / 0.0001), so pressure reaches 0.0001 atm at the atmosphere height; density = pressure x 101325 / (287.058 x temperature) kg/m^3, the dry-air gas constant on every body whatever its gas mix. Three struct-member mappings behind it are inferred and nothing was checked against the running game: treat every model value as an estimate.",
    "atmosphere.model density uses the single state temperature at every altitude. The game varies temperature by place and time of day (weather.temperatureRange and the day-night parameters), so real density differs.",
    "atmosphere.model altitudes count from the body radius. The game subtracts a further per-body offset (inferred to be the ocean level, up to a few km on some bodies) that is not applied here.",
    "atmosphere.model.quantumPressureAltitude is where the modelled pressure falls to maximumAtmosphericPressureForQuantum (game-quantum). That the quantum gate compares against this same pressure is inferred; minimumAltitudeForQuantum applies as well, and governs where this is lower.",
    "name, system, type and starmapSize come from the star map record whose name is the container's file name (stanton1 -> StarMapObject.Stanton1). starmapSize is authored separately from radius and differs from it by up to 0.3 % on some Stanton bodies; radius is the one the game measures altitude from.",
    "Numbers in the planet file are 32-bit floats written with 9 digits (-9.81000042); they are published as the shortest decimal that gives the same float (-9.81).",
    "resources is the planet file's resourceDistributions, row for row; only bodies built with the newer planet format carry it (Nyx I on PTU 5.0). name and minable come from the planet resource library (Data/Libs/Planets/resources), rock is the row's entity class resolved to its record, to join to game-mining-spawns rocks[]. The unit of density, how portion and biomeMask are applied, and what ground and tag-set names select are not stated in the files. planetResources lists the whole library with the bodies that place each resource: one with no body (Sadaryx and Aphorite on PTU 5.0.202.46035) is defined but placed by no planet file read here, whatever the star map text says; whether the game places it some other way is not known.",
];

/// Altitudes (m) at which `atmosphere.model.curve` samples the law, below the atmosphere
/// height; the height itself is always the last row.
const CURVE_ALTITUDES: &[f64] = &[0.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0, 50_000.0, 100_000.0, 200_000.0];

/// Pressure (atm) the law reaches at the atmosphere height.
const TOP_PRESSURE: f64 = 1e-4;
/// Pascals per standard atmosphere, as the executable has it.
const PASCAL_PER_ATM: f64 = 101_325.0;
/// Specific gas constant of dry air, J/(kg K), as the executable has it.
const DRY_AIR_R: f64 = 287.058;

/// Every container directly in a system folder; the bodies are those with a planet
/// definition.
pub(crate) const BODY_CONTAINERS: &str = "**/ObjectContainers/PU/system/*/*.socpak";
/// The planet resource library: one small JSON file per resource (PTU 5.0 on).
pub(crate) const RESOURCE_LIBRARY: &str = "**/Libs/Planets/resources/*.resource";

/// An unset record reference in an entity document.
const NULL_GUID: &str = "00000000-0000-0000-0000-000000000000";

// ---------------------------------------------------------------------------------------
// The planet definition (chunk 0x11 of `<body>.ale`). Only the fields read are declared;
// serde skips the rest of a 30 MB document without building it.

#[derive(Debug, Default, Deserialize)]
struct PlanetFile {
    #[serde(default)]
    data: PlanetData,
}

#[derive(Debug, Default, Deserialize)]
struct PlanetData {
    #[serde(rename = "General", default)]
    general: PlanetGeneral,
    #[serde(rename = "atmoParams", default)]
    atmo: AtmoParams,
}

#[derive(Debug, Default, Deserialize)]
struct PlanetGeneral {
    #[serde(rename = "tSphere", default)]
    sphere: Sphere,
    #[serde(rename = "fRotationSpeed", default)]
    rotation_speed: Option<f64>,
    #[serde(rename = "resourceDistributions", default)]
    resources: Vec<ResourceGroup>,
}

/// One planet resource and the ground it is scattered over.
#[derive(Debug, Default, Deserialize)]
struct ResourceGroup {
    #[serde(rename = "planetResourceGUID", default)]
    resource: Option<String>,
    #[serde(default)]
    distributions: Vec<ResourceDistribution>,
}

#[derive(Debug, Default, Deserialize)]
struct ResourceDistribution {
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "eDistType", default)]
    ty: Option<String>,
    #[serde(rename = "fDensity", default)]
    density: Option<f64>,
    #[serde(rename = "biomeMask", default)]
    biome_mask: Option<u64>,
    #[serde(rename = "fSubDistributionPortion", default)]
    portion: Option<f64>,
    #[serde(rename = "assetSizeRange", default)]
    size_range: Vec<f64>,
    #[serde(rename = "entityClass", default)]
    entity_class: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Sphere {
    #[serde(rename = "fPlanetTerrainRadius", default)]
    radius: Option<f64>,
    #[serde(rename = "bGasGiant", default)]
    gas_giant: Option<bool>,
    #[serde(rename = "physProperties", default)]
    phys: PhysProperties,
}

#[derive(Debug, Default, Deserialize)]
struct PhysProperties {
    #[serde(rename = "fGravity", default)]
    gravity: Option<f64>,
    #[serde(rename = "fGravityDecayAltitude", default)]
    gravity_decay_altitude: Option<f64>,
    #[serde(rename = "fInteriorGridRadius", default)]
    interior_grid_radius: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct AtmoParams {
    #[serde(rename = "General", default)]
    general: AtmoGeneral,
}

#[derive(Debug, Default, Deserialize)]
struct AtmoGeneral {
    #[serde(rename = "AtmoHeight", default)]
    height_km: Option<f64>,
}

fn u16_le(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at + 2)?;
    Some(usize::from(u16::from_le_bytes([s[0], s[1]])))
}

fn u32_le(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

/// The bytes of the first chunk of type `ty` in a `CrChF` chunk file: magic, u32 version,
/// u32 chunk count, u32 table offset; 16-byte table rows of u16 type, u16 version, u32 id,
/// u32 size, u32 offset. `None` when the file is not a chunk file or has no such chunk.
pub fn chunk(file: &[u8], ty: u16) -> Option<&[u8]> {
    if file.get(..5)? != b"CrChF" {
        return None;
    }
    let count = u32_le(file, 8)?;
    let table = u32_le(file, 12)?;
    (0..count).find_map(|i| {
        let row = table.checked_add(i.checked_mul(16)?)?;
        if u16_le(file, row)? != usize::from(ty) {
            return None;
        }
        let size = u32_le(file, row + 8)?;
        let offset = u32_le(file, row + 12)?;
        file.get(offset..offset.checked_add(size)?)
    })
}

/// The planet definition chunk of a `.ale` file.
const PLANET_CHUNK: u16 = 0x11;

fn planet_file(ale: &[u8]) -> Result<Option<PlanetFile>, String> {
    let Some(text) = chunk(ale, PLANET_CHUNK) else {
        return Ok(None);
    };
    let end = text.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    serde_json::from_slice(&text[..end]).map(Some).map_err(|e| format!("planet definition: {e}"))
}

/// The shortest decimal that gives the same 32-bit float (`-9.81000042` -> `-9.81`).
fn f32_clean(x: f64) -> f64 {
    #[allow(clippy::cast_possible_truncation)]
    let narrow = x as f32;
    if !narrow.is_finite() {
        return x;
    }
    narrow.to_string().parse().unwrap_or(x)
}

fn round_to(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (x * scale).round() / scale
}

// ---------------------------------------------------------------------------------------
// Output

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GasPart {
    /// The gas record's short name, as `game-atmosphere` `gases[]` names it.
    pub gas: String,
    pub parts: f64,
    /// `parts` / the sum of the mix's parts, 6 places.
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurvePoint {
    /// Metres above the body radius.
    pub altitude: f64,
    /// Standard atmospheres.
    pub pressure: f64,
    /// kg/m^3 at the state temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f64>,
}

/// The pressure and density law applied to a body. Derived: see [`ASSUMPTIONS`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphereModel {
    /// Metres over which pressure falls by a factor e.
    pub scale_height: f64,
    /// kg/m^3 at altitude 0 and the state temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface_density: Option<f64>,
    /// Metres above the radius where pressure falls to the quantum pressure ceiling; 0
    /// when the body never exceeds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantum_pressure_altitude: Option<f64>,
    pub curve: Vec<CurvePoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Atmosphere {
    /// Top of the atmosphere, metres above the radius.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// Standard atmospheres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f64>,
    /// Kelvin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// 0..1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub humidity: Option<f64>,
    /// "template" (a DataCore state record), "inline" (the planet entity's own values) or
    /// "classDefault" (the entity class).
    pub state_source: &'static str,
    /// The state record, when `state_source` is "template".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_record: Option<String>,
    /// The gas mix record; the entity class default when the body names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub composition_record: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub composition: Vec<GasPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<AtmosphereModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_wind_speed: Option<f64>,
    /// `PlanetRoomParams.TemperatureRange`: how far temperature swings, kelvin (inference
    /// from the name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_range: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub humidity_range: Option<f64>,
}

impl Weather {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    /// The container's file name, lower-cased (`stanton1`).
    pub key: String,
    /// Archive path of the container.
    pub container: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starmap_record: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The star map type (`Planet`, `Moon`).
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// `bGasGiant`, only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gas_giant: bool,
    /// `fPlanetTerrainRadius`, metres: what the game measures altitude from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// The star map record's `size`, for comparison with `radius`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starmap_size: Option<f64>,
    /// `fGravity`, as the file gives it (negative: towards the centre).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity: Option<f64>,
    /// `fGravityDecayAltitude`, metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity_decay_altitude: Option<f64>,
    /// `fInteriorGridRadius`, metres: the body's rotating zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_radius: Option<f64>,
    /// `fRotationSpeed`: hours per turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_hours: Option<f64>,
    pub atmosphere: Atmosphere,
    #[serde(skip_serializing_if = "Weather::is_empty")]
    pub weather: Weather,
    /// `resourceDistributions` of the planet file: what is scattered over the surface.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<Resource>,
}

/// One row of a planet file's `resourceDistributions`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    /// The planet resource's `name` in the resource library (`gold`, `pouchweed`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The library's `bMinable`: false for the harvestable plants.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minable: Option<bool>,
    /// `planetResourceGUID`: rows that share it are one resource on different ground.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    /// The entity class scattered, when the row names one (`MineableRock_SurfaceRare_Gold_v5`:
    /// the `rock` of game-mining-spawns `rocks[]`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rock: Option<String>,
    /// The row's `name`: the ground it is tied to (`granite_01`) or a tag set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// `eDistType` without its `e`: `Geology`, `Substate` or `TagSet`.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// `fDensity`, as the file gives it. The unit is not stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f64>,
    /// `fSubDistributionPortion`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portion: Option<f64>,
    /// `assetSizeRange`: smallest and largest.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub size_range: Vec<f64>,
    /// `biomeMask`, when not 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub biome_mask: Option<u64>,
    /// Full record name behind `rock`, for game-mining-spawns; not written.
    #[serde(skip)]
    pub rock_record: Option<String>,
}

/// The resource rows of one body's planet file, for game-mining-spawns.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanetResources {
    /// The container's file name, lower-cased (`nyx1`).
    pub key: String,
    /// Archive path of the container, `/` separated.
    pub container: String,
    pub resources: Vec<Resource>,
}

/// The planet resource library of the archive, by lower-case guid. An unreadable file is
/// reported through `warn`.
fn read_library(files: &dyn crate::domain::FileSource, mut warn: impl FnMut(String)) -> Library {
    let mut library = Library::new();
    for name in files_matching(files, &[RESOURCE_LIBRARY]) {
        let read = files.read(name).and_then(|bytes| {
            serde_json::from_slice::<LibraryResource>(bytes.strip_suffix(&[0]).unwrap_or(&bytes)).map_err(|e| e.to_string())
        });
        match read {
            Ok(r) if !r.guid.is_empty() => {
                library.insert(r.guid.to_lowercase(), r);
            }
            Ok(_) => {}
            Err(e) => warn(format!("game-bodies: {name}: {e}")),
        }
    }
    library
}

/// Every body whose planet file has resource rows, in key order. Reads the same containers
/// as the domain and stays silent about the ones it cannot read: game-bodies reports them.
pub fn planet_resources(ctx: &ParseContext<'_>) -> Vec<PlanetResources> {
    let library = read_library(ctx.files, |_| {});
    let mut out: Vec<PlanetResources> = Vec::new();
    for name in files_matching(ctx.files, &[BODY_CONTAINERS]) {
        let path = name.replace('\\', "/");
        let file = last_segment(&path).to_lowercase();
        let Some(key) = file.strip_suffix(".socpak") else {
            continue;
        };
        let rows = || -> Result<Vec<Resource>, String> {
            let socpak = ctx.files.read(name)?;
            let directory = zip_directory(&socpak)?;
            let ale = format!("{key}.ale");
            let Some((_, entry)) = directory.iter().find(|(n, _)| n.eq_ignore_ascii_case(&ale)) else {
                return Ok(Vec::new());
            };
            Ok(planet_file(&zip_entry_data(&socpak, entry)?)?
                .map(|p| resources_of(&p.data.general.resources, ctx.records, &library))
                .unwrap_or_default())
        };
        match rows() {
            Ok(resources) if !resources.is_empty() => out.push(PlanetResources { key: key.to_string(), container: path, resources }),
            _ => {}
        }
    }
    out.sort_by(|a, b| compare_names(&a.key, &b.key));
    out
}

/// One file of the planet resource library (`Data/Libs/Planets/resources/<name>.resource`,
/// JSON text): what a planet file's `planetResourceGUID` names.
#[derive(Debug, Clone, Default, Deserialize)]
struct LibraryResource {
    #[serde(default)]
    guid: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "bMinable", default)]
    minable: Option<bool>,
}

/// The library by lower-case guid.
type Library = HashMap<String, LibraryResource>;

/// The planet file's resource rows, in file order. A row's entity class is a DataCore
/// record id; one that is unset or unknown leaves `rock` out.
fn resources_of(groups: &[ResourceGroup], records: &RecordSet, library: &Library) -> Vec<Resource> {
    let set = |id: &Option<String>| id.as_deref().filter(|g| *g != NULL_GUID && !g.is_empty()).map(str::to_string);
    groups
        .iter()
        .flat_map(|g| g.distributions.iter().map(move |d| (g, d)))
        .map(|(g, d)| (g, d, g.resource.as_ref().and_then(|id| library.get(&id.to_lowercase()))))
        .map(|(g, d, known)| Resource {
            name: known.and_then(|k| k.name.clone()),
            minable: known.and_then(|k| k.minable),
            resource: set(&g.resource),
            rock: set(&d.entity_class)
                .and_then(|id| records.by_id(&id))
                .map(|r| r.name.find('.').map_or(&r.name[..], |at| &r.name[at + 1..]).to_string()),
            rock_record: set(&d.entity_class).and_then(|id| records.by_id(&id)).map(|r| r.name.clone()),
            ground: d.name.clone().filter(|n| !n.is_empty()),
            ty: d.ty.as_deref().map(|t| t.strip_prefix('e').unwrap_or(t).to_string()),
            density: d.density.map(f32_clean),
            portion: d.portion.map(f32_clean),
            size_range: d.size_range.iter().map(|x| f32_clean(*x)).collect(),
            biome_mask: d.biome_mask.filter(|m| *m != 0),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Joins

/// What the entity class gives a body that overrides nothing.
#[derive(Debug, Default)]
struct ClassDefaults {
    pressure: Option<f64>,
    temperature: Option<f64>,
    humidity: Option<f64>,
    composition: Option<String>,
    max_wind_speed: Option<f64>,
    temperature_range: Option<f64>,
    humidity_range: Option<f64>,
}

fn class_defaults(records: &RecordSet) -> ClassDefaults {
    let Some(class) = records.by_name("EntityClassDefinition.ProceduralEntity") else {
        return ClassDefaults::default();
    };
    let container = component(class, "SEntityComponentAtmosphereContainerParams");
    let state = container.and_then(|c| c.get("state"));
    let planet = component(class, "ProceduralEntityParams");
    let get = |v: Option<&Value>, k: &str| num(v.and_then(|v| at(v, k)));
    let weather = planet.and_then(|p| p.get("Weather"));
    let room = planet.and_then(|p| p.get("Room"));
    ClassDefaults {
        pressure: get(state, "pressure"),
        temperature: get(state, "temperature"),
        humidity: get(state, "humidity"),
        composition: records
            .follow(container.and_then(|c| at(c.get("atmosphericComposition")?, "compositionRecord")))
            .map(|r| r.name.clone()),
        max_wind_speed: get(weather, "maximumWindSpeed"),
        temperature_range: get(room, "TemperatureRange"),
        humidity_range: get(room, "HumidityRange"),
    }
}

/// A gas mix record's parts, in record order.
fn composition(records: &RecordSet, record: &GameRecord) -> Vec<GasPart> {
    let rows: Vec<(String, f64)> = array(at(&record.value, "composition.gases"))
        .iter()
        .filter_map(|g| {
            let parts = num(g.get("parts"))?;
            let reference = g.get("gasParams");
            let gas = records.follow(reference).map(|r| r.short_name.clone()).or_else(|| {
                let file = last_segment(str_(reference)?);
                Some(file.strip_suffix(".json").unwrap_or(file).to_string())
            })?;
            Some((gas, parts))
        })
        .collect();
    let total: f64 = rows.iter().map(|r| r.1).sum();
    rows.into_iter()
        .map(|(gas, parts)| GasPart {
            gas,
            parts,
            share: if total > 0.0 { round_to(parts / total, 6) } else { 0.0 },
        })
        .collect()
}

fn attr_num(node: Option<&XmlNode>, key: &str) -> Option<f64> {
    node?.attr(key)?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A record id attribute that names a record.
fn attr_id<'a>(node: Option<&'a XmlNode>, key: &str) -> Option<&'a str> {
    node?.attr(key).filter(|v| !v.is_empty() && *v != NULL_GUID)
}

fn child<'a>(node: Option<&'a XmlNode>, tag: &str) -> Option<&'a XmlNode> {
    node?.children.iter().find(|c| c.tag == tag)
}

/// The law of [`ASSUMPTIONS`] for one body; `None` without a pressure above the top
/// pressure and a height.
pub fn atmosphere_model(
    height: Option<f64>,
    pressure: Option<f64>,
    temperature: Option<f64>,
    quantum_pressure: Option<f64>,
) -> Option<AtmosphereModel> {
    let (height, pressure) = (height.filter(|h| *h > 0.0)?, pressure.filter(|p| *p > TOP_PRESSURE)?);
    let scale_height = height / (pressure / TOP_PRESSURE).ln();
    let density = |p: f64| {
        temperature
            .filter(|t| *t > 0.0)
            .map(|t| round_to(p * PASCAL_PER_ATM / (DRY_AIR_R * t), 4))
    };
    let point = |altitude: f64| {
        let p = pressure * (-altitude / scale_height).exp();
        CurvePoint { altitude, pressure: round_to(p, 6), density: density(p) }
    };
    let mut curve: Vec<CurvePoint> =
        CURVE_ALTITUDES.iter().filter(|a| **a < height).map(|a| point(*a)).collect();
    curve.push(point(height));
    Some(AtmosphereModel {
        scale_height: round_to(scale_height, 1),
        surface_density: density(pressure),
        quantum_pressure_altitude: quantum_pressure.filter(|q| *q > 0.0).map(|q| {
            if pressure > q { round_to(scale_height * (pressure / q).ln(), 0) } else { 0.0 }
        }),
        curve,
    })
}

/// One body from its container's two entries. `Ok(None)` when the container holds no
/// planet definition.
#[allow(clippy::too_many_arguments)]
fn body_of(
    key: &str,
    container: &str,
    socpak: &[u8],
    records: &RecordSet,
    defaults: &ClassDefaults,
    place: Option<&Location>,
    quantum_pressure: Option<f64>,
    library: &Library,
) -> Result<Option<Body>, String> {
    let directory = zip_directory(socpak)?;
    let entry = |name: &str| directory.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, e)| e);
    let Some(ale) = entry(&format!("{key}.ale")) else {
        return Ok(None);
    };
    let Some(planet) = planet_file(&zip_entry_data(socpak, ale)?)? else {
        return Ok(None);
    };
    let pivot = match entry(&format!("{key}/pivot.entxml")) {
        Some(e) => {
            let bytes = zip_entry_data(socpak, e)?;
            let start = find_cryxml(&bytes).ok_or("pivot.entxml is not CryXmlB")?;
            Some(parse_cryxml(&bytes, start).map_err(|e| format!("pivot.entxml: {e}"))?)
        }
        None => None,
    };
    let first = |tag: &str| pivot.as_ref().and_then(|p| nodes_by_tag(p, tag).into_iter().next());
    let air = first("EntityComponentAtmosphereContainer");
    let state = child(air, "state");
    let planet_entity = first("ProceduralEntity");
    let weather = child(planet_entity, "Weather");
    let room = child(planet_entity, "Room");

    let template = attr_id(state, "stateTemplate").and_then(|id| records.by_id(id));
    let (state_source, pressure, temperature, humidity) = if let Some(t) = template {
        let get = |k: &str| num(at(&t.value, &format!("state.{k}")));
        ("template", get("pressure"), get("temperature"), get("humidity"))
    } else if attr_num(state, "pressure").is_some() {
        let get = |k: &str| attr_num(state, k).map(f32_clean);
        ("inline", get("pressure"), get("temperature"), get("humidity"))
    } else {
        ("classDefault", defaults.pressure, defaults.temperature, defaults.humidity)
    };
    let mix = attr_id(child(air, "atmosphericComposition"), "compositionRecord")
        .and_then(|id| records.by_id(id))
        .or_else(|| defaults.composition.as_deref().and_then(|n| records.by_name(n)));

    let sphere = &planet.data.general.sphere;
    let clean = |x: Option<f64>| x.map(f32_clean);
    let height = clean(planet.data.atmo.general.height_km).map(|km| km * 1000.0);
    Ok(Some(Body {
        key: key.to_string(),
        container: container.replace('\\', "/"),
        name: place.map(|p| p.name.clone()),
        starmap_record: place.map(|p| p.record_name.clone()),
        system: place.and_then(|p| p.system.clone()),
        ty: place.and_then(|p| p.ty.clone()),
        gas_giant: sphere.gas_giant.unwrap_or(false),
        radius: clean(sphere.radius),
        starmap_size: place.and_then(|p| p.size),
        gravity: clean(sphere.phys.gravity),
        gravity_decay_altitude: clean(sphere.phys.gravity_decay_altitude),
        grid_radius: clean(sphere.phys.interior_grid_radius),
        rotation_hours: clean(planet.data.general.rotation_speed),
        atmosphere: Atmosphere {
            height,
            pressure,
            temperature,
            humidity,
            state_source,
            state_record: template.map(|t| t.name.clone()),
            composition_record: mix.map(|m| m.name.clone()),
            composition: mix.map(|m| composition(records, m)).unwrap_or_default(),
            model: atmosphere_model(height, pressure, temperature, quantum_pressure),
        },
        weather: Weather {
            max_wind_speed: attr_num(weather, "maximumWindSpeed").map(f32_clean).or(defaults.max_wind_speed),
            temperature_range: attr_num(room, "TemperatureRange").map(f32_clean).or(defaults.temperature_range),
            humidity_range: attr_num(room, "HumidityRange").map(f32_clean).or(defaults.humidity_range),
        },
        resources: resources_of(&planet.data.general.resources, records, library),
    }))
}

impl Domain for Bodies {
    fn name(&self) -> &'static str {
        "game-bodies"
    }
    fn description(&self) -> &'static str {
        "Planets and moons: radius, gravity, atmosphere state and gas mix, with a derived pressure and density curve."
    }

    fn filters(&self) -> &'static [&'static str] {
        &[
            "**/roomsystem/gasparams/**",
            "**/roomsystem/gascompositiontemplates/**",
            "**/roomsystem/atmospherestatetemplates/**",
            "**/entities/environment/**",
            "**/starmap/**",
            "**/globalquantumdriveparams/**",
            // Only to name the rocks a planet file scatters (`resources[].rock`).
            "**/entities/mineable/**",
        ]
    }

    fn files(&self) -> &'static [&'static str] {
        &[BODY_CONTAINERS, RESOURCE_LIBRARY]
    }

    fn needs_localization(&self) -> bool {
        true
    }

    /// Of the environment entity classes only the planet class is read.
    fn prune(&self, record: &mut GameRecord) {
        if record.ty == "EntityClassDefinition" && record.name != "EntityClassDefinition.ProceduralEntity" {
            record.value = json!({});
        }
    }

    fn parse(&self, ctx: &ParseContext<'_>) -> Result<Map<String, Value>, DomainError> {
        let defaults = class_defaults(ctx.records);
        let quantum = ctx.records.iter().find(|r| r.ty == "QuantumDriveGlobalParams");
        let quantum_pressure = quantum.and_then(|r| num(r.value.get("maximumAtmosphericPressureForQuantum")));
        // Metres above a surface before a drive engages: the other half of the gate.
        let quantum_altitude = quantum.and_then(|r| num(r.value.get("minimumAltitudeForQuantum")));
        let located = build_locations(
            ctx.records,
            ctx.localization,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
        );
        let starmap: HashMap<String, &Location> = located
            .iter()
            .map(|l| {
                let short = l.record_name.find('.').map_or(&l.record_name[..], |d| &l.record_name[d + 1..]);
                (short.to_lowercase(), l)
            })
            .collect();

        let library = read_library(ctx.files, |w| ctx.warn(w));

        let mut bodies: Vec<Body> = Vec::new();
        for name in files_matching(ctx.files, self.files()) {
            let file = last_segment(&name.replace('\\', "/")).to_lowercase();
            let Some(key) = file.strip_suffix(".socpak") else {
                continue;
            };
            let socpak = match ctx.files.read(name) {
                Ok(bytes) => bytes,
                Err(e) => {
                    ctx.warn(format!("game-bodies: {name}: {e}"));
                    continue;
                }
            };
            match body_of(key, name, &socpak, ctx.records, &defaults, starmap.get(key).copied(), quantum_pressure, &library) {
                Ok(Some(body)) => bodies.push(body),
                Ok(None) => {}
                Err(e) => ctx.warn(format!("game-bodies: {name}: {e}")),
            }
        }
        bodies.sort_by(|a, b| compare_names(&a.key, &b.key));

        let summary = json!({
            "bodies": bodies.len(),
            "named": bodies.iter().filter(|b| b.name.is_some()).count(),
            "withRadius": bodies.iter().filter(|b| b.radius.is_some()).count(),
            "withModel": bodies.iter().filter(|b| b.atmosphere.model.is_some()).count(),
            "stateFromTemplate": bodies.iter().filter(|b| b.atmosphere.state_source == "template").count(),
            "withResources": bodies.iter().filter(|b| !b.resources.is_empty()).count(),
        });
        let mut body = Map::new();
        body.insert("_assumptions".into(), json!(ASSUMPTIONS));
        if let Some(q) = quantum_pressure {
            body.insert("quantumPressureCeiling".into(), json!(q));
        }
        if let Some(a) = quantum_altitude {
            body.insert("quantumMinimumAltitude".into(), json!(a));
        }
        if !library.is_empty() {
            // Every library resource and the bodies whose planet file places it; one with
            // no body is defined but placed nowhere in this build's planet files.
            let mut rows: Vec<&LibraryResource> = library.values().collect();
            rows.sort_by(|a, b| compare_names(a.name.as_deref().unwrap_or(""), b.name.as_deref().unwrap_or("")).then(a.guid.cmp(&b.guid)));
            let rows: Vec<Value> = rows
                .into_iter()
                .map(|r| {
                    let on: Vec<&str> = bodies
                        .iter()
                        .filter(|b| b.resources.iter().any(|x| x.resource.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(&r.guid))))
                        .map(|b| b.key.as_str())
                        .collect();
                    json!({"name": r.name, "minable": r.minable, "resource": r.guid, "bodies": on})
                })
                .collect();
            body.insert("planetResources".into(), Value::Array(rows));
        }
        field(&mut body, "bodies", &bodies)?;
        body.insert("summary".into(), summary);
        Ok(body)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cryxml::tests::{cryxml, node};
    use crate::domains::socpak::tests::zip;
    use crate::domains::starmap::tests::{file_ref, rec};
    use crate::fixtures::MemFiles;
    use crate::localization::Localization;

    /// A `CrChF` file with a 4-byte chunk of type 2 and the planet chunk after it.
    fn ale(json: &str) -> Vec<u8> {
        let mut text = json.as_bytes().to_vec();
        text.push(0);
        let mut out = b"CrChF\0\0\0".to_vec();
        out[4..8].copy_from_slice(&0x746u32.to_le_bytes());
        out.extend(2u32.to_le_bytes());
        out.extend(16u32.to_le_bytes());
        let row = |ty: u16, size: u32, offset: u32| {
            let mut r = Vec::new();
            r.extend(ty.to_le_bytes());
            r.extend(0x15u16.to_le_bytes());
            r.extend(0u32.to_le_bytes());
            r.extend(size.to_le_bytes());
            r.extend(offset.to_le_bytes());
            r
        };
        out.extend(row(2, 4, 48));
        out.extend(row(PLANET_CHUNK, text.len() as u32, 52));
        out.extend([0u8; 4]);
        out.extend(text);
        out
    }

    const HURSTON: &str = r#"{"version": 21, "data": {"splatMap": [1, 2, 3],
        "General": {"fRotationSpeed": 2.48000002, "uniqueEcoSystemsGUIDs": [],
            "tSphere": {"fPlanetTerrainRadius": 1000000.0, "bGasGiant": false,
                "physProperties": {"fGravity": -9.81000042, "fGravityDecayAltitude": 10000.0,
                                   "fInteriorGridRadius": 2000000.0}}},
        "atmoParams": {"General": {"AtmoHeight": 80.0}, "Rayleigh": {"HeightScale": 10.0}}}}"#;

    pub(crate) fn pivot(state: XmlNode, composition: Option<&str>, weather: &[(&str, &str)]) -> Vec<u8> {
        let mut air = vec![state];
        if let Some(id) = composition {
            air.push(node("atmosphericComposition", &[("compositionRecord", id)], vec![]));
        }
        cryxml(&node(
            "Entity",
            &[("Name", "x")],
            vec![node(
                "PropertiesDataCore",
                &[],
                vec![
                    node("EntityComponentAtmosphereContainer", &[], air),
                    node(
                        "ProceduralEntity",
                        &[],
                        vec![
                            node("Weather", weather, vec![]),
                            node("Room", &[("TemperatureRange", "40"), ("HumidityRange", "0.58999997")], vec![]),
                        ],
                    ),
                ],
            )],
        ))
    }

    pub(crate) fn socpak(key: &str, planet: &str, pivot: &[u8]) -> Vec<u8> {
        zip(&[
            (&format!("{key}.ale"), None, &ale(planet), true),
            (&format!("{key}/pivot.entxml"), None, pivot, true),
            (&format!("{key}.xml"), None, b"<ObjectContainer/>", false),
        ])
    }

    fn records() -> Vec<GameRecord> {
        vec![
            rec(
                "StarMapObject",
                "starmap/pu/system/stanton/stanton1",
                json!({"name": "Hurston", "size": 1000000}),
                Some("Stanton1"),
            ),
            rec(
                "AtmosphereStateTemplate",
                "roomsystem/atmospherestatetemplates/system/stanton/stanton1",
                json!({"state": {"pressure": 0.9, "temperature": 323.15, "humidity": 0.6}}),
                Some("Stanton1"),
            ),
            rec(
                "AtmosphericCompositionTemplate",
                "roomsystem/gascompositiontemplates/earth",
                json!({"composition": {"gases": [
                    {"gasParams": file_ref("roomsystem/gasparams/gasparams.nitrogen"), "parts": 3.0},
                    {"gasParams": file_ref("roomsystem/gasparams/gasparams.oxygen"), "parts": 1.0}]}}),
                Some("Earth"),
            ),
            rec("GasParams", "roomsystem/gasparams/gasparams.nitrogen", json!({}), Some("Nitrogen")),
            rec("QuantumDriveGlobalParams", "globalquantumdriveparams/q", json!({"maximumAtmosphericPressureForQuantum": 0.4, "minimumAltitudeForQuantum": 2000}), None),
            rec(
                "EntityClassDefinition",
                "entities/environment/proceduralentity",
                json!({"Components": [
                    {"_Type_": "SEntityComponentAtmosphereContainerParams",
                     "state": {"pressure": 1.0, "temperature": 288.15, "humidity": 0.5},
                     "atmosphericComposition": {"compositionRecord": file_ref("roomsystem/gascompositiontemplates/earth")}},
                    {"_Type_": "ProceduralEntityParams",
                     "Weather": {"maximumWindSpeed": 5.0},
                     "Room": {"TemperatureRange": 50.0, "HumidityRange": 0.5}}]}),
                Some("ProceduralEntity"),
            ),
        ]
    }

    fn parse(files: &MemFiles) -> Map<String, Value> {
        let set = RecordSet::new(records());
        let loc = Localization::default();
        let ctx = ParseContext::new(&set, &loc, files);
        let out = DOMAIN.parse(&ctx).unwrap();
        assert_eq!(ctx.take_warnings(), Vec::<String>::new());
        out
    }

    #[test]
    fn reads_a_chunk_by_type() {
        let file = ale("{}");
        assert_eq!(chunk(&file, PLANET_CHUNK), Some(&b"{}\0"[..]));
        assert_eq!(chunk(&file, 2).map(<[u8]>::len), Some(4));
        assert_eq!(chunk(&file, 9), None);
        assert_eq!(chunk(b"PK\x03\x04 not a chunk file", PLANET_CHUNK), None);
        assert_eq!(chunk(&file[..20], PLANET_CHUNK), None, "a truncated table is no chunk");
    }

    #[test]
    fn floats_lose_their_noise() {
        assert_eq!(f32_clean(-9.810_000_42), -9.81);
        assert_eq!(f32_clean(2.599_999_9), 2.6);
        assert_eq!(f32_clean(7_450_010.0), 7_450_010.0);
    }

    /// Hurston: the state comes from the template its entity names, the mix from the class
    /// default, wind from the entity; the model follows the law.
    #[test]
    fn a_body_joins_its_planet_file_entity_and_records() {
        let mut files = MemFiles::default();
        files.insert(
            r"Data\ObjectContainers\PU\system\stanton\stanton1.socpak",
            socpak(
                "stanton1",
                HURSTON,
                &pivot(node("state", &[("stateTemplate", "id-Stanton1")], vec![]), None, &[("maximumWindSpeed", "30")]),
            ),
        );
        // Not a body: no planet definition.
        files.insert(
            r"Data\ObjectContainers\PU\system\stanton\stantonsystem.socpak",
            zip(&[("stantonsystem.xml", None, b"<ObjectContainer/>", false)]),
        );
        // Not directly in a system folder.
        files.insert(
            r"Data\ObjectContainers\PU\loc\flagship\stanton\lorville\stanton1.socpak",
            socpak("stanton1", HURSTON, &pivot(node("state", &[], vec![]), None, &[])),
        );
        let out = parse(&files);
        assert_eq!(out["summary"], json!({"bodies": 1, "named": 1, "withRadius": 1, "withModel": 1, "stateFromTemplate": 1, "withResources": 0}));
        assert_eq!(out["quantumPressureCeiling"], 0.4);
        assert_eq!(out["quantumMinimumAltitude"], 2000.0);
        let b = &out["bodies"][0];
        assert_eq!(
            (&b["key"], &b["name"], &b["starmapRecord"], &b["container"]),
            (
                &json!("stanton1"),
                &json!("Hurston"),
                &json!("StarMapObject.Stanton1"),
                &json!("Data/ObjectContainers/PU/system/stanton/stanton1.socpak")
            )
        );
        let n = |k: &str| b[k].as_f64().unwrap();
        assert_eq!(
            (n("radius"), n("starmapSize"), n("gravity"), n("gravityDecayAltitude"), n("gridRadius"), n("rotationHours")),
            (1e6, 1e6, -9.81, 10_000.0, 2e6, 2.48)
        );
        assert!(b.get("gasGiant").is_none());
        assert!(b.get("resources").is_none(), "no resource rows in this planet file");
        let a = &b["atmosphere"];
        assert_eq!(
            (&a["height"], &a["pressure"], &a["temperature"], &a["humidity"], &a["stateSource"], &a["stateRecord"]),
            (&json!(80_000.0), &json!(0.9), &json!(323.15), &json!(0.6), &json!("template"), &json!("AtmosphereStateTemplate.Stanton1"))
        );
        assert_eq!(a["compositionRecord"], "AtmosphericCompositionTemplate.Earth");
        // Nitrogen resolves to its record; oxygen has none, so its file name stands in.
        assert_eq!(
            a["composition"],
            json!([{"gas": "Nitrogen", "parts": 3.0, "share": 0.75}, {"gas": "gasparams.oxygen", "parts": 1.0, "share": 0.25}])
        );
        assert_eq!(b["weather"], json!({"maxWindSpeed": 30.0, "temperatureRange": 40.0, "humidityRange": 0.59}));

        // H = 80000 / ln(0.9 / 1e-4) = 8786.4 m; rho0 = 0.9 x 101325 / (287.058 x 323.15).
        let m = &a["model"];
        assert_eq!((&m["scaleHeight"], &m["surfaceDensity"]), (&json!(8786.4), &json!(0.9831)));
        // 8786.4 x ln(0.9 / 0.4) = 7125 m.
        assert_eq!(m["quantumPressureAltitude"], 7125.0);
        let curve = m["curve"].as_array().unwrap();
        assert_eq!(curve[0], json!({"altitude": 0.0, "pressure": 0.9, "density": 0.9831}));
        let top = curve.last().unwrap();
        assert_eq!((&top["altitude"], &top["pressure"]), (&json!(80_000.0), &json!(0.0001)));
        assert_eq!(curve.len(), 9, "the altitudes below 80 km, then the top");
    }

    /// An entity with its own state values uses them; one with neither a template nor
    /// values falls back to the class.
    #[test]
    fn state_falls_back_from_template_to_inline_to_class() {
        let mut files = MemFiles::default();
        files.insert(
            r"Data\ObjectContainers\PU\system\nyx\nyx2.socpak",
            socpak(
                "nyx2",
                HURSTON,
                &pivot(
                    node("state", &[("pressure", "1.0"), ("temperature", "288.149994"), ("humidity", "0.5")], vec![]),
                    Some(NULL_GUID),
                    &[],
                ),
            ),
        );
        files.insert(
            r"Data\ObjectContainers\PU\system\nyx\nyx1.socpak",
            socpak("nyx1", HURSTON, &pivot(node("state", &[("stateTemplate", "id-missing")], vec![]), None, &[])),
        );
        let out = parse(&files);
        let bodies = out["bodies"].as_array().unwrap();
        assert_eq!(bodies.iter().map(|b| b["key"].as_str().unwrap()).collect::<Vec<_>>(), ["nyx1", "nyx2"]);
        let a = |i: usize| &bodies[i]["atmosphere"];
        assert_eq!((&a(0)["stateSource"], &a(0)["temperature"]), (&json!("classDefault"), &json!(288.15)));
        assert_eq!((&a(1)["stateSource"], &a(1)["temperature"]), (&json!("inline"), &json!(288.15)));
        assert!(a(1).get("stateRecord").is_none());
        // The null record id is no record: the class default mix.
        assert_eq!(a(1)["compositionRecord"], "AtmosphericCompositionTemplate.Earth");
        assert_eq!(bodies[1]["weather"]["maxWindSpeed"], 5.0, "class default wind");
        assert!(bodies[0].get("name").is_none(), "no star map record of that name");
    }

    /// A planet file with resource rows: the entity class resolves to its rock record, an
    /// unset one leaves `rock` out.
    #[test]
    fn resources_come_from_the_planet_file() {
        let planet = r#"{"data": {"General": {"tSphere": {"fPlanetTerrainRadius": 1000000.0},
            "resourceDistributions": [
              {"guid": "g1", "planetResourceGUID": "res-gold", "distributions": [
                {"name": "granite_01", "eDistType": "eGeology", "fDensity": 0.0351000011, "biomeMask": 0,
                 "fSubDistributionPortion": 0.75, "assetSizeRange": [11.3920002, 50.0],
                 "entityClass": "id-MineableRock_Gold_v5", "harvestableSetupRecord": "x"}]},
              {"guid": "g2", "planetResourceGUID": "res-bush", "distributions": [
                {"name": "Bush", "eDistType": "eTagSet", "fDensity": 10.0, "biomeMask": 16,
                 "fSubDistributionPortion": 1.0, "assetSizeRange": [1.0, 10.0],
                 "entityClass": "00000000-0000-0000-0000-000000000000"}]}]}}}"#;
        let mut files = MemFiles::default();
        files.insert(
            r"Data\ObjectContainers\PU\system\nyx\nyx1.socpak",
            socpak("nyx1", planet, &pivot(node("state", &[], vec![]), None, &[])),
        );
        files.insert(r"Data\Libs\Planets\resources\gold.resource", b"{\"guid\": \"RES-gold\", \"name\": \"gold\", \"bMinable\": true}".to_vec());
        files.insert(r"Data\Libs\Planets\resources\sadaryx.resource", b"{\"guid\": \"res-sadaryx\", \"name\": \"sadaryx\", \"bMinable\": true}".to_vec());
        let mut all = records();
        all.push(rec("EntityClassDefinition", "entities/mineable/mineablerock_gold_v5", json!({}), Some("MineableRock_Gold_v5")));
        let set = RecordSet::new(all);
        let loc = Localization::default();
        let ctx = ParseContext::new(&set, &loc, &files);
        let out = DOMAIN.parse(&ctx).unwrap();
        assert_eq!(out["summary"]["withResources"], 1);
        assert_eq!(
            out["bodies"][0]["resources"],
            json!([
                {"name": "gold", "minable": true, "resource": "res-gold", "rock": "MineableRock_Gold_v5", "ground": "granite_01", "type": "Geology",
                 "density": 0.0351, "portion": 0.75, "sizeRange": [11.392, 50.0]},
                {"resource": "res-bush", "ground": "Bush", "type": "TagSet", "density": 10.0, "portion": 1.0,
                 "sizeRange": [1.0, 10.0], "biomeMask": 16}
            ])
        );
        // Sadaryx is in the library and on no body.
        assert_eq!(
            out["planetResources"],
            json!([
                {"name": "gold", "minable": true, "resource": "RES-gold", "bodies": ["nyx1"]},
                {"name": "sadaryx", "minable": true, "resource": "res-sadaryx", "bodies": []}
            ])
        );
    }

    #[test]
    fn no_model_without_pressure_or_height() {
        assert!(atmosphere_model(None, Some(1.0), Some(288.0), None).is_none());
        assert!(atmosphere_model(Some(0.0), Some(1.0), Some(288.0), None).is_none());
        assert!(atmosphere_model(Some(5000.0), Some(0.0), Some(288.0), None).is_none());
        // Below the ceiling everywhere: the pressure gate is open at the surface.
        let thin = atmosphere_model(Some(6000.0), Some(0.2), None, Some(0.4)).unwrap();
        assert_eq!(thin.quantum_pressure_altitude, Some(0.0));
        assert_eq!(thin.surface_density, None, "no temperature, no density");
        assert_eq!(thin.curve.last().map(|p| p.altitude), Some(6000.0));
    }

    #[test]
    fn an_unreadable_container_is_a_warning() {
        let mut files = MemFiles::default();
        files.insert(r"Data\ObjectContainers\PU\system\stanton\stanton9.socpak", b"not a zip at all, but long enough".to_vec());
        let set = RecordSet::new(records());
        let loc = Localization::default();
        let ctx = ParseContext::new(&set, &loc, &files);
        let out = DOMAIN.parse(&ctx).unwrap();
        assert_eq!(out["summary"]["bodies"], 0);
        assert_eq!(ctx.take_warnings().len(), 1);
    }
}
