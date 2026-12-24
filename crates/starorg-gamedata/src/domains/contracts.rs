//! Contract generator contracts: what the mobiGlas offers now (port of
//! `sc-gamedata/crates/sc-gamedata/src/domains/contracts.rs`, e0184ba52).
//!
//! `game-missions` reads `MissionBrokerEntry` records. The contracts the game offers live
//! in `ContractGenerator` records instead: each record holds handlers (`generators[]`),
//! each handler its shared defaults (`defaultAvailability`, `contractParams`) and its
//! contracts (`contracts`, `introContracts`, and on a few handlers `PVPBountyContract` and
//! `legacyContracts`). A contract names a `ContractTemplate`, overrides params, and lists
//! what it needs (`additionalPrerequisites`) and what it gives (`contractResults`).
//!
//! One row per contract, with:
//!
//! - the availability values in effect (once only, personal and abandon cooldowns, re-accept
//!   flags) and, in `overridden`, the layer each came from when it is not the handler's
//!   `defaultAvailability`;
//! - the generation numbers (`respawnTime`, `maxInstances`) as the record states them;
//! - title and description keys, from the contract, the handler or the template;
//! - what it needs: standing range, reputation, crime stat, localities, locations and
//!   completed-contract tags, the handler's prerequisites first;
//! - what it gives: items, blueprint pools, reputation, completion tags, badges;
//! - its `subContracts[]` in record order (the index is what Game.log appends to the
//!   contract's `debugName`), each with its `id` and its own overrides.
//!
//! Nothing here is a payout: `ContractResult_CalculatedReward` carries no amount.

use crate::collate::compare_names;
use crate::domain::{Domain, DomainError, ParseContext, field};
use crate::helpers_gameplay::{add_count, file_ref_stem, ref_short};
use crate::localization::{Localization, is_placeholder_name, localize};
use crate::records::{GameRecord, RecordSet, array, at, num, ref_path, str_};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

// sc-gamedata keeps these in `missions.rs` (`faction_of`, `scope_of`, `rep_amount`) and
// `localization.rs` (`loc_key`); here they stay private to this domain until the port's
// missions and localization catch up with sc-gamedata.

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

/// A faction reference's record short name, else the file stem.
fn faction_of(records: &RecordSet, reference: Option<&Value>) -> Option<String> {
    records
        .follow(reference)
        .map(|r| r.short_name.clone())
        .or_else(|| file_ref_stem(reference).map(str::to_string))
}

/// A reputation scope's `scopeName`, else its short name, else the file stem.
fn scope_of(records: &RecordSet, reference: Option<&Value>) -> Option<String> {
    match records.follow(reference) {
        Some(r) => Some(
            str_(r.value.get("scopeName")).map_or_else(|| r.short_name.clone(), str::to_string),
        ),
        None => file_ref_stem(reference).map(str::to_string),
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

/// [`localize`], also for a key that exists only with the `,P` suffix (the game resolves
/// `@x_Title` to `x_Title,P`); sc-gamedata's `localize` does this itself.
fn localize_p<'a>(table: &'a Localization, value: Option<&'a Value>) -> Option<&'a str> {
    let p_only = value
        .and_then(Value::as_str)
        .and_then(|v| v.strip_prefix('@'))
        .filter(|bare| table.get(bare).is_none())
        .and_then(|bare| table.get(&format!("{bare},P")));
    p_only.or_else(|| localize(table, value))
}

/// The string-table key a field references, without its `@`: the key itself, or with the
/// `,P` suffix some keys exist only in. sc-gamedata's `loc_key` also takes the table's
/// spelling when only the case differs; that needs the port's `Localization` to expose it.
fn loc_key<'a>(table: &Localization, value: Option<&'a Value>) -> Option<std::borrow::Cow<'a, str>> {
    let bare = value?.as_str()?.strip_prefix('@')?;
    if matches!(bare.to_lowercase().as_str(), "" | "loc_empty" | "loc_uninitialized") {
        return None;
    }
    if table.get(bare).is_none() {
        let suffixed = format!("{bare},P");
        if table.get(&suffixed).is_some() {
            return Some(std::borrow::Cow::Owned(suffixed));
        }
    }
    Some(std::borrow::Cow::Borrowed(bare))
}

pub static DOMAIN: Contracts = Contracts;

pub struct Contracts;

/// What the rows rest on that the records do not state.
pub const ASSUMPTIONS: &[&str] = &[
    "availability: a contract's own param override wins over the handler's contractParams, which wins over the handler's defaultAvailability. The records do not state this order; overridden{} names the layer of every value that is not from defaultAvailability, so another order can be applied.",
    "Times (personalCooldownTime, abandonedCooldownTime, respawnTime, lifeTime, their variations) are the records' numbers. The records do not state a unit; the values (2880, 10080) fit minutes. How a variation is applied is not stated.",
    "personalCooldownTime is listed whether or not hasPersonalCooldown is on; the records do not state whether a time counts with the flag off.",
    "outcomes: a result's missionResults has five slots the records do not name. A result with only the first slot on is treated as given on success and carries no outcomes field; any other carries the indexes of its on slots (empty: none on).",
    "title and description from a template are displayString slots 0 and 2 of its contractDisplayInfo; the records do not name the slots.",
    "requires lists the handler's defaultAvailability prerequisites, then the contract's additionalPrerequisites; whether several localities or locations are alternatives is not stated.",
    "subContracts[] rows carry only what the subcontract itself overrides; the records do not state how they combine with the contract's values.",
];

/// The lists of a handler that hold contracts, by their record key.
const LISTS: &[&str] = &["contracts", "introContracts", "PVPBountyContract", "legacyContracts"];

