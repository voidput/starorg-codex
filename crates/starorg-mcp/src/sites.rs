//! Surface sites from StarOrg Lab's map (`lab.starorg.tools/map.html`), for the `site` tool:
//! what a settlement, outpost, cave or bunker is, where it stands, what it is built from, what
//! can be looted there and which board contracts can send a player to it.
//!
//! `data/lab-sites.json` is baked from the Lab's committed files by `scripts/build_mcp_sites.py`
//! (sites and regions of 26 bodies; loot, holders and contracts for Nyx I only). It is the Lab's
//! data of one LIVE build, not this computer's `Data.p4k`: every answer names that build. The
//! decoding follows the map's own code (`src/map/sites.ts`, `loot.ts`, `geo.ts`, `Details.tsx`,
//! `SiteLoot.tsx`), so the numbers are the ones the map shows. Pure: no file, network or game
//! access.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;

/// The baked data, read once.
pub static DATA: LazyLock<Data> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/lab-sites.json")).expect("the baked Lab sites")
});

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    pub lab: LabRef,
    /// The Lab's channel of the data (`live`).
    pub channel: String,
    pub sites_build: String,
    pub sites_extracted: String,
    pub loot_build: String,
    pub map_build: String,
    pub bodies: Vec<Body>,
}

/// The Lab commit the data was baked from.
#[derive(Debug, Deserialize)]
pub struct LabRef {
    #[serde(rename = "ref")]
    pub reference: String,
    pub commit: String,
    pub date: String,
}

#[derive(Debug, Deserialize)]
pub struct Body {
    /// The map's id (`Nyx1`).
    pub id: String,
    pub name: String,
    pub system: String,
    /// Metres: altitude is over it.
    pub radius: f64,
    /// `(name, biome)`.
    pub regions: Vec<(String, String)>,
    /// `(name or "", region index)`.
    pub clusters: Vec<(String, Option<usize>)>,
    /// Tile kinds: `(kind, nominal size in metres)`.
    pub tiles: Vec<(String, f64)>,
    #[serde(default)]
    pub loot: Option<Loot>,
    pub sites: Vec<Site>,
}

#[derive(Debug, Deserialize)]
pub struct Loot {
    pub factions: Vec<Faction>,
    pub configs: Vec<Config>,
    /// `(id, title, giver, scope)`.
    pub contracts: Vec<(String, String, String, String)>,
    /// Contract indexes; sites with the same contracts share one list.
    pub lists: Vec<Vec<usize>>,
}

#[derive(Debug, Deserialize)]
pub struct Faction {
    pub n: String,
    /// Default reaction to players (`Hostile`, `Neutral`).
    #[serde(default)]
    pub h: Option<String>,
}

