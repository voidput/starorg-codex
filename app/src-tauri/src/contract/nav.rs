//! Navigation in contract form (`starorg_nav`; docs/plans/specs/nav-game-overlay.md): which regions
//! and places of a body are in light, and when that changes. Self-contained like
//! [`super::joysticks`]. Mirrored in `app/src/lib/contract/nav.ts`.
//!
//! Three commands over data inside the app (`nav_daylight`, `nav_read`, `nav_way`), and five over the
//! live guidance ([`crate::navlive`]): one destination and the last read position, in memory while
//! the plugin is on, never logged, saved or sent. Only a correction of a body's turn is saved, in
//! degrees. While the plugin is off all are refused.

use super::types::*;
use super::{BackendState, run};
use crate::navlive::{Clipboard, NavHost, Now};
use serde::{Deserialize, Serialize};
use starorg_nav::body::{CorrectError, host_of};
use starorg_nav::live::{FixError, HereError, Lost, Step};
use starorg_nav::parse::showlocation;
use starorg_nav::places::{Destination, KINDS, Query, atlas, kind_label};
use starorg_nav::{Body, Clock, Quality, Vec3, daylight, guide, lat_lon};
use std::sync::Arc;

/// The body the page opens on (owner, 2026-12-25).
pub const HOME_BODY: &str = "Nyx1";
/// `what` for a body's named regions; any other value is a kind of place.
pub const REGIONS: &str = "regions";
/// Every kind of place.
pub const ALL: &str = "all";
/// Rows in one answer. The rest are counted in `total`.
pub const ROW_LIMIT: usize = 200;
const TEXT_LIMIT: usize = 80;

/// `nav_daylight`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavDaylightRequest {
    pub body: String,
    /// [`REGIONS`], [`ALL`] or a kind id.
    pub what: String,
    /// Words the name, kind or surroundings must have; empty: no filter.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavBody {
    pub id: String,
    pub name: String,
    pub system: String,
    pub places: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavKind {
    pub id: String,
    pub label: String,
    pub count: usize,
}

/// One region or place, and its light at `at_ms` of the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavRow {
    pub name: String,
    /// The land of a region (`desert`), the kind of a place ("Cave").
    pub sort: String,
    /// The settlement and region around it; may be empty.
    pub near: String,
    pub light: bool,
    /// Local time, 0 to 24; 12 is the star at its highest.
    pub local_hours: f64,
    /// The next sunrise and sunset, milliseconds since 1970; both `null` where the light never
    /// changes.
    pub rise_ms: Option<i64>,
    pub set_ms: Option<i64>,
    pub lat: f64,
    pub lon: f64,
    /// The spot in the body's own frame, metres.
    pub loc: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavDaylight {
    pub body: String,
    pub what: String,
    /// The moment `light` and `local_hours` are for.
    pub at_ms: i64,
    /// One day of the body, from sunrise to sunrise.
    pub day_ms: i64,
    pub bodies: Vec<NavBody>,
    /// What this body has, regions first.
    pub kinds: Vec<NavKind>,
    /// In light first, the most light left on top; then dark, the first to get light on top.
    pub rows: Vec<NavRow>,
    /// Matches, those over [`ROW_LIMIT`] too.
    pub total: usize,
    /// The game build the places come from.
    pub build: String,
}

/// `nav_read`: a pasted place link ([`crate::navlink`]) or `/showlocation` line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavReadRequest {
    pub text: String,
    /// The body on show: its star system is the first a `/showlocation` line is looked up in, as
    /// the line does not name one; the other systems follow.
    pub body: String,
}

/// A spot from a link, or where the player was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavSpot {
    /// From `/showlocation`: the player, at the moment it was read.
    pub here: bool,
    pub body: String,
    pub body_name: String,
    pub loc: [f64; 3],
    /// Metres over the body's radius.
    pub alt: f64,
    pub at_ms: i64,
    pub day_ms: i64,
    /// The spot's name and light.
    pub row: NavRow,
}

