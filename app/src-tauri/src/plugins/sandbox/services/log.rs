//! `Game.log` for sandboxed plugins (spec 22.4.1): the host's reader reads the file, the
//! [`LogHub`] taps it while a plugin holds `log`, and each plugin has a [`Feed`] that decides
//! what is live, cleans or cuts the lines, and bounds what waits.
//!
//! Two types keep the levels apart: a feed at `redacted` only ever holds [`CleanLine`]s, which
//! nothing but [`RawLine::clean`] makes; only one at `raw` holds [`RawLine`]s. The level is fixed for the
//! life of an instance. The start of a log, with this PC's details, is never sent at `redacted`,
//! stamped or not ([`RawLine::is_start`]). Nothing here prints, reports or audits a line: numbers only.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use starorg_plugin_api::wasm::{
    Action, EventKind, LogItem, LogLevel, MAX_LOG_BODY, MAX_LOG_ITEMS, MAX_LOG_LINES, Opaque,
};
use starorg_plugin_host::sandbox::{Cx, LogGrant, Outcome, Pushed, Service, StopCause};
use starorg_telemetry::gamelog::redact::{CLEAN_MAX, CleanLine, Known};
use starorg_telemetry::gamelog::{LineTap, LogEvent, RawLine};

use super::{Start, lock};
use crate::contract::types::ChannelRef;
use crate::plugins::{BackendLink, backend};

/// A line this much older than the newest one sent (or than the start) is still live.
pub const LATE_MS: i64 = 5_000;
/// Between two events to one plugin: four a second.
pub const EVERY: Duration = Duration::from_millis(250);
/// Batches waiting for one plugin.
pub const WAITING: usize = 8;
/// Bytes waiting for all plugins.
pub const WAITING_ALL: usize = 16 << 20;
/// Lines held before the first one with a time stamp.
pub const HEADER_LINES: usize = 512;
/// Their bytes.
pub const HEADER_BYTES: usize = 64 * 1024;
/// A raw line is cut to this many bytes.
pub const RAW_MAX: usize = CLEAN_MAX;
/// How often a row looks whether the log is being read, and the game runs.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// The OS user name and the computer name, from the environment, read once.
fn this_pc() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let mut names: Vec<String> = ["USER", "USERNAME", "LOGNAME", "HOSTNAME", "COMPUTERNAME"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .collect();
        // The home folder's name can differ from the user's. Both: on Windows some programs set
        // `HOME` to another folder than the user's own.
        for home in ["HOME", "USERPROFILE"] {
            names.extend(std::env::var_os(home).and_then(|h| {
                let name = std::path::Path::new(&h).file_name()?;
                Some(name.to_str()?.to_string())
            }));
        }
        // `HOSTNAME` is a shell's own variable on Linux, not one a program is given.
        #[cfg(target_os = "linux")]
        names.extend(std::fs::read_to_string("/proc/sys/kernel/hostname").ok());
        Known::new(names.iter().map(|n| n.trim()))
    })
}

/// Takes an event for one instance.
type Sink = Box<dyn Fn(EventKind) -> Pushed + Send>;

/// Lines and items so far, as numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogCounts {
    pub batches: u64,
    pub lines: u64,
    pub items: u64,
    /// Lines and items there was no room for.
    pub dropped: u64,
    pub cut: u64,
    pub held_back: u64,
    /// Lines and items that were not live.
    pub old: u64,
}