/// One kind of loot slot.
#[derive(Debug, Deserialize)]
pub struct Config {
    pub n: String,
    /// Rarity.
    #[serde(default)]
    pub r: Option<String>,
    /// Chance a slot of this kind is filled, when under 1.
    #[serde(default)]
    pub p: Option<f64>,
    /// Items a slot picks one of: `[name, share 0..1, component type?, component size?]`.
    #[serde(default)]
    pub it: Vec<Value>,
    /// Kinds of item a container rolls from, most weight first.
    #[serde(default)]
    pub k: Vec<String>,
    /// The building all its slots are in.
    #[serde(default)]
    pub w: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Site {
    /// The map's short id; the place id is `s:<body>:<id>`.
    pub id: String,
    pub n: String,
    /// Category id ([`CATEGORIES`]).
    pub c: String,
    /// In the body's own frame (z = spin axis), metres.
    pub loc: [f64; 3],
    #[serde(default)]
    pub cl: Option<usize>,
    #[serde(default)]
    pub sz: Option<String>,
    #[serde(default)]
    pub hub: Option<u8>,
    /// Guild hall tiles.
    #[serde(default)]
    pub gh: Option<f64>,
    /// Armistice (green zone flags).
    #[serde(default)]
    pub az: Option<u8>,
    /// Largest landing pad, metres.
    #[serde(default)]
    pub pad: Option<f64>,
    /// Who holds an outlaw stash.
    #[serde(default)]
    pub fac: Option<String>,
    /// No name of its own (Probe, Campsite, ...).
    #[serde(default)]
    pub g: Option<u8>,
    /// Tiles: `(tile kind index, count)`.
    #[serde(default)]
    pub t: Vec<(usize, u32)>,
    /// Loot slots as `config, count` pairs; present when the loot file has the site.
    #[serde(default)]
    pub l: Option<Vec<usize>>,
    /// Holder: a faction index.
    #[serde(default)]
    pub f: Option<usize>,
    /// Contracts: a list index.
    #[serde(default)]
    pub m: Option<usize>,
}

/// The map's site categories: `(id, label, one of them)` (`sites.ts` `SITE_CATS`).
pub const CATEGORIES: &[(&str, &str, &str)] = &[
    ("hab", "Habitation", "Habitation"),
    ("logistics", "Logistics", "Logistics site"),
    ("mining", "Extraction", "Extraction site"),
    ("farm", "Farming", "Farm"),
    ("construction", "Construction", "Construction site"),
    ("science", "Research", "Research site"),
    ("survey", "Survey", "Survey site"),
    ("security", "Security posts", "Security post"),
    ("compound", "Compounds", "Compound"),
    ("cache", "Outlaw stashes", "Outlaw stash"),
    ("outpost", "Outposts", "Outpost"),
    ("bunker", "Bunkers", "Bunker"),
    ("derelict", "Derelicts", "Derelict"),
    ("facility", "Facilities", "Facility"),
    ("fob", "Abandoned bases", "Abandoned base"),
    ("platform", "Platforms", "Platform"),
    ("cave", "Caves", "Cave"),
    ("terraformer", "Terraformers", "Terraformer"),
    ("graveyard", "Ship graveyards", "Ship graveyard"),
    ("memorial", "Memorial", "Memorial"),
    ("meteorite", "Meteorite sites", "Meteorite site"),
    ("camp", "Campsites", "Campsite"),
    ("probe", "Probes", "Probe"),
    ("empty", "Unoccupied", "Unoccupied territory"),
];

/// What one site of a category is called; "Site" for one the map does not know.
pub fn kind_name(c: &str) -> &'static str {
    CATEGORIES
        .iter()
        .find(|(id, ..)| *id == c)
        .map_or("Site", |(.., one)| one)
}

/// A category by its id, its label or its name for one (`compound`, `Compounds`, `Compound`).
pub fn category(asked: &str) -> Option<&'static str> {
    let a = asked.trim();
    CATEGORIES
        .iter()
        .find(|(id, label, one)| [id, label, one].iter().any(|x| x.eq_ignore_ascii_case(a)))
        .map(|(id, ..)| *id)
        .or_else(|| a.eq_ignore_ascii_case("other").then_some("other"))
}

/// Categories with no loot slots on Nyx I, the one body the loot file covers: their missing
/// loot on another body is no gap worth a note.
const NO_LOOT_KINDS: &[&str] = &["empty", "probe", "meteorite", "memorial"];

/// The map's tile names (`sites.ts` `TILE_LABEL`); others read from their kind.
const TILE_LABELS: &[(&str, &str)] = &[
    ("guildhall", "Guild hall"),
    ("landing_pad", "Landing pad"),
    ("habitation", "Habitation"),
    ("depot", "Depot"),
    ("storage", "Storage"),
    ("logistics", "Logistics"),
    ("turret", "Turret"),
    ("watchtower", "Watchtower"),
    ("cover", "Cover"),
    ("perimeter", "Perimeter"),
    ("scrap", "Scrap"),
    ("maintenance", "Maintenance"),
    ("compound", "Compound"),
    ("extraction", "Extraction"),
    ("agriculture", "Agriculture"),
    ("communications", "Communications"),
    ("surveyance", "Surveyance"),
    ("campsite", "Campsite"),
    ("meteorite", "Meteorite"),
    ("cave_rock", "Cave (rock)"),
    ("cave_sand", "Cave (sand)"),
    ("creature_quasi", "Creature nest (quasi grazer)"),
    ("missingperson", "Missing person spot"),
    ("game_logic", "Mission area"),
    ("easteregg_nyx1_memorial", "Memorial"),
];

/// Ground clutter and markers, listed after the buildings (`sites.ts` `MINOR_TILES`).
const MINOR_TILES: &[&str] = &["cover", "perimeter", "scrap", "game_logic", "missingperson"];

fn tile_label(kind: &str) -> String {
    TILE_LABELS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or_else(|| kind.replace('_', " "), |(_, l)| (*l).to_string())
}

/// How far from its board a contract looks for a site (`loot.ts` `SCOPE_LABEL`).
fn scope_label(s: &str) -> &str {
    match s {
        "Cluster" => "same cluster",
        "Sector" => "same region",
        "PlanetaryBody" => "anywhere on the planet",
        "SolarSystem" => "anywhere in the system",
        other => other,
    }
}

