//! `starorg-codex://plugin/<plugin id>/<link name>?key=value`: a link for a sandboxed plugin
//! (docs/plans/specs/plugin-sandbox.md, section 22.16).
//!
//! The package's manifest names the links it takes and what each may carry. This file reads a
//! link in two steps: [`parse`] knows no plugin, and [`check`] holds the link to what the
//! installed package declares. A link **never does anything by itself**: [`LinkDesk`] keeps one
//! question at a time, and only the user's press hands the link's name and its checked values to
//! the running plugin, never its text. A link that only opens the plugin's page can be allowed
//! for good. None installs, updates, switches on or signs in anything.
//!
//! **Nobody outside learns what is installed.** A website sees at most whether the app's window
//! came forward, so that depends on nothing but the link's own text ([`parse`]) and how many plugin
//! links came lately: [`crate::deeplink`] brings the window forward before a plugin is even looked
//! for, in every build and for every outcome.
//!
//! The Activity lines say the fixed name of the plugin's row ("Private plugin 1") and the link's name once the package
//! has declared it, never a value and never an id or name out of the link's text. Each begins with
//! [`LINE`] or [`PRESS`], and the diagnostics report leaves the rest of such a line out
//! ([`for_report`]).

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::{LinkDecl, LinkParamKind, MAX_LINK_PARAMS, valid_link_name};
use starorg_plugin_api::wasm::{LinkValue, Opaque};

use crate::contract::plugin_links::{
    Found, PluginLinkAnswer, PluginLinkAnswered, PluginLinkHost, PluginLinkPending, PluginLinkValue,
};
use crate::contract::types::{AppError, CmdResult, ErrorCode, LogLevel};
use crate::deeplink::{MAX_LINK, PENDING_TTL, SCHEME};
use crate::fleetlink::{decode, is_blank_filler};
use crate::openlink::{has_host, is_hidden_format};

/// The link's host.
pub const HOST: &str = "plugin";
/// Plugin links in any minute; more are dropped without a look, whoever they are for.
pub const PER_MINUTE: usize = 6;
/// The same for any [`LONG`].
pub const PER_LONG: usize = 15;
const MINUTE: Duration = Duration::from_secs(60);
const LONG: Duration = Duration::from_secs(10 * 60);

/// How every Activity line about a plugin link begins, and nothing else in Activity.
const LINE: &str = "Plugin link: ";
/// The same for a press on a button of a plugin's page.
const PRESS: &str = "Plugin button: ";

/// A line of Activity as the diagnostics report has it: of a plugin link or button only that there
/// was one. The names in it are the package's words.
pub fn for_report(line: &str) -> &str {
    let ours = [LINE, PRESS].into_iter().find(|p| line.starts_with(p));
    ours.map_or(line, |p| p.trim_end_matches(": "))
}

/// The user pressed the button `name` of `plugin`.
pub fn press_line(plugin: &str, name: &str) -> String {
    format!("{PRESS}you pressed {name} of \"{plugin}\"")
}

/// A link that [`parse`] refused, before the window came forward or a plugin was looked for.
pub fn refused_line(raw: &str, why: LinkRefusal) -> Line {
    let (len, why) = (raw.len(), why.reason());
    let line = format!("{LINE}one was ignored ({len} characters): {why}");
    (LogLevel::Warn, line)
}

/// The checked values of a link, by parameter.
pub type Values = BTreeMap<String, Opaque<LinkValue>>;

/// Why a link was refused, for the Activity line; none carries a part of the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    TooLong,
    /// Another scheme, host, path or spelling, or a port, user, password or fragment.
    NotAPluginLink,
    /// A part without a name or a value, too many of them, or one twice.
    Parts,
    /// A percent escape that is none, or bytes that are no UTF-8.
    BadEncoding,
    BadCharacters,
    /// The package declares no link of this name.
    NoSuchLink,
    UnknownPart,
    MissingPart,
    /// A value of another type, or outside its limits.
    BadValue,
}

