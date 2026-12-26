//! The app's Wikelo screen (ours): every trade Wikelo offers, and for one trade what to
//! bring, expanded through the crafting blueprints down to raw materials, with totals.
//!
//! Reads `game-wikelo-trades` (the trades, template and contract form), `game-blueprints`
//! (what a crafted hand-in costs, and the blueprint pools a trade awards),
//! `game-item-tags` (item names) and the string table (ship names, descriptions). Cached
//! data only: "Read game data" extracts it.
//!
//! What the files do not say is said, not guessed: a reward read from a trade's name is
//! marked as such, and when a blueprint a trade awards is granted is not stated.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The datasets the screen reads; the index is built again when one changes.
pub const DATASETS: &[&str] = &[
    "game-wikelo-trades",
    "game-blueprints",
    "game-item-tags",
    starorg_gamedata::strings::NAME,
];

/// How deep a crafted ingredient is expanded (a crafted part of a crafted part...).
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WikeloState {
    Ready,
    /// The trades are not cached for this build ("Read game data").
    Missing,
    /// They are cached, but this version of the app cannot use them (another version read
    /// them, say: `Store::refused`); reading the game data again fixes it.
    Outdated,
}

/// One trade in the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikeloSummary {
    /// Unique across the trades (a template GUID or a contract id).
    pub id: String,
    /// The trade's title in game, else a readable form of its record name.
    pub title: String,
    /// What you receive, by name ("Aegis Tiburon Wikelo War Special").
    pub rewards: Vec<String>,
    /// The rewards are read from the trade's name: the files name no reward item.
    pub reward_guessed: bool,
    /// `ship`, `vehicle`, `weapon`, `armour`, `item` or `favour` (what the reward is), for
    /// the list's groups; from the trade's category or its record name.
    pub kind: String,
    /// What you hand in, by name, with amounts ("11 × Metamaterial Test #173").
    pub hand_ins: Vec<String>,
    /// Some hand-in is crafted (a blueprint makes it).
    pub crafted: bool,
    /// How often one player can do it; `None`: no limit, or not stated.
    pub max_per_player: Option<u32>,
    /// `contract` for a trade read from the collector's contracts (5.0 adds most new trades
    /// this way), `template` otherwise.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikeloList {
    pub state: WikeloState,
    /// The build the data is of (`PTU 5.0.202.46035`).
    pub build: Option<String>,
    pub trades: Vec<WikeloSummary>,
}

/// An amount of one thing: an item (`unit` `x`) or a resource in SCU.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    /// Item class (lower case) or resource name.
    pub key: String,
    pub name: String,
    pub amount: f64,
    /// `x` (items) or `SCU` (a resource).
    pub unit: String,
    /// Lowest quality a crafting step asks for (resources only).
    pub min_quality: Option<f64>,
}

/// One thing to bring, and how it is made when a blueprint makes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Need {
    #[serde(flatten)]
    pub what: Amount,
    pub recipe: Option<Recipe>,
}

/// How a crafted need is made: its blueprint and the parts for the whole amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub blueprint: String,
    /// Crafts needed (the need's amount; one craft makes one).
    pub crafts: f64,
    /// Seconds for every craft together.
    pub seconds: Option<f64>,
    pub parts: Vec<Part>,
    /// The blueprint has more tiers than the first, which this shows.
    pub more_tiers: bool,
    /// Another blueprint also makes it (the first is shown).
    pub other_blueprints: usize,
}

/// One slot of a blueprint (`SUBSTRATE`, `LATTICE`): every option when `pick` equals their
/// number, else any `pick` of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub label: Option<String>,
    pub pick: usize,
    pub options: Vec<Need>,
}

