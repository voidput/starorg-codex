//! A plugin's own database: one SQLite file for its id, opened by the host alone (spec 22.9).
//! The only file of the app that names `rusqlite`.
//!
//! Which statements may run and for how long is decided in `starorg_plugin_host::sandbox::data`;
//! here are the connection, its limits and the thread it lives on. Each instance of a plugin
//! has a connection and a thread of its own, so a slow statement holds up nothing but this
//! plugin's other statements. Both are gone when [`Service::on_stop`] returns.
//!
//! No text of SQLite, no statement and no value goes into an error, a log or the audit list:
//! what leaves this file is a class, a count or an event to the plugin itself.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, SyncSender, TrySendError, channel, sync_channel,
};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use rusqlite::config::DbConfig;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::limits::Limit;
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, ErrorCode, InterruptHandle, OpenFlags, Statement};
use serde_json::Value as Json;
use starorg_plugin_api::PluginId;
use starorg_plugin_api::wasm::{
    Action, DatabaseState, EventKind, MAX_SQL, MAX_SQL_BODY, MAX_SQL_COLUMNS, MAX_SQL_INTEGER,
    MAX_SQL_PARAMS, MAX_SQL_ROWS, Opaque, SqlFailClass, SqlStatement, StartData,
};
use starorg_plugin_host::sandbox::data::{
    self as rules, Act, FREE_SPACE_FLOOR, Keyword, Phase, SqlClock, WriteDay,
};
use starorg_plugin_host::sandbox::{Cx, EventSink, Outcome, Service, StopCause};
use starorg_plugin_host::saved::{self, DataState};

use super::disk::FreeSpace;
use super::usage::today;
use super::{Audit, lock};

/// Largest value, and largest row, in bytes.
const MAX_VALUE: i32 = 1 << 20;
/// SQLite looks at the clock and the stop flag every so many steps. One step can take some
/// milliseconds on a value of 1 MiB, so a larger number lets a statement run far past its time.
const STEPS: i32 = 50;
/// How long to wait for another program that holds the file (a backup, a virus scanner).
const LOCK_WAIT: Duration = Duration::from_millis(100);
/// Between two writes of `usage.json`.
const USAGE_EVERY: Duration = Duration::from_secs(10);
/// Free pages that are given back to the disk after a write, at most this many at a time.
const GIVE_BACK: i64 = 1024;
/// And only when there are this many, and they are a quarter of the file.
const WORTH_IT: i64 = 64;

/// Bytes of text and values in the actions that wait, together.
const MAX_WAITING: usize = 1 << 20;

/// The place kept in the plugin's queue for an answer before its action runs: the largest one.
const ANSWER_ROOM: usize = MAX_SQL_BODY + MAX_SQL_COLUMNS * size_of::<Opaque<String>>();

/// Between two interrupts of a statement that is past its time.
const CUT_EVERY: Duration = Duration::from_millis(1);

/// What the database of one start is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataStart {
    /// The user's limit, in bytes.
    pub limit: u64,
    /// The highest schema number the package knows.
    pub schema: u32,
}

/// What a worker needs of the app, the same for every start of the plugin.
#[derive(Clone)]
pub struct DataHome {
    /// The app's data folder.
    pub data: PathBuf,
    pub id: PluginId,
    pub clock: Arc<Mutex<SqlClock>>,
    pub free: Arc<FreeSpace>,
}

// --- The service, on the runner's thread -------------------------------------------------------

struct Worker {
    jobs: SyncSender<Action>,
    signals: Arc<Signals>,
    thread: JoinHandle<()>,
}

pub struct DataService {
    home: Option<DataHome>,
    start: Option<DataStart>,
    audit: Audit,
    changed: Arc<dyn Fn() + Send + Sync>,
    worker: Option<Worker>,
    opened: Option<StartData>,
}

impl DataService {
    /// `start`: `None` without the grant.
    pub fn new(
        home: Option<DataHome>,
        start: Option<DataStart>,
        audit: Audit,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> DataService {
        DataService {
            home,
            start,
            audit,
            changed,
            worker: None,
            opened: None,
        }
    }

    fn begin(&mut self, events: EventSink) -> Option<()> {
        let signals = Arc::new(Signals::default());
        let (jobs, queue) = sync_channel(rules::DATA_QUEUE);
        let (tx, opened) = channel();
        let mut db = Database::new(self.home.clone()?, self.start?, signals.clone())?;
        let (audit, changed) = (self.audit.clone(), self.changed.clone());
        let thread = std::thread::Builder::new()
            .name("plugin-data".into())
            .spawn(move || {
                let data = db.open_first();
                let _ = tx.send(data);
                db.serve(&queue, &events, changed.as_ref());
                let [reads, writes, failed] = db.counts;
                if db.counts != [0; 3] {
                    let counts = [("reads", reads), ("writes", writes), ("failed", failed)];
                    audit("data", &counts);
                }
            })
            .ok()?;
        // The runner's own thread, before the plugin runs: an unfinished write of a crash may
        // have to be rolled back first, and `start` must say what the file is after that.
        self.opened = opened.recv().ok().flatten();
        self.worker = Some(Worker {
            jobs,
            signals,
            thread,
        });
        Some(())
    }

    /// Returns when the file is closed. A running statement ends at its next look at the flag.
    fn end(&mut self) {
        self.opened = None;
        if let Some(w) = self.worker.take() {
            w.signals.stop();
            drop(w.jobs);
            // A panic there ended the thread, and with it the connection.
            let _ = w.thread.join();
        }
    }
}

impl Service for DataService {
    fn name(&self) -> &'static str {
        "data"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["data"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        self.end();
        self.begin(cx.events.clone());
    }

