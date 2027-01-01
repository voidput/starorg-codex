//! The engine rows of the hostile-plugin table (plugin sandbox spec, section 16). Every guest is
//! WebAssembly text in this file, assembled here. No made-up value is a real name or token.

use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{
    Action, Event, EventKind, MAX_ACTIONS, MAX_ANSWER, Opaque, StopReason, WasmError,
};
use starorg_plugin_wasm::{
    CallError, DEADLINE, DEADLINE_START, FUEL_PER_STEP, FUEL_SLICE, FailReason, LoadError,
    MAX_MEMORY, MAX_MODULE, MAX_TABLE, MAX_WORK, Module, Sandbox, StopFlag, Trap,
};

/// What a loaded machine may add to a deadline. The tests hold the engine to its limit, not
/// the test machine's scheduler.
const SLACK: Duration = Duration::from_millis(750);

const LOOP: &str = "(loop $l (br $l)) (unreachable)";

fn wasm(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap()
}

/// A guest with a working allocator. `on_event` runs for every event but `start` and leaves the
/// packed answer; `extra` is module fields of the test's own. The allocator never reuses a
/// block and grows the memory as needed; the first 64 KiB are the test's.
fn guest_with(extra: &str, alloc: &str, on_event: &str) -> Vec<u8> {
    build(extra, alloc, "", on_event)
}

fn build(extra: &str, alloc: &str, free: &str, on_event: &str) -> Vec<u8> {
    wasm(&format!(
        r#"(module
            (memory (export "memory") 2)
            (global $next (mut i32) (i32.const 65536))
            (global $started (mut i32) (i32.const 0))
            (global $allocs (mut i32) (i32.const 0))
            (global $frees (mut i32) (i32.const 0))
            {extra}
            (func $alloc (param $len i32) (result i32)
                (local $ptr i32)
                (global.set $allocs (i32.add (global.get $allocs) (i32.const 1)))
                (local.set $ptr (global.get $next))
                (global.set $next (i32.add (global.get $next) (local.get $len)))
                (if (i32.gt_u (global.get $next) (i32.mul (memory.size) (i32.const 65536)))
                    (then (drop (memory.grow (i32.add (i32.const 1)
                        (i32.shr_u (local.get $len) (i32.const 16)))))))
                (local.get $ptr))
            (func (export "so_alloc") (param $len i32) (result i32) {alloc})
            (func (export "so_free") (param i32 i32)
                (global.set $frees (i32.add (global.get $frees) (i32.const 1)))
                {free})
            (func $on_event (param $head i32) (param $head_len i32)
                (param $body i32) (param $body_len i32) (result i64) {on_event})
            (func (export "so_event") (param i32 i32 i32 i32) (result i64)
                (if (i32.eqz (global.get $started))
                    (then (global.set $started (i32.const 1)) (return (i64.const 0))))
                (call $on_event (local.get 0) (local.get 1) (local.get 2) (local.get 3))))"#
    ))
}

const ALLOC: &str = "(call $alloc (local.get $len))";

fn guest(on_event: &str) -> Vec<u8> {
    guest_with("", ALLOC, on_event)
}

