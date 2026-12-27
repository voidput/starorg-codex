//! Every tool against the same table of good, odd and broken input, and the answers that
//! once were confidently wrong. Synthetic data only.

use super::*;

/// A server with everything on: the game's datasets, published builds, UEX and the wikis.
fn full(w: &World) -> Server {
    let mut cfg = w.config();
    cfg.published = Some(Arc::new(FakePublished));
    cfg.uex_api = Some(Arc::new(FakeUexApi));
    cfg.wiki_api = Some(Arc::new(AnyWiki));
    starorg_mcp::server(cfg, None)
}

struct AnyWiki;
impl starorg_mcp::online::wiki::WikiApi for AnyWiki {
    fn get(&self, url: &str) -> Result<Value, String> {
        Ok(if url.contains("prop=extracts") {
            json!({"query": {"pages": {"1": {"title": "Zz Page", "extract": "Zz text."}}}})
        } else if url.contains("list=search") {
            json!({"query": {"search": [{"title": "Zz Page", "snippet": "x"}]}})
        } else {
            json!({"data": {"name": "Zz Record"}})
        })
    }
}

fn tool_defs(s: &Server) -> Vec<Value> {
    s.handle(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        &mut Vec::new(),
    )
    .unwrap()["result"]["tools"]
        .as_array()
        .unwrap()
        .clone()
}

/// One question per tool that the synthetic data answers, and a path that must hold a value.
/// A tool missing here fails `every_tool_is_in_the_table`.
fn good() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        ("search", json!({"query": "fs-9"}), "/rows/0/key"),
        ("item", json!({"key": "FS-9 LMG"}), "/item/key"),
        (
            "where_to_buy",
            json!({"item": "FS-9 LMG"}),
            "/results/0/shops/rows/0/priceBuy",
        ),
        (
            "shop_inventory",
            json!({"terminal": "2"}),
            "/items/rows/0/name",
        ),
        (
            "where_found",
            json!({"item": "FS-9 LMG"}),
            "/results/0/areas/rows/0/area",
        ),
        (
            "where_mined",
            json!({"ore": "quantainium"}),
            "/results/0/belts/rows/0/body",
        ),
        (
            "scan_signature",
            json!({"signature": 7000}),
            "/matches/0/names/0",
        ),
        (
            "contract",
            json!({"query": "zz bounty"}),
            "/contracts/rows/0/title",
        ),
        (
            "reputation",
            json!({"faction": "zz hunters"}),
            "/scopes/rows/0/ranks/0/rank",
        ),
        ("law", json!({"at": "Zz City"}), "/jurisdiction/name"),
        ("refine", json!({"ore": "zzite"}), "/ores/0/refined"),
        (
            "travel",
            json!({"from": "Zz City", "to": "Zz Station", "ship": "Gladius"}),
            "/quantum/seconds",
        ),
        ("cargo", json!({"ship": "Arrow"}), "/cargoScu"),
        (
            "rules",
            json!({"topic": "quantum"}),
            "/rules/minimumAltitudeForQuantum",
        ),
        ("planet", json!({"body": "Zeta III"}), "/spawnLocation"),
        (
            "site",
            json!({"query": "Liberated Stronghold Sigma"}),
            "/site/loot/componentSlots/pools/0/rows/0/atLeastOne",
        ),
        ("voice_guide", json!({"kinds": ["ships"]}), "/names/ships/0"),
        (
            "reward_pools",
            json!({"query": "fs-9"}),
            "/pools/rows/0/pool",
        ),
        (
            "how_to_obtain",
            json!({"item": "FS-9 LMG"}),
            "/results/0/rows/0/method",
        ),
        (
            "blueprint",
            json!({"item": "FS-9 LMG"}),
            "/sources/missions/0/contract",
        ),
        (
            "wikelo",
            json!({"wants": "Zz Bogleaf"}),
            "/trades/rows/0/title",
        ),
        ("mission", json!({"query": "boss"}), "/missions/rows/0/name"),
        (
            "compare",
            json!({"keys": ["Gladius", "Arrow"]}),
            "/rows/rows/0/field",
        ),
        (
            "string",
            json!({"search": "machine gun"}),
            "/strings/rows/0/key",
        ),
        (
            "diff",
            json!({"dataset": "ships", "to": "PTU"}),
            "/changes/rows/0/key",
        ),
        ("builds", json!({}), "/builds/rows/0/build"),
        ("datasets", json!({}), "/datasets/0/dataset"),
        (
            "dataset_search",
            json!({"dataset": "ships", "query": "gladius"}),
            "/matches/rows/0/key",
        ),
        (
            "dataset_read",
            json!({"dataset": "ships", "collection": "vehicles"}),
            "/records/rows/0/record/name",
        ),
        ("status", json!({}), "/channels/0/channel"),
        (
            "uex_commodities",
            json!({"query": "laranite"}),
            "/commodities/rows/0/name",
        ),
        (
            "uex_commodity_prices",
            json!({"commodity": "Laranite"}),
            "/for",
        ),
        ("uex_terminals", json!({}), "/terminals/total"),
        (
            "uex_trade_routes",
            json!({"commodity": "Laranite"}),
            "/routes/total",
        ),
        (
            "uex_marketplace",
            json!({"item": "Test Ore"}),
            "/prices/0/open/lowest",
        ),
        ("uex_commodity_ranking", json!({}), "/notes/0"),
        ("wiki_search", json!({"query": "zz"}), "/results/0/title"),
        ("wiki_page", json!({"title": "Zz Page"}), "/text"),
        ("wiki_vehicle", json!({"name": "Zz"}), "/record/name"),
        ("wiki_item", json!({"name": "Zz"}), "/record/name"),
    ]
}