    fn start_data(&self) -> Option<StartData> {
        self.opened
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let Some(id) = action_id(action) else {
            return Outcome::NotMine;
        };
        let size = size(action);
        let sent = match &self.worker {
            Some(w) => {
                let before = w.signals.waiting.fetch_add(size, Ordering::SeqCst);
                // One alone always fits: an answer of the plugin is smaller than this.
                let sent = if before > 0 && before + size > MAX_WAITING {
                    Err(TrySendError::Full(action.clone()))
                } else {
                    w.jobs.try_send(action.clone())
                };
                if sent.is_err() {
                    w.signals.waiting.fetch_sub(size, Ordering::SeqCst);
                }
                sent
            }
            None => Err(TrySendError::Disconnected(action.clone())),
        };
        let class = match sent {
            Ok(()) => return Outcome::Taken,
            Err(TrySendError::Full(_)) => SqlFailClass::Busy,
            Err(TrySendError::Disconnected(_)) => SqlFailClass::Io,
        };
        let at = None;
        cx.events.push(EventKind::SqlFailed { id, class, at });
        Outcome::Taken
    }

    fn on_stop(&mut self, _: StopCause) {
        self.end();
    }
}

impl Drop for DataService {
    fn drop(&mut self) {
        self.end();
    }
}

fn action_id(action: &Action) -> Option<u32> {
    match action {
        Action::Sql { id, .. } | Action::SqlBatch { id, .. } | Action::SqlMigrate { id, .. } => {
            Some(*id)
        }
        _ => None,
    }
}

/// Bytes an action holds, about.
fn size(action: &Action) -> usize {
    let one = |sql: &Opaque<String>, params: &Opaque<Vec<Json>>| {
        let of = |p: &Json| match p {
            Json::String(s) => s.len(),
            Json::Object(o) => o.values().filter_map(Json::as_str).map(str::len).sum(),
            _ => 0,
        };
        let params = params.0.iter().map(|p| size_of::<Json>() + of(p));
        sql.0.len() + params.sum::<usize>()
    };
    match action {
        Action::Sql { sql, params, .. } => one(sql, params),
        Action::SqlBatch { statements, .. } | Action::SqlMigrate { statements, .. } => {
            statements.iter().map(|s| one(&s.sql, &s.params)).sum()
        }
        _ => 0,
    }
}

// --- What the connection's hooks see -----------------------------------------------------------

/// Shared by the worker, the hooks SQLite calls on its thread, and whoever stops it.
struct Signals {
    stopped: AtomicBool,
    /// Bytes of the actions in the queue.
    waiting: AtomicUsize,
    interrupt: Mutex<Option<InterruptHandle>>,
    origin: Instant,
    /// Microseconds after `origin`; `u64::MAX`: none.
    deadline: AtomicU64,
    phase: AtomicU8,
    /// The authorizer said no since this was last asked.
    refused: AtomicBool,
}

impl Default for Signals {
    fn default() -> Signals {
        Signals {
            stopped: AtomicBool::new(false),
            waiting: AtomicUsize::new(0),
            interrupt: Mutex::default(),
            origin: Instant::now(),
            deadline: AtomicU64::new(u64::MAX),
            phase: AtomicU8::new(phase_number(Phase::Rows)),
            refused: AtomicBool::new(false),
        }
    }
}

const PHASES: [Phase; 4] = [Phase::Rows, Phase::Schema, Phase::Alter, Phase::Host];

const fn phase_number(p: Phase) -> u8 {
    match p {
        Phase::Rows => 0,
        Phase::Schema => 1,
        Phase::Alter => 2,
        Phase::Host => 3,
    }
}

impl Signals {
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(i) = lock(&self.interrupt).as_ref() {
            i.interrupt();
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn set_deadline(&self, at: Option<Instant>) {
        let us = at.map_or(u64::MAX, |t| {
            u64::try_from(t.saturating_duration_since(self.origin).as_micros()).unwrap_or(u64::MAX)
        });
        self.deadline.store(us, Ordering::SeqCst);
    }

    fn is_late(&self) -> bool {
        self.origin.elapsed().as_micros() > u128::from(self.deadline.load(Ordering::SeqCst))
    }

    fn phase(&self) -> Phase {
        let n = usize::from(self.phase.load(Ordering::SeqCst));
        PHASES.get(n).copied().unwrap_or(Phase::Rows)
    }

    /// Once this set [`Phase::Host`], no interrupt of [`Watch`] comes any more. SQLite forgets one
    /// that came before when the next statement starts.
    fn set_phase(&self, p: Phase) {
        let _cut = lock(&self.interrupt);
        self.phase.store(phase_number(p), Ordering::SeqCst);
    }

    /// The host's own statements are never cut short by a plugin's time: a rollback must end.
    fn must_end(&self) -> bool {
        self.is_stopped() || (self.phase() != Phase::Host && self.is_late())
    }

    /// Interrupts the plugin's statement if its time is over.
    fn cut(&self) {
        let interrupt = lock(&self.interrupt);
        if self.phase() != Phase::Host && self.is_late() {
            interrupt.iter().for_each(InterruptHandle::interrupt);
        }
    }

    /// Until the deadline; `None` without one.
    fn left(&self) -> Option<Duration> {
        let at = self.deadline.load(Ordering::SeqCst);
        let at = Duration::from_micros(Some(at).filter(|us| *us != u64::MAX)?);
        Some(at.saturating_sub(self.origin.elapsed()))
    }

    fn answer(&self, ctx: &AuthContext<'_>) -> Authorization {
        let database = match ctx.action {
            // Its schema is in the action (`act` looks at it); for `DROP COLUMN` SQLite puts the
            // column's name here.
            AuthAction::AlterTable { .. } => None,
            _ => ctx.database_name,
        };
        if rules::allows(self.phase(), act(&ctx.action), database) {
            Authorization::Allow
        } else {
            self.refused.store(true, Ordering::SeqCst);
            Authorization::Deny
        }
    }
}

/// Interrupts what is past its time, from a thread of its own. SQLite asks its progress handler
/// between two steps only, and `SELECT count(*)` of a whole table is one step; inside that one it
/// looks at the interrupt. Ends when dropped.
struct Watch {
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// `None`: no thread to be had.
    fn begin(signals: Arc<Signals>) -> Option<Watch> {
        let over = Arc::new(AtomicBool::new(false));
        let end = over.clone();
        let run = move || {
            while !end.load(Ordering::SeqCst) {
                match signals.left() {
                    None => std::thread::park(),
                    // Again and again: a batch has more than one statement.
                    Some(Duration::ZERO) => {
                        signals.cut();
                        std::thread::park_timeout(CUT_EVERY);
                    }
                    Some(left) => std::thread::park_timeout(left),
                }
            }
        };
        let name = "plugin-data-watch".into();
        let thread = std::thread::Builder::new().name(name).spawn(run).ok()?;
        Some(Watch {
            over,
            thread: Some(thread),
        })
    }

