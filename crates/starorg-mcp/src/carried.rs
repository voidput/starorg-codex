//! NPCs that carry an item, grouped by who they are: the "carried by enemies" source of the
//! WHERE TO GET `Carried by:` line ([`crate::hints`]), the `how_to_obtain` and `where_found`
//! answers and the Loot screen.
//!
//! Three ways an NPC's body holds an item, all from the build's datasets:
//!
//! - **worn**: its loadout (`game-npc-loadouts` `items`, the chance it spawns with it; even
//!   picks assumed, the dataset's `_assumptions`);
//! - **body**: its own loot table (the pockets: [`BulkObtain::bodies_all`], one roll per
//!   body, an estimate);
//! - **named**: a body-loot archetype its record's name spells
//!   ([`starorg_gamedata::query::carried`]; inferred, not stated by the data).
//!
//! Only lootable actors count, test and template records aside
//! ([`crate::loot_tree::gear_hidden`]). Hundreds of near-identical actor records collapse
//! into a few groups: who the actor is by its name when the name says it (the gang or
//! company after a named archetype: `First Legion`, through the string table's organization
//! names, else split into words), else its faction ([`crate::loot_tree::faction_label`]).
//! A group's chance is the best of its actors. Where an NPC spawns is not in the data, so
//! no group names a place; and an actor record is no proof the NPC spawns in the live game.

use crate::loot_tree::{faction_label, gear_hidden};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_gamedata::domains::npc_loadouts::NpcLoadouts;
use starorg_gamedata::query::carried::{NAMED_ASSUMPTION, named_by_actor, who_name};
use starorg_gamedata::query::obtain::{BulkObtain, LootIndex};
use starorg_gamedata::query::types::ItemTags;
use std::collections::{BTreeSet, HashMap};

/// Groups kept per item (the rest are counted).
pub const MAX_GROUPS: usize = 12;
/// Actor classes kept per group, as examples.
pub const MAX_CLASSES: usize = 5;

/// What the chances assume, for answers that show them.
pub const ASSUMPTION: &str = "chances are estimates per body: worn gear assumes an even pick among a loadout group's options; body loot assumes one roll of the NPC's loot table; named carries are inferred from the NPC record's name. An NPC record is no proof it spawns in the live game, and the data does not say where NPCs spawn.";

/// How the body holds the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// Worn or wielded: its loadout.
    Worn,
    /// Its own loot table.
    Body,
    /// A body-loot archetype its record's name spells (inferred).
    Named,
}

