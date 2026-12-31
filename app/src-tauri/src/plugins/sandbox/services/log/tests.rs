//! The log as a plugin gets it: real files, the real reader, made-up lines.

use std::path::PathBuf;

use starorg_plugin_api::wasm::EventKind as Ev;
use starorg_plugin_host::sandbox::Granted;
use starorg_telemetry::gamelog::GameLog;
use starorg_telemetry::gamelog::tail::{Tail, apply};

use super::super::Services;
use super::super::tests::{ID, Rig, T0, slot};
use super::*;
use crate::plugins::sandbox::slots::DEFAULT_SENT_PER_DAY;

/// `t_ms` as the game writes it, for the first days of 2026.
fn stamp(t_ms: i64) -> String {
    // 2026-01-01T00:00:00Z
    let s = t_ms - 1_767_225_600_000;
    let (day, ms) = (s.div_euclid(86_400_000), s.rem_euclid(86_400_000));
    let (h, m) = (ms / 3_600_000, ms / 60_000 % 60);
    let date = if day < 0 {
        format!("2025-12-{:02}", 32 + day)
    } else {
        format!("2026-01-{:02}", day + 1)
    };
    format!(
        "<{date}T{h:02}:{m:02}:{:02}.{:03}Z>",
        ms / 1000 % 60,
        ms % 1000
    )
}

const TAIL: &str = "[Team_X]";

/// A line that makes an event of its own.
fn join(t_ms: i64, shard: &str) -> String {
    format!(
        "{} [Notice] <Join PU> address[192.0.2.7] port[64123] shard[pub_use1b_{shard}_010] {TAIL}\n",
        stamp(t_ms)
    )
}

fn plain(t_ms: i64, text: &str) -> String {
    format!("{} {text}\n", stamp(t_ms))
}

/// Ends the log's start, for lines that are cleaned; too old to be sent itself.
fn login() -> String {
    plain(T0 - 48 * HOUR, "[Notice] <Legacy login response> made up")
}

const HEADER: &str = "Log started on Fri Jan  2 03:04:05 2026\nHost: made-up-pc\n";

/// A plugin, a channel folder and the reader on it.
struct Bench {
    dir: tempfile::TempDir,
    services: Services,
    log: GameLog,
    tail: Tail,
}

impl Bench {
    fn new() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("LIVE");
        std::fs::create_dir_all(&live).unwrap();
        let services = Services::new(Some(dir.path().join("data")), BackendLink::default());
        let mut log = GameLog::new(false);
        log.set_tap(Some(services.logs().tap()));
        Bench {
            tail: Tail::for_channel(&live),
            dir,
            services,
            log,
        }
    }

    fn rig(&self, grant: &str) -> Rig {
        Rig::new(&self.services, &slot(ID, DEFAULT_SENT_PER_DAY), &[grant])
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("LIVE/Game.log")
    }

    fn write(&self, text: &str) {
        std::fs::write(self.file(), text).unwrap();
    }

    fn append(&self, text: &str) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(self.file())
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn poll(&mut self) {
        loop {
            let r = self.tail.read();
            apply(&r, &mut self.log, T0);
            if !r.more {
                return;
            }
        }
    }

    fn feed(&mut self, text: &str) {
        self.log.feed_bytes(text.as_bytes());
        self.log.end_poll(T0);
    }
}

/// The lines and the events the plugin got within some seconds.
fn got(rig: &mut Rig) -> (Vec<String>, Vec<String>) {
    rig.pass(Duration::from_secs(4));
    let (mut lines, mut kinds) = (Vec::new(), Vec::new());
    for e in rig.seen() {
        match e {
            Ev::LogLines { body, lines: n, .. } => {
                assert_eq!(body.0.split('\n').count(), n as usize);
                lines.extend(body.0.split('\n').map(str::to_string));
            }
            Ev::LogEvents { items, .. } => kinds.extend(items.into_iter().map(|i| i.kind)),
            other => panic!("{other:?}"),
        }
    }
    (lines, kinds)
}

const NOTHING: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

