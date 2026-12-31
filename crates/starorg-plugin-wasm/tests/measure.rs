//! Times a real `plugin.wasm` and the engine itself. Ignored: it prints numbers for the plugin
//! sandbox spec (section 7) and decides nothing.
//!
//! ```sh
//! STARORG_PLUGIN_WASM=/path/to/plugin.wasm \
//!     cargo test --release -p starorg-plugin-wasm --test measure -- --ignored --nocapture
//! ```

use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{Event, EventKind, Opaque};
use starorg_plugin_wasm::{Module, Sandbox, StopFlag};

fn event(kind: EventKind) -> Event {
    Event {
        now_ms: 1_000,
        mono_ms: 10,
        kind,
    }
}

/// A JSON array of small made-up objects, at least `len` bytes.
fn json(len: usize) -> Opaque<String> {
    let mut text = String::from("[");
    for n in 0.. {
        text.push_str(&format!(
            r#"{{"id":{n},"name":"member-{n}","hull":0.75,"on":true}}"#
        ));
        if text.len() >= len {
            break;
        }
        text.push(',');
    }
    text.push(']');
    Opaque(text)
}

#[test]
#[ignore = "prints timings; needs STARORG_PLUGIN_WASM"]
fn a_real_plugin_is_measured() {
    let path = std::env::var_os("STARORG_PLUGIN_WASM").expect("STARORG_PLUGIN_WASM");
    let bytes = std::fs::read(path).unwrap();
    let began = Instant::now();
    let module = Module::load(&bytes).unwrap();
    println!("load, {} bytes: {:?}", bytes.len(), began.elapsed());

    let start = event(EventKind::Start {
        mode: None,
        settings: None,
        secrets: None,
        grants: Vec::new(),
        data: None,
        game_running: None,
        options: Default::default(),
        random: Opaque("0".repeat(64)),
        app_version: "0.0.0".into(),
        api: "1".into(),
    });
    let mut sandbox = Sandbox::new(module);
    for what in ["first start", "second start"] {
        let answer = sandbox.start(&start, StopFlag::new());
        println!("{what}: {:?}", answer.map(|a| a.ran));
    }
    for (what, len) in [
        ("17 KB", 17 << 10),
        ("256 KB", 256_000),
        ("4 MiB", 4_190_000),
    ] {
        let text = event(EventKind::WsText { body: json(len) });
        let mut runs: Vec<Duration> = Vec::new();
        for _ in 0..5 {
            // A fresh budget each time: the times are wanted, not the verdict.
            sandbox.clear_failure();
            let _ = sandbox.start(&start, StopFlag::new());
            match sandbox.send(&text) {
                Ok(answer) => runs.push(answer.ran),
                Err(e) => println!("{what}: {e}"),
            }
        }
        println!("{what} of JSON: {runs:?}");
    }
}

