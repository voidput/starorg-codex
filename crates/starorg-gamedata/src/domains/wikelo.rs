//! Wikelo Emporium trades (port of `sc-gamedata/src/domains/wikelo.ts`, written as
//! `game-wikelo-trades`).
//!
//! Wikelo is internally "TheCollector", which is why no record path contains "wikelo". A
//! trade is a `ContractTemplate` whose objective handler carries `HaulingOrder_EntityClass`
//! nodes: deliver this many of that entity.
//!
//! What you receive is not stored on the template. It sits on the contract generator
//! (`contractgenerator/thecollector`), whose contracts each name the template they run and
//! their results: `ContractResult_Item` (an entity and an amount) or weighted
//! `ItemAwardEntityClass` choices. Trades join their contracts on that template path and
//! list `rewards` with `source: "award"`. A trade no contract runs falls back to the reward
//! read from its record name (`TheCollector_Vehicles_Polaris` gives up a Polaris), kept as
//! `rewardInferred` and listed with `source: "inferred"`.
//!
//! Most contracts run one shared template (`itemresourcegathering_thecollector`) and set
//! their own hand-ins through a `HaulingOverride` property override. Each such contract
//! that runs no template trade is a trade of its own (`source: "contract"`): its hand-ins
//! (`HaulingOrderContent_EntityClass`, and `HaulingOrderContent_Resource` in SCU), its
//! awards, its reputation and the blueprint pools it grants.

use crate::collate::locale_compare;
use crate::domain::{Domain, DomainError, ParseContext, field};
use crate::helpers_gameplay::{add_count, by_count_desc, file_ref_stem};
use crate::output::js_key_order;
use crate::localization::localize_str;
use crate::records::{GameRecord, RecordSet, num, ref_path, ref_path_str, ref_short_name, str_};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub static DOMAIN: Wikelo = Wikelo;

pub struct Wikelo;

/// One requirement. Field order is the TS object literal's (`amount, maxAmount, item`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandIn {
    /// Amount required.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_amount: Option<f64>,
    pub item: String,
    /// `"resource"` when `item` is a resource type (`Savrilium`) and the amounts are SCU;
    /// absent for an entity class, counted in units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
}

/// A `BlueprintRewards` result of a contract: a blueprint pool it may grant.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintGrant {
    /// The pool record's short name (`BP_REWARD_CollectorMaterial_003`): game-blueprints
    /// `rewardPools[].name`.
    pub pool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    /// The result's five outcome flags, as for `repRewards`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission_results: Option<Vec<bool>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WikeloTrade {
    pub name: String,
    pub record_name: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Read from the record name, not from a reward field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward_inferred: Option<String>,
    pub hand_ins: Vec<HandIn>,
    /// Generator contracts that run this template (debug names).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contracts: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rewards: Option<Vec<WikeloReward>>,
    /// `ContractResult_LegacyReputation` results of the contracts that run this template,
    /// distinct (see `_assumptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rep_rewards: Option<Vec<TradeRep>>,
    /// `"contract"` when the hand-ins are a generator contract's own (`HaulingOverride`);
    /// absent for a template trade.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
    /// The template a contract trade runs (its file name, `itemresourcegathering_thecollector`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// The contract's `Title` string key and its English text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The contract's `Description` string key; the text is in game-strings-english.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_key: Option<String>,
    /// `generationParams.maxInstancesPerPlayer` (-1: no limit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_per_player: Option<f64>,
    /// Blueprint pools the contracts grant (see `_assumptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blueprint_rewards: Option<Vec<BlueprintGrant>>,
    /// The contract's `notForRelease` flag, only when set.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_for_release: bool,
}

/// One reputation result of a generator contract.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeRep {
    #[serde(flatten)]
    pub amount: RepAmount,
    /// The result's `missionResults`: one flag per mission outcome slot, as the record
    /// gives them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission_results: Option<Vec<bool>>,
}

/// What `repRewards` rests on that the records do not state.
pub const ASSUMPTIONS: &[&str] = &[
    "repRewards[].missionResults: the result's five outcome flags, in record order; which mission outcome each slot is for is not stated in the records (item rewards here are read as success-only when the first flag is set).",
    "Trades with source \"contract\" are generator contracts on the shared template whose HaulingOverride lists the hand-ins; that the override replaces the template's own orders is inferred from the template carrying none. blueprintRewards[].missionResults sets the second flag on every collector contract, never the first: when in the trade the blueprint is granted (on accepting, or on an outcome other than success) is not stated. totalDemand counts entity hand-ins only; resource hand-ins (SCU) are summed in totalResourceDemand.",
];

/// `ContractResult_LegacyReputation` results per generator contract (debug name).
pub fn contract_reputation<'a>(
    records: impl IntoIterator<Item = &'a GameRecord>,
    set: &RecordSet,
) -> HashMap<String, Vec<TradeRep>> {
    fn results(value: &Value, set: &RecordSet, out: &mut Vec<TradeRep>) {
        match value {
            Value::Array(items) => items.iter().for_each(|v| results(v, set, out)),
            Value::Object(obj) => {
                if obj.get("_Type_").and_then(Value::as_str) == Some("ContractResult_LegacyReputation")
                    && let Some(params) = obj.get("contractResultReputationAmounts")
                {
                    let rep = TradeRep {
                        amount: rep_amount(set, params),
                        mission_results: obj.get("missionResults").and_then(Value::as_array).map(
                            |flags| flags.iter().map(|f| f.as_bool() == Some(true)).collect(),
                        ),
                    };
                    if !out.contains(&rep) {
                        out.push(rep);
                    }
                    return;
                }
                obj.values().for_each(|v| results(v, set, out));
            }
            _ => {}
        }
    }
    fn contracts(value: &Value, set: &RecordSet, out: &mut HashMap<String, Vec<TradeRep>>) {
        match value {
            Value::Array(items) => items.iter().for_each(|v| contracts(v, set, out)),
            Value::Object(obj) => {
                if obj.get("_Type_").and_then(Value::as_str) == Some("Contract") {
                    if let Some(name) = str_(obj.get("debugName")) {
                        let mut found = Vec::new();
                        if let Some(r) = obj.get("contractResults") {
                            results(r, set, &mut found);
                        }
                        if !found.is_empty() {
                            out.entry(name.to_string()).or_default().extend(found);
                        }
                    }
                    return;
                }
                obj.values().for_each(|v| contracts(v, set, out));
            }
            _ => {}
        }
    }
    let mut out = HashMap::new();
    for record in records {
        contracts(&record.value, set, &mut out);
    }
    out
}