/// A guest that answers `text` from address 16.
fn answers(text: &str) -> Vec<u8> {
    let data = text.replace('\\', "\\\\").replace('"', "\\\"");
    guest_with(
        &format!(r#"(data (i32.const 16) "{data}")"#),
        ALLOC,
        &packed(16, text.len() as u32),
    )
}

fn packed(ptr: u32, len: u32) -> String {
    format!(
        "(i64.const {})",
        (u64::from(ptr) << 32 | u64::from(len)) as i64
    )
}

fn event(kind: EventKind) -> Event {
    Event {
        now_ms: 1_000,
        mono_ms: 10,
        kind,
    }
}

fn start_event() -> Event {
    event(EventKind::Start {
        secrets: None,
        grants: Vec::new(),
        data: None,
        game_running: None,
        options: Default::default(),
        random: Opaque("0".repeat(64)),
        app_version: "0.0.0".into(),
        api: "1".into(),
    })
}

fn timer() -> Event {
    event(EventKind::Timer { slot: 0 })
}

fn text(len: usize) -> Event {
    event(EventKind::Http {
        id: 1,
        status: 200,
        body: Opaque("x".repeat(len)),
    })
}

fn sandbox(bytes: &[u8]) -> Sandbox {
    Sandbox::new(Module::load(bytes).unwrap())
}

fn started(bytes: &[u8]) -> Sandbox {
    let mut sandbox = sandbox(bytes);
    let answer = sandbox.start(&start_event(), StopFlag::new()).unwrap();
    assert_eq!(answer.actions, Ok(vec![]));
    sandbox
}

fn trapped(trap: Trap) -> CallError {
    CallError::Failed(FailReason::Trap(trap))
}

// --- Running -------------------------------------------------------------------------------

#[test]
fn an_answer_comes_back_as_actions() {
    let mut s = started(&answers(
        r#"[{"t":"timer_clear","slot":0},{"t":"timer_clear","slot":3}]"#,
    ));
    let answer = s.send(&timer()).unwrap();
    assert_eq!(
        answer.actions,
        Ok(vec![
            Action::TimerClear { slot: 0 },
            Action::TimerClear { slot: 3 }
        ])
    );
    assert_eq!(s.counters().events, 2);
    assert_eq!(s.counters().dropped_answers, 0);
}

#[test]
fn head_and_body_arrive_whole() {
    // Answers only if the head begins with `{` and the body is 1 MiB of `x`, and traps if not.
    let check = format!(
        r#"(local $n i32)
        (if (i32.ne (i32.load8_u (local.get $head)) (i32.const 123)) (then (unreachable)))
        (if (i32.ne (local.get $body_len) (i32.const 1048576)) (then (unreachable)))
        (local.set $n (local.get $body_len))
        (loop $next
            (local.set $n (i32.sub (local.get $n) (i32.const 8)))
            (if (i64.ne (i64.load (i32.add (local.get $body) (local.get $n)))
                    (i64.const 0x7878787878787878)) (then (unreachable)))
            (br_if $next (local.get $n)))
        {}"#,
        packed(16, 2)
    );
    let mut s = started(&guest_with(r#"(data (i32.const 16) "[]")"#, ALLOC, &check));
    assert_eq!(s.send(&text(1 << 20)).unwrap().actions, Ok(vec![]));
}

#[test]
fn every_block_is_given_back() {
    // Head and body are out during each event and nothing else is. The answer, which did not come
    // from `so_alloc`, is counted by hand.
    let body = r#"
        (if (i32.ne (i32.sub (global.get $allocs) (global.get $frees)) (i32.const 2))
            (then (unreachable)))
        (global.set $allocs (i32.add (global.get $allocs) (i32.const 1)))
        (i64.const 0x1000000002)"#;
    let mut s = started(&guest_with(r#"(data (i32.const 16) "[]")"#, ALLOC, body));
    for _ in 0..20 {
        assert_eq!(s.send(&text(2)).unwrap().actions, Ok(vec![]));
    }
}

#[test]
fn a_start_makes_a_fresh_instance() {
    // Traps on the second event of one instance.
    let once = r#"
        (if (i32.load (i32.const 0)) (then (unreachable)))
        (i32.store (i32.const 0) (i32.const 1))
        (i64.const 0)"#;
    let mut s = started(&guest(once));
    for _ in 0..3 {
        s.send(&timer()).unwrap();
        s.start(&start_event(), StopFlag::new()).unwrap();
    }
    s.send(&timer()).unwrap();
    assert_eq!(s.send(&timer()), Err(trapped(Trap::Unreachable)));
}

#[test]
fn stop_ends_the_instance_after_its_answer() {
    let mut s = started(&answers(r#"[{"t":"timer_clear","slot":0}]"#));
    let stop = event(EventKind::Stop {
        reason: StopReason::AppExit,
    });
    assert_eq!(
        s.send(&stop).unwrap().actions,
        Ok(vec![Action::TimerClear { slot: 0 }])
    );
    assert!(!s.is_running());
    assert_eq!(s.send(&timer()), Err(CallError::NotRunning));
    s.start(&start_event(), StopFlag::new()).unwrap();
}

#[test]
fn start_and_send_take_their_own_events() {
    let mut s = started(&guest("(i64.const 0)"));
    assert_eq!(s.send(&start_event()), Err(CallError::WrongEvent));
    assert!(s.is_running());
    assert_eq!(
        s.start(&timer(), StopFlag::new()),
        Err(CallError::WrongEvent)
    );
    assert!(!s.is_running());
    // An event the interface forbids is the host's error; the plugin does not see it.
    s.start(&start_event(), StopFlag::new()).unwrap();
    let bad = event(EventKind::Timer { slot: 8 });
    assert!(matches!(s.send(&bad), Err(CallError::Event(_))));
    assert!(s.is_running());
}

// --- Time ----------------------------------------------------------------------------------

#[test]
fn endless_loop_is_stopped() {
    let mut bad = started(&guest(LOOP));
    let mut good = started(&answers("[]"));
    let began = Instant::now();
    assert_eq!(bad.send(&timer()), Err(CallError::Overrun));
    let took = began.elapsed();
    assert!(took >= DEADLINE && took < DEADLINE + SLACK, "{took:?}");
    assert!(!bad.is_running());
    assert_eq!(bad.failure(), None);
    // The host and a second plugin go on, and the first may start again.
    assert_eq!(good.send(&timer()).unwrap().actions, Ok(vec![]));
    bad.start(&start_event(), StopFlag::new()).unwrap();
}

#[test]
fn a_loop_in_the_allocator_or_in_free_is_stopped() {
    let mut s = started(&guest_with(
        "",
        &format!("(if (global.get $started) (then {LOOP})) {ALLOC}"),
        "(i64.const 0)",
    ));
    assert_eq!(s.send(&timer()), Err(CallError::Overrun));

    // The start event's own head is given back too, inside the longer deadline, which is the
    // whole run time budget.
    let mut s = sandbox(&build("", ALLOC, LOOP, "(i64.const 0)"));
    assert_eq!(
        s.start(&start_event(), StopFlag::new()),
        Err(CallError::Failed(FailReason::Work))
    );
}

#[test]
fn looping_start_function() {
    let bytes = guest_with(
        &format!("(func $loops {LOOP}) (start $loops)"),
        ALLOC,
        "(i64.const 0)",
    );
    let mut s = sandbox(&bytes);
    let began = Instant::now();
    assert_eq!(
        s.start(&start_event(), StopFlag::new()),
        Err(trapped(Trap::Instantiate))
    );
    let took = began.elapsed();
    assert!(took < SLACK, "{took:?}");
}

#[test]
fn a_start_function_gets_one_step_of_fuel() {
    // A fill costs 1 fuel for 64 bytes. The marker is written last and looked for later.
    let module = |fuel: u64| {
        let fills = format!(
            "(memory.fill (i32.const 0) (i32.const 0) (i32.const {}))",
            fuel / 4 * 64
        )
        .repeat(4);
        wasm(&format!(
            r#"(module (memory (export "memory") 1024)
                (func $first {fills} (i32.store (i32.const 0) (i32.const 77)))
                (start $first)
                (func (export "so_alloc") (param i32) (result i32) (i32.const 1024))
                (func (export "so_free") (param i32 i32))
                (func (export "so_event") (param i32 i32 i32 i32) (result i64)
                    (if (i32.ne (i32.load (i32.const 0)) (i32.const 77)) (then (unreachable)))
                    (i64.const 0)))"#
        ))
    };
    started(&module(4));
    started(&module(FUEL_PER_STEP - 10_000));
    assert_eq!(
        sandbox(&module(FUEL_PER_STEP)).start(&start_event(), StopFlag::new()),
        Err(trapped(Trap::Instantiate))
    );
}

#[test]
fn a_start_that_never_ends_uses_up_the_run_time() {
    let looping = wasm(&format!(
        r#"(module (memory (export "memory") 1)
            (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) {LOOP}))"#
    ));
    let mut s = sandbox(&looping);
    let began = Instant::now();
    assert_eq!(
        s.start(&start_event(), StopFlag::new()),
        Err(CallError::Failed(FailReason::Work))
    );
    let took = began.elapsed();
    assert!(
        took >= DEADLINE_START && took < DEADLINE_START + SLACK,
        "{took:?}"
    );
}

#[test]
fn a_large_body_has_a_longer_deadline() {
    let mut s = started(&guest(LOOP));
    let began = Instant::now();
    assert_eq!(s.send(&text(256 * 1024)), Err(CallError::Overrun));
    assert!(began.elapsed() < DEADLINE + SLACK);

    let mut s = started(&guest(LOOP));
    let began = Instant::now();
    assert_eq!(s.send(&text(256 * 1024 + 1)), Err(CallError::Overrun));
    assert!(began.elapsed() >= Duration::from_secs(1));
}

#[test]
fn three_overruns_fail_the_plugin() {
    let mut s = sandbox(&guest(LOOP));
    for expected in [
        CallError::Overrun,
        CallError::Overrun,
        CallError::Failed(FailReason::Overruns),
    ] {
        s.start(&start_event(), StopFlag::new()).unwrap();
        assert_eq!(s.send(&timer()), Err(expected));
    }
    let failed = CallError::Failed(FailReason::Overruns);
    assert_eq!(s.failure(), Some(FailReason::Overruns));
    assert_eq!(s.start(&start_event(), StopFlag::new()), Err(failed));
    assert_eq!(s.send(&timer()), Err(failed));
    assert_eq!(s.counters().overruns, 3);
    // Only the user's own start clears it.
    s.clear_failure();
    s.start(&start_event(), StopFlag::new()).unwrap();
}

#[test]
fn slow_flooding() {
    // Every event is answered long before its deadline, but the events never stop: about 1 ms
    // to 20 ms of work each, one after the other.
    let copy = "(memory.copy (i32.const 0) (i32.const 0x1000000) (i32.const 0x1000000))
        (i64.const 0)";
    let mut s = started(&guest_with(
        "",
        ALLOC,
        &format!("(drop (memory.grow (i32.const 510))) {copy}"),
    ));
    let began = Instant::now();
    let mut answered = Duration::ZERO;
    let end = loop {
        match s.send(&timer()) {
            Ok(answer) => answered += answer.ran,
            Err(end) => break end,
        }
        assert!(began.elapsed() < 5 * MAX_WORK, "{answered:?} of work");
    };
    let failed = CallError::Failed(FailReason::Work);
    assert_eq!(end, failed);
    // Neither late nor early.
    assert!(answered <= MAX_WORK, "{answered:?}");
    assert!(began.elapsed() >= MAX_WORK * 9 / 10);
    assert_eq!((s.counters().overruns, s.counters().traps), (0, 0));
    assert!(!s.is_running());
    assert_eq!(s.start(&start_event(), StopFlag::new()), Err(failed));
    s.clear_failure();
    s.start(&start_event(), StopFlag::new()).unwrap();
}

#[test]
fn a_stop_flag_ends_a_running_call() {
    let mut s = sandbox(&guest(LOOP));
    let stop = StopFlag::new();
    s.start(&start_event(), stop.clone()).unwrap();
    let raiser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        stop.raise();
    });
    assert_eq!(s.send(&timer()), Err(CallError::Stopped));
    raiser.join().unwrap();
    assert!(!s.is_running());
    assert_eq!((s.failure(), s.counters().overruns), (None, 0));

    // Raised before the start: nothing runs. A flag is of one start: the next is not touched.
    let early = StopFlag::new();
    early.raise();
    assert_eq!(s.start(&start_event(), early), Err(CallError::Stopped));
    s.start(&start_event(), StopFlag::new()).unwrap();
}

// --- Memory --------------------------------------------------------------------------------

/// A module with the four exports, `memory` pages declared and `fields` of the test's own.
fn declares(memory: &str, fields: &str) -> Vec<u8> {
    wasm(&format!(
        r#"(module (memory (export "memory") {memory}) {fields}
            (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0)))"#
    ))
}

