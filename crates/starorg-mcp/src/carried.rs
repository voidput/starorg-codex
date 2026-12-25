//! NPCs that carry an item, grouped by who they are: the "carried by enemies" source of the
//! WHERE TO GET `Carried by:` line ([`crate::hints`]), the `how_to_obtain` and `where_found`
//! answers and the Loot screen.
//!
//! Two ways an NPC's body holds an item, both from the build's datasets:
//!
//! - **worn**: its loadout (`game-npc-loadouts` `items`: what it wears and wields, and what
//!   its inventory holds, such as a security pass in the backpack; the chance it spawns with
//!   it, even picks assumed: the dataset's `_assumptions`);
//! - **body**: its own loot table (the pockets: [`BulkObtain::bodies_all`], one roll per
//!   body, an estimate).
//!
//! Only lootable actors count, test and template records aside
//! ([`crate::loot_tree::gear_hidden`]). Hundreds of near-identical actor records collapse
//! into a few groups: a combatant's gang or company by its record's name
//! ([`starorg_gamedata::query::npc_who`]: `First Legion`, `Covalex`, `Outlaws`,
//! `Security`), else its faction ([`crate::loot_tree::faction_label`]), else what it does
//! ([`crate::loot_tree::npc_role`]). Town NPCs (civilians, populace, shop staff, workers,
//! mission givers outside any gang: [`is_town`]) count in their group, but the in-game line
//! reads only the group's other records ([`CarrierGroup::outside`]), so a city civilian's
//! shirt gets no line. A group's chance is the best of its records; `of` and `up_to` say how
//! many of its records carry the item and whether they differ. Where an NPC spawns is not in the
//! data, so no group names a place; and an actor record is no proof the NPC spawns in the
//! live game.

use crate::loot_tree::{
    HOSTILE_FACTIONS, ROLE_CIVILIANS, ROLE_COMBAT, ROLE_ENGINEERS, ROLE_GUARDS, ROLE_MISSIONS,
    ROLE_OTHER, ROLE_SHOPS, faction_by_words, faction_label, gear_hidden, npc_role, squash,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_gamedata::domains::npc_loadouts::NpcLoadouts;
use starorg_gamedata::query::npc_who::{
    Gang, ORG_NAME_SUFFIX, Side, combatant_gangs, enemy_gang, gang_name, spaced_words,
};
use starorg_gamedata::query::obtain::BulkObtain;
use starorg_gamedata::query::types::ItemTags;
use std::collections::{BTreeSet, HashMap};

/// Groups kept per item (the rest are counted).
pub const MAX_GROUPS: usize = 12;
/// Actor classes kept per group, as examples.
pub const MAX_CLASSES: usize = 5;
/// The in-game line leaves out a group whose best chance is under this.
pub const HINT_FLOOR: f64 = 0.01;

/// What the chances assume, for answers that show them.
pub const ASSUMPTION: &str = "chances are estimates per body: worn gear assumes an even pick among a loadout group's options; body loot assumes one roll of the NPC's loot table. A group's chance is the best of its records that carry the item (`npcs` of `of`); `outsideTown` is the same without town NPCs (civilians, staff, workers by their record's words), which the in-game line leaves out (`town`: only they carry it). An NPC record is no proof it spawns in the live game, and the data does not say where NPCs spawn.";

/// What a caller says when the NPC loadouts are not read for the build.
pub const UNAVAILABLE: &str = "the NPC loadouts are not read for this build yet: Read game data in the app, an apply, or one dataset_search of npc-loadouts reads them; then ask again";

/// The civilian factions' label ([`faction_label`]).
const CIVILIANS: &str = "Civilians";

/// How the body holds the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// Its loadout: worn, wielded or in its inventory.
    Worn,
    /// Its own loot table.
    Body,
}

/// How some of a group's records carry an item: the best chance, whether they differ, how
/// many carry it and how many there are.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub best: f64,
    pub up_to: bool,
    pub npcs: usize,
    pub of: usize,
}

