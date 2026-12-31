//! `[values.<name>]`: the live values a sandboxed plugin declares (plugin-sandbox spec 22.11).
//! They are not signals: no name here is, or can become, a signal of the catalogue.

use starorg_signals::Unit;
use toml::{Table, Value};

use super::{
    ManifestError, Rule, allow_keys, err, opt_str, path, required_str, str_list, wrong_type,
};

/// Longest name of a value.
pub const MAX_VALUE_NAME: usize = 24;
/// Most keys of a `state` value.
pub const MAX_VALUE_KEYS: usize = 8;
/// Longest key of a `state` value.
pub const MAX_VALUE_KEY: usize = 16;
/// Longest text of a `text` value, in characters.
pub const MAX_VALUE_CHARS: u16 = 48;
/// Longest `stale_after`, in seconds: a day.
pub const MAX_STALE_AFTER: u32 = 86_400;

/// What a value is. A closed list: alerts, pulses, times and ratio lists mean something in the
/// app that a plugin must not borrow.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueKind {
    Bool,
    /// Finite, `min` to `max`.
    Number {
        unit: Unit,
        min: f64,
        max: f64,
    },
    /// A whole number, 0 or more.
    Count,
    /// One of these.
    State {
        keys: Vec<String>,
    },
    Text {
        max_chars: u16,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValueDecl {
    pub name: String,
    pub kind: ValueKind,
    /// Seconds after which a value that was not set again is not shown any more. `None`: it
    /// counts until the plugin sets another or ends.
    pub stale_after: Option<u32>,
}

/// 1 to [`MAX_VALUE_NAME`] of `a-z 0-9 _`.
pub fn valid_value_name(name: &str) -> bool {
    (1..=MAX_VALUE_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// In name order. A manifest that has the tables has as many as `capabilities.values` says; one
/// with a count and no table is an app's own (its count is a ceiling), and the package reader
/// refuses it.
pub(super) fn parse(
    t: Option<&Table>,
    count: Option<u32>,
) -> Result<Vec<ValueDecl>, ManifestError> {
    let Some(t) = t else {
        return Ok(Vec::new());
    };
    if u32::try_from(t.len()).ok() != count {
        return Err(err(
            "values",
            Rule::Values,
            "capabilities.values must be the number of [values.<name>] tables",
        ));
    }
    t.iter()
        .map(|(name, v)| {
            let at = path("values", name);
            if !valid_value_name(name) {
                return Err(err(
                    at,
                    Rule::Values,
                    format!("a name is 1 to {MAX_VALUE_NAME} of a-z, 0-9 and '_'"),
                ));
            }
            let Value::Table(f) = v else {
                return Err(wrong_type(at, "a table", v));
            };
            // Every kind may have it; `kind` knows its own keys only.
            let mut own = f.clone();
            own.remove("stale_after");
            Ok(ValueDecl {
                name: name.clone(),
                kind: kind(&own, &at)?,
                stale_after: stale_after(f, &at)?,
            })
        })
        .collect()
}

fn stale_after(f: &Table, at: &str) -> Result<Option<u32>, ManifestError> {
    let key = path(at, "stale_after");
    match f.get("stale_after") {
        None => Ok(None),
        Some(Value::Integer(n)) => u32::try_from(*n)
            .ok()
            .filter(|n| (1..=MAX_STALE_AFTER).contains(n))
            .map(Some)
            .ok_or_else(|| {
                let why = format!("must be 1 to {MAX_STALE_AFTER} seconds");
                err(key, Rule::Values, why)
            }),
        Some(other) => Err(wrong_type(key, "a whole number", other)),
    }
}

fn kind(f: &Table, at: &str) -> Result<ValueKind, ManifestError> {
    Ok(match required_str(f, at, "kind")? {
        "bool" => {
            allow_keys(f, at, &["kind"])?;
            ValueKind::Bool
        }
        "count" => {
            allow_keys(f, at, &["kind"])?;
            ValueKind::Count
        }
        "number" => {
            allow_keys(f, at, &["kind", "unit", "min", "max"])?;
            let unit = opt_str(f, at, "unit")?.unwrap_or_default();
            let unit = Unit::ALL
                .into_iter()
                .find(|u| u.as_str() == unit)
                .ok_or_else(|| {
                    err(
                        path(at, "unit"),
                        Rule::Values,
                        format!("{unit:?} is not a unit of the signal catalogue"),
                    )
                })?;
            let (min, max) = (number(f, at, "min")?, number(f, at, "max")?);
            if min >= max {
                return Err(err(path(at, "max"), Rule::Values, "must be above `min`"));
            }
            ValueKind::Number { unit, min, max }
        }
        "state" => {
            allow_keys(f, at, &["kind", "keys"])?;
            let keys = str_list(f, at, "keys", Rule::Values)?
                .ok_or_else(|| err(path(at, "keys"), Rule::Missing, "this key is required"))?;
            let ok = |k: &&str| {
                (1..=MAX_VALUE_KEY).contains(&k.len())
                    && k.bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            };
            if !(1..=MAX_VALUE_KEYS).contains(&keys.len()) || !keys.iter().all(ok) {
                return Err(err(
                    path(at, "keys"),
                    Rule::Values,
                    format!(
                        "1 to {MAX_VALUE_KEYS} keys, each 1 to {MAX_VALUE_KEY} of A-Z, 0-9 and '_'"
                    ),
                ));
            }
            ValueKind::State {
                keys: keys.into_iter().map(str::to_string).collect(),
            }
        }
        "text" => {
            allow_keys(f, at, &["kind", "max_chars"])?;
            let key = path(at, "max_chars");
            let max_chars = match f.get("max_chars") {
                None => MAX_VALUE_CHARS,
                Some(Value::Integer(n)) => u16::try_from(*n)
                    .ok()
                    .filter(|n| (1..=MAX_VALUE_CHARS).contains(n))
                    .ok_or_else(|| {
                        err(key, Rule::Values, format!("must be 1 to {MAX_VALUE_CHARS}"))
                    })?,
                Some(other) => return Err(wrong_type(key, "a whole number", other)),
            };
            ValueKind::Text { max_chars }
        }
        other => {
            return Err(err(
                path(at, "kind"),
                Rule::Values,
                format!("{other:?} is not one of bool, number, count, state or text"),
            ));
        }
    })
}

/// A finite `min` or `max`, whole or not.
fn number(f: &Table, at: &str, key: &str) -> Result<f64, ManifestError> {
    let at = path(at, key);
    let n = match f.get(key) {
        None => return Err(err(at, Rule::Missing, "this key is required")),
        Some(Value::Float(n)) => *n,
        // Beyond 2^53 a whole number is not exact any more; a range does not need it to be.
        Some(Value::Integer(n)) => *n as f64,
        Some(other) => return Err(wrong_type(at, "a number", other)),
    };
    if n.is_finite() {
        Ok(n)
    } else {
        Err(err(at, Rule::Values, "must be finite"))
    }
}
