//! What changed between two builds for the player's own ships and blueprints
//! (docs/plans/specs/patch-news.md).
//!
//! Old builds' game data goes when a new one is stored, so a small [`Summary`] of every ship
//! and blueprint is kept per build instead: [`File`], at most [`MAX_BUILDS`] of them per
//! channel. What the player owns is matched when the changes are asked for ([`File::report`]),
//! so nothing about the player is in the file. Nothing here extracts or downloads.

use crate::appdirs::AppDirs;
use crate::blueprints::{MANUAL_KEY, OwnedSet, finder, normalize};
use crate::dev::diff::{FieldChange, field_changes};
use crate::dev::sections::stats::{by_guid, stat};
use crate::enhance::format::{d1, d2, int};
use crate::enhance::stock_name;
use crate::fleet::catalog::Catalog;
use crate::ini::{StockIni, fold_key};
use crate::model::{
    GAMEDATA_SCHEMA, GameData, ItemIdentity, Loadout, LoadoutItem, Ship, is_placeholder_name,
};
use crate::{fsutil, gz};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Version of what a summary holds and how it is worked out. Bump it when a kept value
/// changes meaning: summaries of another version (or of a [`GAMEDATA_SCHEMA`] that gives other
/// values, see [`EARLIER_SCHEMA_FROM`]) are dropped, so an app update never shows as a change of
/// the game.
pub const FACTS: u32 = 2;
/// The oldest [`GAMEDATA_SCHEMA`] whose game data gives the same summary as today's for the
/// same build: summaries made from it on are kept ([`File::load`]), and a cache entry can stand in
/// as the build before (`cache::earlier_entry`). Schemas 12 and 13 only added values no summary reads (a
/// contract's ace chance; bombs, countermeasures and bomb rack figures). Raise it to the new
/// number with any schema bump that changes a value [`Summary::of`] reads.
pub const EARLIER_SCHEMA_FROM: u32 = 11;
/// Builds kept per channel.
pub const MAX_BUILDS: usize = 3;
/// Largest file kept per channel, compressed.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Never inflate a file past this.
const MAX_PLAIN: u64 = 96 * 1024 * 1024;
/// A shop price that moved by less than this (percent) is not a change.
const PRICE_NOISE: f64 = 1.0;

/// One build of one channel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// `4.10.200.58746`.
    pub build: String,
    /// Cache key of the game data it was made from: the same one is not summarised again.
    #[serde(default)]
    pub key: String,
    /// By folded hull id.
    #[serde(default)]
    ships: BTreeMap<String, ShipFacts>,
    /// By finder key (lower-case record id, else short name).
    #[serde(default)]
    blueprints: BTreeMap<String, BlueprintFacts>,
    /// Readable names of the loadout items, by lower-case record name.
    #[serde(default)]
    items: BTreeMap<String, String>,
    /// The build's contracts were read: `sources` say something.
    #[serde(default)]
    missions: bool,
    /// The build's recipes were read.
    #[serde(default)]
    recipes: bool,
    /// Shop prices were there while this build was current.
    #[serde(default)]
    prices: bool,
    /// The stamp of the shop prices file they came from (the app's: size and time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prices_from: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct ShipFacts {
    name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stats: BTreeMap<String, f64>,
    /// Stock items by lower-case record name, counted.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    loadout: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct BlueprintFacts {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grade: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stats: BTreeMap<String, f64>,
    /// By the mission's record id (two missions may share a title).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sources: BTreeMap<String, Source>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    recipe: Recipe,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
}

/// A mission that awards a blueprint.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Source {
    title: String,
    odds: String,
}

/// A recipe by slot; no order in it.
pub type Recipe = BTreeMap<String, Slot>;

/// What one slot of a recipe asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Record names and amounts: what is compared.
    pub id: String,
    /// The same, readable.
    pub text: String,
}

/// What a build's recipes and shop prices add to its summary, when they are read. By finder
/// key. `None`: not read, the summary keeps what it had.
#[derive(Debug, Clone, Default)]
pub struct Costs {
    pub recipes: Option<HashMap<String, Recipe>>,
    pub prices: Option<HashMap<String, f64>>,
    /// The stamp of the file `prices` came from: [`Summary::prices_from`].
    pub prices_from: Option<String>,
}