#[test]
fn huge_memory_and_table() {
    for pages in ["65536", "1025"] {
        assert_eq!(
            Module::load(&declares(pages, "")).unwrap_err(),
            LoadError::MemoryTooLarge
        );
    }
    started(&declares("1024", ""));

    let refused = |fields: &str| {
        let began = Instant::now();
        let refused = match Module::load(&declares("1", fields)) {
            Ok(module) => Sandbox::new(module)
                .start(&start_event(), StopFlag::new())
                .unwrap_err(),
            Err(LoadError::Invalid) => trapped(Trap::Instantiate),
            Err(other) => panic!("{other:?}"),
        };
        assert_eq!(refused, trapped(Trap::Instantiate), "{fields}");
        assert!(began.elapsed() < SLACK);
    };
    refused("(table 4294967295 funcref)");
    refused(&format!("(table {} funcref)", MAX_TABLE + 1));
    refused("(table 1 funcref) (table 1 funcref)");
    started(&declares("1", &format!("(table {MAX_TABLE} funcref)")));
}

/// A plugin's own, lower cap: more does not load, and growth stops there. A higher one than the
/// engine's counts as the engine's.
#[test]
fn a_lower_cap_for_one_plugin() {
    let cap = 16 << 20;
    assert!(Module::load_capped(&declares("256", ""), cap).is_ok());
    assert_eq!(
        Module::load_capped(&declares("257", ""), cap).unwrap_err(),
        LoadError::MemoryTooLarge
    );
    assert_eq!(
        Module::load_capped(&declares("1025", ""), usize::MAX).unwrap_err(),
        LoadError::MemoryTooLarge
    );
    // From 2 pages: 254 more fit, one more does not.
    let body = "(if (i32.eq (memory.grow (i32.const 254)) (i32.const -1)) (then (unreachable)))
        (if (i32.ne (memory.grow (i32.const 1)) (i32.const -1)) (then (unreachable)))
        (i64.const 0)";
    let mut s = Sandbox::new(Module::load_capped(&guest(body), cap).unwrap());
    s.start(&start_event(), StopFlag::new()).unwrap();
    assert_eq!(s.send(&timer()).unwrap().actions, Ok(vec![]));
}

