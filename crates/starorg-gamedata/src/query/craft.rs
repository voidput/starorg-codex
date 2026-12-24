//! What crafting quality does to an item: the modifiers a blueprint's slots carry
//! (`game-blueprints` `tiers[].costs[..].modifiers[]`, quality 0 to 1000), combined per
//! property and applied to the item's base stats where a property's stat is known.
//!
//! What the records state and what this adds:
//!
//! - Stated: per slot, per property, ranges `{startQuality, endQuality, atStart, atEnd}` of
//!   a range type `..._Linear` (a factor) or `..._LinearIntegerAdditive` (an added step).
//! - Inferred, [`RULES`]: a value inside a range is linear between its two ends (the type's
//!   name; the curve is not stated); slots naming the same property multiply (factors) or add
//!   (steps), since the modifier and its context hold no operator or weight; which stat a
//!   property changes is read from its name ([`STAT_PROPERTIES`]), no record links them.
//! - Left out: a quality outside every range (no value; the 500 / 501 gap of two-range
//!   modifiers) and modifiers with no range (`rangesNull`), which are listed, not applied.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The parts of `game-blueprints` this reads.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftData {
    pub blueprints: Vec<CraftBlueprint>,
    /// Property names; only in published dumps (`properties[]`), empty in local extractions.
    pub properties: Vec<CraftProperty>,
    pub summary: CraftSummary,
}

