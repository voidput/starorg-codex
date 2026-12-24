//! Where an ore can be mined: the belts and bodies whose spawn tables roll a rock holding it
//! (`game-mining-spawns` `oreSpawns`), and the hand-placed spots inside loot areas (caves,
//! asteroid bases, events) whose spawn slots place such a rock (`game-item-sources`).
//!
//! Some ores have no spawn table at all (Sadaryx): the spots are then the only places. Area
//! names are internal slot presets; [`area_place`] adds the place for the few whose
//! location the asset paths show and the records do not name.

use super::fuzzy;
use super::obtain::area_label;
use super::types::LootArea;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One rock of `game-mining-spawns` `rocks`, as far as this reads it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MinedRock {
    pub rock: String,
    pub kind: Option<String>,
    pub tier: Option<String>,
    /// What the scanner calls the rock (`Gold (Ore)`, `Granite Deposit`); may be an
    /// unresolved string key (`@items_commodities_iron_ore`).
    pub deposit: Option<String>,
    /// The scanner's RS signature.
    pub signature: Option<f64>,
    pub ores: Vec<MinedOre>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MinedOre {
    pub element: String,
    pub min_percent: Option<f64>,
    pub max_percent: Option<f64>,
    /// Chance (0..1) the rock holds this ore at all.
    pub probability: Option<f64>,
    pub quality_scale: Option<f64>,
}

/// One row of `game-mining-spawns` `oreSpawns`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OreSpawn {
    pub ore: String,
    pub location: String,
    pub system: Option<String>,
    pub body: Option<String>,
    pub rock: String,
    pub kind: Option<String>,
    pub tier: Option<String>,
    pub signature: Option<f64>,
    pub spawn_share: Option<f64>,
    pub min_percent: Option<f64>,
    pub max_percent: Option<f64>,
    /// Multiplier on the rolled quality of this ore in this rock.
    pub quality_scale: Option<f64>,
    /// Rows from a body's planet file only (Nyx I from 5.0): the ground the rock is tied
    /// to (`granite_01`, `semi_arid_01`) and the density the file gives for it there. Such
    /// a row has no spawn share.
    pub ground: Option<String>,
    pub density: Option<f64>,
}

/// The parts of `game-mining-spawns` this reads.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MiningSpawns {
    pub rocks: Vec<MinedRock>,
    pub ore_spawns: Vec<OreSpawn>,
    /// Every spawn entry per body or belt (`locations`): what a rock is weighed against.
    pub locations: Vec<SpawnPlace>,
}

/// One body or belt of `game-mining-spawns` `locations`, with all its spawn entries.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpawnPlace {
    pub key: String,
    /// The star map object the key names (`StarMapObject.Stanton1`): planets and moons only.
    pub starmap_record: Option<String>,
    /// That object's star map size, metres (read as the body radius); absent in data written
    /// before it was read.
    pub body_size: Option<f64>,
    pub system: Option<String>,
    /// Readable body or belt name when the strings or the star map have one.
    pub body: Option<String>,
    /// `planetFile` when the entries are the rows of the body's planet file.
    pub source: Option<String>,
    pub entries: Vec<SpawnPlaceEntry>,
}

/// One spawn entry of a place: a rock (with its mining kind) or another harvestable.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpawnPlaceEntry {
    /// The harvestable preset (`plant_zz`), or the planet resource's name on a planet
    /// file row; what a plant or other non-rock entry is known by.
    pub harvestable: Option<String>,
    pub rock: Option<String>,
    pub kind: Option<String>,
    pub spawn_share: Option<f64>,
    /// How it spawns in patches; absent in data written before patch sizes were read.
    pub cluster: Option<PatchSize>,
    /// Planet file rows only: the ground it is tied to and the file's density there.
    pub ground: Option<String>,
    pub density: Option<f64>,
}

/// How many of a rock one spawn places together (`locations[].entries[].cluster`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"), default)]
pub struct PatchSize {
    /// Fewest and most rocks in one spawn (1 when it can spawn alone).
    pub min_size: f64,
    pub max_size: f64,
    /// Expected rocks per spawn (an estimate: sizes taken as even within their range).
    pub mean_size: f64,
}

/// The patch size of a rock at a place, and its share of the rocks of its mining kind
/// there: spawn weight times mean patch size, against the same sum over every rock of the
/// kind. The share is `None` unless every weighted entry of the kind has a patch size.
pub fn patch_of(
    spawns: &MiningSpawns,
    location: &str,
    kind: Option<&str>,
    rock: &str,
) -> (Option<PatchSize>, Option<f64>) {
    let Some(place) = spawns
        .locations
        .iter()
        .find(|l| l.key.eq_ignore_ascii_case(location))
    else {
        return (None, None);
    };
    let is_rock = |e: &&SpawnPlaceEntry| {
        e.rock
            .as_deref()
            .is_some_and(|r| r.eq_ignore_ascii_case(rock))
    };
    let patch = place.entries.iter().filter(is_rock).find_map(|e| e.cluster);
    let weighed: Vec<&SpawnPlaceEntry> = place
        .entries
        .iter()
        .filter(|e| {
            kind.is_some() && e.kind.as_deref() == kind && e.spawn_share.is_some_and(|w| w > 0.0)
        })
        .collect();
    let rocks = |e: &SpawnPlaceEntry| Some(e.spawn_share? * e.cluster?.mean_size);
    let total: Option<f64> = weighed.iter().map(|e| rocks(e)).sum();
    let own: Option<f64> = weighed.iter().copied().filter(is_rock).map(rocks).sum();
    let share = match (own, total) {
        (Some(own), Some(total)) if total > 0.0 && own > 0.0 => Some((own / total).min(1.0)),
        _ => None,
    };
    (patch, share)
}

