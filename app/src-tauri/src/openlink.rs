//! The `starorg-codex://open/<screen>?q=<text>` link (docs/user-guide.md#links-that-open-a-screen):
//! a link from the local MCP server or a voice assistant that opens the app on a screen with its
//! search filled in. [`crate::deeplink`] routes it here; relay join links stay there.
//!
//! The grammar, checked strictly by [`parse_open_link`]:
//!
//! ```text
//! starorg-codex://open/<screen>[?q=<url-encoded text>]
//! screen = blueprints | mining | commodities | loot | wikelo | shops | missions | navigation
//! ```
//!
//! - The scheme and the host `open` in any case; the screen name in any case, nothing after it
//!   (no trailing slash, no second segment). No port, user, password or fragment.
//! - The query holds `q` at most once and nothing else. `q` is form-decoded (`%20` or `+` is
//!   a space), trimmed, at most [`MAX_QUERY`] characters, with no control or invisible format
//!   characters (bidi overrides, zero-width). No `q`, or an empty one, opens the screen only.
//! - The whole link is at most [`crate::deeplink::MAX_LINK`] bytes.
//!
//! An open link only navigates and fills a search box. It never applies, launches, writes a
//! setting or turns anything on, so it needs no confirm dialog. It works in every build,
//! with or without the relay. Activity gets one line per link: the screen for an accepted
//! one (never the search text), the length and the reason for a refused one.

use crate::contract::open::{OpenLink, OpenScreen};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

/// The host part of an open link.
pub const HOST: &str = "open";

/// Longest search text kept, in characters (after trimming).
pub const MAX_QUERY: usize = 200;

/// Why an open link was refused. Messages are for the Activity line; none carries a part of
/// the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRefusal {
    /// Longer than [`crate::deeplink::MAX_LINK`].
    TooLong,
    /// Not a URL, another scheme or host, or a port, user, password or fragment.
    NotAnOpenLink,
    /// The path is not exactly one known screen name.
    UnknownScreen,
    /// A query parameter other than `q`.
    ExtraParameter,
    /// `q` more than once.
    DuplicateQuery,
    /// `q` longer than [`MAX_QUERY`] characters.
    QueryTooLong,
    /// `q` has a control or invisible format character.
    BadCharacters,
}

impl OpenRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            OpenRefusal::TooLong => "it is too long",
            OpenRefusal::NotAnOpenLink => "it is not a Star Org Codex open link",
            OpenRefusal::UnknownScreen => "it names no screen the app opens from a link",
            OpenRefusal::ExtraParameter => "it has a parameter other than q",
            OpenRefusal::DuplicateQuery => "it has q more than once",
            OpenRefusal::QueryTooLong => "its search is longer than 200 characters",
            OpenRefusal::BadCharacters => "its search has control or invisible characters",
        }
    }
}

/// Whether `raw` asks for the open host (`starorg-codex://open` followed by `/`, `?`, `#` or
/// the end, any case). Only routing: [`parse_open_link`] checks the rest.
pub fn is_open_link(raw: &str) -> bool {
    has_host(raw, HOST)
}

/// Whether `raw` is `starorg-codex://<host>` followed by `/`, `?`, `#` or the end, any case.
pub(crate) fn has_host(raw: &str, host: &str) -> bool {
    let prefix = format!("{}://{host}", crate::deeplink::SCHEME);
    let s = raw.trim();
    s.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(&prefix))
        && matches!(
            s.as_bytes().get(prefix.len()),
            None | Some(b'/' | b'?' | b'#')
        )
}

