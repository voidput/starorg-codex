//! Security review regressions for the registry: a grant that outlives its plugin, a driver
//! that panics or hangs, unbounded maps, two owners on one interface. Synthetic ids only.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::driver::{DeviceDriver, DriverError, DriverSpec, HidMatch, OutputFrame};
use crate::io::DeviceIo;
use crate::kinds::{Descriptor, OutputId, OutputState, Rgb8};
use crate::mock::{self, MockEvent, MockTransport};
use crate::registry::MAX_DEVICES;
use crate::{DeviceId, DeviceState, Registry};

const OWNER: &str = "com.example.lights";
const RED: OutputState = OutputState::Colour(Rgb8::new(255, 0, 0));

fn panel_id() -> DeviceId {
    "ffff:0001:ff00/SN-0001".parse().unwrap()
}

fn led0() -> OutputId {
    OutputId::new("led.0").unwrap()
}

fn audit_of(r: &Registry) -> Arc<Mutex<Vec<String>>> {
    let audit = Arc::new(Mutex::new(Vec::new()));
    let a = audit.clone();
    r.set_audit(Arc::new(move |owner: &str, what: &str| {
        a.lock().unwrap().push(format!("{owner} {what}"))
    }));
    audit
}

fn wait_for(mut f: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    f()
}

fn releases(ev: &[MockEvent]) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(
                e,
                MockEvent::Set {
                    report: mock::REPORT_RELEASE,
                    ..
                }
            )
        })
        .count()
}

/// What a test driver does in each call.
#[derive(Clone, Default)]
struct Hooks {
    panic_render: Arc<AtomicBool>,
    protocol_render: Arc<AtomicBool>,
    hang_release: Arc<AtomicBool>,
    hang_describe: Arc<AtomicBool>,
    /// Describe calls running now.
    describing: Arc<AtomicUsize>,
}

struct TestDriver {
    hooks: Hooks,
}

fn hang_while(flag: &AtomicBool) {
    let until = Instant::now() + Duration::from_secs(20);
    while flag.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl DeviceDriver for TestDriver {
    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError> {
        self.hooks.describing.fetch_add(1, Ordering::SeqCst);
        hang_while(&self.hooks.hang_describe);
        let r = io.get_feature(mock::REPORT_IDENTITY, 2);
        self.hooks.describing.fetch_sub(1, Ordering::SeqCst);
        r?;
        Ok(mock::panel_descriptor())
    }

    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError> {
        let lit = frame.states.iter().any(|(_, s)| *s != OutputState::Release);
        if lit && self.hooks.panic_render.load(Ordering::SeqCst) {
            panic!("synthetic driver panic");
        }
        if lit && self.hooks.protocol_render.load(Ordering::SeqCst) {
            return Err(DriverError::Protocol("synthetic".into()));
        }
        io.set_feature(mock::REPORT_FRAME, &[u8::from(lit)])?;
        Ok(())
    }

    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError> {
        hang_while(&self.hooks.hang_release);
        io.set_feature(mock::REPORT_RELEASE, &[])?;
        Ok(())
    }
}

fn spec(owner: &str, hooks: &Hooks) -> DriverSpec {
    let h = hooks.clone();
    DriverSpec {
        owner: owner.into(),
        grants: vec![mock::grant()],
        matches: vec![HidMatch {
            vendor: mock::VENDOR,
            product: None,
            usage_page: mock::USAGE_PAGE,
            interface: None,
        }],
        make: Arc::new(move || Box::new(TestDriver { hooks: h.clone() })),
    }
}

fn fast(t: &MockTransport) -> Registry {
    let r = Registry::new(Arc::new(t.clone()));
    r.set_timeouts(Duration::from_millis(200), Duration::from_millis(200));
    r
}

// 1. A driver grant outlives its plugin.

#[test]
fn remove_driver_during_a_scan_leaves_no_device_open_through_the_removed_driver() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    r.add_driver(t.driver(OWNER)).unwrap();
    let p = t.plug_panel();
    t.block(true);
    let rs = r.clone();
    let scan = std::thread::spawn(move || rs.scan());
    assert!(
        wait_for(|| t.waiting() > 0),
        "describe is waiting on the device"
    );
    let rr = r.clone();
    let remove = std::thread::spawn(move || rr.remove_driver(OWNER));
    std::thread::sleep(Duration::from_millis(50));
    t.block(false);
    scan.join().unwrap().unwrap();
    remove.join().unwrap();
    r.flush();
    assert!(
        r.devices()
            .iter()
            .all(|d| d.state != DeviceState::Connected),
        "{:?}",
        r.devices()
    );
    t.take(&p);
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    assert!(
        t.frames(&p).is_empty(),
        "nothing renders through a removed driver"
    );
}

#[test]
fn shutdown_during_a_scan_does_not_reopen_the_device_after_the_exit_release() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    r.add_driver(t.driver(OWNER)).unwrap();
    let p = t.plug_panel();
    t.block(true);
    let rs = r.clone();
    let scan = std::thread::spawn(move || rs.scan());
    assert!(wait_for(|| t.waiting() > 0));
    let rr = r.clone();
    let stop = std::thread::spawn(move || rr.shutdown());
    std::thread::sleep(Duration::from_millis(50));
    t.block(false);
    scan.join().unwrap().unwrap();
    stop.join().unwrap();
    r.flush();
    assert!(r.devices().iter().all(|d| d.connected == 0));
    t.take(&p);
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    assert!(t.frames(&p).is_empty());
}