/// (key, label, unit) of every number a summary can hold, in the order they are shown.
const STATS: &[(&str, &str, Option<&str>)] = &[
    ("size", "Size", None),
    ("crew", "Crew", None),
    ("cargo", "Cargo", Some("SCU")),
    ("scu", "Cargo", Some("SCU")),
    ("scm", "SCM speed", Some("m/s")),
    ("maxSpeed", "Max speed", Some("m/s")),
    ("boost", "Boost speed", Some("m/s")),
    ("boostBack", "Boost speed backward", Some("m/s")),
    ("pitch", "Pitch", Some("deg/s")),
    ("yaw", "Yaw", Some("deg/s")),
    ("roll", "Roll", Some("deg/s")),
    ("dps", "DPS", None),
    ("alpha", "Damage per shot", None),
    ("damage", "Damage", None),
    ("range", "Range", Some("m")),
    ("speed", "Projectile speed", Some("m/s")),
    ("lock", "Lock range", Some("m")),
    ("lockTime", "Lock time", Some("s")),
    ("missileCount", "Missiles", None),
    ("missileDamage", "Missile damage", None),
    ("MaxShieldHealth", "Shield health", Some("HP")),
    ("MaxShieldRegen", "Shield regeneration", Some("HP/s")),
    ("armorHealth", "Armor health", Some("HP")),
    ("health", "Health", Some("HP")),
    ("powerOutput", "Power output", None),
    ("coolantOutput", "Cooling", None),
    ("power", "Power use", None),
    ("driveSpeed", "Quantum speed", Some("m/s")),
    ("fuel", "Hydrogen fuel", Some("SCU")),
    ("quantumFuel", "Quantum fuel", Some("SCU")),
    ("craft", "Craft time", Some("s")),
];

fn number(v: f64) -> String {
    if v.abs() >= 100.0 {
        d1(v)
    } else {
        let s = d2(v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn seconds(v: f64) -> String {
    let s = v.round().max(0.0) as u64;
    let parts = [(s / 3600, "h"), (s % 3600 / 60, "min"), (s % 60, "s")];
    let t: Vec<String> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, u)| format!("{n} {u}"))
        .collect();
    if t.is_empty() {
        format!("{} s", number(v))
    } else {
        t.join(" ")
    }
}

fn value_text(key: &str, v: f64, unit: Option<&str>) -> String {
    match unit {
        _ if key == "craft" => seconds(v),
        Some("m/s") if v.abs() >= 100_000.0 => format!("{} km/s", int(v / 1000.0)),
        Some(u) => format!("{} {u}", number(v)),
        None => number(v),
    }
}

fn kept(pairs: Vec<(&str, Option<f64>)>) -> BTreeMap<String, f64> {
    pairs
        .into_iter()
        .filter_map(|(k, v)| stat(k, "", v, None))
        .map(|s| (s.key, s.value))
        .collect()
}

fn ship_stats(s: &Ship) -> BTreeMap<String, f64> {
    let t = s.totals.clone().unwrap_or_default();
    let f = s.flight.clone().unwrap_or_default();
    kept(vec![
        ("size", s.size),
        ("crew", s.crew_size),
        ("cargo", t.cargo_scu),
        ("scm", f.scm_speed),
        ("maxSpeed", f.max_speed),
        ("boost", f.boost_speed_forward),
        ("boostBack", f.boost_speed_backward),
        ("pitch", f.pitch),
        ("yaw", f.yaw),
        ("roll", f.roll),
        ("dps", t.weapon_dps),
        ("missileCount", t.missiles),
        ("missileDamage", t.missile_damage),
        ("MaxShieldHealth", t.shield_health),
        ("MaxShieldRegen", t.shield_regen),
        ("armorHealth", t.armor_health),
        ("powerOutput", t.power_output),
        ("fuel", t.fuel),
        ("quantumFuel", t.quantum_fuel),
    ])
}

fn loadout_items(l: &Loadout) -> impl Iterator<Item = &LoadoutItem> {
    [
        &l.weapons,
        &l.missiles,
        &l.shields,
        &l.power_plants,
        &l.coolers,
        &l.quantum_drives,
        &l.quantum_enforcement,
        &l.jump_drives,
        &l.radars,
        &l.life_support,
        &l.countermeasures,
    ]
    .into_iter()
    .flatten()
}

/// The finder key of a blueprint record.
fn blueprint_key(id: &str, short: &str) -> String {
    if id.is_empty() { short } else { id }.to_ascii_lowercase()
}

/// Ship components, weapons and missiles by lower-case class name.
fn known_items(gd: &GameData) -> HashMap<String, &ItemIdentity> {
    gd.components
        .iter()
        .map(|c| &c.item)
        .chain(gd.weapons.iter().map(|w| &w.item))
        .chain(gd.missiles.iter().map(|m| &m.item))
        .map(|i| (i.short_name().to_ascii_lowercase(), i))
        .collect()
}

/// One shop row of the UEX item prices (player-reported): the game record id it names, else
/// the item's name, and what the shop asks.
#[derive(Debug, Clone, PartialEq)]
pub struct ShopRow<'a> {
    pub record: Option<&'a str>,
    pub name: Option<&'a str>,
    pub price: f64,
}

