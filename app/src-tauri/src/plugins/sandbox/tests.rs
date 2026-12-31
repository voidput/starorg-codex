//! The slot table, a package run through the plugin host, and the engine rows of the
//! hostile-plugin table (spec section 16) through the runner. Every guest is WebAssembly text
//! in this file, assembled here; no value is a real one.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use starorg_core::source::plugin_index::PluginSource;
use starorg_plugin_api::wasm::{Action, EventKind, Opaque, StopReason as WireReason};
use starorg_plugin_api::{Manifest, PluginState, WaitCause};
use starorg_plugin_host::installed::{self, Given, Installed, Origin};
use starorg_plugin_host::package::{KeyId, Package};
use starorg_plugin_host::sandbox::{
    Control, Cx, Ended, EventSink, Failure, Granted, Outcome, Pushed, Runner, RunnerParts, Service,
    StatusBoard, StopCause, SystemClock, Totals, run,
};
use starorg_plugin_host::{AuditKind, HostOptions, PluginStatus};
use starorg_plugin_wasm::Module;
use starorg_signals::Bus;

use super::engine::{EngineGuest, Loaded, load_failure};
use super::private::PRIVATE_ROWS;
use super::slots::*;
use crate::plugins::options::MemOptions;
use crate::plugins::{BackendLink, PluginRuntime, app_registry, builtin_registry};

#[path = "install_tests.rs"]
mod install_tests;

const ID: &str = "tools.starorg.sandboxtest";

/// A plugin without an adapter and without a line of app code of its own. Its key pair is the
/// package reader's public test fixture and signs nothing real.
static TEST_SLOTS: &[SlotDef] = &[slot(
    ID,
    include_str!("test-slot.toml"),
    &[include_str!(
        "../../../../../crates/starorg-plugin-host/tests/fixtures/package-v1/plugin-key.pub"
    )],
)];
const SPARE_KEY: &str = include_str!(
    "../../../../../crates/starorg-plugin-host/tests/fixtures/package-v1/spare-key.pub"
);
const TEST_UPDATER_KEY: &str = include_str!(
    "../../../../../crates/starorg-plugin-host/tests/fixtures/package-v1/updater-key.pub"
);

const fn slot(id: &'static str, stub: &'static str, keys: &'static [&'static str]) -> SlotDef {
    SlotDef {
        id,
        stub,
        source: Some(PluginSource {
            id,
            owner: "example",
            repo: "example",
        }),
        keys,
        adapter: Adapter::None,
        memory: DEFAULT_MEMORY,
        wasm: DEFAULT_WASM,
        sent_per_day: DEFAULT_SENT_PER_DAY,
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Longer than any deadline here, for a loaded machine.
const LONG: Duration = Duration::from_secs(20);

fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + LONG;
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(ms(2));
    }
}

// --- The table -------------------------------------------------------------------------------

/// The updater's key as minisign writes it (the app's file is that text in base64).
fn updater_key() -> String {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(crate::update::host::UPDATER_PUBKEY.trim())
        .unwrap();
    String::from_utf8(raw).unwrap()
}

#[test]
fn slot_table_fits_the_totals() {
    assert_eq!(check_charges(SANDBOX_SLOTS), Ok(()));
    // The relay's row has no key yet (`local-package` brings one of this PC): nothing can be installed for it, and the table is not
    // one to release.
    #[cfg(feature = "relay-plugin")]
    {
        #[cfg(not(feature = "local-package"))]
        assert_eq!(
            check_table(SANDBOX_SLOTS, &updater_key()),
            Err((0, "a key"))
        );
        assert_eq!(SANDBOX_SLOTS[0].charge(), 116 << 20);
        let with_key = SlotDef {
            keys: TEST_SLOTS[0].keys,
            ..SANDBOX_SLOTS[0]
        };
        assert_eq!(check_table(&[with_key], &updater_key()), Ok(()));
    }
    #[cfg(not(feature = "relay-plugin"))]
    assert_eq!(check_table(SANDBOX_SLOTS, &updater_key()), Ok(()));
    assert_eq!(check_table(TEST_SLOTS, TEST_UPDATER_KEY), Ok(()));
    assert_eq!((MAX_SLOTS, MAX_CHARGES), (8, 256 << 20));
    assert_eq!((DEFAULT_WASM, MAX_WASM), (1 << 20, 4 << 20));
    // The largest `memory` grant is the engine's cap.
    assert_eq!(
        starorg_plugin_host::sandbox::grants::MAX_MEMORY,
        MAX_MEMORY as u64
    );
    assert_eq!((DEFAULT_MEMORY, MAX_MEMORY), (16 << 20, 64 << 20));
    assert_eq!(
        (DEFAULT_SENT_PER_DAY, MAX_SENT_PER_DAY),
        (4 << 20, 64 << 20)
    );

    let row = |n: usize| {
        let id: &'static str = format!("{ID}{n}").leak();
        let stub: &'static str = include_str!("test-slot.toml").replace(ID, id).leak();
        slot(id, stub, TEST_SLOTS[0].keys)
    };
    let check = |s: &[SlotDef]| check_table(s, TEST_UPDATER_KEY).unwrap_err();
    let nine: Vec<_> = (0..9).map(row).collect();
    assert_eq!(check(&nine), (8, "too many rows"));
    for (memory, want) in [(0, "memory"), (MAX_MEMORY + 1, "memory")] {
        assert_eq!(check(&[SlotDef { memory, ..row(0) }]), (0, want));
    }
    for wasm in [0, MAX_WASM + 1] {
        assert_eq!(check(&[SlotDef { wasm, ..row(0) }]), (0, "module size"));
    }
    let sent_per_day = MAX_SENT_PER_DAY + 1;
    assert_eq!(
        check(&[SlotDef {
            sent_per_day,
            ..row(0)
        }]),
        (0, "sent per day")
    );
    // Two of the memory, 13 of the module: 45 MiB for a row at the defaults, five of which fit.
    let rows: Vec<_> = (0..8).map(row).collect();
    assert_eq!(rows[0].charge(), 45 << 20);
    assert_eq!(check_charges(&rows[..5]), Ok(()));
    assert_eq!(check_charges(&rows[..6]), Err((5, "memory of all rows")));
    assert_eq!(check(&rows), (5, "memory of all rows"));
    let ask = |t: &str| t.replace("[capabilities]", "[capabilities]\ndata = \"1024MiB\"");
    let with_data = SlotDef {
        stub: ask(rows[0].stub).leak(),
        ..row(0)
    };
    assert_eq!(with_data.charge(), 49 << 20);
    // The largest row, 180 MiB, and one at the defaults.
    let largest = SlotDef {
        memory: MAX_MEMORY,
        wasm: MAX_WASM,
        ..row(0)
    };
    assert_eq!(largest.charge(), 180 << 20);
    let second = |n| SlotDef {
        keys: &[SPARE_KEY],
        ..row(n)
    };
    let mut table = vec![largest, second(1)];
    assert_eq!(check_table(&table, TEST_UPDATER_KEY), Ok(()));
    table.push(second(2));
    assert_eq!(check(&table), (2, "memory of all rows"));
}