/// The summed spawn weight of every rock of one mining kind at a place: what one rock's
/// weight is a share of. `None` when the place's entries are not in the data (an older
/// extraction) or hold no weight for the kind.
pub fn kind_weight(spawns: &MiningSpawns, location: &str, kind: Option<&str>) -> Option<f64> {
    let kind = kind?;
    let place = spawns
        .locations
        .iter()
        .find(|l| l.key.eq_ignore_ascii_case(location))?;
    let total: f64 = place
        .entries
        .iter()
        .filter(|e| e.kind.as_deref() == Some(kind))
        .filter_map(|e| e.spawn_share)
        .sum();
    (total > 0.0).then_some(total)
}

/// A belt or body that rolls the ore.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinedBelt {
    /// Provider key (`Stanton1c`).
    pub location: String,
    pub system: Option<String>,
    /// Readable body or belt name when the strings have one.
    pub body: Option<String>,
    pub rock: String,
    /// "ship", "vehicle" or "hand".
    pub kind: Option<String>,
    pub tier: Option<String>,
    /// Spawn weight of this rock at the location: group probability times its share of the
    /// group, summed over groups. Not normalised across groups (hand-mining groups weigh in
    /// the tens, ship groups below 1), so compare it only between rows of one kind.
    pub spawn_share: Option<f64>,
    pub min_percent: Option<f64>,
    pub max_percent: Option<f64>,
}

/// A loot area whose spawn slots place a rock with the ore.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinedSpot {
    /// Readable area name (`caves: loot caves occupied rock`).
    pub area: String,
    /// The place it is known to be, when the records do not say (`Rock Cracker, Nyx`).
    pub place: Option<String>,
    /// Spawn config names inside the area that place the rock (`FPS mineables`).
    pub configs: Vec<String>,
    pub rock: String,
    /// Weight share of the rock among the slots of the config where it is highest (0..1).
    pub slot_share: f64,
    /// Slots of that config that place the rock (0 with `slots_total` 0: written before
    /// the counts existed).
    #[serde(default)]
    pub slots: u32,
    /// All slots of that config.
    #[serde(default)]
    pub slots_total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinedReport {
    /// Element key (`minableelement_fps_sadaryx`, `quantainium_raw`).
    pub ore: String,
    /// Readable ore name (`Sadaryx`).
    pub name: String,
    /// The rocks that hold it.
    pub rocks: Vec<String>,
    /// Most common first.
    pub belts: Vec<MinedBelt>,
    /// Best slot share first.
    pub spots: Vec<MinedSpot>,
}

const PREFIXES: &[&str] = &[
    "minableelement_groundvehicle_",
    "minableelement_fps_",
    "minableelement_",
    "mineablerock_groundvehicle_",
    "mineablerock_fps_",
    "harvestable_mineral_1h_",
];

/// "MineableElement.MinableElement_FPS_Sadaryx" -> "sadaryx"; "quantainium_raw" ->
/// "quantainium". Lower case letters and digits only.
pub fn ore_core(s: &str) -> String {
    let s = s.rsplit('.').next().unwrap_or(s).to_lowercase();
    let mut s = s.as_str();
    for p in PREFIXES {
        if let Some(rest) = s.strip_prefix(p) {
            s = rest;
            break;
        }
    }
    for x in ["_ore", "_raw"] {
        if let Some(rest) = s.strip_suffix(x) {
            s = rest;
            break;
        }
    }
    s.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Places the asset paths show for slot presets whose records name none:
/// `Objects/space/3d/asteroid/.../rockcracker_*` and only Nyx's
/// `ObjectContainers/Setup/elevator_setup/Nyx/nyx_*rockcracker*` reach it.
pub fn area_place(area: &str) -> Option<&'static str> {
    let a = area.to_lowercase();
    a.contains("rockcracker").then_some("Rock Cracker, Nyx")
}

