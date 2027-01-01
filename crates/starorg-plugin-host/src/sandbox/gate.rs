//! Which grant each action and each event needs. The runner asks this before a service sees an
//! action, the sink before an event is queued. Exhaustive on purpose: a new action or event
//! does not compile until it has a line here.

use starorg_plugin_api::wasm::{Action, EventKind, LogLevel};

use super::grants::Granted;

/// What must be granted. Any one of the listed grants is enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Every plugin may.
    Nothing,
    /// One of these: a kind, and its value where one value is meant.
    AnyOf(&'static [(&'static str, Option<&'static str>)]),
    /// The runner's own events (`start`, `stop`, `timer`): no service may send one.
    RunnerOnly,
}

/// The exchange of a sign-in at a host the package names; the service holds it to that host's own
/// grant.
const POST: Need = SIGN_IN;
const SIGN_IN: Need = Need::AnyOf(&[("sign_in", None)]);
const TOKEN: Need = Need::AnyOf(&[("secrets", Some("token"))]);
const NET: Need = Need::AnyOf(&[("net", None), ("user_server", None)]);
const STORAGE: Need = Need::AnyOf(&[("storage", None)]);
const DATA: Need = Need::AnyOf(&[("data", None)]);
const VALUES: Need = Need::AnyOf(&[("values", None)]);
const LINKS: Need = Need::AnyOf(&[("links", None)]);

pub fn action(a: &Action) -> Need {
    match a {
        Action::HttpPost { .. } => POST,
        Action::SignInOpen { .. } => SIGN_IN,
        Action::SecretSet { .. } | Action::SecretDelete { .. } => TOKEN,
        Action::TimerSet { .. } | Action::TimerClear { .. } | Action::Status(_) => Need::Nothing,
        Action::NetRequest { .. } => NET,
        Action::StoreSet { .. }
        | Action::StoreDelete { .. }
        | Action::StoreGet { .. }
        | Action::StoreList { .. } => STORAGE,
        Action::Sql { .. } | Action::SqlBatch { .. } | Action::SqlMigrate { .. } => DATA,
        Action::ValueSet { .. } => VALUES,
    }
}

pub fn event(e: &EventKind) -> Need {
    match e {
        EventKind::Start { .. } | EventKind::Stop { .. } | EventKind::Timer { .. } => {
            Need::RunnerOnly
        }
        // The answer to the exchange of a sign-in, whose host is one of `net`, or to a request.
        EventKind::Http { .. } | EventKind::HttpFailed { .. } => NET,
        EventKind::SignIn { .. } | EventKind::SignInResult { .. } => SIGN_IN,
        EventKind::LogEvents { .. } | EventKind::Game { .. } => Need::AnyOf(&[("log", None)]),
        // By level: `raw` lines need `log:raw` itself.
        EventKind::LogLines {
            level: LogLevel::Redacted,
            ..
        } => Need::AnyOf(&[("log", Some("redacted")), ("log", Some("raw"))]),
        EventKind::LogLines {
            level: LogLevel::Raw,
            ..
        } => Need::AnyOf(&[("log", Some("raw"))]),
        EventKind::StoreValue { .. }
        | EventKind::StoreKeys { .. }
        | EventKind::StoreFailed { .. } => STORAGE,
        EventKind::SqlRows { .. } | EventKind::SqlDone { .. } | EventKind::SqlFailed { .. } => DATA,
        EventKind::Link { .. } => LINKS,
    }
}

impl Granted {
    pub fn meets(&self, need: Need) -> bool {
        match need {
            Need::Nothing => true,
            Need::AnyOf(any) => any.iter().any(|(name, value)| match value {
                Some(v) => self.has_value(name, v),
                None => self.has(name),
            }),
            Need::RunnerOnly => false,
        }
    }
}