/// Spec 22.9 from the package to the file: the grant opens the database with the user's limit
/// and the package's schema number, and a stop closes it.
#[test]
fn a_package_gets_its_database() {
    let ask = |t: &str| {
        let keys = "[capabilities]\ndata = \"100MiB\"\ndata_schema = 2";
        t.replace("[capabilities]", keys)
    };
    let stub: &'static str = ask(TEST_SLOTS[0].stub).leak();
    let slots: &'static [SlotDef] = vec![slot(ID, stub, TEST_SLOTS[0].keys)].leak();
    let data = tempfile::tempdir().unwrap();
    let rt = runtime_of(slots, data.path());
    let step = r#"[{"t":"sql_migrate","id":1,"from":0,"to":2,"statements":[{"sql":"CREATE TABLE t(a)"}]}]"#;
    let done = r#"[{"t":"status","state":"connected"}]"#;
    // The first event after `start` is the answer to it.
    let wasm = guest("", step, done, "(call $answer)");
    install(
        data.path(),
        &ask(&package_manifest()),
        &wasm,
        "\"data:104857600\"",
    );
    rt.host().set_enabled(ID, true, true);
    rt.host().refresh();
    until("it was answered", || {
        row(&rt).activity.as_deref() == Some("Connected")
    });
    rt.host().set_enabled(ID, false, true);
    let id = starorg_plugin_api::PluginId::parse(ID).unwrap();
    use starorg_plugin_host::saved::{DataState, data_state, data_used};
    let free = starorg_core::fsutil::free_space(data.path()).unwrap_or(0);
    // On a disk with too little room the answer was `disk_low`.
    if free >= starorg_plugin_host::sandbox::data::FREE_SPACE_FLOOR {
        assert!(data_used(data.path(), &id) > 0);
        assert_eq!(data_state(data.path(), &id, 2), DataState::Ok);
        assert_eq!(data_state(data.path(), &id, 1), DataState::Newer);
    }
    rt.shutdown();
}

/// The rules a row's stub has to follow for its grants.
#[test]
fn a_stub_asks_for_nothing_its_services_cannot_hold() {
    let with = |from: &str, to: &str| {
        let stub: &'static str = TEST_SLOTS[0].stub.replace(from, to).leak();
        assert_ne!(stub, TEST_SLOTS[0].stub);
        check_table(&[slot(ID, stub, TEST_SLOTS[0].keys)], TEST_UPDATER_KEY)
    };
    assert_eq!(MAX_SLOT_STORAGE, 1 << 20);
    assert_eq!(with("64KiB", "1MiB"), Ok(()));
    assert_eq!(with("64KiB", "2MiB"), Err((0, "storage")));
    let log = "[capabilities]\nlog = \"events\"";
    let depends = "[depends]\nrequires = [\"tools.starorg.telemetry\"]\n";
    assert_eq!(
        with("[capabilities]", log),
        Err((0, "log without Live telemetry"))
    );
    assert_eq!(with("[capabilities]", &format!("{depends}{log}")), Ok(()));
}

/// A row with `values` has a last part of its id that says whose they are, and no other row's.
#[test]
fn a_row_with_values_has_a_name_of_its_own() {
    let of = |id: &'static str, caps: &str, keys| {
        let stub = TEST_SLOTS[0].stub.replace(ID, id);
        let stub = stub.replace("[capabilities]", &format!("[capabilities]\n{caps}"));
        slot(id, stub.leak(), keys)
    };
    let check = |rows: &[SlotDef]| check_table(rows, TEST_UPDATER_KEY);
    let key = TEST_SLOTS[0].keys;
    let with = |id| of(id, "values = 4", key);
    assert_eq!(check(&[with(ID)]), Ok(()));
    let unusable = Err((0, "values without a usable last part of the id"));
    for id in [
        "tools.starorg.sandbox-test",
        "tools.starorg.s",
        "tools.starorg.abcdefghijklmnopqrstuvwxy",
    ] {
        assert_eq!(check(&[with(id)]), unusable, "{id}");
        assert_eq!(check(&[of(id, "", key)]), Ok(()), "{id} without values");
    }
    let same = of("com.example.sandboxtest", "", &[SPARE_KEY]);
    assert_eq!(
        check(&[with(ID), same]),
        Err((0, "values under another row's name"))
    );
    let other = of("com.example.other", "values = 1", &[SPARE_KEY]);
    assert_eq!(check(&[with(ID), other]), Ok(()));
}

#[test]
fn no_shared_host_without_a_prefix() {
    let with = |entry: &str| {
        let stub: &'static str = TEST_SLOTS[0].stub.replace("api.example.org", entry).leak();
        check_table(&[slot(ID, stub, TEST_SLOTS[0].keys)], TEST_UPDATER_KEY)
    };
    for host in [
        "discord.com",
        "api.github.com",
        "made-up.s3.amazonaws.com",
        "made-up.workers.dev",
    ] {
        assert_eq!(
            with(host),
            Err((0, "a shared host without a path")),
            "{host}"
        );
        assert_eq!(with(&format!("{host}/made/up/")), Ok(()), "{host}");
    }
    assert_eq!(with("api.example.com"), Ok(()));
}

