//! The player's own designs, panels, looks and stream overlays, read from the app's `cockpit-layouts.json` and given
//! out in the Share file format. **Read only**: the app owns the file (its `contract/cockpit.rs`
//! writes it); nothing here opens it for writing.
//!
//! The envelope and its caps are the app's (a test there compares them). What an item may hold is
//! decided by the parsers in TypeScript on every load; here only the fields of the generated tables
//! are passed on, so nothing else a hand-edited file holds leaves with an answer.
//! [`Layouts::export`] gives the same file as the app's `exportDesign`
//! (`tests/fixtures/design-export.gen.json`, written by the TypeScript side).

use super::drafts::Kind;
use super::guide;
use crate::store::{ToolError, ToolResult};
use serde_json::{Map, Value, json};
use starorg_core::appdirs::AppDirs;
use std::collections::BTreeMap;

/// The app's file, in its config folder.
pub const FILE: &str = "cockpit-layouts.json";
pub const MAX_BYTES: usize = 1024 * 1024;
pub const DOC_VERSION: u64 = 1;
pub const MAX_PANELS: usize = 256;
pub const MAX_LOOKS: usize = 64;
pub const MAX_LAYOUTS: usize = 16;
pub const MAX_OVERLAYS: usize = 8;

/// The app's id grammar: 1 to 64 of `a-z A-Z 0-9 _ -`.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// What was found, as the app sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    None,
    Ok,
    Newer,
    Damaged,
}

pub struct Layouts {
    pub rev: u64,
    pub state: State,
    panels: Map<String, Value>,
    looks: Map<String, Value>,
    /// Designs by id, in the file's order.
    designs: Vec<(String, Value)>,
    /// Stream overlays by their place, `overlay-1` to `overlay-8`.
    overlays: Vec<(String, Value)>,
}

/// One item as a Share file.
pub struct Export {
    pub document: Value,
    /// The file's own refs (`u0`, `l0`...) to the ids of the player's items.
    pub own: BTreeMap<String, String>,
    /// Ids it uses that are neither in the file nor ready-made (a content pack's, or gone).
    pub not_included: Vec<String>,
    /// Kinds of element in it this version does not know: their fields are not given out.
    pub newer: Vec<String>,
}

impl Layouts {
    fn empty(state: State) -> Self {
        Self {
            rev: 0,
            state,
            panels: Map::new(),
            looks: Map::new(),
            designs: Vec::new(),
            overlays: Vec::new(),
        }
    }

    pub fn load(dirs: &AppDirs) -> ToolResult<Self> {
        let path = dirs.config.join(FILE);
        match starorg_core::fsutil::read_limited(&path, MAX_BYTES as u64) {
            Ok(None) => Ok(Self::empty(State::None)),
            Ok(Some(b)) => Ok(Self::parse(&b)),
            // Over the cap: as damaged. The error's text names the path, so it is not passed on.
            Err(e) if e.kind() == std::io::ErrorKind::Other => Ok(Self::empty(State::Damaged)),
            Err(e) => Err(ToolError(format!(
                "the player's designs cannot be read ({})",
                e.kind()
            ))),
        }
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let Ok(Value::Object(mut doc)) = serde_json::from_slice::<Value>(bytes) else {
            return Self::empty(State::Damaged);
        };
        match doc.get("v").and_then(Value::as_u64) {
            Some(v) if v > DOC_VERSION => return Self::empty(State::Newer),
            Some(DOC_VERSION) => {}
            _ => return Self::empty(State::Damaged),
        }
        let Some(rev) = doc.get("rev").and_then(Value::as_u64) else {
            return Self::empty(State::Damaged);
        };
        let mut items = |key: &str, cap: usize| match doc.remove(key) {
            None => Some(Map::new()),
            Some(Value::Object(m))
                if m.len() <= cap && m.iter().all(|(id, v)| valid_id(id) && v.is_object()) =>
            {
                Some(m)
            }
            _ => None,
        };
        let (panels, looks) = (items("panels", MAX_PANELS), items("looks", MAX_LOOKS));
        let overlays = items("overlay_designs", MAX_OVERLAYS);
        let layouts = match doc.remove("layouts") {
            None => Some(Vec::new()),
            Some(Value::Array(a)) if a.len() <= MAX_LAYOUTS && a.iter().all(Value::is_object) => {
                Some(a)
            }
            _ => None,
        };
        let (Some(panels), Some(looks), Some(layouts), Some(overlays)) =
            (panels, looks, layouts, overlays)
        else {
            return Self::empty(State::Damaged);
        };
        let mut designs: Vec<(String, Value)> = Vec::new();
        for mut l in layouts {
            let id = l["id"].as_str().filter(|s| valid_id(s)).map(str::to_string);
            // Other layout objects (a later kind) and an id used twice are the app's to sort out.
            if let Some(id) = id
                && l["kind"] == "design"
                && !designs.iter().any(|(d, _)| *d == id)
            {
                super::retired::drop_places(&mut l);
                designs.push((id, l));
            }
        }
        Self {
            rev,
            state: State::Ok,
            panels,
            looks,
            designs,
            overlays: overlays
                .into_iter()
                .filter(|(id, v)| overlay_slot(id) && v["kind"] == "overlay")
                .map(|(id, mut v)| {
                    super::retired::drop_parts(&mut v);
                    (id, v)
                })
                .collect(),
        }
    }