/// `nav_way`: two spots on one body, in its own frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavWayRequest {
    pub body: String,
    pub from: [f64; 3],
    pub to: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavWay {
    /// Along the ground, metres.
    pub distance: f64,
    /// Compass bearing to set off on; `null` at the place and over a pole.
    pub bearing: Option<f64>,
}

/// Where to go: a spot in a body's own frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavDest {
    pub body: String,
    pub name: String,
    pub loc: [f64; 3],
}

/// `nav_go`: `null` ends the guidance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavGoRequest {
    pub dest: Option<NavDest>,
}

/// `nav_forget`: the read position, or the correction of one body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavForgetRequest {
    /// Body id; `null`: the position.
    pub correction: Option<String>,
}

/// Where the player is, as well as it is known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavYou {
    pub body: String,
    pub body_name: String,
    pub loc: [f64; 3],
    pub lat: f64,
    pub lon: f64,
    /// Metres over the body's radius.
    pub alt: f64,
    /// When `/showlocation` was read.
    pub fix_ms: i64,
    /// `fix`, `estimate` (moved on by telemetry) or `poor` (ask for a new one).
    pub quality: Quality,
}

/// The way to the destination, on one body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavLiveWay {
    /// Along the ground, metres.
    pub distance: f64,
    pub bearing: Option<f64>,
    /// Degrees to turn, right is positive; needs Live telemetry, as the time does.
    pub turn: Option<f64>,
    /// Seconds to go at this speed and heading.
    pub eta: Option<f64>,
    /// The destination's height less yours, metres.
    pub climb: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavNear {
    pub name: String,
    /// "Cave".
    pub sort: String,
    pub distance: f64,
    pub bearing: f64,
}

/// "I am here" of an earlier time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavCorrection {
    pub body: String,
    pub body_name: String,
    pub degrees: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavClipboard {
    Off,
    /// Allowed; no game runs.
    Waiting,
    Reading,
    /// Allowed; this desktop has no way to read it.
    Missing,
}

/// The live guidance at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavLive {
    pub at_ms: i64,
    pub clipboard: NavClipboard,
    pub step: Step,
    pub dest: Option<NavDest>,
    pub dest_body_name: Option<String>,
    /// The place guidance ended at by itself (within the stop distance), until the next
    /// destination or "End guidance". Older samples have none.
    #[serde(default)]
    pub arrived: Option<String>,
    pub you: Option<NavYou>,
    /// Why the position was dropped.
    pub lost: Option<Lost>,
    /// The last line read was not near a planet or moon of the data.
    pub nowhere: bool,
    pub way: Option<NavLiveWay>,
    /// From Live telemetry; `null` without it and on foot.
    pub heading: Option<f64>,
    pub speed: Option<f64>,
    pub near: Vec<NavNear>,
    pub corrections: Vec<NavCorrection>,
}

/// The Navigation half of the backend.
pub trait NavBackend {
    /// `[experimental] navigation`.
    fn nav_switch(&self) -> bool;
    fn nav_set_switch(&self, on: bool) -> CmdResult<()>;
    fn nav_now_ms(&self) -> i64;
    /// The live guidance's state; empty while the plugin is off.
    fn nav_host(&self) -> &Arc<NavHost>;

    fn nav_daylight(&self, req: NavDaylightRequest) -> CmdResult<NavDaylight> {
        on(self.nav_switch())?;
        view(&req, &self.nav_host().clock(), self.nav_now_ms())
    }

    fn nav_read(&self, req: NavReadRequest) -> CmdResult<NavSpot> {
        on(self.nav_switch())?;
        read(&req, &self.nav_host().clock(), self.nav_now_ms())
    }

    fn nav_way(&self, req: NavWayRequest) -> CmdResult<NavWay> {
        on(self.nav_switch())?;
        let body = known(&req.body)?;
        let g = guide(vec3(req.from), vec3(req.to), body.radius)
            .filter(|g| g.distance.is_finite())
            .ok_or_else(|| invalid("There is no way between these two spots."))?;
        Ok(NavWay {
            distance: g.distance,
            bearing: g.bearing,
        })
    }