#[test]
fn no_key_in_two_rows() {
    let other: &'static str = include_str!("test-slot.toml")
        .replace(ID, "tools.starorg.othertest")
        .leak();
    let two = |keys: &'static [&'static str]| {
        [
            slot(ID, TEST_SLOTS[0].stub, TEST_SLOTS[0].keys),
            slot("tools.starorg.othertest", other, keys),
        ]
    };
    let check = |s: &[SlotDef]| check_table(s, TEST_UPDATER_KEY);
    assert_eq!(check(&two(&[SPARE_KEY])), Ok(()));
    assert_eq!(check(&two(TEST_SLOTS[0].keys)), Err((1, "a key twice")));
    // The same key without its comment line is the same key.
    let line = TEST_SLOTS[0].keys[0].trim().lines().last().unwrap();
    let bare: &'static [&'static str] = vec![SPARE_KEY, line].leak();
    assert_eq!(check(&two(bare)), Err((1, "a key twice")));
    for (keys, want) in [
        (&[][..], "a key"),
        (&["not a key"][..], "a key"),
        (&[TEST_UPDATER_KEY][..], "a key"),
        (
            &[SPARE_KEY, SPARE_KEY, SPARE_KEY][..],
            "more than a current and a spare key",
        ),
    ] {
        assert_eq!(check(&two(keys)), Err((1, want)));
    }
    let same = [
        slot(ID, TEST_SLOTS[0].stub, TEST_SLOTS[0].keys),
        slot(ID, TEST_SLOTS[0].stub, &[SPARE_KEY]),
    ];
    assert_eq!(check(&same), Err((1, "an id in two rows")));
    let wrong = [slot(
        "tools.starorg.wrong",
        TEST_SLOTS[0].stub,
        &[SPARE_KEY],
    )];
    assert_eq!(check(&wrong), Err((0, "the stub has another id")));
    let switch: &'static str = format!(
        "{}\n[settings]\nenabled = {{ type = \"bool\", label = \"On\", default = true }}\n",
        TEST_SLOTS[0].stub
    )
    .leak();
    assert_eq!(
        check(&[slot(ID, switch, &[SPARE_KEY])]),
        Err((0, "a setting named like the switch"))
    );
}

/// The built-ins; the relay is one only in a build with the feature `relay`, and a row of the table
/// with `relay-plugin`.
const BUILT_INS: usize = 10 + cfg!(feature = "relay") as usize;

/// The built-ins and one entry per row, in the row's order, whatever the table holds.
#[test]
fn every_row_is_registered_after_the_built_ins() {
    let link = BackendLink::default();
    let devices = crate::devices::DevicesRuntime::new(
        starorg_devices::Registry::new(Arc::new(crate::devices::NoDevices)),
        Bus::new(),
    );
    for slots in [SANDBOX_SLOTS, TEST_SLOTS] {
        let mut r = builtin_registry(&link, &devices);
        super::register(&mut r, slots, None, None, None, &link);
        assert_eq!(r.len(), BUILT_INS + slots.len());
        let sealed = r.seal().unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<_> = sealed.order().iter().map(|i| i.to_string()).collect();
        let rows: Vec<_> = slots.iter().map(|s| s.id.to_string()).collect();
        assert_eq!(order[BUILT_INS..], rows);
    }
    let rt = PluginRuntime::builtins(Bus::new(), &devices, None, None);
    assert_eq!(
        rt.host().list().plugins.len(),
        BUILT_INS + SANDBOX_SLOTS.len() + PRIVATE_ROWS.len()
    );
}

// --- Guests ----------------------------------------------------------------------------------

/// A guest that answers `start` with `on_start` and runs `on_event` for every other event.
/// `$answer` is its second answer.
fn guest(fields: &str, on_start: &str, answer: &str, on_event: &str) -> Vec<u8> {
    let data = |at: usize, text: &str| {
        format!(
            r#"(data (i32.const {at}) "{}")"#,
            text.replace('\\', "\\\\").replace('"', "\\\"")
        )
    };
    let packed = |at: u64, text: &str| (at << 32 | text.len() as u64) as i64;
    let text = format!(
        r#"(module
            (memory (export "memory") 2)
            (global $started (mut i32) (i32.const 0))
            {} {} {fields}
            (func $answer (result i64) (i64.const {}))
            (func (export "so_alloc") (param i32) (result i32) (i32.const 65536))
            (func (export "so_free") (param i32 i32))
            (func $on_event (result i64) {on_event})
            (func (export "so_event") (param i32 i32 i32 i32) (result i64)
                (if (i32.eqz (global.get $started))
                    (then (global.set $started (i32.const 1)) (return (i64.const {}))))
                (call $on_event)))"#,
        data(16, on_start),
        data(4096, answer),
        packed(4096, answer),
        packed(16, on_start),
    );
    wat::parse_str(&text).unwrap()
}

const LOOP: &str = "(loop $l (br $l)) (unreachable)";
const CLOSE: &str = r#"[{"t":"ws_close"}]"#;

/// The package of every guest that runs beside [`Socket`]: it asks for the socket only.
const SOCKET_MANIFEST: &str = r#"
[plugin]
id = "com.example.socket"
name = "Socket"
description = "Made up."
version = "1.0.0"
api = "1"
kind = ["sink"]
[capabilities]
user_origin = ["ws"]
"#;

/// Pushes the events and counts the actions.
struct Socket {
    sink: Arc<Mutex<Option<EventSink>>>,
    actions: Arc<AtomicUsize>,
}

impl Service for Socket {
    fn name(&self) -> &'static str {
        "socket"
    }
    fn grants(&self) -> &'static [&'static str] {
        &["user_origin"]
    }
    fn on_start(&mut self, cx: &mut Cx<'_>) {
        *self.sink.lock().unwrap() = Some(cx.events.clone());
    }
    fn on_action(&mut self, action: &Action, _: &mut Cx<'_>) -> Outcome {
        if matches!(action, Action::WsClose {}) {
            self.actions.fetch_add(1, Ordering::SeqCst);
            return Outcome::Taken;
        }
        Outcome::NotMine
    }
    fn on_stop(&mut self, _: StopCause) {
        *self.sink.lock().unwrap() = None;
    }
}

struct Live {
    control: Control,
    sink: Arc<Mutex<Option<EventSink>>>,
    actions: Arc<AtomicUsize>,
    thread: Option<std::thread::JoinHandle<Ended>>,
}

impl Live {
    fn new(rank: usize, totals: &Arc<Totals>, wasm: Vec<u8>) -> Live {
        let sink = Arc::new(Mutex::new(None));
        let actions = Arc::new(AtomicUsize::new(0));
        let load = move || {
            Ok(Loaded {
                module: Module::load_capped(&wasm, DEFAULT_MEMORY).map_err(load_failure)?,
                manifest: Manifest::parse(SOCKET_MANIFEST).unwrap(),
            })
        };
        let (runner, control) = Runner::new(RunnerParts {
            rank,
            totals: totals.clone(),
            granted: Granted::parse(&["user_origin:ws"]).unwrap(),
            guest: Box::new(EngineGuest::new(Box::new(load))),
            services: vec![Box::new(Socket {
                sink: sink.clone(),
                actions: actions.clone(),
            })],
            status: StatusBoard::new(|| {}),
            clock: Arc::new(SystemClock),
            random: Box::new(|| Some("0".repeat(64))),
            app_version: "2.3.0".into(),
            options: Default::default(),
            on_denied: Arc::new(|_, _| {}),
        })
        .unwrap();
        Live {
            control,
            sink,
            actions,
            thread: Some(std::thread::spawn(move || run(runner))),
        }
    }

