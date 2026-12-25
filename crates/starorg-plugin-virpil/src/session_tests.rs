//! Session tests on the fake port (tasks V4 to V7): byte-exact sequences for every row of the
//! spec's Reset table, the frame fixtures, latest wins, the length probe, the error classes
//! and the marker. Synthetic layout, synthetic ids.

use std::sync::atomic::Ordering;
use std::time::Duration;

use starorg_devices::{
    DeviceDriver, DriverError, IoError, OutputFrame, OutputId, OutputState, Refusal, Rgb8,
};

use crate::proto::{IDENTITY_WAIT, Layout};
use crate::session::{Session, UNKNOWN_MODEL, error_class, output_id};
use crate::testing::*;

const L36: usize = 36;

fn red() -> OutputState {
    OutputState::Colour(Rgb8::new(255, 0, 0))
}

fn green() -> OutputState {
    OutputState::Colour(Rgb8::new(0, 255, 0))
}

fn blue() -> OutputState {
    OutputState::Colour(Rgb8::new(0, 0, 255))
}

/// A whole frame for `n` LEDs: everything released but the ones given.
fn frame(n: u8, set: &[(u8, OutputState)]) -> Vec<(OutputId, OutputState)> {
    (0..n)
        .map(|a| {
            let st = set
                .iter()
                .find(|(x, _)| *x == a)
                .map(|(_, s)| s.clone())
                .unwrap_or_default();
            (output_id(a), st)
        })
        .collect()
}

fn render(
    s: &mut Session,
    io: &mut FakePort,
    f: &[(OutputId, OutputState)],
) -> Result<(), DriverError> {
    s.render(io, &OutputFrame { states: f })
}

/// An open panel (product 0x0001, synthetic serial), identity read done, calls cleared.
fn open_panel(t: &TestEnv) -> (Session, FakePort) {
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, Some("TEST-1")));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    let d = s.describe(&mut io).unwrap();
    assert_eq!(d.model, "Test panel");
    io.take();
    (s, io)
}

fn open_grip(t: &TestEnv) -> (Session, FakePort) {
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0002, Some("TEST-2")));
    let mut io = FakePort::with_reply(&GRIP_REPLY());
    s.describe(&mut io).unwrap();
    io.take();
    (s, io)
}

fn tick(t: &TestEnv) {
    t.now.fetch_add(200, Ordering::SeqCst);
}

#[test]
fn open_sends_the_identity_read_only_then_waits_100_ms_then_reads() {
    let t = env(Some(Layout::SYNTHETIC));
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, Some("TEST-1")));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    let d = s.describe(&mut io).unwrap();
    assert_eq!(
        io.calls,
        [Call::Set(0x02, identity_body(L36)), Call::Get(0x02, L36)]
    );
    assert_eq!(t.sleeps.lock().unwrap().as_slice(), [IDENTITY_WAIT]);
    assert_eq!(IDENTITY_WAIT, Duration::from_millis(100));
    // The descriptor comes from the table: labels, groups, 2-bit RGB.
    assert!(d.mapped);
    assert_eq!(
        d.outputs
            .iter()
            .map(|o| o.label.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C"]
    );
    assert_eq!(
        d.layout.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
        ["Top", "Bottom"]
    );
    assert!(d.check().is_ok());
    // An all-release frame on open sends nothing: the device already shows its own colours.
    render(&mut s, &mut io, &frame(3, &[])).unwrap();
    assert_eq!(io.calls.len(), 2);
    // So does a release with nothing of ours showing.
    s.release(&mut io).unwrap();
    assert_eq!(io.calls.len(), 2);
    assert_eq!(t.storage.len(), 0);
}

#[test]
fn with_no_measured_layout_nothing_is_sent_at_all() {
    let t = env(None);
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, Some("TEST-1")));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    let d = s.describe(&mut io).unwrap();
    assert_eq!(d.model, UNKNOWN_MODEL);
    assert!(d.outputs.is_empty());
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    s.release(&mut io).unwrap();
    assert!(io.calls.is_empty());
}

