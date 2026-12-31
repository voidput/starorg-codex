//! The read-only tools: definitions (name, description, input schema) and their answers.
//!
//! Every tool takes an optional `channel` (default: the app's default channel, else LIVE)
//! and answers compact JSON. Lists are paginated: `limit` (default 10, at most 50) and an
//! opaque `cursor` from the previous page's `nextCursor`.
//!
//! | Tool | Datasets it loads |
//! |---|---|
//! | `search` | `game-search-index` (from item-tags + ships) + ship-components |
//! | `item` | item-tags; ships, or the detail dataset of the item's type (FPS weapons: game-weapons joined with fps-weapons); blueprints for `crafted` |
//! | `where_to_buy` | item-tags + the user's UEX files, if any |
//! | `shop_inventory` | the user's UEX files; item-tags (+ ship-components) to name and link rows |
//! | `where_found` | item-tags, loot, item-sources; mining-spawns and bodies for a harvestable |
//! | `where_mined` | mining-spawns, item-sources, commodities; bodies for a harvestable |
//!
//! `game-item-tags` lists only the ship weapons and components that carry loot tags (7 of
//! 241 ship guns on LIVE 4.10), so a name it does not hold is looked up in
//! `game-ship-components` too (see [`Ctx::extra_items`]). A name matched only by fuzzy
//! ranking (a typo, or no such item) is answered with an `inexact` object: what was asked,
//! what was used, and the next closest names.
//! | `how_to_obtain` | item-tags, loot, item-sources, blueprints, wikelo-trades, UEX; the owned-blueprint store; mining-spawns and bodies for a harvestable |
//! | `blueprint` | blueprints, item-tags, commodities, refining; loot and item-sources when an item is among the materials; the owned-blueprint store |
//! | `wikelo` | wikelo-trades, blueprints, item-tags, strings-english, contracts, reputation; loot and item-sources for one trade |
//! | `mission` | missions, blueprints, item-sources |
//! | `compare` | as `item`, per compared key |
//! | `string` | strings-english; the channel's applied `global.ini` |
//! | `diff` | one dataset, in two channels or two cached builds |
//! | `status` | none (what is cached, memory) |
//! | `site` | none: StarOrg Lab's surface sites, baked into the crate ([`crate::sites`]) |

use crate::designs::wait::Waiting;
use crate::owned;

#[path = "tools_more.rs"]
mod more;
#[path = "tools_recipes.rs"]
mod recipes;
use crate::shops::{ShopCategory, ShopDirectory, ShopIndex, ShopItems, index_from_files};
use crate::sources::{
    MAX_CONTAINERS, MAX_SHOPS, MAX_TABLES, SellSources, buy_sources, loot_sources, sell_sources,
};
use crate::store::{ChannelSource, Store, ToolError, ToolResult, tool_err};
use serde::Serialize;
use serde_json::{Map, Value, json};
use starorg_core::ini::StockIni;
use starorg_gamedata::query::bodies::GameBodies;
use starorg_gamedata::query::fuzzy::{self, Entry, EntryKind};
use starorg_gamedata::query::mined::{
    MinedReport, MiningSpawns, closest_ores, scan_lookup, scan_table, where_mined as mined_query,
};
use starorg_gamedata::query::obtain::{
    BlueprintLike, Datasets, LootData, LootIndex, ObtainOptions, ObtainReport, WikeloTradeLike,
    build_loot_index, find_items, obtain,
};
use starorg_gamedata::query::quality::{Commodities, OreQuality, QualityResource, quality_for};
use starorg_gamedata::query::sells::{
    CommodityPrice, MatchStats, SellRow, best_sells, by_resource,
};
use starorg_gamedata::query::shops::{
    AsOf, SHOP_ITEM_LIMIT, ShopInputs, ShopPrice, UexTerminal, limit_shop, shop_inventory,
};
use starorg_gamedata::query::types::{ContractAward, ItemTags, LootArea};
use starorg_gamedata::query::where_::where_summary;
use starorg_gamedata::{search_index, strings};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The datasets the Mining tab index reads: it is built
/// again when any of them appears, goes or changes.
const MINING_DATASETS: &[&str] = &[
    "game-commodities",
    "game-mining-spawns",
    "game-item-sources",
    "game-mining",
    "game-weapons",
    "game-bodies",
];

/// The Wikelo screen cannot be built without this one (the rest it reads are optional).
const WIKELO_TRADES: &str = "game-wikelo-trades";

/// The datasets the Loot screen cannot be built without.
const LOOT_DATASETS: &[&str] = &["game-item-tags", "game-loot", "game-item-sources"];

/// The UEX commodity kiosk prices (`starorg_net::uex::COMMODITY_PRICES_FILE`).
pub const COMMODITY_PRICES_FILE: &str = "uex-commodity-prices.json";

pub const DEFAULT_LIMIT: usize = 10;
pub const MAX_LIMIT: usize = 50;

/// A tool as `tools/list` describes it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub annotations: Value,
}

fn schema(channels: &[String], props: Value, required: &[&str]) -> Value {
    let mut p = props.as_object().cloned().unwrap_or_default();
    let mut ch = json!({"type": "string", "description": "Game channel (default: the app's default channel, else LIVE)."});
    if !channels.is_empty() {
        ch["enum"] = json!(channels);
    }
    p.insert("channel".into(), ch);
    json!({"type": "object", "properties": p, "required": required, "additionalProperties": false})
}

fn paging() -> Value {
    json!({
        "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "description": "Rows per page (default 10)."},
        "cursor": {"type": "string", "description": "nextCursor of the previous page."}
    })
}

fn merge(a: Value, b: Value) -> Value {
    let mut m = a.as_object().cloned().unwrap_or_default();
    m.extend(b.as_object().cloned().unwrap_or_default());
    Value::Object(m)
}