/// The cheapest shop price of the item each blueprint makes, by finder key: for [`Costs`].
/// A row is matched by its record id; a row without one by the item's readable name, when only
/// one blueprint makes an item of that name. A price of 0 or less is no offer.
pub fn cheapest_prices<'a>(
    gd: &GameData,
    stock: &StockIni,
    rows: impl IntoIterator<Item = ShopRow<'a>>,
) -> HashMap<String, f64> {
    let known = known_items(gd);
    let mut by_id: HashMap<String, Vec<String>> = HashMap::new();
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    for b in &gd.blueprints {
        let Some(item) = b
            .produces
            .as_deref()
            .and_then(|p| known.get(&p.to_ascii_lowercase()))
        else {
            continue;
        };
        let key = blueprint_key(&b.id, b.short_name());
        if !item.id.is_empty() {
            by_id
                .entry(item.id.to_ascii_lowercase())
                .or_default()
                .push(key.clone());
        }
        if let Some(n) = stock_name(stock, item.loc.name.as_deref()) {
            by_name.entry(normalize(n)).or_default().push(key);
        }
    }
    let mut out: HashMap<String, f64> = HashMap::new();
    for r in rows {
        if !(r.price.is_finite() && r.price > 0.0) {
            continue;
        }
        let keys = match r.record.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => by_id.get(&id.to_ascii_lowercase()),
            None => r
                .name
                .and_then(|n| by_name.get(&normalize(n)))
                .filter(|k| k.len() == 1),
        };
        for k in keys.into_iter().flatten() {
            let p = out.entry(k.clone()).or_insert(r.price);
            *p = p.min(r.price);
        }
    }
    out
}