impl LogCounts {
    fn named(self) -> [(&'static str, u64); 7] {
        [
            ("batches", self.batches),
            ("lines", self.lines),
            ("items", self.items),
            ("dropped", self.dropped),
            ("cut", self.cut),
            ("held_back", self.held_back),
            ("old", self.old),
        ]
    }
}

/// The lines of one batch, of one level.
enum Lines {
    Clean(Vec<CleanLine>),
    Raw { lines: Vec<RawLine>, cut: u32 },
}

impl Lines {
    fn len(&self) -> usize {
        match self {
            Lines::Clean(l) => l.len(),
            Lines::Raw { lines, .. } => lines.len(),
        }
    }
}

enum Batch {
    Items(Vec<LogItem>),
    /// With the bytes of the body.
    Lines(Lines, usize),
}

impl Batch {
    fn bytes(&self) -> usize {
        match self {
            // Its data is a class name or two.
            Batch::Items(i) => i.len() * 256,
            Batch::Lines(_, bytes) => *bytes,
        }
    }
}

/// A line before the first time stamp of its file.
struct Held {
    line: Option<RawLine>,
    items: Vec<LogItem>,
}

/// One plugin's share of the log, for the life of one instance.
struct Feed {
    id: u64,
    level: LogGrant,
    sink: Sink,
    /// The later of its start and the newest time stamp sent, Unix milliseconds.
    mark: i64,
    /// Was the last stamped line of this file live? `None` before the first one.
    live: Option<bool>,
    header: Vec<Held>,
    header_bytes: usize,
    /// Header lines there was no room for.
    header_over: u64,
    items: Vec<LogItem>,
    lines: Option<(Lines, usize)>,
    waiting: VecDeque<Batch>,
    /// When the next event may go; `None` before the first.
    next: Option<Instant>,
    /// One look after every event, so that what came meanwhile goes out in time.
    look: bool,
    events_seq: u64,
    lines_seq: u64,
    /// Since the last event of the kind.
    dropped_items: u64,
    dropped_lines: u64,
    held_back: u64,
    counts: LogCounts,
}

impl Feed {
    fn new(id: u64, level: LogGrant, start_ms: i64, sink: Sink) -> Feed {
        Feed {
            id,
            level,
            sink,
            mark: start_ms,
            live: None,
            header: Vec::new(),
            header_bytes: 0,
            header_over: 0,
            items: Vec::new(),
            lines: None,
            waiting: VecDeque::new(),
            next: None,
            look: false,
            events_seq: 0,
            lines_seq: 0,
            dropped_items: 0,
            dropped_lines: 0,
            held_back: 0,
            counts: LogCounts::default(),
        }
    }

    fn is_live(&self, t: i64) -> bool {
        t >= self.mark.saturating_sub(LATE_MS)
    }

    /// `clean`: the line without what the host removes, made when first asked for.
    fn line(
        &mut self,
        line: &RawLine,
        t_ms: Option<i64>,
        events: &[LogEvent],
        clean: &mut dyn FnMut() -> Option<CleanLine>,
    ) {
        let live = match (t_ms, self.live) {
            (Some(t), before) => {
                let live = self.is_live(t);
                if before.is_none() {
                    self.settle_header(live);
                }
                self.live = Some(live);
                if live {
                    self.mark = self.mark.max(t);
                }
                live
            }
            (None, Some(live)) => live,
            (None, None) => return self.hold(line, events),
        };
        if !live {
            self.counts.old += 1 + events.len() as u64;
            return;
        }
        events.iter().map(item).for_each(|i| self.add_item(i));
        match self.level {
            LogGrant::Events => {}
            LogGrant::Redacted if line.is_start() => self.hold_back(1),
            LogGrant::Redacted => match clean() {
                Some(line) => self.add_clean(line),
                None => self.hold_back(1),
            },
            LogGrant::Raw => self.add_raw(line.clone()),
        }
    }

    fn hold(&mut self, line: &RawLine, events: &[LogEvent]) {
        let len = line.as_str().len();
        if self.header.len() == HEADER_LINES || self.header_bytes + len > HEADER_BYTES {
            self.header_over += 1;
            return;
        }
        self.header_bytes += len;
        self.header.push(Held {
            line: (self.level == LogGrant::Raw).then(|| line.clone()),
            items: events.iter().map(item).collect(),
        });
    }

    /// The first time stamp of a file decides for what stood before it.
    fn settle_header(&mut self, live: bool) {
        self.header_bytes = 0;
        let over = std::mem::take(&mut self.header_over);
        let held = std::mem::take(&mut self.header);
        if !live {
            let items: usize = held.iter().map(|h| h.items.len()).sum();
            self.counts.old += over + (held.len() + items) as u64;
            return;
        }
        match self.level {
            LogGrant::Events => {}
            LogGrant::Redacted => self.hold_back(over + held.len() as u64),
            LogGrant::Raw => self.drop_lines(over),
        }
        for h in held {
            h.items.into_iter().for_each(|i| self.add_item(i));
            if let Some(line) = h.line {
                self.add_raw(line);
            }
        }
    }