/// `defaultAvailability` fields, in output order. The param that overrides one is the same
/// name with its first letter upper-cased (`onceOnly` / `OnceOnly`).
const AVAILABILITY: &[&str] = &[
    "onceOnly",
    "hasPersonalCooldown",
    "personalCooldownTime",
    "personalCooldownTimeVariation",
    "abandonedCooldownTime",
    "abandonedCooldownTimeVariation",
    "canReacceptAfterAbandoning",
    "canReacceptAfterFailing",
    "maxPlayersPerInstance",
    "hideInMobiGlas",
    "notifyOnAvailable",
    "availableInPrison",
];

/// Keys of a generator record nothing here reads (mission variables and notifications:
/// 83 MB of the LIVE records).
const UNREAD: &[&str] = &[
    "propertyOverrides",
    "propertyTagReplacement",
    "modifierOverrides",
    "overridePhaseMissionDetailsDisplayInfo",
    "contractPlugins",
    "notification",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Contract,
    Handler,
    Template,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Standing record names, as `game-reputation.standings[].recordName`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_standing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_standing: Option<String>,
    /// `ContractPrerequisite_Reputation.exclude`.
    #[serde(skip_serializing_if = "is_false")]
    pub exclude: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

/// One `ContractPrerequisite_CompletedContractTags`. A count is listed with its tags only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedTags {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_count: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded_count: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requires {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reputation: Vec<Standing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crime_stat: Option<Range>,
    /// `MissionLocality` short names (see `localities{}`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub localities: Vec<String>,
    /// Starmap record names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub completed_tags: Vec<CompletedTags>,
}

impl Requires {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemResult {
    /// Last segment of the entity's record path, as `game-item-sources.contractAwards[].item`.
    pub item: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// `ItemAwardWeightings.weighting` of the choice the item is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weighting: Option<f64>,
    /// Which weighted choice of the result it is in: items sharing one are given together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcomes: Option<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoolResult {
    /// Pool short name, as `game-blueprints.rewardPools[].name`.
    pub pool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcomes: Option<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// `reputationAmount` of the reward record; absent on a calculated result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcomes: Option<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagResult {
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcomes: Option<Vec<usize>>,
}

/// What `contractResults.contractResults[]` hands over.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    /// A `ContractResult_CalculatedReward` given on success: the server works the pay out.
    #[serde(skip_serializing_if = "is_false")]
    pub calculated_reward: bool,
    /// `ContractResult_Reward.contractReward`, as the record states it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_reward: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blueprint_pools: Vec<PoolResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reputation: Vec<RepResult>,
    /// `ContractResult_CalculatedReputation`: faction and scope, no amount.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calculated_reputation: Vec<RepResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub completion_tags: Vec<TagResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<String>,
    /// `ContractResult_ScenarioProgress`: `{points, scenario}`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenario_progress: Vec<Value>,
}

impl Results {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubContract {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_key: Option<String>,
    /// Its own bool and int param overrides, by param name (`OnceOnly`, `PersonalCooldownTime`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Requires::is_empty")]
    pub requires: Requires,
}

/// One row of `contracts`. Field order is output order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    /// `ContractGenerator` record short name.
    pub generator: String,
    /// The handler's `debugName`.
    pub handler: String,
    /// The handler's type without `ContractGeneratorHandler_` (`Career`, `List`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handler_type: Option<String>,
    pub debug_name: String,
    pub id: String,
    /// The handler key it sits under: `contracts`, `introContracts`, `PVPBountyContract`,
    /// `legacyContracts`.
    pub list: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// `MissionType` file stem: the contract's `missionTypeOverride`, else the template's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission_type: Option<String>,
    /// A `legacyContracts` row's `MissionBrokerEntry`, as `game-missions.missions[].name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission_broker_entry: Option<String>,
    /// The localised title, when it is a real name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    /// Absent when the key is the contract's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_from: Option<Layer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_from: Option<Layer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contractor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contractor_key: Option<String>,
    /// The contract or its handler is flagged.
    #[serde(skip_serializing_if = "is_false")]
    pub not_for_release: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub work_in_progress: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub illegal: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_be_shared: Option<bool>,
    /// The `defaultAvailability` fields with the values in effect.
    pub availability: Map<String, Value>,
    /// Field -> `contract` or `handler` for every value above (and `illegal`,
    /// `canBeShared`) that an override set; a template default reads `template`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub overridden: BTreeMap<String, Layer>,
    /// Bool and int params set on the contract or its handler that are none of the above.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub other_params: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respawn_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respawn_time_variation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_instances: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_instances_per_player: Option<f64>,
    /// `contractLifeTime.instanceLifeTime` and its variation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_time_variation: Option<f64>,
    /// `contractResults.contractBuyInAmount`, when not zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buy_in: Option<f64>,
    /// `contractResults.timeToComplete`, when not zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_to_complete: Option<f64>,
    /// `contractResults.difficulty`: the profile's file stem and the four ratings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Value>,
    /// A Career handler's faction and scope with the contract's standing range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standing: Option<Standing>,
    #[serde(skip_serializing_if = "Requires::is_empty")]
    pub requires: Requires,
    #[serde(skip_serializing_if = "Results::is_empty")]
    pub results: Results,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sub_contracts: Vec<SubContract>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    generators: usize,
    handlers: usize,
    contracts: usize,
    sub_contracts: usize,
    by_list: Map<String, Value>,
    by_handler_type: Map<String, Value>,
    once_only: usize,
    with_personal_cooldown: usize,
    /// A cooldown time override on a contract whose `hasPersonalCooldown` is off.
    cooldown_time_without_flag: usize,
    with_title: usize,
    titles_from_template: usize,
    /// `debugName`s more than one contract carries.
    shared_debug_names: usize,
    /// Every result and prerequisite type in the records, read here or not.
    result_types: Map<String, Value>,
    prerequisite_types: Map<String, Value>,
    /// References that did not resolve to a record, by field.
    unresolved: BTreeMap<String, usize>,
}

