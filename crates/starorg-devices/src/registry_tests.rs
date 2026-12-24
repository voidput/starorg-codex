//! D4 and D6: the registry with the mock device. Synthetic ids only.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::guard::{MsClock, ReportPattern};
use crate::mock::{self, MockEvent, MockTransport};
use crate::{
    DeviceId, DeviceState, HidGrant, HidMatch, IoError, OutputId, OutputState, Registry, Rgb8,
};

const OWNER: &str = "com.example.lights";

fn o(s: &str) -> OutputId {
    OutputId::new(s).unwrap()
}

fn panel_id() -> DeviceId {
    "ffff:0001:ff00/SN-0001".parse().unwrap()
}

fn strip_id() -> DeviceId {
    "ffff:0002:ff00".parse().unwrap()
}

const RED: OutputState = OutputState::Colour(Rgb8::new(255, 0, 0));

fn setup() -> (MockTransport, Registry, Arc<Mutex<Vec<String>>>) {
    let t = MockTransport::new();
    let r = Registry::new(Arc::new(t.clone()));
    let audit = Arc::new(Mutex::new(Vec::new()));
    let a = audit.clone();
    r.set_audit(Arc::new(move |owner: &str, what: &str| {
        a.lock().unwrap().push(format!("{owner} {what}"))
    }));
    r.add_driver(t.driver(OWNER)).unwrap();
    (t, r, audit)
}

/// The state each frame gives one output.
fn of(frames: &[Vec<(String, OutputState)>], out: &str) -> Vec<OutputState> {
    frames
        .iter()
        .map(|f| f.iter().find(|(o, _)| o == out).unwrap().1.clone())
        .collect()
}

fn frames_in(ev: &[MockEvent]) -> Vec<Vec<(String, OutputState)>> {
    ev.iter()
        .filter_map(|e| match e {
            MockEvent::Frame(f) => Some(f.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_device_is_described_and_gets_its_whole_frame_on_open() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.flush();
    let ev = t.take(&p);
    assert_eq!(ev[0], MockEvent::Open);
    assert_eq!(
        ev[1],
        MockEvent::Get {
            report: mock::REPORT_IDENTITY,
            len: 2
        }
    );
    let frames = frames_in(&ev);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].len(), 10);
    assert!(frames[0].iter().all(|(_, s)| *s == OutputState::Release));
    let d = r.devices();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].id, panel_id());
    assert_eq!(d[0].state, DeviceState::Connected);
    assert_eq!(d[0].descriptor.as_ref().unwrap().model, "Test panel");
    // A second scan opens nothing new.
    r.scan().unwrap();
    r.flush();
    assert!(t.take(&p).is_empty());
}

#[test]
fn one_output_set_gives_one_whole_frame() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.flush();
    t.take(&p);
    r.set_outputs(&panel_id(), &[(o("led.4"), RED)]);
    r.flush();
    let frames = t.frames(&p);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].len(), 10);
    assert_eq!(of(&frames, "led.4"), [RED]);
    assert_eq!(of(&frames, "led.3"), [OutputState::Release]);
    // The same state again: no write.
    r.set_outputs(&panel_id(), &[(o("led.4"), RED)]);
    r.flush();
    assert!(t.take(&p).is_empty());
    // An output the model does not have is ignored.
    r.set_outputs(&panel_id(), &[(o("led.99"), RED)]);
    r.flush();
    assert!(t.take(&p).is_empty());
}

#[test]
fn a_burst_gives_one_write() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.flush();
    t.take(&p);
    // The device is slow: the first change is in flight while ten more arrive.
    t.block(true);
    r.set_outputs(&panel_id(), &[(o("led.0"), RED)]);
    let until = Instant::now() + Duration::from_secs(5);
    while t.waiting() == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(t.waiting(), 1);
    for i in 0..10u8 {
        let c = OutputState::Colour(Rgb8::new(0, 85 * (i % 4), 0));
        r.set_outputs(&panel_id(), &[(o("led.1"), c)]);
    }
    t.block(false);
    r.flush();
    let frames = t.frames(&p);
    assert_eq!(frames.len(), 2, "{frames:?}");
    assert_eq!(of(&frames, "led.0"), [RED, RED]);
    assert_eq!(
        of(&frames, "led.1")[1],
        OutputState::Colour(Rgb8::new(0, 85, 0))
    );
}

