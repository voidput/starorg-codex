//! `starorg-codex mcp` against a real install, before each release: does every tool answer,
//! about the thing asked, with numbers that agree with each other and (when given) with the
//! published dump of the same build, which another program extracted? Prints what was
//! checked and every tool's answer size and time.
//!
//! - `STARORG_GAME_DIR`: the folder that holds `LIVE` (read only);
//! - `STARORG_MCP_CHECK_DIR`: optional, a folder for the cache, kept between runs (else a
//!   temporary one: the first questions then read the game data, a minute or so);
//! - `STARORG_DUMP_DIR`: optional, `voidput/sc-gamedata-dumps` checked out at the tag of the
//!   installed LIVE build;
//! - UEX files in `<cache>/starorg-codex/mcp/uex/` are used when they are there.
//!
//! ```sh
//! git clone --depth 1 -b <build> https://github.com/voidput/sc-gamedata-dumps /tmp/dump
//! STARORG_GAME_DIR=.../StarCitizen STARORG_DUMP_DIR=/tmp/dump \
//!   cargo test --release -p starorg-cli --test mcp_real -- --ignored --nocapture
//! ```
#![cfg(unix)]

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_starorg-codex");

/// The largest answer a default question may give, in bytes. An assistant reads all of it.
const MAX_ANSWER: usize = 30_000;
/// A question about data already read answers within this.
const MAX_WARM: Duration = Duration::from_secs(5);

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    sizes: BTreeMap<String, (usize, Duration, usize)>,
    checked: usize,
    wrong: Vec<String>,
}

impl Mcp {
    fn start(game: &str, dir: &Path) -> Self {
        let mut child = Command::new(BIN)
            .args(["--game-dir", game, "mcp"])
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env_remove("STARORG_CACHE_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        Self {
            stdin: child.stdin.take().unwrap(),
            out: BufReader::new(child.stdout.take().unwrap()),
            child,
            sizes: BTreeMap::new(),
            checked: 0,
            wrong: Vec::new(),
        }
    }

    fn ask(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let started = Instant::now();
        writeln!(
            self.stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}})
        )
        .unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        let took = started.elapsed();
        let v: Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("{tool} {args}: {e}: the server is gone"));
        let text = v["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{tool} {args}: {v}"));
        let e = self.sizes.entry(tool.into()).or_default();
        *e = (e.0.max(text.len()), e.1.max(took), e.2 + 1);
        if v["result"]["isError"] == json!(true) {
            return Err(text.to_string());
        }
        Ok(serde_json::from_str(text).unwrap())
    }

    fn ok(&mut self, tool: &str, args: Value) -> Value {
        match self.ask(tool, args.clone()) {
            Ok(v) => v,
            Err(e) => {
                self.check(false, || format!("{tool} {args}: {e}"));
                Value::Null
            }
        }
    }

    fn check(&mut self, right: bool, what: impl FnOnce() -> String) {
        self.checked += 1;
        if !right {
            let w = what();
            println!("WRONG\t{w}");
            self.wrong.push(w);
        }
    }

    fn same(&mut self, what: &str, got: Option<f64>, want: Option<f64>) {
        let right = match (got, want) {
            (Some(a), Some(b)) => (a - b).abs() <= 0.001 * b.abs().max(1.0),
            (a, b) => a == b,
        };
        self.check(right, || format!("{what}: {got:?}, expected {want:?}"));
    }
}

fn num(v: &Value, path: &str) -> Option<f64> {
    v.pointer(path).and_then(Value::as_f64)
}

fn rows<'v>(v: &'v Value, path: &str) -> &'v [Value] {
    v.pointer(path)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// About forty of `list`, spread over it.
fn sample(list: &[Value]) -> impl Iterator<Item = &Value> {
    list.iter().step_by((list.len() / 40).max(1))
}

