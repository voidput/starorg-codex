//! Tool arguments checked against the tool's own input schema before the tool runs.
//!
//! A value of the wrong type used to read as "not given": `cursor: 10` answered the first
//! page again, `min_scu: "500"` every ship, `channel: 5` the default channel, all without a
//! word. Now a value that says the same thing in another JSON type is taken as meant
//! (`"500"`, `10`, `"true"`), and anything else is an error that names the argument.

use serde_json::{Map, Value};

/// The longest text argument, in characters. Names, places and searches are short; the fuzzy
/// matching compares a text with every name of the build, so a pasted document would keep
/// the server busy for minutes.
pub const MAX_TEXT: usize = 500;

/// The most entries of a list argument (`keys`, `kinds`, `have`).
const MAX_LIST: usize = 50;

/// `args` in the types `schema` (a tool's `inputSchema`) declares, without the nulls.
/// Arguments the schema does not know are left as they are (the caller refuses them).
pub fn checked(schema: &Value, args: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let props = schema.get("properties");
    let mut out = Map::new();
    for (k, v) in args {
        if v.is_null() {
            continue;
        }
        let prop = props.and_then(|p| p.get(k));
        let ty = prop.and_then(|p| p.get("type")).and_then(Value::as_str);
        let of = prop
            .and_then(|p| p.pointer("/items/type"))
            .and_then(Value::as_str);
        let v = match ty {
            // A list of objects (`have`): the tool reads the fields itself.
            Some("array") if of == Some("object") => objects(k, v)?,
            Some(ty) => as_type(k, ty, v)?,
            None => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    Ok(out)
}

fn as_type(k: &str, ty: &str, v: &Value) -> Result<Value, String> {
    let wrong = |what: &str| Err(format!("{k} must be {what}, not {}", kind(v)));
    match ty {
        "string" => match v {
            Value::String(s) => {
                let n = s.chars().count();
                if n > MAX_TEXT {
                    return Err(format!(
                        "{k} is too long ({n} characters, at most {MAX_TEXT}): give a name or a few words"
                    ));
                }
                Ok(v.clone())
            }
            Value::Number(n) => Ok(Value::String(n.to_string())),
            _ => wrong("a text"),
        },
        "integer" | "number" => {
            let n = match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().replace(',', "").parse::<f64>().ok(),
                _ => None,
            }
            .filter(|n| n.is_finite());
            let Some(n) = n else {
                return wrong(if ty == "integer" {
                    "a whole number"
                } else {
                    "a number"
                });
            };
            if ty == "number" {
                return Ok(if v.is_number() {
                    v.clone()
                } else {
                    Value::from(n)
                });
            }
            if n.fract() != 0.0 {
                return Err(format!("{k} must be a whole number, not {n}"));
            }
            // Below zero reads as zero; every tool then clamps to what it allows.
            Ok(Value::from(n.max(0.0) as u64))
        }
        "boolean" => match v {
            Value::Bool(_) => Ok(v.clone()),
            Value::String(s) if s.trim().eq_ignore_ascii_case("true") => Ok(Value::Bool(true)),
            Value::String(s) if s.trim().eq_ignore_ascii_case("false") => Ok(Value::Bool(false)),
            _ => wrong("true or false"),
        },
        "array" => match v {
            Value::Array(a) if a.len() > MAX_LIST => {
                Err(format!("{k} has {} entries, at most {MAX_LIST}", a.len()))
            }
            Value::Array(a) => Ok(Value::Array(
                a.iter()
                    .map(|x| as_type(&format!("each of {k}"), "string", x))
                    .collect::<Result<_, _>>()?,
            )),
            _ => wrong("a list, e.g. [\"first\", \"second\"]"),
        },
        _ => Ok(v.clone()),
    }
}

/// A list whose entries are all objects.
fn objects(k: &str, v: &Value) -> Result<Value, String> {
    match v {
        Value::Array(a) if a.len() > MAX_LIST => {
            Err(format!("{k} has {} entries, at most {MAX_LIST}", a.len()))
        }
        Value::Array(a) => match a.iter().find(|x| !x.is_object()) {
            Some(x) => Err(format!("each of {k} must be an object, not {}", kind(x))),
            None => Ok(v.clone()),
        },
        _ => Err(format!("{k} must be a list of objects, not {}", kind(v))),
    }
}

/// What a value is, for the error (never its content: it can be long).
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// `text` with the user's home folder written `~`: paths in answers and errors say where a
/// file is without the account's name in them.
pub fn without_home(text: &str) -> String {
    let homes = ["HOME", "USERPROFILE"]
        .iter()
        .filter_map(|k| std::env::var(k).ok());
    homes.fold(text.to_string(), |t, h| hide(&t, &h))
}

fn hide(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    // Not a bare root ("/", "C:"), which would eat every separator.
    if home.chars().filter(|c| matches!(c, '/' | '\\')).count() == 0 || home.len() < 4 {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(home) {
        let after = &rest[i + home.len()..];
        out.push_str(&rest[..i]);
        // "/home/al" is not the start of "/home/alice".
        let whole = !after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
        out.push_str(if whole { "~" } else { home });
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn check(args: Value) -> Result<Value, String> {
        let schema = json!({"properties": {
            "item": {"type": "string"}, "limit": {"type": "integer"},
            "min": {"type": "number"}, "all": {"type": "boolean"}, "keys": {"type": "array"}}});
        checked(&schema, args.as_object().unwrap()).map(Value::Object)
    }

    #[test]
    fn a_value_that_means_the_same_is_taken_as_meant() {
        assert_eq!(
            check(
                json!({"item": 111, "limit": "20", "min": "7,170.5", "all": "True",
                         "keys": ["a", 5], "other": {"x": 1}, "gone": null})
            )
            .unwrap(),
            json!({"item": "111", "limit": 20, "min": 7170.5, "all": true,
                   "keys": ["a", "5"], "other": {"x": 1}})
        );
        assert_eq!(check(json!({"limit": -3})).unwrap(), json!({"limit": 0}));
        assert_eq!(check(json!({"limit": 3.0})).unwrap(), json!({"limit": 3}));
        assert_eq!(
            check(json!({"limit": 1e99})).unwrap(),
            json!({"limit": u64::MAX})
        );
        assert_eq!(check(json!({"item": null})).unwrap(), json!({}));
    }

    #[test]
    fn anything_else_is_refused_by_name_without_its_content() {
        for (args, says) in [
            (json!({"item": ["x"]}), "item must be a text, not a list"),
            (json!({"item": true}), "item must be a text"),
            (
                json!({"limit": "many"}),
                "limit must be a whole number, not a text",
            ),
            (json!({"limit": 2.5}), "limit must be a whole number"),
            (json!({"min": "NaN"}), "min must be a number"),
            (json!({"all": 1}), "all must be true or false"),
            (json!({"keys": "a,b"}), "keys must be a list"),
            (json!({"keys": [{}]}), "each of keys must be a text"),
            (
                json!({"item": "a".repeat(MAX_TEXT + 1)}),
                "item is too long (501 characters",
            ),
            (
                json!({"keys": vec!["a"; MAX_LIST + 1]}),
                "keys has 51 entries",
            ),
        ] {
            let e = check(args).unwrap_err();
            assert!(e.starts_with(says), "{e}");
            assert!(e.len() < 200, "{e}");
        }
        assert!(check(json!({"item": "é".repeat(MAX_TEXT)})).is_ok());
    }

    #[test]
    fn the_home_folder_reads_as_a_tilde() {
        let h = |t| hide(t, "/home/pilot");
        assert_eq!(h("/home/pilot/.cache/x: denied"), "~/.cache/x: denied");
        assert_eq!(h("a /home/pilot b /home/pilot"), "a ~ b ~");
        assert_eq!(h("/home/pilot2/x"), "/home/pilot2/x");
        assert_eq!(h("/srv/x"), "/srv/x");
        assert_eq!(
            hide(r"C:\Users\Pilot\AppData\x", r"C:\Users\Pilot"),
            r"~\AppData\x"
        );
        assert_eq!(hide("a/b", "/"), "a/b");
        assert_eq!(hide("a/b", ""), "a/b");
    }
}
