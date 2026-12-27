//! Gameplay tools over datasets the item and source tools do not read: reputation ladders,
//! law, refining, quantum travel, cargo and the game's global rules. A child module of
//! `tools`, so it shares the dispatch's context and helpers.

use super::{
    Args, Ctx, Thing, ToolResult, all_words, compact, faction_label, find_ship, page, spawn_place,
    tokens, tool_err, with_header, words,
};
use serde_json::{Map, Value, json};
use starorg_gamedata::query::shops::{UexTerminal, place_matches, terminal_location};
use std::collections::{BTreeMap, HashMap};

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

fn arr<'v>(v: &'v Value, k: &str) -> &'v [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

// --- reputation -------------------------------------------------------------------------

/// The ladder family of a standing's short name: the word after `ReputationStanding`, and
/// the last word when there are four or more (`Bounty_<rank>_BountyHuntersGuild`); with
/// three (`FactionRep_Rank1`) the last word is the rank itself.
fn family(short: &str) -> Option<(String, String)> {
    let t: Vec<&str> = short.split('_').collect();
    match t.len() {
        0..=2 => None,
        3 => Some((t[1].to_string(), String::new())),
        _ => Some((t[1].to_string(), t[t.len() - 1].to_string())),
    }
}

/// Most contracts a reputation row names.
const MAX_REP_CONTRACTS: usize = 3;

pub(super) fn reputation(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let w = words(a.need("faction")?);
    let contracts = ctx.json("game-contracts")?;
    let rep = ctx.json("game-reputation")?;
    let standings = arr(&rep, "standings");
    let by_record: HashMap<&str, &Value> = standings
        .iter()
        .filter_map(|r| Some((r.get("recordName")?.as_str()?, r)))
        .collect();
    // Scope -> (factions, standings contracts name, reputation amounts, contract titles).
    #[derive(Default)]
    struct Scope {
        factions: Vec<String>,
        standings: Vec<String>,
        amounts: Vec<f64>,
        titles: Vec<String>,
    }
    let mut scopes: BTreeMap<String, Scope> = BTreeMap::new();
    let push = |v: &mut Vec<String>, x: String| {
        if !v.contains(&x) {
            v.push(x);
        }
    };
    for c in arr(&contracts, "contracts") {
        let flagged = |k: &str| c.get(k).and_then(Value::as_bool) == Some(true);
        if flagged("notForRelease") || flagged("workInProgress") {
            continue;
        }
        let title = s(c, "title")
            .or_else(|| s(c, "debugName"))
            .unwrap_or_default();
        let conds = c.get("standing").into_iter().chain(
            c.pointer("/requires/reputation")
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        );
        for st in conds {
            let Some(scope) = s(st, "scope") else {
                continue;
            };
            let e = scopes.entry(scope).or_default();
            if let Some(f) = s(st, "faction") {
                push(&mut e.factions, faction_label(&f));
            }
            for k in ["minStanding", "maxStanding"] {
                if let Some(r) = s(st, k) {
                    push(&mut e.standings, r);
                }
            }
        }
        for r in c
            .pointer("/results/reputation")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(scope) = s(r, "scope") else { continue };
            let e = scopes.entry(scope).or_default();
            if let Some(f) = s(r, "faction") {
                push(&mut e.factions, faction_label(&f));
            }
            if let Some(x) = r.get("amount").and_then(Value::as_f64) {
                e.amounts.push(x);
                if e.titles.len() < MAX_REP_CONTRACTS * 4 {
                    push(&mut e.titles, title.clone());
                }
            }
        }
    }
    let mut rows = Vec::new();
    for (scope, e) in &scopes {
        let hay = format!("{scope} {}", e.factions.join(" "));
        if !all_words(&hay, &w) && !all_words(&faction_label(&hay), &w) {
            continue;
        }
        // The ranks contracts name, and every standing of their families.
        let families: Vec<(String, String)> = e
            .standings
            .iter()
            .filter_map(|r| family(r.rsplit('.').next().unwrap_or(r)))
            .collect();
        let mut ladder: Vec<&Value> = standings
            .iter()
            .filter(|st| {
                let rn = st
                    .get("recordName")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                e.standings.iter().any(|x| x == rn)
                    || st
                        .get("name")
                        .and_then(Value::as_str)
                        .and_then(family)
                        .is_some_and(|f| families.contains(&f))
            })
            .collect();
        ladder.sort_by(|x, y| {
            let r = |v: &Value| {
                v.get("minReputation")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::MIN)
            };
            r(x).total_cmp(&r(y))
        });
        ladder.dedup_by(|x, y| x.get("recordName") == y.get("recordName"));
        let ranks: Vec<Value> = ladder
            .iter()
            .map(|st| {
                compact(
                    &json!({
                        "rank": st.get("displayName").or_else(|| st.get("name")),
                        "rep": st.get("minReputation"),
                        "drift": st.get("driftReputation").map(|d| json!({"amount": d, "everyHours": st.get("driftTimeHours")})),
                    }),
                    0,
                )
            })
            .collect();
        let named = e
            .standings
            .iter()
            .filter(|r| by_record.contains_key(r.as_str()))
            .count();
        let (lo, hi) = e
            .amounts
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        let mut row = json!({
            "scope": scope,
            "factions": e.factions,
            "ranks": ranks,
        });
        if !e.amounts.is_empty() {
            row["repPerContract"] = json!({"min": lo, "max": hi, "contracts": e.amounts.len(),
                "e.g.": e.titles.iter().take(MAX_REP_CONTRACTS).collect::<Vec<_>>()});
        }
        if named == 0 && ranks.is_empty() {
            row["note"] = json!("no contract names a rank of this scope");
        }
        rows.push(row);
    }
    // Scopes with a ladder first.
    rows.sort_by_key(|r| r["ranks"].as_array().map_or(0, Vec::len) == 0);
    Ok(with_header(
        ctx,
        json!({
            "scopes": page(&rows, a)?,
            "note": "a scope is one reputation track of a faction (the game keeps several per faction). ranks: the ladder, rep = where each rank starts, drift = rep lost back toward neutral per period. Inferred: the ladder is the ranks contracts name plus the ranks whose record names share their family; the game's own scope records are not extracted. repPerContract: what released contracts give on this scope",
        }),
    ))
}

// --- law --------------------------------------------------------------------------------

/// The jurisdiction a starmap place falls under: its own, else the nearest parent's.
fn jurisdiction_at(starmap: &Value, place: &Value) -> Option<String> {
    let by_record: HashMap<&str, &Value> = arr(starmap, "locations")
        .iter()
        .filter_map(|l| Some((l.get("recordName")?.as_str()?, l)))
        .collect();
    let mut cur = Some(place);
    for _ in 0..12 {
        let l = cur?;
        if let Some(j) = s(l, "jurisdiction") {
            return Some(j);
        }
        cur = l
            .get("parent")
            .and_then(Value::as_str)
            .and_then(|p| by_record.get(p).copied());
    }
    None
}

/// The starmap place `query` names: an exact display name, else every word, the shortest
/// name first (a planet before its stations).
fn find_place<'v>(starmap: &'v Value, query: &str) -> Option<&'v Value> {
    let locs = arr(starmap, "locations");
    let q = query.trim().to_lowercase();
    let name = |l: &Value| {
        s(l, "displayName")
            .or_else(|| s(l, "name"))
            .unwrap_or_default()
    };
    if let Some(l) = locs.iter().find(|l| name(l).to_lowercase() == q) {
        return Some(l);
    }
    let w = words(query);
    locs.iter()
        .filter(|l| {
            all_words(
                &format!("{} {}", name(l), s(l, "name").unwrap_or_default()),
                &w,
            )
        })
        .min_by_key(|l| (l.get("position").is_none(), name(l).len()))
}