#[test]
#[ignore = "needs a real install in STARORG_GAME_DIR"]
fn answers_hold_on_the_installed_build() {
    let game = std::env::var("STARORG_GAME_DIR").expect("STARORG_GAME_DIR");
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("STARORG_MCP_CHECK_DIR")
        .map_or_else(|| tmp.path().to_path_buf(), PathBuf::from);
    let mut m = Mcp::start(&game, &dir);
    names(&mut m);
    agree(&mut m);
    places(&mut m);
    if let Some(d) = std::env::var_os("STARORG_DUMP_DIR") {
        against_the_dump(&mut m, Path::new(&d));
    }
    questions(&mut m);
    println!("TOOL\tlargest answer (bytes)\tslowest (ms)\tquestions");
    for (t, (size, took, n)) in &m.sizes {
        println!("{t}\t{size}\t{}\t{n}", took.as_millis());
    }
    let Mcp {
        mut child,
        stdin,
        checked,
        wrong,
        ..
    } = m;
    drop(stdin);
    assert!(child.wait().unwrap().success());
    println!("{checked} checked, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A name as people type it reaches the thing they mean, or the answer says it guessed.
fn names(m: &mut Mcp) {
    // (asked, words the answer's name must hold, whether it is a guess)
    for (asked, holds, guess) in [
        ("Gladius", "Gladius", false),
        ("gladuis", "Gladius", true),
        ("Cutlass", "Drake Cutlass", false),
        ("Constellation", "Constellation", false),
        ("Hornet", "Anvil", false),
        ("Idris", "Idris", false),
        ("Zeus", "RSI Zeus", false),
        ("C2", "Hercules", false),
        ("Caterpillar", "Caterpillar", false),
        ("300i", "300i", false),
        ("FS-9", "FS-9", false),
        ("fs9", "FS-9", false),
        ("P4 AR", "P4-AR", false),
        ("arrowhead", "Arrowhead", false),
        ("Atlas", "Atlas", false),
        ("med pen", "MedPen", false),
        ("medpens", "MedPen", true),
        ("pembroke", "Pembroke", false),
        ("FR66", "FR-66", false),
        ("VK-00", "VK-00", false),
        ("cf337", "CF-337", false),
        ("fire extinguisher", "Extinguisher", false),
        ("multitool", "Multi", false),
    ] {
        let v = m.ok("item", json!({"key": asked}));
        let name = v
            .pointer("/item/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        let key = v.pointer("/item/key").and_then(Value::as_str).unwrap_or("");
        m.check(name.contains(holds) && name != key, || {
            format!("item {asked:?} answered {name:?}")
        });
        m.check(guess == v.get("inexact").is_some(), || {
            format!("item {asked:?}: inexact should be {guess}")
        });
    }
    for (asked, holds) in [
        ("C2", "C2"),
        ("Hercules C2", "C2"),
        ("cutlass", "Cutlass"),
        ("titan", "Titan"),
        ("Taurus", "Taurus"),
        ("hull c", "Hull C"),
        ("raft", "RAFT"),
        ("Freelancer MAX", "Freelancer MAX"),
    ] {
        let v = m.ok("cargo", json!({"ship": asked}));
        let ship = v["ship"].as_str().unwrap_or("");
        m.check(ship.contains(holds), || {
            format!("cargo {asked:?} answered {ship:?}")
        });
        let i = m.ok("item", json!({"key": ship}));
        m.same(
            &format!("cargo of {ship}, cargo and item"),
            num(&v, "/cargoScu"),
            num(&i, "/stats/totals/cargoScu"),
        );
    }
    // Every ore by its key, its plain name and its listed name.
    let table = m.ok("voice_guide", json!({"kinds": ["ores"]}));
    for o in rows(&table, "/names/ores") {
        let name = o["name"].as_str().unwrap_or("").to_string();
        for asked in [name.clone(), format!("{name} (Raw)")] {
            let v = m.ok("where_mined", json!({"ore": asked}));
            m.check(!rows(&v, "/results").is_empty(), || {
                format!("where_mined {asked:?} found nothing")
            });
        }
    }
}

/// Two tools, or two numbers of one answer, that must agree.
fn agree(m: &mut Mcp) {
    let guns = m.ok(
        "dataset_read",
        json!({"dataset": "weapons", "collection": "fpsWeapons", "limit": 50}),
    );
    for r in rows(&guns, "/records/rows") {
        let r = &r["record"];
        let name = r["name"].as_str().unwrap_or("?").to_string();
        let (Some(dps), Some(kept)) = (num(r, "/dps"), num(r, "/sustainedDps")) else {
            continue;
        };
        m.check(kept <= dps * 1.001, || {
            format!("{name}: sustained {kept} above its {dps} dps")
        });
        m.check(dps < 100_000.0, || format!("{name}: {dps} dps"));
    }
    for q in ["bounty", "a", "e"] {
        let v = m.ok("reward_pools", json!({"query": q, "limit": 50}));
        for p in rows(&v, "/pools/rows") {
            let list = rows(p, "/blueprints");
            if p["blueprintCount"].as_u64() != Some(list.len() as u64) {
                continue;
            }
            let sum: f64 = list.iter().filter_map(|b| b["share"].as_f64()).sum();
            m.check((sum - 1.0).abs() < 0.01, || {
                format!("pool {}: shares add up to {sum}", p["pool"])
            });
        }
    }
    for item in [
        "FS-9 LMG",
        "MedPen (Hemozal)",
        "Karna Rifle",
        "Pembroke Helmet",
    ] {
        let v = m.ok("where_found", json!({"item": item, "limit": 50}));
        let odds: Vec<f64> = rows(&v, "/results/0/areas/rows")
            .iter()
            .filter_map(|r| r["oddsPerBox"].as_f64())
            .collect();
        m.check(odds.iter().all(|o| (0.0..=1.0).contains(o)), || {
            format!("{item}: odds outside 0 to 1")
        });
        m.check(odds.is_sorted_by(|a, b| a >= b), || {
            format!("{item}: the best odds are not first")
        });
        let buy = m.ok("where_to_buy", json!({"item": item, "limit": 50}));
        let prices: Vec<f64> = rows(&buy, "/results/0/shops/rows")
            .iter()
            .filter_map(|r| r["priceBuy"].as_f64())
            .collect();
        m.check(prices.is_sorted(), || {
            format!("{item}: the cheapest shop is not first")
        });
        let get = m.ok("how_to_obtain", json!({"item": item}));
        let cheapest = rows(&get, "/results/0/rows")
            .iter()
            .filter(|r| r["method"] == "buy")
            .find_map(|r| r["price"].as_f64());
        m.same(
            &format!("{item}: price in how_to_obtain and where_to_buy"),
            cheapest,
            prices.first().copied(),
        );
    }
    // A signature of the table is found again, alone and as a cluster of three.
    let t = m.ok("scan_signature", json!({}));
    for r in rows(&t, "/signatures") {
        let Some(sig) = r["signature"].as_f64() else {
            continue;
        };
        for n in [1.0, 3.0] {
            let v = m.ok("scan_signature", json!({"signature": sig * n}));
            m.check(
                v.get("inexact").is_none()
                    && rows(&v, "/matches")
                        .iter()
                        .any(|x| x["signature"].as_f64() == Some(sig)),
                || format!("scan_signature {} does not name {sig}", sig * n),
            );
        }
    }
}

/// Places and distances.
fn places(m: &mut Mcp) {
    for ore in [
        "Quantainium",
        "Laranite",
        "Gold",
        "Hadanite",
        "Beryl",
        "Tungsten",
    ] {
        let v = m.ok("where_mined", json!({"ore": ore, "limit": 50}));
        for b in rows(&v, "/results/0/belts/rows") {
            let system = b["system"].as_str();
            m.check(
                system.is_none_or(|s| ["Stanton", "Pyro", "Nyx"].contains(&s)),
                || format!("where_mined {ore}: {system:?} is no star system"),
            );
            let body = b["body"].as_str().unwrap_or("");
            m.check(!body.is_empty() && !body.contains('_'), || {
                format!("where_mined {ore}: place {body:?}")
            });
        }
    }
    let mut km = |a: &str, b: &str| -> f64 {
        let v = m.ok("travel", json!({"from": a, "to": b, "ship": "Gladius"}));
        num(&v, "/distance/km").unwrap_or(-1.0)
    };
    let (ab, ba, bc, ac) = (
        km("Hurston", "Crusader"),
        km("Crusader", "Hurston"),
        km("Crusader", "microTech"),
        km("Hurston", "microTech"),
    );
    m.check(ab > 0.0 && ab == ba, || format!("there {ab}, back {ba}"));
    m.check(ac <= ab + bc + 1.0, || {
        format!("a detour is shorter: {ac} against {ab} + {bc}")
    });
    for (place, holds) in [
        ("Lorville", "Hurston"),
        ("Area18", "ArcCorp"),
        ("Orison", "Crusader"),
        ("New Babbage", "microTech"),
    ] {
        let v = m.ok("law", json!({"at": place}));
        let j = v
            .pointer("/jurisdiction/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        m.check(j.contains(holds), || format!("law at {place}: {j:?}"));
    }
}

/// The published dump of the same build: made by sc-gamedata, not by this program.
fn against_the_dump(m: &mut Mcp, dump: &Path) {
    let read = |n: &str| -> Value {
        let p = dump.join(format!("data/game-{n}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
    };
    let status = m.ok("status", json!({}));
    let ships = read("ships");
    assert_eq!(
        status["channels"][0]["build"], ships["_build"],
        "the dump is of another build"
    );
    let class = |r: &Value| -> String {
        let n = r["recordName"].as_str().unwrap_or("");
        n.rsplit('.').next().unwrap_or(n).to_string()
    };
    for d in sample(rows(&ships, "/vehicles")) {
        let key = class(d);
        let v = m.ok("item", json!({"key": key}));
        m.check(v["item"]["name"] == d["displayName"], || {
            format!("{key}: named {}", v["item"]["name"])
        });
        for f in [
            "crewSize",
            "totals/cargoScu",
            "totals/shieldHealth",
            "totals/weaponDps",
            "totals/missiles",
            "totals/missileDamage",
            "flight/scmSpeed",
            "flight/maxSpeed",
            "armor/health",
        ] {
            let path = format!("/{f}");
            m.same(
                &format!("{key} {f}"),
                num(&v["stats"], &path),
                num(d, &path),
            );
        }
    }
    let weapons = read("weapons");
    for list in ["/shipWeapons", "/fpsWeapons"] {
        for d in sample(rows(&weapons, list)) {
            let key = class(d);
            // A record item-tags and the components lack (a test gun) is no item.
            let Ok(v) = m.ask("item", json!({"key": key})) else {
                continue;
            };
            // Nor has a prop that only looks like a gun a type, or stats of its own.
            if v["item"]["key"].as_str() != Some(key.as_str()) || v["item"]["type"].is_null() {
                continue;
            }
            for f in [
                "alpha",
                "fireRate",
                "dps",
                "sustainedDps",
                "overheatSeconds",
                "range",
                "burst/shots",
                "burst/damage",
            ] {
                let path = format!("/{f}");
                m.same(
                    &format!("{key} {f}"),
                    num(&v["stats"]["record"], &path),
                    num(d, &path),
                );
            }
        }
    }
    let obtain = read("item-obtain");
    let items = obtain["items"].as_object().unwrap();
    for (key, d) in items.iter().step_by((items.len() / 60).max(1)) {
        let v = m.ok("where_found", json!({"item": key, "limit": 1}));
        let Some(r) = rows(&v, "/results").iter().find(|r| {
            r["item"]["key"]
                .as_str()
                .is_some_and(|k| k.eq_ignore_ascii_case(key))
        }) else {
            m.check(false, || format!("where_found {key}: another item"));
            continue;
        };
        m.same(
            &format!("{key} loot areas"),
            num(r, "/areas/total"),
            Some(num(d, "/areasTotal").unwrap_or(0.0)),
        );
        let best = num(d, "/loot/0/2");
        let got = num(r, "/areas/rows/0/oddsPerBox");
        m.check(
            match (got, best) {
                (Some(a), Some(b)) => (a - b).abs() < 0.001,
                (a, b) => a == b,
            },
            || format!("{key} best odds: {got:?}, expected {best:?}"),
        );
    }
    let law = read("law");
    for c in rows(&law, "/crimes") {
        let name = c["displayName"].as_str().unwrap_or("").to_string();
        let v = m.ok("law", json!({"crime": name, "limit": 50}));
        let r = rows(&v, "/crimes/rows")
            .iter()
            .find(|r| r["record"] == c["name"]);
        m.same(
            &format!("crime {name}"),
            r.and_then(|r| num(r, "/crimeStatPoints")),
            num(c, "/parameters/felonyMerits"),
        );
    }
    for b in rows(&read("bodies"), "/bodies") {
        let Some(name) = b["name"].as_str() else {
            continue;
        };
        let v = m.ok("planet", json!({"body": name}));
        m.same(
            &format!("{name} pressure"),
            num(&v, "/body/atmosphere/pressureAtm"),
            num(b, "/atmosphere/pressure"),
        );
        m.same(
            &format!("{name} radius"),
            num(&v, "/body/radiusKm"),
            num(b, "/radius").map(|r| (r / 1000.0).round()),
        );
    }
}

/// Questions as people ask them, asked twice: an answer, not too long to read, quick once
/// the data is there, and nothing of the person in it.
fn questions(m: &mut Mcp) {
    let home = std::env::var("HOME").unwrap_or_default();
    for (tool, args) in [
        ("where_mined", json!({"ore": "quantanium"})),
        ("planet", json!({"body": "Daymar"})),
        ("planet", json!({"body": "Nyx I"})),
        ("site", json!({"query": "Liberated Stronghold Sigma"})),
        ("site", json!({"query": "rock cave", "body": "Daymar"})),
        ("search", json!({"query": "shield"})),
        ("item", json!({"key": "Gallant"})),
        ("compare", json!({"keys": ["FR-66", "AllStop"]})),
        (
            "compare",
            json!({"keys": ["Gladius", "Arrow", "Buccaneer"]}),
        ),
        (
            "where_to_buy",
            json!({"item": "MedPen", "place": "Lorville"}),
        ),
        ("where_to_buy", json!({"place": "Orison"})),
        ("where_to_buy", json!({"place": "Pyro"})),
        ("where_to_buy", json!({"item": "Cutlass"})),
        ("where_to_buy", json!({"item": "Laranite"})),
        ("where_found", json!({"item": "railgun"})),
        ("where_found", json!({"item": "sunset berry"})),
        ("how_to_obtain", json!({"item": "Arrowhead"})),
        ("how_to_obtain", json!({"item": "undersuit"})),
        ("law", json!({"crime": "widow"})),
        ("law", json!({"crime": "homicide"})),
        ("reputation", json!({"faction": "bounty hunters guild"})),
        ("reward_pools", json!({"query": "P8-AR"})),
        ("blueprint", json!({"item": "P8-AR", "quality": 700})),
        ("blueprint", json!({"material": "iron"})),
        ("blueprint", json!({})),
        ("wikelo", json!({})),
        ("wikelo", json!({"wants": "Wikelo Favor"})),
        ("wikelo", json!({"reward": "Idris"})),
        ("contract", json!({"query": "wikelo"})),
        ("contract", json!({"query": "bounty"})),
        ("contract", json!({"query": "hauling"})),
        ("mission", json!({"query": "bounty"})),
        ("mission", json!({"query": "salvage"})),
        (
            "travel",
            json!({"from": "Lorville", "to": "New Babbage", "ship": "Cutlass"}),
        ),
        ("cargo", json!({"min_scu": 100})),
        ("refine", json!({"ore": "quantanium"})),
        ("scan_signature", json!({"signature": 11520})),
        ("string", json!({"search": "gladius"})),
        ("rules", json!({"topic": "quantum"})),
        ("rules", json!({"topic": "salvage"})),
        ("datasets", json!({})),
        ("status", json!({})),
    ] {
        m.ok(tool, args.clone());
        let started = Instant::now();
        let v = m.ok(tool, args.clone()).to_string();
        let took = started.elapsed();
        m.check(took < MAX_WARM, || {
            format!(
                "{tool} {args}: {} ms on data already read",
                took.as_millis()
            )
        });
        m.check(v.len() < MAX_ANSWER, || {
            format!("{tool} {args}: {} bytes", v.len())
        });
        m.check(home.len() < 4 || !v.contains(&home), || {
            format!("{tool} {args}: names the home folder")
        });
    }
}
