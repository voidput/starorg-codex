//! Navigation in contract form (`starorg_nav`; docs/plans/specs/nav-game-overlay.md): which regions
//! and places of a body are in light, and when that changes. Self-contained like
//! [`super::joysticks`]. Mirrored in `app/src/lib/contract/nav.ts`.
//!
//! Three commands over data inside the app; none writes anything. The player's position comes in only
//! as text they paste, is answered, and is not kept, logged or sent. While the plugin is off all
//! are refused.

use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};
use starorg_nav::body::host_of;
use starorg_nav::parse::showlocation;
use starorg_nav::places::{KINDS, Query, atlas, kind_label};
use starorg_nav::{Body, Clock, Vec3, daylight, guide, lat_lon};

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
    /// The body on show: its star system is the one a `/showlocation` line is read in, as the line
    /// does not name one.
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

/// The Navigation half of the backend.
pub trait NavBackend {
    /// `[experimental] navigation`.
    fn nav_switch(&self) -> bool;
    fn nav_set_switch(&self, on: bool) -> CmdResult<()>;
    fn nav_now_ms(&self) -> i64;

    fn nav_daylight(&self, req: NavDaylightRequest) -> CmdResult<NavDaylight> {
        on(self.nav_switch())?;
        view(&req, self.nav_now_ms())
    }

    fn nav_read(&self, req: NavReadRequest) -> CmdResult<NavSpot> {
        on(self.nav_switch())?;
        read(&req, self.nav_now_ms())
    }

    fn nav_way(&self, req: NavWayRequest) -> CmdResult<NavWay> {
        on(self.nav_switch())?;
        let body = known(&req.body)?;
        let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
        let g = guide(v(req.from), v(req.to), body.radius)
            .filter(|g| g.distance.is_finite())
            .ok_or_else(|| invalid("There is no way between these two spots."))?;
        Ok(NavWay {
            distance: g.distance,
            bearing: g.bearing,
        })
    }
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

fn read(req: &NavReadRequest, at_ms: i64) -> CmdResult<NavSpot> {
    let (here, body, loc, name) = if crate::navlink::is_nav_link(&req.text) {
        let t = crate::navlink::parse_nav_link(&req.text)
            .map_err(|w| invalid(&format!("This link was not used: {}.", w.reason())))?;
        (false, known(&t.body)?, t.loc, t.name)
    } else {
        let pos = showlocation(&req.text)
            .ok_or_else(|| invalid("This is neither a place link nor a /showlocation line."))?;
        let system = &known(&req.body)?.system;
        let body = host_of(pos, system, &atlas().bodies).ok_or_else(|| {
            invalid(&format!(
                "This position is not near a planet or moon of {system} that the app knows."
            ))
        })?;
        let loc = Clock::default()
            .to_local(body, pos, at_ms)
            .ok_or_else(|| invalid("Nobody knows yet how far this body has turned."))?;
        (true, body, loc, "You".to_string())
    };
    let name = if name.is_empty() {
        "Place from a link"
    } else {
        &name
    };
    let row = row(body, name, "", "", loc, at_ms)
        .ok_or_else(|| invalid("Nobody knows yet how far this body has turned."))?;
    Ok(NavSpot {
        here,
        body: body.id.clone(),
        body_name: body.name.clone(),
        loc: [loc.x(), loc.y(), loc.z()],
        alt: lat_lon(loc, body.radius).alt,
        at_ms,
        day_ms: day_ms(body),
        row,
    })
}

fn day_ms(body: &Body) -> i64 {
    body.spin_hours.map_or(0, |h| (h * 3_600_000.0) as i64)
}

fn invalid(what: &str) -> AppError {
    AppError::new(ErrorCode::Invalid, what)
}

/// The answer at `at_ms`.
pub fn view(req: &NavDaylightRequest, at_ms: i64) -> CmdResult<NavDaylight> {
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
    let row =
        |name: &str, sort: &str, near: &str, loc: Vec3| row(body, name, sort, near, loc, at_ms);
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
fn row(body: &Body, name: &str, sort: &str, near: &str, loc: Vec3, at_ms: i64) -> Option<NavRow> {
    let d = daylight(body, &Clock::default(), loc, at_ms)?;
    let at = lat_lon(loc, body.radius);
    let round = |v: f64| (v * 100.0).round() / 100.0;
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

/// Command names, in handler order (the TS side's `NAV_COMMANDS` matches).
pub const NAV_COMMAND_NAMES: &[&str] = &["nav_daylight", "nav_read", "nav_way"];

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