fn crime_row(c: &Value) -> Value {
    let p = c.get("parameters").cloned().unwrap_or_default();
    compact(
        &json!({
            "crime": c.get("displayName").or_else(|| c.get("name")),
            "record": c.get("name"),
            "category": c.get("category"),
            "felony": p.get("isFelony"),
            "crimeStatPoints": p.get("felonyMerits"),
            "lifetime": p.get("lifetime"),
            "coolOff": p.get("coolOffTime"),
            "earlyPaymentPeriod": p.get("earlyPaymentPeriod"),
            "escalatedFineMultiplier": p.get("escalatedPaymentFineMultiplier"),
            "triggers": c.get("triggers"),
        }),
        0,
    )
}

/// A jurisdiction's controlled substance classes that hold anything, with their letter. The
/// record is a plain list of three; it reads as A, B, C because the crimes are named by
/// class and the lists follow them.
fn substance_classes(j: &Value) -> impl Iterator<Item = (&'static str, &Value)> {
    ["A", "B", "C"]
        .into_iter()
        .zip(arr(j, "controlledSubstanceClasses"))
        .filter(|(_, c)| !arr(c, "commodities").is_empty())
}

/// Where goods whose name holds `q` are controlled or prohibited, one row per jurisdiction
/// and good. The records spell goods as one word (`gaspingweevileggs`).
fn goods_named(jurisdictions: &[Value], q: &str) -> Vec<Value> {
    let squash = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let want = squash(q);
    if want.chars().count() < 3 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for j in jurisdictions {
        let name = j.get("displayName").or_else(|| j.get("name"));
        let hits = |list: &Value, k: &str| -> Vec<String> {
            arr(list, k)
                .iter()
                .filter_map(Value::as_str)
                .filter(|g| squash(g).contains(&want))
                .map(str::to_string)
                .collect()
        };
        for (class, c) in substance_classes(j) {
            for g in hits(c, "commodities") {
                out.push(json!({"good": g, "jurisdiction": name, "rule": format!("controlled substance, class {class}"),
                    "maxPossessionScu": c.get("maxPossessionScu")}));
            }
        }
        for g in hits(j, "prohibitedGoods") {
            out.push(json!({"good": g, "jurisdiction": name, "rule": "prohibited"}));
        }
    }
    out
}

pub(super) fn law(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let law = ctx.json("game-law")?;
    let crimes = arr(&law, "crimes");
    let jurisdictions = arr(&law, "jurisdictions");
    let mut out = Map::new();
    if let Some(q) = a.str("crime") {
        let w = words(q);
        let rows: Vec<Value> = crimes
            .iter()
            .filter(|c| {
                all_words(
                    &format!(
                        "{} {}",
                        s(c, "displayName").unwrap_or_default(),
                        s(c, "name").unwrap_or_default()
                    ),
                    &w,
                )
            })
            .map(crime_row)
            .collect();
        out.insert("crimes".into(), page(&rows, a)?);
        // "Is it illegal to carry Widow": the word names a good, not a crime.
        let goods = goods_named(jurisdictions, q);
        if !goods.is_empty() {
            out.insert("goods".into(), json!(goods));
        }
    }
    let mut juris: Option<String> = a.str("jurisdiction").map(str::to_string);
    if let Some(place) = a.str("at") {
        let starmap = ctx.json("game-starmap")?;
        let Some(p) = find_place(&starmap, place) else {
            return tool_err(format!("no place matches {place:?}"));
        };
        out.insert(
            "place".into(),
            json!(s(p, "displayName").or_else(|| s(p, "name"))),
        );
        if let Some(m) = place_map(ctx, p) {
            out.insert("map".into(), json!(m));
        }
        match jurisdiction_at(&starmap, p) {
            Some(j) => juris = Some(j),
            None => {
                out.insert(
                    "jurisdiction".into(),
                    json!("none recorded for this place or its parents"),
                );
            }
        }
    }
    if let Some(q) = juris {
        let w = words(&q);
        let hit = jurisdictions
            .iter()
            .find(|j| s(j, "name").is_some_and(|n| n.eq_ignore_ascii_case(&q)))
            .or_else(|| {
                jurisdictions.iter().find(|j| {
                    all_words(
                        &format!(
                            "{} {}",
                            s(j, "displayName").unwrap_or_default(),
                            s(j, "name").unwrap_or_default()
                        ),
                        &w,
                    )
                })
            });
        let Some(j) = hit else {
            return tool_err(format!("no jurisdiction matches {q:?}"));
        };
        let local: Vec<Value> = arr(j, "crimes")
            .iter()
            .filter_map(|c| c.get("crime").and_then(Value::as_str))
            .map(|n| {
                crimes
                    .iter()
                    .find(|c| s(c, "name").as_deref() == Some(n))
                    .and_then(|c| c.get("displayName").cloned())
                    .unwrap_or_else(|| json!(n))
            })
            .collect();
        let substances: Vec<Value> = substance_classes(j)
            .map(|(class, c)| compact(&json!({"class": class, "commodities": c.get("commodities"), "maxPossessionScu": c.get("maxPossessionScu")}), 0))
            .collect();
        out.insert(
            "jurisdiction".into(),
            compact(
                &json!({
                    "name": j.get("displayName").or_else(|| j.get("name")),
                    "parent": j.get("parent"),
                    "respectsParentLaws": j.get("respectsParentLaws"),
                    "prison": j.get("isPrison"),
                    "baseFine": j.get("baseFine"),
                    "maxStolenGoodsScu": j.get("maxStolenGoodsPossessionScu"),
                    "localCrimes": local,
                    "prohibitedGoods": j.get("prohibitedGoods"),
                    "controlledSubstances": substances,
                }),
                0,
            ),
        );
    }
    if out.is_empty() {
        let names: Vec<Value> = jurisdictions
            .iter()
            .map(|j| json!(j.get("displayName").or_else(|| j.get("name"))))
            .collect();
        out.insert("jurisdictions".into(), json!(names));
        out.insert("crimeCount".into(), json!(crimes.len()));
        out.insert(
            "hint".into(),
            json!("ask with crime, jurisdiction or at (a place)"),
        );
    }
    out.insert(
        "note".into(),
        json!("the records give no fine formula: baseFine is the jurisdiction's, escalatedFineMultiplier the crime's late-payment escalation. lifetime, coolOff and earlyPaymentPeriod carry no unit (168 fits hours). localCrimes: crimes this jurisdiction lists itself; with respectsParentLaws its parent's laws apply too. controlledSubstances: the class letter is the list's position, not named in the record. goods: jurisdictions whose own lists name it; one that respects its parent's laws also follows the parent's list"),
    );
    Ok(with_header(ctx, Value::Object(out)))
}

// --- refining ---------------------------------------------------------------------------

pub(super) fn refine(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let r = ctx.json("game-refining")?;
    let mut methods: Vec<Value> = arr(&r, "processes")
        .iter()
        .map(|p| {
            let rt = p.get("ratings").cloned().unwrap_or_default();
            compact(
                &json!({
                    "method": p.get("displayName").or_else(|| p.get("name")),
                    "yield": rt.get("yield"),
                    "cost": rt.get("cost"),
                    "speed": rt.get("speed"),
                    "ranks": {"yield": rt.get("yieldRank"), "cost": rt.get("costRank"), "speed": rt.get("speedRank")},
                }),
                0,
            )
        })
        .collect();
    if let Some(m) = a.str("method") {
        let w = words(m);
        methods.retain(|x| all_words(x["method"].as_str().unwrap_or_default(), &w));
    }
    // Best yield first.
    methods.sort_by(|x, y| {
        let k = |v: &Value| {
            v.pointer("/ranks/yield")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        k(y).total_cmp(&k(x))
    });
    let mut out = json!({"methods": methods});
    if let Some(ore) = a.str("ore") {
        let w = words(ore);
        let rows: Vec<Value> = arr(&r, "refinables")
            .iter()
            .filter(|x| {
                all_words(
                    &format!(
                        "{} {} {} {}",
                        s(x, "raw").unwrap_or_default(),
                        s(x, "rawDisplayName").unwrap_or_default(),
                        s(x, "refined").unwrap_or_default(),
                        s(x, "refinedDisplayName").unwrap_or_default()
                    ),
                    &w,
                )
            })
            .map(|x| {
                compact(
                    &json!({
                        "raw": x.get("rawDisplayName").or_else(|| x.get("raw")),
                        "refined": x.get("refinedDisplayName").or_else(|| x.get("refined")),
                        "group": x.get("group"),
                        "densityRaw": x.get("rawDensityGramsPerCc"),
                        "densityRefined": x.get("refinedDensityGramsPerCc"),
                    }),
                    0,
                )
            })
            .collect();
        out["ores"] = json!(rows);
    }
    out["settings"] = r.get("settings").cloned().unwrap_or_default();
    out["workload"] = json!(
        arr(&r, "workloadTiers")
            .iter()
            .map(|t| compact(t, 0))
            .collect::<Vec<_>>()
    );
    out["note"] = json!(
        "ratings and ranks as the game states them (higher rank = more of it); the records hold no yield percentages, prices or durations, and do not say which refinery offers which method. dismantleBlacklistResources: resources the game does not give back when an item is dismantled"
    );
    Ok(with_header(ctx, out))
}

// --- travel -----------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Pos {
    x: f64,
    y: f64,
    z: f64,
}