// 2. A driver panic or a stop error ends the worker without a release.

#[test]
fn a_panicking_render_is_released_marked_error_and_audited() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let audit = audit_of(&r);
    let hooks = Hooks::default();
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.flush();
    t.take(&p);
    hooks.panic_render.store(true, Ordering::SeqCst);
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    assert!(wait_for(|| r.devices()[0].state == DeviceState::Error));
    assert_eq!(releases(&t.take(&p)), 1);
    assert!(
        audit
            .lock()
            .unwrap()
            .contains(&format!("{OWNER} driver:panic render"))
    );
}

#[test]
fn a_worker_stopped_by_protocol_errors_releases_what_it_showed() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let hooks = Hooks::default();
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    t.take(&p);
    hooks.protocol_render.store(true, Ordering::SeqCst);
    r.set_outputs(
        &panel_id(),
        &[(led0(), OutputState::Colour(Rgb8::new(0, 255, 0)))],
    );
    assert!(wait_for(|| r.devices()[0].state == DeviceState::Error));
    assert_eq!(releases(&t.take(&p)), 1);
}

#[test]
fn dropping_the_registry_releases_a_lit_device() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let hooks = Hooks::default();
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    t.take(&p);
    drop(r);
    assert!(wait_for(|| {
        let n = releases(&t.take(&p));
        n == 1
    }));
}

#[test]
fn an_unlit_device_is_not_released_again_on_exit() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let hooks = Hooks::default();
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    r.release_device(&panel_id());
    t.take(&p);
    drop(r);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(releases(&t.take(&p)), 0);
}

// 3. A hung driver wedges the registry.

#[test]
fn a_hung_release_does_not_wedge_the_caller() {
    let t = MockTransport::new();
    let r = fast(&t);
    let hooks = Hooks::default();
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    t.plug_panel();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    r.flush();
    hooks.hang_release.store(true, Ordering::SeqCst);
    let (tx, rx) = channel();
    let rr = r.clone();
    std::thread::spawn(move || {
        rr.release_device(&panel_id());
        rr.shutdown();
        let _ = tx.send(());
    });
    let done = rx.recv_timeout(Duration::from_secs(3));
    hooks.hang_release.store(false, Ordering::SeqCst);
    assert!(done.is_ok(), "release_device and shutdown returned");
}

#[test]
fn dirty_marks_are_coalesced_while_a_worker_is_busy() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    r.add_driver(t.driver(OWNER)).unwrap();
    t.plug_panel();
    r.scan().unwrap();
    r.flush();
    t.block(true);
    r.set_outputs(&panel_id(), &[(led0(), RED)]);
    assert!(wait_for(|| t.waiting() > 0));
    let before = r.posted();
    for i in 0..1_000u32 {
        let c = OutputState::Colour(Rgb8::new((i % 256) as u8, 0, 0));
        r.set_outputs(&panel_id(), &[(led0(), c)]);
    }
    assert!(r.posted() - before <= 1, "{}", r.posted() - before);
    t.block(false);
    r.flush();
}

#[test]
fn a_hung_describe_leaks_at_most_one_thread_per_path() {
    let t = MockTransport::new();
    let r = fast(&t);
    let hooks = Hooks::default();
    hooks.hang_describe.store(true, Ordering::SeqCst);
    r.add_driver(spec(OWNER, &hooks)).unwrap();
    t.plug_panel();
    r.scan().unwrap();
    for _ in 0..5 {
        r.retry(&panel_id()).unwrap();
    }
    assert!(
        hooks.describing.load(Ordering::SeqCst) <= 1,
        "{}",
        hooks.describing.load(Ordering::SeqCst)
    );
    hooks.hang_describe.store(false, Ordering::SeqCst);
}

// 6. Unbounded maps, and two owners on one interface.

#[test]
fn spoofed_serials_cannot_grow_the_maps_without_bound() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    r.add_driver(t.driver(OWNER)).unwrap();
    for i in 0..(MAX_DEVICES + 10) {
        let p = t.plug(mock::STRIP, Some(&format!("SPOOF-{i}")));
        r.scan().unwrap();
        t.unplug(&p);
        r.scan().unwrap();
    }
    assert!(r.devices().len() <= MAX_DEVICES);
    for i in 0..(MAX_DEVICES + 10) {
        let id: DeviceId = format!("ffff:0002:ff00/W-{i}").parse().unwrap();
        r.set_outputs(&id, &[(led0(), RED)]);
    }
    assert!(r.wanted_len() <= MAX_DEVICES);
}

#[test]
fn a_second_owner_matching_the_same_interface_is_a_conflict() {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let audit = audit_of(&r);
    r.add_driver(t.driver(OWNER)).unwrap();
    let e = r.add_driver(t.driver("com.example.other")).unwrap_err();
    assert!(e.contains(OWNER), "{e}");
    assert_eq!(
        audit.lock().unwrap().as_slice(),
        [format!(
            "com.example.other hid:match_conflict ffff:ff00 {OWNER}"
        )]
    );
    // The same owner again replaces its own spec.
    r.add_driver(t.driver(OWNER)).unwrap();
}