    fn get(&self, kind: Kind, id: &str) -> Option<&Value> {
        match kind {
            Kind::Design => self.designs.iter().find(|(d, _)| d == id).map(|(_, v)| v),
            Kind::Overlay => self.overlays.iter().find(|(d, _)| d == id).map(|(_, v)| v),
            Kind::Panel => self.panels.get(id).filter(|p| readable(kind, p)),
            Kind::Look => self.looks.get(id).filter(|l| readable(kind, l)),
        }
    }

    /// Whether the player has this item and this version can read it.
    pub fn has(&self, kind: Kind, id: &str) -> bool {
        self.get(kind, id).is_some()
    }

    /// The items of a kind as a list shows them.
    pub fn list(&self, kind: Kind) -> Vec<Value> {
        let row = |id: &str, v: &Value| {
            let name: String = v["name"].as_str().unwrap_or("").chars().take(40).collect();
            let mut out = json!({"id": id, "name": name});
            match kind {
                Kind::Design => {
                    if let Some(s) = known_shape(&v["hints"]["shape"]) {
                        out["shape"] = s.into();
                    }
                    out["pages"] = v["pages"].as_array().map_or(0, Vec::len).into();
                }
                Kind::Overlay => {
                    out["canvas"] = json!([v["w"].as_u64(), v["h"].as_u64()]);
                    out["pages"] = v["pages"].as_array().map_or(0, Vec::len).into();
                }
                Kind::Panel if readable(kind, v) => {
                    out["elements"] = v["elements"].as_array().map_or(0, Vec::len).into();
                }
                Kind::Look if readable(kind, v) => {}
                _ => out["note"] = "made by a newer version, or damaged: not readable here".into(),
            }
            out
        };
        match kind {
            Kind::Design => self.designs.iter().map(|(id, v)| row(id, v)).collect(),
            Kind::Panel => self.panels.iter().map(|(id, v)| row(id, v)).collect(),
            Kind::Look => self.looks.iter().map(|(id, v)| row(id, v)).collect(),
            Kind::Overlay => self.overlays.iter().map(|(id, v)| row(id, v)).collect(),
        }
    }

    /// One item as a Share file, `None` when it is not there (or not readable).
    pub fn export(&self, kind: Kind, id: &str) -> Option<Export> {
        let item = self.get(kind, id)?;
        let mut own = BTreeMap::new();
        let mut not_included = Vec::new();
        let body = match kind {
            Kind::Panel => json!({"panels": [panel(item)]}),
            Kind::Look => json!({"looks": [look(item)]}),
            Kind::Design => self.design(item, &mut own, &mut not_included),
            Kind::Overlay => self.overlay(item, &mut own, &mut not_included),
        };
        let share = guide::part("share");
        let mut document = json!({"format": share["format"], "version": share["version"], "kind": kind.share_name(),
            "name": item["name"].as_str().unwrap_or(""), "app": env!("CARGO_PKG_VERSION")});
        for (k, v) in body.as_object()? {
            document[k] = v.clone();
        }
        let mut newer = Vec::new();
        for p in document["panels"].as_array().into_iter().flatten() {
            unknown_kinds(p, &mut newer);
        }
        Some(Export {
            document,
            newer,
            own,
            not_included,
        })
    }