/// The template size words.
fn size_name(sz: &str) -> Option<&'static str> {
    Some(match sz {
        "xs" => "extra small",
        "s" => "small",
        "m" => "medium",
        "l" => "large",
        "xl" => "extra large",
        _ => return None,
    })
}

// ---------------------------------------------------------------- finding

/// What a question asks for besides the words of the name.
#[derive(Debug, Default)]
pub struct Filter<'a> {
    pub body: Option<&'a str>,
    pub system: Option<&'a str>,
    /// A category id ([`category`]).
    pub kind: Option<&'a str>,
}

/// The bodies `asked` names: by exact name or id, else by every word of the name.
pub fn bodies_named<'d>(data: &'d Data, asked: &str) -> Vec<&'d Body> {
    let a = asked.trim();
    let exact: Vec<&Body> = data
        .bodies
        .iter()
        .filter(|b| b.name.eq_ignore_ascii_case(a) || b.id.eq_ignore_ascii_case(a))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let w = words(a);
    data.bodies
        .iter()
        .filter(|b| !w.is_empty() && w.iter().all(|x| word_in(&b.name, x)))
        .collect()
}

fn words(q: &str) -> Vec<String> {
    q.to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// A whole word of `name` (letters and digits), so `i` does not match `Pyro IV`.
fn word_in(name: &str, w: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|x| x == w)
}

/// A site id as asked: `s:Nyx1:4b6f7792ed` (the map's place id) or the bare `4b6f7792ed`, in
/// any case; the id comes back in lower case, as the data holds it.
fn as_id(q: &str) -> Option<(Option<&str>, String)> {
    let hex = |s: &str| (6..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit());
    let q = q.trim();
    if let Some(rest) = q
        .get(..2)
        .filter(|p| p.eq_ignore_ascii_case("s:"))
        .and(q.get(2..))
    {
        let (body, id) = rest.split_once(':')?;
        return hex(id).then(|| (Some(body), id.to_ascii_lowercase()));
    }
    hex(q).then(|| (None, q.to_ascii_lowercase()))
}

/// A site with the body it stands on.
pub type Hit<'d> = (&'d Body, &'d Site);

/// What a question found: the sites to answer, and how many more hold its words when one
/// site has exactly the name asked (it is answered alone).
#[derive(Debug, Default)]
pub struct Found<'d> {
    pub hits: Vec<Hit<'d>>,
    pub also_by_words: usize,
}

/// Sites for a question: by id; else the sites whose name holds every word, those named exactly
/// as asked first. One exact name is answered alone, with the others counted. Each part sorted
/// by name, body and id.
pub fn find<'d>(data: &'d Data, query: &str, f: &Filter<'_>) -> Found<'d> {
    let bodies: Vec<&Body> = match f.body {
        Some(b) => bodies_named(data, b),
        None => data.bodies.iter().collect(),
    };
    let pool = || {
        bodies
            .iter()
            .filter(|b| {
                f.system
                    .is_none_or(|s| b.system.eq_ignore_ascii_case(s.trim()))
            })
            .flat_map(|b| b.sites.iter().map(move |s| (*b, s)))
            .filter(|(_, s)| f.kind.is_none_or(|k| s.c == k))
    };
    let order: HashMap<&str, usize> = data
        .bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();
    let sort = |v: &mut Vec<(&Body, &Site)>| {
        v.sort_by(|a, b| {
            a.1.n
                .to_lowercase()
                .cmp(&b.1.n.to_lowercase())
                .then(order[a.0.id.as_str()].cmp(&order[b.0.id.as_str()]))
                .then(a.1.id.cmp(&b.1.id))
        })
    };
    if let Some((body, id)) = as_id(query) {
        let mut hits: Vec<(&Body, &Site)> = pool()
            .filter(|(b, s)| s.id == id && body.is_none_or(|x| x.eq_ignore_ascii_case(&b.id)))
            .collect();
        if !hits.is_empty() {
            sort(&mut hits);
            return Found {
                hits,
                also_by_words: 0,
            };
        }
    }
    let asked = query.trim();
    let w = words(query);
    let (mut exact, mut rest): (Vec<Hit>, Vec<Hit>) = pool()
        .filter(|(_, s)| {
            let n = s.n.to_lowercase();
            s.n.eq_ignore_ascii_case(asked)
                || (!w.is_empty() && w.iter().all(|x| n.contains(x.as_str())))
        })
        .partition(|(_, s)| s.n.eq_ignore_ascii_case(asked));
    sort(&mut exact);
    sort(&mut rest);
    if exact.len() == 1 {
        return Found {
            hits: exact,
            also_by_words: rest.len(),
        };
    }
    exact.extend(rest);
    Found {
        hits: exact,
        also_by_words: 0,
    }
}

