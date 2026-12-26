//! `blueprint` and `wikelo`: what a craft and a Wikelo trade take and give, and where the
//! parts come from. A child module of `tools`, so it shares the dispatch's context and
//! helpers.
//!
//! The answers hold what the records state. What this server works out (a value inside a
//! recorded range, whether a stock covers a trade) is named as such, and `notStated` lists
//! what no record says, each line only where it applies.

use super::{
    Args, Corpus, Ctx, ToolError, ToolResult, add_harvested, all_words, camel, compact,
    faction_label, inexact, more, others, owned, owned_summary, page, run_together, standing_ranks,
    standing_row, tokens, tool_err, with_header, words,
};
use crate::wikelo::{Amount, RewardFact, TradeFacts, WikeloScreen};
use serde_json::{Value, json};
use starorg_gamedata::query::craft::{
    self, CraftBlueprint, CraftData, CraftReward, MaterialAmount, QualityModifier, RecipeSlot,
};
use starorg_gamedata::query::fuzzy::{self, Entry, EntryKind};
use starorg_gamedata::query::obtain::{BlueprintLike, ObtainOptions, obtain};
use starorg_gamedata::query::types::{ContractAward, ItemTags};
use starorg_gamedata::query::where_::where_summary;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Mission rows of a blueprint an answer lists before the rest are only counted.
const MAX_MISSIONS: usize = 10;
/// Ways to get a part an answer lists; `how_to_obtain` has all.
const MAX_WAYS: usize = 3;
/// Names `alsoMatches` and `closest` hold.
const MAX_NAMES: usize = 6;

/// What an item or material without a row in the source data answers: not "cannot be had".
const NO_SOURCE: &str = "none in the game data read";

/// `VehicleComponentS3` -> `Vehicle Component S3`.
fn category_label(id: &str) -> String {
    faction_label(id)
}

/// The record's short name: `CraftingBlueprintRecord.BP_X` -> `BP_X`.
fn tail(record: &str) -> &str {
    record.rsplit('.').next().unwrap_or(record)
}

fn shown(b: &CraftBlueprint) -> &str {
    b.display_name.as_deref().unwrap_or(&b.name)
}

/// Every word of `q` is a word of the name or of the class, or `q` is the name written
/// together or apart.
fn names_it(q: &str, name: &str, class: &str) -> bool {
    let w = tokens(q);
    let mut have = tokens(name);
    have.extend(tokens(class));
    (!w.is_empty() && w.iter().all(|x| have.contains(x))) || run_together(name, q)
}

fn is_named(q: &str, name: &str, class: &str) -> bool {
    let q = q.trim();
    name.trim().eq_ignore_ascii_case(q) || class.eq_ignore_ascii_case(q)
}

// ---------------------------------------------------------------- names and sources

/// Names of the materials a recipe takes, and the ore a refined one comes from. Each part is
/// left out when its dataset cannot be read: the keys then stand in.
struct Materials {
    items: HashMap<String, String>,
    resources: HashMap<String, String>,
    /// Refined resource -> the raw form's name (`game-refining`).
    raw: HashMap<String, String>,
}

impl Materials {
    fn read(ctx: &Ctx<'_>) -> Self {
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let raw = ctx
            .json("game-refining")
            .ok()
            .and_then(|d| {
                Some(
                    d.get("refinables")?
                        .as_array()?
                        .iter()
                        .filter_map(|r| {
                            let raw = text(r, "rawDisplayName").or_else(|| text(r, "raw"))?;
                            Some((text(r, "refined")?.to_lowercase(), raw))
                        })
                        .collect(),
                )
            })
            .unwrap_or_default();
        Self {
            items: ctx.items().map_or_else(
                |_| HashMap::new(),
                |i| {
                    i.list
                        .iter()
                        .map(|x| (x.class_name.to_lowercase(), x.name.clone()))
                        .collect()
                },
            ),
            resources: ctx.commodities().map_or_else(
                |_| HashMap::new(),
                |c| {
                    c.resources
                        .iter()
                        .filter_map(|r| Some((r.name.to_lowercase(), r.display_name.clone()?)))
                        .collect()
                },
            ),
            raw,
        }
    }

    fn name(&self, key: &str, unit: &str) -> String {
        let of = if unit == "SCU" {
            &self.resources
        } else {
            &self.items
        };
        of.get(&key.to_lowercase())
            .cloned()
            .unwrap_or_else(|| key.replace('_', " "))
    }

    fn row(&self, m: &MaterialAmount) -> Value {
        let mut v = json!({"material": self.name(&m.key, m.unit), "key": m.key, "amount": m.amount, "unit": m.unit});
        if let Some(q) = m.min_quality {
            v["minQuality"] = json!(q);
        }
        if let Some(x) = m.quantity_multiplier {
            v["quantityMultiplier"] = json!(x);
        }
        v
    }

    fn sources(&self, ctx: &Ctx<'_>, corpus: Option<&Corpus>, key: &str, unit: &str) -> Value {
        if unit != "SCU" {
            return item_sources(ctx, corpus, key);
        }
        match self.raw.get(&key.to_lowercase()) {
            Some(raw) => {
                json!({"refinedFrom": raw, "seeAlso": "where_mined for the ore, refine for the methods"})
            }
            None => json!(NO_SOURCE),
        }
    }
}

/// Where an item comes from, in short: the first rows `how_to_obtain` gives, and the bodies
/// a harvestable grows on.
fn item_sources(ctx: &Ctx<'_>, corpus: Option<&Corpus>, class: &str) -> Value {
    let find = |l: &[ItemTags]| {
        l.iter()
            .find(|i| i.class_name.eq_ignore_ascii_case(class))
            .cloned()
    };
    let (Some(corpus), Some(item)) = (
        corpus,
        ctx.items().ok().and_then(|i| find(&i.list)).or_else(|| {
            // Ship guns and components item-tags does not list.
            ctx.extra_items().ok().and_then(|i| find(&i.list))
        }),
    ) else {
        return json!(NO_SOURCE);
    };
    let report = obtain(
        &corpus.d,
        &item,
        corpus.index.as_ref(),
        &ObtainOptions::default(),
    );
    let rows = where_summary(&report, Some(corpus.shops_loaded)).rows;
    let mut v = json!({});
    if !rows.is_empty() {
        v["ways"] = json!(rows.iter().take(MAX_WAYS).collect::<Vec<_>>());
        if rows.len() > MAX_WAYS {
            v["more"] = json!(rows.len() - MAX_WAYS);
        }
    }
    add_harvested(ctx, &item, Some(&mut v));
    if let Some(all) = v.get("harvested").and_then(Value::as_array).cloned() {
        let mut bodies: Vec<&Value> = Vec::new();
        for b in all.iter().filter_map(|r| r.get("body")) {
            if !bodies.contains(&b) {
                bodies.push(b);
            }
        }
        v["harvested"] = json!(bodies.iter().take(MAX_NAMES).collect::<Vec<_>>());
    }
    if v.as_object().is_none_or(serde_json::Map::is_empty) {
        return json!(NO_SOURCE);
    }
    v
}

// ---------------------------------------------------------------- blueprint

/// The blueprint a name was resolved to.
struct Pick<'a> {
    bp: &'a CraftBlueprint,
    /// Others the words name as well.
    also: Vec<&'a CraftBlueprint>,
    inexact: Option<Value>,
}

