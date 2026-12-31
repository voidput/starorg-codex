//! `[links.<name>]` and `[opens.<name>]` (plugin-sandbox spec 22.16): the links that may reach a
//! sandboxed plugin (`starorg-codex://plugin/<id>/<name>?key=value`), and the buttons on its page
//! that open a fixed web address or a screen of the app. The app checks and opens everything: a
//! plugin gets a link's checked values and never its text, and opens nothing itself.

use std::collections::BTreeMap;

use toml::de::DeTable;
use toml::{Table, Value};

use super::{
    ManifestError, Rule, allow_keys, check_host, check_line, err, is_plain_path, opt_array,
    opt_bool, opt_str, path, required_str, str_list, table, wrong_type,
};

/// Most `[links.<name>]` tables.
pub const MAX_LINKS: usize = 8;
/// Most parameters of one link.
pub const MAX_LINK_PARAMS: usize = 8;
/// Most `[opens.<name>]` tables.
pub const MAX_OPENS: usize = 8;
/// Longest name of a link, a parameter or an open.
pub const MAX_LINK_NAME: usize = 24;
/// Longest label, in characters.
pub const MAX_LINK_LABEL: usize = 60;
/// Longest text a `text` parameter may take, in characters.
pub const MAX_LINK_TEXT: u16 = 200;
/// Most choices of a `choice` parameter.
pub const MAX_LINK_CHOICES: usize = 16;
/// The bounds a `number` parameter may name: whole numbers up to here are exact.
pub const MAX_LINK_NUMBER: f64 = 9_007_199_254_740_992.0;

/// The app's own screens an open may name, and what the sidebar calls each: the ones a
/// `starorg-codex://open/` link has (a test of the app holds the two lists together).
pub const OPEN_SCREENS: [(&str, &str); 8] = [
    ("blueprints", "Blueprints"),
    ("mining", "Mining"),
    ("commodities", "Commodities"),
    ("loot", "Loot"),
    ("wikelo", "Wikelo"),
    ("shops", "Shops"),
    ("missions", "Missions & stats"),
    ("navigation", "Navigation"),
];

/// What a parameter of a link takes.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkParamKind {
    /// One line, at most `max_chars` characters.
    Text { max_chars: u16 },
    /// Finite, `min` to `max`.
    Number { min: f64, max: f64 },
    /// `true` or `false`.
    Bool,
    /// One of these.
    Choice { choices: Vec<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkParam {
    pub name: String,
    pub required: bool,
    pub kind: LinkParamKind,
}

/// One link the plugin takes.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkDecl {
    pub name: String,
    /// The package's own words, shown as such.
    pub label: String,
    /// It opens the plugin's page and nothing else: it has no parameter, and the plugin does not
    /// hear of it.
    pub opens_page: bool,
    /// In the order the manifest writes them, which is the order the app shows their values in.
    pub params: Vec<LinkParam>,
}

/// Where an open leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenTarget {
    /// `https://<host><path>`, always the same.
    Web { host: String, path: String },
    /// One of [`OPEN_SCREENS`].
    Screen(String),
}

/// One button on the plugin's page. Only the user's press opens it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDecl {
    pub name: String,
    /// The package's own words, shown as such.
    pub label: String,
    pub target: OpenTarget,
}

impl OpenTarget {
    /// Is this address one that `allowed` lets a package name? The same host, and the same path or
    /// one under it when that ends with '/'. A screen of the app needs no allowing.
    pub fn within(&self, allowed: &OpenTarget) -> bool {
        match (self, allowed) {
            (OpenTarget::Screen(_), _) => true,
            (OpenTarget::Web { .. }, OpenTarget::Screen(_)) => false,
            (OpenTarget::Web { host, path }, OpenTarget::Web { host: h, path: p }) => {
                host == h && (path == p || (p.ends_with('/') && path.starts_with(p.as_str())))
            }
        }
    }
}