/// One reward. Field order is the TS object's (`item, amount, weighting, source`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WikeloReward {
    /// Entity class, or for an inferred reward the name fragment read from the record name.
    pub item: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// Relative chance among a contract's weighted choices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weighting: Option<f64>,
    /// `award` or `inferred`.
    pub source: &'static str,
}

/// A generator contract: what template it runs and what it awards on success.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectorContract {
    pub name: String,
    pub id: String,
    pub template: Option<String>,
    /// Awards with `source` still unset (`Omit<WikeloReward, "source">`).
    pub awards: Vec<WikeloReward>,
    /// The contract's own hand-ins (`HaulingOverride`), sorted as a template trade's.
    pub hand_ins: Vec<HandIn>,
    /// `BlueprintRewards` results, pool still a record path.
    pub blueprints: Vec<BlueprintGrant>,
    /// The `Title` string override (`@TheCollector_Recipes_Title_Tiburon`).
    pub title_key: Option<String>,
    pub description_key: Option<String>,
    pub max_per_player: Option<f64>,
    pub not_for_release: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    trades: usize,
    collector_records_without_hand_ins: usize,
    distinct_items_requested: usize,
    with_awarded_reward: usize,
    with_inferred_reward_only: usize,
    reward_mismatch: Vec<RewardMismatch>,
    contracts_without_template_trade: Vec<String>,
    with_rep_rewards: usize,
    /// Trades read from a contract's own hand-ins (`source: "contract"`).
    from_contracts: usize,
}

/// A vehicle trade whose name implies one reward while its awards name another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RewardMismatch {
    pub trade: String,
    pub inferred: String,
    pub awarded: Vec<String>,
}

/// `entityOf`: the last segment of a reference's record path (lower case).
fn entity_of(reference: Option<&Value>) -> Option<String> {
    ref_path(reference).map(|p| p.rsplit('/').next().unwrap_or_default().to_string())
}

