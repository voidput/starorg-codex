//! Item facts for `global.ini` descriptions (spec item-text-data): the ships a paint fits,
//! where a commodity is illegal, what a consumable does and what a worn item holds, cut from
//! the build's datasets into the neutral [`starorg_core::model::ItemFacts`].

use crate::store::ToolResult;
use crate::tools::{Ctx, Tools};
use serde_json::Value;
use starorg_core::apply::OBTAIN_LATER;
use starorg_core::model::{ConsumableFact, FactsWanted, ItemFacts, LawFact};
use std::collections::BTreeMap;

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn number(v: &Value, k: &str) -> Option<f64> {
    v.get(k)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0)
}

/// `EntityClassDefinition.X` -> `x`.
fn class_of(row: &Value) -> Option<String> {
    let name = text(row, "recordName")?;
    Some(name.rsplit('.').next()?.to_ascii_lowercase())
}

/// `game-paints`: the ships each paint fits, each name once. A vehicle without a real name
/// (a class name with underscores: templates, drones) is left out.
pub fn paint_ships(paints: &Value) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for p in arr(paints, "paints") {
        let mut ships: Vec<String> = Vec::new();
        for v in arr(p, "vehicles") {
            let Some(name) = text(v, "name").filter(|n| !n.contains('_')) else {
                continue;
            };
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            if !ships.contains(&name) {
                ships.push(name);
            }
        }
        if let Some(class) = text(p, "className").filter(|_| !ships.is_empty()) {
            out.insert(class.to_ascii_lowercase(), ships);
        }
    }
    out
}

/// `game-law`: per commodity, under its resource name and its cargo item's class, where it
/// is prohibited and where it is a controlled substance. Only what each jurisdiction lists
/// itself.
pub fn law(law: &Value) -> BTreeMap<String, LawFact> {
    let mut out: BTreeMap<String, LawFact> = BTreeMap::new();
    let goods = |v: &Value, keys: [&str; 2]| -> Vec<String> {
        let mut g: Vec<String> = keys
            .iter()
            .flat_map(|k| arr(v, k))
            .filter_map(Value::as_str)
            .map(str::to_ascii_lowercase)
            .collect();
        g.sort();
        g.dedup();
        g
    };
    for j in arr(law, "jurisdictions") {
        let Some(place) = text(j, "displayName").or_else(|| text(j, "name")) else {
            continue;
        };
        for g in goods(j, ["prohibitedGoods", "prohibitedResources"]) {
            out.entry(g).or_default().illegal_in.push(place.to_string());
        }
        for class in arr(j, "controlledSubstanceClasses") {
            let Some(max) = class.get("maxPossessionScu").and_then(Value::as_f64) else {
                continue;
            };
            for g in goods(class, ["commodities", "resources"]) {
                let limits = &mut out.entry(g).or_default().limits;
                match limits.iter_mut().find(|(m, _)| *m == max) {
                    Some((_, places)) => places.push(place.to_string()),
                    None => limits.push((max, vec![place.to_string()])),
                }
            }
        }
    }
    out
}

/// A buff as the game's own food texts name it. The effects a drug hides (`...Mask`) and
/// internal ones have no name a player would know: `None`.
fn effect_name(buff: &str) -> Option<&'static str> {
    Some(match buff {
        "Atrophic" => "Atrophic",
        "CognitiveBoost" => "Cognitive Boosting",
        "CognitiveImpair" => "Cognitive Impairment",
        "Dehydrating" => "Dehydrating",
        "Energizing" => "Energizing",
        "Hydrating" => "Hydrating",
        "HyperMetabolic" => "Hyper-Metabolic",
        "Hypertrophic" => "Hypertrophic",
        "HypoMetabolic" => "Hypo-Metabolic",
        "OverdoseRevival" => "Overdose Revival",
        "RadiationAntidote" => "Radiation Antidote",
        _ => return None,
    })
}