    /// Sends one text, waiting for an instance that takes it.
    fn send(&self) {
        until("an instance", || {
            let sink = self.sink.lock().unwrap().clone();
            sink.is_some_and(|s| {
                s.push(EventKind::WsText {
                    body: Opaque("x".into()),
                }) == Pushed::Queued
            })
        });
    }

    /// Sends texts until `n` answers were dropped. On a loaded machine a call can run over its
    /// time, which ends its instance and answers nothing.
    fn drops(&self, n: u64) {
        while self.control.counts().dropped_answers < n {
            let settled = || {
                let c = self.control.counts();
                c.dropped_answers + c.overruns
            };
            let before = settled();
            self.send();
            until("dropped, or out of time", || settled() > before);
        }
    }

    fn ended(&mut self) -> Ended {
        self.thread.take().unwrap().join().unwrap()
    }

    fn stop(&mut self) -> Ended {
        self.control.stop(WireReason::SwitchedOff);
        self.ended()
    }
}

const STOPPED: Ended = Ended::Stopped(WireReason::SwitchedOff);

/// The module does not load, or its start fails: the plugin is failed with a fixed text.
#[test]
fn modules_that_do_not_start() {
    let totals = Totals::new();
    let import = r#"(import "env" "now" (func (result i64)))"#;
    let good = guest("", "", "", "(i64.const 0)");
    for (wasm, want) in [
        (
            wat::parse_str(format!("(module {import})")).unwrap(),
            Failure::Load("its code asks for host functions"),
        ),
        (
            wat::parse_str("(module)").unwrap(),
            Failure::Load("its code does not have the plugin interface"),
        ),
        (
            b"not wasm".to_vec(),
            Failure::Load("its code is not one this app accepts"),
        ),
        (
            vec![0; starorg_plugin_wasm::MAX_MODULE + 1],
            Failure::Load("its code is too large"),
        ),
        (
            // Within the engine's cap, above the row's.
            wat::parse_str(
                r#"(module (memory (export "memory") 257)
                (func (export "so_alloc") (param i32) (result i32) (i32.const 0))
                (func (export "so_free") (param i32 i32))
                (func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0)))"#,
            )
            .unwrap(),
            Failure::Load("it asks for more memory than it may have"),
        ),
        (
            guest(
                "(func $s (unreachable)) (start $s)",
                "",
                "",
                "(i64.const 0)",
            ),
            Failure::Trap("could not be started"),
        ),
    ] {
        assert_eq!(Live::new(0, &totals, wasm).ended(), Ended::Failed(want));
    }
    assert_eq!(Live::new(0, &totals, good).stop(), STOPPED);
}

/// Every way to trap fails this plugin and leaves the one beside it running.
#[test]
fn a_trap_fails_one_plugin() {
    let totals = Totals::new();
    let mut beside = Live::new(1, &totals, guest("", "", CLOSE, "(call $answer)"));
    beside.send();
    // Translating it costs more than one step may.
    let huge = format!("(func $huge {})", "(drop (i32.const 1))".repeat(100_000));
    let deep = "(func $deep (result i64) (i64.add (call $deep) (i64.const 1)))";
    for (fields, body, want) in [
        ("", "(unreachable)", "panicked"),
        (deep, "(call $deep)", "recursion too deep"),
        ("", "(i64.const -1)", "pointer outside its memory"),
        (
            "",
            "(i64.extend_i32_u (i32.load (i32.const -8)))",
            "trapped",
        ),
        (
            huge.as_str(),
            "(call $huge) (i64.const 0)",
            "one step too large",
        ),
    ] {
        let mut bad = Live::new(0, &totals, guest(fields, "", "", body));
        bad.send();
        assert_eq!(bad.ended(), Ended::Failed(Failure::Trap(want)));
        assert!(bad.sink.lock().unwrap().is_none(), "its services closed");
    }
    beside.send();
    until("the other goes on", || {
        beside.actions.load(Ordering::SeqCst) == 2
    });
    assert_eq!(beside.stop(), STOPPED);
}

#[test]
fn an_endless_loop_restarts_twice_then_fails() {
    let mut bad = Live::new(0, &Totals::new(), guest("", "", "", LOOP));
    for overruns in 1..=2 {
        bad.send();
        until("the overrun", || {
            let c = bad.control.counts();
            (c.overruns, c.starts) == (overruns, overruns + 1)
        });
    }
    bad.send();
    assert_eq!(bad.ended(), Ended::Failed(Failure::Overruns));
}

/// Each event inside its deadline, together more than 2 s in 10 s.
#[test]
fn slow_events_fail_only_their_own_plugin() {
    let totals = Totals::new();
    let mut beside = Live::new(0, &totals, guest("", "", CLOSE, "(call $answer)"));
    // About 100 ms an event on a fast machine; the count of loops is set by a first measure.
    let slow = |loops: u64| {
        guest(
            "",
            "",
            "",
            &format!(
                "(local $n i64) (local.set $n (i64.const {loops}))
                (loop $l (br_if $l (i64.ne (i64.const 0)
                    (local.tee $n (i64.sub (local.get $n) (i64.const 1))))))
                (i64.const 0)"
            ),
        )
    };
    let probe = {
        let mut s = starorg_plugin_wasm::Sandbox::new(Module::load(&slow(200_000)).unwrap());
        let event = |kind| starorg_plugin_api::wasm::Event {
            now_ms: 0,
            mono_ms: 0,
            kind,
        };
        let start = EventKind::Start {
            mode: None,
            settings: None,
            secrets: None,
            grants: Vec::new(),
            data: None,
            game_running: None,
            options: Default::default(),
            random: Opaque("0".repeat(64)),
            app_version: "2.3.0".into(),
            api: "1".into(),
        };
        s.start(&event(start), starorg_plugin_wasm::StopFlag::new())
            .unwrap();
        s.send(&event(EventKind::Timer { slot: 0 })).unwrap().ran
    };
    let loops = 200_000 * 100_000 / u64::try_from(probe.as_micros()).unwrap().max(1);
    let mut bad = Live::new(1, &totals, slow(loops));
    for _ in 0..100 {
        bad.send();
    }
    let ended = bad.ended();
    assert!(
        // A machine that slows down meanwhile may end it by its deadline instead.
        matches!(ended, Ended::Failed(Failure::Work | Failure::Overruns)),
        "{ended:?}"
    );
    beside.send();
    until("the other goes on", || {
        beside.actions.load(Ordering::SeqCst) == 1
    });
    assert_eq!(beside.stop(), STOPPED);
}

