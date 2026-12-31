//! The `starorg-codex://fleet/import` link (docs/user-guide.md#a-ship-list-from-a-link): a list of
//! ships from RSI+ or any other sender, put into the paste box of the Ships screen's import
//! dialog. [`crate::deeplink`] routes it here.
//!
//! ```text
//! starorg-codex://fleet/import?ships=<entry>[,<entry>...]
//! entry = <name> | <count>x <name>, percent-encoded
//! ```
//!
//! Any website can open a link, so the list is untrusted. The grammar, checked strictly by
//! [`parse_fleet_link`]:
//!
//! - The scheme and the host in any case, the path exactly `/import`, the key `ships` exactly
//!   once and nothing else: no other key, port, user, password or fragment.
//! - Split on raw commas first, then each entry is percent-decoded once: `%2C` is a comma in a
//!   name, `%20` a space, `+` a plus. A bad escape or bytes that are no UTF-8 refuse the link.
//! - Entries are trimmed and blank ones dropped; one is needed. At most [`MAX_ENTRIES`], each at
//!   most [`MAX_ENTRY`] characters, with no control, line break, bidirectional or invisible
//!   character, and starting with a letter or digit: the importer would drop a `#` line as a
//!   comment and read a list that starts with `[` or `{` as a JSON file.
//! - The whole link is at most [`crate::deeplink::MAX_LINK`] bytes.
//! - The link is read as it was sent. The deep-link plugin's form of it will not do: a URL parser tidies
//!   `/x/../import`, `fleet:/import` and `@fleet/import` into a link that looks right, and drops line
//!   breaks. So [`crate::deeplink`] takes a link to this host from the command line on both paths
//!   (a cold start, a second instance) and leaves the plugin's open-url event for it alone.
//!
//! The link fills the box and does nothing else: the check and the import are the user's clicks.
//! The event carries no list; the main window takes it with `open_pending_fleet_link`. Activity
//! gets one line per link: the number of entries, or the length and the reason. No name and no
//! part of the link is logged.

use crate::contract::open::FleetLink;
use crate::contract::types::LogLevel;
use crate::openlink::{PendingOpen, is_hidden_format};
use std::time::Instant;

/// The host part of the link.
pub const HOST: &str = "fleet";
/// Most entries (a link of [`crate::deeplink::MAX_LINK`] bytes holds about 150 usual names).
pub const MAX_ENTRIES: usize = 200;
/// Longest entry in characters, its count included: the longest line the importer reads as a ship.
pub const MAX_ENTRY: usize = starorg_core::fleet::import::TEXT_LINE_MAX;

/// Why a link was refused, for the Activity line; none carries a part of the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetRefusal {
    TooLong,
    /// Another scheme, host or path, or a port, user, password or fragment.
    NotAFleetLink,
    /// A key that is not `ships`, or `ships` twice.
    Keys,
    /// No `ships`, or no entry in it.
    NoShips,
    TooManyShips,
    /// A percent escape that is none, or bytes that are no UTF-8.
    BadEncoding,
    BadCharacters,
    EntryTooLong,
    /// An entry that does not start with a letter or digit.
    NotAName,
}

impl FleetRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            FleetRefusal::TooLong => "it is too long",
            FleetRefusal::NotAFleetLink => "it is not a Star Org Codex ship list link",
            FleetRefusal::Keys => "it has more than one ships part, or another part",
            FleetRefusal::NoShips => "it has no ships",
            FleetRefusal::TooManyShips => "it has more than 200 entries",
            FleetRefusal::BadEncoding => "it is not encoded correctly",
            FleetRefusal::BadCharacters => "an entry has control or invisible characters",
            FleetRefusal::EntryTooLong => "an entry is longer than 100 characters",
            FleetRefusal::NotAName => "an entry does not start with a letter or digit",
        }
    }
}

/// Whether `raw` asks for this host, also with a port or a user, or written in a way only a URL
/// parser reads as this host. The same for a link and for its URL parser's form. Only routing:
/// [`parse_fleet_link`] checks the rest.
pub fn is_fleet_link(raw: &str) -> bool {
    crate::openlink::has_host(raw, HOST)
        || tauri::Url::parse(raw.trim()).is_ok_and(|u| {
            u.scheme() == crate::deeplink::SCHEME
                && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(HOST))
        })
}