/// `game-consumables`: what using up the whole item does.
pub fn consumables(data: &Value) -> BTreeMap<String, ConsumableFact> {
    let mut out = BTreeMap::new();
    for c in arr(data, "consumables") {
        let Some(class) = class_of(c) else { continue };
        let stat = |k: &str| c.get("stats").and_then(|s| number(s, k));
        let fact = ConsumableFact {
            hunger: stat("Hunger"),
            thirst: stat("Thirst"),
            health: number(c, "health"),
            stun: stat("Stun"),
            blood_drug: stat("BloodDrugLevel"),
            effects: arr(c, "buffs")
                .iter()
                .filter_map(|b| {
                    let name = effect_name(text(b, "buff")?)?;
                    Some((name.to_string(), number(b, "duration")))
                })
                .collect(),
        };
        if fact != ConsumableFact::default() {
            out.insert(class, fact);
        }
    }
    out
}

/// `game-armor`: what worn armour, backpacks and clothing hold.
pub fn storage(data: &Value) -> BTreeMap<String, f64> {
    ["armor", "clothing"]
        .iter()
        .flat_map(|k| arr(data, k))
        .filter_map(|i| Some((class_of(i)?, number(i, "storageMicroScu")?)))
        .collect()
}

/// The kinds asked for: their words for a warning and the dataset they are read from.
fn kinds(want: FactsWanted) -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        (want.paint_ships, "paint ships", "game-paints"),
        (want.law, "commodity law", "game-law"),
        (
            want.consumables,
            "food, drink and drug effects",
            "game-consumables",
        ),
        (want.storage, "worn item storage", "game-armor"),
    ]
    .into_iter()
    .filter_map(|(on, words, dataset)| on.then_some((words, dataset)))
}

/// How a caller wants its facts ([`crate::hints::ToolsObtain`]'s switches).
#[derive(Debug, Clone, Copy)]
pub struct FactsMode {
    /// Extract datasets that are not cached yet.
    pub extract: bool,
    pub deadline: Option<std::time::Instant>,
    /// What is not cached is left for a later run (the launch hooks), so say so.
    pub later: bool,
}

impl Tools {
    /// The item facts asked for, and one line per kind that was left out.
    pub fn item_facts(
        &self,
        channel: &str,
        want: FactsWanted,
        mode: FactsMode,
    ) -> (ItemFacts, Vec<String>) {
        let mut out = ItemFacts::default();
        let mut left = Vec::new();
        let ctx = Ctx::for_channel(&self.store, Some(channel));
        for (words, dataset) in kinds(want) {
            let read = || -> ToolResult<_> {
                let ctx = ctx.as_ref().map_err(Clone::clone)?;
                let late = mode
                    .deadline
                    .is_some_and(|d| std::time::Instant::now() >= d);
                if late {
                    return Err(crate::store::ToolError(format!(
                        "out of time; {OBTAIN_LATER}"
                    )));
                }
                self.store.json_in(ctx.ch, &ctx.dir, dataset, mode.extract)
            };
            match read() {
                Ok(v) => match dataset {
                    "game-paints" => out.paint_ships = paint_ships(&v),
                    "game-law" => out.law = law(&v),
                    "game-consumables" => out.consumables = consumables(&v),
                    _ => out.storage = storage(&v),
                },
                Err(_) if mode.later => left.push(format!(
                    "{words} left out: not read yet for this build; {OBTAIN_LATER}"
                )),
                Err(e) => left.push(format!("{words} left out: {e}")),
            }
        }
        (out, left)
    }

