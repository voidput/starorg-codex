//! The grants a plugin holds and has on, parsed from the strings of `installed.toml`.
//!
//! One table says which names exist, what their values look like and whether a name may stand
//! more than once. A name that is not in it, or that no version of the app serves yet, is
//! refused by name ([`GrantError::NotYet`]) or as unknown: the plugin does not start.

use std::fmt;

pub use starorg_plugin_api::LogGrant;
use starorg_plugin_api::manifest::net_entry;
pub use starorg_plugin_api::manifest::{MAX_DATA, MAX_PLUGIN_MEMORY as MAX_MEMORY, MAX_VALUES};
use starorg_plugin_api::wasm::{MAX_GRANT, MAX_GRANTS};
use starorg_plugin_api::{
    ContentGrant, MAX_STORAGE, Manifest, SecretGrant, SharedGrant, UserOriginGrant,
};

/// Kinds that gate no action and no event: kept for the review of an update. What `opens` allows
/// is done by the app, at the user's press.
pub(crate) fn needs_no_service(name: &str) -> bool {
    matches!(name, "content" | "memory" | "opens")
}

/// Why a list of grants is refused. Names a grant's kind, never its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GrantError {
    /// More than 64 grants.
    #[error("too many grants")]
    TooMany,
    /// Longer than 400 characters.
    #[error("a grant is too long")]
    TooLong,
    /// No version of this app knows the name.
    #[error("a grant this app does not know")]
    Unknown,
    /// A name that is set aside for later: nothing in this app gives it to a sandboxed plugin.
    #[error("a grant this app cannot give yet: {0}")]
    NotYet(&'static str),
    #[error("a grant with a value that is not valid: {0}")]
    BadValue(&'static str),
    /// The same grant twice, or two values of a grant that has one.
    #[error("a grant given twice: {0}")]
    Twice(&'static str),
    /// Known, but none of the services this plugin runs with serves it.
    #[error("a grant this app cannot serve: {0}")]
    NoService(&'static str),
    /// The package's manifest does not ask for it.
    #[error("a grant the package does not ask for: {0}")]
    NotAsked(&'static str),
}

/// One `net` grant: an exact host, and the path prefix requests must stay under.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NetGrant<'a> {
    pub host: &'a str,
    /// Starts and ends with `/`. `None`: any path.
    pub prefix: Option<&'a str>,
}

impl fmt::Debug for NetGrant<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NetGrant(..)")
    }
}

impl<'a> NetGrant<'a> {
    fn parse(value: &'a str) -> Option<NetGrant<'a>> {
        net_entry(value).map(|(host, prefix)| NetGrant { host, prefix })
    }
}

/// A number as the host writes it: decimal, no sign, no leading zero, 1 to `max`.
fn number(text: &str, max: u64) -> Option<u64> {
    if text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| *n <= max)
}

fn storage_bytes(text: &str) -> Option<u64> {
    number(text, MAX_STORAGE)
}

fn content_ok(text: &str) -> bool {
    content_kinds(text).is_some()
}

/// `looks+mfds`: at least one kind, each once, in the host's order.
fn content_kinds(text: &str) -> Option<Vec<ContentGrant>> {
    let kinds: Option<Vec<_>> = text.split('+').map(ContentGrant::parse).collect();
    kinds.filter(|k| k.windows(2).all(|w| w[0] < w[1]))
}

enum Form {
    /// The bare name.
    Flag,
    /// `name:value`, one value a plugin.
    One(fn(&str) -> bool),
    /// `name:value`, any number of different values.
    Many(fn(&str) -> bool),
    /// Set aside; refused whatever its value is.
    Later,
}

const GRAMMAR: &[(&str, Form)] = &[
    ("log", Form::One(|v| LogGrant::parse(v).is_some())),
    ("net", Form::Many(|v| NetGrant::parse(v).is_some())),
    ("storage", Form::One(|v| storage_bytes(v).is_some())),
    (
        "shared",
        Form::Many(|v| SharedGrant::ALL.iter().any(|g| g.as_str() == v)),
    ),
    (
        "user_origin",
        Form::Many(|v| UserOriginGrant::ALL.iter().any(|g| g.as_str() == v)),
    ),
    ("sign_in", Form::Flag),
    (
        "secrets",
        Form::Many(|v| SecretGrant::ALL.iter().any(|g| g.as_str() == v)),
    ),
    ("team", Form::Flag),
    ("data", Form::One(|v| number(v, MAX_DATA).is_some())),
    (
        "values",
        Form::One(|v| number(v, MAX_VALUES.into()).is_some()),
    ),
    ("content", Form::One(content_ok)),
    ("memory", Form::One(|v| number(v, MAX_MEMORY).is_some())),
    ("links", Form::Flag),
    ("opens", Form::Flag),
    // Specified for S9d.
    ("net_ws", Form::Later),
    ("signals", Form::Later),
    // Manifest keys a package may not have today (spec 22.4.6 and section 5, rule 2).
    ("hid", Form::Later),
    ("publish", Form::Later),
    ("screen", Form::Later),
    ("frames", Form::Later),
    ("trusted", Form::Later),
    ("actions", Form::Later),
];

#[derive(Clone, PartialEq, Eq)]
struct Item {
    name: &'static str,
    text: String,
}

impl Item {
    fn value(&self) -> &str {
        self.text.get(self.name.len() + 1..).unwrap_or_default()
    }
}

/// The grants that are given and on: fixed for the life of an instance. `Debug` prints their
/// kinds only.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Granted(Vec<Item>);

impl fmt::Debug for Granted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}