/// The one tool that cannot answer here: it needs a UEX token.
const NEEDS_TOKEN: &str = "uex_commodity_averages";

/// The largest answer a default question may give, in bytes (an assistant reads all of it).
const MAX_ANSWER: usize = 12_000;

#[test]
fn every_tool_is_in_the_table_and_answers() {
    let w = World::new();
    let s = full(&w);
    let mut listed: Vec<String> = tool_defs(&s)
        .iter()
        .map(|d| d["name"].as_str().unwrap().to_string())
        .collect();
    listed.sort();
    let mut table: Vec<String> = good().iter().map(|g| g.0.to_string()).collect();
    table.push(NEEDS_TOKEN.into());
    table.sort();
    assert_eq!(listed, table, "a tool without a row in the table");
    for (tool, args, path) in good() {
        let v = ok(&s, tool, args.clone());
        assert!(
            v.pointer(path).is_some_and(|x| !x.is_null()),
            "{tool} {args}: nothing at {path}: {v}"
        );
        assert!(v.to_string().len() < MAX_ANSWER, "{tool}: too long");
        assert!(
            !v.to_string().contains(&*w.root.to_string_lossy()) || tool == "status",
            "{tool} names a path: {v}"
        );
    }
    let (err, v) = call(&s, NEEDS_TOKEN, json!({"commodity": "Laranite"}));
    assert!(err && v.as_str().unwrap().contains("UEX_TOKEN"), "{v}");
}

/// The schemas are what the tools really take: every argument is described and typed, the
/// required ones are refused by name when missing.
#[test]
fn schemas_match_what_is_accepted() {
    let w = World::new();
    let s = full(&w);
    for d in tool_defs(&s) {
        let name = d["name"].as_str().unwrap();
        let schema = &d["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}");
        assert_eq!(schema["additionalProperties"], false, "{name}");
        assert_eq!(d["annotations"]["readOnlyHint"], true, "{name}");
        let props = schema["properties"].as_object().unwrap();
        for (k, p) in props {
            assert!(p["type"].is_string(), "{name}.{k} has no type");
        }
        for k in schema["required"].as_array().unwrap() {
            let k = k.as_str().unwrap();
            assert!(props.contains_key(k), "{name} requires unknown {k}");
            // Every other argument given, this one left out, null, or blank.
            let mut args = good()
                .into_iter()
                .find(|g| g.0 == name)
                .map(|g| g.1)
                .unwrap_or_else(|| json!({}));
            args.as_object_mut().unwrap().remove(k);
            for blank in [None, Some(Value::Null), Some(json!("  "))] {
                if props[k]["type"] == "array" && blank == Some(json!("  ")) {
                    continue;
                }
                let mut a = args.clone();
                if let Some(b) = blank {
                    a[k] = b;
                }
                let (err, v) = call(&s, name, a.clone());
                assert!(err, "{name} {a} was answered: {v}");
                assert!(v.as_str().unwrap().contains(k), "{name} {a}: {v}");
            }
        }
        // An argument no tool has.
        let (err, v) = call(&s, name, json!({"zz_nope": 1}));
        assert!(
            err && v.as_str().unwrap().contains("zz_nope"),
            "{name}: {v}"
        );
    }
}