/// Characters a ship name never needs that draw nothing, next to [`is_hidden_format`]: fillers,
/// joiners and variation selectors.
pub(crate) fn is_blank_filler(c: char) -> bool {
    matches!(
        c,
        '\u{034F}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{E0080}'..='\u{E0FFF}'
    )
}

/// Percent-decode once; `None` for a bad escape or bytes that are no UTF-8. `+` stays.
pub(crate) fn decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut digit = || char::from(bytes.next()?).to_digit(16);
            let (high, low) = (digit()?, digit()?);
            out.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// Parse a fleet link (grammar in the module docs) from the text as it was sent.
pub fn parse_fleet_link(raw: &str) -> Result<FleetLink, FleetRefusal> {
    if raw.len() > crate::deeplink::MAX_LINK {
        return Err(FleetRefusal::TooLong);
    }
    let raw = raw.trim();
    if !crate::openlink::has_host(raw, HOST) || raw.contains('#') {
        return Err(FleetRefusal::NotAFleetLink);
    }
    let rest = &raw[crate::deeplink::SCHEME.len() + "://".len() + HOST.len()..];
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    if path != "/import" {
        return Err(FleetRefusal::NotAFleetLink);
    }
    let list = match query {
        None | Some("") => return Err(FleetRefusal::NoShips),
        Some(q) if q.contains('&') => return Err(FleetRefusal::Keys),
        Some(q) => match q.split_once('=').unwrap_or((q, "")) {
            ("ships", list) => list,
            _ => return Err(FleetRefusal::Keys),
        },
    };
    let mut ships = Vec::new();
    for entry in list.split(',') {
        let entry = decode(entry).ok_or(FleetRefusal::BadEncoding)?;
        // Before trimming: a line break at the end of an entry is one too.
        if entry
            .chars()
            .any(|c| c.is_control() || is_hidden_format(c) || is_blank_filler(c))
        {
            return Err(FleetRefusal::BadCharacters);
        }
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if entry.chars().count() > MAX_ENTRY {
            return Err(FleetRefusal::EntryTooLong);
        }
        if !entry.starts_with(char::is_alphanumeric) {
            return Err(FleetRefusal::NotAName);
        }
        if ships.len() == MAX_ENTRIES {
            return Err(FleetRefusal::TooManyShips);
        }
        ships.push(entry.to_string());
    }
    if ships.is_empty() {
        return Err(FleetRefusal::NoShips);
    }
    Ok(FleetLink { ships })
}

/// The Activity line for an accepted link: how many entries, never a name.
pub fn accepted_line(link: &FleetLink) -> String {
    let n = link.ships.len();
    format!(
        "Link: a ship list with {n} {} arrived and waits for the import box (nothing was imported)",
        if n == 1 { "entry" } else { "entries" }
    )
}

/// The Activity line for a refused link: its length and the reason only.
pub fn refused_line(len: usize, why: FleetRefusal) -> String {
    format!(
        "Link: a ship list link was ignored ({len} characters): {}",
        why.reason()
    )
}

/// Check `raw` and hold it (at `now`). `log` gets one Activity line for an accepted or a refused
/// link, none for the same link seen again while it is held. Returns whether the window should
/// come forward and the UI be told.
pub fn receive_at(
    pending: &PendingOpen<FleetLink>,
    raw: &str,
    now: Instant,
    log: impl FnOnce(LogLevel, String),
) -> bool {
    match parse_fleet_link(raw) {
        Ok(link) => {
            let line = accepted_line(&link);
            let new = pending.offer_at(link, now);
            if new {
                log(LogLevel::Info, line);
            }
            new
        }
        Err(why) => {
            log(LogLevel::Warn, refused_line(raw.len(), why));
            false
        }
    }
}

#[cfg(test)]
#[path = "fleetlink_tests.rs"]
mod tests;