/// The name of a link, a parameter or an open: a letter, then `a-z 0-9 _`, at most
/// [`MAX_LINK_NAME`].
pub fn valid_link_name(name: &str) -> bool {
    name.len() <= MAX_LINK_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn check_name(at: &str, name: &str, rule: Rule) -> Result<(), ManifestError> {
    if valid_link_name(name) {
        return Ok(());
    }
    Err(err(
        at,
        rule,
        format!("a name is a letter and then a-z, 0-9 and '_', at most {MAX_LINK_NAME}"),
    ))
}

/// Characters `char::is_alphanumeric` takes that draw nothing (the Hangul fillers), or look like a
/// quote.
fn no_letter(c: char) -> bool {
    matches!(
        c,
        '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}'
            // Modifier letters: primes, commas, apostrophes, small signs.
            | '\u{02B0}'
            ..='\u{02FF}'
            | '\u{0374}'
            | '\u{037A}'
            | '\u{07F4}'
            | '\u{07F5}'
            | '\u{A78B}'
            | '\u{A78C}'
            // Half-width voice marks.
            | '\u{FF9E}'
            | '\u{FF9F}'
    )
}

/// What a label is made of: letters and digits of any script, spaces, and a few signs.
fn in_a_label(c: char) -> bool {
    matches!(
        c,
        ' ' | '.' | ',' | '\'' | '(' | ')' | '-' | '/' | '&' | ':' | '!' | '?' | '+' | '%'
    ) || (c.is_alphanumeric() && !no_letter(c))
}

/// Only what a label may have, and no `''`. The words of a private plugin's options are held to it
/// too: the review shows them in quotes as well.
pub fn plain_label(text: &str) -> bool {
    text.chars().all(in_a_label) && !text.contains("''") && text.chars().any(char::is_alphanumeric)
}

/// A label stands in quotes beside the app's own words: nothing in it looks like the end of them,
/// draws nothing, or reorders text.
fn label(t: &Table, at: &str, rule: Rule) -> Result<String, ManifestError> {
    let text = required_str(t, at, "label")?;
    let key = path(at, "label");
    check_line(text, &key, rule, MAX_LINK_LABEL)?;
    if !text.chars().all(in_a_label) || text.contains("''") {
        return Err(err(
            key,
            rule,
            "may have letters, digits, spaces and . , ' ( ) - / & : ! ? + % only, and no two ' \
             in a row",
        ));
    }
    if !text.chars().any(char::is_alphanumeric) {
        return Err(err(key, rule, "needs a letter or a digit"));
    }
    Ok(text.to_string())
}

/// The tables under `key`, each with its dotted name. `on`: the capability. A manifest that has
/// the capability and no table is an app's own (a ceiling); the package reader refuses it.
fn tables<'a>(
    doc: &'a Table,
    key: &str,
    on: bool,
    rule: Rule,
    max: usize,
) -> Result<Vec<(&'a str, String, &'a Table)>, ManifestError> {
    let Some(t) = table(doc, "", key)? else {
        return Ok(Vec::new());
    };
    if !on {
        let why = format!("needs capabilities.{key} = true");
        return Err(err(key, rule, why));
    }
    if t.len() > max {
        return Err(err(key, rule, format!("has {}; at most {max}", t.len())));
    }
    let mut out = Vec::with_capacity(t.len());
    for (name, v) in t {
        let at = path(key, name);
        check_name(&at, name, rule)?;
        let Value::Table(f) = v else {
            return Err(wrong_type(at, "a table", v));
        };
        out.push((name.as_str(), at, f));
    }
    out.sort_by_key(|(name, ..)| *name);
    Ok(out)
}

/// Where each parameter of each link stands in the manifest's text: a [`Table`] is sorted by name.
fn param_places(text: &str) -> BTreeMap<(String, String), usize> {
    fn sub<'a, 'i>(t: &'a DeTable<'i>, key: &str) -> Option<&'a DeTable<'i>> {
        let (_, v) = t.iter().find(|(k, _)| k.get_ref().as_ref() == key)?;
        v.get_ref().as_table()
    }
    let mut out = BTreeMap::new();
    let Ok(doc) = DeTable::parse(text) else {
        return out;
    };
    for (link, v) in sub(doc.get_ref(), "links").into_iter().flatten() {
        let params = v.get_ref().as_table().and_then(|t| sub(t, "params"));
        for (param, _) in params.into_iter().flatten() {
            let names = (link.get_ref().to_string(), param.get_ref().to_string());
            out.insert(names, param.span().start);
        }
    }
    out
}

/// `text`: what `doc` was read from.
pub(super) fn parse_links(
    doc: &Table,
    text: &str,
    on: bool,
) -> Result<Vec<LinkDecl>, ManifestError> {
    let mut out = Vec::new();
    let places = match doc.contains_key("links") {
        true => param_places(text),
        false => BTreeMap::new(),
    };
    for (name, at, t) in tables(doc, "links", on, Rule::Links, MAX_LINKS)? {
        allow_keys(t, &at, &["label", "opens_page", "params"])?;
        let label = label(t, &at, Rule::Links)?;
        let opens_page = opt_bool(t, &at, "opens_page")?.unwrap_or(false);
        let params = match table(t, &at, "params")? {
            None => Vec::new(),
            Some(p) => {
                let mut params = parse_params(p, &path(&at, "params"))?;
                params.sort_by_key(|p| places.get(&(name.to_string(), p.name.clone())));
                params
            }
        };
        if opens_page && !params.is_empty() {
            return Err(err(
                path(&at, "params"),
                Rule::Links,
                "a link with opens_page = true only opens the page: it takes no parameter",
            ));
        }
        out.push(LinkDecl {
            name: name.to_string(),
            label,
            opens_page,
            params,
        });
    }
    Ok(out)
}

fn parse_params(t: &Table, at: &str) -> Result<Vec<LinkParam>, ManifestError> {
    if t.len() > MAX_LINK_PARAMS {
        let why = format!("has {}; at most {MAX_LINK_PARAMS}", t.len());
        return Err(err(at, Rule::Links, why));
    }
    let mut out = Vec::with_capacity(t.len());
    for (name, v) in t {
        let at = path(at, name);
        check_name(&at, name, Rule::Links)?;
        let Value::Table(f) = v else {
            return Err(wrong_type(at, "a table", v));
        };
        out.push(LinkParam {
            name: name.clone(),
            required: opt_bool(f, &at, "required")?.unwrap_or(false),
            kind: param_kind(f, &at)?,
        });
    }
    Ok(out)
}

