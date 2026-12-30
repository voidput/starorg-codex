//! What a [`LineTap`] is given. Made-up lines.

use super::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Line(String, Option<i64>, Vec<EventKind>),
    End(usize),
    Reset,
}

#[derive(Debug, Default, Clone)]
struct Tap(Arc<Mutex<Vec<Seen>>>);

impl LineTap for Tap {
    fn line(&mut self, line: &RawLine, t_ms: Option<i64>, events: &[LogEvent]) {
        assert_eq!(
            format!("{line:?}"),
            format!("RawLine({} bytes)", line.as_str().len())
        );
        self.0.lock().unwrap().push(Seen::Line(
            line.as_str().into(),
            t_ms,
            events.iter().map(|e| e.kind).collect(),
        ));
    }
    fn end(&mut self, events: &[LogEvent]) {
        self.0.lock().unwrap().push(Seen::End(events.len()));
    }
    fn reset(&mut self) {
        self.0.lock().unwrap().push(Seen::Reset);
    }
}

const T0: i64 = 1_767_323_045_000; // 2026-01-02T03:04:05Z

#[test]
fn a_tap_gets_every_line_its_events_and_the_reset() {
    let tap = Tap::default();
    let take = || std::mem::take(&mut *tap.0.lock().unwrap());
    let mut log = GameLog::new(false);
    log.fold_line("before the tap");
    log.set_tap(Some(Box::new(tap.clone())));
    let join = "<2026-01-02T03:04:05.000Z> [Notice] <Join PU> address[192.0.2.7] port[64123] \
                shard[pub_use1b_99999_010] @session[zq7]";
    log.feed_bytes(
        format!("\u{feff}Log started on Fri Jan  2 03:04:05 2026\r\nplain\r\n{join}\r\nhalf a li")
            .as_bytes(),
    );
    log.end_poll(T0);
    assert_eq!(
        take(),
        [
            Seen::Line(
                "Log started on Fri Jan  2 03:04:05 2026".into(),
                None,
                vec![EventKind::LogStarted]
            ),
            Seen::Line("plain".into(), None, vec![]),
            Seen::Line(join.into(), Some(T0), vec![EventKind::SessionJoin]),
            Seen::End(0),
        ]
    );
    log.feed_bytes(b"ne\n");
    log.reset();
    log.set_tap(None);
    log.fold_line("after the tap");
    assert_eq!(
        take(),
        [Seen::Line("half a line".into(), None, vec![]), Seen::Reset]
    );
}

#[test]
fn a_raw_line_is_cut_between_characters() {
    let line = RawLine {
        text: "aéb".into(),
        start: true,
        learned: Default::default(),
    };
    assert_eq!(line.cut(4), None);
    assert_eq!(line.cut(3).unwrap().as_str(), "aé");
    assert_eq!(line.cut(2).unwrap().as_str(), "a");
    assert!(line.cut(2).unwrap().is_start());
}

/// The game stamps the lines about the PC as well, so the start is told by what follows it.
#[test]
fn the_start_of_a_log_goes_up_to_the_login() {
    #[derive(Debug, Default, Clone)]
    struct Starts(Arc<Mutex<Vec<bool>>>);
    impl LineTap for Starts {
        fn line(&mut self, line: &RawLine, _: Option<i64>, _: &[LogEvent]) {
            self.0.lock().unwrap().push(line.is_start());
        }
        fn end(&mut self, _: &[LogEvent]) {}
        fn reset(&mut self) {}
    }
    let of = |log: &mut GameLog, body: &str| {
        let tap = Starts::default();
        log.set_tap(Some(Box::new(tap.clone())));
        log.fold_line(&format!("<2026-01-02T03:04:05.000Z> {body}"));
        log.set_tap(None);
        let seen = tap.0.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        seen[0]
    };
    for end in START_ENDS {
        let mut log = GameLog::new(false);
        for body in [
            "BackupNameAttachment=\" Build(1)\"",
            "Log started on Fri Jan  2 03:04:05 2026",
            "Host CPU: made up",
            "[Notice] <Made Up Tag> before the login",
            "- Connected joystick0: Made Up Stick",
        ] {
            assert!(of(&mut log, body), "{body}");
        }
        assert!(!of(&mut log, &format!("[Notice] {end} x")), "{end}");
        // Also for a tap that comes later.
        assert!(!of(&mut log, "anything"));
        // The game starts again, in this file or in another.
        assert!(of(&mut log, "Log started on Fri Jan  2 04:04:05 2026"));
        assert!(of(&mut log, "Host CPU: made up"));
        assert!(!of(&mut log, end));
        log.reset();
        assert!(of(&mut log, "Host CPU: made up"));
    }
}

/// What the login told holds for a tap that comes later, and only for that log.
#[test]
fn a_later_line_is_cleaned_with_what_the_login_told() {
    #[derive(Debug, Default, Clone)]
    struct Clean(Arc<Mutex<Vec<String>>>);
    impl LineTap for Clean {
        fn line(&mut self, line: &RawLine, _: Option<i64>, _: &[LogEvent]) {
            let known = redact::Known::new(["testuser"]);
            let clean = line.clean(&known).unwrap();
            let cut = line.cut(60).unwrap().clean(&known).unwrap();
            assert_eq!(cut.as_str().trim_end(), clean.as_str().trim_end());
            self.0.lock().unwrap().push(clean.as_str()[27..].into());
        }
        fn end(&mut self, _: &[LogEvent]) {}
        fn reset(&mut self) {}
    }
    const TS: &str = "<2026-01-02T03:04:05.000Z>";
    let login = format!(
        "{TS} [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - \
         updatedAt 2 - geid 1001 - accountId 7654321 - name TestUser - state STATE_CURRENT"
    );
    let line = format!("{TS} TestUser has 7654321{}", " ".repeat(40));
    let unknown = "[removed:user] has 7654321";
    // Without the People switch too.
    let mut log = GameLog::new(false);
    let tap = Clean::default();
    let last = |log: &mut GameLog| {
        log.set_tap(Some(Box::new(tap.clone())));
        log.fold_line(&line);
        log.set_tap(None);
        tap.0.lock().unwrap().pop().unwrap().trim_end().to_string()
    };
    assert_eq!(last(&mut log), unknown);
    log.fold_line(&login);
    assert_eq!(last(&mut log), "TestUser has [removed:account]");
    let debug = format!("{log:?}");
    assert!(!debug.contains("7654321") && !debug.contains("TestUser"));
    log.fold_line("Log started on Fri Jan  2 04:04:05 2026");
    assert_eq!(last(&mut log), unknown);
    log.fold_line(&login);
    log.reset();
    assert_eq!(last(&mut log), unknown);
}