#[test]
fn the_shipped_layout_is_not_measured_yet() {
    // When the owner moves the measured bytes in (after spec Open 1 and V0), this test goes,
    // together with the provenance note.
    assert!(Layout::MEASURED.is_none());
}

#[test]
fn identity_resolves_to_measured_untested_family_unknown_or_no_leds() {
    let t = env(Some(Layout::SYNTHETIC));
    let cases: &[(u16, Vec<u8>, &str, usize, bool)] = &[
        (0x0001, reply(1, 2), "Test panel", 3, true),
        (0x0002, reply(1, 3), "Test grip", 9, true),
        (0x0003, reply(1, 4), "Untested grip (untested)", 2, true),
        (
            0x0004,
            reply(5, 9),
            "Virpil older grip (untested)",
            32,
            true,
        ),
        (0x0005, reply(7, 7), UNKNOWN_MODEL, 0, true),
        // A product the table marks as having no LEDs: no identity read (Open 6).
        (0x00ee, reply(1, 2), "Test pedals", 0, false),
    ];
    for (product, r, model, leds, read) in cases {
        let mut s = Session::new(t.env.clone());
        s.opened(&device(*product, None));
        let mut io = FakePort::with_reply(r);
        let d = s.describe(&mut io).unwrap();
        assert_eq!(d.model, *model);
        assert_eq!(d.outputs.len(), *leds, "{model}");
        assert_eq!(!io.calls.is_empty(), *read, "{model}");
        if *leds == 9 || *leds == 32 {
            assert!(!d.mapped);
            assert_eq!(d.outputs[0].label, "LED 1");
        }
    }
    let lines = t.env.shared.diagnostics();
    let st: Vec<&str> = lines.iter().map(|(_, d)| d.status).collect();
    assert_eq!(
        st,
        [
            "measured", "measured", "untested", "untested", "unknown", "no_leds"
        ]
    );
}

#[test]
fn the_diagnostics_lines_carry_no_serial() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    s.release(&mut io).unwrap();
    let lines = t.env.shared.diagnostics();
    assert_eq!(lines.len(), 1);
    let (key, d) = &lines[0];
    assert_eq!(key, "3344:0001:ff00");
    assert_eq!(d.model.as_deref(), Some("test-panel"));
    assert_eq!((d.leds, d.frames, d.resets), (3, 1, 1));
    assert_eq!(d.report_len, Some(37));
}

#[test]
fn a_short_identity_reply_is_an_error_not_a_panic() {
    let t = env(Some(Layout::SYNTHETIC));
    for n in [0, 1, 7] {
        let mut s = Session::new(t.env.clone());
        s.opened(&device(0x0001, None));
        let mut io = FakePort::with_reply(&reply(1, 2)[..n]);
        assert!(matches!(s.describe(&mut io), Err(DriverError::Protocol(_))));
    }
}

#[test]
fn frame_fixtures_wanted_state_in_exact_bytes_out() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(
        &mut s,
        &mut io,
        &frame(3, &[(0, red()), (2, OutputState::Off)]),
    )
    .unwrap();
    tick(&t);
    // Another colour on another LED; nothing released: no reset.
    let three = frame(3, &[(0, red()), (1, blue()), (2, OutputState::Off)]);
    render(&mut s, &mut io, &three).unwrap();
    assert_eq!(
        io.sets(),
        [
            frame_body(PANEL_CMD, &[(0, RED), (2, OFF)], L36),
            frame_body(PANEL_CMD, &[(0, RED), (1, BLUE), (2, OFF)], L36),
        ]
    );
    // The same state again sends nothing (no keep-alive).
    tick(&t);
    render(&mut s, &mut io, &three).unwrap();
    assert_eq!(io.sets().len(), 2);
    // A grip takes the grip's frame command.
    let (mut g, mut gio) = open_grip(&t);
    render(&mut g, &mut gio, &frame(9, &[(8, green())])).unwrap();
    assert_eq!(gio.sets(), [frame_body(GRIP_CMD, &[(8, GREEN)], L36)]);
}