impl Granted {
    /// Any one bad grant refuses the whole list.
    pub fn parse<S: AsRef<str>>(grants: &[S]) -> Result<Granted, GrantError> {
        if grants.len() > MAX_GRANTS {
            return Err(GrantError::TooMany);
        }
        let mut out: Vec<Item> = Vec::with_capacity(grants.len());
        for text in grants {
            let text = text.as_ref();
            if text.len() > MAX_GRANT {
                return Err(GrantError::TooLong);
            }
            let (name, value) = match text.split_once(':') {
                Some((name, value)) => (name, Some(value)),
                None => (text, None),
            };
            let (name, form) = GRAMMAR
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(n, form)| (*n, form))
                .ok_or(GrantError::Unknown)?;
            let (fits, single) = match (form, value) {
                (Form::Later, _) => return Err(GrantError::NotYet(name)),
                (Form::Flag, None) => (true, true),
                (Form::One(ok), Some(v)) => (ok(v), true),
                (Form::Many(ok), Some(v)) => (ok(v), false),
                _ => (false, false),
            };
            if !fits {
                return Err(GrantError::BadValue(name));
            }
            if out
                .iter()
                .any(|i| i.name == name && (single || i.text == text))
            {
                return Err(GrantError::Twice(name));
            }
            out.push(Item {
                name,
                text: text.to_string(),
            });
        }
        out.sort_by(|a, b| a.text.cmp(&b.text));
        Ok(Granted(out))
    }

    /// The kinds of grant, one entry per grant.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.0.iter().map(|i| i.name)
    }

    /// As `installed.toml` writes them, sorted: `start`'s `grants`.
    pub fn to_strings(&self) -> Vec<String> {
        self.0.iter().map(|i| i.text.clone()).collect()
    }

    /// Any grant of this kind.
    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|i| i.name == name)
    }

    /// Exactly `name:value`.
    pub fn has_value(&self, name: &str, value: &str) -> bool {
        self.values(name).any(|v| v == value)
    }

    fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.0
            .iter()
            .filter(move |i| i.name == name)
            .map(Item::value)
    }

    pub fn log(&self) -> Option<LogGrant> {
        self.values("log").next().and_then(LogGrant::parse)
    }

    pub fn net(&self) -> impl Iterator<Item = NetGrant<'_>> {
        self.values("net").filter_map(NetGrant::parse)
    }

    /// Bytes of its own storage.
    pub fn storage(&self) -> Option<u64> {
        self.values("storage").next().and_then(storage_bytes)
    }

    /// Bytes its database was asked with. The limit in force is the user's
    /// ([`crate::installed::InstalledEntry::data_limit`]).
    pub fn data(&self) -> Option<u64> {
        self.values("data").next().and_then(|v| number(v, MAX_DATA))
    }

    /// How many live values of its own.
    pub fn value_count(&self) -> Option<u64> {
        let mut v = self.values("values");
        v.next().and_then(|v| number(v, MAX_VALUES.into()))
    }

    /// The kinds of cockpit content; empty: none.
    pub fn content(&self) -> Vec<ContentGrant> {
        let mut v = self.values("content");
        v.next().and_then(content_kinds).unwrap_or_default()
    }

    /// Bytes of memory asked for by name.
    pub fn memory(&self) -> Option<u64> {
        let mut v = self.values("memory");
        v.next().and_then(|v| number(v, MAX_MEMORY))
    }

    /// Does it get anything about the player (spec 22.4.5)?
    pub fn has_player_data(&self) -> bool {
        self.has("log")
            || self.has("shared")
            || self.has("team")
            || self.values("signals").any(|v| v.starts_with("identity."))
    }

    /// Player data and a way off this PC together: what the louder line and its dialog are for.
    pub fn can_leak(&self) -> bool {
        self.has_player_data() && self.has_way_out()
    }

    /// Can it send anything off this PC (spec 22.4.5)? Decides whether "list too old" stops it.
    pub fn has_way_out(&self) -> bool {
        ["net", "net_ws", "user_origin"].iter().any(|n| self.has(n))
    }

    /// The grants a manifest asks for, in the strings `installed.toml` holds.
    pub fn asked(manifest: &Manifest) -> Vec<String> {
        let c = &manifest.capabilities;
        let mut out: Vec<String> = c.net.iter().map(|n| format!("net:{n}")).collect();
        out.extend(c.log.map(|l| format!("log:{}", l.as_str())));
        out.extend(c.storage.map(|bytes| format!("storage:{bytes}")));
        out.extend(c.shared.iter().map(|g| format!("shared:{}", g.as_str())));
        let origins = c.user_origin.iter();
        out.extend(origins.map(|g| format!("user_origin:{}", g.as_str())));
        out.extend(c.secrets.iter().map(|g| format!("secrets:{}", g.as_str())));
        for (name, on) in [
            ("sign_in", c.sign_in),
            ("team", c.team),
            ("links", c.links),
            ("opens", c.opens),
        ] {
            out.extend(on.then(|| name.to_string()));
        }
        out.extend(c.data.map(|bytes| format!("data:{bytes}")));
        out.extend(c.values.map(|n| format!("values:{n}")));
        if !c.content.is_empty() {
            let kinds: Vec<&str> = c.content.iter().map(|k| k.as_str()).collect();
            out.push(format!("content:{}", kinds.join("+")));
        }
        out.extend(c.memory.map(|bytes| format!("memory:{bytes}")));
        out
    }

    /// Every grant is one the package's manifest asks for, so a list that says more than the
    /// package (an edited file) starts nothing. A `log` level below the one asked for is the
    /// user's choice.
    pub fn asked_by(&self, manifest: &Manifest) -> Result<(), GrantError> {
        let c = &manifest.capabilities;
        for i in &self.0 {
            let v = i.value();
            let asked = match i.name {
                "log" => c.log >= LogGrant::parse(v),
                "net" => c.net.iter().any(|h| h == v),
                "storage" => c.storage >= storage_bytes(v),
                "shared" => c.shared.iter().any(|g| g.as_str() == v),
                "user_origin" => c.user_origin.iter().any(|g| g.as_str() == v),
                "sign_in" => c.sign_in,
                "secrets" => c.secrets.iter().any(|g| g.as_str() == v),
                "team" => c.team,
                "links" => c.links,
                "opens" => c.opens,
                "data" => c.data >= number(v, MAX_DATA),
                "values" => c.values.map(u64::from) >= number(v, MAX_VALUES.into()),
                "content" => content_kinds(v).is_some_and(|k| k == c.content),
                "memory" => c.memory >= number(v, MAX_MEMORY),
                _ => false,
            };
            if !asked {
                return Err(GrantError::NotAsked(i.name));
            }
        }
        Ok(())
    }
}
