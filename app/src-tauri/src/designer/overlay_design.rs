//! An overlay design served to the stream overlay (docs/plans/specs/overlay-designer.md): the
//! saved design read by allowlist (the twin of `app/src/lib/designer/overlayDesigns.ts`; both read
//! `fixtures/overlay-design.json`), what its page is told, and which page and parts show now.
//!
//! - The page gets the canvas size, the looks, and each page's parts with their place, effect and
//!   panel. Panels go through [`project_panel_for`], as a panel overlay's do: buttons as state
//!   lamps, no action name, nothing of the identity class. A part whose panel is gone is left out.
//! - The parts about a relay's teammates are left out of every design read here. Only the game
//!   overlay (crate::game_overlay), a window on the player's own screen, sets
//!   `privacy.teammates` before [`serve`], and `privacy.position`: Navigation's parts, whose
//!   `nav.*` values reach it only as its answer holds them.
//! - The rules a part shows by and the page logic stay here. The page is told the outcome only
//!   ([`View`]), and gets values for the parts on it only ([`Serving::ids`]).
//! - Rules are read against the values the page could get ([`rule_values`]): with CrimeStat off, a
//!   rule on a CrimeStat signal never holds, so a part coming and going does not give it away.
//! - While nothing streams, only a part whose rule holds on `game.link` alone shows (and the alerts
//!   part, empty until there is a card), and the page stays where it is.
//!
//! Pure: the clock is passed in. Tests in this file.

use super::panel_overlay::{
    PanelPrivacy, clean_text, may_serve, project_look, project_panel_for, served_values,
};
use super::rules::{self, Rule};
use serde_json::{Map, Value as Json, json};
use starorg_relay::team::{Member, Row, Team, TeamLink};
use std::collections::{BTreeMap, BTreeSet};

/// The fixed slots an overlay design may take (routes are exact: `/d/<slot>`).
pub const DESIGN_SLOTS: [&str; 8] = [
    "overlay-1",
    "overlay-2",
    "overlay-3",
    "overlay-4",
    "overlay-5",
    "overlay-6",
    "overlay-7",
    "overlay-8",
];
pub const MAX_PAGES: usize = 8;
pub const MAX_PARTS: usize = 12;
pub const MAX_LOGIC_RULES: usize = 16;
pub const WAIT_MS_DEFAULT: i64 = 1000;
pub const WAIT_MS_MAX: i64 = 10_000;
const CANVAS_W: (u64, u64) = (320, 7680);
const CANVAS_H: (u64, u64) = (180, 7680);
const MIN_PART: f64 = 0.01;
const EFFECTS: [&str; 3] = ["none", "fade", "slide"];
/// A part's own size (overlayDesigns.ts `PART_SCALE`).
const PART_SCALE: (f64, f64) = (0.4, 3.0);
const SCAN: usize = 1000;
const LINK: &str = "game.link";
const SHIP_CLASS: &str = "ship.class";

pub fn is_design_slot(id: &str) -> bool {
    DESIGN_SLOTS.contains(&id)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: String,
    /// `None`: the alerts in words.
    pub panel: Option<String>,
    /// x, y, width and height as fractions of the canvas.
    pub at: [f64; 4],
    pub show: Option<Rule>,
    pub effect: &'static str,
    /// Its own size, times the canvas's type size: within `PART_SCALE`, 1 when absent.
    pub scale: f64,
    /// Its panel without title, plate and frame ("No box"). Never on the alerts.
    pub bare: bool,
    /// The party list's options for this part only (Build on screen); `None`: as its panel says.
    pub party: Option<Party>,
}

/// A part's own party list options, put on every party element of its panel by the page
/// (overlayDesigns.ts `PartyOpts`, partOptions.ts `withParty`). All four when present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Party {
    pub hide_me: bool,
    pub squads: bool,
    pub my_squad_first: bool,
    pub my_squad_only: bool,
}

impl Party {
    /// Read as the TypeScript side reads it: an object; a key that is not a boolean takes the
    /// panel's default (listed, grouped, own squad first, not only it).
    fn read(v: Option<&Json>) -> Option<Self> {
        let o = v?.as_object()?;
        let b = |k: &str, d: bool| o.get(k).and_then(Json::as_bool).unwrap_or(d);
        Some(Self {
            hide_me: b("hide_me", false),
            squads: b("squads", true),
            my_squad_first: b("my_squad_first", true),
            my_squad_only: b("my_squad_only", false),
        })
    }