fn title(core: &str) -> String {
    let mut c = core.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// How many parts of a rock's composition hold `ore` (at least 1). `oreSpawns` has a row
/// per part for each spawn group entry, all with the entry's `spawnShare`, so a belt's
/// summed share is divided by this to count each entry once (a Quantainium rock that
/// lists it twice must not spawn twice as often).
pub fn ore_parts(spawns: &MiningSpawns, rock: &str, ore: &str) -> f64 {
    spawns
        .rocks
        .iter()
        .find(|r| r.rock.eq_ignore_ascii_case(rock))
        .map_or(0, |r| {
            r.ores
                .iter()
                .filter(|o| o.element.eq_ignore_ascii_case(ore))
                .count()
        })
        .max(1) as f64
}

/// The ore element keys a query names: by element key, rock name or plain name
/// ("Sadaryx", "Carryable_..._Mineral_Sadaryx", "ResourceType.Sadaryx" all name Sadaryx).
fn ores_for(spawns: &MiningSpawns, query: &str) -> Vec<String> {
    let known = known_ores(spawns);
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    // A rock names its own ores (with or without its record type).
    let short = q.rsplit('.').next().unwrap_or(q);
    if let Some(r) = spawns
        .rocks
        .iter()
        .find(|r| r.rock.eq_ignore_ascii_case(short))
    {
        // A composition can list one ore in several parts: one report per ore.
        let mut out: Vec<String> = Vec::new();
        for o in &r.ores {
            if !out.contains(&o.element) {
                out.push(o.element.clone());
            }
        }
        return out;
    }
    let whole = ore_core(q);
    if let Some(e) = known.get(&whole) {
        return vec![e.clone()];
    }
    // Else the last word of a mining or commodity name ("..._Mineral_Sadaryx",
    // "ResourceType.Sadaryx", "Gold Ore"), not of any item ("rrs_armor_gold").
    let lower = q.to_lowercase();
    let words = q.split(['_', '.', ' ']).filter(|w| !w.is_empty()).count();
    let marked = [
        "mineral",
        "commodity",
        "resourcetype",
        "mineable",
        "minable",
        "harvestable",
    ]
    .iter()
    .any(|m| lower.contains(m));
    if !(marked || words <= 2) {
        return Vec::new();
    }
    known.get(&last_word(q)).into_iter().cloned().collect()
}

/// The last word of a name that is not `ore` or `raw`, as an ore core.
fn last_word(q: &str) -> String {
    q.rsplit(['_', '.', ' '])
        .find(|w| !w.eq_ignore_ascii_case("ore") && !w.eq_ignore_ascii_case("raw"))
        .map(ore_core)
        .unwrap_or_default()
}

/// Every ore the spawns know, by [`ore_core`]: core -> element key.
fn known_ores(spawns: &MiningSpawns) -> BTreeMap<String, String> {
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    for r in &spawns.rocks {
        for o in &r.ores {
            known.insert(ore_core(&o.element), o.element.clone());
        }
    }
    for s in &spawns.ore_spawns {
        known
            .entry(ore_core(&s.ore))
            .or_insert_with(|| s.ore.clone());
    }
    known
}

/// Every ore the rocks hold, by name as `where_mined` takes it (`Quantainium`), with its
/// element and the mining kinds (`ship`, `vehicle`, `hand`) of the rocks that hold it.
/// Test elements (a name with `test` in it) are left out. Sorted by name.
pub fn ore_names(spawns: &MiningSpawns) -> Vec<(String, String, Vec<String>)> {
    known_ores(spawns)
        .into_iter()
        .filter(|(core, _)| !core.contains("test"))
        .map(|(core, element)| {
            let mut kinds: Vec<String> = spawns
                .rocks
                .iter()
                .filter(|r| r.ores.iter().any(|o| ore_core(&o.element) == core))
                .filter_map(|r| r.kind.clone())
                .collect();
            kinds.sort();
            kinds.dedup();
            (title(&core), element, kinds)
        })
        .collect()
}

/// One scanner signature: the rocks of one mining kind, tier and site that show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRow {
    /// The RS signature of one such rock.
    pub signature: f64,
    /// "ship", "vehicle" or "hand".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Rarity tier of a ship-mined ore rock (`Legendary`); none on plain deposits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// `asteroid` or `surface`, when every rock of the row is of that one site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<&'static str>,
    /// What the scanner calls these rocks, up to [`SCAN_NAMES`].
    pub names: Vec<String>,
    /// Names beyond those listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more_names: Option<usize>,
    /// The ores these rocks can hold, the largest expected share first, up to [`SCAN_NAMES`].
    /// Of a row with several rocks: what any of them can hold.
    pub holds: Vec<String>,
    /// Ores beyond those listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more_holds: Option<usize>,
}

/// Names (and ores) one [`ScanRow`] lists.
pub const SCAN_NAMES: usize = 6;

/// How much of a rock an ore is expected to be: the middle of its range times its chance to be
/// there at all (a missing number counts as all of it), for ordering only.
fn ore_share(o: &MinedOre) -> f64 {
    let min = o.min_percent.unwrap_or(0.0);
    let max = o.max_percent.unwrap_or(100.0);
    (min + max) / 2.0 * o.probability.unwrap_or(1.0)
}

/// A rock's scanner name: its deposit, or for an unresolved string key the ore it names
/// (`@items_commodities_raw_ice` -> `Ice`).
fn scan_name(r: &MinedRock) -> Option<String> {
    let d = r.deposit.as_deref()?.trim();
    match d.strip_prefix('@') {
        None => (!d.is_empty()).then(|| d.to_string()),
        Some(key) => {
            let key = key.to_lowercase();
            let key = key.strip_prefix("items_commodities_").unwrap_or(&key);
            let key = key.strip_prefix("raw_").unwrap_or(key);
            Some(title(&ore_core(key)))
        }
    }
}