/// A param's value in one layer's overrides (`boolParamOverrides`, by `param`).
fn param<'a>(overrides: Option<&'a Value>, list: &str, name: &str) -> Option<&'a Value> {
    array(overrides?.get(list))
        .iter()
        .find(|p| str_(p.get("param")) == Some(name))?
        .get("value")
}

/// `onceOnly` -> `OnceOnly`.
fn param_name(field: &str) -> String {
    let mut chars = field.chars();
    chars.next().map_or_else(String::new, |c| c.to_ascii_uppercase().to_string() + chars.as_str())
}

/// `OnceOnly` -> `onceOnly`.
fn field_name(param: &str) -> String {
    let mut chars = param.chars();
    chars.next().map_or_else(String::new, |c| c.to_ascii_lowercase().to_string() + chars.as_str())
}

/// The indexes of a result's on slots; `None` when only the first is on.
fn outcomes(result: &Value) -> Option<Vec<usize>> {
    let on: Vec<usize> = array(result.get("missionResults"))
        .iter()
        .enumerate()
        .filter(|(_, v)| v.as_bool() == Some(true))
        .map(|(i, _)| i)
        .collect();
    (on != [0]).then_some(on)
}

fn last_segment(reference: Option<&Value>) -> Option<String> {
    ref_path(reference)
        .filter(|p| !p.is_empty())
        .map(|p| p.rsplit('/').next().unwrap_or(&p).to_string())
}

fn tags(list: Option<&Value>) -> Vec<String> {
    array(list.and_then(|l| l.get("tags")))
        .iter()
        .filter_map(|t| ref_short(Some(t)))
        .map(str::to_string)
        .collect()
}

fn bump(tally: &mut BTreeMap<String, usize>, key: &str) {
    *tally.entry(key.to_string()).or_default() += 1;
}

/// What the rows resolve against, and the tables they fill.
struct Reader<'a> {
    records: &'a RecordSet,
    localization: &'a Localization,
    localities: BTreeMap<String, Vec<String>>,
    result_types: Map<String, Value>,
    prerequisite_types: Map<String, Value>,
    unresolved: BTreeMap<String, usize>,
}

impl<'a> Reader<'a> {
    fn new(records: &'a RecordSet, localization: &'a Localization) -> Self {
        Self {
            records,
            localization,
            localities: BTreeMap::new(),
            result_types: Map::new(),
            prerequisite_types: Map::new(),
            unresolved: BTreeMap::new(),
        }
    }

    /// A referenced record's full name, else the reference's file stem (counted).
    fn name_of(&mut self, reference: Option<&Value>, what: &str) -> Option<String> {
        let reference = reference.filter(|r| !r.is_null())?;
        match self.records.follow(Some(reference)) {
            Some(r) => Some(r.name.clone()),
            None => {
                bump(&mut self.unresolved, what);
                file_ref_stem(Some(reference)).map(str::to_string)
            }
        }
    }

    /// As [`Self::name_of`], with the short name.
    fn short_of(&mut self, reference: Option<&Value>, what: &str) -> Option<String> {
        let reference = reference.filter(|r| !r.is_null())?;
        match self.records.follow(Some(reference)) {
            Some(r) => Some(r.short_name.clone()),
            None => {
                bump(&mut self.unresolved, what);
                file_ref_stem(Some(reference)).map(str::to_string)
            }
        }
    }

    fn standing(&mut self, faction: Option<&Value>, scope: Option<&Value>, node: &Value) -> Standing {
        Standing {
            faction: faction_of(self.records, faction.filter(|f| !f.is_null())),
            scope: scope_of(self.records, scope.filter(|s| !s.is_null())),
            min_standing: self.name_of(node.get("minStanding"), "standing"),
            max_standing: self.name_of(node.get("maxStanding"), "standing"),
            exclude: node.get("exclude").and_then(Value::as_bool) == Some(true),
        }
    }