    fn hold_back(&mut self, n: u64) {
        self.held_back += n;
        self.counts.held_back += n;
    }

    fn drop_lines(&mut self, n: u64) {
        self.dropped_lines += n;
        self.counts.dropped += n;
    }

    fn add_item(&mut self, item: LogItem) {
        self.items.push(item);
        if self.items.len() == MAX_LOG_ITEMS {
            self.close_items();
        }
    }

    fn add_clean(&mut self, line: CleanLine) {
        if let Lines::Clean(l) = self.room_for(line.as_str().len()) {
            l.push(line);
        }
    }

    fn add_raw(&mut self, line: RawLine) {
        let short = line.cut(RAW_MAX);
        let was_cut = short.is_some();
        let line = short.unwrap_or(line);
        if let Lines::Raw { lines, cut } = self.room_for(line.as_str().len()) {
            lines.push(line);
            *cut += u32::from(was_cut);
        }
        self.counts.cut += u64::from(was_cut);
    }

    /// The open batch, or a fresh one when it is full, with the bytes of one more line counted.
    fn room_for(&mut self, len: usize) -> &mut Lines {
        if let Some((lines, bytes)) = &self.lines
            && (lines.len() == MAX_LOG_LINES || bytes + 1 + len > MAX_LOG_BODY)
        {
            self.close_lines();
        }
        let raw = self.level == LogGrant::Raw;
        let (lines, bytes) = self.lines.get_or_insert_with(|| {
            let lines = if raw {
                Lines::Raw {
                    lines: Vec::new(),
                    cut: 0,
                }
            } else {
                Lines::Clean(Vec::new())
            };
            (lines, 0)
        });
        // With the line feed before it.
        *bytes += len + usize::from(lines.len() > 0);
        lines
    }

    fn close_items(&mut self) {
        if !self.items.is_empty() {
            let items = std::mem::take(&mut self.items);
            self.wait(Batch::Items(items));
        }
    }

    fn close_lines(&mut self) {
        if let Some((lines, bytes)) = self.lines.take() {
            self.wait(Batch::Lines(lines, bytes));
        }
    }

    fn wait(&mut self, batch: Batch) {
        self.waiting.push_back(batch);
        if self.waiting.len() > WAITING {
            self.drop_oldest();
        }
    }

    fn drop_oldest(&mut self) {
        match self.waiting.pop_front() {
            Some(Batch::Items(i)) => {
                self.dropped_items += i.len() as u64;
                self.counts.dropped += i.len() as u64;
            }
            Some(Batch::Lines(l, _)) => self.drop_lines(l.len() as u64),
            None => {}
        }
    }

    fn bytes(&self) -> usize {
        self.waiting.iter().map(Batch::bytes).sum()
    }

    /// The end of one read. `events`: those of no line; each has its own time.
    fn end(&mut self, events: &[LogEvent]) {
        for e in events {
            if e.t_ms.map_or(self.live == Some(true), |t| self.is_live(t)) {
                self.add_item(item(e));
            } else {
                self.counts.old += 1;
            }
        }
        self.close_items();
        self.close_lines();
    }

    fn reset(&mut self) {
        // The header of a file that ended before its first time stamp.
        self.settle_header(false);
        self.live = None;
    }