/// The most a relay may send the Telemetry relay plugin: a room of 64 with 1024 squad entries of
/// 1 KiB in one `snap` just under the 4 MiB a receiving socket takes. `dense`: the room for the
/// rest is many small values instead of a few long texts, which costs a parser the most.
fn full_room(dense: bool) -> String {
    let pad = |n: usize| {
        if dense {
            let unit = r#"{"k":1,"v":[0.5,true]},"#;
            format!("[{}0]", unit.repeat(n / unit.len()))
        } else {
            format!("\"{}\"", "x".repeat(n))
        }
    };
    let t = 1_000_000;
    let kind = |name: &str, head: &str| {
        format!(
            r#""{name}":{{"ts":{t},"data":{{{head},"pad":{}}}}}"#,
            pad(15_000)
        )
    };
    let members = (0..64).map(|n| {
        let frame = kind(
            "frame",
            r#""shared":["ship","pilot","flight","location"],"vehicle":{"state":{"class_name":"RSI_Perseus","health":0.5}},"actor":{"vitals":{"health":{"current":50,"max":100}}}"#,
        );
        let signals = kind("signals", r#""own_ship":{"display":"RSI Perseus"},"zone":{"text":"Area18"}"#);
        let session = kind("session", r#""system":"Stanton""#);
        format!(r#""Pilot{n:03}":{{{frame},{signals},{session}}}"#)
    });
    let members: Vec<String> = members.collect();
    let squads = (0..1024).map(|n| {
        let (id, data) = if n < 32 {
            (
                format!("s:q{n:02}"),
                format!(
                    r#""kind":"squad","name":"Squad {n}","type":"flight","parent":"q{:02}""#,
                    (n + 31) % 32
                ),
            )
        } else {
            (
                format!("m:pilot{:03}", n - 32),
                format!(
                    r#""kind":"member","name":"Pilot{:03}","squad":"q{:02}","lead":true"#,
                    n - 32,
                    n % 32
                ),
            )
        };
        let rest = pad(1024 - data.len() - 40);
        format!(r#"{{"id":"{id}","exp":2000000,"data":{{{data},"pad":{rest}}}}}"#)
    });
    let squads: Vec<String> = squads.collect();
    format!(
        r#"{{"op":"snap","now":{t},"room":{{"owner":"9"}},"members":{{{}}},"topics":{{"squads":[{}]}}}}"#,
        members.join(","),
        squads.join(",")
    )
}

/// The relay plugin, given `memory` bytes, in the room of [`full_room`].
fn connected(memory: usize) -> Sandbox {
    use starorg_plugin_api::wasm::{Mode, Secrets, StartSettings};
    let path = std::env::var_os("STARORG_PLUGIN_WASM").expect("STARORG_PLUGIN_WASM");
    let bytes = std::fs::read(path).unwrap();
    let start = event(EventKind::Start {
        mode: Some(Mode::PublishReceive),
        settings: Some(Box::new(StartSettings {
            room: Opaque("alpha".into()),
            name: None,
            room_id: None,
        })),
        secrets: Some(Secrets {
            // Made up; the account 1 with no end.
            token: Some(Opaque("e30.eyJzdWIiOiIxIn0.bWFkZS11cA".into())),
            pass: None,
            invite: None,
        }),
        grants: Vec::new(),
        data: None,
        game_running: None,
        options: Default::default(),
        random: Opaque("0".repeat(64)),
        app_version: "2.3.0".into(),
        api: "1".into(),
    });
    let welcome = r#"{"op":"welcome","v":2,"caps":["recv","help"],"room":"alpha","role":"pub","name":"Pilot000","limits":{"msg":65536,"rate":60,"kinds":16}}"#;
    let mut sandbox = Sandbox::new(Module::load_capped(&bytes, memory).unwrap());
    sandbox.start(&start, StopFlag::new()).unwrap();
    sandbox.send(&event(EventKind::WsOpen {})).unwrap();
    sandbox.send(&text(welcome)).unwrap();
    sandbox
}

fn text(t: &str) -> Event {
    event(EventKind::WsText {
        body: Opaque(t.into()),
    })
}

/// The relay plugin with [`full_room`]: the time of the message, of the one after it, and the
/// smallest memory it goes through with.
#[test]
#[ignore = "prints timings; needs STARORG_PLUGIN_WASM of the relay plugin"]
fn a_full_room_is_measured() {
    for dense in [false, true] {
        let room = full_room(dense);
        assert!(room.len() < 4 << 20, "{}", room.len());
        let mut runs = Vec::new();
        for _ in 0..5 {
            let mut sandbox = connected(starorg_plugin_wasm::MAX_MEMORY);
            let twice = [&room, &room].map(|r| sandbox.send(&text(r)).map(|a| a.ran));
            runs.push(twice);
        }
        println!("dense: {dense}, {} bytes, twice each: {runs:?}", room.len());
        let least = (4..=64).find(|mib| {
            let mut sandbox = connected(mib << 20);
            (0..3).all(|_| {
                let ok = sandbox.send(&text(&room)).is_ok();
                ok && sandbox.counters().no_room == 0
            })
        });
        println!("  the least memory it goes through with: {least:?} MiB");
    }
}

/// A relay that sends 480 small messages a second into a full room: how much of its budget (2 s of
/// work in 10 s) the relay plugin needs. The clock it is told is made up, the work is real.
#[test]
#[ignore = "prints timings; needs STARORG_PLUGIN_WASM of the relay plugin"]
fn a_flood_of_small_messages_is_measured() {
    for changes in [false, true] {
        let mut sandbox = connected(starorg_plugin_wasm::MAX_MEMORY);
        sandbox.send(&text(&full_room(false))).unwrap();
        let mut runs = Vec::new();
        for n in 0..4800u64 {
            let health = if changes { n % 90 + 1 } else { 50 };
            let mut one = text(&format!(
                r#"{{"op":"state","member":"Pilot{:03}","kind":"frame","ts":{},"data":{{"shared":["pilot"],"actor":{{"vitals":{{"health":{{"current":{health},"max":100}}}}}}}}}}"#,
                n % 64,
                1_000_001 + n
            ));
            one.now_ms += n * 1000 / 480;
            one.mono_ms += n * 1000 / 480;
            match sandbox.send(&one) {
                Ok(a) => runs.push(a.ran),
                Err(e) => panic!(
                    "message {n}: {e}, after {:?}",
                    runs.iter().sum::<Duration>()
                ),
            }
        }
        let sum: Duration = runs.iter().sum();
        runs.sort();
        println!(
            "changes: {changes}: {sum:?} of work for 10 s, median {:?}, longest {:?}",
            runs[runs.len() / 2],
            runs[runs.len() - 1]
        );
    }
}

/// How far past its deadline a guest gets: the time of one fuel slice, for the instructions
/// that do the most for their fuel.
#[test]
#[ignore = "prints timings"]
fn a_slice_is_measured() {
    let start = event(EventKind::Start {
        mode: None,
        settings: None,
        secrets: None,
        grants: Vec::new(),
        data: None,
        game_running: None,
        options: Default::default(),
        random: Opaque("0".repeat(64)),
        app_version: "0.0.0".into(),
        api: "1".into(),
    });
    for (what, step) in [
        ("empty loop", ""),
        (
            "scattered loads",
            "(local.set $x (i32.add (i32.const 40503) (i32.mul (i32.const 1664525)
                (i32.xor (local.get $x) (i32.load (i32.and (local.get $x) (i32.const 0x3fffffc)))))))",
        ),
        (
            "64 MiB fills",
            "(memory.fill (i32.const 0) (i32.const 1) (i32.const 0x4000000))",
        ),
        (
            "32 MiB copies",
            "(memory.copy (i32.const 0) (i32.const 0x2000000) (i32.const 0x2000000))",
        ),
    ] {
        let bytes = wat::parse_str(format!(
            r#"(module (memory (export "memory") 1024) (global $started (mut i32) (i32.const 0))
                (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
                (func (export "so_free") (param i32 i32))
                (func (export "so_event") (param i32 i32 i32 i32) (result i64) (local $x i32)
                    (if (i32.eqz (global.get $started))
                        (then (global.set $started (i32.const 1)) (return (i64.const 0))))
                    (loop $l {step} (br $l)) (unreachable)))"#
        ))
        .unwrap();
        let mut sandbox = Sandbox::new(Module::load(&bytes).unwrap());
        let mut late: Vec<Duration> = Vec::new();
        for _ in 0..5 {
            sandbox.clear_failure();
            sandbox.start(&start, StopFlag::new()).unwrap();
            let began = Instant::now();
            sandbox.send(&event(EventKind::Timer { slot: 0 })).unwrap_err();
            late.push(began.elapsed().saturating_sub(starorg_plugin_wasm::DEADLINE));
        }
        println!("{what}: past the deadline by {late:?}");
    }
    // The longest load: 4 MiB of code, validated in one go.
    let body = "(drop (i32.const 1))".repeat(33_000);
    let funcs = format!("(func {body})").repeat(41);
    let bytes = wat::parse_str(format!(
        r#"(module (memory (export "memory") 1) {funcs}
            (func (export "so_alloc") (param i32) (result i32) (i32.const 0))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0)))"#
    ))
    .unwrap();
    let began = Instant::now();
    Module::load(&bytes).unwrap();
    println!("load, {} bytes: {:?}", bytes.len(), began.elapsed());
}