    fn requires<'v>(&mut self, prerequisites: impl Iterator<Item = &'v Value>) -> Requires {
        let mut out = Requires::default();
        for p in prerequisites {
            let ty = str_(p.get("_Type_")).unwrap_or_default();
            add_count(&mut self.prerequisite_types, ty, 1.0);
            match ty {
                "ContractPrerequisite_Reputation" => {
                    let s = self.standing(p.get("factionReputation"), p.get("scope"), p);
                    out.reputation.push(s);
                }
                "ContractPrerequisite_CrimeStat" if out.crime_stat.is_none() => {
                    if let (Some(min), Some(max)) = (num(p.get("minCrimeStat")), num(p.get("maxCrimeStat"))) {
                        out.crime_stat = Some(Range { min, max });
                    }
                }
                "ContractPrerequisite_Locality" => {
                    let reference = p.get("localityAvailable");
                    if let Some(short) = self.short_of(reference, "locality") {
                        if !self.localities.contains_key(&short) {
                            let places: Vec<Value> = self
                                .records
                                .follow(reference)
                                .map(|l| array(l.value.get("availableLocations")).to_vec())
                                .unwrap_or_default();
                            let mut names = Vec::new();
                            for place in &places {
                                if let Some(name) = self.name_of(Some(place), "location")
                                    && !names.contains(&name)
                                {
                                    names.push(name);
                                }
                            }
                            self.localities.insert(short.clone(), names);
                        }
                        if !out.localities.contains(&short) {
                            out.localities.push(short);
                        }
                    }
                }
                "ContractPrerequisite_Location" => {
                    if let Some(name) = self.name_of(p.get("locationAvailable"), "location")
                        && !out.locations.contains(&name)
                    {
                        out.locations.push(name);
                    }
                }
                "ContractPrerequisite_CompletedContractTags" => {
                    let required = tags(p.get("requiredCompletedContractTags"));
                    let excluded = tags(p.get("excludedCompletedContractTags"));
                    if !required.is_empty() || !excluded.is_empty() {
                        out.completed_tags.push(CompletedTags {
                            required_count: num(p.get("requiredCountValue")).filter(|_| !required.is_empty()),
                            excluded_count: num(p.get("excludedCountValue")).filter(|_| !excluded.is_empty()),
                            required,
                            excluded,
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn results(&mut self, contract: &Value) -> Results {
        let mut out = Results::default();
        for r in array(at(contract, "contractResults.contractResults")) {
            let ty = str_(r.get("_Type_")).unwrap_or_default();
            add_count(&mut self.result_types, ty, 1.0);
            let on = outcomes(r);
            match ty {
                "ContractResult_CalculatedReward" => out.calculated_reward |= on.is_none(),
                "ContractResult_Reward" => {
                    if on.is_none()
                        && let Some(reward) = r.get("contractReward").and_then(Value::as_object)
                    {
                        let mut kept = Map::new();
                        for key in ["reward", "max", "plusBonuses", "currencyType"] {
                            if let Some(v) = reward.get(key).filter(|v| !v.is_null()) {
                                kept.insert(key.to_string(), v.clone());
                            }
                        }
                        out.fixed_reward = Some(Value::Object(kept));
                    }
                }
                "ContractResult_Item" => {
                    if let Some(item) = last_segment(r.get("entityClass")) {
                        out.items.push(ItemResult {
                            item,
                            amount: num(r.get("amount")),
                            weighting: None,
                            choice: None,
                            outcomes: on,
                        });
                    }
                }
                "ContractResult_ItemsWeighting" => {
                    for (choice, group) in array(r.get("itemAwardStructure")).iter().enumerate() {
                        for award in array(group.get("awards")) {
                            if let Some(item) = last_segment(award.get("entityClass")) {
                                out.items.push(ItemResult {
                                    item,
                                    amount: num(award.get("amountToAward")),
                                    weighting: num(group.get("weighting")),
                                    choice: Some(choice),
                                    outcomes: on.clone(),
                                });
                            }
                        }
                    }
                }
                "BlueprintRewards" => {
                    if let Some(pool) = self.short_of(r.get("blueprintPool"), "blueprintPool") {
                        out.blueprint_pools.push(PoolResult { pool, chance: num(r.get("chance")), outcomes: on });
                    }
                }
                "ContractResult_LegacyReputation" => {
                    if let Some(params) = r.get("contractResultReputationAmounts").filter(|p| p.is_object()) {
                        let amount = rep_amount(self.records, params);
                        if amount.amount.is_none() {
                            bump(&mut self.unresolved, "reputationReward");
                        }
                        out.reputation.push(RepResult {
                            faction: amount.faction,
                            scope: amount.scope,
                            amount: amount.amount,
                            outcomes: on,
                        });
                    }
                }
                "ContractResult_CalculatedReputation" => out.calculated_reputation.push(RepResult {
                    faction: faction_of(self.records, r.get("factionReputation")),
                    scope: scope_of(self.records, r.get("reputationScope")),
                    amount: None,
                    outcomes: on,
                }),
                "ContractResult_CompletionTags" => {
                    for t in array(r.get("completionTags")) {
                        if let Some(tag) = ref_short(t.get("tag")) {
                            out.completion_tags.push(TagResult {
                                tag: tag.to_string(),
                                count: num(t.get("count")),
                                outcomes: on.clone(),
                            });
                        }
                    }
                }
                "ContractResult_BadgeAward" => {
                    if on.is_none()
                        && let Some(badge) = str_(r.get("badgeToAward"))
                    {
                        out.badges.push(badge.to_string());
                    }
                }
                "ContractResult_ScenarioProgress" if on.is_none() => {
                    let mut row = Map::new();
                    if let Some(points) = num(r.get("PointsToAward")) {
                        row.insert("points".into(), json!(points));
                    }
                    if let Some(scenario) = file_ref_stem(at(r, "scenarioProgressPlugin.missionScenario")) {
                        row.insert("scenario".into(), json!(scenario));
                    }
                    out.scenario_progress.push(Value::Object(row));
                }
                _ => {}
            }
        }
        out
    }

    /// A string param's key and where it came from: contract, handler, then template slot.
    fn text<'v>(
        &self,
        name: &str,
        layers: [Option<&'v Value>; 2],
        template: Option<&'v GameRecord>,
        slot: Option<usize>,
    ) -> Option<(&'v Value, Layer)> {
        let usable = |v: &&Value| loc_key(self.localization, Some(v)).is_some() || localize_p(self.localization, Some(v)).is_some();
        for (overrides, layer) in layers.into_iter().zip([Layer::Contract, Layer::Handler]) {
            if let Some(v) = param(overrides, "stringParamOverrides", name).filter(usable) {
                return Some((v, layer));
            }
        }
        let strings = array(at(&template?.value, "contractDisplayInfo.displayString"));
        strings.get(slot?).filter(usable).map(|v| (v, Layer::Template))
    }

    fn contract(&mut self, record: &GameRecord, handler: &Value, list: &str, c: &Value) -> Contract {
        let localization = self.localization;
        let handler_name = str_(handler.get("debugName")).unwrap_or(&record.short_name);
        let own = c.get("paramOverrides");
        let shared = handler.get("contractParams");
        let defaults = handler.get("defaultAvailability");
        let template = self.records.follow(c.get("template").filter(|t| !t.is_null()));
        if template.is_none() && c.get("template").is_some_and(|t| !t.is_null()) {
            bump(&mut self.unresolved, "template");
        }

        // ---- availability: contract override, handler override, handler default
        let mut availability = Map::new();
        let mut overridden = BTreeMap::new();
        let layered = |field: &str, fallback: Option<&Value>| -> Option<(Value, Option<Layer>)> {
            let name = param_name(field);
            for (overrides, layer) in [(own, Layer::Contract), (shared, Layer::Handler)] {
                for kind in ["boolParamOverrides", "intParamOverrides"] {
                    if let Some(v) = param(overrides, kind, &name).filter(|v| !v.is_null()) {
                        return Some((v.clone(), Some(layer)));
                    }
                }
            }
            fallback.filter(|v| !v.is_null()).map(|v| (v.clone(), None))
        };
        for field in AVAILABILITY {
            if let Some((value, layer)) = layered(field, defaults.and_then(|d| d.get(*field))) {
                availability.insert((*field).to_string(), value);
                if let Some(layer) = layer {
                    overridden.insert((*field).to_string(), layer);
                }
            }
        }
        let template_value = |path: &str| template.and_then(|t| at(&t.value, path));
        let mut with_template = |field: &str, path: &str| -> Option<bool> {
            let (value, layer) = layered(field, template_value(path))?;
            overridden.insert(field.to_string(), layer.unwrap_or(Layer::Template));
            value.as_bool()
        };
        let illegal = with_template("illegal", "contractDisplayInfo.illegal");
        let can_be_shared = with_template("canBeShared", "contractClass.additionalParams.canBeShared");

        let mut other_params = BTreeMap::new();
        for overrides in [shared, own] {
            for kind in ["boolParamOverrides", "intParamOverrides"] {
                for p in array(overrides.and_then(|o| o.get(kind))) {
                    let Some(name) = str_(p.get("param")) else { continue };
                    let field = field_name(name);
                    if AVAILABILITY.contains(&field.as_str()) || field == "illegal" || field == "canBeShared" {
                        continue;
                    }
                    if let Some(v) = p.get("value").filter(|v| !v.is_null()) {
                        other_params.insert(name.to_string(), v.clone());
                    }
                }
            }
        }

        // ---- text
        let title = self.text("Title", [own, shared], template, Some(0));
        let description = self.text("Description", [own, shared], template, Some(2));
        let contractor = self.text("Contractor", [own, shared], None, None);
        let from = |hit: Option<(&Value, Layer)>| hit.map(|(_, l)| l).filter(|l| *l != Layer::Contract);
        let key = |hit: Option<(&Value, Layer)>| {
            hit.and_then(|(v, _)| loc_key(localization, Some(v))).map(std::borrow::Cow::into_owned)
        };
        let real = |hit: Option<(&Value, Layer)>| {
            hit.and_then(|(v, _)| localize_p(localization, Some(v)))
                .filter(|t| !is_placeholder_name(Some(t)) && !t.starts_with("~mission("))
                .map(str::to_string)
        };

        // ---- needs
        let standing = (c.get("minStanding").is_some_and(|v| !v.is_null())
            || c.get("maxStanding").is_some_and(|v| !v.is_null()))
        .then(|| self.standing(handler.get("factionReputation"), handler.get("reputationScope"), c));
        let requires = self.requires(
            array(defaults.and_then(|d| d.get("prerequisites")))
                .iter()
                .chain(array(c.get("additionalPrerequisites"))),
        );

        let flagged = |key: &str| {
            [handler, c].iter().any(|v| v.get(key).and_then(Value::as_bool) == Some(true))
        };
        let difficulty = at(c, "contractResults.difficulty").and_then(Value::as_object).map(|d| {
            let mut row = Map::new();
            if let Some(profile) = file_ref_stem(d.get("difficultyProfile")) {
                row.insert("profile".into(), json!(profile));
            }
            for key in ["mechanicalSkill", "mentalLoad", "riskOfLoss", "gameKnowledge"] {
                if let Some(v) = str_(d.get(key)) {
                    row.insert(key.to_string(), json!(v));
                }
            }
            Value::Object(row)
        });
        let non_zero = |path: &str| num(at(c, path)).filter(|x| *x != 0.0);

        let sub_contracts = array(c.get("subContracts"))
            .iter()
            .map(|s| {
                let mut params = BTreeMap::new();
                for kind in ["boolParamOverrides", "intParamOverrides"] {
                    for p in array(s.get(kind)) {
                        if let (Some(name), Some(v)) = (str_(p.get("param")), p.get("value").filter(|v| !v.is_null())) {
                            params.insert(name.to_string(), v.clone());
                        }
                    }
                }
                let sub_title = param(Some(s), "stringParamOverrides", "Title");
                SubContract {
                    id: str_(s.get("id")).unwrap_or_default().to_string(),
                    title: localize_p(localization, sub_title)
                        .filter(|t| !is_placeholder_name(Some(t)) && !t.starts_with("~mission("))
                        .map(str::to_string),
                    title_key: loc_key(localization, sub_title).map(std::borrow::Cow::into_owned),
                    description_key: loc_key(localization, param(Some(s), "stringParamOverrides", "Description"))
                        .map(std::borrow::Cow::into_owned),
                    params,
                    requires: self.requires(array(s.get("additionalPrerequisites")).iter()),
                }
            })
            .collect();

        Contract {
            generator: record.short_name.clone(),
            handler: handler_name.to_string(),
            handler_type: str_(handler.get("_Type_"))
                .map(|t| t.strip_prefix("ContractGeneratorHandler_").unwrap_or(t).to_string()),
            debug_name: str_(c.get("debugName")).unwrap_or_default().to_string(),
            id: str_(c.get("id")).unwrap_or_default().to_string(),
            list: list.to_string(),
            template: template
                .map(|t| t.short_name.clone())
                .or_else(|| file_ref_stem(c.get("template")).map(str::to_string)),
            mission_type: file_ref_stem(at(c, "paramOverrides.missionTypeOverride"))
                .or_else(|| file_ref_stem(template_value("contractDisplayInfo.type")))
                .map(str::to_string),
            mission_broker_entry: self.short_of(c.get("missionBrokerEntry"), "missionBrokerEntry"),
            title: real(title),
            title_key: key(title),
            title_from: from(title),
            description_key: key(description),
            description_from: from(description),
            contractor: real(contractor),
            contractor_key: key(contractor),
            not_for_release: flagged("notForRelease"),
            work_in_progress: flagged("workInProgress"),
            illegal,
            can_be_shared,
            availability,
            overridden,
            other_params,
            respawn_time: num(at(c, "generationParams.respawnTime")),
            respawn_time_variation: num(at(c, "generationParams.respawnTimeVariation")),
            max_instances: num(at(c, "generationParams.maxInstances")),
            max_instances_per_player: num(at(c, "generationParams.maxInstancesPerPlayer")),
            life_time: num(at(c, "contractLifeTime.instanceLifeTime")),
            life_time_variation: num(at(c, "contractLifeTime.instanceLifeTimeVariation")),
            buy_in: non_zero("contractResults.contractBuyInAmount"),
            time_to_complete: non_zero("contractResults.timeToComplete"),
            difficulty,
            standing,
            requires,
            results: self.results(c),
            sub_contracts,
        }
    }
}

/// Drop `keys` anywhere under `value`.
fn strip(value: &mut Value, keys: &[&str]) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| strip(v, keys)),
        Value::Object(obj) => {
            obj.retain(|k, _| !keys.contains(&k.as_str()));
            obj.values_mut().for_each(|v| strip(v, keys));
        }
        _ => {}
    }
}

impl Domain for Contracts {
    fn name(&self) -> &'static str {
        "game-contracts"
    }
    fn description(&self) -> &'static str {
        "Contract generator contracts with their cooldown and respawn timers, prerequisites, rewards and subcontract ids."
    }

    fn filters(&self) -> &'static [&'static str] {
        // The rest are what a row resolves against: templates (title, description, type),
        // standings, scopes and reward amounts, factions, localities and the places they
        // name, blueprint pools and the legacy rows' broker entries (names only).
        &[
            "**/contracts/contractgenerator/**",
            "**/contracts/contracttemplates/**",
            "**/reputation/**",
            "**/factions/factionreputation/**",
            "**/missiondata/pu_missionlocality/**",
            "**/starmap/**",
            "**/starmapobject/**",
            "**/crafting/blueprintrewards/**",
            "**/missionbroker/**",
        ]
    }

    fn needs_localization(&self) -> bool {
        true
    }

    /// Generator records are mostly mission variables nothing here reads; templates are
    /// read for their display info and class settings; places, pools and broker entries
    /// for their names only.
    fn prune(&self, record: &mut GameRecord) {
        match record.ty.as_str() {
            "ContractGenerator" => strip(&mut record.value, UNREAD),
            "ContractTemplate" => {
                if let Some(obj) = record.value.as_object_mut() {
                    obj.retain(|k, _| k == "contractDisplayInfo" || k == "contractClass");
                }
            }
            "MissionBrokerEntry" | "StarMapObject" | "BlueprintPoolRecord" => record.value = json!({}),
            _ => {}
        }
    }

    fn parse(&self, ctx: &ParseContext<'_>) -> Result<Map<String, Value>, DomainError> {
        let mut reader = Reader::new(ctx.records, ctx.localization);
        let mut summary = Summary::default();
        let mut contracts = Vec::new();
        for record in ctx.records.of_type("ContractGenerator") {
            summary.generators += 1;
            for handler in array(record.value.get("generators")) {
                if !handler.is_object() {
                    continue;
                }
                summary.handlers += 1;
                for list in LISTS {
                    for c in array(handler.get(*list)).iter().filter(|c| c.is_object()) {
                        contracts.push(reader.contract(record, handler, list, c));
                    }
                }
            }
        }
        // Record order within a generator: a subcontract's index is its place in the record.
        contracts.sort_by(|a, b| compare_names(&a.generator, &b.generator));

        let mut names: HashMap<&str, usize> = HashMap::new();
        for c in &contracts {
            *names.entry(c.debug_name.as_str()).or_default() += 1;
            add_count(&mut summary.by_list, &c.list, 1.0);
            add_count(&mut summary.by_handler_type, c.handler_type.as_deref().unwrap_or(""), 1.0);
            let on = |field: &str| c.availability.get(field).and_then(Value::as_bool) == Some(true);
            summary.once_only += usize::from(on("onceOnly"));
            summary.with_personal_cooldown += usize::from(on("hasPersonalCooldown"));
            summary.cooldown_time_without_flag +=
                usize::from(!on("hasPersonalCooldown") && c.overridden.contains_key("personalCooldownTime"));
            summary.with_title += usize::from(c.title.is_some());
            summary.titles_from_template += usize::from(c.title_from == Some(Layer::Template));
            summary.sub_contracts += c.sub_contracts.len();
        }
        summary.contracts = contracts.len();
        summary.shared_debug_names = names.values().filter(|n| **n > 1).count();
        summary.result_types = reader.result_types.clone();
        summary.prerequisite_types = reader.prerequisite_types.clone();
        summary.unresolved = reader.unresolved.clone();
        for (what, n) in &reader.unresolved {
            ctx.warn(format!("game-contracts: {n} {what} reference(s) did not resolve"));
        }

        let mut body = Map::new();
        field(&mut body, "_assumptions", &ASSUMPTIONS)?;
        field(&mut body, "contracts", &contracts)?;
        field(&mut body, "localities", &reader.localities)?;
        field(&mut body, "summary", &summary)?;
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::NoFiles;
    use crate::domains::starmap::tests::{file_ref, rec};

    fn records() -> Vec<GameRecord> {
        let ok = json!([true, false, false, false, false]);
        vec![
            rec("ContractTemplate", "contracts/contracttemplates/pilot", json!({
                "contractDisplayInfo": {"displayString": ["@tpl_title", "@tpl_hud", "@tpl_desc"],
                    "type": file_ref("missiontype/pu/delivery"), "illegal": true},
                "contractClass": {"additionalParams": {"canBeShared": false}},
            }), Some("Pilot")),
            rec("MissionLocality", "missiondata/pu_missionlocality/stanton1",
                json!({"availableLocations": [file_ref("starmap/pu/hurston"), file_ref("starmap/pu/gone")]}), Some("Stanton1")),
            rec("StarMapObject", "starmap/pu/hurston", json!({}), Some("Hurston")),
            rec("SReputationStandingParams", "reputation/standings/rank0", json!({}), Some("Rank0")),
            rec("SReputationRewardAmount", "reputation/rewards/plus100", json!({"reputationAmount": 100}), Some("Plus100")),
            rec("SReputationScopeParams", "reputation/scopes/hauling", json!({"scopeName": "Hauling"}), Some("Scope_Hauling")),
            rec("FactionReputation", "factions/factionreputation/gilly", json!({}), Some("Gilly")),
            rec("BlueprintPoolRecord", "crafting/blueprintrewards/pool_a", json!({}), Some("BP_Pool_A")),
            rec("ContractGenerator", "contracts/contractgenerator/school", json!({"generators": [{
                "_Type_": "ContractGeneratorHandler_Career",
                "debugName": "School_Handler",
                "workInProgress": true,
                "factionReputation": file_ref("factions/factionreputation/gilly"),
                "reputationScope": file_ref("reputation/scopes/hauling"),
                "defaultAvailability": {
                    "prerequisites": [{"_Type_": "ContractPrerequisite_CrimeStat", "minCrimeStat": 0.0, "maxCrimeStat": 2.0}],
                    "onceOnly": false, "hasPersonalCooldown": true,
                    "personalCooldownTime": 5.0, "personalCooldownTimeVariation": 1.0,
                    "abandonedCooldownTime": 45.0, "canReacceptAfterAbandoning": true, "maxPlayersPerInstance": 1,
                },
                "contractParams": {
                    "stringParamOverrides": [{"param": "Contractor", "value": "@gilly_from"}],
                    "boolParamOverrides": [{"param": "Illegal", "value": false}, {"param": "AcceptMissionSpawnedCargo", "value": true}],
                    "intParamOverrides": [{"param": "AbandonedCooldownTime", "value": 30}],
                },
                "contracts": [{
                    "id": "c-7", "debugName": "School_Mission07", "notForRelease": false,
                    "template": file_ref("contracts/contracttemplates/pilot"),
                    "minStanding": file_ref("reputation/standings/rank0"), "maxStanding": null,
                    "paramOverrides": {
                        "stringParamOverrides": [{"param": "Title", "value": "@m7_title"}],
                        "boolParamOverrides": [{"param": "OnceOnly", "value": true}],
                        "intParamOverrides": [{"param": "PersonalCooldownTime", "value": 60}],
                        "propertyOverrides": [{"big": true}],
                    },
                    "generationParams": {"maxInstances": -1, "maxInstancesPerPlayer": 1, "respawnTime": 240.0, "respawnTimeVariation": 0.0},
                    "contractLifeTime": null,
                    "additionalPrerequisites": [
                        {"_Type_": "ContractPrerequisite_Locality", "localityAvailable": file_ref("missiondata/pu_missionlocality/stanton1")},
                        {"_Type_": "ContractPrerequisite_CompletedContractTags",
                         "requiredCompletedContractTags": {"tags": [{"_RecordName_": "Tag.t-6"}]}, "requiredCountValue": 1,
                         "excludedCompletedContractTags": {"tags": []}, "excludedCountValue": 1},
                    ],
                    "contractResults": {"contractBuyInAmount": 0, "timeToComplete": 15.0, "difficulty": null, "contractResults": [
                        {"_Type_": "ContractResult_CalculatedReward", "missionResults": ok},
                        {"_Type_": "BlueprintRewards", "missionResults": ok, "chance": 0.5,
                         "blueprintPool": file_ref("crafting/blueprintrewards/pool_a")},
                        {"_Type_": "ContractResult_Item", "missionResults": ok, "amount": 2,
                         "entityClass": file_ref("entities/scitem/carryables/scrip_merc_1")},
                        {"_Type_": "ContractResult_LegacyReputation", "missionResults": [false, false, true, false, false],
                         "contractResultReputationAmounts": {"factionReputation": file_ref("factions/factionreputation/gilly"),
                            "reputationScope": file_ref("reputation/scopes/hauling"), "reward": file_ref("reputation/rewards/plus100")}},
                        {"_Type_": "ContractResult_CompletionTags", "missionResults": ok,
                         "completionTags": [{"count": 1, "tag": {"_RecordName_": "Tag.t-7"}}]},
                        {"_Type_": "ContractResult_JournalEntry", "missionResults": ok},
                    ]},
                    "subContracts": [
                        {"id": "s-0", "stringParamOverrides": [], "boolParamOverrides": [],
                         "intParamOverrides": [{"param": "PersonalCooldownTime", "value": 90}], "additionalPrerequisites": []},
                        {"id": "s-1", "stringParamOverrides": [{"param": "Title", "value": "@m7_alt"}], "boolParamOverrides": [],
                         "intParamOverrides": [], "additionalPrerequisites": [
                            {"_Type_": "ContractPrerequisite_Locality", "localityAvailable": file_ref("missiondata/pu_missionlocality/stanton1")}]},
                    ],
                }],
                "introContracts": [{
                    "id": "c-0", "debugName": "School_Intro", "template": file_ref("contracts/contracttemplates/pilot"),
                    "paramOverrides": {"stringParamOverrides": [], "boolParamOverrides": [], "intParamOverrides": []},
                    "generationParams": {"respawnTime": 5.0}, "contractResults": {"contractResults": []}, "subContracts": [],
                }],
            }]}), Some("School")),
        ]
    }

    fn body() -> Map<String, Value> {
        let mut loc = Localization::new();
        loc.set("m7_title", "Lesson Seven");
        loc.set("tpl_title", "Flying Lesson");
        loc.set("gilly_from", "Gilly");
        let mut records = records();
        for r in &mut records {
            DOMAIN.prune(r);
        }
        let set = RecordSet::new(records);
        DOMAIN.parse(&ParseContext::new(&set, &loc, &NoFiles)).unwrap()
    }

    fn row(body: &Map<String, Value>, name: &str) -> Value {
        array(body.get("contracts"))
            .iter()
            .find(|c| c["debugName"] == name)
            .cloned()
            .unwrap()
    }

    #[test]
    fn availability_takes_the_contract_then_the_handler_then_the_default() {
        let body = body();
        let c = row(&body, "School_Mission07");
        assert_eq!(
            c["availability"],
            json!({"onceOnly": true, "hasPersonalCooldown": true, "personalCooldownTime": 60,
                "personalCooldownTimeVariation": 1.0, "abandonedCooldownTime": 30,
                "canReacceptAfterAbandoning": true, "maxPlayersPerInstance": 1})
        );
        assert_eq!(
            c["overridden"],
            json!({"abandonedCooldownTime": "handler", "canBeShared": "template", "illegal": "handler",
                "onceOnly": "contract", "personalCooldownTime": "contract"})
        );
        assert_eq!(c["illegal"], false);
        assert_eq!(c["canBeShared"], false);
        assert_eq!(c["otherParams"], json!({"AcceptMissionSpawnedCargo": true}));
        assert_eq!(c["respawnTime"], 240.0);
        assert_eq!(c["maxInstances"], -1.0);
        assert_eq!(c["timeToComplete"], 15.0);
        assert!(c.get("buyIn").is_none() && c.get("lifeTime").is_none());
    }

    #[test]
    fn text_comes_from_the_contract_the_handler_or_the_template() {
        let body = body();
        let c = row(&body, "School_Mission07");
        assert_eq!(c["title"], "Lesson Seven");
        assert_eq!(c["titleKey"], "m7_title");
        assert!(c.get("titleFrom").is_none());
        assert_eq!(c["descriptionKey"], "tpl_desc");
        assert_eq!(c["descriptionFrom"], "template");
        assert_eq!(c["contractor"], "Gilly");
        assert_eq!(c["contractorKey"], "gilly_from");
        assert_eq!(c["template"], "Pilot");
        assert_eq!(c["missionType"], "delivery");
        assert_eq!(c["handlerType"], "Career");
        assert_eq!(c["workInProgress"], true);
        assert!(c.get("notForRelease").is_none());

        let intro = row(&body, "School_Intro");
        assert_eq!(intro["list"], "introContracts");
        assert_eq!(intro["title"], "Flying Lesson");
        assert_eq!(intro["titleFrom"], "template");
        assert_eq!(intro["illegal"], false);
        assert!(intro.get("results").is_none() && intro.get("subContracts").is_none());
    }

    #[test]
    fn lists_what_a_contract_needs_and_gives() {
        let body = body();
        let c = row(&body, "School_Mission07");
        assert_eq!(
            c["standing"],
            json!({"faction": "Gilly", "scope": "Hauling", "minStanding": "SReputationStandingParams.Rank0"})
        );
        assert_eq!(
            c["requires"],
            json!({"crimeStat": {"min": 0.0, "max": 2.0}, "localities": ["Stanton1"],
                "completedTags": [{"required": ["t-6"], "requiredCount": 1.0}]})
        );
        // An unresolved place keeps its file stem and is counted.
        assert_eq!(body["localities"], json!({"Stanton1": ["StarMapObject.Hurston", "gone"]}));
        assert_eq!(
            c["results"],
            json!({"calculatedReward": true,
                "items": [{"item": "scrip_merc_1", "amount": 2.0}],
                "blueprintPools": [{"pool": "BP_Pool_A", "chance": 0.5}],
                "reputation": [{"faction": "Gilly", "scope": "Hauling", "amount": 100.0, "outcomes": [2]}],
                "completionTags": [{"tag": "t-7", "count": 1.0}]})
        );
        assert_eq!(body["summary"]["resultTypes"]["ContractResult_JournalEntry"], json!(1.0));
        assert_eq!(body["summary"]["unresolved"], json!({"location": 1}));
    }

    #[test]
    fn subcontracts_keep_their_record_order_and_own_overrides() {
        let body = body();
        let c = row(&body, "School_Mission07");
        assert_eq!(
            c["subContracts"],
            json!([
                {"id": "s-0", "params": {"PersonalCooldownTime": 90}},
                {"id": "s-1", "titleKey": "m7_alt", "requires": {"localities": ["Stanton1"]}},
            ])
        );
        let s = &body["summary"];
        assert_eq!(s["contracts"], 2);
        assert_eq!(s["subContracts"], 2);
        assert_eq!(s["onceOnly"], 1);
        assert_eq!(s["withPersonalCooldown"], 2);
        assert_eq!(s["titlesFromTemplate"], 1);
        assert_eq!(s["byList"], json!({"contracts": 1.0, "introContracts": 1.0}));
    }

    #[test]
    fn prune_drops_the_mission_variables_only() {
        let mut records = records();
        let generator = records.last_mut().unwrap();
        DOMAIN.prune(generator);
        let c = at(&generator.value, "generators.0.contracts.0.paramOverrides").unwrap();
        assert!(c.get("propertyOverrides").is_none() && c.get("intParamOverrides").is_some());
    }
}