#[test]
fn every_report_of_a_full_session_is_on_the_allowlist() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    for i in 0..20u8 {
        let a = i % 3;
        let st = if i % 2 == 0 { red() } else { OutputState::Off };
        tick(&t);
        let _ = render(&mut s, &mut io, &frame(3, &[(a, st)]));
    }
    s.release(&mut io).unwrap();
    let allowed = Layout::SYNTHETIC.commands();
    assert!(io.calls.len() > 20);
    for c in &io.calls {
        match c {
            Call::Set(r, b) => {
                assert_eq!(*r, 0x02);
                assert_eq!(b.len(), L36);
                assert!(allowed.contains(&b[0]), "{b:02x?}");
            }
            Call::Get(r, _) => assert_eq!(*r, 0x02),
        }
    }
}

// The Reset table, one test per row.

#[test]
fn reset_row_plugin_stopped_or_paused() {
    // The registry calls `release` when the plugin stops or pauses (remove_driver).
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(1, green())])).unwrap();
    s.release(&mut io).unwrap();
    assert_eq!(
        io.sets(),
        [frame_body(PANEL_CMD, &[(1, GREEN)], L36), reset_body(L36)]
    );
    assert_eq!(t.storage.len(), 0, "the marker is cleared after the reset");
    // A second release has nothing left to give back.
    s.release(&mut io).unwrap();
    assert_eq!(io.sets().len(), 2);
}

#[test]
fn reset_row_game_not_running_wanted_state_all_firmware() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red()), (1, green())])).unwrap();
    tick(&t);
    render(&mut s, &mut io, &frame(3, &[])).unwrap();
    assert_eq!(
        io.sets(),
        [
            frame_body(PANEL_CMD, &[(0, RED), (1, GREEN)], L36),
            reset_body(L36)
        ]
    );
    assert_eq!(t.storage.len(), 0);
}

#[test]
fn reset_row_last_binding_removed_or_device_unbound() {
    // The engine releases the device (`Registry::release_device`): the driver's `release`.
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_grip(&t);
    render(&mut s, &mut io, &frame(9, &[(4, OutputState::Off)])).unwrap();
    s.release(&mut io).unwrap();
    assert_eq!(
        io.sets(),
        [frame_body(GRIP_CMD, &[(4, OFF)], L36), reset_body(L36)]
    );
}

#[test]
fn reset_row_app_quitting() {
    // The host's shutdown path releases every device: the reset is the one call made.
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(2, red())])).unwrap();
    io.take();
    s.release(&mut io).unwrap();
    assert_eq!(io.calls, [Call::Set(0x02, reset_body(L36))]);
}

#[test]
fn reset_row_one_led_released_while_others_stay_overridden() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red()), (1, green())])).unwrap();
    tick(&t);
    render(&mut s, &mut io, &frame(3, &[(1, green())])).unwrap();
    assert_eq!(
        io.sets(),
        [
            frame_body(PANEL_CMD, &[(0, RED), (1, GREEN)], L36),
            reset_body(L36),
            frame_body(PANEL_CMD, &[(1, GREEN)], L36),
        ]
    );
    // Off is an override, not a release: no reset.
    tick(&t);
    render(&mut s, &mut io, &frame(3, &[(1, OutputState::Off)])).unwrap();
    assert_eq!(io.sets()[3..], [frame_body(PANEL_CMD, &[(1, OFF)], L36)]);
}