/// One group of NPCs that can carry an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarrierGroup {
    /// Who they are (`First Legion`, `Security`, `Criminals`).
    pub who: String,
    /// `outlaw` or `security` for a combatant gang; `None` otherwise.
    pub side: Option<String>,
    /// Every record that carries it is a town NPC ([`is_town`]).
    pub town: bool,
    /// The same over the group's records that are not town NPCs (`None`: only town NPCs
    /// carry it): what the in-game line reads.
    pub outside: Option<Spread>,
    /// The best estimated chance one body holds the item, 0 to 1.
    pub best: f64,
    /// Whether the records that carry it do so at different chances.
    pub up_to: bool,
    /// Records in the group that carry the item.
    pub npcs: usize,
    /// Records in the group in all.
    pub of: usize,
    /// How their bodies hold it, in [`Via`] order.
    pub via: Vec<Via>,
    /// Up to [`MAX_CLASSES`] actor classes, likeliest first.
    pub classes: Vec<String>,
}

/// Every item's carrier groups, by item class (lower case), best first.
#[derive(Debug, Default)]
pub struct Carriers {
    by_item: HashMap<String, Vec<CarrierGroup>>,
}

/// Organization display names from the string table (`game-strings-english`): keys ending
/// in the organization suffix, lower case.
pub fn org_names(strings: Option<&Value>) -> HashMap<String, String> {
    let suffix = starorg_gamedata::query::npc_who::ORG_NAME_SUFFIX.to_ascii_lowercase();
    strings
        .and_then(|s| s.get("strings"))
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter(|(k, _)| k.to_ascii_lowercase().ends_with(&suffix))
                .filter_map(|(k, v)| Some((k.to_ascii_lowercase(), v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Who an actor is: its group (name and side) and whether it is a town NPC.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Who {
    pub name: String,
    pub side: Option<Side>,
    pub town: bool,
}

/// A town NPC, outside any gang: by its record's words a member of the populace, a civilian
/// by wealth (`V2_Male_LowWealth_...`), a civilian archetype (`...-Civilians-...`, its pilots
/// too), a non-fighting city archetype (`NPC_Archetypes-...-Guards-...`, a surgeon; not
/// `..._Outlaw_Heavy`), or a civilian, shop or bar staff, worker or mission giver by role.
/// Never when its faction is a hostile one ([`HOSTILE_FACTIONS`]): a gang's cook or engineer
/// still fights, even when its record is a civilian archetype; the role words also need a
/// record whose words do not say outlaw. The data does not say where an NPC is, so its
/// record's words stand in.
pub fn is_town(class: &str, faction: Option<&str>) -> bool {
    if faction.is_some_and(|f| {
        HOSTILE_FACTIONS
            .iter()
            .any(|h| h.eq_ignore_ascii_case(f.trim()))
    }) {
        return false;
    }
    let role = npc_role(class);
    let lower = class.to_ascii_lowercase();
    let hostile = OUTLAW_WORDS.iter().any(|w| lower.contains(w));
    lower.contains("populace")
        || lower.contains("wealth_")
        || lower.contains("-civilians-")
        || (lower.starts_with("npc_archetype") && [ROLE_GUARDS, ROLE_OTHER].contains(&role))
        || (!hostile && [ROLE_CIVILIANS, ROLE_SHOPS, ROLE_ENGINEERS, ROLE_MISSIONS].contains(&role))
}

/// The group name of NPCs that fight for no gang the data names.
pub const HOSTILE_NPCS: &str = "Hostile NPCs";

/// Record words of an outlaw: such a record is never a town NPC, and with no faction or gang
/// it is one of the `Outlaws`.
const OUTLAW_WORDS: &[&str] = &["outlaw", "criminal", "pirate", "slaver"];

/// A gang's display name: its side's label for a generic gang, the organization's name from
/// the string table (`<word>_RepUI_Name`, or a name there spelt as the word), a faction's
/// label spelt as the word ([`faction_by_words`]), an acronym as it is (`ASD`), else its
/// words when it has several (`FirstLegion` -> `First Legion`). `None` for a single word
/// none of these knows (`Contestedzones`) when `strict`.
fn gang_label(g: &Gang, orgs: &HashMap<String, String>, strict: bool) -> Option<String> {
    // A faction of the same name spells it the faction's way, so the two make one group.
    gang_label_raw(g, orgs, strict).map(|n| faction_by_words(&n).map_or(n, str::to_string))
}

fn gang_label_raw(g: &Gang, orgs: &HashMap<String, String>, strict: bool) -> Option<String> {
    if g.generic() {
        return Some(gang_name(g, |_| None));
    }
    if let Some(n) = orgs.get(&format!("{}{}", g.word, ORG_NAME_SUFFIX).to_ascii_lowercase()) {
        return Some(gang_name(g, |_| Some(n.clone())));
    }
    let sq = squash(&g.word);
    let mut by_value: Vec<&String> = orgs.values().filter(|v| squash(v) == sq).collect();
    by_value.sort();
    if let Some(n) = by_value.first() {
        return Some((*n).clone());
    }
    if let Some(l) = faction_by_words(&g.word) {
        return Some(l.to_string());
    }
    if g.word.len() > 1
        && g.word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Some(g.word.clone());
    }
    let words = spaced_words(&g.word);
    (!strict || words.contains(' ')).then_some(words)
}

/// Who every actor of `npcs` is (lower-case class -> [`Who`]), by the rule in the module
/// docs; `orgs` is [`org_names`].
pub fn who_of_actors(npcs: &NpcLoadouts, orgs: &HashMap<String, String>) -> HashMap<String, Who> {
    let gangs = combatant_gangs(npcs.actors.iter().map(|a| a.class.as_str()));
    npcs.actors
        .iter()
        .map(|a| {
            let k = a.class.to_ascii_lowercase();
            let faction = a
                .faction
                .as_deref()
                .map(str::trim)
                .filter(|f| !f.is_empty());
            let who = if let Some(g) = gangs.get(&k) {
                Who {
                    name: gang_label(g, orgs, false).unwrap_or_else(|| spaced_words(&g.word)),
                    side: g.side,
                    town: false,
                }
            } else if let Some(g) = enemy_gang(&a.class) {
                Who {
                    name: gang_label(&g, orgs, true).unwrap_or_else(|| HOSTILE_NPCS.to_string()),
                    side: g.side,
                    town: false,
                }
            } else {
                let role = npc_role(&a.class);
                let town = is_town(&a.class, faction);
                // The civilian factions hold enemies too (security forces, raiders): only a
                // town NPC of theirs is a civilian; the rest go by what they do.
                let label = faction
                    .map(|f| faction_label(Some(f)))
                    .filter(|f| town || f != CIVILIANS);
                let name = match label {
                    Some(f) => f,
                    None if town => CIVILIANS.to_string(),
                    None if OUTLAW_WORDS.iter().any(|w| k.contains(w)) => {
                        Side::Outlaw.label().to_string()
                    }
                    None if role == ROLE_COMBAT => HOSTILE_NPCS.to_string(),
                    None if role == ROLE_OTHER => "Other NPCs".to_string(),
                    None => role.to_string(),
                };
                Who {
                    name,
                    side: None,
                    town,
                }
            };
            (k, who)
        })
        .collect()
}

/// One (actor, item) way.
struct Hit {
    actor: usize,
    odds: f64,
    via: Via,
}

impl Carriers {
    /// Work out every item's carriers. `bulk` and `items` give the body-loot odds (`None`:
    /// no loot data, body loot left out); `orgs` is [`org_names`].
    pub fn build(
        npcs: &NpcLoadouts,
        bulk: Option<(&BulkObtain<'_>, &[&ItemTags])>,
        orgs: &HashMap<String, String>,
    ) -> Self {
        let whos = who_of_actors(npcs, orgs);
        let actors: Vec<_> = npcs
            .actors
            .iter()
            .filter(|a| a.lootable && !gear_hidden(&a.class))
            .collect();
        let who: Vec<Who> = actors
            .iter()
            .map(|a| whos[&a.class.to_ascii_lowercase()].clone())
            .collect();
        // Per group (by name: a faction and a gang of the same name are one group, the
        // gang's side kept): its records, those not town NPCs, and its side.
        let mut sizes: HashMap<&str, (usize, usize, Option<Side>)> = HashMap::new();
        for w in &who {
            let e = sizes.entry(w.name.as_str()).or_default();
            e.0 += 1;
            e.1 += usize::from(!w.town);
            e.2 = e.2.or(w.side);
        }
        let mut hits: HashMap<String, Vec<Hit>> = HashMap::new();
        let mut add = |item: &str, actor: usize, odds: f64, via: Via| {
            if odds > 0.0 && odds.is_finite() {
                hits.entry(item.to_ascii_lowercase())
                    .or_default()
                    .push(Hit { actor, odds, via });
            }
        };
        for (ai, a) in actors.iter().enumerate() {
            for it in &a.items {
                add(&it.item, ai, it.chance, Via::Worn);
            }
        }
        if let Some((bulk, items)) = bulk {
            let tables: Vec<String> = actors
                .iter()
                .filter_map(|a| a.loot_table.as_deref())
                .map(str::to_ascii_lowercase)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let refs: Vec<&str> = tables.iter().map(String::as_str).collect();
            let mut by_table: HashMap<&str, Vec<usize>> = HashMap::new();
            for (ai, a) in actors.iter().enumerate() {
                if let Some(t) = a.loot_table.as_deref()
                    && let Some(t) = refs.iter().find(|r| r.eq_ignore_ascii_case(t))
                {
                    by_table.entry(t).or_default().push(ai);
                }
            }
            for (item, per) in items.iter().zip(bulk.bodies_all(&refs, items)) {
                for (ti, h) in per {
                    for &ai in by_table.get(refs[ti]).into_iter().flatten() {
                        add(&item.class_name, ai, h.odds, Via::Body);
                    }
                }
            }
        }
        let by_item = hits
            .into_iter()
            .map(|(item, hs)| (item, group(&hs, &actors, &who, &sizes)))
            .collect();
        Self { by_item }
    }

    /// The item's groups, best first (empty when no NPC carries it).
    pub fn of(&self, class: &str) -> &[CarrierGroup] {
        self.by_item
            .get(&class.to_ascii_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Items with at least one carrier.
    pub fn items(&self) -> impl Iterator<Item = (&str, &[CarrierGroup])> {
        self.by_item.iter().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// The item's groups as an answer: the first `max`, how many in all and what the
    /// chances assume (`None` when no NPC carries it).
    pub fn answer(&self, class: &str, max: usize) -> Option<Value> {
        let g = self.of(class);
        if g.is_empty() {
            return None;
        }
        let rows: Vec<Value> = g
            .iter()
            .take(max)
            .map(|c| {
                serde_json::json!({
                    "who": c.who,
                    "side": c.side,
                    "town": c.town,
                    "outsideTown": c.outside.map(|o| serde_json::json!({
                        "chance": round3(o.best),
                        "upTo": o.up_to,
                        "npcs": o.npcs,
                        "of": o.of,
                    })),
                    "chance": round3(c.best),
                    "upTo": c.up_to,
                    "npcs": c.npcs,
                    "of": c.of,
                    "via": c.via,
                    "classes": c.classes,
                })
            })
            .collect();
        Some(serde_json::json!({
            "groups": rows,
            "total": g.len(),
            "where": "not in the game data: no NPC is tied to a place or mission",
            "assumptions": [ASSUMPTION],
        }))
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn side_word(s: Side) -> &'static str {
    match s {
        Side::Outlaw => "outlaw",
        Side::Security => "security",
    }
}

/// One item's hits as groups: by who, the best chance, distinct actors; outlaws and every
/// other group before security ones, then best first, more actors, by name.
fn group(
    hits: &[Hit],
    actors: &[&starorg_gamedata::domains::npc_loadouts::NpcActor],
    who: &[Who],
    sizes: &HashMap<&str, (usize, usize, Option<Side>)>,
) -> Vec<CarrierGroup> {
    // Per actor, its best way.
    let mut best: HashMap<usize, (f64, BTreeSet<Via>)> = HashMap::new();
    for h in hits {
        let e = best.entry(h.actor).or_insert((0.0, BTreeSet::new()));
        e.0 = e.0.max(h.odds);
        e.1.insert(h.via);
    }
    // (group, (odds, actor) of each NPC, ways)
    type Key<'w> = &'w str;
    type Acc<'w> = (Key<'w>, Vec<(f64, usize)>, BTreeSet<Via>);
    let mut groups: Vec<Acc<'_>> = Vec::new();
    let mut at: HashMap<Key<'_>, usize> = HashMap::new();
    for (&ai, (odds, via)) in &best {
        let w = &who[ai];
        let key = w.name.as_str();
        let gi = *at.entry(key).or_insert_with(|| {
            groups.push((key, Vec::new(), BTreeSet::new()));
            groups.len() - 1
        });
        let g = &mut groups[gi];
        g.1.push((*odds, ai));
        g.2.extend(via.iter().copied());
    }
    let spread = |members: &[&(f64, usize)], of: usize| -> Option<Spread> {
        let top = members.first()?.0;
        let low = members.last()?.0;
        Some(Spread {
            best: top,
            up_to: (top - low).abs() > 1e-9,
            npcs: members.len(),
            of: of.max(members.len()),
        })
    };
    let mut out: Vec<CarrierGroup> = groups
        .into_iter()
        .map(|(key, mut members, via)| {
            members.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| actors[a.1].class.cmp(&actors[b.1].class))
            });
            let (of, outside_of, side) = sizes.get(key).copied().unwrap_or_default();
            let all: Vec<&(f64, usize)> = members.iter().collect();
            let away: Vec<&(f64, usize)> = members.iter().filter(|m| !who[m.1].town).collect();
            let s = spread(&all, of).expect("a group has a member");
            CarrierGroup {
                who: key.to_string(),
                side: side.map(|s| side_word(s).to_string()),
                town: away.is_empty(),
                outside: spread(&away, outside_of),
                best: s.best,
                up_to: s.up_to,
                npcs: s.npcs,
                of: s.of,
                via: via.into_iter().collect(),
                classes: members
                    .iter()
                    .take(MAX_CLASSES)
                    .map(|(_, ai)| actors[*ai].class.clone())
                    .collect(),
            }
        })
        .collect();
    let security = |g: &CarrierGroup| g.side.as_deref() == Some("security");
    out.sort_by(|a, b| {
        security(a)
            .cmp(&security(b))
            .then_with(|| b.best.total_cmp(&a.best))
            .then_with(|| b.npcs.cmp(&a.npcs))
            .then_with(|| a.who.cmp(&b.who))
    });
    out
}

/// The groups the in-game line shows, with what it says of each: the group's records that
/// are not town NPCs ([`CarrierGroup::outside`]), at least [`HINT_FLOOR`]; outlaws and other
/// groups before security ones, then best first.
pub fn in_game(groups: &[CarrierGroup]) -> Vec<(&CarrierGroup, Spread)> {
    let mut out: Vec<(&CarrierGroup, Spread)> = groups
        .iter()
        .filter_map(|g| Some((g, g.outside?)))
        .filter(|(_, s)| s.best >= HINT_FLOOR)
        .collect();
    let security = |g: &CarrierGroup| g.side.as_deref() == Some("security");
    out.sort_by(|a, b| {
        security(a.0)
            .cmp(&security(b.0))
            .then_with(|| b.1.best.total_cmp(&a.1.best))
            .then_with(|| b.1.npcs.cmp(&a.1.npcs))
            .then_with(|| a.0.who.cmp(&b.0.who))
    });
    out
}

/// The best chance a Carried by line alone needs to make a WHERE TO GET block: clothing (and
/// an item of no known type: worn items item-tags does not list) 25%, armour, weapons and the
/// rest 10%. An item that has a block anyway shows any line over [`HINT_FLOOR`].
pub fn alone_floor(item_type: Option<&str>) -> f64 {
    let t = item_type.unwrap_or("").to_ascii_lowercase();
    if t.is_empty() || t.starts_with("char_clothing") || t.starts_with("char_accessory") {
        0.25
    } else {
        0.10
    }
}

/// Whether `hints` (from [`carrier_hints`]) may make a block on their own for an item of
/// `item_type` ([`alone_floor`]).
pub fn stands_alone(hints: &[starorg_core::model::CarrierHint], item_type: Option<&str>) -> bool {
    let floor = alone_floor(item_type);
    hints
        .iter()
        .filter_map(|h| h.odds)
        .any(|o| o >= floor - 1e-9)
}

/// The item's groups as WHERE TO GET hints ([`in_game`]): the first `max` and how many in
/// all. A security gang is tagged `security` (not the generic `Security` group itself).
pub fn carrier_hints(
    groups: &[CarrierGroup],
    max: usize,
) -> (Vec<starorg_core::model::CarrierHint>, usize) {
    let shown = in_game(groups);
    (
        shown
            .iter()
            .take(max)
            .map(|(g, s)| starorg_core::model::CarrierHint {
                who: g.who.clone(),
                odds: Some(s.best),
                npcs: s.npcs,
                tag: (g.side.as_deref() == Some("security") && g.who != Side::Security.label())
                    .then(|| "security".to_string()),
                of: s.of,
                up_to: s.up_to,
            })
            .collect(),
        shown.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_gamedata::domains::npc_loadouts::{GearItem, NpcActor};
    use starorg_gamedata::query::obtain::{Datasets, LootData, build_loot_index};

    // Synthetic only: made-up gangs, items, tables and classes.
    fn loot() -> LootData {
        serde_json::from_value(serde_json::json!({
            "tables": [
                {"name": "V3LootTable_Actor_Plain", "version": "v3", "lootArchetypes": [
                    {"name": "Snack", "weight": 1, "archetype": {"entries": [
                        {"name": "Snack", "weight": 1, "selector": {"entityClasses": {"entityClasses": ["zz_snack"]}}}
                    ]}, "optionalData": [{"priorityCount": 1}, {"chanceToExist": 0.5}]}
                ]}
            ]
        }))
        .unwrap()
    }

    fn item(class: &str) -> ItemTags {
        ItemTags {
            class_name: class.into(),
            name: class.into(),
            id: class.into(),
            tags: vec!["LootGeneration/CanGenerateAsLoot".into()],
            ..Default::default()
        }
    }

    fn actor(class: &str, faction: Option<&str>, items: &[(&str, &str, f64)]) -> NpcActor {
        NpcActor {
            class: class.into(),
            name: class.into(),
            faction: faction.map(str::to_string),
            loot_table: Some("v3loottable_actor_plain".into()),
            lootable: true,
            items: items
                .iter()
                .map(|(i, slot, c)| GearItem {
                    item: (*i).into(),
                    slot: (*slot).into(),
                    chance: *c,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// Two outlaw gangs and one security company, each with plain records and token records
    /// whose backpack holds a token by level; a grunt, a town civilian, a test dummy.
    fn npcs() -> NpcLoadouts {
        let mut actors = Vec::new();
        for (side, gang) in [
            ("Criminal", "ZebraClub"),
            ("Criminal", "GenericOutlaws"),
            ("Lawful", "OrchidRing"),
        ] {
            for role in ["Heavy_Elite", "Light_Elite"] {
                actors.push(actor(
                    &format!("V2_Combatant_{side}_{role}_{gang}"),
                    Some("fakecivilians"),
                    &[("zz_rifle", "Primary weapon", 0.25)],
                ));
                for (level, token) in [("", "zz_token_dim"), ("_BrightGrade", "zz_token_bright")] {
                    actors.push(actor(
                        &format!("V2_Combatant_{side}_{role}_TokenRun_{gang}{level}"),
                        Some("fakecivilians"),
                        &[
                            ("zz_rifle", "Primary weapon", 0.25),
                            (token, "Carried", 1.0),
                        ],
                    ));
                }
            }
        }
        actors.push(actor(
            "PU_Human_Enemy_GroundCombat_Grunt_01",
            Some("genericcriminal"),
            &[("zz_rifle", "Primary weapon", 0.5)],
        ));
        actors.push(actor(
            "PU_Human_Enemy_GroundCombat_Grunt_02",
            None,
            &[("zz_rifle", "Primary weapon", 0.004)],
        ));
        actors.push(actor(
            "NPC_Archetypes-Male-Human-Civilians-Town-Civilian_01",
            Some("genericcivilians"),
            &[("zz_hat", "Clothing", 1.0)],
        ));
        // An enemy of a civilian faction goes by what it does.
        actors.push(actor(
            "PU_Human_Enemy_GroundCombat_NPC_Raider_01",
            Some("genericcivilians"),
            &[("zz_hat", "Clothing", 0.25)],
        ));
        // A company's shopkeeper (town) and its guard (not) wear the same coat.
        actors.push(actor(
            "PU_Human-Crusader-Shopkeeper-Male_01",
            Some("crusaderindustries"),
            &[("zz_coat", "Clothing", 1.0)],
        ));
        actors.push(actor(
            "PU_Human-Crusader-Security-Guard_01",
            Some("crusaderindustries"),
            &[("zz_coat", "Clothing", 0.5)],
        ));
        // A faction and a combatant gang of the same name: one group, the gang's side.
        actors.push(actor(
            "PU_Human-NineTails-Grunt-Male_01",
            Some("ninetails"),
            &[("zz_scarf", "Clothing", 1.0)],
        ));
        actors.push(actor(
            "V2_Combatant_Criminal_Heavy_Elite_NineTails",
            Some("fakecivilians"),
            &[("zz_scarf", "Clothing", 0.25)],
        ));
        // Ground-combat enemies by their gang word: from the string table, an acronym, or
        // "Hostile NPCs" for a word nothing names; the player stand-in and Arena Commander
        // records are left out; a mission giver is no boss.
        for (class, f) in [
            (
                "PU_Human_Enemy_GroundCombat_NPC_OrchidRing_sniper",
                "fakecivilians",
            ),
            (
                "PU_Human_Enemy_GroundCombat_NPC_ZZQ_soldier",
                "fakecivilians",
            ),
            (
                "PU_Human_Enemy_GroundCombat_NPC_Glasszones_cqc",
                "fakecivilians",
            ),
            (
                "PU_Human_Enemy_GroundCombat_NPC_pyro_outlaw_cqc",
                "fakecivilians",
            ),
            ("DummyPlayer", "fakecivilians"),
            ("PU_Human-Outlaw-Guard-Male-Light", ""),
            ("PU_Pilots_Human_Zebra_Pilot_Light_EA", "fakecivilians"),
            ("NPC_Archetypes-Male-Human-MissionGivers-RegenBoss", ""),
        ] {
            let f = (!f.is_empty()).then_some(f);
            actors.push(actor(class, f, &[("zz_mask", "Clothing", 1.0)]));
        }
        actors.push(actor(
            "Foe_Grunt_TestDummy",
            Some("genericcriminal"),
            &[("zz_rifle", "Primary weapon", 1.0)],
        ));
        NpcLoadouts {
            actors,
            ..Default::default()
        }
    }

    fn build() -> Carriers {
        let l = loot();
        let index = build_loot_index(&l);
        let items = vec![item("zz_rifle"), item("zz_snack")];
        let d = Datasets {
            items: items.clone(),
            loot: Some(l),
            ..Default::default()
        };
        let bulk = BulkObtain::new(&d, Some(&index));
        let refs: Vec<&ItemTags> = items.iter().collect();
        let orgs = HashMap::from([(
            "orchidring_repui_name".to_string(),
            "The Orchid Ring".to_string(),
        )]);
        Carriers::build(&npcs(), Some((&bulk, &refs)), &orgs)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn inventory_tokens_group_by_gang_outlaws_first() {
        let c = build();
        let dim = c.of("ZZ_Token_Dim");
        let who: Vec<(&str, Option<&str>)> = dim
            .iter()
            .map(|g| (g.who.as_str(), g.side.as_deref()))
            .collect();
        // Same odds and size: outlaws by name, the security company last; a Generic gang is
        // its side's label; the string table names one.
        assert_eq!(
            who,
            [
                ("Outlaws", Some("outlaw")),
                ("Zebra Club", Some("outlaw")),
                ("The Orchid Ring", Some("security"))
            ]
        );
        // Two of each gang's six records carry the dim token, all for sure.
        assert!(
            dim.iter()
                .all(|g| close(g.best, 1.0) && g.npcs == 2 && g.of >= 6 && !g.up_to)
        );
        assert_eq!(dim[0].via, [Via::Worn]);
        let bright = c.of("zz_token_bright");
        assert_eq!(
            bright[1].classes,
            [
                "V2_Combatant_Criminal_Heavy_Elite_TokenRun_ZebraClub_BrightGrade",
                "V2_Combatant_Criminal_Light_Elite_TokenRun_ZebraClub_BrightGrade"
            ]
        );
        // Hints: tagged, "some", the generic security group untagged.
        let (h, total) = carrier_hints(dim, 12);
        assert_eq!(total, 3);
        assert_eq!(h[2].tag.as_deref(), Some("security"));
        assert!(h.iter().all(|x| x.npcs == 2 && x.of >= 6 && !x.up_to));
        assert_eq!(h[0].tag, None);
    }

    #[test]
    fn floors_town_npcs_and_body_loot() {
        let c = build();
        let rifle = c.of("zz_rifle");
        // The grunt's faction at 50%; a record with no faction goes by its role, never "No
        // faction"; the test dummy is left out.
        assert_eq!(rifle[0].who, "Criminals");
        assert!(close(rifle[0].best, 0.5));
        let combat = rifle.iter().find(|g| g.who == HOSTILE_NPCS).unwrap();
        assert!(combat.best < HINT_FLOOR);
        assert!(rifle.iter().all(|g| g.who != crate::loot_tree::NO_FACTION));
        // Under the floor: left out of the hints, kept in the answer.
        let (h, total) = carrier_hints(rifle, 12);
        assert!(h.iter().all(|x| x.who != HOSTILE_NPCS));
        assert_eq!(total, rifle.len() - 1);
        // The town civilian's hat: in the answer, never in game.
        let hat = c.of("zz_hat");
        let civ = hat.iter().find(|g| g.who == "Civilians").unwrap();
        assert!(civ.town && civ.outside.is_none());
        let (h, total) = carrier_hints(hat, 12);
        assert_eq!(total, 1);
        assert_eq!(h[0].who, HOSTILE_NPCS);
        assert!(is_town("PU_Human-Populace-Guard-Male_01", None));
        assert!(is_town(
            "NPC_Archetypes-Male-Human-Guards-Glasstown-Guard_01",
            None
        ));
        assert!(is_town("V2_Male_LowWealth_Farming_ZebraClub", None));
        assert!(is_town(
            "NPC_Archetypes-Male-Human-Civilians-Glasstown-Pilot_01",
            None
        ));
        assert!(!is_town(
            "NPC_Archetypes-Male-Human-Pirate-Glasstown_Outlaw_Heavy_01",
            None
        ));
        assert!(!is_town("PU_Human_Enemy_GroundCombat_Grunt_01", None));
        // A hostile faction's cook or engineer fights, even as a civilian archetype; a lawful
        // one's is staff.
        assert!(!is_town(
            "NPC_Archetypes-Male-Human-Civilians-Glasstown-Cook_01",
            Some("ninetails")
        ));
        assert!(!is_town(
            "PU_Human-ZebraClub-Engineer-Male_01",
            Some("ninetails")
        ));
        assert!(is_town(
            "PU_Human-ZebraClub-Engineer-Male_01",
            Some("crusaderindustries")
        ));
        assert!(!is_town("PU_Human-Outlaw-Worker-Male_01", None));
        // A group with town and other records: one group; the line reads the others only.
        let coat = c.of("zz_coat");
        assert_eq!(coat.len(), 1);
        assert!(!coat[0].town && coat[0].npcs == 2 && close(coat[0].best, 1.0) && coat[0].up_to);
        let (h, _) = carrier_hints(coat, 12);
        assert_eq!(h[0].who, "Crusader Industries");
        // Same name: one group, outlaw side, both records.
        let scarf = c.of("zz_scarf");
        assert_eq!(scarf.len(), 1, "{scarf:?}");
        assert_eq!(
            (
                scarf[0].who.as_str(),
                scarf[0].side.as_deref(),
                scarf[0].npcs
            ),
            ("Nine Tails", Some("outlaw"), 2)
        );
        assert!(close(scarf[0].best, 1.0) && scarf[0].up_to);
        let mask: Vec<&str> = c.of("zz_mask").iter().map(|g| g.who.as_str()).collect();
        let mut sorted = mask.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            [
                "Civilians",
                "Hostile NPCs",
                "Outlaws",
                "The Orchid Ring",
                "ZZQ"
            ],
            "{mask:?}"
        );
        assert!(close(h[0].odds.unwrap(), 0.5) && h[0].npcs == 1 && !h[0].up_to && h[0].of == 1);
        // Body loot: the plain table's snack slot, always filled, there half the time.
        let snack = c.of("zz_snack");
        assert!(
            snack
                .iter()
                .all(|g| close(g.best, 0.5) && g.via == [Via::Body])
        );
        // Answers are capped and counted.
        let a = c.answer("zz_rifle", 1).unwrap();
        assert_eq!(a["groups"].as_array().unwrap().len(), 1);
        assert_eq!(a["total"], rifle.len());
        assert_eq!(a["groups"][0]["via"][0], "worn");
        // The criminals: one grunt, the only record of the faction, wears the rifle.
        assert_eq!(a["groups"][0]["npcs"], 1);
        assert_eq!(a["groups"][0]["of"], 1);
        assert_eq!(a["groups"][0]["outsideTown"]["of"], 1);
        // The company: its shopkeeper is in town, its guard is not.
        let coat = c.answer("zz_coat", 5).unwrap();
        assert_eq!(coat["groups"][0]["of"], 2);
        assert_eq!(coat["groups"][0]["outsideTown"]["of"], 1);
        assert!(c.answer("zz_nothing", 5).is_none());
        assert_eq!(a["assumptions"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn org_names_read_the_string_table() {
        let s = serde_json::json!({"strings": {
            "ZebraClub_RepUI_Name": "Zebra Club Ltd",
            "ZebraClub_RepUI_Desc": "no",
        }});
        let m = org_names(Some(&s));
        assert_eq!(m.len(), 1);
        assert_eq!(m["zebraclub_repui_name"], "Zebra Club Ltd");
        assert!(org_names(None).is_empty());
    }
}