#[test]
fn replug_resends_the_whole_frame_and_wanted_state_is_kept_meanwhile() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(o("led.4"), RED)]);
    r.flush();
    t.take(&p);
    t.unplug(&p);
    r.scan().unwrap();
    let d = r.devices();
    assert_eq!(d[0].state, DeviceState::Disconnected);
    assert_eq!(d[0].connected, 0);
    // Changed while unplugged: kept in memory.
    r.set_outputs(&panel_id(), &[(o("led.5"), OutputState::Off)]);
    assert_eq!(r.wanted(&panel_id()).len(), 2);
    t.replug(&p);
    r.scan().unwrap();
    r.flush();
    let ev = t.take(&p);
    assert_eq!(ev[0], MockEvent::Open);
    let frames = frames_in(&ev);
    assert_eq!(frames.len(), 1);
    assert_eq!(of(&frames, "led.4"), [RED]);
    assert_eq!(of(&frames, "led.5"), [OutputState::Off]);
    assert_eq!(r.devices()[0].state, DeviceState::Connected);
}

#[test]
fn gone_mid_session_no_access_and_busy_are_told_apart() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    let s = t.plug_strip();
    t.fail_open(&s, Some(IoError::NoAccess));
    r.scan().unwrap();
    let state = |id: &DeviceId| r.devices().into_iter().find(|d| &d.id == id).unwrap().state;
    assert_eq!(state(&strip_id()), DeviceState::NoAccess);
    assert_eq!(state(&panel_id()), DeviceState::Connected);
    // Gone mid-session: the next write finds it gone.
    t.fail_io(&p, Some(IoError::Gone));
    r.set_outputs(&panel_id(), &[(o("led.0"), RED)]);
    r.flush();
    assert_eq!(state(&panel_id()), DeviceState::Disconnected);
    // No access is tried again on the next scan; busy is its own state.
    t.fail_open(&s, Some(IoError::Busy));
    r.scan().unwrap();
    assert_eq!(state(&strip_id()), DeviceState::Busy);
    t.fail_open(&s, None);
    r.scan().unwrap();
    assert_eq!(state(&strip_id()), DeviceState::Connected);
}

/// The worker may find the unit gone before it reaches the flush asked of it, and end with the
/// ask unanswered: that is an unplugged device, not a driver that hangs.
#[test]
fn a_unit_found_gone_during_an_ask_is_disconnected_and_not_hung() {
    for _ in 0..200 {
        let (t, r, _) = setup();
        let audit = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = audit.clone();
        r.set_audit(Arc::new(move |_, what| {
            seen.lock().unwrap().push(what.to_string())
        }));
        let p = t.plug_panel();
        r.scan().unwrap();
        r.flush();
        t.fail_io(&p, Some(IoError::Gone));
        r.set_outputs(&panel_id(), &[(o("led.0"), RED)]);
        r.flush();
        assert_eq!(r.devices()[0].state, DeviceState::Disconnected);
        assert_eq!(*audit.lock().unwrap(), Vec::<String>::new());
    }
}

#[test]
fn three_other_errors_in_a_row_put_a_device_in_error_until_try_again() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.flush();
    t.fail_io(&p, Some(IoError::Other("synthetic".into())));
    r.set_outputs(&panel_id(), &[(o("led.0"), RED)]);
    let until = Instant::now() + Duration::from_secs(5);
    while r.devices()[0].state != DeviceState::Error && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(r.devices()[0].state, DeviceState::Error);
    // A scan does not retry an error; "Try again" does.
    t.fail_io(&p, None);
    r.scan().unwrap();
    assert_eq!(r.devices()[0].state, DeviceState::Error);
    r.retry(&panel_id()).unwrap();
    r.flush();
    assert_eq!(r.devices()[0].state, DeviceState::Connected);
    assert_eq!(of(&t.frames(&p), "led.0").last(), Some(&RED));
}

#[test]
fn two_units_with_one_identity_show_the_same_lights() {
    let (t, r, _) = setup();
    let a = t.plug_strip();
    let b = t.plug_strip();
    r.scan().unwrap();
    r.set_outputs(&strip_id(), &[(o("bar"), OutputState::Level(3))]);
    r.flush();
    let d = r.devices();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].connected, 2);
    assert_eq!(
        of(&t.frames(&a), "bar").last(),
        Some(&OutputState::Level(3))
    );
    assert_eq!(
        of(&t.frames(&b), "bar").last(),
        Some(&OutputState::Level(3))
    );
}