#[test]
fn reset_row_opened_with_the_marker_set_resets_before_anything_else() {
    // V7: a session killed mid-way (no release, no clean stop), then the device opened again.
    let t = env(Some(Layout::SYNTHETIC));
    {
        let (mut s, mut io) = open_panel(&t);
        render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
        assert_eq!(t.storage.len(), 1, "marker set before the first frame");
        // Dropped here: the crash.
    }
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, Some("TEST-1")));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    s.describe(&mut io).unwrap();
    assert_eq!(
        io.calls,
        [
            Call::Set(0x02, reset_body(L36)),
            Call::Set(0x02, identity_body(L36)),
            Call::Get(0x02, L36),
        ]
    );
    assert_eq!(t.storage.len(), 0, "cleared after the reset");
    // Another device's marker is its own.
    let mut other = Session::new(t.env.clone());
    other.opened(&device(0x0001, Some("TEST-9")));
    let mut io2 = FakePort::with_reply(&PANEL_REPLY());
    other.describe(&mut io2).unwrap();
    assert_eq!(io2.sets(), [identity_body(L36)]);
}

#[test]
fn reset_row_device_unplugged_sends_nothing_and_the_marker_stays() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    io.take();
    io.fail = Some(IoError::Gone);
    tick(&t);
    let e = render(&mut s, &mut io, &frame(3, &[(0, green())])).unwrap_err();
    assert_eq!(error_class(&e), "gone");
    assert_eq!(s.release(&mut io), Err(DriverError::Io(IoError::Gone)));
    assert!(io.calls.is_empty());
    assert_eq!(t.storage.len(), 1);
    // Plugged back in: a new session resets first.
    let mut s2 = Session::new(t.env.clone());
    s2.opened(&device(0x0001, Some("TEST-1")));
    let mut io2 = FakePort::with_reply(&PANEL_REPLY());
    s2.describe(&mut io2).unwrap();
    assert_eq!(io2.sets()[0], reset_body(L36));
}

#[test]
fn after_a_failed_write_the_next_frame_resets_first() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    io.fail = Some(IoError::Other("glitch".into()));
    tick(&t);
    assert!(render(&mut s, &mut io, &frame(3, &[(0, green())])).is_err());
    io.fail = None;
    io.take();
    tick(&t);
    render(&mut s, &mut io, &frame(3, &[(0, green())])).unwrap();
    assert_eq!(
        io.sets(),
        [reset_body(L36), frame_body(PANEL_CMD, &[(0, GREEN)], L36)]
    );
}

#[test]
fn latest_wins_when_the_cap_holds_a_frame_back() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    io.limited = true;
    assert_eq!(
        render(&mut s, &mut io, &frame(3, &[(0, red())])),
        Err(DriverError::Io(IoError::Limited))
    );
    io.limited = false;
    // The registry hands the newest state on its next try; the older one is never sent.
    render(&mut s, &mut io, &frame(3, &[(0, green())])).unwrap();
    assert_eq!(io.sets(), [frame_body(PANEL_CMD, &[(0, GREEN)], L36)]);
}

#[test]
fn frames_closer_than_100_ms_are_merged_into_the_newest() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    t.now.fetch_add(50, Ordering::SeqCst);
    assert_eq!(
        render(&mut s, &mut io, &frame(3, &[(0, red()), (2, green())])),
        Err(DriverError::Io(IoError::Limited))
    );
    t.now.fetch_add(49, Ordering::SeqCst);
    assert!(render(&mut s, &mut io, &frame(3, &[(0, red()), (1, blue())])).is_err());
    t.now.fetch_add(1, Ordering::SeqCst);
    render(&mut s, &mut io, &frame(3, &[(0, red()), (1, green())])).unwrap();
    assert_eq!(
        io.sets(),
        [
            frame_body(PANEL_CMD, &[(0, RED)], L36),
            frame_body(PANEL_CMD, &[(0, RED), (1, GREEN)], L36),
        ]
    );
    // A reset is not held back by the gap.
    s.release(&mut io).unwrap();
    assert_eq!(io.sets().len(), 3);
}