fn pos_of(v: Option<&Value>) -> Option<Pos> {
    let v = v?;
    Some(Pos {
        x: v.get("x")?.as_f64()?,
        y: v.get("y")?.as_f64()?,
        z: v.get("z").and_then(Value::as_f64).unwrap_or(0.0),
    })
}

/// A place's system position: its own, else the nearest parent's (a surface place or a
/// station inside an orbit carries only a local offset). The second value names the parent
/// used.
fn place_pos(starmap: &Value, place: &Value) -> Option<(Pos, Option<String>)> {
    let by_record: HashMap<&str, &Value> = arr(starmap, "locations")
        .iter()
        .filter_map(|l| Some((l.get("recordName")?.as_str()?, l)))
        .collect();
    let mut cur = place;
    for depth in 0..12 {
        if let Some(p) = pos_of(cur.get("position")) {
            let via = (depth > 0).then(|| {
                s(cur, "displayName")
                    .or_else(|| s(cur, "name"))
                    .unwrap_or_default()
            });
            return Some((p, via));
        }
        cur = by_record.get(cur.get("parent")?.as_str()?)?;
    }
    None
}

/// Seconds to cover `d` metres at top speed `v` with acceleration `acc` up and down.
fn qt_seconds(d: f64, v: f64, acc: f64) -> f64 {
    if acc <= 0.0 || v <= 0.0 {
        return d / v.max(1.0);
    }
    if d >= v * v / acc {
        d / v + v / acc
    } else {
        2.0 * (d / acc).sqrt()
    }
}

/// A quantum drive, the ship it came with and what to say about the ship's name.
struct Drive {
    record: Value,
    ship: Option<String>,
    marks: Value,
}