#[test]
fn growth_stops_at_the_cap() {
    // Grows page by page until refused, then answers only if the memory is exactly at the cap.
    // 960 steps that may each move the whole memory still end inside the deadline.
    let pages = MAX_MEMORY / 65536;
    let body = format!(
        r#"(loop $more (br_if $more (i32.ne (memory.grow (i32.const 1)) (i32.const -1))))
        (if (i32.ne (memory.size) (i32.const {pages})) (then (unreachable)))
        (if (i32.ne (memory.grow (i32.const 65535)) (i32.const -1)) (then (unreachable)))
        (if (i32.ne (table.grow $t (ref.null func) (i32.const {MAX_TABLE})) (i32.const -1))
            (then (unreachable)))
        (if (i32.eq (table.grow $t (ref.null func) (i32.const {})) (i32.const -1))
            (then (unreachable)))
        (i64.const 0)"#,
        MAX_TABLE - 1
    );
    let mut s = started(&guest_with("(table $t 1 funcref)", ALLOC, &body));
    assert_eq!(s.send(&timer()).unwrap().actions, Ok(vec![]));
}

#[test]
fn no_room_for_an_event_is_not_a_failure() {
    // No room above 1000 bytes.
    let small = format!(
        "(if (i32.gt_u (local.get $len) (i32.const 1000)) (then (return (i32.const 0)))) {ALLOC}"
    );
    let mut s = started(&guest_with("", &small, "(i64.const 0)"));
    assert_eq!(s.send(&text(2000)), Err(CallError::NoRoom));
    assert_eq!(s.counters().no_room, 1);
    assert_eq!(s.send(&text(10)).unwrap().actions, Ok(vec![]));

    // An instance that never saw its start does not stay.
    let mut s = sandbox(&guest_with("", "(i32.const 0)", "(i64.const 0)"));
    assert_eq!(
        s.start(&start_event(), StopFlag::new()),
        Err(CallError::NoRoom)
    );
    assert!(!s.is_running());
}

