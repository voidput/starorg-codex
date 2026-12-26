//! `blueprint`, `wikelo`, and what `diff` and `how_to_obtain` say of them. Every name and
//! number here is invented.

use super::*;

/// Which data the second channel gives.
#[derive(Clone, Copy, PartialEq)]
enum Ptu {
    /// A later build read by the same extractor.
    Later,
    /// The first build again, as an extractor without modifiers and contract trades wrote it.
    Older,
}

fn push(d: &mut BTreeMap<&'static str, Value>, set: &str, list: &str, rows: Value) {
    let all = d.get_mut(set).unwrap()[list].as_array_mut().unwrap();
    all.extend(rows.as_array().unwrap().iter().cloned());
}

fn data(later: bool, older: bool) -> BTreeMap<&'static str, Value> {
    let mut d = datasets(false);
    push(
        &mut d,
        "game-item-tags",
        "items",
        json!([
            {"name": "Zz Cannon", "className": "zz_cannon_01", "id": "id-zzcannon", "type": "WeaponGun", "tags": []},
            {"name": "Zz Core", "className": "zz_core_01", "id": "id-zzcore", "type": "Misc", "tags": []},
            {"name": "Zz Favor", "className": "zz_favor", "id": "id-zzfavor", "type": "Misc", "tags": []},
            {"name": "Zz Fang", "className": "zz_fang", "id": "id-zzfang", "type": "Misc", "tags": []},
            {"name": "Zz Fang Glowing", "className": "zz_fang_glow", "id": "id-zzfangg", "type": "Misc", "tags": []},
            {"name": "Zz Favor Blue", "className": "zz_favor_blue", "id": "id-zzfavorb", "type": "Misc", "tags": []}
        ]),
    );
    push(
        &mut d,
        "game-item-sources",
        "contractAwards",
        json!([{"generator": "TheCollector", "contract": "ZzTrade_Cannon", "item": "zz_cannon_01", "amount": 1}]),
    );
    let sources: Vec<Value> = (0..12)
        .map(|i| {
            json!({"mission": "Zz Job at ~mission(Location) now", "contract": format!("ZzJob_{i:02}"), "generator": "Zz_Gen",
                "pool": "BP_ZZ_POOL", "chance": if later && i == 0 { 0.5 } else { 1.0 }, "weight": 1, "poolWeight": 4})
        })
        .collect();
    let mut shell = json!({"kind": "choice", "count": 1, "label": "Shell:", "slot": "SHELL",
        "modifiers": [
            {"property": "gpp_zz_heat", "kind": "factor", "ranges": [
                {"startQuality": 0, "endQuality": 500, "atStart": 0.8, "atEnd": 1.0},
                {"startQuality": 501, "endQuality": 900, "atStart": 1.0, "atEnd": if later { 1.3 } else { 1.2 }}]},
            {"property": "gpp_zz_step", "kind": "additive", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 1, "atEnd": 1}]},
            {"property": "gpp_zz_blank", "kind": "factor", "ranges": []},
            {"property": "gpp_zz_odd", "kind": "factor", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 9, "atEnd": 1.1}]}],
        "options": [{"kind": "resource", "resource": "Zzite", "scu": if later { 0.4 } else { 0.5 }, "minQuality": 300}]});
    let mut summary = json!({"blueprints": 2, "withModifiers": 1});
    if older {
        shell.as_object_mut().unwrap().remove("modifiers");
        summary = json!({"blueprints": 2});
    }
    let mut list = vec![
        json!({"name": "BP_ZZ_CANNON", "recordName": "CraftingBlueprintRecord.BP_ZZ_CANNON", "id": "bp-cannon",
        "displayName": "Zz Cannon", "produces": "zz_cannon_01", "category": "VehicleComponentS3", "rewardedBy": sources,
        "tiers": [{"craftTimeSeconds": if later { 90 } else { 120 }, "costs": [{"kind": "choice", "count": 3, "label": "ASPECTS", "options": [
            shell,
            {"kind": "choice", "count": 1, "label": "Core", "options": [{"kind": "item", "item": "zz_core_01", "quantity": 2}]},
            {"kind": "choice", "count": 1, "label": "Lattice", "options": [
                {"kind": "resource", "resource": "Laranite", "scu": 4},
                {"kind": "item", "item": "Harvestable_ZzBogleaf", "quantity": 3}]}
        ]}]}]}),
    ];
    if !later {
        list.push(json!({"name": "BP_ZZ_CORE", "recordName": "CraftingBlueprintRecord.BP_ZZ_CORE", "id": "bp-core",
            "displayName": "Zz Core", "produces": "zz_core_01", "category": "ZzParts",
            "tiers": [{"craftTimeSeconds": 30, "costs": [{"kind": "resource", "resource": "Zzite", "scu": 1, "slot": "BODY"}]}]}));
    } else {
        list.push(json!({"name": "BP_ZZ_BLADE", "recordName": "CraftingBlueprintRecord.BP_ZZ_BLADE", "id": "bp-blade",
            "displayName": "Zz Blade", "produces": "zz_knife_test_01", "tiers": []}));
    }
    d.insert(
        "game-blueprints",
        json!({"blueprints": list,
            "missions": [{"generator": "Zz_Gen", "contract": "ZzJob_00", "chance": if later { 0.5 } else { 1.0 }}, {"generator": "Zz_Gen", "contract": "ZzJob_01"}],
            "properties": [{"property": "gpp_zz_heat", "name": "Zz Heat"}],
            "rewardPools": [{"name": "BP_ZZ_POOL", "blueprints": [{"blueprint": "BP_ZZ_CANNON", "weight": 1}]}],
            "summary": summary}),
    );
    let mut trades = vec![
        json!({"name": "ZzTrade_Cannon", "recordName": "ZzTrade.Cannon", "id": "t-cannon", "title": "Zz Cannon? You want?",
            "contracts": ["ZzTrade_Cannon"], "source": "contract", "maxPerPlayer": 1,
            "handIns": [{"item": "zz_favor", "amount": if later { 8 } else { 5 }}, {"item": "zz_core_01", "amount": 2}, {"item": "Zzite", "amount": 3, "kind": "resource"}],
            "rewards": [{"item": "zz_cannon_01", "amount": 1, "source": "award"}],
            "repRewards": [{"faction": "Zz_Collector", "amount": 10}],
            "blueprintRewards": [{"pool": "BP_ZZ_POOL", "chance": 1}]}),
        json!({"name": "ZzTrade_Ship", "recordName": "ZzTrade.Ship", "id": "t-ship", "title": "Zz Ship time",
            "contracts": ["ZzTrade_Ship"], "handIns": [{"item": "zz_favor", "amount": 20}],
            "rewards": [{"item": "zz_ship_wikelo", "amount": 1, "source": "award", "weighting": 0.25}]}),
        json!({"name": "ZzTrade_Secret", "recordName": "ZzTrade.Secret", "id": "t-secret", "title": "Zz Secret",
            "contracts": ["ZzTrade_Secret"], "handIns": [{"item": "zz_favor_blue", "amount": 1}],
            "rewards": [{"item": "zz_unknown_thing", "amount": 1, "source": "award"}]}),
    ];
    if later {
        trades.remove(1);
        trades.push(json!({"name": "ZzTrade_New", "recordName": "ZzTrade.New", "id": "t-new", "title": "Zz New",
            "handIns": [{"item": "zz_favor", "amount": 1}], "rewards": [{"item": "zz_core_01", "amount": 1, "source": "award"}]}));
    }
    if older {
        trades.retain(|t| t["source"] != "contract");
        for t in &mut trades {
            t.as_object_mut().unwrap().remove("title");
        }
    }
    d.insert(
        "game-wikelo-trades",
        if older {
            json!({"trades": trades, "summary": {"trades": 2}})
        } else {
            json!({"trades": trades, "summary": {"trades": 3, "fromContracts": 1}})
        },
    );
    push(
        &mut d,
        "game-contracts",
        "contracts",
        json!([
            {"debugName": "ZzTrade_Cannon", "generator": "TheCollector", "contractor": "Wikelo", "title": "Zz Cannon? You want?", "availability": {"onceOnly": true},
             "requires": {"crimeStat": {"min": 0, "max": 2}, "completedTags": [{"required": ["tag-intro"], "count": 1}],
                "reputation": [{"faction": "FactionReputation_ZzCollector", "scope": "ZzScope", "minStanding": "SReputationStandingParams.Zz_Veteran"}]}},
            {"debugName": "ZzTrade_Ship", "generator": "TheCollector", "contractor": "Wikelo", "title": "Zz Ship time", "availability": {}},
            {"debugName": "ZzTrade_Secret", "generator": "TheCollector", "contractor": "Wikelo", "title": "Zz Secret", "workInProgress": true, "availability": {}}
        ]),
    );
    d.get_mut("game-strings-english").unwrap()["strings"]["vehicle_Namezz_ship_wikelo"] =
        json!("Zz Ship Wikelo Special");
    d
}