/// Odd and broken values for every argument of every tool: an answer or an error that names
/// the argument, quickly, never a crash and never a page of something else.
#[test]
fn odd_values_never_crash_a_tool_or_pass_unread() {
    let w = World::new();
    let s = full(&w);
    let odd = [
        json!({}),
        json!([]),
        json!([[]]),
        json!(true),
        json!(-1),
        json!(0),
        json!(1e300),
        json!(u64::MAX),
        json!(""),
        json!("\u{0}"),
        json!("\u{202e}zz\u{200b}"),
        json!("💥 İ ß ﬁ"),
        json!("%s{}\\\"'../../x"),
        json!("a ".repeat(200)),
        json!("a".repeat(1 << 20)),
    ];
    for d in tool_defs(&s) {
        let name = d["name"].as_str().unwrap();
        let base = good()
            .into_iter()
            .find(|g| g.0 == name)
            .map(|g| g.1)
            .unwrap_or_else(|| json!({}));
        for (k, p) in d["inputSchema"]["properties"].as_object().unwrap() {
            for v in &odd {
                let mut a = base.clone();
                a[k] = v.clone();
                let started = std::time::Instant::now();
                let (err, out) = call(&s, name, a);
                let show: String = v.to_string().chars().take(40).collect();
                assert!(
                    started.elapsed() < std::time::Duration::from_secs(5),
                    "{name}.{k} = {show}: slow"
                );
                let text = out.to_string();
                assert!(
                    !text.contains("internal error"),
                    "{name}.{k} = {show}: {text}"
                );
                assert!(text.len() < 2 * MAX_ANSWER, "{name}.{k} = {show}: too long");
                let ty = p["type"].as_str().unwrap();
                let fits = match v {
                    Value::Object(_) => false,
                    Value::Array(a) => ty == "array" && a.iter().all(|x| !x.is_array()),
                    Value::Bool(_) => ty == "boolean",
                    Value::String(t) => t.len() < 1000 && ty == "string",
                    Value::Number(_) => ty != "array" && ty != "boolean",
                    Value::Null => true,
                };
                assert!(
                    fits || err,
                    "{name}.{k} = {show} is no {ty} but was answered: {text:.300}"
                );
            }
        }
    }
}

/// Values in another JSON type that mean the same: assistants send ids as numbers and
/// numbers as text. Each of these used to be dropped without a word.
#[test]
fn numbers_as_text_and_ids_as_numbers_are_understood() {
    let w = World::new();
    let s = w.server();
    let all = ok(&s, "string", json!({"search": "e", "limit": "1"}));
    assert_eq!(all["strings"]["rows"].as_array().unwrap().len(), 1);
    // A cursor sent as a number is the next page, not the first one again (an assistant that
    // pages would never end).
    let next = ok(
        &s,
        "string",
        json!({"search": "e", "limit": 1, "cursor": 1}),
    );
    assert_ne!(all["strings"]["rows"][0], next["strings"]["rows"][0]);
    assert_eq!(
        ok(&s, "shop_inventory", json!({"terminal": 2}))["shop"]["id"],
        2
    );
    assert_eq!(
        ok(&s, "cargo", json!({"min_scu": "500"}))["ships"]["total"],
        1
    );
    // Not the default channel's answer.
    let (err, v) = call(&s, "item", json!({"key": "Gladius", "channel": 5}));
    assert!(err && v.as_str().unwrap().contains("no channel 5"), "{v}");
    // Past every end: nothing, and no cursor back to the start.
    let v = ok(
        &s,
        "string",
        json!({"search": "e", "cursor": u64::MAX.to_string()}),
    );
    assert_eq!(v["strings"]["rows"], json!([]));
    assert!(v["strings"].get("nextCursor").is_none(), "{v}");
}

