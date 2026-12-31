//! The Trade log plugin's reader (docs/plans/specs/trade-log.md): one thread that follows the
//! active channel's `Game.log` into a trade-only fold and keeps the trades in a small file.
//!
//! - **Its own reader.** It works with Live telemetry off and shares nothing with it. It reads the
//!   bytes added since the last poll, at most [`gamelog::tail::READ_MAX_PER_POLL`], and closes the
//!   file again. No lock is held while a log is read.
//! - **The channel** is asked for every [`Timing::look`]; another channel or folder is followed
//!   from its log's start. A trade read twice is kept once.
//! - **Older logs** are read only when the player asks ([`TradeLogHost::read_old`]), on the same
//!   thread, one chunk per poll. Stopping the plugin ends the pass.
//! - **Amounts** stay in the store and in what the page asks for: none in a status, a `Debug` text
//!   or a line of Activity.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use starorg_telemetry::gamelog::stints::backups_dir;
use starorg_telemetry::gamelog::tail::Tail;
use starorg_telemetry::gamelog::trades::backfill::{Step, TradeBackfill};
use starorg_telemetry::gamelog::trades::fold::TradeFold;
use starorg_telemetry::gamelog::trades::store::{Row, TradeStore};

use crate::contract::trade_log::{TradeLogOldLogs, TradeLogOldState, TradeLogReader};

/// The channel to follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeSource {
    /// Its name, the log's folder (`LIVE`).
    pub channel: String,
    pub dir: PathBuf,
}

/// How often the thread does what.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Between two looks at the log.
    pub poll: Duration,
    /// Between two reads while a long log or the older logs are read.
    pub catch_up: Duration,
    /// Between two questions which channel is the active one.
    pub look: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            poll: Duration::from_secs(1),
            catch_up: Duration::from_millis(200),
            look: Duration::from_secs(10),
        }
    }
}

/// How long a stop waits for the thread. It ends within one read; more would mean that it waits
/// for the stop itself (it dropped the app's last handle), and then it ends right after.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// What the reader is doing. No amount, count of trades or path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub reader: TradeLogReader,
    /// The channel followed.
    pub channel: Option<String>,
    pub old_logs: TradeLogOldLogs,
}

/// The trades and the reader's state, for the page's commands.
pub struct TradeLogHost {
    store: Mutex<TradeStore>,
    status: Mutex<Status>,
    /// Wakes the running thread; `None` while none runs.
    wake: Mutex<Option<Sender<()>>>,
}

/// A panic elsewhere never blocks the trades.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why [`TradeLogHost::read_old`] does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoOldLogs {
    NotRunning,
    NoChannel,
}

impl TradeLogHost {
    /// `dir`: `starorg_core::storage::trade_log_dir`; `None` keeps the trades in memory.
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            store: Mutex::new(TradeStore::new(dir)),
            status: Mutex::default(),
            wake: Mutex::default(),
        }
    }

    pub fn store(&self) -> MutexGuard<'_, TradeStore> {
        lock(&self.store)
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    /// The mock's.
    #[cfg(any(test, feature = "mock-backend"))]
    pub fn set_status(&self, s: Status) {
        *lock(&self.status) = s;
    }

    /// Asks the thread to read the older logs of the channel it follows. A pass on its way goes on.
    pub fn read_old(&self) -> Result<(), NoOldLogs> {
        let wake = lock(&self.wake);
        let Some(tx) = wake.as_ref() else {
            return Err(NoOldLogs::NotRunning);
        };
        let mut s = lock(&self.status);
        if s.channel.is_none() {
            return Err(NoOldLogs::NoChannel);
        }
        if s.old_logs.state != TradeLogOldState::Reading {
            s.old_logs = TradeLogOldLogs {
                state: TradeLogOldState::Reading,
                channel: s.channel.clone(),
                ..TradeLogOldLogs::default()
            };
            let _ = tx.send(());
        }
        Ok(())
    }

    fn add(&self, rows: Vec<Row>) {
        if !rows.is_empty() {
            self.store().add(rows);
        }
    }
}

/// The running thread; dropping it ends the thread and waits for it.
pub struct Running {
    stop: Arc<AtomicBool>,
    host: Arc<TradeLogHost>,
    thread: Option<JoinHandle<()>>,
}