struct Reads(Ptu);

impl Extractor for Reads {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        let ptu = std::fs::read(p4k).is_ok_and(|b| b == b"PTU");
        let v = data(ptu && self.0 == Ptu::Later, ptu && self.0 == Ptu::Older)
            .remove(dataset)
            .ok_or_else(|| format!("no fixture for {dataset}"))?;
        let text = v.to_string();
        std::fs::write(out.join(format!("{dataset}.json")), &text).map_err(|e| e.to_string())?;
        Ok(Measurement {
            dataset: dataset.into(),
            seconds: 0.01,
            peak_rss_bytes: None,
            bytes: text.len() as u64,
            warnings: 0,
            sha256: None,
        })
    }
}

fn reads(w: &World, ptu: Ptu) -> Server {
    let mut cfg = w.config();
    cfg.extractor = Arc::new(Reads(ptu));
    starorg_mcp::server(cfg, None)
}

fn has_line(v: &Value, part: &str) -> bool {
    let lines = v["notStated"].as_array().unwrap();
    lines.iter().any(|l| l.as_str().unwrap().contains(part))
}

fn rows<'v>(v: &'v Value, list: &str) -> &'v Vec<Value> {
    v[list]["rows"].as_array().unwrap()
}

#[test]
fn a_blueprint_gives_its_recipe_effects_and_sources() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let v = ok(
        &s,
        "blueprint",
        json!({"item": "Zz Cannon", "quality": 250}),
    );
    assert_eq!(v["blueprint"]["record"], "BP_ZZ_CANNON", "{v}");
    assert_eq!(v["blueprint"]["category"], "Vehicle Component S3");
    assert_eq!(v["blueprint"]["makes"]["name"], "Zz Cannon");
    assert_eq!(v["craftTimeSeconds"], 120.0);
    let slots = v["slots"].as_array().unwrap();
    let names: Vec<&str> = slots.iter().map(|x| x["slot"].as_str().unwrap()).collect();
    assert_eq!(names, ["Shell", "Core", "Lattice"]);
    let shell = &slots[0];
    assert_eq!(shell["options"][0]["amount"], 0.5);
    assert_eq!(shell["options"][0]["unit"], "SCU");
    assert_eq!(shell["options"][0]["minQuality"], 300.0);
    let q = shell["quality"].as_array().unwrap();
    assert_eq!(q[0]["name"], "Zz Heat");
    assert_eq!(q[0]["ranges"][1]["to"], 900.0);
    // The recorded ends, and a value between them marked as this server's.
    assert_eq!(q[0]["atQuality"]["value"], 0.9);
    assert!(
        q[0]["atQuality"]["basis"]
            .as_str()
            .unwrap()
            .contains("this server")
    );
    assert_eq!(q[1]["atQuality"]["basis"], "recorded step band");
    // No name in the data: readable words; no range: said, no value made up.
    assert_eq!(
        (&q[2]["name"], &q[2]["noRange"]),
        (&json!("zz blank"), &json!(true))
    );
    assert!(q[2]["atQuality"]["value"].is_null());
    assert!(q[0].get("suspect").is_none() && q[3]["suspect"] == true);
    // Fixed materials apart from the slot with a choice.
    let mats = v["materials"].as_array().unwrap();
    assert_eq!(mats.len(), 2);
    assert_eq!(mats[0]["sources"]["refinedFrom"], "Zzite (Ore)");
    assert_eq!(
        (&mats[1]["material"], &mats[1]["crafted"]),
        (&json!("Zz Core"), &json!(true))
    );
    // Without a row it is not called unobtainable.
    let none = "none in the game data read";
    assert!(
        mats[1]["sources"] == none || mats[1]["sources"]["ways"].is_array(),
        "{v}"
    );
    let choice = &v["choices"][0];
    assert_eq!(
        (&choice["slot"], &choice["pick"]),
        (&json!("Lattice"), &json!(1))
    );
    assert_eq!(choice["options"].as_array().unwrap().len(), 2);
    assert_eq!(choice["options"][0]["sources"], none);
    assert!(
        choice["options"][1]["sources"]["harvested"].is_array(),
        "{v}"
    );
    // Many sources: counted, some shown, numbers as recorded.
    assert_eq!(v["sources"]["missionCount"], 12);
    assert_eq!(v["sources"]["missions"].as_array().unwrap().len(), 10);
    assert_eq!(v["sources"]["missions"][0]["poolWeight"], 4.0);
    assert_eq!(
        v["sources"]["missions"][0]["mission"],
        "Zz Job at [Location] now"
    );
    assert!(has_line(&v, "fabricator") && has_line(&v, "outside every recorded range"));
    assert!(!has_line(&v, "same property"));
    assert!(v.get("ownedBy").is_none());
}

