//! `site` over the baked Lab data (`data/lab-sites.json`, data like nav's `places.json`, not a
//! test fixture). The expectations are what the Lab map's own decoder (`src/map/loot.ts`,
//! `sites.ts`, `geo.ts`) gives for the same files, read off its details panel.

use super::*;

fn site(s: &Server, args: Value) -> Value {
    ok(s, "site", args)
}

fn names(rows: &Value) -> Vec<&str> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_site_in_full_reads_as_the_map_shows_it() {
    let w = World::new();
    let s = w.server();
    let v = site(&s, json!({"query": "liberated stronghold sigma"}));
    let x = &v["site"];
    assert_eq!(x["name"], "Liberated Stronghold Sigma");
    assert_eq!(x["kind"], "Compound");
    assert_eq!(x["size"], "large");
    assert_eq!(x["body"], "Nyx I");
    assert_eq!(x["system"], "Nyx");
    assert_eq!(
        x["region"],
        json!({"name": "Eastern Expanse", "biome": "grass"})
    );
    assert_eq!(x["cluster"], "Last Junction");
    let p = &x["position"];
    assert_eq!(p["latLong"], "32.037° N 3.855° W");
    assert_eq!(p["latitude"], 32.0368);
    assert_eq!(p["longitude"], -3.8548);
    assert_eq!(p["altitudeM"], 384);
    assert_eq!(p["altitude"], "384 m over the mean radius");
    assert_eq!(
        x["heldBy"],
        json!({"faction": "First Legion", "hostile": true, "defaultReaction": "Hostile", "shown": "First Legion (hostile by default)"})
    );
    // 45 tiles: buildings largest first, then the clutter.
    assert_eq!(x["plan"]["tiles"], 45);
    let plan: Vec<(String, u64, u64)> = x["plan"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["tile"].as_str().unwrap().to_string(),
                r["sizeM"].as_u64().unwrap(),
                r["count"].as_u64().unwrap(),
            )
        })
        .collect();
    let want = [
        ("Compound", 100, 5),
        ("Depot", 20, 2),
        ("Turret", 20, 6),
        ("Watchtower", 20, 2),
        ("Cover", 10, 6),
        ("Cover", 5, 11),
        ("Perimeter", 5, 13),
    ];
    assert_eq!(plan, want.map(|(t, s, n)| (t.to_string(), s, n)).to_vec());

    // Ship components: 13 slots in the command building, three pools.
    let c = &x["loot"]["componentSlots"];
    assert_eq!(c["total"], 13);
    assert_eq!(c["where"], "command building");
    let pools = c["pools"].as_array().unwrap();
    let head: Vec<(u64, &str, u64, usize)> = pools
        .iter()
        .map(|p| {
            (
                p["size"].as_u64().unwrap(),
                p["rarity"].as_str().unwrap(),
                p["slots"].as_u64().unwrap(),
                p["rows"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        head,
        [(1, "Uncommon", 6, 5), (1, "Rare", 4, 7), (2, "Rare", 3, 9)]
    );
    assert_eq!(
        names(&pools[0]["rows"]),
        ["Polar", "DynaFlux", "Fierell Cascade", "ForceWall", "Veil"]
    );
    let types: Vec<&str> = pools[0]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "Cooler",
            "Power plant",
            "Power plant",
            "Shield generator",
            "Shield generator"
        ]
    );
    // The map prints 20% / 74%, 14% / 46% and 11% / 30%.
    for (pool, per, any) in [(0, 0.2, 0.7379), (1, 0.1429, 0.4603), (2, 0.1111, 0.2976)] {
        for r in pools[pool]["rows"].as_array().unwrap() {
            assert_eq!(r["perSlot"], per, "{r}");
            assert_eq!(r["atLeastOne"], any, "{r}");
        }
    }
    // Other loot as the map groups it, most slots first.
    let other = x["loot"]["other"].as_array().unwrap();
    assert_eq!(other[0]["group"], "Weapon boxes");
    assert_eq!(other[0]["slots"], 63);
    assert_eq!(
        other[0]["rarity"],
        json!([{"rarity": "Common", "slots": 45}, {"rarity": "Uncommon", "slots": 12}, {"rarity": "Rare", "slots": 6}])
    );
    assert_eq!(other[0]["kinds"][0], "Rifle ammo");
    let cards = other
        .iter()
        .find(|g| g["group"] == "Door keycards")
        .unwrap();
    assert_eq!(cards["slots"], 23);
    assert_eq!(cards["filled"], 0.2);
    assert_eq!(
        cards["items"][0],
        json!({"name": "Security Pass Lvl. 01", "chance": 0.5})
    );
    let racks = other.iter().find(|g| g["group"] == "Weapon racks").unwrap();
    assert_eq!(
        racks["items"][0],
        json!({"name": "Rifle rack", "chance": 0.2302})
    );

    // Missions: 31 titles from four givers, the first rows listed.
    let m = &x["missions"];
    assert_eq!(m["total"], 31);
    assert_eq!(
        m["byGiver"],
        json!([
            {"giver": "Hockrow Agency", "contracts": 15},
            {"giver": "Eckhart Security", "contracts": 9},
            {"giver": "Bounty Hunters Guild", "contracts": 4},
            {"giver": "Northrock Service Group", "contracts": 3}
        ])
    );
    assert_eq!(
        m["rows"][0],
        json!({"title": "Destroy Illegal Data Hub", "giver": "Hockrow Agency", "scope": "same region"})
    );
    assert_eq!(m["more"], 31 - m["rows"].as_array().unwrap().len());
    assert_eq!(x["id"], "s:Nyx1:4b6f7792ed");
    assert_eq!(
        x["map"],
        "https://lab.starorg.tools/map.html?channel=live&sys=Nyx&sel=s:Nyx1:4b6f7792ed&surf=Nyx1"
    );
    // Where the data is from, and that it is not this install's.
    assert_eq!(v["source"]["channel"], "LIVE");
    assert!(v["source"]["sitesBuild"].as_str().unwrap().starts_with('5'));
    assert!(v["source"]["lootBuild"].is_string());
    assert!(
        v["note"]
            .as_str()
            .unwrap()
            .contains("not read from this computer's Data.p4k")
    );
    assert_eq!(v["game"]["channel"], "LIVE");
    assert_eq!(v["game"]["sameAsSitesBuild"], false);
    assert!(v.get("lootNote").is_none());
    assert!(v.to_string().len() < 12_000, "{}", v.to_string().len());
}