/// An exact name, class, record or id, else every word, else (marked) the closest name.
/// `Err(name)`: an item of exactly that name exists, and no blueprint makes it.
fn pick<'a>(
    ctx: &Ctx<'_>,
    data: &'a CraftData,
    q: &str,
) -> ToolResult<Result<Pick<'a>, (String, Vec<&'a CraftBlueprint>)>> {
    let q = q.trim();
    let class = |b: &'a CraftBlueprint| b.produces.as_deref().unwrap_or("");
    let exact: Vec<&CraftBlueprint> = data
        .blueprints
        .iter()
        .filter(|b| {
            is_named(q, shown(b), class(b))
                || b.record_name.eq_ignore_ascii_case(q)
                || tail(&b.record_name).eq_ignore_ascii_case(q)
                || b.id.as_deref().is_some_and(|i| i.eq_ignore_ascii_case(q))
        })
        .collect();
    let mut like: Vec<&CraftBlueprint> = data
        .blueprints
        .iter()
        .filter(|b| names_it(q, shown(b), class(b)))
        .collect();
    // The plain item before its skins, whose names are longer.
    like.sort_by_key(|b| shown(b).chars().count());
    let rest = |used: &CraftBlueprint, list: &[&'a CraftBlueprint]| -> Vec<&'a CraftBlueprint> {
        list.iter()
            .copied()
            .filter(|b| b.record_name != used.record_name)
            .take(MAX_NAMES)
            .collect()
    };
    if let Some(bp) = exact.first() {
        return Ok(Ok(Pick {
            bp,
            also: rest(bp, &exact),
            inexact: None,
        }));
    }
    let item = |l: &[ItemTags]| {
        l.iter()
            .find(|i| is_named(q, &i.name, &i.class_name))
            .map(|i| i.name.clone())
    };
    let named = ctx
        .items()
        .ok()
        .and_then(|i| item(&i.list))
        .or_else(|| ctx.extra_items().ok().and_then(|i| item(&i.list)));
    if let Some(name) = named {
        like.truncate(MAX_NAMES);
        return Ok(Err((name, like)));
    }
    if let Some(bp) = like.first() {
        return Ok(Ok(Pick {
            bp,
            also: rest(bp, &like),
            inexact: None,
        }));
    }
    let entries: Vec<Entry> = data
        .blueprints
        .iter()
        .map(|b| Entry {
            kind: EntryKind::Item,
            key: tail(&b.record_name).to_string(),
            name: shown(b).to_string(),
            maker: None,
            ty: None,
            family: None,
        })
        .collect();
    let ranked = fuzzy::rank_entries(&entries, q);
    let best = ranked.first().and_then(|e| {
        data.blueprints
            .iter()
            .find(|b| tail(&b.record_name) == e.key)
    });
    match best {
        Some(bp) => Ok(Ok(Pick {
            bp,
            also: Vec::new(),
            inexact: Some(inexact(
                q,
                tail(&bp.record_name),
                shown(bp),
                others(&ranked, shown(bp)),
            )),
        })),
        None => tool_err(format!(
            "no blueprint matches {q:?}; without `item` this tool lists blueprints by material or category"
        )),
    }
}

fn brief(b: &CraftBlueprint) -> Value {
    json!({"name": shown(b), "record": tail(&b.record_name), "category": b.category.as_deref().map(category_label)})
}

/// A modifier as recorded, and its value at `quality` when one is asked.
fn modifier(m: &QualityModifier, data: &CraftData, quality: Option<f64>) -> Value {
    let name = data
        .properties
        .iter()
        .find(|p| p.property.eq_ignore_ascii_case(&m.property))
        .and_then(|p| p.name.clone())
        .unwrap_or_else(|| property_label(&m.property));
    let mut v = json!({"property": m.property, "name": name});
    if let Some(k) = &m.kind {
        v["kind"] = json!(k);
    }
    if m.ranges.is_empty() {
        v["noRange"] = json!(true);
    } else {
        v["ranges"] = json!(
            m.ranges
                .iter()
                .map(|r| json!({"from": r.start_quality, "to": r.end_quality, "atFrom": r.at_start, "atTo": r.at_end}))
                .collect::<Vec<_>>()
        );
    }
    // As under `crafted` in `item`: a recorded factor far outside every other one.
    if m.kind.as_deref() != Some("additive")
        && craft::extremes(m).is_some_and(|(lo, hi)| craft::suspect(lo, hi))
    {
        v["suspect"] = json!(true);
    }
    if let Some(q) = quality {
        v["atQuality"] = match craft::recorded_at(m, q) {
            Some(x) if m.kind.as_deref() == Some("additive") => {
                json!({"value": x, "basis": "recorded step band"})
            }
            Some(x) => {
                json!({"value": x, "basis": "interpolated by this server between the two recorded ends; the records do not state the curve"})
            }
            None => json!({"value": null, "basis": "no range recorded for this quality"}),
        };
    }
    v
}

/// A slot as answered; `no_range` is set when a modifier has no value at `quality`.
fn slot_row(
    s: &RecipeSlot<'_>,
    names: &Materials,
    data: &CraftData,
    quality: Option<f64>,
    no_range: &mut bool,
) -> Value {
    let options: Vec<Value> = if s.parts.is_empty() {
        s.options
            .iter()
            .filter_map(|o| Some(names.row(&MaterialAmount::of(o)?)))
            .collect()
    } else {
        s.parts
            .iter()
            .map(|p| slot_row(p, names, data, quality, no_range))
            .collect()
    };
    let mut v = json!({"slot": s.slot, "options": options});
    if s.pick < s.options.len() {
        v["pick"] = json!(s.pick);
    }
    if !s.modifiers.is_empty() {
        *no_range |= quality.is_some_and(|q| {
            s.modifiers
                .iter()
                .any(|m| craft::recorded_at(m, q).is_none())
        });
        v["quality"] = json!(
            s.modifiers
                .iter()
                .map(|m| modifier(m, data, quality))
                .collect::<Vec<_>>()
        );
    }
    v
}

/// `gpp_weapon_recoil_kick` -> `weapon recoil kick`, for data without property names.
fn property_label(p: &str) -> String {
    p.strip_prefix("gpp_").unwrap_or(p).replace('_', " ")
}

/// What no record states about a craft; each line where it applies.
fn craft_unknowns(bp: &CraftBlueprint, quality: Option<f64>, no_range: bool) -> Vec<&'static str> {
    let mods = craft::slot_modifiers(bp);
    let mut out = Vec::new();
    let twice = mods
        .iter()
        .enumerate()
        .any(|(i, (_, m))| mods[..i].iter().any(|(_, o)| o.property == m.property));
    if twice {
        out.push(
            "How modifiers of the same property on several slots combine. `item` gives a combined range under `crafted`, inferred and marked so.",
        );
    }
    if !mods.is_empty() {
        out.push("Which stat of the item a property changes: read from the property's name only.");
        out.push("What quality a slot has when it is filled with material of mixed quality, and whether refining keeps the ore's quality.");
    }
    if no_range || (quality.is_some() && mods.iter().any(|(_, m)| m.ranges.is_empty())) {
        out.push(
            "What a slot does at a quality outside every recorded range, or when a modifier has no range.",
        );
    }
    if craft::recipe_slots(bp)
        .iter()
        .flat_map(|s| &s.options)
        .any(|o| o.quantity_multiplier.is_some())
    {
        out.push("What `quantityMultiplier` does to an amount: amounts are shown as recorded, without it.");
    }
    out.push("Which fabricator makes it, and whether a fabricator changes the craft time: not in the data read here.");
    out
}