    /// There is a new deadline.
    fn look(&self) {
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        self.look();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// SQLite's question in the words of the rules. What has no line of its own is refused.
fn act<'a>(a: &AuthAction<'a>) -> Act<'a> {
    match *a {
        AuthAction::Select | AuthAction::Recursive => Act::Select,
        AuthAction::Read { table_name, .. } => Act::Read(table_name),
        AuthAction::Insert { table_name }
        | AuthAction::Update { table_name, .. }
        | AuthAction::Delete { table_name } => Act::Write(table_name),
        AuthAction::CreateTable { table_name } | AuthAction::DropTable { table_name } => {
            Act::Define(table_name)
        }
        AuthAction::CreateIndex { index_name, .. } | AuthAction::DropIndex { index_name, .. } => {
            Act::Define(index_name)
        }
        // No views: SQLite copies one into a statement at each place that names it, before any
        // limit is looked at. A few hundred that name each other take seconds and gigabytes.
        AuthAction::CreateView { .. } | AuthAction::DropView { .. } => Act::Never,
        // The schema is an argument of its own here.
        AuthAction::AlterTable {
            database_name: "main",
            table_name,
        } => Act::Define(table_name),
        AuthAction::Reindex { .. } => Act::Reindex,
        AuthAction::Function { function_name } => Act::Function(function_name),
        _ => Act::Never,
    }
}

// --- The worker --------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Not open: every action tries again.
    Closed,
    Open {
        schema: u32,
    },
    Newer {
        schema: u32,
    },
    Damaged,
}

/// Why an action was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Failed {
    class: SqlFailClass,
    at: Option<u32>,
}

impl From<SqlFailClass> for Failed {
    fn from(class: SqlFailClass) -> Failed {
        Failed { class, at: None }
    }
}

struct Rows {
    columns: Vec<Opaque<String>>,
    count: u32,
    truncated: bool,
    body: String,
}

enum Answer {
    Rows(Rows),
    Done { changes: u64, last_id: Option<i64> },
}

/// A statement that passed the checks that need no database.
struct Checked<'a> {
    keyword: Keyword,
    sql: &'a str,
    params: Vec<Value>,
}

/// One connection, on its own thread.
struct Database {
    home: DataHome,
    start: DataStart,
    signals: Arc<Signals>,
    watch: Watch,
    conn: Option<Connection>,
    state: State,
    /// An `sql` or `sql_batch` came already: no migration any more.
    started: bool,
    usage_written: Option<Instant>,
    usage_dirty: bool,
    /// Reads, writes and failures, for the audit list.
    counts: [u64; 3],
}

impl Database {
    fn new(home: DataHome, start: DataStart, signals: Arc<Signals>) -> Option<Database> {
        Some(Database {
            home,
            start,
            watch: Watch::begin(signals.clone())?,
            signals,
            conn: None,
            state: State::Closed,
            started: false,
            usage_written: None,
            usage_dirty: false,
            counts: [0; 3],
        })
    }

