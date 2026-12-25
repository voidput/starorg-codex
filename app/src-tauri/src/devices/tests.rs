//! The device runtime on its own and over the mock backend: what a late command, a held event, a
//! slow host or a changed table do. Synthetic ids only; the transport is the mock's.

use super::*;
use crate::contract::devices::*;
use crate::contract::mock::MockBackend;
use crate::contract::mock_devices::live;
use std::sync::atomic::AtomicUsize;

const PANEL: &str = "ffff:0001:ff00/SN-0001";

fn runtime() -> DevicesRuntime {
    DevicesRuntime::new(Registry::new(Arc::new(NoDevices)), Bus::new())
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(3), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn save(b: &MockBackend, output: &str) {
    b.device_binding_save(DeviceBindingSaveRequest {
        channel: live(),
        device: PANEL.into(),
        binding: BindingInput {
            output: output.into(),
            signal: "control.gear".into(),
            enabled: true,
            priority: None,
            rules: None,
        },
        index: None,
        expect: None,
    })
    .unwrap();
}

/// Review finding: an event inside the gap was sent by the pump's next round only, so with
/// the engine off (a change while devices are off) the window never heard of it.
#[test]
fn an_event_held_back_arrives_with_the_engine_off() {
    let rt = runtime();
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    rt.set_sink(Arc::new(move |_| {
        c.fetch_add(1, Ordering::SeqCst);
    }));
    for _ in 0..5 {
        rt.table_changed("a/LIVE", &DevicesTable::new());
    }
    assert!(!rt.running());
    until("the held event", || n.load(Ordering::SeqCst) == 2);
    std::thread::sleep(EVENT_GAP * 2);
    assert_eq!(n.load(Ordering::SeqCst), 2, "one for the whole burst");
}

/// Review finding: a `devices_list` already past the first check could start an engine after
/// the app's shutdown.
#[test]
fn no_engine_starts_after_shutdown() {
    let rt = runtime();
    rt.shutdown();
    rt.ensure_pump();
    assert!(!rt.running());
}

/// Review finding: a round loaded the table without the profile lock, so it could hand the
/// engine an older one after a save had handed it the new one.
#[test]
fn the_engine_never_keeps_an_older_table_than_the_profile() {
    let b = Arc::new(MockBackend::default());
    let rt = b.devices_runtime();
    rt.tick(b.as_ref());
    // The next round loads the channel's table again, and a save comes in between.
    *lock(&rt.inner.driving) = None;
    let (x, saver) = (b.clone(), Arc::new(Mutex::new(None)));
    let s = saver.clone();
    *lock(&b.devices.after_read) = Some(Box::new(move || {
        let (done, wait) = channel();
        *lock(&s) = Some(std::thread::spawn(move || {
            save(&x, "led.5");
            let _ = done.send(());
        }));
        let _ = wait.recv_timeout(Duration::from_millis(500));
    }));
    rt.tick(b.as_ref());
    let t = lock(&saver).take();
    t.expect("the save ran").join().unwrap();
    let (tx, rx) = channel();
    assert!(rt.inner.send(Msg::Read(tx)));
    let engine = rx.recv_timeout(ASK).unwrap();
    assert_eq!(engine, ops::load(b.as_ref(), &live()).unwrap().table);
}

fn hold(ask: AskHold) -> Arc<AppHold> {
    Arc::new(AppHold {
        ask,
        then: Box::new(|| {}),
        state: Mutex::default(),
    })
}

/// The plugin host's thread may be waiting for the engine: asking it for the hold never makes
/// the engine wait, and the newest wish wins.
#[test]
fn asking_for_the_hold_never_waits_for_the_host() {
    let gate = Arc::new(Mutex::new(()));
    let shut = lock(&gate);
    let g = gate.clone();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let a = asked.clone();
    let h = hold(Box::new(move |on| {
        drop(lock(&g));
        lock(&a).push(on);
        Ok(())
    }));
    let t = Instant::now();
    assert!(h.set(true).is_err(), "not agreed yet");
    assert!(h.set(false).is_err());
    assert!(t.elapsed() < Duration::from_millis(500));
    drop(shut);
    until("settled", || h.set(false).is_ok());
    assert!(!h.taken());
    assert_eq!(lock(&asked).last(), Some(&false));
    until("taken", || h.set(true).is_ok());
    assert!(h.taken());
}

#[test]
fn a_refused_hold_is_asked_again() {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    let h = hold(Box::new(move |_| {
        if c.fetch_add(1, Ordering::SeqCst) == 0 {
            Err("not yet".into())
        } else {
            Ok(())
        }
    }));
    until("taken at a later step", || h.set(true).is_ok());
    assert!(n.load(Ordering::SeqCst) >= 2);
}

#[test]
fn a_thread_that_hangs_is_not_waited_for() {
    let (tx, rx) = channel::<()>();
    let hangs = std::thread::spawn(move || {
        let _ = rx.recv();
    });
    let t = Instant::now();
    assert!(!join_within(hangs, Duration::from_millis(50)));
    assert!(t.elapsed() < Duration::from_secs(1));
    drop(tx);
    assert!(join_within(std::thread::spawn(|| {}), STOP_WAIT));
}
