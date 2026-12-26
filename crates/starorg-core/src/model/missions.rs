//! Contracts, blueprints, blueprint pools and reputation standings (spec 6.1).
//!
//! Contracts come from contract-generator records and are filled by local extraction only:
//! the published dumps carry legacy `MissionBrokerEntry` missions and resolved text, not
//! the generator contracts with their loc keys.

use serde::{Deserialize, Serialize};

/// Where a contract's title or description key came from (spec 6.1, Q14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeySource {
    /// `contract.paramOverrides.stringParamOverrides`.
    Contract,
    /// `generator.contractParams.stringParamOverrides` (shared by all its contracts).
    Generator,
    /// The contract template's `contractDisplayInfo.displayString`: `[0]` title,
    /// `[2]` description (found in M2a on LIVE 4.10: the Hockrow facility-delve phase
    /// contracts carry no override and take their keys from here).
    Template,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintReward {
    /// Blueprint pool record short name.
    pub pool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemReward {
    /// Entity record short name.
    pub item: String,
    /// Name key of the awarded item, when the record has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReputationReward {
    /// Faction reputation record short name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<String>,
    /// That record's `displayName` loc reference (schema 6), when it has a real one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction_name_key: Option<String>,
    pub amount: f64,
    /// Granted on success (`missionResults[0]`) or on failure (`missionResults[1]`).
    #[serde(default)]
    pub on_success: bool,
    #[serde(default)]
    pub on_failure: bool,
    /// `contractResultReputationAmounts.reputationScope`: the scope record's short name in
    /// lower case (`factionreputationscope`, `reputationscope_hauling`,
    /// [`AFFINITY_SCOPE`]) (schema 11). `None`: the entry names no scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// The scope record (`SReputationScopeParams.ReputationScope_Affinity`, `scopeName`
/// `Affinity`, stock display name "Affinity") a second, per-faction reputation track is paid
/// in. Every other scope is the faction's standing track.
pub const AFFINITY_SCOPE: &str = "reputationscope_affinity";

impl ReputationReward {
    /// Paid in the affinity scope ([`AFFINITY_SCOPE`]).
    pub fn is_affinity(&self) -> bool {
        self.scope
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(AFFINITY_SCOPE))
    }
}

/// Which of a faction's reputation entries count (spec mission-rep-toggles).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepTrack {
    /// Every entry, whatever its scope: the rule before scopes were read (the first gain of
    /// the faction), what the text shows with the affinity setting off.
    Any,
    /// The faction's standing: every scope but affinity (an entry without a scope counts).
    Standing,
    /// The affinity scope only.
    Affinity,
}

impl RepTrack {
    fn takes(self, r: &ReputationReward) -> bool {
        match self {
            RepTrack::Any => true,
            RepTrack::Standing => !r.is_affinity(),
            RepTrack::Affinity => r.is_affinity(),
        }
    }
}

/// What a spawn group is to the player, from its mission variable and group name (and the
/// `AI/Spawning/Identifier/...` tag its options apply).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpawnRole {
    /// The ship the contract is about: a salvage wreck, a bounty, a ship to board or steal.
    Target,
    /// Ships that fight the player: waves, defenders, reinforcements, interdictors.
    Hostile,
    /// Ships the player protects, refuels or flies with.
    Escort,
    /// A ship that carries the cargo to recover.
    Cargo,
    /// Anything the names do not tell.
    #[default]
    Other,
}