pub(super) fn blueprint(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let quality = a.0.get("quality").and_then(Value::as_f64);
    if quality.is_some_and(|q| !(0.0..=1000.0).contains(&q)) {
        return tool_err("quality must be 0 to 1000");
    }
    let owner = match a.str("owned_by") {
        Some(who) => Some(owned::select(ctx.ch, who)?),
        None => None,
    };
    let data = ctx.craft()?;
    let mut v = match a.str("item") {
        Some(_) if a.str("material").is_some() || a.str("category").is_some() => {
            return tool_err(
                "give `item` for one blueprint, or `material` / `category` for a list, not both",
            );
        }
        Some(q) => one_blueprint(ctx, &data, q, quality, owner.as_ref())?,
        None if quality.is_some() => return tool_err("quality needs `item`"),
        None => blueprint_list(ctx, &data, a, owner.as_ref())?,
    };
    if let Some(o) = &owner {
        v["ownedBy"] = owned_summary(o);
    }
    Ok(with_header(ctx, v))
}

fn owns(o: &owned::OwnedView, b: &CraftBlueprint) -> bool {
    o.owns(&BlueprintLike {
        name: b.name.clone(),
        record_name: Some(b.record_name.clone()),
        id: b.id.clone(),
        display_name: b.display_name.clone(),
        ..BlueprintLike::default()
    })
}

fn one_blueprint(
    ctx: &Ctx<'_>,
    data: &CraftData,
    q: &str,
    quality: Option<f64>,
    owner: Option<&owned::OwnedView>,
) -> ToolResult<Value> {
    let p = match pick(ctx, data, q)? {
        Ok(p) => p,
        Err((name, like)) => {
            let mut v = json!({
                "blueprint": null,
                "note": format!("no blueprint in the game data makes {name}; how_to_obtain has its other sources"),
            });
            if !like.is_empty() {
                v["alsoMatches"] = json!(like.iter().map(|b| brief(b)).collect::<Vec<_>>());
            }
            return Ok(v);
        }
    };
    let bp = p.bp;
    let names = Materials::read(ctx);
    let mut head = brief(bp);
    head["id"] = json!(bp.id);
    if let Some(c) = &bp.produces {
        head["makes"] = json!({"key": c, "name": names.items.get(&c.to_lowercase()).map_or(shown(bp), String::as_str)});
    }
    if let Some(o) = owner {
        head["owned"] = json!(owns(o, bp));
    }
    let mut no_range = false;
    let slots: Vec<Value> = craft::recipe_slots(bp)
        .iter()
        .map(|s| slot_row(s, &names, data, quality, &mut no_range))
        .collect();
    let mats = craft::materials(bp);
    // The loot and reward data only when an item is among the materials.
    let all = || {
        mats.fixed
            .iter()
            .chain(mats.choices.iter().flat_map(|c| &c.options))
    };
    let corpus = if all().any(|m| m.unit != "SCU") {
        Some(ctx.corpus(true, true)?)
    } else {
        None
    };
    let with_source = |m: &MaterialAmount| {
        let mut v = names.row(m);
        v["sources"] = names.sources(ctx, corpus.as_deref(), &m.key, m.unit);
        if m.unit != "SCU" && !craft::blueprints_for(data, &m.key).is_empty() {
            v["crafted"] = json!(true);
        }
        v
    };
    let mut v = json!({
        "blueprint": compact(&head, 0),
        "craftTimeSeconds": bp.tiers.first().and_then(|t| t.craft_time_seconds),
        "slots": slots,
        "materials": mats.fixed.iter().map(with_source).collect::<Vec<_>>(),
        "sources": blueprint_sources(bp),
        "notStated": craft_unknowns(bp, quality, no_range),
    });
    if !mats.choices.is_empty() {
        v["choices"] = json!(
            mats.choices
                .iter()
                .map(|c| json!({"slot": c.slot, "pick": c.pick, "options": c.options.iter().map(with_source).collect::<Vec<_>>()}))
                .collect::<Vec<_>>()
        );
    }
    if bp.tiers.is_empty() {
        v["note"] = json!("this blueprint records no recipe");
    } else if bp.tiers.len() > 1 {
        v["note"] = json!(format!(
            "the first of {} recorded tiers is shown",
            bp.tiers.len()
        ));
    }
    if data.summary.with_modifiers.is_none() {
        v["qualityNote"] = json!(
            "this build's data was read without quality modifiers: that a slot lists none does not mean it has none"
        );
    }
    if let Some(l) = more::app_link("blueprints", shown(bp)) {
        v["app"] = json!(l);
    }
    if !p.also.is_empty() {
        v["alsoMatches"] = json!(p.also.iter().map(|b| brief(b)).collect::<Vec<_>>());
    }
    if let Some(m) = p.inexact {
        v["inexact"] = m;
    }
    Ok(v)
}

/// `Stop them at ~mission(Location)` -> `Stop them at [Location]`: the game fills it in.
fn filled(title: &str) -> String {
    let mut parts = title.split("~mission(");
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        match p.split_once(')') {
            Some((what, rest)) => out.push_str(&format!("[{what}]{rest}")),
            None => out.push_str(p),
        }
    }
    out
}

/// The contracts that can award the blueprint, or that the data names none.
fn blueprint_sources(bp: &CraftBlueprint) -> Value {
    if bp.rewarded_by.is_empty() {
        return json!({"missionCount": 0, "missions": [],
            "note": "The game data read here names no source for this blueprint. That is not a statement that it cannot be had: blueprints a character starts with and event rewards are not in the data read here, and no blueprint has a loot, shop or reputation source in it."});
    }
    let mut v = json!({
        "missionCount": bp.rewarded_by.len(),
        "missions": bp.rewarded_by.iter().take(MAX_MISSIONS).map(|r| CraftReward {
            mission: r.mission.as_deref().map(filled),
            ..r.clone()
        }).collect::<Vec<_>>(),
        "note": "chance: that the contract awards from the pool; weight of poolWeight: this blueprint's part of the pool. Recorded values, not a drop rate per run",
    });
    if bp.rewarded_by.len() > MAX_MISSIONS {
        v["more"] = json!("reward_pools with the pool's name lists its contracts");
    }
    v
}

/// `1.2 SCU Iron`, `170 x Glacosite`; a slot with a choice as `1 of: ...`.
fn material_lines(bp: &CraftBlueprint, names: &Materials) -> Vec<String> {
    let m = craft::materials(bp);
    let line =
        |x: &MaterialAmount| format!("{} {} {}", x.amount, x.unit, names.name(&x.key, x.unit));
    m.fixed
        .iter()
        .map(line)
        .chain(m.choices.iter().map(|c| {
            let of: Vec<String> = c.options.iter().map(line).collect();
            format!("{} of: {}", c.pick, of.join(" / "))
        }))
        .collect()
}

fn blueprint_list(
    ctx: &Ctx<'_>,
    data: &CraftData,
    a: &Args<'_>,
    owner: Option<&owned::OwnedView>,
) -> ToolResult<Value> {
    let names = Materials::read(ctx);
    let (material, category) = (a.str("material"), a.str("category"));
    let takes = |b: &CraftBlueprint, q: &str| {
        let m = craft::materials(b);
        m.fixed
            .iter()
            .chain(m.choices.iter().flat_map(|c| &c.options))
            .any(|x| names_it(q, &names.name(&x.key, x.unit), &x.key))
    };
    let in_category = |b: &CraftBlueprint, q: &str| {
        let id = b.category.as_deref().unwrap_or("");
        all_words(&format!("{id} {}", category_label(id)), &words(q))
    };
    let rows: Vec<Value> = data
        .blueprints
        .iter()
        .filter(|b| material.is_none_or(|q| takes(b, q)))
        .filter(|b| category.is_none_or(|q| in_category(b, q)))
        .map(|b| {
            let mut v = brief(b);
            v["craftTimeSeconds"] = json!(b.tiers.first().and_then(|t| t.craft_time_seconds));
            v["materials"] = json!(material_lines(b, &names));
            v["missionCount"] = json!(b.rewarded_by.len());
            if let Some(o) = owner {
                v["owned"] = json!(owns(o, b));
            }
            compact(&v, 0)
        })
        .collect();
    let mut categories: Vec<(String, usize)> = Vec::new();
    for c in data.blueprints.iter().filter_map(|b| b.category.as_deref()) {
        let c = category_label(c);
        match categories.iter_mut().find(|(n, _)| *n == c) {
            Some((_, n)) => *n += 1,
            None => categories.push((c, 1)),
        }
    }
    let mut v = json!({
        "blueprints": page(&rows, a)?,
        "note": "one craft each; ask with `item` for slots, quality and sources",
    });
    if rows.is_empty() || (material.is_none() && category.is_none()) {
        v["categories"] = json!(
            categories
                .iter()
                .map(|(n, k)| json!({"category": n, "blueprints": k}))
                .collect::<Vec<_>>()
        );
    }
    Ok(v)
}