/// An answer that breaks a rule is dropped whole and counted; the plugin goes on.
#[test]
fn bad_answers_are_dropped_whole() {
    let many = format!("[{}]", vec![r#"{"t":"ws_close"}"#; 33].join(","));
    for answer in [
        many.as_str(),
        "not json",
        r#"[{"t":"ws_close"},{"t":"run_program"}]"#,
        r#"[{"t":"ws_close"},{"t":"timer_set","slot":8,"after_ms":50}]"#,
        r#"[{"t":"ws_close"},{"t":"timer_set","slot":0,"after_ms":49}]"#,
    ] {
        let mut s = Live::new(
            0,
            &Totals::new(),
            guest("", CLOSE, answer, "(call $answer)"),
        );
        s.drops(2);
        let starts = s.control.counts().starts;
        assert_eq!(
            s.actions.load(Ordering::SeqCst) as u64,
            starts,
            "only the start's"
        );
        assert_eq!(s.stop(), STOPPED);
    }
    // 256 KiB and one byte: longer than the guest's two pages hold, so it grows first.
    let large = format!(
        "(drop (memory.grow (i32.const 8))) (i64.const {})",
        (4096u64 << 32 | (starorg_plugin_api::wasm::MAX_ANSWER as u64 + 1)) as i64
    );
    let mut s = Live::new(0, &Totals::new(), guest("", "", "", &large));
    s.drops(1);
    assert_eq!(s.stop(), STOPPED);
}

/// A plugin that hangs in its last call is cut short.
#[test]
fn an_interrupt_ends_a_running_call() {
    let mut s = Live::new(0, &Totals::new(), guest("", "", "", LOOP));
    until("it runs", || s.sink.lock().unwrap().is_some());
    s.control.stop(WireReason::SwitchedOff);
    s.control.interrupt();
    assert_eq!(s.ended(), STOPPED);
    assert_eq!(s.control.counts().overruns, 0);
}

/// Grants that change while it runs are held to the package's manifest as the first ones were.
#[test]
fn a_grant_change_beyond_the_manifest_ends_the_plugin() {
    let mut s = Live::new(0, &Totals::new(), guest("", "", CLOSE, "(call $answer)"));
    s.send();
    until("it runs", || s.actions.load(Ordering::SeqCst) == 1);
    // The service takes the kind; the package asks for `ws` only.
    let more = Granted::parse(&["user_origin:ws", "user_origin:auth"]).unwrap();
    s.control.regrant(more).unwrap();
    until("it ends", || s.control.has_ended());
    assert_eq!(
        s.ended(),
        Ended::Failed(Failure::Load("it has a grant its package does not ask for"))
    );
    assert_eq!(s.control.counts().starts, 1);
}

// --- A package in the test slot ----------------------------------------------------------------

/// Writes a package as an install leaves it, with `grants`.
fn install(data: &Path, manifest: &str, wasm: &[u8], grants: &str) {
    let members: [(&str, &[u8]); 4] = [
        ("plugin.toml", manifest.as_bytes()),
        ("plugin.wasm", wasm),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let dir = data.join("plugins/packages").join(ID).join("1.0.0");
    for (name, body) in members {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    let package = zip.finish().unwrap().into_inner();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(data.join("plugins/installed.toml"));
    let mut capabilities: Vec<String> = (grants.split(", "))
        .map(|g| g.trim_matches('"').to_string())
        .filter(|g| !g.is_empty())
        .collect();
    capabilities.sort();
    let has_data = capabilities.iter().any(|c| c.starts_with("data:"));
    let given = Given {
        capabilities,
        off: Vec::new(),
        origin: Origin::Index,
        listed: true,
        installed_at: 1_800_000_000,
        data_limit: has_data.then_some(1 << 20),
    };
    let package = Package::unsigned(&package, key_id()).unwrap();
    installed::install(data, &mut Installed::default(), &package, given).unwrap();
}

/// The key of the test slot.
fn key_id() -> KeyId {
    KeyId::of_public_key(TEST_SLOTS[0].keys[0]).unwrap()
}

fn package_manifest() -> String {
    include_str!("test-slot.toml").replace("0.0.0", "1.0.0")
}

fn runtime(data: &Path) -> PluginRuntime {
    runtime_of(TEST_SLOTS, data)
}

fn runtime_of(slots: &'static [SlotDef], data: &Path) -> PluginRuntime {
    let options = Arc::new(MemOptions::default());
    let mut r = app_registry();
    super::register(
        &mut r,
        slots,
        None,
        Some(data.to_path_buf()),
        Some(options.clone()),
        &BackendLink::default(),
    );
    PluginRuntime::with_options(
        r,
        Bus::new(),
        BackendLink::default(),
        HostOptions {
            options: Some(options),
            ..HostOptions::default()
        },
    )
}

fn row(rt: &PluginRuntime) -> PluginStatus {
    rt.host().sync();
    rt.host().list().plugins.remove(0)
}

fn failure(rt: &PluginRuntime) -> String {
    until("it fails", || {
        matches!(row(rt).state, PluginState::Failed { .. })
    });
    match row(rt).state {
        PluginState::Failed { text } => text,
        other => panic!("{other:?}"),
    }
}

fn blocked(rt: &PluginRuntime) -> String {
    match row(rt).state {
        PluginState::Waiting(WaitCause::Own(r)) => r.code,
        other => panic!("{other:?}"),
    }
}

/// No relay code, no adapter, no grant: installed, switched on, it runs, says how it is doing,
/// is refused what it has no grant for, and stops.
#[test]
fn a_plugin_needs_no_app_code_of_its_own() {
    let data = tempfile::tempdir().unwrap();
    let rt = runtime(data.path());
    assert!(!row(&rt).enabled, "off until the user turns it on");
    rt.host().set_enabled(ID, true, true);
    assert_eq!(blocked(&rt), "not_installed");

    let wasm = guest(
        "",
        r#"[{"t":"status","state":"waiting"},{"t":"ws_open"},{"t":"timer_set","slot":0,"after_ms":50}]"#,
        r#"[{"t":"status","state":"connected"}]"#,
        "(call $answer)",
    );
    install(data.path(), &package_manifest(), &wasm, "");
    rt.host().refresh();
    until("its timer ran out", || {
        row(&rt).activity.as_deref() == Some("Connected")
    });
    assert_eq!(row(&rt).state, PluginState::Running);
    let denied: Vec<_> = rt
        .host()
        .audit()
        .into_iter()
        .filter(|e| e.kind == AuditKind::Denied)
        .map(|e| (e.plugin.to_string(), e.what))
        .collect();
    assert_eq!(denied, [(ID.to_string(), "action:ws_open".to_string())]);

    rt.host().set_enabled(ID, false, true);
    assert_eq!(row(&rt).state, PluginState::Off);
    // And again: a fresh instance.
    rt.host().set_enabled(ID, true, true);
    until("it runs again", || {
        row(&rt).activity.as_deref() == Some("Connected")
    });
    rt.shutdown();
}

#[test]
fn a_package_that_may_not_run_starts_nothing() {
    let wasm = guest("", "", "", "(i64.const 0)");
    let ok = package_manifest();
    let more = ok.replace("[\"api.example.org\"]", "[\"other.example.org\"]");
    for (manifest, grants, want) in [
        // Known, and not served by this app yet.
        (
            &ok,
            "\"user_origin:ws\"",
            "a grant this app cannot serve: user_origin",
        ),
        (
            &ok,
            "\"signals:ship.speed\"",
            "a grant this app cannot give yet: signals",
        ),
        (
            &ok,
            "\"publish:gauge\"",
            "a grant this app cannot give yet: publish",
        ),
        // Its row would allow it; its package does not say it.
        (
            &ok,
            "\"memory:16777216\"",
            "the plugin could not be loaded: it has a grant its package does not ask for",
        ),
        (&ok, "\"database:1024\"", "a grant this app does not know"),
        (
            &more,
            "",
            "the plugin could not be loaded: it asks for more than this app allows it",
        ),
    ] {
        let data = tempfile::tempdir().unwrap();
        install(data.path(), manifest, &wasm, grants);
        // A list read a moment ago, so a grant that sends data is not stopped for its age.
        fresh_list(data.path());
        let rt = runtime(data.path());
        rt.host().set_enabled(ID, true, true);
        assert_eq!(failure(&rt), want);
        rt.shutdown();
    }

    // A changed file of the package.
    let data = tempfile::tempdir().unwrap();
    install(data.path(), &ok, &wasm, "");
    let file = data
        .path()
        .join("plugins/packages")
        .join(ID)
        .join("1.0.0/LICENSE");
    std::fs::write(file, "changed").unwrap();
    let rt = runtime(data.path());
    rt.host().set_enabled(ID, true, true);
    assert_eq!(
        failure(&rt),
        "the plugin could not be loaded: its files changed after it was installed"
    );
}

/// `wasm` with a section of zeros behind it that means nothing, `len` bytes in all.
fn padded(mut wasm: Vec<u8>, len: usize) -> Vec<u8> {
    let body = len - wasm.len() - 6;
    wasm.push(0); // a custom section, its length in five LEB128 bytes
    for i in 0..5 {
        let more = if i < 4 { 0x80 } else { 0 };
        wasm.push((body >> (7 * i) & 0x7f) as u8 | more);
    }
    wasm.extend([1, b'p']);
    wasm.resize(len, 0);
    wasm
}

/// The row's module cap, below the package reader's 4 MiB.
#[test]
fn a_module_above_its_rows_cap_does_not_load() {
    for (len, fits) in [(DEFAULT_WASM, true), (DEFAULT_WASM + 1, false)] {
        let data = tempfile::tempdir().unwrap();
        let wasm = guest(
            "",
            r#"[{"t":"status","state":"waiting"}]"#,
            "",
            "(i64.const 0)",
        );
        install(data.path(), &package_manifest(), &padded(wasm, len), "");
        let rt = runtime(data.path());
        rt.host().set_enabled(ID, true, true);
        if fits {
            until("it runs", || row(&rt).activity.is_some());
        } else {
            assert_eq!(
                failure(&rt),
                "the plugin could not be loaded: its code is too large"
            );
        }
        rt.shutdown();
    }
}

fn fresh_list(data: &Path) {
    let mut state = starorg_core::source::plugin_index::IndexState::default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    state.last_good_read = Some(now.as_secs());
    state.save(data).unwrap();
}

#[test]
fn damaged_lists_block_every_sandboxed_plugin() {
    let data = tempfile::tempdir().unwrap();
    let wasm = guest("", "", "", "(i64.const 0)");
    install(data.path(), &package_manifest(), &wasm, "");
    let rt = runtime(data.path());
    rt.host().set_enabled(ID, true, true);
    assert_eq!(row(&rt).state, PluginState::Running);

    // A running plugin stops at the next look.
    let index = data.path().join("plugins/index-state.json");
    std::fs::write(&index, "damaged").unwrap();
    rt.host().refresh();
    assert_eq!(blocked(&rt), "stop_list_unreadable");
    std::fs::remove_file(&index).unwrap();
    rt.host().refresh();
    assert_eq!(row(&rt).state, PluginState::Running);

    std::fs::write(data.path().join("plugins/installed.toml"), "damaged").unwrap();
    rt.host().refresh();
    assert_eq!(blocked(&rt), "installed_list_unreadable");

    // A grant that can send data needs a list that was read.
    install(
        data.path(),
        &package_manifest(),
        &wasm,
        "\"net:api.example.org\"",
    );
    rt.host().refresh();
    assert_eq!(blocked(&rt), "list_too_old");
}

/// On Windows another program can hold a list for a moment. The plugin stops, for the list may
/// name it, and runs again at a look after that: the file itself has not changed.
#[cfg(windows)]
#[test]
fn a_list_in_use_stops_a_plugin_only_for_that_long() {
    use std::os::windows::fs::OpenOptionsExt;
    let data = tempfile::tempdir().unwrap();
    let wasm = guest("", "", "", "(i64.const 0)");
    install(data.path(), &package_manifest(), &wasm, "");
    fresh_list(data.path());
    let rt = runtime(data.path());
    rt.host().set_enabled(ID, true, true);
    assert_eq!(row(&rt).state, PluginState::Running);
    let index = data.path().join("plugins/index-state.json");
    // Another time and size, so that it is read again.
    std::fs::write(&index, "damaged").unwrap();
    rt.host().refresh();
    assert_eq!(blocked(&rt), "stop_list_unreadable");
    fresh_list(data.path());
    let mut how = std::fs::OpenOptions::new();
    let held = how.read(true).share_mode(0).open(&index).unwrap();
    rt.host().refresh();
    assert_eq!(blocked(&rt), "stop_list_unreadable");
    drop(held);
    rt.host().refresh();
    assert_eq!(row(&rt).state, PluginState::Running);
    rt.shutdown();
}

/// The age of the list matters for a plugin with a grant that is on and can send, and then it
/// stops the whole plugin.
#[test]
fn list_too_old_follows_the_grants_that_are_on() {
    let wasm = guest("", "", "", "(i64.const 0)");
    for (grants, sends) in [
        ("", false),
        ("\"storage:1024\"", false),
        ("\"net:api.example.org\"", true),
        ("\"storage:1024\", \"net:api.example.org\"", true),
    ] {
        let data = tempfile::tempdir().unwrap();
        // The package asks for both, whatever is on.
        install(data.path(), &package_manifest(), &wasm, grants);
        fresh_list(data.path());
        let rt = runtime(data.path());
        rt.host().set_enabled(ID, true, true);
        assert_eq!(row(&rt).state, PluginState::Running, "{grants}");
        let mut state = starorg_core::source::plugin_index::IndexState::default();
        state.last_good_read = Some(1);
        state.save(data.path()).unwrap();
        rt.host().refresh();
        if sends {
            assert_eq!(blocked(&rt), "list_too_old", "{grants}");
        } else {
            assert_eq!(row(&rt).state, PluginState::Running, "{grants}");
        }
        rt.shutdown();
    }
}

/// Nothing reads the log here: the row says so, not what the plugin says of itself.
#[test]
fn the_row_says_that_the_log_is_not_read() {
    let ask = |t: &str| t.replace("[capabilities]", "[capabilities]\nlog = \"raw\"");
    let stub: &'static str = ask(TEST_SLOTS[0].stub).leak();
    let slots: &'static [SlotDef] = vec![slot(ID, stub, TEST_SLOTS[0].keys)].leak();
    let wasm = guest(
        "",
        r#"[{"t":"status","state":"connected"}]"#,
        "",
        "(i64.const 0)",
    );
    for (grants, want) in [
        ("\"log:events\"", super::plugin::LOG_IS_OFF),
        ("", "Connected"),
    ] {
        let data = tempfile::tempdir().unwrap();
        install(data.path(), &ask(&package_manifest()), &wasm, grants);
        let rt = runtime_of(slots, data.path());
        rt.host().set_enabled(ID, true, true);
        until(want, || row(&rt).activity.as_deref() == Some(want));
        assert_eq!(row(&rt).state, PluginState::Running);
        rt.shutdown();
    }
}

/// A plugin that ignores its stop is off within the two waits, and can start again.
#[test]
fn a_plugin_that_hangs_at_its_stop_is_cut_short() {
    let data = tempfile::tempdir().unwrap();
    install(
        data.path(),
        &package_manifest(),
        &guest("", r#"[{"t":"status","state":"waiting"}]"#, "", LOOP),
        "",
    );
    let rt = runtime(data.path());
    let on = || {
        rt.host().set_enabled(ID, true, true);
        until("it runs", || row(&rt).activity.is_some());
    };
    on();
    rt.host().set_enabled(ID, false, true);
    assert_eq!(row(&rt).state, PluginState::Off);
    on();
    rt.shutdown();
}

/// A slot with two switches, one of them on at first, and a number that is no switch.
fn with_switches() -> &'static [SlotDef] {
    let stub = format!(
        "{}\n[settings]\n\
         sharing = {{ type = \"bool\", label = \"Sharing\", default = false }}\n\
         sounds = {{ type = \"bool\", label = \"Sounds\", default = true }}\n\
         level = {{ type = \"int\", label = \"Level\", default = 2 }}\n",
        TEST_SLOTS[0].stub
    );
    vec![slot(ID, stub.leak(), TEST_SLOTS[0].keys)].leak()
}

/// The host with the slot's plugin.
fn runtime_and_plugin(
    slots: &'static [SlotDef],
    data: &Path,
    options: &Arc<MemOptions>,
) -> (PluginRuntime, Arc<super::plugin::SlotPlugin>) {
    let mut r = app_registry();
    let link = BackendLink::default();
    let data = Some(data.to_path_buf());
    let mut all = super::register(&mut r, slots, None, data, Some(options.clone()), &link);
    let options = HostOptions {
        options: Some(options.clone()),
        ..HostOptions::default()
    };
    let rt = PluginRuntime::with_options(r, Bus::new(), link, options);
    (rt, all.plugins.remove(0))
}

/// Only the switches of the slot's own manifest reach a plugin: not its on/off switch, not a
/// number, not what else the store holds under its id, not what its package declares.
#[test]
fn options_hold_only_declared_keys() {
    use starorg_plugin_host::OptionStore;
    let options = Arc::new(MemOptions::default());
    for (key, on) in [
        ("sharing", true),
        (SWITCH, true),
        ("level", true),
        ("x", true),
    ] {
        options.set(ID, key, on).unwrap();
    }
    options.set("com.example.other", "sounds", false).unwrap();
    let data = tempfile::tempdir().unwrap();
    let slots = with_switches();
    let (rt, plugin) = runtime_and_plugin(slots, data.path(), &options);
    let stub = Manifest::parse(slots[0].stub).unwrap();
    let got: Vec<_> = plugin.switches(&stub, &[]).into_iter().collect();
    assert_eq!(
        got,
        [("sharing".to_string(), true), ("sounds".to_string(), true)]
    );
    rt.shutdown();
}

/// The plugin says "connected" when its `start` holds `"sharing":true`, else "waiting".
#[test]
fn an_option_change_restarts_with_the_new_value() {
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 2)
            (data (i32.const 16) "[{\"t\":\"status\",\"state\":\"connected\"}]")
            (data (i32.const 80) "[{\"t\":\"status\",\"state\":\"waiting\"}]")
            (func (export "so_alloc") (param i32) (result i32) (i32.const 65536))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param $at i32) (param $len i32) (param i32 i32)
                (result i64)
                (local $end i32)
                (local.set $end (i32.add (local.get $at) (local.get $len)))
                (block $no
                    (loop $l
                        (br_if $no (i32.ge_u (local.get $at) (local.get $end)))
                        ;; g":t
                        (if (i32.eq (i32.load align=1 (local.get $at)) (i32.const 0x743a2267))
                            (then (return (i64.const 0x1000000024))))
                        (local.set $at (i32.add (local.get $at) (i32.const 1)))
                        (br $l)))
                (i64.const 0x5000000022)))"#,
    )
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    install(data.path(), &package_manifest(), &wasm, "");
    let options = Arc::new(MemOptions::default());
    let (rt, plugin) = runtime_and_plugin(with_switches(), data.path(), &options);
    let host = rt.host();
    let says = |what: &str| until(what, || row(&rt).activity.as_deref() == Some(what));
    let starts = || plugin.control().unwrap().counts().starts;
    host.set_enabled(ID, true, true);
    says("Waiting");
    host.set_option(ID, "sharing", true).unwrap();
    says("Connected");
    assert_eq!(starts(), 2);
    // The same value again is no change.
    host.set_option(ID, "sharing", true).unwrap();
    host.set_option(ID, "sharing", false).unwrap();
    says("Waiting");
    assert_eq!(starts(), 3);
    assert_eq!(row(&rt).state, PluginState::Running);

    // Changed while it is off, it is there at the next start.
    host.set_enabled(ID, false, true);
    host.set_option(ID, "sharing", true).unwrap();
    assert_eq!(row(&rt).state, PluginState::Off);
    host.set_enabled(ID, true, true);
    says("Connected");
    rt.shutdown();
}