    /// Whether every dataset the facts need is cached for the channel's current build.
    pub fn item_facts_ready(&self, channel: &str, want: FactsWanted) -> bool {
        Ctx::for_channel(&self.store, Some(channel)).is_ok_and(|ctx| {
            kinds(want).all(|(_, d)| self.store.file_in(ctx.ch, &ctx.dir, d, false).is_ok())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paints_name_each_ship_once() {
        let v = json!({"paints": [
            {"className": "Paint_Zz_Red", "vehicles": [
                {"className": "ZZ_A", "name": "Zz Alpha  One"},
                {"className": "ZZ_A_Ai", "name": "Zz Alpha One"},
                {"className": "ZZ_T", "name": "ZZ_T_Template"},
                {"className": "ZZ_B", "name": "Zz Beta"}]},
            {"className": "Paint_Zz_None", "vehicles": []}
        ]});
        let p = paint_ships(&v);
        assert_eq!(p.len(), 1);
        assert_eq!(p["paint_zz_red"], ["Zz Alpha One", "Zz Beta"]);
    }

    #[test]
    fn law_goes_by_resource_and_cargo_class() {
        let v = json!({"jurisdictions": [
            {"name": "ZzCorp", "displayName": "Zz Corporation", "prohibitedGoods": ["zz_weed", "dust"],
             "prohibitedResources": ["ZzWeed", "Dust"],
             "controlledSubstanceClasses": [{"commodities": ["sap"], "resources": ["Sap"], "maxPossessionScu": 0.125}]},
            {"name": "ZzTown", "prohibitedResources": ["ZzWeed"],
             "controlledSubstanceClasses": [
                {"commodities": ["sap"], "resources": ["Sap"], "maxPossessionScu": 0.125},
                {"commodities": [], "resources": [], "maxPossessionScu": 0.125},
                {"commodities": ["dust"]}]}
        ]});
        let l = law(&v);
        assert_eq!(l["zzweed"].illegal_in, ["Zz Corporation", "ZzTown"]);
        assert_eq!(l["zz_weed"].illegal_in, ["Zz Corporation"]);
        assert_eq!(
            l["dust"].illegal_in,
            ["Zz Corporation"],
            "one entry, not two"
        );
        assert!(
            l["dust"].limits.is_empty(),
            "a class without a limit says nothing"
        );
        let places = vec!["Zz Corporation".to_string(), "ZzTown".to_string()];
        assert_eq!(l["sap"].limits, [(0.125, places)]);
    }

    #[test]
    fn consumables_keep_what_a_player_knows() {
        let v = json!({"consumables": [
            {"recordName": "EntityClassDefinition.Zz_Bar", "stats": {"Hunger": 21, "Thirst": 0},
             "buffs": [{"buff": "HypoMetabolic", "duration": 1200}, {"buff": "Energizing"}]},
            {"recordName": "EntityClassDefinition.Zz_Pen", "health": 112.5, "stats": {"BloodDrugLevel": 15},
             "buffs": [{"buff": "MoveSpeedMask"}, {"buff": "Slam", "duration": 0.01}]},
            {"recordName": "EntityClassDefinition.Zz_Cup"}
        ]});
        let c = consumables(&v);
        assert_eq!(c.len(), 2, "nothing to say about the cup");
        let bar = &c["zz_bar"];
        assert_eq!((bar.hunger, bar.thirst), (Some(21.0), None));
        let effects = [
            ("Hypo-Metabolic".to_string(), Some(1200.0)),
            ("Energizing".to_string(), None),
        ];
        assert_eq!(bar.effects, effects);
        let pen = &c["zz_pen"];
        assert_eq!((pen.health, pen.blood_drug), (Some(112.5), Some(15.0)));
        assert!(pen.effects.is_empty());
    }

    #[test]
    fn storage_is_read_from_armour_and_clothing() {
        let v = json!({
            "armor": [{"recordName": "EntityClassDefinition.Zz_Core", "storageMicroScu": 8000}, {"recordName": "EntityClassDefinition.Zz_Helmet"}],
            "clothing": [{"recordName": "EntityClassDefinition.Zz_Coat", "storageMicroScu": 1500.0}]
        });
        let s = storage(&v);
        assert_eq!(
            s,
            [
                ("zz_core".to_string(), 8000.0),
                ("zz_coat".to_string(), 1500.0)
            ]
            .into()
        );
    }
}