#[test]
fn events_level_has_no_text() {
    let mut b = Bench::new();
    let mut rig = b.rig("log:events");
    let toast = |text: &str| {
        format!(
            "{} [Notice] <SHUDEvent_OnNotification> Added notification \"{text}\" [3] to queue. {TAIL}\n",
            stamp(T0)
        )
    };
    b.feed(&format!(
        "{HEADER}{}{}{}{}{}",
        join(T0, "zq7shard"),
        plain(
            T0,
            "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : \
             handle[Zq7Handle] hub[1] in 3.25s [Login]"
        ),
        plain(
            T0,
            "[Notice] <Vehicle Destroyed> Vehicle 'TEST_Ship_770000000077' [770000000077] class \
             'TEST_Ship' (owner player [778877]) destroyed: reason [Combat] level [0] -> [2] \
             killer 'Zq7Killer' [778877]"
        ),
        toast("Moderate Injury Detected - Zq7 Part - Tier 2 Treatment Required "),
        toast("Severe Injury Detected - Torso - Tier 1 Treatment Required "),
    ));
    rig.pass(Duration::from_secs(4));
    let seen = rig.seen();
    let mut kinds = Vec::new();
    for e in &seen {
        let Ev::LogEvents { items, .. } = e else {
            panic!("only events at this level: {e:?}");
        };
        for i in items {
            kinds.push(i.kind.clone());
            let text = serde_json::to_string(i).unwrap().to_lowercase();
            for secret in ["zq7", "77", "192.0", "64123", "detail", "part_text"] {
                assert!(!text.contains(secret), "{secret}: {text}");
            }
        }
    }
    for want in ["log_started", "session_join", "vehicle_destroyed", "injury"] {
        assert!(kinds.iter().any(|k| k == want), "{want}: {kinds:?}");
    }
}

#[test]
fn raw_needs_its_own_grant() {
    let mut b = Bench::new();
    let line = join(T0, "1");
    let whole = line.trim_end();
    let mut events = b.rig("log:events");
    let mut redacted = b.rig("log:redacted");
    let mut raw = b.rig("log:raw");
    b.feed(&line);
    assert_eq!(got(&mut events), (vec![], vec!["session_join".into()]));
    let clean = whole
        .replace("192.0.2.7", "[removed:address]")
        .replace("64123", "[removed:address]");
    assert_eq!(
        got(&mut redacted),
        (vec![clean], vec!["session_join".into()])
    );
    assert_eq!(
        got(&mut raw),
        (vec![whole.to_string()], vec!["session_join".into()])
    );
    // The type of what waits says which level it is of.
    assert!(matches!(
        raw_lines(&line)[0].clean(this_pc()),
        Some(l) if l.as_str().contains("[removed:address]")
    ));
}

#[test]
fn raw_batch_never_crosses_a_level_change() {
    for (from, to) in [
        ("log:raw", "log:redacted"),
        ("log:raw", "log:events"),
        ("log:redacted", "log:raw"),
    ] {
        let mut b = Bench::new();
        b.feed(&login());
        let mut rig = b.rig(from);
        // More than goes out before the change.
        for i in 0..6 {
            b.feed(&plain(T0, &format!("before {i} at 192.0.2.7")));
        }
        rig.settle();
        assert_eq!(rig.seen().len(), 1);
        rig.control.regrant(Granted::parse(&[to]).unwrap()).unwrap();
        rig.settle();
        b.feed(&plain(T0 + 1, "after at 192.0.2.7"));
        let (lines, _) = got(&mut rig);
        match to {
            "log:raw" => assert_eq!(lines, [plain(T0 + 1, "after at 192.0.2.7").trim_end()]),
            "log:redacted" => {
                assert_eq!(
                    lines,
                    [plain(T0 + 1, "after at [removed:address]").trim_end()]
                );
            }
            _ => assert!(lines.is_empty()),
        }
    }
}

const HOUR: i64 = 3_600_000;

fn old_log(age_ms: i64) -> String {
    format!(
        "{HEADER}{}{}continued\n",
        join(T0 - age_ms, "1"),
        plain(T0 - age_ms + 10, "old")
    )
}