// --- Code ----------------------------------------------------------------------------------

/// A function body of `count` pairs of instructions, 3 bytes each.
fn padding(count: usize) -> String {
    "(drop (i32.const 1))".repeat(count)
}

#[test]
fn one_huge_function() {
    // Translation costs 7 fuel a byte: 1.05 MB asks for over 7 million at once.
    let huge = format!("(func $huge {})", padding(350_000));
    const { assert!(350_000 * 3 * 7 > FUEL_PER_STEP) };
    let began = Instant::now();
    let mut s = started(&guest_with(&huge, ALLOC, "(call $huge) (i64.const 0)"));
    assert_eq!(s.send(&timer()), Err(trapped(Trap::StepTooLarge)));
    // The same when it is the exported function itself.
    let itself = format!("{} (i64.const 0)", padding(350_000));
    let mut s = sandbox(&wasm(&format!(
        r#"(module (memory (export "memory") 1)
            (func (export "so_alloc") (param i32) (result i32) (i32.const 16))
            (func (export "so_free") (param i32 i32))
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) {itself}))"#
    )));
    assert_eq!(
        s.start(&start_event(), StopFlag::new()),
        Err(trapped(Trap::StepTooLarge))
    );
    assert!(began.elapsed() < Duration::from_secs(20));

    // Above one slice and below the cap: allowed.
    let large = format!("(func $large {})", padding(70_000));
    let mut s = started(&guest_with(&large, ALLOC, "(call $large) (i64.const 0)"));
    assert_eq!(s.send(&timer()).unwrap().actions, Ok(vec![]));
}