impl LinkRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            LinkRefusal::TooLong => "it is too long",
            LinkRefusal::NotAPluginLink => "it is not written as a StarOrg Codex plugin link",
            LinkRefusal::Parts => "its values are not written as name=value, each name once",
            LinkRefusal::BadEncoding => "it is not encoded correctly",
            LinkRefusal::BadCharacters => "a value has control or invisible characters",
            LinkRefusal::NoSuchLink => "the plugin has no such link",
            LinkRefusal::UnknownPart => "it has a value the plugin does not take",
            LinkRefusal::MissingPart => "a value the plugin needs is missing",
            LinkRefusal::BadValue => "a value is not one the plugin takes",
        }
    }
}

/// Whether `raw` asks for this host, also with a port or a user, or written in a way only a URL
/// parser reads as this host. The same for a link and for its URL parser's form. Only routing:
/// [`parse`] checks the rest.
pub fn is_plugin_link(raw: &str) -> bool {
    has_host(raw, HOST)
        || tauri::Url::parse(raw.trim()).is_ok_and(|u| {
            u.scheme() == SCHEME && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(HOST))
        })
}

/// A link in the right form, for a plugin nobody has looked for yet. No `Debug`: it is what
/// somebody else wrote.
pub struct ReadLink {
    pub plugin: PluginId,
    pub name: String,
    /// Decoded, in the link's order, each name once.
    values: Vec<(String, String)>,
}

/// Reads a plugin link from the text as it was sent. One spelling is right: the scheme, the host,
/// the id and the names in lower case, nothing encoded in front of the `?`.
pub fn parse(raw: &str) -> Result<ReadLink, LinkRefusal> {
    if raw.len() > MAX_LINK {
        return Err(LinkRefusal::TooLong);
    }
    if !raw.bytes().all(|b| b.is_ascii_graphic()) || raw.contains('#') {
        return Err(LinkRefusal::NotAPluginLink);
    }
    let rest = raw
        .strip_prefix(SCHEME)
        .and_then(|r| r.strip_prefix("://"))
        .and_then(|r| r.strip_prefix(HOST))
        .and_then(|r| r.strip_prefix('/'))
        .ok_or(LinkRefusal::NotAPluginLink)?;
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let (id, name) = path.split_once('/').ok_or(LinkRefusal::NotAPluginLink)?;
    let plugin = PluginId::parse(id).map_err(|_| LinkRefusal::NotAPluginLink)?;
    if !valid_link_name(name) {
        return Err(LinkRefusal::NotAPluginLink);
    }
    let mut values: Vec<(String, String)> = Vec::new();
    for part in query.into_iter().flat_map(|q| q.split('&')) {
        let (key, value) = part.split_once('=').ok_or(LinkRefusal::Parts)?;
        if !valid_link_name(key)
            || values.len() == MAX_LINK_PARAMS
            || values.iter().any(|(k, _)| k == key)
        {
            return Err(LinkRefusal::Parts);
        }
        // A space is `+` or `%20`, as in every link a browser or a form makes.
        let value = decode(&value.replace('+', " ")).ok_or(LinkRefusal::BadEncoding)?;
        let bad = |c: char| c.is_control() || is_hidden_format(c) || is_blank_filler(c);
        if value.chars().any(bad) {
            return Err(LinkRefusal::BadCharacters);
        }
        values.push((key.to_string(), value));
    }
    Ok(ReadLink {
        plugin,
        name: name.to_string(),
        values,
    })
}

/// `-12.5`: no plus, no exponent, no leading zero, at most 16 digits and 6 behind the point.
fn number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = match digits.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (digits, None),
    };
    let all = |s: &str, max| (1..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let ok = all(whole, 16)
        && (whole == "0" || !whole.starts_with('0'))
        && part.is_none_or(|p| all(p, 6));
    // Never "minus zero".
    ok.then(|| text.parse::<f64>().ok().map(|n| n + 0.0))?
}