    fn nav_live(&self) -> CmdResult<NavLive> {
        on(self.nav_switch())?;
        let at_ms = self.nav_now_ms();
        Ok(live(self.nav_host().now(at_ms), at_ms))
    }

    /// Start or end the guidance.
    fn nav_go(&self, req: NavGoRequest) -> CmdResult<NavLive> {
        on(self.nav_switch())?;
        let dest = req.dest.map(destination).transpose()?;
        if !self.nav_host().set_dest(dest) {
            return Err(invalid("This spot is not on the planet or moon."));
        }
        self.nav_live()
    }

    /// A pasted `/showlocation` line becomes the position, as one from the clipboard does.
    fn nav_fix(&self, req: NavReadRequest) -> CmdResult<NavLive> {
        on(self.nav_switch())?;
        let pos =
            showlocation(&req.text).ok_or_else(|| invalid("This is not a /showlocation line."))?;
        let system = &known(&req.body)?.system;
        self.nav_host()
            .fix(pos, self.nav_now_ms(), Some(system))
            .map_err(|e| match e {
                FixError::NoBody => {
                    invalid("This position is not near a planet or moon that the app knows.")
                }
                FixError::NoTurn => invalid(NO_TURN),
            })?;
        self.nav_live()
    }

    /// "I am here": corrects how far the body has turned, on this PC.
    fn nav_here(&self, dest: NavDest) -> CmdResult<NavLive> {
        on(self.nav_switch())?;
        let place = destination(dest)?;
        self.nav_host()
            .here(&place, self.nav_now_ms())
            .map_err(|e| {
                invalid(match e {
                    HereError::NoFix => {
                        "Stand still at the place, type /showlocation, then press this again."
                    }
                    HereError::OtherBody => "You are not on this planet or moon.",
                    HereError::Correct(CorrectError::NoTurn) => {
                        "This spot cannot correct the turn: it is at a pole, or the body does not turn."
                    }
                    HereError::Correct(CorrectError::NotThere) => {
                        "Your position is more than 4 km from every spot this place can be at."
                    }
                })
            })?;
        self.nav_live()
    }

    fn nav_forget(&self, req: NavForgetRequest) -> CmdResult<NavLive> {
        on(self.nav_switch())?;
        match req.correction {
            Some(body) => {
                self.nav_host().forget_correction(&body);
            }
            None => self.nav_host().forget_fix(),
        }
        self.nav_live()
    }
}

const NO_TURN: &str = "Nobody knows yet how far this body has turned.";
/// As in a place link.
const NAME_LIMIT: usize = 80;

fn vec3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn array(v: Vec3) -> [f64; 3] {
    [v.x(), v.y(), v.z()]
}

fn destination(d: NavDest) -> CmdResult<Destination> {
    let body = known(&d.body)?;
    let name =
        crate::designer::panel_overlay::clean_text(&d.name.into(), NAME_LIMIT).unwrap_or_default();
    Ok(Destination {
        body: body.id.clone(),
        name: if name.is_empty() {
            "Place".into()
        } else {
            name
        },
        loc: vec3(d.loc),
    })
}