/// Broken messages are answered and the server reads on: only the end of input ends it.
#[test]
fn stdio_outlives_broken_lines() {
    let w = World::new();
    let s = w.server();
    let ping = |id: u32| format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"ping\"}}\n");
    let mut input: Vec<u8> = Vec::new();
    input.extend("\u{feff}".as_bytes());
    input.extend(ping(1).as_bytes());
    input.extend(b"\xff\xfe{\"jsonrpc\"\n");
    input.extend(ping(2).as_bytes());
    input.extend(vec![b'x'; 3 << 20]);
    input.push(b'\n');
    input.extend(ping(3).replace('\n', "\r\n").as_bytes());
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":7}\n");
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":5}\n");
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":6,\"result\":{}}\n");
    input.extend(format!("{}{}\n", "[".repeat(100_000), "]".repeat(100_000)).as_bytes());
    // No newline at the end of input.
    input.extend(ping(7).trim_end().as_bytes());
    let mut out = Vec::new();
    starorg_mcp::stdio::serve(&s, &input[..], &mut out, |_| {}).unwrap();
    let got: Vec<(Value, Value)> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .map(|v| (v["id"].clone(), v["error"]["code"].clone()))
        .collect();
    let null = Value::Null;
    assert_eq!(
        got,
        [
            (json!(1), null.clone()),
            (null.clone(), json!(-32700)),
            (json!(2), null.clone()),
            (null.clone(), json!(-32700)),
            (json!(3), null.clone()),
            (json!(4), json!(-32600)),
            (json!(5), json!(-32600)),
            (null.clone(), json!(-32700)),
            (json!(7), null),
        ]
    );
}

#[test]
fn arguments_that_are_no_object_are_a_protocol_error() {
    let w = World::new();
    let s = w.server();
    for args in [json!("gladius"), json!(["gladius"]), json!(5)] {
        let r = s
            .handle(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "status", "arguments": args}}),
                &mut Vec::new(),
            )
            .unwrap();
        assert_eq!(r["error"]["code"], -32602, "{r}");
    }
    let r = s
        .handle(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "status", "arguments": null}}),
            &mut Vec::new(),
        )
        .unwrap();
    assert_eq!(r["result"]["isError"], false, "{r}");
}

/// A tool that panics fails its own call; the server goes on.
#[test]
fn a_panic_in_a_tool_is_that_calls_error() {
    struct Panics;
    impl Extractor for Panics {
        fn extract(&self, _: &Path, _: &str, _: &Path) -> Result<Measurement, String> {
            panic!("test: the extractor fails hard");
        }
    }
    let w = World::new();
    let mut cfg = w.config();
    cfg.extractor = Arc::new(Panics);
    let s = starorg_mcp::server(cfg, None);
    for _ in 0..2 {
        let (err, v) = call(&s, "law", json!({}));
        assert!(err && v.as_str().unwrap().contains("internal error"), "{v}");
    }
    assert_eq!(
        ok(&s, "status", json!({}))["channels"][0]["channel"],
        "LIVE"
    );
}

