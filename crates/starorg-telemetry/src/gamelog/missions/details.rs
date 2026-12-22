//! Mission details and blueprint rewards from game data (step M6): the in-process join that
//! replaces sc-telemetry's `codex.py` (which ran this app's own command-line tool as a
//! subprocess). Pure: game data, its stock strings and the active character's owned
//! blueprints in, rows of [`MissionsView`] annotated out. No file, no process, no network.
//!
//! Join: the contract's debug name (Game.log's `contract [X]` without its `_N`, any case) ->
//! every game data contract of that debug name -> `blueprintRewards[].pool` -> the pool's
//! blueprints. Owned is the store's own test ([`OwnedBlueprints::state`]): by id or record,
//! or by a display name no other blueprint shares (a shared name counts as unsure, never as
//! owned). Details: personal cooldown and board respawn (minutes, plus or minus the
//! variation), the CrimeStat range that may take the contract, the minimum standing,
//! reputation paid on success, once-only, systems and how many item rewards there are. One
//! debug name can sit in two generators: the first value of each field wins.

use super::MissionsView;
use serde::Serialize;
use starorg_core::enhance::owned::{BlueprintRef, Owned, OwnedBlueprints, normalize_name};
use starorg_core::ini::StockIni;
use starorg_core::model::{Contract, GameData, RepTrack, Wait, faction_key, rep_order};
use std::collections::{HashMap, HashSet};

/// Names of missing blueprints listed per contract.
pub const MISSING_NAMES: usize = 6;
/// Reputation changes listed per contract (one per faction and track, in MISSION DETAILS
/// order): a guild, a company and its affinity, a rival.
pub const REPUTATION_ROWS: usize = 4;

/// A wait in minutes: the game rolls it within plus or minus its variation, so `max` is the
/// firm bound and `min` an estimate (decision 15).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MinutesRange {
    pub min: f64,
    pub max: f64,
}

/// The CrimeStat range that may take the contract.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CrimeStatRange {
    pub min: f64,
    pub max: f64,
}

/// The standing a contract asks for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StandingNeed {
    /// The standing's record name.
    pub name: String,
    /// Its display name in the stock strings, when it has one.
    pub label: Option<String>,
    /// Reputation that standing starts at, when game data has it.
    pub min_reputation: Option<f64>,
}

/// Reputation paid on success.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReputationGain {
    /// The faction reputation record name, lower case.
    pub faction: String,
    /// Its display name (stock strings), else a readable form of the record name.
    pub label: String,
    pub amount: f64,
    /// Paid in the affinity scope (spec mission-rep-toggles); `false`: the faction's standing.
    pub affinity: bool,
}

/// What a player plans around, from the contract's game data. Empty fields: game data has
/// none.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ContractDetails {
    /// Personal cooldown after you finish it.
    pub cooldown_min: Option<MinutesRange>,
    /// How long until the board offers it again.
    pub respawn_min: Option<MinutesRange>,
    pub crime_stat: Option<CrimeStatRange>,
    pub min_standing: Option<StandingNeed>,
    /// At most [`REPUTATION_ROWS`], one per faction and track: gains before losses, guilds
    /// first, then record name (`rep_order`), each faction's standing then its affinity, as
    /// MISSION DETAILS shows them with the affinity setting on.
    pub reputation: Vec<ReputationGain>,
    pub once_only: bool,
    pub systems: Vec<String>,
    /// How many item rewards it lists.
    pub item_rewards: u32,
}

impl ContractDetails {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Fill the fields still empty from `other` (the first value of each field wins).
    fn merge(&mut self, other: Self) {
        self.cooldown_min = self.cooldown_min.or(other.cooldown_min);
        self.respawn_min = self.respawn_min.or(other.respawn_min);
        self.crime_stat = self.crime_stat.or(other.crime_stat);
        if self.min_standing.is_none() {
            self.min_standing = other.min_standing;
        }
        if self.reputation.is_empty() {
            self.reputation = other.reputation;
        }
        self.once_only |= other.once_only;
        if self.systems.is_empty() {
            self.systems = other.systems;
        }
        if self.item_rewards == 0 {
            self.item_rewards = other.item_rewards;
        }
    }
}

/// The blueprints a contract can award, and how many of them the active character owns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContractRewards {
    /// Distinct blueprints its pools hold.
    pub total: u32,
    pub owned: u32,
    /// Only a display name another blueprint shares matched: neither owned nor missing.
    pub unsure: u32,
    /// Display names of blueprints not owned, at most [`MISSING_NAMES`].
    pub missing: Vec<String>,
    /// An owned set is there at all. Without one every blueprint is listed as missing and
    /// `owned` is 0: the UI says "not known" instead.
    pub owned_known: bool,
}

/// What the host joins a missions view with: one build's index and the active character's
/// owned blueprints (read on each call, never kept here).
pub struct MissionJoin {
    pub index: std::sync::Arc<MissionsIndex>,
    pub owned: Box<dyn OwnedBlueprints>,
}

