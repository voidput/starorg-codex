//! Ships and ground vehicles (port of `sc-gamedata/src/domains/ships.ts`).
//!
//! A vehicle is an `EntityClassDefinition` carrying `VehicleComponentParams`, which holds
//! the identity fields: name, career, role, crew size, manufacturer and bounding box.
//! Career and role are localization keys (`@vehicle_focus_combat`), so the string table is
//! required.
//!
//! The stock loadout is `SEntityComponentDefaultLoadoutParams`: a tree of item ports, each
//! naming the item that ships in it (by class name or file reference) and, for mounts and
//! racks, the items nested inside. Items are sorted by what they are, read off the
//! resolved item's `AttachDef.Type`, not by what the port is called. Resolving needs the
//! ship item records and, for guns, their ammo.
//!
//! `totals` sums the loadout into the figures a patch is most likely to move: stock DPS,
//! shield pool, power output, fuel, cargo and thrust.
//!
//! Hull health on `SHealthComponentParams` reads 1.0 (normalised; the real figure is in
//! the vehicle XML, not DataCore), so no hull HP is invented; the normalisation value and
//! the hull's damage multipliers are surfaced instead. Flight numbers come from the stock
//! flight controller's `IFCSParams`.
//!
//! Known difference from the golden `game-ships.json` (LIVE 4.10.200.58746): the golden
//! has 54 extra vehicles (`AEGS_Hammerhead*` without `_GS`, `RSI_Constellation_Andromeda*`,
//! `_Aquila*`, `_Phoenix*`, `_Taurus*` variants, `RSI_Aurora_*_PU_AI_*`) and the
//! `byManufacturer`/`byRole`/`summary` counts that follow from them. Those records are not
//! in the 4.10.200 DataCore: they are stale files from a 2026-11-01 extraction of an
//! earlier build left in sc-gamedata's `extracted-data/` (its extraction does not clear
//! the directory, and `loadRecords` reads every file there). Not replicated. With those
//! 54 removed from the golden, every vehicle (order included) and every count is
//! identical.
//!
//! The parts of `weapons.ts`/`ammo.ts` this reads (gun DPS, missile damage) live in
//! [`crate::helpers_ships::weapons`]; `components.ts` is [`crate::domains::components`].

use crate::collate::locale_compare;
use crate::domain::{Domain, DomainError, ParseContext, field};
use crate::domains::components::{Component, ContainerIndex, index_containers, parse_component};
use crate::entity::{component, referenced_name, vec};
use crate::helpers_ships::item_common::{attach_def, health_resistances};
use crate::helpers_ships::weapons::{
    MissileSummary, WeaponContext, WeaponSummary, index_ammo, parse_missile, parse_weapon,
    total_damage,
};
use crate::helpers_ships::{at_map, number, round_to};
use crate::localization::{LocRefs, Localization, is_placeholder_name, loc_refs, localize};
use crate::output::js_key_order;
use crate::records::{GameRecord, RecordSet, array, at, num, str_};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;

pub static DOMAIN: Ships = Ships;

pub struct Ships;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    pub name: String,
    pub record_name: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `nameKey`, `descriptionKey`, `nameStatus`.
    #[serde(flatten)]
    pub loc: LocRefs,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    /// `Spaceship`, `Gravlev`, `Ground` and similar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movement_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub career: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crew_size: Option<f64>,
    /// The game's own size class, 1 to 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_gravlev: Option<bool>,
    /// Metres, as x/y/z.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounding_box: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull: Option<Hull>,
    /// Radar cross section, metres squared per axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cross_section: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loadout: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub totals: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flight: Option<Flight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor: Option<Map<String, Value>>,
    /// Power pips the ship can route to each item type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_pools: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_template: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hull {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage_normalization: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resistances: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostCapacitor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regen_per_second: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regen_delay: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Flight {
    /// Item record of the flight controller the numbers came from.
    pub controller: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scm_speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boost_speed_forward: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boost_speed_backward: Option<f64>,
    /// Degrees per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boost_capacitor: Option<BoostCapacitor>,
    /// G-load that stuns the pilot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stun_threshold_gs: Option<f64>,
}

/// The records a loadout resolves against (`VehicleContext`).
pub struct VehicleContext<'a> {
    pub localization: &'a Localization,
    /// Ship item records by lower-case short name.
    pub items: HashMap<String, &'a GameRecord>,
    /// Every entity by lower-case short name: what a port mounts is not always a ship item
    /// (a cargo bay is a door).
    pub entities: &'a HashMap<String, &'a GameRecord>,
    /// Inventory container records by lower-case short name.
    pub containers: ContainerIndex<'a>,
    pub components: HashMap<String, Component>,
    pub weapons: HashMap<String, WeaponSummary>,
    pub missiles: HashMap<String, MissileSummary>,
}

/// `tidyClassifier`: `@vehicle_focus_combat` -> `combat`.
fn tidy_classifier(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    if !value.starts_with('@') {
        return Some(value.to_string());
    }
    // `.replace(/^@vehicle_(focus|class)_/i, "").replace(/^@/, "")`
    let lower = value.to_ascii_lowercase();
    let mut tail = value;
    for prefix in ["@vehicle_focus_", "@vehicle_class_"] {
        if lower.starts_with(prefix) {
            tail = &value[prefix.len()..];
            break;
        }
    }
    let tail = tail.strip_prefix('@').unwrap_or(tail);
    (!tail.is_empty()).then(|| tail.to_string())
}

fn parse_hull(record: &GameRecord) -> Option<Hull> {
    let vehicle = component(record, "VehicleComponentParams");
    let health = component(record, "SHealthComponentParams");
    let hull = Hull {
        damage_normalization: num(
            vehicle.and_then(|v| v.get("vehicleHullDamageNormalizationValue")),
        ),
        resistances: health_resistances(health.and_then(|h| h.get("DamageResistances"))),
    };
    (hull.damage_normalization.is_some() || hull.resistances.is_some()).then_some(hull)
}

/// One flattened loadout entry; `parent` indexes the same list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub port: String,
    pub item: String,
    pub parent: Option<usize>,
}

/// `loadoutEntries`: flatten the loadout tree, depth first, keeping each entry's parent.
pub fn loadout_entries(record: &GameRecord) -> Vec<Entry> {
    fn walk(loadout: Option<&Value>, parent: Option<usize>, out: &mut Vec<Entry>) {
        let Some(entries) = loadout.and_then(|l| at(l, "entries")).and_then(Value::as_array)
        else {
            return;
        };
        for e in entries.iter().filter(|e| e.is_object()) {
            let item = str_(e.get("entityClassName"))
                .or_else(|| referenced_name(e.get("entityClassReference")))
                .filter(|s| !s.is_empty());
            let port = str_(e.get("itemPortName"));
            let (Some(item), Some(port)) = (item, port) else {
                continue;
            };
            out.push(Entry {
                port: port.to_string(),
                item: item.to_string(),
                parent,
            });
            let me = out.len() - 1;
            walk(e.get("loadout"), Some(me), out);
        }
    }
    let mut out = Vec::new();
    walk(
        component(record, "SEntityComponentDefaultLoadoutParams").and_then(|c| c.get("loadout")),
        None,
        &mut out,
    );
    out
}