/// `summary`: `withModifiers` tells a dataset that carries modifiers from one written before
/// they were read.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftSummary {
    pub with_modifiers: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftProperty {
    pub property: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftBlueprint {
    pub name: String,
    pub record_name: String,
    pub display_name: Option<String>,
    /// The item class it makes.
    pub produces: Option<String>,
    pub tiers: Vec<CraftTier>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftTier {
    pub craft_time_seconds: Option<f64>,
    pub costs: Vec<CostNode>,
}

/// A cost node of any kind (`resource`, `item`, `choice`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CostNode {
    pub kind: String,
    pub label: Option<String>,
    pub slot: Option<String>,
    pub resource: Option<String>,
    pub item: Option<String>,
    pub modifiers: Vec<QualityModifier>,
    pub options: Vec<CostNode>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QualityModifier {
    pub property: String,
    /// `factor` or `additive`; absent without a range.
    pub kind: Option<String>,
    pub ranges: Vec<QualityRange>,
    pub ranges_null: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QualityRange {
    pub start_quality: Option<f64>,
    pub end_quality: Option<f64>,
    pub at_start: Option<f64>,
    pub at_end: Option<f64>,
}

/// What a crafted answer states it assumed; repeated in every answer.
pub const RULES: [&str; 4] = [
    "ranges: the blueprint's recorded per-slot modifier ranges over material quality 0 to 1000 (game-blueprints)",
    "inferred: inside a range the value is linear between its two recorded ends (the range type is named Linear; the curve is not stated)",
    "inferred: slots that name the same property multiply (factors) or add (additive steps); the records do not state how slots combine",
    "q0 / q1000: every slot at that quality; min / max: any mix of slot qualities. A quality outside every recorded range has no value, and a modifier with no range is listed under noRange and not applied",
];

/// Stats of an item's record a property is taken to change: `(stat, path in the record,
/// properties)`. Inferred from the names: no record links a `gpp_*` property to a stat
/// field. `dps` takes both weapon properties. A stat is given only where the record has
/// the field.
pub const STAT_PROPERTIES: [(&str, &str, &[&str]); 9] = [
    ("alpha", "alpha", &["gpp_weapon_damage"]),
    ("fireRate", "fireRate", &["gpp_weapon_firerate"]),
    ("dps", "dps", &["gpp_weapon_damage", "gpp_weapon_firerate"]),
    (
        "shieldHealth",
        "stats.MaxShieldHealth",
        &["gpp_shield_maxhealth"],
    ),
    (
        "powerOutput",
        "stats.powerOutput",
        &["gpp_itemresource_powergeneration"],
    ),
    (
        "coolantOutput",
        "stats.coolantOutput",
        &["gpp_itemresource_coolantgeneration"],
    ),
    ("driveSpeed", "stats.driveSpeed", &["gpp_quantum_speed"]),
    (
        "quantumFuelRequirement",
        "stats.quantumFuelRequirement",
        &["gpp_quantum_fuelrequirement"],
    ),
    ("health", "health", &["gpp_health_maxhealth"]),
];

/// The value of a range at `q`: linear between the ends (inferred, see [`RULES`]).
fn range_at(r: &QualityRange, q: f64) -> Option<f64> {
    let (s, e) = (r.start_quality?, r.end_quality?);
    let (a, b) = (r.at_start?, r.at_end?);
    if q < s.min(e) || q > s.max(e) {
        return None;
    }
    if e == s {
        return Some(a);
    }
    Some(a + (b - a) * (q - s) / (e - s))
}

/// The modifier's value at quality `q`: from the first recorded range that holds `q`.
pub fn value_at(m: &QualityModifier, q: f64) -> Option<f64> {
    m.ranges.iter().find_map(|r| range_at(r, q))
}

/// Lowest and highest value over every recorded range (linear pieces: their ends).
pub fn extremes(m: &QualityModifier) -> Option<(f64, f64)> {
    let ends: Vec<f64> = m
        .ranges
        .iter()
        .filter(|r| r.start_quality.is_some() && r.end_quality.is_some())
        .flat_map(|r| [r.at_start, r.at_end])
        .flatten()
        .collect();
    let lo = ends.iter().copied().reduce(f64::min)?;
    let hi = ends.iter().copied().reduce(f64::max)?;
    Some((lo, hi))
}

/// Every modifier of the first tier with the slot it sits on: a choice node's label (or
/// slot, its trailing `:` dropped), a leaf's resource or item under its slot.
pub fn slot_modifiers(bp: &CraftBlueprint) -> Vec<(String, &QualityModifier)> {
    fn label(n: &CostNode) -> Option<String> {
        n.label
            .as_deref()
            .or(n.slot.as_deref())
            .map(|s| s.trim_end_matches(':').trim().to_string())
            .filter(|s| !s.is_empty())
    }
    fn walk<'a>(
        nodes: &'a [CostNode],
        parent: Option<&str>,
        out: &mut Vec<(String, &'a QualityModifier)>,
    ) {
        for n in nodes {
            let own = if n.kind == "choice" {
                label(n)
            } else {
                let leaf = n.resource.clone().or_else(|| n.item.clone());
                match (parent, leaf) {
                    (Some(p), Some(l)) => Some(format!("{p} / {l}")),
                    (p, l) => l.or(p.map(str::to_string)),
                }
            };
            let here = own
                .clone()
                .or(parent.map(str::to_string))
                .unwrap_or_else(|| "(slot)".into());
            out.extend(n.modifiers.iter().map(|m| (here.clone(), m)));
            walk(&n.options, own.as_deref().or(parent), out);
        }
    }
    let mut out = Vec::new();
    if let Some(t) = bp.tiers.first() {
        walk(&t.costs, None, &mut out);
    }
    out
}

/// One property's combined effect.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyEffect {
    pub property: String,
    /// The property's name, when the dataset has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `factor` (multiplies the stat) or `additive` (added to it).
    pub kind: String,
    /// The slots whose modifiers are combined.
    pub slots: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q0: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q1000: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Slots whose modifier for this property has no recorded range: not applied.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub no_range: Vec<String>,
}

fn round(x: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (x * f).round() / f
}

/// Lowest and highest of `op` folded over one value per pair, trying both ends of each.
fn fold_extremes(pairs: &[(f64, f64)], start: f64, op: fn(f64, f64) -> f64) -> (f64, f64) {
    let mut acc = vec![start];
    for &(lo, hi) in pairs {
        acc = acc.iter().flat_map(|a| [op(*a, lo), op(*a, hi)]).collect();
        acc.sort_by(f64::total_cmp);
        acc.dedup();
        // Only the extremes matter for monotone operations on the next step.
        if acc.len() > 2 {
            acc = vec![acc[0], acc[acc.len() - 1]];
        }
    }
    (acc[0], acc[acc.len() - 1])
}

/// Modifiers of one property and kind, with the slot each sits on.
type Group<'a> = ((String, Option<String>), Vec<(String, &'a QualityModifier)>);