impl Summary {
    /// The summary of a build's game data; recipes and prices come later ([`Self::add_costs`]).
    pub fn of(build: &str, key: &str, gd: &GameData, stock: &StockIni) -> Self {
        let mut out = Self {
            build: build.to_string(),
            key: key.to_string(),
            missions: !gd.contracts.is_empty(),
            ..Self::default()
        };
        let known = known_items(gd);
        for h in Catalog::build(gd, stock).hulls {
            if !h.flyable {
                continue;
            }
            let ship = h.record.as_deref().and_then(|r| gd.ship(r));
            let mut loadout: BTreeMap<String, f64> = BTreeMap::new();
            for i in ship
                .and_then(|s| s.loadout.as_ref())
                .into_iter()
                .flat_map(loadout_items)
            {
                let class = i.item.to_ascii_lowercase();
                let name = known
                    .get(&class)
                    .and_then(|i| stock_name(stock, i.loc.name.as_deref()));
                if let Some(n) = name {
                    out.items.insert(class.clone(), n.trim().to_string());
                }
                *loadout.entry(class).or_default() += i.count();
            }
            out.ships.insert(
                fold_key(&h.hull),
                ShipFacts {
                    name: h.name.trim().to_string(),
                    stats: ship.map(ship_stats).unwrap_or_default(),
                    loadout,
                },
            );
        }
        let numbers = by_guid(gd);
        let made: HashMap<String, (&str, Option<f64>)> = gd
            .blueprints
            .iter()
            .map(|b| {
                (
                    blueprint_key(&b.id, b.short_name()),
                    (
                        b.produces.as_deref().unwrap_or_default(),
                        b.tiers.first().and_then(|t| t.craft_time_seconds),
                    ),
                )
            })
            .collect();
        for c in finder::catalog(gd, stock, None) {
            let id = c.id.to_ascii_lowercase();
            let (produces, craft) = made.get(&id).copied().unwrap_or_default();
            let mut stats = kept(vec![("size", c.size.map(f64::from)), ("craft", craft)]);
            if let Some(v) = known
                .get(&produces.to_ascii_lowercase())
                .and_then(|i| numbers.get(&i.id.to_ascii_lowercase()))
            {
                stats.extend(v.iter().map(|s| (s.key.clone(), s.value)));
            }
            let sources = c
                .earn
                .unwrap_or_default()
                .into_iter()
                .map(|e| {
                    // Its contracts' smallest id: the same mission in every build.
                    let m = e.mission;
                    let id = m.contract_ids.0.iter().min().cloned();
                    let id = id.unwrap_or_else(|| m.record.clone());
                    let title = m.title.unwrap_or(m.record);
                    (
                        id,
                        Source {
                            title,
                            odds: e.odds,
                        },
                    )
                })
                .collect();
            out.blueprints.insert(
                id,
                BlueprintFacts {
                    name: c.name.trim().to_string(),
                    grade: c.grade,
                    stats,
                    sources,
                    ..BlueprintFacts::default()
                },
            );
        }
        out
    }

    /// Every blueprint's finder key: what [`Costs`] is asked for.
    pub fn blueprint_keys(&self) -> Vec<String> {
        self.blueprints.keys().cloned().collect()
    }

    pub fn has_recipes(&self) -> bool {
        self.recipes
    }

    /// The stamp of the shop prices file this build's prices came from.
    pub fn prices_from(&self) -> Option<&str> {
        self.prices_from.as_deref()
    }

    fn add_costs(&mut self, costs: Costs) {
        if let Some(mut r) = costs.recipes {
            self.recipes = true;
            for (k, b) in &mut self.blueprints {
                b.recipe = r.remove(k).unwrap_or_default();
            }
        }
        if let Some(p) = costs.prices {
            self.prices = true;
            self.prices_from = costs.prices_from;
            for (k, b) in &mut self.blueprints {
                b.price = p.get(k).copied();
            }
        }
    }

    /// The same game facts, whatever the build is called and shops ask.
    fn same_facts(&self, o: &Self) -> bool {
        let bare = |s: &Self| {
            let mut s = s.clone();
            s.build.clear();
            s.key.clear();
            s.prices = false;
            s.prices_from = None;
            s.blueprints.values_mut().for_each(|b| b.price = None);
            s
        };
        self.ships == o.ships
            && self.blueprints.len() == o.blueprints.len()
            && bare(self) == bare(o)
    }

    fn drop_sources(&mut self) {
        self.missions = false;
        for b in self.blueprints.values_mut() {
            b.sources.clear();
        }
    }
}

/// The summaries kept for one channel, the build read last at the end.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    /// [`FACTS`] and the game data schema the summaries were made with.
    facts: (u32, u32),
    builds: Vec<Summary>,
}

/// `<data>/patch-news/<install>-<CHANNEL>.json.gz`
pub fn path(dirs: &AppDirs, install: &str, channel: &str) -> PathBuf {
    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => c,
                _ => '_',
            })
            .collect()
    };
    dirs.data.join("patch-news").join(format!(
        "{}-{}.json.gz",
        safe(install),
        safe(&channel.to_ascii_uppercase())
    ))
}