/// Every scanner signature the rocks record, lowest first: one row per signature, mining
/// kind and tier, with the names of the rocks that share it.
pub fn scan_table(spawns: &MiningSpawns) -> Vec<ScanRow> {
    let mut rows: Vec<(ScanRow, Vec<String>)> = Vec::new();
    let mut mixed: Vec<bool> = Vec::new();
    let mut held: Vec<BTreeMap<String, f64>> = Vec::new();
    for r in &spawns.rocks {
        let Some(signature) = r.signature.filter(|s| *s > 0.0) else {
            continue;
        };
        let lower = r.rock.to_lowercase();
        let site = if lower.contains("_surface") {
            Some("surface")
        } else if lower.contains("_asteroid") {
            Some("asteroid")
        } else {
            None
        };
        let name = scan_name(r);
        let at = rows
            .iter()
            .position(|(x, _)| x.signature == signature && x.kind == r.kind && x.tier == r.tier);
        if let Some(i) = at
            && rows[i].0.site != site
        {
            mixed[i] = true;
        }
        let i = at.unwrap_or_else(|| {
            mixed.push(false);
            held.push(BTreeMap::new());
            rows.push((
                ScanRow {
                    signature,
                    kind: r.kind.clone(),
                    tier: r.tier.clone(),
                    site,
                    names: Vec::new(),
                    more_names: None,
                    holds: Vec::new(),
                    more_holds: None,
                },
                Vec::new(),
            ));
            rows.len() - 1
        });
        if let Some(n) = name
            && !rows[i].1.contains(&n)
        {
            rows[i].1.push(n);
        }
        for o in &r.ores {
            let core = ore_core(&o.element);
            if core.is_empty() || core.contains("test") {
                continue;
            }
            let best = held[i].entry(title(&core)).or_insert(0.0);
            *best = best.max(ore_share(o));
        }
    }
    let mut out: Vec<ScanRow> = rows
        .into_iter()
        .zip(mixed)
        .zip(held)
        .map(|(((mut row, mut names), mixed), held)| {
            if mixed {
                row.site = None;
            }
            names.sort();
            row.more_names = names.len().checked_sub(SCAN_NAMES).filter(|n| *n > 0);
            names.truncate(SCAN_NAMES);
            row.names = names;
            let mut held: Vec<(String, f64)> = held.into_iter().collect();
            // Stable: equal shares stay in name order.
            held.sort_by(|a, b| b.1.total_cmp(&a.1));
            row.more_holds = held.len().checked_sub(SCAN_NAMES).filter(|n| *n > 0);
            row.holds = held.into_iter().take(SCAN_NAMES).map(|(n, _)| n).collect();
            row
        })
        .collect();
    out.sort_by(|a, b| {
        a.signature
            .total_cmp(&b.signature)
            .then_with(|| a.kind.cmp(&b.kind))
    });
    out
}

/// What a scanned signature can be: `rocks` rocks of one [`ScanRow`] together.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanMatch {
    /// How many rocks add up to the signature (a cluster shows the sum).
    pub rocks: u32,
    #[serde(flatten)]
    pub row: ScanRow,
    /// Only on a closest guess: the signature asked minus `rocks` times the row's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<f64>,
}

/// Most rocks one scanned signature is read as.
pub const SCAN_MAX_ROCKS: u32 = 30;

/// The rocks a scanned signature can be: every row whose signature times a whole number
/// of rocks (1 to [`SCAN_MAX_ROCKS`]) is the number asked, fewest rocks first. That a
/// cluster shows the sum of its rocks is how the scanner is known to behave, not a record.
/// The second value is true when nothing adds up exactly and the three closest are given
/// instead, each with how far `off` it is.
pub fn scan_lookup(spawns: &MiningSpawns, signature: f64) -> (Vec<ScanMatch>, bool) {
    let table = scan_table(spawns);
    let mut exact = Vec::new();
    let mut near: Vec<ScanMatch> = Vec::new();
    for row in &table {
        let n = (signature / row.signature)
            .round()
            .clamp(1.0, f64::from(SCAN_MAX_ROCKS));
        let off = signature - n * row.signature;
        let m = ScanMatch {
            rocks: n as u32,
            row: row.clone(),
            off: None,
        };
        if off == 0.0 {
            exact.push(m);
        } else {
            near.push(ScanMatch {
                off: Some(off),
                ..m
            });
        }
    }
    if !exact.is_empty() {
        exact.sort_by_key(|m| m.rocks);
        return (exact, false);
    }
    near.sort_by(|a, b| {
        let d = |m: &ScanMatch| m.off.unwrap_or(0.0).abs();
        d(a).total_cmp(&d(b)).then(a.rocks.cmp(&b.rocks))
    });
    near.truncate(3);
    (near, true)
}

/// Whether a short name (one edit allowed) may be a typo of `core`: the same first letter,
/// and a letter dropped, added or swapped with its neighbour, never replaced. One replaced
/// letter in a short word is as a rule another word ("icon" is not Iron, "cold" not Gold).
fn short_typo(asked: &str, core: &str) -> bool {
    let sorted = |s: &str| {
        let mut v: Vec<char> = s.chars().collect();
        v.sort_unstable();
        v
    };
    asked.chars().next() == core.chars().next()
        && (asked.chars().count() != core.chars().count() || sorted(asked) == sorted(core))
}