/// `contractRewards`: item results under a contract's `contractResults`, weighted choices
/// included, success results only (`missionResults[0]`, or no list at all).
pub fn contract_rewards(results: Option<&Value>) -> Vec<WikeloReward> {
    fn walk(value: &Value, weighting: Option<f64>, out: &mut Vec<WikeloReward>) {
        match value {
            Value::Array(items) => {
                for v in items {
                    walk(v, weighting, out);
                }
            }
            Value::Object(obj) => {
                if let Some(Value::Array(results)) = obj.get("missionResults")
                    && results.first() != Some(&Value::Bool(true))
                {
                    return;
                }
                let award = |amount: &str, weighting: Option<f64>, out: &mut Vec<WikeloReward>| {
                    if let Some(item) = entity_of(obj.get("entityClass")).filter(|i| !i.is_empty()) {
                        out.push(WikeloReward {
                            item,
                            amount: num(obj.get(amount)),
                            weighting,
                            source: "",
                        });
                    }
                };
                match obj.get("_Type_").and_then(Value::as_str) {
                    Some("ContractResult_Item") => award("amount", weighting, out),
                    Some("ItemAwardEntityClass") => award("amountToAward", weighting, out),
                    Some("ItemAwardWeightings") => {
                        let w = num(obj.get("weighting"));
                        for key in js_key_order(obj) {
                            walk(&obj[key], w, out);
                        }
                    }
                    _ => {
                        for key in js_key_order(obj) {
                            walk(&obj[key], weighting, out);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(v) = results {
        walk(v, None, &mut out);
    }
    out
}

/// A contract's own hand-ins: the `MissionPropertyValue_HaulingOrders` of its property
/// overrides. An entity order counts units (`minAmount`, as a template order); a resource
/// order counts SCU (`minSCU`).
pub fn contract_hand_ins(contract: &Value) -> Vec<HandIn> {
    let mut out = Vec::new();
    let overrides = contract.get("paramOverrides").and_then(|p| p.get("propertyOverrides"));
    for o in overrides.and_then(Value::as_array).into_iter().flatten() {
        let value = o.get("value");
        if value.and_then(|v| v.get("_Type_")).and_then(Value::as_str) != Some("MissionPropertyValue_HaulingOrders") {
            continue;
        }
        let content = value.and_then(|v| v.get("haulingOrderContent")).and_then(Value::as_array);
        for c in content.into_iter().flatten() {
            let (item, kind, min, max) = match c.get("_Type_").and_then(Value::as_str) {
                Some("HaulingOrderContent_EntityClass") => (
                    file_ref_stem(c.get("entityClass")).map(str::to_string),
                    None,
                    num(c.get("minAmount")),
                    num(c.get("maxAmount")),
                ),
                Some("HaulingOrderContent_Resource") => (
                    ref_short_name(c.get("resource")).map(str::to_string),
                    Some("resource"),
                    num(c.get("minSCU")),
                    num(c.get("maxSCU")),
                ),
                _ => continue,
            };
            let Some(item) = item.filter(|i| !i.is_empty()) else {
                continue;
            };
            out.push(HandIn {
                amount: match min {
                    Some(m) if m > 0.0 => Some(m),
                    _ => max,
                },
                max_amount: max.filter(|x| *x > 0.0 && Some(*x) != min),
                item,
                kind,
            });
        }
    }
    out.sort_by(|a, b| locale_compare(&a.item, &b.item));
    out
}

/// Every `BlueprintRewards` result under a contract's `contractResults`.
fn contract_blueprints(results: Option<&Value>) -> Vec<BlueprintGrant> {
    fn walk(value: &Value, out: &mut Vec<BlueprintGrant>) {
        match value {
            Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            Value::Object(obj) => {
                if obj.get("_Type_").and_then(Value::as_str) == Some("BlueprintRewards") {
                    if let Some(pool) = ref_path(obj.get("blueprintPool")).filter(|p| !p.is_empty()) {
                        out.push(BlueprintGrant {
                            pool,
                            chance: num(obj.get("chance")),
                            mission_results: obj
                                .get("missionResults")
                                .and_then(Value::as_array)
                                .map(|f| f.iter().map(|x| x.as_bool() == Some(true)).collect()),
                        });
                    }
                    return;
                }
                obj.values().for_each(|v| walk(v, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(v) = results {
        walk(v, &mut out);
    }
    out
}

/// A contract's string override (`Title`, `Description`).
fn contract_string(contract: &Value, param: &str) -> Option<String> {
    let strings = contract.get("paramOverrides").and_then(|p| p.get("stringParamOverrides"));
    strings
        .and_then(Value::as_array)?
        .iter()
        .find(|s| s.get("param").and_then(Value::as_str) == Some(param))
        .and_then(|s| str_(s.get("value")))
        .map(str::to_string)
}

/// `collectorContracts`: every `Contract` of the collector's generator records.
pub fn collector_contracts<'a>(records: impl IntoIterator<Item = &'a GameRecord>) -> Vec<CollectorContract> {
    fn walk(value: &Value, out: &mut Vec<CollectorContract>) {
        match value {
            Value::Array(items) => {
                for v in items {
                    walk(v, out);
                }
            }
            Value::Object(obj) => {
                if obj.get("_Type_").and_then(Value::as_str) == Some("Contract") {
                    if let Some(name) = str_(obj.get("debugName")) {
                        let contract = Value::Object(obj.clone());
                        out.push(CollectorContract {
                            name: name.to_string(),
                            id: str_(obj.get("id")).unwrap_or_default().to_string(),
                            template: ref_path(obj.get("template")),
                            awards: contract_rewards(obj.get("contractResults")),
                            hand_ins: contract_hand_ins(&contract),
                            blueprints: contract_blueprints(obj.get("contractResults")),
                            title_key: contract_string(&contract, "Title"),
                            description_key: contract_string(&contract, "Description"),
                            max_per_player: num(obj.get("generationParams").and_then(|g| g.get("maxInstancesPerPlayer"))),
                            not_for_release: obj.get("notForRelease").and_then(Value::as_bool) == Some(true),
                        });
                    }
                    return;
                }
                for key in js_key_order(obj) {
                    walk(&obj[key], out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for record in records {
        walk(&record.value, &mut out);
    }
    out
}

/// `withRewards`: join a trade to the contracts running its template. Awards win; the
/// reward read from the record name is the fallback. Duplicate awards are listed once.
pub fn with_rewards(
    mut trade: WikeloTrade,
    template_path: Option<&str>,
    contracts: &[CollectorContract],
) -> WikeloTrade {
    let running: Vec<&CollectorContract> = match template_path {
        Some(path) => contracts
            .iter()
            .filter(|c| c.template.as_deref() == Some(path))
            .collect(),
        None => Vec::new(),
    };
    let mut awards: Vec<WikeloReward> = Vec::new();
    for c in &running {
        for a in &c.awards {
            // `${item}|${amount}|${weighting}`: -0 and 0 print alike, as `==` treats them.
            if awards
                .iter()
                .any(|x| x.item == a.item && x.amount == a.amount && x.weighting == a.weighting)
            {
                continue;
            }
            awards.push(WikeloReward {
                source: "award",
                ..a.clone()
            });
        }
    }
    let rewards = if !awards.is_empty() {
        awards
    } else if let Some(item) = trade.reward_inferred.clone().filter(|r| !r.is_empty()) {
        vec![WikeloReward {
            item,
            amount: None,
            weighting: None,
            source: "inferred",
        }]
    } else {
        Vec::new()
    };
    trade.contracts = (!running.is_empty()).then(|| {
        let mut names: Vec<String> = running.iter().map(|c| c.name.clone()).collect();
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        names
    });
    trade.rewards = (!rewards.is_empty()).then_some(rewards);
    trade
}

/// Categories whose record names spell out the reward; others use codenames (AD_HushNow).
const NAMED_REWARD_CATEGORIES: [&str; 3] = ["vehicles", "vehicle", "ships"];

/// `squash`: lower-case ASCII letters and digits only.
fn squash(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

/// `rewardMismatch`: a vehicle trade whose name implies one reward while its awards name
/// another (no word of the inferred name, squashed and over two letters, is in any awarded
/// entity class).
pub fn reward_mismatch(trade: &WikeloTrade) -> Option<RewardMismatch> {
    let awarded: Vec<String> = trade
        .rewards
        .iter()
        .flatten()
        .filter(|r| r.source == "award")
        .map(|r| r.item.clone())
        .collect();
    let inferred = trade.reward_inferred.as_deref().filter(|r| !r.is_empty())?;
    if awarded.is_empty() {
        return None;
    }
    let category = trade.category.as_deref().unwrap_or("").to_lowercase();
    if !NAMED_REWARD_CATEGORIES.contains(&category.as_str()) {
        return None;
    }
    // `split(/\s+/)`: empty pieces squash to "" and drop out with the length filter.
    let words: Vec<String> = inferred
        .split(|c: char| c.is_whitespace() || c == '\u{feff}')
        .map(squash)
        .filter(|w| w.encode_utf16().count() > 2)
        .collect();
    let matches = awarded
        .iter()
        .any(|item| words.iter().any(|w| squash(item).contains(w.as_str())));
    (!matches).then(|| RewardMismatch {
        trade: trade.name.clone(),
        inferred: inferred.to_string(),
        awarded,
    })
}

/// Every hauling order nested anywhere in a value, in JS enumeration order.
pub fn collect_hauling_orders(value: &Value, found: &mut Vec<HandIn>) {
    match value {
        Value::Array(entries) => {
            for entry in entries {
                collect_hauling_orders(entry, found);
            }
        }
        Value::Object(obj) => {
            if obj.get("_Type_").and_then(Value::as_str) == Some("HaulingOrder_EntityClass")
                && let Some(item) = file_ref_stem(obj.get("entityClass")).filter(|i| !i.is_empty())
            {
                    let min = num(obj.get("minAmount"));
                    let max = num(obj.get("maxAmount"));
                    found.push(HandIn {
                        // maxAmount is sometimes 0 where minAmount is the real requirement.
                        // `min && min > 0 ? min : max`
                        amount: match min {
                            Some(m) if m > 0.0 => Some(m),
                            _ => max,
                        },
                        // `max && max !== min ? max : undefined`
                        max_amount: max.filter(|x| *x != 0.0 && Some(*x) != min),
                        item: item.to_string(),
                        kind: None,
                    });
            }
            for key in js_key_order(obj) {
                collect_hauling_orders(&obj[key], found);
            }
        }
        _ => {}
    }
}

/// `splitRecordName`: "TheCollector_Vehicles_Polaris" -> (Some("Vehicles"), Some("Polaris")).
/// Both `None` for names that are not collector records.
pub fn split_record_name(short_name: &str) -> (Option<String>, Option<String>) {
    const KNOWN_CATEGORIES: [&str; 5] = ["vehicles", "forfavours", "smallitems", "ships", "intro"];
    let parts: Vec<&str> = short_name.split('_').collect();
    if parts.len() < 2 || parts[0].to_lowercase() != "thecollector" {
        return (None, None);
    }
    let rest = &parts[1..];
    let first = rest[0].to_lowercase();
    if KNOWN_CATEGORIES.contains(&first.as_str()) && rest.len() > 1 {
        return (Some(rest[0].to_string()), Some(rest[1..].join(" ")));
    }
    let category = (rest.len() != 1).then(|| rest[0].to_string());
    (category, Some(rest.join(" ")))
}

pub fn parse_wikelo_trade(record: &GameRecord) -> Option<WikeloTrade> {
    let mut hand_ins = Vec::new();
    collect_hauling_orders(&record.value, &mut hand_ins);
    if hand_ins.is_empty() {
        return None;
    }
    hand_ins.sort_by(|a, b| locale_compare(&a.item, &b.item));
    let (category, reward) = split_record_name(&record.short_name);
    Some(WikeloTrade {
        name: record.short_name.clone(),
        record_name: record.name.clone(),
        id: record.id.clone(),
        category,
        reward_inferred: reward,
        hand_ins,
        contracts: None,
        rewards: None,
        rep_rewards: None,
        source: None,
        template: None,
        title_key: None,
        title: None,
        description_key: None,
        max_per_player: None,
        blueprint_rewards: None,
        not_for_release: false,
    })
}

impl Domain for Wikelo {
    fn name(&self) -> &'static str {
        "game-wikelo-trades"
    }
    fn description(&self) -> &'static str {
        "Wikelo Emporium (TheCollector) barter trades and what each one asks for."
    }

    fn filters(&self) -> &'static [&'static str] {
        // Reputation and factions for the reward amounts and factions of `repRewards`;
        // blueprint pools to name `blueprintRewards`.
        &[
            "**/contracts/contracttemplates/**",
            "**/contracts/contractgenerator/**",
            "**/reputation/**",
            "**/factions/factionreputation/**",
            "**/crafting/blueprintrewards/**",
        ]
    }

    fn needs_localization(&self) -> bool {
        true
    }

    fn parse(&self, ctx: &ParseContext<'_>) -> Result<Map<String, Value>, DomainError> {
        let generator = || {
            ctx.records.iter().filter(|r| {
                r.record_path
                    .to_lowercase()
                    .contains("contractgenerator/thecollector")
            })
        };
        let contracts = collector_contracts(generator());
        let reputation = contract_reputation(generator(), ctx.records);
        let collector: Vec<&GameRecord> = ctx
            .records
            .of_type("ContractTemplate")
            .filter(|r| {
                format!("{} {}", r.name, r.record_path)
                    .to_lowercase()
                    .contains("thecollector")
            })
            .collect();

        let mut trades: Vec<WikeloTrade> = collector
            .iter()
            .filter_map(|r| {
                let trade = parse_wikelo_trade(r)?;
                Some(with_rewards(
                    trade,
                    ref_path_str(&r.record_path).as_deref(),
                    &contracts,
                ))
            })
            .collect();
        let pool_name = |path: &str| {
            ctx.records
                .by_record_path(path)
                .map(|r| r.short_name.clone())
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path).to_string())
        };
        let grants = |list: &[&CollectorContract]| {
            let mut out: Vec<BlueprintGrant> = Vec::new();
            for g in list.iter().flat_map(|c| &c.blueprints) {
                let g = BlueprintGrant { pool: pool_name(&g.pool), ..g.clone() };
                if !out.contains(&g) {
                    out.push(g);
                }
            }
            (!out.is_empty()).then_some(out)
        };
        // Ours: a key some text exists only under with the `,P` suffix
        // (`@TheCollector_Mod_ATLS_Geo_Grad1_Name` -> `..._Name,P`), as the game and
        // sc-gamedata's own lookup resolve it. This port's shared lookup does not (yet).
        let title = |key: &Option<String>| {
            let k = key.as_deref()?;
            let found = localize_str(ctx.localization, k)
                .filter(|t| !t.starts_with('@'))
                .or_else(|| {
                    let bare = k.strip_prefix('@')?;
                    ctx.localization.get(&format!("{bare},P"))
                })
                .or_else(|| localize_str(ctx.localization, k))?;
            Some(found.to_string())
        };
        // A template trade takes its title and blueprints from the contracts running it.
        for trade in &mut trades {
            let running: Vec<&CollectorContract> = contracts
                .iter()
                .filter(|c| trade.contracts.iter().flatten().any(|n| *n == c.name))
                .collect();
            trade.title_key = running.iter().find_map(|c| c.title_key.clone());
            trade.title = title(&trade.title_key);
            trade.description_key = running.iter().find_map(|c| c.description_key.clone());
            trade.max_per_player = running.iter().find_map(|c| c.max_per_player);
            trade.blueprint_rewards = grants(&running);
        }
        let used: std::collections::HashSet<String> =
            trades.iter().flat_map(|t| t.contracts.iter().flatten().cloned()).collect();
        let generator_name = generator().next().map(|r| r.name.clone()).unwrap_or_default();
        let mut from_contracts = 0;
        for c in contracts.iter().filter(|c| !c.hand_ins.is_empty() && !used.contains(&c.name)) {
            let (category, reward) = split_record_name(&c.name);
            // "Vehicle Tiburon": the singular category word is not one split_record_name
            // knows; template trades keep it (their published values), contract trades drop it.
            let reward = match (&category, reward) {
                (Some(cat), Some(r)) => Some(r.strip_prefix(&format!("{cat} ")).map(str::to_string).unwrap_or(r)),
                (_, r) => r,
            };
            let rewards: Vec<WikeloReward> = c
                .awards
                .iter()
                .fold(Vec::new(), |mut out: Vec<WikeloReward>, a| {
                    if !out.iter().any(|x| x.item == a.item && x.amount == a.amount && x.weighting == a.weighting) {
                        out.push(WikeloReward { source: "award", ..a.clone() });
                    }
                    out
                });
            let rewards = if rewards.is_empty() {
                reward
                    .clone()
                    .filter(|r| !r.is_empty())
                    .map(|item| vec![WikeloReward { item, amount: None, weighting: None, source: "inferred" }])
                    .unwrap_or_default()
            } else {
                rewards
            };
            from_contracts += 1;
            trades.push(WikeloTrade {
                name: c.name.clone(),
                record_name: generator_name.clone(),
                id: c.id.clone(),
                category,
                reward_inferred: reward,
                hand_ins: c.hand_ins.clone(),
                contracts: Some(vec![c.name.clone()]),
                rewards: (!rewards.is_empty()).then_some(rewards),
                rep_rewards: None,
                source: Some("contract"),
                template: c.template.as_deref().map(|t| t.rsplit('/').next().unwrap_or(t).to_string()),
                title_key: c.title_key.clone(),
                title: title(&c.title_key),
                description_key: c.description_key.clone(),
                max_per_player: c.max_per_player,
                blueprint_rewards: grants(&[c]),
                not_for_release: c.not_for_release,
            });
        }
        trades.sort_by(|a, b| locale_compare(&a.name, &b.name));
        for trade in &mut trades {
            let mut reps: Vec<TradeRep> = Vec::new();
            for c in trade.contracts.iter().flatten() {
                for r in reputation.get(c).into_iter().flatten() {
                    if !reps.contains(r) {
                        reps.push(r.clone());
                    }
                }
            }
            trade.rep_rewards = (!reps.is_empty()).then_some(reps);
        }
        let mut without_trade: Vec<String> = contracts
            .iter()
            .filter(|c| !used.contains(c.name.as_str()))
            .map(|c| c.name.clone())
            .collect();
        without_trade.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));

        // What Wikelo asks for most, across every trade, is the useful roll-up. Units and
        // SCU are kept apart.
        let (mut demand, mut resource_demand) = (Map::new(), Map::new());
        for trade in &trades {
            for hand_in in &trade.hand_ins {
                let into = if hand_in.kind == Some("resource") { &mut resource_demand } else { &mut demand };
                add_count(into, &hand_in.item, hand_in.amount.unwrap_or(0.0));
            }
        }

        let mut body = Map::new();
        body.insert("_assumptions".into(), json!(ASSUMPTIONS));
        field(&mut body, "trades", &trades)?;
        body.insert("totalDemand".into(), Value::Object(by_count_desc(&demand)));
        if !resource_demand.is_empty() {
            body.insert("totalResourceDemand".into(), Value::Object(by_count_desc(&resource_demand)));
        }
        field(
            &mut body,
            "summary",
            &Summary {
                trades: trades.len(),
                // Templates that carry no hauling orders are flow or intro scaffolding.
                collector_records_without_hand_ins: collector.len() - (trades.len() - from_contracts),
                distinct_items_requested: demand.len(),
                with_awarded_reward: trades
                    .iter()
                    .filter(|t| t.rewards.iter().flatten().any(|r| r.source == "award"))
                    .count(),
                // `rewards?.every(...)`: a trade without rewards is not counted.
                with_inferred_reward_only: trades
                    .iter()
                    .filter(|t| {
                        t.rewards
                            .as_ref()
                            .is_some_and(|r| r.iter().all(|r| r.source == "inferred"))
                    })
                    .count(),
                // Template trades only: a contract trade names its award, so the name guess adds
                // only noise (DrakeClipper vs drak_clipper).
                reward_mismatch: trades.iter().filter(|t| t.source.is_none()).filter_map(reward_mismatch).collect(),
                // Contracts on a shared template (itemresourcegathering_thecollector) set
                // their own hand-ins through overrides, so no template trade carries them.
                // Those that list hand-ins are trades with `source: "contract"`.
                contracts_without_template_trade: without_trade,
                with_rep_rewards: trades.iter().filter(|t| t.rep_rewards.is_some()).count(),
                from_contracts,
            },
        )?;
        Ok(body)
    }
}

// ---------------------------------------------------------------------------------------
// Reputation (ours: sc-gamedata keeps these in its missions domain, which this port has in
// an older form; the same code, so `repRewards` match)

/// One reputation change (`SReputationAmountParams`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepAmount {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// `reputationAmount` of the `reward` record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
}

fn faction_of(records: &RecordSet, reference: Option<&Value>) -> Option<String> {
    records
        .follow(reference)
        .map(|r| r.short_name.clone())
        .or_else(|| crate::helpers_gameplay::file_ref_stem(reference).map(str::to_string))
}

/// A reputation scope's `scopeName`, else its short name, else the file stem.
fn scope_of(records: &RecordSet, reference: Option<&Value>) -> Option<String> {
    match records.follow(reference) {
        Some(r) => Some(
            str_(r.value.get("scopeName")).map_or_else(|| r.short_name.clone(), str::to_string),
        ),
        None => crate::helpers_gameplay::file_ref_stem(reference).map(str::to_string),
    }
}

/// One `SReputationAmountParams`: faction, scope and the `reward` record's
/// `reputationAmount`.
fn rep_amount(records: &RecordSet, params: &Value) -> RepAmount {
    RepAmount {
        faction: faction_of(records, params.get("factionReputation")),
        scope: scope_of(records, params.get("reputationScope")),
        amount: records
            .follow(params.get("reward"))
            .and_then(|r| num(r.value.get("reputationAmount"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::NoFiles;
    use crate::localization::Localization;
    use crate::records::{RecordSet, normalize_record};
    use serde_json::json;

    fn template(short_name: &str, orders: Vec<Value>) -> GameRecord {
        normalize_record(
            json!({"_RecordName_": format!("ContractTemplate.{short_name}"), "_RecordId_": format!("id-{short_name}"),
                   "_RecordValue_": {"_Type_": "ContractTemplate", "objectiveTokens": [{"objectiveHandler": {"haulingOrders": orders}}]}}),
            &format!(
                "libs/foundry/records/contracts/contracttemplates/{}",
                short_name.to_lowercase()
            ),
        )
        .unwrap()
    }

    fn order(path: &str, min: f64, max: f64) -> Value {
        json!({"_Type_": "HaulingOrder_EntityClass",
               "entityClass": format!("file://./../libs/foundry/records/entities/scitem/carryables/1h/{path}.json"),
               "minAmount": min, "maxAmount": max})
    }

    fn collect(value: &Value) -> Vec<HandIn> {
        let mut found = Vec::new();
        collect_hauling_orders(value, &mut found);
        found
    }

    // Cases from sc-gamedata src/domains/wikelo.test.ts.
    #[test]
    fn finds_orders_nested_under_the_objective_handler() {
        let t = template("X", vec![order("harvestable_mineral_1h_carinite", 10.0, 10.0)]);
        assert_eq!(
            collect(&t.value),
            vec![HandIn {
                amount: Some(10.0),
                max_amount: None,
                item: "harvestable_mineral_1h_carinite".into(),
                kind: None
            }]
        );
    }

    #[test]
    fn amount_fallbacks_and_ranges() {
        // Falls back to maxAmount when minAmount is zero.
        assert_eq!(collect(&order("thing", 0.0, 7.0))[0].amount, Some(7.0));
        // Uses minAmount when maxAmount is zero, as some records store it.
        let h = &collect(&order("volt_rifle_energy_01", 1.0, 0.0))[0];
        assert_eq!((h.amount, h.max_amount), (Some(1.0), None));
        // Records a genuine range when the two differ.
        let h = &collect(&order("thing", 5.0, 9.0))[0];
        assert_eq!((h.amount, h.max_amount), (Some(5.0), Some(9.0)));
    }

    #[test]
    fn returns_nothing_when_there_are_no_hauling_orders() {
        assert!(collect(&json!({"objectiveTokens": [{"other": true}]})).is_empty());
    }

    #[test]
    fn splits_record_names() {
        let s = |n: &str| split_record_name(n);
        assert_eq!(
            s("TheCollector_Vehicles_Polaris"),
            (Some("Vehicles".into()), Some("Polaris".into()))
        );
        assert_eq!(s("TheCollector_Vehicles_Starlancer_Tac").1.as_deref(), Some("Starlancer Tac"));
        assert_eq!(s("SomethingElse_Foo"), (None, None));
        assert_eq!(s("TheCollector_Polaris"), (None, Some("Polaris".into())));
        assert_eq!(s("TheCollector_Odd_Thing"), (Some("Odd".into()), Some("Odd Thing".into())));
    }

    fn records() -> Vec<GameRecord> {
        vec![
            template(
                "TheCollector_Vehicles_Polaris",
                vec![
                    order("carryable_1h_cy_banu_favour_wikelo", 50.0, 50.0),
                    order("harvestable_ore_1h_jacliumore", 20.0, 20.0),
                ],
            ),
            template(
                "TheCollector_ForFavours_Caranite",
                vec![order("carryable_1h_cy_banu_favour_wikelo", 10.0, 10.0)],
            ),
            // Flow scaffolding with no hand-ins should not become a trade.
            template("TheCollector_Flow", vec![]),
        ]
    }

    fn parse() -> Map<String, Value> {
        let set = RecordSet::new(records());
        DOMAIN
            .parse(&ParseContext::new(&set, &Localization::new(), &NoFiles))
            .unwrap()
    }

    /// A contract on the shared template whose override lists the hand-ins becomes a trade
    /// of its own, with its award, blueprint pool and an SCU hand-in kept apart.
    #[test]
    fn a_contract_with_its_own_hand_ins_is_a_trade() {
        let generator = normalize_record(
            json!({"_RecordName_": "ContractGenerator.TheCollector", "_RecordId_": "gen",
                   "_RecordValue_": {"_Type_": "ContractGenerator", "generators": [{"contracts": [{
                "_Type_": "Contract", "id": "c-tib", "debugName": "TheCollector_Vehicle_Tiburon", "notForRelease": false,
                "template": format!("{ROOT}contracts/contracttemplates/itemresourcegathering_thecollector.json"),
                "generationParams": {"maxInstancesPerPlayer": 1},
                "paramOverrides": {
                    "stringParamOverrides": [{"param": "Title", "value": "@Title_Tib"}, {"param": "Description", "value": "@Desc_Tib"}],
                    "propertyOverrides": [{"missionVariableName": "HaulingOverride", "value": {"_Type_": "MissionPropertyValue_HaulingOrders",
                        "haulingOrderContent": [
                            {"_Type_": "HaulingOrderContent_EntityClass", "entityClass": format!("{ROOT}entities/x/collectormaterial_006.json"), "minAmount": 11, "maxAmount": 11},
                            {"_Type_": "HaulingOrderContent_Resource", "resource": {"_RecordName_": "ResourceType.Savrilium"}, "minSCU": 48.0, "maxSCU": 48.0}]}}]},
                "contractResults": {"contractResults": [
                    {"_Type_": "ContractResult_Item", "missionResults": [true, false, false, false, false],
                     "entityClass": format!("{ROOT}entities/spaceships/aegs_tiburon_collector_military.json"), "amount": 1},
                    {"_Type_": "BlueprintRewards", "missionResults": [false, true, false, false, false], "chance": 1.0,
                     "blueprintPool": format!("{ROOT}crafting/blueprintrewards/collectorwikelo/bp_reward_collectormaterial_006.json")}]}}]}]}}),
            &format!("{ROOT}contracts/contractgenerator/thecollector.json"),
        )
        .unwrap();
        let pool = normalize_record(
            json!({"_RecordName_": "BlueprintPoolRecord.BP_REWARD_CollectorMaterial_006", "_RecordId_": "pool",
                   "_RecordValue_": {"_Type_": "BlueprintPoolRecord"}}),
            &format!("{ROOT}crafting/blueprintrewards/collectorwikelo/bp_reward_collectormaterial_006.json"),
        )
        .unwrap();
        let set = RecordSet::new(vec![generator, pool]);
        let loc = crate::localization::parse_global_ini("Title_Tib=Tiburon? You want?");
        let body = DOMAIN.parse(&ParseContext::new(&set, &loc, &NoFiles)).unwrap();
        assert_eq!(body["summary"]["fromContracts"], 1);
        assert_eq!(
            body["trades"][0],
            json!({
                "name": "TheCollector_Vehicle_Tiburon", "recordName": "ContractGenerator.TheCollector", "id": "c-tib",
                "category": "Vehicle", "rewardInferred": "Tiburon",
                "handIns": [
                    {"amount": 11.0, "item": "collectormaterial_006"},
                    {"amount": 48.0, "item": "Savrilium", "kind": "resource"}],
                "contracts": ["TheCollector_Vehicle_Tiburon"],
                "rewards": [{"item": "aegs_tiburon_collector_military", "amount": 1.0, "source": "award"}],
                "source": "contract", "template": "itemresourcegathering_thecollector",
                "titleKey": "@Title_Tib", "title": "Tiburon? You want?", "descriptionKey": "@Desc_Tib", "maxPerPlayer": 1.0,
                "blueprintRewards": [{"pool": "BP_REWARD_CollectorMaterial_006", "chance": 1.0,
                                      "missionResults": [false, true, false, false, false]}]
            })
        );
        assert_eq!(body["totalDemand"], json!({"collectormaterial_006": 11.0}));
        assert_eq!(body["totalResourceDemand"], json!({"Savrilium": 48.0}));
    }

    #[test]
    fn keeps_only_templates_that_actually_ask_for_something() {
        let body = parse();
        assert_eq!(body["summary"]["trades"], 2);
        assert_eq!(body["summary"]["collectorRecordsWithoutHandIns"], 1);
        assert_eq!(body["summary"]["distinctItemsRequested"], 2);
    }

    #[test]
    fn totals_demand_across_every_trade() {
        let body = parse();
        assert_eq!(body["totalDemand"]["carryable_1h_cy_banu_favour_wikelo"], json!(60.0));
        let keys: Vec<_> = body["totalDemand"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys[0], "carryable_1h_cy_banu_favour_wikelo");
    }

    #[test]
    fn marks_the_reward_as_inferred() {
        let trade = parse_wikelo_trade(&records()[0]).unwrap();
        assert_eq!(trade.reward_inferred.as_deref(), Some("Polaris"));
        let row = serde_json::to_value(&trade).unwrap();
        let keys: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["name", "recordName", "id", "category", "rewardInferred", "handIns"]);
        assert_eq!(
            row["handIns"][0],
            json!({"amount": 50.0, "item": "carryable_1h_cy_banu_favour_wikelo"})
        );
    }

    // Cases from sc-gamedata src/domains/wikelo.test.ts, "wikelo rewards".
    const ROOT: &str = "file://./../../../../../libs/foundry/records/";

    fn reward_template(short: &str) -> GameRecord {
        normalize_record(
            json!({"_RecordName_": format!("ContractTemplate.{short}"), "_RecordId_": format!("id-{short}"),
                   "_RecordValue_": {"_Type_": "ContractTemplate", "handler": {"orders": [
                       {"_Type_": "HaulingOrder_EntityClass", "entityClass": format!("{ROOT}entities/x/wikelo_favor.json"), "minAmount": 1}]}}}),
            &format!("{ROOT}contracts/contracttemplates/{}.json", short.to_lowercase()),
        )
        .unwrap()
    }

    fn generator() -> GameRecord {
        normalize_record(
            json!({"_RecordName_": "ContractGenerator.thecollector", "_RecordId_": "gen",
                   "_RecordValue_": {"_Type_": "ContractGenerator", "generators": [{"contracts": [
                {"_Type_": "Contract", "debugName": "TheCollector_Vehicle_Polaris",
                 "template": format!("{ROOT}contracts/contracttemplates/thecollector_vehicles_polaris.json"),
                 "contractResults": {"contractResults": [
                    {"_Type_": "ContractResult_Item", "missionResults": [true, false], "entityClass": format!("{ROOT}entities/spaceships/rsi_polaris_collector_military.json"), "amount": 1},
                    {"_Type_": "ContractResult_Item", "missionResults": [false, true], "entityClass": format!("{ROOT}entities/x/consolation.json"), "amount": 1}]}},
                {"_Type_": "Contract", "debugName": "TheCollector_Spirit",
                 "template": format!("{ROOT}contracts/contracttemplates/thecollector_vehicles_sprirt_c1.json"),
                 "contractResults": {"contractResults": [{"_Type_": "ContractResult_ItemsWeighting", "awards": [
                    {"_Type_": "ItemAwardWeightings", "weighting": 0.5, "items": [
                        {"_Type_": "ItemAwardEntityClass", "entityClass": format!("{ROOT}entities/x/drak_cutter.json"), "amountToAward": 1}]}]}]}},
                {"_Type_": "Contract", "debugName": "TheCollector_Idris",
                 "template": format!("{ROOT}contracts/contracttemplates/itemresourcegathering_thecollector.json")}
            ]}]}}),
            &format!("{ROOT}contracts/contractgenerator/thecollector.json"),
        )
        .unwrap()
    }

    fn rewards_body() -> Map<String, Value> {
        let set = RecordSet::new(vec![
            reward_template("TheCollector_Vehicles_Polaris"),
            reward_template("TheCollector_Vehicles_Sprirt_C1"),
            reward_template("TheCollector_Vehicles_Nox"),
            generator(),
        ]);
        DOMAIN
            .parse(&ParseContext::new(&set, &Localization::new(), &NoFiles))
            .unwrap()
    }

    fn trade<'a>(body: &'a Map<String, Value>, name: &str) -> &'a Value {
        body["trades"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()
    }

    #[test]
    fn takes_the_award_from_the_contract_running_the_template() {
        let body = rewards_body();
        let polaris = trade(&body, "TheCollector_Vehicles_Polaris");
        assert_eq!(
            polaris["rewards"],
            json!([{"item": "rsi_polaris_collector_military", "amount": 1.0, "source": "award"}])
        );
        assert_eq!(polaris["contracts"], json!(["TheCollector_Vehicle_Polaris"]));
        let keys: Vec<&str> = polaris.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys[keys.len() - 3..], ["handIns", "contracts", "rewards"]);
    }

    #[test]
    fn keeps_weighted_choices_and_falls_back_to_the_inferred_reward() {
        let body = rewards_body();
        assert_eq!(
            trade(&body, "TheCollector_Vehicles_Sprirt_C1")["rewards"],
            json!([{"item": "drak_cutter", "amount": 1.0, "weighting": 0.5, "source": "award"}])
        );
        let nox = trade(&body, "TheCollector_Vehicles_Nox");
        assert_eq!(nox["rewards"], json!([{"item": "Nox", "source": "inferred"}]));
        assert_eq!(nox["rewardInferred"], "Nox");
        assert!(nox.get("contracts").is_none());
    }

    #[test]
    fn flags_mismatched_vehicle_trades_and_uncovered_contracts() {
        let summary = &rewards_body()["summary"];
        assert_eq!(
            summary["rewardMismatch"],
            json!([{"trade": "TheCollector_Vehicles_Sprirt_C1", "inferred": "Sprirt C1", "awarded": ["drak_cutter"]}])
        );
        assert_eq!(summary["contractsWithoutTemplateTrade"], json!(["TheCollector_Idris"]));
        assert_eq!(summary["withAwardedReward"], 2);
        assert_eq!(summary["withInferredRewardOnly"], 1);
    }

    #[test]
    fn lists_reputation_per_trade_from_the_contracts_running_it() {
        let rep = |reward: &str| {
            json!({"_Type_": "ContractResult_LegacyReputation", "missionResults": [true, false, false, false, false],
                   "contractResultReputationAmounts": {"_Type_": "SReputationAmountParams",
                       "factionReputation": format!("{ROOT}factions/factionreputation/factionreputation_wikelo.json"),
                       "reputationScope": format!("{ROOT}reputation/scopes/reputationscope_wikelo.json"),
                       "reward": format!("{ROOT}reputation/rewards/missionrewards_reputation/{reward}.json")}})
        };
        let record = |name: &str, path: &str, value: Value| {
            normalize_record(
                json!({"_RecordName_": name, "_RecordId_": name, "_RecordValue_": value}),
                &format!("{ROOT}{path}"),
            )
            .unwrap()
        };
        let generator = record(
            "ContractGenerator.thecollector",
            "contracts/contractgenerator/thecollector.json",
            json!({"_Type_": "ContractGenerator", "generators": [{"contracts": [
                {"_Type_": "Contract", "debugName": "TheCollector_Vehicle_Polaris",
                 "template": format!("{ROOT}contracts/contracttemplates/thecollector_vehicles_polaris.json"),
                 "contractResults": {"contractResults": [rep("wikelo_25"), rep("wikelo_25")]}}]}]}),
        );
        let set = RecordSet::new(vec![
            reward_template("TheCollector_Vehicles_Polaris"),
            reward_template("TheCollector_Vehicles_Nox"),
            generator,
            record("SReputationRewardAmount.Wikelo_25", "reputation/rewards/missionrewards_reputation/wikelo_25.json",
                   json!({"_Type_": "SReputationRewardAmount", "reputationAmount": 25})),
            record("SReputationScopeParams.ReputationScope_Wikelo", "reputation/scopes/reputationscope_wikelo.json",
                   json!({"_Type_": "SReputationScopeParams", "scopeName": "Wikelo"})),
            record("FactionReputation.FactionReputation_Wikelo", "factions/factionreputation/factionreputation_wikelo.json",
                   json!({"_Type_": "FactionReputation"})),
        ]);
        let body = DOMAIN
            .parse(&ParseContext::new(&set, &Localization::new(), &NoFiles))
            .unwrap();
        assert_eq!(
            trade(&body, "TheCollector_Vehicles_Polaris")["repRewards"],
            json!([{"faction": "FactionReputation_Wikelo", "scope": "Wikelo", "amount": 25.0,
                    "missionResults": [true, false, false, false, false]}]),
            "duplicates listed once"
        );
        assert!(trade(&body, "TheCollector_Vehicles_Nox").get("repRewards").is_none());
        assert_eq!(body["summary"]["withRepRewards"], 1);
        assert_eq!(body["_assumptions"], json!(ASSUMPTIONS));
    }
}