impl File {
    /// What is kept; empty when there is none, it cannot be read, or it was made by other rules.
    pub fn load(path: &Path) -> Self {
        fsutil::read_limited(path, MAX_BYTES)
            .ok()
            .flatten()
            .and_then(|b| gz::decompress(&b, MAX_PLAIN).ok())
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|f| {
                let (facts, schema) = f.facts;
                facts == FACTS && (EARLIER_SCHEMA_FROM..=GAMEDATA_SCHEMA).contains(&schema)
            })
            .unwrap_or_default()
    }

    /// Write it. Past [`MAX_BYTES`] it is written without the missions, and refused when that
    /// is still too big.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.save_within(path, MAX_BYTES)
    }

    fn save_within(&self, path: &Path, max: u64) -> std::io::Result<()> {
        let pack = |f: &Self| -> std::io::Result<Vec<u8>> {
            gz::compress(&serde_json::to_vec(f).map_err(std::io::Error::other)?)
        };
        let mut bytes = pack(self)?;
        if bytes.len() as u64 > max {
            let mut small = self.clone();
            small.builds.iter_mut().for_each(Summary::drop_sources);
            bytes = pack(&small)?;
        }
        if bytes.len() as u64 > max {
            return Err(std::io::Error::other(format!(
                "the build summaries are larger than {max} bytes"
            )));
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        fsutil::write_atomic(path, &bytes)
    }

    pub fn get(&self, build: &str) -> Option<&Summary> {
        self.builds.iter().find(|s| s.build == build)
    }

    /// The summary of this very game data, wherever it is in the file.
    pub fn find(&self, build: &str, key: &str) -> Option<&Summary> {
        self.builds
            .iter()
            .find(|s| s.build == build && s.key == key)
    }

    /// The build read last.
    pub fn last(&self) -> Option<&Summary> {
        self.builds.last()
    }

    /// Whether this very game data is the last one noted.
    pub fn has(&self, build: &str, key: &str) -> bool {
        self.last()
            .is_some_and(|s| s.build == build && s.key == key)
    }

    /// Take a build in as the one read last. Read again, it keeps the recipes and prices it
    /// had. Past [`MAX_BUILDS`], a build equal to the one after it goes first, else the oldest.
    pub fn note(&mut self, mut s: Summary) {
        self.facts = (FACTS, GAMEDATA_SCHEMA);
        if let Some(i) = self.builds.iter().position(|b| b.build == s.build) {
            let old = self.builds.remove(i);
            s.recipes = old.recipes;
            s.prices = old.prices;
            s.prices_from = old.prices_from;
            for (k, b) in &mut s.blueprints {
                if let Some(o) = old.blueprints.get(k) {
                    b.recipe = o.recipe.clone();
                    b.price = o.price;
                }
            }
        }
        self.builds.push(s);
        self.trim();
    }

    /// Past [`MAX_BUILDS`], a build equal to the one after it goes first, else the oldest.
    fn trim(&mut self) {
        while self.builds.len() > MAX_BUILDS {
            let twin = (0..self.builds.len() - 1)
                .find(|&i| self.builds[i].same_facts(&self.builds[i + 1]));
            self.builds.remove(twin.unwrap_or(0));
        }
    }

    /// Whether a build other than `build` is kept: something to compare it with.
    pub fn has_other(&self, build: &str) -> bool {
        self.builds.iter().any(|s| s.build != build)
    }

    /// Take in a build that came before `than` (an older entry still in the game data cache):
    /// placed just before it, or last while `than` is not noted yet. `false` when it is `than`
    /// or already kept, which then stays as it is.
    pub fn note_earlier(&mut self, s: Summary, than: &str) -> bool {
        if s.build == than || self.get(&s.build).is_some() {
            return false;
        }
        self.facts = (FACTS, GAMEDATA_SCHEMA);
        let at = self
            .builds
            .iter()
            .position(|b| b.build == than)
            .unwrap_or(self.builds.len());
        self.builds.insert(at, s);
        self.trim();
        true
    }

    /// Add recipes and prices to a noted build. `true` when that changed something.
    pub fn add_costs(&mut self, build: &str, costs: Costs) -> bool {
        let Some(s) = self.builds.iter_mut().find(|s| s.build == build) else {
            return false;
        };
        let before = s.clone();
        s.add_costs(costs);
        *s != before
    }

    /// What changed in `build` for what the player owns, against the build read before it, or
    /// an earlier one when that one is the same for them (a price alone does not count).
    /// `None`: no earlier build is kept.
    pub fn report(&self, build: &str, owned: &Owned) -> Option<Report> {
        let at = self.builds.iter().position(|s| s.build == build)?;
        let to = &self.builds[at];
        let mut first = None;
        for from in self.builds[..at].iter().rev() {
            let r = compare(from, to, owned);
            if r.rows.iter().any(Row::beyond_price) {
                return Some(r);
            }
            first.get_or_insert(r);
        }
        first
    }
}

