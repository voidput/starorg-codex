//! The panel designer's rule shape in Rust (docs/plans/specs/v2-panel-designer.md 3.2), the twin
//! of `app/src/lib/designer/rules.ts`: `validate` rebuilds a rule from named fields only and
//! refuses anything else; `eval` says whether it holds for the current values. Both sides read the
//! same cases (`fixtures/designer-rules.json`), so they cannot drift.
//!
//! - Leaves: `is`, `not`, `above`, `below`, `between`, exactly one per leaf; groups `all` and
//!   `any`, never empty; 4 levels at most (a leaf counts as one), 16 leaves.
//! - `is` / `not` take a short text (64 characters, clean: no control, format or invisible
//!   character, single spaces, nothing around it), a finite number or true/false.
//! - A missing value (absent, `null`, or anything not a scalar) never holds, `not` included; `is`
//!   and `not` compare type and value exactly; `between` is inclusive; `-0` reads as `0`.
//!
//! A plugin's live value (`plugin.*`) is in no rule: a plugin must not decide what another panel or
//! page shows (docs/plans/specs/plugin-sandbox.md 22.11). Nor is a value of this PC alone (`pc.*`,
//! where the player is and goes): what a rule shows or hides would tell it elsewhere.
//!
//! Text is checked a little more strictly than in TypeScript (no Unicode normalisation here: a
//! text that is not already in its plain form is refused), so a rule is never accepted here that
//! TypeScript would refuse.

use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;

pub const MAX_DEPTH: usize = 4;
pub const MAX_LEAVES: usize = 16;
pub const MAX_TEXT: usize = 64;
pub const SIGNAL_ID_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Scalar {
    Text(String),
    Number(f64),
    Bool(bool),
}

