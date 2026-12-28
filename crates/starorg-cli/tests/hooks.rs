//! `hook` and `blueprints` CLI tests (addendum §2-§4) on the Wine-shaped fake tree from
//! `common`. Logs and the Smart Citizen export are synthetic: invented character names and
//! ids, invented blueprint names.
#![cfg(unix)]

mod common;

use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const LOGIN_A: &str = "<2026-03-01T10:00:00.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 100001 - accountId 900 - name Test_Pilot - state STATE_CURRENT [Team_GameServices][Login]\n";
const LOGIN_B: &str = "<2026-03-02T10:00:00.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 200002 - accountId 900 - name Alt_Pilot - state STATE_CURRENT [Team_GameServices][Login]\n";
const OTHER: &str = "<2026-03-02T10:01:00.000Z> [Notice] <Something> nickname=\"Stranger_X\" playerGEID=555 state STATE_CURRENT\n";

fn bp(t: &str, name: &str) -> String {
    format!(
        "<{t}> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [7] to queue. New queue size: 1 [Team_CoreGameplayFeatures][Missions][Comms]\n<{t}>    \"Received Blueprint: {name}: \" [7]\n"
    )
}

fn write_logs(f: &Fake) {
    let live = f.lib.join("LIVE");
    std::fs::create_dir_all(live.join("logbackups")).unwrap();
    std::fs::write(
        live.join("logbackups/Game Build(1) 01 Mar 26 (10 00 00).log"),
        format!(
            "<2026-03-01T09:59:00.000Z> Log started\n{}{LOGIN_A}{}{}",
            bp("2026-03-01T09:59:30.000Z", "[H] Early Helmet"),
            bp("2026-03-01T10:05:00.000Z", "[L] Fake Rifle 'Kestrel'"),
            bp("2026-03-01T10:06:00.000Z", "Test Armor Arms"),
        ),
    )
    .unwrap();
    std::fs::write(
        live.join("Game.log"),
        format!(
            "<2026-03-02T09:59:00.000Z> Log started\n{LOGIN_B}{OTHER}{}",
            bp("2026-03-02T10:05:00.000Z", "[M] Alt Only Core"),
        ),
    )
    .unwrap();
}

fn json_of(o: &std::process::Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    })
}