/// A slot with a choice, in the totals: one line per option, for the whole trade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoiceTotal {
    /// The crafted thing the slot belongs to and the slot (`Metamaterial Test #188: LATTICE`).
    pub label: String,
    pub pick: usize,
    pub options: Vec<Amount>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// Raw materials every way of making it needs, summed.
    pub fixed: Vec<Amount>,
    /// Slots where you choose; their options are not in `fixed`.
    pub choices: Vec<ChoiceTotal>,
    /// Crafting time of every craft, seconds.
    pub craft_seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintAward {
    pub pool: String,
    /// The blueprints the pool holds, by name.
    pub blueprints: Vec<String>,
    pub chance: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepAward {
    pub faction: Option<String>,
    pub amount: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikeloDetail {
    pub state: WikeloState,
    pub build: Option<String>,
    /// `None` when the id is not a trade of this build.
    pub trade: Option<WikeloTrade>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikeloTrade {
    /// The list row of the trade (title, names of rewards and hand-ins).
    pub summary: WikeloSummary,
    /// Wikelo's text for the trade, as in game.
    pub description: Option<String>,
    pub rewards: Vec<Amount>,
    pub hand_ins: Vec<Need>,
    pub totals: Totals,
    pub blueprints: Vec<BlueprintAward>,
    pub reputation: Vec<RepAward>,
    /// The record it is read from (`ContractGenerator.TheCollector`, a template).
    pub record: Option<String>,
}

/// One trade as the `wikelo` tool reads it: the screen's names, plus what the screen leaves
/// out (the flagged trades, weights, what a name was read from).
#[derive(Debug, Clone, PartialEq)]
pub struct TradeFacts {
    pub id: String,
    /// The record's own name (`TheCollector_Vehicle_Tiburon`); two trades can share one.
    pub codename: String,
    pub title: String,
    /// As [`WikeloSummary::kind`].
    pub kind: String,
    /// Read from a contract's own hand-in list, not from a template.
    pub contract_trade: bool,
    /// Generator contracts that run it (debug names).
    pub contracts: Vec<String>,
    pub hand_ins: Vec<Amount>,
    pub rewards: Vec<RewardFact>,
    pub blueprints: Vec<BlueprintAward>,
    pub reputation: Vec<RepAward>,
    pub max_per_player: Option<u32>,
    /// The trade itself is flagged `notForRelease`.
    pub flagged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RewardFact {
    pub key: String,
    pub name: String,
    /// `item`, `ship` or `unresolved` (no name in the data: `name` is the class).
    pub kind: &'static str,
    pub amount: Option<f64>,
    pub weighting: Option<f64>,
    /// Read from the trade's name, not from a reward record.
    pub inferred: bool,
}

/// The Blueprints page's Plan materials (ours): each listed blueprint's recipe, for the app
/// to sum the raw materials (the same walk as a trade's crafted hand-ins).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanMaterials {
    /// `missing` while the channel's blueprints are not cached ("Read game data").
    pub state: WikeloState,
    pub build: Option<String>,
    pub blueprints: Vec<PlanCost>,
}

/// One listed blueprint: one craft of it, expanded down to raw materials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanCost {
    /// The finder key asked for: the lower-case record id, or the record short name of a
    /// blueprint without one.
    pub key: String,
    /// `None`: this build has no recipe for it (a name row, another channel's blueprint).
    pub need: Option<Need>,
}

/// The datasets the Plan materials read; the index is built again when one changes.
pub const PLAN_DATASETS: &[&str] = &[
    "game-blueprints",
    "game-item-tags",
    starorg_gamedata::strings::NAME,
];

// ---------------------------------------------------------------------------------------
// Inputs

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct TradeIn {
    id: Option<String>,
    name: String,
    record_name: Option<String>,
    category: Option<String>,
    source: Option<String>,
    title: Option<String>,
    description_key: Option<String>,
    /// `-1`: no limit.
    max_per_player: Option<i64>,
    not_for_release: bool,
    hand_ins: Vec<HandIn>,
    rewards: Vec<RewardIn>,
    reward_inferred: Option<String>,
    blueprint_rewards: Vec<PoolIn>,
    rep_rewards: Vec<RepIn>,
    /// Debug names of the generator contracts that run the trade.
    contracts: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct HandIn {
    amount: f64,
    item: String,
    kind: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RewardIn {
    item: String,
    amount: Option<f64>,
    /// The weight of the group the reward is in, when the contract has one.
    weighting: Option<f64>,
    /// `award`, or `inferred` (read from the trade's name).
    source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PoolIn {
    pool: String,
    chance: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RepIn {
    faction: Option<String>,
    amount: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct BlueprintIn {
    name: String,
    /// Record GUID: the blueprint finder's key (lower case).
    id: String,
    record_name: Option<String>,
    display_name: Option<String>,
    produces: Option<String>,
    tiers: Vec<TierIn>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct TierIn {
    craft_time_seconds: Option<f64>,
    costs: Vec<Value>,
}

/// One blueprint pool: its name and the blueprints (record short names) it holds.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PoolDef {
    name: String,
    blueprints: Vec<PoolEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PoolEntry {
    blueprint: String,
}

/// What the screen is built from, read once per build.
pub struct WikeloScreen {
    build: Option<String>,
    trades: Vec<TradeIn>,
    /// Trades flagged `notForRelease`: not on the screen; [`WikeloScreen::facts`] has them.
    flagged: Vec<TradeIn>,
    /// Blueprints by what they make (lower-case class).
    makes: HashMap<String, Vec<Arc<BlueprintIn>>>,
    /// Blueprints by finder key (lower-case record id, or record short name without one), for
    /// the Blueprints page's Plan materials; shares each blueprint with `makes`, no copy.
    by_id: HashMap<String, Arc<BlueprintIn>>,
    pools: HashMap<String, Vec<String>>,
    /// Item names by lower-case class.
    items: HashMap<String, String>,
    /// The string table, keys lower-cased (ship names, descriptions).
    strings: HashMap<String, String>,
}

fn field<T: for<'de> Deserialize<'de> + Default>(v: &Value, key: &str) -> T {
    v.get(key)
        .cloned()
        .and_then(|x| serde_json::from_value(x).ok())
        .unwrap_or_default()
}

impl WikeloScreen {
    /// Built from the datasets' JSON; any of the three besides the trades may be absent
    /// (names then fall back to the class, crafted hand-ins are not expanded).
    pub fn build(
        trades: &Value,
        blueprints: Option<&Value>,
        items: Option<&Value>,
        strings: Option<&Value>,
        build: Option<String>,
    ) -> Self {
        // Row by row: one row in a shape this does not read is left out, not the list.
        let trades: Vec<TradeIn> = trades
            .get("trades")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(|r| serde_json::from_value(r.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        let bps: Vec<BlueprintIn> = blueprints
            .map(|b| field(b, "blueprints"))
            .unwrap_or_default();
        let mut makes: HashMap<String, Vec<Arc<BlueprintIn>>> = HashMap::new();
        let mut blueprint_names = HashMap::new();
        for b in &bps {
            let short = b
                .record_name
                .as_deref()
                .and_then(|r| r.split_once('.').map(|x| x.1))
                .unwrap_or(&b.name)
                .to_string();
            blueprint_names.insert(
                short.to_lowercase(),
                b.display_name.clone().unwrap_or_else(|| b.name.clone()),
            );
        }
        let mut by_id = HashMap::new();
        for b in bps {
            let b = Arc::new(b);
            if !b.id.is_empty() {
                by_id.insert(b.id.to_lowercase(), Arc::clone(&b));
            }
            // The finder keys a blueprint without a GUID by its record short name.
            let short = b
                .record_name
                .as_deref()
                .and_then(|r| r.split_once('.').map(|x| x.1))
                .unwrap_or(&b.name)
                .to_lowercase();
            by_id.entry(short).or_insert_with(|| Arc::clone(&b));
            if let Some(p) = b.produces.clone() {
                makes.entry(p.to_lowercase()).or_default().push(b);
            }
        }
        let pool_defs: Vec<PoolDef> = blueprints
            .map(|b| field(b, "rewardPools"))
            .unwrap_or_default();
        let pools = pool_defs
            .into_iter()
            .map(|p| {
                let names = p
                    .blueprints
                    .iter()
                    .map(|e| {
                        blueprint_names
                            .get(&e.blueprint.to_lowercase())
                            .cloned()
                            .unwrap_or_else(|| e.blueprint.clone())
                    })
                    .collect();
                (p.name.to_lowercase(), names)
            })
            .collect();
        let mut item_names = HashMap::new();
        if let Some(rows) = items.and_then(|v| v.get("items")).and_then(Value::as_array) {
            for r in rows {
                if let (Some(c), Some(n)) = (
                    r.get("className").and_then(Value::as_str),
                    r.get("name").and_then(Value::as_str),
                ) && !n.is_empty()
                {
                    item_names
                        .entry(c.to_lowercase())
                        .or_insert_with(|| n.to_string());
                }
            }
        }
        let strings = strings
            .and_then(|v| v.get("strings"))
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        let k = k.strip_suffix(",P").unwrap_or(k).to_lowercase();
                        v.as_str().map(|v| (k, v.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (flagged, trades) = trades.into_iter().partition(|t| t.not_for_release);
        Self {
            build,
            trades,
            flagged,
            makes,
            by_id,
            pools,
            items: item_names,
            strings,
        }
    }

    fn string(&self, key: &str) -> Option<&str> {
        let k = key.strip_prefix('@').unwrap_or(key).to_lowercase();
        self.strings
            .get(&k)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// An item, ship or resource name: item-tags, else the ship's name in the strings
    /// (`vehicle_Name<Class>`), else a blueprint that makes it, else the class.
    fn name(&self, class: &str) -> String {
        self.known(class)
            .map_or_else(|| class.to_string(), |(n, _)| n)
    }

    /// The name of a class and what it is (`item` or `ship`); `None` when the data has no
    /// name for it.
    pub fn known(&self, class: &str) -> Option<(String, &'static str)> {
        let c = class.to_lowercase();
        if let Some(n) = self.items.get(&c) {
            return Some((n.clone(), "item"));
        }
        if let Some(n) = self.string(&format!("vehicle_Name{c}")) {
            return Some((n.to_string(), "ship"));
        }
        let b = self.makes.get(&c)?.first()?;
        Some((
            b.display_name.clone().unwrap_or_else(|| b.name.clone()),
            "item",
        ))
    }

    /// Every trade, the flagged ones too, for the `wikelo` tool.
    pub fn facts(&self) -> Vec<TradeFacts> {
        self.trades
            .iter()
            .chain(&self.flagged)
            .map(|t| {
                let row = self.summary(t);
                TradeFacts {
                    id: row.id,
                    codename: t.name.clone(),
                    title: row.title,
                    kind: row.kind,
                    contract_trade: row.source == "contract",
                    contracts: t.contracts.clone(),
                    hand_ins: t.hand_ins.iter().map(|h| self.amount(h)).collect(),
                    rewards: self.rewards(t),
                    blueprints: self.awards(t),
                    reputation: reputation(t),
                    max_per_player: row.max_per_player,
                    flagged: t.not_for_release,
                }
            })
            .collect()
    }

    /// Wikelo's text for a trade, its hand-ins expanded through their blueprints, and the
    /// raw totals; of any trade, the flagged ones too.
    pub fn expanded(&self, id: &str) -> Option<(Option<String>, Vec<Need>, Totals)> {
        let t = self
            .trades
            .iter()
            .chain(&self.flagged)
            .find(|t| Self::id(t) == id)?;
        let needs = self.needs(t);
        let totals = totals(&needs);
        Some((self.description(t), needs, totals))
    }

    fn amount(&self, h: &HandIn) -> Amount {
        let scu = h.kind.as_deref() == Some("resource");
        Amount {
            key: h.item.clone(),
            name: if scu {
                h.item.clone()
            } else {
                self.name(&h.item)
            },
            amount: h.amount,
            unit: if scu { "SCU" } else { "x" }.into(),
            min_quality: None,
        }
    }

    fn rewards(&self, t: &TradeIn) -> Vec<RewardFact> {
        if t.rewards.is_empty() {
            return t
                .reward_inferred
                .iter()
                .map(|n| RewardFact {
                    key: n.clone(),
                    name: n.clone(),
                    kind: "unresolved",
                    amount: None,
                    weighting: None,
                    inferred: true,
                })
                .collect();
        }
        t.rewards
            .iter()
            .map(|r| {
                let known = self.known(&r.item);
                RewardFact {
                    key: r.item.clone(),
                    kind: known.as_ref().map_or("unresolved", |(_, k)| k),
                    name: known.map_or_else(|| r.item.clone(), |(n, _)| n),
                    amount: r.amount,
                    weighting: r.weighting,
                    inferred: r.source.as_deref() == Some("inferred"),
                }
            })
            .collect()
    }

    fn awards(&self, t: &TradeIn) -> Vec<BlueprintAward> {
        t.blueprint_rewards
            .iter()
            .map(|p| BlueprintAward {
                blueprints: self
                    .pools
                    .get(&p.pool.to_lowercase())
                    .cloned()
                    .unwrap_or_default(),
                pool: p.pool.clone(),
                chance: p.chance,
            })
            .collect()
    }

    fn description(&self, t: &TradeIn) -> Option<String> {
        t.description_key
            .as_deref()
            .and_then(|k| self.string(k))
            .map(str::to_string)
    }

    fn needs(&self, t: &TradeIn) -> Vec<Need> {
        t.hand_ins
            .iter()
            .map(|h| {
                if h.kind.as_deref() == Some("resource") {
                    Need {
                        what: self.amount(h),
                        recipe: None,
                    }
                } else {
                    self.need(&h.item, h.amount, 0, &mut HashSet::new())
                }
            })
            .collect()
    }

    fn id(t: &TradeIn) -> String {
        t.id.clone().unwrap_or_else(|| t.name.clone())
    }

    fn summary(&self, t: &TradeIn) -> WikeloSummary {
        let rewards: Vec<String> = if t.rewards.is_empty() {
            t.reward_inferred.iter().cloned().collect()
        } else {
            t.rewards.iter().map(|r| self.name(&r.item)).collect()
        };
        let hand_ins = t
            .hand_ins
            .iter()
            .map(|h| {
                if h.kind.as_deref() == Some("resource") {
                    format!("{} SCU {}", num(h.amount), h.item)
                } else {
                    format!("{} × {}", num(h.amount), self.name(&h.item))
                }
            })
            .collect();
        WikeloSummary {
            id: Self::id(t),
            title: t
                .title
                .clone()
                .filter(|s| !s.is_empty() && !s.starts_with(['@', '<']))
                .unwrap_or_else(|| readable(&t.name)),
            reward_guessed: t.rewards.is_empty() && !rewards.is_empty(),
            rewards,
            kind: kind_of(t),
            crafted: t.hand_ins.iter().any(|h| {
                h.kind.as_deref() != Some("resource")
                    && self.makes.contains_key(&h.item.to_lowercase())
            }),
            hand_ins,
            max_per_player: t.max_per_player.and_then(|n| u32::try_from(n).ok()),
            source: t.source.clone().unwrap_or_else(|| "template".into()),
        }
    }

    pub fn list(&self) -> WikeloList {
        let mut trades: Vec<WikeloSummary> = self.trades.iter().map(|t| self.summary(t)).collect();
        trades.sort_by(|a, b| {
            kind_rank(&a.kind)
                .cmp(&kind_rank(&b.kind))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        WikeloList {
            state: WikeloState::Ready,
            build: self.build.clone(),
            trades,
        }
    }

    pub fn detail(&self, id: &str) -> WikeloDetail {
        let trade = self.trades.iter().find(|t| Self::id(t) == id).map(|t| {
            let hand_ins = self.needs(t);
            let totals = totals(&hand_ins);
            WikeloTrade {
                summary: self.summary(t),
                description: self.description(t),
                rewards: t
                    .rewards
                    .iter()
                    .map(|r| Amount {
                        key: r.item.clone(),
                        name: self.name(&r.item),
                        amount: r.amount.unwrap_or(1.0),
                        unit: "x".into(),
                        min_quality: None,
                    })
                    .collect(),
                hand_ins,
                totals,
                blueprints: self.awards(t),
                reputation: reputation(t),
                record: t.record_name.clone(),
            }
        });
        WikeloDetail {
            state: WikeloState::Ready,
            build: self.build.clone(),
            trade,
        }
    }

    /// `amount` of an item, with how it is crafted when a blueprint makes it.
    fn need(&self, class: &str, amount: f64, depth: usize, seen: &mut HashSet<String>) -> Need {
        let key = class.to_lowercase();
        let what = Amount {
            key: key.clone(),
            name: self.name(class),
            amount,
            unit: "x".into(),
            min_quality: None,
        };
        let recipe = (depth < MAX_DEPTH && seen.insert(key.clone()))
            .then(|| self.makes.get(&key))
            .flatten()
            .and_then(|bps| self.recipe(bps.first()?, bps.len() - 1, amount, depth, seen));
        seen.remove(&key);
        Need { what, recipe }
    }

    /// `crafts` crafts of blueprint `b` (its first tier); `others`: how many other
    /// blueprints make the same thing.
    fn recipe(
        &self,
        b: &BlueprintIn,
        others: usize,
        crafts: f64,
        depth: usize,
        seen: &mut HashSet<String>,
    ) -> Option<Recipe> {
        let tier = b.tiers.first()?;
        let parts = tier
            .costs
            .iter()
            .flat_map(|c| self.parts(c, None, crafts, depth, seen))
            .collect();
        Some(Recipe {
            blueprint: b.display_name.clone().unwrap_or_else(|| b.name.clone()),
            crafts,
            seconds: tier.craft_time_seconds.map(|s| s * crafts),
            parts,
            more_tiers: b.tiers.len() > 1,
            other_blueprints: others,
        })
    }

    /// One craft of the blueprint with record id `id` (any case), expanded like a crafted
    /// hand-in: what it makes, with this blueprint's recipe. `None` when this build has no
    /// such blueprint, or it has no tier.
    pub fn blueprint_need(&self, id: &str) -> Option<Need> {
        let b = self.by_id.get(&id.to_lowercase())?;
        let key = b.produces.as_deref().unwrap_or(&b.name).to_lowercase();
        let mut seen = HashSet::from([key.clone()]);
        let recipe = self.recipe(b, 0, 1.0, 0, &mut seen)?;
        Some(Need {
            what: Amount {
                key,
                name: b.display_name.clone().unwrap_or_else(|| b.name.clone()),
                amount: 1.0,
                unit: "x".into(),
                min_quality: None,
            },
            recipe: Some(recipe),
        })
    }

    /// The Blueprints page's Plan materials: one craft of each blueprint `keys` names
    /// (finder keys, record ids), in that order; a key this build has no recipe for has
    /// `need: None`.
    pub fn plan_materials(&self, keys: &[String]) -> PlanMaterials {
        PlanMaterials {
            state: WikeloState::Ready,
            build: self.build.clone(),
            blueprints: keys
                .iter()
                .map(|k| PlanCost {
                    key: k.clone(),
                    need: self.blueprint_need(k),
                })
                .collect(),
        }
    }

    /// A cost node for `crafts` crafts, as slots. A choice of all its options is spread
    /// into its options' slots (`ASPECTS` holding `SUBSTRATE`, `LATTICE`...); a choice of
    /// fewer is one slot with alternatives.
    fn parts(
        &self,
        node: &Value,
        label: Option<&str>,
        crafts: f64,
        depth: usize,
        seen: &mut HashSet<String>,
    ) -> Vec<Part> {
        let s = |k: &str| node.get(k).and_then(Value::as_str);
        let n = |k: &str| node.get(k).and_then(Value::as_f64);
        match s("kind") {
            Some("choice") => {
                let options: Vec<&Value> = node
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|v| v.iter().collect())
                    .unwrap_or_default();
                let pick = n("count").map_or(options.len(), |c| c as usize);
                let label = s("label").or(label);
                if pick >= options.len() {
                    options
                        .into_iter()
                        .flat_map(|o| self.parts(o, label, crafts, depth, seen))
                        .collect()
                } else {
                    let options = options
                        .into_iter()
                        .flat_map(|o| self.parts(o, None, crafts, depth, seen))
                        .flat_map(|p| p.options)
                        .collect();
                    vec![Part {
                        label: label.map(str::to_string),
                        pick,
                        options,
                    }]
                }
            }
            Some("resource") => {
                let name = s("resource").unwrap_or("?").to_string();
                vec![Part {
                    label: label.map(str::to_string),
                    pick: 1,
                    options: vec![Need {
                        what: Amount {
                            key: name.clone(),
                            name,
                            amount: n("scu").unwrap_or(0.0) * crafts,
                            unit: "SCU".into(),
                            min_quality: n("minQuality"),
                        },
                        recipe: None,
                    }],
                }]
            }
            Some("item") => {
                let class = s("item").unwrap_or("?");
                let per = n("quantity").unwrap_or(1.0);
                vec![Part {
                    label: label.map(str::to_string),
                    pick: 1,
                    options: vec![self.need(class, per * crafts, depth + 1, seen)],
                }]
            }
            _ => Vec::new(),
        }
    }
}

fn reputation(t: &TradeIn) -> Vec<RepAward> {
    t.rep_rewards
        .iter()
        .map(|r| RepAward {
            faction: r.faction.clone(),
            amount: r.amount,
        })
        .collect()
}

/// The raw materials of the needs: what a crafted need's slots ask for, summed; slots with
/// a choice listed apart.
pub fn totals(needs: &[Need]) -> Totals {
    let mut t = Totals {
        fixed: Vec::new(),
        choices: Vec::new(),
        craft_seconds: 0.0,
    };
    for n in needs {
        add_need(&mut t, n);
    }
    t.fixed.sort_by(|a, b| {
        (a.unit != "SCU")
            .cmp(&(b.unit != "SCU"))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    t
}

fn add_need(t: &mut Totals, n: &Need) {
    let Some(r) = &n.recipe else {
        add_amount(&mut t.fixed, &n.what);
        return;
    };
    t.craft_seconds += r.seconds.unwrap_or(0.0);
    for p in &r.parts {
        if p.pick >= p.options.len() {
            for o in &p.options {
                add_need(t, o);
            }
        } else {
            let label = match &p.label {
                Some(l) => format!("{}: {l}", n.what.name),
                None => n.what.name.clone(),
            };
            let options: Vec<Amount> = p.options.iter().map(|o| o.what.clone()).collect();
            match t
                .choices
                .iter_mut()
                .find(|c| c.label == label && c.pick == p.pick)
            {
                Some(c) => {
                    for o in options {
                        add_amount(&mut c.options, &o);
                    }
                }
                None => t.choices.push(ChoiceTotal {
                    label,
                    pick: p.pick,
                    options,
                }),
            }
        }
    }
}

fn add_amount(list: &mut Vec<Amount>, a: &Amount) {
    match list.iter_mut().find(|x| x.key == a.key && x.unit == a.unit) {
        Some(x) => {
            x.amount += a.amount;
            x.min_quality = match (x.min_quality, a.min_quality) {
                (Some(p), Some(q)) => Some(p.max(q)),
                (p, q) => p.or(q),
            };
        }
        None => list.push(a.clone()),
    }
}

/// `TheCollector_Vehicles_Fortune` -> `Vehicles Fortune`.
fn readable(name: &str) -> String {
    let n = name
        .strip_prefix("ItemResourceGathering_Recipe_TheCollector_")
        .or_else(|| name.strip_prefix("TheCollector_"))
        .unwrap_or(name);
    n.replace('_', " ").trim().to_string()
}

/// What the trade gives, for the list's groups.
fn kind_of(t: &TradeIn) -> String {
    let hay = format!(
        "{} {} {}",
        t.category.as_deref().unwrap_or(""),
        t.name,
        t.rewards.first().map_or("", |r| r.item.as_str())
    )
    .to_lowercase();
    let k = if hay.contains("favour") {
        "favour"
    } else if hay.contains("vehicle") || hay.contains("ship") || hay.contains("collector_milt") {
        "ship"
    } else if hay.contains("armour")
        || hay.contains("armor")
        || hay.contains("suit")
        || hay.contains("helmet")
    {
        "armour"
    } else if hay.contains("weapon")
        || hay.contains("rifle")
        || hay.contains("pistol")
        || hay.contains("lmg")
        || hay.contains("shotgun")
        || hay.contains("hmg")
    {
        "weapon"
    } else {
        "item"
    };
    k.to_string()
}

fn kind_rank(k: &str) -> u8 {
    match k {
        "ship" => 0,
        "weapon" => 1,
        "armour" => 2,
        "item" => 3,
        _ => 4,
    }
}

fn num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// `missing` turned "needs reading again" (the files are there but refused here).
pub fn outdated_list() -> WikeloList {
    WikeloList {
        state: WikeloState::Outdated,
        ..missing_list()
    }
}

pub fn outdated_plan_materials() -> PlanMaterials {
    PlanMaterials {
        state: WikeloState::Outdated,
        ..missing_plan_materials()
    }
}

pub fn outdated_detail() -> WikeloDetail {
    WikeloDetail {
        state: WikeloState::Outdated,
        ..missing_detail()
    }
}

/// The list while the trades are not cached.
pub fn missing_list() -> WikeloList {
    WikeloList {
        state: WikeloState::Missing,
        build: None,
        trades: Vec::new(),
    }
}

/// The Plan materials while the blueprints are not cached.
pub fn missing_plan_materials() -> PlanMaterials {
    PlanMaterials {
        state: WikeloState::Missing,
        build: None,
        blueprints: Vec::new(),
    }
}

pub fn missing_detail() -> WikeloDetail {
    WikeloDetail {
        state: WikeloState::Missing,
        build: None,
        trade: None,
    }
}

/// A small screen for the app's mock and the tests: the Tiburon trade of PTU 5.0.202.46035
/// cut down (two crafted materials, one with a choice of lattice), a resource trade, a
/// template trade whose reward is read from its name, and a test trade (hidden).
pub fn sample() -> WikeloScreen {
    use serde_json::json;
    let trades = json!({"trades": [
        {"id": "t-tib", "name": "TheCollector_Vehicle_Tiburon", "source": "contract",
         "recordName": "ContractGenerator.TheCollector", "title": "Tiburon? You want?",
         "descriptionKey": "TheCollector_Recipes_Desc_Tiburon", "maxPerPlayer": 1,
         "handIns": [{"amount": 11, "item": "carryable_2h_cy_collectormaterial_003"},
                     {"amount": 11, "item": "carryable_2h_cy_collectormaterial_006"}],
         "rewards": [{"item": "aegs_tiburon_collector_military", "amount": 1, "source": "award"}],
         "blueprintRewards": [{"pool": "BP_REWARD_CollectorMaterial_003", "chance": 1}],
         "repRewards": [{"faction": "FactionReputation_Wikelo", "amount": 30}]},
        {"id": "t-apollo", "name": "TheCollector_Vehicle_Apollo_Triage", "source": "contract",
         "handIns": [{"amount": 48, "item": "Savrilium", "kind": "resource"}]},
        {"id": "t-old", "name": "ItemResourceGathering_Recipe_TheCollector_Vehicles_Polaris",
         "category": "Vehicles", "rewardInferred": "Polaris",
         "handIns": [{"amount": 2, "item": "harvestable_pouchweed"}]},
        {"id": "t-test", "name": "CollectorBlueprintFlowTest", "notForRelease": true, "handIns": []}
    ]});
    let blueprints = json!({"blueprints": [
        {"name": "Metamaterial Test #173", "recordName": "CraftingBlueprintRecord.BP_CRAFT_M3", "id": "0000-M3",
         "displayName": "Metamaterial Test #173", "produces": "carryable_2h_cy_collectormaterial_003",
         "tiers": [{"craftTimeSeconds": 70, "costs": [{"kind": "choice", "count": 3, "label": "ASPECTS", "options": [
            {"kind": "choice", "count": 1, "label": "SUBSTRATE", "options": [{"kind": "resource", "resource": "Savrilium", "scu": 10, "minQuality": 600}]},
            {"kind": "choice", "count": 1, "label": "LATTICE", "options": [{"kind": "resource", "resource": "Widow", "scu": 8}]},
            {"kind": "choice", "count": 1, "label": "FILAMENT COATING", "options": [{"kind": "item", "item": "harvestable_pouchweed", "quantity": 4}]}]}]}]},
        {"name": "Metamaterial Test #188", "recordName": "CraftingBlueprintRecord.BP_CRAFT_M6", "id": "0000-M6",
         "displayName": "Metamaterial Test #188", "produces": "carryable_2h_cy_collectormaterial_006",
         "tiers": [{"craftTimeSeconds": 70, "costs": [{"kind": "choice", "count": 2, "label": "ASPECTS", "options": [
            {"kind": "choice", "count": 1, "label": "SUBSTRATE", "options": [{"kind": "item", "item": "harvestable_mineral_1h_carinitepure", "quantity": 1}]},
            {"kind": "choice", "count": 1, "label": "LATTICE", "options": [
                {"kind": "resource", "resource": "Elespo", "scu": 4},
                {"kind": "item", "item": "carryable_tbo_creature_trophy_vlkapexfang", "quantity": 4}]}]}]}]}
    ], "rewardPools": [{"name": "BP_REWARD_CollectorMaterial_003", "blueprints": [{"blueprint": "BP_CRAFT_M3", "weight": 1}]}]});
    let items = json!({"items": [
        {"className": "harvestable_pouchweed", "name": "Pouchweed"},
        {"className": "harvestable_mineral_1h_carinitepure", "name": "Carinite (Pure)"},
        {"className": "carryable_tbo_creature_trophy_vlkapexfang", "name": "Valakkar Fang (Apex)"},
        {"className": "carryable_2h_cy_collectormaterial_003", "name": "Metamaterial Test #173"}
    ]});
    let strings = json!({"strings": {
        "vehicle_NameAEGS_Tiburon_Collector_Military": "Aegis Tiburon Wikelo War Special",
        "TheCollector_Recipes_Desc_Tiburon": "Very big gun."
    }});
    WikeloScreen::build(
        &trades,
        Some(&blueprints),
        Some(&items),
        Some(&strings),
        Some("PTU 5.0".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> WikeloScreen {
        sample()
    }

    #[test]
    fn the_list_names_rewards_and_hand_ins_and_hides_test_trades() {
        let l = screen().list();
        assert_eq!(l.state, WikeloState::Ready);
        let ids: Vec<&str> = l.trades.iter().map(|t| t.id.as_str()).collect();
        assert!(!ids.contains(&"t-test"), "not for release");
        let tib = l.trades.iter().find(|t| t.id == "t-tib").unwrap();
        assert_eq!(tib.title, "Tiburon? You want?");
        assert_eq!(tib.rewards, ["Aegis Tiburon Wikelo War Special"]);
        assert!(!tib.reward_guessed && tib.crafted);
        assert_eq!(tib.kind, "ship");
        assert_eq!(
            tib.hand_ins,
            ["11 × Metamaterial Test #173", "11 × Metamaterial Test #188"]
        );
        assert_eq!(
            (tib.max_per_player, tib.source.as_str()),
            (Some(1), "contract")
        );
        let apollo = l.trades.iter().find(|t| t.id == "t-apollo").unwrap();
        assert_eq!(apollo.hand_ins, ["48 SCU Savrilium"]);
        let old = l.trades.iter().find(|t| t.id == "t-old").unwrap();
        assert_eq!(
            (old.rewards.clone(), old.reward_guessed),
            (vec!["Polaris".to_string()], true)
        );
        assert_eq!(old.title, "Vehicles Polaris");
        assert_eq!(old.source, "template");
    }

    #[test]
    fn plan_materials_expand_one_craft_of_each_listed_blueprint() {
        let s = screen();
        let p = s.plan_materials(&["0000-m3".into(), "0000-m6".into(), "name:nothing".into()]);
        assert_eq!(p.state, WikeloState::Ready);
        assert_eq!(p.build.as_deref(), Some("PTU 5.0"));
        let keys: Vec<&str> = p.blueprints.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(keys, ["0000-m3", "0000-m6", "name:nothing"]);
        assert!(p.blueprints[2].need.is_none(), "no such blueprint");
        let m3 = p.blueprints[0].need.as_ref().unwrap();
        assert_eq!(
            (m3.what.name.as_str(), m3.what.key.as_str(), m3.what.amount),
            (
                "Metamaterial Test #173",
                "carryable_2h_cy_collectormaterial_003",
                1.0
            )
        );
        let r = m3.recipe.as_ref().unwrap();
        assert_eq!(
            (r.crafts, r.seconds, r.other_blueprints),
            (1.0, Some(70.0), 0)
        );
        // The same walk as a trade's hand-in, for one craft: 10 SCU Savrilium, not 110.
        let t = totals(std::slice::from_ref(m3));
        let sav = t.fixed.iter().find(|a| a.key == "Savrilium").unwrap();
        assert_eq!((sav.amount, sav.min_quality), (10.0, Some(600.0)));
        // A slot with a choice stays a choice.
        let m6 = p.blueprints[1].need.as_ref().unwrap();
        let lattice = &m6.recipe.as_ref().unwrap().parts[1];
        assert_eq!((lattice.pick, lattice.options.len()), (1, 2));
        assert_eq!(missing_plan_materials().state, WikeloState::Missing);
    }

    #[test]
    fn plan_index_shares_the_blueprints_and_keys_by_short_name_too() {
        let s = screen();
        // One blueprint, no copy: the record id, the short name and `makes` hold the same one.
        let by_guid = &s.by_id["0000-m3"];
        assert!(Arc::ptr_eq(by_guid, &s.by_id["bp_craft_m3"]));
        assert!(Arc::ptr_eq(
            by_guid,
            &s.makes["carryable_2h_cy_collectormaterial_003"][0]
        ));
        // The finder's key for a blueprint without a record id is its record short name.
        let p = s.plan_materials(&["BP_CRAFT_M6".into()]);
        let m6 = p.blueprints[0].need.as_ref().expect("keyed by short name");
        assert_eq!(m6.what.name, "Metamaterial Test #188");
    }

    #[test]
    fn a_trade_expands_to_raw_materials_with_totals() {
        let d = screen().detail("t-tib");
        let t = d.trade.unwrap();
        assert_eq!(t.description.as_deref(), Some("Very big gun."));
        assert_eq!(t.rewards[0].name, "Aegis Tiburon Wikelo War Special");
        assert_eq!(t.blueprints[0].blueprints, ["Metamaterial Test #173"]);
        let m3 = t.hand_ins[0].recipe.as_ref().unwrap();
        assert_eq!((m3.crafts, m3.seconds), (11.0, Some(770.0)));
        assert_eq!(m3.parts.len(), 3);
        assert_eq!(m3.parts[0].label.as_deref(), Some("SUBSTRATE"));
        assert_eq!(m3.parts[0].options[0].what.amount, 110.0);
        let fixed: Vec<(&str, f64, &str, Option<f64>)> = t
            .totals
            .fixed
            .iter()
            .map(|a| (a.name.as_str(), a.amount, a.unit.as_str(), a.min_quality))
            .collect();
        assert_eq!(
            fixed,
            [
                ("Savrilium", 110.0, "SCU", Some(600.0)),
                ("Widow", 88.0, "SCU", None),
                ("Carinite (Pure)", 11.0, "x", None),
                ("Pouchweed", 44.0, "x", None),
            ]
        );
        assert_eq!(t.totals.choices.len(), 1);
        let c = &t.totals.choices[0];
        assert_eq!(
            (c.label.as_str(), c.pick),
            ("Metamaterial Test #188: LATTICE", 1)
        );
        let opts: Vec<(&str, f64)> = c
            .options
            .iter()
            .map(|o| (o.name.as_str(), o.amount))
            .collect();
        assert_eq!(opts, [("Elespo", 44.0), ("Valakkar Fang (Apex)", 44.0)]);
        assert_eq!(t.totals.craft_seconds, 1540.0);
        assert!(screen().detail("nope").trade.is_none());
    }
}

/// The real Tiburon trade on PTU 5.0.202.46035, from data extracted by hand into a folder
/// (`STARORG_WIKELO_DIR` holding game-wikelo-trades.json, game-blueprints.json,
/// game-item-tags.json, game-strings-english.json). Prints the trade; checks the totals.
#[cfg(test)]
mod real {
    use super::*;

    #[test]
    #[ignore = "needs STARORG_WIKELO_DIR with PTU 5.0 datasets"]
    fn tiburon_on_ptu() {
        let dir = std::path::PathBuf::from(std::env::var("STARORG_WIKELO_DIR").unwrap());
        let read = |n: &str| -> Option<Value> {
            serde_json::from_slice(&std::fs::read(dir.join(format!("{n}.json"))).ok()?).ok()
        };
        let s = WikeloScreen::build(
            &read("game-wikelo-trades").unwrap(),
            read("game-blueprints").as_ref(),
            read("game-item-tags").as_ref(),
            read("game-strings-english").as_ref(),
            None,
        );
        let l = s.list();
        println!("{} trades", l.trades.len());
        let tib = l
            .trades
            .iter()
            .find(|t| t.title == "Tiburon? You want?")
            .unwrap();
        let t = s.detail(&tib.id).trade.unwrap();
        println!("{}", serde_json::to_string_pretty(&t.totals).unwrap());
        assert_eq!(t.rewards[0].name, "Aegis Tiburon Wikelo War Special");
        let get = |n: &str| {
            t.totals
                .fixed
                .iter()
                .find(|a| a.name == n)
                .map(|a| a.amount)
        };
        assert_eq!(get("Savrilium"), Some(110.0));
        assert_eq!(get("Widow"), Some(88.0));
        assert_eq!(get("Pouchweed"), Some(44.0));
        assert_eq!(get("Carinite (Pure)"), Some(11.0));
    }
}