#[test]
fn old_lines_never_reach_a_plugin() {
    for level in ["log:raw", "log:redacted", "log:events"] {
        let raw = level == "log:raw";
        let has_lines = level != "log:events";
        let live = |t: i64| (join(t, "2"), vec!["session_join".to_string()]);
        let sent = |text: &str| {
            let clean = |l: String| {
                let l = l.replace("192.0.2.7", "[removed:address]");
                l.replace("64123", "[removed:address]")
            };
            match (has_lines, raw) {
                (false, _) => vec![],
                (_, true) => lines_of(text),
                (_, false) => lines_of(text).into_iter().map(clean).collect(),
            }
        };

        // The file exists at the start, and goes on.
        let mut b = Bench::new();
        b.write(&old_log(HOUR));
        let mut rig = b.rig(level);
        b.poll();
        assert_eq!(got(&mut rig), NOTHING, "{level}: an old file");
        let (text, kinds) = live(T0 + 5_000);
        b.append(&text);
        b.poll();
        assert_eq!(got(&mut rig), (sent(&text), kinds), "{level}: goes on");

        // It is gone for a moment, then the same file is back.
        let away = b.dir.path().join("away");
        std::fs::rename(b.file(), &away).unwrap();
        b.poll();
        std::fs::rename(&away, b.file()).unwrap();
        // Far enough after its newest line.
        let (text, kinds) = live(T0 + 60_000);
        b.append(&text);
        let mut late = b.rig(level);
        late.pass(Duration::from_secs(60));
        b.poll();
        // Up to 5 s before the mark can come twice: the join above is that near to it.
        let (lines, again) = got(&mut rig);
        assert!(lines.ends_with(&sent(&text)) && again.ends_with(&kinds));
        assert!(again.len() <= 2 && lines.len() <= 2, "{level}: {lines:?}");
        assert!(
            !lines
                .iter()
                .any(|l| l.contains("old") || l.contains("Host"))
        );

        // Another channel's log of last week, through a reader of its own.
        let other = b.dir.path().join("PTU");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("Game.log"), old_log(24 * HOUR)).unwrap();
        b.log = GameLog::new(false);
        b.log.set_tap(Some(b.services.logs().tap()));
        b.tail = Tail::for_channel(&other);
        b.poll();
        assert_eq!(got(&mut rig), NOTHING, "{level}: another channel");

        // The game starts again; one poll falls between the old file and the new.
        let mut b = Bench::new();
        b.write(&old_log(HOUR));
        let mut rig = b.rig(level);
        b.poll();
        std::fs::remove_file(b.file()).unwrap();
        b.poll();
        b.write(HEADER);
        b.poll();
        assert_eq!(got(&mut rig), NOTHING, "{level}: nothing decided yet");
        let (text, _) = live(T0 + 5_000);
        b.append(&text);
        b.poll();
        let (lines, kinds) = got(&mut rig);
        assert_eq!(kinds, ["log_started", "session_join"], "{level}");
        // From its header at raw; without it when cleaned.
        let whole = if raw { format!("{HEADER}{text}") } else { text };
        assert_eq!(lines, sent(&whole), "{level}: a new start");

        // The PC's clock is set back: nothing until it has caught up.
        for (t, comes) in [(T0 - HOUR, false), (T0, true), (T0 + 6_000, true)] {
            let (text, kinds) = live(t);
            b.append(&text);
            b.poll();
            let want = if comes { (sent(&text), kinds) } else { NOTHING };
            assert_eq!(got(&mut rig), want, "{level}: {t}");
        }
    }
}