/// One ship option of a spawn slot (`SpawnDescription_Ship`).
///
/// An option's `tags` are a tag query mixed with state the game applies to the spawned ship.
/// Filter: the tag, or a tag below it, must be on the ship entity. Applied: spawn flags, cargo and crew
/// manifests, pilot skill and spawn identifiers, which no ship entity carries (Sept 2026
/// data: none of 1,101 vehicles carries a `CargoManifest`, `CrewManifest`,
/// `SkillDefinitions` or `Spawning/Identifier` tag, and the only `Ship/SpawnFlags` tags on an
/// entity are three on one boarding Cutlass, while `PoweredOff`, which salvage options ask
/// for, is on none).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnOption {
    /// Filter tag paths (`Missions/MissionType/Salvage/AvailableToSalvage/Smallest`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selector: Vec<String>,
    /// `negativeTags`: ships with any of these (or a tag below one) are left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Tag ids (selector or negative) the tag database does not know: they match nothing
    /// and are never shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
    /// Applied tag paths (`AI/CargoManifest/General/Value/HighValue`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied: Vec<String>,
    /// `concurrentAmount`.
    pub amount: f64,
    #[serde(default)]
    pub weight: f64,
    /// `initialDamageSettings` record short name (`salvagecontractor_lightdamage`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<String>,
    /// Vehicle entity classes (lower case) that carry every selector tag (or a tag below
    /// it) and no excluded one, sorted; only the AI/unmanned/salvage versions when those
    /// match alongside player hulls; never test or template records. Empty when none does
    /// (the game picks from data this build lacks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ships: Vec<String>,
}

/// A slot of a spawn group (`SpawnDescription_ShipOptions`): the game spawns one of its
/// options, picked by weight.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnSlot {
    #[serde(default)]
    pub options: Vec<SpawnOption>,
}

/// A ship group a contract spawns (`SpawnDescription_ShipGroup`, schema 7).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnGroup {
    /// `MissionProperty.missionVariableName` (`SalvageSpawnDescription_BP`).
    pub variable: String,
    /// The group's `Name` (`SalvageableShip`, `Wave 1`), trimmed; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub role: SpawnRole,
    #[serde(default)]
    pub slots: Vec<SpawnSlot>,
}

/// A wait the game data gives in minutes, with the spread the game rolls around it.
///
/// Minutes, from the data and the game log: `PersonalCooldownTime` is 2880 and 10080 on the
/// two-day and weekly contracts, and a contract with 60 was never offered again sooner than
/// 65 minutes after it was completed (LIVE 4.10, Dec 2026).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Wait {
    pub minutes: f64,
    /// `...Variation`, minutes; 0 when the wait is fixed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub variation: f64,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    /// Contract generator record short name.
    pub generator: String,
    /// The handler (`generators[]`) debug name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub handler: String,
    pub debug_name: String,
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_from: Option<KeySource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_from: Option<KeySource>,
    /// `OnceOnly` bool override, or the handler's `defaultAvailability.onceOnly`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once_only: bool,
    /// How long the player waits to be offered the contract again after completing it
    /// (schema 9): `PersonalCooldownTime` of the contract, its handler's `contractParams`
    /// or its `defaultAvailability`, when `HasPersonalCooldown` is on and it is above 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<Wait>,
    /// How long until the game generates the offer again once it is taken (schema 9):
    /// `generationParams.respawnTime`, when above 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub respawn: Option<Wait>,
    /// Has a completed-contract prerequisite (spec 6.4 "Chain").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chain: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_for_release: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub work_in_progress: bool,
    /// Difficulty profile record short name (variant label source, spec 6.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blueprint_rewards: Vec<BlueprintReward>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_rewards: Vec<ItemReward>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reputation: Vec<ReputationReward>,
    /// Lowest required standing (`ContractPrerequisite_Reputation.minStanding`), record
    /// short name of an `SReputationStandingParams`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_standing: Option<String>,
    /// Crime-stat range the contract is offered in (schema 8): the first
    /// `ContractPrerequisite_CrimeStat` of the handler's availability or the contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crime_stat: Option<CrimeStat>,
    /// One of the handler's `introContracts` (schema 8): offered before its `contracts`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub intro: bool,
    /// Star systems of its `ContractPrerequisite_Locality` entries (`Stanton`, `Pyro`),
    /// sorted (schema 6); empty = no locality prerequisite (offered anywhere, or not known).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    /// Ship groups the contract spawns (schema 7): its `propertyOverrides`, else its
    /// template's `contractProperties`, of type `MissionPropertyValue_ShipSpawnDescriptions`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawns: Vec<SpawnGroup>,
    /// Chance (0–1) that an ace pilot joins the fight (schema 12): the highest option of
    /// `AllEncounters_AcePilotChance_BP`, from the same layers as `spawns`. `None` when no
    /// layer sets it or it is 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ace_chance: Option<f64>,
}

