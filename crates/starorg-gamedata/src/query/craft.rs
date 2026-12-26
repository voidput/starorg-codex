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
//! - Also inferred: a quality outside every range (the 500 / 501 gap of two-range modifiers,
//!   ranges that start at 500) takes the value at the nearest recorded range end.
//! - Left out: modifiers with no range (`rangesNull`), which are listed, not applied, and
//!   a factor far outside what any other blueprint records ([`suspect`]), which is shown as
//!   recorded and applied to no stat.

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
    /// Record GUID.
    pub id: Option<String>,
    /// `VehicleComponentS3`, `FPSWeapons`...
    pub category: Option<String>,
    /// The item class it makes.
    pub produces: Option<String>,
    pub tiers: Vec<CraftTier>,
    /// The contracts that can award it, through a blueprint pool.
    pub rewarded_by: Vec<CraftReward>,
}

/// A contract that can award a blueprint: numbers as recorded, no product of them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CraftReward {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pool: Option<String>,
    /// That the contract awards from the pool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    /// This blueprint's weight in the pool, and the pool's total.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pool_weight: Option<f64>,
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
    /// `choice`: how many of `options` the recipe takes (all of them when absent).
    pub count: Option<f64>,
    pub resource: Option<String>,
    /// `resource`: the amount, in SCU.
    pub scu: Option<f64>,
    pub item: Option<String>,
    /// `item`: how many.
    pub quantity: Option<f64>,
    /// `resource`: a factor on the amount a few records carry; what it does is not stated.
    pub quantity_multiplier: Option<f64>,
    /// The lowest material quality the recipe takes on this leaf.
    pub min_quality: Option<f64>,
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
pub const RULES: [&str; 5] = [
    "atMaterialLow / atMaterialHigh: every slot at the lowest / highest quality its material is recorded to come in (game-commodities quality range with place overrides, not below the recipe's minimum quality; a refined material without one takes its raw ore's; `materials` lists them). Absent when a slot's material has no recorded quality. Inferred: that a slot's quality is its material's and that refining keeps the ore's quality",
    "ranges: the blueprint's recorded per-slot modifier ranges over material quality 0 to 1000 (game-blueprints)",
    "inferred: inside a range the value is linear between its two recorded ends (the range type is named Linear; the curve is not stated)",
    "inferred: slots that name the same property multiply (factors) or add (additive steps); the records do not state how slots combine",
    "q0 / q1000: every slot at that quality; min / max: any mix of slot qualities. Inferred: a quality outside every recorded range takes the nearest range end. A modifier with no range is listed under noRange and not applied; a factor marked suspect is shown as recorded and applied to no stat",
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

/// The modifier's value at quality `q` when a recorded range holds `q`, else `None`: nothing
/// is extended past a range, unlike [`value_at`]. Inside a sloped range the value is linear
/// between its ends (inferred, see [`RULES`]).
pub fn recorded_at(m: &QualityModifier, q: f64) -> Option<f64> {
    m.ranges
        .iter()
        .find_map(|r| range_at(r, q))
        .map(|v| round(v, 4))
}

/// The modifier's value at quality `q`: from the first recorded range that holds `q`, else
/// (inferred) the value at the range end nearest to `q`. `None` without a range.
pub fn value_at(m: &QualityModifier, q: f64) -> Option<f64> {
    if let Some(v) = m.ranges.iter().find_map(|r| range_at(r, q)) {
        return Some(v);
    }
    m.ranges
        .iter()
        .flat_map(|r| [(r.start_quality, r.at_start), (r.end_quality, r.at_end)])
        .filter_map(|(at, v)| Some((at?, v?)))
        .min_by(|a, b| (a.0 - q).abs().total_cmp(&(b.0 - q).abs()))
        .map(|(_, v)| v)
}

/// A recorded factor no stat is computed from: below 0.25 or above 4, where every other
/// factor in the data lies between 0.5 and 2 (three armour blueprints record 9 at quality
/// 0 for damage mitigation).
pub fn suspect(lo: f64, hi: f64) -> bool {
    lo < 0.25 || hi > 4.0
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

/// A choice node's label (or slot), its trailing `:` dropped.
fn label(n: &CostNode) -> Option<String> {
    n.label
        .as_deref()
        .or(n.slot.as_deref())
        .map(|s| s.trim_end_matches(':').trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Every modifier of the first tier with the slot it sits on: a choice node's label (or
/// slot, its trailing `:` dropped), a leaf's resource or item under its slot.
pub fn slot_modifiers(bp: &CraftBlueprint) -> Vec<(String, &QualityModifier)> {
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

/// A slot that carries modifiers and what fills it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotMaterial {
    /// The slot, named as in [`slot_modifiers`].
    pub slot: String,
    /// The resources or items the slot takes (one, unless the recipe offers a choice).
    pub materials: Vec<String>,
    /// Lowest and highest quality the materials are recorded to come in, the low end not
    /// below the recipe's minimum quality. `None` when one has no recorded quality.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<[f64; 2]>,
}

/// The material of every slot that carries modifiers, with the quality range `quality_of`
/// gives for each material name (`None`: no quality recorded for it).
pub fn slot_materials(
    bp: &CraftBlueprint,
    quality_of: &dyn Fn(&str) -> Option<(f64, f64)>,
) -> Vec<SlotMaterial> {
    fn leaves<'a>(n: &'a CostNode, out: &mut Vec<&'a CostNode>) {
        if n.kind == "choice" {
            n.options.iter().for_each(|o| leaves(o, out));
        } else {
            out.push(n);
        }
    }
    fn nodes<'a>(list: &'a [CostNode], out: &mut Vec<&'a CostNode>) {
        for n in list {
            if !n.modifiers.is_empty() {
                out.push(n);
            }
            nodes(&n.options, out);
        }
    }
    let mut carriers = Vec::new();
    if let Some(t) = bp.tiers.first() {
        nodes(&t.costs, &mut carriers);
    }
    // Same order as slot_modifiers: one entry per carrying node, its slot from there.
    let mut names = slot_modifiers(bp).into_iter().map(|(s, _)| s);
    let mut out: Vec<SlotMaterial> = Vec::new();
    for n in carriers {
        let Some(slot) = names.nth(n.modifiers.len() - 1) else {
            break;
        };
        let mut ls = Vec::new();
        leaves(n, &mut ls);
        let mut materials = Vec::new();
        let mut range: Option<(f64, f64)> = None;
        let mut known = !ls.is_empty();
        for l in ls {
            let Some(name) = l.resource.as_deref().or(l.item.as_deref()) else {
                continue;
            };
            if !materials.iter().any(|m| m == name) {
                materials.push(name.to_string());
            }
            match quality_of(name) {
                Some((lo, hi)) => {
                    let lo = lo.max(l.min_quality.unwrap_or(0.0)).min(hi);
                    range = Some(range.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
                }
                None => known = false,
            }
        }
        out.push(SlotMaterial {
            slot,
            materials,
            quality: range.filter(|_| known).map(|(a, b)| [a, b]),
        });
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
    /// Every slot at the lowest / highest quality its material comes in ([`slot_materials`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_material_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_material_high: Option<f64>,
    /// Slots whose modifier for this property has no recorded range: not applied.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub no_range: Vec<String>,
    /// A recorded factor far outside every other ([`suspect`]): shown as recorded, applied
    /// to no stat.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub suspect: bool,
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
    effects_with(bp, properties, &[])
}

/// [`effects`], with `atMaterialLow` / `atMaterialHigh` from the slots' material quality
/// (`materials` from [`slot_materials`]).
pub fn effects_with(
    bp: &CraftBlueprint,
    properties: &[CraftProperty],
    materials: &[SlotMaterial],
) -> Vec<PropertyEffect> {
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
            let at_material = |end: usize| -> Option<f64> {
                let mut v = start;
                for (slot, m) in &ranged {
                    let q = materials.iter().find(|x| &x.slot == slot)?.quality?[end];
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
            let odd = !additive
                && ranged
                    .iter()
                    .filter_map(|(_, m)| extremes(m))
                    .any(|(lo, hi)| suspect(lo, hi));
            PropertyEffect {
                suspect: odd,
                at_material_low: if has { at_material(0) } else { None },
                at_material_high: if has { at_material(1) } else { None },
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
    /// The stat (`alpha`, `shieldHealth`, `damageTaken`).
    pub stat: String,
    /// A weapon's fire mode, on its per-mode rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// `damageTaken`: the damage types that share this value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
    /// The recorded value: the stock item.
    pub base: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q0: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q1000: Option<f64>,
    pub min: f64,
    pub max: f64,
    /// Every slot at the lowest / highest quality its material comes in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_material_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_material_high: Option<f64>,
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

/// How a combined factor `f` and added steps `a` change a base value. All inferred.
#[derive(Debug, Clone, Copy)]
enum Apply {
    /// `base * f + a`.
    Scale,
    /// Armour damage mitigation on a resistance multiplier (the share of damage let
    /// through): the blocked share is scaled, `1 - (1 - base) * f`, not below 0.
    Blocked,
    /// A temperature bound: its distance from the middle of the stock range is scaled,
    /// `mid + (base - mid) * f`, so a better factor widens the range on both sides.
    FromMid(f64),
}

impl Apply {
    fn at(self, base: f64, f: f64, a: f64) -> f64 {
        match self {
            Apply::Scale => base * f + a,
            Apply::Blocked => (1.0 - (1.0 - base) * f).max(0.0),
            Apply::FromMid(mid) => mid + (base - mid) * f,
        }
    }
}

/// One stat to compute: where it is, its stock value, the properties and the formula.
struct Target {
    stat: &'static str,
    mode: Option<String>,
    of: Vec<String>,
    base: f64,
    props: &'static [&'static str],
    apply: Apply,
}

const DAMAGE: &[&str] = &["gpp_weapon_damage"];
const RATE: &[&str] = &["gpp_weapon_firerate"];
const DAMAGE_RATE: &[&str] = &["gpp_weapon_damage", "gpp_weapon_firerate"];

/// The stats of `record` a property may change: [`STAT_PROPERTIES`], a weapon's fire modes
/// (when it has several, or one that differs from the record's own numbers) and an armour
/// piece's resistances, temperature range and radiation dissipation.
fn targets(record: &Value) -> Vec<Target> {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    let mut out = Vec::new();
    for (stat, path, props) in STAT_PROPERTIES {
        let field = path.split('.').try_fold(record, |v, k| v.get(k));
        if let Some(base) = field.and_then(Value::as_f64) {
            out.push(Target {
                stat,
                mode: None,
                of: Vec::new(),
                base,
                props,
                apply: Apply::Scale,
            });
        }
    }
    let modes = record
        .get("modes")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    for (i, m) in modes.iter().enumerate() {
        let name = m
            .get("name")
            .and_then(Value::as_str)
            .map_or_else(|| format!("mode {}", i + 1), str::to_string);
        for (stat, props) in [("alpha", DAMAGE), ("fireRate", RATE), ("dps", DAMAGE_RATE)] {
            let Some(base) = num(m, stat) else { continue };
            if modes.len() == 1 && num(record, stat) == Some(base) {
                continue;
            }
            out.push(Target {
                stat,
                mode: Some(name.clone()),
                of: Vec::new(),
                base,
                props,
                apply: Apply::Scale,
            });
        }
    }
    // Armour: damage types that let the same share through make one row.
    let mut shares: Vec<(f64, Vec<String>)> = Vec::new();
    for (ty, r) in record
        .get("resistances")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(base) = num(r, "multiplier") else {
            continue;
        };
        match shares.iter_mut().find(|(b, _)| *b == base) {
            Some((_, of)) => of.push(ty.clone()),
            None => shares.push((base, vec![ty.clone()])),
        }
    }
    for (base, of) in shares {
        out.push(Target {
            stat: "damageTaken",
            mode: None,
            of,
            base,
            props: &["gpp_armor_damagemitigation"],
            apply: Apply::Blocked,
        });
    }
    if let (Some(lo), Some(hi)) = (num(record, "temperatureMin"), num(record, "temperatureMax")) {
        let mid = (lo + hi) / 2.0;
        for (stat, base, props) in [
            ("temperatureMin", lo, &["gpp_armor_temperaturemin"][..]),
            ("temperatureMax", hi, &["gpp_armor_temperaturemax"][..]),
        ] {
            out.push(Target {
                stat,
                mode: None,
                of: Vec::new(),
                base,
                props,
                apply: Apply::FromMid(mid),
            });
        }
    }
    if let Some(base) = num(record, "radiationDissipationRate") {
        out.push(Target {
            stat: "radiationDissipationRate",
            mode: None,
            of: Vec::new(),
            base,
            props: &["gpp_armor_radiationdissipation"],
            apply: Apply::Scale,
        });
    }
    out
}

/// The stats of a `record` the effects change (see [`targets`]): factors of a stat's
/// properties multiply, additive steps add, then the stat's formula applies. A stat with a
/// [`suspect`] factor is left out. Inferred (see [`RULES`]).
pub fn stat_ranges(effects: &[PropertyEffect], record: &Value) -> Vec<StatRange> {
    let mut out = Vec::new();
    for t in targets(record) {
        let used: Vec<&PropertyEffect> = effects
            .iter()
            .filter(|e| t.props.contains(&e.property.as_str()) && e.min.is_some())
            .collect();
        if used.is_empty() || used.iter().any(|e| e.suspect) {
            continue;
        }
        let additive = |e: &PropertyEffect| e.kind == "additive";
        let at = |f: fn(&PropertyEffect) -> Option<f64>| -> Option<f64> {
            let (mut mul, mut add) = (1.0, 0.0);
            for e in &used {
                if additive(e) {
                    add += f(e)?;
                } else {
                    mul *= f(e)?;
                }
            }
            Some(round_stat(t.apply.at(t.base, mul, add)))
        };
        let pairs = |add: bool| -> Vec<(f64, f64)> {
            used.iter()
                .filter(|e| additive(e) == add)
                .filter_map(|e| Some((e.min?, e.max?)))
                .collect()
        };
        let (f_lo, f_hi) = fold_extremes(&pairs(false), 1.0, |a, b| a * b);
        let (a_lo, a_hi) = fold_extremes(&pairs(true), 0.0, |a, b| a + b);
        // Every formula is monotone in the factor and in the steps: the corners bound it.
        let corners = [
            t.apply.at(t.base, f_lo, a_lo),
            t.apply.at(t.base, f_lo, a_hi),
            t.apply.at(t.base, f_hi, a_lo),
            t.apply.at(t.base, f_hi, a_hi),
        ];
        out.push(StatRange {
            stat: t.stat.to_string(),
            mode: t.mode,
            of: t.of,
            base: t.base,
            q0: at(|e| e.q0),
            q1000: at(|e| e.q1000),
            at_material_low: at(|e| e.at_material_low),
            at_material_high: at(|e| e.at_material_high),
            min: round_stat(corners.iter().copied().fold(f64::INFINITY, f64::min)),
            max: round_stat(corners.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
            from: used.iter().map(|e| e.property.clone()).collect(),
            estimated: used.iter().any(|e| e.slots.len() > 1),
        });
    }
    out
}

/// One slot of a recipe: `pick` of its `options`, and what its material's quality changes.
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeSlot<'a> {
    pub slot: Option<String>,
    pub pick: usize,
    /// Resource and item leaves.
    pub options: Vec<&'a CostNode>,
    /// The slot's own modifiers; with `parts`, theirs are not among them.
    pub modifiers: Vec<&'a QualityModifier>,
    /// A slot that takes some of several slots (two of `PANELING`, `LINER`, `COVERING`): those,
    /// so that each material keeps its own name and effects. Empty otherwise.
    pub parts: Vec<RecipeSlot<'a>>,
}

/// The first tier's slots. A choice of all its options that only groups other choices
/// (`ASPECTS` holding `SHELL`, `FIELD ARRAY`...) is spread into them; any other choice is one
/// slot.
pub fn recipe_slots(bp: &CraftBlueprint) -> Vec<RecipeSlot<'_>> {
    fn leaves<'a>(
        n: &'a CostNode,
        out: &mut Vec<&'a CostNode>,
        mods: &mut Vec<&'a QualityModifier>,
    ) {
        mods.extend(&n.modifiers);
        if n.kind == "choice" {
            n.options.iter().for_each(|o| leaves(o, out, mods));
        } else {
            out.push(n);
        }
    }
    fn walk<'a>(n: &'a CostNode, parent: Option<&str>, out: &mut Vec<RecipeSlot<'a>>) {
        let own = label(n).or(parent.map(str::to_string));
        let choice = n.kind == "choice";
        let pick = n.count.map_or(n.options.len(), |c| c.max(0.0) as usize);
        if choice
            && pick >= n.options.len()
            && n.modifiers.is_empty()
            && n.options.iter().any(|o| o.kind == "choice")
        {
            n.options.iter().for_each(|o| walk(o, own.as_deref(), out));
            return;
        }
        let (mut options, mut modifiers) = (Vec::new(), Vec::new());
        leaves(n, &mut options, &mut modifiers);
        let mut parts = Vec::new();
        if choice && pick < n.options.len() && n.options.iter().any(|o| o.kind == "choice") {
            n.options.iter().for_each(|o| walk(o, None, &mut parts));
            modifiers = n.modifiers.iter().collect();
        }
        out.push(RecipeSlot {
            slot: own,
            pick: if choice { pick.min(options.len()) } else { 1 },
            options,
            modifiers,
            parts,
        });
    }
    let mut out = Vec::new();
    for n in bp.tiers.first().into_iter().flat_map(|t| &t.costs) {
        walk(n, None, &mut out);
    }
    out
}

/// An amount of a material: a resource in SCU, or a number of one item.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialAmount {
    /// The resource's name or the item's class.
    pub key: String,
    /// `SCU` or `x`.
    pub unit: &'static str,
    pub amount: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_quality: Option<f64>,
    /// As recorded, not applied to `amount`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity_multiplier: Option<f64>,
}

impl MaterialAmount {
    /// `None` for a node that is no leaf.
    pub fn of(n: &CostNode) -> Option<Self> {
        let (key, unit, amount) = match (&n.resource, &n.item) {
            (Some(r), _) => (r, "SCU", n.scu.unwrap_or(0.0)),
            (None, Some(i)) => (i, "x", n.quantity.unwrap_or(1.0)),
            (None, None) => return None,
        };
        Some(Self {
            key: key.clone(),
            unit,
            amount,
            min_quality: n.min_quality,
            quantity_multiplier: n.quantity_multiplier,
        })
    }
}

/// A slot that offers more than it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialChoice {
    pub slot: String,
    pub pick: usize,
    pub options: Vec<MaterialAmount>,
}

/// What one craft (the first tier) takes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Materials {
    /// Taken whatever is chosen, summed per material; the highest minimum quality of the
    /// slots that share one.
    pub fixed: Vec<MaterialAmount>,
    /// The slots with a choice; not in `fixed`.
    pub choices: Vec<MaterialChoice>,
}