#[test]
fn the_length_probe_refuses_37_then_38_and_keeps_39() {
    let t = env(Some(Layout::SYNTHETIC));
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, Some("TEST-1")));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    io.refuse_lens = vec![36, 37];
    s.describe(&mut io).unwrap();
    assert_eq!(
        io.calls,
        [Call::Set(0x02, identity_body(38)), Call::Get(0x02, 38)]
    );
    io.take();
    render(&mut s, &mut io, &frame(3, &[(0, red())])).unwrap();
    assert_eq!(io.sets(), [frame_body(PANEL_CMD, &[(0, RED)], 38)]);
    let d = &t.env.shared.diagnostics()[0].1;
    assert_eq!(d.report_len, Some(39));
    assert_eq!(d.frames, 1);
}

#[test]
fn the_probe_gives_up_after_39_and_other_errors_are_not_retried() {
    let t = env(Some(Layout::SYNTHETIC));
    let mut s = Session::new(t.env.clone());
    s.opened(&device(0x0001, None));
    let mut io = FakePort::with_reply(&PANEL_REPLY());
    io.refuse_lens = vec![36, 37, 38];
    let e = s.describe(&mut io).unwrap_err();
    assert_eq!(error_class(&e), "other");
    assert!(io.calls.is_empty());
    for (err, class) in [
        (IoError::NoAccess, "permission"),
        (IoError::Gone, "gone"),
        (IoError::Refused(Refusal::NeverSend), "refused"),
        (IoError::Busy, "busy"),
    ] {
        let mut s = Session::new(t.env.clone());
        s.opened(&device(0x0001, None));
        // Refuses 37 too: a non-length error on the first try is still not retried.
        let mut io = FakePort::with_reply(&PANEL_REPLY());
        io.fail = Some(err.clone());
        let e = s.describe(&mut io).unwrap_err();
        assert_eq!(e, DriverError::Io(err));
        assert_eq!(error_class(&e), class);
        assert!(io.calls.is_empty());
    }
    assert_eq!(
        t.env.shared.diagnostics()[0].1.last_error,
        Some("busy"),
        "the last error class is kept for the diagnostics"
    );
}

#[test]
fn an_untested_model_is_driven_only_after_try_this_device() {
    let t = env(Some(Layout::SYNTHETIC));
    let id = device(0x0003, None);
    let mut s = Session::new(t.env.clone());
    s.opened(&id);
    let mut io = FakePort::with_reply(&reply(1, 4));
    s.describe(&mut io).unwrap();
    io.take();
    render(&mut s, &mut io, &frame(2, &[(0, red())])).unwrap();
    assert!(io.calls.is_empty());
    t.env.shared.set_tried(&id, true);
    render(&mut s, &mut io, &frame(2, &[(0, red())])).unwrap();
    s.release(&mut io).unwrap();
    assert_eq!(
        io.sets(),
        [frame_body(GRIP_CMD, &[(0, RED)], L36), reset_body(L36)]
    );
}

#[test]
fn without_plugin_storage_nothing_is_written() {
    let mut t = env(Some(Layout::SYNTHETIC));
    t.env.storage = None;
    let (mut s, mut io) = open_panel(&t);
    assert!(render(&mut s, &mut io, &frame(3, &[(0, red())])).is_err());
    assert!(io.calls.is_empty());
}

#[test]
fn colours_map_to_the_nearest_of_four_levels() {
    let t = env(Some(Layout::SYNTHETIC));
    let (mut s, mut io) = open_panel(&t);
    render(
        &mut s,
        &mut io,
        &frame(3, &[(0, OutputState::Colour(Rgb8::new(85, 170, 255)))]),
    )
    .unwrap();
    assert_eq!(
        io.sets(),
        [frame_body(
            PANEL_CMD,
            &[(0, 0x40 | (1 << 4) | (2 << 2) | 3)],
            L36
        )]
    );
}