/// What the player owns, as the fleet and the blueprint store know it.
#[derive(Debug, Clone, Default)]
pub struct Owned {
    hulls: BTreeSet<String>,
    /// (ids in lower case, normalised name when it may match by name)
    blueprints: BTreeSet<(Vec<String>, Option<String>)>,
}

impl Owned {
    pub fn add_hull(&mut self, hull: &str) {
        self.hulls.insert(fold_key(hull));
    }

    /// The Blueprints page's rule: by matched id, else by a name only one blueprint has. A
    /// mark set by hand is about its one blueprint; an ambiguous import matches none.
    pub fn add_blueprints(&mut self, set: &OwnedSet) {
        for (key, e) in set.entries.iter().filter(|(_, e)| !e.ambiguous) {
            let by_hand = key.starts_with(MANUAL_KEY);
            self.blueprints.insert((
                e.ids.iter().map(|i| i.to_ascii_lowercase()).collect(),
                (!by_hand).then(|| normalize(&e.name)),
            ));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    Ship,
    Blueprint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RowState {
    Changed,
    /// Not in the earlier build.
    Added,
    /// Not in this build any more.
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Name,
    Stats,
    Loadout,
    Recipe,
    Sources,
    Price,
}

/// One changed value, readable. No `old`: it is new; no `new`: it is gone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub part: Part,
    pub label: String,
    pub old: Option<String>,
    pub new: Option<String>,
    /// Of the old value, for numbers.
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub what: What,
    /// Hull id (folded) or finder key.
    pub id: String,
    pub name: String,
    pub state: RowState,
    pub changes: Vec<Change>,
}

impl Row {
    fn beyond_price(&self) -> bool {
        self.state != RowState::Changed || self.changes.iter().any(|c| c.part != Part::Price)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub from: String,
    pub to: String,
    /// Ships, then blueprints, each by name.
    pub rows: Vec<Row>,
    /// How many of the player's ships and blueprints were looked at.
    pub ships: usize,
    pub blueprints: usize,
    /// What one of the two builds did not have read.
    pub not_compared: Vec<Part>,
}

fn json<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_default()
}

/// The dataset diff over two flat maps: (key, change). An empty map is no entry of its own.
fn diff<T: Serialize>(
    a: &BTreeMap<String, T>,
    b: &BTreeMap<String, T>,
) -> Vec<(String, FieldChange)> {
    field_changes(&json(a), &json(b))
        .into_iter()
        .filter_map(|c| {
            let key = c.path.strip_prefix('/')?;
            Some((key.replace("~1", "/").replace("~0", "~"), c))
        })
        .collect()
}

fn stat_changes(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> Vec<Change> {
    let changed: HashMap<String, FieldChange> = diff(a, b).into_iter().collect();
    STATS
        .iter()
        .filter_map(|(key, label, unit)| {
            let c = changed.get(*key)?;
            // A number only one build gives is unknown in the other, not a change.
            let old = value_text(key, c.old.as_ref()?.as_f64()?, *unit);
            let new = value_text(key, c.new.as_ref()?.as_f64()?, *unit);
            (old != new).then(|| Change {
                part: if *key == "craft" {
                    Part::Recipe
                } else {
                    Part::Stats
                },
                label: label.to_string(),
                old: Some(old),
                new: Some(new),
                percent: c.percent,
            })
        })
        .collect()
}

fn text_change(part: Part, label: &str, old: Option<&str>, new: Option<&str>) -> Change {
    Change {
        part,
        label: label.to_string(),
        old: old.map(str::to_string),
        new: new.map(str::to_string),
        percent: None,
    }
}

fn name_change(a: &str, b: &str) -> Option<Change> {
    let real = |s: &str| !is_placeholder_name(Some(s));
    (a != b && real(a) && real(b)).then(|| text_change(Part::Name, "Name", Some(a), Some(b)))
}

fn ship_changes(from: &Summary, to: &Summary, a: &ShipFacts, b: &ShipFacts) -> Vec<Change> {
    let mut out: Vec<Change> = name_change(&a.name, &b.name).into_iter().collect();
    out.extend(stat_changes(&a.stats, &b.stats));
    if !a.loadout.is_empty() && !b.loadout.is_empty() {
        let mut items: Vec<Change> = diff(&a.loadout, &b.loadout)
            .into_iter()
            .filter_map(|(class, c)| {
                let name = to.items.get(&class).or_else(|| from.items.get(&class))?;
                let count = |v: &Option<Value>| {
                    v.as_ref()
                        .and_then(Value::as_f64)
                        .map(|n| format!("{}x", number(n)))
                };
                Some(text_change(
                    Part::Loadout,
                    name,
                    count(&c.old).as_deref(),
                    count(&c.new).as_deref(),
                ))
            })
            .collect();
        items.sort_by(|x, y| x.label.cmp(&y.label));
        out.extend(items);
    }
    out
}

fn blueprint_changes(
    from: &Summary,
    to: &Summary,
    a: &BlueprintFacts,
    b: &BlueprintFacts,
) -> Vec<Change> {
    let mut out: Vec<Change> = name_change(&a.name, &b.name).into_iter().collect();
    if let (Some(x), Some(y)) = (&a.grade, &b.grade)
        && x != y
    {
        out.push(text_change(Part::Stats, "Grade", Some(x), Some(y)));
    }
    out.extend(stat_changes(&a.stats, &b.stats));
    if from.recipes && to.recipes && !a.recipe.is_empty() && !b.recipe.is_empty() {
        let ids = |r: &Recipe| -> BTreeMap<String, String> {
            r.iter().map(|(k, s)| (k.clone(), s.id.clone())).collect()
        };
        for (slot, _) in diff(&ids(&a.recipe), &ids(&b.recipe)) {
            let text = |r: &Recipe| r.get(&slot).map(|s| s.text.clone());
            out.push(text_change(
                Part::Recipe,
                &slot,
                text(&a.recipe).as_deref(),
                text(&b.recipe).as_deref(),
            ));
        }
    }
    if from.missions && to.missions {
        let ids: BTreeSet<&String> = a.sources.keys().chain(b.sources.keys()).collect();
        let mut sources: Vec<Change> = ids
            .into_iter()
            .filter_map(|id| {
                let (x, y) = (a.sources.get(id), b.sources.get(id));
                let (ox, oy) = (x.map(|s| s.odds.as_str()), y.map(|s| s.odds.as_str()));
                let title = &y.or(x)?.title;
                (ox != oy).then(|| text_change(Part::Sources, title, ox, oy))
            })
            .collect();
        sources.sort_by(|p, q| p.label.cmp(&q.label));
        out.extend(sources);
    }
    if let (Some(x), Some(y)) = (a.price, b.price)
        && x > 0.0
    {
        let percent = (y - x) / x * 100.0;
        if percent.abs() >= PRICE_NOISE {
            out.push(Change {
                percent: Some(percent),
                ..text_change(
                    Part::Price,
                    "Cheapest shop price",
                    Some(&format!("{} aUEC", int(x))),
                    Some(&format!("{} aUEC", int(y))),
                )
            });
        }
    }
    // By part; what the diff gave keeps its order inside one.
    out.sort_by_key(|c| c.part);
    out
}

/// Pairs of (key in `from`, key in `to`) of the player's blueprints, each once.
fn owned_pairs(from: &Summary, to: &Summary, owned: &Owned) -> BTreeSet<Pair> {
    type Names = HashMap<String, Option<String>>;
    let names = |s: &Summary| {
        let mut m: Names = HashMap::new();
        for (k, b) in &s.blueprints {
            m.entry(normalize(&b.name))
                .and_modify(|v| *v = None)
                .or_insert_with(|| Some(k.clone()));
        }
        m
    };
    let (from_names, to_names) = (names(from), names(to));
    let find = |s: &Summary, names: &Names, ids: &[String], name: &Option<String>| {
        ids.iter()
            .find(|i| s.blueprints.contains_key(*i))
            .cloned()
            .or_else(|| names.get(name.as_ref()?).cloned().flatten())
    };
    let mut out = BTreeSet::new();
    for (ids, name) in &owned.blueprints {
        let b = find(to, &to_names, ids, name);
        // The same record first: its name may have changed.
        let a = b
            .clone()
            .filter(|k| from.blueprints.contains_key(k))
            .or_else(|| find(from, &from_names, ids, name));
        // Gone under the name it is owned by, but the record is still there.
        let b = b.or_else(|| a.clone().filter(|k| to.blueprints.contains_key(k)));
        if a.is_some() || b.is_some() {
            out.insert((a, b));
        }
    }
    out
}

type Pair = (Option<String>, Option<String>);

fn compare(from: &Summary, to: &Summary, owned: &Owned) -> Report {
    let mut ships = 0;
    let mut rows = Vec::new();
    let mut put = |what, id: &str, old: Option<&str>, new: Option<&str>, changes: Vec<Change>| {
        let state = match (old, new) {
            (Some(_), Some(_)) if changes.is_empty() => return,
            (Some(_), Some(_)) => RowState::Changed,
            (None, Some(_)) => RowState::Added,
            _ => RowState::Removed,
        };
        rows.push(Row {
            what,
            id: id.to_string(),
            name: new.or(old).unwrap_or_default().to_string(),
            state,
            changes,
        });
    };
    for hull in &owned.hulls {
        let (a, b) = (from.ships.get(hull), to.ships.get(hull));
        if a.is_none() && b.is_none() {
            continue;
        }
        ships += 1;
        let changes = a
            .zip(b)
            .map(|(a, b)| ship_changes(from, to, a, b))
            .unwrap_or_default();
        put(
            What::Ship,
            hull,
            a.map(|s| s.name.as_str()),
            b.map(|s| s.name.as_str()),
            changes,
        );
    }
    let pairs = owned_pairs(from, to, owned);
    let mut seen = HashSet::new();
    for (ka, kb) in &pairs {
        let id = kb.as_ref().or(ka.as_ref()).cloned().unwrap_or_default();
        if !seen.insert(id.clone()) {
            continue;
        }
        let a = ka.as_ref().and_then(|k| from.blueprints.get(k));
        let b = kb.as_ref().and_then(|k| to.blueprints.get(k));
        let changes = a
            .zip(b)
            .map(|(a, b)| blueprint_changes(from, to, a, b))
            .unwrap_or_default();
        put(
            What::Blueprint,
            &id,
            a.map(|s| s.name.as_str()),
            b.map(|s| s.name.as_str()),
            changes,
        );
    }
    rows.sort_by_key(|r| (r.what == What::Blueprint, r.name.to_lowercase()));
    let mut not_compared = Vec::new();
    if !seen.is_empty() {
        for (part, missing) in [
            (Part::Recipe, !(from.recipes && to.recipes)),
            (Part::Sources, !(from.missions && to.missions)),
            // No prices at all: the player has no shop data, so nothing is missing.
            (Part::Price, from.prices != to.prices),
        ] {
            if missing {
                not_compared.push(part);
            }
        }
    }
    Report {
        from: from.build.clone(),
        to: to.build.clone(),
        rows,
        ships,
        blueprints: seen.len(),
        not_compared,
    }
}

#[cfg(test)]
#[path = "patch_news_tests.rs"]
mod tests;