    /// A design with the player's panels and looks it uses, ids of this PC replaced (the app's
    /// `exportDesign`).
    fn design(
        &self,
        d: &Value,
        own: &mut BTreeMap<String, String>,
        not_included: &mut Vec<String>,
    ) -> Value {
        let pages = d["pages"].as_array().map_or(&[][..], Vec::as_slice);
        let panel_refs = pages
            .iter()
            .flat_map(|p| p["panels"].as_array().into_iter().flatten())
            .flat_map(|x| {
                std::iter::once(&x["panel"]).chain(x["tabs"].as_array().into_iter().flatten())
            })
            .filter_map(Value::as_str)
            .collect();
        let look_refs = std::iter::once(&d["hints"]["look"])
            .chain(pages.iter().map(|p| &p["look"]))
            .filter_map(Value::as_str)
            .collect();
        let Carried {
            panels,
            looks,
            pmap,
            lmap,
        } = self.carried(panel_refs, look_refs, own, not_included);

        let mut out = prune(d, guide::table(&guide::part("topics")["screens"]["design"]));
        if let Some(o) = out.as_object_mut() {
            o.remove("pack_items");
        }
        out["id"] = "d0".into();
        rename(&mut out["hints"], "look", &lmap);
        let mut page_ids = BTreeMap::new();
        for (i, p) in out["pages"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let id = format!("page-{}", i + 1);
            if let Some(old) = p["id"].as_str() {
                page_ids.insert(old.to_string(), id.clone());
            }
            p["id"] = id.into();
            rename(p, "look", &lmap);
            let mut places = BTreeMap::new();
            for (k, x) in p["panels"].as_array_mut().into_iter().flatten().enumerate() {
                let id = format!("p{}", k + 1);
                if let Some(old) = x["id"].as_str() {
                    places.insert(old.to_string(), id.clone());
                }
                x["id"] = id.into();
                rename(x, "panel", &pmap);
                // Not by index: that would write an empty field into a place without tabs.
                let tabs = x.get_mut("tabs").and_then(Value::as_array_mut);
                for t in tabs.into_iter().flatten() {
                    if let Some(id) = t.as_str().and_then(|t| pmap.get(t)) {
                        *t = id.as_str().into();
                    }
                }
            }
            for items in p["forms"]
                .as_object_mut()
                .into_iter()
                .flat_map(|f| f.values_mut())
            {
                for it in items.as_array_mut().into_iter().flatten() {
                    rename(it, "p", &places);
                }
            }
        }
        for p in out["pages"].as_array_mut().into_iter().flatten() {
            match p["parent"].as_str().and_then(|x| page_ids.get(x)) {
                Some(id) => p["parent"] = id.as_str().into(),
                None => {
                    if let Some(o) = p.as_object_mut() {
                        o.remove("parent");
                    }
                }
            }
        }
        if let Some(l) = out.get_mut("logic").and_then(Value::as_object_mut) {
            if let Some(rules) = l.get_mut("rules").and_then(Value::as_array_mut) {
                rules.retain(|r| r["page"].as_str().is_some_and(|p| page_ids.contains_key(p)));
                for r in rules {
                    rename(r, "page", &page_ids);
                }
            }
            let default = l
                .get("default")
                .and_then(Value::as_str)
                .and_then(|p| page_ids.get(p))
                .cloned();
            l.insert("default".into(), json!(default));
        }
        json!({"panels": panels, "looks": looks, "layouts": [out]})
    }