fn value(kind: &LinkParamKind, text: &str) -> Option<LinkValue> {
    match kind {
        LinkParamKind::Text { max_chars } => {
            let ok = !text.is_empty()
                && text.trim() == text
                && text.chars().count() <= usize::from(*max_chars);
            ok.then(|| LinkValue::Text(text.into()))
        }
        LinkParamKind::Number { min, max } => number(text)
            .filter(|n| (*min..=*max).contains(n))
            .map(LinkValue::Number),
        LinkParamKind::Bool => match text {
            "true" => Some(LinkValue::Bool(true)),
            "false" => Some(LinkValue::Bool(false)),
            _ => None,
        },
        LinkParamKind::Choice { choices } => {
            (choices.iter().any(|c| c == text)).then(|| LinkValue::Text(text.into()))
        }
    }
}

/// Holds a link to the links a package declares.
pub fn check<'a>(
    link: &ReadLink,
    declared: &'a [LinkDecl],
) -> Result<(&'a LinkDecl, Values), LinkRefusal> {
    let decl = declared.iter().find(|d| d.name == link.name);
    let decl = decl.ok_or(LinkRefusal::NoSuchLink)?;
    let mut out = Values::new();
    for (key, text) in &link.values {
        let param = decl.params.iter().find(|p| p.name == *key);
        let param = param.ok_or(LinkRefusal::UnknownPart)?;
        let v = value(&param.kind, text).ok_or(LinkRefusal::BadValue)?;
        out.insert(key.clone(), Opaque(v));
    }
    if (decl.params.iter()).any(|p| p.required && !out.contains_key(&p.name)) {
        return Err(LinkRefusal::MissingPart);
    }
    Ok((decl, out))
}

/// In the package's order: the link's own order and its lengths are up to whoever wrote it.
fn shown(decl: &LinkDecl, values: &Values) -> Vec<PluginLinkValue> {
    let text = |v: &LinkValue| match v {
        LinkValue::Bool(true) => "yes".into(),
        LinkValue::Bool(false) => "no".into(),
        LinkValue::Number(n) => n.to_string(),
        LinkValue::Text(t) => t.clone(),
    };
    let one = |name: &String| {
        values.get(name).map(|v| PluginLinkValue {
            name: name.clone(),
            text: text(&v.0),
        })
    };
    decl.params.iter().filter_map(|p| one(&p.name)).collect()
}

// ---------------------------------------------------------------------------------------
// The question
// ---------------------------------------------------------------------------------------

/// What a yes does.
#[derive(Clone)]
struct Ask {
    slot: String,
    /// The fixed name of its row, for Activity.
    plugin: String,
    /// The package file the link was checked against. After an update a yes does nothing.
    file: [u8; 32],
    link: LinkDecl,
    values: Values,
}

struct Waiting {
    at: Instant,
    shown: PluginLinkPending,
    ask: Option<Ask>,
    /// The user's answer is being carried out: the place is taken, and the question is not shown
    /// again.
    answering: bool,
}

impl Waiting {
    fn is_question(&self, now: Instant) -> bool {
        self.answering
            || self.shown.ticket().is_some() && now.saturating_duration_since(self.at) < PENDING_TTL
    }
}

#[derive(Default)]
struct Desk {
    /// Of the last [`LONG`], oldest first.
    arrivals: VecDeque<Instant>,
    /// The Activity line about too many was written since the last link that was looked at.
    said: bool,
    /// A link is being looked at.
    busy: bool,
    tickets: u64,
    waiting: Option<Waiting>,
}

/// The one place where plugin links wait. In the app's state, so that the page can fetch what came
/// before it was loaded.
#[derive(Clone, Default)]
pub struct LinkDesk(Arc<Mutex<Desk>>);

/// How a link is counted, before anything else is done with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The link is read, and the window comes forward if it reads.
    Counted,
    /// Too many: nothing happens. `say`: this is the first one, which gets an Activity line.
    Over { say: bool },
}