/// `minCrimeStat` and `maxCrimeStat` of a `ContractPrerequisite_CrimeStat`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CrimeStat {
    pub min: f64,
    pub max: f64,
}

/// What tells one faction's reputation entries apart: the faction record short name in lower
/// case, else its name key, else empty (an entry the extraction could not tie to a faction).
pub fn faction_key(r: &ReputationReward) -> String {
    r.faction
        .as_deref()
        .or(r.faction_name_key.as_deref())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// A career-board guild record (`factionreputation_guild_industrial`): listed before the
/// contracting company.
pub fn is_guild_faction(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    let short = k.rsplit('.').next().unwrap_or(&k);
    short.starts_with("factionreputation_guild_") || short.starts_with("faction_reputation_guild_")
}

/// The order reputation lines are listed in, the same in every build and reader (spec
/// mission-rep-all-factions): gains before losses, then guilds before other factions, then
/// faction key. Not the record order, which is not stable between builds.
pub fn rep_order(key: &str, loss: bool) -> (bool, bool, String) {
    (loss, !is_guild_faction(key), key.to_ascii_lowercase())
}

impl Contract {
    /// Largest reputation gain granted on success over the factions, each faction's gain as
    /// [`Self::reputation_with`] gives it (spec 6.1, spec mission-rep-all-factions): what the
    /// `[N Rep]` title tag shows. One faction: its first gain, as before.
    pub fn reputation_gain(&self) -> Option<f64> {
        self.reputation_gain_in(RepTrack::Any)
    }

    /// [`Self::reputation_gain`] over the entries of one track.
    pub fn reputation_gain_in(&self, track: RepTrack) -> Option<f64> {
        self.reputation_factions_in(true, track)
            .iter()
            .filter_map(|k| self.reputation_in(k, true, track))
            .filter(|a| *a > 0.0)
            .reduce(f64::max)
    }

    /// The factions ([`faction_key`]) with a reputation change for one outcome, in no
    /// particular order, each once.
    pub fn reputation_factions(&self, on_success: bool) -> Vec<String> {
        self.reputation_factions_in(on_success, RepTrack::Any)
    }

    /// [`Self::reputation_factions`] with an entry in one track.
    pub fn reputation_factions_in(&self, on_success: bool, track: RepTrack) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.reputation {
            if self.counts(r, on_success) && track.takes(r) {
                let k = faction_key(r);
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        out
    }

    /// The reputation change with one faction ([`faction_key`]) for one outcome. On success:
    /// the faction's first gain in the record, else its first loss (negative), the rule the
    /// single line always had. On failure: the largest loss, as [`Self::failure_penalty`].
    ///
    /// Several on-success entries for one faction are neither added up nor maxed: they are
    /// different reputation scopes (the faction's standing scope and [`AFFINITY_SCOPE`]),
    /// two tracks; [`Self::reputation_in`] reads one of them.
    pub fn reputation_with(&self, key: &str, on_success: bool) -> Option<f64> {
        self.reputation_in(key, on_success, RepTrack::Any)
    }

    /// [`Self::reputation_with`] over the entries of one track.
    pub fn reputation_in(&self, key: &str, on_success: bool, track: RepTrack) -> Option<f64> {
        let mine = self
            .reputation
            .iter()
            .filter(|r| self.counts(r, on_success) && track.takes(r) && faction_key(r) == key)
            .map(|r| r.amount);
        if on_success {
            let all: Vec<f64> = mine.collect();
            all.iter()
                .copied()
                .find(|a| *a > 0.0)
                .or_else(|| all.first().copied())
        } else {
            mine.reduce(f64::min)
        }
    }

    /// An entry that counts for an outcome: success changes of either sign, failure losses.
    fn counts(&self, r: &ReputationReward, on_success: bool) -> bool {
        r.amount.is_finite()
            && if on_success {
                r.on_success && r.amount != 0.0
            } else {
                r.on_failure && r.amount < 0.0
            }
    }

    /// Largest reputation loss on failure, as a negative number.
    pub fn failure_penalty(&self) -> Option<f64> {
        self.reputation
            .iter()
            .filter(|r| r.on_failure && r.amount < 0.0)
            .map(|r| r.amount)
            .reduce(f64::min)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintTier {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft_time_seconds: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blueprint {
    pub record_name: String,
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Blueprint category record short name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Produced entity record short name (`processSpecificData.entityClass`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub produces: Option<String>,
    /// Name key of the produced item (local only). The record's own `blueprintName` is a
    /// placeholder on almost every record and is not used (spec 6.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub produces_name_key: Option<String>,
    /// Records without tiers (dismantle) are not kept.
    #[serde(default)]
    pub tiers: Vec<BlueprintTier>,
}

impl Blueprint {
    pub fn short_name(&self) -> &str {
        super::short_name(&self.record_name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintPoolEntry {
    /// Blueprint record short name.
    pub blueprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintPool {
    /// Pool record short name.
    pub name: String,
    #[serde(default)]
    pub blueprints: Vec<BlueprintPoolEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReputationStanding {
    /// Record short name.
    pub name: String,
    pub record_name: String,
    #[serde(default)]
    pub id: String,
    /// `displayName` loc reference (local only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reputation: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reputation_helpers() {
        let c = Contract {
            reputation: vec![
                ReputationReward {
                    faction: None,
                    faction_name_key: None,
                    amount: -1000.0,
                    on_success: false,
                    on_failure: true,
                    scope: None,
                },
                ReputationReward {
                    faction: None,
                    faction_name_key: None,
                    amount: 150.0,
                    on_success: true,
                    on_failure: false,
                    scope: None,
                },
            ],
            ..Contract::default()
        };
        assert_eq!(c.reputation_gain(), Some(150.0));
        assert_eq!(c.failure_penalty(), Some(-1000.0));
    }

    fn rr(faction: &str, amount: f64, on_success: bool) -> ReputationReward {
        ReputationReward {
            faction: Some(faction.into()),
            faction_name_key: None,
            amount,
            on_success,
            on_failure: !on_success,
            scope: None,
        }
    }

    fn scoped(faction: &str, amount: f64, scope: &str) -> ReputationReward {
        ReputationReward {
            scope: Some(scope.into()),
            ..rr(faction, amount, true)
        }
    }

    #[test]
    fn tracks_split_standing_and_affinity() {
        // Affinity listed first (the record order is not a rule), then the standing scope; a
        // second faction pays only affinity; an entry without a scope is standing.
        let c = Contract {
            reputation: vec![
                scoped(
                    "factionreputation_lawful_synco",
                    100.0,
                    "ReputationScope_Affinity",
                ),
                scoped(
                    "factionreputation_lawful_synco",
                    400.0,
                    "reputationscope_test",
                ),
                scoped("factionreputation_lawful_synaff", 50.0, AFFINITY_SCOPE),
                rr("factionreputation_guild_synthetic", 150.0, true),
            ],
            ..Contract::default()
        };
        let co = "factionreputation_lawful_synco";
        assert_eq!(
            c.reputation_with(co, true),
            Some(100.0),
            "first entry, as before"
        );
        assert_eq!(c.reputation_in(co, true, RepTrack::Standing), Some(400.0));
        assert_eq!(c.reputation_in(co, true, RepTrack::Affinity), Some(100.0));
        assert_eq!(
            c.reputation_in(
                "factionreputation_guild_synthetic",
                true,
                RepTrack::Affinity
            ),
            None
        );
        assert_eq!(c.reputation_factions_in(true, RepTrack::Standing).len(), 2);
        assert_eq!(c.reputation_factions_in(true, RepTrack::Affinity).len(), 2);
        assert_eq!(c.reputation_factions(true).len(), 3);
        assert_eq!(c.reputation_gain(), Some(150.0));
        assert_eq!(c.reputation_gain_in(RepTrack::Standing), Some(400.0));
        assert_eq!(c.reputation_gain_in(RepTrack::Affinity), Some(100.0));
        assert!(c.reputation[0].is_affinity() && !c.reputation[1].is_affinity());
        assert!(!c.reputation[3].is_affinity());
    }

    #[test]
    fn every_faction_counts_and_the_title_gain_is_the_largest() {
        // A board contract: guild first in the record with the smaller gain, then the company
        // (two entries: different scopes, the first counts), a rival's loss whose key sorts
        // before the company's, and failure losses.
        let c = Contract {
            reputation: vec![
                rr("factionreputation_guild_synthetic", 150.0, true),
                rr("FactionReputation_Lawful_SynCo", 175.0, true),
                rr("factionreputation_hostile_synrival", -900.0, true),
                rr("FactionReputation_Lawful_SynCo", 400.0, true),
                rr("factionreputation_guild_synthetic", -300.0, false),
                rr("FactionReputation_Lawful_SynCo", -200.0, false),
            ],
            ..Contract::default()
        };
        // The largest faction gain, not the first entry nor the largest entry.
        assert_eq!(c.reputation_gain(), Some(175.0));
        let mut f = c.reputation_factions(true);
        f.sort_by_key(|k| rep_order(k, c.reputation_with(k, true).unwrap() < 0.0));
        // Gains before losses even when the loss's key sorts first.
        assert_eq!(
            f,
            [
                "factionreputation_guild_synthetic",
                "factionreputation_lawful_synco",
                "factionreputation_hostile_synrival"
            ]
        );
        assert_eq!(
            c.reputation_with("factionreputation_lawful_synco", true),
            Some(175.0)
        );
        assert_eq!(
            c.reputation_with("factionreputation_hostile_synrival", true),
            Some(-900.0)
        );
        assert_eq!(c.reputation_factions(false).len(), 2);
        assert_eq!(
            c.reputation_with("factionreputation_lawful_synco", false),
            Some(-200.0)
        );
        assert_eq!(c.failure_penalty(), Some(-300.0));
        assert!(is_guild_faction(
            "FactionReputation.factionreputation_guild_x"
        ));
        assert!(!is_guild_faction(
            "factionreputation_lawful_synhuntersguild"
        ));
    }

    #[test]
    fn one_faction_keeps_its_first_gain() {
        // Two scopes of one faction (standing, then a larger affinity entry): the tag and the
        // line show the first, as before this spec.
        let c = Contract {
            reputation: vec![
                rr("factionreputation_lawful_synco", -10.0, false),
                rr("factionreputation_lawful_synco", 25.0, true),
                rr("factionreputation_lawful_synco", 50.0, true),
            ],
            ..Contract::default()
        };
        assert_eq!(c.reputation_gain(), Some(25.0));
        assert_eq!(
            c.reputation_with("factionreputation_lawful_synco", true),
            Some(25.0)
        );
    }

    #[test]
    fn dump_blueprint_and_pool_deserialise() {
        let b: Blueprint = serde_json::from_str(
            r#"{"name":"X","recordName":"CraftingBlueprintRecord.BP_CRAFT_x","id":"i","category":"FPSArmours",
               "produces":"x_item","displayName":"X","tiers":[{"craftTimeSeconds":90,"costs":[]}],"rewardedBy":[]}"#,
        )
        .unwrap();
        assert_eq!(b.short_name(), "BP_CRAFT_x");
        assert_eq!(b.tiers.len(), 1);
        let p: BlueprintPool = serde_json::from_str(
            r#"{"name":"BP_MISSIONREWARD_A","blueprints":[{"blueprint":"BP_CRAFT_x","weight":1}]}"#,
        )
        .unwrap();
        assert_eq!(p.blueprints[0].weight, Some(1.0));
    }
}