/// Every tool, with schemas listing these channels.
pub fn definitions(channels: &[String]) -> Vec<ToolDef> {
    let ro = json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false});
    let item_arg = json!({"type": "string", "description": "Item display name or class name (e.g. \"FS-9 LMG\", \"behr_lmg_ballistic_01\"); a name not found is matched to the closest one, and the answer then carries `inexact` (asked, used, others): say so rather than answering as if it were the item asked."});
    let d = |name, title, description, input_schema| ToolDef {
        name,
        title,
        description,
        input_schema,
        annotations: ro.clone(),
    };
    vec![
        d(
            "search",
            "Search items and ships",
            "Fuzzy search over every item, ship weapon, ship component and ship of the build by name, class name, maker or type. Matches words, not numbers: it cannot filter by size, grade or a stat (use `item` or `compare` for those). Returns keys for the other tools.",
            schema(
                channels,
                merge(
                    json!({
                        "query": {"type": "string", "description": "Words to match, e.g. \"kastak lmg\" or \"gladius\"."},
                        "kind": {"type": "string", "enum": ["any", "item", "ship"], "description": "Default any."},
                        "all": {"type": "boolean", "description": "Include world furniture, templates and unnamed records."}
                    }),
                    paging(),
                ),
                &["query"],
            ),
        ),
        d(
            "item",
            "Item or ship details",
            "One item or ship: identity, tags, loot eligibility, and its stats from the matching dataset (weapons, armor, ship components, consumables, ships; an FPS weapon has the full game-weapons stats: dps, alpha, fire rate, range, ammo, fire modes). An item a blueprint makes also has `crafted`: per property the blueprint's slot modifiers over material quality 0 to 1000 combined (q0 and q1000 with every slot at that quality, min and max over any mix), and the base stats they change at those qualities (a weapon's alpha, fireRate, dps, also per fire mode; a ship component's shield health, power or coolant output, quantum speed and fuel, health; armour's damage taken per damage type, temperature range and radiation dissipation), each marked `estimated` when it combines two or more slots. `atMaterialLow` / `atMaterialHigh` are the values at the lowest and highest quality the slot materials are recorded to come in (`materials`): the range a player can reach. How slots combine, the curve inside a range and which stat a property changes are not in the game data: `rules` and `statsNote` say what was inferred; repeat that when quoting the numbers.",
            schema(
                channels,
                json!({"key": {"type": "string", "description": "Class name, ship key or name (from search). A name not found is matched to the closest one and the answer carries `inexact`; `alsoMatches` lists other things the same words name (a ship and a component can share one)."}}),
                &["key"],
            ),
        ),
        d(
            "where_to_buy",
            "Where to buy",
            "Shops selling an item, cheapest first, or what the shops at a place sell. A ship or vehicle by its full name: who sells and rents it (`vehicle`); by part of it: `vehicles`, the names to ask with. Not where a commodity is traded (uex_commodity_prices, with --online). Prices are UEX data (player-reported) and only available when the UEX files are in the app cache (the app downloads them when the user turns that on, or the user puts them there); this tool downloads nothing.",
            schema(
                channels,
                merge(
                    json!({
                        "item": item_arg.clone(),
                        "place": {"type": "string", "description": "Station, city, outpost, moon, planet, system or terminal (3+ letters)."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "shop_inventory",
            "What a shop sells",
            "Everything one shop (a UEX item terminal) sells, by category (FPS weapons, FPS attachments, armour & clothing, ship weapons, missiles & torpedoes, ship components, mining & salvage, consumables, other), with buy and sell prices, the day UEX last confirmed each row, and the game class name when the row is linked to a record. A name that fits several shops (a place such as \"grim hex\") answers the list of shops with their ids. Prices are UEX data (player-reported), read from the UEX files in the app cache; this tool downloads nothing.",
            schema(
                channels,
                merge(
                    json!({
                        "terminal": {"type": "string", "description": "Shop: UEX terminal id (from a previous answer) or name, e.g. \"Dumper's GrimHEX\", \"Cousin Crow's\"."},
                        "category": {"type": "string", "enum": ShopCategory::ALL.iter().map(|c| c.key()).collect::<Vec<_>>(), "description": "Only rows of this category."}
                    }),
                    paging(),
                ),
                &["terminal"],
            ),
        ),
        d(
            "where_found",
            "Where it is found",
            "Where an item is found in the world. Loot spawns: best areas with the container, spawn share and rough odds per box, fixed racks, loot tables no area uses. `carriedBy`: the NPC groups (gang, company or faction) whose bodies can hold it, worn, in their loot table or by their record's name, with an estimated chance per body (where NPCs spawn is not in the data). `harvested`, for a plant or other harvestable picked by hand: the planets and moons where it grows, from their spawn tables (spawn share, patch size) or planet files (the ground it grows on). Ores and hand-mined minerals: use where_mined.",
            schema(
                channels,
                merge(json!({"item": item_arg.clone()}), paging()),
                &["item"],
            ),
        ),
        d(
            "where_mined",
            "Where it is mined",
            "Where an ore is mined: the bodies and belts whose spawn tables roll a rock holding it (most common first; kind ship, vehicle or hand), and the loot areas (caves, asteroid bases, events such as the Rock Cracker) whose spawn slots place such a rock. Some ores (Sadaryx) come only from those spots. Also the quality it comes in: range, place overrides, and the values the game shows with estimated shares. A plant or other harvestable asked here (not an ore) is answered under `harvested`, as where_found does.",
            schema(
                channels,
                merge(
                    json!({"ore": {"type": "string", "description": "Ore, commodity, rock or element name or key, e.g. \"Sadaryx\", \"quantainium\", \"MineableRock_FPS_Aphorite\". A misspelt ore name (\"quantanium\") is matched to the closest one and the answer then carries `inexact` (asked, used, others): say so rather than answering as if it were the ore asked."}}),
                    paging(),
                ),
                &["ore"],
            ),
        ),
        d(
            "scan_signature",
            "Scanner signature of rocks",
            "What a mining scan shows. With `signature` (the RS number the scanner reads): the rocks it can be, as a count of one rock's signature (a cluster shows the sum: 7170 is two rocks of 3585), with mining kind (ship, vehicle, hand), rarity tier, site (asteroid or surface), the names the scanner gives and the ores such a rock can hold (`holds`, the largest expected share first); when nothing adds up exactly, the three closest with how far `off`, marked `inexact`. Without it: the table of every rock signature, lowest first, optionally only the rows whose names hold `ore`. Then where_mined says where that ore is.",
            schema(
                channels,
                json!({
                    "signature": {"type": "number", "description": "The RS signature read on the scanner, e.g. 3585 or 7170."},
                    "ore": {"type": "string", "description": "Only the table rows whose names hold this, e.g. \"gold\"."}
                }),
                &[],
            ),
        ),
        d(
            "contract",
            "Contract requirements and rewards",
            "What a contract (mobiGlas contract-generator data) needs and gives, by words in its title, contractor, type or codename: `needs` (the standing range with rank names and the reputation each rank starts at, other reputation conditions, crime stat, how many earlier contracts must be done and which ones, buy-in, and for a Wikelo trade the `handIns`: what to bring), `gives` (reputation amounts per faction and scope, the payout when the data has one, items, blueprint pools with their chance, badges), cooldown and once-only, and where it is offered. Variants that need and give the same are one row with their places merged; sorted by the rank needed. Unreleased contracts only with `unreleased`. A pool's blueprints: reward_pools.",
            schema(
                channels,
                merge(
                    json!({
                        "query": {"type": "string", "description": "Words to match, e.g. \"verified bounty\", \"bounty hunters guild\", \"salvage\"."},
                        "unreleased": {"type": "boolean", "description": "Include contracts marked not for release or work in progress (default false)."},
                        "owned_by": {"type": "string", "description": "Character name, \"active\" or \"any\": mark which blueprints that character owns (local owned-blueprint store), as with how_to_obtain."}
                    }),
                    paging(),
                ),
                &["query"],
            ),
        ),
        d(
            "reputation",
            "Reputation ladders",
            "A faction's reputation tracks (scopes): the ranks in order with the reputation each starts at and its drift, and what released contracts give on that track (min and max per contract, a few examples). By words in the faction or scope name (\"bounty hunters guild\", \"mercenary\"). The ladder is inferred from the ranks contracts name.",
            schema(
                channels,
                merge(
                    json!({"faction": {"type": "string", "description": "Words in the faction or scope, e.g. \"bounty hunters\"."}}),
                    paging(),
                ),
                &["faction"],
            ),
        ),
        d(
            "law",
            "Crimes and jurisdictions",
            "Crimes (felony or not, CrimeStat points, lifetime, cool-off, fine escalation) by name, where a drug or good is controlled or prohibited (give its name as `crime`; answered under `goods`), and jurisdictions (base fine, stolen goods allowed, prohibited goods, controlled substances, local crimes) by name or by a place (`at`: the place's own jurisdiction or its nearest parent's). Without arguments: the jurisdictions.",
            schema(
                channels,
                merge(
                    json!({
                        "crime": {"type": "string", "description": "Words in a crime, e.g. \"trespass\", \"assault\", or a good, e.g. \"widow\"."},
                        "jurisdiction": {"type": "string", "description": "Words in a jurisdiction, e.g. \"hurston\"."},
                        "at": {"type": "string", "description": "A place, e.g. \"Lorville\": answers with the jurisdiction it falls under."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "refine",
            "Refining methods",
            "Refining methods with the game's yield, cost and speed ratings (best yield first), the raw and refined form of an ore (`ore`), refinery workload levels and settings. The records hold no yield percentages, prices, durations or station lists.",
            schema(
                channels,
                json!({
                    "ore": {"type": "string", "description": "Words in an ore or refined material, e.g. \"quantainium\"."},
                    "method": {"type": "string", "description": "Words in a method, e.g. \"dinyx\"."}
                }),
                &[],
            ),
        ),
        d(
            "travel",
            "Distance and quantum travel time",
            "Straight-line distance between two places in one system and, with a quantum drive (`drive`) or a ship (`ship`, its default drive), an estimated quantum travel time. Places by name (planets, moons, stations, Lagrange points, landing zones); a place without its own position uses its parent's.",
            schema(
                channels,
                json!({
                    "from": {"type": "string", "description": "Start, e.g. \"Lorville\"."},
                    "to": {"type": "string", "description": "Destination, e.g. \"ARC-L1\"."},
                    "ship": {"type": "string", "description": "A ship: its default quantum drive is used."},
                    "drive": {"type": "string", "description": "A quantum drive by name, e.g. \"Atlas\"."}
                }),
                &["from", "to"],
            ),
        ),
        d(
            "cargo",
            "Cargo capacity",
            "A ship's cargo capacity (SCU) and grids (`ship`), or the ships holding at least `min_scu`, largest first; with the game's cargo loading rules.",
            schema(
                channels,
                merge(
                    json!({
                        "ship": {"type": "string", "description": "A ship by name."},
                        "min_scu": {"type": "number", "description": "Without ship: list ships with at least this many SCU (default 1)."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "rules",
            "Global game rules",
            "The game's global settings for a topic as the records state them: salvage (fracture and repair beam), quantum (altitude, pressure and range limits), cargo (loading times), refining (settings and workload levels).",
            schema(
                channels,
                json!({"topic": {"type": "string", "enum": ["salvage", "quantum", "cargo", "refining"], "description": "Which rules."}}),
                &["topic"],
            ),
        ),
        d(
            "voice_guide",
            "Names for speech recognition",
            "Every player-facing name a voice assistant should know, from this build's data: ores (with mining kinds), harvestables, systems, bodies (with map key), stations, ships, weapons, components, commodities, factions. Skins folded into the base name; no class names or test records. Alphabetical. `spoken` gives say-forms for Roman numerals (Nyx I -> Nyx One). Meant to be called by a program at start-up, not by the model.",
            schema(
                channels,
                json!({
                    "kinds": {"type": "array", "items": {"type": "string", "enum": more::VOICE_KINDS}, "description": "Lists to return (default all)."},
                    "limit": {"type": "integer", "minimum": 1, "description": "Most names per list."}
                }),
                &[],
            ),
        ),
        d(
            "planet",
            "Planet surfaces and spawns",
            "A planet, moon, belt or Lagrange point by name: its atmosphere, gravity, day length and weather, and what spawns there. A body with a planet file (Nyx I) lists its ground layers (terrain and ecosystem: granite, arid, deciduous tree, stagnant water...) with the mining rocks and hand-picked pickups on each; others list their spawn-table groups (ship, vehicle and hand mineables, harvestables) with shares. `ground` narrows to a layer or group.",
            schema(
                channels,
                json!({
                    "body": {"type": "string", "description": "e.g. \"Nyx I\", \"Hurston\", \"Keeger Belt\"."},
                    "ground": {"type": "string", "description": "Words in a ground layer or spawn group, e.g. \"granite\", \"harvestables\"."}
                }),
                &["body"],
            ),
        ),
        d(
            "site",
            "Surface sites of the Lab map",
            "A surface site of StarOrg Lab's map (settlement, outpost, compound, outlaw stash, cave, bunker, derelict...) by words of its name or its map id: type, size, body and system, region with its biome, cluster, latitude and longitude, altitude, who holds it and whether hostile by default, the site plan as tile counts, and where the data has it (Nyx I) the loot: ship component pools with each component's chance per slot and of at least one in the pool's slots, other containers, and the board contracts that can send a player there; `map` opens the Lab map on it. Several matches answer rows (name, kind, body, region, cluster, id) to pick from. The data is the Lab's, of one LIVE build (`source`), baked into this server: not read from this install's Data.p4k.",
            schema(
                channels,
                merge(
                    json!({
                        "query": {"type": "string", "description": "Words of the site's name, e.g. \"Liberated Stronghold Sigma\", or its map id (\"s:Nyx1:4b6f7792ed\", from a previous answer)."},
                        "body": {"type": "string", "description": "Only sites on this planet or moon, e.g. \"Nyx I\", \"Daymar\"."},
                        "system": {"type": "string", "description": "Only sites in this system: Stanton, Pyro or Nyx."},
                        "kind": {"type": "string", "description": "Only this kind of site, e.g. \"compound\", \"outlaw stash\", \"cave\", \"bunker\"."}
                    }),
                    paging(),
                ),
                &["query"],
            ),
        ),
        d(
            "reward_pools",
            "Blueprint reward pools",
            "The pools missions award crafting blueprints from: for each pool matching `query` (words in the pool's name, a blueprint in it, or a contract, mission or generator that awards from it) its blueprints with weight and share of the pool, and `awardedBy`: the contracts with the chance each awards from the pool. One blueprint is drawn per award (share = weight / pool total; inferred from the weights). A pool nothing awards from says so. Loot of items is where_found; an item's own sources are how_to_obtain.",
            schema(
                channels,
                merge(
                    json!({
                        "query": {"type": "string", "description": "Words to match, e.g. a blueprint (\"P8-AR\"), a contract or mission (\"bounty\"), or a pool name."},
                        "owned_by": {"type": "string", "description": "Character name, \"active\" or \"any\": mark which blueprints that character owns (local owned-blueprint store), as with how_to_obtain."}
                    }),
                    paging(),
                ),
                &["query"],
            ),
        ),
        d(
            "how_to_obtain",
            "How to obtain",
            "Every way to get an item, easiest first: buy, contract or Wikelo reward (`wikelo`: the trades that give it and what they take; also for ships), crafting blueprint (and whether a character owns it; the recipe is in blueprint), loot, `harvested`: for a plant or other harvestable, the planets and moons where it grows, and `carriedBy`: NPC groups whose bodies can hold it (estimated chance per body; no places).",
            schema(
                channels,
                json!({
                    "item": item_arg.clone(),
                    "at": {"type": "string", "description": "Only shops at this place."},
                    "owned_by": {"type": "string", "description": "Character name, \"active\" (the channel's character setting) or \"any\": mark blueprints that character owns (local owned-blueprint store). The answer names the characters: \"any\" lists every character name in the store."}
                }),
                &["item"],
            ),
        ),
        d(
            "blueprint",
            "Crafting recipe",
            "How to craft an item, for one blueprint (`item`): craft time, each slot with its material, amount and lowest quality accepted, what material quality changes per slot (recorded ranges; `quality` adds the value at one quality), what the materials come from, and the contracts that award the blueprint. Without `item`: a list, by `material` it takes or by `category`. The game files do not say how several slots combine, nor the curve inside a range: `atQuality` inside a sloped range is this server's interpolation, not a value from the game files. `notStated` lists what the data does not say; pass it on rather than filling it in. A blueprint without a source is \"none named in the data read\", not \"cannot be had\". The item's stats when crafted are under `crafted` in item.",
            schema(
                channels,
                merge(
                    json!({
                        "item": {"type": "string", "description": "What the blueprint makes: display name or class, or the blueprint's record name or id. A name not found is matched to the closest one, and the answer then carries `inexact`."},
                        "quality": {"type": "number", "minimum": 0, "maximum": 1000, "description": "Material quality (0 to 1000): each slot's effects also at this quality. With `item`."},
                        "material": {"type": "string", "description": "List the blueprints that take this material, e.g. \"Iron\"."},
                        "category": {"type": "string", "description": "List the blueprints of this category; a call without arguments names the categories."},
                        "owned_by": {"type": "string", "description": "Character name, \"active\" or \"any\": mark which blueprints that character owns (local owned-blueprint store), as with how_to_obtain."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "wikelo",
            "Wikelo trades",
            "Wikelo's trades: what he wants, what he gives (items, ships, reputation, blueprints) and what a trade needs first. Give one of `reward` (which trade gives this), `wants` (which trades take this, with totals), `have` (what a stock covers) or `trade` (one trade in full: where each hand-in comes from, raw materials of the crafted ones); none lists every trade. Read from the game files, not tested in game. `covered` with `have` is a count comparison, not that the trade is available to the player. Trades flagged not for release are left out unless asked and counted in `hiddenUnreleased`. `notStated` lists what the data does not say (whether a trade repeats, among others); pass it on rather than filling it in. `closest` names on a miss are not answers.",
            schema(
                channels,
                merge(
                    json!({
                        "reward": {"type": "string", "description": "What the trade gives: an item, a ship or a blueprint."},
                        "wants": {"type": "string", "description": "What Wikelo takes: an item or resource."},
                        "have": {"type": "array", "maxItems": 50, "items": {"type": "object", "properties": {"item": {"type": "string"}, "count": {"type": "number", "minimum": 0}}, "required": ["item", "count"]}, "description": "What the player holds, e.g. [{\"item\": \"Wikelo Favor\", \"count\": 10}] (SCU for a resource)."},
                        "trade": {"type": "string", "description": "A trade's title, record name or id."},
                        "include_unreleased": {"type": "boolean", "description": "Also trades the files flag as not for release."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "mission",
            "Missions and contracts",
            "Find missions (mission broker entries) and contracts by name, giver or type, with what contracts award (what a contract needs, pays and unlocks: use contract): `blueprints` (each with the reward pool it comes from, the chance the contract awards from that pool, and its weight in the pool against `poolWeight`, the pool's total) and `items`. reward_pools lists a pool's whole content.",
            schema(
                channels,
                merge(
                    json!({
                        "query": {"type": "string", "description": "Words to match in names, titles, givers, contracts."},
                        "type": {"type": "string", "description": "Mission type filter, e.g. mercenary."}
                    }),
                    paging(),
                ),
                &["query"],
            ),
        ),
        d(
            "compare",
            "Compare items or ships",
            "Side by side numbers of 2 to 4 items or ships of the same kind: every numeric stat they share, differing ones first.",
            schema(
                channels,
                merge(
                    json!({
                        "keys": {"type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 4, "description": "Class names, ship keys or names."},
                        "all": {"type": "boolean", "description": "Also rows where every value is equal."}
                    }),
                    paging(),
                ),
                &["keys"],
            ),
        ),
        d(
            "string",
            "Game text",
            "A localization string by key, or a search of keys and text: the stock text and the text StarOrg Codex applied to the channel (its enhanced global.ini), if applied.",
            schema(
                channels,
                merge(
                    json!({
                        "key": {"type": "string", "description": "Exact localization key, e.g. item_Namebehr_lmg_ballistic_01."},
                        "search": {"type": "string", "description": "Text to find in keys and stock text (case-insensitive)."}
                    }),
                    paging(),
                ),
                &[],
            ),
        ),
        d(
            "diff",
            "Diff channels or builds",
            "What changed in one dataset between two channels (e.g. LIVE and PTU), between a channel and an older build cached on this machine, or (with --online) between any two published builds: added, removed and changed records. For `blueprints` it adds `crafting` (craft time, materials, quality effects and sources that changed per blueprint) and for `wikelo` `trades` (hand-ins, rewards, blueprints and release flags per trade), both paged by the same cursor. Fields only one build's data was read with are left out of both sides and named in `notes`.",
            schema(
                channels,
                merge(
                    json!({
                        "dataset": {"type": "string", "description": "Dataset: items (item-tags), ships, weapons, fps-weapons, armor, ship-components, consumables, missions, blueprints, wikelo, loot, shops, strings, ... (any game-* name)."},
                        "to": {"type": "string", "description": "Channel to compare with (default: the `channel` again, with from_build)."},
                        "from_build": {"type": "string", "description": "A build to compare from instead of `channel`'s current one: a cached build folder of `channel` (see status), or, with --online, any published build (see builds)."},
                        "to_build": {"type": "string", "description": "With --online: a published build to compare to (see builds), instead of `to`'s current one."},
                        "match": {"type": "string", "description": "Only records whose key or name contains this."}
                    }),
                    paging(),
                ),
                &["dataset"],
            ),
        ),
        d(
            "builds",
            "Published builds",
            "The game builds whose data is published (voidput/sc-gamedata-dumps), newest first, with their channel. Needs the server started with --online. Use a build with `diff` (from_build / to_build).",
            schema(channels, paging(), &[]),
        ),
        d(
            "datasets",
            "Datasets",
            "Every game dataset with its collections (top-level lists and tables) and how many records each holds, for the build of `channel`. Use with dataset_search and dataset_read to look at any record directly.",
            schema(channels, json!({}), &[]),
        ),
        d(
            "dataset_search",
            "Search a dataset",
            "Records of any dataset whose name, class name, record name, title or id holds every word of `query` (case-insensitive), with their collection and key for dataset_read.",
            schema(
                channels,
                merge(
                    json!({
                        "dataset": {"type": "string", "description": "Dataset (ships, missions, blueprints, mining-spawns, wikelo-trades, ... any game-* name)."},
                        "query": {"type": "string", "description": "Words to find."},
                        "collection": {"type": "string", "description": "Only this collection (see datasets)."},
                        "everywhere": {"type": "boolean", "description": "Also match any text field of the record, not only its names."}
                    }),
                    paging(),
                ),
                &["dataset", "query"],
            ),
        ),
        d(
            "dataset_read",
            "Read dataset records",
            "One record of a dataset by its key (from dataset_search), or the records of a collection a page at a time. Long lists inside a record are cut, with a count.",
            schema(
                channels,
                merge(
                    json!({
                        "dataset": {"type": "string", "description": "Dataset, as for dataset_search."},
                        "collection": {"type": "string", "description": "Collection (see datasets)."},
                        "key": {"type": "string", "description": "The record's key (from dataset_search); without it, a page of the collection."}
                    }),
                    paging(),
                ),
                &["dataset", "collection"],
            ),
        ),
        d(
            "status",
            "Server status",
            "Channels, builds, which datasets are cached and what extracting them cost, and the server's memory.",
            schema(channels, json!({}), &[]),
        ),
    ]
}

// ---------------------------------------------------------------- published builds and generic datasets

/// `build` among the published builds; `None` when it is not one (or the server is offline:
/// then only cached builds can be named).
fn published_build(
    store: &Store,
    build: &str,
) -> ToolResult<Option<crate::online::PublishedBuild>> {
    let Some(p) = &store.cfg.published else {
        return Ok(None);
    };
    let all = p.builds().map_err(ToolError)?;
    Ok(all.into_iter().find(|b| b.build == build))
}

/// A cached build folder of `ch` for `build` serves `ds` (read only, nothing extracted).
fn cached_usable(store: &Store, ch: &ChannelSource, build: &str, ds: &str) -> bool {
    store
        .cached_builds(ch)
        .iter()
        .filter(|(n, _)| n == build || n.starts_with(&format!("{build}-")))
        .any(|(_, dir)| store.json_in(ch, dir, ds, false).is_ok())
}

/// One side of a diff from a published build: its dataset from the dumps (downloaded once,
/// then cached), as published (no descriptions), and a label.
fn published_side(store: &Store, build: &str, ds: &str) -> ToolResult<(String, Arc<Value>)> {
    if store.cfg.published.is_none() {
        return tool_err(format!(
            "{build} is not cached here, and published builds need the server started with --online"
        ));
    }
    let Some(b) = published_build(store, build)? else {
        return tool_err(format!(
            "{build} is not a published build; the builds tool lists them"
        ));
    };
    let channel = b.channel.clone().unwrap_or_else(|| "BUILD".into());
    let ch = crate::online::dump_channel(&channel, &b.build);
    let v = store.json(&ch, ds)?;
    Ok((format!("{channel} {} (published)", b.build), v))
}

fn builds_tool(store: &Store, a: &Args<'_>) -> ToolResult<Value> {
    let Some(p) = &store.cfg.published else {
        return tool_err(
            "the published builds are listed only when the server runs with --online (starorg-codex mcp --online)",
        );
    };
    let all = p.builds().map_err(ToolError)?;
    Ok(json!({"source": "voidput/sc-gamedata-dumps", "builds": page(&all, a)?}))
}

/// The record lists and tables of a dataset: every top-level key but `_*` and `summary`.
fn collections(v: &Value) -> Vec<(String, &Value)> {
    v.as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, x)| {
                    !k.starts_with('_')
                        && k.as_str() != "summary"
                        && (x.is_array() || x.is_object())
                })
                .map(|(k, x)| (k.clone(), x))
                .collect()
        })
        .unwrap_or_default()
}

/// The records of a collection with their keys: an array's by its key field (as `diff`), an
/// object's by its own keys.
fn records(coll: &Value) -> Vec<(String, &Value)> {
    match coll {
        Value::Array(a) => {
            let k = key_fields(a, &[]);
            a.iter()
                .enumerate()
                .map(|(i, v)| (key_of(v, k, i), v))
                .collect()
        }
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        _ => Vec::new(),
    }
}

fn datasets_tool(ctx: &Ctx<'_>) -> ToolResult<Value> {
    let dir = ctx.store.build_dir(ctx.ch);
    let rows: Vec<Value> = crate::worker::extractable()
        .into_iter()
        .map(|d| {
            let cached = crate::stamps::file(&dir, d).is_file()
                || crate::stamps::legacy_file(&dir, d).is_file();
            let mut row = json!({"dataset": d.trim_start_matches("game-"), "cached": cached});
            // Collections only for what is here already: listing never downloads or extracts.
            if cached && let Ok(v) = ctx.store.json_in(ctx.ch, &dir, d, false) {
                row["collections"] = json!(
                    collections(&v)
                        .iter()
                        .map(|(k, x)| json!({"name": k, "records": records(x).len()}))
                        .collect::<Vec<_>>()
                );
            }
            row
        })
        .collect();
    Ok(json!({
        "channel": ctx.ch.name,
        "build": ctx.ch.build,
        "note": "a dataset not cached is read on first use by dataset_search or dataset_read",
        "datasets": rows,
    }))
}

/// The text of a record's names, and with `everywhere` of every string in it, lower case.
fn record_text(v: &Value, everywhere: bool) -> String {
    fn strings(v: &Value, out: &mut String, depth: usize) {
        if depth > 6 {
            return;
        }
        match v {
            Value::String(s) => {
                out.push(' ');
                out.push_str(&s.to_lowercase());
            }
            Value::Array(a) => a.iter().for_each(|x| strings(x, out, depth + 1)),
            Value::Object(m) => m.values().for_each(|x| strings(x, out, depth + 1)),
            _ => {}
        }
    }
    let mut out = String::new();
    if everywhere {
        strings(v, &mut out, 0);
    } else {
        for k in [
            "name",
            "displayName",
            "className",
            "recordName",
            "title",
            "id",
            "key",
            "debugName",
        ] {
            if let Some(s) = v.get(k).and_then(Value::as_str) {
                out.push(' ');
                out.push_str(&s.to_lowercase());
            }
        }
    }
    out
}

fn dataset_search(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let ds = dataset_name(a.need("dataset")?)?;
    let words: Vec<String> = a
        .need("query")?
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let only = a.str("collection");
    let everywhere = a.bool("everywhere");
    let v = ctx.json(&ds)?;
    let mut hits: Vec<Value> = Vec::new();
    for (name, coll) in collections(&v) {
        if only.is_some_and(|c| c != name) {
            continue;
        }
        for (key, r) in records(coll) {
            let text = format!("{} {}", key.to_lowercase(), record_text(r, everywhere));
            if words.iter().all(|w| text.contains(w.as_str())) {
                hits.push(json!({"collection": name, "key": key, "name": label(r)}));
            }
        }
    }
    Ok(json!({
        "dataset": ds,
        "channel": ctx.ch.name,
        "build": ctx.ch.build,
        "matches": page(&hits, a)?,
    }))
}

fn dataset_read(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let ds = dataset_name(a.need("dataset")?)?;
    let want = a.need("collection")?;
    let v = ctx.json(&ds)?;
    let cols = collections(&v);
    let Some((_, coll)) = cols.iter().find(|(n, _)| n == want) else {
        return tool_err(format!(
            "{ds} has no collection {want}; it has: {}",
            cols.iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    let recs = records(coll);
    match a.str("key") {
        Some(k) => {
            let Some((key, r)) = recs.iter().find(|(x, _)| x == k) else {
                return tool_err(format!(
                    "no record {k} in {ds} {want}; dataset_search finds keys"
                ));
            };
            Ok(json!({"dataset": ds, "collection": want, "key": key, "record": compact(r, 0)}))
        }
        None => {
            let rows: Vec<Value> = recs
                .iter()
                .map(|(k, r)| json!({"key": k, "record": compact(r, 1)}))
                .collect();
            Ok(json!({"dataset": ds, "collection": want, "records": page(&rows, a)?}))
        }
    }
}

// ---------------------------------------------------------------- UEX and the wikis (--online)

fn online_def(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    props: Value,
    required: &[&str],
) -> ToolDef {
    ToolDef {
        name,
        title,
        description,
        input_schema: json!({"type": "object", "properties": props, "required": required, "additionalProperties": false}),
        // Answers come from a web service: not the same every time.
        annotations: json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true}),
    }
}

fn uex_definitions() -> Vec<ToolDef> {
    let page = paging();
    vec![
        online_def(
            "uex_commodities",
            "UEX commodities",
            "Every commodity UEX Corp lists (player-reported market data), or those matching `query`, with UEX's average buy and sell price.",
            merge(
                json!({"query": {"type": "string", "description": "Words of the name or code."}}),
                page.clone(),
            ),
            &[],
        ),
        online_def(
            "uex_commodity_prices",
            "UEX commodity prices",
            "Where a commodity sells and buys, terminal by terminal (best sell price first), or every commodity of one terminal. Player-reported (UEX Corp).",
            merge(
                json!({"commodity": {"type": "string", "description": "Commodity name or code (e.g. Laranite)."}, "terminal": {"type": "string", "description": "Terminal name, instead of a commodity (e.g. TDD Area 18)."}}),
                page.clone(),
            ),
            &[],
        ),
        online_def(
            "uex_commodity_averages",
            "UEX 15-day averages",
            "A commodity's average buy and sell prices and stock over the last 15 days (UEX Corp; needs the server started with UEX_TOKEN).",
            json!({"commodity": {"type": "string", "description": "Commodity name or code."}}),
            &["commodity"],
        ),
        online_def(
            "uex_terminals",
            "UEX terminals",
            "Trading terminals by name, place or system, optionally of one type (commodity, item, vehicle_buy, vehicle_rent, fuel, refinery_audit, ...).",
            merge(
                json!({"query": {"type": "string", "description": "Words of the terminal, its place or its system."}, "type": {"type": "string", "description": "Terminal type."}}),
                page.clone(),
            ),
            &[],
        ),
        online_def(
            "uex_trade_routes",
            "UEX trade routes",
            "Profitable routes for a commodity, or from a terminal (optionally to one), best profit first, sized to an investment in aUEC.",
            merge(
                json!({"commodity": {"type": "string"}, "from": {"type": "string", "description": "Starting terminal."}, "to": {"type": "string", "description": "Destination terminal."}, "investment": {"type": "integer", "description": "aUEC to spend."}}),
                page.clone(),
            ),
            &[],
        ),
        online_def(
            "uex_marketplace",
            "UEX marketplace",
            "What players ask for (or offer to pay for) an item on UEX's marketplace: lowest, median and highest price of the open offers and of those sold out, and the open offers. For items no shop or terminal sells, e.g. Pure Carinite. Asking prices, not confirmed sales.",
            merge(
                json!({"item": {"type": "string", "description": "Full item name (e.g. Carinite (Pure))."}, "operation": {"type": "string", "enum": ["sell", "buy"], "description": "sell (default): offers of sellers; buy: what buyers offer."}}),
                page.clone(),
            ),
            &["item"],
        ),
        online_def(
            "uex_commodity_ranking",
            "UEX commodity ranking",
            "UEX's ranking of commodities by profitability (an endpoint UEX marks deprecated; it may stop answering).",
            page,
            &[],
        ),
    ]
}

fn wiki_definitions() -> Vec<ToolDef> {
    let wiki = json!({"type": "string", "enum": ["sct", "scw"], "description": "sct: starcitizen.tools (default, CC BY-SA); scw: star-citizen.wiki (CC BY-NC-SA, non-commercial)."});
    vec![
        online_def(
            "wiki_search",
            "Search the wikis",
            "Search starcitizen.tools or the Star Citizen Wiki for any topic (ships, places, lore, guides). Answers are page titles with links; the text keeps its wiki's licence.",
            json!({"query": {"type": "string"}, "wiki": wiki.clone(), "limit": {"type": "integer", "description": "Up to 20; default 10."}}),
            &["query"],
        ),
        online_def(
            "wiki_page",
            "Read a wiki article",
            "An article's plain text (the lead section, or the whole article with full), with its link and licence. Attribute the wiki when you use it.",
            json!({"title": {"type": "string", "description": "Exact title (from wiki_search)."}, "wiki": wiki, "full": {"type": "boolean"}}),
            &["title"],
        ),
        online_def(
            "wiki_vehicle",
            "Star Citizen Wiki vehicle",
            "The Star Citizen Wiki's record of a ship or ground vehicle by name (manufacturer, sizes, crew, speeds, prices). CC BY-NC-SA.",
            json!({"name": {"type": "string", "description": "Vehicle name, e.g. Gladius."}}),
            &["name"],
        ),
        online_def(
            "wiki_item",
            "Star Citizen Wiki item",
            "The Star Citizen Wiki's record of a weapon, armour piece or ship component by name. CC BY-NC-SA.",
            json!({"name": {"type": "string", "description": "Item name."}}),
            &["name"],
        ),
    ]
}

fn uex_tool(store: &Store, name: &str, a: &Args<'_>) -> ToolResult<Value> {
    use crate::online::uex;
    let Some(api) = store.cfg.uex_api.as_deref() else {
        return tool_err("the UEX tools need the server started with --online");
    };
    let e = ToolError;
    let v = match name {
        "uex_commodities" => {
            json!({"commodities": page(&uex::commodities(api, a.str("query")).map_err(e)?, a)?})
        }
        "uex_commodity_prices" => {
            let (label, rows) =
                uex::prices(api, a.str("commodity"), a.str("terminal")).map_err(e)?;
            let mut v = json!({"for": label, "prices": page(&rows, a)?});
            if rows.is_empty() {
                v["notes"] = json!([format!(
                    "no terminal buys or sells {label} in UEX's data; uex_marketplace has what players ask for it"
                )]);
            }
            v
        }
        "uex_commodity_averages" => uex::averages(api, a.need("commodity")?).map_err(e)?,
        "uex_terminals" => {
            json!({"terminals": page(&uex::terminals(api, a.str("query"), a.str("type")).map_err(e)?, a)?})
        }
        "uex_trade_routes" => {
            let inv = a.0.get("investment").and_then(Value::as_u64);
            json!({"routes": page(&uex::routes(api, a.str("commodity"), a.str("from"), a.str("to"), inv).map_err(e)?, a)?})
        }
        "uex_marketplace" => {
            // The game's own id of an item of exactly this name, when it is needed.
            let game_id = |q: &str| {
                let ctx = Ctx::new(store, a).ok()?;
                let items = ctx.items().ok()?;
                let hit = items.list.iter().find(|i| is_exact(i, q))?;
                Some(hit.id.clone())
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let (mut v, rows) = crate::online::marketplace::marketplace(
                api,
                a.need("item")?,
                a.str("operation").unwrap_or("sell"),
                &game_id,
                now,
            )
            .map_err(e)?;
            v["listings"] = page(&rows, a)?;
            v
        }
        "uex_commodity_ranking" => {
            let rows = uex::ranking(api).map_err(e)?;
            let mut v = json!({"ranking": page(&rows, a)?});
            if rows.is_empty() {
                v["notes"] = json!([
                    "UEX answered with an empty list: this endpoint is deprecated there. uex_trade_routes gives the best routes of a commodity"
                ]);
            }
            v
        }
        other => return tool_err(format!("unknown tool {other}")),
    };
    let mut v = v;
    v["source"] = json!(uex::SOURCE);
    Ok(v)
}

fn wiki_tool(store: &Store, name: &str, a: &Args<'_>) -> ToolResult<Value> {
    use crate::online::wiki::{self, Wiki};
    let Some(api) = store.cfg.wiki_api.as_deref() else {
        return tool_err("the wiki tools need the server started with --online");
    };
    let e = ToolError;
    match name {
        "wiki_search" => {
            let w = Wiki::parse(a.str("wiki")).map_err(e)?;
            let n = a.0.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
            wiki::search(api, w, a.need("query")?, n).map_err(ToolError)
        }
        "wiki_page" => {
            let w = Wiki::parse(a.str("wiki")).map_err(e)?;
            wiki::page(api, w, a.need("title")?, a.bool("full")).map_err(ToolError)
        }
        "wiki_vehicle" => wiki::scw_record(api, "vehicle", a.need("name")?).map_err(ToolError),
        "wiki_item" => wiki::scw_record(api, "item", a.need("name")?).map_err(ToolError),
        other => tool_err(format!("unknown tool {other}")),
    }
}

// ---------------------------------------------------------------- arguments

pub struct Args<'a>(pub &'a Map<String, Value>);

impl Args<'_> {
    pub fn str(&self, k: &str) -> Option<&str> {
        self.0
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
    pub(crate) fn need(&self, k: &str) -> ToolResult<&str> {
        self.str(k)
            .ok_or_else(|| ToolError(format!("missing argument {k}")))
    }
    fn bool(&self, k: &str) -> bool {
        self.0.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    fn limit(&self) -> usize {
        self.0
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_LIMIT, |n| (n as usize).clamp(1, MAX_LIMIT))
    }
    fn offset(&self) -> ToolResult<usize> {
        match self.str("cursor") {
            None => Ok(0),
            Some(c) => c
                .parse()
                .map_err(|_| ToolError(format!("bad cursor {c:?}"))),
        }
    }
}

/// `{ total, rows, nextCursor? }` for one page of `all`.
fn page<T: Serialize>(all: &[T], args: &Args<'_>) -> ToolResult<Value> {
    let (off, lim) = (args.offset()?, args.limit());
    let end = off.saturating_add(lim).min(all.len());
    let rows: Vec<&T> = all
        .get(off..end)
        .map(|s| s.iter().collect())
        .unwrap_or_default();
    let mut v = json!({"total": all.len(), "rows": rows});
    if end < all.len() {
        v["nextCursor"] = json!(end.to_string());
    }
    Ok(v)
}

/// Long arrays cut to a few elements and a count, long strings cut, nulls dropped.
pub fn compact(v: &Value, depth: usize) -> Value {
    match v {
        Value::Array(a) => {
            if depth > 5 {
                return json!(format!("[{} entries]", a.len()));
            }
            let mut out: Vec<Value> = a.iter().take(12).map(|x| compact(x, depth + 1)).collect();
            if a.len() > 12 {
                out.push(json!({"_more": a.len() - 12}));
            }
            Value::Array(out)
        }
        Value::Object(o) => {
            if depth > 5 {
                return json!(format!("{{{} fields}}", o.len()));
            }
            Value::Object(
                o.iter()
                    .filter(|(_, x)| !x.is_null())
                    .map(|(k, x)| (k.clone(), compact(x, depth + 1)))
                    .collect(),
            )
        }
        Value::String(s) if s.chars().count() > 400 => {
            json!(format!("{}…", s.chars().take(400).collect::<String>()))
        }
        other => other.clone(),
    }
}

// ---------------------------------------------------------------- shared data

fn field<T: serde::de::DeserializeOwned>(v: &Value, k: &str) -> ToolResult<T> {
    serde_json::from_value(v.get(k).cloned().unwrap_or(Value::Null))
        .map_err(|e| ToolError(format!("reading {k}: {e}")))
}

struct Items {
    list: Vec<ItemTags>,
    entries: Vec<Entry>,
}

/// The parts of one build a request may need, each loaded on first use.
pub struct Ctx<'a> {
    pub store: &'a Store,
    pub ch: &'a ChannelSource,
    pub dir: PathBuf,
    /// Extract a dataset that is not cached yet (else answer that it is missing).
    pub extract: bool,
    /// Long in-process work (the obtain hints' loot pass) gives up once this passes.
    pub deadline: Option<std::time::Instant>,
}

impl<'a> Ctx<'a> {
    pub fn new(store: &'a Store, args: &Args<'_>) -> ToolResult<Self> {
        Self::for_channel(store, args.str("channel"))
    }

    /// A named channel, else the default one.
    pub fn for_channel(store: &'a Store, channel: Option<&str>) -> ToolResult<Self> {
        let ch = store.channel(channel)?;
        Ok(Self {
            store,
            ch,
            dir: store.build_dir(ch),
            extract: true,
            deadline: None,
        })
    }

    fn json(&self, name: &str) -> ToolResult<Arc<Value>> {
        self.store.json_in(self.ch, &self.dir, name, self.extract)
    }

    /// The NPC worn-gear dataset, typed; `None` while it is not there (or unreadable). Read
    /// from its file, not kept as JSON: only the Loot screen's index holds what it needs.
    fn npc_gear(&self) -> Option<starorg_gamedata::domains::npc_loadouts::NpcLoadouts> {
        self.npc_gear_with(self.extract)
    }

    /// [`Self::npc_gear`] unless the deadline passed (`Err`): extracting the loadouts and
    /// the string table takes a while.
    fn npc_gear_until(
        &self,
    ) -> Result<Option<starorg_gamedata::domains::npc_loadouts::NpcLoadouts>, ()> {
        if self
            .deadline
            .is_some_and(|d| std::time::Instant::now() >= d)
        {
            return Err(());
        }
        Ok(self.npc_gear())
    }

    /// [`Self::npc_gear`], extracting it only with `extract`.
    fn npc_gear_with(
        &self,
        extract: bool,
    ) -> Option<starorg_gamedata::domains::npc_loadouts::NpcLoadouts> {
        let path = self
            .store
            .file_in(self.ch, &self.dir, crate::loot::GEAR_DATASET, extract)
            .ok()?;
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Every item's NPC carriers ([`crate::carried::Carriers`]) from `gear`, the corpus'
    /// loot data and the string table's organization names (left to the words of the
    /// record's name when the string table is not there; extracted only with `extract`).
    fn carriers_of(
        &self,
        gear: &starorg_gamedata::domains::npc_loadouts::NpcLoadouts,
        bulk: &starorg_gamedata::query::obtain::BulkObtain<'_>,
        items: &[&ItemTags],
        extract: bool,
    ) -> crate::carried::Carriers {
        let strings = self
            .store
            .json_in(self.ch, &self.dir, starorg_gamedata::strings::NAME, extract)
            .ok();
        let orgs = crate::carried::org_names(strings.as_deref());
        crate::carried::Carriers::build(gear, Some((bulk, items)), &orgs)
    }

    /// [`Self::carriers_of`] for the build, kept per build and built again when the NPC
    /// loadouts or the string table appear or change; `None` while the loadouts are not
    /// there. Never extracts either (as the Loot screen, a tool answer leaves that to "Read
    /// game data" or an apply).
    fn carriers(&self) -> Option<Arc<crate::carried::Carriers>> {
        self.store
            .typed_files(
                &self.dir,
                "carriers",
                &[crate::loot::GEAR_DATASET, starorg_gamedata::strings::NAME],
                || {
                    let gear = self.npc_gear_with(false).ok_or_else(|| {
                        ToolError(format!("{} not read", crate::loot::GEAR_DATASET))
                    })?;
                    let c = self.corpus(true, false)?;
                    let bulk =
                        starorg_gamedata::query::obtain::BulkObtain::new(&c.d, c.index.as_ref());
                    let list: Vec<&ItemTags> = c.d.items.iter().filter(|i| !i.template()).collect();
                    Ok(self.carriers_of(&gear, &bulk, &list, false))
                },
            )
            .ok()
    }

    fn items(&self) -> ToolResult<Arc<Items>> {
        self.store.typed(&self.dir, "items", || {
            let list: Vec<ItemTags> = field(&*self.json("game-item-tags")?, "items")?;
            let entries = fuzzy::item_entries(&list, false);
            Ok(Items { list, entries })
        })
    }

    /// Ship weapons and components `game-item-tags` does not list, as tagless item rows from
    /// `game-ship-components` (named, non-template records whose id and class name item-tags
    /// lacks). Loaded only when a lookup misses item-tags, and for `search`.
    fn extra_items(&self) -> ToolResult<Arc<Items>> {
        self.store.typed(&self.dir, "items-extra", || {
            let base = self.items()?;
            let doc = self.json("game-ship-components")?;
            let list = extra_from_components(&base.list, &doc);
            let entries = fuzzy::item_entries(&list, false);
            Ok(Items { list, entries })
        })
    }

    /// The search index's entries plus [`Self::extra_items`]'.
    fn search_entries(&self, all: bool) -> ToolResult<Arc<Vec<Entry>>> {
        let build = || {
            let mut v = fuzzy::from_index(&*self.json(search_index::NAME)?, all)
                .map_err(|e| ToolError(e.to_string()))?;
            let extra = self.extra_items()?;
            let seen: HashSet<String> = v
                .iter()
                .filter(|e| e.kind == EntryKind::Item)
                .map(|e| e.key.to_ascii_lowercase())
                .collect();
            let more = if all {
                fuzzy::item_entries(&extra.list, true)
            } else {
                extra.entries.clone()
            };
            v.extend(
                more.into_iter()
                    .filter(|e| !seen.contains(&e.key.to_ascii_lowercase())),
            );
            Ok(v)
        };
        if all {
            self.store.typed(&self.dir, "search-all", build)
        } else {
            self.store.typed(&self.dir, "search", build)
        }
    }

    /// Fuzzy entries of item-tags and the extra items together.
    fn item_entries_all(&self) -> ToolResult<Arc<Vec<Entry>>> {
        self.store.typed(&self.dir, "item-entries-all", || {
            let (a, b) = (self.items()?, self.extra_items()?);
            Ok(a.entries.iter().chain(&b.entries).cloned().collect())
        })
    }

    fn uex(
        &self,
    ) -> (
        Option<Vec<ShopPrice>>,
        Option<Vec<UexTerminal>>,
        Option<AsOf>,
    ) {
        let prices = self.store.uex(PRICES_FILE);
        let terms = self.store.uex(TERMINALS_FILE);
        let rows = prices
            .as_ref()
            .and_then(|p| serde_json::from_value(p.get("prices")?.clone()).ok());
        let as_of = prices
            .as_ref()
            .and_then(|p| p.get("_fetched")?.as_str().map(|s| AsOf::Iso(s.into())));
        let terminals = terms
            .as_ref()
            .and_then(|t| serde_json::from_value(t.get("terminals")?.clone()).ok());
        (rows, terminals, as_of)
    }

    /// Datasets for the obtain report; `full` adds the reward datasets.
    fn corpus(&self, loot: bool, rewards: bool) -> ToolResult<Arc<Corpus>> {
        let name: &'static str = match (loot, rewards) {
            (true, true) => "corpus-all",
            (true, false) => "corpus-loot",
            (false, _) => "corpus-shops",
        };
        self.store.typed_uex(&self.dir, name, || {
            let items = self.items()?;
            let mut d = Datasets {
                items: items.list.clone(),
                ..Default::default()
            };
            if loot {
                let l: LootData = serde_json::from_value((*self.json("game-loot")?).clone())
                    .map_err(|e| ToolError(format!("game-loot: {e}")))?;
                d.loot = Some(l);
                let src = self.json("game-item-sources")?;
                d.areas = Some(field::<Vec<LootArea>>(&src, "areas")?);
                d.contract_awards = Some(field::<Vec<ContractAward>>(&src, "contractAwards")?);
            }
            if rewards {
                d.blueprints = Some(field::<Vec<BlueprintLike>>(
                    &*self.json("game-blueprints")?,
                    "blueprints",
                )?);
                d.wikelo = Some(field::<Vec<WikeloTradeLike>>(
                    &*self.json("game-wikelo-trades")?,
                    "trades",
                )?);
            }
            let (shops, terminals, as_of) = self.uex();
            let shops_loaded = shops.is_some();
            d.shops = shops;
            d.terminals = terminals;
            d.shops_as_of = as_of;
            let index = d.loot.as_ref().map(build_loot_index);
            Ok(Corpus {
                d,
                index,
                shops_loaded,
            })
        })
    }
}

impl Ctx<'_> {
    fn mining_spawns(&self) -> ToolResult<Arc<MiningSpawns>> {
        self.store.typed(&self.dir, "mining-spawns", || {
            serde_json::from_value::<MiningSpawns>((*self.json("game-mining-spawns")?).clone())
                .map_err(|e| ToolError(format!("game-mining-spawns: {e}")))
        })
    }

    /// The Wikelo screen's index of the build, built again when one of its datasets changes.
    fn wikelo_index(&self) -> ToolResult<Arc<crate::wikelo::WikeloScreen>> {
        self.store
            .typed_files(&self.dir, "wikelo-screen", crate::wikelo::DATASETS, || {
                let trades = self.json(WIKELO_TRADES)?;
                let label = format!(
                    "{} {}",
                    self.ch.name,
                    self.ch.build.as_deref().unwrap_or("unknown build")
                );
                Ok(crate::wikelo::WikeloScreen::build(
                    &trades,
                    self.json("game-blueprints").ok().as_deref(),
                    self.json("game-item-tags").ok().as_deref(),
                    self.json(starorg_gamedata::strings::NAME).ok().as_deref(),
                    Some(label),
                ))
            })
    }

    /// `game-blueprints` as the crafted stats read it (blueprints with their modifiers).
    fn craft(&self) -> ToolResult<Arc<starorg_gamedata::query::craft::CraftData>> {
        self.store.typed(&self.dir, "craft", || {
            serde::Deserialize::deserialize(&*self.json("game-blueprints")?)
                .map_err(|e| ToolError(format!("game-blueprints: {e}")))
        })
    }

    /// Where the harvestable `names` name grows (`game-mining-spawns` and `game-bodies`, each
    /// used when it can be read).
    fn harvested(&self, names: &[&str]) -> Vec<starorg_gamedata::query::harvest::HarvestPlace> {
        let spawns = self.mining_spawns().ok();
        let bodies = self.bodies().ok();
        starorg_gamedata::query::harvest::where_harvested(
            spawns.as_deref(),
            bodies.as_deref(),
            names,
        )
    }

    /// `game-bodies` as the Mining tab reads it (a place's radius, gravity and air).
    fn bodies(&self) -> ToolResult<Arc<GameBodies>> {
        self.store.typed(&self.dir, "bodies", || {
            serde_json::from_value::<GameBodies>((*self.json("game-bodies")?).clone())
                .map_err(|e| ToolError(format!("game-bodies: {e}")))
        })
    }

    fn commodities(&self) -> ToolResult<Arc<Commodities>> {
        self.store.typed(&self.dir, "commodities-quality", || {
            serde_json::from_value::<Commodities>((*self.json("game-commodities")?).clone())
                .map_err(|e| ToolError(format!("game-commodities: {e}")))
        })
    }

    /// The commodity kiosk prices (`uex-commodity-prices.json` rows and `_fetched`) and the
    /// terminals that place them; `None` when either file is missing or unreadable. Read
    /// through [`Store::uex`] on every call, so a fresh "Fetch now" counts at once.
    pub fn commodity_prices(&self) -> Option<CommodityPrices> {
        let p = self.store.uex(COMMODITY_PRICES_FILE)?;
        let t = self.store.uex("uex-terminals.json")?;
        Some(CommodityPrices {
            rows: serde_json::from_value(p.get("prices")?.clone()).ok()?,
            fetched: p
                .get("_fetched")
                .and_then(Value::as_str)
                .map(str::to_string),
            terminals: serde_json::from_value(t.get("terminals")?.clone()).ok()?,
        })
    }

    /// The card's sell section for a resource; `loaded` false without the UEX files.
    fn sell(&self, resources: &[QualityResource], res: &QualityResource) -> SellSources {
        let folder = self
            .store
            .cfg
            .uex_dir
            .as_ref()
            .map(|d| d.display().to_string());
        match self.commodity_prices() {
            Some(cp) => {
                let ranked = cp.ranked(resources).remove(&res.name.to_ascii_lowercase());
                sell_sources(&ranked.unwrap_or_default(), res, true, folder, cp.fetched)
            }
            None => sell_sources(&[], res, false, folder, None),
        }
    }

    /// [`where_mined`] over the build's mining spawns and loot areas.
    pub fn mined(&self, q: &str) -> ToolResult<Vec<MinedReport>> {
        let spawns = self.mining_spawns()?;
        let areas = self.store.typed(&self.dir, "loot-areas", || {
            field::<Vec<LootArea>>(&*self.json("game-item-sources")?, "areas")
        })?;
        Ok(mined_query(&spawns, &areas, q))
    }

    /// [`quality_for`] the record or the ores of `mined`, over the build's commodities.
    pub fn quality(&self, record: &str, mined: &[MinedReport]) -> ToolResult<Vec<OreQuality>> {
        let c = self.commodities()?;
        let ores: Vec<String> = mined.iter().map(|m| m.ore.clone()).collect();
        Ok(quality_for(&c, record, &ores))
    }
}

/// `uex-commodity-prices.json` with the terminals that place it.
pub struct CommodityPrices {
    pub rows: Vec<CommodityPrice>,
    /// The file's `_fetched` (RFC 3339).
    pub fetched: Option<String>,
    pub terminals: Vec<UexTerminal>,
}

impl CommodityPrices {
    /// Kiosks buying each resource (by `name`, lower case), best price first.
    pub fn ranked(
        &self,
        resources: &[QualityResource],
    ) -> std::collections::BTreeMap<String, Vec<SellRow>> {
        self.ranked_with_stats(resources).0
    }

    /// [`Self::ranked`], with how the names matched.
    pub fn ranked_with_stats(
        &self,
        resources: &[QualityResource],
    ) -> (std::collections::BTreeMap<String, Vec<SellRow>>, MatchStats) {
        let as_of = self.fetched.clone().map(AsOf::Iso);
        let (by, stats) = by_resource(&self.rows, resources);
        let ranked = by
            .into_iter()
            .map(|(k, rows)| (k, best_sells(&rows, &self.terminals, as_of.as_ref())))
            .filter(|(_, r)| !r.is_empty())
            .collect();
        (ranked, stats)
    }
}

pub struct Corpus {
    d: Datasets,
    index: Option<LootIndex>,
    shops_loaded: bool,
}

/// Item rows for the `game-ship-components` records `base` (item-tags) does not hold.
pub fn extra_from_components(base: &[ItemTags], doc: &Value) -> Vec<ItemTags> {
    let mut ids: HashSet<String> = base.iter().map(|i| i.id.clone()).collect();
    let mut classes: HashSet<String> = base
        .iter()
        .map(|i| i.class_name.to_ascii_lowercase())
        .collect();
    let mut out = Vec::new();
    let Some(colls) = doc.as_object() else {
        return out;
    };
    for (k, list) in colls {
        if k.starts_with('_') || k == "summary" {
            continue;
        }
        for r in list.as_array().into_iter().flatten() {
            let s = |f: &str| r.get(f).and_then(Value::as_str).filter(|x| !x.is_empty());
            if r.get("isTemplate").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let (Some(name), Some(record)) = (s("name"), s("recordName")) else {
                continue;
            };
            let class = record.rsplit('.').next().unwrap_or(record);
            let id = s("id").unwrap_or("");
            if (!id.is_empty() && ids.contains(id)) || classes.contains(&class.to_ascii_lowercase())
            {
                continue;
            }
            ids.insert(id.to_string());
            classes.insert(class.to_ascii_lowercase());
            out.push(ItemTags {
                name: name.to_string(),
                class_name: class.to_string(),
                id: id.to_string(),
                ty: s("type").map(str::to_string),
                sub_type: s("subType").map(str::to_string),
                manufacturer: s("manufacturer").map(str::to_string),
                is_template: None,
                name_key: None,
                description_key: None,
                name_status: None,
                tags: Vec::new(),
                ammo_items: None,
            });
        }
    }
    out
}

const NO_UEX: &str = "no shop data: uex-item-prices.json and uex-terminals.json are not in the UEX folder named by the status tool; the app downloads them while Settings -> Online and privacy -> \"Download UEX market prices\" is on (Fetch now), or put sc-gamedata `fetch` output there";

/// The items a name resolved to, and the `inexact` marker when only fuzzy ranking found them.
struct Resolved {
    items: Vec<ItemTags>,
    inexact: Option<Value>,
}

fn is_exact(i: &ItemTags, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    i.name.to_lowercase() == q || i.class_name.to_lowercase() == q
}

/// `{asked, used, others, note}`: the answer is about `used`, not what was asked.
fn inexact(asked: &str, key: &str, name: &str, others: Vec<Value>) -> Value {
    json!({
        "asked": asked,
        "used": {"key": key, "name": name},
        "others": others,
        "note": format!("no item or ship named {asked:?}; this answer is about the closest match, {name} ({key}). If that is not the one meant, use one of `others` or the search tool."),
    })
}

/// Up to four other names ranked after `best`, one row per name.
fn others(ranked: &[&Entry], best_name: &str) -> Vec<Value> {
    let mut seen = vec![best_name.to_string()];
    let mut out = Vec::new();
    for e in ranked {
        if out.len() == 4 {
            break;
        }
        if seen.iter().any(|n| n == &e.name) {
            continue;
        }
        seen.push(e.name.clone());
        let kind = if e.kind == EntryKind::Ship {
            "ship"
        } else {
            "item"
        };
        out.push(json!({"key": e.key, "name": e.name, "kind": kind}));
    }
    out
}

/// `where`/`obtain`'s item resolution: exact names in item-tags, then in the extra ship
/// items, then word matches in both, else the closest fuzzy match (every record with that
/// name), marked `inexact`.
fn resolve(ctx: &Ctx<'_>, q: &str) -> ToolResult<Resolved> {
    let items = ctx.items()?;
    let found = find_items(&items.list, q);
    let exact = |v: &[&ItemTags]| v.first().is_some_and(|i| is_exact(i, q));
    // Records without a name of their own (props, packaging) after the named ones: an answer
    // shows the first few, and nobody asks for `Carryable_1H_FL_packaging_medpen_1_a`.
    let owned = |mut v: Vec<&ItemTags>| {
        v.sort_by_key(|i| i.name.eq_ignore_ascii_case(&i.class_name));
        v.into_iter().cloned().collect::<Vec<_>>()
    };
    if exact(&found) {
        return Ok(Resolved {
            items: owned(found),
            inexact: None,
        });
    }
    let extra = ctx.extra_items()?;
    let more = find_items(&extra.list, q);
    if exact(&more) {
        return Ok(Resolved {
            items: owned(more),
            inexact: None,
        });
    }
    if !found.is_empty() || !more.is_empty() {
        return Ok(Resolved {
            items: owned(found.into_iter().chain(more).collect()),
            inexact: None,
        });
    }
    let entries = ctx.item_entries_all()?;
    let ranked: Vec<&Entry> = fuzzy::rank_entries(&entries, q)
        .into_iter()
        .filter(|e| e.kind == EntryKind::Item)
        .collect();
    let all = || items.list.iter().chain(&extra.list);
    let best = ranked
        .first()
        .and_then(|e| all().find(|i| i.class_name == e.key));
    match best {
        Some(b) => Ok(Resolved {
            items: all().filter(|i| i.name == b.name).cloned().collect(),
            inexact: Some(inexact(q, &b.class_name, &b.name, others(&ranked, &b.name))),
        }),
        None => tool_err(format!("no item matches {q:?}; try the search tool")),
    }
}

fn header(ctx: &Ctx<'_>) -> Value {
    json!({"channel": ctx.ch.name, "build": ctx.ch.build})
}

fn with_header(ctx: &Ctx<'_>, body: Value) -> Value {
    let mut h = header(ctx);
    if let (Some(h), Value::Object(b)) = (h.as_object_mut(), body) {
        h.extend(b);
    }
    h
}

// ---------------------------------------------------------------- tools

fn search(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let q = a.need("query")?;
    let entries = ctx.search_entries(a.bool("all"))?;
    let kind = match a.str("kind") {
        None | Some("any") => None,
        Some("item") => Some(EntryKind::Item),
        Some("ship") => Some(EntryKind::Ship),
        Some(k) => return tool_err(format!("kind must be any, item or ship, not {k}")),
    };
    let ranked: Vec<&Entry> = ranked(&entries, q)
        .into_iter()
        .filter(|e| kind.is_none_or(|k| e.kind == k))
        .collect();
    Ok(with_header(ctx, page(&ranked, a)?))
}

/// The detail datasets for an item type.
fn detail_datasets(ty: Option<&str>) -> &'static [&'static str] {
    let ty = ty.unwrap_or("");
    if ty == "WeaponPersonal" {
        // game-weapons `fpsWeapons` has the full stats (dps, alpha, fire rate, range, ammo,
        // modes); game-fps-weapons adds what it lacks (melee `kind`) and covers the rest.
        &["game-weapons", "game-fps-weapons"]
    } else if ty.starts_with("Char_Armor") || ty.starts_with("Char_Clothing") {
        &["game-armor"]
    } else if matches!(
        ty,
        "WeaponGun" | "Missile" | "MissileLauncher" | "WeaponMining" | "Bomb"
    ) {
        &["game-weapons", "game-ship-components"]
    } else if matches!(
        ty,
        "Shield"
            | "PowerPlant"
            | "Cooler"
            | "QuantumDrive"
            | "Radar"
            | "FuelTank"
            | "QuantumFuelTank"
            | "FuelIntake"
            | "LifeSupportGenerator"
            | "JumpDrive"
            | "Armor"
            | "CargoGrid"
            | "WeaponDefensive"
            | "Battery"
            | "QuantumInterdictionGenerator"
            | "EMP"
            | "SelfDestruct"
            | "TractorBeam"
            | "SalvageModifier"
            | "MiningModifier"
    ) {
        &["game-ship-components"]
    } else if matches!(ty, "FPS_Consumable" | "Food" | "Drink" | "Bottle") {
        &["game-consumables"]
    } else {
        &[]
    }
}

fn matches_record(v: &Value, id: &str, class: &str) -> bool {
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    (!id.is_empty() && s("id") == Some(id))
        || s("className").is_some_and(|c| c.eq_ignore_ascii_case(class))
        || s("recordName").is_some_and(|r| {
            r.rsplit('.')
                .next()
                .is_some_and(|tail| tail.eq_ignore_ascii_case(class))
        })
}

/// The first record of `dataset` that is this item, with the collection it is in.
fn find_detail(v: &Value, id: &str, class: &str) -> Option<(String, Value)> {
    v.as_object()?.iter().find_map(|(k, list)| {
        if k.starts_with('_') {
            return None;
        }
        list.as_array()?
            .iter()
            .find(|x| matches_record(x, id, class))
            .map(|x| (k.clone(), x.clone()))
    })
}

enum Thing {
    Item(ItemTags),
    Ship(Value),
}

fn ships(ctx: &Ctx<'_>) -> ToolResult<Arc<Value>> {
    ctx.json("game-ships")
}

/// What a key or name was resolved to.
struct Found {
    thing: Thing,
    /// Set when nothing of that name exists and `thing` is only the closest.
    inexact: Option<Value>,
    /// Other things the words name just as well (`Cutlass`: the Black, the Red...).
    also: Vec<Value>,
}

impl Found {
    fn sure(thing: Thing) -> Self {
        Self {
            thing,
            inexact: None,
            also: Vec::new(),
        }
    }

    /// `inexact` and `alsoMatches` on an answer about this thing.
    fn mark(&mut self, v: &mut Value) {
        if let Some(m) = self.inexact.take() {
            v["inexact"] = m;
        }
        if !self.also.is_empty() {
            v["alsoMatches"] = json!(std::mem::take(&mut self.also));
        }
    }
}

/// A record the game gives no name: its class name stands in.
fn unnamed(e: &Entry) -> bool {
    e.name.eq_ignore_ascii_case(&e.key) || e.name.contains("(unnamed:")
}

/// [`fuzzy::rank_entries`] with the unnamed records after the named ones, except the one
/// whose key was asked.
fn ranked<'e>(entries: &'e [Entry], q: &str) -> Vec<&'e Entry> {
    let mut v = fuzzy::rank_entries(entries, q);
    v.sort_by_key(|e| unnamed(e) && !e.key.eq_ignore_ascii_case(q.trim()));
    v
}

/// Lower-case letter and digit runs: `Vaux-C2 Module` -> `vaux`, `c2`, `module`.
fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// `name` holds `asked` when spaces, dashes and the like are left out of both, from the start
/// of one of its words: `multitool` in `Pyro RYT Multi-Tool`, `fs9` in `FS-9 LMG`.
fn run_together(name: &str, asked: &str) -> bool {
    let asked = tokens(asked).concat();
    let name = tokens(name);
    asked.chars().count() >= 3 && (0..name.len()).any(|i| name[i..].concat().starts_with(&asked))
}

/// Most names `alsoMatches` lists.
const MAX_ALSO: usize = 6;

/// Named things other than `pick` whose name holds every word asked as a whole word, ships
/// first. For a name that is exactly what was asked only the ships: `Eclipse` is a power
/// plant and an Aegis ship, but `FS-9 LMG` is not a question about its skins.
fn also_named(entries: &[&Entry], pick: &Entry, q: &str) -> Vec<Value> {
    let w = tokens(q);
    let exact = pick.name.trim().eq_ignore_ascii_case(q.trim());
    let mut seen = vec![pick.name.to_lowercase()];
    let mut out: Vec<&&Entry> = Vec::new();
    for e in entries {
        if unnamed(e) || (exact && e.kind != EntryKind::Ship) {
            continue;
        }
        let have = tokens(&e.name);
        if w.is_empty()
            || !w.iter().all(|x| have.contains(x))
            || seen.contains(&e.name.to_lowercase())
        {
            continue;
        }
        seen.push(e.name.to_lowercase());
        out.push(e);
    }
    out.sort_by_key(|e| e.kind != EntryKind::Ship);
    out.iter()
        .take(MAX_ALSO)
        .map(|e| {
            let kind = if e.kind == EntryKind::Ship {
                "ship"
            } else {
                "item"
            };
            json!({"key": e.key, "name": e.name, "kind": kind})
        })
        .collect()
}

/// The `game-ships` record of a ship key.
fn ship_by_key(ctx: &Ctx<'_>, k: &str) -> ToolResult<Option<Value>> {
    let s = ships(ctx)?;
    Ok(s.get("vehicles").and_then(Value::as_array).and_then(|v| {
        v.iter()
            .find(|x| {
                x.get("recordName")
                    .and_then(Value::as_str)
                    .is_some_and(|r| search_index::ship_key(r).eq_ignore_ascii_case(k))
            })
            .cloned()
    }))
}

/// A ship by key or name, looked up among ships only: `C2` is the Hercules here, whatever
/// module or prop carries the same letters. `cargo` and `travel` take nothing else.
fn find_ship(ctx: &Ctx<'_>, q: &str) -> ToolResult<Found> {
    let entries = ctx.search_entries(false)?;
    let ships: Vec<Entry> = entries
        .iter()
        .filter(|e| e.kind == EntryKind::Ship)
        .cloned()
        .collect();
    let take = |e: &Entry| -> ToolResult<Thing> {
        ship_by_key(ctx, &e.key)?
            .map(Thing::Ship)
            .ok_or_else(|| ToolError(format!("ship {} not in game-ships", e.key)))
    };
    if let Some(e) = ships.iter().find(|e| e.key.eq_ignore_ascii_case(q.trim())) {
        return Ok(Found::sure(take(e)?));
    }
    let ranked = fuzzy::rank_entries(&ships, q);
    let w = words(q);
    let Some(best) = ranked
        .iter()
        .find(|e| {
            let have = tokens(&e.name);
            tokens(q).iter().all(|x| have.contains(x))
        })
        .or(ranked.first())
    else {
        return tool_err(format!("no ship matches {q:?}; try the search tool"));
    };
    let sure = all_words(&format!("{} {}", best.name, best.key), &w);
    Ok(Found {
        thing: take(best)?,
        inexact: (!sure).then(|| inexact(q, &best.key, &best.name, others(&ranked, &best.name))),
        also: also_named(&ranked, best, q),
    })
}

/// A key or name: an item class name, a ship key, an exact name, else the best search hit
/// (with the `inexact` marker).
fn find_thing(ctx: &Ctx<'_>, key: &str) -> ToolResult<Found> {
    let items = ctx.items()?;
    if let Some(i) = items
        .list
        .iter()
        .find(|i| i.class_name.eq_ignore_ascii_case(key))
    {
        return Ok(Found::sure(Thing::Item(i.clone())));
    }
    let entries = ctx.search_entries(true)?;
    let exact_ship = entries
        .iter()
        .any(|e| e.kind == EntryKind::Ship && e.key.eq_ignore_ascii_case(key));
    if exact_ship && let Some(s) = ship_by_key(ctx, key)? {
        return Ok(Found::sure(Thing::Ship(s)));
    }
    let extra = ctx.extra_items()?;
    if let Some(i) = extra
        .list
        .iter()
        .find(|i| i.class_name.eq_ignore_ascii_case(key))
    {
        return Ok(Found::sure(Thing::Item(i.clone())));
    }
    let mut ranked = ranked(&entries, key);
    // The words asked run together or apart in the name ("multitool", "fs9") before a hit
    // that holds them only in its class name.
    let holds = |e: &Entry| all_words(&e.name, &words(key)) || run_together(&e.name, key);
    if ranked.first().is_some_and(|e| !holds(e))
        && let Some(i) = ranked.iter().position(|e| !unnamed(e) && holds(e))
    {
        let e = ranked.remove(i);
        ranked.insert(0, e);
    }
    let named = |e: &&Entry| e.name.trim().eq_ignore_ascii_case(key.trim());
    // Every word asked is in the hit's name or a whole part of its key ("gladius" -> Aegis
    // Gladius, "behr_lmg"): a match, as `find_items`' word matches are; a typo or another item
    // is not ("atlass" is in the key of Atlasium's cargo box, which spells it Atlassium).
    let w = words(key);
    let has_words = |e: &&Entry| {
        let (name, k) = (e.name.to_lowercase(), e.key.to_lowercase());
        let parts = tokens(&k);
        if run_together(&e.name, key) {
            return true;
        }
        w.iter()
            .all(|x| name.contains(x) || parts.contains(x) || (x.contains('_') && k.contains(x)))
    };
    // A ship whose name holds the words before an item that does: "Cutlass" and "Hornet" are
    // ships to anyone who asks, though a T-shirt and a kiddie ride rank as well. An item
    // named exactly so stays (Atlas, a quantum drive).
    let ship = || {
        let asked = tokens(key);
        ranked.iter().copied().find(|e| {
            let have = tokens(&e.name);
            e.kind == EntryKind::Ship && !asked.is_empty() && asked.iter().all(|x| have.contains(x))
        })
    };
    // The best hit when its name is the one asked (or holds every word asked), else any
    // entry of that exact name, else the best hit marked inexact.
    let (pick, marker) = match ranked.first() {
        Some(e) if named(e) => (Some(*e), None),
        Some(_) if !entries.iter().any(|x| named(&x)) && ship().is_some() => (ship(), None),
        Some(e) if has_words(e) && !entries.iter().any(|x| named(&x)) => (Some(*e), None),
        first => match entries.iter().find(|e| named(e)) {
            Some(e) => (Some(e), None),
            None => (
                first.copied(),
                first.map(|e| inexact(key, &e.key, &e.name, others(&ranked, &e.name))),
            ),
        },
    };
    let thing = match pick {
        Some(e) if e.kind == EntryKind::Ship => ship_by_key(ctx, &e.key)?
            .map(Thing::Ship)
            .ok_or_else(|| ToolError(format!("ship {} not in game-ships", e.key)))?,
        Some(e) => items
            .list
            .iter()
            .chain(&extra.list)
            .find(|i| i.class_name == e.key)
            .cloned()
            .map(Thing::Item)
            .ok_or_else(|| ToolError(format!("item {} not in game-item-tags", e.key)))?,
        None => return tool_err(format!("nothing matches {key:?}; try the search tool")),
    };
    let also = match pick {
        Some(e) if marker.is_none() => also_named(&ranked, e, key),
        _ => Vec::new(),
    };
    Ok(Found {
        thing,
        inexact: marker,
        also,
    })
}

/// Most entries a loadout category lists before the rest are only counted.
const MAX_LOADOUT_ENTRIES: usize = 8;

/// A ship's default loadout (category -> entries, or one entry) as short lines per
/// category (`Expedition S1`, `Bracer S1 x2`), and how many parts it holds in all.
fn loadout_summary(loadout: &Value) -> (u64, Value) {
    let Some(cats) = loadout.as_object() else {
        return (0, Value::Null);
    };
    let mut total = 0;
    let mut out = Map::new();
    for (cat, v) in cats {
        let entries: Vec<&Value> = match v {
            Value::Array(a) => a.iter().collect(),
            Value::Object(_) => vec![v],
            _ => continue,
        };
        let mut lines: Vec<String> = Vec::new();
        for e in &entries {
            let n = e.get("count").and_then(Value::as_u64).unwrap_or(1);
            total += n;
            let name = e
                .get("name")
                .or_else(|| e.get("item"))
                .and_then(Value::as_str)
                .unwrap_or("?");
            let size = e
                .get("size")
                .and_then(Value::as_u64)
                .map(|s| format!(" S{s}"))
                .unwrap_or_default();
            let times = if n > 1 {
                format!(" x{n}")
            } else {
                String::new()
            };
            lines.push(format!("{name}{size}{times}"));
        }
        let more = lines.len().saturating_sub(MAX_LOADOUT_ENTRIES);
        lines.truncate(MAX_LOADOUT_ENTRIES);
        if more > 0 {
            lines.push(format!("+{more} more"));
        }
        out.insert(cat.clone(), json!(lines));
    }
    (total, Value::Object(out))
}

/// `(identity, stats)` of a thing, the stats from its detail dataset.
fn describe(ctx: &Ctx<'_>, t: &Thing) -> ToolResult<(Value, Option<Value>)> {
    match t {
        Thing::Ship(s) => {
            let mut stats = s.clone();
            if let Some(o) = stats.as_object_mut() {
                for k in ["loadout", "boundingBox", "crossSection", "description"] {
                    if let Some(v) = o.remove(k)
                        && k == "loadout"
                    {
                        let (ports, summary) = loadout_summary(&v);
                        o.insert("loadoutPorts".into(), json!(ports));
                        o.insert("loadout".into(), summary);
                    }
                }
            }
            let ident = json!({
                "kind": "ship",
                "key": s.get("recordName").and_then(Value::as_str).map(search_index::ship_key),
                "name": s.get("displayName").or_else(|| s.get("name")),
                "manufacturer": s.get("manufacturer"),
                "role": s.get("role"),
                "career": s.get("career"),
            });
            Ok((ident, Some(stats)))
        }
        Thing::Item(i) => {
            let el = starorg_gamedata::query::obtain::loot_eligibility(&i.tags);
            let ident = json!({
                "kind": "item",
                "key": i.class_name,
                "name": i.name,
                "id": i.id,
                "type": i.ty,
                "subType": i.sub_type,
                "manufacturer": i.manufacturer,
                "unnamedTemplate": i.template(),
                "loot": el,
                "tags": i.tags,
                "ammoItems": i.ammo_items,
            });
            let mut stats: Option<Value> = None;
            // FPS weapons: every detail dataset is joined, the first one's fields winning.
            let join = i.ty.as_deref() == Some("WeaponPersonal");
            for ds in detail_datasets(i.ty.as_deref()) {
                let Some((coll, rec)) = find_detail(&*ctx.json(ds)?, &i.id, &i.class_name) else {
                    continue;
                };
                match stats.as_mut() {
                    None => stats = Some(json!({"dataset": ds, "collection": coll, "record": rec})),
                    Some(s) => join_record(s, ds, &coll, rec),
                }
                if !join {
                    break;
                }
            }
            Ok((ident, stats))
        }
    }
}

/// Fields of `rec` (from dataset `ds`) the stats record lacks, added to it; `joined` names
/// the dataset when it added any.
fn join_record(stats: &mut Value, ds: &str, coll: &str, rec: Value) {
    let Value::Object(more) = rec else { return };
    let Some(base) = stats.get_mut("record").and_then(Value::as_object_mut) else {
        return;
    };
    let mut added = false;
    for (k, v) in more {
        if !base.contains_key(&k) {
            base.insert(k, v);
            added = true;
        }
    }
    if added && let Some(o) = stats.as_object_mut() {
        let list = o.entry("joined").or_insert_with(|| json!([]));
        if let Some(l) = list.as_array_mut() {
            l.push(json!({"dataset": ds, "collection": coll}));
        }
    }
}

/// `crafted` of an item answer: the item's blueprint modifiers combined per property over
/// material quality 0 to 1000, and the base stats of `record` they change, with the rules
/// used. `None` when no blueprint makes the item.
fn crafted(ctx: &Ctx<'_>, class: &str, record: Option<&Value>) -> Option<Value> {
    use starorg_gamedata::query::craft;
    let data = match ctx.craft() {
        Ok(d) => d,
        Err(e) => return Some(json!({"unavailable": e.0})),
    };
    let bps = craft::blueprints_for(&data, class);
    let bp = bps.first()?;
    let mut v = json!({"blueprint": {"name": bp.display_name.as_deref().unwrap_or(&bp.name), "record": bp.record_name}});
    if bps.len() > 1 {
        v["otherBlueprints"] = json!(bps[1..].iter().map(|b| &b.record_name).collect::<Vec<_>>());
    }
    // What each slot's material comes in: the commodity's quality range and its place
    // overrides. Without the commodities the answer has no atMaterial values.
    let commodities = ctx.commodities().ok();
    let quality_of = |name: &str| -> Option<(f64, f64)> {
        // The material itself (a resource, or a hand-mined item named after one); a refined
        // material without a recorded quality takes its raw ore's (`RawOuratite`).
        let squash = |s: &str| -> String {
            s.to_lowercase()
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect()
        };
        let core = starorg_gamedata::query::mined::ore_core(name);
        let find = |want: &str| {
            commodities
                .as_deref()?
                .resources
                .iter()
                .find(|r| squash(&r.name) == want && r.quality.is_some())
        };
        let r = find(&squash(name))
            .or_else(|| find(&core))
            .or_else(|| find(&format!("raw{core}")))?;
        let q = r.quality.as_ref()?;
        let ranges = || {
            q.distribution
                .iter()
                .chain(q.location_overrides.iter().map(|o| &o.range))
        };
        let lo = ranges().filter_map(|r| r.min).reduce(f64::min)?;
        let hi = ranges().filter_map(|r| r.max).reduce(f64::max)?;
        Some((lo, hi))
    };
    let materials = craft::slot_materials(bp, &quality_of);
    let effects = craft::effects_with(bp, &data.properties, &materials);
    if effects.is_empty() {
        v["note"] = json!(if data.summary.with_modifiers.is_none() {
            "this build's game-blueprints has no modifier data (extracted before modifiers were read): read the game data again"
        } else {
            "the blueprint records no quality modifiers"
        });
        return Some(v);
    }
    let stats = record
        .map(|r| craft::stat_ranges(&effects, r))
        .unwrap_or_default();
    v["properties"] = json!(effects);
    if materials.iter().any(|m| m.quality.is_some()) {
        v["materials"] = json!(materials);
    }
    if !stats.is_empty() {
        v["stats"] = json!(stats);
        v["statsNote"] = json!(
            "inferred: which stat a property changes is read from its name (each row's `from`); no record links them. `estimated: true`: a property sits on two or more slots, so the value rests on the unverified combine rule; false: one slot each. Armour: damageTaken is the share of damage let through, its blocked share scaled (1 - (1 - base) x factor); a temperature bound moves away from the middle of the stock range by the factor. Properties without a stat row (recoil and the like) have only their factor"
        );
    }
    v["rules"] = json!(craft::RULES);
    Some(v)
}

/// A weapon's magazine: its name and key (for where_to_buy, how_to_obtain) and its rounds.
fn magazine(ctx: &Ctx<'_>, item: &ItemTags, stats: &Value) -> Option<Value> {
    let class = stats
        .pointer("/record/ammo/magazine")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| item.ammo_items.as_ref()?.first().cloned())?;
    let items = ctx.items().ok()?;
    let name = items
        .list
        .iter()
        .find(|i| i.class_name.eq_ignore_ascii_case(&class))
        .map(|i| i.name.clone());
    Some(compact(
        &json!({
            "name": name,
            "key": class,
            "rounds": stats.pointer("/record/ammo/capacity").or_else(|| stats.pointer("/record/ammoCapacity")),
            "hint": "where_to_buy or how_to_obtain with this key",
        }),
        0,
    ))
}

fn item(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let mut found = find_thing(ctx, a.need("key")?)?;
    let (ident, stats) = describe(ctx, &found.thing)?;
    let mut out = with_header(ctx, json!({"item": ident}));
    found.mark(&mut out);
    let t = found.thing;
    let made = match &t {
        Thing::Item(i) => crafted(
            ctx,
            &i.class_name,
            stats.as_ref().and_then(|s| s.get("record")),
        ),
        Thing::Ship(_) => None,
    };
    if let (Thing::Item(i), Some(s)) = (&t, &stats)
        && let Some(m) = magazine(ctx, i, s)
    {
        out["magazine"] = m;
    }
    if let Some(s) = stats {
        out["stats"] = compact(&s, 0);
    }
    if let Some(c) = made {
        out["crafted"] = c;
        if let Some(l) = out["item"]["name"]
            .as_str()
            .and_then(|n| more::app_link("blueprints", n))
        {
            out["app"] = json!(l);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShopRow {
    terminal: String,
    location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    price_buy: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price_sell: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    stale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_on_live: Option<bool>,
}

/// Rows of each shop when a place has several.
const ITEMS_PER_SHOP: usize = 8;

/// What to add when a commodity was asked and no item shop lists it: an empty list would
/// read as "nobody trades it".
fn commodity_note(ctx: &Ctx<'_>, shown: &[&ItemTags]) -> Option<String> {
    if !shown.iter().any(|i| i.ty.as_deref() == Some("Cargo")) {
        return None;
    }
    let ask = if ctx.store.cfg.uex_api.is_some() {
        "ask uex_commodity_prices"
    } else {
        "a server started with --online answers them (uex_commodity_prices)"
    };
    Some(format!(
        "{} is a commodity: it is traded at commodity kiosks, which this list of item shops does not cover; {ask}",
        shown[0].name
    ))
}

fn where_to_buy(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let place = a.str("place");
    let Some(q) = a.str("item") else {
        let Some(place) = place else {
            return tool_err("give an item, a place, or both");
        };
        let corpus = ctx.corpus(false, false)?;
        if !corpus.shops_loaded {
            return Ok(with_header(ctx, json!({"place": place, "notes": [NO_UEX]})));
        }
        let report = shop_inventory(
            &ShopInputs {
                shops: corpus.d.shops.as_deref().unwrap_or(&[]),
                terminals: corpus.d.terminals.as_deref().unwrap_or(&[]),
                items: &corpus.d.items,
                as_of: corpus.d.shops_as_of.clone(),
                stale_days: None,
            },
            place,
        );
        // One shop in full (as far as the answer goes); of several, enough of each to tell
        // them apart. Thirteen shops at 25 rows each was 26 KB for "what is sold in Orison".
        let per_shop = if report.terminals.len() > 1 {
            ITEMS_PER_SHOP
        } else {
            SHOP_ITEM_LIMIT
        };
        let cut = limit_shop(&report, Some(per_shop), Some(MAX_LIMIT));
        let mut v = with_header(ctx, json!({"place": place, "rows": cut.rows}));
        if cut.list_only == Some(true) {
            v["places"] = json!(cut.places);
            v["placeCount"] = json!(cut.place_count);
            v["notes"] = json!(["too many terminals match; name one of these places"]);
        } else {
            v["terminals"] = page(&cut.terminals, a)?;
            if cut
                .terminals
                .iter()
                .any(|t| t.item_count.is_some_and(|n| n > t.items.len()))
            {
                v["notes"] = json!([format!(
                    "at most {per_shop} rows per shop (itemCount is all it sells); shop_inventory with a terminalId lists one shop in full, by category"
                )]);
            } else if cut.terminals.is_empty() {
                v["notes"] = json!([format!(
                    "no shop at a place named {place:?} in UEX's list; give a station, city, moon, planet or system"
                )]);
            }
        }
        v["source"] = json!("UEX (player-reported), not game files");
        return Ok(v);
    };
    let corpus = ctx.corpus(false, false)?;
    // A ship or vehicle: its sellers, and of the items only one of exactly that name (not
    // its seats, doors and toys).
    let vehicle =
        more::vehicle_sellers(ctx, q, place, corpus.d.terminals.as_deref().unwrap_or(&[]));
    // Ships whose names hold the words asked ("Cutlass"), offered beside the items.
    let like = match vehicle {
        Some(_) => None,
        None => more::vehicles_like(ctx, q),
    };
    let found = match resolve(ctx, q) {
        Ok(f) => f,
        Err(_) if vehicle.is_some() || like.is_some() => Resolved {
            items: Vec::new(),
            inexact: None,
        },
        Err(e) => return Err(e),
    };
    let shown: Vec<&ItemTags> = match vehicle {
        Some(_) => found
            .items
            .iter()
            .filter(|i| i.name.trim().eq_ignore_ascii_case(q.trim()))
            .collect(),
        None => found.items.iter().take(3).collect(),
    };
    let shown_items = shown.clone();
    let mut out = Vec::new();
    for i in shown {
        let r = obtain(
            &corpus.d,
            i,
            None,
            &ObtainOptions {
                at: place,
                ..Default::default()
            },
        );
        let mut rows: Vec<ShopRow> = r
            .shops
            .iter()
            .map(|s| ShopRow {
                terminal: s.terminal.clone(),
                location: s.location.clone(),
                price_buy: s.row.price_buy.filter(|p| *p > 0.0),
                price_sell: s.row.price_sell.filter(|p| *p > 0.0),
                updated: s.updated.clone(),
                stale: s.stale,
                not_on_live: (s.live == Some(false)).then_some(true),
            })
            .collect();
        crate::shops::cheapest_first(&mut rows, |r| r.price_buy);
        let mut v =
            json!({"item": {"key": i.class_name, "name": i.name}, "shops": page(&rows, a)?});
        if let Some(n) = r.shops_elsewhere.filter(|n| *n > 0) {
            v["shopsElsewhere"] = json!(n);
        }
        if let Some(c) = &r.cheapest_elsewhere {
            v["cheapestElsewhere"] = json!({"terminal": c.terminal, "location": c.location, "priceBuy": c.row.price_buy, "updated": c.updated});
        }
        if let Some(l) = more::app_link("shops", &i.name) {
            v["app"] = json!(l);
        }
        out.push(v);
    }
    let mut v = with_header(
        ctx,
        json!({"matches": found.items.len(), "results": out, "source": "UEX (player-reported), not game files"}),
    );
    match vehicle {
        Some(veh) => {
            v["matches"] = json!(out.len());
            v["vehicle"] = veh;
        }
        None => {
            if let Some(m) = found.inexact {
                v["inexact"] = m;
            }
            if let Some(names) = like {
                v["vehicles"] = names;
            }
        }
    }
    let mut notes: Vec<String> = Vec::new();
    if !corpus.shops_loaded {
        notes.push(NO_UEX.into());
    }
    let sold = out
        .iter()
        .any(|r| r["shops"]["total"] != json!(0) || r["shopsElsewhere"].is_u64());
    if !sold && let Some(n) = commodity_note(ctx, &shown_items) {
        notes.push(n);
    }
    if !notes.is_empty() {
        v["notes"] = json!(notes);
    }
    Ok(v)
}

fn first_report(
    ctx: &Ctx<'_>,
    corpus: &Corpus,
    q: &str,
    at: Option<&str>,
) -> ToolResult<(usize, Vec<ObtainReport>, Option<Value>)> {
    let found = resolve(ctx, q)?;
    let mut shown: Vec<&ItemTags> = found.items.iter().take(3).collect();
    // A plant shares its name with its commodity boxes, which can fill the first three: the
    // harvestable of that name is answered too (it is the one with places to find it).
    if !shown.iter().any(|i| is_harvestable(i))
        && let Some(h) = found.items.iter().skip(3).find(|i| {
            is_harvestable(i) && shown.iter().any(|s| s.name.eq_ignore_ascii_case(&i.name))
        })
    {
        shown.push(h);
    }
    // The plant itself first: it is the one with places to find it, and a short answer
    // (voice) reads the first result.
    shown.sort_by_key(|i| !is_harvestable(i));
    let reports = shown
        .into_iter()
        .map(|i| {
            obtain(
                &corpus.d,
                i,
                corpus.index.as_ref(),
                &ObtainOptions {
                    at,
                    ..Default::default()
                },
            )
        })
        .collect();
    Ok((found.items.len(), reports, found.inexact))
}

fn where_found(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let corpus = ctx.corpus(true, false)?;
    let (n, reports, marker) = first_report(ctx, &corpus, a.need("item")?, None)?;
    let mut out = Vec::new();
    for r in &reports {
        // The explorer Sources card's rows: area, place, container, contents, size, rarity.
        let l = loot_sources(r, usize::MAX, 10);
        out.push(json!({
            "item": {"key": r.item.class_name, "name": r.item.name},
            "loot": r.eligibility,
            "areas": camel(page(&l.containers, a)?),
            "otherTables": camel(serde_json::to_value(&l.tables).unwrap_or_default()),
            "otherTableCount": l.table_total,
            "app": more::app_link("loot", &r.item.name),
        }));
        add_harvested(ctx, &r.item, out.last_mut());
        add_carried(ctx, &r.item.class_name, out.last_mut());
    }
    let mut v = with_header(
        ctx,
        json!({"matches": n, "results": out, "note": "odds are rough: an even pick inside a loot pool is assumed, not stated by the game data"}),
    );
    if let Some(m) = marker {
        v["inexact"] = m;
    }
    Ok(v)
}

/// A harvestable item: a plant, fungus or the like picked by hand (item-tags subType
/// `Harvestable`, or a `Harvestable_` class).
fn is_harvestable(i: &ItemTags) -> bool {
    i.sub_type.as_deref() == Some("Harvestable")
        || i.class_name.to_ascii_lowercase().starts_with("harvestable")
}

/// `harvested` on an item's answer: the bodies where a harvestable grows (left out for other
/// items, and when no spawn table or planet file names it). A hand-mined mineral or ore
/// points to `where_mined` instead.
fn add_harvested(ctx: &Ctx<'_>, i: &ItemTags, v: Option<&mut Value>) {
    let Some(v) = v else { return };
    if !is_harvestable(i) {
        return;
    }
    let rows = ctx.harvested(&[&i.class_name, &i.name]);
    if !rows.is_empty() {
        v["harvested"] = json!(rows);
    } else {
        let c = i.class_name.to_ascii_lowercase();
        if c.contains("_mineral_") || c.contains("_ore_") {
            v["seeAlso"] = json!("where_mined: a hand-mined mineral");
        }
    }
}

/// NPC groups an answer lists per item before the rest are only counted.
const MAX_CARRIER_GROUPS: usize = 12;

/// `carriedBy` on an item's answer: the NPC groups whose bodies can hold it (capped,
/// counted, with what the chances assume); left out when no NPC carries it, and
/// `{"unavailable": ...}` while the NPC loadouts are not read for the build.
fn add_carried(ctx: &Ctx<'_>, class: &str, v: Option<&mut Value>) {
    let Some(v) = v else { return };
    match ctx.carriers() {
        Some(c) => {
            if let Some(a) = c.answer(class, MAX_CARRIER_GROUPS) {
                v["carriedBy"] = a;
            }
        }
        None => v["carriedBy"] = json!({"unavailable": crate::carried::UNAVAILABLE}),
    }
}

/// `Quantainium (Raw)`, `Gold (Ore)`, `Hephaestanite (R)` -> the ore's plain name.
fn bare_ore(name: &str) -> &str {
    let n = name.trim();
    n.strip_suffix(')')
        .and_then(|x| x.rsplit_once('('))
        .filter(|(_, form)| {
            ["raw", "ore", "r"]
                .iter()
                .any(|f| form.eq_ignore_ascii_case(f))
        })
        .map_or(n, |(bare, _)| bare.trim_end())
}

/// Where a spawn location is, readable: its body, else a name from its key
/// ([`crate::hints::belt_place`]).
fn spawn_place(spawns: &MiningSpawns, location: &str, body: Option<&str>) -> String {
    crate::hints::belt_place(location, body, |stem| {
        spawns
            .ore_spawns
            .iter()
            .find(|s| s.location.eq_ignore_ascii_case(stem))
            .and_then(|s| s.body.clone())
    })
}

fn where_mined(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let q = a.need("ore")?;
    let mut reports = ctx.mined(q)?;
    // The form of the name other answers and the game's own lists use: "Quantainium (Raw)".
    let q = match bare_ore(q) {
        bare if reports.is_empty() && bare != q => {
            reports = ctx.mined(bare)?;
            bare
        }
        _ => q,
    };
    // Not an ore: a plant or other harvestable asked here is answered as where_found does.
    let mut harvested = Vec::new();
    let mut marker = None;
    if reports.is_empty() {
        // The item list only refines a miss: without it the name asked is used as it is.
        let items = ctx.items().ok();
        let list = items.as_deref().map_or(&[][..], |i| i.list.as_slice());
        let is_named = |i: &&ItemTags| {
            i.name.eq_ignore_ascii_case(q.trim()) || i.class_name.eq_ignore_ascii_case(q.trim())
        };
        let mut names: Vec<&str> = vec![q];
        names.extend(
            list.iter()
                .filter(|i| is_harvestable(i) && is_named(i))
                .map(|i| i.class_name.as_str()),
        );
        harvested = ctx.harvested(&names);
        // Neither, and not an item's own name: a typo of an ore name ("quantanium") is
        // answered with that ore, marked `inexact`. A cargo box's name is an ore's own
        // commodity name ("Aluminum" for the element aluminium_ore), so it may be one too.
        if harvested.is_empty()
            && !list
                .iter()
                .any(|i| is_named(&i) && i.ty.as_deref() != Some("Cargo"))
        {
            let guesses = closest_ores(&*ctx.mining_spawns()?, q);
            // A commodity's own name one letter from the element's spelling is that ore,
            // not a guess.
            let own_name = list
                .iter()
                .any(|i| is_named(&i) && i.ty.as_deref() == Some("Cargo"));
            if let Some(g) = guesses.first().filter(|g| own_name && g.distance <= 1) {
                reports = ctx.mined(&g.ore)?;
            } else if let Some(g) = guesses.first() {
                reports = ctx.mined(&g.ore)?;
                let others: Vec<Value> = guesses[1..]
                    .iter()
                    .take(4)
                    .map(|o| json!({"key": o.ore, "name": o.name}))
                    .collect();
                marker = Some(json!({
                    "asked": q,
                    "used": {"key": g.ore, "name": g.name},
                    "others": others,
                    "note": format!("no ore named {q:?}; this answer is about the closest ore name, {}. If that is not the one meant, say so rather than answering as if it were.", g.name),
                }));
            }
        }
    }
    let mut out = Vec::new();
    let spawns = ctx.mining_spawns()?;
    for r in &mut reports {
        for b in &mut r.belts {
            let system = crate::hints::system_name(b.system.as_deref(), &b.location);
            b.body = Some(spawn_place(&spawns, &b.location, b.body.as_deref()));
            b.system = system;
        }
        let r = &*r;
        let quality = ctx.quality(&r.ore, std::slice::from_ref(r))?;
        // The game's own spelling where the element's differs ("Sileron" is Stileron).
        let name = quality
            .first()
            .map(|q| bare_ore(&q.name).trim_start_matches("Raw "))
            .filter(|n| !n.is_empty() && !n.contains(['_', '@']))
            .unwrap_or(&r.name);
        out.push(json!({
            "ore": r.ore,
            "name": name,
            "rocks": r.rocks,
            "belts": camel(page(&r.belts, a)?),
            "spots": camel(page(&r.spots, a)?),
            "quality": camel(json!(quality.first())),
            "app": more::app_link("mining", &r.name),
        }));
    }
    let nothing = out.is_empty() && harvested.is_empty();
    let mut v = with_header(
        ctx,
        json!({
            "matches": out.len(),
            "results": out,
            "note": "belt spawnShare is a weight comparable only between rows of one kind; spots are loot areas whose slots can place the rock; quality steps are the values the game shows, with shares estimated from a normal curve cut to min-max",
        }),
    );
    if let Some(r) = reports.first() {
        let view = more::MapView {
            ore: Some(&r.ore),
            ..more::MapView::default()
        };
        if let Some(m) = more::labs_map(&ctx.ch.name, &view) {
            v["map"] = json!(m);
        }
    }
    if let Some(m) = marker {
        v["inexact"] = m;
    }
    if nothing {
        v["note"] = json!(format!(
            "no ore, mineral or harvestable named {q:?} in this build's spawn data. That is about the name: try another spelling, or scan_signature without arguments for the rocks there are"
        ));
    }
    if !harvested.is_empty() {
        v["harvested"] = json!(harvested);
        v["note"] = json!(
            "not an ore: a harvestable picked by hand, with the bodies where it grows (where_found answers it too). spawnShare is a weight comparable only between spawn-table rows; a planet file gives the ground and a density (unit not stated) instead"
        );
    }
    Ok(v)
}

fn scan_signature(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let spawns = ctx.mining_spawns()?;
    let asked = match a.0.get("signature") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_f64()
                .or_else(|| {
                    v.as_str()
                        .and_then(|s| s.trim().replace(',', "").parse().ok())
                })
                .filter(|n: &f64| n.is_finite() && *n > 0.0)
                .ok_or_else(|| ToolError("signature must be a number above 0".into()))?,
        ),
    };
    let body = match asked {
        Some(sig) => {
            let (matches, guess) = scan_lookup(&spawns, sig);
            let mut v = json!({
                "signature": sig,
                "matches": matches,
                "note": "rocks x one rock's signature = the number scanned (a cluster shows the sum; that is how the scanner behaves, not a record). Several rows can fit one number",
            });
            if guess {
                v["inexact"] = json!(
                    "no rock count adds up to this signature exactly: these are the closest, each `off` by that much"
                );
            }
            v
        }
        None => {
            let mut rows = scan_table(&spawns);
            if let Some(ore) = a.str("ore") {
                let w = words(ore);
                rows.retain(|r| r.names.iter().any(|n| all_words(n, &w)));
            }
            json!({
                "total": rows.len(),
                "signatures": rows,
                "note": "one rock's RS signature; a cluster shows a multiple of it. Plain deposits share 4000 and the asteroid types 4700 to 4900: those rows do not tell the ore",
            })
        }
    };
    Ok(with_header(ctx, body))
}

/// Object keys from `snake_case` (the app contract's types) to `camelCase` (every tool's
/// answer), all the way down.
fn camel(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let mut out = String::with_capacity(k.len());
                    let mut up = false;
                    for c in k.chars() {
                        if c == '_' {
                            up = true;
                        } else if up {
                            out.extend(c.to_uppercase());
                            up = false;
                        } else {
                            out.push(c);
                        }
                    }
                    (out, camel(v))
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(camel).collect()),
        other => other,
    }
}

fn how_to_obtain(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let corpus = ctx.corpus(true, true)?;
    let q = a.need("item")?;
    let vehicle = more::vehicle_sellers(
        ctx,
        q,
        a.str("at"),
        corpus.d.terminals.as_deref().unwrap_or(&[]),
    );
    // Ships whose names hold the words asked ("Cutlass"), offered beside the items.
    let like = match vehicle {
        Some(_) => None,
        None => more::vehicles_like(ctx, q),
    };
    let report = first_report(ctx, &corpus, q, a.str("at"));
    // Ships Wikelo gives: looked for when the words name a ship, or no item exactly.
    let unsure = report.as_ref().map_or(true, |(_, _, m)| m.is_some());
    let traded = if vehicle.is_some() || like.is_some() || unsure {
        recipes::trades_for_ship(ctx, q)
    } else {
        Vec::new()
    };
    let (n, mut reports, mut marker) = match report {
        Ok(r) => r,
        Err(_) if vehicle.is_some() || like.is_some() || !traded.is_empty() => {
            (0, Vec::new(), None)
        }
        Err(e) => return Err(e),
    };
    if !traded.is_empty() && marker.is_some() {
        // The words name a ship he gives, not the item they are closest to.
        reports.clear();
        marker = None;
    }
    if vehicle.is_some() {
        reports.retain(|r| r.item.name.trim().eq_ignore_ascii_case(q.trim()));
        marker = None;
    }
    let owner = match a.str("owned_by") {
        Some(who) => Some(owned::select(ctx.ch, who)?),
        None => None,
    };
    let mut out = Vec::new();
    for r in &reports {
        let s = where_summary(r, Some(corpus.shops_loaded));
        let mut v = serde_json::to_value(&s).map_err(|e| ToolError(e.to_string()))?;
        if !r.blueprints.is_empty() {
            let bps: Vec<Value> = r
                .blueprints
                .iter()
                .map(|b| {
                    let mut x = json!({"name": b.display_name.as_deref().unwrap_or(&b.name), "record": b.record_name.as_deref().unwrap_or(&b.name)});
                    if let Some(t) = recipes::craft_time(ctx, b.record_name.as_deref()) {
                        x["craftTimeSeconds"] = json!(t);
                    }
                    if let Some(o) = &owner {
                        x["owned"] = json!(o.owns(b));
                    }
                    x
                })
                .collect();
            v["blueprints"] = json!(bps);
        }
        let trades = recipes::trades_of(ctx, &r.contract_awards);
        if !trades.is_empty() {
            v["wikelo"] = json!(trades);
        }
        let screen = if r.blueprints.is_empty() {
            "loot"
        } else {
            "blueprints"
        };
        if let Some(l) = more::app_link(screen, &r.item.name) {
            v["app"] = json!(l);
        }
        out.push(v);
        add_harvested(ctx, &r.item, out.last_mut());
        add_carried(ctx, &r.item.class_name, out.last_mut());
    }
    let out_len = out.len();
    let mut v = with_header(ctx, json!({"matches": n, "results": out}));
    if let Some(veh) = vehicle {
        v["matches"] = json!(out_len);
        v["vehicle"] = veh;
    }
    if let Some(m) = marker {
        v["inexact"] = m;
    }
    if let Some(names) = like {
        v["vehicles"] = names;
    }
    if !traded.is_empty() {
        v["wikelo"] = json!(traded);
    }
    if let Some(o) = &owner {
        v["ownedBy"] = json!({"characters": o.characters, "owned": o.count});
        if !o.warnings.is_empty() {
            v["ownedBy"]["warnings"] = json!(o.warnings);
        }
    }
    if !corpus.shops_loaded {
        v["notes"] = json!([NO_UEX]);
    }
    Ok(v)
}

fn words(q: &str) -> Vec<String> {
    q.to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn all_words(hay: &str, w: &[String]) -> bool {
    let h = hay.to_lowercase();
    w.iter().all(|x| h.contains(x.as_str()))
}

fn mission(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let w = words(a.need("query")?);
    let ty = a.str("type").map(str::to_lowercase);
    let missions = ctx.json("game-missions")?;
    let strings = |k: &Value| -> String {
        ["name", "title", "giver", "recordName", "type"]
            .iter()
            .filter_map(|f| k.get(*f).and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let rows: Vec<Value> = missions
        .get("missions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| all_words(&strings(m), &w))
        .filter(|m| {
            ty.as_ref().is_none_or(|t| {
                m.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|x| x.eq_ignore_ascii_case(t))
            })
        })
        .map(|m| compact(m, 2))
        .collect();
    // Contracts: from blueprint rewards and item awards.
    let blueprints = ctx.json("game-blueprints")?;
    let pool_weights = pool_totals(&blueprints);
    let bps: Vec<BlueprintLike> = field(&blueprints, "blueprints")?;
    let awards: Vec<ContractAward> = field(&*ctx.json("game-item-sources")?, "contractAwards")?;
    let mut contracts: Vec<(String, Value)> = Vec::new();
    fn slot(contracts: &mut Vec<(String, Value)>, name: &str, mission: Option<&str>) -> usize {
        if let Some(i) = contracts.iter().position(|(n, _)| n == name) {
            return i;
        }
        let missions: Vec<&str> = mission.into_iter().collect();
        contracts.push((
            name.to_string(),
            json!({"contract": name, "missions": missions, "blueprints": [], "items": []}),
        ));
        contracts.len() - 1
    }
    for b in &bps {
        for r in b.rewarded_by.iter().flatten() {
            let Some(c) = r.contract.as_deref() else {
                continue;
            };
            let hay = format!(
                "{c} {} {}",
                r.mission.as_deref().unwrap_or(""),
                r.pool.as_deref().unwrap_or("")
            );
            if !all_words(&hay, &w) {
                continue;
            }
            let i = slot(&mut contracts, c, r.mission.as_deref());
            let e = &mut contracts[i].1;
            if let Some(m) = r.mission.as_deref()
                && let Some(list) = e["missions"].as_array_mut()
                && !list.iter().any(|x| x == m)
            {
                list.push(json!(m));
            }
            let name = b.display_name.as_deref().unwrap_or(&b.name);
            if let Some(list) = e["blueprints"].as_array_mut()
                && !list
                    .iter()
                    .any(|x| x["name"] == name && x["pool"] == json!(r.pool))
            {
                let weights = r.pool.as_deref().and_then(|p| {
                    let (total, each) = pool_weights
                        .iter()
                        .find(|(n, ..)| n == p)
                        .map(|(_, t, e)| (t, e))?;
                    let tail = b.record_name.as_deref().unwrap_or(&b.name);
                    let tail = tail.rsplit('.').next().unwrap_or(tail);
                    let w = each.iter().find(|(n, _)| n.eq_ignore_ascii_case(tail))?.1;
                    Some((w, *total))
                });
                let mut row = json!({"name": name, "pool": r.pool, "chance": r.chance, "app": more::app_link("blueprints", name)});
                if let Some((w, total)) = weights {
                    row["weight"] = json!(w);
                    row["poolWeight"] = json!(total);
                }
                list.push(row);
            }
        }
    }
    for aw in &awards {
        let title = aw.title.as_deref().unwrap_or_default();
        if !all_words(&format!("{} {} {title}", aw.contract, aw.generator), &w) {
            continue;
        }
        let i = slot(&mut contracts, &aw.contract, None);
        if let Some(t) = &aw.title {
            contracts[i].1["title"] = json!(t);
        }
        if aw.not_for_release {
            contracts[i].1["notForRelease"] = json!(true);
        }
        if let Some(list) = contracts[i].1["items"].as_array_mut() {
            list.push(json!({"item": aw.item, "amount": aw.amount}));
        }
    }
    let contracts: Vec<Value> = contracts.into_iter().map(|(_, v)| compact(&v, 0)).collect();
    Ok(with_header(
        ctx,
        json!({"missions": page(&rows, a)?, "contracts": page(&contracts, a)?}),
    ))
}

/// `game-blueprints` `rewardPools`: per pool its total weight and each blueprint's weight
/// (by the blueprint record's short name).
type PoolWeights = Vec<(String, f64, Vec<(String, f64)>)>;

fn pool_totals(blueprints: &Value) -> PoolWeights {
    blueprints
        .get("rewardPools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let each: Vec<(String, f64)> = p
                .get("blueprints")?
                .as_array()?
                .iter()
                .filter_map(|b| {
                    Some((
                        b.get("blueprint")?.as_str()?.to_string(),
                        b.get("weight").and_then(Value::as_f64).unwrap_or(1.0),
                    ))
                })
                .collect();
            let total = each.iter().map(|(_, w)| w).sum();
            Some((p.get("name")?.as_str()?.to_string(), total, each))
        })
        .collect()
}

/// `FactionReputation_Lawful_BountyHuntersGuild` -> `Bounty Hunters Guild`: the id without
/// its kind and law prefixes, words split at capitals.
fn faction_label(id: &str) -> String {
    let mut s = id;
    for p in ["FactionReputation_", "Lawful_", "Unlawful_"] {
        s = s.strip_prefix(p).unwrap_or(s);
    }
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, c) in cs.iter().enumerate() {
        if *c == '_' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|j| cs[j]);
        let next_lower = cs.get(i + 1).is_some_and(|n| n.is_lowercase());
        if c.is_uppercase()
            && prev.is_some_and(|p| p.is_lowercase() || (p.is_uppercase() && next_lower))
            && !out.ends_with(' ')
        {
            out.push(' ');
        }
        out.push(*c);
    }
    out
}

/// Most earlier contracts a row names for a completed-contract condition.
const MAX_UNLOCKERS: usize = 3;

/// Standing record name -> (rank name, the reputation it starts at), of `game-reputation`.
type Ranks = HashMap<String, (String, Option<f64>)>;

fn standing_ranks(reputation: &Value) -> Ranks {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    reputation
        .get("standings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some((
                s(r, "recordName")?,
                (
                    s(r, "displayName").or_else(|| s(r, "name"))?,
                    r.get("minReputation").and_then(Value::as_f64),
                ),
            ))
        })
        .collect()
}

/// A contract's reputation requirement with its ranks named.
fn standing_row(v: &Value, ranks: &Ranks) -> Value {
    let rank = |record: Option<&Value>| -> Option<Value> {
        let name = record?.as_str()?;
        Some(match ranks.get(name) {
            Some((n, rep)) => json!({"rank": n, "rep": rep}),
            None => json!({"rank": name.rsplit('.').next().unwrap_or(name)}),
        })
    };
    let mut o = json!({
        "faction": v.get("faction").and_then(Value::as_str).map(faction_label),
        "scope": v.get("scope"),
        "from": rank(v.get("minStanding")),
        "to": rank(v.get("maxStanding")),
    });
    if v.get("exclude").and_then(Value::as_bool) == Some(true) {
        o["not"] = json!(true);
    }
    compact(&o, 0)
}

fn contract(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let w = words(a.need("query")?);
    let unreleased = a.0.get("unreleased").and_then(Value::as_bool) == Some(true);
    let owner = match a.str("owned_by") {
        Some(who) => Some(owned::select(ctx.ch, who)?),
        None => None,
    };
    // Pool contents only when ownership is asked (the blueprints are a large read).
    let pool_data = match &owner {
        Some(_) => {
            let b = ctx.json("game-blueprints")?;
            let p = pool_totals(&b);
            Some((b, p))
        }
        None => None,
    };
    let data = ctx.json("game-contracts")?;
    let reputation = ctx.json("game-reputation")?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let ranks = standing_ranks(&reputation);
    let standing = |v: &Value| standing_row(v, &ranks);
    let contracts = data
        .get("contracts")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let title_of = |c: &Value| {
        s(c, "title")
            .or_else(|| s(c, "debugName"))
            .unwrap_or_default()
    };
    // Completion tag -> titles of the contracts that grant it.
    let mut unlocks: HashMap<String, Vec<String>> = HashMap::new();
    for c in contracts {
        for t in c
            .pointer("/results/completionTags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(tag) = t.get("tag").and_then(Value::as_str) {
                let titles = unlocks.entry(tag.to_string()).or_default();
                let title = title_of(c);
                if !titles.contains(&title) {
                    titles.push(title);
                }
            }
        }
    }
    // Completion tag -> titles of the contracts that require it (what finishing one unlocks).
    let mut unlocked_by_tag: HashMap<String, Vec<String>> = HashMap::new();
    for c in contracts {
        let flagged = |k: &str| c.get(k).and_then(Value::as_bool) == Some(true);
        if flagged("notForRelease") || flagged("workInProgress") {
            continue;
        }
        for t in c
            .pointer("/requires/completedTags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|t| {
                t.get("required")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .filter_map(Value::as_str)
        {
            let titles = unlocked_by_tag.entry(t.to_string()).or_default();
            let title = title_of(c);
            if !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    let item_names: HashMap<String, String> = ctx
        .items()
        .ok()
        .map(|i| {
            i.list
                .iter()
                .map(|x| (x.class_name.to_lowercase(), x.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let item_label = |stem: &str| {
        item_names
            .get(&stem.to_lowercase())
            .cloned()
            .unwrap_or_else(|| stem.to_string())
    };
    // Contract codename -> what a Wikelo trade takes. The contract records do not hold it;
    // read only when such a contract matches (`handIns` stays away when it cannot be read).
    let trades: std::cell::OnceCell<HashMap<String, Value>> = std::cell::OnceCell::new();
    let hand_ins = |c: &Value| -> Option<Value> {
        if s(c, "contractor").as_deref() != Some("Wikelo") {
            return None;
        }
        trades
            .get_or_init(|| {
                let Ok(d) = ctx.json(WIKELO_TRADES) else {
                    return HashMap::new();
                };
                let list = |v: &Value, k: &str| -> Vec<Value> {
                    v.get(k)
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default()
                };
                let mut out = HashMap::new();
                for t in list(&d, "trades") {
                    let items: Vec<Value> = list(&t, "handIns")
                        .iter()
                        .map(|h| {
                            json!({
                                "item": s(h, "item").map(|i| item_label(&i)),
                                "amount": h.get("amount"),
                                "kind": h.get("kind"),
                            })
                        })
                        .collect();
                    for name in list(&t, "contracts").iter().filter_map(Value::as_str) {
                        if !items.is_empty() {
                            out.insert(name.to_string(), json!(items));
                        }
                    }
                }
                out
            })
            .get(&s(c, "debugName")?)
            .cloned()
    };
    // One row per distinct (needs, gives): its places merged.
    let mut rows: Vec<(String, Value, Vec<String>, usize, f64)> = Vec::new();
    for c in contracts {
        let flagged = |k: &str| c.get(k).and_then(Value::as_bool) == Some(true);
        if !unreleased && (flagged("notForRelease") || flagged("workInProgress")) {
            continue;
        }
        let hay = [
            "title",
            "debugName",
            "contractor",
            "missionType",
            "generator",
            "handler",
        ]
        .iter()
        .filter_map(|k| c.get(*k).and_then(Value::as_str))
        .chain(c.pointer("/standing/faction").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ");
        if !all_words(&hay, &w) && !all_words(&faction_label(&hay), &w) {
            continue;
        }
        let rq = c.get("requires").cloned().unwrap_or_default();
        let rs = c.get("results").cloned().unwrap_or_default();
        let av = c.get("availability").cloned().unwrap_or_default();
        let completed: Vec<Value> = rq
            .get("completedTags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let tags: Vec<&str> = t
                    .get("required")?
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                if tags.is_empty() {
                    return None;
                }
                let mut of: Vec<String> = Vec::new();
                for tag in &tags {
                    for title in unlocks.get(*tag).into_iter().flatten() {
                        if !of.contains(title) {
                            of.push(title.clone());
                        }
                    }
                }
                let more = of.len().saturating_sub(MAX_UNLOCKERS);
                of.truncate(MAX_UNLOCKERS);
                let mut o =
                    json!({"count": t.get("requiredCount").cloned().unwrap_or(json!(1)), "of": of});
                if more > 0 {
                    o["more"] = json!(more);
                }
                Some(o)
            })
            .collect();
        let needs = compact(
            &json!({
                "standing": c.get("standing").map(standing),
                "reputation": rq.get("reputation").and_then(Value::as_array).map(|v| v.iter().map(standing).collect::<Vec<_>>()),
                "crimeStat": rq.get("crimeStat"),
                "completed": (!completed.is_empty()).then_some(completed),
                "buyIn": c.get("buyIn"),
                "handIns": hand_ins(c),
            }),
            0,
        );
        let payout = match rs.get("fixedReward") {
            Some(f) => {
                json!({"amount": f.get("reward"), "max": f.get("max"), "currency": f.get("currencyType")})
            }
            None if rs.get("calculatedReward").and_then(Value::as_bool) == Some(true) => {
                json!("calculated")
            }
            None => Value::Null,
        };
        let gives = compact(
            &json!({
                "payout": payout,
                "reputation": rs.get("reputation").and_then(Value::as_array).map(|v| v.iter().map(|r| json!({
                    "faction": r.get("faction").and_then(Value::as_str).map(faction_label),
                    "scope": r.get("scope"),
                    "amount": r.get("amount"),
                })).collect::<Vec<_>>()),
                "items": rs.get("items").and_then(Value::as_array).map(|v| v.iter().map(|i| json!({
                    "item": i.get("item").and_then(Value::as_str).map(item_label),
                    "amount": i.get("amount"),
                    "choice": i.get("choice"),
                })).collect::<Vec<_>>()),
                "blueprintPools": rs.get("blueprintPools").and_then(Value::as_array).map(|v| v.iter().map(|p| {
                    let mut x = p.clone();
                    if let (Some(o), Some((b, pools)), Some(name)) = (&owner, &pool_data, p.get("pool").and_then(Value::as_str))
                        && let Some((have, of, _)) = pool_owned(b, pools, name, o)
                    {
                        x["owned"] = json!(format!("{have}/{of}"));
                    }
                    x
                }).collect::<Vec<_>>()),
                "badges": rs.get("badges"),
                "scenarioProgress": rs.get("scenarioProgress"),
            }),
            0,
        );
        let on = |k: &str| av.get(k).and_then(Value::as_bool) == Some(true);
        let unlocks = {
            let mut u: Vec<String> = Vec::new();
            for t in rs
                .get("completionTags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                for title in t
                    .get("tag")
                    .and_then(Value::as_str)
                    .and_then(|t| unlocked_by_tag.get(t))
                    .into_iter()
                    .flatten()
                {
                    if !u.contains(title) && *title != title_of(c) {
                        u.push(title.clone());
                    }
                }
            }
            (!u.is_empty()).then(|| {
                let more = u.len().saturating_sub(MAX_UNLOCKERS);
                u.truncate(MAX_UNLOCKERS);
                if more > 0 {
                    json!({"contracts": u, "more": more})
                } else {
                    json!({"contracts": u})
                }
            })
        };
        let row = compact(
            &json!({
                "title": title_of(c),
                "contractor": c.get("contractor"),
                "type": c.get("missionType"),
                "illegal": c.get("illegal").filter(|x| x.as_bool() == Some(true)),
                "needs": needs,
                "gives": gives,
                "onceOnly": on("onceOnly").then_some(true),
                "unlocks": unlocks,
                "cooldown": on("hasPersonalCooldown").then(|| av.get("personalCooldownTime").cloned()).flatten(),
            }),
            0,
        );
        let key = row.to_string();
        let places: Vec<String> = rq
            .get("localities")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        let order = c
            .pointer("/standing/minStanding")
            .and_then(Value::as_str)
            .and_then(|r| ranks.get(r))
            .and_then(|(_, rep)| *rep)
            .unwrap_or(f64::MIN);
        match rows.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, _, p, n, _)) => {
                *n += 1;
                for x in places {
                    if !p.contains(&x) {
                        p.push(x);
                    }
                }
            }
            None => rows.push((key, row, places, 1, order)),
        }
    }
    rows.sort_by(|x, y| {
        x.4.total_cmp(&y.4)
            .then_with(|| x.1["title"].as_str().cmp(&y.1["title"].as_str()))
    });
    let out: Vec<Value> = rows
        .into_iter()
        .map(|(_, mut row, places, n, _)| {
            if !places.is_empty() {
                row["where"] = json!(places);
            }
            if n > 1 {
                row["variants"] = json!(n);
            }
            row
        })
        .collect();
    let mut v = json!({
        "contracts": page(&out, a)?,
        "note": "standing from/to: the rank range the contract is offered in, rep = the reputation that rank starts at. payout \"calculated\": the server works it out, the records hold no amount. cooldown: as the record states it, no unit given (values fit minutes). completed: earlier contracts to finish first (count of them, `of` the ones that unlock it). handIns: what a Wikelo trade takes. where: mission localities",
    });
    if let Some(o) = &owner {
        v["ownedBy"] = owned_summary(o);
    }
    Ok(with_header(ctx, v))
}

/// Blueprints of a pool an answer lists before the rest are only counted.
const MAX_POOL_BLUEPRINTS: usize = 20;
/// Contracts of a pool an answer lists before the rest are only counted.
const MAX_POOL_CONTRACTS: usize = 10;

/// A blueprint of `game-blueprints` by its record's short name, as the owned store reads it.
fn blueprint_by_tail(list: &[Value], tail: &str) -> Option<BlueprintLike> {
    let b = list.iter().find(|b| {
        b.get("recordName")
            .and_then(Value::as_str)
            .is_some_and(|r| {
                r.rsplit('.')
                    .next()
                    .is_some_and(|t| t.eq_ignore_ascii_case(tail))
            })
    })?;
    serde_json::from_value(b.clone()).ok()
}

/// How many of a pool's blueprints `owner` owns, of how many, and the names not owned.
fn pool_owned(
    blueprints: &Value,
    pools: &PoolWeights,
    pool: &str,
    owner: &owned::OwnedView,
) -> Option<(usize, usize, Vec<String>)> {
    let list = blueprints.get("blueprints").and_then(Value::as_array)?;
    let (_, _, each) = pools.iter().find(|(n, ..)| n == pool)?;
    let mut have = 0;
    let mut missing = Vec::new();
    for (tail, _) in each {
        match blueprint_by_tail(list, tail) {
            Some(b) if owner.owns(&b) => have += 1,
            Some(b) => missing.push(b.display_name.unwrap_or(b.name)),
            None => missing.push(tail.clone()),
        }
    }
    Some((have, each.len(), missing))
}

fn owned_summary(owner: &owned::OwnedView) -> Value {
    let mut v = json!({"characters": owner.characters, "owned": owner.count});
    if !owner.warnings.is_empty() {
        v["warnings"] = json!(owner.warnings);
    }
    v
}

fn reward_pools(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let w = words(a.need("query")?);
    let owner = match a.str("owned_by") {
        Some(who) => Some(owned::select(ctx.ch, who)?),
        None => None,
    };
    let blueprints = ctx.json("game-blueprints")?;
    let list = blueprints
        .get("blueprints")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    // A blueprint record's short name -> its display name.
    let shown = |tail: &str| -> String {
        list.iter()
            .find(|b| {
                b.get("recordName")
                    .and_then(Value::as_str)
                    .is_some_and(|r| {
                        r.rsplit('.')
                            .next()
                            .is_some_and(|t| t.eq_ignore_ascii_case(tail))
                    })
            })
            .and_then(|b| s(b, "displayName").or_else(|| s(b, "name")))
            .unwrap_or_else(|| tail.to_string())
    };
    // Pool -> the contracts that award from it, one row per contract.
    let mut awards: Vec<(String, Vec<Value>)> = Vec::new();
    for r in list.iter().flat_map(|b| {
        b.get("rewardedBy")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    }) {
        let (Some(pool), Some(contract)) = (s(r, "pool"), s(r, "contract")) else {
            continue;
        };
        let i = awards
            .iter()
            .position(|(p, _)| *p == pool)
            .unwrap_or_else(|| {
                awards.push((pool.clone(), Vec::new()));
                awards.len() - 1
            });
        if !awards[i]
            .1
            .iter()
            .any(|x| x["contract"] == contract.as_str())
        {
            awards[i].1.push(json!({
                "contract": contract,
                "mission": r.get("mission"),
                "generator": r.get("generator"),
                "chance": r.get("chance"),
            }));
        }
    }
    let mut rows = Vec::new();
    let pools = pool_totals(&blueprints);
    for (pool, total, each) in pools.iter().cloned() {
        let names: Vec<(String, f64)> = each.iter().map(|(t, w)| (shown(t), *w)).collect();
        let by = awards
            .iter()
            .find(|(p, _)| *p == pool)
            .map_or(&[][..], |(_, v)| v.as_slice());
        let hay = format!(
            "{pool} {} {}",
            names
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            by.iter()
                .flat_map(
                    |x| ["contract", "mission", "generator"].map(|k| x[k].as_str().unwrap_or(""))
                )
                .collect::<Vec<_>>()
                .join(" ")
        );
        if !all_words(&hay, &w) {
            continue;
        }
        // The blueprints asked for first, then by weight.
        let mut names = names;
        names.sort_by(|x, y| {
            all_words(&y.0, &w)
                .cmp(&all_words(&x.0, &w))
                .then(y.1.total_cmp(&x.1))
        });
        let share = |wt: f64| {
            if total > 0.0 {
                (wt / total * 1e4).round() / 1e4
            } else {
                0.0
            }
        };
        let mut row = json!({
            "pool": pool,
            "blueprintCount": names.len(),
            "blueprints": names.iter().take(MAX_POOL_BLUEPRINTS)
                .map(|(n, wt)| json!({"name": n, "weight": wt, "share": share(*wt)}))
                .collect::<Vec<_>>(),
            "awardedByCount": by.len(),
            "awardedBy": by.iter().take(MAX_POOL_CONTRACTS).map(|x| compact(x, 0)).collect::<Vec<_>>(),
        });
        if by.is_empty() {
            row["note"] = json!("no mission in the data awards from this pool");
        }
        if let Some(o) = &owner
            && let Some((have, of, missing)) = pool_owned(&blueprints, &pools, &pool, o)
        {
            row["owned"] = json!(format!("{have}/{of}"));
            row["missing"] = json!(
                missing
                    .into_iter()
                    .take(MAX_POOL_BLUEPRINTS)
                    .collect::<Vec<_>>()
            );
        }
        rows.push(row);
    }
    // Pools with a source first.
    rows.sort_by_key(|r| r["awardedByCount"].as_u64() == Some(0));
    let mut v = json!({
        "pools": page(&rows, a)?,
        "note": "chance: that the contract awards from the pool on completion; share: weight / the pool's total, one blueprint per award (inferred from the weights, not stated). Lists are capped; the counts are whole",
    });
    if let Some(o) = &owner {
        v["ownedBy"] = owned_summary(o);
    }
    Ok(with_header(ctx, v))
}

/// Numeric leaves as dotted paths.
fn numbers(v: &Value, prefix: &str, out: &mut Vec<(String, f64)>) {
    match v {
        Value::Number(n) => {
            if let Some(x) = n.as_f64() {
                out.push((prefix.to_string(), x));
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                if k == "id" {
                    continue;
                }
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                numbers(x, &p, out);
            }
        }
        Value::Array(a) if a.len() <= 16 => {
            for (i, x) in a.iter().enumerate() {
                numbers(x, &format!("{prefix}[{i}]"), out);
            }
        }
        _ => {}
    }
}

fn compare(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let keys: Vec<String> =
        a.0.get("keys")
            .and_then(Value::as_array)
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
    if !(2..=4).contains(&keys.len()) {
        return tool_err("keys: give 2 to 4 class names, ship keys or names");
    }
    let mut idents = Vec::new();
    let mut markers = Vec::new();
    let mut also: Vec<Value> = Vec::new();
    let mut nums: Vec<Vec<(String, f64)>> = Vec::new();
    for k in &keys {
        let f = find_thing(ctx, k)?;
        markers.extend(f.inexact);
        if !f.also.is_empty() {
            also.push(json!({"asked": k, "matches": f.also}));
        }
        let (ident, stats) = describe(ctx, &f.thing)?;
        let mut n = Vec::new();
        if let Some(s) = &stats {
            let rec = s.get("record").unwrap_or(s);
            numbers(rec, "", &mut n);
        }
        idents.push(ident);
        nums.push(n);
    }
    // Rows in the first-seen field order, fields at least two share.
    let mut fields: Vec<String> = Vec::new();
    for n in &nums {
        for (f, _) in n {
            if !fields.contains(f) {
                fields.push(f.clone());
            }
        }
    }
    let mut rows: Vec<(bool, Value)> = Vec::new();
    for f in fields {
        let vals: Vec<Option<f64>> = nums
            .iter()
            .map(|n| n.iter().find(|(k, _)| *k == f).map(|(_, v)| *v))
            .collect();
        if vals.iter().filter(|v| v.is_some()).count() < 2 {
            continue;
        }
        let first = vals.iter().flatten().next().copied();
        let differ = vals.iter().any(|v| *v != first);
        if !differ && !a.bool("all") {
            continue;
        }
        rows.push((differ, json!({"field": f, "values": vals})));
    }
    rows.sort_by_key(|(d, _)| !*d);
    let rows: Vec<Value> = rows.into_iter().map(|(_, v)| v).collect();
    let mut v = with_header(
        ctx,
        json!({"items": idents.iter().map(|i| json!({"key": i["key"], "name": i["name"], "kind": i["kind"]})).collect::<Vec<_>>()}),
    );
    v["rows"] = page(&rows, a)?;
    if !markers.is_empty() {
        v["inexact"] = json!(markers);
    }
    if !also.is_empty() {
        v["alsoMatches"] = json!(also);
    }
    if rows.is_empty() {
        v["notes"] = json!([
            "no numeric stats in common (different kinds of item, or no stats dataset for their type)"
        ]);
    }
    Ok(v)
}

/// The channel's loose `global.ini`, parsed, and whether StarOrg Codex wrote it.
pub struct Applied {
    pub ini: StockIni,
    pub ours: bool,
}

type AppliedCache = Mutex<Option<(PathBuf, u64, std::time::SystemTime, Arc<Applied>)>>;

fn applied(cache: &AppliedCache, store: &Store, ch: &ChannelSource) -> Option<Arc<Applied>> {
    let path = starorg_core::paths::find_existing_ci(&ch.dir, starorg_core::config::LOOSE_INI)
        .ok()
        .flatten()?;
    let meta = std::fs::metadata(&path).ok()?;
    let (len, mtime) = (meta.len(), meta.modified().ok()?);
    let mut c = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((p, l, t, a)) = c.as_ref()
        && *p == path
        && *l == len
        && *t == mtime
    {
        return Some(a.clone());
    }
    let bytes = std::fs::read(&path).ok()?;
    let sha: String = {
        use sha2::Digest;
        sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let ours = store
        .cfg
        .our_outputs
        .iter()
        .any(|s| s.eq_ignore_ascii_case(&sha));
    let a = Arc::new(Applied {
        ini: StockIni::parse(bytes),
        ours,
    });
    *c = Some((path, len, mtime, a.clone()));
    Some(a)
}

fn string(ctx: &Ctx<'_>, a: &Args<'_>, cache: &AppliedCache) -> ToolResult<Value> {
    let data = ctx.json(strings::NAME)?;
    let table = data
        .get("strings")
        .and_then(Value::as_object)
        .ok_or_else(|| ToolError("the string table has no strings".into()))?;
    let applied = applied(cache, ctx.store, ctx.ch);
    let row = |k: &str, stock: Option<&Value>| -> Value {
        let mut v = json!({"key": k, "stock": stock});
        if let Some(ap) = &applied {
            let now = ap.ini.value(k);
            if now != stock.and_then(Value::as_str) {
                v[if ap.ours { "enhanced" } else { "installed" }] = json!(now);
            }
        }
        v
    };
    let applied_note = match &applied {
        Some(a) if a.ours => {
            "enhanced = the text StarOrg Codex applied to this channel (only where it differs from stock)"
        }
        Some(_) => {
            "installed = text of a global.ini in the channel that StarOrg Codex did not write (another tool's)"
        }
        None => "nothing applied to this channel: the game shows the stock text",
    };
    let mut v = if let Some(k) = a.str("key") {
        let stock = table.get(k).or_else(|| {
            table
                .iter()
                .find(|(x, _)| x.eq_ignore_ascii_case(k))
                .map(|(_, v)| v)
        });
        if stock.is_none() && applied.as_ref().and_then(|ap| ap.ini.value(k)).is_none() {
            return tool_err(format!("no string key {k} in this build"));
        }
        with_header(ctx, json!({"string": row(k, stock)}))
    } else if let Some(q) = a.str("search") {
        let q = q.to_lowercase();
        let hits: Vec<Value> = table
            .iter()
            .filter(|(k, v)| {
                k.to_lowercase().contains(&q)
                    || v.as_str().is_some_and(|s| s.to_lowercase().contains(&q))
            })
            .map(|(k, v)| row(k, Some(v)))
            .collect();
        with_header(ctx, json!({"strings": page(&hits, a)?}))
    } else {
        return tool_err("give a key or a search text");
    };
    v["note"] = json!(applied_note);
    Ok(v)
}

/// `items` -> `game-item-tags`, `ships` -> `game-ships`, `strings` -> the string table.
fn dataset_name(s: &str) -> ToolResult<String> {
    let s = s.trim().to_ascii_lowercase();
    let s = s.strip_suffix(".json").unwrap_or(&s).to_string();
    let base = match s.as_str() {
        "items" | "item-tags" => "game-item-tags".to_string(),
        "strings" | "string" | "text" => strings::NAME.to_string(),
        "components" => "game-ship-components".to_string(),
        "wikelo" => "game-wikelo-trades".to_string(),
        other if other.starts_with("game-") => other.to_string(),
        other => format!("game-{other}"),
    };
    if crate::worker::extractable().contains(&base.as_str()) {
        Ok(base)
    } else {
        tool_err(format!(
            "unknown dataset {s}; one of: {}",
            crate::worker::extractable()
                .iter()
                .map(|d| d.trim_start_matches("game-"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

const KEY_FIELDS: &[&str] = &[
    "id",
    "recordName",
    "className",
    "guid",
    "key",
    "code",
    "name",
];

/// Rows without a field of their own to tell them by (the missions of `game-blueprints`) are
/// told by these two together, where that is unique in both builds.
const PAIR_KEY: &[&str] = &["generator", "contract"];

/// The fields that identify a record in both lists; none: its position does.
fn key_fields(a: &[Value], b: &[Value]) -> &'static [&'static str] {
    let all = |k: &str| {
        a.iter()
            .chain(b)
            .all(|x| x.get(k).is_some_and(|v| v.is_string() || v.is_number()))
    };
    if let Some(i) = KEY_FIELDS.iter().position(|k| all(k)) {
        return &KEY_FIELDS[i..=i];
    }
    let unique = |l: &[Value]| {
        let mut seen = HashSet::new();
        l.iter().all(|v| seen.insert(key_of(v, PAIR_KEY, 0)))
    };
    if PAIR_KEY.iter().all(|k| all(k)) && unique(a) && unique(b) {
        PAIR_KEY
    } else {
        &[]
    }
}

fn key_of(v: &Value, fields: &[&str], i: usize) -> String {
    if fields.is_empty() {
        return format!("#{i}");
    }
    let parts: Vec<String> = fields
        .iter()
        .map(|k| match v.get(*k) {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => format!("#{i}"),
        })
        .collect();
    parts.join(" / ")
}

fn label(v: &Value) -> Option<String> {
    ["displayName", "name", "className", "recordName"]
        .iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str).map(str::to_string))
}

fn leaf_diff(a: &Value, b: &Value, path: &str, out: &mut Vec<Value>) {
    if out.len() >= 8 || a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                leaf_diff(
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    &p,
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                leaf_diff(p, q, &format!("{path}[{i}]"), out);
            }
        }
        _ => out.push(json!({"path": path, "from": compact(a, 4), "to": compact(b, 4)})),
    }
}

fn diff(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let ds = dataset_name(a.need("dataset")?)?;
    let from_ch = ctx.ch;
    let to_ch = ctx.store.channel(a.str("to").or(Some(&from_ch.name)))?;
    let (from_label, from_val) = match a.str("from_build") {
        // A build cached here with this dataset usable wins (it has the descriptions); else,
        // online, the published one.
        Some(b)
            // The local copy first: it answers without the network.
            if !cached_usable(ctx.store, from_ch, b, &ds)
                && published_build(ctx.store, b)?.is_some() =>
        {
            published_side(ctx.store, b, &ds)?
        }
        Some(b) => {
            let builds = ctx.store.cached_builds(from_ch);
            let Some((name, dir)) = builds.iter().find(|(n, _)| n == b || n.starts_with(b)) else {
                return tool_err(format!(
                    "no cached build {b} for {}; cached: {}",
                    from_ch.name,
                    builds
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            (
                format!("{} {name}", from_ch.name),
                ctx.store.json_in(from_ch, dir, &ds, false)?,
            )
        }
        None => {
            if to_ch.name == from_ch.name && a.str("to_build").is_none() {
                return tool_err(
                    "give `to` (another channel), `from_build` (an older build) or `to_build`",
                );
            }
            (
                format!(
                    "{} {}",
                    from_ch.name,
                    from_ch.build.as_deref().unwrap_or("?")
                ),
                ctx.store.json(from_ch, &ds)?,
            )
        }
    };
    let (to_label, to_val) = match a.str("to_build") {
        Some(b) => published_side(ctx.store, b, &ds)?,
        None => (
            format!("{} {}", to_ch.name, to_ch.build.as_deref().unwrap_or("?")),
            ctx.store.json(to_ch, &ds)?,
        ),
    };
    let filter = a.str("match").map(str::to_lowercase);
    let keep = |k: &str| filter.as_ref().is_none_or(|f| k.to_lowercase().contains(f));
    let named = |k: &str, v: &Value| keep(k) || label(v).is_some_and(|n| keep(&n));
    // A change in how this dataset is read between the two sides' `_schema` versions: changes
    // under its paths are a data correction, not a game change (none today: inert until a
    // file of a newer version exists).
    let correction = {
        use starorg_core::schema_corrections::{between, schema_in};
        between(&ds, schema_in(&from_val), schema_in(&to_val))
    };
    let mut corrected: Vec<String> = Vec::new();
    // Without what only one build's data was read with, which would mark every record.
    let mut notes: Vec<String> = Vec::new();
    let (from_val, to_val) = recipes::comparable(&ds, from_val, to_val, &mut notes);
    let mut changes: Vec<Value> = Vec::new();
    let mut summary = Map::new();
    let empty = Map::new();
    let (fa, fb) = (
        from_val.as_object().unwrap_or(&empty),
        to_val.as_object().unwrap_or(&empty),
    );
    let collections: Vec<&String> = fb
        .keys()
        .chain(fa.keys().filter(|k| !fb.contains_key(*k)))
        .filter(|k| !k.starts_with('_') && k.as_str() != "summary")
        .collect();
    for coll in collections {
        let (x, y) = (fa.get(coll), fb.get(coll));
        let (mut added, mut removed, mut changed) = (0, 0, 0);
        match (x, y) {
            (Some(Value::Array(p)), Some(Value::Array(q))) => {
                let k = key_fields(p, q);
                let pm: Vec<(String, &Value)> = p
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (key_of(v, k, i), v))
                    .collect();
                let qm: Vec<(String, &Value)> = q
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (key_of(v, k, i), v))
                    .collect();
                let pi: std::collections::HashMap<&str, &Value> =
                    pm.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                let qi: std::collections::HashMap<&str, &Value> =
                    qm.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                for (key, v) in &qm {
                    match pi.get(key.as_str()) {
                        None => {
                            added += 1;
                            if named(key, v) {
                                changes.push(json!({"collection": coll, "key": key, "name": label(v), "change": "added"}));
                            }
                        }
                        Some(old) if *old != *v => {
                            use std::borrow::Cow;
                            let (old, v): (Cow<Value>, Cow<Value>) = match correction {
                                Some(c) => (Cow::Owned(c.strip(old)), Cow::Owned(c.strip(v))),
                                None => (Cow::Borrowed(*old), Cow::Borrowed(*v)),
                            };
                            if old == v {
                                corrected.push(key.clone());
                                continue;
                            }
                            let (old, v) = (old.as_ref(), v.as_ref());
                            changed += 1;
                            if named(key, v) {
                                let mut f = Vec::new();
                                leaf_diff(old, v, "", &mut f);
                                changes.push(json!({"collection": coll, "key": key, "name": label(v), "change": "changed", "fields": f}));
                            }
                        }
                        _ => {}
                    }
                }
                for (key, v) in &pm {
                    if !qi.contains_key(key.as_str()) {
                        removed += 1;
                        if named(key, v) {
                            changes.push(json!({"collection": coll, "key": key, "name": label(v), "change": "removed"}));
                        }
                    }
                }
            }
            (Some(Value::Object(p)), Some(Value::Object(q))) => {
                // A dataset-level entry the correction covers (`rules.flightModel`).
                let covered = |k: &str| correction.is_some_and(|c| c.covers(&[coll.as_str(), k]));
                for (key, v) in q {
                    if covered(key) {
                        continue;
                    }
                    match p.get(key) {
                        None => {
                            added += 1;
                            if keep(key) {
                                changes.push(json!({"collection": coll, "key": key, "change": "added", "to": compact(v, 4)}));
                            }
                        }
                        Some(old) if old != v => {
                            changed += 1;
                            if keep(key) {
                                changes.push(json!({"collection": coll, "key": key, "change": "changed", "from": compact(old, 4), "to": compact(v, 4)}));
                            }
                        }
                        _ => {}
                    }
                }
                for (key, v) in p {
                    if !q.contains_key(key) && !covered(key) {
                        removed += 1;
                        if keep(key) {
                            changes.push(json!({"collection": coll, "key": key, "change": "removed", "from": compact(v, 4)}));
                        }
                    }
                }
            }
            _ => {}
        }
        if added + removed + changed > 0 {
            summary.insert(
                coll.clone(),
                json!({"added": added, "removed": removed, "changed": changed}),
            );
        }
    }
    let mut v = json!({
        "dataset": ds,
        "from": from_label,
        "to": to_label,
        "summary": summary,
        "changes": page(&changes, a)?,
    });
    if let Some(c) = correction
        && !corrected.is_empty()
    {
        notes.insert(0, c.note(corrected.len()));
        // The records that differ only by it, by key (the first 50).
        corrected.truncate(50);
        v["corrected"] = json!(corrected);
    }
    // Named as the newer side names them, where it can.
    let names = Ctx::for_channel(ctx.store, Some(&to_ch.name));
    let names = names.as_ref().unwrap_or(ctx);
    recipes::diff_details(
        names,
        &ds,
        (&from_val, &to_val),
        &keep,
        a,
        &mut v,
        &mut notes,
    )?;
    if !notes.is_empty() {
        v["notes"] = json!(notes);
    }
    Ok(v)
}

fn status(store: &Store) -> ToolResult<Value> {
    let channels: Vec<Value> = store
        .cfg
        .channels
        .iter()
        .map(|ch| {
            let current = store.build_dir(ch);
            let builds: Vec<Value> = store
                .cached_builds(ch)
                .into_iter()
                .map(|(name, dir)| {
                    // What this version may serve there (its own files, or an earlier
                    // version's stamped for its code).
                    let mut ds: Vec<String> = crate::stamps::listed(&dir)
                        .into_iter()
                        .map(|(d, _)| d.to_string())
                        .collect();
                    ds.sort();
                    // This version's extractions, by dataset (other versions sharing the
                    // folder record theirs under their own keys).
                    let extraction: std::collections::BTreeMap<String, _> =
                        Store::measurements(&dir)
                            .into_iter()
                            .filter(|(k, m)| *k == crate::stamps::stem(&m.dataset))
                            .map(|(_, m)| (m.dataset.clone(), m))
                            .collect();
                    json!({"build": name, "current": dir == current, "datasets": ds,
                           "extraction": extraction})
                })
                .collect();
            json!({"channel": ch.name, "build": ch.build,
                   "source": if ch.dump_only { "published dumps only (no game install)" } else { "game install" },
                   "note": ch.dump_only.then_some(crate::store::DUMP_ONLY_NOTE),
                   "default": store.default_channel().is_some_and(|d| d.name == ch.name),
                   "cached": builds})
        })
        .collect();
    Ok(json!({
        "channels": channels,
        "server": {"rss": crate::rss::now(), "loaded": store.loaded()},
        "uexFolder": store.cfg.uex_dir.as_ref()
            .map(|d| crate::arguments::without_home(&d.display().to_string())),
        "uexPresent": store.uex(PRICES_FILE).is_some(),
        "network": if store.cfg.uex_api.is_some() || store.cfg.wiki_api.is_some() {
            "online: published game data dumps from GitHub (voidput/sc-gamedata-dumps), prices from UEX (uexcorp.space) and articles from starcitizen.tools and star-citizen.wiki, over HTTPS; only the words of a question that needs them are sent, no data about you"
        } else if store.cfg.prebuilt.is_some() {
            "online: published game data dumps from GitHub (voidput/sc-gamedata-dumps) over HTTPS; no data about you is sent"
        } else {
            "none: this server makes no network request and listens on this computer only"
        },
    }))
}

/// The tool layer: dispatch by name.
pub struct Tools {
    pub store: Store,
    applied: AppliedCache,
    shops: Mutex<Option<ShopCache>>,
    /// Held while the Loot screen's index is looked up or built, so a list and a detail
    /// asked at once build it once.
    loot: Mutex<()>,
}

/// The shop index of one pair of UEX files (the store's parsed values: a replaced file is a
/// new value) and one set of item data.
/// The shop index with what it was built from: the UEX files' stamp ([`Store::uex_stamp`],
/// the one rule every UEX-derived cache follows) and the item data that linked it.
struct ShopCache {
    stamp: crate::store::UexStamp,
    linked: Option<String>,
    index: Arc<ShopIndex>,
}

impl Tools {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            applied: Mutex::new(None),
            shops: Mutex::new(None),
            loot: Mutex::new(()),
        }
    }

    fn uex_folder(&self) -> Option<String> {
        self.store
            .cfg
            .uex_dir
            .as_ref()
            .map(|d| d.display().to_string())
    }

    /// The shop index over the UEX files, `None` while either is missing. `ctx`: the build
    /// whose item data names and links rows (item-tags, plus the ship items of
    /// ship-components when that is there); with `ctx.extract` false only cached data is read.
    pub fn shop_index(&self, ctx: Option<&Ctx<'_>>) -> Option<Arc<ShopIndex>> {
        // Taken before the files are read: a fetch in between only costs one more rebuild.
        let stamp = self.store.uex_stamp();
        let prices = self.store.uex(PRICES_FILE)?;
        let terminals = self.store.uex(TERMINALS_FILE)?;
        // (build label, item-tags, ship items item-tags lacks)
        let items = ctx.and_then(|c| {
            let base = c.items().ok()?;
            let label = format!(
                "{} {}",
                c.ch.name,
                c.ch.build.as_deref().unwrap_or("unknown build")
            );
            Some((label, base, c.extra_items().ok()))
        });
        // The cache key: which build, and how many items it had.
        let linked = items.as_ref().map(|(l, b, x)| {
            format!(
                "{l}/{}/{}",
                b.list.len(),
                x.as_ref().map_or(0, |x| x.list.len())
            )
        });
        let mut g = self.shops.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = g.as_ref()
            && c.stamp == stamp
            && c.linked == linked
        {
            return Some(c.index.clone());
        }
        let mut ship_items = false;
        let (label, list) = match items {
            Some((l, base, extra)) => {
                let mut v = base.list.clone();
                if let Some(x) = extra {
                    ship_items = true;
                    v.extend(x.list.iter().cloned());
                }
                (Some(l), v)
            }
            None => (None, Vec::new()),
        };
        let mut index = index_from_files(&prices, &terminals, &list, label);
        index.ship_items = ship_items;
        let index = Arc::new(index);
        *g = Some(ShopCache {
            stamp,
            linked,
            index: index.clone(),
        });
        Some(index)
    }

    /// The item data of a channel as cached (nothing is extracted); `None` without one.
    fn cached_ctx(&self, channel: Option<&str>) -> Option<Ctx<'_>> {
        let mut ctx = Ctx::for_channel(&self.store, channel).ok()?;
        ctx.extract = false;
        Some(ctx)
    }

    /// The app's Shops screen: every shop by system and place. Reads the UEX files and the
    /// channel's cached item data only.
    pub fn shop_directory(&self, channel: Option<&str>) -> ShopDirectory {
        let ctx = self.cached_ctx(channel);
        let mut d = match self.shop_index(ctx.as_ref()) {
            Some(ix) => ix.directory(self.uex_folder()),
            None => crate::shops::missing_directory(self.uex_folder()),
        };
        d.items_outdated =
            !d.ship_items && self.outdated(channel, &["game-item-tags", "game-ship-components"]);
        d
    }

    /// Extract what the Shops screen links rows with, for the channel's current build:
    /// `game-item-tags` and `game-ship-components` (the ship guns, missiles and components
    /// item-tags lacks). Each runs in the extraction worker under the memory limit; a cached
    /// one is not extracted again. The app's "Read game data" calls this.
    pub fn warm_shop_links(&self, channel: &str) -> ToolResult<()> {
        let ctx = Ctx::for_channel(&self.store, Some(channel))?;
        ctx.items()?;
        ctx.extra_items()?;
        Ok(())
    }

    /// One shop's rows for the Shops screen.
    pub fn shop_items(&self, channel: Option<&str>, terminal: u64) -> ShopItems {
        let ctx = self.cached_ctx(channel);
        match self.shop_index(ctx.as_ref()) {
            Some(ix) => ix.items(terminal, self.uex_folder()),
            None => crate::shops::missing_items(self.uex_folder()),
        }
    }

    /// The Shops screen's item search: the items `query` matches (fuzzy, game and UEX names)
    /// and the shops of the one `key` names, else of the best match.
    pub fn shop_item_search(
        &self,
        channel: Option<&str>,
        query: &str,
        key: Option<&str>,
    ) -> crate::shops::ShopItemSearch {
        let ctx = self.cached_ctx(channel);
        match self.shop_index(ctx.as_ref()) {
            Some(ix) => ix.search_items(query, key, self.uex_folder()),
            None => crate::shops::missing_item_search(self.uex_folder(), query),
        }
    }

    /// Whether the UEX commodity files are there, read through [`Store::uex`] (parsed once
    /// per file version).
    fn market_meta(&self) -> crate::commodities::MarketMeta {
        let prices = self.store.uex(COMMODITY_PRICES_FILE);
        let terminals = self.store.uex(TERMINALS_FILE);
        crate::commodities::MarketMeta {
            loaded: prices.is_some() && terminals.is_some(),
            fetched: prices
                .as_ref()
                .and_then(|p| p.get("_fetched")?.as_str().map(str::to_string)),
            folder: self.uex_folder(),
        }
    }

    /// The build's commodities as the browser reads them, parsed once per build (nothing is
    /// extracted here). Else the screen's state: `NotRead` while `game-commodities` is not
    /// cached, `Outdated` when it is but cannot be used (another version of the app read it,
    /// or it does not load into this version's types; said once in the activity log).
    fn commodity_data(
        &self,
        ctx: &Ctx<'_>,
    ) -> Result<
        Arc<starorg_gamedata::query::commodities::CommodityData>,
        starorg_gamedata::query::commodities::CommodityDataState,
    > {
        use starorg_gamedata::query::commodities::CommodityDataState;
        const DATASET: &str = "game-commodities";
        ctx.store
            .typed(&ctx.dir, "commodity-data", || {
                serde_json::from_value((*ctx.json(DATASET)?).clone())
                    .map_err(|e| ToolError(format!("{DATASET}: {e}")))
            })
            .map_err(|e| {
                if !crate::stamps::file(&ctx.dir, DATASET).is_file()
                    && !crate::stamps::legacy_file(&ctx.dir, DATASET).is_file()
                {
                    return CommodityDataState::NotRead;
                }
                // A refused file is said by the store already (asking again costs no hashing:
                // the store remembers the verdict); one being written now is not outdated; a
                // file that does not load is said here, once per folder and error.
                match ctx.store.refused(&ctx.dir, DATASET) {
                    Some(r) if !r.needs_reading() => CommodityDataState::NotRead,
                    Some(_) => CommodityDataState::Outdated,
                    None => {
                        ctx.store.say_once(
                            format!("unloadable:{}:{DATASET}:{}", ctx.dir.display(), e.0),
                            format!("MCP: {} cannot use its cached {}", ctx.ch.name, e.0),
                        );
                        CommodityDataState::Outdated
                    }
                }
            })
    }

    /// The app's Commodities screen: every tradable resource of the channel's build, as
    /// list rows only. Reads cached data only; the rows are built once per build.
    pub fn commodity_list(&self, channel: Option<&str>) -> crate::commodities::CommodityDirectory {
        use crate::commodities::{CommodityDataState, commodity_list, empty_directory};
        let market = self.market_meta();
        let Some(ctx) = channel.and_then(|c| self.cached_ctx(Some(c))) else {
            return empty_directory(CommodityDataState::NoChannel, market);
        };
        let data = match self.commodity_data(&ctx) {
            Ok(d) => d,
            Err(state) => return empty_directory(state, market),
        };
        let rows = ctx
            .store
            .typed(&ctx.dir, "commodity-list", || Ok(commodity_list(&data)))
            .map(|r| (*r).clone())
            .unwrap_or_default();
        crate::commodities::CommodityDirectory {
            state: CommodityDataState::Ready,
            build: Some(format!(
                "{} {}",
                ctx.ch.name,
                ctx.ch.build.as_deref().unwrap_or("unknown build")
            )),
            commodities: rows,
            market,
        }
    }

    /// The display names of the channel's commodities by record id (lower case). Reads cached
    /// data only; `None` while there is none this version can use.
    pub fn commodity_names(&self, channel: &str) -> Option<Arc<HashMap<String, String>>> {
        let ctx = self.cached_ctx(Some(channel))?;
        let data = self.commodity_data(&ctx).ok()?;
        ctx.store
            .typed(&ctx.dir, "commodity-names", || {
                Ok(starorg_gamedata::query::commodities::commodity_names(&data))
            })
            .ok()
    }

    /// One resource in full for the Commodities screen: forms, quality, volatility, cargo,
    /// where it is mined (cached mining data only) and kiosk prices (UEX files, ranked once
    /// per set of files and build).
    pub fn commodity_detail(
        &self,
        channel: Option<&str>,
        id: &str,
    ) -> crate::commodities::CommodityInfo {
        use crate::commodities::{CommodityDataState, CommodityInfo, Kiosks, kiosks_from_files};
        let Some(ctx) = channel.and_then(|c| self.cached_ctx(Some(c))) else {
            return CommodityInfo {
                state: CommodityDataState::NoChannel,
                commodity: None,
            };
        };
        let data = match self.commodity_data(&ctx) {
            Ok(d) => d,
            Err(state) => {
                return CommodityInfo {
                    state,
                    commodity: None,
                };
            }
        };
        let kiosks = ctx
            .store
            .typed_uex(&ctx.dir, "commodity-kiosks", || {
                let folder = self.uex_folder();
                Ok(
                    match (
                        self.store.uex(COMMODITY_PRICES_FILE),
                        self.store.uex(TERMINALS_FILE),
                    ) {
                        (Some(p), Some(t)) => kiosks_from_files(
                            &p,
                            &t,
                            &starorg_gamedata::query::commodities::quality_resources(&data),
                            folder,
                        ),
                        _ => Kiosks::missing(folder),
                    },
                )
            })
            .unwrap_or_else(|_| Arc::new(Kiosks::missing(self.uex_folder())));
        let commodity = starorg_gamedata::query::commodities::commodity_detail(
            &data,
            id,
            |q| ctx.mined(q).ok(),
            |r| kiosks.market(&r.name),
        );
        CommodityInfo {
            state: CommodityDataState::Ready,
            commodity,
        }
    }

    /// `game-bodies` of the channel's current build, cached data only (never an extraction;
    /// `None` while it is not read): the Live cockpit's quantum floor per planet and moon.
    pub fn cached_bodies(&self, channel: &str) -> Option<Arc<Value>> {
        self.cached_ctx(Some(channel))?.json("game-bodies").ok()
    }

    /// `game-weapons` of the channel's current build, cached data only (never an extraction;
    /// `None` while it is not read): the Live cockpit's names for the fitted guns.
    pub fn cached_weapons(&self, channel: &str) -> Option<Arc<Value>> {
        self.cached_ctx(Some(channel))?.json("game-weapons").ok()
    }

    /// `game-starmap` of the channel's current build, cached data only (never an extraction;
    /// `None` while it is not read): the places an open contract's words name.
    pub fn cached_starmap(&self, channel: &str) -> Option<Arc<Value>> {
        self.cached_ctx(Some(channel))?.json("game-starmap").ok()
    }

    /// Extract `game-starmap` for the channel's current build, as [`Self::warm_mining`] does its
    /// datasets. The app's "Read game data" calls this.
    pub fn warm_starmap(&self, channel: &str) -> ToolResult<()> {
        Ctx::for_channel(&self.store, Some(channel))?.json("game-starmap")?;
        Ok(())
    }

    /// Extract what the Mining tab adds to the commodities, for the channel's current build:
    /// `game-mining` (rock physics), `game-weapons` (mining laser power) and `game-bodies`
    /// (each place's radius, gravity and air). Each runs in the extraction worker under the
    /// memory limit; a cached one is not extracted again. The app's "Read game data" calls
    /// this.
    pub fn warm_mining(&self, channel: &str) -> ToolResult<()> {
        let ctx = Ctx::for_channel(&self.store, Some(channel))?;
        ctx.json("game-mining")?;
        ctx.json("game-weapons")?;
        ctx.json("game-bodies")?;
        Ok(())
    }

    /// The build's Mining tab index, built once per build and again whenever one of
    /// [`MINING_DATASETS`] appears or changes on disk ("Read game data" adds them). Cached
    /// data only; else the state [`Self::commodity_data`] gives. Missing mining spawns or loot
    /// areas leave the places or spots empty and the index says they are not read.
    fn mining_index(
        &self,
        ctx: &Ctx<'_>,
    ) -> Result<Arc<starorg_gamedata::query::mining::MiningIndex>, crate::mining::CommodityDataState>
    {
        use crate::mining::{CommodityDataState, ElementIn, WeaponIn, build_index, rows};
        let data = self.commodity_data(ctx)?;
        ctx.store
            .typed_files(&ctx.dir, "mining-index", MINING_DATASETS, || {
                let spawns = ctx.mining_spawns().ok();
                // Not read yet (or unreadable): the places show no body numbers.
                let bodies = ctx.bodies().ok();
                let areas = ctx
                    .store
                    .typed(&ctx.dir, "loot-areas", || {
                        field::<Vec<LootArea>>(&*ctx.json("game-item-sources")?, "areas")
                    })
                    .ok();
                let elements: Option<Vec<ElementIn>> = ctx
                    .json("game-mining")
                    .ok()
                    .map(|v| rows(&v, "mineableElements"));
                let weapons: Option<Vec<WeaponIn>> = ctx
                    .json("game-weapons")
                    .ok()
                    .map(|v| rows(&v, "shipWeapons"));
                Ok(build_index(
                    &data,
                    spawns.as_deref(),
                    areas.as_deref().map(Vec::as_slice),
                    elements.as_deref(),
                    weapons.as_deref(),
                    bodies.as_deref(),
                ))
            })
            .map_err(|e| {
                ctx.store.say_once(
                    format!("unloadable:{}:mining-index:{}", ctx.dir.display(), e.0),
                    format!("MCP: {} cannot build its Mining tab: {}", ctx.ch.name, e.0),
                );
                CommodityDataState::Outdated
            })
    }

    /// The app's Mining tab: every mineable resource of the channel's build, as list rows.
    /// Cached data only; built once per build ([`Self::mining_index`]).
    pub fn mining_list(&self, channel: Option<&str>) -> crate::mining::MiningDirectory {
        use crate::mining::{CommodityDataState, directory, empty_directory};
        let Some(ctx) = channel.and_then(|c| self.cached_ctx(Some(c))) else {
            return empty_directory(CommodityDataState::NoChannel);
        };
        let ix = match self.mining_index(&ctx) {
            Ok(ix) => ix,
            Err(state) => return empty_directory(state),
        };
        let mut d = directory(
            &ix,
            Some(format!(
                "{} {}",
                ctx.ch.name,
                ctx.ch.build.as_deref().unwrap_or("unknown build")
            )),
        );
        let missing: Vec<&str> = [
            (!d.spawns_read, "game-mining-spawns"),
            (!d.spots_read, "game-item-sources"),
            (!d.physics, "game-mining"),
        ]
        .into_iter()
        .filter_map(|(m, ds)| m.then_some(ds))
        .collect();
        d.partial_outdated = !missing.is_empty() && self.outdated(channel, &missing);
        d
    }

    /// The app's signature lookup on the Mining tab: the same answer as the `scan_signature`
    /// tool. Cached data only.
    pub fn mining_scan(&self, channel: Option<&str>, signature: f64) -> crate::mining::MiningScan {
        use crate::mining::{CommodityDataState, empty_scan, scan};
        let Some(ctx) = channel.and_then(|c| self.cached_ctx(Some(c))) else {
            return empty_scan(CommodityDataState::NoChannel, signature);
        };
        match ctx.mining_spawns() {
            Ok(spawns) => scan(&spawns, signature),
            Err(_) if self.outdated(channel, &["game-mining-spawns"]) => {
                empty_scan(CommodityDataState::Outdated, signature)
            }
            Err(_) => empty_scan(CommodityDataState::NotRead, signature),
        }
    }

    /// One mineral in full for the Mining tab: places with their quality, rock profile,
    /// difficulty and laser estimate, and the hand-placed spots.
    pub fn mining_detail(&self, channel: Option<&str>, id: &str) -> crate::mining::MiningInfo {
        use crate::mining::{CommodityDataState, MiningInfo};
        let Some(ctx) = channel.and_then(|c| self.cached_ctx(Some(c))) else {
            return MiningInfo {
                state: CommodityDataState::NoChannel,
                mineral: None,
            };
        };
        match self.mining_index(&ctx) {
            Ok(ix) => MiningInfo {
                state: CommodityDataState::Ready,
                mineral: ix.detail(id).cloned(),
            },
            Err(state) => MiningInfo {
                state,
                mineral: None,
            },
        }
    }

    pub fn definitions(&self) -> Vec<ToolDef> {
        let mut defs = definitions(&self.store.channel_names());
        if self.store.cfg.uex_api.is_some() {
            defs.extend(uex_definitions());
        }
        if self.store.cfg.wiki_api.is_some() {
            defs.extend(wiki_definitions());
        }
        if self.designs().is_some() {
            defs.extend(crate::designs::definitions());
        }
        defs
    }

    /// The app folders while the player lets an assistant draft cockpit designs (read now).
    pub fn designs(&self) -> Option<&starorg_core::appdirs::AppDirs> {
        let dirs = self.store.cfg.designs.as_ref()?;
        crate::designs::allowed(dirs).then_some(dirs)
    }

    /// The Loot screen of a channel's build ([`crate::loot::LootScreen`]), built once per
    /// build from the cached loot corpus (nothing is extracted: "Read game data" does that)
    /// and kept in the store's per-build cache; `None` while item-tags, loot or item-sources
    /// is not cached.
    fn loot_screen(&self, channel: Option<&str>) -> Option<Arc<crate::loot::LootScreen>> {
        let ctx = self.cached_ctx(channel)?;
        let _one = self.loot.lock().unwrap_or_else(|e| e.into_inner());
        // Built again once the NPC gear dataset or the string table appears ("Read game
        // data" adds them).
        ctx.store
            .typed_files(
                &ctx.dir,
                "loot-screen",
                &[crate::loot::GEAR_DATASET, starorg_gamedata::strings::NAME],
                || {
                    let c = ctx.corpus(true, false)?;
                    let label = format!(
                        "{} {}",
                        ctx.ch.name,
                        ctx.ch.build.as_deref().unwrap_or("unknown build")
                    );
                    let gear = ctx.npc_gear();
                    let strings = ctx.json(starorg_gamedata::strings::NAME).ok();
                    Ok(crate::loot::LootScreen::build_with_npcs(
                        &c.d,
                        c.index.as_ref(),
                        gear.as_ref(),
                        &crate::carried::org_names(strings.as_deref()),
                        Some(label),
                    ))
                },
            )
            .ok()
    }

    /// The Wikelo screen's index for the channel's current build (cached data only), built
    /// again when one of its datasets changes. `None` while the trades are not cached.
    fn wikelo_screen(&self, channel: Option<&str>) -> Option<Arc<crate::wikelo::WikeloScreen>> {
        self.cached_ctx(channel)?.wikelo_index().ok()
    }

    /// Some of `datasets` is cached for the channel's current build but refused here
    /// ([`Store::refused`]: another version of the app read it, say): a screen says "needs
    /// reading again", not "not read yet". Costs no hashing on a refresh (the store keeps the
    /// verdict).
    fn outdated(&self, channel: Option<&str>, datasets: &[&str]) -> bool {
        self.cached_ctx(channel).is_some_and(|ctx| {
            datasets.iter().any(|d| {
                ctx.store
                    .refused(&ctx.dir, d)
                    .is_some_and(|r| r.needs_reading())
            })
        })
    }

    /// The app's Wikelo screen: every trade (`missing` while the trades are not cached,
    /// `outdated` while they are but cannot be used).
    pub fn wikelo_list(&self, channel: Option<&str>) -> crate::wikelo::WikeloList {
        match self.wikelo_screen(channel) {
            Some(s) => s.list(),
            None if self.outdated(channel, &[WIKELO_TRADES]) => crate::wikelo::outdated_list(),
            None => crate::wikelo::missing_list(),
        }
    }

    /// One trade: rewards, hand-ins expanded through their blueprints, raw totals.
    pub fn wikelo_detail(&self, channel: Option<&str>, id: &str) -> crate::wikelo::WikeloDetail {
        match self.wikelo_screen(channel) {
            Some(s) => s.detail(id),
            None if self.outdated(channel, &[WIKELO_TRADES]) => crate::wikelo::outdated_detail(),
            None => crate::wikelo::missing_detail(),
        }
    }

    /// The Blueprints page's Plan materials index for the channel's current build (cached
    /// data only): the blueprints with item names, no trades. `None` while the blueprints
    /// are not cached.
    fn plan_screen(&self, channel: Option<&str>) -> Option<Arc<crate::wikelo::WikeloScreen>> {
        let ctx = self.cached_ctx(channel)?;
        ctx.store
            .typed_files(
                &ctx.dir,
                "plan-materials",
                crate::wikelo::PLAN_DATASETS,
                || {
                    let blueprints = ctx.json("game-blueprints")?;
                    let label = format!(
                        "{} {}",
                        ctx.ch.name,
                        ctx.ch.build.as_deref().unwrap_or("unknown build")
                    );
                    Ok(crate::wikelo::WikeloScreen::build(
                        &Value::Null,
                        Some(&*blueprints),
                        ctx.json("game-item-tags").ok().as_deref(),
                        ctx.json(starorg_gamedata::strings::NAME).ok().as_deref(),
                        Some(label),
                    ))
                },
            )
            .ok()
    }

    /// One craft of each blueprint `keys` names (finder keys), expanded down to raw
    /// materials, for the Blueprints page's Plan list (`missing` while not cached).
    pub fn plan_materials(
        &self,
        channel: Option<&str>,
        keys: &[String],
    ) -> crate::wikelo::PlanMaterials {
        match self.plan_screen(channel) {
            Some(s) => s.plan_materials(keys),
            None if self.outdated(channel, &["game-blueprints"]) => {
                crate::wikelo::outdated_plan_materials()
            }
            None => crate::wikelo::missing_plan_materials(),
        }
    }

    /// Extract what the Wikelo screen reads for the channel's current build: the trades,
    /// the blueprints, item names and the string table. The app's "Read game data" calls
    /// this; a cached one is not extracted again.
    pub fn warm_wikelo(&self, channel: &str) -> ToolResult<()> {
        let ctx = Ctx::for_channel(&self.store, Some(channel))?;
        for d in crate::wikelo::DATASETS {
            ctx.json(d)?;
        }
        Ok(())
    }

    /// Extract the NPC worn-gear dataset (`game-npc-loadouts`) for the channel's current
    /// build, in the extraction worker under the memory limit; a cached one is not
    /// extracted again. The app's "Read game data" calls this.
    pub fn warm_npc_gear(&self, channel: &str) -> ToolResult<()> {
        let ctx = Ctx::for_channel(&self.store, Some(channel))?;
        self.store
            .file_in(ctx.ch, &ctx.dir, crate::loot::GEAR_DATASET, true)?;
        Ok(())
    }

    /// The app's Loot screen list: every loot area or every item that drops in one, as
    /// summaries (`missing` while the build's loot data is not cached).
    pub fn loot_list(
        &self,
        channel: Option<&str>,
        view: crate::loot::LootView,
    ) -> crate::loot::LootList {
        match self.loot_screen(channel) {
            Some(s) => {
                let mut l = s.list(view);
                if l.gear == crate::loot::LootDataState::Missing
                    && self.outdated(channel, &[crate::loot::GEAR_DATASET])
                {
                    l.gear = crate::loot::LootDataState::Outdated;
                }
                l
            }
            None if self.outdated(channel, LOOT_DATASETS) => crate::loot::outdated_list(view),
            None => crate::loot::missing_list(view),
        }
    }

    /// One area's items or one item's areas for the Loot screen, in groups, likeliest
    /// first; `q`: the filter, the grouping and the groups whose rows to answer
    /// ([`crate::loot::LootScreen::detail`]).
    pub fn loot_detail(
        &self,
        channel: Option<&str>,
        view: crate::loot::LootView,
        id: &str,
        q: &crate::loot::DetailQuery,
    ) -> crate::loot::LootDetail {
        match self.loot_screen(channel) {
            Some(s) => s.detail(view, id, q),
            None if self.outdated(channel, LOOT_DATASETS) => crate::loot::outdated_detail(view),
            None => crate::loot::missing_detail(view),
        }
    }

    /// The explorer's Sources card for a record (`Type.ShortName` or the short name): the
    /// loot containers of the item with exactly that class name, and where the ore it names
    /// is mined. No fuzzy matching: a record that is neither answers an empty card. The
    /// first call per build extracts the datasets it reads (item-tags, loot, item-sources,
    /// mining-spawns), as the tools do.
    pub fn sources(
        &self,
        channel: &str,
        record: &str,
    ) -> ToolResult<crate::sources::RecordSources> {
        let ctx = Ctx::for_channel(&self.store, Some(channel))?;
        let short = record.rsplit('.').next().unwrap_or(record).trim();
        let mined = ctx.mined(record)?;
        let quality = ctx.quality(record, &mined)?;
        let items = ctx.items()?;
        let item = items
            .list
            .iter()
            .find(|i| i.class_name.eq_ignore_ascii_case(short))
            .cloned();
        let (buy, loot) = match item {
            Some(i) => {
                let corpus = ctx.corpus(true, false)?;
                let r = obtain(
                    &corpus.d,
                    &i,
                    corpus.index.as_ref(),
                    &ObtainOptions::default(),
                );
                let folder = self.store.cfg.uex_dir.as_ref();
                let folder = folder.map(|d| d.display().to_string());
                (
                    Some(buy_sources(
                        &r.shops,
                        corpus.shops_loaded,
                        folder,
                        MAX_SHOPS,
                    )),
                    Some(loot_sources(&r, MAX_CONTAINERS, MAX_TABLES)),
                )
            }
            None => (None, None),
        };
        // A resource, cargo holding one, or a mined ore's resource: where it sells best.
        let c = ctx.commodities()?;
        let res = c.resource_of(record).or_else(|| {
            quality
                .iter()
                .find_map(|q| c.resources.iter().find(|r| r.record_name == q.resource))
        });
        let sell = res.map(|r| ctx.sell(&c.resources, r));
        Ok(crate::sources::RecordSources {
            buy,
            sell,
            loot,
            mined,
            quality,
        })
    }

    /// Obtain hints for `global.ini` descriptions (spec obtain-hints): for every item of
    /// item-tags its loot containers and (UEX files present) shops, for every resource the
    /// best commodity kiosk prices (UEX commodity prices present), and for every resource
    /// with a quality spread where it is mined and its quality. Keyed by lower-case class
    /// and resource name; `desc` is left for the caller (apply fills it from its own
    /// `GameData`). The first call per build extracts item-tags, loot, item-sources,
    /// mining-spawns and commodities; a group that fails leaves its lines out and says so
    /// in `warnings`. Kept in memory per build once complete, until a UEX file changes
    /// ([`Store::typed_uex`]; a partial answer is built
    /// again next time, so a raised memory limit takes effect).
    pub fn obtain_hints(&self, channel: &str) -> ToolResult<Arc<crate::hints::BuiltHints>> {
        self.obtain_hints_with(channel, true)
    }

    /// [`Self::obtain_hints`]; with `extract` false only datasets already cached on disk
    /// are read (a missing one is a warning, as a failed one is).
    pub fn obtain_hints_with(
        &self,
        channel: &str,
        extract: bool,
    ) -> ToolResult<Arc<crate::hints::BuiltHints>> {
        self.obtain_hints_until(channel, extract, None)
    }

    /// The channel's complete hints when already built and stored on disk for its current
    /// build (and the UEX files' stamp), without working anything out: cheap.
    pub fn stored_obtain_hints(&self, channel: &str) -> Option<Arc<crate::hints::BuiltHints>> {
        let ctx = Ctx::for_channel(&self.store, Some(channel)).ok()?;
        let b = read_hints(&ctx.dir, &hints_tag(&ctx))?;
        // The launch hooks read only this: the datasets it was built from are in use too, or
        // another version's tidying would take them for unused.
        self.store.mark_datasets_used(&ctx.dir);
        Some(Arc::new(b))
    }

    /// [`Self::obtain_hints_with`] that stops by `deadline` (the launch hooks' budget):
    /// the extractor's own deadline ends the dataset extractions, and the loot pass gives up
    /// once it passes. What was stopped is a warning, so the answer is partial and built
    /// again on the next call.
    pub fn obtain_hints_until(
        &self,
        channel: &str,
        extract: bool,
        deadline: Option<std::time::Instant>,
    ) -> ToolResult<Arc<crate::hints::BuiltHints>> {
        if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
            return tool_err("out of time; left for the next run");
        }
        let mut ctx = Ctx::for_channel(&self.store, Some(channel))?;
        ctx.extract = extract;
        ctx.deadline = deadline;
        let mut partial = None;
        // The NPC loadouts are read by "Read game data" and by an apply (which extracts
        // them); a preview or a launch hook reads only the cache. Hints built without them
        // are complete (a note says so) and built again once they appear.
        let r = ctx.store.typed_uex_files(
            &ctx.dir,
            "obtain-hints",
            &[crate::loot::GEAR_DATASET],
            || {
                // A complete answer is kept on disk too, so a restart does not build it again.
                let tag = hints_tag(&ctx);
                if let Some(b) = read_hints(&ctx.dir, &tag) {
                    ctx.store.mark_datasets_used(&ctx.dir);
                    return Ok(b);
                }
                let b = build_hints(&ctx);
                if b.warnings.is_empty() {
                    // Tagged as the folder is now: building may have extracted datasets.
                    write_hints(&ctx.dir, &hints_tag(&ctx), &b);
                    Ok(b)
                } else {
                    partial = Some(b);
                    tool_err("partial")
                }
            },
        );
        match (r, partial) {
            (_, Some(p)) => Ok(Arc::new(p)),
            (r, None) => r,
        }
    }

    ///
    /// Arguments are first read in the types the tool's schema declares
    /// ([`crate::arguments::checked`]); an error never holds the user's home folder.
    pub fn call(&self, name: &str, args: &Map<String, Value>) -> ToolResult<Value> {
        self.call_with(name, args, &Waiting::look())
    }

    /// [`Self::call`] for a transport that says how `design_draft_wait` may wait; every other tool
    /// answers as with `call`.
    pub fn call_with(
        &self,
        name: &str,
        args: &Map<String, Value>,
        waiting: &Waiting<'_>,
    ) -> ToolResult<Value> {
        self.answer(name, args, waiting)
            .map_err(|e| ToolError(crate::arguments::without_home(&e.0)))
    }

    fn answer(
        &self,
        name: &str,
        args: &Map<String, Value>,
        waiting: &Waiting<'_>,
    ) -> ToolResult<Value> {
        let mut read = None;
        // An argument the tool does not take is an error, not ignored: a misspelt or
        // misheard name would otherwise answer something else without saying so.
        if let Some(def) = self.definitions().into_iter().find(|d| d.name == name) {
            let props = def
                .input_schema
                .get("properties")
                .and_then(Value::as_object);
            let unknown: Vec<&str> = args
                .keys()
                .map(String::as_str)
                .filter(|k| props.is_none_or(|p| !p.contains_key(*k)))
                .collect();
            if !unknown.is_empty() {
                let takes: Vec<&str> = props
                    .map(|p| p.keys().map(String::as_str).collect())
                    .unwrap_or_default();
                return tool_err(format!(
                    "{name} does not take {}; it takes {}",
                    unknown.join(", "),
                    takes.join(", ")
                ));
            }
            read = Some(
                crate::arguments::checked(&def.input_schema, args)
                    .map_err(|e| ToolError(format!("{name}: {e}")))?,
            );
        }
        let a = Args(read.as_ref().unwrap_or(args));
        if name == "status" {
            return status(&self.store);
        }
        if name == "builds" {
            return builds_tool(&self.store, &a);
        }
        // Baked data: answers without a game install.
        if name == "site" {
            return more::site(&self.store, &a);
        }
        if name.starts_with("uex_") {
            return uex_tool(&self.store, name, &a);
        }
        if name.starts_with("wiki_") {
            return wiki_tool(&self.store, name, &a);
        }
        if crate::designs::is_tool(name) {
            // Turned off since the list was read: as if it never was.
            return match self.designs() {
                Some(dirs) => crate::designs::call(dirs, name, &a, waiting),
                None => tool_err(format!("unknown tool {name}")),
            };
        }
        let ctx = Ctx::new(&self.store, &a)?;
        match name {
            "reputation" => more::reputation(&ctx, &a),
            "law" => more::law(&ctx, &a),
            "refine" => more::refine(&ctx, &a),
            "travel" => more::travel(&ctx, &a),
            "cargo" => more::cargo(&ctx, &a),
            "rules" => more::rules(&ctx, &a),
            "planet" => more::planet(&ctx, &a),
            "voice_guide" => more::voice_guide(&ctx, &a),
            "search" => search(&ctx, &a),
            "item" => item(&ctx, &a),
            "where_to_buy" => where_to_buy(&ctx, &a),
            "shop_inventory" => self.shop_tool(&ctx, &a),
            "where_found" => where_found(&ctx, &a),
            "where_mined" => where_mined(&ctx, &a),
            "scan_signature" => scan_signature(&ctx, &a),
            "reward_pools" => reward_pools(&ctx, &a),
            "contract" => contract(&ctx, &a),
            "how_to_obtain" => how_to_obtain(&ctx, &a),
            "blueprint" => recipes::blueprint(&ctx, &a),
            "wikelo" => recipes::wikelo(&ctx, &a),
            "mission" => mission(&ctx, &a),
            "compare" => compare(&ctx, &a),
            "string" => string(&ctx, &a, &self.applied),
            "diff" => diff(&ctx, &a),
            "datasets" => datasets_tool(&ctx),
            "dataset_search" => dataset_search(&ctx, &a),
            "dataset_read" => dataset_read(&ctx, &a),
            other => tool_err(format!("unknown tool {other}")),
        }
    }
}

/// File of [`Tools::obtain_hints`]' complete answer in the build folder's keyed folder:
/// `by-code/obtain-hints.<key>.json` ([`crate::stamps::hints_key`]), one per version of the
/// code, so versions sharing the cache folder never replace each other's.
fn hints_file(dir: &Path) -> std::path::PathBuf {
    crate::stamps::data_dir(dir).join(format!("obtain-hints.{}.json", crate::stamps::hints_key()))
}

/// What the hints on disk were built from: the code that builds them (`HINTS_CODE`, see
/// `build.rs`), the stamps of the build's datasets (a dataset extracted again or taken from
/// a dump since) and the UEX files' stamp. Any difference builds them again.
fn hints_tag(ctx: &Ctx<'_>) -> String {
    format!(
        "{}:{}:{:?}",
        env!("HINTS_CODE"),
        crate::stamps::digest(&ctx.dir),
        ctx.store.uex_stamp()
    )
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HintsOnDisk {
    tag: String,
    hints: crate::hints::BuiltHints,
}

fn read_hints(dir: &Path, tag: &str) -> Option<crate::hints::BuiltHints> {
    let file = hints_file(dir);
    let bytes = std::fs::read(&file).ok()?;
    let d: HintsOnDisk = serde_json::from_slice(&bytes).ok()?;
    let ok = d.tag == tag && d.hints.warnings.is_empty();
    // Last used, for tidying (another version's hints go once unused for a while).
    if ok {
        starorg_core::fsutil::touch(&file);
    }
    ok.then_some(d.hints)
}

/// Best effort: a folder that cannot be written only costs the next start a rebuild.
fn write_hints(dir: &Path, tag: &str, hints: &crate::hints::BuiltHints) {
    let d = HintsOnDisk {
        tag: tag.to_string(),
        hints: hints.clone(),
    };
    let Ok(bytes) = serde_json::to_vec(&d) else {
        return;
    };
    let file = hints_file(dir);
    if file
        .parent()
        .is_none_or(|p| std::fs::create_dir_all(p).is_err())
    {
        return;
    }
    let mut tmp = file.clone().into_os_string();
    tmp.push(format!(".tmp-{}", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn build_hints(ctx: &Ctx<'_>) -> crate::hints::BuiltHints {
    use crate::hints::{
        MAX_CARRIED, MAX_LOOT, MAX_SHOPS, loot_hints, mined_hints, quality_hint, shop_hints,
    };
    use starorg_core::model::ItemObtain;
    use starorg_gamedata::query::obtain::BulkObtain;
    let mut out = crate::hints::BuiltHints::default();
    let items = &mut out.hints.items;
    // Loot and shops: loot needs loot + item-sources; without them, shops alone.
    let corpus = match ctx.corpus(true, false) {
        Ok(c) => Some(c),
        Err(e) => match ctx.corpus(false, false) {
            Ok(c) => {
                out.warnings.push(format!("loot lines left out: {e}"));
                Some(c)
            }
            Err(e) => {
                out.warnings
                    .push(format!("loot and shop lines left out: {e}"));
                None
            }
        },
    };
    if let Some(c) = &corpus {
        let bulk = BulkObtain::new(&c.d, c.index.as_ref());
        let list: Vec<_> = c.d.items.iter().filter(|i| !i.template()).collect();
        // Item type per class, for the bar a Carried by line alone must clear.
        let kinds: std::collections::HashMap<String, Option<&str>> = list
            .iter()
            .map(|i| (i.class_name.to_ascii_lowercase(), i.ty.as_deref()))
            .collect();
        let Some(all_areas) = bulk.areas_all_until(&list, ctx.deadline) else {
            out.warnings
                .push("loot and shop lines left out: out of time; left for the next run".into());
            out.items = out.hints.items.len();
            return out;
        };
        // NPCs that carry it (loadout or body loot): needs the NPC loadouts ("Read game data"
        // and an apply extract them; with `extract` off only the cache is read). Without
        // them the answer is still complete: a note, not a warning, so it is kept (and built
        // again once they appear: the folder's stamps change).
        let carriers = match ctx.npc_gear_until() {
            Err(()) => {
                out.warnings
                    .push("carried-by lines left out: out of time; left for the next run".into());
                None
            }
            Ok(Some(g)) => Some(ctx.carriers_of(&g, &bulk, &list, ctx.extract)),
            Ok(None) => {
                out.notes.push(format!(
                    "carried-by lines left out: the NPC loadouts ({}) are not read for this build yet; Read game data or an apply reads them",
                    crate::loot::GEAR_DATASET
                ));
                None
            }
        };
        for (item, areas) in list.into_iter().zip(all_areas) {
            let (loot, loot_total) = loot_hints(&areas, MAX_LOOT);
            let o = ItemObtain {
                shops: if c.shops_loaded {
                    shop_hints(&bulk.shops(item), MAX_SHOPS)
                } else {
                    Vec::new()
                },
                loot,
                loot_total,
                ..Default::default()
            };
            if !o.is_empty() {
                items.insert(item.class_name.to_ascii_lowercase(), o);
            }
        }
        // Worn items item-tags does not list get their line too. A line alone makes a block
        // only when its best chance clears the item's bar (`stands_alone`); an item with no
        // line is not added at all.
        for (class, groups) in carriers.iter().flat_map(|c| c.items()) {
            let (carried, carried_total) = crate::carried::carrier_hints(groups, MAX_CARRIED);
            if carried.is_empty() {
                continue;
            }
            let has_block = items.get(class).is_some_and(|o| !o.is_empty());
            if !has_block
                && !crate::carried::stands_alone(&carried, kinds.get(class).copied().flatten())
            {
                continue;
            }
            let o = items.entry(class.to_string()).or_default();
            o.carried = carried;
            o.carried_total = carried_total;
        }
    }
    // Mining and quality, per resource with a quality spread.
    let mining = (|| -> ToolResult<()> {
        if ctx.deadline.is_some_and(|d| std::time::Instant::now() >= d) {
            return tool_err("out of time; left for the next run");
        }
        let c = ctx.commodities()?;
        let spawns = ctx.mining_spawns()?;
        let bodies: std::collections::HashMap<String, String> = spawns
            .ore_spawns
            .iter()
            .filter_map(|s| Some((s.location.to_ascii_lowercase(), s.body.clone()?)))
            .collect();
        let body_of = |loc: &str| bodies.get(&loc.to_ascii_lowercase()).cloned();
        let rock_kind = |rock: &str| {
            spawns
                .rocks
                .iter()
                .find(|r| r.rock.eq_ignore_ascii_case(rock))
                .and_then(|r| r.kind.clone())
        };
        for r in c.resources.iter().filter(|r| r.quality.is_some()) {
            let mined = ctx.mined(&r.record_name)?;
            let quality = ctx.quality(&r.record_name, &mined)?;
            let o = ItemObtain {
                mined: mined
                    .iter()
                    .flat_map(|m| mined_hints(m, body_of, rock_kind))
                    .collect(),
                quality: quality
                    .iter()
                    .find(|q| q.resource.eq_ignore_ascii_case(&r.record_name))
                    .and_then(quality_hint),
                ..Default::default()
            };
            if !o.is_empty() {
                items.insert(r.name.to_ascii_lowercase(), o);
            }
        }
        Ok(())
    })();
    if let Err(e) = mining {
        out.warnings
            .push(format!("mining and quality lines left out: {e}"));
    }
    add_sells(ctx, &mut out);
    out.items = out.hints.items.len();
    out
}

/// Adds the commodity sell lines from the UEX commodity prices to `out`, keyed by resource
/// name like the mining lines; `None` (nothing added) when the prices or the commodities
/// dataset are not there, which leaves the sell lines out.
fn add_sells(ctx: &Ctx<'_>, out: &mut crate::hints::BuiltHints) -> Option<()> {
    use crate::hints::{MAX_SELLS, sell_hints};
    let cp = ctx.commodity_prices()?;
    let c = ctx.commodities().ok()?;
    let (ranked, stats) = cp.ranked_with_stats(&c.resources);
    for (resource, rows) in ranked {
        let item = out.hints.items.entry(resource).or_default();
        item.sells = sell_hints(&rows, MAX_SELLS);
        item.sells_total = rows.len();
    }
    out.hints.prices_fetched = cp.fetched;
    out.items = out.hints.items.len();
    out.sell_match = Some(stats);
    Some(())
}

/// Paths a test or caller may want: the UEX folder under a cache dir.
pub fn uex_dir(cache: &Path) -> PathBuf {
    cache.join("uex")
}

/// The UEX files in [`uex_dir`] (as `starorg_net::uex` writes them).
pub const PRICES_FILE: &str = "uex-item-prices.json";
pub const TERMINALS_FILE: &str = "uex-terminals.json";

/// A `shop_inventory` row: [`crate::shops::ShopItemRow`] with camelCase keys, as every tool
/// answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShopToolRow<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    uex_name: Option<&'a str>,
    category: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    price_buy: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price_sell: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<&'a str>,
    stale: bool,
    /// The game class name, when linked.
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<&'a str>,
}

/// Shops listed when a name fits several.
const SHOP_CHOICES: usize = 25;

impl Tools {
    /// `shop_inventory`: one shop's rows, by category, paged.
    fn shop_tool(&self, ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
        let q = a.need("terminal")?;
        let category = match a.str("category") {
            None => None,
            Some(c) => Some(ShopCategory::parse(c).ok_or_else(|| {
                ToolError(format!(
                    "category must be one of {}, not {c:?}",
                    ShopCategory::ALL.map(|c| c.key()).join(", ")
                ))
            })?),
        };
        let Some(ix) = self.shop_index(Some(ctx)) else {
            return Ok(with_header(ctx, json!({"terminal": q, "notes": [NO_UEX]})));
        };
        let found = ix.find(q);
        let source = "UEX (player-reported), not game files";
        let shop = match found.as_slice() {
            [] => {
                return tool_err(format!(
                    "no shop matches {q:?}; give a UEX terminal name or id (where_to_buy with a place lists what the shops there sell)"
                ));
            }
            [one] => *one,
            many => {
                let shops: Vec<Value> = many
                    .iter()
                    .take(SHOP_CHOICES)
                    .map(|s| {
                        let m = &s.summary;
                        json!({"id": m.id, "name": m.name, "location": m.location, "system": m.system, "items": m.items})
                    })
                    .collect();
                return Ok(with_header(
                    ctx,
                    json!({"terminal": q, "matches": many.len(), "shops": shops, "source": source,
                           "notes": ["more than one shop matches; call again with one shop's id as `terminal`"]}),
                ));
            }
        };
        let m = &shop.summary;
        let rows: Vec<ShopToolRow<'_>> = shop
            .items
            .iter()
            .filter(|i| category.is_none_or(|c| i.category == c))
            .map(|i| ShopToolRow {
                name: &i.name,
                uex_name: i.uex_name.as_deref(),
                category: i.category.key(),
                price_buy: i.price_buy,
                price_sell: i.price_sell,
                updated: i.updated.as_deref(),
                stale: i.stale,
                key: i.record.as_ref().map(|r| r.class_name.as_str()),
            })
            .collect();
        let categories: Vec<Value> = m
            .categories
            .iter()
            .map(|c| json!({"category": c.category.key(), "label": c.category.label(), "count": c.count}))
            .collect();
        let mut v = with_header(
            ctx,
            json!({
                "shop": {"id": m.id, "name": m.name, "location": m.location, "system": m.system,
                         "items": m.items, "notOnLive": m.not_on_live, "updated": m.updated},
                "categories": categories,
                "items": page(&rows, a)?,
                "fetched": ix.fetched,
                "linkedWith": ix.linked,
                "source": source,
            }),
        );
        if let Some(c) = category {
            v["category"] = json!(c.key());
        }
        if ix.linked.is_none() {
            v["notes"] = json!([
                "no item data for this build: names are UEX's and no row carries a class name"
            ]);
        }
        Ok(v)
    }
}