#[test]
fn a_blueprint_without_a_source_says_what_that_means() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let v = ok(&s, "blueprint", json!({"item": "BP_ZZ_CORE"}));
    assert_eq!(v["sources"]["missionCount"], 0);
    assert!(
        v["sources"]["note"]
            .as_str()
            .unwrap()
            .contains("not a statement that it cannot be had")
    );
    // An item no blueprint makes is not answered with another's recipe.
    let v = ok(&s, "blueprint", json!({"item": "Zz Favor"}));
    assert!(v["blueprint"].is_null() && v.get("slots").is_none(), "{v}");
    assert!(v["note"].as_str().unwrap().contains("Zz Favor"));
    // A near miss is marked.
    let v = ok(&s, "blueprint", json!({"item": "Zz Cannonn"}));
    assert_eq!(v["inexact"]["used"]["name"], "Zz Cannon", "{v}");
}

#[test]
fn blueprints_are_listed_by_material_and_category() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let all = ok(&s, "blueprint", json!({}));
    assert_eq!(all["blueprints"]["total"], 2);
    assert_eq!(all["categories"].as_array().unwrap().len(), 2);
    let v = ok(&s, "blueprint", json!({"material": "zzite"}));
    assert_eq!(v["blueprints"]["total"], 2);
    let v = ok(&s, "blueprint", json!({"material": "Laranite"}));
    assert_eq!(rows(&v, "blueprints")[0]["name"], "Zz Cannon");
    let v = ok(
        &s,
        "blueprint",
        json!({"category": "component", "owned_by": "Pilot_A"}),
    );
    assert_eq!(rows(&v, "blueprints").len(), 1);
    assert_eq!(rows(&v, "blueprints")[0]["owned"], false);
    for bad in [
        json!({"item": "Zz Cannon", "material": "Zzite"}),
        json!({"item": "Zz Cannon", "quality": 1001}),
        json!({"quality": 5}),
    ] {
        assert!(call(&s, "blueprint", bad.clone()).0, "{bad}");
    }
}