impl Scalar {
    fn to_json(&self) -> Json {
        match self {
            Scalar::Text(s) => Json::String(s.clone()),
            Scalar::Number(n) => json!(n),
            Scalar::Bool(b) => Json::Bool(*b),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Leaf {
    Is(Scalar),
    Not(Scalar),
    Above(f64),
    Below(f64),
    Between(f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Leaf { signal: String, op: Leaf },
    All(Vec<Rule>),
    Any(Vec<Rule>),
}

/// Whether a text is a catalogue-shaped id: lower-case dotted words, 2 to 6 of them, 64 at most.
pub fn valid_signal_id(s: &str) -> bool {
    if s.is_empty() || s.len() > SIGNAL_ID_MAX {
        return false;
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 2 || parts.len() > 6 {
        return false;
    }
    let first = parts[0];
    let first_ok = first.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && first
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    first_ok
        && parts[1..].iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

/// Characters a plain text never holds (the TypeScript cleaner's list, `text.ts`), and every
/// other format, control or private character Rust can name without a Unicode table.
pub fn removed_char(c: char) -> bool {
    let n = c as u32;
    c.is_control()
        || matches!(n,
            0xad | 0x34f | 0x61c | 0x115f..=0x1160 | 0x180e | 0x200b..=0x200f | 0x2028..=0x2029
            | 0x202a..=0x202e | 0x2060..=0x206f | 0x2800 | 0x3164 | 0xfe00..=0xfe0f | 0xfeff
            | 0xffa0 | 0xfff9..=0xfffb | 0xe0000..=0xe007f | 0xe0100..=0xe01ef)
}

/// A text as the cleaner leaves it: no removed character, no white space but single inner
/// spaces, `max` characters at most, not empty.
pub fn is_clean_text(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.chars().count() <= max
        && !s.starts_with(' ')
        && !s.ends_with(' ')
        && !s.contains("  ")
        && s.chars()
            .all(|c| !removed_char(c) && (c == ' ' || !c.is_whitespace()))
}

fn finite(v: &Json) -> Option<f64> {
    let n = v.as_f64()?;
    // -0 is 0.
    n.is_finite().then_some(n + 0.0)
}

fn scalar(v: &Json) -> Option<Scalar> {
    match v {
        Json::Bool(b) => Some(Scalar::Bool(*b)),
        Json::Number(_) => finite(v).map(Scalar::Number),
        Json::String(s) if is_clean_text(s, MAX_TEXT) => Some(Scalar::Text(s.clone())),
        _ => None,
    }
}

const OPS: [&str; 5] = ["is", "not", "above", "below", "between"];

fn build(v: &Json, depth: usize, leaves: &mut usize) -> Result<Rule, String> {
    if depth > MAX_DEPTH {
        return Err(format!("deeper than {MAX_DEPTH} levels"));
    }
    let Some(o) = v.as_object() else {
        return Err("a rule is an object".into());
    };
    let all = o.get("all");
    let any = o.get("any");
    if all.is_some() || any.is_some() {
        if all.is_some() && any.is_some() {
            return Err("a group is `all` or `any`, not both".into());
        }
        if o.contains_key("signal") || OPS.iter().any(|k| o.contains_key(*k)) {
            return Err("a group has no signal or operator".into());
        }
        let (key, list) = match (all, any) {
            (Some(l), _) => ("all", l),
            (_, Some(l)) => ("any", l),
            _ => unreachable!(),
        };
        let Some(list) = list.as_array().filter(|l| !l.is_empty()) else {
            return Err(format!("`{key}` is a non-empty list"));
        };
        if list.len() > MAX_LEAVES {
            return Err(format!("more than {MAX_LEAVES} leaves"));
        }
        let mut out = Vec::with_capacity(list.len());
        for c in list {
            out.push(build(c, depth + 1, leaves)?);
        }
        return Ok(if key == "all" {
            Rule::All(out)
        } else {
            Rule::Any(out)
        });
    }
    let signal = match o.get("signal") {
        Some(Json::String(s)) if valid_signal_id(s) => s.clone(),
        _ => return Err("a leaf names a signal id".into()),
    };
    if signal.starts_with("plugin.") {
        return Err("a live value of a plugin cannot be used in a rule".into());
    }
    if signal.starts_with("pc.") {
        return Err("a value of this PC alone cannot be used in a rule".into());
    }
    let ops: Vec<&str> = OPS.iter().copied().filter(|k| o.contains_key(*k)).collect();
    if ops.len() != 1 {
        return Err("a leaf has exactly one operator".into());
    }
    *leaves += 1;
    if *leaves > MAX_LEAVES {
        return Err(format!("more than {MAX_LEAVES} leaves"));
    }
    let opv = &o[ops[0]];
    let op = match ops[0] {
        "is" | "not" => {
            let s = scalar(opv).ok_or_else(|| {
                format!("`{}` takes a short text, a number or true/false", ops[0])
            })?;
            if ops[0] == "is" {
                Leaf::Is(s)
            } else {
                Leaf::Not(s)
            }
        }
        "above" | "below" => {
            let n = finite(opv).ok_or_else(|| format!("`{}` takes a number", ops[0]))?;
            if ops[0] == "above" {
                Leaf::Above(n)
            } else {
                Leaf::Below(n)
            }
        }
        _ => {
            let pair = opv.as_array().filter(|a| a.len() == 2);
            let lo = pair.and_then(|a| finite(&a[0]));
            let hi = pair.and_then(|a| finite(&a[1]));
            match (lo, hi) {
                (Some(lo), Some(hi)) if lo <= hi => Leaf::Between(lo, hi),
                _ => return Err("`between` takes [low, high], low not above high".into()),
            }
        }
    };
    Ok(Rule::Leaf { signal, op })
}

/// The rule rebuilt from named fields, or why it is refused.
pub fn validate(v: &Json) -> Result<Rule, String> {
    build(v, 1, &mut 0)
}

/// A value as a rule reads it: a scalar, or none.
fn read(values: &BTreeMap<String, Json>, id: &str) -> Option<Scalar> {
    match values.get(id)? {
        Json::Bool(b) => Some(Scalar::Bool(*b)),
        Json::String(s) => Some(Scalar::Text(s.clone())),
        v @ Json::Number(_) => finite(v).map(Scalar::Number),
        _ => None,
    }
}

/// Whether the (validated) rule holds for these values.
pub fn eval(rule: &Rule, values: &BTreeMap<String, Json>) -> bool {
    match rule {
        Rule::All(list) => !list.is_empty() && list.iter().all(|r| eval(r, values)),
        Rule::Any(list) => list.iter().any(|r| eval(r, values)),
        Rule::Leaf { signal, op } => {
            let Some(v) = read(values, signal) else {
                return false;
            };
            match (op, &v) {
                (Leaf::Is(s), _) => *s == v,
                (Leaf::Not(s), _) => *s != v,
                (Leaf::Above(n), Scalar::Number(x)) => x > n,
                (Leaf::Below(n), Scalar::Number(x)) => x < n,
                (Leaf::Between(lo, hi), Scalar::Number(x)) => x >= lo && x <= hi,
                _ => false,
            }
        }
    }
}

/// Every signal id the rule reads, in order of first use.
pub fn signals(rule: &Rule, out: &mut Vec<String>) {
    match rule {
        Rule::All(l) | Rule::Any(l) => l.iter().for_each(|r| signals(r, out)),
        Rule::Leaf { signal, .. } => {
            if !out.contains(signal) {
                out.push(signal.clone());
            }
        }
    }
}

/// The rule as JSON (the shape TypeScript reads).
pub fn to_json(rule: &Rule) -> Json {
    match rule {
        Rule::All(l) => json!({ "all": l.iter().map(to_json).collect::<Vec<_>>() }),
        Rule::Any(l) => json!({ "any": l.iter().map(to_json).collect::<Vec<_>>() }),
        Rule::Leaf { signal, op } => {
            let mut m = Map::new();
            m.insert("signal".into(), Json::String(signal.clone()));
            let (k, v) = match op {
                Leaf::Is(s) => ("is", s.to_json()),
                Leaf::Not(s) => ("not", s.to_json()),
                Leaf::Above(n) => ("above", json!(n)),
                Leaf::Below(n) => ("below", json!(n)),
                Leaf::Between(lo, hi) => ("between", json!([lo, hi])),
            };
            m.insert(k.into(), v);
            Json::Object(m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../../fixtures/designer-rules.json");

    fn fixture() -> Json {
        serde_json::from_str(FIXTURE).unwrap()
    }

    fn values(v: &Json) -> BTreeMap<String, Json> {
        v.as_object()
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }

    /// Numbers compared as numbers (`1` and `1.0` alike), the way TypeScript sees them.
    fn same(a: &Json, b: &Json) -> bool {
        match (a, b) {
            (Json::Number(x), Json::Number(y)) => x.as_f64() == y.as_f64(),
            (Json::Array(x), Json::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
            }
            (Json::Object(x), Json::Object(y)) => {
                x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
            }
            _ => a == b,
        }
    }

    #[test]
    fn the_fixture_limits_are_the_module_limits() {
        let f = fixture();
        assert_eq!(
            f["limits"],
            json!({"depth": MAX_DEPTH, "leaves": MAX_LEAVES, "text": MAX_TEXT, "signal_id": SIGNAL_ID_MAX})
        );
    }

    #[test]
    fn every_valid_rule_validates_rebuilds_and_holds_as_the_fixture_says() {
        let f = fixture();
        for v in f["valid"].as_array().unwrap() {
            let name = v["name"].as_str().unwrap();
            let r = validate(&v["rule"]).unwrap_or_else(|e| panic!("{name}: {e}"));
            let want = v.get("rebuilt").unwrap_or(&v["rule"]);
            assert!(same(&to_json(&r), want), "{name}: {}", to_json(&r));
            for c in v["cases"].as_array().unwrap() {
                assert_eq!(
                    eval(&r, &values(&c["values"])),
                    c["holds"].as_bool().unwrap(),
                    "{name} {}",
                    c["values"]
                );
            }
        }
    }

    #[test]
    fn every_invalid_rule_is_refused_with_a_reason() {
        let f = fixture();
        for v in f["invalid"].as_array().unwrap() {
            let e = validate(&v["rule"]).expect_err(v["name"].as_str().unwrap());
            assert!(!e.is_empty());
        }
    }

    #[test]
    fn hostile_depth_is_refused_without_a_stack_overflow() {
        // Values reach here from serde_json, which refuses more than 128 levels when parsing.
        for n in [50, 120] {
            let mut r = json!({"signal": "ship.speed", "above": 1});
            for _ in 0..n {
                r = json!({ "any": [r] });
            }
            assert!(validate(&r).is_err());
            // Walked by depth here: refused at the 5th level.
        }
    }

    #[test]
    fn texts_and_signals() {
        assert!(is_clean_text("DOWN", 64));
        assert!(!is_clean_text("DO\u{7}WN", 64));
        assert!(!is_clean_text(" DOWN", 64));
        assert!(!is_clean_text("DO\u{202e}WN", 64));
        assert!(!is_clean_text(&"x".repeat(65), 64));
        let mut s = Vec::new();
        signals(
            &validate(&json!({"all": [{"signal": "a.b", "is": 1}, {"any": [{"signal": "c.d", "above": 0}, {"signal": "a.b", "not": 2}]}]})).unwrap(),
            &mut s,
        );
        assert_eq!(s, vec!["a.b", "c.d"]);
    }
}