/// One group of NPCs that can carry an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarrierGroup {
    /// Who they are (`First Legion`, `Criminals`).
    pub who: String,
    /// The best estimated chance one body holds the item, 0 to 1.
    pub best: f64,
    /// Actor records in the group.
    pub npcs: usize,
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
    let suffix = starorg_gamedata::query::carried::ORG_NAME_SUFFIX.to_ascii_lowercase();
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
        index: Option<&LootIndex>,
        bulk: Option<(&BulkObtain<'_>, &[&ItemTags])>,
        orgs: &HashMap<String, String>,
    ) -> Self {
        let named = index.map(|i| named_by_actor(i, npcs)).unwrap_or_default();
        let actors: Vec<_> = npcs
            .actors
            .iter()
            .filter(|a| a.lootable && !gear_hidden(&a.class))
            .collect();
        let who: Vec<String> = actors
            .iter()
            .map(|a| {
                named
                    .get(&a.class.to_ascii_lowercase())
                    .and_then(|c| c.who.as_deref())
                    .map(|w| who_name(w, |k| orgs.get(&k.to_ascii_lowercase()).cloned()))
                    .unwrap_or_else(|| faction_label(a.faction.as_deref()))
            })
            .collect();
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
            if let Some(c) = named.get(&a.class.to_ascii_lowercase()) {
                for it in &c.items {
                    add(&it.item, ai, it.chance, Via::Named);
                }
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
            .map(|(item, hs)| (item, group(&hs, &actors, &who)))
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
                    "chance": round3(c.best),
                    "npcs": c.npcs,
                    "via": c.via,
                    "classes": c.classes,
                })
            })
            .collect();
        let mut assumes = vec![ASSUMPTION];
        if g.iter().any(|c| c.via.contains(&Via::Named)) {
            assumes.push(NAMED_ASSUMPTION);
        }
        Some(serde_json::json!({
            "groups": rows,
            "total": g.len(),
            "where": "not in the game data: no NPC is tied to a place or mission",
            "assumptions": assumes,
        }))
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// One item's hits as groups: by who, the best chance, distinct actors, best first (then
/// more actors, then by name).
fn group(
    hits: &[Hit],
    actors: &[&starorg_gamedata::domains::npc_loadouts::NpcActor],
    who: &[String],
) -> Vec<CarrierGroup> {
    // Per actor, its best way.
    let mut best: HashMap<usize, (f64, BTreeSet<Via>)> = HashMap::new();
    for h in hits {
        let e = best.entry(h.actor).or_insert((0.0, BTreeSet::new()));
        e.0 = e.0.max(h.odds);
        e.1.insert(h.via);
    }
    // (who, best odds, (odds, actor) of each NPC, ways)
    type Acc = (String, f64, Vec<(f64, usize)>, BTreeSet<Via>);
    let mut groups: Vec<Acc> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (&ai, (odds, via)) in &best {
        let w = who[ai].as_str();
        let gi = *at.entry(w).or_insert_with(|| {
            groups.push((w.to_string(), 0.0, Vec::new(), BTreeSet::new()));
            groups.len() - 1
        });
        let g = &mut groups[gi];
        g.1 = g.1.max(*odds);
        g.2.push((*odds, ai));
        g.3.extend(via.iter().copied());
    }
    let mut out: Vec<CarrierGroup> = groups
        .into_iter()
        .map(|(who, best, mut members, via)| {
            members.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| actors[a.1].class.cmp(&actors[b.1].class))
            });
            CarrierGroup {
                who,
                best,
                npcs: members.len(),
                via: via.into_iter().collect(),
                classes: members
                    .iter()
                    .take(MAX_CLASSES)
                    .map(|(_, ai)| actors[*ai].class.clone())
                    .collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.best
            .total_cmp(&a.best)
            .then_with(|| b.npcs.cmp(&a.npcs))
            .then_with(|| a.who.cmp(&b.who))
    });
    out
}