pub const OVER_LINE: &str = "Plugin link: too many came; the rest are ignored for a while";

/// A line for Activity.
pub type Line = (LogLevel, String);

impl LinkDesk {
    fn lock(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn arrives(&self, now: Instant) -> Arrival {
        let mut d = self.lock();
        let within = |t: &Instant, long| now.saturating_duration_since(*t) < long;
        d.arrivals.retain(|t| within(t, LONG));
        let lately = d.arrivals.iter().filter(|t| within(t, MINUTE)).count();
        if lately < PER_MINUTE && d.arrivals.len() < PER_LONG {
            d.arrivals.push_back(now);
            d.said = false;
            return Arrival::Counted;
        }
        Arrival::Over {
            say: !std::mem::replace(&mut d.said, true),
        }
    }

    /// Looks at a counted link. The page fetches what it leaves with [`Self::pending`]. Can take
    /// a while: the package is read from the disk.
    pub fn receive(
        &self,
        link: &ReadLink,
        host: Option<&dyn PluginLinkHost>,
        now: Instant,
    ) -> Line {
        let ticket = {
            let mut d = self.lock();
            if d.busy || d.waiting.as_ref().is_some_and(|w| w.is_question(now)) {
                let why = format!("{LINE}one was ignored: another one waits for your answer");
                return (LogLevel::Warn, why);
            }
            d.busy = true;
            d.tickets += 1;
            d.tickets
        };
        let seen = std::panic::AssertUnwindSafe(|| look(link, host, ticket));
        let (line, shown, ask) = std::panic::catch_unwind(seen).unwrap_or_else(|_| {
            let line = (LogLevel::Warn, UNKNOWN_LINE.into());
            (line, PluginLinkPending::Ignored, None)
        });
        let mut d = self.lock();
        d.busy = false;
        d.waiting = Some(Waiting {
            at: now,
            shown,
            ask,
            answering: false,
        });
        line
    }

    /// What the window has to show. A question stays until it is answered or too old; the rest is
    /// told once.
    pub fn pending(&self, now: Instant) -> Option<PluginLinkPending> {
        let mut d = self.lock();
        let w = d.waiting.as_ref().filter(|w| !w.answering)?;
        let shown = w.shown.clone();
        if w.is_question(now) {
            return Some(shown);
        }
        let fresh = now.saturating_duration_since(w.at) < PENDING_TTL;
        d.waiting = None;
        fresh.then_some(shown)
    }

    /// The user's answer. `host` checks everything once more: the plugin may have been switched
    /// off or changed since.
    pub fn answer(
        &self,
        ticket: u64,
        answer: PluginLinkAnswer,
        host: Option<&dyn PluginLinkHost>,
        now: Instant,
    ) -> CmdResult<(PluginLinkAnswered, Option<Line>)> {
        let over = || AppError::new(ErrorCode::Invalid, "This link is over. Nothing was done.");
        let ask = {
            let mut d = self.lock();
            let mine = |w: &&mut Waiting| w.shown.ticket() == Some(ticket) && !w.answering;
            let w = d.waiting.as_mut().filter(mine).ok_or_else(over)?;
            if !w.is_question(now) {
                d.waiting = None;
                return Err(over());
            }
            w.answering = true;
            w.ask.clone()
        };
        // The entry keeps its place until this is dropped, also by a panic below.
        let mut place = Place {
            desk: self,
            over: true,
        };
        let none = PluginLinkAnswered { page: None };
        let Some(ask) = ask else {
            return Ok((none, None));
        };
        let (plugin, link) = (&ask.plugin, &ask.link.name);
        if answer == PluginLinkAnswer::Cancel {
            let line = format!("{LINE}you turned down {link} for \"{plugin}\"");
            return Ok((none, Some((LogLevel::Info, line))));
        }
        match carry_out(&ask, answer, host) {
            Ok(done) => {
                let line = match done.page {
                    Some(_) => page_line(plugin, link),
                    None => format!("{LINE}\"{plugin}\" got {link}"),
                };
                Ok((done, Some((LogLevel::Info, line))))
            }
            Err(e) => {
                // Still there for another try.
                place.over = false;
                Err(e)
            }
        }
    }
}

/// The question whose answer is being carried out.
struct Place<'a> {
    desk: &'a LinkDesk,
    /// It is answered, and goes; else it waits on.
    over: bool,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut d = self.desk.lock();
        if self.over {
            d.waiting = None;
        } else if let Some(w) = d.waiting.as_mut() {
            w.answering = false;
        }
    }
}