/// [`loadout_entries`], plus the ordnance a rack brings itself. A missile or bomb rack
/// mounted with no nested loadout is filled from its own ports' `defaultItem`
/// (`SItemPortDefaultItemDef.entityClass`), as the game spawns it. The Eclipse is one: it
/// mounts `MRCK_S09_AEGS_Eclipse` with `loadout: null`, and the rack's three ports default
/// to the Argos IX. `items`: lower-case short name -> ship item record.
pub fn stock_loadout_entries(record: &GameRecord, items: &HashMap<String, &GameRecord>) -> Vec<Entry> {
    let mut out = loadout_entries(record);
    for i in 0..out.len() {
        if out.iter().any(|c| c.parent == Some(i)) {
            continue;
        }
        let Some(rack) = items.get(&out[i].item.to_lowercase()) else {
            continue;
        };
        if !matches!(str_(attach_def(rack).get("Type")), Some("MissileLauncher" | "BombLauncher")) {
            continue;
        }
        let Some(ports) = component(rack, "SItemPortContainerComponentParams")
            .and_then(|c| c.get("Ports"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for p in ports {
            let item = referenced_name(p.get("defaultItem").and_then(|d| d.get("entityClass")));
            if let (Some(item), Some(port)) = (item.filter(|s| !s.is_empty()), str_(p.get("Name"))) {
                out.push(Entry {
                    port: port.to_string(),
                    item: item.to_string(),
                    parent: Some(i),
                });
            }
        }
    }
    out
}

/// How deep a mounted item's own loadout is followed for cargo grids.
const NESTED_GRID_DEPTH: usize = 6;

/// A grid whose container takes no item (`inventoryType.maxPermittedItemSize` 0, 0, 0) is
/// gadget storage, not cargo: the Carrack's "Entity 1scu", the Clipper's "Entity".
fn takes_no_item(grid: &GameRecord, containers: &ContainerIndex<'_>) -> bool {
    let container = component(grid, "SCItemInventoryContainerComponentParams")
        .and_then(|c| referenced_name(c.get("containerParams")))
        .and_then(|name| containers.get(&name.to_lowercase()));
    let size = container
        .and_then(|c| c.value.get("inventoryType"))
        .and_then(|t| t.get("maxPermittedItemSize"));
    size.is_some_and(|size| {
        ["x", "y", "z"]
            .iter()
            .all(|k| size.get(*k).and_then(Value::as_f64) == Some(0.0))
    })
}

/// The cargo grids a ship holds a level down. A port's item can bring a loadout of its own
/// that the ship's loadout does not repeat: the Constellation Taurus mounts a cargo bay door
/// with `loadout: null`, and the door's own default loadout holds the main grid. Each entry
/// of `entries` with no children is followed through its item's own loadout, to
/// [`NESTED_GRID_DEPTH`], and every `CargoGrid` found is added under it. A `Module` is not
/// followed (a swappable module's cargo is the module's), nor is a grid that
/// [`takes_no_item`]. Only grids are added, so nothing else of the ship changes.
pub fn nested_cargo_grids(
    entries: &mut Vec<Entry>,
    entities: &HashMap<String, &GameRecord>,
    containers: &ContainerIndex<'_>,
) {
    fn follow(
        item: &GameRecord,
        parent: usize,
        depth: usize,
        entities: &HashMap<String, &GameRecord>,
        containers: &ContainerIndex<'_>,
        out: &mut Vec<Entry>,
    ) {
        if depth == 0 || str_(attach_def(item).get("Type")) == Some("Module") {
            return;
        }
        for child in loadout_entries(item).into_iter().filter(|c| c.parent.is_none()) {
            let Some(record) = entities.get(&child.item.to_lowercase()).copied() else {
                continue;
            };
            if str_(attach_def(record).get("Type")) == Some("CargoGrid") {
                if !takes_no_item(record, containers) {
                    out.push(Entry {
                        parent: Some(parent),
                        ..child
                    });
                }
                continue;
            }
            follow(record, parent, depth - 1, entities, containers, out);
        }
    }
    for i in 0..entries.len() {
        if entries.iter().any(|c| c.parent == Some(i)) {
            continue;
        }
        let Some(item) = entities.get(&entries[i].item.to_lowercase()).copied() else {
            continue;
        };
        if str_(attach_def(item).get("Type")) == Some("CargoGrid") {
            continue;
        }
        follow(item, i, NESTED_GRID_DEPTH, entities, containers, entries);
    }
}

/// `round(value, 2)`.
fn round2(x: f64) -> f64 {
    round_to(x, 100.0)
}

/// `sum`: rounded total of the present values, `None` when there are none.
fn sum(values: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    let present: Vec<f64> = values.into_iter().flatten().collect();
    (!present.is_empty()).then(|| round2(present.iter().fold(0.0, |a, b| a + b)))
}

/// An object from `(key, value)` pairs in literal order, `None` values left out.
fn obj(fields: Vec<(&str, Option<Value>)>) -> Map<String, Value> {
    fields
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k.to_string(), v)))
        .collect()
}

fn s(x: &str) -> Value {
    Value::String(x.to_string())
}

/// `countDuplicates`: identical entries (compared without `count`) collapse into one,
/// whose `count` key is appended at the end, as the JS assignment does.
pub fn count_duplicates(items: &[Value]) -> Vec<Value> {
    let identity = |v: &Value| {
        let mut v = v.clone();
        if let Value::Object(m) = &mut v {
            m.shift_remove("count");
        }
        serde_json::to_string(&v).unwrap_or_default()
    };
    let mut out: Vec<Value> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for item in items {
        let id = identity(item);
        match keys.iter().position(|k| *k == id) {
            Some(i) => {
                if let Value::Object(m) = &mut out[i] {
                    let n = m.get("count").and_then(Value::as_f64).unwrap_or(1.0) + 1.0;
                    m.insert("count".into(), number(n));
                }
            }
            None => {
                out.push(item.clone());
                keys.push(id);
            }
        }
    }
    out
}

const GUN_TYPES: [&str; 5] = [
    "WeaponGun",
    "WeaponMining",
    "TractorBeam",
    "EMP",
    "WeaponDefensive",
];