#[test]
fn wikelo_says_what_he_wants_gives_and_requires() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    // One trade: in full.
    let v = ok(&s, "wikelo", json!({"reward": "Zz Cannon"}));
    let t = &rows(&v, "trades")[0];
    assert_eq!(t["title"], "Zz Cannon? You want?", "{v}");
    assert_eq!(t["handIns"][0]["name"], "Zz Favor");
    assert_eq!(t["handIns"][0]["amount"], 5.0);
    assert_eq!(t["handIns"][2]["unit"], "SCU");
    assert_eq!(t["requires"]["crimeStat"]["max"], 2);
    assert_eq!(t["requires"]["completedFirst"], json!(["Zz Intro Course"]));
    assert_eq!(t["requires"]["standing"][0]["from"]["rank"], "Veteran");
    assert_eq!(t["reputationGain"][0]["amount"], 10.0);
    assert_eq!(t["blueprints"][0]["names"], json!(["Zz Cannon"]));
    assert_eq!(
        (&t["onceOnly"], &t["maxPerPlayer"]),
        (&json!(true), &json!(1))
    );
    // The crafted hand-in down to raw materials.
    assert_eq!(t["crafting"]["crafted"], json!(["Zz Core"]));
    assert!(t["crafting"]["rawMaterials"]["fixed"].is_array(), "{v}");
    assert_eq!(v["hiddenUnreleased"], 1);
    // Marked once-only: not said to be unknown.
    assert!(!has_line(&v, "offered again") && has_line(&v, "blueprint is granted"));
    // A ship, by its name.
    let v = ok(&s, "wikelo", json!({"reward": "Zz Ship Wikelo"}));
    let r = &rows(&v, "trades")[0]["rewards"][0];
    assert_eq!(
        (&r["type"], &r["weighting"]),
        (&json!("ship"), &json!(0.25))
    );
    assert!(has_line(&v, "offered again") && has_line(&v, "weighted group"));
    // What an item is worth keeping for.
    let v = ok(&s, "wikelo", json!({"wants": "Zz Favor"}));
    assert_eq!(v["trades"]["total"], 2);
    assert_eq!(
        (&v["totals"][0]["amount"], &v["totals"][0]["trades"]),
        (&json!(25), &json!(2))
    );
}

