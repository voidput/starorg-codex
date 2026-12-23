//! (ours) What an NPC carries beyond its loadout and its own loot table, as far as the data
//! lets it be inferred: a **named carry**.
//!
//! Some actor records are named for a body-loot archetype they are meant to carry
//! (`..._Elite_DoorAccessKeycard_<Gang>_HighSec` and `V3LootArchetype_DoorAccessKeycard`),
//! yet neither their loadout nor their loot table holds it: the record points at a generic
//! actor table, and the table that does roll the archetype is referenced by no actor (the
//! game picks it at run time). [`named_carries`] ties such an actor to the archetype by its
//! class name, and only when:
//!
//! - a run of the class name's `_`-separated words spells the archetype's name after its
//!   prefix (`DoorAccessKeycard` for `V3LootArchetype_DoorAccessKeycard`, case-insensitive);
//! - an actor loot table (a table named `..._Actor_...`, templates aside) rolls that
//!   archetype, so the archetype is body loot in the first place (a word such as `Clothing`
//!   in an actor's name, matching a container archetype, does not count);
//! - the actor's own loot table does not roll it already.
//!
//! The archetype's entries that name entity classes are the items. A word after the match
//! that only one entry's name holds (`HighSec` in `Keycard high sec`, letters and digits,
//! case-insensitive) narrows the carry to that entry: a variant of the actor; without one,
//! every entry by its weight. The words left after the match are who the actor is (a gang,
//! a company: `FirstLegion`), read by [`who_name`].
//!
//! The chance is an estimate in the body-loot model of
//! [`crate::query::obtain::body_hits`]: the slot of the actor table that rolls the archetype
//! (always there when the table fills it first, else its weight among the others, scaled by
//! `chanceToExist`) times the entry's share of the archetype (1 for a narrowed variant). All
//! of it is inferred from names, not stated by the data, and an actor record is no proof
//! the actor spawns in the live game: callers say so.

use super::obtain::{LootIndex, Selector, Table};
use crate::domains::npc_loadouts::{NpcActor, NpcLoadouts};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// What a caller shows beside a named carry.
pub const NAMED_ASSUMPTION: &str = "inferred from the NPC record's name: a body-loot archetype its class name spells, which an NPC loot table rolls but its own does not; the chance is that table's slot odds times the entry's weight share (a level word in the name narrows it to one entry)";

/// One item an actor carries by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedItem {
    /// The item's entity class, lower case.
    pub item: String,
    /// The archetype entry's name (`Keycard high sec`).
    pub entry: String,
    /// Estimated chance one body holds it, 0 to 1.
    pub chance: f64,
}

/// An actor tied to a body-loot archetype by its class name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedCarry {
    /// The actor's class name.
    pub actor: String,
    /// The archetype's record name (`V3LootArchetype_DoorAccessKeycard`).
    pub archetype: String,
    /// The class-name word that narrowed the carry to one entry (`HighSec`), if any.
    pub variant: Option<String>,
    /// The class-name words after the archetype's, the variant left out (`FirstLegion`):
    /// who the actor is, when the name says it.
    pub who: Option<String>,
    pub items: Vec<NamedItem>,
}

/// Lower case, letters and digits only.
fn squash(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// An archetype's name after its record prefix (`V3LootArchetype_DoorAccessKeycard` ->
/// `dooraccesskeycard`, lower case, `_` kept between its own words); `None` for an inline
/// archetype (`Table:Slot`) or one without a prefix.
fn archetype_key(name: &str) -> Option<String> {
    if name.contains(':') {
        return None;
    }
    let (_, rest) = name.split_once('_')?;
    (!rest.is_empty()).then(|| rest.to_ascii_lowercase())
}

/// An NPC body's loot table: `..._Actor_...`, templates aside.
pub fn is_actor_table(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("_actor_") && !l.contains("template")
}

/// The odds a body that rolls `table` gets slot `si` at all (the model of
/// [`crate::query::obtain::body_hits`]).
fn slot_there(table: &Table, si: usize) -> f64 {
    let slot = &table.slots[si];
    let chance = slot.chance.unwrap_or(1.0);
    if slot.guaranteed {
        return chance;
    }
    let v3 = table.version.eq_ignore_ascii_case("v3")
        || table.name.to_ascii_lowercase().starts_with("v3");
    let rest: f64 = table
        .slots
        .iter()
        .filter(|s| !(v3 && s.guaranteed))
        .map(|s| s.weight)
        .sum();
    if rest > 0.0 {
        (slot.weight / rest).min(1.0) * chance
    } else {
        0.0
    }
}

/// A body-loot archetype: its record name, best slot odds over the actor tables that roll
/// it, and its class-naming entries.
struct BodyArchetype<'a> {
    name: String,
    there: f64,
    entries: Vec<&'a Selector>,
}