// ---------------------------------------------------------------- wikelo

const ONCE: &str = "Whether a finished trade is offered again: the records give only how many a player can hold at a time (maxPerPlayer) and that it is not marked once-only.";
const GRANT: &str = "When in the trade a blueprint is granted.";
const WEIGHTED: &str = "That every listed reward is given when rewards share a weighted group, and what a weight under 1 does.";
const OUTCOME: &str =
    "Which outcome each reward flag stands for: rewards are read as given on success.";
const UNRELEASED: &str = "Whether a trade the files flag `notForRelease` is offered in game.";
const TWICE: &str =
    "Which one the game offers, when a trade exists both as a template and as a contract.";
const OVERRIDE: &str =
    "That a contract's own hand-in list replaces its template's: inferred, the template has none.";
const NO_REQUIREMENTS: &str = "Prerequisites, and whether a trade's contract is flagged not for release: this build's contract data could not be read.";
const GUESSED: &str = "The reward of a trade marked `inferred`: read from the record's name, not from a reward record.";
const NO_NAME: &str = "The name of a reward marked `unresolved`: the class is shown.";

/// A trade with what its contract asks of the player.
struct Trade {
    facts: TradeFacts,
    needs: Option<Value>,
    once_only: bool,
    unreleased: bool,
}

/// Every trade of the build, joined with `game-contracts` by contract name.
struct Trades {
    list: Vec<Trade>,
    /// The contracts were read (else the prerequisites are unknown).
    joined: bool,
    index: Arc<WikeloScreen>,
}

impl Trades {
    fn read(ctx: &Ctx<'_>) -> ToolResult<Self> {
        let index = ctx.wikelo_index()?;
        let contracts = ctx.json("game-contracts").ok();
        let reputation = ctx.json("game-reputation").ok();
        let ranks = reputation
            .as_deref()
            .map(standing_ranks)
            .unwrap_or_default();
        let all = contracts
            .as_deref()
            .and_then(|c| c.get("contracts"))
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let by_name: HashMap<&str, &Value> = all
            .iter()
            .filter_map(|c| Some((c.get("debugName")?.as_str()?, c)))
            .collect();
        // Completion tag -> the contracts that grant it.
        let mut grants: HashMap<&str, Vec<String>> = HashMap::new();
        for c in all {
            for t in c
                .pointer("/results/completionTags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|t| t.get("tag").and_then(Value::as_str))
            {
                let title = text(c, "title")
                    .or_else(|| text(c, "debugName"))
                    .unwrap_or_default();
                let l = grants.entry(t).or_default();
                if !l.contains(&title) {
                    l.push(title);
                }
            }
        }
        let needs = |c: &Value| -> Value {
            let r = c.get("requires").cloned().unwrap_or_default();
            let first: Vec<&String> = r
                .get("completedTags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|t| t.get("required")?.as_array())
                .flatten()
                .filter_map(Value::as_str)
                .filter_map(|t| grants.get(t))
                .flatten()
                .collect();
            let standings = r.get("reputation").and_then(Value::as_array).map(|l| {
                l.iter()
                    .map(|s| standing_row(s, &ranks))
                    .collect::<Vec<_>>()
            });
            compact(
                &json!({
                    "crimeStat": r.get("crimeStat"),
                    "completedFirst": (!first.is_empty()).then_some(first),
                    "standing": standings,
                }),
                0,
            )
        };
        let flag = |c: &Value, k: &str| c.get(k).and_then(Value::as_bool) == Some(true);
        let list = index
            .facts()
            .into_iter()
            .map(|facts| {
                let mine: Vec<&Value> = facts
                    .contracts
                    .iter()
                    .filter_map(|n| by_name.get(n.as_str()).copied())
                    .collect();
                let held_back = |c: &&Value| flag(c, "notForRelease") || flag(c, "workInProgress");
                Trade {
                    unreleased: facts.flagged || (!mine.is_empty() && mine.iter().all(held_back)),
                    once_only: mine.iter().any(|c| {
                        c.pointer("/availability/onceOnly").and_then(Value::as_bool) == Some(true)
                    }),
                    needs: mine.first().map(|c| needs(c)),
                    facts,
                }
            })
            .collect();
        Ok(Self {
            list,
            joined: contracts.is_some(),
            index,
        })
    }

    /// The lines that apply to these trades.
    fn unknowns(&self, shown: &[&Trade]) -> Vec<&'static str> {
        let any = |f: &dyn Fn(&Trade) -> bool| shown.iter().any(|t| f(t));
        let reward = |f: fn(&RewardFact) -> bool| any(&|t: &Trade| t.facts.rewards.iter().any(f));
        let both = |t: &Trade| {
            self.list.iter().any(|o| {
                o.facts.codename == t.facts.codename
                    && o.facts.contract_trade != t.facts.contract_trade
            })
        };
        [
            (any(&|t| !t.once_only), ONCE),
            (any(&|t| !t.facts.blueprints.is_empty()), GRANT),
            (reward(|r| r.weighting.is_some()), WEIGHTED),
            (reward(|r| !r.inferred), OUTCOME),
            (any(&|t| t.unreleased), UNRELEASED),
            (any(&both), TWICE),
            (any(&|t| t.facts.contract_trade), OVERRIDE),
            (!self.joined && !shown.is_empty(), NO_REQUIREMENTS),
            (reward(|r| r.inferred), GUESSED),
            (reward(|r| r.kind == "unresolved" && !r.inferred), NO_NAME),
        ]
        .into_iter()
        .filter_map(|(applies, line)| applies.then_some(line))
        .collect()
    }
}

fn hand_in(h: &Amount) -> Value {
    json!({"item": h.key, "name": h.name, "amount": h.amount, "unit": h.unit})
}

/// A trade in a list: named rows without their class, which `trade` gives.
fn trade_line(t: &Trade) -> Value {
    let mut v = trade_row(t);
    for list in ["rewards", "handIns"] {
        for r in v
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            if r.contains_key("name") {
                r.remove("item");
            }
        }
    }
    v
}