/// The game stamps what it writes about the PC, too.
#[test]
fn a_stamped_start_is_held_back_at_redacted() {
    let pc = [
        "BackupNameAttachment=\" Build(1)\"",
        "Log started on Fri Jan  2 03:04:05 2026",
        "Host CPU: Zq7 Made Up 8-Core",
        "Zq7 OS 64 bit (build 1.0.12345)",
        "12345MB physical memory installed",
        "[Notice] <Made Up Tag> GPU: Zq7 Card, 12345 MB",
        "- Connected joystick0: Zq7 Stick",
    ];
    let stamped: Vec<String> = pc.iter().map(|l| plain(T0, l)).collect();
    let mut b = Bench::new();
    let mut raw = b.rig("log:raw");
    let mut early = b.rig("log:redacted");
    b.write(&stamped[..4].concat());
    b.poll();
    // One that starts while the game does.
    let mut late = b.rig("log:redacted");
    b.append(&stamped[4..].concat());
    b.poll();
    let kind = || vec!["log_started".to_string()];
    assert_eq!(got(&mut raw), (lines_of(&stamped.concat()), kind()));
    assert_eq!(got(&mut early), (vec![], kind()));
    assert_eq!(got(&mut late), NOTHING);
    // From the login on, and the count of what was held back with it.
    let text = plain(T0, "[Notice] <Legacy login response> made up") + &plain(T0, "in the game");
    b.append(&text);
    b.poll();
    for (rig, held) in [(&mut early, 7), (&mut late, 3)] {
        rig.pass(Duration::from_secs(4));
        assert!(matches!(
            &rig.seen()[..],
            [Ev::LogLines { held_back, body, .. }]
                if *held_back == held && lines_of(&body.0) == lines_of(&text)
        ));
    }
    // The game starts again while the plugins run.
    b.append(&(stamped.concat() + &plain(T0, "[Notice] <Join PU> shard[x]")));
    b.poll();
    let (lines, _) = got(&mut early);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("BackupName") && lines[1].contains("<Join PU>"));
}

#[test]
fn a_line_without_a_time_follows_the_one_before_it() {
    let mut b = Bench::new();
    let mut rig = b.rig("log:raw");
    b.feed(&format!("{}more of it\n", plain(T0 - HOUR, "old")));
    assert_eq!(got(&mut rig), NOTHING);
    let text = format!("{}more of it\n", plain(T0, "new"));
    b.feed(&text);
    assert_eq!(got(&mut rig).0, lines_of(&text));
}

/// The plugin may start long after the login that named the account id.
#[test]
fn the_account_id_goes_although_the_login_was_earlier() {
    let mut b = Bench::new();
    b.feed(&plain(
        T0 - HOUR,
        "[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 \
         - geid 1001 - accountId 7654321 - name TestPilot - state STATE_CURRENT [Login]",
    ));
    let mut rig = b.rig("log:redacted");
    b.feed(&plain(T0, "TestPilot and 7654321 and geid 1001"));
    let want = plain(T0, "TestPilot and [removed:account] and geid 1001");
    assert_eq!(got(&mut rig).0, lines_of(&want));
}

/// A feed with a clock of its own; what it sends.
fn feed(level: LogGrant) -> (Feed, Arc<Mutex<Vec<Ev>>>) {
    let out: Arc<Mutex<Vec<Ev>>> = Arc::default();
    let to = out.clone();
    let sink = Box::new(move |e| {
        lock(&to).push(e);
        Pushed::Queued
    });
    (Feed::new(1, level, T0, sink), out)
}

/// The raw lines of `text`, as the reader hands them out.
fn raw_lines(text: &str) -> Vec<RawLine> {
    #[derive(Debug)]
    struct Keep(Arc<Mutex<Vec<RawLine>>>);
    impl LineTap for Keep {
        fn line(&mut self, l: &RawLine, _: Option<i64>, _: &[LogEvent]) {
            lock(&self.0).push(l.clone());
        }
        fn end(&mut self, _: &[LogEvent]) {}
        fn reset(&mut self) {}
    }
    let out: Arc<Mutex<Vec<RawLine>>> = Arc::default();
    let mut log = GameLog::new(false);
    log.set_tap(Some(Box::new(Keep(out.clone()))));
    log.feed_bytes(text.as_bytes());
    lock(&out).clone()
}