#[test]
fn the_map_id_finds_the_site() {
    let w = World::new();
    let s = w.server();
    for q in ["s:Nyx1:4b6f7792ed", "4b6f7792ed"] {
        let v = site(&s, json!({"query": q}));
        assert_eq!(v["site"]["name"], "Liberated Stronghold Sigma", "{q}");
    }
    // An id on another body is no match.
    assert!(call(&s, "site", json!({"query": "s:Pyro1:4b6f7792ed"})).0);
}

#[test]
fn several_matches_are_rows_to_pick_from() {
    let w = World::new();
    let s = w.server();
    let v = site(&s, json!({"query": "Liberated Stronghold", "limit": 5}));
    let m = &v["matches"];
    assert_eq!(m["total"], 19);
    assert_eq!(m["nextCursor"], "5");
    assert_eq!(
        m["rows"][0],
        json!({"name": "Liberated Stronghold Ainsley", "kind": "Compound", "body": "Nyx I", "system": "Nyx",
               "region": m["rows"][0]["region"], "cluster": m["rows"][0]["cluster"], "id": m["rows"][0]["id"],
               "latLong": m["rows"][0]["latLong"]})
    );
    for r in m["rows"].as_array().unwrap() {
        assert!(r["id"].as_str().unwrap().starts_with("s:Nyx1:"), "{r}");
        assert!(r["region"].is_string(), "{r}");
    }
    assert!(v.get("site").is_none());
    // The next page, and a filter that leaves one.
    let next = site(
        &s,
        json!({"query": "Liberated Stronghold", "limit": 5, "cursor": "5"}),
    );
    assert_eq!(
        next["matches"]["rows"][0]["name"],
        "Liberated Stronghold Illyana"
    );
    let one = site(
        &s,
        json!({"query": "stronghold sigma", "kind": "compounds", "body": "nyx i"}),
    );
    assert_eq!(one["site"]["name"], "Liberated Stronghold Sigma");
}