fn trade_row(t: &Trade) -> Value {
    let f = &t.facts;
    let mut v = compact(
        &json!({
            "id": f.id,
            "title": f.title,
            "name": f.codename,
            "kind": f.kind,
            "rewards": [],
            "handIns": [],
            "requires": t.needs,
            "reputationGain": (!f.reputation.is_empty()).then(|| f.reputation.iter().map(|r| json!({
                "faction": r.faction.as_deref().map(faction_label), "amount": r.amount,
            })).collect::<Vec<_>>()),
            "blueprints": (!f.blueprints.is_empty()).then(|| f.blueprints.iter().map(|b| json!({
                "pool": b.pool, "chance": b.chance, "names": b.blueprints,
            })).collect::<Vec<_>>()),
            "maxPerPlayer": f.max_per_player,
            "onceOnly": t.once_only.then_some(true),
            "unreleased": t.unreleased.then_some(true),
        }),
        0,
    );
    // Every row: `compact` cuts a list to 12, and some trades take 20 things.
    v["rewards"] = f
        .rewards
        .iter()
        .map(|r| {
            compact(
                &json!({
                    "item": r.key, "name": r.name, "type": r.kind, "amount": r.amount,
                    "weighting": r.weighting.filter(|w| *w != 1.0),
                    "inferred": r.inferred.then_some(true),
                }),
                0,
            )
        })
        .collect();
    v["handIns"] = f.hand_ins.iter().map(hand_in).collect();
    v
}

/// `row` with Wikelo's text, where each hand-in comes from, and the raw materials of the
/// crafted ones.
fn trade_detail(ctx: &Ctx<'_>, trades: &Trades, t: &Trade) -> ToolResult<Value> {
    let mut v = trade_row(t);
    let corpus = ctx.corpus(true, true)?;
    if let Some(rows) = v["handIns"].as_array_mut() {
        for (row, h) in rows.iter_mut().zip(&t.facts.hand_ins) {
            row["sources"] = if h.unit == "SCU" {
                json!({"seeAlso": "where_mined for a mined resource"})
            } else {
                item_sources(ctx, Some(&corpus), &h.key)
            };
        }
    }
    if let Some((text, needs, totals)) = trades.index.expanded(&t.facts.id) {
        if let Some(text) = text {
            v["description"] = json!(text);
        }
        if needs.iter().any(|n| n.recipe.is_some()) {
            v["crafting"] = json!({
                "crafted": needs.iter().filter(|n| n.recipe.is_some()).map(|n| &n.what.name).collect::<Vec<_>>(),
                "rawMaterials": camel(serde_json::to_value(&totals).map_err(|e| ToolError(e.to_string()))?),
                "note": "for the whole trade when every hand-in a blueprint makes is crafted; the `blueprint` tool has each recipe",
            });
        }
    }
    if let Some(l) = more::app_link("wikelo", &t.facts.title) {
        v["app"] = json!(l);
    }
    Ok(v)
}

/// The names in `vocabulary` (`(key, name)`) closest to `q`, for a miss.
fn closest(vocabulary: &[(String, String)], q: &str) -> Vec<String> {
    let entries: Vec<Entry> = vocabulary
        .iter()
        .map(|(k, n)| Entry {
            kind: EntryKind::Item,
            key: k.clone(),
            name: n.clone(),
            maker: None,
            ty: None,
            family: None,
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    for e in fuzzy::rank_entries(&entries, q) {
        if out.len() == MAX_NAMES {
            break;
        }
        if !out.contains(&e.name) {
            out.push(e.name.clone());
        }
    }
    out
}

/// The keys in `vocabulary` that `q` names: exactly, else by every word.
fn matching(vocabulary: &[(String, String)], q: &str) -> Vec<(String, String)> {
    let by = |f: fn(&str, &str, &str) -> bool| -> Vec<(String, String)> {
        vocabulary
            .iter()
            .filter(|(k, n)| f(q, n, k))
            .cloned()
            .collect()
    };
    let exact = by(is_named);
    if exact.is_empty() {
        by(names_it)
    } else {
        exact
    }
}

/// The name of the item or resource `q` names exactly, when `vocabulary` has none of that
/// name: what `q` then matches by its words is something else (`Kopion Horn`, `Irradiated
/// Kopion Horn`).
fn another(ctx: &Ctx<'_>, vocabulary: &[(String, String)], q: &str) -> Option<String> {
    if vocabulary.iter().any(|(k, n)| is_named(q, n, k)) {
        return None;
    }
    let item = ctx.items().ok().and_then(|i| {
        i.list
            .iter()
            .find(|i| is_named(q, &i.name, &i.class_name))
            .map(|i| i.name.clone())
    });
    item.or_else(|| {
        ctx.commodities()
            .ok()?
            .resources
            .iter()
            .map(|r| r.display_name.as_ref().unwrap_or(&r.name))
            .find(|n| is_named(q, n, n))
            .cloned()
    })
}

fn vocabulary<'t>(pairs: impl Iterator<Item = (&'t str, &'t str)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, n) in pairs {
        if !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(k)) {
            out.push((k.to_string(), n.to_string()));
        }
    }
    out
}

fn has(keys: &[(String, String)], key: &str) -> bool {
    keys.iter().any(|(k, _)| k.eq_ignore_ascii_case(key))
}

pub(super) fn wikelo(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let have = a.0.get("have").and_then(Value::as_array);
    let given = ["reward", "wants", "trade"]
        .iter()
        .filter(|k| a.str(k).is_some())
        .count()
        + usize::from(have.is_some());
    if given > 1 {
        return tool_err("give one of `reward`, `wants`, `have` or `trade`");
    }
    let trades = Trades::read(ctx)?;
    let flagged_too = a.bool("include_unreleased");
    let offered: Vec<&Trade> = trades
        .list
        .iter()
        .filter(|t| flagged_too || !t.unreleased)
        .collect();
    let wanted = vocabulary(
        offered
            .iter()
            .flat_map(|t| &t.facts.hand_ins)
            .map(|h| (h.key.as_str(), h.name.as_str())),
    );
    let mut extra = json!({});
    let mut detail = false;
    let hits: Vec<&Trade> = if let Some(q) = a.str("reward") {
        let given = vocabulary(
            offered
                .iter()
                .flat_map(|t| &t.facts.rewards)
                .map(|r| (r.key.as_str(), r.name.as_str())),
        );
        let keys = matching(&given, q);
        let hits: Vec<&Trade> = offered
            .iter()
            .copied()
            .filter(|t| {
                t.facts.rewards.iter().any(|r| has(&keys, &r.key))
                    || t.facts
                        .blueprints
                        .iter()
                        .flat_map(|b| &b.blueprints)
                        .any(|n| names_it(q, n, ""))
            })
            .collect();
        if hits.is_empty() {
            extra["note"] = json!(format!(
                "no Wikelo trade in this build's data gives {q:?}; `closest` are other rewards, not answers"
            ));
            extra["closest"] = json!(closest(&given, q));
        } else if !hits.iter().any(|t| {
            let mut names = t.facts.blueprints.iter().flat_map(|b| &b.blueprints);
            names.any(|n| is_named(q, n, ""))
        }) && let Some(name) = another(ctx, &given, q)
        {
            extra["note"] = json!(format!(
                "no trade gives {name} itself; the trades listed give other things whose names hold these words"
            ));
        }
        detail = hits.len() == 1;
        hits
    } else if let Some(q) = a.str("wants") {
        let keys = matching(&wanted, q);
        let hits: Vec<&Trade> = offered
            .iter()
            .copied()
            .filter(|t| t.facts.hand_ins.iter().any(|h| has(&keys, &h.key)))
            .collect();
        if hits.is_empty() {
            extra["note"] = json!(format!(
                "no Wikelo trade in this build's data asks for {q:?}; `closest` are other hand-ins, not answers"
            ));
            extra["closest"] = json!(closest(&wanted, q));
        } else {
            extra["totals"] = json!(totals(&hits, &keys));
            let sums =
                "totals: the amount if each listed trade is done once, summed by this server";
            extra["note"] = match another(ctx, &wanted, q) {
                Some(name) => json!(format!(
                    "no trade takes {name} itself; the trades listed take other things whose names hold these words. {sums}"
                )),
                None => json!(sums),
            };
        }
        hits
    } else if let Some(q) = a.str("trade") {
        let exact: Vec<&Trade> = trades
            .list
            .iter()
            .filter(|t| {
                t.facts.id.eq_ignore_ascii_case(q) || is_named(q, &t.facts.title, &t.facts.codename)
            })
            .collect();
        let held_back = !flagged_too && !exact.is_empty() && exact.iter().all(|t| t.unreleased);
        let hits: Vec<&Trade> = if exact.is_empty() {
            offered
                .iter()
                .copied()
                .filter(|t| names_it(q, &t.facts.title, &t.facts.codename))
                .collect()
        } else {
            exact
                .into_iter()
                .filter(|t| flagged_too || !t.unreleased)
                .collect()
        };
        if held_back {
            extra["note"] = json!(format!(
                "the files flag the trade {q:?} as not for release; `include_unreleased` shows it"
            ));
        } else if hits.is_empty() {
            let titles = vocabulary(
                offered
                    .iter()
                    .map(|t| (t.facts.codename.as_str(), t.facts.title.as_str())),
            );
            extra["note"] = json!(format!("no Wikelo trade called {q:?} in this build's data"));
            extra["closest"] = json!(closest(&titles, q));
        }
        detail = hits.len() <= 2;
        hits
    } else if let Some(list) = have {
        return covered(ctx, a, &trades, &offered, &wanted, list, flagged_too);
    } else {
        offered.clone()
    };
    let rows: Vec<Value> = if detail {
        hits.iter()
            .map(|t| trade_detail(ctx, &trades, t))
            .collect::<ToolResult<_>>()?
    } else {
        hits.iter().map(|t| trade_line(t)).collect()
    };
    let mut v = json!({"trades": page(&rows, a)?});
    if let (Some(o), Value::Object(e)) = (v.as_object_mut(), extra) {
        o.extend(e);
    }
    finish(ctx, v, &trades, &hits, flagged_too)
}

