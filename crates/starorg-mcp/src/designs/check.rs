//! The first look at a draft, so the assistant hears at once what will not survive: size and
//! nesting, the envelope, then every field against the generated tables ([`super::guide`]).
//!
//! It reports and changes nothing. What a design may hold is decided by the TypeScript parsers,
//! when the app reads the draft as an import; a draft without findings here can still lose parts
//! there (places that overlap, a contrast that is too low), which `design_draft_status` tells.

use super::drafts::{Kind, clean_text};
use super::guide::{part, ready_made, table};
use super::layouts::valid_id;
use crate::store::{ToolError, ToolResult, tool_err};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A document as compact JSON (the Share format's own cap).
pub const MAX_BYTES: usize = 256 * 1024;
/// Lists and objects inside each other. The deepest document the parsers take has 29.
pub const MAX_NESTING: usize = 32;
/// Findings told; the last one says that there are more.
const MAX_FOUND: usize = 40;

/// Something in a draft that will be dropped, changed or asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Where, e.g. `panels.0.elements.3.signal`.
    pub path: String,
    /// What, as one word, e.g. `unknown_signal`.
    pub what: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl Finding {
    pub fn new(path: &str, what: &str, detail: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            what: what.into(),
            detail: detail.into(),
        }
    }
}

/// The document as an object within its caps. Some clients send an object as a JSON text: its
/// size and nesting are counted before it is parsed.
pub(super) fn document(v: &Value) -> ToolResult<Map<String, Value>> {
    let parsed;
    let v = match v {
        Value::String(s) => {
            if s.len() > MAX_BYTES {
                return too_large();
            }
            if text_nesting(s) > MAX_NESTING {
                return too_deep();
            }
            parsed = serde_json::from_str::<Value>(s)
                .map_err(|_| ToolError("document is not JSON".into()))?;
            &parsed
        }
        v => v,
    };
    let Some(o) = v.as_object() else {
        return tool_err("document must be a Share file: an object (design_guide, topic example)");
    };
    if nesting(v) > MAX_NESTING {
        return too_deep();
    }
    if serde_json::to_vec(v).map_or(true, |b| b.len() > MAX_BYTES) {
        return too_large();
    }
    Ok(o.clone())
}

fn too_large<T>() -> ToolResult<T> {
    tool_err(format!(
        "the document is larger than {} KB",
        MAX_BYTES / 1024
    ))
}

fn too_deep<T>() -> ToolResult<T> {
    tool_err(format!(
        "the document has more than {MAX_NESTING} lists and objects inside each other"
    ))
}

/// Whether a document read from the player's designs could be handed in again.
pub(super) fn handed_back(v: &Value) -> ToolResult<()> {
    let share = part("share");
    for (key, cap) in [("panels", "max_panels"), ("looks", "max_looks")] {
        let n = v[key].as_array().map_or(0, Vec::len) as u64;
        if share[cap].as_u64().is_some_and(|m| n > m) {
            return tool_err(format!(
                "it has {n} {key} of its own, at most {}",
                share[cap]
            ));
        }
    }
    document(v).map(drop)
}

/// Levels of a parsed value. (The JSON reader itself stops at 128.)
fn nesting(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(nesting).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(nesting).max().unwrap_or(0),
        _ => 0,
    }
}