/// Played on HOTFIX: the post-exit hook puts the blueprint in LIVE's store (HOTFIX keeps
/// none), LIVE goes stale and is re-applied, and HOTFIX lists LIVE's characters with a note.
#[test]
fn postexit_puts_hotfix_blueprints_in_lives_store() {
    let f = Fake::new();
    std::fs::write(
        f.lib.join("HOTFIX/Game.log"),
        format!(
            "<2026-03-01T09:59:00.000Z> Log started\n{LOGIN_A}{}",
            bp("2026-03-01T10:05:00.000Z", "Hotfix Only Pistol"),
        ),
    )
    .unwrap();
    f.setup("LIVE");
    let (code, v) = f.json(&["apply", "--channel", "LIVE"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["hook", "postexit", "--timeout", "30"]);
    assert_eq!(code, 0, "{v}");
    let live = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap();
    assert_eq!(live["result"], "applied", "{v}");
    assert_eq!(live["owned"]["count"], 1, "{v}");
    let set: Value = serde_json::from_slice(
        &std::fs::read(f.data_dir("LIVE").join("blueprints/100001.json")).unwrap(),
    )
    .unwrap();
    let e = &set["entries"]["hotfix only pistol"];
    assert_eq!(e["sources"][0]["file"], "HOTFIX/Game.log", "{set}");
    assert!(!f.data_dir("HOTFIX").join("blueprints").exists());

    let o = f.run(&["blueprints", "characters", "--channel", "HOTFIX"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        out.contains("Test_Pilot") && out.contains("1 owned"),
        "{out}"
    );
    assert!(out.contains("HOTFIX shares LIVE's blueprints"), "{out}");
}

#[test]
fn postexit_scans_attributes_and_reapplies() {
    let f = Fake::new();
    write_logs(&f);
    f.setup("LIVE");
    let (code, v) = f.json(&["apply", "--channel", "LIVE"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["hook", "postexit", "--timeout", "30"]);
    assert_eq!(code, 0, "{v}");
    let live_scan = v["scans"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["channel"] == "LIVE")
        .unwrap();
    assert_eq!(
        live_scan["scan"]["new_blueprints"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(live_scan["scan"]["last_character"], "200002");
    let live = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap();
    // New owned blueprints for the auto character (newest session = Alt_Pilot) make the
    // channel stale, so the post-exit run re-applies.
    assert_eq!(live["result"], "applied", "{v}");
    assert_eq!(live["owned"]["mode"], "auto");
    assert_eq!(live["owned"]["characters"][0], "200002");
    assert_eq!(live["owned"]["count"], 1);
    let data = f.data_dir("LIVE").join("blueprints");
    let a: Value =
        serde_json::from_slice(&std::fs::read(data.join("100001.json")).unwrap()).unwrap();
    let names: Vec<&str> = a["entries"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(names, vec!["fake rifle 'kestrel'", "test armor arms"]);
    let un: Value =
        serde_json::from_slice(&std::fs::read(data.join("unattributed.json")).unwrap()).unwrap();
    assert!(un["entries"].get("early helmet").is_some());
    let chars = std::fs::read_to_string(data.join("characters.json")).unwrap();
    assert!(!chars.contains("Stranger_X") && !chars.contains("555"));

    // Second run: nothing new, nothing re-applied.
    let (code, v) = f.json(&["hook", "postexit", "--timeout", "30"]);
    assert_eq!(code, 0);
    let live = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap();
    assert_eq!(live["result"], "up-to-date", "{v}");

    // Switching the active character to the main makes LIVE stale again.
    let o = f.run(&["blueprints", "use", "--channel", "LIVE", "test_pilot"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let (_, v) = f.json(&["status", "--channel", "LIVE"]);
    assert_eq!(v["channels"][0]["state"], "stale", "{v}");
    assert_eq!(v["channels"][0]["reasons"][0], "owned blueprints");
    let (code, v) = f.json(&["hook", "prelaunch"]);
    assert_eq!(code, 0);
    let live = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap();
    assert_eq!(live["result"], "applied");
    assert_eq!(live["owned"]["count"], 2);
    // Characters list (local output) and an unknown character.
    let (code, v) = f.json(&["blueprints", "characters", "--channel", "LIVE"]);
    assert_eq!(code, 0);
    assert_eq!(v["characters"].as_array().unwrap().len(), 2);
    assert_eq!(v["unattributed"], 1);
    let o = f.run(&["blueprints", "use", "--channel", "LIVE", "Nobody"]);
    assert_eq!(o.status.code(), Some(2));
    let (code, v) = f.json(&[
        "apply",
        "--channel",
        "LIVE",
        "--character",
        "any",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["channels"][0]["owned"]["count"], 3);

    // A one-off pick is kept: status stays applied and the hook does not flip it back.
    let (code, v) = f.json(&["apply", "--channel", "LIVE", "--character", "any"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["channels"][0]["owned"]["count"], 3);
    assert_eq!(f.status_of("LIVE"), "applied");
    let (code, v) = f.json(&["hook", "prelaunch"]);
    assert_eq!(code, 0);
    let live = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap();
    assert_eq!(live["result"], "up-to-date", "{v}");
    // `blueprints use` ends it: the channel setting counts again.
    let o = f.run(&["blueprints", "use", "--channel", "LIVE", "test_pilot"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(f.status_of("LIVE"), "stale");
    let (code, v) = f.json(&["apply", "--channel", "LIVE"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["channels"][0]["owned"]["count"], 2);
}

/// A hook ends within its `--timeout` (plus the watchdog's short grace) whatever it is
/// doing: here a load that ignores the budget. It exits 0 with the soft report, writes
/// nothing half-way, and the next run does the work. It runs at the lowest priority with
/// few threads.
#[test]
fn hook_stops_at_its_timeout_and_the_next_run_resumes() {
    use std::time::{Duration, Instant};
    let f = Fake::new();
    f.setup("LIVE");
    let before = std::fs::read(f.ini("LIVE")).ok();
    let started = Instant::now();
    let o = f
        .cmd(&[
            "hook",
            "prelaunch",
            "--timeout",
            "3",
            "--test-slow-load-ms",
            "120000",
            "--json",
        ])
        .output()
        .unwrap();
    let took = started.elapsed();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    // 3 s budget + 2 s grace (HOOK_GRACE) + generous slack for a loaded machine; far
    // below the 120 s the load would take.
    assert!(took < Duration::from_secs(30), "took {took:?}");
    let v = json_of(&o);
    // Normally the watchdog's report; on a machine so loaded that the budget ran out
    // before the load began, the hook's own "out of time" skip. Either way: soft, nothing
    // written.
    if v["stopped"] == true {
        assert!(took >= Duration::from_secs(3), "took {took:?}");
        assert_eq!(v["exit_code"], 3, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("left for the next run"),
            "{v}"
        );
    } else {
        let live = v["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["channel"] == "LIVE")
            .unwrap();
        assert_eq!(live["result"], "skipped", "{v}");
    }
    assert_eq!(v["priority"]["class"], "background", "{v}");
    assert_eq!(v["priority"]["nice"], 19, "{v}");
    let threads = v["priority"]["threads"].as_u64().unwrap();
    assert!((1..=4).contains(&threads), "{v}");
    assert_eq!(std::fs::read(f.ini("LIVE")).ok(), before, "nothing written");
    // The next run (no slow load) does the work.
    let (code, v) = f.json(&["hook", "prelaunch", "--timeout", "60"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(live_of(&v)["result"], "applied", "{v}");
    assert_eq!(v["priority"]["nice"], 19, "{v}");
    assert_eq!(f.status_of("LIVE"), "applied");
}

/// The watchdog never cuts a write short: past the deadline it waits for the apply's
/// writes, which end with the hook's full report (and no second, "stopped" one).
#[test]
fn hook_watchdog_waits_for_a_write_in_progress() {
    use std::time::{Duration, Instant};
    let f = Fake::new();
    f.setup("LIVE");
    let go = f.base.join("go");
    let reached = f.base.join("go.reached");
    let started = Instant::now();
    let child = f
        .cmd(&[
            "hook",
            "prelaunch",
            "--timeout",
            "10",
            "--test-pause-before-cfg-until",
            go.to_str().unwrap(),
            "--json",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !reached.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "never reached the write"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // Well past the deadline and the grace, then let the write finish.
    while started.elapsed() < Duration::from_secs(14) {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::write(&go, "").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v = json_of(&o);
    assert!(v.get("stopped").is_none(), "{v}");
    assert_eq!(live_of(&v)["result"], "applied", "{v}");
    assert_eq!(f.status_of("LIVE"), "applied");
}

/// LIVE's entry in a hook report.
fn live_of(v: &Value) -> &Value {
    v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel"] == "LIVE")
        .unwrap()
}

/// A gun description, GameData naming its description key, and obtain hints for it.
fn obtain_fixture(f: &Fake) -> (PathBuf, PathBuf) {
    let mut stock = stock_bytes("Star Citizen Alpha 4.10");
    stock.extend_from_slice(
        b"item_NameTEST_Gun=Filler Gun\r\nitem_DescTEST_Gun=Filler gun text.\r\n",
    );
    std::fs::write(&f.stock, stock).unwrap();
    let gd = f.base.join("gamedata.json");
    std::fs::write(
        &gd,
        serde_json::json!({"schema": 4, "itemDescs": {"test_gun": "@item_DescTEST_Gun"}})
            .to_string(),
    )
    .unwrap();
    let hints = f.base.join("hints.json");
    std::fs::write(
        &hints,
        serde_json::json!({"items": {"test_gun": {"loot": [
            {"contents": "Large weapons crate", "rarity": "Rare", "place": "Caves"}
        ]}}})
        .to_string(),
    )
    .unwrap();
    (gd, hints)
}

/// A first build of the WHERE TO GET data that takes longer than a hook may: the hooks
/// apply the game text at once, leave those lines for later (status "where to get") and do
/// not rewrite the file while they are not ready; post-exit hands the build to the
/// detached background job, which finishes it and applies; then the hooks are up to date.
#[test]
fn slow_where_to_get_data_converges_through_the_background_job() {
    use std::time::{Duration, Instant};
    let f = Fake::new();
    let (gd, hints) = obtain_fixture(&f);
    f.setup("LIVE");
    let gd = gd.to_str().unwrap();
    let hints_arg = hints.to_str().unwrap();
    let hook = |kind: &str| {
        f.json(&[
            "--test-gamedata",
            gd,
            "--test-obtain-hints",
            hints_arg,
            "--test-slow-obtain-ms",
            "3000",
            "hook",
            kind,
            "--timeout",
            "60",
        ])
    };
    let built = f.base.join("hints.json.built");
    let desc = || {
        String::from_utf8_lossy(&std::fs::read(f.ini("LIVE")).unwrap())
            .lines()
            .find(|l| l.starts_with("item_DescTEST_Gun="))
            .unwrap()
            .to_string()
    };

    // Before launch: the game text is applied now, the WHERE TO GET lines left for later.
    let (code, v) = hook("prelaunch");
    assert_eq!(code, 0, "{v}");
    let live = live_of(&v);
    assert_eq!(live["result"], "applied", "{v}");
    assert_eq!(v["background_job"], false, "prelaunch never starts it: {v}");
    assert!(!built.exists());
    assert!(!desc().contains("WHERE TO GET"), "{}", desc());
    let (_, st) = f.json(&["status", "--channel", "LIVE"]);
    assert_eq!(
        st["channels"][0]["reasons"],
        serde_json::json!(["where to get"]),
        "{st}"
    );

    // Again before launch: not ready yet, so the file is left as it is.
    let (_, v) = hook("prelaunch");
    assert_eq!(live_of(&v)["result"], "up-to-date", "{v}");

    // After exit: handed to the background job.
    let (code, v) = hook("postexit");
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["background_job"], true, "{v}");
    let started = Instant::now();
    while f.status_of("LIVE") != "applied" {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "background job did not finish; log: {}",
            std::fs::read_to_string(f.base.join("home/cache/starorg-codex/hook-background.log"))
                .unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(built.exists());
    assert!(desc().contains("WHERE TO GET"), "{}", desc());
    // Once the job has let go of the channel, the hooks have nothing left to do.
    let started = Instant::now();
    loop {
        let (_, v) = hook("prelaunch");
        if live_of(&v)["result"] != "skipped" || started.elapsed() > Duration::from_secs(60) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let (_, v) = hook("prelaunch");
    assert_eq!(live_of(&v)["result"], "up-to-date", "{v}");
    assert!(
        live_of(&v)["warnings"]
            .as_array()
            .is_none_or(|w| w.iter().all(|w| w["kind"] != "obtain-hints")),
        "{v}"
    );
}

#[test]
fn prelaunch_is_non_fatal() {
    let f = Fake::new();
    f.setup("LIVE");
    // Stock file gone: the apply fails, the hook still exits 0 and reports the code.
    std::fs::remove_file(&f.stock).unwrap();
    let o = f.cmd(&["hook", "prelaunch", "--json"]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v = json_of(&o);
    assert_eq!(v["exit_code"], 1);
    let skipped: Vec<&str> = v["channels"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["result"] == "needs-setup")
        .map(|c| c["channel"].as_str().unwrap())
        .collect();
    assert_eq!(skipped, vec!["HOTFIX", "PTU"]);
    // No install at all: still 0.
    let o = f
        .cmd_in(&f.base.join("nowhere"), &["hook", "prelaunch"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
}

const SC_EXPORT: &str = r#"{"version": 1, "exportedAt": "2026-03-03T12:00:00.000Z", "missions": [],
  "blueprints": [
    {"name": "[CIV-S3-A] Fake Rifle ’Kestrel’", "completed": true, "favorite": true},
    {"name": "[E-S2] [H] New Visor", "completed": true, "favorite": false},
    {"name": "[L] Twin Name", "completed": true, "favorite": false},
    {"name": "Unknown Thing", "completed": true, "favorite": false},
    {"name": "Only Tracked", "completed": false, "favorite": false}
  ]}"#;

const CATALOG: &str = "bp_rifle\tFake Rifle 'Kestrel'\nbp_visor\tNew Visor\nbp_twin_1\tTwin Name\nbp_twin_2\tTwin Name\nbp_tracked\tOnly Tracked\n";

fn import_files(f: &Fake) -> (PathBuf, PathBuf) {
    let e = f.base.join("owned-blueprints.json");
    std::fs::write(&e, SC_EXPORT).unwrap();
    let c = f.base.join("catalog.tsv");
    std::fs::write(&c, CATALOG).unwrap();
    (e, c)
}

#[test]
fn import_smart_citizen_export() {
    let f = Fake::new();
    write_logs(&f);
    f.setup("LIVE");
    let (e, cat) = import_files(&f);
    let e = e.to_str().unwrap();
    let cat = cat.to_str().unwrap();
    let bp_dir = f.data_dir("LIVE").join("blueprints");

    // Dry run: report, write nothing (not even the log scan).
    let (code, v) = f.json(&[
        "blueprints",
        "import",
        e,
        "--character",
        "Test_Pilot",
        "--dry-run",
        "--test-catalog",
        cat,
    ]);
    assert_eq!(code, 0, "{v}");
    let r = &v["report"];
    assert_eq!(r["imported"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(
        r["known"].as_array().unwrap().len(),
        1,
        "rifle came from the log"
    );
    assert_eq!(r["unmatched"][0], "Unknown Thing");
    assert_eq!(r["ambiguous"][0]["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(r["not_completed"], 1);
    assert_eq!(v["written"], false);
    assert!(!bp_dir.exists(), "dry run wrote {bp_dir:?}");

    // Real import into the main (by geid).
    let (code, v) = f.json(&[
        "blueprints",
        "import",
        e,
        "--character",
        "100001",
        "--test-catalog",
        cat,
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["owned_after"], 4);
    let set: Value =
        serde_json::from_slice(&std::fs::read(bp_dir.join("100001.json")).unwrap()).unwrap();
    let rifle = &set["entries"]["fake rifle 'kestrel'"];
    assert_eq!(rifle["favorite"], true);
    let kinds: Vec<&str> = rifle["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, vec!["log", "import:smart-citizen"]);
    assert_eq!(set["entries"]["twin name"]["ambiguous"], true);
    // The alt is untouched.
    let alt: Value =
        serde_json::from_slice(&std::fs::read(bp_dir.join("200002.json")).unwrap()).unwrap();
    assert_eq!(alt["entries"].as_object().unwrap().len(), 1);

    // Again: all known, nothing deleted.
    let (_, v) = f.json(&[
        "blueprints",
        "import",
        e,
        "--character",
        "100001",
        "--test-catalog",
        cat,
    ]);
    assert_eq!(v["report"]["known"].as_array().unwrap().len(), 3);
    assert_eq!(v["owned_after"], 4);

    // Unknown character: usage error. Unsupported version: refused.
    let o = f.run(&[
        "blueprints",
        "import",
        e,
        "--character",
        "Nobody",
        "--test-catalog",
        cat,
    ]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let v2 = f.base.join("v2.json");
    std::fs::write(&v2, r#"{"version": 2, "blueprints": []}"#).unwrap();
    let o = f.run(&[
        "blueprints",
        "import",
        v2.to_str().unwrap(),
        "--character",
        "100001",
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("version 2 is not supported"));

    // No catalog (GameData has no blueprints yet): refused without --dry-run, nothing written.
    let before = std::fs::read(bp_dir.join("100001.json")).unwrap();
    let o = f.run(&["blueprints", "import", e, "--character", "100001"]);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert_eq!(std::fs::read(bp_dir.join("100001.json")).unwrap(), before);
}

/// A Windows-shaped history: CRLF logs, the main character reset between sessions (same
/// account and name, new geid). It stays one character; imports and the rescan work on it.
#[test]
fn reset_character_reimport_and_rescan() {
    let f = Fake::new();
    write_logs(&f);
    let live = f.lib.join("LIVE");
    let reset = LOGIN_A
        .replace("geid 100001", "geid 300003")
        .replace("2026-03-01T10:00:00.000Z", "2026-03-04T10:00:00.000Z");
    std::fs::write(
        live.join("logbackups/Game Build(1) 02 Mar 26 (10 00 00).log"),
        std::fs::read_to_string(live.join("Game.log")).unwrap(),
    )
    .unwrap();
    std::fs::write(
        live.join("Game.log"),
        format!(
            "<2026-03-04T09:59:00.000Z> Log started\n{reset}{}",
            bp("2026-03-04T10:05:00.000Z", "New Visor")
        )
        .replace('\n', "\r\n"),
    )
    .unwrap();
    f.setup("LIVE");
    let (code, v) = f.json(&["blueprints", "scan", "--channel", "LIVE"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["channels"][0]["scan"]["merged"][0]["into"], "300003",
        "{v}"
    );
    let (_, v) = f.json(&["blueprints", "characters"]);
    let rows = v["characters"].as_array().unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Alt_Pilot", "Test_Pilot"], "{v}");
    let main = rows.iter().find(|r| r["geid"] == "300003").unwrap();
    assert_eq!(main["owned"], 3, "both sessions: {v}");
    assert_eq!(main["active"], true, "newest session");

    // Import, then re-import the same file from memory with --replace after it shrank.
    let (e, cat) = import_files(&f);
    let (es, cats) = (e.to_str().unwrap(), cat.to_str().unwrap());
    let o = f.run(&["blueprints", "reimport", "--character", "Test_Pilot"]);
    assert_eq!(o.status.code(), Some(2), "no earlier import: {o:?}");
    let (code, v) = f.json(&[
        "blueprints",
        "import",
        es,
        "--character",
        "100001",
        "--test-catalog",
        cats,
    ]);
    assert_eq!(code, 0, "an old geid resolves: {v}");
    assert_eq!(v["character"]["geid"], "300003");
    std::fs::write(
        &e,
        SC_EXPORT.replace(
            "{\"name\": \"[L] Twin Name\", \"completed\": true, \"favorite\": false},",
            "",
        ),
    )
    .unwrap();
    let (code, v) = f.json(&[
        "blueprints",
        "reimport",
        "--character",
        "Test_Pilot",
        "--replace",
        "--dry-run",
        "--test-catalog",
        cats,
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["report"]["removed"][0], "Twin Name", "{v}");
    assert_eq!(v["written"], false);
    let (_, v) = f.json(&[
        "blueprints",
        "reimport",
        "--character",
        "Test_Pilot",
        "--replace",
        "--test-catalog",
        cats,
    ]);
    assert_eq!(v["report"]["removed"].as_array().unwrap().len(), 1, "{v}");
    let owned = v["owned_after"].as_u64().unwrap();

    // Rescan: dry run changes nothing; the real one keeps the import.
    let (code, v) = f.json(&["blueprints", "rescan", "--dry-run"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["written"], false);
    let (code, v) = f.json(&["blueprints", "rescan"]);
    assert_eq!(code, 0, "{v}");
    let d = v["report"]["characters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "300003")
        .unwrap();
    assert_eq!(d["after"].as_u64().unwrap(), owned, "{v}");
    assert!(d["removed"].as_array().unwrap().is_empty(), "{v}");
    let bp_dir = f.data_dir("LIVE").join("blueprints");
    assert!(bp_dir.join("backups").is_dir());
    assert!(!bp_dir.join("100001.json").exists());

    // Reset: a bad date is a usage error, the dry run writes nothing, the real one empties
    // the set, and neither a re-scan nor the old export brings anything back.
    let reset = ["blueprints", "reset", "--character", "Test_Pilot"];
    let o = f.run(&[&reset[..], &["--before", "soon"]].concat());
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let (code, v) = f.json(&[&reset[..], &["--dry-run"]].concat());
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["written"], false);
    assert_eq!(v["report"]["before"].as_u64().unwrap(), owned, "{v}");
    assert_eq!(v["report"]["after"], 0, "{v}");
    let (_, v) = f.json(&["blueprints", "list", "--character", "Test_Pilot"]);
    assert_eq!(v["count"].as_u64().unwrap(), owned, "{v}");
    let (code, v) = f.json(&reset);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["report"]["removed"].as_array().unwrap().len() as u64,
        owned
    );
    let (code, v) = f.json(&["blueprints", "rescan", "--replace"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["blueprints", "list", "--character", "Test_Pilot"]);
    assert_eq!(v["count"], 0, "{v}");
    let (code, v) = f.json(&[
        "blueprints",
        "reimport",
        "--character",
        "Test_Pilot",
        "--test-catalog",
        cats,
    ]);
    assert_eq!(code, 1, "an export older than the reset: {v}");
    assert_eq!(v["written"], false);
    assert!(v["report"]["before_reset"].is_string(), "{v}");
}

const PRE: &str = "#!/usr/bin/env bash\n# user's pre-launch script\nWINEPREFIX=\"${WINEPREFIX:-$HOME/games/sc}\"\necho \"user: prelaunch\"\nexit 0\n";
const POST: &str = "#!/usr/bin/env bash\necho \"user: postexit\"\n";

fn scripts(f: &Fake) -> (PathBuf, PathBuf) {
    // Like the owner's machine: the prefix holds links into a separate repo.
    let repo = f.base.join("sc-setup/prefix");
    std::fs::create_dir_all(&repo).unwrap();
    let pre = repo.join("sc-prelaunch.sh");
    let post = repo.join("sc-postexit.sh");
    std::fs::write(&pre, PRE).unwrap();
    std::fs::write(&post, POST).unwrap();
    for p in [&pre, &post] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(p, f.prefix.join(p.file_name().unwrap())).unwrap();
    }
    (pre, post)
}

fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .unwrap()
        .file_type()
        .is_symlink()
}

#[test]
fn hook_install_status_uninstall() {
    let f = Fake::new();
    let (pre, post) = scripts(&f);
    let prefix = f.prefix.to_str().unwrap();
    let (code, v) = f.json(&["hook", "status", "--prefix", prefix]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["scripts"][0]["result"], "not-installed");
    assert_eq!(v["scripts"][0]["link"], true);

    let (code, v) = f.json(&["hook", "install", "--prefix", prefix, "--bin", BIN]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["scripts"][0]["result"], "installed");
    assert_eq!(v["scripts"][1]["result"], "installed");
    assert!(Path::new(v["scripts"][0]["backup"].as_str().unwrap()).is_file());
    let text = std::fs::read_to_string(&pre).unwrap();
    assert!(text.starts_with("#!/usr/bin/env bash\n# user's pre-launch script\n"));
    assert!(
        text.ends_with("# <<< starorg-codex hook <<<\nexit 0\n"),
        "{text}"
    );
    assert!(text.contains(" hook prelaunch --game-dir "));
    assert!(
        std::fs::read_to_string(&post)
            .unwrap()
            .contains(" hook postexit ")
    );
    assert!(is_link(&f.prefix.join("sc-prelaunch.sh")));
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(&pre).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o755);
    }
    let (_, v) = f.json(&["hook", "status", "--prefix", prefix, "--bin", BIN]);
    assert_eq!(v["scripts"][0]["result"], "installed", "{v}");
    let (_, v) = f.json(&["hook", "install", "--prefix", prefix, "--bin", BIN]);
    assert_eq!(v["scripts"][0]["result"], "already-installed");
    // Different options: updated in place, still one block.
    let (_, v) = f.json(&[
        "hook", "install", "--prefix", prefix, "--bin", BIN, "--notify",
    ]);
    assert_eq!(v["scripts"][0]["result"], "updated");
    let text = std::fs::read_to_string(&pre).unwrap();
    assert_eq!(text.matches("# >>> starorg-codex hook >>>").count(), 1);
    assert!(text.contains("--notify || true"));

    let (code, v) = f.json(&["hook", "uninstall", "--prefix", prefix]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(std::fs::read_to_string(&pre).unwrap(), PRE);
    assert_eq!(std::fs::read_to_string(&post).unwrap(), POST);
    let (_, v) = f.json(&["hook", "uninstall", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "not-installed");
}

/// A block written before 0.3.0: status says what is wrong, install leaves it alone and adds
/// no second one, uninstall removes it, and install works from then on.
#[test]
fn a_block_from_before_the_rename_is_only_removed() {
    let f = Fake::new();
    let (pre, _) = scripts(&f);
    let prefix = f.prefix.to_str().unwrap();
    let old = PRE.replace(
        "exit 0\n",
        "# >>> starorg-strings hook >>>\nif command -v starorg-strings >/dev/null 2>&1; then\n    starorg-strings hook prelaunch --timeout 60 || true\nfi\n# <<< starorg-strings hook <<<\nexit 0\n",
    );
    std::fs::write(&pre, &old).unwrap();
    let (_, v) = f.json(&["hook", "status", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "broken", "{v}");
    let why = v["scripts"][0]["reason"].as_str().unwrap();
    assert!(why.contains("written before version 0.3"), "{why}");
    assert!(
        why.contains("remove it and install the hook again"),
        "{why}"
    );
    assert!(!why.contains("no longer installed"), "{why}");
    let (code, v) = f.json(&["hook", "install", "--prefix", prefix, "--bin", BIN]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["scripts"][0]["result"], "refused", "{v}");
    assert_eq!(std::fs::read_to_string(&pre).unwrap(), old);
    let (code, v) = f.json(&["hook", "uninstall", "--prefix", prefix]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["scripts"][0]["result"], "removed", "{v}");
    assert_eq!(std::fs::read_to_string(&pre).unwrap(), PRE);
    let (_, v) = f.json(&["hook", "install", "--prefix", prefix, "--bin", BIN]);
    assert_eq!(v["scripts"][0]["result"], "installed", "{v}");
}

/// Without `--bin` the block pins the `starorg-codex` found on `PATH` (as the app's Install
/// does), so the CLI and the app agree on what is current; `PATH` lookup only when none.
#[test]
fn plain_install_pins_the_cli_found_on_path() {
    let f = Fake::new();
    let (pre, _) = scripts(&f);
    let prefix = f.prefix.to_str().unwrap();
    let bin_dir = f.base.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let cli = bin_dir.join("starorg-codex");
    std::os::unix::fs::symlink(BIN, &cli).unwrap();
    let run = |path: &Path, args: &[&str]| {
        let o = f
            .cmd(args)
            .arg("--json")
            .env("PATH", path)
            .output()
            .unwrap();
        json_of(&o)
    };
    let none = f.base.join("no-such-dir");
    let v = run(&none, &["hook", "install", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "installed", "{v}");
    assert!(
        std::fs::read_to_string(&pre)
            .unwrap()
            .contains("command -v starorg-codex")
    );
    // A PATH-lookup block is outdated once a CLI is found; install pins it.
    let v = run(&bin_dir, &["hook", "status", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "outdated", "{v}");
    let v = run(&bin_dir, &["hook", "install", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "updated", "{v}");
    let text = std::fs::read_to_string(&pre).unwrap();
    assert!(text.contains(cli.to_str().unwrap()), "{text}");
    assert!(!text.contains("command -v"), "{text}");
    let v = run(&bin_dir, &["hook", "status", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "installed", "{v}");
    let v = run(&bin_dir, &["hook", "install", "--prefix", prefix]);
    assert_eq!(v["scripts"][0]["result"], "already-installed", "{v}");
}

#[test]
fn hook_refuses_game_folders_and_missing_scripts() {
    let f = Fake::new();
    let inside = f.prefix.join("drive_c/sc-prelaunch.sh");
    std::fs::write(&inside, PRE).unwrap();
    let in_game = f.lib.join("LIVE/sc-postexit.sh");
    std::fs::write(&in_game, POST).unwrap();
    let (code, v) = f.json(&[
        "hook",
        "install",
        "--prefix",
        f.prefix.to_str().unwrap(),
        "--prelaunch-script",
        inside.to_str().unwrap(),
        "--postexit-script",
        in_game.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["scripts"][0]["result"], "refused");
    assert_eq!(v["scripts"][1]["result"], "refused");
    assert_eq!(std::fs::read_to_string(&inside).unwrap(), PRE);
    assert_eq!(std::fs::read_to_string(&in_game).unwrap(), POST);
    // Nothing there: exit 4, nothing created.
    let empty = f.base.join("empty-prefix");
    std::fs::create_dir_all(&empty).unwrap();
    let (code, _) = f.json(&["hook", "install", "--prefix", empty.to_str().unwrap()]);
    assert_eq!(code, 4);
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
}

#[test]
fn installed_block_runs_from_the_script() {
    let f = Fake::new();
    let (pre, _) = scripts(&f);
    write_logs(&f);
    f.setup("LIVE");
    let o = f
        .cmd(&[
            "hook",
            "install",
            "--prefix",
            f.prefix.to_str().unwrap(),
            "--bin",
            BIN,
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    // The block passes --game-dir but not the hidden stock-file hook, so the apply tries a
    // real extraction of the fake Data.p4k and fails: the script must still go on and exit 0.
    let out = Command::new("bash")
        .arg(&pre)
        .env("WINEPREFIX", &f.prefix)
        .env("HOME", f.base.join("home"))
        .env("XDG_CONFIG_HOME", f.base.join("home/config"))
        .env("XDG_DATA_HOME", f.base.join("home/data"))
        .env_remove("STARORG_CACHE_DIR")
        .env("XDG_CACHE_HOME", f.base.join("home/cache"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("user: prelaunch"), "{stdout}");
    assert!(stderr.contains("(non-fatal)"), "{stderr}");
}

#[test]
fn game_log_import_off_reads_no_log_in_scan_or_postexit() {
    let f = Fake::new();
    write_logs(&f);
    f.setup("LIVE");
    let (code, v) = f.json(&["sync", "status"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["environment"], "production");
    assert_eq!(v["host"], "starorg.tools");
    assert_eq!(v["sync"]["import_game_log"], true);
    assert_eq!(v["sync"]["push_blueprints"], false);

    let (code, v) = f.json(&["sync", "set", "--import-game-log", "off"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["sync"]["import_game_log"], false);
    let (code, v) = f.json(&["blueprints", "scan", "--channel", "LIVE"]);
    assert_eq!(code, 0, "{v}");
    let text = v.to_string();
    assert!(text.contains("\"disabled\":true"), "{v}");
    let (code, v) = f.json(&["hook", "postexit", "--timeout", "30"]);
    assert_eq!(code, 0, "{v}");
    for s in v["scans"].as_array().unwrap() {
        assert_eq!(s["scan"]["disabled"], true, "{v}");
        assert_eq!(s["scan"]["files_read"], 0, "{v}");
    }
    assert_eq!(v["sync_pending"], false);
    let bp = f.data_dir("LIVE").join("blueprints");
    assert!(!bp.join("characters.json").exists() && !bp.join("scan.json").exists());

    // Back on: the same logs are read.
    f.json(&["sync", "set", "--import-game-log", "on"]);
    let (_, v) = f.json(&["blueprints", "scan", "--channel", "LIVE"]);
    assert!(!v.to_string().contains("\"disabled\":true"), "{v}");
    assert!(bp.join("characters.json").exists());
}

#[test]
fn sync_set_takes_starorg_env_and_postexit_leaves_the_app_a_note() {
    let f = Fake::new();
    f.setup("LIVE");
    // An exported STARORG_ENV does not ride along on an unrelated change.
    let o = f
        .cmd(&["sync", "set", "--auto", "on", "--push", "on", "--json"])
        .env("STARORG_ENV", "dev")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["environment"], "production");
    assert_eq!(v["sync"]["auto_sync"], true);
    // A bare `sync set` saves it.
    let o = f
        .cmd(&["sync", "set", "--json"])
        .env("STARORG_ENV", "dev")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["environment"], "dev");
    assert_eq!(v["host"], "dev.starorg.tools");
    assert_eq!(v["sync"]["push_blueprints"], true);
    let o = f
        .cmd(&["sync", "set", "--json"])
        .env("STARORG_ENV", "staging")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let (code, v) = f.json(&["hook", "postexit", "--timeout", "30"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["sync_pending"], true);
    let note = std::fs::read_to_string(
        f.base
            .join("home/data/starorg-codex/starorg-sync-pending.txt"),
    )
    .unwrap();
    assert!(note.lines().any(|l| l == "LIVE"), "{note}");
    // StarOrg sync covers LIVE's store only: HOTFIX acts as LIVE, PTU never syncs.
    assert!(note.lines().any(|l| l == "HOTFIX"), "{note}");
    assert!(!note.lines().any(|l| l == "PTU"), "{note}");
}