#[test]
fn log_batches_are_bounded() {
    for (level, len) in [
        (LogGrant::Raw, 10),
        (LogGrant::Raw, 3_000),
        (LogGrant::Raw, 9_000),
        (LogGrant::Redacted, 10),
        (LogGrant::Redacted, 3_000),
    ] {
        let (mut f, out) = feed(level);
        let body: String = "ab ".repeat(len / 3 + 1)[..len].to_string();
        let line = raw_lines(&(login() + &plain(T0, &body))).remove(1);
        let total = 5_000;
        for _ in 0..total {
            let mut clean = || line.clean(this_pc());
            f.line(&line, Some(T0), &[], &mut clean);
            assert!(f.waiting.len() <= WAITING);
            assert!(f.bytes() <= WAITING * MAX_LOG_BODY);
        }
        f.end(&[]);
        let t = Instant::now();
        let mut at = 0;
        for ms in 0..5_000 {
            let before = lock(&out).len();
            f.send(t + Duration::from_millis(ms));
            if lock(&out).len() > before {
                assert!(ms == 0 || ms - at >= 250, "{ms} after {at}");
                at = ms;
            }
        }
        let events = std::mem::take(&mut *lock(&out));
        assert!(events.len() <= WAITING);
        let (mut sent, mut lost) = (0, 0);
        for (n, e) in events.into_iter().enumerate() {
            let Ev::LogLines {
                seq,
                lines,
                dropped,
                cut,
                body,
                ..
            } = &e
            else {
                panic!("{e:?}");
            };
            assert_eq!(*seq, n as u64 + 1);
            assert!(*lines as usize <= MAX_LOG_LINES && body.0.len() <= MAX_LOG_BODY);
            assert_eq!(*cut, if len > RAW_MAX { *lines } else { 0 });
            assert!(body.0.split('\n').all(|l| l.len() <= RAW_MAX));
            sent += u64::from(*lines);
            lost += *dropped;
        }
        assert_eq!(sent + lost, total, "{level:?} {len}: each line is counted");
        assert!(lost > 0);
        assert_eq!((f.counts.lines, f.counts.dropped), (sent, lost));
    }
}

#[test]
fn all_plugins_together_are_bounded() {
    let mut hub = Hub::default();
    let line = raw_lines(&plain(T0, &"x ".repeat(1_500))).remove(0);
    for (id, n) in [(1, 300), (2, 900)] {
        let (mut f, _) = feed(LogGrant::Raw);
        f.id = id;
        for _ in 0..n {
            f.line(&line, Some(T0), &[], &mut || None);
        }
        f.end(&[]);
        hub.feeds.push(f);
    }
    let before: Vec<usize> = hub.feeds.iter().map(Feed::bytes).collect();
    hub.bound(before[0] * 2);
    let after: Vec<usize> = hub.feeds.iter().map(Feed::bytes).collect();
    assert_eq!(after[0], before[0], "the one with the most gives");
    assert!(after[1] < before[1] && after.iter().sum::<usize>() <= before[0] * 2);
    hub.bound(0);
    assert!(hub.feeds.iter().all(|f| f.waiting.is_empty()));
    assert_eq!(WAITING_ALL, 16 << 20);
}

#[test]
fn the_header_is_held_up_to_a_bound() {
    let (mut f, out) = feed(LogGrant::Raw);
    let text = "a header line\n".repeat(HEADER_LINES + 100);
    for l in raw_lines(&text) {
        f.line(&l, None, &[], &mut || None);
    }
    assert_eq!(f.header.len(), HEADER_LINES);
    let first = raw_lines(&plain(T0, "x")).remove(0);
    f.line(&first, Some(T0), &[], &mut || None);
    f.end(&[]);
    f.send(Instant::now());
    let sent = lock(&out);
    assert!(matches!(
        &sent[0],
        Ev::LogLines {
            dropped: 100,
            lines: 256,
            ..
        }
    ));
    let (mut f, _) = feed(LogGrant::Raw);
    for l in raw_lines(&format!("{}\n", "h".repeat(1000)).repeat(100)) {
        f.line(&l, None, &[], &mut || None);
    }
    assert!(f.header_bytes <= HEADER_BYTES && f.header_over > 0);
}