// ---------------------------------------------------------------- answers

fn region_cluster<'d>(b: &'d Body, s: &Site) -> (Option<&'d (String, String)>, Option<&'d str>) {
    let cl = s.cl.and_then(|i| b.clusters.get(i));
    let region = cl.and_then(|c| c.1).and_then(|r| b.regions.get(r));
    let cluster = cl.map(|c| c.0.as_str()).filter(|n| !n.is_empty());
    (region, cluster)
}

/// The map's place id of a site.
pub fn place_id(b: &Body, s: &Site) -> String {
    format!("s:{}:{}", b.id, s.id)
}

/// One row of a list of matches.
pub fn row(b: &Body, s: &Site) -> Value {
    let (region, cluster) = region_cluster(b, s);
    let mut r = json!({"name": s.n, "kind": kind_name(&s.c), "body": b.name, "system": b.system});
    if let Some((n, _)) = region {
        r["region"] = json!(n);
    }
    if let Some(c) = cluster {
        r["cluster"] = json!(c);
    }
    r["id"] = json!(place_id(b, s));
    let (lat, lon, _) = lat_lon(s.loc, b.radius);
    r["latLong"] = json!(fmt_lat_lon(lat, lon));
    r
}

/// `Math.round`: halves go up.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A whole number as an integer (`100`, not `100.0`).
fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

fn round_to(x: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (x * f).round() / f
}

/// `geo.ts` `latLon`: latitude and longitude in degrees, altitude over `radius`.
pub fn lat_lon(local: [f64; 3], radius: f64) -> (f64, f64, f64) {
    let d = (local[0] * local[0] + local[1] * local[1] + local[2] * local[2]).sqrt();
    if d.is_nan() || d <= 0.0 {
        return (0.0, 0.0, -radius);
    }
    let lat = (local[2] / d).clamp(-1.0, 1.0).asin().to_degrees();
    let lon = local[1].atan2(local[0]).to_degrees();
    (lat, lon, d - radius)
}

/// `geo.ts` `fmtLatLon` with three decimals: `32.037° N 3.855° W`.
pub fn fmt_lat_lon(lat: f64, lon: f64) -> String {
    format!(
        "{:.3}° {} {:.3}° {}",
        lat.abs(),
        if lat >= 0.0 { "N" } else { "S" },
        lon.abs(),
        if lon >= 0.0 { "E" } else { "W" }
    )
}

fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `geo.ts` `fmtDist`: `384 m`, `1.2 km`, `12 km`, `1.25 Gm`.
pub fn fmt_dist(m: f64) -> String {
    if !m.is_finite() {
        return "—".into();
    }
    let a = m.abs();
    if a >= 1e9 {
        let p = if a >= 1e10 { 1 } else { 2 };
        format!("{:.p$} Gm", m / 1e9)
    } else if a >= 1e4 {
        format!("{} km", thousands(js_round(m / 1000.0) as i64))
    } else if a >= 1000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!("{} m", js_round(m) as i64)
    }
}

/// The site plan as the map counts it (`sites.ts` `tileSummary`): guild halls, then landing
/// pads, then other buildings, then clutter; larger first, then by kind.
fn plan(b: &Body, s: &Site) -> Option<Value> {
    let mut m: Vec<(&str, f64, u32)> = Vec::new();
    for &(i, n) in &s.t {
        let Some((kind, size)) = b.tiles.get(i) else {
            continue;
        };
        match m.iter_mut().find(|x| x.0 == kind && x.1 == *size) {
            Some(x) => x.2 += n,
            None => m.push((kind, *size, n)),
        }
    }
    if m.is_empty() {
        return None;
    }
    let rank = |k: &str| match k {
        "guildhall" => 0,
        "landing_pad" => 1,
        k if MINOR_TILES.contains(&k) => 3,
        _ => 2,
    };
    m.sort_by(|a, b| {
        rank(a.0)
            .cmp(&rank(b.0))
            .then(b.1.total_cmp(&a.1))
            .then(a.0.cmp(b.0))
    });
    let total: u32 = m.iter().map(|x| x.2).sum();
    let rows: Vec<Value> = m
        .iter()
        .map(|(k, size, n)| json!({"tile": tile_label(k), "sizeM": num(*size), "count": n}))
        .collect();
    Some(json!({"tiles": total, "rows": rows}))
}

