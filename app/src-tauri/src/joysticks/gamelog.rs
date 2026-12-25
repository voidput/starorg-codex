//! The sticks the game named at its last start, from `<CHANNEL>/Game.log`:
//!
//! ```text
//! <2026-01-02T03:04:09.123Z> - Connected joystick0: NAME  {GUID}
//! ```
//!
//! The number counts from 0: joystick0 is slot 1. The game writes a new file at every start
//! and these lines a few seconds in, once: a stick plugged in or out later is not reported.

use std::collections::BTreeMap;

use super::actionmaps::slot_number;
use super::{SLOT_MAX, Stick};

/// Read from the start of the file, at most this much: the lines are in the first 100 KB.
pub const HEAD_LIMIT: u64 = 8 << 20;

/// One start of the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    /// The log's first time stamp, Unix ms.
    pub start_ms: i64,
    /// When the log was last written, Unix ms.
    pub end_ms: i64,
    /// Slot to stick.
    pub sticks: BTreeMap<u32, Stick>,
}

/// The session a `Game.log` (its head) tells of; `None` without a time stamp. `end_ms` is the
/// file's own time. While the game is still naming its sticks the list is empty, not half.
pub fn parse(head: &[u8], end_ms: i64) -> Option<Session> {
    // A last line without its end is still being written.
    let head = &head[..head.iter().rposition(|b| *b == b'\n')? + 1];
    let mut session: Option<Session> = None;
    // The game is still naming sticks: the log ends with one.
    let mut naming = false;
    for line in head.split(|b| *b == b'\n') {
        // Cheap checks on the bytes first: a log has long lines and few that count.
        let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
        if line.first() != Some(&b'<') || line.len() > 1000 {
            continue;
        }
        let Some(end) = line.iter().take(41).position(|b| *b == b'>') else {
            continue;
        };
        let body = line[end + 1..].trim_ascii();
        let first = session.is_none() || body.starts_with(b"Log started on ");
        let named = body.strip_prefix(b"- Connected joystick");
        naming = named.is_some();
        if !first && named.is_none() {
            continue;
        }
        let Some(at) = std::str::from_utf8(&line[1..end])
            .ok()
            .and_then(starorg_telemetry::gamelog::parse_ts)
        else {
            continue;
        };
        if first {
            // The backup system's own line comes first with the same time as "Log started".
            session = Some(Session {
                start_ms: at,
                end_ms: end_ms.max(at),
                sticks: BTreeMap::new(),
            });
        }
        let Some(named) = named else { continue };
        let named = String::from_utf8_lossy(named);
        if let Some((n, stick)) = named.split_once(':')
            && let Some(n) = slot_number(n).filter(|n| *n < SLOT_MAX)
            && let Some(stick) = Stick::parse(stick)
            && let Some(s) = &mut session
        {
            s.sticks.insert(n + 1, stick);
        }
    }
    if naming && let Some(s) = &mut session {
        s.sticks.clear();
    }
    session
}