/// The header, the hidden count and the `notStated` lines.
fn finish(
    ctx: &Ctx<'_>,
    mut v: Value,
    trades: &Trades,
    hits: &[&Trade],
    flagged_too: bool,
) -> ToolResult<Value> {
    let hidden = trades.list.iter().filter(|t| t.unreleased).count();
    if !flagged_too && hidden > 0 {
        v["hiddenUnreleased"] = json!(hidden);
    }
    v["notStated"] = json!(trades.unknowns(hits));
    Ok(with_header(ctx, v))
}

/// Per hand-in among `keys`: how many of the trades ask for it and the sum.
fn totals(hits: &[&Trade], keys: &[(String, String)]) -> Vec<Value> {
    let mut out: Vec<(Amount, usize)> = Vec::new();
    for t in hits {
        for h in t.facts.hand_ins.iter().filter(|h| has(keys, &h.key)) {
            match out
                .iter_mut()
                .find(|(x, _)| x.unit == h.unit && x.key.eq_ignore_ascii_case(&h.key))
            {
                Some((x, n)) => {
                    x.amount += h.amount;
                    *n += 1;
                }
                None => out.push((h.clone(), 1)),
            }
        }
    }
    out.iter()
        .map(|(x, n)| {
            let mut v = hand_in(x);
            v["trades"] = json!(n);
            v
        })
        .collect()
}

/// `have`: the trades a stock meets, then the ones it meets in part, fewest missing first.
fn covered(
    ctx: &Ctx<'_>,
    a: &Args<'_>,
    trades: &Trades,
    offered: &[&Trade],
    wanted: &[(String, String)],
    list: &[Value],
    flagged_too: bool,
) -> ToolResult<Value> {
    let mut stock: HashMap<String, f64> = HashMap::new();
    let (mut counted, mut unclear, mut not_asked) = (Vec::new(), Vec::new(), Vec::new());
    for x in list {
        let item = x
            .get("item")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= crate::arguments::MAX_TEXT);
        let count = match x.get("count") {
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            Some(n) => n.as_f64(),
            None => None,
        }
        .filter(|n| n.is_finite() && *n >= 0.0);
        let (Some(item), Some(count)) = (item, count) else {
            return tool_err(
                "each of have must be {\"item\": a name, \"count\": a number (SCU for a resource)}",
            );
        };
        // Another thing whose name is part of a hand-in's is not that hand-in.
        let keys = if another(ctx, wanted, item).is_some() {
            Vec::new()
        } else {
            matching(wanted, item)
        };
        let mut names: Vec<&str> = keys.iter().map(|(_, n)| n.as_str()).collect();
        names.dedup();
        match names.as_slice() {
            [] => not_asked.push(json!({"asked": item, "closest": closest(wanted, item)})),
            [name] => {
                counted.push(json!({"asked": item, "name": name, "count": count}));
                for (k, _) in &keys {
                    *stock.entry(k.to_lowercase()).or_default() += count;
                }
            }
            many => {
                unclear.push(json!({"asked": item, "couldBe": many.iter().take(MAX_NAMES).collect::<Vec<_>>()}));
            }
        }
    }
    let held = |h: &Amount| stock.get(&h.key.to_lowercase()).copied().unwrap_or(0.0);
    let mut hits: Vec<(&Trade, usize)> = offered
        .iter()
        .filter(|t| t.facts.hand_ins.iter().any(|h| held(h) > 0.0))
        .map(|t| {
            let short = t.facts.hand_ins.iter().filter(|h| held(h) < h.amount);
            (*t, short.count())
        })
        .collect();
    hits.sort_by_key(|(_, short)| *short);
    let rows: Vec<Value> = hits
        .iter()
        .map(|(t, short)| {
            let mut v = trade_line(t);
            v["covered"] = json!(*short == 0);
            let missing: Vec<Value> = t
                .facts
                .hand_ins
                .iter()
                .filter(|h| held(h) < h.amount)
                .map(|h| json!({"name": h.name, "unit": h.unit, "have": held(h), "need": h.amount, "short": h.amount - held(h)}))
                .collect();
            if !missing.is_empty() {
                v["missing"] = json!(missing);
            }
            v
        })
        .collect();
    let mut v = json!({
        "covered": hits.iter().filter(|(_, short)| *short == 0).count(),
        "trades": page(&rows, a)?,
        "counted": counted,
        "note": "a count comparison by this server, each trade on its own: `covered` means the stock meets that trade's hand-ins, not that the trade is available to the player, and one stock is not shared out over several trades",
    });
    if !unclear.is_empty() {
        v["unclear"] = json!(unclear);
    }
    if !not_asked.is_empty() {
        v["notAskedFor"] = json!(not_asked);
    }
    let shown: Vec<&Trade> = hits.iter().map(|(t, _)| *t).collect();
    finish(ctx, v, trades, &shown, flagged_too)
}

// ---------------------------------------------------------------- how_to_obtain

/// Hand-ins a `how_to_obtain` row lists; `wikelo` has all.
const MAX_HAND_INS: usize = 5;

fn trade_brief(t: &TradeFacts) -> Value {
    json!({
        "trade": t.id,
        "title": t.title,
        "handIns": t.hand_ins.iter().take(MAX_HAND_INS).map(hand_in).collect::<Vec<_>>(),
        "handInCount": t.hand_ins.len(),
    })
}