/// An item of a pool: `(name, share, component type, component size)`.
fn item(v: &Value) -> Option<(&str, f64, Option<&str>, f64)> {
    let a = v.as_array()?;
    let share = a.get(1)?.as_f64().filter(|s| (0.0..=1.0).contains(s))?;
    Some((
        a.first()?.as_str()?,
        share,
        a.get(2).and_then(Value::as_str).filter(|t| !t.is_empty()),
        a.get(3).and_then(Value::as_f64).unwrap_or(0.0),
    ))
}

fn items(c: &Config) -> impl Iterator<Item = (&str, f64, Option<&str>, f64)> {
    c.it.iter().filter_map(item)
}

fn is_component(c: &Config) -> bool {
    items(c).any(|i| i.2.is_some())
}

/// A chance as the answer gives it: 0..1, four decimals.
fn chance(p: f64) -> f64 {
    round_to(p, 4)
}

/// A component pool: `(size, rarity, slots, building, rows)`.
type Pool<'c> = (f64, &'c str, usize, Option<&'c str>, Vec<Value>);

/// Ship component pools (`loot.ts` `componentPools`): small and common first; per component
/// the chance one slot of the pool holds it and that at least one slot does, each slot drawn
/// on its own.
fn component_slots(slots: &[(&Config, usize)]) -> Option<Value> {
    const ORDER: &[&str] = &["Common", "Uncommon", "Rare", "Legendary"];
    let mut pools: Vec<Pool> = slots
        .iter()
        .filter(|(c, _)| is_component(c))
        .map(|&(c, n)| {
            let fill = c.p.unwrap_or(1.0);
            let typed: Vec<_> = items(c).filter(|i| i.2.is_some()).collect();
            let rows = typed
                .iter()
                .map(|&(name, share, ty, _)| {
                    let per = fill * share;
                    json!({"name": name, "type": ty, "perSlot": chance(per),
                           "atLeastOne": chance(1.0 - (1.0 - per).powi(n as i32))})
                })
                .collect();
            let size = typed.first().map_or(0.0, |i| i.3);
            (size, c.r.as_deref().unwrap_or(""), n, c.w.as_deref(), rows)
        })
        .collect();
    if pools.is_empty() {
        return None;
    }
    let rank = |r: &str| ORDER.iter().position(|x| *x == r).map_or(-1, |i| i as i64);
    pools.sort_by(|a, b| a.0.total_cmp(&b.0).then(rank(a.1).cmp(&rank(b.1))));
    let total: usize = pools.iter().map(|p| p.2).sum();
    let common = pools[0].3.filter(|w| pools.iter().all(|p| p.3 == Some(*w)));
    let mut out = json!({"total": total});
    if let Some(w) = common {
        out["where"] = json!(w);
    }
    out["pools"] = pools
        .into_iter()
        .map(|(size, rarity, slots, w, rows)| {
            let mut p = json!({"size": num(size), "rarity": rarity, "slots": slots});
            if common.is_none()
                && let Some(w) = w
            {
                p["where"] = json!(w);
            }
            p["rows"] = json!(rows);
            p
        })
        .collect();
    Some(out)
}

/// What a slot that is no ship component is, as the map groups it (`loot.ts` `groupLabel`).
fn group_label(n: &str) -> String {
    let l = n.to_lowercase();
    if l.contains("dooraccesskeycard") {
        return "Door keycards".into();
    }
    if l.starts_with("weapons rack") {
        return "Weapon racks".into();
    }
    if l.starts_with("loose commodity") {
        return "Loose commodities".into();
    }
    match n.split(' ').next().unwrap_or("") {
        "Generic" => "Mixed containers",
        "Weapons" => "Weapon boxes",
        "Medical" => "Medical boxes",
        "Armour" => "Armour boxes",
        "Personal" => "Personal storage",
        "Food" => "Food boxes",
        "Repair" => "Repair boxes",
        "Mining" => "Mining boxes",
        "Salvageable" => "Ship debris to salvage",
        "Harvestables" => "Harvestable boxes",
        "Plant" => "Plants",
        _ => return n.to_string(),
    }
    .into()
}