    /// Sends the oldest batch if it is time.
    fn send(&mut self, now: Instant) {
        self.look = false;
        if self.next.is_some_and(|t| now < t) {
            self.look = true;
            return;
        }
        let Some(batch) = self.waiting.pop_front() else {
            return;
        };
        self.next = Some(now + EVERY);
        self.look = true;
        match batch {
            Batch::Items(items) => {
                let n = items.len() as u64;
                let pushed = (self.sink)(EventKind::LogEvents {
                    seq: self.events_seq + 1,
                    dropped: self.dropped_items,
                    items,
                });
                if pushed == Pushed::Queued {
                    self.events_seq += 1;
                    self.dropped_items = 0;
                    self.counts.batches += 1;
                    self.counts.items += n;
                } else {
                    self.dropped_items += n;
                    self.counts.dropped += n;
                }
            }
            Batch::Lines(lines, bytes) => {
                let n = lines.len();
                let mut body = String::with_capacity(bytes);
                let mut add = |line: &str| {
                    if !body.is_empty() {
                        body.push('\n');
                    }
                    body.push_str(line);
                };
                let (level, cut) = match &lines {
                    Lines::Clean(l) => {
                        l.iter().for_each(|l| add(l.as_str()));
                        (LogLevel::Redacted, 0)
                    }
                    Lines::Raw { lines, cut } => {
                        lines.iter().for_each(|l| add(l.as_str()));
                        (LogLevel::Raw, *cut)
                    }
                };
                let pushed = (self.sink)(EventKind::LogLines {
                    level,
                    seq: self.lines_seq + 1,
                    lines: n as u32,
                    dropped: self.dropped_lines,
                    cut,
                    held_back: self.held_back,
                    body: Opaque(body),
                });
                if pushed == Pushed::Queued {
                    self.lines_seq += 1;
                    self.dropped_lines = 0;
                    self.held_back = 0;
                    self.counts.batches += 1;
                    self.counts.lines += n as u64;
                } else {
                    self.drop_lines(n as u64);
                }
            }
        }
    }
}

/// What a plugin is told of an event: its kind, its time and its typed fields.
fn item(e: &LogEvent) -> LogItem {
    let kind = match serde_json::to_value(e.kind) {
        Ok(Value::String(s)) => s,
        _ => "other".into(),
    };
    let data = e
        .data
        .as_ref()
        .and_then(|d| serde_json::to_value(d).ok())
        .map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                // The notice's own words for a body part the host does not know.
                o.remove("part_text");
            }
            Opaque(v)
        });
    LogItem {
        kind,
        t_ms: e.t_ms,
        data,
    }
}

#[derive(Default)]
struct Hub {
    feeds: Vec<Feed>,
    last_feed: u64,
    /// The newest tap: one of an earlier reader, still ending, is not heard any more.
    tap: Option<u64>,
    last_tap: u64,
}

impl Hub {
    fn feed(&mut self, id: u64) -> Option<&mut Feed> {
        self.feeds.iter_mut().find(|f| f.id == id)
    }

    /// All plugins together: over the cap, the one with the most waiting loses its oldest batch.
    fn bound(&mut self, cap: usize) {
        while self.feeds.iter().map(Feed::bytes).sum::<usize>() > cap {
            let Some(most) = self.feeds.iter_mut().max_by_key(|f| f.bytes()) else {
                return;
            };
            most.drop_oldest();
        }
    }
}

/// Does the game run? `None`: not known.
pub type GameLook = Box<dyn Fn() -> Option<bool> + Send + Sync>;

/// The game of the channel whose log is read, or was last: a reader that is turned off while
/// the game runs must not leave a plugin with a game that never ends.
fn look_at(link: BackendLink) -> GameLook {
    let last: Mutex<Option<ChannelRef>> = Mutex::default();
    Box::new(move || {
        let b = backend(&link)?;
        let channel = {
            let mut last = lock(&last);
            if let Some(now) = b.telemetry_host().target() {
                *last = Some(now);
            }
            last.clone()?
        };
        Some(b.telemetry_game_channel(&[channel]).is_some())
    })
}

/// The last look, shared by every plugin.
#[derive(Default)]
struct Game {
    runs: Option<bool>,
    at: Option<Instant>,
    /// One is on its way.
    looking: bool,
}

/// The tap on the reader, shared by every plugin with `log`.
pub struct LogHub {
    link: BackendLink,
    state: Mutex<Hub>,
    look: GameLook,
    game: Mutex<Game>,
}

impl fmt::Debug for LogHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LogHub(..)")
    }
}

impl LogHub {
    pub fn new(link: BackendLink) -> Arc<LogHub> {
        let look = look_at(link.clone());
        LogHub::with_look(link, look)
    }

    pub fn with_look(link: BackendLink, look: GameLook) -> Arc<LogHub> {
        Arc::new(LogHub {
            link,
            state: Mutex::default(),
            look,
            game: Mutex::default(),
        })
    }