// --- Private rows ----------------------------------------------------------------------------

#[test]
fn private_slots_fit_the_totals() {
    use starorg_plugin_api::{SettingType, within_private_maximum};
    use starorg_plugin_host::private::PRIVATE_SLOTS;
    assert_eq!(
        check_charges(SANDBOX_SLOTS.iter().chain(PRIVATE_ROWS)),
        Ok(())
    );
    assert!(SANDBOX_SLOTS.len() + PRIVATE_ROWS.len() <= MAX_SLOTS);
    let ids: Vec<_> = PRIVATE_ROWS.iter().map(|s| s.id).collect();
    assert_eq!(ids, PRIVATE_SLOTS);
    for (n, slot) in PRIVATE_ROWS.iter().enumerate() {
        assert!(slot.is_private() && slot.keys.is_empty());
        assert_eq!(slot.charge(), 49 << 20);
        assert_eq!((slot.memory, slot.wasm), (DEFAULT_MEMORY, DEFAULT_WASM));
        assert!(slot.sent_per_day <= MAX_SENT_PER_DAY);
        let stub = Manifest::parse(slot.stub).unwrap();
        assert_eq!(stub.id.as_str(), slot.id);
        assert_eq!(stub.name, format!("Private plugin {}", n + 1));
        let mut bare = stub.clone();
        bare.settings.clear();
        assert_eq!(within_private_maximum(&bare, |_| true), Ok(()));
        assert!(stub.capabilities.storage <= Some(MAX_SLOT_STORAGE));
        assert!(
            stub.capabilities.net.is_empty(),
            "no host is the app's to name"
        );
        let settings: Vec<_> = stub
            .settings
            .iter()
            .map(|f| (f.key.as_str(), f.ty))
            .collect();
        assert_eq!(settings, [("sharing", SettingType::Bool)]);
    }
}