    pub fn to_json(self) -> Json {
        json!({
            "hide_me": self.hide_me, "squads": self.squads,
            "my_squad_first": self.my_squad_first, "my_squad_only": self.my_squad_only,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: String,
    pub name: String,
    pub look: Option<String>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Logic {
    pub on: bool,
    pub rules: Vec<(Rule, String)>,
    pub default: Option<String>,
    pub wait_ms: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub id: String,
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub look: String,
    pub follow_maker: bool,
    /// Its own instruments over any look (a word of the page's list; the page checks it).
    pub instrument: Option<String>,
    pub privacy: PanelPrivacy,
    pub sound: bool,
    pub pages: Vec<Page>,
    pub logic: Option<Logic>,
}

impl Design {
    pub fn has_alerts(&self) -> bool {
        self.pages
            .iter()
            .any(|p| p.parts.iter().any(|x| x.panel.is_none()))
    }

    /// The page plays alert sounds: its switch is on and it shows alerts.
    pub fn plays_sound(&self) -> bool {
        self.sound && self.has_alerts()
    }
}

fn id_of(v: Option<&Json>) -> Option<String> {
    v.and_then(Json::as_str)
        .filter(|s| crate::contract::cockpit::valid_id(s))
        .map(str::to_owned)
}

fn r5(n: f64) -> f64 {
    (n * 1e5).round() / 1e5
}

/// A part's size read as the TypeScript side reads it: a number kept within `PART_SCALE`, three
/// decimals; anything else 1.
fn scale_of(v: Option<&Json>) -> f64 {
    v.and_then(Json::as_f64)
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| {
            (v.clamp(PART_SCALE.0, PART_SCALE.1) * 1e3).round() / 1e3
        })
}

fn rect(o: &Map<String, Json>) -> Option<[f64; 4]> {
    let n = |k: &str| {
        o.get(k)?
            .as_f64()
            .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
    };
    let (x, y, w, h) = (n("x")?, n("y")?, n("w")?, n("h")?);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (w, h) = (r5(w.max(MIN_PART)), r5(h.max(MIN_PART)));
    Some([r5(x.min(1.0 - w)), r5(y.min(1.0 - h)), w, h])
}

fn part(v: &Json, have: &[Part]) -> Option<Part> {
    let o = v.as_object()?;
    let id = id_of(o.get("id")).filter(|id| have.iter().all(|p| p.id != *id))?;
    let at = rect(o)?;
    let panel = id_of(o.get("panel"));
    let alerts = o.get("alerts") == Some(&Json::Bool(true));
    if alerts == panel.is_some() || (alerts && have.iter().any(|p| p.panel.is_none())) {
        return None;
    }
    // A rule that cannot be read leaves its part out: without it the part would always show.
    let show = match o.get("show") {
        None => None,
        Some(r) => Some(rules::validate(r).ok()?),
    };
    let effect = o
        .get("effect")
        .and_then(Json::as_str)
        .and_then(|e| EFFECTS.into_iter().find(|x| *x == e))
        .unwrap_or("fade");
    // The alerts have no party list.
    let party = panel.as_ref().and(Party::read(o.get("party")));
    let bare = panel.is_some() && o.get("bare") == Some(&Json::Bool(true));
    Some(Part {
        id,
        panel,
        at,
        show,
        effect,
        scale: scale_of(o.get("scale")),
        bare,
        party,
    })
}

fn free_id(base: &str, have: &[Page]) -> String {
    let taken = |id: &str| have.iter().any(|p| p.id == id);
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

fn list<'a>(o: &'a Map<String, Json>, k: &str) -> impl Iterator<Item = &'a Json> + use<'a> {
    o.get(k)
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .take(SCAN)
}

fn logic(v: &Json, pages: &[Page]) -> Option<Logic> {
    let o = v.as_object()?;
    let there = |id: &str| pages.iter().any(|p| p.id == id);
    let mut out = Vec::new();
    for r in list(o, "rules") {
        if out.len() >= MAX_LOGIC_RULES {
            break;
        }
        let Some(page) = r
            .get("page")
            .and_then(Json::as_str)
            .filter(|p| there(p))
            .map(str::to_owned)
        else {
            continue;
        };
        if let Some(Ok(when)) = r.get("when").map(rules::validate) {
            out.push((when, page));
        }
    }
    Some(Logic {
        on: o.get("on") != Some(&Json::Bool(false)),
        rules: out,
        default: o
            .get("default")
            .and_then(Json::as_str)
            .filter(|p| there(p))
            .map(str::to_owned),
        wait_ms: o
            .get("wait_ms")
            .and_then(Json::as_f64)
            .filter(|n| n.fract() == 0.0 && (0.0..=WAIT_MS_MAX as f64).contains(n))
            .map_or(WAIT_MS_DEFAULT, |n| n as i64),
    })
}

/// A saved design read by allowlist; `None` when it is not one.
pub fn read(id: &str, v: &Json) -> Option<Design> {
    let o = v
        .as_object()
        .filter(|o| o.get("kind").and_then(Json::as_str) == Some("overlay"))?;
    let name = |v: Option<&Json>, or: String| v.and_then(|v| clean_text(v, 40)).unwrap_or(or);
    let dim = |k: &str, (lo, hi): (u64, u64), d: u32| {
        o.get(k)
            .and_then(Json::as_f64)
            .filter(|n| n.fract() == 0.0 && (lo as f64..=hi as f64).contains(n))
            .map_or(d, |n| n as u32)
    };
    let mut pages: Vec<Page> = Vec::new();
    for p in list(o, "pages") {
        if pages.len() >= MAX_PAGES {
            break;
        }
        let Some(p) = p.as_object() else { continue };
        let nth = pages.len() + 1;
        let own = id_of(p.get("id")).unwrap_or_else(|| format!("page-{nth}"));
        let page_id = if pages.iter().any(|x| x.id == own) {
            free_id(&format!("page-{nth}"), &pages)
        } else {
            own
        };
        let mut parts = Vec::new();
        for x in list(p, "parts") {
            if parts.len() >= MAX_PARTS {
                break;
            }
            parts.extend(part(x, &parts));
        }
        pages.push(Page {
            id: page_id,
            name: name(p.get("name"), format!("Page {nth}")),
            look: id_of(p.get("look")),
            parts,
        });
    }
    if pages.is_empty() {
        pages.push(Page {
            id: "page-1".into(),
            name: "Page 1".into(),
            look: None,
            parts: Vec::new(),
        });
    }
    let on = |k: &str| o.get(k) == Some(&Json::Bool(true));
    Some(Design {
        id: id.to_owned(),
        name: name(o.get("name"), "Overlay".into()),
        w: dim("w", CANVAS_W, 1920),
        h: dim("h", CANVAS_H, 1080),
        look: id_of(o.get("look")).unwrap_or_else(|| "hud".into()),
        follow_maker: on("follow_maker"),
        instrument: o
            .get("instrument")
            .and_then(Json::as_str)
            .filter(|w| !w.is_empty() && w.len() <= 24 && w.bytes().all(|b| b.is_ascii_lowercase()))
            .map(str::to_owned),
        privacy: PanelPrivacy {
            crime_stat: on("crime_stat"),
            // A design has no Teammates switch: `serve` leaves those parts out of every stream.
            teammates: false,
            // Nor where the player is: only the game overlay sets it, after `read`.
            position: false,
            // Nor the server the player is on, likewise.
            server: false,
        },
        sound: on("sound"),
        logic: o.get("logic").and_then(|l| logic(l, &pages)),
        pages,
    })
}

/// The designs saved in `overlay_designs`, by slot; anything else is ignored.
pub fn designs(map: &BTreeMap<String, Json>) -> Vec<Design> {
    DESIGN_SLOTS
        .into_iter()
        .filter_map(|s| read(s, map.get(s)?))
        .collect()
}

/// A built-in panel's document: the app's own list, as the design guide carries it.
fn builtin_panel(id: &str) -> Option<&'static Json> {
    use starorg_mcp::designs::{drafts::Kind, guide::ready_made};
    ready_made(Kind::Panel).get(id)?["document"]["panels"].get(0)
}

/// What a design serves: the page's config, and what stays here.
#[derive(Debug, Clone, PartialEq)]
pub struct Serving {
    pub config: Json,
    pub design: Design,
    /// The signals each part's panel reads (page id, part id), those a page may get.
    ids: BTreeMap<(String, String), BTreeSet<String>>,
    /// The signals the rules read, those a page may get.
    rule_ids: BTreeSet<String>,
}

impl Serving {
    /// The parts of `page` its page is given, with their places (fractions of the canvas).
    pub fn placed(&self, page: &str) -> Vec<(String, [f64; 4])> {
        self.design
            .pages
            .iter()
            .filter(|p| p.id == page)
            .flat_map(|p| p.parts.iter().map(move |x| (p, x)))
            .filter(|(p, x)| self.has(p, x))
            .map(|(_, x)| (x.id.clone(), x.at))
            .collect()
    }

    /// The part is drawn: the alerts in words, or a panel that is there.
    fn has(&self, p: &Page, x: &Part) -> bool {
        x.panel.is_none() || self.ids.contains_key(&(p.id.clone(), x.id.clone()))
    }

    /// Whether a part that shows over the live game draws anything there, with `read` the values
    /// its page gets. It draws nothing as a panel of Navigation parts with nothing to guide by and
    /// no title of the player's own (nav.ts `navGone`, `ownNavTitle`), or as an untitled panel of
    /// team parts each of which has nothing to draw from `team` (team.ts `teamHidden`, panel.ts
    /// `isBare`; [`team_draws`]). `team` is asked only for such a panel; `None`: no relay. When
    /// it is not sure, a part draws.
    pub fn draws(
        &self,
        page: &str,
        part: &str,
        read: &BTreeMap<String, Json>,
        team: &dyn Fn() -> Option<Team>,
    ) -> bool {
        let of = |v: &Json, id: &str| {
            v.as_array()
                .and_then(|a| a.iter().find(|x| x["id"].as_str() == Some(id)))
                .cloned()
        };
        let Some(n) = of(&self.config["pages"], page)
            .and_then(|p| of(&p["parts"], part))
            .and_then(|x| x["panel"].as_u64())
        else {
            return true;
        };
        let panel = &self.config["panels"][n as usize];
        let shapes = panel["shapes"].as_object().into_iter().flatten();
        let els: Vec<&Json> = std::iter::once(&panel["elements"])
            .chain(shapes.map(|(_, s)| &s["elements"]))
            .filter_map(Json::as_array)
            .flatten()
            .collect();
        let kinds: Vec<&str> = els
            .iter()
            .map(|e| e["kind"].as_str().unwrap_or(""))
            .collect();
        let title = panel["title"].as_str().filter(|t| !t.is_empty());
        if kinds.is_empty() {
            return true;
        }
        if kinds
            .iter()
            .all(|k| matches!(*k, "nav_strip" | "nav_radar"))
        {
            let gone = |k: &str| match k {
                "nav_strip" => !read.get("nav.dest").is_some_and(Json::is_string),
                _ => !read
                    .get("nav.quality")
                    .and_then(|q| q["key"].as_str())
                    .is_some_and(|k| k != "none"),
            };
            let own = title.is_some_and(|t| !["Way to go", "Around you"].contains(&t));
            return own || !kinds.iter().all(|k| gone(k));
        }
        let teamed = kinds
            .iter()
            .all(|k| super::panel_overlay::TEAM_KINDS.contains(k));
        if !teamed || title.is_some() {
            return true;
        }
        team().is_some_and(|t| els.iter().any(|e| team_draws(e, &t)))
    }
}

/// Whether one team part draws over the live game (team.ts `teamHidden` with `emptyText`): only on
/// a live link, and then a party or fleet that lists somebody besides the player, a called target,
/// a running call for help (the player's own too), or the player's squad. Not sure: it draws.
pub fn team_draws(el: &Json, t: &Team) -> bool {
    if t.link != TeamLink::Live {
        return false;
    }
    let other = |m: &Member| !m.me && m.row != Row::Left;
    match el["kind"].as_str().unwrap_or("") {
        "party" => t.members.iter().any(other),
        "fleet" => t
            .fleet
            .iter()
            .filter_map(|&i| t.members.get(usize::from(i)))
            .any(other),
        "target" => t.target.is_some(),
        "help" => t
            .members
            .iter()
            .any(|m| m.help.as_ref().is_some_and(|h| h.left_s > 0)),
        "squad" => t
            .my_squad
            .as_ref()
            .is_some_and(|id| t.squads.iter().any(|q| q.id == *id)),
        _ => true,
    }
}

/// A design projected for its page. Panels are named by a number, so a page's config holds each
/// once however often it is placed.
pub fn serve(
    design: Design,
    panels: &BTreeMap<String, Json>,
    looks: &BTreeMap<String, Json>,
) -> Serving {
    let look = |id: &str| match looks.get(id).and_then(project_look) {
        Some(l) => json!({ "doc": l }),
        None => json!({ "builtin": id }),
    };
    let mut drawn: Vec<Json> = Vec::new();
    // Per panel id: its number and signals; `None`: gone or not readable.
    let mut seen: BTreeMap<String, Option<(usize, BTreeSet<String>)>> = BTreeMap::new();
    let mut ids = BTreeMap::new();
    let mut rule_ids = BTreeSet::new();
    let mut note = |r: &Rule| {
        let mut out = Vec::new();
        rules::signals(r, &mut out);
        rule_ids.extend(out.into_iter().filter(|id| may_serve(id, design.privacy)));
    };
    let mut pages = Vec::new();
    for p in &design.pages {
        let mut parts = Vec::new();
        for x in &p.parts {
            let mut j = json!({
                "id": x.id, "x": x.at[0], "y": x.at[1], "w": x.at[2], "h": x.at[3],
                "effect": x.effect,
            });
            // Only when not 1, so a page of an older build reads what it always did.
            if x.scale != 1.0 {
                j["scale"] = json!(x.scale);
            }
            if x.bare {
                j["bare"] = json!(true);
            }
            // Only when the part has its own, as `scale`.
            if let Some(o) = x.party {
                j["party"] = o.to_json();
            }
            match &x.panel {
                None => {
                    j["alerts"] = json!(true);
                }
                Some(id) => {
                    let found = seen.entry(id.clone()).or_insert_with(|| {
                        let v = panels.get(id).or_else(|| builtin_panel(id))?;
                        let got = project_panel_for(v, design.privacy)?;
                        drawn.push(got.panel);
                        let reads = got
                            .signals
                            .into_iter()
                            .filter(|s| may_serve(s, design.privacy))
                            .collect();
                        Some((drawn.len() - 1, reads))
                    });
                    let Some((n, reads)) = found else { continue };
                    j["panel"] = json!(n);
                    ids.insert((p.id.clone(), x.id.clone()), reads.clone());
                }
            }
            if let Some(r) = &x.show {
                note(r);
            }
            parts.push(j);
        }
        let mut j = json!({ "id": p.id, "parts": parts });
        if let Some(l) = &p.look {
            j["look"] = look(l);
        }
        pages.push(j);
    }
    for (r, _) in design.logic.iter().flat_map(|l| &l.rules) {
        note(r);
    }
    Serving {
        config: json!({
            "id": design.id, "name": design.name, "w": design.w, "h": design.h,
            "look": look(&design.look), "follow_maker": design.follow_maker,
            "instrument": design.instrument,
            "sound": design.plays_sound(), "panels": drawn, "pages": pages,
        }),
        design,
        ids,
        rule_ids,
    }
}

/// One served value as a rule reads it (the twin of `values.ts` `ruleValue`): a scalar, a state's
/// key, whether an alert is active, a count; anything else is no value.
pub fn rule_value(v: &Json) -> Option<Json> {
    match v {
        Json::Bool(_) | Json::Number(_) | Json::String(_) => Some(v.clone()),
        Json::Object(o) if o.contains_key("special") => None,
        Json::Object(o) => o
            .get("key")
            .filter(|k| k.is_string())
            .or_else(|| o.get("active").filter(|a| a.is_boolean()))
            .or_else(|| o.get("count").filter(|c| c.is_number()))
            .cloned(),
        _ => None,
    }
}

/// Links that carry current values (`sample`: the overlay's made-up ones).
pub fn is_live(link: &str) -> bool {
    matches!(link, "streaming" | "replay" | "sample")
}

/// What the rules read: the values the page could get, `game.link` alone while nothing streams.
pub fn rule_values(
    s: &Serving,
    values: &BTreeMap<String, Json>,
    live: bool,
) -> BTreeMap<String, Json> {
    let mut ids = s.rule_ids.clone();
    ids.retain(|id| live || id == LINK);
    served_values(values, &ids, s.design.privacy)
        .into_iter()
        .filter_map(|(k, v)| Some((k, rule_value(&v)?)))
        .collect()
}

/// Page logic's state, one for every page open on a slot (`pageLogic.ts` `FollowState`, without
/// picks by hand: an overlay has no page keys).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Follow {
    shown: String,
    pending: Option<(String, i64)>,
}

/// One step of page logic (`pageLogic.ts` `followStep`): the wanted page shows once it has been
/// wanted for `wait_ms`. The first step takes it at once. Without page logic (none, or off) the
/// first page shows, as the editor says and `overlayUse.ts` `pageNow` previews: an overlay has no
/// page keys to have picked another.
pub fn follow(d: &Design, s: Follow, values: &BTreeMap<String, Json>, now: i64) -> Follow {
    let first = d.pages.first().map(|p| p.id.clone()).unwrap_or_default();
    let known = d.pages.iter().any(|p| p.id == s.shown);
    let stay = |shown: String| Follow {
        shown,
        pending: None,
    };
    let want = match d.logic.as_ref().filter(|l| l.on) {
        None => return stay(first),
        Some(l) => l
            .rules
            .iter()
            .find(|(r, _)| rules::eval(r, values))
            .map(|(_, p)| p.clone())
            .or_else(|| l.default.clone())
            .unwrap_or(first),
    };
    let wait = d.logic.as_ref().map_or(0, |l| l.wait_ms);
    if !known || want == s.shown || wait <= 0 {
        return stay(want);
    }
    match s.pending {
        // A clock that stepped back starts the wait again.
        Some((p, since)) if p == want && now >= since => {
            if now - since >= wait {
                stay(want)
            } else {
                Follow {
                    shown: s.shown,
                    pending: Some((p, since)),
                }
            }
        }
        _ => Follow {
            shown: s.shown,
            pending: Some((want, now)),
        },
    }
}

/// The page shown and its parts that show now.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub page: String,
    pub parts: Vec<String>,
}