/// `parseFlight`: IFCS speeds and rates off a flight controller.
pub fn parse_flight(controller: &GameRecord) -> Option<Flight> {
    let ifcs = component(controller, "IFCSParams")?;
    // `maxAngularVelocity` is the live figure; `speedProfile.angularVelocity` reads a
    // 60/200/60 placeholder on most hulls, so it is only a fallback (`??`).
    let angular = ifcs
        .get("maxAngularVelocity")
        .filter(|v| !v.is_null())
        .or_else(|| at_map(ifcs, "speedProfile.angularVelocity"));
    let boost = ifcs.get("afterburnerNew");
    let b = |k: &str| num(boost.and_then(|b| at(b, k)));
    let capacitor = BoostCapacitor {
        max: b("capacitorMax"),
        regen_per_second: b("capacitorRegenPerSec"),
        regen_delay: b("capacitorRegenDelayAfterUse"),
    };
    let has_capacitor = capacitor.max.is_some()
        || capacitor.regen_per_second.is_some()
        || capacitor.regen_delay.is_some();
    let a = |k: &str| num(angular.and_then(|a| at(a, k)));
    Some(Flight {
        controller: controller.short_name.clone(),
        scm_speed: num(ifcs.get("scmSpeed")),
        max_speed: num(ifcs.get("maxSpeed")),
        boost_speed_forward: num(ifcs.get("boostSpeedForward")),
        boost_speed_backward: num(ifcs.get("boostSpeedBackward")),
        // IFCS axes: x is pitch, y is roll, z is yaw.
        pitch: a("x"),
        yaw: a("z"),
        roll: a("y"),
        boost_capacitor: has_capacitor.then_some(capacitor),
        stun_threshold_gs: num(at_map(ifcs, "ifcsCoreParams.stunThresholdGs")),
    })
}

fn parse_armor(component: Option<&Component>) -> Option<Map<String, Value>> {
    let c = component?;
    let detail = |k: &str| c.detail.as_ref().and_then(|d| d.get(k)).cloned();
    // `recordName.replace(/^[^.]+\./, "")`
    let item = match c.record_name.find('.') {
        Some(i) if i > 0 => &c.record_name[i + 1..],
        _ => c.record_name.as_str(),
    };
    Some(obj(vec![
        ("item", Some(s(item))),
        ("health", c.health.map(number)),
        ("deflection", detail("deflection")),
        ("damageMultiplier", detail("damageMultiplier")),
        (
            "signals",
            (!c.stats.is_empty()).then(|| Value::Object(c.stats.clone())),
        ),
    ]))
}

