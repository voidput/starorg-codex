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
