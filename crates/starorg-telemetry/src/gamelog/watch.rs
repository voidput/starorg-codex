//! Game log watches (`starorg_core::telemetry::watches`): the user's own patterns, matched
//! against each line as it is read.
//!
//! - **What leaves**: that a line matched, how often and when ([`WatchNow`]). A line's text is
//!   never kept here. [`scan`] (Settings, "Test") is the one exception: it hands the matching
//!   lines back to its caller on request and keeps nothing.
//! - **Cost**: a pattern is cut at `*` into fixed parts that are looked for one after the other,
//!   each from where the last one ended (leftmost first, so nothing is ever tried twice), in the
//!   first [`LINE_LOOK`] bytes of a line. At most the length of a line per watch.

use std::collections::VecDeque;
use std::io::Read;
use std::path::Path;

use memchr::memmem::Finder;
use serde::Serialize;
use starorg_core::telemetry::watches::{LogWatch, WATCHES, check_pattern};

use super::marks::Slot;
use super::{parse_ts, split_ts};

/// Bytes of a line a watch looks at.
pub const LINE_LOOK: usize = 4096;

#[derive(Debug, Clone)]
pub struct Matcher(Vec<Finder<'static>>);

impl Matcher {
    pub fn new(pattern: &str) -> Matcher {
        Matcher(
            pattern
                .split('*')
                .filter(|p| !p.is_empty())
                .map(|p| Finder::new(p.as_bytes()).into_owned())
                .collect(),
        )
    }

    /// The fixed parts are all in the line, in order.
    pub fn matches(&self, line: &[u8]) -> bool {
        let mut rest = &line[..line.len().min(LINE_LOOK)];
        for f in &self.0 {
            let Some(i) = f.find(rest) else {
                return false;
            };
            rest = &rest[i + f.needle().len()..];
        }
        !self.0.is_empty()
    }
}

#[derive(Debug, Clone)]
struct Watch {
    def: LogWatch,
    matcher: Matcher,
    hits: Slot,
}

/// One watch as the signals show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchNow {
    pub hits: Slot,
    pub active_s: u32,
}

#[derive(Debug, Default)]
pub struct Watches([Option<Watch>; WATCHES]);

impl Watches {
    /// The watches from the next line on. One whose pattern did not change keeps its count.
    pub fn set(&mut self, defs: &[LogWatch]) {
        let mut old = std::mem::take(&mut self.0);
        for d in defs {
            let Some(i) = usize::from(d.slot).checked_sub(1).filter(|i| *i < WATCHES) else {
                continue;
            };
            let was = old[i].take().filter(|w| w.def.pattern == d.pattern);
            self.0[i] = Some(Watch {
                matcher: Matcher::new(&d.pattern),
                hits: was.map(|w| w.hits).unwrap_or_default(),
                def: d.clone(),
            });
        }
    }

    pub(super) fn line(&mut self, body: &str, t: Option<i64>) {
        for w in self.0.iter_mut().flatten() {
            if w.matcher.matches(body.as_bytes()) {
                w.hits.hit(t);
            }
        }
    }

    pub(super) fn reset(&mut self) {
        for w in self.0.iter_mut().flatten() {
            w.hits.reset();
        }
    }

    pub fn now(&self) -> [Option<WatchNow>; WATCHES] {
        std::array::from_fn(|i| {
            self.0[i].as_ref().map(|w| WatchNow {
                hits: w.hits,
                active_s: w.def.active_s,
            })
        })
    }
}

/// Matching lines [`scan`] hands back at most, and characters of each.
pub const SCAN_LINES: usize = 5;
pub const SCAN_CHARS: usize = 300;
/// Bytes [`scan`] reads at most (a longer log: its end).
pub const SCAN_MAX: u64 = 256 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanLine {
    pub t_ms: Option<i64>,
    pub text: String,
}

/// What a pattern matches in the Game.log there is now. For the Settings page on this computer
/// only; nobody keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Scan {
    /// There is a Game.log and it was read.
    pub found: bool,
    pub matched: u32,
    pub first_ms: Option<i64>,
    pub last_ms: Option<i64>,
    /// The newest [`SCAN_LINES`], newest first.
    pub lines: Vec<ScanLine>,
}

/// Read-only, once through the file. `Err`: the pattern cannot be used.
pub fn scan(path: Option<&Path>, pattern: &str) -> Result<Scan, String> {
    use std::io::{Seek, SeekFrom};
    check_pattern(pattern.trim())?;
    let Some(mut f) = path
        .filter(|p| p.is_file())
        .and_then(|p| std::fs::File::open(p).ok())
    else {
        return Ok(Scan::default());
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    if size > SCAN_MAX && f.seek(SeekFrom::Start(size - SCAN_MAX)).is_err() {
        return Ok(Scan::default());
    }
    scan_bytes(f, pattern)
}

/// [`scan`] over what `f` reads.
pub fn scan_bytes(f: impl Read, pattern: &str) -> Result<Scan, String> {
    let pattern = pattern.trim();
    check_pattern(pattern)?;
    let m = Matcher::new(pattern);
    let mut out = Scan::default();
    let mut last: VecDeque<ScanLine> = VecDeque::new();
    let mut seen = None;
    let mut each = |raw: &[u8], out: &mut Scan| {
        // Enough for the time stamp and what a watch looks at.
        let raw = &raw[..raw.len().min(LINE_LOOK + 64)];
        let line = String::from_utf8_lossy(raw);
        let (ts, body) = split_ts(line.trim_end_matches('\r'));
        seen = ts.and_then(parse_ts).or(seen);
        if !m.matches(body.as_bytes()) {
            return;
        }
        out.matched = out.matched.saturating_add(1);
        out.first_ms = out.first_ms.or(seen);
        out.last_ms = seen.or(out.last_ms);
        last.push_front(ScanLine {
            t_ms: seen,
            text: body.chars().take(SCAN_CHARS).collect(),
        });
        last.truncate(SCAN_LINES);
    };
    let mut buf = vec![0u8; 256 << 10];
    let mut part: Vec<u8> = Vec::new();
    let mut f = f.take(SCAN_MAX);
    while let Ok(n) = f.read(&mut buf) {
        if n == 0 {
            break;
        }
        out.found = true;
        let mut rest = &buf[..n];
        while let Some(nl) = memchr::memchr(b'\n', rest) {
            if part.is_empty() {
                each(&rest[..nl], &mut out);
            } else {
                part.extend_from_slice(&rest[..nl]);
                each(&part, &mut out);
                part.clear();
            }
            rest = &rest[nl + 1..];
        }
        // A line without an end does not grow without one either.
        let room = super::LINE_MAX.saturating_sub(part.len());
        part.extend_from_slice(&rest[..rest.len().min(room)]);
    }
    out.lines = last.into();
    Ok(out)
}