/// What a plugin makes the host hold beyond its 64 MiB: translated code, which stays with the
/// module, and the spare room of a grown memory.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "prints memory use; run it alone (--exact)"]
fn host_memory_is_measured() {
    // Resident and address space, in kB.
    fn held() -> (i64, i64) {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let read = |name: &str| {
            let line = status.lines().find(|l| l.starts_with(name)).unwrap();
            line.split_whitespace().nth(1).unwrap().parse().unwrap()
        };
        (read("VmRSS:"), read("VmSize:"))
    }
    let since = |(rss, size): (i64, i64)| {
        let now = held();
        format!(
            "resident {:+} kB, address space {:+} kB",
            now.0 - rss,
            now.1 - size
        )
    };
    let start = event(EventKind::Start {
        mode: None,
        settings: None,
        secrets: None,
        grants: Vec::new(),
        data: None,
        game_running: None,
        options: Default::default(),
        random: Opaque("0".repeat(64)),
        app_version: "0.0.0".into(),
        api: "1".into(),
    });
    let guest = |memory: u32, fields: &str, on_event: &str| {
        wat::parse_str(format!(
            r#"(module (memory (export "memory") {memory}) {fields}
                (global $started (mut i32) (i32.const 0))
                (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
                (func (export "so_free") (param i32 i32))
                (func (export "so_event") (param i32 i32 i32 i32) (result i64)
                    (if (i32.eqz (global.get $started))
                        (then (global.set $started (i32.const 1)) (return (i64.const 0))))
                    {on_event} (i64.const 0)))"#
        ))
        .unwrap()
    };
    let timer = event(EventKind::Timer { slot: 0 });

    // 3.9 MB of calls in 14 functions, each just under the cap of one step.
    let body = "(call $nop)".repeat(139_000);
    let mut fields = String::from("(func $nop)");
    let mut calls = String::new();
    for n in 0..14 {
        fields.push_str(&format!("(func $f{n} {body})"));
        calls.push_str(&format!("(call $f{n})"));
    }
    let bytes = guest(1, &fields, &calls);
    drop((body, fields, calls));
    let mut sandbox = Sandbox::new(Module::load(&bytes).unwrap());
    sandbox.start(&start, StopFlag::new()).unwrap();
    let before = held();
    sandbox.send(&timer).unwrap();
    println!(
        "translated code of {} bytes: {}",
        bytes.len(),
        since(before)
    );
    sandbox.end();
    println!("  after the instance ended: {}", since(before));
    drop(sandbox);
    // The allocator may keep the pages for itself, so what counts is that a second and a third
    // module take no more.
    for n in 2..=5 {
        let mut sandbox = Sandbox::new(Module::load(&bytes).unwrap());
        sandbox.start(&start, StopFlag::new()).unwrap();
        sandbox.send(&timer).unwrap();
        println!(
            "  the last one dropped, module {n} translated: {}",
            since(before)
        );
    }

    // One page more than declared, all of it written.
    let grow = "(drop (memory.grow (i32.const 1)))
        (memory.fill (i32.const 0) (i32.const 1) (i32.const 0x4000000))";
    let mut sandbox = Sandbox::new(Module::load(&guest(1023, "", grow)).unwrap());
    let before = held();
    sandbox.start(&start, StopFlag::new()).unwrap();
    println!("memory of 1023 pages: {}", since(before));
    sandbox.send(&timer).unwrap();
    println!("  grown by one and written: {}", since(before));
}