    /// What is known of the game; older than [`LOOK_EVERY`], a fresh look follows on a thread of
    /// its own (it goes through the list of processes), for the next time this is asked.
    fn game(self: &Arc<Self>, now: Instant) -> Option<bool> {
        let mut g = lock(&self.game);
        let old = g.at.is_none_or(|t| now >= t + LOOK_EVERY);
        if old && !g.looking {
            let hub = self.clone();
            let started = std::thread::Builder::new()
                .name("plugin-game-look".into())
                .spawn(move || hub.look_now(now));
            g.looking = started.is_ok();
        }
        g.runs
    }

    /// The same, looked up here and now if it is not known or old: for a start.
    fn game_at_start(&self, now: Instant) -> Option<bool> {
        let g = lock(&self.game);
        if g.runs.is_some() && g.at.is_some_and(|t| now < t + LOOK_EVERY) {
            return g.runs;
        }
        drop(g);
        self.look_now(now)
    }

    fn look_now(&self, now: Instant) -> Option<bool> {
        let runs = (self.look)();
        let mut g = lock(&self.game);
        // One that began later has the say.
        if g.at.is_none_or(|t| now >= t) {
            (g.at, g.runs) = (Some(now), runs);
        }
        g.looking = false;
        g.runs
    }

    /// Is the game's own log being read, for the plugins that hold `log`?
    pub fn is_reading(&self) -> bool {
        lock(&self.state).tap.is_some()
    }

    /// The tap a reader is given.
    pub fn tap(self: &Arc<Self>) -> Box<dyn LineTap> {
        let mut s = lock(&self.state);
        s.last_tap += 1;
        s.tap = Some(s.last_tap);
        // It may stand anywhere in any file.
        s.feeds.iter_mut().for_each(Feed::reset);
        Box::new(HubTap {
            hub: self.clone(),
            id: s.last_tap,
        })
    }

    fn add(self: &Arc<Self>, level: LogGrant, start_ms: i64, sink: Sink) -> u64 {
        let mut s = lock(&self.state);
        s.last_feed += 1;
        let id = s.last_feed;
        s.feeds.push(Feed::new(id, level, start_ms, sink));
        if s.feeds.len() == 1 {
            // Under the lock, so that it cannot cross with a removal.
            self.want(true);
        }
        id
    }

    fn remove(self: &Arc<Self>, id: u64) -> Option<LogCounts> {
        let mut s = lock(&self.state);
        let i = s.feeds.iter().position(|f| f.id == id)?;
        let feed = s.feeds.remove(i);
        if s.feeds.is_empty() {
            self.want(false);
        }
        Some(feed.counts)
    }

    /// Asks the telemetry host for a tap, or to take it away. The log is read while the stream
    /// runs, so the stream follows: it runs in the background for a plugin that listens, if
    /// the player has Game.log reading on.
    fn want(self: &Arc<Self>, tap: bool) {
        let Some(b) = backend(&self.link) else { return };
        let make = tap.then(|| {
            let hub = Arc::downgrade(self);
            let make = move || match hub.upgrade() {
                Some(hub) => hub.tap(),
                None => Box::new(NoTap) as Box<dyn LineTap>,
            };
            Arc::new(make) as crate::telemetry::MakeLogTap
        });
        b.telemetry_host().set_log_tap(make);
        // On a thread of its own: this one holds the hub, and may be the plugin host's. A pass
        // reads the wish as it is then, so the order of two does not matter.
        let _ = std::thread::Builder::new()
            .name("plugin-log-stream".into())
            .spawn(move || b.telemetry_bridge_sync());
    }

    fn send(&self, id: u64, now: Instant) {
        if let Some(f) = lock(&self.state).feed(id) {
            f.send(now);
        }
    }

    fn wake(&self, id: u64) -> Option<Instant> {
        let mut s = lock(&self.state);
        let f = s.feed(id)?;
        f.next.filter(|_| f.look || !f.waiting.is_empty())
    }
}

/// For a reader that outlives the hub.
#[derive(Debug)]
struct NoTap;