/// The trades run by one of an item's contract awards, with their cost.
pub(super) fn trades_of(ctx: &Ctx<'_>, awards: &[ContractAward]) -> Vec<Value> {
    let mine = |n: &str| awards.iter().any(|a| !a.not_for_release && a.contract == n);
    // The raw trades first: most awards are no trade's, and need no names read.
    let any = ctx.json(super::WIKELO_TRADES).is_ok_and(|d| {
        rows(&d, "trades").iter().any(|t| {
            rows(t, "contracts")
                .iter()
                .any(|c| c.as_str().is_some_and(mine))
        })
    });
    if !any {
        return Vec::new();
    }
    let Ok(index) = ctx.wikelo_index() else {
        return Vec::new();
    };
    index
        .facts()
        .iter()
        .filter(|t| !t.flagged && t.contracts.iter().any(|c| mine(c)))
        .map(trade_brief)
        .collect()
}

/// The craft time of a blueprint, by record name.
pub(super) fn craft_time(ctx: &Ctx<'_>, record: Option<&str>) -> Option<f64> {
    let record = tail(record?);
    let data = ctx.craft().ok()?;
    let bp = data
        .blueprints
        .iter()
        .find(|b| tail(&b.record_name).eq_ignore_ascii_case(record))?;
    bp.tiers.first()?.craft_time_seconds
}

/// The trades that give a ship these words name.
pub(super) fn trades_for_ship(ctx: &Ctx<'_>, q: &str) -> Vec<Value> {
    let Ok(trades) = Trades::read(ctx) else {
        return Vec::new();
    };
    trades
        .list
        .iter()
        .filter(|t| !t.unreleased)
        .filter_map(|t| {
            let ship = t
                .facts
                .rewards
                .iter()
                .find(|r| r.kind == "ship" && names_it(q, &r.name, &r.key))?;
            let mut v = trade_brief(&t.facts);
            v["gives"] = json!(ship.name);
            Some(v)
        })
        .take(MAX_NAMES)
        .collect()
}

// ---------------------------------------------------------------- diff

/// Sources a crafting change names on each side.
const MAX_SOURCES: usize = 5;

fn rows<'v>(v: &'v Value, k: &str) -> &'v [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn mentions(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(o) => o.contains_key(key) || o.values().any(|x| mentions(x, key)),
        Value::Array(a) => a.iter().any(|x| mentions(x, key)),
        _ => false,
    }
}

fn strip(v: &mut Value, keys: &[&str]) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| !keys.contains(&k.as_str()));
            o.values_mut().for_each(|x| strip(x, keys));
        }
        Value::Array(a) => a.iter_mut().for_each(|x| strip(x, keys)),
        _ => {}
    }
}

/// Both sides of a diff without what only one of them was read with. Such a field says which
/// extractor read the build, not what the build changed, and marks nearly every record.
pub(super) fn comparable(
    ds: &str,
    from: Arc<Value>,
    to: Arc<Value>,
    notes: &mut Vec<String>,
) -> (Arc<Value>, Arc<Value>) {
    let (list, fields): (&str, &[&str]) = match ds {
        "game-blueprints" => (
            "blueprints",
            &[
                "modifiers",
                "slot",
                "labelKey",
                "composition",
                "quantityMultiplier",
                "weight",
                "poolWeight",
            ],
        ),
        super::WIKELO_TRADES => ("trades", &[]),
        _ => return (from, to),
    };
    let present = |v: &Value, k: &str| rows(v, list).iter().any(|r| mentions(r, k));
    let mut one_sided: Vec<&str> = fields
        .iter()
        .copied()
        .filter(|k| present(&from, k) != present(&to, k))
        .collect();
    let counted = |v: &Value| v.pointer("/summary/fromContracts").is_some();
    let contracts = ds == super::WIKELO_TRADES && counted(&from) != counted(&to);
    if contracts {
        // Read from the trades' contracts, which one side's extractor did not open.
        one_sided.extend(
            [
                "contracts",
                "source",
                "title",
                "titleKey",
                "descriptionKey",
                "repRewards",
                "blueprintRewards",
                "maxPerPlayer",
            ]
            .into_iter()
            .filter(|k| present(&from, k) != present(&to, k)),
        );
        notes.push(
            "trades read from contracts are not compared: one build's data was read without them"
                .into(),
        );
    }
    if one_sided.is_empty() && !contracts {
        return (from, to);
    }
    if !one_sided.is_empty() {
        notes.push(format!(
            "not compared, because one build's data was read without them: {}",
            one_sided.join(", ")
        ));
    }
    let clean = |v: Arc<Value>| {
        let mut v = Value::clone(&v);
        if let Some(all) = v.get_mut(list).and_then(Value::as_array_mut) {
            if contracts {
                all.retain(|t| t.get("source").and_then(Value::as_str) != Some("contract"));
            }
            all.iter_mut().for_each(|r| strip(r, &one_sided));
        }
        Arc::new(v)
    };
    (clean(from), clean(to))
}

/// The readable part of a diff: `crafting` for the blueprints, `trades` for Wikelo.
pub(super) fn diff_details(
    ctx: &Ctx<'_>,
    ds: &str,
    (from, to): (&Value, &Value),
    keep: &dyn Fn(&str) -> bool,
    a: &Args<'_>,
    v: &mut Value,
    notes: &mut Vec<String>,
) -> ToolResult<()> {
    match ds {
        "game-blueprints" => {
            let read = |v: &Value| -> ToolResult<CraftData> {
                serde::Deserialize::deserialize(v)
                    .map_err(|e| ToolError(format!("game-blueprints: {e}")))
            };
            let names = Materials::read(ctx);
            let changed = crafting_changes(&read(from)?, &read(to)?, &names, keep);
            v["crafting"] = page(&changed, a)?;
        }
        super::WIKELO_TRADES => {
            let index = ctx.wikelo_index().ok();
            let name = |class: &str| {
                index
                    .as_ref()
                    .and_then(|i| i.known(class))
                    .map_or_else(|| class.to_string(), |(n, _)| n)
            };
            let changed = trade_changes(from, to, &name, keep);
            if !changed.is_empty() {
                notes.push("`trades` knows only the release flag of the trades file; a trade can be held back by its contract's flag too, which `wikelo` checks".into());
            }
            v["trades"] = page(&changed, a)?;
        }
        _ => {}
    }
    Ok(())
}

/// What is in `b` and not in `a`, what left, and what has another value.
fn map_changes<T: PartialEq + Clone + Into<Value>>(
    a: &BTreeMap<String, T>,
    b: &BTreeMap<String, T>,
) -> Vec<Value> {
    let mut out = Vec::new();
    for (k, y) in b {
        match a.get(k) {
            None => out.push(json!({"what": k, "change": "added", "to": y.clone().into()})),
            Some(x) if x != y => {
                out.push(json!({"what": k, "from": x.clone().into(), "to": y.clone().into()}));
            }
            _ => {}
        }
    }
    for (k, x) in a {
        if !b.contains_key(k) {
            out.push(json!({"what": k, "change": "removed", "from": x.clone().into()}));
        }
    }
    out
}