    /// The player's panels and looks that `panel_refs` and `look_refs` name, and what the file calls
    /// them.
    fn carried(
        &self,
        panel_refs: Vec<&str>,
        look_refs: Vec<&str>,
        own: &mut BTreeMap<String, String>,
        not_included: &mut Vec<String>,
    ) -> Carried {
        let mut collect = |refs: Vec<&str>, kind: Kind, letter: char, out: &mut Vec<Value>| {
            let mut names: BTreeMap<String, String> = BTreeMap::new();
            for r in refs {
                if names.contains_key(r) || not_included.iter().any(|x| x == r) {
                    continue;
                }
                if let Some(v) = self.get(kind, r) {
                    let short = format!("{letter}{}", out.len());
                    out.push(if kind == Kind::Panel {
                        panel(v)
                    } else {
                        look(v)
                    });
                    names.insert(r.into(), short.clone());
                    own.insert(short, r.into());
                } else if !guide::ready_made(kind).contains_key(r) && valid_id(r) {
                    not_included.push(r.into());
                }
            }
            names
        };
        let (mut panels, mut looks) = (Vec::new(), Vec::new());
        let pmap = collect(panel_refs, Kind::Panel, 'u', &mut panels);
        let lmap = collect(look_refs, Kind::Look, 'l', &mut looks);
        Carried {
            panels,
            looks,
            pmap,
            lmap,
        }
    }

    /// An overlay the same way (the app's `exportOverlay`): its CrimeStat and sound switches are the
    /// player's own and never leave.
    fn overlay(
        &self,
        d: &Value,
        own: &mut BTreeMap<String, String>,
        not_included: &mut Vec<String>,
    ) -> Value {
        let pages = d["pages"].as_array().map_or(&[][..], Vec::as_slice);
        let panel_refs = pages
            .iter()
            .flat_map(|p| p["parts"].as_array().into_iter().flatten())
            .filter_map(|x| x["panel"].as_str())
            .collect();
        let look_refs = std::iter::once(&d["look"])
            .chain(pages.iter().map(|p| &p["look"]))
            .filter_map(Value::as_str)
            .collect();
        let Carried {
            panels,
            looks,
            pmap,
            lmap,
        } = self.carried(panel_refs, look_refs, own, not_included);
        let mut out = prune(d, guide::table(item_table(Kind::Overlay)));
        if let Some(o) = out.as_object_mut() {
            o.remove("crime_stat");
            o.remove("sound");
        }
        out["id"] = "d0".into();
        rename(&mut out, "look", &lmap);
        for p in out["pages"].as_array_mut().into_iter().flatten() {
            rename(p, "look", &lmap);
            for x in p["parts"].as_array_mut().into_iter().flatten() {
                rename(x, "panel", &pmap);
            }
        }
        json!({"panels": panels, "looks": looks, "overlays": [out]})
    }
}

/// The items a file carries, and its names for them.
struct Carried {
    panels: Vec<Value>,
    looks: Vec<Value>,
    pmap: BTreeMap<String, String>,
    lmap: BTreeMap<String, String>,
}

/// The places a stream overlay is kept at: its address in OBS ends in it.
fn overlay_slot(id: &str) -> bool {
    id.strip_prefix("overlay-")
        .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'8']))
}

/// `o[key]` by `names`, when it has a new name there.
fn rename(o: &mut Value, key: &str, names: &BTreeMap<String, String>) {
    if let Some(v) = o.get_mut(key)
        && let Some(n) = v.as_str().and_then(|s| names.get(s))
    {
        *v = n.clone().into();
    }
}

fn known_shape(v: &Value) -> Option<&str> {
    let s = v.as_str()?;
    guide::part("topics")["screens"]["shapes"]
        .get(s)
        .is_some()
        .then_some(s)
}

/// Whether a panel or look says it is one, of a version this build reads.
fn readable(kind: Kind, v: &Value) -> bool {
    let t = item_table(kind);
    ["format", "version"]
        .iter()
        .all(|k| t[*k]["of"][0] == v[*k])
}