/// No plugin of the user's can take an id of this app: every one is under a reserved prefix or
/// in the registry when the rows are made.
#[test]
fn every_id_of_this_app_is_reserved() {
    let link = BackendLink::default();
    let devices = crate::devices::DevicesRuntime::new(
        starorg_devices::Registry::new(Arc::new(crate::devices::NoDevices)),
        Bus::new(),
    );
    let ids = builtin_registry(&link, &devices).ids();
    assert_eq!(ids.len(), 10 + usize::from(cfg!(feature = "relay")));
    for id in ids
        .iter()
        .map(|i| i.as_str())
        .chain(SANDBOX_SLOTS.iter().map(|s| s.id))
    {
        assert!(id.starts_with("tools.starorg."), "{id}");
    }
}

#[test]
fn private_is_off_in_the_store_build() {
    const { assert!(!super::PRIVATE_IN_STORE) };
    assert_eq!(super::private_in_this_flavour(), !cfg!(feature = "store"));
    if super::private_in_this_flavour() {
        return;
    }
    struct Untouched;
    impl starorg_plugin_host::private::KeySafe for Untouched {
        fn get(&self) -> Result<Option<String>, starorg_plugin_host::private::SafeError> {
            panic!("the keyring was asked")
        }
        fn set(&self, _: &str) -> Result<(), starorg_plugin_host::private::SafeError> {
            panic!("the keyring was asked")
        }
        fn random(&self) -> Option<[u8; 32]> {
            None
        }
    }
    struct UntouchedKeyring;
    impl crate::tokens::Keyring for UntouchedKeyring {
        fn get(&self, _: crate::tokens::Slot) -> Result<String, keyring::Error> {
            panic!("the keyring was asked")
        }
        fn set(&self, _: crate::tokens::Slot, _: &str) -> Result<(), keyring::Error> {
            panic!("the keyring was asked")
        }
        fn delete(&self, _: crate::tokens::Slot) -> Result<(), keyring::Error> {
            panic!("the keyring was asked")
        }
        fn absent(&self, _: &keyring::Error) -> bool {
            true
        }
    }
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(data.path().join("plugins")).unwrap();
    std::fs::write(data.path().join("plugins/private.toml"), "not a list").unwrap();
    let devices = crate::devices::DevicesRuntime::new(
        starorg_devices::Registry::new(Arc::new(crate::devices::NoDevices)),
        Bus::new(),
    );
    let link = BackendLink::default();
    let mut r = builtin_registry(&link, &devices);
    let private = super::PrivateRows {
        slots: PRIVATE_ROWS,
        safe: Arc::new(Untouched),
        sign_in: super::services::signin::SignInParts {
            keyring: Arc::new(UntouchedKeyring),
            browser: Arc::new(|_| panic!("the browser was opened")),
        },
    };
    let on = Arc::new(|| true);
    let data = Some(data.path().to_path_buf());
    let slots = super::register_with(&mut r, &[], Some(private), data, None, &link, on);
    let rt = PluginRuntime::with_options(r, Bus::new(), link, HostOptions::default());
    let store = super::install::Store::new(slots, Arc::downgrade(&rt.host)).unwrap();
    for p in rt.host().list().plugins.iter().skip(10) {
        assert!(matches!(p.state, PluginState::Unavailable(_)), "{}", p.id);
    }
    use crate::contract::plugins::*;
    assert!(store.private_keys().is_err());
    let add = PrivateKeyAddRequest {
        key: SPARE_KEY.into(),
        label: "x".into(),
    };
    assert!(store.private_key_add(add).is_err());
    let saved = PluginSavedAnswer::Keep;
    let key_id = "0123456789ABCDEF".into();
    let remove = PrivateKeyRemoveRequest { key_id, saved };
    assert!(store.private_key_remove(remove).is_err());
    assert!(
        store
            .private_keys_start_anew(PrivateKeysAnewRequest { saved })
            .is_err()
    );
    // Nothing runs, so there is nothing to sign in.
    assert!(store.sign_in(PRIVATE_ROWS[0].id).is_err());
    rt.shutdown();
}