/// A marker planted in every line is in nothing the host prints, keeps or reports itself.
#[test]
fn no_line_text_in_host_output() {
    const MARK: &str = "Zq7Marker";
    let mut b = Bench::new();
    b.feed(&login());
    let mut rigs = ["log:raw", "log:redacted", "log:events"].map(|l| b.rig(l));
    let long = format!("{MARK} {}", "x ".repeat(4_000));
    let text = format!(
        "{MARK} header\n{}{}{MARK} goes on\n{}",
        plain(T0 - HOUR, MARK),
        plain(T0, MARK),
        plain(T0, &long)
    );
    b.feed(&text);
    let mut out = format!("{:?} {:?}", b.log, b.services.logs());
    for l in raw_lines(&text) {
        out += &format!("{l:?} {:?}", l.clean(this_pc()));
    }
    for rig in &mut rigs {
        rig.pass(Duration::from_secs(4));
        let seen = rig.seen();
        out += &format!("{seen:?} {:?} {:?}", rig.control, rig.control.counts());
        rig.stop();
        out += &lock(&rig.audit).join("\n");
    }
    assert!(!out.contains(MARK), "{out}");
    // Numbers are there.
    let audit = lock(&rigs[1].audit).join("\n");
    assert!(
        audit.contains("(\"lines\", 1)") && audit.contains("(\"held_back\", 2)"),
        "{audit}"
    );
    assert!(audit.contains("(\"old\", 2)"), "{audit}");
}