fn crafting_changes(
    a: &CraftData,
    b: &CraftData,
    names: &Materials,
    keep: &dyn Fn(&str) -> bool,
) -> Vec<Value> {
    let key = |x: &CraftBlueprint| {
        x.id.clone()
            .unwrap_or_else(|| x.record_name.clone())
            .to_lowercase()
    };
    let named = |x: &CraftBlueprint| keep(shown(x)) || keep(&x.record_name) || keep(&key(x));
    let old: HashMap<String, &CraftBlueprint> = a.blueprints.iter().map(|x| (key(x), x)).collect();
    let new: HashMap<String, &CraftBlueprint> = b.blueprints.iter().map(|x| (key(x), x)).collect();
    let whole = |x: &CraftBlueprint, change: &str| {
        let mut v = brief(x);
        v["change"] = json!(change);
        v["craftTimeSeconds"] = json!(time(x));
        v["materials"] = json!(material_lines(x, names));
        compact(&v, 0)
    };
    let mut out = Vec::new();
    for y in b.blueprints.iter().filter(|x| named(x)) {
        let Some(x) = old.get(&key(y)) else {
            out.push(whole(y, "added"));
            continue;
        };
        let mut v = brief(y);
        let mut any = false;
        if time(x) != time(y) {
            v["craftTimeSeconds"] = json!({"from": time(x), "to": time(y)});
            any = true;
        }
        for (field, rows) in [
            (
                "materials",
                map_changes(&amounts(x, names), &amounts(y, names)),
            ),
            ("quality", map_changes(&effects(x), &effects(y))),
        ] {
            if !rows.is_empty() {
                v[field] = json!(rows);
                any = true;
            }
        }
        let (was, is) = (awards(x), awards(y));
        let gone: Vec<&String> = was.iter().filter(|s| !is.contains(s)).collect();
        let fresh: Vec<&String> = is.iter().filter(|s| !was.contains(s)).collect();
        if !gone.is_empty() || !fresh.is_empty() {
            v["sources"] = json!({
                "added": fresh.len(), "removed": gone.len(),
                "addedFrom": fresh.iter().take(MAX_SOURCES).collect::<Vec<_>>(),
                "removedFrom": gone.iter().take(MAX_SOURCES).collect::<Vec<_>>(),
            });
            any = true;
        }
        if any {
            v["change"] = json!("changed");
            out.push(compact(&v, 0));
        }
    }
    out.extend(
        a.blueprints
            .iter()
            .filter(|x| named(x) && !new.contains_key(&key(x)))
            .map(|x| whole(x, "removed")),
    );
    out
}

fn time(b: &CraftBlueprint) -> Option<f64> {
    b.tiers.first().and_then(|t| t.craft_time_seconds)
}

/// Material -> amount; a slot with a choice under its own name.
fn amounts(b: &CraftBlueprint, names: &Materials) -> BTreeMap<String, String> {
    let line = |x: &MaterialAmount| {
        let min = x
            .min_quality
            .map(|q| format!(", quality {q} or better"))
            .unwrap_or_default();
        format!("{} {}{min}", x.amount, x.unit)
    };
    let m = craft::materials(b);
    let mut out = BTreeMap::new();
    for x in &m.fixed {
        out.insert(names.name(&x.key, x.unit), line(x));
    }
    for c in &m.choices {
        let of: Vec<String> = c
            .options
            .iter()
            .map(|x| format!("{} {}", line(x), names.name(&x.key, x.unit)))
            .collect();
        out.insert(
            format!("{} (choice)", c.slot),
            format!("{} of: {}", c.pick, of.join(" / ")),
        );
    }
    out
}

/// `SHELL: gpp_x` -> its recorded ranges, as text.
fn effects(b: &CraftBlueprint) -> BTreeMap<String, String> {
    craft::slot_modifiers(b)
        .into_iter()
        .map(|(slot, m)| {
            let n = |x: Option<f64>| x.map_or_else(|| "?".to_string(), |x| x.to_string());
            let ranges: Vec<String> = m
                .ranges
                .iter()
                .map(|r| {
                    format!(
                        "quality {} to {}: {} to {}",
                        n(r.start_quality),
                        n(r.end_quality),
                        n(r.at_start),
                        n(r.at_end)
                    )
                })
                .collect();
            let text = if ranges.is_empty() {
                "no range recorded".to_string()
            } else {
                ranges.join("; ")
            };
            (format!("{slot}: {}", property_label(&m.property)), text)
        })
        .collect()
}

/// The contracts (or missions) that award it, one line each.
fn awards(b: &CraftBlueprint) -> Vec<String> {
    let mut out: Vec<String> = b
        .rewarded_by
        .iter()
        .map(|r| {
            let by = r.contract.as_deref().or(r.mission.as_deref());
            let by = by.or(r.generator.as_deref()).unwrap_or("(unnamed)");
            match r.chance {
                Some(c) => format!("{by}, chance {c}"),
                None => by.to_string(),
            }
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn trade_changes(
    from: &Value,
    to: &Value,
    name: &dyn Fn(&str) -> String,
    keep: &dyn Fn(&str) -> bool,
) -> Vec<Value> {
    let text = |t: &Value, k: &str| t.get(k).and_then(Value::as_str).map(str::to_string);
    let key = |t: &Value| {
        text(t, "id")
            .or_else(|| text(t, "recordName"))
            .or_else(|| text(t, "name"))
            .unwrap_or_default()
    };
    let title = |t: &Value| {
        text(t, "title")
            .filter(|s| !s.starts_with(['@', '<']))
            .or_else(|| text(t, "name"))
            .unwrap_or_default()
    };
    let named =
        |t: &Value| keep(&key(t)) || keep(&title(t)) || text(t, "name").is_some_and(|n| keep(&n));
    let number = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    // What he wants and gives, by readable name: `12`, `1.5 SCU`, `chance 1`.
    let list = |t: &Value, field: &str| -> BTreeMap<String, String> {
        rows(t, field)
            .iter()
            .filter_map(|r| {
                if let Some(pool) = text(r, "pool") {
                    let chance = number(r, "chance").map_or_else(|| "?".into(), |c| c.to_string());
                    return Some((pool, format!("chance {chance}")));
                }
                if let Some(f) = text(r, "faction") {
                    let n = number(r, "amount").map_or_else(|| "?".into(), |c| c.to_string());
                    return Some((faction_label(&f), n));
                }
                let class = text(r, "item")?;
                let n = number(r, "amount").unwrap_or(1.0);
                Some(if text(r, "kind").as_deref() == Some("resource") {
                    (class, format!("{n} SCU"))
                } else {
                    (name(&class), n.to_string())
                })
            })
            .collect()
    };
    let flagged = |t: &Value| t.get("notForRelease").and_then(Value::as_bool) == Some(true);
    const PARTS: [(&str, &str); 4] = [
        ("handIns", "handIns"),
        ("rewards", "rewards"),
        ("blueprintRewards", "blueprints"),
        ("repRewards", "reputation"),
    ];
    let whole = |t: &Value, change: &str| {
        let mut v = json!({"trade": key(t), "title": title(t), "change": change});
        for (field, shown) in PARTS {
            let l = list(t, field);
            if !l.is_empty() {
                v[shown] = json!(l);
            }
        }
        if flagged(t) {
            v["notForRelease"] = json!(true);
        }
        v
    };
    let old: HashMap<String, &Value> = rows(from, "trades").iter().map(|t| (key(t), t)).collect();
    let new: HashMap<String, &Value> = rows(to, "trades").iter().map(|t| (key(t), t)).collect();
    let mut out = Vec::new();
    for t in rows(to, "trades").iter().filter(|t| named(t)) {
        let Some(was) = old.get(&key(t)) else {
            out.push(whole(t, "added"));
            continue;
        };
        let mut v = json!({"trade": key(t), "title": title(t), "change": "changed"});
        let mut any = false;
        for (field, shown) in PARTS {
            let l = map_changes(&list(was, field), &list(t, field));
            if !l.is_empty() {
                v[shown] = json!(l);
                any = true;
            }
        }
        if flagged(was) != flagged(t) {
            v["notForRelease"] = json!({"from": flagged(was), "to": flagged(t)});
            any = true;
        }
        if any {
            out.push(v);
        }
    }
    out.extend(
        rows(from, "trades")
            .iter()
            .filter(|t| named(t) && !new.contains_key(&key(t)))
            .map(|t| whole(t, "removed")),
    );
    out
}