/// The four exports with these bodies.
fn exports(alloc: &str, free: &str, event: &str) -> Vec<u8> {
    wasm(&format!(
        r#"(module (memory (export "memory") 1024)
            (func (export "so_alloc") (param i32) (result i32) {alloc} (i32.const 16))
            (func (export "so_free") (param i32 i32) {free})
            (func (export "so_event") (param i32 i32 i32 i32) (result i64) {event} (i64.const 0)))"#
    ))
}

#[test]
fn an_exported_function_has_the_same_cap_as_an_inner_one() {
    // The engine cannot pause before an exported function's first instruction.
    const { assert!(70_000 * 3 * 7 > FUEL_SLICE && 95_000 * 3 * 7 < FUEL_PER_STEP) };
    const { assert!(96_000 * 3 * 7 > FUEL_PER_STEP) };
    for count in [70_000, 95_000] {
        let large = padding(count);
        started(&exports(&large, "", ""));
        started(&exports("", &large, ""));
        started(&exports("", "", &large));
        started(&exports(&large, &large, &large));
    }
    let huge = padding(96_000);
    for bytes in [
        exports(&huge, "", ""),
        exports("", &huge, ""),
        exports("", "", &huge),
    ] {
        assert_eq!(
            sandbox(&bytes).start(&start_event(), StopFlag::new()),
            Err(trapped(Trap::StepTooLarge))
        );
    }
}

#[test]
fn a_first_call_does_not_depend_on_the_fuel_left() {
    // The event leaves from 0 to 10,000 fuel of the slice; the first `so_free` needs 6,300.
    for left in [0, 1, 100, 1_000, 5_000, 6_000, 7_000, 10_000] {
        let fill = format!(
            "(memory.fill (i32.const 0) (i32.const 0) (i32.const {}))",
            (FUEL_SLICE - left) * 64
        );
        let bytes = exports("", &padding(300), &fill);
        let answer = sandbox(&bytes).start(&start_event(), StopFlag::new());
        assert!(answer.is_ok(), "{left}: {answer:?}");
    }
}

#[test]
fn endless_recursion() {
    let deep = "(func $deep (param i32) (result i32)
        (i32.add (i32.const 1) (call $deep (local.get 0))))";
    let mut s = started(&guest_with(
        deep,
        ALLOC,
        "(drop (call $deep (i32.const 1))) (i64.const 0)",
    ));
    assert_eq!(s.send(&timer()), Err(trapped(Trap::StackOverflow)));
}

#[test]
fn one_trap_fails_the_plugin() {
    for (body, trap) in [
        ("(unreachable)", Trap::Unreachable),
        ("(i64.div_u (i64.const 1) (i64.const 0))", Trap::Other),
        ("(i64.load (i32.const -8))", Trap::Other),
    ] {
        let mut s = started(&guest(body));
        assert_eq!(s.send(&timer()), Err(trapped(trap)), "{body}");
        assert!(!s.is_running());
        assert_eq!(s.failure(), Some(FailReason::Trap(trap)));
        assert_eq!(s.start(&start_event(), StopFlag::new()), Err(trapped(trap)));
        assert_eq!(s.counters().traps, 1);
    }
}

// --- Loading -------------------------------------------------------------------------------

#[test]
fn any_import_is_refused() {
    for import in [
        r#"(import "env" "log" (func))"#,
        r#"(import "wasi_snapshot_preview1" "fd_write"
            (func (param i32 i32 i32 i32) (result i32)))"#,
        r#"(import "" "" (global i32))"#,
        r#"(import "env" "table" (table 1 funcref))"#,
    ] {
        let bytes = wasm(&format!(
            r#"(module {import} (memory (export "memory") 1)
                (func (export "so_alloc") (param i32) (result i32) (i32.const 0))
                (func (export "so_free") (param i32 i32))
                (func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0)))"#
        ));
        assert_eq!(Module::load(&bytes).unwrap_err(), LoadError::Import);
    }
    let memory = wasm(r#"(module (import "env" "memory" (memory 1)))"#);
    assert_eq!(Module::load(&memory).unwrap_err(), LoadError::Import);
}