/// With no window open: the stream, which is what reads the log, runs while a plugin listens and
/// the player has Game.log reading on, and not otherwise.
#[test]
fn a_plugin_that_listens_keeps_the_log_read() {
    use crate::contract::mock::MockBackend;
    use crate::contract::telemetry::{TelemetryConfigureRequest, TelemetrySettings};
    let b: Arc<dyn crate::contract::Backend> = Arc::new(MockBackend::default());
    let configure = |enabled: bool, gamelog: bool| {
        let st = b.telemetry_status().unwrap();
        let c = st.channels.iter().find(|c| c.offered).unwrap();
        b.telemetry_configure(TelemetryConfigureRequest {
            target: Some(ChannelRef {
                install: c.install.clone(),
                channel: c.channel.clone(),
            }),
            settings: TelemetrySettings {
                enabled,
                gamelog,
                ..st.settings
            },
            replace_other: false,
        })
        .unwrap();
    };
    let streams = |want: bool| {
        let t = Instant::now();
        while b.telemetry_host().target().is_some() != want {
            assert!(t.elapsed() < Duration::from_secs(10), "streams: {want}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let link = BackendLink::default();
    let _ = link.set(Arc::downgrade(&b));
    let dir = tempfile::tempdir().unwrap();
    let services = Services::new(Some(dir.path().join("data")), link);
    configure(true, true);
    streams(false);
    let rig = |id| Rig::new(&services, &slot(id, DEFAULT_SENT_PER_DAY), &["log:events"]);
    let first = rig(ID);
    streams(true);
    // Its switches count at once.
    configure(true, false);
    streams(false);
    configure(true, true);
    streams(true);
    configure(false, true);
    streams(false);
    configure(true, true);
    streams(true);
    drop(first);
    streams(false);
}

/// With Game.log reading off nothing comes, and the row says so.
#[test]
fn log_needs_game_log_reading() {
    let mut b = Bench::new();
    b.log.set_tap(None);
    let mut rig = b.rig("log:raw");
    assert!(!b.services.logs().is_reading());
    b.feed(&plain(T0, "nobody hears it"));
    assert_eq!(got(&mut rig), NOTHING);
    assert_eq!(rig.changed.load(std::sync::atomic::Ordering::SeqCst), 0);
    // Turned on: the row changes within some seconds.
    b.log.set_tap(Some(b.services.logs().tap()));
    assert!(b.services.logs().is_reading());
    rig.pass(LOOK_EVERY);
    assert_eq!(rig.changed.load(std::sync::atomic::Ordering::SeqCst), 1);
    b.feed(&plain(T0, "heard"));
    assert_eq!(got(&mut rig).0.len(), 1);
    b.log.set_tap(None);
    assert!(!b.services.logs().is_reading());
    rig.pass(LOOK_EVERY);
    assert_eq!(rig.changed.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// A reader that still ends beside its successor is not heard, and does not turn it off.
#[test]
fn only_the_newest_reader_is_heard() {
    let mut b = Bench::new();
    let mut rig = b.rig("log:raw");
    let mut newer = GameLog::new(false);
    newer.set_tap(Some(b.services.logs().tap()));
    b.feed(&plain(T0, "the old reader"));
    assert_eq!(got(&mut rig), NOTHING);
    b.log.set_tap(None);
    assert!(b.services.logs().is_reading());
    newer.feed_bytes(plain(T0, "the new one").as_bytes());
    newer.end_poll(T0);
    assert_eq!(got(&mut rig).0.len(), 1);
}

#[test]
fn stamps_are_the_games() {
    for t in [T0, T0 - HOUR, T0 - 48 * HOUR, T0 + 5_001] {
        let s = stamp(t);
        assert_eq!(
            starorg_telemetry::gamelog::parse_ts(&s[1..s.len() - 1]),
            Some(t),
            "{s}"
        );
    }
}

// --- The game --------------------------------------------------------------------------------

/// Whether the game runs, as a test says it: 0 not known, 1 no, 2 yes.
fn with_game() -> (Bench, Arc<std::sync::atomic::AtomicU8>) {
    use std::sync::atomic::{AtomicU8, Ordering};
    let says = Arc::new(AtomicU8::new(0));
    let mut b = Bench::new();
    let look = {
        let says = says.clone();
        move || match says.load(Ordering::SeqCst) {
            0 => None,
            n => Some(n == 2),
        }
    };
    b.services.logs = LogHub::with_look(BackendLink::default(), Box::new(look));
    (b, says)
}

/// The `game` events within half a minute. The looks go on a thread, which has to come through
/// between two of them.
fn games(b: &Bench, rig: &mut Rig) -> Vec<bool> {
    let mut out = Vec::new();
    for _ in 0..30 {
        rig.pass(Duration::from_secs(1));
        while lock(&b.services.logs.game).looking {
            std::thread::sleep(Duration::from_millis(1));
        }
        out.extend(rig.seen().into_iter().map(|e| match e {
            Ev::Game { running } => running,
            other => panic!("{other:?}"),
        }));
    }
    out
}

#[test]
fn start_says_whether_the_game_runs() {
    use std::sync::atomic::Ordering::SeqCst;
    for (n, want) in [(0, None), (1, Some(false)), (2, Some(true))] {
        let (b, says) = with_game();
        says.store(n, SeqCst);
        assert_eq!(b.rig("log:events").game(), want);
        // Not a word to a plugin without `log`.
        let mut other = b.rig("storage:1024");
        assert_eq!(other.game(), None);
        says.store(2, SeqCst);
        assert_eq!(games(&b, &mut other), Vec::<bool>::new());
    }
    // Without a backend or a channel nothing is known, and nothing is claimed.
    assert_eq!(Bench::new().rig("log:raw").game(), None);
}

#[test]
fn game_stop_is_told_once() {
    use std::sync::atomic::Ordering::SeqCst;
    let (b, says) = with_game();
    says.store(2, SeqCst);
    let mut rig = b.rig("log:events");
    assert_eq!(rig.game(), Some(true));
    assert_eq!(games(&b, &mut rig), Vec::<bool>::new(), "nothing new");
    says.store(1, SeqCst);
    assert_eq!(games(&b, &mut rig), [false]);
    assert_eq!(games(&b, &mut rig), Vec::<bool>::new());
    // Not known is not a stop, nor a start.
    says.store(0, SeqCst);
    assert_eq!(games(&b, &mut rig), Vec::<bool>::new());
    says.store(1, SeqCst);
    assert_eq!(games(&b, &mut rig), Vec::<bool>::new());
    says.store(2, SeqCst);
    assert_eq!(games(&b, &mut rig), [true]);
    rig.stop();
}