/// The blueprint's modifiers combined per property and kind, in first-seen order.
pub fn effects(bp: &CraftBlueprint, properties: &[CraftProperty]) -> Vec<PropertyEffect> {
    let mods = slot_modifiers(bp);
    let mut groups: Vec<Group<'_>> = Vec::new();
    for (slot, m) in mods {
        let key = (m.property.clone(), m.kind.clone());
        match groups
            .iter_mut()
            .find(|(k, _)| k.0 == key.0 && (k.1 == key.1 || key.1.is_none() || k.1.is_none()))
        {
            Some((k, list)) => {
                if k.1.is_none() {
                    k.1 = key.1;
                }
                list.push((slot, m));
            }
            None => groups.push((key, vec![(slot, m)])),
        }
    }
    groups
        .into_iter()
        .map(|((property, kind), list)| {
            let kind = kind.unwrap_or_else(|| "factor".into());
            let additive = kind == "additive";
            let (start, op): (f64, fn(f64, f64) -> f64) = if additive {
                (0.0, |a, b| a + b)
            } else {
                (1.0, |a, b| a * b)
            };
            let (ranged, none): (Vec<_>, Vec<_>) =
                list.into_iter().partition(|(_, m)| !m.ranges.is_empty());
            let at = |q: f64| -> Option<f64> {
                let mut v = start;
                for (_, m) in &ranged {
                    v = op(v, value_at(m, q)?);
                }
                Some(round(v, 4))
            };
            let pairs: Option<Vec<(f64, f64)>> = ranged.iter().map(|(_, m)| extremes(m)).collect();
            let (min, max) = match pairs.filter(|p| !p.is_empty()) {
                Some(p) => {
                    let (lo, hi) = fold_extremes(&p, start, op);
                    (Some(round(lo, 4)), Some(round(hi, 4)))
                }
                None => (None, None),
            };
            let has = !ranged.is_empty();
            PropertyEffect {
                name: properties
                    .iter()
                    .find(|p| p.property.eq_ignore_ascii_case(&property))
                    .and_then(|p| p.name.clone()),
                property,
                kind,
                slots: ranged.iter().map(|(s, _)| s.clone()).collect(),
                q0: if has { at(0.0) } else { None },
                q1000: if has { at(1000.0) } else { None },
                min,
                max,
                no_range: none.into_iter().map(|(s, _)| s).collect(),
            }
        })
        .collect()
}

/// A base stat of the item and what the combined modifiers make of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatRange {
    /// The stat (`alpha`, `shieldHealth`).
    pub stat: String,
    /// The recorded value: the stock item.
    pub base: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q0: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q1000: Option<f64>,
    pub min: f64,
    pub max: f64,
    /// The properties applied.
    pub from: Vec<String>,
    /// True when a property applied sits on two or more slots: the value then rests on
    /// the inferred combine rule (see [`RULES`]). False: one slot each, no combining.
    pub estimated: bool,
}

/// Two decimals from 1 up, four significant figures below (a fuel rate of 0.0433).
fn round_stat(x: f64) -> f64 {
    if x == 0.0 || x.abs() >= 1.0 {
        return round(x, 2);
    }
    round(x, 3 - x.abs().log10().floor() as i32)
}

