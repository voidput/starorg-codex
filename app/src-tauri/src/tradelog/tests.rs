//! Made-up logs in temp folders. The channels are never `LIVE`'s real ones.

use super::*;
use starorg_telemetry::gamelog::trades::Side;

const COMMODITY: &str = "aaaaaaaa-0000-4000-8000-00000000000a";

fn fast() -> Timing {
    Timing {
        poll: Duration::from_millis(10),
        catch_up: Duration::from_millis(5),
        look: Duration::from_millis(20),
    }
}

/// One request at `time` (`03:04:05.000`) on 2 January 2026.
fn line(time: &str, side: &str, total: u32) -> String {
    let what = match side {
        "Buy" => format!("price[{total}.000000]"),
        _ => format!("amount[{total}.000000]"),
    };
    let (quantity, mode) = match side {
        "Buy" => ("800.000000 cSCU", ""),
        _ => ("8", " transactionMode[ResourceContainer]"),
    };
    format!(
        "<2026-01-02T{time}Z> [Notice] <CEntityComponentCommodityUIProvider::\
         SendCommodity{side}Request> Sending SShopCommodity{side}Request - playerId[770001] \
         shopId[770002] shopName[SCShop_Test_Admin] kioskId[770003] {what} \
         resourceGUID[{COMMODITY}] autoLoading[1] quantity[{quantity}]{mode} [Team_Test]\r\n"
    )
}

struct Game {
    dir: tempfile::TempDir,
    active: Arc<Mutex<Option<TradeSource>>>,
    host: Arc<TradeLogHost>,
}