#[test]
fn wikelo_misses_and_unreleased_trades_are_said() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let v = ok(&s, "wikelo", json!({"reward": "Zz Canon Mk"}));
    assert_eq!(v["trades"]["total"], 0);
    assert!(v["note"].as_str().unwrap().contains("not answers"), "{v}");
    let v = ok(&s, "wikelo", json!({}));
    assert_eq!(
        (&v["trades"]["total"], &v["hiddenUnreleased"]),
        (&json!(2), &json!(1))
    );
    let v = ok(&s, "wikelo", json!({"include_unreleased": true}));
    assert_eq!(v["trades"]["total"], 3);
    assert!(v.get("hiddenUnreleased").is_none());
    let secret = &rows(&v, "trades")[2];
    assert_eq!(secret["unreleased"], true);
    assert_eq!(secret["rewards"][0]["type"], "unresolved");
    assert!(has_line(&v, "notForRelease") && has_line(&v, "unresolved"));
    // Asked for by name it stays out too, and the answer says why.
    for by in ["t-secret", "Zz Secret"] {
        let v = ok(&s, "wikelo", json!({"trade": by}));
        assert_eq!(v["trades"]["total"], 0, "{v}");
        assert!(v["note"].as_str().unwrap().contains("not for release"));
        let v = ok(
            &s,
            "wikelo",
            json!({"trade": by, "include_unreleased": true}),
        );
        assert_eq!(rows(&v, "trades")[0]["unreleased"], true);
    }
    assert!(call(&s, "wikelo", json!({"reward": "a", "wants": "b"})).0);
}

/// One released trade that takes 20 things, one of them named like another item.
struct Long;