#[test]
fn a_site_without_loot_data_says_why() {
    let w = World::new();
    let s = w.server();
    let v = site(
        &s,
        json!({"query": "Underground facility", "body": "Hurston"}),
    );
    let x = &v["site"];
    assert_eq!(x["name"], "Underground facility");
    assert_eq!(x["kind"], "Bunker");
    assert_eq!(x["body"], "Hurston");
    assert_eq!(x["system"], "Stanton");
    assert!(x["position"]["latLong"].as_str().unwrap().contains('°'));
    assert!(x.get("loot").is_none() && x.get("missions").is_none());
    assert!(x.get("region").is_none() && x.get("cluster").is_none());
    assert!(x["map"].as_str().unwrap().ends_with(&format!(
        "sys=Stanton&sel={}&surf=Stanton1",
        x["id"].as_str().unwrap()
    )));
    assert!(v["source"].get("lootBuild").is_none());
    assert!(
        v["lootNote"]
            .as_str()
            .unwrap()
            .contains("covers Nyx I only"),
        "{v}"
    );
    // Nothing to loot is no gap: no note for unoccupied ground.
    let empty = site(
        &s,
        json!({"query": "Unoccupied territory", "body": "Nyx I", "limit": 1}),
    );
    let id = empty["matches"]["rows"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(site(&s, json!({"query": id})).get("lootNote").is_none());
}

#[test]
fn no_match_and_bad_filters_say_so() {
    let w = World::new();
    let s = w.server();
    let (err, v) = call(&s, "site", json!({"query": "Castle Zzyzx"}));
    assert!(err);
    assert!(
        v.as_str()
            .unwrap()
            .contains("no site matches \"Castle Zzyzx\""),
        "{v}"
    );
    let (err, v) = call(&s, "site", json!({"query": "sigma", "body": "Zeta III"}));
    assert!(err && v.as_str().unwrap().contains("Nyx I"), "{v}");
    let (err, v) = call(&s, "site", json!({"query": "sigma", "kind": "castle"}));
    assert!(err && v.as_str().unwrap().contains("compound"), "{v}");
    let (err, v) = call(&s, "site", json!({"query": "sigma", "system": "Zeta"}));
    assert!(err && v.as_str().unwrap().contains("Stanton"), "{v}");
    // A filter that rules the site out is named in the miss.
    let (err, v) = call(
        &s,
        "site",
        json!({"query": "Liberated Stronghold Sigma", "system": "Pyro"}),
    );
    assert!(
        err && v.as_str().unwrap().contains("system \"Pyro\""),
        "{v}"
    );
}

#[test]
fn the_site_tool_needs_no_game_install() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.channels.clear();
    let s = starorg_mcp::server(cfg, None);
    let v = site(&s, json!({"query": "Liberated Stronghold Sigma"}));
    assert_eq!(v["site"]["cluster"], "Last Junction");
    assert!(v.get("game").is_none());
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn a_generic_exact_name_does_not_hide_the_word_matches() {
    let w = World::new();
    let s = w.server();
    // One site is named exactly "Terraformer", 62 hold the word: the one in full, the rest counted.
    let v = site(&s, json!({"query": "terraformer"}));
    assert_eq!(v["site"]["name"], "Terraformer");
    assert_eq!(v["alsoByWords"], 61);
    assert!(v["note"].as_str().unwrap().contains("alsoByWords"), "{v}");
    // A unique full name has nothing more to say.
    let one = site(&s, json!({"query": "Liberated Stronghold Sigma"}));
    assert!(one.get("alsoByWords").is_none());
    // 27 named exactly "Cave" come first, then the other 763 names that hold the word.
    let v = site(&s, json!({"query": "cave", "limit": 50}));
    let m = &v["matches"];
    assert_eq!(m["total"], 790);
    let rows = m["rows"].as_array().unwrap();
    assert!(rows[..27].iter().all(|r| r["name"] == "Cave"), "{m}");
    assert_ne!(rows[27]["name"], "Cave");
}

#[test]
fn an_unknown_channel_is_no_error_for_baked_data() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.channels.clear();
    let s = starorg_mcp::server(cfg, None);
    let v = site(
        &s,
        json!({"query": "Liberated Stronghold Sigma", "channel": "LIVE"}),
    );
    assert_eq!(v["site"]["name"], "Liberated Stronghold Sigma");
    assert!(v.get("game").is_none());
    // With an install, a channel it lacks is left out too.
    let v = site(
        &w.server(),
        json!({"query": "4b6f7792ed", "channel": "EPTU"}),
    );
    assert!(v.get("game").is_none(), "{v}");
}

#[test]
fn match_rows_carry_their_position() {
    let w = World::new();
    let s = w.server();
    let v = site(&s, json!({"query": "Rock cave", "body": "Pyro I"}));
    let rows = v["matches"]["rows"].as_array().unwrap();
    assert!(rows.len() > 1);
    let mut seen = std::collections::HashSet::new();
    for r in rows {
        let ll = r["latLong"].as_str().unwrap();
        assert!(ll.contains('°'), "{r}");
        assert!(seen.insert(ll.to_string()), "two rows at {ll}");
    }
    assert!(v["note"].as_str().unwrap().contains("latLong"), "{v}");
}

#[test]
fn ids_are_read_in_any_case() {
    let w = World::new();
    let s = w.server();
    for q in ["S:Nyx1:4B6F7792ED", "s:nyx1:4b6f7792ed", "4B6F7792ED"] {
        let v = site(&s, json!({"query": q}));
        assert_eq!(v["site"]["name"], "Liberated Stronghold Sigma", "{q}");
    }
}