/// The first tier's materials, amounts as recorded.
pub fn materials(bp: &CraftBlueprint) -> Materials {
    let mut out = Materials::default();
    for s in recipe_slots(bp) {
        let options: Vec<MaterialAmount> = s
            .options
            .iter()
            .filter_map(|o| MaterialAmount::of(o))
            .collect();
        if s.pick < options.len() {
            out.choices.push(MaterialChoice {
                slot: s.slot.unwrap_or_else(|| "(slot)".into()),
                pick: s.pick,
                options,
            });
            continue;
        }
        for m in options {
            match out
                .fixed
                .iter_mut()
                .find(|x| x.unit == m.unit && x.key.eq_ignore_ascii_case(&m.key))
            {
                Some(x) => {
                    x.amount = round(x.amount + m.amount, 6);
                    x.min_quality = match (x.min_quality, m.min_quality) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    };
                    x.quantity_multiplier = x.quantity_multiplier.or(m.quantity_multiplier);
                }
                None => out.fixed.push(m),
            }
        }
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

    /// Three slots in a group: two of one resource, one with a choice of two.
    #[test]
    fn a_recipe_gives_its_slots_and_materials() {
        let bp: CraftBlueprint = serde_json::from_value(json!({
            "name": "Zz", "tiers": [{"craftTimeSeconds": 60, "costs": [
                {"kind": "choice", "count": 3, "label": "ASPECTS", "options": [
                    {"kind": "choice", "count": 1, "label": "Shell:", "modifiers": [{"property": "p", "kind": "factor",
                        "ranges": [{"startQuality": 0, "endQuality": 500, "atStart": 0.8, "atEnd": 1.0},
                                   {"startQuality": 501, "endQuality": 900, "atStart": 1.0, "atEnd": 1.2}]}],
                     "options": [{"kind": "resource", "resource": "Zzium", "scu": 0.1, "minQuality": 1}]},
                    {"kind": "choice", "count": 1, "label": "Core", "options": [{"kind": "resource", "resource": "Zzium", "scu": 0.2, "minQuality": 300}]},
                    {"kind": "choice", "count": 1, "label": "Lattice", "options": [
                        {"kind": "resource", "resource": "Zzite", "scu": 4},
                        {"kind": "item", "item": "zz_fang", "quantity": 2}]}
                ]}]}]
        }))
        .unwrap();
        let slots = recipe_slots(&bp);
        let names: Vec<_> = slots.iter().map(|s| s.slot.as_deref().unwrap()).collect();
        assert_eq!(names, ["Shell", "Core", "Lattice"]);
        assert_eq!((slots[2].pick, slots[2].options.len()), (1, 2));
        let m = materials(&bp);
        assert_eq!(m.fixed.len(), 1);
        assert_eq!(
            (m.fixed[0].amount, m.fixed[0].unit, m.fixed[0].min_quality),
            (0.3, "SCU", Some(300.0))
        );
        assert_eq!(m.choices[0].slot, "Lattice");
        assert_eq!(
            (m.choices[0].options[1].amount, m.choices[0].options[1].unit),
            (2.0, "x")
        );
        // Only what a recorded range holds: not between two ranges, not past the last.
        let q = slots[0].modifiers[0];
        for (at, want) in [
            (0.0, Some(0.8)),
            (250.0, Some(0.9)),
            (500.0, Some(1.0)),
            (500.5, None),
            (900.0, Some(1.2)),
            (901.0, None),
        ] {
            assert_eq!(recorded_at(q, at), want, "{at}");
        }
    }

    /// Two of three slots: a choice, each part with its own material and effect.
    #[test]
    fn some_of_several_slots_keep_their_own_effects() {
        let part = |label: &str, res: &str, prop: &str| {
            json!({"kind": "choice", "count": 1, "label": label, "modifiers": [linear(prop, &[(0.0, 1000.0, 0.8, 1.2)])],
                "options": [{"kind": "resource", "resource": res, "scu": 0.04, "quantityMultiplier": 1.15}]})
        };
        let bp: CraftBlueprint = serde_json::from_value(json!({"name": "Zz", "tiers": [{"costs": [
            {"kind": "choice", "count": 2, "label": "ASPECTS", "options":
                [part("Plate", "Zzium", "p1"), part("Liner", "Zzite", "p2"), part("Cover", "Zzon", "p3")]}]}]}))
        .unwrap();
        let slots = recipe_slots(&bp);
        assert_eq!((slots.len(), slots[0].pick), (1, 2));
        assert!(slots[0].modifiers.is_empty());
        let liner = &slots[0].parts[1];
        assert_eq!(liner.slot.as_deref(), Some("Liner"));
        assert_eq!(liner.options[0].resource.as_deref(), Some("Zzite"));
        assert_eq!(liner.modifiers[0].property, "p2");
        let m = materials(&bp);
        assert!(m.fixed.is_empty());
        assert_eq!((m.choices[0].pick, m.choices[0].options.len()), (2, 3));
        // The multiplier is told, not applied.
        let x = &m.choices[0].options[0];
        assert_eq!((x.amount, x.quantity_multiplier), (0.04, Some(1.15)));
    }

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
        assert_eq!(value_at(&m, 500.5), Some(1.0), "the gap: the nearest end");
        let late: QualityModifier =
            serde_json::from_value(linear("x", &[(500.0, 1000.0, 1.0, 1.3)])).unwrap();
        assert_eq!(value_at(&late, 0.0), Some(1.0), "before the first range");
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

    /// Synthetic armour and a two-mode gun.
    #[test]
    fn armour_formulas_modes_and_a_suspect_factor() {
        let bp = |mods: Value| -> CraftBlueprint {
            serde_json::from_value(
                json!({"name": "Zz", "recordName": "R", "tiers": [{"costs": [
                {"kind": "choice", "label": "A", "modifiers": mods, "options": []}]}]}),
            )
            .unwrap()
        };
        let armour = json!({"temperatureMin": -50.0, "temperatureMax": 100.0, "radiationDissipationRate": 10.0,
            "resistances": {"physical": {"multiplier": 0.6}, "energy": {"multiplier": 0.6}, "stun": {"multiplier": 0.4}}});
        let e = effects(
            &bp(json!([
                linear("gpp_armor_damagemitigation", &[(0.0, 1000.0, 0.5, 1.5)]),
                linear("gpp_armor_temperaturemin", &[(0.0, 1000.0, 0.8, 1.2)]),
                linear("gpp_armor_temperaturemax", &[(0.0, 1000.0, 0.8, 1.2)]),
                linear("gpp_armor_radiationdissipation", &[(0.0, 1000.0, 1.0, 2.0)])
            ])),
            &[],
        );
        let s = stat_ranges(&e, &armour);
        let taken: Vec<&StatRange> = s.iter().filter(|x| x.stat == "damageTaken").collect();
        assert_eq!(taken.len(), 2, "one row per share let through");
        let six = taken.iter().find(|x| x.base == 0.6).unwrap();
        assert_eq!(six.of, ["physical", "energy"]);
        // Blocked share 0.4 scaled by 0.5 and 1.5.
        assert_eq!(
            (six.q0, six.q1000, six.min, six.max),
            (Some(0.8), Some(0.4), 0.4, 0.8)
        );
        let by = |k: &str| s.iter().find(|x| x.stat == k).unwrap();
        // Middle 25, half-width 75, scaled by 0.8 and 1.2.
        assert_eq!(
            (by("temperatureMin").q0, by("temperatureMin").q1000),
            (Some(-35.0), Some(-65.0))
        );
        assert_eq!(
            (by("temperatureMax").q0, by("temperatureMax").q1000),
            (Some(85.0), Some(115.0))
        );
        assert_eq!(by("radiationDissipationRate").q1000, Some(20.0));
        // A recorded 9: shown on the property, applied to no stat.
        let e = effects(
            &bp(json!([linear(
                "gpp_armor_damagemitigation",
                &[(0.0, 1000.0, 9.0, 1.1)]
            )])),
            &[],
        );
        assert!(e[0].suspect && e[0].q0 == Some(9.0));
        assert!(stat_ranges(&e, &armour).is_empty());
        // Modes: rows per mode when there are several; one equal to the record adds none.
        let e = effects(
            &bp(json!([linear(
                "gpp_weapon_damage",
                &[(0.0, 1000.0, 0.9, 1.1)]
            )])),
            &[],
        );
        let gun = json!({"alpha": 10.0, "modes": [{"name": "Single", "alpha": 10.0, "dps": 50.0}, {"name": "Charged", "alpha": 40.0, "dps": 20.0}]});
        let s = stat_ranges(&e, &gun);
        let charged = s
            .iter()
            .find(|x| x.mode.as_deref() == Some("Charged") && x.stat == "alpha")
            .unwrap();
        assert_eq!((charged.q0, charged.q1000), (Some(36.0), Some(44.0)));
        assert_eq!(s.iter().filter(|x| x.mode.is_some()).count(), 4);
        let one = json!({"alpha": 10.0, "modes": [{"name": "Single", "alpha": 10.0}]});
        assert!(stat_ranges(&e, &one).iter().all(|x| x.mode.is_none()));
    }

    #[test]
    fn material_quality_sets_the_reachable_values() {
        let d = data();
        let bp = &d.blueprints[0];
        // Zzium comes in 500 to 1000; the leaf item has no recorded quality.
        let q = |n: &str| (n == "Zzium").then_some((500.0, 1000.0));
        let mats = slot_materials(bp, &q);
        let by = |s: &str| mats.iter().find(|m| m.slot == s).unwrap();
        assert_eq!(by("Frame").quality, Some([500.0, 1000.0]));
        assert_eq!(by("Frame").materials, ["Zzium"]);
        assert_eq!(by("Barrel").quality, None, "an item without quality");
        assert_eq!(by("Barrel / zz_part").materials, ["zz_part"]);
        let e = effects_with(bp, &d.properties, &mats);
        let kick = effect(&e, "gpp_zz_kick");
        // Both slots at 500: 1.0 x 1.0; at 1000: 0.8 x 0.9.
        assert_eq!(
            (kick.at_material_low, kick.at_material_high),
            (Some(1.0), Some(0.72))
        );
        assert_eq!(effect(&e, "gpp_weapon_damage").at_material_high, None);
        // A recipe's minimum quality lifts the low end; without materials nothing is given.
        let bp: CraftBlueprint = serde_json::from_value(json!({"name": "Zz", "recordName": "R", "tiers": [{"costs": [
            {"kind": "choice", "label": "A", "modifiers": [linear("gpp_weapon_damage", &[(0.0, 1000.0, 0.9, 1.1)])],
             "options": [{"kind": "resource", "resource": "Zzium", "minQuality": 750}]}]}]})).unwrap();
        let mats = slot_materials(&bp, &q);
        assert_eq!(mats[0].quality, Some([750.0, 1000.0]));
        let e = effects_with(&bp, &[], &mats);
        assert_eq!(
            (e[0].at_material_low, e[0].at_material_high),
            (Some(1.05), Some(1.1))
        );
        let s = stat_ranges(&e, &json!({"alpha": 100.0}));
        assert_eq!(
            (s[0].at_material_low, s[0].at_material_high),
            (Some(105.0), Some(110.0))
        );
        assert_eq!(effects(&bp, &[])[0].at_material_low, None);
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