/// An ore a misspelt name may mean.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OreGuess {
    /// Element key (`quantainium_raw`): what [`where_mined`] takes.
    pub ore: String,
    /// Readable ore name (`Quantainium`).
    pub name: String,
    /// Edits between the name asked and this one.
    pub distance: usize,
}

/// The ores whose name is a typo away from `query` ("quantanium", "oratite"), closest first:
/// for a name [`where_mined`] finds nothing for. The whole name, or its last word when it
/// has at most two, is compared with every ore name under [`fuzzy::typo_budget`] (no edit
/// under 4 letters, 1 for 4 to 6, 2 from 7), and a name of 4 to 6 letters must also pass
/// [`short_typo`], so that another short word ("cold", "icon") names no ore.
/// Empty when none is that close: a guess is never further than a typo.
pub fn closest_ores(spawns: &MiningSpawns, query: &str) -> Vec<OreGuess> {
    let q = query.trim();
    let mut asked = vec![ore_core(q)];
    if q.split(['_', '.', ' ']).filter(|w| !w.is_empty()).count() <= 2 {
        asked.push(last_word(q));
    }
    asked.retain(|a| !a.is_empty());
    asked.dedup();
    let mut out: Vec<OreGuess> = Vec::new();
    for (core, element) in known_ores(spawns) {
        let best = asked
            .iter()
            .filter_map(|a| {
                let budget = fuzzy::typo_budget(a.chars().count());
                if budget == 0 || (budget == 1 && !short_typo(a, &core)) {
                    return None;
                }
                let d = fuzzy::edit_distance(a, &core, Some(budget));
                (d <= budget).then_some(d)
            })
            .min();
        if let Some(distance) = best {
            out.push(OreGuess {
                ore: element,
                name: title(&core),
                distance,
            });
        }
    }
    // As close as each other: the one that starts with the letter asked. A slip is seldom in
    // the first letter ("larinite" is Laranite, not Carinite).
    let first = asked.first().and_then(|a| a.chars().next());
    let other_start = |g: &OreGuess| g.name.chars().next().map(|c| c.to_ascii_lowercase()) != first;
    out.sort_by(|a, b| {
        a.distance
            .cmp(&b.distance)
            .then_with(|| other_start(a).cmp(&other_start(b)))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Where the ores a query names are mined. Empty when it names none.
pub fn where_mined(spawns: &MiningSpawns, areas: &[LootArea], query: &str) -> Vec<MinedReport> {
    ores_for(spawns, query)
        .into_iter()
        .map(|ore| report(spawns, areas, ore))
        .collect()
}

fn report(spawns: &MiningSpawns, areas: &[LootArea], ore: String) -> MinedReport {
    let rocks: Vec<&MinedRock> = spawns
        .rocks
        .iter()
        .filter(|r| r.ores.iter().any(|o| o.element == ore))
        .collect();
    // One row per location and rock: a rock several spawn groups roll adds up, once per
    // group (see [`ore_parts`]); the percent bounds span the ore's parts.
    let mut belts: Vec<MinedBelt> = Vec::new();
    for s in spawns.ore_spawns.iter().filter(|s| s.ore == ore) {
        if let Some(b) = belts
            .iter_mut()
            .find(|b| b.location == s.location && b.rock == s.rock)
        {
            b.spawn_share = match (b.spawn_share, s.spawn_share) {
                (Some(x), Some(y)) => Some(x + y),
                (x, y) => x.or(y),
            };
            b.min_percent = match (b.min_percent, s.min_percent) {
                (Some(x), Some(y)) => Some(x.min(y)),
                (x, y) => x.or(y),
            };
            b.max_percent = match (b.max_percent, s.max_percent) {
                (Some(x), Some(y)) => Some(x.max(y)),
                (x, y) => x.or(y),
            };
            continue;
        }
        belts.push(MinedBelt {
            location: s.location.clone(),
            system: s.system.clone(),
            body: s.body.clone(),
            rock: s.rock.clone(),
            kind: s.kind.clone(),
            tier: s.tier.clone(),
            spawn_share: s.spawn_share,
            min_percent: s.min_percent,
            max_percent: s.max_percent,
        });
    }
    for b in &mut belts {
        b.spawn_share = b.spawn_share.map(|x| x / ore_parts(spawns, &b.rock, &ore));
    }
    belts.sort_by(|a, b| {
        b.spawn_share
            .unwrap_or(0.0)
            .total_cmp(&a.spawn_share.unwrap_or(0.0))
            .then_with(|| a.location.cmp(&b.location))
    });
    let names: Vec<String> = rocks.iter().map(|r| r.rock.to_lowercase()).collect();
    let mut spots = Vec::new();
    for a in areas {
        let mut configs = Vec::new();
        let mut best: Option<(f64, String, u32, u32)> = None;
        for c in &a.configs {
            let total: f64 = c.slots.iter().map(|s| s.weight.max(0.0)).sum();
            // A rock may fill several slots of one config: their weights add up.
            let mut per_rock: Vec<(&str, f64, u32)> = Vec::new();
            for s in &c.slots {
                if !names.iter().any(|n| s.entity.eq_ignore_ascii_case(n)) {
                    continue;
                }
                match per_rock
                    .iter_mut()
                    .find(|(e, _, _)| e.eq_ignore_ascii_case(&s.entity))
                {
                    Some(r) => {
                        r.1 += s.weight.max(0.0);
                        r.2 += 1;
                    }
                    None => per_rock.push((&s.entity, s.weight.max(0.0), 1)),
                }
            }
            if per_rock.is_empty() {
                continue;
            }
            let name = c.name.clone().unwrap_or_else(|| "(unnamed)".into());
            if !configs.contains(&name) {
                configs.push(name);
            }
            for (entity, weight, n) in per_rock {
                let share = if total > 0.0 { weight / total } else { 0.0 };
                if best.as_ref().is_none_or(|(b, ..)| share > *b) {
                    best = Some((share, entity.to_string(), n, c.slots.len() as u32));
                }
            }
        }
        if let Some((slot_share, entity, slots, slots_total)) = best {
            let rock = rocks
                .iter()
                .find(|r| r.rock.eq_ignore_ascii_case(&entity))
                .map_or(entity, |r| r.rock.clone());
            spots.push(MinedSpot {
                area: area_label(&a.name),
                place: area_place(&a.name).map(str::to_string),
                configs,
                rock,
                slot_share,
                slots,
                slots_total,
            });
        }
    }
    spots.sort_by(|a, b| {
        b.slot_share
            .total_cmp(&a.slot_share)
            .then_with(|| a.area.cmp(&b.area))
    });
    MinedReport {
        // Not the rock's deposit: on ship rocks that is the asteroid type.
        name: title(&ore_core(&ore)),
        rocks: rocks.iter().map(|r| r.rock.clone()).collect(),
        ore,
        belts,
        spots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::types::{SpawnConfig, SpawnSlot};

    fn spawns() -> MiningSpawns {
        serde_json::from_value(serde_json::json!({
            "rocks": [
                {"rock": "MineableRock_FPS_Sadaryx", "kind": "hand", "deposit": "Sadaryx",
                 "ores": [{"element": "minableelement_fps_sadaryx"}]},
                {"rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "tier": "Rare",
                 "ores": [{"element": "quantainium_raw"}, {"element": "iron_ore"}]}
            ],
            "oreSpawns": [
                {"ore": "quantainium_raw", "location": "Stanton1", "system": "Stanton", "body": "Hurston",
                 "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.01},
                {"ore": "quantainium_raw", "location": "Stanton1", "system": "Stanton", "body": "Hurston",
                 "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.02},
                {"ore": "quantainium_raw", "location": "Pyro2", "system": "Pyro",
                 "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.05}
            ]
        }))
        .unwrap()
    }

    fn area(name: &str, config: &str, slots: &[(&str, f64)]) -> LootArea {
        LootArea {
            name: name.into(),
            configs: vec![SpawnConfig {
                name: Some(config.into()),
                slots: slots
                    .iter()
                    .map(|(e, w)| SpawnSlot {
                        entity: (*e).into(),
                        weight: *w,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
        }
    }

    #[test]
    fn cores() {
        assert_eq!(
            ore_core("MineableElement.MinableElement_FPS_Sadaryx"),
            "sadaryx"
        );
        assert_eq!(ore_core("quantainium_raw"), "quantainium");
        assert_eq!(ore_core("minableelement_groundvehicle_beradom"), "beradom");
        assert_eq!(ore_core("Gold"), "gold");
    }

    #[test]
    fn names_resolve() {
        let s = spawns();
        for q in [
            "Sadaryx",
            "ResourceType.Sadaryx",
            "Carryable_TBO_FL_1SCU_Commodity_Mineral_Sadaryx",
            "MineableRock_FPS_Sadaryx",
            "EntityClassDefinition.MineableRock_FPS_Sadaryx",
        ] {
            assert_eq!(ores_for(&s, q), ["minableelement_fps_sadaryx"], "{q}");
        }
        assert_eq!(ores_for(&s, "Quantainium (Raw)"), Vec::<String>::new());
        assert_eq!(ores_for(&s, "quantainium"), ["quantainium_raw"]);
        assert!(ores_for(&s, "Arrowhead").is_empty());
        assert!(
            ores_for(&s, "rrs_armor_sadaryx").is_empty(),
            "an item, not the ore"
        );
        assert_eq!(
            ores_for(
                &s,
                "EntityClassDefinition.MineableRock_AsteroidRare_Quantainium"
            ),
            ["quantainium_raw", "iron_ore"]
        );
        assert!(ores_for(&s, "  ").is_empty());
    }

    #[test]
    fn scan_signatures_name_rocks_and_clusters() {
        let s: MiningSpawns = serde_json::from_value(serde_json::json!({"rocks": [
            {"rock": "MineableRock_AsteroidRare_Zz", "kind": "ship", "tier": "Rare", "deposit": "Zzium (Ore)", "signature": 3500, "ores": [
                {"element": "yy_ore", "minPercent": 40, "maxPercent": 60, "probability": 0.2},
                {"element": "zzium_ore", "minPercent": 20, "maxPercent": 40, "probability": 1},
                {"element": "test_ore", "minPercent": 90, "maxPercent": 90}]},
            {"rock": "MineableRock_AsteroidRare_Zz_b", "kind": "ship", "tier": "Rare", "deposit": "Zzium (Ore)", "signature": 3500, "ores": [
                {"element": "xx_raw", "minPercent": 1, "maxPercent": 3, "probability": 1}]},
            {"rock": "MineableRock_AsteroidCommon_Yy", "kind": "ship", "tier": "Common", "deposit": "Yy (Ore)", "signature": 4200},
            {"rock": "MineableRock_SurfaceCommon_Yy", "kind": "ship", "tier": "Common", "deposit": "Yy (Ore)", "signature": 4200},
            {"rock": "MineableRock_SurfaceRare_Zz", "kind": "ship", "tier": "Rare", "deposit": "Zzium (Ore)", "signature": 1750},
            {"rock": "MineableRock_AsteroidCommon_Ice", "kind": "ship", "tier": "Common", "deposit": "@items_commodities_raw_yyice", "signature": 4300},
            {"rock": "MineableRock_FPS_Xx", "kind": "hand", "deposit": "Xxite", "signature": 3000},
            {"rock": "MineableRock_FPS_NoScan", "kind": "hand", "deposit": "Blocker"}
        ]}))
        .unwrap();
        let t = scan_table(&s);
        let sigs: Vec<f64> = t.iter().map(|r| r.signature).collect();
        assert_eq!(sigs, [1750.0, 3000.0, 3500.0, 4200.0, 4300.0]);
        assert_eq!(t[3].site, None, "asteroid and surface rocks share the row");
        assert_eq!(
            (t[0].site, t[2].site, t[1].site),
            (Some("surface"), Some("asteroid"), None)
        );
        assert_eq!(t[2].names, ["Zzium (Ore)"], "two rocks, one name");
        assert_eq!(t[4].names, ["Yyice"], "an unresolved key names its ore");
        // What the row's rocks can hold: the largest expected share first, no test ore.
        assert_eq!(t[2].holds, ["Zzium", "Yy", "Xx"]);
        assert_eq!((t[2].more_holds, t[0].holds.len()), (None, 0));
        // One rock, and a cluster: 7000 is two asteroid rocks or four surface ones.
        let (m, guess) = scan_lookup(&s, 4300.0);
        assert_eq!((m.len(), m[0].rocks, guess), (1, 1, false));
        let (m, guess) = scan_lookup(&s, 7000.0);
        let got: Vec<(u32, f64)> = m.iter().map(|x| (x.rocks, x.row.signature)).collect();
        assert_eq!((got, guess), (vec![(2, 3500.0), (4, 1750.0)], false));
        // Nothing adds up: the closest, with how far off.
        let (m, guess) = scan_lookup(&s, 4310.0);
        assert!(guess);
        assert_eq!(
            (m[0].row.signature, m[0].rocks, m[0].off),
            (4300.0, 1, Some(10.0))
        );
        assert!(scan_lookup(&MiningSpawns::default(), 4300.0).0.is_empty());
    }

    #[test]
    fn a_typo_names_the_closest_ore_and_another_word_names_none() {
        let mut s = spawns();
        s.rocks.push(MinedRock {
            rock: "MineableRock_Zz".into(),
            ores: [
                "gold_ore",
                "iron_ore",
                "ouratite_raw",
                "carinite",
                "laranite_raw",
            ]
            .iter()
            .map(|e| MinedOre {
                element: e.to_string(),
                ..Default::default()
            })
            .collect(),
            ..Default::default()
        });
        let names =
            |q: &str| -> Vec<String> { closest_ores(&s, q).into_iter().map(|g| g.name).collect() };
        assert_eq!(names("quantanium"), ["Quantainium"]);
        assert_eq!(names("Quantanium Ore"), ["Quantainium"]);
        assert_eq!(names("oratite"), ["Ouratite"]);
        assert_eq!(names("sadarix"), ["Sadaryx"]);
        // One letter from both: the one that starts as asked.
        assert_eq!(names("larinite"), ["Laranite", "Carinite"]);
        assert_eq!(names("caranite"), ["Carinite", "Laranite"]);
        let g = &closest_ores(&s, "quantanium")[0];
        assert_eq!((g.ore.as_str(), g.distance), ("quantainium_raw", 1));
        // The guess is a key where_mined answers.
        assert_eq!(where_mined(&s, &[], &g.ore)[0].name, "Quantainium");
        // Short names: a typo keeps the first letter, another word is no ore.
        assert_eq!(names("glod"), ["Gold"]);
        assert_eq!(names("golds"), ["Gold"]);
        assert!(names("irn ore").is_empty(), "under 4 letters");
        for q in [
            "cold",
            "bold",
            "golf",
            "golt",
            "icon",
            "ion",
            "FS-9 LMG",
            "Arrowhead",
            "quantum",
            "  ",
        ] {
            assert!(names(q).is_empty(), "{q}: {:?}", names(q));
        }
        // More than a typo away from every ore.
        assert!(names("pouchweed").is_empty());
        assert!(names("rrs_armor_sadarix_01").is_empty());
    }

    #[test]
    fn spot_only_ore_reports_its_area_and_place() {
        let areas = [
            area(
                "v3slotpreset_rockcracker",
                "Sadaryx minable",
                &[("mineablerock_fps_sadaryx", 1.0)],
            ),
            area("cave_x", "Loose", &[("crate", 3.0), ("other", 1.0)]),
        ];
        let r = where_mined(&spawns(), &areas, "Sadaryx");
        assert_eq!(r.len(), 1);
        let r = &r[0];
        assert_eq!(r.name, "Sadaryx");
        assert!(r.belts.is_empty());
        assert_eq!(r.spots.len(), 1);
        assert_eq!(r.spots[0].area, "v3slotpreset rockcracker");
        assert_eq!(r.spots[0].place.as_deref(), Some("Rock Cracker, Nyx"));
        assert_eq!(r.spots[0].configs, ["Sadaryx minable"]);
        assert_eq!(r.spots[0].rock, "MineableRock_FPS_Sadaryx");
        assert_eq!(r.spots[0].slot_share, 1.0);
    }

    #[test]
    fn an_ore_in_two_parts_of_a_rock_spawns_once_per_group() {
        // LIVE 4.10 Calliope: the legendary Quantainium rock lists Quantainium twice, so
        // oreSpawns has two rows for its one spawn entry (0.12012 each).
        let s: MiningSpawns = serde_json::from_value(serde_json::json!({
            "rocks": [
                {"rock": "Rock_Q", "kind": "ship",
                 "ores": [{"element": "quantainium_raw"}, {"element": "quantainium_raw"},
                          {"element": "beryl_raw"}]}
            ],
            "oreSpawns": [
                {"ore": "quantainium_raw", "location": "Stanton4a", "rock": "Rock_Q",
                 "kind": "ship", "spawnShare": 0.12012, "minPercent": 5.7, "maxPercent": 11.7},
                {"ore": "quantainium_raw", "location": "Stanton4a", "rock": "Rock_Q",
                 "kind": "ship", "spawnShare": 0.12012, "minPercent": 28.3, "maxPercent": 78.3},
                {"ore": "quantainium_raw", "location": "Stanton4a", "rock": "Rock_Q",
                 "kind": "ship", "spawnShare": 0.01, "minPercent": 5.7, "maxPercent": 11.7},
                {"ore": "quantainium_raw", "location": "Stanton4a", "rock": "Rock_Q",
                 "kind": "ship", "spawnShare": 0.01, "minPercent": 28.3, "maxPercent": 78.3},
                {"ore": "beryl_raw", "location": "Stanton4a", "rock": "Rock_Q",
                 "kind": "ship", "spawnShare": 0.12012}
            ]
        }))
        .unwrap();
        assert_eq!(ore_parts(&s, "rock_q", "quantainium_raw"), 2.0);
        assert_eq!(ore_parts(&s, "Rock_Q", "beryl_raw"), 1.0);
        assert_eq!(ore_parts(&s, "Rock_X", "beryl_raw"), 1.0);
        let r = where_mined(&s, &[], "Rock_Q");
        assert_eq!(r.len(), 2, "one report per ore, not per part");
        let b = &r[0].belts[0];
        assert!((b.spawn_share.unwrap() - 0.13012).abs() < 1e-12, "{b:?}");
        assert_eq!((b.min_percent, b.max_percent), (Some(5.7), Some(78.3)));
        assert_eq!(r[1].belts[0].spawn_share, Some(0.12012));
    }

    #[test]
    fn belts_most_common_first_and_shares() {
        let areas = [area(
            "cave_y",
            "FPS mineables",
            &[("mineablerock_asteroidrare_quantainium", 1.0), ("x", 3.0)],
        )];
        let r = &where_mined(&spawns(), &areas, "MineableRock_AsteroidRare_Quantainium");
        assert_eq!(r.len(), 2, "a rock names each of its ores");
        let q = &r[0];
        assert_eq!(q.ore, "quantainium_raw");
        assert_eq!(q.name, "Quantainium");
        assert_eq!(
            q.belts
                .iter()
                .map(|b| b.location.as_str())
                .collect::<Vec<_>>(),
            ["Pyro2", "Stanton1"]
        );
        assert!(
            (q.belts[1].spawn_share.unwrap() - 0.03).abs() < 1e-9,
            "groups add up"
        );
        assert_eq!(q.spots[0].slot_share, 0.25);
        assert_eq!(q.spots[0].place, None);
        assert_eq!(r[1].ore, "iron_ore");
        assert!(r[1].belts.is_empty());
    }

    /// A rock in several slots of one spawn config: the weights add up, and the spot says
    /// how many of the config's slots are its own.
    #[test]
    fn a_rock_in_several_slots_adds_up() {
        let s = spawns();
        let rock = where_mined(&s, &[], "sadaryx")[0].rocks[0].clone();
        let areas = [area(
            "cave_z",
            "FPS mineables",
            &[
                (&rock, 1.0),
                ("Other_Rock", 1.0),
                (&rock, 1.0),
                (&rock, 1.0),
            ],
        )];
        let spot = &where_mined(&s, &areas, "sadaryx")[0].spots[0];
        assert_eq!(spot.slot_share, 0.75);
        assert_eq!((spot.slots, spot.slots_total), (3, 4));
    }
}