fn item_table(kind: Kind) -> &'static Value {
    let topics = guide::part("topics");
    match kind {
        Kind::Design => &topics["screens"]["design"],
        Kind::Panel => &topics["panels"]["panel"],
        Kind::Look => &topics["looks"]["look"],
        Kind::Overlay => &topics["overlays"]["overlay"],
    }
}

fn panel(v: &Value) -> Value {
    prune(v, guide::table(item_table(Kind::Panel)))
}

fn look(v: &Value) -> Value {
    prune(v, guide::table(item_table(Kind::Look)))
}

/// `v` with only the fields its table names, at every level.
fn prune(v: &Value, fields: &'static Map<String, Value>) -> Value {
    let kept = v.as_object().into_iter().flatten().filter_map(|(k, x)| {
        let f = fields.get(k)?;
        Some((k.clone(), field(f, x)?))
    });
    Value::Object(kept.collect())
}

/// One field as its table describes it: a hand-edited file can hold anything in its place, and what
/// the app would not read is not given out either.
fn field(f: &'static Value, x: &Value) -> Option<Value> {
    let entries = |of: &dyn Fn(&Value) -> Option<Value>| {
        x.as_array().map(|a| a.iter().filter_map(of).collect())
    };
    match f["t"].as_str()? {
        "elements" => entries(&element),
        "list" => match f.get("fields") {
            Some(t) => entries(&|e| e.is_object().then(|| prune(e, guide::table(t)))),
            None => entries(&scalar),
        },
        "object" => {
            (x.is_object() && f["fields"].is_object()).then(|| prune(x, guide::table(&f["fields"])))
        }
        "at" | "numbers" | "colours" | "ids" => entries(&scalar),
        "map" => {
            let kept = x.as_object()?.iter().filter(|(_, v)| v.is_string());
            Some(Value::Object(
                kept.map(|(k, v)| (k.clone(), v.clone())).collect(),
            ))
        }
        "rule" => rule(x),
        _ => scalar(x),
    }
}

fn scalar(v: &Value) -> Option<Value> {
    (!v.is_array() && !v.is_object()).then(|| v.clone())
}

/// A rule from the keys a rule has.
fn rule(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let mut out = Map::new();
    for (k, x) in o {
        let kept = match k.as_str() {
            "all" | "any" => x
                .as_array()
                .map(|a| a.iter().filter_map(rule).collect::<Value>()),
            "between" => x
                .as_array()
                .map(|a| a.iter().filter_map(scalar).collect::<Value>()),
            "signal" | "is" | "not" | "above" | "below" => scalar(x),
            _ => None,
        };
        if let Some(x) = kept {
            out.insert(k.clone(), x);
        }
    }
    Some(Value::Object(out))
}

/// The kinds of element in a panel that this version does not know, each once.
fn unknown_kinds(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| unknown_kinds(x, out)),
        Value::Object(o) => {
            // An element is what has a kind and a place.
            if let (Some(k), true) = (o.get("kind").and_then(Value::as_str), o.contains_key("at"))
                && !guide::table(guide::part("elements")).contains_key(k)
                && !out.iter().any(|x| x == k)
            {
                out.push(k.into());
            }
            o.values().for_each(|x| unknown_kinds(x, out));
        }
        _ => {}
    }
}

/// An element with the fields of its kind; one of a kind this build does not know keeps only its
/// kind and place, as in a shared file. One that left the app is left out.
fn element(v: &Value) -> Option<Value> {
    let kind = v["kind"]
        .as_str()
        .filter(|k| !super::retired::is_retired_kind(k))?;
    let Some(e) = guide::table(guide::part("elements")).get(kind) else {
        let at: Value = v["at"].as_array()?.iter().filter_map(scalar).collect();
        return super::check::plain_word(kind).then(|| json!({"kind": kind, "at": at}));
    };
    let common = guide::table(&guide::part("topics")["panels"]["element"]);
    let mut out = json!({ "kind": kind });
    for part in [prune(v, common), prune(v, guide::table(&e["fields"]))] {
        for (k, x) in part.as_object()? {
            out[k] = x.clone();
        }
    }
    Some(out)
}