/// Levels of a JSON text, brackets inside strings left out.
fn text_nesting(s: &str) -> usize {
    let (mut depth, mut most, mut string, mut escaped) = (0usize, 0usize, false, false);
    for b in s.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if string => escaped = true,
            b'"' => string = !string,
            _ if string => {}
            b'[' | b'{' => {
                depth += 1;
                most = most.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    most
}

/// What the document says it is, and its name to show.
pub(super) fn envelope(d: &Map<String, Value>) -> ToolResult<(Kind, String)> {
    let share = part("share");
    if d.get("format") != Some(&share["format"]) || d.get("version") != Some(&share["version"]) {
        return tool_err(format!(
            "document needs \"format\": {} and \"version\": {} (design_guide, topic overview)",
            share["format"], share["version"]
        ));
    }
    let given = d.get("kind").and_then(Value::as_str).unwrap_or("");
    let Some(kind) = Kind::ALL.into_iter().find(|k| k.share_name() == given) else {
        return tool_err(
            "document's kind is mfd (a design), panel, look or overlay in this version",
        );
    };
    let key = match kind {
        Kind::Design => "layouts",
        Kind::Panel => "panels",
        Kind::Look => "looks",
        Kind::Overlay => "overlays",
    };
    let items = d.get(key).and_then(Value::as_array);
    if items.is_none_or(|a| a.len() != 1 || !a[0].is_object()) {
        return tool_err(format!(
            "a document of kind {given} holds exactly one item in {key}"
        ));
    }
    let name = items.and_then(|a| a[0]["name"].as_str()).unwrap_or("");
    let name = clean_text(name, 40);
    Ok((
        kind,
        if name.is_empty() {
            "Draft".into()
        } else {
            name
        },
    ))
}

/// The kind a file's own ref (`u0`, `l3`) names, when the document has that item.
pub(super) fn own_ref(r: &str, d: &Map<String, Value>) -> Option<Kind> {
    let (kind, key, cap) = match r.as_bytes().first()? {
        b'u' => (Kind::Panel, "panels", "max_panels"),
        b'l' => (Kind::Look, "looks", "max_looks"),
        _ => return None,
    };
    let digits = r.get(1..)?;
    let n: usize = digits.parse().ok()?;
    let have = d.get(key)?.as_array()?.len();
    let cap = part("share")[cap].as_u64()? as usize;
    (n.to_string() == digits && n < have.min(cap)).then_some(kind)
}

/// Letters, digits and `_ . -`, at most 64: a value that may be repeated in an answer.
pub(super) fn plain_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn shown(v: &Value) -> String {
    match v {
        Value::String(s) if plain_word(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(_) => "this text".into(),
        Value::Null => "null".into(),
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "an object".into(),
    }
}

/// Everything found in a document whose envelope is fine. `kept`: ids from outside the file that
/// the design it changes has already (a content pack's), which Replace keeps.
pub(super) fn check(kind: Kind, d: &Map<String, Value>, kept: &[String]) -> Vec<Finding> {
    let mut c = Check {
        d,
        kept,
        found: Vec::new(),
        more: 0,
    };
    for k in d.keys() {
        if !matches!(
            k.as_str(),
            "format"
                | "version"
                | "kind"
                | "name"
                | "app"
                | "panels"
                | "looks"
                | "layouts"
                | "overlays"
        ) {
            c.unknown("", k);
        }
    }
    let topics = part("topics");
    let share = part("share");
    let lists = [
        (
            "panels",
            Kind::Panel,
            &topics["panels"]["panel"],
            &share["max_panels"],
        ),
        (
            "looks",
            Kind::Look,
            &topics["looks"]["look"],
            &share["max_looks"],
        ),
        (
            "layouts",
            Kind::Design,
            &topics["screens"]["design"],
            &Value::Null,
        ),
        (
            "overlays",
            Kind::Overlay,
            &topics["overlays"]["overlay"],
            &Value::Null,
        ),
    ];
    for (key, of, fields, cap) in lists {
        let Some(v) = d.get(key) else { continue };
        let Some(items) = v.as_array() else {
            c.say(key, "bad_value", "a list");
            continue;
        };
        if kind != of && !(kind.whole() && !of.whole()) {
            if !items.is_empty() {
                c.say(key, "not_read", "a file of this kind does not hold these");
            }
            continue;
        }
        if cap.as_u64().is_some_and(|m| items.len() as u64 > m) {
            c.say(key, "too_many", format!("at most {cap}"));
        }
        for (i, x) in items.iter().enumerate() {
            let path = format!("{key}.{i}");
            c.object(&path, x, table(fields));
            if of == Kind::Panel {
                c.count_elements(&path, x);
            }
        }
    }
    if kind == Kind::Design {
        c.refs(d.get("layouts").map_or(&Value::Null, |l| &l[0]));
    }
    if kind == Kind::Overlay {
        c.overlay(d.get("overlays").map_or(&Value::Null, |l| &l[0]));
    }
    let Check {
        mut found, more, ..
    } = c;
    if more > 0 {
        found.push(Finding::new("", "more", format!("{more} more")));
    }
    found
}

struct Check<'a> {
    d: &'a Map<String, Value>,
    kept: &'a [String],
    found: Vec<Finding>,
    more: usize,
}

impl Check<'_> {
    fn say(&mut self, path: &str, what: &str, detail: impl Into<String>) {
        if self.found.len() < MAX_FOUND {
            self.found.push(Finding::new(path, what, detail));
        } else {
            self.more += 1;
        }
    }

    fn unknown(&mut self, path: &str, key: &str) {
        let key = if plain_word(key) { key } else { "(a field)" };
        // A field of an element put on the overlay's part, where it is easily looked for.
        let detail = if key == "hide_me" && path.contains(".parts.") {
            "not read: hide_me is a field of the party element. Give the file a panel of its own (u0) with {\"kind\": \"party\", \"hide_me\": true} and let the part name u0"
        } else {
            "not read"
        };
        self.say(&join(path, key), "unknown_field", detail);
    }

    fn object(&mut self, path: &str, v: &Value, fields: &'static Map<String, Value>) {
        let Some(o) = v.as_object() else {
            return self.say(path, "bad_value", "an object");
        };
        for k in o.keys().filter(|k| !fields.contains_key(*k)) {
            self.unknown(path, k);
        }
        self.fields(path, o, fields);
    }

    /// The fields a table names, whatever else the object has.
    fn fields(&mut self, path: &str, o: &Map<String, Value>, fields: &'static Map<String, Value>) {
        let mut one = 0;
        for (k, f) in fields {
            // `null` is a value the app does not take, but where it says "no page".
            let v = o.get(k).filter(|v| !(v.is_null() && f["null"] == true));
            one += usize::from(f["one"] == true && v.is_some());
            match v {
                Some(v) => self.field(&join(path, k), v, f),
                None if f["req"] == true => self.say(&join(path, k), "missing", ""),
                None => {}
            }
        }
        if one != 1 && fields.values().any(|f| f["one"] == true) {
            let names: Vec<&str> = fields
                .iter()
                .filter(|(_, f)| f["one"] == true)
                .map(|(k, _)| k.as_str())
                .collect();
            self.say(
                path,
                "bad_value",
                format!("exactly one of {}", names.join(", ")),
            );
        }
    }

    fn field(&mut self, path: &str, v: &Value, f: &'static Value) {
        let bad = |c: &mut Self, want: String| {
            c.say(path, "bad_value", format!("{}: {want}", shown(v)));
        };
        match f["t"].as_str().unwrap_or("") {
            "text" => match (v.as_str(), f["max"].as_u64()) {
                (None, _) => bad(self, "a text".into()),
                (Some(s), Some(max)) if s.encode_utf16().count() as u64 > max => {
                    self.say(path, "too_long", format!("at most {max} characters"));
                }
                (Some(s), _) if f["req"] == true && clean_text(s, usize::MAX).is_empty() => {
                    self.say(path, "missing", "an empty text");
                }
                _ => {}
            },
            "enum" => {
                if let Some(of) = f["of"].as_array()
                    && !of.contains(v)
                {
                    let of: Vec<String> = of.iter().map(shown).collect();
                    bad(self, format!("one of {}", of.join(", ")));
                }
            }
            t @ ("int" | "number") => {
                let n = v.as_f64().filter(|n| t == "number" || n.fract() == 0.0);
                let fits = n.is_some_and(|n| {
                    f["min"].as_f64().is_none_or(|m| n >= m)
                        && f["max"].as_f64().is_none_or(|m| n <= m)
                });
                if !fits {
                    let what = if t == "int" {
                        "a whole number"
                    } else {
                        "a number"
                    };
                    bad(
                        self,
                        match (f["min"].as_f64(), f["max"].as_f64()) {
                            (Some(a), Some(b)) => format!("{what} from {a} to {b}"),
                            _ => what.into(),
                        },
                    );
                }
            }
            "bool" if !v.is_boolean() => bad(self, "true or false".into()),
            "signal" => self.signal(path, v, f["use"].as_str()),
            // A press's hold: the parser drops a dangerous one, whatever the player ticks.
            "action"
                if f["mild"] == true
                    && part("dangerous").as_array().is_some_and(|a| a.contains(v)) =>
            {
                self.say(
                    path,
                    "dangerous_action",
                    format!("{}: dropped, also when the player keeps dangerous ones; only the tap may be dangerous", shown(v)),
                );
            }
            "action" => self.action(path, v),
            "icon" => {
                if !part("icons").as_array().is_some_and(|a| a.contains(v)) {
                    bad(self, "a name from the topic icons".into());
                }
            }
            "rule" => {
                let mut leaves = 0;
                self.rule(path, v, 1, &mut leaves);
            }
            "map" => match v.as_object() {
                Some(o) if o.values().all(Value::is_string) => {
                    if f["max"].as_u64().is_some_and(|m| o.len() as u64 > m) {
                        self.say(path, "too_many", format!("at most {}", f["max"]));
                    }
                }
                _ => bad(self, "an object of texts".into()),
            },
            "colour" => {
                if !colour(v, f["about"].as_str().is_some_and(|a| a.contains("aa"))) {
                    bad(self, f["about"].as_str().unwrap_or("#rrggbb").into());
                }
            }
            "colours" => {
                let n = |k: &str, d: u64| f[k].as_u64().unwrap_or(d) as usize;
                let range = n("min", 0)..=n("max", usize::MAX as u64);
                if !v
                    .as_array()
                    .is_some_and(|a| range.contains(&a.len()) && a.iter().all(|c| colour(c, false)))
                {
                    bad(
                        self,
                        format!("{} to {} colours as #rrggbb", range.start(), range.end()),
                    );
                }
            }
            "numbers" => {
                if !v
                    .as_array()
                    .is_some_and(|a| a.len() == 2 && a.iter().all(Value::is_number))
                {
                    bad(self, "a list of two numbers".into());
                }
            }
            "scalar" if v.is_array() || v.is_object() || v.is_null() => {
                bad(self, "a text, number or true/false".into())
            }
            "id" if !v.as_str().is_some_and(valid_id) => {
                bad(self, "an id (letters, digits, - and _)".into());
            }
            "ids" => match v.as_array() {
                None => bad(self, "a list of ids".into()),
                Some(a) => {
                    if f["max"].as_u64().is_some_and(|m| a.len() as u64 > m) {
                        self.say(path, "too_many", format!("at most {}", f["max"]));
                    }
                    if !a.iter().all(|x| x.as_str().is_some_and(valid_id)) {
                        self.say(path, "bad_value", "ids (letters, digits, - and _)");
                    }
                }
            },
            // Said by `elements`, which knows what it has to be inside of.
            "at" => {}
            "object" if f["fields"].is_object() => {
                self.object(path, v, table(&f["fields"]));
                let some = f["some"].as_array().map_or(&[][..], Vec::as_slice);
                if let Some(o) = v.as_object()
                    && !some.is_empty()
                    && !some
                        .iter()
                        .any(|k| k.as_str().is_some_and(|k| o.contains_key(k)))
                {
                    let names: Vec<&str> = some.iter().filter_map(Value::as_str).collect();
                    self.say(
                        path,
                        "missing",
                        format!("at least one of {}: dropped without", names.join(", ")),
                    );
                }
            }
            "list" => self.list(path, v, f),
            // A group's own (`fields` left out) is walked by the ring above it.
            "slices" if f["fields"].is_object() => self.slices(path, v, f, 0, &mut 0),
            "elements" => self.elements(path, v, 0, [0, 0, 24, 24]),
            _ => {}
        }
    }

    fn list(&mut self, path: &str, v: &Value, f: &'static Value) {
        let Some(a) = v.as_array() else {
            return self.say(path, "bad_value", "a list");
        };
        let len = a.len() as u64;
        if f["max"].as_u64().is_some_and(|m| len > m) {
            self.say(path, "too_many", format!("at most {}", f["max"]));
        }
        if f["min"].as_u64().is_some_and(|m| len < m) {
            self.say(path, "too_few", format!("at least {}", f["min"]));
        }
        for (i, x) in a.iter().enumerate() {
            let path = format!("{path}.{i}");
            if let Some(of) = f["of"].as_array() {
                if !of.contains(x) {
                    self.say(&path, "bad_value", format!("{}: not known", shown(x)));
                }
            } else {
                self.object(&path, x, table(&f["fields"]));
            }
        }
    }

    /// The slices of a wheel menu's ring and of every ring below it (wheelMenu.ts in the app).
    fn slices(&mut self, path: &str, v: &Value, f: &'static Value, depth: u64, all: &mut u64) {
        let Some(a) = v.as_array() else {
            return self.say(path, "bad_value", "a list of slices");
        };
        let len = a.len() as u64;
        if f["max"].as_u64().is_some_and(|m| len > m) {
            self.say(path, "too_many", format!("at most {} in a ring", f["max"]));
        }
        let least = if depth == 0 {
            f["min"].as_u64().unwrap_or(1)
        } else {
            1
        };
        if len < least {
            self.say(path, "too_few", format!("at least {least}"));
        }
        for (i, x) in a.iter().enumerate() {
            let path = format!("{path}.{i}");
            *all += 1;
            if f["all"].as_u64().is_some_and(|m| *all == m + 1) {
                self.say(
                    &path,
                    "too_many",
                    format!("at most {} slices in all rings", f["all"]),
                );
            }
            self.object(&path, x, table(&f["fields"]));
            if !x["when"].is_null() && x["action"].is_null() {
                self.say(&join(&path, "when"), "bad_value", "only beside an action");
            }
            let Some(items) = x.get("items") else {
                continue;
            };
            if f["deep"].as_u64().is_some_and(|m| depth >= m) {
                self.say(
                    &path,
                    "too_deep",
                    format!("at most {} rings below the first", f["deep"]),
                );
            } else {
                self.slices(&join(&path, "items"), items, f, depth + 1, all);
            }
        }
    }

    /// A list of elements, each inside `within` (the panel's grid, or the place of the stack
    /// around them) and none over another.
    fn elements(&mut self, path: &str, v: &Value, depth: u64, within: Rect) {
        let Some(a) = v.as_array() else {
            return self.say(path, "bad_value", "a list of elements");
        };
        let common = table(&part("topics")["panels"]["element"]);
        let mut taken: Vec<Rect> = Vec::new();
        for (i, x) in a.iter().enumerate() {
            let path = format!("{path}.{i}");
            let Some(o) = x.as_object() else {
                self.say(&path, "bad_value", "an object");
                continue;
            };
            let kind = o.get("kind").unwrap_or(&Value::Null);
            let Some(e) = kind.as_str().and_then(|k| table(part("elements")).get(k)) else {
                self.say(
                    &join(&path, "kind"),
                    "unknown_kind",
                    format!("{} (design_guide, topic elements)", shown(kind)),
                );
                continue;
            };
            let own = table(&e["fields"]);
            for k in o.keys() {
                let known = k == "kind"
                    || own.contains_key(k)
                    || (common.contains_key(k) && (k != "size" || e["sized"] == true));
                if !known {
                    self.unknown(&path, k);
                }
            }
            // A kind's own field stands in for the one of its name every kind has: a team part's
            // `size` is no text size.
            let shared = o.iter().filter(|(k, _)| !own.contains_key(*k));
            let shared = shared.map(|(k, x)| (k.clone(), x.clone())).collect();
            self.fields(&path, &shared, common);
            let at = o.get("at").and_then(rect);
            match at.filter(|a| inside(a, &within)) {
                Some(a) if taken.iter().any(|t| over(t, &a)) => {
                    self.say(&join(&path, "at"), "bad_place", "over an earlier element");
                }
                Some(a) => taken.push(a),
                None if o.contains_key("at") => {
                    let [x, y, w, h] = within;
                    let of = if depth == 0 {
                        "the 24 by 24 grid"
                    } else {
                        "its stack's own place"
                    };
                    self.say(
                        &join(&path, "at"),
                        "bad_place",
                        format!("[x, y, w, h] in whole cells inside {of}, [{x}, {y}, {w}, {h}]"),
                    );
                }
                None => {}
            }
            if kind == "stack" {
                self.stack(&path, o, depth + 1, at.unwrap_or(within));
            } else {
                self.fields(&path, o, own);
            }
        }
    }

    /// A stack's cases, their elements one level further in.
    fn stack(&mut self, path: &str, o: &Map<String, Value>, depth: u64, within: Rect) {
        let max = part("topics")["overview"]["limits"]["stacks_inside_each_other"]
            .as_u64()
            .unwrap_or(0);
        if depth > max {
            return self.say(
                path,
                "too_deep",
                format!("at most {max} stacks inside each other"),
            );
        }
        match o.get("cases").and_then(Value::as_array) {
            None => self.say(&join(path, "cases"), "missing", ""),
            Some(a) => {
                if a.is_empty() {
                    self.say(&join(path, "cases"), "too_few", "at least 1");
                }
                let f = &part("elements")["stack"]["fields"]["cases"]["max"];
                if f.as_u64().is_some_and(|m| a.len() as u64 > m) {
                    self.say(&join(path, "cases"), "too_many", format!("at most {f}"));
                }
                for (i, c) in a.iter().enumerate() {
                    let path = format!("{path}.cases.{i}");
                    let Some(c) = c.as_object() else {
                        self.say(&path, "bad_value", "an object");
                        continue;
                    };
                    for k in c.keys().filter(|k| *k != "when" && *k != "elements") {
                        self.unknown(&path, k);
                    }
                    match c.get("when") {
                        Some(w) => self.rule(&join(&path, "when"), w, 1, &mut 0),
                        None => self.say(&join(&path, "when"), "missing", ""),
                    }
                    if let Some(e) = c.get("elements") {
                        self.elements(&join(&path, "elements"), e, depth, within);
                    }
                }
            }
        }
        if let Some(e) = o.get("else") {
            self.elements(&join(path, "else"), e, depth, within);
        }
    }

    /// A signal id: known, not an identity one, and of the kind its place draws.
    fn signal(&mut self, path: &str, v: &Value, used: Option<&str>) {
        let Some(id) = v.as_str() else {
            return self.say(path, "bad_value", "a signal id");
        };
        if part("identity").as_array().is_some_and(|a| a.contains(v)) {
            return self.say(
                path,
                "identity_signal",
                format!(
                    "{id}: names a player; not shown on a phone, an overlay or a shared screen"
                ),
            );
        }
        if !table(part("signals")).contains_key(id) {
            return self.say(
                path,
                "unknown_signal",
                format!("{} (design_guide, topic signals)", shown(v)),
            );
        }
        if let Some(ids) = used.and_then(|u| part("uses")[u].as_array())
            && !ids.contains(v)
        {
            self.say(path, "wrong_signal", format!("{id} cannot be drawn here"));
        }
    }

    fn action(&mut self, path: &str, v: &Value) {
        if part("dangerous").as_array().is_some_and(|a| a.contains(v)) {
            return self.say(
                path,
                "dangerous_action",
                format!("{}: taken out unless the player ticks to keep it", shown(v)),
            );
        }
        // The game's own spelling (`validActionName` in the app); the few with a capital are listed.
        let spelled = v.as_str().is_some_and(|s| {
            table(part("actions")).contains_key(s)
                || (plain_word(s)
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
        });
        if !spelled {
            return self.say(
                path,
                "bad_value",
                format!("{}: an action name (small letters, digits and _)", shown(v)),
            );
        }
        if v.as_str()
            .is_none_or(|a| !table(part("actions")).contains_key(a))
        {
            self.say(
                path,
                "unlisted_action",
                format!(
                    "{}: disabled unless the game has it (design_guide, topic actions)",
                    shown(v)
                ),
            );
        }
    }

    fn rule(&mut self, path: &str, v: &Value, depth: u64, leaves: &mut u64) {
        const OPS: [&str; 5] = ["is", "not", "above", "below", "between"];
        let limits = &part("topics")["rules"]["limits"];
        let Some(o) = v.as_object() else {
            return self.say(path, "bad_rule", "an object (design_guide, topic rules)");
        };
        if limits["levels"].as_u64().is_some_and(|m| depth > m) {
            return self.say(
                path,
                "bad_rule",
                format!("at most {} levels", limits["levels"]),
            );
        }
        for g in ["all", "any"] {
            let Some(x) = o.get(g) else { continue };
            let list = x.as_array().filter(|a| !a.is_empty() && o.len() == 1);
            let Some(a) = list else {
                return self.say(path, "bad_rule", format!("{g} alone, with a list of rules"));
            };
            for (i, r) in a.iter().enumerate() {
                self.rule(&format!("{path}.{g}.{i}"), r, depth + 1, leaves);
            }
            return;
        }
        *leaves += 1;
        if limits["leaves"].as_u64().is_some_and(|m| *leaves == m + 1) {
            self.say(
                path,
                "bad_rule",
                format!("at most {} conditions", limits["leaves"]),
            );
        }
        let number = |v: &Value| v.is_number();
        let ops: Vec<&str> = OPS.into_iter().filter(|k| o.contains_key(*k)).collect();
        let fine = matches!(ops[..], [op] if match op {
            "is" | "not" => o[op].is_string() || o[op].is_boolean() || number(&o[op]),
            "above" | "below" => number(&o[op]),
            _ => o[op].as_array().is_some_and(|a| a.len() == 2 && a.iter().all(number) && a[0].as_f64() <= a[1].as_f64()),
        });
        if !fine {
            self.say(
                path,
                "bad_rule",
                "a signal and exactly one of is, not, above, below, between",
            );
        }
        let id = o.get("signal").unwrap_or(&Value::Null);
        // The app refuses it too (rules.ts): what a rule shows would tell another screen of it.
        if id.as_str().is_some_and(|i| i.starts_with("pc.")) {
            return self.say(
                &join(path, "signal"),
                "bad_rule",
                "a value of this PC alone cannot be used in a rule",
            );
        }
        self.signal(&join(path, "signal"), id, None);
    }

    /// Each arrangement of a panel has its own count, stacks included.
    fn count_elements(&mut self, path: &str, p: &Value) {
        fn count(v: &Value) -> u64 {
            let own = |e: &Value| {
                let cases = e["cases"].as_array().into_iter().flatten();
                1 + count(&e["else"]) + cases.map(|c| count(&c["elements"])).sum::<u64>()
            };
            v.as_array().into_iter().flatten().map(own).sum()
        }
        let max = part("topics")["overview"]["limits"]["elements_in_a_panel"]
            .as_u64()
            .unwrap_or(u64::MAX);
        let mut all = vec![(join(path, "elements"), &p["elements"])];
        for (s, x) in p["shapes"].as_object().into_iter().flatten() {
            if plain_word(s) {
                all.push((format!("{path}.shapes.{s}.elements"), &x["elements"]));
            }
        }
        for (path, v) in all {
            if count(v) > max {
                self.say(&path, "too_many", format!("at most {max} elements"));
            }
        }
    }

    /// The names inside a design: its panels, looks, places and pages.
    fn refs(&mut self, l: &Value) {
        self.look_ref("layouts.0.hints.look", &l["hints"]["look"]);
        let mut pages: Vec<&Value> = Vec::new();
        for (i, p) in l["pages"].as_array().into_iter().flatten().enumerate() {
            let path = format!("layouts.0.pages.{i}");
            pages.push(&p["id"]);
            self.look_ref(&format!("{path}.look"), &p["look"]);
            let panels = p["panels"].as_array().map_or(&[][..], Vec::as_slice);
            for (k, x) in panels.iter().enumerate() {
                self.panel_ref(&format!("{path}.panels.{k}.panel"), &x["panel"]);
                let tabs = x["tabs"].as_array().map_or(&[][..], Vec::as_slice);
                for (n, t) in tabs.iter().enumerate() {
                    let path = format!("{path}.panels.{k}.tabs.{n}");
                    self.panel_ref(&path, t);
                    let why = if t.is_string() && *t == x["panel"] {
                        "the place's own `panel`, which is its first tab: dropped"
                    } else if t.is_string() && tabs[..n].contains(t) {
                        "in this place already: dropped"
                    } else {
                        continue;
                    };
                    self.say(&path, "twice", format!("{}: {why}", shown(t)));
                }
            }
            for (s, items) in p["forms"].as_object().into_iter().flatten() {
                let mut taken: Vec<Rect> = Vec::new();
                for (k, it) in items.as_array().into_iter().flatten().enumerate() {
                    if let Some(r) = rect(&json!([it["x"], it["y"], it["w"], it["h"]]))
                        && plain_word(s)
                    {
                        let why = if !inside(&r, &[0, 0, 24, 12]) {
                            "outside the page's 24 columns and 12 rows"
                        } else if taken.iter().any(|t| over(t, &r)) {
                            "over an earlier panel"
                        } else {
                            ""
                        };
                        if why.is_empty() {
                            taken.push(r);
                        } else {
                            self.say(&format!("{path}.forms.{s}.{k}"), "bad_place", why);
                        }
                    }
                    if plain_word(s)
                        && it["p"].is_string()
                        && !panels.iter().any(|x| x["id"] == it["p"])
                    {
                        self.say(
                            &format!("{path}.forms.{s}.{k}.p"),
                            "unknown_panel",
                            format!("{}: no panel of this page has that id", shown(&it["p"])),
                        );
                    }
                }
            }
        }
        let all = l["pages"].as_array().map_or(&[][..], Vec::as_slice);
        for (i, p) in all.iter().enumerate() {
            // One that is there, is not this one, and is under none itself.
            if !p["parent"].is_string() {
                continue;
            }
            let there = all
                .iter()
                .enumerate()
                .any(|(k, x)| k != i && x["id"] == p["parent"] && !x["parent"].is_string());
            if there {
                if p["shared"] == true {
                    self.say(
                        &format!("layouts.0.pages.{i}.shared"),
                        "not_read",
                        "only for a page of the top level: dropped beside `parent`",
                    );
                }
            } else {
                self.say(
                    &format!("layouts.0.pages.{i}.parent"),
                    "unknown_page",
                    format!("{}: not another page of the top level", shown(&p["parent"])),
                );
            }
        }
        self.page_refs("layouts.0", &l["logic"], &pages);
    }

    fn look_ref(&mut self, path: &str, v: &Value) {
        if let Some(r) = v.as_str()
            && !ready_made(Kind::Look).contains_key(r)
            && own_ref(r, self.d) != Some(Kind::Look)
            && !self.kept.iter().any(|k| k == r)
        {
            self.say(
                path,
                "unknown_look",
                format!("{}: the default look is used", shown(v)),
            );
        }
    }

    fn panel_ref(&mut self, path: &str, v: &Value) {
        if let Some(r) = v.as_str()
            && !ready_made(Kind::Panel).contains_key(r)
            && own_ref(r, self.d) != Some(Kind::Panel)
            && !self.kept.iter().any(|k| k == r)
        {
            self.say(
                path,
                "unknown_panel",
                format!("{}: neither ready-made nor in this file", shown(v)),
            );
        }
    }

    /// The names and places inside a stream overlay, and the two switches that are the player's.
    fn overlay(&mut self, d: &Value) {
        for k in ["crime_stat", "sound"] {
            if d[k] == true {
                self.say(
                    &format!("overlays.0.{k}"),
                    "not_read",
                    "only the player turns this on, in the app",
                );
            }
        }
        self.look_ref("overlays.0.look", &d["look"]);
        let mut pages: Vec<&Value> = Vec::new();
        for (i, p) in d["pages"].as_array().into_iter().flatten().enumerate() {
            let path = format!("overlays.0.pages.{i}");
            pages.push(&p["id"]);
            self.look_ref(&format!("{path}.look"), &p["look"]);
            let mut ids: Vec<&Value> = Vec::new();
            let mut alerts = false;
            for (k, x) in p["parts"].as_array().into_iter().flatten().enumerate() {
                let path = format!("{path}.parts.{k}");
                if ids.contains(&&x["id"]) {
                    self.say(
                        &format!("{path}.id"),
                        "bad_value",
                        "another part of the page has it: this one is left out",
                    );
                }
                ids.push(&x["id"]);
                self.panel_ref(&format!("{path}.panel"), &x["panel"]);
                if x["alerts"] == true {
                    if alerts {
                        self.say(&path, "too_many", "one part with the alerts a page");
                    }
                    alerts = true;
                }
                let n = |k: &str| x[k].as_f64().unwrap_or(0.0);
                if n("x") + n("w") > 1.0001 || n("y") + n("h") > 1.0001 {
                    self.say(
                        &path,
                        "bad_place",
                        "over the edge of the canvas: it is moved inside",
                    );
                }
            }
        }
        self.page_refs("overlays.0", &d["logic"], &pages);
    }

    /// The pages page logic names.
    fn page_refs(&mut self, at: &str, logic: &Value, pages: &[&Value]) {
        let rules = logic["rules"].as_array().into_iter().flatten().enumerate();
        let named = rules
            .map(|(i, r)| (format!("{at}.logic.rules.{i}.page"), &r["page"]))
            .chain([(format!("{at}.logic.default"), &logic["default"])]);
        for (path, v) in named {
            if v.is_string() && !pages.contains(&v) {
                self.say(&path, "unknown_page", shown(v));
            }
        }
    }
}

fn colour(v: &Value, see_through: bool) -> bool {
    v.as_str()
        .and_then(|s| s.strip_prefix('#'))
        .is_some_and(|h| {
            (h.len() == 6 || (see_through && h.len() == 8))
                && h.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

/// `[x, y, w, h]` in cells.
type Rect = [u64; 4];

fn rect(v: &Value) -> Option<Rect> {
    let a: Vec<u64> = v.as_array()?.iter().map(cell).collect::<Option<_>>()?;
    let r: Rect = a.try_into().ok()?;
    (r[2] >= 1 && r[3] >= 1).then_some(r)
}

/// A whole number, also when it is written as `4.0`.
fn cell(v: &Value) -> Option<u64> {
    v.as_f64()
        .filter(|n| n.fract() == 0.0 && (0.0..1000.0).contains(n))
        .map(|n| n as u64)
}

fn inside(a: &Rect, b: &Rect) -> bool {
    a[0] >= b[0] && a[1] >= b[1] && a[0] + a[2] <= b[0] + b[2] && a[1] + a[3] <= b[1] + b[3]
}

fn over(a: &Rect, b: &Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.into()
    } else {
        format!("{path}.{key}")
    }
}

/// The most parts a page of an overlay over the game holds before the advice says "fewer".
pub const ADVICE_PARTS: usize = 6;
/// A part's `scale` under which its text reads badly over the game. The type grows with the
/// canvas (a 2160 px high canvas draws it twice as large), so on a canvas of the monitor's own
/// pixels the part's `scale` alone says how large it comes out next to a 1080 p screen.
const SMALL_SCALE: f64 = 0.75;
/// The screen's centre that the game needs (aim, landing, what is ahead), as fractions.
const CENTRE: [f64; 4] = [0.35, 0.3, 0.3, 0.4];

/// Advice on an overlay over the game, not errors: the draft is taken as it is. A part over the
/// screen's centre, one within the edge margin (3 % of the shorter side, as the app's guides), a
/// part sized down so far its text reads badly, and a page with more parts than reads at a glance.
pub(super) fn advice_for_overlays(d: &Map<String, Value>) -> Vec<Finding> {
    let o = d.get("overlays").map_or(&Value::Null, |l| &l[0]);
    let (Some(w), Some(h)) = (o["w"].as_f64(), o["h"].as_f64()) else {
        return Vec::new();
    };
    if w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let margin = (w.min(h) * 0.03).round();
    let mut out = Vec::new();
    for (i, p) in o["pages"].as_array().into_iter().flatten().enumerate() {
        let parts = p["parts"].as_array().map_or(&[][..], Vec::as_slice);
        if parts.len() > ADVICE_PARTS {
            out.push(Finding::new(
                &format!("overlays.0.pages.{i}.parts"),
                "many_parts",
                format!(
                    "{} parts on one page: over the game {ADVICE_PARTS} or fewer read at a glance; give parts that matter only at times a show rule, or a page of their own",
                    parts.len()
                ),
            ));
        }
        for (k, x) in parts.iter().enumerate() {
            let n = |key: &str| x[key].as_f64();
            let (Some(px), Some(py), Some(pw), Some(ph)) = (n("x"), n("y"), n("w"), n("h")) else {
                continue;
            };
            let path = format!("overlays.0.pages.{i}.parts.{k}");
            let c = CENTRE;
            if px < c[0] + c[2] && c[0] < px + pw && py < c[1] + c[3] && c[1] < py + ph {
                out.push(Finding::new(
                    &path,
                    "over_centre",
                    "over the middle of the screen, which the game needs (aim, landing, what is ahead): move it toward an edge",
                ));
            }
            if let Some(k) = x["scale"].as_f64().filter(|k| *k < SMALL_SCALE) {
                out.push(Finding::new(
                    &path,
                    "small_text",
                    format!(
                        "its text is drawn at {}% of the look's size: under {}% it is hard to read over a moving game picture",
                        (k * 100.0).round(),
                        (SMALL_SCALE * 100.0).round()
                    ),
                ));
            }
            let (l, t, r, b) = (px * w, py * h, (1.0 - px - pw) * w, (1.0 - py - ph) * h);
            if [l, t, r, b].iter().any(|e| *e > -0.5 && *e < margin - 0.5) {
                out.push(Finding::new(
                    &path,
                    "near_edge",
                    format!(
                        "within {margin} px of the canvas's edge: screens and capture cut there; keep it {margin} px in"
                    ),
                ));
            }
        }
    }
    out
}