/// Starts the reader. `source` says which channel is active; it runs on the thread, and so does
/// `ended`, when the thread stopped on an error of its own.
pub fn start(
    host: Arc<TradeLogHost>,
    source: impl Fn() -> Option<TradeSource> + Send + 'static,
    ended: impl FnOnce() + Send + 'static,
    timing: Timing,
) -> Result<Running, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    *lock(&host.wake) = Some(tx);
    *lock(&host.status) = Status {
        reader: TradeLogReader::Starting,
        ..Status::default()
    };
    let mut run = Running {
        stop: stop.clone(),
        host: host.clone(),
        thread: None,
    };
    let reader = Reader {
        host,
        stop,
        rx,
        timing,
        follows: None,
        old: None,
    };
    let after = run.host.clone();
    let thread = std::thread::Builder::new()
        .name("starorg-trade-log".into())
        .spawn(move || {
            let whole = std::panic::AssertUnwindSafe(|| reader.run(&source));
            if std::panic::catch_unwind(whole).is_err() {
                *lock(&after.status) = Status::default();
                ended();
            }
        });
    // On an error `run` drops here and puts the state back.
    run.thread = Some(thread.map_err(|_| "the app could not start a thread; try again")?);
    Ok(run)
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The thread waits on this: gone, it wakes at once.
        *lock(&self.host.wake) = None;
        if let Some(t) = self.thread.take() {
            let end = Instant::now() + STOP_WAIT;
            while !t.is_finished() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(2));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
        *lock(&self.host.status) = Status::default();
    }
}

struct Follow {
    source: TradeSource,
    tail: Tail,
    fold: TradeFold,
}

impl Follow {
    fn new(source: TradeSource) -> Self {
        Self {
            tail: Tail::for_channel(&source.dir),
            fold: TradeFold::new(&source.channel),
            source,
        }
    }
}

struct Reader {
    host: Arc<TradeLogHost>,
    stop: Arc<AtomicBool>,
    rx: Receiver<()>,
    timing: Timing,
    follows: Option<Follow>,
    old: Option<TradeBackfill>,
}

impl Reader {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn run(mut self, source: &dyn Fn() -> Option<TradeSource>) {
        let mut looked: Option<Instant> = None;
        while !self.stopped() {
            if looked.is_none_or(|t| t.elapsed() >= self.timing.look) {
                let now = source();
                looked = Some(Instant::now());
                if self.follows.as_ref().map(|f| &f.source) != now.as_ref() {
                    self.follows = now.map(Follow::new);
                }
            }
            let (reader, more) = self.follow();
            {
                let mut s = lock(&self.host.status);
                s.reader = reader;
                s.channel = self.follows.as_ref().map(|f| f.source.channel.clone());
            }
            if self.stopped() {
                break;
            }
            let busy = self.old_logs();
            let wait = if more || busy {
                self.timing.catch_up
            } else {
                self.timing.poll
            };
            // A request ends the wait early, and so does a stop.
            if self.rx.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
                break;
            }
        }
    }

    /// One read of the log; whether more of it waits.
    fn follow(&mut self) -> (TradeLogReader, bool) {
        let Some(f) = &mut self.follows else {
            return (TradeLogReader::NoChannel, false);
        };
        let read = f.tail.read();
        f.fold.apply(&read);
        self.host.add(f.fold.drain());
        let state = match (f.tail.found, read.more) {
            (false, _) => TradeLogReader::NoLog,
            (true, true) => TradeLogReader::CatchingUp,
            (true, false) => TradeLogReader::Following,
        };
        (state, read.more)
    }

    /// One chunk of the older logs, when they were asked for; whether more of them wait.
    fn old_logs(&mut self) -> bool {
        if self.old.is_none() {
            if lock(&self.host.status).old_logs.state != TradeLogOldState::Reading {
                return false;
            }
            self.old = self.plan();
        }
        let Some(b) = &mut self.old else {
            // The channel went away since the player asked.
            lock(&self.host.status).old_logs = TradeLogOldLogs::default();
            return false;
        };
        if let Some(Step::Read(rows, mark)) = b.step() {
            self.host.store().add_read(rows, mark);
        }
        let done = b.is_done();
        {
            let mut s = lock(&self.host.status);
            s.old_logs.files = b.files;
            s.old_logs.files_read = b.files_read;
            s.old_logs.files_failed = b.files_failed;
            if done {
                s.old_logs.state = TradeLogOldState::Done;
            }
        }
        if done {
            self.old = None;
        }
        !done
    }

    /// The unread logs of the channel the player asked for; none in its folder is a pass over
    /// nothing.
    fn plan(&self) -> Option<TradeBackfill> {
        let asked = lock(&self.host.status).old_logs.channel.clone();
        let f = self
            .follows
            .as_ref()
            .filter(|f| Some(&f.source.channel) == asked.as_ref())?;
        let dir = backups_dir(&f.source.dir).unwrap_or_else(|| f.source.dir.join("logbackups"));
        Some(TradeBackfill::plan(&dir, &f.source.channel, |s| {
            self.host.store().wants(s)
        }))
    }
}

#[cfg(test)]
mod tests;