fn carry_out(
    ask: &Ask,
    answer: PluginLinkAnswer,
    host: Option<&dyn PluginLinkHost>,
) -> CmdResult<PluginLinkAnswered> {
    let host = host.ok_or_else(crate::contract::plugin_packages::not_available)?;
    let name = &ask.link.name;
    let always = answer == PluginLinkAnswer::Always;
    if !ask.link.opens_page {
        if always {
            let why = "This link is asked about every time.";
            return Err(AppError::new(ErrorCode::Invalid, why));
        }
        host.hand(&ask.slot, ask.file, name, ask.values.clone())?;
        return Ok(PluginLinkAnswered { page: None });
    }
    match always {
        true => host.allow_always(&ask.slot, ask.file, name)?,
        false => host.is_still(&ask.slot, ask.file)?,
    }
    Ok(PluginLinkAnswered {
        page: Some(ask.slot.clone()),
    })
}

fn page_line(plugin: &str, link: &str) -> String {
    format!("{LINE}opened the page of \"{plugin}\" for {link}")
}

/// The same for an id nobody has, a built-in's, and a plugin that takes no links.
pub const UNKNOWN_LINE: &str =
    "Plugin link: one for a plugin that is not here, or takes no links, was ignored";

fn look(
    link: &ReadLink,
    host: Option<&dyn PluginLinkHost>,
    ticket: u64,
) -> (Line, PluginLinkPending, Option<Ask>) {
    let ignored = |line: String| {
        let line = (LogLevel::Warn, line);
        (line, PluginLinkPending::Ignored, None)
    };
    let found = match host.map_or(Found::Unknown, |h| h.find(&link.plugin)) {
        Found::Unknown => return ignored(UNKNOWN_LINE.into()),
        Found::Off { slot, name, who } => {
            let line = format!("{LINE}one for \"{name}\" was ignored: it is off or cannot run");
            let shown = PluginLinkPending::Off {
                ticket,
                id: slot,
                plugin: who.shown,
                maker: who.maker,
                own_id: who.own_id,
            };
            return ((LogLevel::Warn, line), shown, None);
        }
        Found::On(found) => found,
    };
    let (decl, values) = match check(link, &found.links) {
        Ok(ok) => ok,
        Err(why) => {
            let (name, why) = (&found.name, why.reason());
            return ignored(format!("{LINE}one for \"{name}\" was ignored: {why}"));
        }
    };
    if decl.opens_page && found.always.contains(&decl.name) {
        let line = page_line(&found.name, &decl.name);
        let shown = PluginLinkPending::Page { id: found.slot };
        return ((LogLevel::Info, line), shown, None);
    }
    let line = format!(
        "{LINE}{} for \"{}\" waits for your answer",
        decl.name, found.name
    );
    let shown = PluginLinkPending::Ask {
        ticket,
        id: found.slot.clone(),
        plugin: found.who.shown,
        maker: found.who.maker,
        own_id: found.who.own_id,
        link: decl.name.clone(),
        label: decl.label.clone(),
        values: shown(decl, &values),
        opens_page: decl.opens_page,
    };
    let ask = Ask {
        slot: found.slot,
        plugin: found.name,
        file: found.file,
        link: decl.clone(),
        values,
    };
    ((LogLevel::Info, line), shown, Some(ask))
}

#[cfg(test)]
#[path = "pluginlink_tests.rs"]
mod tests;