/// A part of a ship's name names the ship, not a prop, a module or a plushie.
#[test]
fn a_ships_short_name_finds_the_ship() {
    let w = World::new();
    let s = w.server();
    // `Vaux-Q7 Module` is an item; `Zz Q7 Hauler` a ship.
    let v = ok(&s, "cargo", json!({"ship": "Q7"}));
    assert_eq!(
        (&v["ship"], &v["cargoScu"]),
        (&json!("Zz Q7 Hauler"), &json!(696))
    );
    assert!(v.get("inexact").is_none(), "{v}");
    // The other ship of those words is named, not hidden.
    assert_eq!(v["alsoMatches"][0]["name"], "Zz Q7 Hauler Military", "{v}");
    // `item` takes the ship too, and offers the module.
    let v = ok(&s, "item", json!({"key": "Q7"}));
    assert_eq!(v["item"]["name"], "Zz Q7 Hauler", "{v}");
    let also: Vec<&str> = v["alsoMatches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(also, ["Zz Q7 Hauler Military", "Vaux-Q7 Module"]);
    let v = ok(&s, "item", json!({"key": "Q7 module"}));
    assert_eq!(v["item"]["name"], "Vaux-Q7 Module", "{v}");
    // An item's exact name is that item; its look-alikes are not listed.
    let v = ok(&s, "item", json!({"key": "FS-9 LMG"}));
    assert!(v.get("alsoMatches").is_none(), "{v}");
    // No ship at all.
    let (err, v) = call(&s, "cargo", json!({"ship": "xyzzy-plugh"}));
    assert!(err && v.as_str().unwrap().contains("no ship"), "{v}");
}

/// A misspelt ship is said to be a guess by `travel` too (it used to answer silently for
/// the closest ship).
#[test]
fn travel_says_when_it_guessed_the_ship() {
    let w = World::new();
    let s = w.server();
    let go = |ship: &str| {
        ok(
            &s,
            "travel",
            json!({"from": "Zz City", "to": "Zz Station", "ship": ship}),
        )
    };
    let v = go("Galdius");
    assert_eq!(v["quantum"]["ship"], "Aegis Gladius");
    assert_eq!(v["inexact"]["asked"], "Galdius", "{v}");
    assert!(go("Gladius").get("inexact").is_none());
}

/// Dashes and spaces left out or put in are no typo.
#[test]
fn a_name_written_together_is_found() {
    let w = World::new();
    let s = w.server();
    for (asked, name) in [
        ("fs9", "FS-9 LMG"),
        ("zz stim", "ZzStim (Hemozal)"),
        ("m5 a", "M5A Cannon"),
    ] {
        let v = ok(&s, "item", json!({"key": asked}));
        assert_eq!(v["item"]["name"], name, "{asked}: {v}");
        assert!(v.get("inexact").is_none(), "{asked}: {v}");
    }
}

/// Records without a name (packaging, props) never come before the item they belong to.
#[test]
fn unnamed_records_come_last() {
    let w = World::new();
    let s = w.server();
    for (tool, arg, key) in [
        ("how_to_obtain", "item", "/results/0/item/name"),
        ("where_to_buy", "item", "/results/0/item/name"),
        ("where_found", "item", "/results/0/item/name"),
        ("item", "key", "/item/name"),
        ("search", "query", "/rows/0/name"),
    ] {
        let mut a = json!({});
        a[arg] = json!("zzstim");
        let v = ok(&s, tool, a);
        assert_eq!(
            v.pointer(key),
            Some(&json!("ZzStim (Hemozal)")),
            "{tool}: {v}"
        );
    }
    // Asked by its class name it is still found.
    let v = ok(&s, "item", json!({"key": "carryable_packaging_zzstim_1"}));
    assert_eq!(v["item"]["key"], "Carryable_packaging_zzstim_1");
}

/// The names other answers and the game's lists use work as a question again, and places
/// read as places: a provider key's stem is no star system.
#[test]
fn ores_by_their_listed_name_at_readable_places() {
    let w = World::new();
    let s = w.server();
    let v = ok(&s, "where_mined", json!({"ore": "Quantainium (Raw)"}));
    assert_eq!(v["results"][0]["ore"], "quantainium_raw", "{v}");
    assert!(v.get("inexact").is_none(), "{v}");
    let rows = v["results"][0]["belts"]["rows"].as_array().unwrap();
    let lagrange = rows
        .iter()
        .find(|r| r["location"] == "Lagrange_B")
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(lagrange["body"], "Lagrange points");
    assert!(lagrange["system"].is_null(), "{lagrange}");
    let halo = rows.iter().find(|r| r["location"] == "AaronHalo").unwrap();
    assert_eq!(halo["system"], "Stanton");
    // Nothing of that name: said so, not only an empty list.
    let v = ok(&s, "where_mined", json!({"ore": "Zzdiamond"}));
    assert_eq!(v["matches"], 0);
    assert!(
        v["note"].as_str().unwrap().contains("named \"Zzdiamond\""),
        "{v}"
    );
}

/// "Is it illegal to carry X": a good's name asked as a crime is answered from the
/// jurisdictions' lists instead of with no crime.
#[test]
fn a_good_asked_as_a_crime_says_where_it_is_illegal() {
    let w = World::new();
    let s = w.server();
    let v = ok(&s, "law", json!({"crime": "Zz Weed"}));
    assert_eq!(v["crimes"]["total"], 0);
    assert_eq!(
        v["goods"],
        json!([{"good": "zzweed", "jurisdiction": "Zz Corporation", "rule": "prohibited"}])
    );
    let v = ok(&s, "law", json!({"crime": "zzdust"}));
    assert_eq!(v["goods"][0]["rule"], "controlled substance, class B");
    assert_eq!(v["goods"][0]["maxPossessionScu"], 0.125);
    // The jurisdiction names the class of each list and leaves out the empty ones.
    let v = ok(&s, "law", json!({"at": "Zz City"}));
    assert_eq!(
        v["jurisdiction"]["controlledSubstances"],
        json!([{"class": "B", "commodities": ["zzdust"], "maxPossessionScu": 0.125}])
    );
    assert!(
        ok(&s, "law", json!({"crime": "trespass"}))
            .get("goods")
            .is_none()
    );
}

/// What a Wikelo trade takes is the one thing asked about it; the contract records lack it.
#[test]
fn a_wikelo_contract_says_what_to_bring() {
    let w = World::new();
    let s = w.server();
    let v = ok(&s, "contract", json!({"query": "zz gun for weeds"}));
    assert_eq!(
        v["contracts"]["rows"][0]["needs"]["handIns"],
        json!([{"item": "Zz Bogleaf", "amount": 20}, {"item": "Zzium", "amount": 24, "kind": "resource"}])
    );
    let v = ok(&s, "contract", json!({"query": "zz bounty"}));
    assert!(!v.to_string().contains("\"handIns\""), "{v}");
}

/// Part of a ship's name in the item tools: the ships are offered beside the items.
#[test]
fn item_tools_offer_the_ships_of_the_same_words() {
    let w = World::new();
    let s = w.server();
    for tool in ["where_to_buy", "how_to_obtain"] {
        let v = ok(&s, tool, json!({"item": "Rover"}));
        assert_eq!(
            v["vehicles"]["names"],
            json!(["Zz Rover", "Zz Rover Mk II"]),
            "{tool}: {v}"
        );
        // The full name is the vehicle itself, an item's name no vehicle.
        let v = ok(&s, tool, json!({"item": "Zz Rover"}));
        assert!(v.get("vehicles").is_none() && v.get("vehicle").is_some());
        let v = ok(&s, tool, json!({"item": "FS-9 LMG"}));
        assert!(v.get("vehicles").is_none(), "{v}");
    }
}

/// A commodity in an item shop search: an empty list with the reason.
#[test]
fn a_commodity_is_not_reported_as_unsold() {
    let w = World::new();
    let v = ok(&w.server(), "where_to_buy", json!({"item": "Zz Mirecap"}));
    let notes = v["notes"].to_string();
    assert!(
        notes.contains("commodity") && notes.contains("--online"),
        "{v}"
    );
    let v = ok(&full(&w), "where_to_buy", json!({"item": "Zz Mirecap"}));
    assert!(v["notes"].to_string().contains("ask uex_commodity_prices"));
    let v = ok(&w.server(), "where_to_buy", json!({"item": "FS-9 LMG"}));
    assert!(v.get("notes").is_none(), "{v}");
}

/// A cached older build is compared without asking the network for the published list.
#[test]
fn a_cached_build_is_compared_offline() {
    struct Unreachable;
    impl starorg_mcp::online::Published for Unreachable {
        fn builds(&self) -> Result<Vec<starorg_mcp::online::PublishedBuild>, String> {
            Err("no network in this test".into())
        }
    }
    let w = World::new();
    ok(&w.server(), "law", json!({}));
    let mut cfg = w.config();
    cfg.published = Some(Arc::new(Unreachable));
    let s = starorg_mcp::server(cfg, None);
    let v = ok(
        &s,
        "diff",
        json!({"dataset": "law", "from_build": "4.10.200.58746"}),
    );
    assert_eq!(v["changes"]["total"], 0);
}

#[test]
fn without_an_install_every_tool_says_what_to_do() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.channels.clear();
    let s = starorg_mcp::server(cfg, None);
    for d in tool_defs(&s) {
        let name = d["name"].as_str().unwrap();
        // `site` answers from the data baked into the crate (tests/tools/sites.rs).
        if matches!(name, "status" | "builds" | "site") {
            continue;
        }
        let args = good().into_iter().find(|g| g.0 == name).unwrap().1;
        let (err, v) = call(&s, name, args);
        let v = v.as_str().unwrap();
        assert!(
            err && v.contains("--game-dir") && v.contains("--online"),
            "{name}: {v}"
        );
    }
}

/// Character names and owned blueprints appear only where `owned_by` asked for them.
#[test]
fn owned_blueprints_and_characters_only_when_asked() {
    let w = World::new();
    let s = full(&w);
    for (tool, args, _) in good() {
        let text = ok(&s, tool, args).to_string();
        assert!(
            !text.contains("Pilot_") && !text.contains("ownedBy") && !text.contains("\"owned\""),
            "{tool}: {text}"
        );
    }
    let takes: Vec<String> = tool_defs(&s)
        .iter()
        .filter(|d| d["inputSchema"]["properties"].get("owned_by").is_some())
        .map(|d| d["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        takes,
        ["contract", "reward_pools", "how_to_obtain", "blueprint"]
    );
    for tool in takes {
        let mut a = good().into_iter().find(|g| g.0 == tool).unwrap().1;
        a["owned_by"] = json!("Pilot_A");
        let v = ok(&s, &tool, a);
        assert_eq!(v["ownedBy"]["characters"], json!(["Pilot_A"]), "{tool}");
        // The other character and the account ids stay out.
        let text = v.to_string();
        assert!(
            !text.contains("Pilot_B") && !text.contains("\"111\""),
            "{text}"
        );
    }
}
