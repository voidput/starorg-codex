//! The design guide and the ready-made items, generated from the app's TypeScript catalogue,
//! lists and parsers by `app/scripts/gen-design-guide.ts` (`app/tests/designguide.test.ts` fails
//! when the files are out of date).

use super::drafts::Kind;
use crate::store::{ToolResult, tool_err};
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

static GUIDE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("guide.gen.json")).expect("the generated design guide")
});
static READY_MADE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("ready-made.gen.json")).expect("the generated items")
});

/// The topics of `design_guide`.
pub const TOPICS: &[&str] = &[
    "overview", "screens", "panels", "elements", "signals", "actions", "rules", "looks", "icons",
    "overlays", "steering", "example",
];

/// A part of the generated guide (a key of `guide.gen.json`).
pub(super) fn part(key: &str) -> &'static Value {
    &GUIDE[key]
}

/// An object of the generated guide.
pub(super) fn table(v: &'static Value) -> &'static Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    v.as_object().unwrap_or(&EMPTY)
}

/// The ready-made items of a kind by id: `name`, a few facts, and `document` (a Share file).
pub fn ready_made(kind: Kind) -> &'static Map<String, Value> {
    table(&READY_MADE[kind.name()])
}

/// A ready-made item as a list shows it: everything but its document.
pub(super) fn summary(id: &str, item: &Value) -> Value {
    let mut out = json!({ "id": id });
    for (k, v) in item.as_object().into_iter().flatten() {
        if k != "document" {
            out[k] = v.clone();
        }
    }
    out
}

/// `design_guide`'s answer.
pub(super) fn answer(topic: &str, name: Option<&str>) -> ToolResult<Value> {
    if name.is_some() && !matches!(topic, "elements" | "signals") {
        return tool_err("name goes with the topics elements and signals");
    }
    Ok(match topic {
        "overview" | "screens" | "panels" | "rules" | "looks" | "overlays" | "steering" => {
            let mut v = part("topics")[topic].clone();
            if topic == "overview" {
                v["topics"] = json!(TOPICS);
                v["limits"]["drafts_waiting"] = super::drafts::MAX_WAITING.into();
            }
            v
        }
        "elements" => match name {
            None => {
                let kinds: Map<String, Value> = table(part("elements"))
                    .iter()
                    .map(|(k, e)| (k.clone(), e["about"].clone()))
                    .collect();
                json!({"kinds": kinds, "next": "Ask again with name for the fields of one kind. The fields every element has are in the topic panels."})
            }
            Some(n) => element(n)?,
        },
        "signals" => match name {
            None => {
                let families: Map<String, Value> = table(part("families"))
                    .iter()
                    .map(|(f, label)| {
                        let n = in_family(f).count();
                        (
                            f.clone(),
                            json!(format!("{}: {n} signals", label.as_str().unwrap_or(f))),
                        )
                    })
                    .collect();
                json!({"families": families, "next": "Ask again with name for the signals of one family."})
            }
            Some(f) => {
                let list: Map<String, Value> =
                    in_family(f).map(|(k, v)| (k.clone(), v.clone())).collect();
                if list.is_empty() {
                    let have: Vec<&str> =
                        table(part("families")).keys().map(String::as_str).collect();
                    return tool_err(format!("no such family; there are {}", have.join(", ")));
                }
                json!({"family": f, "signals": list})
            }
        },
        "actions" => json!({
            "what": "Names of game actions a key may send, with what they do. The game may know more; one it does not know shows disabled.",
            "actions": part("actions"),
            "dangerous": part("dangerous"),
            "dangerous_note": "Taken out of a draft unless the player ticks to keep them. Leave them out unless the player asked for one."
        }),
        "icons" => json!({ "icons": part("icons") }),
        "example" => json!({ "document": part("example") }),
        _ => return tool_err(format!("topic is one of {}", TOPICS.join(", "))),
    })
}

fn in_family(f: &str) -> impl Iterator<Item = (&'static String, &'static Value)> {
    let start = format!("{f}.");
    table(part("signals"))
        .iter()
        .filter(move |(id, _)| id.starts_with(&start))
}

/// The most signal ids an element's answer lists for one of its fields.
const LISTED: usize = 40;

/// One element kind with, for each kind of binding it has, the signals it can draw.
fn element(name: &str) -> ToolResult<Value> {
    let Some(e) = table(part("elements")).get(name) else {
        let have: Vec<&str> = table(part("elements")).keys().map(String::as_str).collect();
        return tool_err(format!(
            "no such element kind; there are {}",
            have.join(", ")
        ));
    };
    let mut out = e.clone();
    out["kind"] = name.into();
    let mut uses = Vec::new();
    signal_uses(&e["fields"], &mut uses);
    let mut draws = Map::new();
    for u in uses {
        let v = match part("uses")[u].as_array() {
            None => json!("any signal"),
            Some(ids) if ids.len() <= LISTED => json!(ids),
            Some(ids) => json!({"how_many": ids.len(), "for_example": &ids[..8]}),
        };
        draws.insert(u.into(), v);
    }
    if !draws.is_empty() {
        out["signals_by_use"] = draws.into();
    }
    Ok(out)
}

fn signal_uses<'a>(fields: &'a Value, out: &mut Vec<&'a str>) {
    for f in fields.as_object().into_iter().flat_map(|o| o.values()) {
        if let Some(u) = f["use"].as_str()
            && !out.contains(&u)
        {
            out.push(u);
        }
        signal_uses(&f["fields"], out);
    }
}