/// The state as the page gets it.
fn live(n: Now, at_ms: i64) -> NavLive {
    let a = atlas();
    let name_of = |id: &str| a.body(id).map(|b| b.name.clone());
    let v = n.view;
    NavLive {
        at_ms,
        clipboard: match n.clipboard {
            Clipboard::Off => NavClipboard::Off,
            Clipboard::Waiting => NavClipboard::Waiting,
            Clipboard::Reading => NavClipboard::Reading,
            Clipboard::Missing => NavClipboard::Missing,
        },
        step: v.step,
        dest_body_name: v.dest.as_ref().and_then(|d| name_of(&d.body)),
        arrived: v.arrived,
        dest: v.dest.map(|d| NavDest {
            body: d.body,
            name: d.name,
            loc: array(d.loc),
        }),
        you: v.you.map(|y| {
            let at = lat_lon(y.loc, y.body.radius);
            NavYou {
                body: y.body.id.clone(),
                body_name: y.body.name.clone(),
                loc: array(y.loc),
                lat: round(at.lat),
                lon: round(at.lon),
                alt: at.alt.round(),
                fix_ms: y.fix_ms,
                quality: y.quality,
            }
        }),
        lost: v.lost,
        nowhere: n.note.is_some(),
        way: v.way.map(|w| NavLiveWay {
            distance: w.distance.round(),
            bearing: w.bearing.map(round),
            turn: w.turn.map(round),
            eta: w.eta.map(f64::round),
            climb: w.climb.round(),
        }),
        heading: v.heading.map(round),
        speed: v.speed.map(round),
        near: v
            .near
            .iter()
            .map(|p| NavNear {
                name: p.name.into(),
                sort: kind_label(p.kind).into(),
                distance: p.distance.round(),
                bearing: round(p.bearing),
            })
            .collect(),
        corrections: n
            .corrections
            .into_iter()
            .map(|(body, degrees)| NavCorrection {
                body_name: name_of(&body).unwrap_or_else(|| "A body no longer in the data".into()),
                body,
                degrees: (degrees * 1_000.0).round() / 1_000.0,
            })
            .collect(),
    }
}

/// Two decimals.
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn on(switch: bool) -> CmdResult<()> {
    if switch {
        return Ok(());
    }
    Err(invalid("Navigation is off."))
}

fn known(id: &str) -> CmdResult<&'static Body> {
    atlas()
        .body(id)
        .ok_or_else(|| invalid("This planet or moon is not in the data."))
}

fn read(req: &NavReadRequest, clock: &Clock, at_ms: i64) -> CmdResult<NavSpot> {
    let (here, body, loc, name) = if crate::navlink::is_nav_link(&req.text) {
        let t = crate::navlink::parse_nav_link(&req.text)
            .map_err(|w| invalid(&format!("This link was not used: {}.", w.reason())))?;
        (false, known(&t.body)?, t.loc, t.name)
    } else {
        let pos = showlocation(&req.text)
            .ok_or_else(|| invalid("This is neither a place link nor a /showlocation line."))?;
        let body = host_anywhere(pos, &known(&req.body)?.system).ok_or_else(|| {
            invalid("This position is not near a planet or moon that the app knows.")
        })?;
        let loc = clock
            .to_local(body, pos, at_ms)
            .ok_or_else(|| invalid(NO_TURN))?;
        (true, body, loc, "You".to_string())
    };
    let name = if name.is_empty() {
        "Place from a link"
    } else {
        &name
    };
    let row = row(body, clock, name, "", "", loc, at_ms).ok_or_else(|| invalid(NO_TURN))?;
    Ok(NavSpot {
        here,
        body: body.id.clone(),
        body_name: body.name.clone(),
        loc: array(loc),
        alt: lat_lon(loc, body.radius).alt,
        at_ms,
        day_ms: day_ms(body),
        row,
    })
}

/// The body whose zone holds a `/showlocation` position. The line does not name its star system:
/// `first` (the shown body's) is tried first, then every other system in the order `Live::fix`
/// tries them.
fn host_anywhere(pos: Vec3, first: &str) -> Option<&'static Body> {
    let a = atlas();
    let mut systems: Vec<&str> = a.bodies.iter().map(|b| b.system.as_str()).collect();
    systems.sort_unstable();
    systems.dedup();
    systems.sort_by_key(|s| *s != first);
    systems.iter().find_map(|s| host_of(pos, s, &a.bodies))
}

fn day_ms(body: &Body) -> i64 {
    body.spin_hours.map_or(0, |h| (h * 3_600_000.0) as i64)
}

fn invalid(what: &str) -> AppError {
    AppError::new(ErrorCode::Invalid, what)
}