impl LineTap for NoTap {
    fn line(&mut self, _: &RawLine, _: Option<i64>, _: &[LogEvent]) {}
    fn end(&mut self, _: &[LogEvent]) {}
    fn reset(&mut self) {}
}

#[derive(Debug)]
struct HubTap {
    hub: Arc<LogHub>,
    id: u64,
}

impl HubTap {
    fn with(&self, f: impl FnOnce(&mut Hub)) {
        let mut s = lock(&self.hub.state);
        if s.tap == Some(self.id) {
            f(&mut s);
        }
    }
}

impl LineTap for HubTap {
    fn line(&mut self, line: &RawLine, t_ms: Option<i64>, events: &[LogEvent]) {
        self.with(|s| {
            // Once for all plugins, and not for a line that goes to none.
            let mut cleaned: Option<Option<CleanLine>> = None;
            let mut clean = || cleaned.get_or_insert_with(|| line.clean(this_pc())).clone();
            for f in &mut s.feeds {
                f.line(line, t_ms, events, &mut clean);
            }
            s.bound(WAITING_ALL);
        });
    }

    fn end(&mut self, events: &[LogEvent]) {
        self.with(|s| {
            let now = Instant::now();
            s.feeds.iter_mut().for_each(|f| f.end(events));
            s.bound(WAITING_ALL);
            s.feeds.iter_mut().for_each(|f| f.send(now));
        });
    }

    fn reset(&mut self) {
        self.with(|s| s.feeds.iter_mut().for_each(Feed::reset));
    }
}

impl Drop for HubTap {
    fn drop(&mut self) {
        self.with(|s| s.tap = None);
    }
}

/// The `log` grant of one plugin, at any level.
pub struct LogService {
    hub: Arc<LogHub>,
    start: Start,
    feed: Option<u64>,
    /// When to look next whether the log is read, and what the row was told.
    look: Option<Instant>,
    reading: bool,
    /// Whether the game runs, as this instance was last told.
    game: Option<bool>,
}

impl LogService {
    pub fn new(hub: Arc<LogHub>, start: Start) -> LogService {
        LogService {
            hub,
            start,
            feed: None,
            look: None,
            reading: false,
            game: None,
        }
    }

    /// Drops what waits, so nothing of one level reaches the next instance.
    fn close(&mut self) {
        (self.look, self.game) = (None, None);
        let Some(counts) = self.feed.take().and_then(|id| self.hub.remove(id)) else {
            return;
        };
        if counts != LogCounts::default() {
            (self.start.audit)("log", &counts.named());
        }
    }
}

impl Service for LogService {
    fn name(&self) -> &'static str {
        "log"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["log"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        self.close();
        let Some(level) = cx.granted.log() else {
            return;
        };
        let events = cx.events.clone();
        let start_ms = i64::try_from(cx.wall_ms).unwrap_or(i64::MAX);
        let sink = Box::new(move |e| events.push(e));
        self.feed = Some(self.hub.add(level, start_ms, sink));
        self.look = Some(cx.now);
        self.game = self.hub.game_at_start(cx.now);
    }

    fn start_game(&self) -> Option<bool> {
        self.game
    }

    fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
        Outcome::NotMine
    }

    fn wake(&self) -> Option<Instant> {
        let feed = self.feed.and_then(|id| self.hub.wake(id));
        self.look.into_iter().chain(feed).min()
    }

    fn on_wake(&mut self, cx: &mut Cx<'_>) {
        if let Some(id) = self.feed {
            self.hub.send(id, cx.now);
        }
        if self.look.is_some_and(|t| t <= cx.now) {
            self.look = Some(cx.now + LOOK_EVERY);
            let reading = self.hub.is_reading();
            if std::mem::replace(&mut self.reading, reading) != reading {
                (self.start.changed)();
            }
            if let Some(running) = self.hub.game(cx.now)
                && self.game != Some(running)
                && !matches!(
                    cx.events.push(EventKind::Game { running }),
                    Pushed::Full | Pushed::Over
                )
            {
                self.game = Some(running);
            }
        }
    }

    fn on_stop(&mut self, _: StopCause) {
        self.close();
    }
}

impl Drop for LogService {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;