#[derive(Debug, Clone)]
struct RewardBlueprint {
    id: String,
    record: String,
    name: String,
    name_unique: bool,
}

/// Details and reward pools per contract debug name (lower case), built once per game data
/// build.
#[derive(Debug, Clone, Default)]
pub struct MissionsIndex {
    details: HashMap<String, ContractDetails>,
    rewards: HashMap<String, Vec<RewardBlueprint>>,
    /// The in-game title per contract debug name (stock text; `~mission(Location)` reads
    /// `[Location]`): what a history row shows, as the toast's own title is never saved.
    titles: HashMap<String, String>,
}

fn minutes(w: Option<Wait>) -> Option<MinutesRange> {
    let w = w?;
    if !w.minutes.is_finite() || w.minutes < 0.0 {
        return None;
    }
    let var = if w.variation.is_finite() {
        w.variation.max(0.0)
    } else {
        0.0
    };
    let r2 = |x: f64| (x * 100.0).round() / 100.0;
    Some(MinutesRange {
        min: r2((w.minutes - var).max(0.0)),
        max: r2(w.minutes + var),
    })
}

/// `Item_Class_A` -> `Item Class A`.
fn pretty(class: &str) -> String {
    class.replace('_', " ").trim().to_owned()
}

impl MissionsIndex {
    /// Index `gd`. `stock`: the build's stock strings for display names (`None`: names come
    /// from record names).
    pub fn build(gd: &GameData, stock: Option<&StockIni>) -> Self {
        let text = |reference: Option<&str>| -> Option<String> {
            starorg_core::enhance::stock_name(stock?, reference).map(str::to_owned)
        };
        let standings: HashMap<String, (Option<f64>, Option<&str>)> = gd
            .reputation_standings
            .iter()
            .map(|s| {
                (
                    s.name.to_ascii_lowercase(),
                    (s.min_reputation, s.display_name_key.as_deref()),
                )
            })
            .collect();
        // Blueprints by record short name, with the name shown and whether it is unique.
        let named: Vec<(String, &starorg_core::model::Blueprint)> = gd
            .blueprints
            .iter()
            .map(|b| {
                let name = text(b.produces_name_key.as_deref())
                    .or_else(|| b.produces.as_deref().map(pretty))
                    .unwrap_or_else(|| b.short_name().to_owned());
                (name, b)
            })
            .collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut shared: HashSet<String> = HashSet::new();
        for (n, _) in &named {
            let k = normalize_name(n);
            if !seen.insert(k.clone()) {
                shared.insert(k);
            }
        }
        let bps: HashMap<String, RewardBlueprint> = named
            .into_iter()
            .map(|(name, b)| {
                let unique = !shared.contains(&normalize_name(&name));
                (
                    b.short_name().to_ascii_lowercase(),
                    RewardBlueprint {
                        id: b.id.clone(),
                        record: b.short_name().to_owned(),
                        name,
                        name_unique: unique,
                    },
                )
            })
            .collect();
        let pools: HashMap<String, Vec<&RewardBlueprint>> = gd
            .blueprint_pools
            .iter()
            .map(|p| {
                let list = p
                    .blueprints
                    .iter()
                    .filter_map(|e| bps.get(&e.blueprint.to_ascii_lowercase()))
                    .collect();
                (p.name.to_ascii_lowercase(), list)
            })
            .collect();
        let mut details: HashMap<String, ContractDetails> = HashMap::new();
        let mut rewards: HashMap<String, Vec<RewardBlueprint>> = HashMap::new();
        let mut titles: HashMap<String, String> = HashMap::new();
        for c in &gd.contracts {
            if c.debug_name.is_empty() {
                continue;
            }
            let key = c.debug_name.to_ascii_lowercase();
            if !titles.contains_key(&key)
                && let Some(t) = text(c.title_key.as_deref())
                    .map(|t| starorg_core::blueprints::finder::readable_title(&t))
                    .filter(|t| !t.is_empty())
            {
                titles.insert(key.clone(), t.chars().take(super::TEXT_MAX).collect());
            }
            let d = Self::details_of(c, &standings, &text);
            if !d.is_empty() {
                details.entry(key.clone()).or_default().merge(d);
            }
            for rw in &c.blueprint_rewards {
                let Some(list) = pools.get(&rw.pool.to_ascii_lowercase()) else {
                    continue;
                };
                let rows = rewards.entry(key.clone()).or_default();
                for b in list {
                    let dup = rows
                        .iter()
                        .any(|r| r.record.eq_ignore_ascii_case(&b.record) && r.id == b.id);
                    if !dup {
                        rows.push((*b).clone());
                    }
                }
            }
        }
        rewards.retain(|_, v| !v.is_empty());
        Self {
            details,
            rewards,
            titles,
        }
    }

    /// The in-game title of a contract (any case) from game data, `None` when it has none.
    pub fn title_for(&self, contract: &str) -> Option<String> {
        self.titles.get(&contract.to_ascii_lowercase()).cloned()
    }