impl Extractor for Long {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        let m = Reads(Ptu::Later).extract(p4k, dataset, out)?;
        if dataset == "game-wikelo-trades" {
            let mut hand: Vec<Value> = (1..20)
                .map(|i| json!({"item": format!("zz_part_{i:02}"), "amount": i}))
                .collect();
            hand.push(json!({"item": "zz_fang_glow", "amount": 4}));
            let flagged = std::fs::read(p4k).is_ok_and(|b| b == b"PTU");
            let mut trades = vec![
                json!({"name": "ZzTrade_Long", "id": "t-long", "title": "Zz Long", "handIns": hand,
                "rewards": [{"item": "zz_favor_blue", "amount": 1, "source": "award"}]}),
            ];
            if flagged {
                trades.push(json!({"name": "ZzTrade_Dev", "id": "t-dev", "title": "Zz Dev", "notForRelease": true, "handIns": [], "rewards": []}));
            }
            std::fs::write(
                out.join(format!("{dataset}.json")),
                json!({"trades": trades, "summary": {"fromContracts": 1}}).to_string(),
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(m)
    }
}

#[test]
fn a_long_trade_is_given_whole_and_a_like_name_is_not_the_hand_in() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.extractor = Arc::new(Long);
    let s = starorg_mcp::server(cfg, None);
    for args in [json!({}), json!({"trade": "t-long"})] {
        let v = ok(&s, "wikelo", args);
        let hand = rows(&v, "trades")[0]["handIns"].as_array().unwrap();
        assert_eq!(hand.len(), 20, "{v}");
        assert!(hand.iter().all(|h| h["amount"].is_number()), "{v}");
    }
    // `Zz Fang` is an item of its own, not the glowing one he takes.
    let v = ok(
        &s,
        "wikelo",
        json!({"have": [{"item": "Zz Fang", "count": 9}]}),
    );
    assert_eq!(v["trades"]["total"], 0, "{v}");
    assert_eq!(v["notAskedFor"][0]["asked"], "Zz Fang");
    let v = ok(&s, "wikelo", json!({"wants": "Zz Fang"}));
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("no trade takes Zz Fang itself"), "{v}");
    let v = ok(&s, "wikelo", json!({"reward": "Zz Favor"}));
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("no trade gives Zz Favor itself"), "{v}");
    let v = ok(&s, "wikelo", json!({"wants": "Zz Fang Glowing"}));
    assert!(v["note"].as_str().unwrap().starts_with("totals"), "{v}");
    // A trade new in a build and flagged is said to be.
    let v = ok(&s, "diff", json!({"dataset": "wikelo", "to": "PTU"}));
    assert_eq!(rows(&v, "trades")[0]["trade"], "t-dev", "{v}");
    assert_eq!(rows(&v, "trades")[0]["notForRelease"], true);
    assert!(v["notes"].to_string().contains("contract's flag"));
}

#[test]
fn a_stock_is_compared_by_count() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let have = json!([{"item": "Zz Favor", "count": 20}, {"item": "zz core", "count": "2"}, {"item": "Zz Test Knife", "count": 1}]);
    let v = ok(&s, "wikelo", json!({"have": have}));
    assert_eq!(v["covered"], 1);
    let all = rows(&v, "trades");
    assert_eq!(
        (&all[0]["id"], &all[0]["covered"]),
        (&json!("t-ship"), &json!(true))
    );
    assert_eq!(all[1]["covered"], false);
    assert_eq!(all[1]["missing"][0]["short"], 3.0);
    assert_eq!(v["notAskedFor"][0]["asked"], "Zz Test Knife");
    assert!(
        v["note"]
            .as_str()
            .unwrap()
            .contains("not that the trade is available")
    );
    // Words that name two hand-ins are not counted as either.
    let v = ok(
        &s,
        "wikelo",
        json!({"have": [{"item": "favor", "count": 9}], "include_unreleased": true}),
    );
    assert_eq!(v["unclear"][0]["couldBe"].as_array().unwrap().len(), 2);
    assert_eq!(v["trades"]["total"], 0);
    for bad in [
        json!([{"item": "Zz Favor"}]),
        json!([{"count": 1}]),
        json!([{"item": "Zz Favor", "count": -1}]),
        json!(["Zz Favor"]),
        json!("Zz Favor"),
    ] {
        let (err, v) = call(&s, "wikelo", json!({"have": bad}));
        assert!(err && v.as_str().unwrap().contains("have"), "{bad}: {v}");
    }
}