/// [`STAT_PROPERTIES`] applied to a stats `record`: each stat whose field the record has
/// and whose properties have an effect. Factors multiply the base, additive steps are
/// then added. Inferred (see [`RULES`]).
pub fn stat_ranges(effects: &[PropertyEffect], record: &Value) -> Vec<StatRange> {
    let mut out = Vec::new();
    for (stat, path, props) in STAT_PROPERTIES {
        let field = path.split('.').try_fold(record, |v, k| v.get(k));
        let Some(base) = field.and_then(Value::as_f64) else {
            continue;
        };
        let used: Vec<&PropertyEffect> = effects
            .iter()
            .filter(|e| props.contains(&e.property.as_str()) && e.min.is_some())
            .collect();
        if used.is_empty() {
            continue;
        }
        let additive = |e: &PropertyEffect| e.kind == "additive";
        let at = |f: fn(&PropertyEffect) -> Option<f64>| -> Option<f64> {
            let mut v = base;
            for e in used.iter().filter(|e| !additive(e)) {
                v *= f(e)?;
            }
            for e in used.iter().filter(|e| additive(e)) {
                v += f(e)?;
            }
            Some(round_stat(v))
        };
        let pairs = |add: bool| -> Vec<(f64, f64)> {
            used.iter()
                .filter(|e| additive(e) == add)
                .filter_map(|e| Some((e.min?, e.max?)))
                .collect()
        };
        let (lo, hi) = fold_extremes(&pairs(false), base, |a, b| a * b);
        let (add_lo, add_hi) = fold_extremes(&pairs(true), 0.0, |a, b| a + b);
        out.push(StatRange {
            stat: stat.to_string(),
            base,
            q0: at(|e| e.q0),
            q1000: at(|e| e.q1000),
            min: round_stat(lo + add_lo),
            max: round_stat(hi + add_hi),
            from: used.iter().map(|e| e.property.clone()).collect(),
            estimated: used.iter().any(|e| e.slots.len() > 1),
        });
    }
    out
}