/// Characters that are not control characters but reorder, hide or break the text around
/// them (the relay crate's `display_label` rule, for the search box).
pub(crate) fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// Parse an open link (grammar in the module docs).
pub fn parse_open_link(raw: &str) -> Result<OpenLink, OpenRefusal> {
    if raw.len() > crate::deeplink::MAX_LINK {
        return Err(OpenRefusal::TooLong);
    }
    let url = tauri::Url::parse(raw.trim()).map_err(|_| OpenRefusal::NotAnOpenLink)?;
    let is_open = url.scheme() == crate::deeplink::SCHEME
        && url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(HOST))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none();
    if !is_open {
        return Err(OpenRefusal::NotAnOpenLink);
    }
    let screen = url
        .path()
        .strip_prefix('/')
        .and_then(OpenScreen::from_name)
        .ok_or(OpenRefusal::UnknownScreen)?;
    let mut q: Option<String> = None;
    for (key, value) in url.query_pairs() {
        if key != "q" {
            return Err(OpenRefusal::ExtraParameter);
        }
        if q.is_some() {
            return Err(OpenRefusal::DuplicateQuery);
        }
        q = Some(value.into_owned());
    }
    let q = q.unwrap_or_default();
    let q = q.trim();
    if q.chars().any(|c| c.is_control() || is_hidden_format(c)) {
        return Err(OpenRefusal::BadCharacters);
    }
    if q.chars().count() > MAX_QUERY {
        return Err(OpenRefusal::QueryTooLong);
    }
    Ok(OpenLink {
        screen,
        q: q.to_string(),
    })
}

/// The Activity line for an accepted link: the screen only, never the search text.
pub fn accepted_line(link: &OpenLink) -> String {
    format!(
        "Link: opened {}{} (nothing else changed)",
        link.screen.label(),
        if link.q.is_empty() {
            ""
        } else {
            " with a search from the link"
        }
    )
}

/// The Activity line for a refused link: its length and the reason only.
pub fn refused_line(len: usize, why: OpenRefusal) -> String {
    format!(
        "Link: an open link was ignored ({len} characters): {}",
        why.reason()
    )
}

// ---------------------------------------------------------------------------------------
// The pending link
// ---------------------------------------------------------------------------------------

/// The open link waiting for the UI (a cold start: the page may not be loaded when the link
/// arrives). Separate from the relay's join link. The latest wins; it is forgotten after
/// [`crate::deeplink::PENDING_TTL`] or when the UI takes it. Holds a parsed link only and acts
/// on nothing. A ship list ([`crate::fleetlink`]) waits in one of its own.
pub struct PendingOpen<T = OpenLink>(Mutex<Option<(T, Instant)>>);

impl<T> Default for PendingOpen<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T: PartialEq> PendingOpen<T> {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(T, Instant)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold `link`; `false` when the same link is held already (one launch seen twice).
    pub fn offer_at(&self, link: T, now: Instant) -> bool {
        let mut p = self.lock();
        if let Some((old, at)) = p.as_ref()
            && *old == link
            && now.saturating_duration_since(*at) < crate::deeplink::PENDING_TTL
        {
            return false;
        }
        *p = Some((link, now));
        true
    }

    /// The held link, cleared; `None` when there is none or it expired.
    pub fn take_at(&self, now: Instant) -> Option<T> {
        self.lock()
            .take()
            .filter(|(_, at)| now.saturating_duration_since(*at) < crate::deeplink::PENDING_TTL)
            .map(|(l, _)| l)
    }
}

/// Check `raw` and hold it (at `now`). `log` gets one Activity line either way. Returns the
/// link when the window should come forward and the UI be told.
pub fn receive_at(
    pending: &PendingOpen,
    raw: &str,
    now: Instant,
    log: impl FnOnce(crate::contract::types::LogLevel, String),
) -> Option<OpenLink> {
    use crate::contract::types::LogLevel;
    let link = if crate::navlink::is_nav_link(raw) {
        crate::navlink::open_link(raw).map_err(|w| crate::navlink::refused_line(raw.len(), w))
    } else {
        parse_open_link(raw).map_err(|w| refused_line(raw.len(), w))
    };
    match link {
        Ok(link) => {
            if pending.offer_at(link.clone(), now) {
                log(LogLevel::Info, accepted_line(&link));
                Some(link)
            } else {
                None
            }
        }
        Err(line) => {
            log(LogLevel::Warn, line);
            None
        }
    }
}

#[cfg(test)]
#[path = "openlink_tests.rs"]
mod tests;