#[test]
fn a_diff_names_what_crafting_and_trades_changed() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let v = ok(&s, "diff", json!({"dataset": "blueprints", "to": "PTU"}));
    let all = rows(&v, "crafting");
    let of = |change: &str| {
        all.iter()
            .find(|r| r["change"] == change)
            .unwrap_or_else(|| panic!("{change}: {v}"))
    };
    assert_eq!(of("added")["name"], "Zz Blade");
    assert_eq!(of("removed")["name"], "Zz Core");
    let c = of("changed");
    assert_eq!(c["craftTimeSeconds"], json!({"from": 120, "to": 90}));
    assert_eq!(c["materials"][0]["what"], "Zzite");
    assert!(
        c["materials"][0]["to"]
            .as_str()
            .unwrap()
            .starts_with("0.4 SCU")
    );
    assert_eq!(c["quality"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&c["sources"]["added"], &c["sources"]["removed"]),
        (&json!(1), &json!(1))
    );
    assert!(v.get("notes").is_none());
    // Rows without an id are told by generator and contract, not by their place.
    assert_eq!(v["summary"]["missions"]["changed"], 1);
    // `match` takes the readable name.
    let v = ok(
        &s,
        "diff",
        json!({"dataset": "blueprints", "to": "PTU", "match": "zz blade"}),
    );
    assert_eq!(
        (&v["changes"]["total"], &v["crafting"]["total"]),
        (&json!(1), &json!(1))
    );

    let v = ok(&s, "diff", json!({"dataset": "wikelo", "to": "PTU"}));
    let all = rows(&v, "trades");
    let of = |id: &str| {
        all.iter()
            .find(|r| r["trade"] == id)
            .unwrap_or_else(|| panic!("{id}: {v}"))
    };
    assert_eq!(all.len(), 3);
    assert_eq!(
        of("t-cannon")["handIns"],
        json!([{"what": "Zz Favor", "from": "5", "to": "8"}])
    );
    assert_eq!(of("t-ship")["change"], "removed");
    assert_eq!(
        of("t-ship")["rewards"],
        json!({"Zz Ship Wikelo Special": "1"})
    );
    assert_eq!(of("t-new")["change"], "added");
}

#[test]
fn a_diff_leaves_out_what_one_build_was_read_without() {
    let w = World::new();
    let s = reads(&w, Ptu::Older);
    let v = ok(&s, "diff", json!({"dataset": "blueprints", "to": "PTU"}));
    assert_eq!(
        (&v["changes"]["total"], &v["crafting"]["total"]),
        (&json!(0), &json!(0)),
        "{v}"
    );
    assert!(v["notes"][0].as_str().unwrap().contains("modifiers"));
    let v = ok(&s, "diff", json!({"dataset": "wikelo", "to": "PTU"}));
    assert_eq!(
        (&v["changes"]["total"], &v["trades"]["total"]),
        (&json!(0), &json!(0)),
        "{v}"
    );
    assert!(v["notes"][0].as_str().unwrap().contains("contracts"));
    // The recipe of the older data says its quality effects were not read.
    let v = ok(
        &s,
        "blueprint",
        json!({"item": "Zz Cannon", "channel": "PTU"}),
    );
    assert!(v["qualityNote"].is_string(), "{v}");
}

#[test]
fn how_to_obtain_names_the_trade_and_its_cost() {
    let w = World::new();
    let s = reads(&w, Ptu::Later);
    let v = ok(&s, "how_to_obtain", json!({"item": "Zz Cannon"}));
    let r = &v["results"][0];
    assert_eq!(r["wikelo"][0]["title"], "Zz Cannon? You want?", "{v}");
    assert_eq!(r["wikelo"][0]["handIns"][0]["amount"], 5.0);
    assert_eq!(r["blueprints"][0]["craftTimeSeconds"], 120.0);
    let v = ok(&s, "how_to_obtain", json!({"item": "Zz Core"}));
    assert!(
        v.to_string().contains("names no source for the blueprint"),
        "{v}"
    );
    // A ship only Wikelo gives is answered, not taken for the closest item.
    let v = ok(
        &s,
        "how_to_obtain",
        json!({"item": "Zz Ship Wikelo Special"}),
    );
    assert_eq!(v["wikelo"][0]["gives"], "Zz Ship Wikelo Special", "{v}");
    assert!(
        v.get("inexact").is_none() && v["results"] == json!([]),
        "{v}"
    );
}

/// The descriptions carry the limits the answers rest on.
#[test]
fn descriptions_state_the_limits() {
    let w = World::new();
    let s = w.server();
    let list = s
        .handle(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
            &mut Vec::new(),
        )
        .unwrap();
    let text = |name: &str| {
        let tools = list["result"]["tools"].as_array().unwrap();
        let t = tools.iter().find(|t| t["name"] == name).unwrap();
        t["description"].as_str().unwrap().to_string()
    };
    for (tool, parts) in [
        (
            "blueprint",
            &[
                "do not say how several slots combine",
                "not a value from the game files",
                "notStated",
            ][..],
        ),
        (
            "wikelo",
            &["not tested in game", "count comparison", "notStated"][..],
        ),
    ] {
        let d = text(tool);
        assert!(parts.iter().all(|p| d.contains(p)), "{tool}: {d}");
    }
}