#[test]
fn release_on_last_unbind_on_stop_and_on_exit() {
    let (t, r, _) = setup();
    let p = t.plug_panel();
    let s = t.plug_strip();
    r.scan().unwrap();
    r.set_outputs(&panel_id(), &[(o("led.0"), RED)]);
    r.flush();
    t.take(&p);
    // Last binding of the panel removed.
    r.release_device(&panel_id());
    assert_eq!(
        t.take(&p),
        [
            MockEvent::Set {
                report: mock::REPORT_RELEASE,
                body: vec![]
            },
            MockEvent::Release
        ]
    );
    assert!(r.wanted(&panel_id()).is_empty());
    // Nothing more to send after it.
    r.flush();
    assert!(t.take(&p).is_empty());
    // Plugin stopped: every device of its driver is released and closed.
    t.take(&s);
    r.remove_driver(OWNER);
    assert!(t.take(&p).contains(&MockEvent::Release));
    assert!(t.take(&s).contains(&MockEvent::Release));
    // App exit with a driver back on.
    r.add_driver(t.driver(OWNER)).unwrap();
    r.scan().unwrap();
    r.flush();
    t.take(&p);
    r.shutdown();
    assert!(t.take(&p).contains(&MockEvent::Release));
    assert!(r.devices().iter().all(|d| d.connected == 0));
}

#[test]
fn a_match_outside_the_grant_is_refused() {
    let (t, r, audit) = setup();
    let mut spec = t.driver("com.example.other");
    spec.matches = vec![HidMatch {
        vendor: 0xfffe,
        product: None,
        usage_page: 0xff00,
        interface: None,
    }];
    assert!(r.add_driver(spec).is_err());
    assert_eq!(
        audit.lock().unwrap().as_slice(),
        ["com.example.other hid:match_outside_grant fffe:ff00"]
    );
}

const MOCK_FLASH: &[ReportPattern] = &[ReportPattern {
    vendor: mock::VENDOR,
    usage_page: mock::USAGE_PAGE,
    report: mock::REPORT_RELEASE,
    prefix: &[],
}];

#[test]
fn a_refused_report_is_audited_and_never_reaches_the_device() {
    // The never-send list holds the mock's release report: even with it in the grant, the
    // release is refused and audited.
    let t = MockTransport::new();
    let r = Registry::build(
        Arc::new(t.clone()),
        crate::guard::system_clock(),
        MOCK_FLASH,
    );
    let audit = Arc::new(Mutex::new(Vec::new()));
    let a = audit.clone();
    r.set_audit(Arc::new(move |owner: &str, what: &str| {
        a.lock().unwrap().push(format!("{owner} {what}"))
    }));
    let mut spec = t.driver(OWNER);
    spec.grants = vec![HidGrant {
        vendor: mock::VENDOR,
        usage_page: mock::USAGE_PAGE,
        feature_reports: vec![
            mock::REPORT_IDENTITY,
            mock::REPORT_FRAME,
            mock::REPORT_RELEASE,
        ],
    }];
    r.add_driver(spec).unwrap();
    let p = t.plug_panel();
    r.scan().unwrap();
    r.release_device(&panel_id());
    assert!(!t.take(&p).contains(&MockEvent::Release));
    assert_eq!(
        audit.lock().unwrap().as_slice(),
        [format!("{OWNER} hid:never_send ffff:ff00 report 0x03")]
    );
}

#[test]
fn the_cap_drops_writes_and_the_last_frame_still_lands() {
    let t = MockTransport::new();
    let now = Arc::new(AtomicU64::new(0));
    let c = now.clone();
    let clock: MsClock = Arc::new(move || c.load(Ordering::SeqCst));
    let r = Registry::with_clock(Arc::new(t.clone()), clock);
    r.add_driver(t.driver(OWNER)).unwrap();
    let p = t.plug_panel();
    // The identity read and the open frame take two of the five tokens.
    r.scan().unwrap();
    r.flush();
    t.take(&p);
    for i in 1..=10u8 {
        let c = OutputState::Colour(Rgb8::new(85 * (i % 4), 0, 0));
        r.set_outputs(&panel_id(), &[(o("led.0"), c)]);
        r.flush();
    }
    assert_eq!(t.frames(&p).len(), 3, "the burst left three tokens");
    // The clock moves: the worker retries on its own and sends the newest frame only.
    now.store(1_000, Ordering::SeqCst);
    let until = Instant::now() + Duration::from_secs(5);
    let mut frames = Vec::new();
    while frames.is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        frames = t.frames(&p);
    }
    assert_eq!(frames.len(), 1);
    assert_eq!(
        of(&frames, "led.0"),
        [OutputState::Colour(Rgb8::new(170, 0, 0))]
    );
}