fn body_archetypes(index: &LootIndex) -> BTreeMap<String, BodyArchetype<'_>> {
    let mut out: BTreeMap<String, BodyArchetype<'_>> = BTreeMap::new();
    for t in index.tables.iter().filter(|t| is_actor_table(&t.name)) {
        for (si, slot) in t.slots.iter().enumerate() {
            let Some(a) = &slot.archetype else { continue };
            let Some(key) = archetype_key(&a.name) else {
                continue;
            };
            let there = slot_there(t, si);
            let e = out.entry(key).or_insert_with(|| BodyArchetype {
                name: a.name.clone(),
                there: 0.0,
                entries: a.primary.iter().filter(|s| !s.classes.is_empty()).collect(),
            });
            e.there = e.there.max(there);
        }
    }
    out.retain(|_, a| !a.entries.is_empty() && a.there > 0.0);
    out
}

/// Archetype keys a loot table rolls (lower case, as [`archetype_key`]).
fn table_keys(index: &LootIndex, table: &str) -> Vec<String> {
    index
        .table(table)
        .map(|t| {
            t.slots
                .iter()
                .filter_map(|s| s.archetype.as_ref().and_then(|a| archetype_key(&a.name)))
                .collect()
        })
        .unwrap_or_default()
}

/// Where in `words` (lower case) the archetype key's words run, as (start, length).
fn find_run(words: &[String], key: &str) -> Option<(usize, usize)> {
    let n = key.split('_').count();
    (0..words.len().saturating_sub(n - 1))
        .find_map(|i| (words[i..i + n].join("_") == key).then_some((i, n)))
}

/// The named carry of one actor, if its name spells a body-loot archetype.
fn carry_of(
    actor: &NpcActor,
    archetypes: &BTreeMap<String, BodyArchetype<'_>>,
    index: &LootIndex,
) -> Option<NamedCarry> {
    let raw: Vec<&str> = actor.class.split('_').filter(|w| !w.is_empty()).collect();
    let words: Vec<String> = raw.iter().map(|w| w.to_ascii_lowercase()).collect();
    let own = actor
        .loot_table
        .as_deref()
        .map(|t| table_keys(index, t))
        .unwrap_or_default();
    // The longest archetype name the class spells wins (`a_b` over `b`).
    let (key, (at, len)) = archetypes
        .keys()
        .filter(|k| !own.contains(k))
        .filter_map(|k| find_run(&words, k).map(|r| (k, r)))
        .max_by_key(|(k, (_, n))| (*n, k.len()))?;
    let a = &archetypes[key];
    let after: Vec<&str> = raw[at + len..].to_vec();
    let names: Vec<String> = a
        .entries
        .iter()
        .map(|s| squash(s.name.as_deref().unwrap_or_default()))
        .collect();
    // A word only one entry's name holds narrows the carry to that entry.
    let mut variant: Option<(usize, usize)> = None;
    for (wi, w) in after.iter().enumerate() {
        let w = squash(w);
        if w.len() < 3 {
            continue;
        }
        let hits: Vec<usize> = (0..names.len())
            .filter(|&i| names[i].contains(&w))
            .collect();
        if let [one] = hits.as_slice() {
            variant = Some((wi, *one));
        }
    }
    let total: f64 = a.entries.iter().map(|s| s.weight.max(0.0)).sum();
    let mut items: Vec<NamedItem> = Vec::new();
    for (ei, s) in a.entries.iter().enumerate() {
        let share = match variant {
            Some((_, one)) if one == ei => 1.0,
            Some(_) => continue,
            None if total > 0.0 => s.weight.max(0.0) / total,
            None => 1.0 / a.entries.len() as f64,
        };
        let n = s.classes.len().max(1) as f64;
        for c in &s.classes {
            let chance = a.there * share / n;
            if chance > 0.0 {
                items.push(NamedItem {
                    item: c.to_ascii_lowercase(),
                    entry: s.name.clone().unwrap_or_default(),
                    chance,
                });
            }
        }
    }
    if items.is_empty() {
        return None;
    }
    let who: Vec<&str> = after
        .iter()
        .enumerate()
        .filter(|(i, _)| variant.is_none_or(|(v, _)| v != *i))
        .map(|(_, w)| *w)
        .collect();
    Some(NamedCarry {
        actor: actor.class.clone(),
        archetype: a.name.clone(),
        variant: variant.map(|(i, _)| after[i].to_string()),
        who: (!who.is_empty()).then(|| who.join("_")),
        items,
    })
}