    /// Fill the titles `runs` lack (history rows: the toast's title is never saved) from game
    /// data. A row with no title and no game data title keeps none (the UI shows its contract
    /// name).
    pub fn fill_titles(&self, runs: &mut [super::MissionRun]) {
        for r in runs {
            if r.title.is_none() {
                r.title = r.contract.as_deref().and_then(|c| self.title_for(c));
            }
        }
    }

    fn details_of(
        c: &Contract,
        standings: &HashMap<String, (Option<f64>, Option<&str>)>,
        text: &dyn Fn(Option<&str>) -> Option<String>,
    ) -> ContractDetails {
        // One row per faction and track, the amounts and order as in MISSION DETAILS (spec
        // mission-rep-all-factions, mission-rep-toggles): gains before losses, guilds first,
        // then record name; a faction's standing, then its affinity. Both tracks whatever the
        // text setting: this view is not the game text.
        let mut keyed: Vec<(String, f64)> = c
            .reputation_factions(true)
            .into_iter()
            .filter_map(|k| c.reputation_with(&k, true).map(|a| (k, a)))
            .collect();
        keyed.sort_by_key(|(k, a)| rep_order(k, *a < 0.0));
        let rep: Vec<ReputationGain> = keyed
            .into_iter()
            .flat_map(|(key, _)| {
                [RepTrack::Standing, RepTrack::Affinity]
                    .into_iter()
                    .filter_map(move |t| {
                        c.reputation_in(&key, true, t).map(|a| (key.clone(), t, a))
                    })
            })
            .take(REPUTATION_ROWS)
            .filter_map(|(key, track, amount)| {
                let r = c.reputation.iter().find(|r| faction_key(r) == key)?;
                let record = r.faction.as_deref().unwrap_or_default();
                let faction = starorg_core::model::short_name(record).to_ascii_lowercase();
                let label = text(r.faction_name_key.as_deref())
                    .unwrap_or_else(|| starorg_core::blueprints::finder::faction_label(&faction));
                Some(ReputationGain {
                    faction,
                    label,
                    amount,
                    affinity: track == RepTrack::Affinity,
                })
            })
            .collect();
        let min_standing = c
            .min_standing
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (min_reputation, key) = standings
                    .get(&s.to_ascii_lowercase())
                    .copied()
                    .unwrap_or((None, None));
                StandingNeed {
                    name: s.to_owned(),
                    label: text(key),
                    min_reputation,
                }
            });
        ContractDetails {
            cooldown_min: minutes(c.cooldown),
            respawn_min: minutes(c.respawn),
            crime_stat: c
                .crime_stat
                .filter(|cs| cs.min.is_finite() && cs.max.is_finite())
                .map(|cs| CrimeStatRange {
                    min: cs.min,
                    max: cs.max,
                }),
            min_standing,
            reputation: rep,
            once_only: c.once_only,
            systems: c
                .systems
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect(),
            item_rewards: c.item_rewards.len() as u32,
        }
    }

    /// Contracts with details / with blueprint rewards.
    pub fn counts(&self) -> (usize, usize) {
        (self.details.len(), self.rewards.len())
    }

    /// The planning details of a contract (any case), or `None` when game data has none.
    pub fn details_for(&self, contract: &str) -> Option<ContractDetails> {
        self.details.get(&contract.to_ascii_lowercase()).cloned()
    }

    /// The blueprints a contract (any case) can award and which `owned` holds; `None` for a
    /// contract that awards none.
    pub fn rewards_for(
        &self,
        contract: &str,
        owned: &dyn OwnedBlueprints,
    ) -> Option<ContractRewards> {
        let rows = self.rewards.get(&contract.to_ascii_lowercase())?;
        let (mut have, mut unsure) = (0u32, 0u32);
        let mut missing: Vec<String> = Vec::new();
        for r in rows {
            let state = owned.state(&BlueprintRef {
                id: &r.id,
                record: &r.record,
                name: &r.name,
                name_unique: r.name_unique,
            });
            match state {
                Owned::Yes => have += 1,
                Owned::Unsure => unsure += 1,
                Owned::No => {
                    if missing.len() < MISSING_NAMES && !missing.contains(&r.name) {
                        missing.push(r.name.clone());
                    }
                }
            }
        }
        Some(ContractRewards {
            total: rows.len() as u32,
            owned: have,
            unsure,
            missing,
            owned_known: owned.known(),
        })
    }

    /// Add `details` and `rewards` to the open contracts of `view` that game data knows
    /// (a row with rewards is marked `blueprint`), and mark the view as joined.
    pub fn annotate(&self, view: &mut MissionsView, owned: &dyn OwnedBlueprints) {
        view.game_data = true;
        for row in &mut view.active {
            let Some(c) = row.contract.as_deref() else {
                continue;
            };
            row.details = self.details_for(c);
            row.rewards = self.rewards_for(c, owned);
            if row.rewards.is_some() {
                row.blueprint = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