impl Game {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let g = Self {
            host: Arc::new(TradeLogHost::new(Some(dir.path().join("trades")))),
            active: Arc::default(),
            dir,
        };
        g.follow("PTU");
        g
    }

    fn folder(&self, channel: &str) -> PathBuf {
        let d = self.dir.path().join(channel);
        std::fs::create_dir_all(d.join("logbackups")).unwrap();
        d
    }

    fn follow(&self, channel: &str) {
        *lock(&self.active) = Some(TradeSource {
            channel: channel.into(),
            dir: self.folder(channel),
        });
    }

    fn log(&self, channel: &str, text: &str) {
        std::fs::write(self.folder(channel).join("Game.log"), text).unwrap();
    }

    fn start(&self) -> Running {
        let active = self.active.clone();
        start(
            self.host.clone(),
            move || lock(&active).clone(),
            || panic!("the reader ended by itself"),
            fast(),
        )
        .unwrap()
    }

    fn rows(&self) -> Vec<(String, Side, u64)> {
        let mut s = self.host.store();
        s.rows()
            .iter()
            .map(|r| (r.channel.clone(), r.side, r.total))
            .collect()
    }

    fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !ok() {
            assert!(Instant::now() < end, "{what}: {:?}", self.host.status());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn it_follows_the_log_and_ends_with_the_plugin() {
    let g = Game::new();
    let run = g.start();
    g.until("no log yet", || {
        g.host.status().reader == TradeLogReader::NoLog
    });
    let first = line("03:04:05.000", "Buy", 6_000);
    g.log("PTU", &first);
    g.until("the buy", || g.rows().len() == 1);
    g.log(
        "PTU",
        &(first.clone() + &line("03:14:05.000", "Sell", 7_000)),
    );
    g.until("the sell", || g.rows().len() == 2);
    g.until("following", || {
        g.host.status().reader == TradeLogReader::Following
    });
    assert_eq!(g.host.status().channel.as_deref(), Some("PTU"));
    let began = Instant::now();
    drop(run);
    assert!(began.elapsed() < STOP_WAIT, "the thread was joined");
    assert_eq!(g.host.status(), Status::default());
    assert_eq!(Arc::strong_count(&g.host), 1, "no thread holds it");
    g.log("PTU", &line("04:00:00.000", "Buy", 9_000));
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(g.rows().len(), 2, "nothing is read while it is off");
    // On again: the new log, and nothing twice.
    let _run = g.start();
    g.until("the new log", || g.rows().len() == 3);
}

#[test]
fn another_channel_is_followed_from_its_start() {
    let g = Game::new();
    g.log("PTU", &line("03:04:05.000", "Buy", 6_000));
    g.log("EPTU", &line("03:04:05.000", "Buy", 6_000));
    let _run = g.start();
    g.until("PTU", || g.rows().len() == 1);
    g.follow("EPTU");
    g.until("EPTU", || g.rows().len() == 2);
    // The rows come a moment before the status that names their channel.
    g.until("its name", || {
        g.host.status().channel.as_deref() == Some("EPTU")
    });
    // The same channel in another folder.
    let moved = g.dir.path().join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::write(moved.join("Game.log"), line("05:00:00.000", "Sell", 50)).unwrap();
    *lock(&g.active) = Some(TradeSource {
        channel: "EPTU".into(),
        dir: moved,
    });
    g.until("the other folder", || g.rows().len() == 3);
    *lock(&g.active) = None;
    g.until("no channel", || {
        g.host.status().reader == TradeLogReader::NoChannel
    });
    assert_eq!(g.host.read_old(), Err(NoOldLogs::NoChannel));
}

#[test]
fn older_logs_are_read_only_when_asked_and_once() {
    let g = Game::new();
    let old = g.folder("PTU").join("logbackups");
    std::fs::write(old.join("a.log"), line("01:00:00.000", "Buy", 100)).unwrap();
    std::fs::write(old.join("b.log"), line("02:00:00.000", "Sell", 200)).unwrap();
    g.log("PTU", &line("03:04:05.000", "Buy", 6_000));
    assert_eq!(g.host.read_old(), Err(NoOldLogs::NotRunning));
    let run = g.start();
    g.until("the log", || g.rows().len() == 1);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(g.rows().len(), 1, "never by itself");
    let done = || g.host.status().old_logs.state == TradeLogOldState::Done;
    g.host.read_old().unwrap();
    g.until("the older logs", done);
    let s = g.host.status().old_logs;
    assert_eq!((s.files, s.files_read, s.files_failed), (2, 2, 0));
    assert_eq!(s.channel.as_deref(), Some("PTU"));
    assert_eq!(g.rows().len(), 3);
    g.host.read_old().unwrap();
    g.until("again", done);
    assert_eq!(g.host.status().old_logs.files, 0, "marked as read");
    drop(run);
    assert_eq!(g.host.status().old_logs, TradeLogOldLogs::default());
}

#[test]
fn a_stop_ends_the_pass_over_the_older_logs() {
    let g = Game::new();
    let old = g.folder("PTU").join("logbackups");
    for i in 0..60 {
        std::fs::write(old.join(format!("{i}.log")), "x\n").unwrap();
    }
    let run = start(
        g.host.clone(),
        {
            let active = g.active.clone();
            move || lock(&active).clone()
        },
        || (),
        Timing {
            catch_up: Duration::from_millis(100),
            ..fast()
        },
    )
    .unwrap();
    g.until("a channel", || g.host.status().channel.is_some());
    g.host.read_old().unwrap();
    g.until("one file", || g.host.status().old_logs.files_read > 0);
    drop(run);
    assert_eq!(g.host.status().old_logs.state, TradeLogOldState::Idle);
    // The rest is still there for the next press.
    let _run = g.start();
    g.until("a channel", || g.host.status().channel.is_some());
    g.host.read_old().unwrap();
    g.until("done", || {
        g.host.status().old_logs.state == TradeLogOldState::Done
    });
    let n = g.host.status().old_logs.files;
    assert!(n > 0 && n < 60, "{n}");
}

/// The page can ask while the reader looks for the channel: no lock is held there.
#[test]
fn the_state_can_be_read_while_the_channel_is_looked_for() {
    let g = Game::new();
    let (go, gate) = channel::<()>();
    let run = start(
        g.host.clone(),
        move || {
            let _ = gate.recv();
            None
        },
        || (),
        fast(),
    )
    .unwrap();
    assert_eq!(g.host.status().reader, TradeLogReader::Starting);
    assert!(g.rows().is_empty());
    drop(go);
    g.until("looked", || {
        g.host.status().reader == TradeLogReader::NoChannel
    });
    drop(run);
}

#[test]
fn a_reader_that_fails_says_so_once() {
    let g = Game::new();
    let (told, tells) = channel();
    let run = start(
        g.host.clone(),
        || panic!("made up"),
        move || told.send(()).unwrap(),
        fast(),
    )
    .unwrap();
    tells.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(g.host.status().reader, TradeLogReader::Stopped);
    drop(run);
}