/// Every actor of `npcs` tied to a body-loot archetype by its class name (see the module
/// doc), in actor order. Unlootable actors are left out.
pub fn named_carries(index: &LootIndex, npcs: &NpcLoadouts) -> Vec<NamedCarry> {
    let archetypes = body_archetypes(index);
    if archetypes.is_empty() {
        return Vec::new();
    }
    npcs.actors
        .iter()
        .filter(|a| a.lootable)
        .filter_map(|a| carry_of(a, &archetypes, index))
        .collect()
}

/// [`named_carries`] by actor class (lower case).
pub fn named_by_actor(index: &LootIndex, npcs: &NpcLoadouts) -> HashMap<String, NamedCarry> {
    named_carries(index, npcs)
        .into_iter()
        .map(|c| (c.actor.to_ascii_lowercase(), c))
        .collect()
}

/// `FirstLegion` -> `First Legion`, `GenericOutlaws_2` -> `Generic Outlaws 2`: words split at
/// a lower-to-upper case change, a letter-digit change and `_`.
pub fn spaced_words(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
        } else {
            if let Some(p) = prev {
                let split = (c.is_ascii_uppercase() && p.is_ascii_lowercase())
                    || (c.is_ascii_digit() && p.is_ascii_alphabetic())
                    || (c.is_ascii_alphabetic() && p.is_ascii_digit());
                if split {
                    out.push(' ');
                }
            }
            out.push(c);
        }
        prev = Some(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Suffix of the string-table key that names an organization in the reputation screens
/// (`ShatteredBlade_RepUI_Name`).
pub const ORG_NAME_SUFFIX: &str = "_RepUI_Name";

/// A readable name for who an actor is (a [`NamedCarry::who`] such as `ShatteredBlade`): the
/// organization's own name when the string table has `<who>_RepUI_Name` (`lookup` takes a
/// key and answers its text, any case), else the words of `who` ([`spaced_words`]).
pub fn who_name(who: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    if let Some(n) = lookup(&format!("{who}{ORG_NAME_SUFFIX}"))
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && !n.starts_with('@'))
    {
        return n;
    }
    spaced_words(who)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::obtain::{LootData, build_loot_index};
    use serde_json::json;

    // Synthetic: made-up archetype, table, item and gang names.
    fn loot() -> LootData {
        serde_json::from_value(json!({
            "archetypes": [
                {"name": "V3LootArchetype_GlowToken", "entries": [
                    {"name": "Token dim grade", "weight": 60, "selector": {"entityClasses": {"entityClasses": ["zz_token_dim"]}}},
                    {"name": "Token bright grade", "weight": 30, "selector": {"entityClasses": {"entityClasses": ["zz_token_bright"]}}},
                    {"name": "Token blazing grade", "weight": 10, "selector": {"entityClasses": {"entityClasses": ["zz_token_blazing"]}}}
                ]},
                {"name": "V3LootArchetype_Socks", "entries": [
                    {"name": "Socks", "weight": 1, "selector": {"entityClasses": {"entityClasses": ["zz_socks"]}}}
                ]},
                {"name": "V3LootArchetype_Snacks", "entries": [
                    {"name": "Snack", "weight": 1, "selector": {"entityClasses": {"entityClasses": ["zz_snack"]}}}
                ]}
            ],
            "tables": [
                {"name": "V3LootTable_Actor_Plain", "version": "v3", "lootArchetypes": [
                    {"name": "Snacks", "weight": 1, "archetype": {"lootArchetypeRecord": "v3lootarchetype_snacks"}}
                ]},
                {"name": "V3LootTable_Actor_Elite_Token", "version": "v3", "lootArchetypes": [
                    {"name": "Ammo", "weight": 3, "archetype": {"entries": []}},
                    {"name": "Token", "weight": 1, "archetype": {"lootArchetypeRecord": "v3lootarchetype_glowtoken"},
                     "optionalData": [{"priorityCount": 1}]}
                ]},
                {"name": "V3LootTable_Crate_Socks", "version": "v3", "lootArchetypes": [
                    {"name": "Socks", "weight": 1, "archetype": {"lootArchetypeRecord": "v3lootarchetype_socks"}}
                ]}
            ]
        }))
        .unwrap()
    }

    fn actor(class: &str, table: &str) -> NpcActor {
        NpcActor {
            class: class.into(),
            name: spaced_words(class),
            loot_table: Some(table.into()),
            lootable: true,
            ..Default::default()
        }
    }

    fn npcs() -> NpcLoadouts {
        NpcLoadouts {
            actors: vec![
                actor(
                    "Foe_Heavy_Elite_GlowToken_ZebraClub",
                    "v3loottable_actor_plain",
                ),
                actor(
                    "Foe_Heavy_Elite_GlowToken_ZebraClub_BrightGrade",
                    "v3loottable_actor_plain",
                ),
                actor(
                    "Foe_Light_Elite_GlowToken_ZebraClub_Blazing",
                    "v3loottable_actor_plain",
                ),
                actor(
                    "Foe_Light_Elite_GlowToken_OrchidRing",
                    "v3loottable_actor_plain",
                ),
                // Its own table already rolls the archetype: not a named carry.
                actor("Foe_GlowToken_Own", "v3loottable_actor_elite_token"),
                // Socks are container loot only: a word in a name does not make them body loot.
                actor("Civ_Socks_Wearer", "v3loottable_actor_plain"),
                NpcActor {
                    lootable: false,
                    ..actor("Foe_GlowToken_Ghost", "v3loottable_actor_plain")
                },
            ],
            ..Default::default()
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn names_tie_actors_to_body_archetypes_and_levels_narrow_them() {
        let index = build_loot_index(&loot());
        let c = named_carries(&index, &npcs());
        let classes: Vec<&str> = c.iter().map(|c| c.actor.as_str()).collect();
        assert_eq!(
            classes,
            [
                "Foe_Heavy_Elite_GlowToken_ZebraClub",
                "Foe_Heavy_Elite_GlowToken_ZebraClub_BrightGrade",
                "Foe_Light_Elite_GlowToken_ZebraClub_Blazing",
                "Foe_Light_Elite_GlowToken_OrchidRing",
            ]
        );
        // Base variant: every entry by weight, the slot always filled.
        let base = &c[0];
        assert_eq!(base.archetype, "V3LootArchetype_GlowToken");
        assert_eq!(base.who.as_deref(), Some("ZebraClub"));
        assert_eq!(base.variant, None);
        let ch: Vec<(&str, f64)> = base
            .items
            .iter()
            .map(|i| (i.item.as_str(), i.chance))
            .collect();
        assert_eq!(ch.len(), 3);
        assert!(close(ch[0].1, 0.6) && ch[0].0 == "zz_token_dim");
        assert!(close(ch[1].1, 0.3) && close(ch[2].1, 0.1));
        // `BrightGrade` holds the words of one entry only: that entry, for sure.
        let bright = &c[1];
        assert_eq!(bright.variant.as_deref(), Some("BrightGrade"));
        assert_eq!(bright.who.as_deref(), Some("ZebraClub"));
        assert_eq!(bright.items.len(), 1);
        assert_eq!(bright.items[0].item, "zz_token_bright");
        assert!(close(bright.items[0].chance, 1.0));
        // A single word works too.
        assert_eq!(c[2].items[0].item, "zz_token_blazing");
        assert_eq!(c[3].who.as_deref(), Some("OrchidRing"));
    }

    #[test]
    fn org_names_come_from_the_string_table_else_from_the_words() {
        let table = |k: &str| {
            (k.eq_ignore_ascii_case("ZebraClub_RepUI_Name")).then(|| "The Zebra Club".to_string())
        };
        assert_eq!(who_name("ZebraClub", table), "The Zebra Club");
        assert_eq!(who_name("OrchidRing", table), "Orchid Ring");
        assert_eq!(spaced_words("GenericOutlaws"), "Generic Outlaws");
        assert_eq!(spaced_words("Gang_2B"), "Gang 2 B");
        assert_eq!(spaced_words("FirstLegion"), "First Legion");
        // An empty or unresolved string falls back.
        assert_eq!(who_name("OrchidRing", |_| Some("@x".into())), "Orchid Ring");
    }

    #[test]
    fn slot_odds_follow_the_body_model() {
        let index = build_loot_index(&loot());
        let t = index.table("V3LootTable_Actor_Elite_Token").unwrap();
        assert!(close(slot_there(t, 1), 1.0));
        assert!(close(slot_there(t, 0), 1.0));
        assert!(is_actor_table("V3LootTable_Actor_X"));
        assert!(!is_actor_table("V3LootTable_Actor_X_TEMPLATE"));
        assert!(!is_actor_table("V3LootTable_Crate_Socks"));
    }
}