/// Most kinds or items one group of other loot names before the rest are counted.
pub const MAX_CONTAINS: usize = 8;

/// Every slot that is no ship component, by what it is, most slots first (`loot.ts`
/// `lootGroups`): rarities with their slot counts; a fixed list of items with each one's chance
/// in a filled slot; a container with the kinds of item it rolls from (no chance: the loot
/// tables are filtered by rarity and faction on top).
fn other_loot(slots: &[(&Config, usize)]) -> Vec<Value> {
    struct G<'c> {
        label: String,
        n: usize,
        rarity: Vec<(&'c str, usize)>,
        has: Vec<(&'c str, f64)>,
        fixed: bool,
        p: Option<f64>,
    }
    let mut groups: Vec<G> = Vec::new();
    for &(c, n) in slots {
        if is_component(c) {
            continue;
        }
        let label = group_label(&c.n);
        let i = match groups.iter().position(|g| g.label == label) {
            Some(i) => i,
            None => {
                groups.push(G {
                    label,
                    n: 0,
                    rarity: Vec::new(),
                    has: Vec::new(),
                    fixed: items(c).next().is_some(),
                    p: c.p,
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        g.n += n;
        if let Some(r) = c.r.as_deref() {
            match g.rarity.iter_mut().find(|x| x.0 == r) {
                Some(x) => x.1 += n,
                None => g.rarity.push((r, n)),
            }
        }
        for (name, share, ..) in items(c) {
            match g.has.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.1 += share * n as f64,
                None => g.has.push((name, share * n as f64)),
            }
        }
        for k in &c.k {
            if !g.has.iter().any(|x| x.0 == k) {
                g.has.push((k, 0.0));
            }
        }
    }
    groups.sort_by(|a, b| {
        b.n.cmp(&a.n)
            .then(a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    groups
        .into_iter()
        .map(|mut g| {
            let n = g.n as f64;
            if g.fixed {
                g.has.sort_by(|a, b| (b.1 / n).total_cmp(&(a.1 / n)));
            }
            g.rarity.sort_by_key(|a| std::cmp::Reverse(a.1));
            let with_chance = g.fixed && g.has.len() > 1;
            let more = g.has.len().saturating_sub(MAX_CONTAINS);
            let has: Vec<Value> = g
                .has
                .iter()
                .take(MAX_CONTAINS)
                .map(|(name, w)| match (g.fixed, with_chance) {
                    (true, true) => json!({"name": name, "chance": chance(w / n)}),
                    (true, false) => json!({"name": name}),
                    (false, _) => json!(name),
                })
                .collect();
            let mut v = json!({"group": g.label, "slots": g.n});
            if let Some(p) = g.p {
                v["filled"] = json!(chance(p));
            }
            if !g.rarity.is_empty() {
                v["rarity"] = g
                    .rarity
                    .iter()
                    .map(|(r, k)| json!({"rarity": r, "slots": k}))
                    .collect();
            }
            v[if g.fixed { "items" } else { "kinds" }] = json!(has);
            if more > 0 {
                v["more"] = json!(more);
            }
            v
        })
        .collect()
}

/// Most mission rows a site lists before the rest are counted.
pub const MAX_MISSIONS: usize = 12;

/// One title of a giver: `(title, scopes, variants)`.
type TitleRow<'c> = (&'c str, Vec<&'c str>, usize);

/// Contracts that can pick the site (`loot.ts` `contractsByGiver`): givers with most titles
/// first, the same title in several variants one row.
fn missions(contracts: &[&(String, String, String, String)]) -> Option<Value> {
    let mut by: Vec<(&str, Vec<TitleRow>)> = Vec::new();
    for (_, title, giver, scope) in contracts {
        let g = if giver.is_empty() {
            "Notice boards and others"
        } else {
            giver.as_str()
        };
        let i = by.iter().position(|x| x.0 == g).unwrap_or_else(|| {
            by.push((g, Vec::new()));
            by.len() - 1
        });
        match by[i].1.iter_mut().find(|r| r.0 == title) {
            Some(r) => {
                r.2 += 1;
                if !r.1.contains(&scope.as_str()) {
                    r.1.push(scope);
                }
            }
            None => by[i].1.push((title, vec![scope], 1)),
        }
    }
    if by.is_empty() {
        return None;
    }
    for g in &mut by {
        g.1.sort_by_key(|r| r.0.to_lowercase());
    }
    by.sort_by(|a, b| {
        b.1.len()
            .cmp(&a.1.len())
            .then(a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    let rows: Vec<Value> = by
        .iter()
        .flat_map(|(giver, rows)| {
            rows.iter().map(move |(title, scopes, n)| {
                let scope: Vec<&str> = scopes.iter().map(|s| scope_label(s)).collect();
                let mut r = json!({"title": title, "giver": giver, "scope": scope.join(", ")});
                if *n > 1 {
                    r["variants"] = json!(n);
                }
                r
            })
        })
        .collect();
    let total = rows.len();
    let givers: Vec<Value> = by
        .iter()
        .map(|(giver, rows)| json!({"giver": giver, "contracts": rows.len()}))
        .collect();
    let mut out = json!({"total": total, "byGiver": givers, "rows": rows.into_iter().take(MAX_MISSIONS).collect::<Vec<_>>()});
    if total > MAX_MISSIONS {
        out["more"] = json!(total - MAX_MISSIONS);
    }
    Some(out)
}

/// The map link of a site (its "Copy link" on that view).
pub fn map_link(data: &Data, b: &Body, s: &Site) -> Option<String> {
    starorg_core::lab::site(&data.channel, &b.system, &b.id, &s.id)
}

/// A site in full: every fact the map's details panel shows for it.
pub fn record(data: &Data, b: &Body, s: &Site) -> Value {
    let mut o = Map::new();
    o.insert("name".into(), json!(s.n));
    o.insert("kind".into(), json!(kind_name(&s.c)));
    if let Some(sz) = s.sz.as_deref().and_then(size_name) {
        o.insert("size".into(), json!(sz));
    }
    o.insert("body".into(), json!(b.name));
    o.insert("system".into(), json!(b.system));
    let (region, cluster) = region_cluster(b, s);
    if let Some((n, biome)) = region {
        let mut r = json!({"name": n});
        if !biome.is_empty() {
            r["biome"] = json!(biome);
        }
        o.insert("region".into(), r);
    }
    if let Some(c) = cluster {
        o.insert("cluster".into(), json!(c));
    }
    let (lat, lon, alt) = lat_lon(s.loc, b.radius);
    o.insert(
        "position".into(),
        json!({
            "latitude": round_to(lat, 4),
            "longitude": round_to(lon, 4),
            "latLong": fmt_lat_lon(lat, lon),
            "altitudeM": num(js_round(alt)),
            "altitude": format!("{} over the mean radius", fmt_dist(alt)),
        }),
    );
    let loot = b.loot.as_ref();
    let holder = loot
        .zip(s.f)
        .and_then(|(l, f)| l.factions.get(f))
        .filter(|f| !f.n.is_empty());
    if let Some(f) = holder {
        let mut h = json!({"faction": f.n});
        match f.h.as_deref().filter(|h| !h.is_empty()) {
            Some(r) => {
                h["hostile"] = json!(r == "Hostile");
                h["defaultReaction"] = json!(r);
                h["shown"] = json!(format!("{} ({} by default)", f.n, r.to_lowercase()));
            }
            None => h["shown"] = json!(f.n),
        }
        o.insert("heldBy".into(), h);
    } else if let Some(fac) = s.fac.as_deref() {
        o.insert("heldBy".into(), json!({"faction": fac, "shown": fac}));
    }
    if s.hub.is_some() {
        o.insert("hub".into(), json!(true));
    }
    if s.gh.is_some() {
        o.insert("guildHall".into(), json!(true));
    }
    if s.az.is_some() {
        o.insert(
            "armistice".into(),
            json!("no weapons, melee, takedowns, self-destruct"),
        );
    }
    if let Some(p) = s.pad {
        o.insert("largestPadM".into(), num(p));
    }
    if let Some(p) = plan(b, s) {
        o.insert("plan".into(), p);
    }
    if let (Some(l), Some(pairs)) = (loot, s.l.as_ref()) {
        let slots: Vec<(&Config, usize)> = pairs
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|&[c, n]| Some((l.configs.get(c).filter(|c| !c.n.is_empty())?, n)))
            .filter(|(_, n)| *n > 0)
            .collect();
        if !slots.is_empty() {
            let mut lo = Map::new();
            lo.insert(
                "componentSlots".into(),
                component_slots(&slots).unwrap_or_else(|| json!({"total": 0})),
            );
            lo.insert("other".into(), json!(other_loot(&slots)));
            o.insert("loot".into(), Value::Object(lo));
        }
        let picked: Vec<&(String, String, String, String)> =
            s.m.and_then(|m| l.lists.get(m))
                .map(|list| {
                    list.iter()
                        .filter_map(|&i| l.contracts.get(i))
                        .filter(|c| !c.0.is_empty())
                        .collect()
                })
                .unwrap_or_default();
        if let Some(m) = missions(&picked) {
            o.insert("missions".into(), m);
        }
    }
    o.insert("id".into(), json!(place_id(b, s)));
    if let Some(m) = map_link(data, b, s) {
        o.insert("map".into(), json!(m));
    }
    Value::Object(o)
}

/// Why a site has no `loot`, when it is worth saying: its body is not in the loot file.
pub fn loot_gap(data: &Data, b: &Body, s: &Site) -> Option<String> {
    (b.loot.is_none() && !NO_LOOT_KINDS.contains(&s.c.as_str())).then(|| {
        let covered: Vec<&str> = data
            .bodies
            .iter()
            .filter(|b| b.loot.is_some())
            .map(|b| b.name.as_str())
            .collect();
        format!(
            "no loot or missions here: the Lab's loot data covers {} only, not {}",
            covered.join(", "),
            b.name
        )
    })
}

/// Where the data came from, for every answer.
pub fn source(data: &Data, with_loot: bool) -> Value {
    let mut v = json!({
        "from": "StarOrg Lab map (lab.starorg.tools), baked into this StarOrg Codex build",
        "channel": data.channel.to_uppercase(),
        "sitesBuild": data.sites_build,
    });
    if with_loot {
        v["lootBuild"] = json!(data.loot_build);
    }
    v["labCommit"] = json!(data.lab.commit.chars().take(10).collect::<String>());
    v["labDate"] = json!(data.lab.date);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_baked_data_reads() {
        let d = &*DATA;
        assert_eq!(d.channel, "live");
        assert!(d.bodies.len() >= 20, "{}", d.bodies.len());
        assert!(d.bodies.iter().any(|b| b.loot.is_some()));
        assert!(!d.lab.commit.is_empty() && !d.lab.reference.is_empty());
        assert!(!d.sites_extracted.is_empty() && !d.map_build.is_empty());
        // Every index points somewhere.
        for b in &d.bodies {
            for s in &b.sites {
                assert!(s.cl.is_none_or(|c| c < b.clusters.len()), "{}", s.n);
                assert!(s.t.iter().all(|t| t.0 < b.tiles.len()), "{}", s.n);
                assert_eq!(s.l.as_ref().map_or(0, |l| l.len() % 2), 0, "{}", s.n);
                assert!(map_link(d, b, s).is_some(), "{}", s.n);
            }
        }
    }

    #[test]
    fn distances_read_as_the_map_prints_them() {
        assert_eq!(fmt_dist(383.82), "384 m");
        assert_eq!(fmt_dist(-0.3), "0 m");
        assert_eq!(fmt_dist(1234.0), "1.2 km");
        assert_eq!(fmt_dist(1_234_567.0), "1,235 km");
        assert_eq!(fmt_dist(2.5e9), "2.50 Gm");
        assert_eq!(fmt_dist(f64::NAN), "—");
        assert_eq!(fmt_lat_lon(32.036_837, -3.854_819), "32.037° N 3.855° W");
        assert_eq!(fmt_lat_lon(-0.5, 120.0), "0.500° S 120.000° E");
    }

    #[test]
    fn ids_names_and_categories() {
        assert_eq!(
            as_id("s:Nyx1:4b6f7792ed"),
            Some((Some("Nyx1"), "4b6f7792ed".into()))
        );
        assert_eq!(as_id(" 4B6F7792ED "), Some((None, "4b6f7792ed".into())));
        assert_eq!(
            as_id("S:Nyx1:4b6f7792ed").map(|x| x.1),
            Some("4b6f7792ed".into())
        );
        assert_eq!(as_id("é:x"), None);
        assert_eq!(as_id("Sigma"), None);
        assert_eq!(as_id("s:Nyx1:zz"), None);
        assert_eq!(category("Compounds"), Some("compound"));
        assert_eq!(category("outlaw stash"), Some("cache"));
        assert_eq!(category("castle"), None);
        assert_eq!(kind_name("zz"), "Site");
        assert_eq!(tile_label("landing_pad"), "Landing pad");
        assert_eq!(tile_label("some_new_tile"), "some new tile");
        assert!(word_in("Nyx I", "i") && !word_in("Pyro IV", "i"));
    }
}