    fn serve(&mut self, jobs: &Receiver<Action>, events: &EventSink, changed: &dyn Fn()) {
        while !self.signals.is_stopped() {
            let job = match self.usage_due() {
                None => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => jobs.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match job {
                Ok(_) if self.signals.is_stopped() => {}
                Ok(action) => {
                    let taken = size(&action);
                    self.signals.waiting.fetch_sub(taken, Ordering::SeqCst);
                    let was = self.state;
                    // What is done must also be told, so the place for the answer comes first.
                    let room = events.reserve(ANSWER_ROOM);
                    let answer = match room {
                        Some(_) => self.act(&action),
                        None => Err(SqlFailClass::Busy.into()),
                    };
                    let event = self.event(&action, answer);
                    match room {
                        Some(r) => r.push(event),
                        None => events.push(event),
                    };
                    if was != State::Damaged && self.state == State::Damaged {
                        changed();
                    }
                    self.give_back(&action);
                }
                Err(RecvTimeoutError::Timeout) => self.save_usage(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.close();
        self.save_usage();
    }

    fn event(&mut self, action: &Action, answer: Result<Answer, Failed>) -> EventKind {
        let id = action_id(action).unwrap_or_default();
        match answer {
            Ok(Answer::Rows(r)) => EventKind::SqlRows {
                id,
                columns: r.columns,
                count: r.count,
                truncated: r.truncated,
                body: Opaque(r.body),
            },
            Ok(Answer::Done { changes, last_id }) => EventKind::SqlDone {
                id,
                changes,
                last_id,
            },
            Err(Failed { class, at }) => {
                self.counts[2] += 1;
                EventKind::SqlFailed { id, class, at }
            }
        }
    }

    // --- Opening and closing ---

    /// The first opening of an instance, and what `start` says. `None`: not to be opened now.
    fn open_first(&mut self) -> Option<StartData> {
        let day = read_day(&saved::usage_path(&self.home.data, &self.home.id));
        lock(&self.home.clock).set_day(day);
        self.open();
        let used = saved::data_used(&self.home.data, &self.home.id);
        let (state, schema) = match self.state {
            State::Closed => return None,
            State::Open { schema } if used == 0 => (DatabaseState::New, schema),
            State::Open { schema } => (DatabaseState::Ok, schema),
            State::Newer { schema } => (DatabaseState::Newer, schema),
            State::Damaged => (DatabaseState::Damaged, 0),
        };
        Some(StartData {
            state,
            schema,
            used,
            limit: self.start.limit,
        })
    }

    fn open(&mut self) {
        self.close();
        self.state = match self.connect() {
            Ok(state) => state,
            Err(SqlFailClass::Damaged) => {
                self.set_aside();
                State::Damaged
            }
            Err(_) => State::Closed,
        };
        if !matches!(self.state, State::Open { .. }) {
            self.close();
        }
    }

    fn connect(&mut self) -> Result<State, SqlFailClass> {
        let DataHome { data, id, .. } = &self.home;
        let path = saved::database_path(data, id).map_err(|_| SqlFailClass::Io)?;
        let exists = std::fs::symlink_metadata(&path).is_ok();
        // Without a file: a damaged one that waits for the user's decision, or nothing yet. A
        // file that needs a write-ahead log is not the host's.
        if saved::data_state(data, id, u32::MAX) == DataState::Damaged {
            return if exists {
                Err(SqlFailClass::Damaged)
            } else {
                Ok(State::Damaged)
            };
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_EXRESCODE
            // One thread uses it; the interrupt is safe from another.
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let class = |e| class_of(&e);
        let mut conn = Connection::open_with_flags(&path, flags).map_err(class)?;
        conn.busy_timeout(LOCK_WAIT).map_err(class)?;
        set_limits(&conn).map_err(class)?;

        // First, and before anything that could write: is it a file for this package? Reading
        // the list of tables shows a file that is cut short or was never a database.
        let number = pragma(&conn, "PRAGMA user_version").map_err(class)?;
        pragma(&conn, "SELECT count(*) FROM sqlite_schema").map_err(class)?;
        // A plugin's number is never negative; written into a file by something else, it is
        // newer than any package.
        let schema = u32::try_from(number).unwrap_or(u32::MAX);
        if schema > self.start.schema {
            return Ok(State::Newer { schema });
        }

        let page = pragma(&conn, "PRAGMA page_size").map_err(class)?.max(512);
        let limit = i64::try_from(self.start.limit).unwrap_or(i64::MAX);
        let pages = (limit / page).max(1);
        for sql in [
            "PRAGMA synchronous = FULL",
            "PRAGMA foreign_keys = ON",
            "PRAGMA cache_size = -2048",
            "PRAGMA temp_store = FILE",
            "PRAGMA secure_delete = OFF",
            "PRAGMA cell_size_check = ON",
            // Never under what it holds already.
            &format!("PRAGMA max_page_count = {pages}"),
        ] {
            conn.execute_batch(sql).map_err(class)?;
        }
        let mode: String = conn
            .query_row("PRAGMA journal_mode = TRUNCATE", [], |r| r.get(0))
            .map_err(class)?;
        if mode != "truncate" {
            return Err(SqlFailClass::Io);
        }

        let s = self.signals.clone();
        conn.authorizer(Some(move |ctx: AuthContext<'_>| s.answer(&ctx)))
            .map_err(class)?;
        let s = self.signals.clone();
        conn.progress_handler(STEPS, Some(move || s.must_end()))
            .map_err(class)?;
        *lock(&self.signals.interrupt) = Some(conn.get_interrupt_handle());
        self.conn = Some(conn);
        Ok(State::Open { schema })
    }

    /// Rolls back what is open.
    fn close(&mut self) {
        *lock(&self.signals.interrupt) = None;
        self.conn = None;
    }

    /// The connection is closed first: Windows renames no open file.
    fn set_aside(&mut self) {
        self.close();
        // Without it the file stays where it is, and is found damaged at the next start.
        let _ = saved::set_aside(&self.home.data, &self.home.id);
    }

    // --- One action ---

    fn act(&mut self, action: &Action) -> Result<Answer, Failed> {
        if self.state == State::Closed {
            self.open();
        }
        match self.state {
            State::Open { .. } => {}
            State::Newer { .. } => return Err(SqlFailClass::NewerSchema.into()),
            State::Damaged => return Err(SqlFailClass::Damaged.into()),
            State::Closed => return Err(SqlFailClass::Io.into()),
        }
        if !lock(&self.home.clock).may_run(Instant::now()) {
            return Err(SqlFailClass::RateLimited.into());
        }
        let time = match action {
            Action::Sql { .. } => rules::SQL_TIME,
            Action::SqlBatch { .. } => rules::BATCH_TIME,
            _ => rules::MIGRATE_TIME,
        };
        let began = Instant::now();
        self.signals.set_deadline(Some(began + time));
        self.watch.look();
        let mut wrote = false;
        let answer = match action {
            Action::Sql { sql, params, .. } => {
                self.started = true;
                self.one(&sql.0, &params.0, &mut wrote)
            }
            Action::SqlBatch { statements, .. } => {
                self.started = true;
                self.all(statements, None, &mut wrote)
            }
            Action::SqlMigrate {
                from,
                to,
                statements,
                ..
            } => self.migrate(*from, *to, statements, &mut wrote),
            _ => Err(SqlFailClass::Denied.into()),
        };
        self.signals.set_deadline(None);
        self.ran(began, wrote);
        self.counts[usize::from(wrote)] += 1;
        if let Err(f) = &answer {
            if f.class == SqlFailClass::Damaged {
                self.set_aside();
                self.state = State::Damaged;
            } else if self.conn.as_ref().is_some_and(|c| !c.is_autocommit()) {
                // A rollback that failed: closing does it.
                self.close();
                self.state = State::Closed;
            }
        }
        answer
    }

    fn ran(&mut self, began: Instant, wrote: bool) {
        let now = Instant::now();
        lock(&self.home.clock).ran(now - began, wrote, now, today());
        self.usage_dirty |= wrote;
    }

    fn one(&self, sql: &str, params: &[Json], wrote: &mut bool) -> Result<Answer, Failed> {
        let s = Self::check(sql, params)?;
        let conn = self.conn()?;
        if !s.keyword.is_schema() {
            let mut stmt = self.prepare(conn, &s)?;
            if stmt.readonly() {
                return Ok(Answer::Rows(self.rows(&mut stmt, s.params, true)?));
            }
        }
        self.write(&[s], None, wrote).map_err(|f| f.class.into())
    }

    fn all(
        &self,
        statements: &[SqlStatement],
        schema: Option<u32>,
        wrote: &mut bool,
    ) -> Result<Answer, Failed> {
        let checked = (statements.iter().enumerate())
            .map(|(i, s)| Self::check(&s.sql.0, &s.params.0).map_err(at(i)))
            .collect::<Result<Vec<_>, _>>()?;
        // Rows of a RETURNING have no place in the answer.
        self.write(&checked, schema, wrote).map(|a| match a {
            Answer::Rows(_) => Answer::Done {
                changes: 0,
                last_id: None,
            },
            done => done,
        })
    }

    fn migrate(
        &mut self,
        from: u32,
        to: u32,
        statements: &[SqlStatement],
        wrote: &mut bool,
    ) -> Result<Answer, Failed> {
        let State::Open { schema } = self.state else {
            return Err(SqlFailClass::Io.into());
        };
        if self.started || from != schema || to <= from || to > self.start.schema {
            return Err(SqlFailClass::WrongSchema.into());
        }
        let done = self.all(statements, Some(to), wrote)?;
        self.state = State::Open { schema: to };
        Ok(done)
    }

    fn conn(&self) -> Result<&Connection, SqlFailClass> {
        self.conn.as_ref().ok_or(SqlFailClass::Io)
    }

    /// The checks that need no database.
    fn check<'a>(sql: &'a str, params: &[Json]) -> Result<Checked<'a>, SqlFailClass> {
        if sql.len() > MAX_SQL || params.len() > MAX_SQL_PARAMS {
            return Err(SqlFailClass::TooBig);
        }
        let keyword = rules::check_statement(sql)?;
        let params = params.iter().map(param).collect::<Result<_, _>>()?;
        Ok(Checked {
            keyword,
            sql,
            params,
        })
    }

    fn prepare<'c>(
        &self,
        conn: &'c Connection,
        s: &Checked<'_>,
    ) -> Result<Statement<'c>, SqlFailClass> {
        // It stays for the whole run: SQLite compiles a statement again when the schema changed.
        self.signals.set_phase(s.keyword.phase());
        self.signals.refused.store(false, Ordering::SeqCst);
        let stmt = conn.prepare(s.sql).map_err(|e| self.class(&e))?;
        if stmt.parameter_count() != s.params.len() {
            return Err(SqlFailClass::BadValue);
        }
        if stmt.column_count() > MAX_SQL_COLUMNS {
            return Err(SqlFailClass::TooBig);
        }
        Ok(stmt)
    }

    /// Runs `statements` as one transaction, all or none. The answer is the rows of the last
    /// one that gave some, else the counts.
    fn write(
        &self,
        statements: &[Checked<'_>],
        schema: Option<u32>,
        wrote: &mut bool,
    ) -> Result<Answer, Failed> {
        let conn = self.conn()?;
        if self.home.free.bytes() < FREE_SPACE_FLOOR {
            return Err(SqlFailClass::DiskLow.into());
        }
        if !lock(&self.home.clock).may_write(statements.len(), Instant::now(), today()) {
            return Err(SqlFailClass::RateLimited.into());
        }
        *wrote = true;
        if self.is_empty(conn) {
            // Only possible now, and it writes the first page: not at a mere start.
            self.host(conn, "PRAGMA auto_vacuum = INCREMENTAL")?;
        }
        self.host(conn, "BEGIN IMMEDIATE")?;
        let done = self.write_open(conn, statements, schema);
        if done.is_err() && !conn.is_autocommit() {
            // Without it the connection is closed (`act`), which does the same.
            let _ = self.host(conn, "ROLLBACK");
        }
        done
    }

    fn write_open(
        &self,
        conn: &Connection,
        statements: &[Checked<'_>],
        schema: Option<u32>,
    ) -> Result<Answer, Failed> {
        let (mut changes, mut last_id, mut rows) = (0, None, None);
        for (i, s) in statements.iter().enumerate() {
            let ran = || -> Result<_, SqlFailClass> {
                let before = conn.last_insert_rowid();
                let alters = s.keyword == Keyword::Alter;
                let generated = if alters { self.generated(conn)? } else { 0 };
                let mut stmt = self.prepare(conn, s)?;
                if stmt.readonly() && !s.keyword.is_schema() {
                    return Err(SqlFailClass::Denied);
                }
                let rows = self.rows(&mut stmt, s.params.clone(), false)?;
                drop(stmt);
                // SQLite does not ask the authorizer about what such a column calls when it comes
                // in by `ALTER`. In a `CREATE TABLE` it does.
                if alters && self.generated(conn)? > generated {
                    return Err(SqlFailClass::Denied);
                }
                // SQLite keeps both numbers from an earlier statement when this one has none.
                let n = if s.keyword.is_schema() {
                    0
                } else {
                    conn.changes()
                };
                let row = conn.last_insert_rowid();
                let inserts = matches!(s.keyword, Keyword::Insert | Keyword::Replace);
                let row = (n > 0 && (inserts || row != before)).then_some(row);
                Ok((n, row, rows))
            };
            let (n, row, r) = ran().map_err(at(i))?;
            changes += n;
            last_id = row.or(last_id);
            if !r.columns.is_empty() {
                rows = Some(r);
            }
        }
        if let Some(to) = schema {
            self.host(conn, &format!("PRAGMA user_version = {to}"))?;
        }
        if self.signals.is_late() {
            return Err(SqlFailClass::Timeout.into());
        }
        self.host(conn, "COMMIT")?;
        Ok(match rows {
            Some(rows) => Answer::Rows(rows),
            None => Answer::Done {
                changes,
                last_id: last_id.filter(|n| safe(*n)),
            },
        })
    }

    /// How many generated columns there are, in all tables.
    fn generated(&self, conn: &Connection) -> Result<i64, SqlFailClass> {
        self.signals.set_phase(Phase::Host);
        let sql = "SELECT count(*) FROM sqlite_schema AS s, pragma_table_xinfo(s.name) AS c \
                   WHERE s.type = 'table' AND c.hidden IN (2, 3)";
        let n = pragma(conn, sql).map_err(|e| self.class(&e));
        self.signals.set_phase(Phase::Rows);
        n
    }

    fn is_empty(&self, conn: &Connection) -> bool {
        self.signals.set_phase(Phase::Host);
        let pages = pragma(conn, "PRAGMA page_count");
        self.signals.set_phase(Phase::Rows);
        pages.is_ok_and(|n| n == 0)
    }

    /// A statement of the host's own.
    fn host(&self, conn: &Connection, sql: &str) -> Result<(), SqlFailClass> {
        self.signals.set_phase(Phase::Host);
        let done = conn.execute_batch(sql).map_err(|e| self.class(&e));
        self.signals.set_phase(Phase::Rows);
        done
    }

    /// Runs a statement and keeps its first rows. `stop_early`: not one that writes, which has
    /// to run to its end.
    fn rows(
        &self,
        stmt: &mut Statement<'_>,
        params: Vec<Value>,
        stop_early: bool,
    ) -> Result<Rows, SqlFailClass> {
        for (i, p) in params.into_iter().enumerate() {
            stmt.raw_bind_parameter(i + 1, p)
                .map_err(|e| self.class(&e))?;
        }
        let columns: Vec<_> = (stmt.column_names())
            .map(|c| Opaque(c.to_string()))
            .collect();
        let width = columns.len();
        let room = columns
            .iter()
            .try_fold(MAX_SQL_BODY, |left, c| left.checked_sub(c.0.len()))
            .ok_or(SqlFailClass::TooBig)?;
        let mut out = Rows {
            columns,
            count: 0,
            truncated: false,
            body: "[".into(),
        };
        let mut rows = stmt.raw_query();
        while let Some(row) = rows.next().map_err(|e| self.class(&e))? {
            if out.truncated {
                continue;
            }
            let begin = out.body.len();
            let mut fits = out.count < MAX_SQL_ROWS as u32;
            if fits {
                out.body.push_str(if out.count == 0 { "[" } else { ",[" });
                for i in 0..width {
                    if i > 0 {
                        out.body.push(',');
                    }
                    let v = row.get_ref(i).map_err(|e| self.class(&e))?;
                    // Two brackets are still to come.
                    fits = put(&mut out.body, v, room.saturating_sub(2))?;
                    if !fits {
                        break;
                    }
                }
            }
            if fits {
                out.body.push(']');
                out.count += 1;
                continue;
            }
            if out.count == 0 {
                return Err(SqlFailClass::TooBig);
            }
            out.body.truncate(begin);
            out.truncated = true;
            if stop_early {
                break;
            }
        }
        out.body.push(']');
        Ok(out)
    }

    /// The class of an error, with what only the authorizer knows: SQLite reports a refused
    /// function as an ordinary error.
    fn class(&self, e: &rusqlite::Error) -> SqlFailClass {
        if self.signals.refused.swap(false, Ordering::SeqCst) {
            SqlFailClass::Denied
        } else {
            class_of(e)
        }
    }

    /// After rows were taken out: some of the file's free pages go back to the disk, so that
    /// "used" gets smaller. The answer is out already.
    fn give_back(&mut self, action: &Action) {
        let Some(conn) = &self.conn else { return };
        if self.counts[1] == 0 || matches!(action, Action::SqlMigrate { .. }) {
            return;
        }
        let began = Instant::now();
        self.signals.set_phase(Phase::Host);
        let free = pragma(conn, "PRAGMA freelist_count").unwrap_or(0);
        let all = pragma(conn, "PRAGMA page_count").unwrap_or(0);
        let mut worth = free >= WORTH_IT && free >= all / 4;
        worth = worth
            && self.home.free.bytes() >= FREE_SPACE_FLOOR
            && lock(&self.home.clock).may_write(1, began, today());
        let mut damaged = false;
        if worth {
            // One page a step: `execute_batch` would do a single one.
            let run = || -> rusqlite::Result<()> {
                let sql = format!("PRAGMA incremental_vacuum({GIVE_BACK})");
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.raw_query();
                while rows.next()?.is_some() {}
                Ok(())
            };
            damaged = run().is_err_and(|e| class_of(&e) == SqlFailClass::Damaged);
        }
        self.signals.set_phase(Phase::Rows);
        if damaged {
            self.set_aside();
            self.state = State::Damaged;
        }
        if worth {
            self.ran(began, true);
        }
    }

    // --- The day's count ---

    fn usage_due(&self) -> Option<Instant> {
        self.usage_dirty.then(|| {
            self.usage_written
                .map_or_else(Instant::now, |t| t + USAGE_EVERY)
        })
    }

    fn save_usage(&mut self) {
        if !std::mem::take(&mut self.usage_dirty) {
            return;
        }
        self.usage_written = Some(Instant::now());
        let day = lock(&self.home.clock).day().unwrap_or_default();
        let path = saved::usage_path(&self.home.data, &self.home.id);
        let saved = serde_json::to_vec(&day)
            .is_ok_and(|b| starorg_core::fsutil::write_atomic(&path, &b).is_ok());
        // Tried again later; the count in memory holds meanwhile.
        self.usage_dirty = !saved;
    }
}

/// What the connection may do whoever asks, and how large anything may get.
///
/// **These numbers may only grow.** They hold for reading the stored tables too: one that was made
/// under a larger number does not read under a smaller one, SQLite calls the file corrupt, and a
/// good database would be set aside as damaged (test `stored_tables_at_the_limits_open`).
fn set_limits(c: &Connection) -> rusqlite::Result<()> {
    for (switch, on) in [
        (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
        (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_ATTACH_CREATE, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_ATTACH_WRITE, false),
        (DbConfig::SQLITE_DBCONFIG_DQS_DML, false),
        (DbConfig::SQLITE_DBCONFIG_DQS_DDL, false),
    ] {
        c.set_db_config(switch, on)?;
    }
    for (limit, n) in [
        (Limit::SQLITE_LIMIT_ATTACHED, 0),
        (Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE),
        (Limit::SQLITE_LIMIT_SQL_LENGTH, MAX_SQL as i32),
        (Limit::SQLITE_LIMIT_COLUMN, MAX_SQL_COLUMNS as i32),
        (Limit::SQLITE_LIMIT_EXPR_DEPTH, 64),
        (Limit::SQLITE_LIMIT_COMPOUND_SELECT, 8),
        (Limit::SQLITE_LIMIT_VDBE_OP, 25_000),
        (Limit::SQLITE_LIMIT_FUNCTION_ARG, 16),
        (Limit::SQLITE_LIMIT_LIKE_PATTERN_LENGTH, 256),
        (Limit::SQLITE_LIMIT_VARIABLE_NUMBER, MAX_SQL_PARAMS as i32),
        // Not for triggers, which nobody can make: `ON DELETE CASCADE` counts as one.
        (Limit::SQLITE_LIMIT_TRIGGER_DEPTH, 16),
        (Limit::SQLITE_LIMIT_TRIGGER_STEPS, 16),
        (Limit::SQLITE_LIMIT_WORKER_THREADS, 0),
        (Limit::SQLITE_LIMIT_PARSER_DEPTH, 100),
        (Limit::SQLITE_LIMIT_SCHEMA, 256),
        (Limit::SQLITE_LIMIT_CTES, 16),
    ] {
        c.set_limit(limit, n)?;
    }
    Ok(())
}

/// `usage.json`; one that is there and does not read is a day used up.
fn read_day(path: &std::path::Path) -> WriteDay {
    use std::io::Read;
    let used_up = WriteDay::used_up(today());
    // A day is lost when it fails, so not for a program that holds the file for a moment.
    let file = match starorg_core::fsutil::open_retry(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return WriteDay::default(),
        Err(_) => return used_up,
    };
    let mut text = String::new();
    match file.take(4096).read_to_string(&mut text) {
        Ok(_) => serde_json::from_str(&text).unwrap_or(used_up),
        Err(_) => used_up,
    }
}

fn at(i: usize) -> impl Fn(SqlFailClass) -> Failed {
    move |class| Failed {
        class,
        at: u32::try_from(i).ok(),
    }
}

/// The one number a statement of the host's gives.
fn pragma(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |r| r.get(0))
}

/// Never the error's text: it can quote the statement and its values.
fn class_of(e: &rusqlite::Error) -> SqlFailClass {
    use SqlFailClass as F;
    use rusqlite::Error as E;
    let code = match e {
        E::SqliteFailure(f, _) => f.code,
        E::SqlInputError { error, .. } => error.code,
        E::MultipleStatement => return F::Denied,
        E::InvalidParameterCount(..) => return F::BadValue,
        E::NulError(_) | E::InvalidQuery => return F::Syntax,
        _ => return F::Io,
    };
    match code {
        ErrorCode::AuthorizationForStatementDenied => F::Denied,
        // An error of the statement, at compiling or while it ran.
        ErrorCode::Unknown => F::Syntax,
        ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch => F::Constraint,
        ErrorCode::DiskFull => F::Full,
        // `OperationAborted`: more tables than the limit. `OutOfMemory`: a longer program.
        ErrorCode::TooBig | ErrorCode::OperationAborted | ErrorCode::OutOfMemory => F::TooBig,
        ErrorCode::OperationInterrupted => F::Timeout,
        ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => F::Busy,
        ErrorCode::ParameterOutOfRange => F::BadValue,
        ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => F::Damaged,
        _ => F::Io,
    }
}

// --- Values --------------------------------------------------------------------------------------

fn safe(n: i64) -> bool {
    n.unsigned_abs() <= MAX_SQL_INTEGER.unsigned_abs()
}

/// A parameter: null, a whole number, a real, text, or `{"b64": ".."}`.
fn param(v: &Json) -> Result<Value, SqlFailClass> {
    let bad = SqlFailClass::BadValue;
    let value = match v {
        Json::Null => Value::Null,
        Json::String(s) => Value::Text(s.clone()),
        Json::Number(n) if n.is_f64() => {
            Value::Real(n.as_f64().filter(|f| f.is_finite()).ok_or(bad)?)
        }
        Json::Number(n) => Value::Integer(n.as_i64().filter(|n| safe(*n)).ok_or(bad)?),
        Json::Object(o) => match (o.len(), o.get("b64")) {
            (1, Some(Json::String(s))) => Value::Blob(BASE64.decode(s).map_err(|_| bad)?),
            _ => return Err(bad),
        },
        Json::Bool(_) | Json::Array(_) => return Err(bad),
    };
    let len = match &value {
        Value::Text(s) => s.len(),
        Value::Blob(b) => b.len(),
        _ => 0,
    };
    if len > MAX_VALUE as usize {
        return Err(SqlFailClass::TooBig);
    }
    Ok(value)
}

/// Appends a value as JSON. `Ok(false)`: `out` would be longer than `room`.
fn put(out: &mut String, v: ValueRef<'_>, room: usize) -> Result<bool, SqlFailClass> {
    let bad = SqlFailClass::BadValue;
    let left = room.saturating_sub(out.len());
    let text = match v {
        ValueRef::Null => "null".into(),
        ValueRef::Integer(n) if safe(n) => n.to_string(),
        ValueRef::Real(f) if f.is_finite() => serde_json::to_string(&f).map_err(|_| bad)?,
        ValueRef::Integer(_) | ValueRef::Real(_) => return Err(bad),
        // Not turned into text first when it cannot fit.
        ValueRef::Text(b) | ValueRef::Blob(b) if b.len() > left => return Ok(false),
        ValueRef::Text(b) => {
            let s = std::str::from_utf8(b).map_err(|_| bad)?;
            serde_json::to_string(s).map_err(|_| bad)?
        }
        ValueRef::Blob(b) => format!("{{\"b64\":\"{}\"}}", BASE64.encode(b)),
    };
    // And the bracket that closes its row.
    if text.len() + 1 > left {
        return Ok(false);
    }
    out.push_str(&text);
    Ok(true)
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