fn param_kind(f: &Table, at: &str) -> Result<LinkParamKind, ManifestError> {
    Ok(match required_str(f, at, "type")? {
        "bool" => {
            allow_keys(f, at, &["type", "required"])?;
            LinkParamKind::Bool
        }
        "text" => {
            allow_keys(f, at, &["type", "required", "max_length"])?;
            let max_chars = match f.get("max_length") {
                None => MAX_LINK_TEXT,
                Some(Value::Integer(n)) => u16::try_from(*n)
                    .ok()
                    .filter(|n| (1..=MAX_LINK_TEXT).contains(n))
                    .ok_or_else(|| {
                        let why = format!("must be 1 to {MAX_LINK_TEXT}");
                        err(path(at, "max_length"), Rule::Links, why)
                    })?,
                Some(v) => return Err(wrong_type(path(at, "max_length"), "a whole number", v)),
            };
            LinkParamKind::Text { max_chars }
        }
        "number" => {
            allow_keys(f, at, &["type", "required", "min", "max"])?;
            let (min, max) = (bound(f, at, "min")?, bound(f, at, "max")?);
            if min >= max {
                return Err(err(path(at, "max"), Rule::Links, "must be above `min`"));
            }
            LinkParamKind::Number { min, max }
        }
        "choice" => {
            allow_keys(f, at, &["type", "required", "choices"])?;
            let key = path(at, "choices");
            if opt_array(f, at, "choices")?.is_none() {
                return Err(err(key, Rule::Missing, "this key is required"));
            }
            let choices = str_list(f, at, "choices", Rule::Links)?.unwrap_or_default();
            let ok = |c: &&str| {
                (1..=MAX_LINK_NAME).contains(&c.len())
                    && c.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            };
            if !(1..=MAX_LINK_CHOICES).contains(&choices.len()) || !choices.iter().all(ok) {
                let why = format!(
                    "1 to {MAX_LINK_CHOICES} choices, each 1 to {MAX_LINK_NAME} letters, digits, '-' and '_'"
                );
                return Err(err(key, Rule::Links, why));
            }
            LinkParamKind::Choice {
                choices: choices.into_iter().map(str::to_string).collect(),
            }
        }
        _ => {
            return Err(err(
                path(at, "type"),
                Rule::Links,
                "is not one of text, number, bool or choice",
            ));
        }
    })
}

fn bound(f: &Table, at: &str, key: &str) -> Result<f64, ManifestError> {
    let n = match f.get(key) {
        None => return Err(err(path(at, key), Rule::Missing, "this key is required")),
        #[allow(clippy::cast_precision_loss)] // Out of the bounds below where it is not exact.
        Some(Value::Integer(n)) => *n as f64,
        Some(Value::Float(n)) => *n,
        Some(v) => return Err(wrong_type(path(at, key), "a number", v)),
    };
    if !(-MAX_LINK_NUMBER..=MAX_LINK_NUMBER).contains(&n) {
        return Err(err(path(at, key), Rule::Links, "is too large"));
    }
    Ok(n)
}

pub(super) fn parse_opens(doc: &Table, on: bool) -> Result<Vec<OpenDecl>, ManifestError> {
    let mut out = Vec::new();
    for (name, at, t) in tables(doc, "opens", on, Rule::Opens, MAX_OPENS)? {
        allow_keys(t, &at, &["label", "url", "screen"])?;
        let label = label(t, &at, Rule::Opens)?;
        let target = match (opt_str(t, &at, "url")?, opt_str(t, &at, "screen")?) {
            (Some(url), None) => web(url).map_err(|why| err(path(&at, "url"), Rule::Opens, why))?,
            (None, Some(s)) if OPEN_SCREENS.iter().any(|(name, _)| *name == s) => {
                OpenTarget::Screen(s.to_string())
            }
            (None, Some(_)) => {
                let names = OPEN_SCREENS.map(|(name, _)| name).join(", ");
                let why = format!("is not one of {names}");
                return Err(err(path(&at, "screen"), Rule::Opens, why));
            }
            _ => return Err(err(at, Rule::Opens, "needs either `url` or `screen`")),
        };
        out.push(OpenDecl {
            name: name.to_string(),
            label,
            target,
        });
    }
    Ok(out)
}

/// `https://<host>/<path>`: a host as `net` takes one, and a path that means the same everywhere.
fn web(url: &str) -> Result<OpenTarget, String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or("must start with https://")?;
    let (host, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, "/"),
    };
    check_host(host)?;
    if !is_plain_path(path) || path.contains('`') {
        return Err(
            "has a path with '%', '?', '#', ';', '\\', '\"', '//' or '..', or a too long one"
                .into(),
        );
    }
    Ok(OpenTarget::Web {
        host: host.to_string(),
        path: path.to_string(),
    })
}