/// The item's groups as WHERE TO GET hints: the first `max` and how many in all.
pub fn carrier_hints(
    groups: &[CarrierGroup],
    max: usize,
) -> (Vec<starorg_core::model::CarrierHint>, usize) {
    (
        groups
            .iter()
            .take(max)
            .map(|g| starorg_core::model::CarrierHint {
                who: g.who.clone(),
                odds: Some(g.best),
                npcs: g.npcs,
            })
            .collect(),
        groups.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_gamedata::domains::npc_loadouts::{GearItem, NpcActor};
    use starorg_gamedata::query::obtain::{Datasets, LootData, build_loot_index};

    // Synthetic only: made-up gangs, items, tables and archetypes.
    fn loot() -> LootData {
        serde_json::from_value(serde_json::json!({
            "archetypes": [
                {"name": "V3LootArchetype_GlowToken", "entries": [
                    {"name": "Token dim grade", "weight": 50, "selector": {"entityClasses": {"entityClasses": ["zz_token_dim"]}}},
                    {"name": "Token bright grade", "weight": 35, "selector": {"entityClasses": {"entityClasses": ["zz_token_bright"]}}},
                    {"name": "Token blazing grade", "weight": 15, "selector": {"entityClasses": {"entityClasses": ["zz_token_blazing"]}}}
                ]}
            ],
            "tables": [
                {"name": "V3LootTable_Actor_Plain", "version": "v3", "lootArchetypes": [
                    {"name": "Snack", "weight": 1, "archetype": {"entries": [
                        {"name": "Snack", "weight": 1, "selector": {"entityClasses": {"entityClasses": ["zz_snack"]}}}
                    ]}, "optionalData": [{"priorityCount": 1}, {"chanceToExist": 0.5}]}
                ]},
                {"name": "V3LootTable_Actor_Elite_Token", "version": "v3", "lootArchetypes": [
                    {"name": "Token", "weight": 1, "archetype": {"lootArchetypeRecord": "v3lootarchetype_glowtoken"},
                     "optionalData": [{"priorityCount": 1}]}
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

    fn actor(class: &str, faction: &str, items: &[(&str, f64)]) -> NpcActor {
        NpcActor {
            class: class.into(),
            name: class.into(),
            faction: Some(faction.into()),
            loot_table: Some("v3loottable_actor_plain".into()),
            lootable: true,
            items: items
                .iter()
                .map(|(i, c)| GearItem {
                    item: (*i).into(),
                    slot: "Primary weapon".into(),
                    chance: *c,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn npcs() -> NpcLoadouts {
        let mut actors = Vec::new();
        for gang in ["ZebraClub", "OrchidRing"] {
            for role in ["Heavy", "Light"] {
                for level in ["", "_BrightGrade", "_BlazingGrade"] {
                    actors.push(actor(
                        &format!("Foe_{role}_Elite_GlowToken_{gang}{level}"),
                        "fakecivilians",
                        &[("zz_rifle", 0.25)],
                    ));
                }
            }
        }
        actors.push(actor(
            "Foe_Grunt_01",
            "genericcriminal",
            &[("zz_rifle", 0.5)],
        ));
        actors.push(actor(
            "Foe_Grunt_TestDummy",
            "genericcriminal",
            &[("zz_rifle", 1.0)],
        ));
        NpcLoadouts {
            actors,
            ..Default::default()
        }
    }

    fn build() -> Carriers {
        let l = loot();
        let index = build_loot_index(&l);
        let items = vec![
            item("zz_token_dim"),
            item("zz_token_bright"),
            item("zz_token_blazing"),
            item("zz_rifle"),
            item("zz_snack"),
        ];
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
        Carriers::build(&npcs(), Some(&index), Some((&bulk, &refs)), &orgs)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn named_variants_map_to_the_right_item_and_group_by_gang() {
        let c = build();
        // Dim grade: only the base variants (no level word), 50% each; two gangs.
        let dim = c.of("ZZ_Token_Dim");
        let who: Vec<&str> = dim.iter().map(|g| g.who.as_str()).collect();
        // Same odds and size: by name; the string table names one gang.
        assert_eq!(who, ["The Orchid Ring", "Zebra Club"]);
        assert!(dim.iter().all(|g| close(g.best, 0.5) && g.npcs == 2));
        assert_eq!(dim[0].via, [Via::Named]);
        // Bright grade: the base variants at 35% and the BrightGrade ones for sure.
        let bright = c.of("zz_token_bright");
        assert!(bright.iter().all(|g| close(g.best, 1.0) && g.npcs == 4));
        assert_eq!(
            bright[1].classes[..2],
            [
                "Foe_Heavy_Elite_GlowToken_ZebraClub_BrightGrade".to_string(),
                "Foe_Light_Elite_GlowToken_ZebraClub_BrightGrade".to_string(),
            ]
        );
        let blazing = c.of("zz_token_blazing");
        assert!(blazing.iter().all(|g| close(g.best, 1.0) && g.npcs == 4));
    }

    #[test]
    fn worn_gear_and_body_loot_group_with_test_records_left_out() {
        let c = build();
        let rifle = c.of("zz_rifle");
        // The grunt's own faction; the elites by gang; the test dummy is left out.
        assert_eq!(rifle[0].who, "Criminals");
        assert!(close(rifle[0].best, 0.5));
        assert_eq!(rifle[0].npcs, 1);
        assert_eq!(rifle.len(), 3);
        assert_eq!(rifle.iter().map(|g| g.npcs).sum::<usize>(), 13);
        assert!(rifle.iter().all(|g| g.via == [Via::Worn]));
        // Body loot: the plain table's snack slot, always filled, there half the time.
        let snack = c.of("zz_snack");
        assert!(
            snack
                .iter()
                .all(|g| close(g.best, 0.5) && g.via == [Via::Body])
        );
        assert_eq!(snack.iter().map(|g| g.npcs).sum::<usize>(), 13);
        // Answers and hints are capped and counted.
        let a = c.answer("zz_rifle", 1).unwrap();
        assert_eq!(a["groups"].as_array().unwrap().len(), 1);
        assert_eq!(a["total"], 3);
        assert_eq!(a["groups"][0]["via"][0], "worn");
        assert!(c.answer("zz_nothing", 5).is_none());
        let named = c.answer("zz_token_dim", 5).unwrap();
        assert_eq!(named["assumptions"].as_array().unwrap().len(), 2);
        let (h, total) = carrier_hints(c.of("zz_rifle"), 2);
        assert_eq!((h.len(), total), (2, 3));
        assert_eq!(h[0].who, "Criminals");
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