/// The blueprints that make the item of class `class`.
pub fn blueprints_for<'a>(data: &'a CraftData, class: &str) -> Vec<&'a CraftBlueprint> {
    data.blueprints
        .iter()
        .filter(|b| {
            b.produces
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(class))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn linear(property: &str, ranges: &[(f64, f64, f64, f64)]) -> Value {
        json!({"property": property, "kind": "factor", "ranges": ranges.iter().map(|(s, e, a, b)|
            json!({"startQuality": s, "endQuality": e, "atStart": a, "atEnd": b})).collect::<Vec<_>>()})
    }

    /// Synthetic: two slots both changing `gpp_zz_kick`, one slot changing damage and rate,
    /// a two-range modifier with the 500 / 501 gap, and a modifier with no range.
    fn data() -> CraftData {
        serde_json::from_value(json!({
            "blueprints": [
                {"name": "Zz Test Rifle", "recordName": "CraftingBlueprintRecord.BP_ZZ_RIFLE", "produces": "zz_rifle_01",
                 "tiers": [{"craftTimeSeconds": 60, "costs": [{"kind": "choice", "count": 3, "label": "ASPECTS", "options": [
                    {"kind": "choice", "label": "Frame", "slot": "FRAME", "modifiers": [linear("gpp_zz_kick", &[(0.0, 1000.0, 1.2, 0.8)])],
                     "options": [{"kind": "resource", "resource": "Zzium"}]},
                    {"kind": "choice", "slot": "STOCK:", "modifiers": [linear("gpp_zz_kick", &[(0.0, 1000.0, 1.1, 0.9)])],
                     "options": [{"kind": "resource", "resource": "Zzium"}]},
                    {"kind": "choice", "label": "Barrel", "modifiers": [
                        linear("gpp_weapon_damage", &[(0.0, 1000.0, 0.9, 1.1)]),
                        linear("gpp_weapon_firerate", &[(0.0, 1000.0, 0.8, 1.2)]),
                        {"property": "gpp_zz_armour", "ranges": [], "rangesNull": true}
                     ], "options": [{"kind": "item", "item": "zz_part", "modifiers": [linear("gpp_zz_heat", &[(0.0, 500.0, 0.5, 1.0), (501.0, 1000.0, 1.0, 2.0)])]}]}
                 ]}]}]},
                {"name": "Zz Plain Box", "recordName": "CraftingBlueprintRecord.BP_ZZ_BOX", "produces": "zz_box",
                 "tiers": [{"costs": [{"kind": "resource", "resource": "Zzium"}]}]}
            ],
            "properties": [{"property": "gpp_weapon_damage", "name": "Zz Punch"}]
        }))
        .unwrap()
    }

    fn effect<'a>(e: &'a [PropertyEffect], p: &str) -> &'a PropertyEffect {
        e.iter().find(|x| x.property == p).unwrap()
    }

    #[test]
    fn ranges_are_read_linearly_and_gaps_have_no_value() {
        let m: QualityModifier = serde_json::from_value(linear(
            "x",
            &[(0.0, 500.0, 0.5, 1.0), (501.0, 1000.0, 1.0, 2.0)],
        ))
        .unwrap();
        assert_eq!(value_at(&m, 0.0), Some(0.5));
        assert_eq!(value_at(&m, 250.0), Some(0.75));
        assert_eq!(value_at(&m, 500.0), Some(1.0));
        assert_eq!(value_at(&m, 500.5), None, "the gap");
        assert_eq!(value_at(&m, 1000.0), Some(2.0));
        assert_eq!(extremes(&m), Some((0.5, 2.0)));
        let none = QualityModifier {
            ranges_null: true,
            ..Default::default()
        };
        assert_eq!((value_at(&none, 0.0), extremes(&none)), (None, None));
    }

    #[test]
    fn slots_on_one_property_multiply() {
        let d = data();
        let e = effects(&d.blueprints[0], &d.properties);
        let kick = effect(&e, "gpp_zz_kick");
        assert_eq!(kick.slots, ["Frame", "STOCK"]);
        assert_eq!((kick.q0, kick.q1000), (Some(1.32), Some(0.72)));
        assert_eq!((kick.min, kick.max), (Some(0.72), Some(1.32)));
        let dmg = effect(&e, "gpp_weapon_damage");
        assert_eq!(dmg.name.as_deref(), Some("Zz Punch"));
        assert_eq!((dmg.q0, dmg.q1000), (Some(0.9), Some(1.1)));
        // A leaf modifier sits under its slot; its two ranges reach both extremes.
        let heat = effect(&e, "gpp_zz_heat");
        assert_eq!(heat.slots, ["Barrel / zz_part"]);
        assert_eq!((heat.min, heat.max), (Some(0.5), Some(2.0)));
        // No range: listed, not applied.
        let armour = effect(&e, "gpp_zz_armour");
        assert_eq!(armour.no_range, ["Barrel"]);
        assert!(armour.slots.is_empty() && armour.q0.is_none() && armour.min.is_none());
    }

    #[test]
    fn additive_steps_add_up() {
        let bp: CraftBlueprint = serde_json::from_value(json!({"name": "Zz", "recordName": "R", "tiers": [{"costs": [
            {"kind": "choice", "label": "A", "modifiers": [{"property": "gpp_zz_pips", "kind": "additive", "ranges": [
                {"startQuality": 0, "endQuality": 499, "atStart": -1, "atEnd": -1}, {"startQuality": 500, "endQuality": 1000, "atStart": 1, "atEnd": 1}]}], "options": []},
            {"kind": "choice", "label": "B", "modifiers": [{"property": "gpp_zz_pips", "kind": "additive", "ranges": [
                {"startQuality": 0, "endQuality": 1000, "atStart": 0, "atEnd": 2}]}], "options": []}
        ]}]})).unwrap();
        let e = effects(&bp, &[]);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].kind, "additive");
        assert_eq!(
            (e[0].q0, e[0].q1000, e[0].min, e[0].max),
            (Some(-1.0), Some(3.0), Some(-1.0), Some(3.0))
        );
    }

    #[test]
    fn weapon_stats_from_damage_and_rate() {
        let d = data();
        let e = effects(&d.blueprints[0], &d.properties);
        let s = stat_ranges(
            &e,
            &json!({"alpha": 10.0, "fireRate": 600.0, "dps": 100.0, "range": 50}),
        );
        let by = |k: &str| s.iter().find(|x| x.stat == k).unwrap();
        assert_eq!((by("alpha").min, by("alpha").max), (9.0, 11.0));
        assert_eq!(
            (by("fireRate").q0, by("fireRate").q1000),
            (Some(480.0), Some(720.0))
        );
        let dps = by("dps");
        assert_eq!((dps.min, dps.max, dps.base), (72.0, 132.0, 100.0));
        assert_eq!(dps.from, ["gpp_weapon_damage", "gpp_weapon_firerate"]);
        assert!(s.iter().all(|x| x.stat != "range"));
        // One slot each: nothing combined.
        assert!(s.iter().all(|x| !x.estimated));
        // A record without those fields: no stat rows.
        assert!(stat_ranges(&e, &json!({"name": "x"})).is_empty());
    }

    /// Synthetic component: two slots on one factor, two additive slots, one single slot.
    #[test]
    fn component_stats_by_path_with_steps_and_the_estimated_flag() {
        let step = |bands: &[(f64, f64, f64)]| {
            json!({"property": "gpp_itemresource_powergeneration", "kind": "additive",
            "ranges": bands.iter().map(|(s, e, v)| json!({"startQuality": s, "endQuality": e, "atStart": v, "atEnd": v})).collect::<Vec<_>>()})
        };
        let two = [(0.0, 500.0, 0.9, 1.0), (501.0, 1000.0, 1.0, 1.1)];
        let bp: CraftBlueprint = serde_json::from_value(json!({"name": "Zz", "recordName": "R", "tiers": [{"costs": [
            {"kind": "choice", "label": "A", "modifiers": [linear("gpp_shield_maxhealth", &two), step(&[(0.0, 499.0, -2.0), (500.0, 1000.0, 2.0)])], "options": []},
            {"kind": "choice", "label": "B", "modifiers": [linear("gpp_shield_maxhealth", &two), step(&[(0.0, 899.0, -1.0), (900.0, 1000.0, 1.0)])], "options": []},
            {"kind": "choice", "label": "C", "modifiers": [linear("gpp_quantum_fuelrequirement", &[(0.0, 1000.0, 1.2, 0.8)])], "options": []}
        ]}]})).unwrap();
        let e = effects(&bp, &[]);
        let s = stat_ranges(
            &e,
            &json!({"health": 500, "stats": {"MaxShieldHealth": 1000.0, "powerOutput": 20, "quantumFuelRequirement": 0.036064}}),
        );
        let by = |k: &str| s.iter().find(|x| x.stat == k).unwrap();
        let sh = by("shieldHealth");
        assert_eq!(
            (sh.q0, sh.q1000, sh.estimated),
            (Some(810.0), Some(1210.0), true)
        );
        let pw = by("powerOutput");
        assert_eq!(
            (pw.q0, pw.q1000, pw.min, pw.max),
            (Some(17.0), Some(23.0), 17.0, 23.0)
        );
        assert!(pw.estimated);
        let fuel = by("quantumFuelRequirement");
        assert_eq!(
            (fuel.q0, fuel.q1000, fuel.estimated),
            (Some(0.04328), Some(0.02885), false)
        );
        // No property for it: the field is left alone.
        assert!(s.iter().all(|x| x.stat != "health"));
    }

    #[test]
    fn items_with_and_without_a_blueprint() {
        let d = data();
        assert_eq!(blueprints_for(&d, "ZZ_RIFLE_01").len(), 1);
        assert!(blueprints_for(&d, "zz_missing").is_empty());
        // A blueprint without modifiers has no effects.
        assert!(effects(blueprints_for(&d, "zz_box")[0], &[]).is_empty());
    }
}