/// Datasets extracted elsewhere: `STARORG_DATA_LIVE` and `STARORG_DATA_PTU` name folders of
/// `game-*.json` files (sc-gamedata's published ones, say).
struct Folders;

impl Extractor for Folders {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        let ptu = std::fs::read(p4k).is_ok_and(|b| b == b"PTU");
        let var = if ptu {
            "STARORG_DATA_PTU"
        } else {
            "STARORG_DATA_LIVE"
        };
        let from = PathBuf::from(std::env::var(var).map_err(|e| e.to_string())?)
            .join(format!("{dataset}.json"));
        let bytes = std::fs::copy(&from, out.join(format!("{dataset}.json")))
            .map_err(|e| format!("{dataset}: {e}"))?;
        Ok(Measurement {
            dataset: dataset.into(),
            seconds: 0.01,
            peak_rss_bytes: None,
            bytes,
            warnings: 0,
            sha256: None,
        })
    }
}

/// Every blueprint and trade of real datasets answers, and default pages stay readable.
#[test]
#[ignore = "needs STARORG_DATA_LIVE and STARORG_DATA_PTU"]
fn real_datasets_answer() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.extractor = Arc::new(Folders);
    let s = starorg_mcp::server(cfg, None);
    let show = |tool: &str, args: Value| {
        let started = std::time::Instant::now();
        let v = ok(&s, tool, args.clone());
        let text = v.to_string();
        println!(
            "\n### {tool} {args}: {} bytes, {} ms",
            text.len(),
            started.elapsed().as_millis()
        );
        println!("{}", text.chars().take(5000).collect::<String>());
        v
    };
    let mut cursor = json!(null);
    let (mut names, mut longest) = (Vec::new(), (0, String::new()));
    loop {
        let v = ok(&s, "blueprint", json!({"limit": 50, "cursor": cursor}));
        for r in rows(&v, "blueprints") {
            names.push(r["record"].as_str().unwrap().to_string());
        }
        match v["blueprints"].get("nextCursor") {
            Some(c) => cursor = c.clone(),
            None => break,
        }
    }
    for n in &names {
        let v = ok(&s, "blueprint", json!({"item": n, "quality": 700}));
        assert_eq!(v["blueprint"]["record"].as_str(), Some(n.as_str()));
        assert!(!v["slots"].as_array().unwrap().is_empty(), "{n}");
        longest = longest.max((v.to_string().len(), n.clone()));
    }
    println!("{} blueprints, longest answer {longest:?}", names.len());
    let v = ok(
        &s,
        "wikelo",
        json!({"include_unreleased": true, "limit": 50}),
    );
    let mut most = (0, String::new());
    for t in rows(&v, "trades") {
        let id = t["id"].as_str().unwrap();
        let v = ok(
            &s,
            "wikelo",
            json!({"trade": id, "include_unreleased": true}),
        );
        assert_eq!(
            rows(&v, "trades")[0]["handIns"].as_array().unwrap().len(),
            t["handIns"].as_array().unwrap().len()
        );
        assert_eq!(v["trades"]["total"], 1, "{id}");
        most = most.max((v.to_string().len(), id.to_string()));
    }
    println!("longest trade {most:?}");
    show("blueprint", json!({"item": longest.1}));
    show("blueprint", json!({"material": "Quantainium"}));
    show("blueprint", json!({}));
    show("wikelo", json!({}));
    show("wikelo", json!({"trade": most.1}));
    show("wikelo", json!({"reward": "Idris"}));
    show("wikelo", json!({"wants": "Wikelo Favor"}));
    show(
        "wikelo",
        json!({"have": [{"item": "Wikelo Favor", "count": 20}, {"item": "Carinite", "count": 50}]}),
    );
    show("diff", json!({"dataset": "blueprints", "to": "PTU"}));
    show("diff", json!({"dataset": "wikelo", "to": "PTU"}));
    show("how_to_obtain", json!({"item": "Idris"}));
}