/// The answer at `at_ms`.
pub fn view(req: &NavDaylightRequest, clock: &Clock, at_ms: i64) -> CmdResult<NavDaylight> {
    let a = atlas();
    let index = a
        .bodies
        .iter()
        .position(|b| b.id == req.body)
        .ok_or_else(|| invalid("This planet or moon is not in the data."))?;
    let body = &a.bodies[index];
    if req.text.chars().count() > TEXT_LIMIT {
        return Err(invalid("The search text is too long."));
    }
    let row = |name: &str, sort: &str, near: &str, loc: Vec3| {
        row(body, clock, name, sort, near, loc, at_ms)
    };
    let mut rows: Vec<NavRow> = if req.what == REGIONS {
        let words: Vec<String> = req.text.split_whitespace().map(str::to_lowercase).collect();
        a.regions
            .iter()
            .filter(|r| r.body == index)
            .filter(|r| {
                let hay = format!("{} {}", r.name, r.biome).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .filter_map(|r| row(&r.name, &r.biome, "", r.loc))
            .collect()
    } else {
        if req.what != ALL && !KINDS.iter().any(|(id, _)| *id == req.what) {
            return Err(invalid("This kind of place is not known."));
        }
        let q = Query {
            text: &req.text,
            body: Some(&body.id),
            kind: (req.what != ALL).then_some(req.what.as_str()),
            from: None,
        };
        a.find(&q, usize::MAX)
            .iter()
            .filter_map(|f| {
                row(
                    &f.place.name,
                    kind_label(&f.place.kind),
                    &f.place.near,
                    f.place.loc,
                )
            })
            .collect()
    };
    rows.sort_by_key(order);
    let total = rows.len();
    rows.truncate(ROW_LIMIT);

    let count = |i: usize, kind: &str| {
        let of = |p: &&starorg_nav::places::Place| p.body == i && (kind == ALL || p.kind == kind);
        a.places.iter().filter(of).count()
    };
    let regions = a.regions.iter().filter(|r| r.body == index).count();
    let kinds = [
        (REGIONS, "Regions", regions),
        (ALL, "All places", count(index, ALL)),
    ]
    .into_iter()
    .chain(KINDS.iter().map(|(id, l)| (*id, *l, count(index, id))))
    .filter(|(_, _, n)| *n > 0)
    .map(|(id, label, count)| NavKind {
        id: id.into(),
        label: label.into(),
        count,
    })
    .collect();
    Ok(NavDaylight {
        body: body.id.clone(),
        what: req.what.clone(),
        at_ms,
        day_ms: day_ms(body),
        bodies: a
            .bodies
            .iter()
            .enumerate()
            .map(|(i, b)| NavBody {
                id: b.id.clone(),
                name: b.name.clone(),
                system: b.system.clone(),
                places: count(i, ALL),
            })
            .collect(),
        kinds,
        rows,
        total,
        build: a.sites_build.clone(),
    })
}

/// `None` for a body whose turn nobody knows; the data has none.
fn row(
    body: &Body,
    clock: &Clock,
    name: &str,
    sort: &str,
    near: &str,
    loc: Vec3,
    at_ms: i64,
) -> Option<NavRow> {
    let d = daylight(body, clock, loc, at_ms)?;
    let at = lat_lon(loc, body.radius);
    Some(NavRow {
        name: name.into(),
        sort: sort.into(),
        near: near.into(),
        light: d.light,
        local_hours: round(d.local_hours),
        rise_ms: d.next.map(|n| n.rise_ms),
        set_ms: d.next.map(|n| n.set_ms),
        lat: round(at.lat),
        lon: round(at.lon),
        loc: array(loc),
    })
}

fn order(r: &NavRow) -> (bool, i64, String) {
    let by = match (r.light, r.rise_ms, r.set_ms) {
        // No sunset: the longest light there is.
        (true, _, set) => -set.unwrap_or(i64::MAX),
        (false, rise, _) => rise.unwrap_or(i64::MAX),
    };
    (!r.light, by, r.name.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_daylight(
    state: tauri::State<'_, BackendState>,
    req: NavDaylightRequest,
) -> CmdResult<NavDaylight> {
    run(&state, move |b| b.nav_daylight(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_read(
    state: tauri::State<'_, BackendState>,
    req: NavReadRequest,
) -> CmdResult<NavSpot> {
    run(&state, move |b| b.nav_read(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_way(
    state: tauri::State<'_, BackendState>,
    req: NavWayRequest,
) -> CmdResult<NavWay> {
    run(&state, move |b| b.nav_way(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_live(state: tauri::State<'_, BackendState>) -> CmdResult<NavLive> {
    run(&state, |b| b.nav_live()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_go(
    state: tauri::State<'_, BackendState>,
    req: NavGoRequest,
) -> CmdResult<NavLive> {
    run(&state, move |b| b.nav_go(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_fix(
    state: tauri::State<'_, BackendState>,
    req: NavReadRequest,
) -> CmdResult<NavLive> {
    run(&state, move |b| b.nav_fix(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_here(state: tauri::State<'_, BackendState>, req: NavDest) -> CmdResult<NavLive> {
    run(&state, move |b| b.nav_here(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nav_forget(
    state: tauri::State<'_, BackendState>,
    req: NavForgetRequest,
) -> CmdResult<NavLive> {
    run(&state, move |b| b.nav_forget(req)).await
}

/// Command names, in handler order (the TS side's `NAV_COMMANDS` matches).
pub const NAV_COMMAND_NAMES: &[&str] = &[
    "nav_daylight",
    "nav_read",
    "nav_way",
    "nav_live",
    "nav_go",
    "nav_fix",
    "nav_here",
    "nav_forget",
];

#[cfg(any(test, feature = "mock-backend"))]
impl NavBackend for super::mock::MockBackend {
    fn nav_switch(&self) -> bool {
        self.nav_on.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn nav_set_switch(&self, on: bool) -> CmdResult<()> {
        self.nav_on.store(on, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    /// 2026-11-14T20:10:00Z, the mock's own evening.
    fn nav_now_ms(&self) -> i64 {
        1_794_687_000_000
    }

    fn nav_host(&self) -> &Arc<NavHost> {
        &self.nav
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;
    use serde_json::{Value, json};

    fn ask(what: &str, text: &str) -> NavDaylight {
        let b = MockBackend::default();
        b.nav_set_switch(true).unwrap();
        b.nav_daylight(NavDaylightRequest {
            body: HOME_BODY.into(),
            what: what.into(),
            text: text.into(),
        })
        .unwrap()
    }

    /// Merged into samples.gen.json by `tests::samples`.
    pub(in crate::contract) fn nav_samples() -> Vec<(&'static str, Value)> {
        vec![
            ("nav_daylight", json!(ask(REGIONS, ""))),
            ("nav_daylight_places", json!(ask("guildhall", ""))),
            ("nav_read", json!(paste(LINK).unwrap())),
            ("nav_read_here", json!(paste(&line()).unwrap())),
            ("nav_way", json!(way())),
            ("nav_live", json!(started().nav_live().unwrap())),
        ]
    }

    const LINK: &str =
        "starorg-codex://nav/go?v=1&body=Nyx1&loc=-692618,-717855,-109361&n=Planters%20Claim";

    fn paste(text: &str) -> CmdResult<NavSpot> {
        let b = MockBackend::default();
        b.nav_set_switch(true).unwrap();
        b.nav_read(NavReadRequest {
            text: text.into(),
            body: HOME_BODY.into(),
        })
    }

    /// `/showlocation` of somebody 2 km over the middle of Holcomb Territories.
    fn line() -> String {
        let body = known(HOME_BODY).unwrap();
        let r = atlas().regions.iter().find(|r| r.biome == "swamp").unwrap();
        let up = r.loc.unit().unwrap() * (r.loc.len() + 2_000.0);
        let p = Clock::default()
            .to_system(body, up, MockBackend::default().nav_now_ms())
            .unwrap();
        format!("Coordinates: x:{} y:{} z:{}", p.x(), p.y(), p.z())
    }

    /// A pilot over Holcomb Territories on the way to Planters Claim.
    fn started() -> MockBackend {
        let b = MockBackend::default();
        b.nav_set_switch(true).unwrap();
        let to = paste(LINK).unwrap();
        b.nav_go(NavGoRequest {
            dest: Some(NavDest {
                body: to.body,
                name: to.row.name,
                loc: to.loc,
            }),
        })
        .unwrap();
        b.nav_fix(NavReadRequest {
            text: line(),
            body: HOME_BODY.into(),
        })
        .unwrap();
        b
    }

    #[test]
    fn guidance_starts_with_a_place_and_a_line_and_ends_with_the_switch() {
        let b = started();
        let v = b.nav_live().unwrap();
        assert_eq!((v.step, v.nowhere), (Step::Fly, false));
        assert_eq!(v.dest_body_name.as_deref(), Some("Nyx I"));
        assert!((v.way.unwrap().distance - way().distance).abs() < 1.0);
        assert_eq!(v.you.unwrap().quality, Quality::Fix);
        assert!(!v.near.is_empty());
        let v = b.nav_forget(NavForgetRequest { correction: None }).unwrap();
        assert_eq!((v.step, v.you), (Step::Locate, None));
        assert_eq!(
            b.nav_go(NavGoRequest { dest: None }).unwrap().step,
            Step::Pick
        );
        b.nav_set_switch(false).unwrap();
        assert!(b.nav_live().is_err());
    }

    #[test]
    fn i_am_here_is_refused_in_words_and_corrects_when_it_can() {
        let b = started();
        let far = b.nav_live().unwrap().dest.unwrap();
        let e = b.nav_here(far.clone()).unwrap_err();
        assert!(e.message.contains("4 km"), "{e:?}");
        // The pilot stands at the place; the planet is 0.1 degrees farther than the clock says.
        let real = vec3(far.loc).rotate_z(0.1);
        let p = Clock::default()
            .to_system(known(HOME_BODY).unwrap(), real, b.nav_now_ms())
            .unwrap();
        b.nav_fix(NavReadRequest {
            text: format!("x:{} y:{} z:{}", p.x(), p.y(), p.z()),
            body: HOME_BODY.into(),
        })
        .unwrap();
        let v = b.nav_here(far.clone()).unwrap();
        assert_eq!(v.corrections[0].degrees, 0.1);
        // Seen far off before, now at the place: guidance ended by itself (the stop distance).
        assert_eq!((v.step, v.dest, v.way), (Step::Pick, None, None));
        assert_eq!(v.arrived.as_deref(), Some(far.name.as_str()));
        // The page's own readings use it too.
        let clock = b.nav_host().clock();
        assert_eq!(clock.corrections().len(), 1);
        let v = b
            .nav_forget(NavForgetRequest {
                correction: Some(HOME_BODY.into()),
            })
            .unwrap();
        assert!(v.corrections.is_empty() && v.you.is_none());
    }

    #[test]
    fn a_spot_off_the_planet_is_no_destination() {
        let b = MockBackend::default();
        b.nav_set_switch(true).unwrap();
        for loc in [[0.0; 3], [1e12, 0.0, 0.0], [f64::NAN, 0.0, 0.0]] {
            let dest = Some(NavDest {
                body: HOME_BODY.into(),
                name: "X".into(),
                loc,
            });
            assert!(b.nav_go(NavGoRequest { dest }).is_err());
        }
    }

    fn way() -> NavWay {
        let b = MockBackend::default();
        b.nav_set_switch(true).unwrap();
        b.nav_way(NavWayRequest {
            body: HOME_BODY.into(),
            from: paste(&line()).unwrap().loc,
            to: paste(LINK).unwrap().loc,
        })
        .unwrap()
    }

    #[test]
    fn a_link_and_a_line_become_two_spots_with_a_way_between() {
        let place = paste(LINK).unwrap();
        assert_eq!(
            (place.here, place.row.name.as_str()),
            (false, "Planters Claim")
        );
        // The same light as in the list.
        let listed = ask(REGIONS, "desert").rows.remove(0);
        assert_eq!(
            (place.row.rise_ms, place.row.set_ms),
            (listed.rise_ms, listed.set_ms)
        );
        let you = paste(&line()).unwrap();
        assert!(you.here && you.body == HOME_BODY, "{you:?}");
        let w = way();
        assert!((500_000.0..3_400_000.0).contains(&w.distance), "{w:?}");
        assert!((0.0..360.0).contains(&w.bearing.unwrap()));
    }

    #[test]
    fn other_text_is_refused_without_repeating_it() {
        for t in [
            "",
            "hunter2",
            "x:1 y:2",
            "starorg-codex://nav/go?v=1&body=hunter2&loc=1,2,3",
            "Coordinates: x:1 y:2 z:99999999999",
        ] {
            let e = paste(t).unwrap_err();
            assert_eq!(e.code, ErrorCode::Invalid);
            assert!(!e.message.contains("hunter2"));
        }
    }

    /// The page shows Nyx I, the player is in Stanton: the line is still read.
    #[test]
    fn a_line_from_another_system_is_read_there() {
        let hurston = known("Stanton1").unwrap();
        assert_eq!(hurston.name, "Hurston");
        let p = Clock::default()
            .to_system(
                hurston,
                Vec3::new(0.0, hurston.radius + 1_000.0, 0.0),
                MockBackend::default().nav_now_ms(),
            )
            .unwrap();
        let spot = paste(&format!("Coordinates: x:{} y:{} z:{}", p.x(), p.y(), p.z())).unwrap();
        assert!(spot.here && spot.body == "Stanton1", "{spot:?}");
        assert!((spot.alt - 1_000.0).abs() < 1.0, "{spot:?}");
        // Near nothing of any system.
        let e = paste("Coordinates: x:1 y:2 z:99999999999").unwrap_err();
        assert_eq!(
            e.message,
            "This position is not near a planet or moon that the app knows."
        );
    }

    #[test]
    fn nyx_one_has_its_regions_and_guild_halls() {
        let v = ask(REGIONS, "");
        assert_eq!((v.rows.len(), v.total), (8, 8));
        assert_eq!(v.day_ms, 8_928_000);
        assert_eq!(v.kinds[0].id, REGIONS);
        assert_eq!(ask("guildhall", "").total, 25);
        assert_eq!(ask(REGIONS, "desert").rows[0].name, "Planters Claim");
        let all = ask(ALL, "");
        assert!(all.rows.len() == ROW_LIMIT && all.total > 1_000);
    }

    #[test]
    fn light_comes_first_and_the_next_change_leads() {
        for v in [ask(REGIONS, ""), ask("cave", ""), ask("guildhall", "")] {
            assert!(v.rows.is_sorted_by_key(|r| !r.light));
            let (lit, dark): (Vec<_>, Vec<_>) = v.rows.iter().partition(|r| r.light);
            assert!(lit.windows(2).all(|w| w[0].set_ms >= w[1].set_ms));
            assert!(dark.windows(2).all(|w| w[0].rise_ms <= w[1].rise_ms));
            for t in v.rows.iter().flat_map(|r| [r.rise_ms, r.set_ms]).flatten() {
                assert!((v.at_ms..=v.at_ms + v.day_ms).contains(&t));
            }
        }
    }

    #[test]
    fn off_unknown_and_long_are_refused() {
        let b = MockBackend::default();
        let req = |body: &str, what: &str, text: String| NavDaylightRequest {
            body: body.into(),
            what: what.into(),
            text,
        };
        let off = b.nav_daylight(req(HOME_BODY, REGIONS, String::new()));
        assert_eq!(off.unwrap_err().message, "Navigation is off.");
        b.nav_set_switch(true).unwrap();
        for r in [
            req("Nowhere", REGIONS, String::new()),
            req(HOME_BODY, "nothing", String::new()),
            req(HOME_BODY, ALL, "x".repeat(81)),
        ] {
            assert_eq!(b.nav_daylight(r).unwrap_err().code, ErrorCode::Invalid);
        }
    }

    #[test]
    fn the_ts_mirror_has_the_same_command() {
        let ts = std::fs::read_to_string(crate::contract::tests::app_src().join("nav.ts")).unwrap();
        let names: Vec<String> = NAV_COMMAND_NAMES.iter().map(|n| format!("'{n}'")).collect();
        assert!(ts.contains(&format!("NAV_COMMANDS = [{}]", names.join(", "))));
        assert!(ts.contains(&format!("HOME_BODY = '{HOME_BODY}'")));
    }
}