/// `parsePowerPools`: power pips by item type, positive pools only.
pub fn parse_power_pools(record: &GameRecord) -> Option<Map<String, Value>> {
    let pools = component(record, "SItemPortContainerComponentParams")
        .and_then(|c| at_map(c, "resourceNetworkPowerPools.itemPools"))?
        .as_array()?;
    let mut out = Map::new();
    for pool in pools {
        let ty = str_(at(pool, "itemType"));
        let size = num(at(pool, "poolSize"));
        if let (Some(ty), Some(size)) = (ty, size)
            && size > 0.0
        {
            out.insert(ty.to_string(), number(size));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// What [`parse_loadout`] resolves.
#[derive(Debug, Default)]
pub struct Resolved {
    pub loadout: Option<Map<String, Value>>,
    pub totals: Option<Map<String, Value>>,
    pub flight: Option<Flight>,
    pub armor: Option<Map<String, Value>>,
}

fn push(loadout: &mut Map<String, Value>, key: &str, item: Map<String, Value>) {
    if let Value::Array(a) = loadout
        .entry(key.to_string())
        .or_insert_with(|| Value::Array(Vec::new()))
    {
        a.push(Value::Object(item));
    }
}

fn retro_port(port: &str) -> bool {
    port.to_lowercase().contains("retro")
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

/// `parseLoadout`.
pub fn parse_loadout(record: &GameRecord, ctx: &VehicleContext<'_>) -> Resolved {
    let mut loadout = Map::new();
    let mut flight: Option<Flight> = None;
    let (mut main, mut retro, mut maneuver) = (0u32, 0u32, 0u32);
    let mut countermeasures = Map::new();
    let mut turrets = 0u32;
    let mut racks = 0u32;

    let mut entries = stock_loadout_entries(record, &ctx.items);
    nested_cargo_grids(&mut entries, ctx.entities, &ctx.containers);
    for entry in &entries {
        let Some(item_record) = ctx.items.get(&entry.item.to_lowercase()).copied() else {
            continue;
        };
        // AI variants fix a gun straight to the hardpoint and keep a stale child entry
        // naming the same gun under it. A gun holds attachments, not guns.
        let parent = entry.parent.map(|p| &entries[p]);
        let parent_record = parent.and_then(|p| ctx.items.get(&p.item.to_lowercase()));
        if let Some(pr) = parent_record
            && GUN_TYPES.contains(&str_(attach_def(pr).get("Type")).unwrap_or(""))
        {
            continue;
        }
        let def = attach_def(item_record);
        let ty = str_(def.get("Type"));
        let sub_type = str_(def.get("SubType"));
        let key = item_record.short_name.to_lowercase();
        let comp = ctx.components.get(&key);
        let base_name = comp
            .filter(|c| c.is_template.is_none())
            .map(|c| c.name.clone());
        let base_size = comp.and_then(|c| c.size).or_else(|| num(def.get("Size")));
        let base = |extra: Vec<(&str, Option<Value>)>| {
            let mut fields = vec![
                ("item", Some(s(&item_record.short_name))),
                ("name", base_name.clone().map(Value::String)),
                ("size", base_size.map(number)),
            ];
            for (k, v) in extra {
                match fields.iter_mut().find(|(fk, _)| *fk == k) {
                    Some(slot) => slot.1 = v,
                    None => fields.push((k, v)),
                }
            }
            obj(fields)
        };
        let parent_item = parent.map(|p| s(&p.item));

        match ty {
            Some("Shield") => push(&mut loadout, "shields", base(vec![])),
            Some("PowerPlant") => push(&mut loadout, "powerPlants", base(vec![])),
            Some("Cooler") => push(&mut loadout, "coolers", base(vec![])),
            Some("QuantumDrive") => push(&mut loadout, "quantumDrives", base(vec![])),
            Some("QuantumInterdictionGenerator") => {
                push(&mut loadout, "quantumEnforcement", base(vec![]));
            }
            Some("JumpDrive") => push(&mut loadout, "jumpDrives", base(vec![])),
            Some("Radar") => push(&mut loadout, "radars", base(vec![])),
            Some("Armor") => {
                loadout.insert("armor".into(), Value::Object(base(vec![])));
            }
            Some("FlightController") => {
                if flight.is_none() {
                    flight = parse_flight(item_record);
                }
            }
            Some("LifeSupportGenerator") => push(&mut loadout, "lifeSupport", base(vec![])),
            Some("FuelTank" | "ExternalFuelTank") => {
                push(&mut loadout, "fuelTanks", base(vec![]));
            }
            Some("QuantumFuelTank") => push(&mut loadout, "quantumFuelTanks", base(vec![])),
            Some("CargoGrid") => push(&mut loadout, "cargoGrids", base(vec![])),
            Some(t @ ("MainThruster" | "ManneuverThruster")) => {
                if sub_type == Some("Retro") || retro_port(&entry.port) {
                    retro += 1;
                } else if t == "MainThruster" {
                    main += 1;
                } else {
                    maneuver += 1;
                }
            }
            Some("Turret" | "TurretBase" | "UtilityTurret") => turrets += 1,
            Some("MissileLauncher" | "GroundVehicleMissileLauncher" | "BombLauncher") => {
                racks += 1;
            }
            Some("Missile") => {
                let missile = ctx.missiles.get(&key);
                let name = missile
                    .map(|m| m.name.clone())
                    .or_else(|| base_name.clone());
                let size = missile.and_then(|m| m.size).or(base_size);
                push(
                    &mut loadout,
                    "missiles",
                    base(vec![
                        ("name", name.map(Value::String)),
                        ("size", size.map(number)),
                        ("rack", parent_item),
                        (
                            "damage",
                            total_damage(missile.and_then(|m| m.damage.as_ref())).map(number),
                        ),
                    ]),
                );
            }
            Some("WeaponDefensive") => {
                let ammo = comp
                    .and_then(|c| c.detail.as_ref())
                    .and_then(|d| str_(d.get("ammo")));
                let kind = ammo.and_then(|a| a.rsplit('_').next());
                let capacity = comp.and_then(|c| c.stat("maxAmmoCount"));
                if let (Some(kind), Some(capacity)) = (kind.filter(|k| !k.is_empty()), capacity) {
                    let prev = countermeasures
                        .get(kind)
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    countermeasures.insert(kind.to_string(), number(prev + capacity));
                }
                push(
                    &mut loadout,
                    "countermeasures",
                    base(vec![
                        ("ammo", ammo.map(s)),
                        ("capacity", capacity.map(number)),
                    ]),
                );
            }
            Some(t) if GUN_TYPES.contains(&t) => {
                let weapon = ctx.weapons.get(&key);
                let name = weapon
                    .map(|w| w.name.clone())
                    .or_else(|| base_name.clone());
                let size = weapon.and_then(|w| w.size).or(base_size);
                push(
                    &mut loadout,
                    "weapons",
                    base(vec![
                        ("name", name.map(Value::String)),
                        ("size", size.map(number)),
                        ("type", Some(s(t))),
                        ("mount", parent_item),
                        ("dps", weapon.and_then(|w| w.dps).map(number)),
                    ]),
                );
            }
            _ => {}
        }
    }

    // `for (const key of Object.keys(loadout))`: collapse every list.
    let keys: Vec<String> = js_key_order(&loadout).into_iter().cloned().collect();
    for k in keys {
        if let Some(Value::Array(list)) = loadout.get(&k) {
            let collapsed = count_duplicates(list);
            loadout.insert(k, Value::Array(collapsed));
        }
    }

    if main + retro + maneuver > 0 {
        let n = |c: u32| (c > 0).then(|| Value::from(c));
        loadout.insert(
            "thrusters".into(),
            Value::Object(obj(vec![
                ("main", n(main)),
                ("retro", n(retro)),
                ("maneuver", n(maneuver)),
            ])),
        );
    }
    if turrets > 0 {
        loadout.insert("turrets".into(), Value::from(turrets));
    }
    if racks > 0 {
        loadout.insert("missileRacks".into(), Value::from(racks));
    }
    if loadout.is_empty() {
        return Resolved {
            flight,
            ..Resolved::default()
        };
    }

    let list = |k: &str| -> &[Value] { array(loadout.get(k)) };
    let times = |value: Option<f64>, count: Option<f64>| value.map(|v| v * count.unwrap_or(1.0));
    let stat = |k: &str, field: &str| {
        sum(list(k).iter().map(|i| {
            let item = i.get("item").and_then(Value::as_str).unwrap_or_default();
            times(
                ctx.components
                    .get(&item.to_lowercase())
                    .and_then(|c| c.stat(field)),
                f(i, "count"),
            )
        }))
    };
    let count_of = |k: &str| {
        loadout.get(k).and_then(Value::as_array).map(|items| {
            items
                .iter()
                .map(|i| f(i, "count").unwrap_or(1.0))
                .fold(0.0, |a, b| a + b)
        })
    };
    let thrust = |role: &str| {
        sum(entries.iter().map(|e| {
            let c = ctx.components.get(&e.item.to_lowercase())?;
            if c.category != "thrusters" {
                return None;
            }
            let is_retro = c.sub_type.as_deref() == Some("Retro") || retro_port(&e.port);
            let is_main = c.ty.as_deref() == Some("MainThruster");
            let matches = match role {
                "Retro" => is_retro,
                "Main" => is_main && !is_retro,
                _ => !is_main && !is_retro,
            };
            if matches { c.stat("thrustCapacity") } else { None }
        }))
    };
    let armor_item = loadout
        .get("armor")
        .and_then(|a| a.get("item"))
        .and_then(Value::as_str)
        .map(str::to_lowercase);
    let armor_component = armor_item.as_ref().and_then(|k| ctx.components.get(k));

    let totals = obj(vec![
        (
            "weaponDps",
            sum(list("weapons")
                .iter()
                .map(|w| times(f(w, "dps"), f(w, "count"))))
            .map(number),
        ),
        ("weapons", count_of("weapons").map(number)),
        ("missiles", count_of("missiles").map(number)),
        (
            "missileDamage",
            sum(list("missiles")
                .iter()
                .map(|m| times(f(m, "damage"), f(m, "count"))))
            .map(number),
        ),
        (
            "shieldHealth",
            stat("shields", "MaxShieldHealth").map(number),
        ),
        ("shieldRegen", stat("shields", "MaxShieldRegen").map(number)),
        (
            "armorHealth",
            armor_component.and_then(|c| c.health).map(number),
        ),
        (
            "powerOutput",
            stat("powerPlants", "powerOutput").map(number),
        ),
        ("fuel", stat("fuelTanks", "standardCargoUnits").map(number)),
        (
            "quantumFuel",
            stat("quantumFuelTanks", "standardCargoUnits").map(number),
        ),
        ("cargoScu", stat("cargoGrids", "scu").map(number)),
        ("thrustMain", thrust("Main").map(number)),
        ("thrustRetro", thrust("Retro").map(number)),
        ("thrustManeuver", thrust("Maneuver").map(number)),
        (
            "countermeasures",
            (!countermeasures.is_empty()).then(|| Value::Object(countermeasures.clone())),
        ),
    ]);

    let armor = if armor_item.is_some() {
        parse_armor(armor_component)
    } else {
        None
    };
    Resolved {
        loadout: Some(loadout),
        totals: Some(totals),
        flight,
        armor,
    }
}

/// `parseVehicle`; the loadout is resolved only with a context.
pub fn parse_vehicle(
    record: &GameRecord,
    localization: &Localization,
    ctx: Option<&VehicleContext<'_>>,
) -> Option<Vehicle> {
    let params = component(record, "VehicleComponentParams")?;
    let raw_name = str_(params.get("vehicleName"));
    let display_name = raw_name.and_then(|n| crate::localization::localize_str(localization, n));
    let description = localize(localization, params.get("vehicleDescription"));
    // Career and role resolve through the string table when present, and fall back to the
    // key's own tail when the table has no entry for them.
    let career = localize(localization, params.get("vehicleCareer"));
    let role = localize(localization, params.get("vehicleRole"));
    let resolved = ctx.map_or_else(Resolved::default, |c| parse_loadout(record, c));
    let placeholder = is_placeholder_name(display_name);
    let classify = |value: Option<&str>, key: &str| {
        if is_placeholder_name(value) {
            tidy_classifier(str_(params.get(key)))
        } else {
            value.map(str::to_string)
        }
    };

    Some(Vehicle {
        name: if placeholder {
            record.short_name.clone()
        } else {
            display_name.unwrap_or_default().to_string()
        },
        record_name: record.name.clone(),
        id: record.id.clone(),
        display_name: (!placeholder).then(|| display_name.unwrap_or_default().to_string()),
        description: (!is_placeholder_name(description))
            .then(|| description.unwrap_or_default().to_string()),
        loc: loc_refs(
            localization,
            params.get("vehicleName"),
            params.get("vehicleDescription"),
        ),
        manufacturer: referenced_name(params.get("manufacturer")).map(str::to_string),
        movement_class: str_(params.get("movementClass")).map(str::to_string),
        career: classify(career, "vehicleCareer"),
        role: classify(role, "vehicleRole"),
        crew_size: num(params.get("crewSize")),
        size: num(attach_def(record).get("Size")),
        is_gravlev: (params.get("isGravlevVehicle") == Some(&Value::Bool(true))).then_some(true),
        bounding_box: vec(params.get("maxBoundingBoxSize")),
        hull: parse_hull(record),
        cross_section: vec(component(record, "SSCSignatureSystemParams").and_then(|c| {
            at_map(c, "radarProperties.crossSectionParams.crossSection")
        })),
        loadout: resolved.loadout,
        totals: resolved.totals,
        flight: resolved.flight,
        armor: resolved.armor,
        power_pools: parse_power_pools(record),
        is_template: placeholder.then_some(true),
    })
}

/// `buildVehicleContext`: every ship item, component, gun and missile a loadout can name.
pub fn build_vehicle_context<'a>(
    records: &'a RecordSet,
    localization: &'a Localization,
    entities: &'a HashMap<String, &'a GameRecord>,
) -> VehicleContext<'a> {
    let mut items: HashMap<String, &GameRecord> = HashMap::new();
    for r in records.of_type("EntityClassDefinition") {
        if r.record_path
            .to_lowercase()
            .contains("/entities/scitem/ships/")
        {
            items.insert(r.short_name.to_lowercase(), r);
        }
    }
    let containers = index_containers(records);
    let weapon_ctx = WeaponContext {
        localization,
        ammo: index_ammo(records),
        entities,
    };
    let mut components = HashMap::new();
    let mut weapons = HashMap::new();
    let mut missiles = HashMap::new();
    for (key, record) in &items {
        if let Some(c) = parse_component(record, localization, Some(&containers)) {
            components.insert(key.clone(), c);
        }
        if !record
            .record_path
            .to_lowercase()
            .contains("/scitem/ships/weapons/")
        {
            continue;
        }
        if let Some(m) = parse_missile(record, localization) {
            missiles.insert(key.clone(), m);
            continue;
        }
        if let Some(w) = parse_weapon(record, &weapon_ctx) {
            weapons.insert(key.clone(), w);
        }
    }
    VehicleContext {
        localization,
        items,
        entities,
        containers,
        components,
        weapons,
        missiles,
    }
}

/// Every `EntityClassDefinition` by lower-case short name (a later duplicate wins).
pub fn index_entities(records: &RecordSet) -> HashMap<String, &GameRecord> {
    records
        .of_type("EntityClassDefinition")
        .map(|r| (r.short_name.to_lowercase(), r))
        .collect()
}

fn is_vehicle_path(path: &str) -> bool {
    // `/\/entities\/(spaceships|groundvehicles)\//i`
    let lower = path.to_lowercase();
    lower.contains("/entities/spaceships/") || lower.contains("/entities/groundvehicles/")
}

/// `Object.fromEntries(Object.entries(counts).sort((a, b) => b[1] - a[1]))`.
fn by_count_desc(counts: &Map<String, Value>) -> Map<String, Value> {
    let mut entries: Vec<(&String, f64)> = js_key_order(counts)
        .into_iter()
        .map(|k| (k, counts[k].as_f64().unwrap_or(0.0)))
        .collect();
    entries.sort_by(|a, b| {
        (b.1 - a.1)
            .partial_cmp(&0.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    entries
        .into_iter()
        .map(|(k, n)| (k.clone(), number(n)))
        .collect()
}

fn bump(counts: &mut Map<String, Value>, key: &str) {
    let n = counts.get(key).and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
    counts.insert(key.to_string(), number(n));
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    vehicles: usize,
    named: usize,
    templates: usize,
    with_loadout: usize,
}

impl Domain for Ships {
    fn name(&self) -> &'static str {
        "game-ships"
    }

    fn description(&self) -> &'static str {
        "Ships and ground vehicles with manufacturer, role, crew, dimensions, hull resistances, stock loadout and its totals."
    }

    fn filters(&self) -> &'static [&'static str] {
        &[
            "**/entities/spaceships/**",
            "**/entities/groundvehicles/**",
            "**/entities/scitem/ships/**",
            // What holds a cargo grid a level down (`nested_cargo_grids`): cargo bay doors
            // and lifts.
            "**/entities/scitem/doors/**",
            "**/entities/scitem/vehicles/**",
            "**/ammoparams/**",
            "**/inventorycontainers/**",
        ]
    }

    fn needs_localization(&self) -> bool {
        true
    }

    fn parse(&self, ctx: &ParseContext<'_>) -> Result<Map<String, Value>, DomainError> {
        let entities = index_entities(ctx.records);
        let context = build_vehicle_context(ctx.records, ctx.localization, &entities);
        let mut vehicles: Vec<Vehicle> = ctx
            .records
            .iter()
            .filter(|r| is_vehicle_path(&r.record_path))
            .filter_map(|r| parse_vehicle(r, ctx.localization, Some(&context)))
            .collect();
        vehicles.sort_by(|a, b| locale_compare(&a.name, &b.name));

        let named: Vec<&Vehicle> = vehicles.iter().filter(|v| v.is_template.is_none()).collect();
        let mut by_manufacturer = Map::new();
        let mut by_role = Map::new();
        for v in &named {
            if let Some(m) = v.manufacturer.as_deref().filter(|m| !m.is_empty()) {
                bump(&mut by_manufacturer, m);
            }
            if let Some(r) = v.role.as_deref().filter(|r| !r.is_empty()) {
                bump(&mut by_role, r);
            }
        }

        let summary = Summary {
            vehicles: vehicles.len(),
            named: named.len(),
            templates: vehicles.len() - named.len(),
            with_loadout: vehicles.iter().filter(|v| v.loadout.is_some()).count(),
        };
        let mut body = Map::new();
        field(&mut body, "vehicles", &vehicles)?;
        body.insert(
            "byManufacturer".into(),
            Value::Object(by_count_desc(&by_manufacturer)),
        );
        body.insert("byRole".into(), Value::Object(by_count_desc(&by_role)));
        field(&mut body, "summary", &summary)?;
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    // Cases from sc-gamedata src/domains/ships.test.ts.
    use super::*;
    use crate::localization::parse_global_ini;
    use crate::records::normalize_record;
    use serde_json::json;

    fn localization() -> Localization {
        parse_global_ini(
            "vehicle_NameAEGS_Gladius=Aegis Gladius\nitem_NameAllStop=AllStop\nitem_NameRegulus=Regulus\nitem_NamePanther=CF-337 Panther Repeater\nitem_NameArrester=Arrester III Missile",
        )
    }

    fn record(short: &str, path: &str, components: Value) -> GameRecord {
        normalize_record(
            json!({"_RecordName_": format!("EntityClassDefinition.{short}"), "_RecordId_": format!("id-{short}"),
                "_RecordValue_": {"_Type_": "EntityClassDefinition", "Components": components}}),
            path,
        )
        .unwrap()
    }

    fn ship_item(short: &str, dir: &str, ty: &str, name_key: &str, extra: Vec<Value>) -> GameRecord {
        let mut list = vec![json!({"_Type_": "SAttachableComponentParams", "AttachDef": {"Type": ty,
            "SubType": "UNDEFINED", "Size": 1, "Localization": {"Name": name_key}}})];
        list.extend(extra);
        record(
            short,
            &format!(
                "libs/foundry/records/entities/scitem/ships/{dir}/{}",
                short.to_lowercase()
            ),
            Value::Array(list),
        )
    }

    fn entry(port: &str, item: &str, children: Option<Vec<Value>>) -> Value {
        let file = item.ends_with(".json");
        json!({"itemPortName": port,
            "entityClassName": if file { "" } else { item },
            "entityClassReference": if file { json!(format!("file://./x/{item}")) } else { Value::Null },
            "loadout": children.map_or(Value::Null, |c| json!({"entries": c}))})
    }

    fn gladius() -> GameRecord {
        record(
            "AEGS_Gladius",
            "libs/foundry/records/entities/spaceships/aegs_gladius",
            json!([
                {"_Type_": "VehicleComponentParams", "vehicleName": "@vehicle_NameAEGS_Gladius", "crewSize": 1,
                    "vehicleHullDamageNormalizationValue": 2134, "manufacturer": "file://./x/scitemmanufacturer.aegs.json"},
                {"_Type_": "SAttachableComponentParams", "AttachDef": {"Type": "NOITEM_Vehicle", "Size": 2}},
                {"_Type_": "SHealthComponentParams", "Health": 1, "DamageResistances": {
                    "PhysicalResistance": {"Multiplier": 1}, "EnergyResistance": {"Multiplier": 0.8}}},
                {"_Type_": "SSCSignatureSystemParams", "radarProperties": {"crossSectionParams": {
                    "crossSection": {"_Type_": "Vec3", "x": 6923, "y": 1731, "z": 8654}}}},
                {"_Type_": "SEntityComponentDefaultLoadoutParams", "loadout": {"entries": [
                    entry("hardpoint_seat_pilot", "AEGS_Gladius_SCItem_Seat_Pilot", None),
                    entry("hardpoint_power_plant", "POWR_AEGS_S01_Regulus_SCItem", None),
                    entry("hardpoint_shield_generator_left", "SHLD_GODI_S01_AllStop_SCItem", None),
                    entry("hardpoint_shield_generator_right", "SHLD_GODI_S01_AllStop_SCItem", None),
                    entry("hardpoint_gun_nose", "mount_gimbal_s3.json", Some(vec![entry("hardpoint_class_2", "klwe_laserrepeater_s3.json", None)])),
                    entry("hardpoint_gun_left_wing", "mount_gimbal_s3.json", Some(vec![entry("hardpoint_class_2", "klwe_laserrepeater_s3.json", None)])),
                    // Fixed gun with the stale self-reference AI variants carry.
                    entry("hardpoint_gun_right_wing", "KLWE_LaserRepeater_S3", Some(vec![entry("hardpoint_class_2", "klwe_laserrepeater_s3.json", None)])),
                    entry("hardpoint_missilerack_left", "MRCK_S03_BEHR_Single_S03", Some(vec![entry("missile_01_attach", "MISL_S03_CS_FSKI_Arrester", None)])),
                    entry("hardpoint_thruster_main_left", "AEGS_Gladius_Thruster_Main", None),
                    entry("hardpoint_thruster_retro_left", "AEGS_Gladius_Thruster_Retro", None),
                    entry("hardpoint_unknown", "Something_Not_Extracted", None),
                    entry("hardpoint_paint", "", None)
                ]}}
            ]),
        )
    }

    fn records() -> RecordSet {
        let ammo = normalize_record(
            json!({"_RecordName_": "AmmoParams.klwe_laserrepeater_s3_ammo", "_RecordId_": "ammo",
                "_RecordValue_": {"_Type_": "AmmoParams", "speed": 1000, "lifetime": 2,
                    "projectileParams": {"damage": {"_Type_": "DamageInfo", "DamageEnergy": 50}}}}),
            "libs/foundry/records/ammoparams/vehicle/ammoparams.klwe_laserrepeater_s3_ammo",
        )
        .unwrap();
        RecordSet::new(vec![
            gladius(),
            ship_item("KLWE_LaserRepeater_S3", "weapons", "WeaponGun", "@item_NamePanther", vec![
                json!({"_Type_": "SCItemWeaponComponentParams", "fireActions": [{"_Type_": "SWeaponActionFireSingleParams",
                    "name": "Fire", "fireRate": 600, "launchParams": {"pelletCount": 1}}]}),
                json!({"_Type_": "SAmmoContainerComponentParams", "maxAmmoCount": 0,
                    "ammoParamsRecord": "file://./x/ammoparams.klwe_laserrepeater_s3_ammo.json"}),
            ]),
            ship_item("Mount_Gimbal_S3", "weapon_mounts/gimbal", "Turret", "@item_NameMount", vec![]),
            ship_item("SHLD_GODI_S01_AllStop_SCItem", "shieldgenerator", "Shield", "@item_NameAllStop", vec![
                json!({"_Type_": "SCItemShieldGeneratorParams", "MaxShieldHealth": 3168, "MaxShieldRegen": 602}),
            ]),
            ship_item("POWR_AEGS_S01_Regulus_SCItem", "powerplant", "PowerPlant", "@item_NameRegulus", vec![
                json!({"_Type_": "ItemResourceComponentParams", "states": [{"name": "Online", "deltas": [
                    {"generation": {"resource": "Power", "resourceAmountPerSecond": {"units": 16}}}]}]}),
            ]),
            ship_item("MRCK_S03_BEHR_Single_S03", "missile_racks", "MissileLauncher", "@item_NameRack", vec![]),
            ship_item("MISL_S03_CS_FSKI_Arrester", "weapons", "Missile", "@item_NameArrester", vec![
                json!({"_Type_": "SCItemMissileParams", "explosionParams": {"damage": {"_Type_": "DamageInfo", "DamagePhysical": 3200}}}),
            ]),
            ship_item("AEGS_Gladius_Thruster_Main", "thrusters", "MainThruster", "@x", vec![
                json!({"_Type_": "SCItemThrusterParams", "thrustCapacity": 2324002}),
            ]),
            ship_item("AEGS_Gladius_Thruster_Retro", "thrusters", "ManneuverThruster", "@x", vec![
                json!({"_Type_": "SCItemThrusterParams", "thrustCapacity": 500000}),
            ]),
            ship_item("AEGS_Gladius_SCItem_Seat_Pilot", "seat", "Seat", "@x", vec![]),
            ammo,
        ])
    }

    #[test]
    fn loadout_entries_flatten_the_tree_and_keep_parents() {
        let g = gladius();
        let entries = loadout_entries(&g);
        let panther: Vec<&Entry> = entries.iter().filter(|e| e.item == "klwe_laserrepeater_s3").collect();
        assert_eq!(panther.len(), 3);
        assert_eq!(entries[panther[0].parent.unwrap()].item, "mount_gimbal_s3");
        assert!(!entries.iter().any(|e| e.port == "hardpoint_paint"));
    }

    #[test]
    fn an_empty_rack_is_filled_from_its_ports_default_items() {
        let port = |name: &str, default: &str| json!({"_Type_": "SItemPortDef", "Name": name,
            "defaultItem": {"_Type_": "SItemPortDefaultItemDef", "entityClass": format!("file://./x/{default}.json")}});
        let rack = ship_item("MRCK_S09_Test", "missile_racks", "MissileLauncher", "@x", vec![
            json!({"_Type_": "SItemPortContainerComponentParams", "Ports": [
                port("missile_01_attach", "misl_s09_test"), port("missile_02_attach", "misl_s09_test")]}),
        ]);
        let gun = ship_item("Gun_Test", "weapons", "WeaponGun", "@x", vec![
            json!({"_Type_": "SItemPortContainerComponentParams", "Ports": [port("magazine", "mag_test")]}),
        ]);
        let ship = record("Test_Ship", "libs/foundry/records/entities/spaceships/test_ship", json!([
            {"_Type_": "SEntityComponentDefaultLoadoutParams", "loadout": {"entries": [
                entry("hardpoint_torpedorack", "mrck_s09_test.json", None),
                entry("hardpoint_gun", "Gun_Test", None),
                entry("hardpoint_rack_loaded", "MRCK_S09_Test", Some(vec![entry("missile_01_attach", "Other_Missile", None)])),
            ]}}
        ]));
        let items: HashMap<String, &GameRecord> =
            [("mrck_s09_test".to_string(), &rack), ("gun_test".to_string(), &gun)].into_iter().collect();
        let got: Vec<(String, String, Option<usize>)> = stock_loadout_entries(&ship, &items)
            .into_iter()
            .map(|e| (e.port, e.item, e.parent))
            .collect();
        let own = |p: &str, i: &str, parent: Option<usize>| (p.to_string(), i.to_string(), parent);
        // Only the empty rack is filled: not a gun's ports, not a rack the vehicle already loads.
        assert_eq!(got, vec![
            own("hardpoint_torpedorack", "mrck_s09_test", None),
            own("hardpoint_gun", "Gun_Test", None),
            own("hardpoint_rack_loaded", "MRCK_S09_Test", None),
            own("missile_01_attach", "Other_Missile", Some(2)),
            own("missile_01_attach", "misl_s09_test", Some(0)),
            own("missile_02_attach", "misl_s09_test", Some(0)),
        ]);
    }

    #[test]
    fn a_grid_in_a_mounted_items_own_loadout_is_the_ships() {
        // The Constellation Taurus: a cargo bay door mounted with no loadout, whose own
        // default loadout holds the grid. A module's grid and gadget storage stay out.
        let own = |entries: Vec<Value>| {
            json!({"_Type_": "SEntityComponentDefaultLoadoutParams", "loadout": {"entries": entries}})
        };
        let grid = |short: &str, container: &str| {
            ship_item(short, "cargogrid", "CargoGrid", "@x", vec![json!({
                "_Type_": "SCItemInventoryContainerComponentParams",
                "containerParams": format!("file://./x/{container}.json")})])
        };
        let container = |short: &str, permitted: f64| {
            normalize_record(
                json!({"_RecordName_": format!("InventoryContainer.{short}"), "_RecordId_": short,
                    "_RecordValue_": {"_Type_": "InventoryContainer",
                        "interiorDimensions": {"_Type_": "Vec3", "x": 5.0, "y": 17.5, "z": 3.75},
                        "inventoryType": {"_Type_": "InventoryClosedContainerType",
                            "maxPermittedItemSize": {"_Type_": "Vec3", "x": permitted, "y": permitted, "z": permitted}}}}),
                &format!("libs/foundry/records/inventorycontainers/ships/{short}"),
            )
            .unwrap()
        };
        let door = |short: &str, ty: &str, entries: Vec<Value>| {
            record(
                short,
                &format!("libs/foundry/records/entities/scitem/doors/{}", short.to_lowercase()),
                json!([{"_Type_": "SAttachableComponentParams", "AttachDef": {"Type": ty}}, own(entries)]),
            )
        };
        let ship = record(
            "RSI_Taurus",
            "libs/foundry/records/entities/spaceships/rsi_taurus",
            json!([own(vec![
                entry("hardpoint_cargogrid_tail", "Grid_Tail", None),
                entry("hardpoint_cargo_bay", "door_bay.json", None),
                entry("hardpoint_module", "Module_Cargo", None),
                entry("hardpoint_locker", "Door_Locker", None),
            ])]),
        );
        let set = RecordSet::new(vec![
            ship.clone(),
            grid("Grid_Tail", "c_tail"),
            grid("Grid_Main", "c_main"),
            grid("Grid_Module", "c_main"),
            grid("Grid_Gadgets", "c_gadgets"),
            container("c_tail", 2.5),
            container("c_main", 2.5),
            container("c_gadgets", 0.0),
            // The grid is two levels down: the door holds a lift, the lift holds the grid.
            door("Door_Bay", "Door", vec![entry("hardpoint_lift", "Lift", None)]),
            door("Lift", "Misc", vec![entry("hardpoint_cargogrid", "grid_main.json", None)]),
            door("Module_Cargo", "Module", vec![entry("hardpoint_cargogrid", "Grid_Module", None)]),
            door("Door_Locker", "Door", vec![entry("hardpoint_storage", "Grid_Gadgets", None)]),
        ]);
        let (loc, entities) = (localization(), index_entities(&set));
        let ctx = build_vehicle_context(&set, &loc, &entities);
        let mut entries = loadout_entries(&ship);
        nested_cargo_grids(&mut entries, ctx.entities, &ctx.containers);
        let grids: Vec<(&str, Option<usize>)> = entries
            .iter()
            .filter(|e| e.item.to_lowercase().starts_with("grid_"))
            .map(|e| (e.item.as_str(), e.parent))
            .collect();
        assert_eq!(grids, [("Grid_Tail", None), ("grid_main", Some(1))]);

        let resolved = parse_loadout(&ship, &ctx);
        let listed: Vec<&str> = resolved.loadout.as_ref().unwrap()["cargoGrids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["item"].as_str().unwrap())
            .collect();
        assert_eq!(listed, ["Grid_Tail", "Grid_Main"]);
    }

    #[test]
    fn count_duplicates_collapses_identical_items() {
        let out = count_duplicates(&[
            json!({"item": "A"}),
            json!({"item": "B"}),
            json!({"item": "A"}),
            json!({"item": "A", "size": 2}),
        ]);
        assert_eq!(
            out,
            vec![json!({"item": "A", "count": 2.0}), json!({"item": "B"}), json!({"item": "A", "size": 2})]
        );
    }

    #[test]
    fn vehicle_with_a_loadout() {
        let set = records();
        let loc = localization();
        let entities = index_entities(&set);
        let ctx = build_vehicle_context(&set, &loc, &entities);
        let g = gladius();
        let v = parse_vehicle(&g, &loc, Some(&ctx)).unwrap();
        assert_eq!(v.size, Some(2.0));
        assert_eq!(
            serde_json::to_value(&v.hull).unwrap(),
            json!({"damageNormalization": 2134.0, "resistances": {"energy": 0.8}})
        );
        assert_eq!(
            v.cross_section.clone().map(Value::Object),
            Some(json!({"x": 6923, "y": 1731, "z": 8654}))
        );
        let l = Value::Object(v.loadout.clone().unwrap());
        assert_eq!(
            l["powerPlants"],
            json!([{"item": "POWR_AEGS_S01_Regulus_SCItem", "name": "Regulus", "size": 1.0}])
        );
        assert_eq!(
            l["shields"],
            json!([{"item": "SHLD_GODI_S01_AllStop_SCItem", "name": "AllStop", "size": 1.0, "count": 2.0}])
        );
        assert_eq!(
            l["weapons"],
            json!([
                {"item": "KLWE_LaserRepeater_S3", "name": "CF-337 Panther Repeater", "size": 1.0, "type": "WeaponGun",
                    "mount": "mount_gimbal_s3", "dps": 500.0, "count": 2.0},
                {"item": "KLWE_LaserRepeater_S3", "name": "CF-337 Panther Repeater", "size": 1.0, "type": "WeaponGun", "dps": 500.0}
            ])
        );
        assert_eq!(
            l["missiles"],
            json!([{"item": "MISL_S03_CS_FSKI_Arrester", "name": "Arrester III Missile", "size": 1.0,
                "rack": "MRCK_S03_BEHR_Single_S03", "damage": 3200.0}])
        );
        assert_eq!(l["thrusters"], json!({"main": 1, "retro": 1}));
        assert_eq!(l["missileRacks"], 1);
        let text = l.to_string();
        assert!(!text.contains("Seat_Pilot") && !text.contains("Something_Not_Extracted"));
        assert_eq!(
            Value::Object(v.totals.clone().unwrap()),
            json!({"weaponDps": 1500.0, "weapons": 3.0, "missiles": 1.0, "missileDamage": 3200.0,
                "shieldHealth": 6336.0, "shieldRegen": 1204.0, "powerOutput": 16.0,
                "thrustMain": 2324002.0, "thrustRetro": 500000.0})
        );
        let bare = parse_vehicle(&g, &loc, None).unwrap();
        assert!(bare.loadout.is_none() && bare.totals.is_none());
        assert_eq!(bare.name, "Aegis Gladius");
        assert_eq!(bare.manufacturer.as_deref(), Some("aegs"));
    }

    #[test]
    fn flight_from_ifcs() {
        let controller = |ifcs: Value| {
            let mut p = ifcs;
            p["_Type_"] = json!("IFCSParams");
            record(
                "Controller_Flight_ORIG_100i",
                "libs/foundry/records/entities/scitem/ships/controller/controller_flight_orig_100i",
                json!([{"_Type_": "SAttachableComponentParams", "AttachDef": {"Type": "FlightController"}}, p]),
            )
        };
        let f = parse_flight(&controller(json!({"scmSpeed": 223, "maxSpeed": 1230, "boostSpeedForward": 610,
            "boostSpeedBackward": 290, "maxAngularVelocity": {"x": 60, "y": 155, "z": 52},
            "speedProfile": {"angularVelocity": {"x": 60, "y": 200, "z": 60}},
            "afterburnerNew": {"capacitorMax": 20, "capacitorRegenPerSec": 0.75, "capacitorRegenDelayAfterUse": 0.2},
            "ifcsCoreParams": {"stunThresholdGs": 50}})))
        .unwrap();
        assert_eq!(
            serde_json::to_value(&f).unwrap(),
            json!({"controller": "Controller_Flight_ORIG_100i", "scmSpeed": 223.0, "maxSpeed": 1230.0,
                "boostSpeedForward": 610.0, "boostSpeedBackward": 290.0, "pitch": 60.0, "yaw": 52.0, "roll": 155.0,
                "boostCapacitor": {"max": 20.0, "regenPerSecond": 0.75, "regenDelay": 0.2}, "stunThresholdGs": 50.0})
        );
        assert!(parse_flight(&record("X", "x", json!([]))).is_none());
    }

    #[test]
    fn power_pools_keep_positive_pools() {
        let ship = record(
            "S",
            "libs/foundry/records/entities/spaceships/s",
            json!([{"_Type_": "SItemPortContainerComponentParams", "resourceNetworkPowerPools": {
                "itemPools": [{"itemType": "WeaponGun", "poolSize": 4}, {"itemType": "Shield", "maxItemCount": 2}, null]}}]),
        );
        assert_eq!(
            parse_power_pools(&ship).map(Value::Object),
            Some(json!({"WeaponGun": 4.0}))
        );
    }

    #[test]
    fn classifiers_keep_the_meaningful_tail() {
        assert_eq!(tidy_classifier(Some("@vehicle_focus_combat")).as_deref(), Some("combat"));
        assert_eq!(tidy_classifier(Some("@Vehicle_Class_LightFighter")).as_deref(), Some("LightFighter"));
        assert_eq!(tidy_classifier(Some("@other")).as_deref(), Some("other"));
        assert_eq!(tidy_classifier(Some("Plain")).as_deref(), Some("Plain"));
        assert_eq!(tidy_classifier(Some("@")), None);
        assert_eq!(tidy_classifier(None), None);
    }
}