impl View {
    pub fn to_json(&self) -> Json {
        json!({ "page": self.page, "parts": self.parts })
    }
}

/// Which page and parts show. While nothing streams the page stays, and only parts that ask for the
/// link by rule can show.
pub fn view(
    s: &Serving,
    f: Follow,
    values: &BTreeMap<String, Json>,
    live: bool,
    now: i64,
) -> (Follow, View) {
    let read = rule_values(s, values, live);
    let f = if live || f.shown.is_empty() {
        follow(&s.design, f, &read, now)
    } else {
        f
    };
    let page = s
        .design
        .pages
        .iter()
        .find(|p| p.id == f.shown)
        .or(s.design.pages.first());
    let parts = page
        .into_iter()
        .flat_map(|p| p.parts.iter().map(move |x| (p, x)))
        .filter(|(p, x)| s.has(p, x))
        .filter(|(_, x)| match &x.show {
            Some(r) => rules::eval(r, &read),
            // The alerts part is empty until there is a card, a test one too.
            None => live || x.panel.is_none(),
        })
        .map(|(_, x)| x.id.clone())
        .collect();
    let shown = page.map(|p| p.id.clone()).unwrap_or_default();
    (f, View { page: shown, parts })
}

/// The values a page gets for this view: what the panels on it read, the link, and the ship's
/// class when the design follows its maker's colours.
pub fn view_values(
    s: &Serving,
    v: &View,
    values: &BTreeMap<String, Json>,
) -> BTreeMap<String, Json> {
    let mut ids = BTreeSet::from([LINK.to_owned()]);
    if s.design.follow_maker {
        ids.insert(SHIP_CLASS.into());
    }
    for p in &v.parts {
        ids.extend(
            s.ids
                .get(&(v.page.clone(), p.clone()))
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    served_values(values, &ids, s.design.privacy)
}

impl View {
    /// The alerts in words show now.
    pub fn alerts(&self, d: &Design) -> bool {
        d.pages
            .iter()
            .filter(|p| p.id == self.page)
            .flat_map(|p| &p.parts)
            .any(|x| x.panel.is_none() && self.parts.contains(&x.id))
    }
}

#[cfg(test)]
#[path = "overlay_design_tests.rs"]
mod tests;