/// The quantum drive a `drive` name or the ship a `ship` name carries.
/// (with the `inexact` and `alsoMatches` marks of the ship's name).
fn quantum_drive(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Option<Drive>> {
    let comps = ctx.json("game-ship-components")?;
    let drives = arr(&comps, "quantumDrives");
    if let Some(ship) = a.str("ship") {
        let mut found = find_ship(ctx, ship)?;
        let mut marks = json!({});
        found.mark(&mut marks);
        let Thing::Ship(v) = found.thing else {
            return tool_err(format!("{ship:?} is not a ship"));
        };
        let name = v
            .get("displayName")
            .or_else(|| v.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let class = v
            .pointer("/loadout/quantumDrives/0/item")
            .and_then(Value::as_str)
            .map(str::to_string);
        let Some(class) = class else {
            return tool_err(format!(
                "{} has no quantum drive in its default loadout",
                name.unwrap_or_default()
            ));
        };
        let d = drives.iter().find(|d| {
            d.get("recordName")
                .and_then(Value::as_str)
                .is_some_and(|r| {
                    r.rsplit('.')
                        .next()
                        .is_some_and(|t| t.eq_ignore_ascii_case(&class))
                })
        });
        return Ok(d.map(|d| Drive {
            record: d.clone(),
            ship: name,
            marks,
        }));
    }
    if let Some(q) = a.str("drive") {
        let w = words(q);
        let d = drives
            .iter()
            .find(|d| s(d, "name").is_some_and(|n| n.eq_ignore_ascii_case(q)))
            .or_else(|| {
                drives
                    .iter()
                    .find(|d| all_words(&s(d, "name").unwrap_or_default(), &w))
            });
        let Some(d) = d else {
            return tool_err(format!("no quantum drive matches {q:?}"));
        };
        return Ok(Some(Drive {
            record: d.clone(),
            ship: None,
            marks: json!({}),
        }));
    }
    Ok(None)
}

pub(super) fn travel(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let starmap = ctx.json("game-starmap")?;
    let mut ends = Vec::new();
    for k in ["from", "to"] {
        let q = a.need(k)?;
        let Some(p) = find_place(&starmap, q) else {
            return tool_err(format!("{k}: no place matches {q:?}"));
        };
        let Some((pos, via)) = place_pos(&starmap, p) else {
            return tool_err(format!("{k}: {q:?} has no position in the starmap"));
        };
        ends.push((p, pos, via));
    }
    let (fa, fp, fv) = &ends[0];
    let (ta, tp, tv) = &ends[1];
    let place = |p: &Value, via: &Option<String>| {
        compact(
            &json!({"name": p.get("displayName").or_else(|| p.get("name")), "system": p.get("system"), "positionOf": via, "map": place_map(ctx, p)}),
            0,
        )
    };
    let mut out = json!({"from": place(fa, fv), "to": place(ta, tv)});
    if fa.get("system") != ta.get("system") {
        out["note"] =
            json!("different systems: the trip needs a jump point, which this does not route");
        return Ok(with_header(ctx, out));
    }
    let d = ((fp.x - tp.x).powi(2) + (fp.y - tp.y).powi(2) + (fp.z - tp.z).powi(2)).sqrt();
    out["distance"] = json!({"km": (d / 1000.0).round(), "gm": (d / 1e9 * 100.0).round() / 100.0});
    if let Some(Drive {
        record: drive,
        ship,
        marks,
    }) = quantum_drive(ctx, a)?
    {
        if let (Some(o), Some(m)) = (out.as_object_mut(), marks.as_object()) {
            o.extend(m.clone());
        }
        let st = drive.get("stats").cloned().unwrap_or_default();
        let f = |k: &str| st.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (v, acc, spool) = (f("driveSpeed"), f("stageOneAccelRate"), f("spoolUpTime"));
        let t = qt_seconds(d, v, acc) + spool;
        out["quantum"] = compact(
            &json!({
                "drive": drive.get("name"),
                "ship": ship,
                "speedKmS": (v / 1000.0).round(),
                "spoolSeconds": spool,
                "seconds": t.round(),
                "cooldownSeconds": st.get("cooldownTime"),
                "fuelRequirement": st.get("quantumFuelRequirement"),
            }),
            0,
        );
    }
    out["note"] = json!(
        "straight-line distance between system positions; a surface place or a station without its own position uses its parent's (positionOf), so the figure is off by up to that body's size. Quantum time is an estimate: top speed with stage-one acceleration up and down plus spool, no routing around planets, no calibration. The fuel requirement is the drive's own figure; the records do not give its unit"
    );
    Ok(with_header(ctx, out))
}

// --- cargo ------------------------------------------------------------------------------

pub(super) fn cargo(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let rules = ctx.json("game-cargo").ok();
    let loading = rules.as_ref().and_then(|r| r.get("loading").cloned());
    if let Some(ship) = a.str("ship") {
        let mut found = find_ship(ctx, ship)?;
        let mut marks = json!({});
        found.mark(&mut marks);
        let Thing::Ship(v) = found.thing else {
            return tool_err(format!("{ship:?} is not a ship"));
        };
        let grids: Vec<Value> = v
            .pointer("/loadout/cargoGrids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|g| {
                compact(
                    &json!({"grid": g.get("item"), "size": g.get("size"), "count": g.get("count")}),
                    0,
                )
            })
            .collect();
        let mut out = json!({
            "ship": v.get("displayName").or_else(|| v.get("name")),
            "cargoScu": v.pointer("/totals/cargoScu"),
            "grids": grids,
            "loading": loading,
        });
        if let (Some(o), Some(m)) = (out.as_object_mut(), marks.as_object()) {
            o.extend(m.clone());
        }
        return Ok(with_header(ctx, out));
    }
    let min = a.0.get("min_scu").and_then(Value::as_f64).unwrap_or(1.0);
    let ships = super::ships(ctx)?;
    let mut rows: Vec<(f64, Value)> = arr(&ships, "vehicles")
        .iter()
        .filter_map(|v| {
            let scu = v.pointer("/totals/cargoScu")?.as_f64()?;
            (scu >= min).then(|| (scu, json!({"ship": v.get("displayName").or_else(|| v.get("name")), "cargoScu": scu})))
        })
        .collect();
    rows.sort_by(|x, y| y.0.total_cmp(&x.0));
    // Variants that share a name and a capacity are one row.
    rows.dedup_by(|x, y| x.0 == y.0 && x.1["ship"] == y.1["ship"]);
    let rows: Vec<Value> = rows.into_iter().map(|(_, v)| v).collect();
    Ok(with_header(
        ctx,
        json!({"ships": page(&rows, a)?, "minScu": min, "loading": loading,
               "note": "loading: the game's cargo timing rules (box sizes in SCU, times without a stated unit, seconds by their size)"}),
    ))
}

// --- rules ------------------------------------------------------------------------------

/// The global rule blocks: `(topic, dataset, keys)`.
const RULES: &[(&str, &str, &[&str])] = &[
    ("salvage", "game-salvage", &["structural", "repairBeam"]),
    ("quantum", "game-quantum", &["rules"]),
    ("cargo", "game-cargo", &["loading"]),
    ("refining", "game-refining", &["settings", "workloadTiers"]),
];

pub(super) fn rules(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let topic = a.need("topic")?.to_lowercase();
    let Some((t, ds, keys)) = RULES.iter().find(|(t, ..)| *t == topic) else {
        return tool_err(format!(
            "unknown topic {topic:?}; one of {}",
            RULES
                .iter()
                .map(|(t, ..)| *t)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    let data = ctx.json(ds)?;
    let mut out = Map::new();
    out.insert("topic".into(), json!(t));
    for k in *keys {
        if let Some(v) = data.get(*k) {
            out.insert((*k).to_string(), v.clone());
        }
    }
    out.insert("note".into(), json!("the game's global settings for this topic, as the records state them; units are not given unless a key names one"));
    Ok(with_header(ctx, Value::Object(out)))
}

// --- labs map links -----------------------------------------------------------------------

pub(super) use starorg_core::lab::{MapView, map as labs_map};

/// A starmap place's map link (its own record; a surface place opens its body's surface).
fn place_map(ctx: &Ctx<'_>, p: &Value) -> Option<String> {
    let kind = s(p, "type").unwrap_or_default().to_ascii_lowercase();
    labs_map(
        &ctx.ch.name,
        &MapView {
            system: p.get("system").and_then(Value::as_str),
            place: p.get("recordName").and_then(Value::as_str),
            surface: kind == "planet" || kind == "moon",
            ..MapView::default()
        },
    )
}

// --- app links --------------------------------------------------------------------------

/// Screens a `starorg-codex://open/<screen>?q=` link opens in the StarOrg Codex app.
pub(super) const APP_SCREENS: &[&str] = &[
    "blueprints",
    "mining",
    "commodities",
    "loot",
    "wikelo",
    "shops",
    "missions",
];

/// Most characters of a search the app takes from a link.
const APP_QUERY_MAX: usize = 200;

/// `starorg-codex://open/<screen>?q=<text>`: opens the app on that screen with its search
/// filled. Only navigates. None for an unknown screen or an empty search.
pub(super) fn app_link(screen: &str, q: &str) -> Option<String> {
    let q: String = q
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(APP_QUERY_MAX)
        .collect();
    if q.is_empty() || !APP_SCREENS.contains(&screen) {
        return None;
    }
    let mut enc = String::with_capacity(q.len() * 3);
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    Some(format!("starorg-codex://open/{screen}?q={enc}"))
}

// --- planets ----------------------------------------------------------------------------

/// `plant_sunset_berry` / `scrap_compboard` / `heart_of_woods` -> `Sunset Berry` /
/// `Compboard` / `Heart Of Woods`.
fn spawn_label(raw: &str) -> String {
    let mut t = raw;
    for p in ["harvestable_base_", "harvestable_", "plant_", "scrap_"] {
        if let Some(rest) = t.strip_prefix(p) {
            t = rest;
            break;
        }
    }
    t.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One spawn entry as a short row: a rock by its deposit, else the harvestable by name.
fn spawn_row(e: &Value) -> Value {
    if e.get("rock").and_then(Value::as_str).is_some() {
        // A deposit name the string table did not resolve reads from the harvestable id.
        let rock = s(e, "deposit")
            .filter(|d| !d.starts_with('@'))
            .or_else(|| s(e, "harvestable").map(|h| spawn_label(&h)))
            .or_else(|| s(e, "rock"));
        compact(
            &json!({
                "rock": rock,
                "tier": e.get("tier"),
                "kind": e.get("kind"),
                "signature": e.get("signature"),
                "density": e.get("density"),
                "share": e.get("spawnShare"),
            }),
            0,
        )
    } else {
        let name = e
            .get("harvestable")
            .and_then(Value::as_str)
            .unwrap_or_default();
        compact(
            &json!({
                "pickup": spawn_label(name),
                "scrap": name.to_ascii_lowercase().starts_with("scrap_").then_some(true),
                "density": e.get("density"),
                "share": e.get("spawnShare"),
            }),
            0,
        )
    }
}

/// A spawn-table group: name, its probability, entries with their share.
type SpawnGroup = (String, Option<Value>, Vec<(f64, Value)>);

/// Most entries a spawn group lists before the rest are only counted.
const MAX_GROUP_ENTRIES: usize = 10;

pub(super) fn planet(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let q = a.need("body")?;
    let w = words(q);
    let bodies = ctx.json("game-bodies").ok();
    let spawns = ctx.json("game-mining-spawns")?;
    let locs = arr(&spawns, "locations");
    let body_rows = bodies.as_deref().map_or(&[][..], |b| arr(b, "bodies"));
    let typed = ctx.mining_spawns()?;
    let lname = |l: &Value| {
        spawn_place(
            &typed,
            &s(l, "key").unwrap_or_default(),
            s(l, "body").as_deref(),
        )
    };
    let exact = |n: &str| n.eq_ignore_ascii_case(q.trim());
    let loc = locs
        .iter()
        .find(|l| exact(&lname(l)) || s(l, "key").is_some_and(|k| exact(&k)))
        .or_else(|| {
            locs.iter()
                .filter(|l| {
                    all_words(
                        &format!("{} {}", lname(l), s(l, "key").unwrap_or_default()),
                        &w,
                    )
                })
                .min_by_key(|l| lname(l).len())
        });
    let body = body_rows
        .iter()
        .find(|b| {
            loc.and_then(|l| s(l, "key"))
                .is_some_and(|k| s(b, "key").is_some_and(|bk| bk.eq_ignore_ascii_case(&k)))
                || s(b, "name").is_some_and(|n| exact(&n))
        })
        .or_else(|| {
            body_rows
                .iter()
                .find(|b| all_words(&s(b, "name").unwrap_or_default(), &w))
        });
    if loc.is_none() && body.is_none() {
        let mut names: Vec<String> = locs.iter().map(lname).collect();
        names.sort();
        names.dedup();
        return tool_err(format!(
            "no body or belt matches {q:?}; known: {}",
            names.join(", ")
        ));
    }
    let mut out = Map::new();
    if let Some(b) = body {
        let at = b.get("atmosphere").cloned().unwrap_or_default();
        let comp: Vec<Value> = arr(&at, "composition")
            .iter()
            .take(4)
            .map(|g| json!({"gas": g.get("gas"), "share": g.get("share")}))
            .collect();
        out.insert(
            "body".into(),
            compact(
                &json!({
                    "name": b.get("name"),
                    "system": b.get("system"),
                    "type": b.get("type"),
                    "radiusKm": b.get("radius").and_then(Value::as_f64).map(|r| (r / 1000.0).round()),
                    "gravity": b.get("gravity").and_then(Value::as_f64).map(f64::abs),
                    "dayHours": b.get("rotationHours"),
                    "atmosphere": (!at.is_null()).then(|| json!({
                        "pressureAtm": at.get("pressure"),
                        "temperatureC": at.get("temperature").and_then(Value::as_f64).map(|k| ((k - 273.15) * 10.0).round() / 10.0),
                        "humidity": at.get("humidity"),
                        "composition": comp,
                    })),
                    "weather": b.get("weather"),
                }),
                0,
            ),
        );
    }
    if let Some(l) = loc {
        // Several presets read alike ("Lagrange points"): the key tells them apart.
        let place = lname(l);
        out.insert(
            "spawnLocation".into(),
            json!(match s(l, "key").filter(|_| s(l, "body").is_none()) {
                Some(key) => format!("{place} ({key})"),
                None => place,
            }),
        );
        let ground_q = a.str("ground").map(words);
        let entries = arr(l, "entries");
        if s(l, "source").as_deref() == Some("planetFile") {
            // Ground layer -> what spawns on it.
            let mut grounds: Vec<(String, Vec<Value>, Vec<Value>)> = Vec::new();
            for e in entries {
                let g = s(e, "ground").unwrap_or_else(|| "(no ground)".into());
                if ground_q.as_ref().is_some_and(|gw| !all_words(&g, gw)) {
                    continue;
                }
                let i = grounds
                    .iter()
                    .position(|(x, ..)| *x == g)
                    .unwrap_or_else(|| {
                        grounds.push((g.clone(), Vec::new(), Vec::new()));
                        grounds.len() - 1
                    });
                let row = spawn_row(e);
                if row.get("rock").is_some() {
                    if !grounds[i].1.contains(&row) {
                        grounds[i].1.push(row);
                    }
                } else if !grounds[i].2.contains(&row) {
                    grounds[i].2.push(row);
                }
            }
            let rows: Vec<Value> = grounds
                .into_iter()
                .map(|(g, rocks, picks)| {
                    let mut r = json!({"ground": g});
                    if !rocks.is_empty() {
                        r["rocks"] = json!(rocks);
                    }
                    if !picks.is_empty() {
                        r["pickups"] = json!(picks);
                    }
                    r
                })
                .collect();
            out.insert("grounds".into(), json!(rows));
        } else {
            // Spawn-table groups, largest share first.
            let mut groups: Vec<SpawnGroup> = Vec::new();
            for e in entries {
                let g = s(e, "group").unwrap_or_else(|| "(no group)".into());
                if ground_q.as_ref().is_some_and(|gw| !all_words(&g, gw)) {
                    continue;
                }
                let i = groups
                    .iter()
                    .position(|(x, ..)| *x == g)
                    .unwrap_or_else(|| {
                        groups.push((g.clone(), e.get("groupProbability").cloned(), Vec::new()));
                        groups.len() - 1
                    });
                let share = e.get("spawnShare").and_then(Value::as_f64).unwrap_or(0.0);
                groups[i].2.push((share, spawn_row(e)));
            }
            let rows: Vec<Value> = groups
                .into_iter()
                .map(|(g, p, mut list)| {
                    list.sort_by(|x, y| y.0.total_cmp(&x.0));
                    let more = list.len().saturating_sub(MAX_GROUP_ENTRIES);
                    let mut r = json!({"group": g, "probability": p,
                        "entries": list.into_iter().take(MAX_GROUP_ENTRIES).map(|(_, v)| v).collect::<Vec<_>>()});
                    if more > 0 {
                        r["more"] = json!(more);
                    }
                    compact(&r, 0)
                })
                .collect();
            out.insert("spawnGroups".into(), json!(rows));
        }
    }
    let record = body
        .and_then(|b| s(b, "starmapRecord"))
        .or_else(|| loc.and_then(|l| s(l, "starmapRecord")));
    let system = body.and_then(|b| s(b, "system")).or_else(|| {
        loc.and_then(|l| {
            crate::hints::system_name(s(l, "system").as_deref(), &s(l, "key").unwrap_or_default())
        })
    });
    let kind = body
        .and_then(|b| s(b, "type"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if let Some(name) = body.and_then(|b| s(b, "name")).or_else(|| loc.map(lname))
        && let Some(l) = app_link("mining", &name)
    {
        out.insert("app".into(), json!(l));
    }
    if let Some(m) = labs_map(
        &ctx.ch.name,
        &MapView {
            system: system.as_deref(),
            place: record.as_deref(),
            surface: kind == "planet" || kind == "moon",
            ..MapView::default()
        },
    ) {
        out.insert("map".into(), json!(m));
    }
    out.insert(
        "note".into(),
        json!("grounds: a planet file's terrain and ecosystem layers (what the game paints the surface with; the nearest thing to biomes in the data) and what spawns on each: rocks for mining (deposit, tier, scan signature) and pickups picked by hand; density as the file states it (no unit). spawnGroups: a body or belt without a planet file rolls these instead; probability is the group's, share each entry's weight within the data. No creature or NPC spawns are extracted. Temperature and pressure are at altitude 0"),
    );
    Ok(with_header(ctx, Value::Object(out)))
}

// --- surface sites ------------------------------------------------------------------------

/// What `site` says about its full answer.
const SITE_NOTE: &str = "From StarOrg Lab's map data (`source`), baked into this server, not read from this computer's Data.p4k: names, positions and loot are of that LIVE build and can differ in another build or channel (`game`: the build of the channel asked on this computer, and whether it is the data's). kind and size: the site's category and template size. region: the sector of the planet, with the biome word of its template; cluster: the settlement group it belongs to. position: latitude and longitude in signed degrees (north and east positive) and as the map prints them (latLong), altitude over the body's mean radius. heldBy: the faction that holds it and its default reaction to players (`hostile`: that reaction, which the mission filters test; whether a given guard shoots is up to the game). plan: the site's tiles counted by kind and nominal size (the files give no outlines). loot: spawn slots in the site's files, not a promise that a slot is filled (the server decides that). componentSlots: each slot holds one ship component of its pool; perSlot is the chance one slot holds that component, atLeastOne the chance that at least one of the pool's slots does (each slot drawn on its own). other: the remaining slots by what they are; `filled` is the chance a slot is filled, an item's `chance` is per filled slot, and `kinds` are what a container rolls from, without odds (rarity and faction filters apply on top). Chances are 0 to 1. missions: board contracts whose location rules fit this site (`byGiver` counts them all, `rows` lists the first), `scope` how far from the board they look, `variants` how many contracts share the title; a board picks one of all the sites that fit, so a contract does not promise this one. id: the map's site id of this bake only (most change with a game update); map opens the Lab map on the site";

/// `site`: one surface site in full, or the sites that match to pick from.
pub(super) fn site(store: &crate::store::Store, a: &Args<'_>) -> ToolResult<Value> {
    use crate::sites::{self, DATA, Filter};
    let d = &*DATA;
    let q = a.need("query")?;
    let kind = match a.str("kind") {
        None => None,
        Some(k) => Some(sites::category(k).ok_or_else(|| {
            crate::store::ToolError(format!(
                "kind {k:?} is no site kind; one of {}",
                sites::CATEGORIES
                    .iter()
                    .map(|c| c.2.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?),
    };
    if let Some(b) = a.str("body")
        && sites::bodies_named(d, b).is_empty()
    {
        let names: Vec<&str> = d.bodies.iter().map(|b| b.name.as_str()).collect();
        return tool_err(format!(
            "no body {b:?} has sites in the Lab's data; bodies: {}",
            names.join(", ")
        ));
    }
    let mut systems: Vec<&str> = d.bodies.iter().map(|b| b.system.as_str()).collect();
    systems.sort_unstable();
    systems.dedup();
    if let Some(s) = a.str("system")
        && !systems.iter().any(|x| x.eq_ignore_ascii_case(s))
    {
        return tool_err(format!(
            "no system {s:?} has sites in the Lab's data; systems: {}",
            systems.join(", ")
        ));
    }
    let filter = Filter {
        body: a.str("body"),
        system: a.str("system"),
        kind,
    };
    let found = sites::find(d, q, &filter);
    let hits = found.hits;
    // The channel asked (or the default one), to say how its build compares. The tool needs no
    // install: a channel this computer lacks only leaves `game` out.
    let game = match a.str("channel") {
        Some(c) => store.channel(Some(c)).ok(),
        None => store.default_channel(),
    };
    let mut out = Map::new();
    match hits.as_slice() {
        [] => {
            let narrowed = [
                ("body", filter.body),
                ("system", filter.system),
                ("kind", a.str("kind")),
            ]
            .iter()
            .filter_map(|(k, v)| v.map(|v| format!("{k} {v:?}")))
            .collect::<Vec<_>>();
            return tool_err(format!(
                "no site matches {q:?}{}; sites go by the names the Lab map gives them (\"Liberated Stronghold Sigma\", \"Rock cave\"), or by their map id",
                if narrowed.is_empty() {
                    String::new()
                } else {
                    format!(" with {}", narrowed.join(", "))
                }
            ));
        }
        [(b, s)] => {
            let rec = sites::record(d, b, s);
            let with_loot = rec.get("loot").is_some() || rec.get("missions").is_some();
            out.insert("site".into(), rec);
            if found.also_by_words > 0 {
                out.insert("alsoByWords".into(), json!(found.also_by_words));
            }
            out.insert("source".into(), sites::source(d, with_loot));
            if let Some(gap) = sites::loot_gap(d, b, s) {
                out.insert("lootNote".into(), json!(gap));
            }
            let note = if found.also_by_words > 0 {
                format!(
                    "{SITE_NOTE}. alsoByWords: this site has exactly the name asked, and that many other sites hold its words in their names (ask with more words, or with body or kind, for a list)"
                )
            } else {
                SITE_NOTE.to_string()
            };
            out.insert("note".into(), json!(note));
        }
        many => {
            let rows: Vec<Value> = many.iter().map(|(b, s)| sites::row(b, s)).collect();
            out.insert("matches".into(), page(&rows, a)?);
            out.insert("source".into(), sites::source(d, false));
            out.insert("note".into(), json!("several sites match: ask again with one's `id` (or narrow with body, system or kind) for the site in full. Sites named exactly as asked come first. Names without one of their own (\"Rock cave\", \"Bunker\") repeat across a body; latLong (latitude and longitude as the map prints them) tells them apart, and so do region and cluster where the data has them. From StarOrg Lab's baked map data, not this computer's Data.p4k"));
        }
    }
    if let Some(ch) = game {
        let mut g = json!({"channel": ch.name, "build": ch.build});
        if let Some(b) = &ch.build {
            g["sameAsSitesBuild"] = json!(*b == d.sites_build);
            if out.get("source").and_then(|s| s.get("lootBuild")).is_some() {
                g["sameAsLootBuild"] = json!(*b == d.loot_build);
            }
        }
        out.insert("game".into(), g);
    }
    Ok(Value::Object(out))
}

// --- voice guide --------------------------------------------------------------------------

/// The lists `voice_guide` answers, in order.
pub(super) const VOICE_KINDS: &[&str] = &[
    "ores",
    "harvestables",
    "systems",
    "bodies",
    "stations",
    "ships",
    "weapons",
    "components",
    "commodities",
    "factions",
];

/// A name a player sees: no string keys, class names, placeholders or test records.
fn player_name(n: &str) -> bool {
    let n = n.trim();
    let l = n.to_ascii_lowercase();
    n.chars().count() >= 2
        && !n.starts_with('@')
        && !n.contains(['_', '<', '>', '[', ']', '{', '}', '~', '$'])
        && !l.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
            matches!(
                w,
                "test" | "tbd" | "placeholder" | "ph" | "debug" | "deprecated" | "unused"
            )
        })
        && !l.contains("placeholder")
}

/// A skin folded into its base: `Vendetta "Snow Camo" HMG` -> `Vendetta HMG`.
fn base_name(n: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    for c in n.chars() {
        match c {
            '"' | '\u{201c}' | '\u{201d}' => quoted = !quoted,
            _ if !quoted => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Sorted, case-insensitively unique player names.
fn name_list<I: IntoIterator<Item = String>>(it: I) -> Vec<String> {
    let mut v: Vec<String> = it
        .into_iter()
        .map(|n| base_name(&n))
        .filter(|n| player_name(n))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// `Nyx I` -> `Nyx One`: Roman numerals II..XII as words, and I as the last word.
fn spoken_form(n: &str) -> Option<String> {
    const R: [(&str, &str); 12] = [
        ("I", "One"),
        ("II", "Two"),
        ("III", "Three"),
        ("IV", "Four"),
        ("V", "Five"),
        ("VI", "Six"),
        ("VII", "Seven"),
        ("VIII", "Eight"),
        ("IX", "Nine"),
        ("X", "Ten"),
        ("XI", "Eleven"),
        ("XII", "Twelve"),
    ];
    let words: Vec<&str> = n.split(' ').collect();
    let last = words.len().saturating_sub(1);
    let mut changed = false;
    let out: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(i, w)| match R.iter().find(|(r, _)| r == w) {
            Some(&(r, say)) if i > 0 && (r != "I" || i == last) => {
                changed = true;
                say
            }
            _ => *w,
        })
        .collect();
    changed.then(|| out.join(" "))
}

pub(super) fn voice_guide(ctx: &Ctx<'_>, a: &Args<'_>) -> ToolResult<Value> {
    let want: Vec<String> = match a.0.get("kinds") {
        Some(Value::Array(k)) => k
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_lowercase)
            .collect(),
        Some(_) => return tool_err("kinds is a list, e.g. [\"ores\", \"bodies\"]"),
        None => VOICE_KINDS.iter().map(|k| k.to_string()).collect(),
    };
    if let Some(bad) = want.iter().find(|k| !VOICE_KINDS.contains(&k.as_str())) {
        return tool_err(format!(
            "no list {bad:?}; lists: {}",
            VOICE_KINDS.join(", ")
        ));
    }
    let limit = a.0.get("limit").and_then(Value::as_u64).map(|n| n as usize);
    let cut = |v: Vec<Value>| -> Value {
        let n = v.len();
        match limit {
            Some(l) if l < n => json!(v.into_iter().take(l).collect::<Vec<_>>()),
            _ => json!(v),
        }
    };
    let strs = |v: Vec<String>| v.into_iter().map(Value::String).collect::<Vec<_>>();
    let items = || ctx.items();
    let starmap = || ctx.json("game-starmap");
    let mut names = Map::new();
    let mut spoken: Vec<Value> = Vec::new();
    let say = |n: &str, spoken: &mut Vec<Value>| {
        if let Some(s) = spoken_form(n)
            && !spoken.iter().any(|x| x["written"] == n)
        {
            spoken.push(json!({"written": n, "say": s}));
        }
    };
    for k in &want {
        let list: Vec<Value> = match k.as_str() {
            "ores" => {
                use starorg_gamedata::query::fuzzy::edit_distance;
                use starorg_gamedata::query::mined::{ore_core, ore_names};
                let spawns = ctx.mining_spawns()?;
                // The game's own name for an ore is its commodity's ("Aluminum",
                // "Carinite (Pure)"); the element's spelling can differ by a letter.
                let shown: Vec<(String, String)> = ctx
                    .json("game-commodities")
                    .ok()
                    .map(|c| {
                        arr(&c, "resources")
                            .iter()
                            .filter_map(|r| s(r, "displayName"))
                            .map(|d| {
                                let d = d.trim_end_matches(" (Ore)").trim_end_matches(" (Raw)");
                                (ore_core(d), d.to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let mut v: Vec<(String, Value)> = ore_names(&spawns)
                    .into_iter()
                    .filter_map(|(n, _, kinds)| {
                        let core = ore_core(&n);
                        let name = shown
                            .iter()
                            .find(|(c, _)| *c == core)
                            .or_else(|| {
                                shown.iter().find(|(c, _)| {
                                    core.len() >= 6 && edit_distance(c, &core, Some(1)) <= 1
                                })
                            })
                            .map_or(n, |(_, d)| d.clone());
                        player_name(&name)
                            .then(|| (name.clone(), json!({"name": name, "kind": kinds})))
                    })
                    .collect();
                v.sort_by_key(|(n, _)| n.to_lowercase());
                v.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
                v.into_iter().map(|(_, r)| r).collect()
            }
            "harvestables" => {
                let it = items()?;
                strs(name_list(
                    it.list
                        .iter()
                        .filter(|i| super::is_harvestable(i))
                        .map(|i| i.name.clone()),
                ))
            }
            "systems" | "bodies" | "stations" => {
                let sm = starmap()?;
                let types: &[&str] = match k.as_str() {
                    "systems" => &["Star"],
                    "bodies" => &["Planet", "Moon"],
                    _ => &["LandingZone", "Manmade"],
                };
                let mut rows: Vec<(String, Value)> = arr(&sm, "locations")
                    .iter()
                    .filter(|l| s(l, "type").is_some_and(|t| types.contains(&t.as_str())))
                    .filter_map(|l| {
                        let n = s(l, "displayName")?;
                        // Generic markers ("Comm Array ST1-02", "Distress Beacon") are not
                        // places anyone names by voice.
                        let generic = [
                            "Comm Array",
                            "Distress Beacon",
                            "Contested Zone",
                            "Derelict",
                            "Oxygen Dispenser",
                            "Party Member",
                            "Patrol Beacon",
                            "Orbital Relay",
                            "Downded Relay",
                            "ICC Probe",
                            "Quantum Beacon",
                            "Reach Target",
                            "Refuel Request",
                            "Rendezvous Beacon",
                            "Salvage",
                            "Turret",
                        ];
                        if !player_name(&n) || generic.iter().any(|g| n.starts_with(g)) {
                            return None;
                        }
                        let row = if k == "bodies" {
                            json!({"name": n, "key": s(l, "recordName").map(|r| r.trim_start_matches("StarMapObject.").to_string())})
                        } else {
                            json!(n)
                        };
                        Some((n, row))
                    })
                    .collect();
                rows.sort_by_key(|(n, _)| n.to_lowercase());
                rows.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
                for (n, _) in &rows {
                    say(n, &mut spoken);
                }
                rows.into_iter().map(|(_, r)| r).collect()
            }
            "ships" => {
                let sh = super::ships(ctx)?;
                let v = name_list(
                    arr(&sh, "vehicles")
                        .iter()
                        .filter_map(|v| s(v, "displayName").or_else(|| s(v, "name"))),
                );
                for n in &v {
                    say(n, &mut spoken);
                }
                strs(v)
            }
            "weapons" | "components" => {
                let it = items()?;
                let types: &[&str] = if k == "weapons" {
                    &["WeaponPersonal"]
                } else {
                    &[
                        "Cooler",
                        "PowerPlant",
                        "QuantumDrive",
                        "Shield",
                        "Radar",
                        "MiningModifier",
                    ]
                };
                let mut v: Vec<String> = it
                    .list
                    .iter()
                    .filter(|i| i.is_template != Some(true))
                    .filter(|i| i.ty.as_deref().is_some_and(|t| types.contains(&t)))
                    .map(|i| i.name.clone())
                    .collect();
                if k == "weapons"
                    && let Ok(w) = ctx.json("game-weapons")
                {
                    v.extend(arr(&w, "shipWeapons").iter().filter_map(|x| s(x, "name")));
                }
                strs(name_list(v))
            }
            "commodities" => {
                let c = ctx.json("game-commodities")?;
                strs(name_list(
                    arr(&c, "resources")
                        .iter()
                        .filter_map(|r| s(r, "displayName"))
                        .filter(|n| !n.ends_with(" (Ore)") && !n.ends_with(" (Raw)")),
                ))
            }
            "factions" => {
                let c = ctx.json("game-contracts")?;
                strs(name_list(
                    arr(&c, "contracts")
                        .iter()
                        .filter_map(|x| s(x, "contractor")),
                ))
            }
            _ => Vec::new(),
        };
        names.insert(k.clone(), cut(list));
    }
    let mut out = json!({
        "names": names,
        "order": "alphabetical in every list: the data gives no basis for most-used first",
        "note": "player-facing names as the other tools take them (ores as where_mined takes them); skins folded into the base name; test records, string keys and class names left out",
    });
    if !spoken.is_empty() {
        out["spoken"] = json!(spoken);
    }
    Ok(with_header(ctx, out))
}

// --- ship and vehicle sellers --------------------------------------------------------------

/// The UEX vehicle price file `mcp --online` keeps beside the item prices.
pub(super) const VEHICLE_FILE: &str = "uex-vehicle-prices.json";

const NO_VEHICLE_SHOPS: &str = "no ship or vehicle shop data here: it is UEX's vehicle price list, which `mcp --online` downloads; a missing seller does not mean nothing sells it";

/// Lower-case words of a name or class key (`ARGO_ATLS_GEO` reads as `argo atls geo`).
fn name_words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace(['_', '-'], " ")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// `long` is `short`, or `short` after one leading word (a maker: "Drake Cutlass Black",
/// "ARGO_ATLS_GEO"). Not one more word at the end: "Cutlass Black Plushie" is an item.
fn maker_and(long: &[String], short: &[String]) -> bool {
    !short.is_empty() && (long == short || long.get(1..) == Some(short))
}

/// The vehicle of `names` that `q` names, with or without its maker.
fn vehicle_named<'n>(q: &str, names: impl Iterator<Item = &'n str>) -> Option<&'n str> {
    let qw = name_words(q);
    names
        .filter(|n| maker_and(&qw, &name_words(n)))
        .max_by_key(|n| name_words(n).len())
}

/// A game ship or vehicle that `q` names, the other way round: the game's names carry the
/// maker ("Drake Cutlass Black"), so `q` may leave one word out.
fn game_vehicle_named(ctx: &Ctx<'_>, q: &str) -> Option<String> {
    let ships = ctx.json("game-ships").ok()?;
    let qw = name_words(q);
    arr(&ships, "vehicles")
        .iter()
        .filter_map(|v| s(v, "name"))
        .find(|n| maker_and(&name_words(n), &qw))
}

/// Most ships [`vehicles_like`] names.
const MAX_VEHICLES_LIKE: usize = 8;

/// Ships and vehicles whose name holds every word of `q` without being it: "Cutlass" names
/// four ships and as many plushies, and the item list alone would answer with the plushies.
pub(super) fn vehicles_like(ctx: &Ctx<'_>, q: &str) -> Option<Value> {
    let w = tokens(q);
    if w.is_empty() {
        return None;
    }
    let mut names: Vec<String> = match ctx.store.uex(VEHICLE_FILE) {
        Some(f) => ["purchases", "rentals"]
            .iter()
            .flat_map(|k| arr(&f, k).to_vec())
            .filter_map(|r| s(&r, "vehicle_name"))
            .collect(),
        None => arr(&*ctx.json("game-ships").ok()?, "vehicles")
            .iter()
            .filter_map(|v| s(v, "displayName").or_else(|| s(v, "name")))
            .collect(),
    };
    names.retain(|n| {
        let have = tokens(n);
        w.iter().all(|x| have.contains(x))
    });
    names.sort();
    names.dedup();
    if names.is_empty() {
        return None;
    }
    let total = names.len();
    names.truncate(MAX_VEHICLES_LIKE);
    Some(json!({"names": names, "total": total,
        "note": "ships or vehicles whose names hold these words too; ask again with one of these names for who sells or rents it"}))
}

/// `YYYY-MM-DD` of a Unix time in seconds.
fn day_of(secs: f64) -> String {
    let days = (secs / 86_400.0).floor() as i64;
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Who sells or rents the ship or vehicle `q` names, from [`VEHICLE_FILE`]: `None` when `q`
/// names no vehicle. Rows carry the terminal, its place and the price, cheapest first; with
/// `place`, only that place's rows, plus how many and the cheapest elsewhere. Without the
/// file, a vehicle the game data knows gets a note instead of an empty list.
pub(super) fn vehicle_sellers(
    ctx: &Ctx<'_>,
    q: &str,
    place: Option<&str>,
    terminals: &[UexTerminal],
) -> Option<Value> {
    let Some(file) = ctx.store.uex(VEHICLE_FILE) else {
        let name = game_vehicle_named(ctx, q)?;
        return Some(json!({"vehicle": name, "notes": [NO_VEHICLE_SHOPS]}));
    };
    let rows_of = |k: &str| arr(&file, k).to_vec();
    let (buy, rent) = (rows_of("purchases"), rows_of("rentals"));
    let name = vehicle_named(
        q,
        buy.iter()
            .chain(&rent)
            .filter_map(|r| r.get("vehicle_name").and_then(Value::as_str)),
    )?
    .to_string();
    let side = |rows: &[Value], price: &str| -> Value {
        let mut here = Vec::new();
        let mut elsewhere: Vec<(f64, Value)> = Vec::new();
        for r in rows {
            if r.get("vehicle_name").and_then(Value::as_str) != Some(name.as_str()) {
                continue;
            }
            let Some(p) = r.get(price).and_then(Value::as_f64).filter(|p| *p > 0.0) else {
                continue;
            };
            let id = r.get("id_terminal").and_then(Value::as_f64);
            let t = terminals.iter().find(|t| t.id.is_some() && t.id == id);
            let loc = terminal_location(t, r.get("terminal_name").and_then(Value::as_str));
            let mut row = json!({"terminal": loc.terminal, "location": loc.label, "price": p});
            if let Some(d) = r.get("date_modified").and_then(Value::as_f64) {
                row["updated"] = json!(day_of(d));
            }
            if loc.live == Some(false) {
                row["notOnLive"] = json!(true);
            }
            match place {
                Some(at) if !place_matches(&loc, at) => elsewhere.push((p, row)),
                _ => here.push((p, row)),
            }
        }
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut v = json!({"shops": here.into_iter().map(|x| x.1).collect::<Vec<_>>()});
        if !elsewhere.is_empty() {
            v["shopsElsewhere"] = json!(elsewhere.len());
            elsewhere.sort_by(|a, b| a.0.total_cmp(&b.0));
            v["cheapestElsewhere"] = elsewhere.swap_remove(0).1;
        }
        v
    };
    let mut v = json!({
        "vehicle": name,
        "buy": side(&buy, "price_buy"),
        "rent": side(&rent, "price_rent"),
        "source": "UEX (player-reported), not game files",
    });
    if let Some(f) = file.get("_fetched") {
        v["fetched"] = f.clone();
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_is_named_with_or_without_its_maker() {
        let names = [
            "ATLS GEO",
            "ATLS",
            "Cutlass Black",
            "Cutlass Blue",
            "Zz Hauler",
        ];
        let pick = |q| vehicle_named(q, names.iter().copied());
        assert_eq!(pick("ATLS GEO"), Some("ATLS GEO"));
        assert_eq!(pick("ARGO_ATLS_GEO"), Some("ATLS GEO"));
        assert_eq!(pick("atls"), Some("ATLS"));
        assert_eq!(pick("Drake Cutlass Black"), Some("Cutlass Black"));
        // Part of a name, or an item that only shares a word: no vehicle.
        assert_eq!(pick("Cutlass"), None);
        assert_eq!(pick("Cutlass Black Plushie"), None);
        assert_eq!(pick("Pembroke Helmet"), None);
    }

    #[test]
    fn unix_days() {
        assert_eq!(day_of(0.0), "1970-01-01");
        assert_eq!(day_of(1_797_666_552.0), "2026-12-19");
        assert_eq!(day_of(951_782_400.0), "2000-02-29");
    }

    #[test]
    fn families_group_ranks_of_one_ladder() {
        assert_eq!(
            family("ReputationStanding_Bounty_Agent_BountyHuntersGuild"),
            family("ReputationStanding_Bounty_Applicant_BountyHuntersGuild")
        );
        assert_eq!(
            family("ReputationStanding_FactionRep_Rank1"),
            family("ReputationStanding_FactionRep_Rank6")
        );
        assert_ne!(
            family("ReputationStanding_FactionRep_Rank1"),
            family("ReputationStanding_Bounty_Agent_BountyHuntersGuild")
        );
        assert_eq!(family("Short_One"), None);
    }

    #[test]
    fn voice_names_fold_skins_and_drop_keys() {
        assert_eq!(base_name("Vendetta \"Snow Camo\" HMG"), "Vendetta HMG");
        assert!(!player_name("@item_Name"));
        assert!(!player_name("volt_ubarrel_flsh_s1"));
        assert!(!player_name("Test Rifle"));
        assert!(player_name("P8-AR Rifle"));
        assert_eq!(spoken_form("Nyx I").as_deref(), Some("Nyx One"));
        assert_eq!(spoken_form("Pyro IV").as_deref(), Some("Pyro Four"));
        assert_eq!(spoken_form("I Am"), None);
        assert_eq!(spoken_form("Hurston"), None);
    }

    #[test]
    fn app_links_encode_the_search() {
        assert_eq!(
            app_link("blueprints", " P8-AR Rifle ").as_deref(),
            Some("starorg-codex://open/blueprints?q=P8-AR%20Rifle")
        );
        assert_eq!(
            app_link("loot", "Né & co").as_deref(),
            Some("starorg-codex://open/loot?q=N%C3%A9%20%26%20co")
        );
        assert_eq!(app_link("settings", "x"), None);
        assert_eq!(app_link("loot", "  "), None);
    }

    #[test]
    fn labs_map_links_name_the_view() {
        let v = MapView {
            system: Some("Nyx"),
            place: Some("StarMapObject.Nyx1"),
            surface: true,
            ..MapView::default()
        };
        assert_eq!(
            labs_map("LIVE", &v).as_deref(),
            Some(
                "https://lab.starorg.tools/map.html?channel=live&sys=Nyx&sel=Nyx1&surf=Nyx1&tab=mining"
            )
        );
        let ore = MapView {
            ore: Some("aluminum_ore"),
            ..MapView::default()
        };
        assert_eq!(
            labs_map("PTU", &ore).as_deref(),
            Some("https://lab.starorg.tools/map.html?channel=ptu&tab=mining&ore=aluminium")
        );
        assert_eq!(labs_map("TECH-PREVIEW", &v), None);
        // A value with other characters is left out rather than escaped.
        let odd = MapView {
            place: Some("a&b=c"),
            ..MapView::default()
        };
        assert_eq!(
            labs_map("LIVE", &odd).as_deref(),
            Some("https://lab.starorg.tools/map.html?channel=live")
        );
    }

    #[test]
    fn spawn_labels_read_as_names() {
        assert_eq!(spawn_label("plant_sunset_berry"), "Sunset Berry");
        assert_eq!(spawn_label("scrap_compboard"), "Compboard");
        assert_eq!(spawn_label("heart_of_woods"), "Heart Of Woods");
    }

    #[test]
    fn quantum_time_covers_short_and_long_hops() {
        // Long: cruise plus one ramp; short: never reaches top speed.
        assert!((qt_seconds(1e10, 1e8, 1e7) - 110.0).abs() < 1e-9);
        assert!((qt_seconds(1e6, 1e8, 1e7) - 2.0 * (0.1f64).sqrt()).abs() < 1e-9);
    }
}