#[test]
fn missing_or_wrong_exports() {
    const GOOD: [(&str, &str); 4] = [
        ("memory", r#"(memory (export "memory") 1)"#),
        (
            "so_alloc",
            r#"(func (export "so_alloc") (param i32) (result i32) (i32.const 0))"#,
        ),
        ("so_free", r#"(func (export "so_free") (param i32 i32))"#),
        (
            "so_event",
            r#"(func (export "so_event") (param i32 i32 i32 i32) (result i64) (i64.const 0))"#,
        ),
    ];
    let with = |name: &str, instead: &str| {
        let fields: String = GOOD
            .iter()
            .map(|(n, field)| if *n == name { instead } else { field })
            .collect();
        Module::load(&wasm(&format!("(module {fields})")))
    };
    assert!(with("", "").is_ok());
    for (name, _) in GOOD {
        assert_eq!(with(name, "").unwrap_err(), LoadError::MissingExport(name));
        let global = format!(r#"(global (export "{name}") i32 (i32.const 0))"#);
        assert_eq!(
            with(name, &global).unwrap_err(),
            LoadError::WrongExport(name)
        );
    }
    for (name, wrong) in [
        ("so_alloc", "(param i64) (result i32) (i32.const 0)"),
        ("so_alloc", "(param i32)"),
        ("so_free", "(param i32)"),
        (
            "so_event",
            "(param i32 i32 i32 i32) (result i32) (i32.const 0)",
        ),
        ("so_event", "(param i32 i32) (result i64) (i64.const 0)"),
    ] {
        let field = format!(r#"(func (export "{name}") {wrong})"#);
        assert_eq!(
            with(name, &field).unwrap_err(),
            LoadError::WrongExport(name)
        );
    }
}

#[test]
fn not_wasm() {
    let good = declares("1", "");
    let text = br#"(module (memory (export "memory") 1))"#;
    for bytes in [
        &b""[..],
        b"\0asm",
        b"not wasm",
        text,
        &good[..good.len() - 1],
    ] {
        assert_eq!(Module::load(bytes).unwrap_err(), LoadError::Invalid);
    }
    let mut version_2 = good.clone();
    version_2[4] = 2;
    assert_eq!(Module::load(&version_2).unwrap_err(), LoadError::Invalid);
    // A body that does not type check is found at load, not at its first call.
    let bad = wasm(r#"(module (func (result i32) (i64.const 0)))"#);
    assert_eq!(Module::load(&bad).unwrap_err(), LoadError::Invalid);

    assert_eq!(
        Module::load(&vec![0; MAX_MODULE + 1]).unwrap_err(),
        LoadError::TooLarge
    );
}

#[test]
fn a_module_over_an_engine_limit_does_not_load() {
    let load = |fields: String| Module::load(&declares("1", &fields)).map(|_| ());
    let data = r#"(data (i32.const 0) "x")"#;
    let elem = "(elem (i32.const 0) $f)";
    let table = "(table 1 funcref) (func $f)";
    // Bodies above the 40 bytes a function that a large module must have on average. The four
    // exports take three functions.
    let func = format!("(func {})", padding(15));
    let params = |n: usize| format!("(func (param {}))", "i32 ".repeat(n));
    let results = |n: usize| {
        let (types, values) = ("i32 ".repeat(n), "(i32.const 0)".repeat(n));
        format!("(func (result {types}) {values})")
    };
    let global = "(global i32 (i32.const 0))";
    for (what, inside, over) in [
        ("functions", func.repeat(9_997), func.repeat(9_998)),
        ("parameters", params(32), params(33)),
        ("results", results(32), results(33)),
        ("globals", global.repeat(1_000), global.repeat(1_001)),
        ("data", data.repeat(1_000), data.repeat(1_001)),
        (
            "elements",
            format!("{table} {}", elem.repeat(1_000)),
            format!("{table} {}", elem.repeat(1_001)),
        ),
        (
            "tiny functions",
            "(func)".repeat(100),
            "(func)".repeat(2_000),
        ),
    ] {
        assert_eq!(load(inside), Ok(()), "{what}");
        assert_eq!(load(over), Err(LoadError::Invalid), "{what}");
    }
}

#[test]
fn precompiled_bytes() {
    // An ELF file (what wasmtime precompiles to), a PE file, and a component.
    let component = b"\0asm\x0d\0\x01\0";
    for bytes in [
        &b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0"[..],
        b"MZ\x90\0",
        component,
    ] {
        assert_eq!(Module::load(bytes).unwrap_err(), LoadError::Invalid);
    }
}

#[test]
fn proposals_outside_the_list_are_refused() {
    for (what, bytes) in [
        (
            "simd",
            declares("1", "(func (drop (v128.const i64x2 0 0)))"),
        ),
        ("threads", declares("1 1 shared", "")),
        ("memory64", declares("i64 1", "")),
        ("two memories", declares("1", "(memory 1)")),
        ("tail calls", declares("1", "(func $f (return_call $f))")),
        (
            "extended const",
            declares("1", "(global i32 (i32.add (i32.const 1) (i32.const 1)))"),
        ),
        (
            "wide arithmetic",
            declares(
                "1",
                "(func (param i64) (result i64 i64) (i64.mul_wide_u (local.get 0) (local.get 0)))",
            ),
        ),
        ("exceptions", declares("1", "(tag)")),
        ("gc", declares("1", "(type (struct))")),
    ] {
        assert_eq!(
            Module::load(&bytes).unwrap_err(),
            LoadError::Invalid,
            "{what}"
        );
    }
    // What a Rust build does use.
    for fields in [
        "(func (memory.fill (i32.const 0) (i32.const 0) (i32.const 8)))",
        "(func (param f32) (result i32) (i32.trunc_sat_f32_s (local.get 0)))",
        "(func (param i32) (result i32) (i32.extend8_s (local.get 0)))",
        "(func (result i32 i32) (i32.const 1) (i32.const 2))",
        r#"(global (export "g") (mut i32) (i32.const 0))"#,
        "(table 1 funcref) (func (drop (table.get 0 (i32.const 0))))",
    ] {
        started(&declares("1", fields));
    }
}

// --- Answers -------------------------------------------------------------------------------

#[test]
fn answer_out_of_bounds() {
    let end = 2 * 65536;
    for (ptr, len) in [
        (end, 1),
        (end - 1, 2),
        (16, end),
        (u32::MAX, 1),
        (u32::MAX, u32::MAX),
        (16, u32::MAX),
        (end + 1, 0),
    ] {
        let mut s = started(&guest(&packed(ptr, len)));
        assert_eq!(
            s.send(&timer()),
            Err(trapped(Trap::BadPointer)),
            "{ptr} {len}"
        );
    }
    // The last two bytes are inside.
    let mut s = started(&guest_with(
        r#"(data (i32.const 131070) "[]")"#,
        ALLOC,
        &packed(end - 2, 2),
    ));
    assert_eq!(s.send(&timer()).unwrap().actions, Ok(vec![]));
}

#[test]
fn a_block_out_of_bounds() {
    for ptr in ["-1", "131072", "131071"] {
        let mut s = sandbox(&guest_with(
            "",
            &format!("(i32.const {ptr})"),
            "(i64.const 0)",
        ));
        assert_eq!(
            s.start(&start_event(), StopFlag::new()),
            Err(trapped(Trap::BadPointer))
        );
    }
}

/// The answer is dropped whole and counted, and the plugin goes on.
fn dropped(bytes: &[u8], why: WasmError) {
    let mut s = started(bytes);
    for n in 1..=2 {
        assert_eq!(s.send(&timer()).unwrap().actions, Err(why));
        assert_eq!(s.counters().dropped_answers, n);
    }
    assert!(s.is_running());
    assert_eq!((s.failure(), s.counters().traps), (None, 0));
}

#[test]
fn oversized_answer() {
    let len = MAX_ANSWER as u32 + 1;
    let grow = format!("(drop (memory.grow (i32.const 5))) {}", packed(16, len));
    dropped(&guest(&grow), WasmError::TooLarge("answer"));
}

#[test]
fn thirty_three_actions() {
    let list = |n: usize| format!("[{}]", vec![r#"{"t":"timer_clear","slot":0}"#; n].join(","));
    dropped(&answers(&list(MAX_ACTIONS + 1)), WasmError::TooManyActions);
    let mut s = started(&answers(&list(MAX_ACTIONS)));
    assert_eq!(s.send(&timer()).unwrap().actions.unwrap().len(), 32);
}

#[test]
fn bad_json() {
    dropped(&answers("[{"), WasmError::Malformed);
    dropped(&answers("{}"), WasmError::Malformed);
    // A pointer with length 0 is an answer, and an empty one is no JSON.
    dropped(&guest(&packed(16, 0)), WasmError::Malformed);
}

#[test]
fn unknown_action() {
    dropped(
        &answers(r#"[{"t":"timer_clear","slot":0},{"t":"open_file"}]"#),
        WasmError::UnknownType,
    );
}

#[test]
fn nothing_is_printed() {
    let mut s = started(&answers(
        r#"[{"t":"store_set","key":"a","value":"planted-text"}]"#,
    ));
    let answer = s.send(&timer()).unwrap();
    assert!(answer.actions.is_ok());
    let printed = format!("{answer:?} {s:?}");
    assert!(!printed.contains("planted"), "{printed}");
}
