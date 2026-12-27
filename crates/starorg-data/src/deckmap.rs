//! Ship deck map, trial (spec `ship-deck-map`, the 2.2 spike): cut a ship's interior into
//! decks and place markers on them, from the triangles and nodes of a GLB export
//! ([`scene`]). Used only by `dev deckmap`; nothing here runs during dataset extraction
//! (kept out of `assets` so the dataset cache keys do not change).
//!
//! 1. Floor triangles: those whose normal is within `flat_deg` of up; steeper ones up to
//!    `ramp_deg` are ramps (counted, never a deck).
//! 2. Seen from above in `cell` squares: every surface that is not a wall is sampled at the
//!    cell centres. In each cell, samples less than 5 cm apart are one surface (so
//!    duplicated and coincident floors count once). A floor surface is **walkable** when the
//!    next surface above it is at least `clearance` higher (or there is none): table, bed
//!    and crate tops, stacked plates and the tops of lower rooms' ceilings are not.
//! 3. Deck levels are the peaks of walkable area by height (`bin` metres, smoothed over
//!    `smooth`): the fullest first, then the next fullest at least `deck_gap` away from
//!    every level found, while a peak holds `min_deck_area`. Walkable floor within `band`
//!    of a level belongs to the nearest one; a level needs `min_deck_area` and
//!    `min_deck_share` of the largest, else its floor is loose (stairs, landings).
//! 4. A level that lies mostly beside a bigger level at most `sublevel_height` away (its
//!    plan overlaps that deck's by at most `sublevel_overlap`) is part of that deck, a
//!    sub-level (a sunken cargo bay, a raised bridge); "Deck 1" is the lowest deck.
//! 5. Each deck's walkable cells are its outline ([`outline`]): cracks closed, patches and
//!    holes under `min_patch` dropped, rings traced and simplified.
//! 6. Markers are nodes whose names say what they are (doors, beds, ...), one per object:
//!    not below another marker's node, not within `marker_merge` of a marker of the same
//!    kind. Item ports are the `hardpoint_*` nodes. Each goes on the deck of the walkable
//!    floor under it (else the deck whose level is the highest below it).

#[cfg(any(test, feature = "synthetic-dcb"))]
pub mod fixture;
pub mod outline;
pub mod scene;
pub mod svg;

use outline::{Grid, Ring};
use scene::Scene;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The ship's up axis in the scene (CryEngine ships: Z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Up {
    X,
    Y,
    Z,
}

impl Up {
    pub fn parse(s: &str) -> Option<Up> {
        match s.trim().to_ascii_lowercase().as_str() {
            "x" => Some(Up::X),
            "y" => Some(Up::Y),
            "z" => Some(Up::Z),
            _ => None,
        }
    }

    /// (height, plan position): Z up -> (z, [x, y]); Y up -> (y, [x, z]); X up -> (x, [y, z]).
    pub fn split(self, p: [f32; 3]) -> (f32, [f32; 2]) {
        match self {
            Up::Z => (p[2], [p[0], p[1]]),
            Up::Y => (p[1], [p[0], p[2]]),
            Up::X => (p[0], [p[1], p[2]]),
        }
    }

    fn axis(self) -> usize {
        match self {
            Up::X => 0,
            Up::Y => 1,
            Up::Z => 2,
        }
    }
}

/// Which triangles can be floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Geometry {
    /// The interior containers' triangles; all triangles when they hold no floor.
    Auto,
    Interior,
    All,
}

impl Geometry {
    pub fn parse(s: &str) -> Option<Geometry> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Geometry::Auto),
            "interior" => Some(Geometry::Interior),
            "all" => Some(Geometry::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    pub up: Up,
    pub geometry: Geometry,
    /// Floor: normal within this many degrees of up.
    pub flat_deg: f32,
    /// Ramp: steeper than floor, up to this.
    pub ramp_deg: f32,
    /// Free height a floor needs above it to be walkable, metres.
    pub clearance: f32,
    /// Height bin of the walkable area histogram, metres.
    pub bin: f32,
    /// The histogram is smoothed over this many metres each side to find peaks.
    pub smooth: f32,
    /// Two deck levels are at least this far apart, metres.
    pub deck_gap: f32,
    /// Walkable floor this close to a level (metres) belongs to it.
    pub band: f32,
    /// Floor area a deck needs, m².
    pub min_deck_area: f32,
    /// ...and this share of the largest deck's.
    pub min_deck_share: f32,
    /// A level at most this far from a bigger one (metres) can be its sub-level...
    pub sublevel_height: f32,
    /// ...when at most this share of its floor lies over or under that deck's.
    pub sublevel_overlap: f32,
    /// Outline grid cell, metres.
    pub cell: f32,
    /// Floor patches and holes smaller than this are dropped, m².
    pub min_patch: f32,
    /// Outline simplification tolerance, metres.
    pub simplify: f32,
    /// Markers of one kind closer than this (metres) are one object.
    pub marker_merge: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            up: Up::Z,
            geometry: Geometry::Auto,
            flat_deg: 10.0,
            ramp_deg: 40.0,
            clearance: 1.8,
            bin: 0.2,
            smooth: 0.3,
            deck_gap: 2.0,
            band: 1.5,
            min_deck_area: 8.0,
            min_deck_share: 0.05,
            sublevel_height: 4.0,
            sublevel_overlap: 0.25,
            cell: 0.25,
            min_patch: 1.0,
            simplify: 0.3,
            marker_merge: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Deck {
    /// 0 = lowest.
    pub index: usize,
    /// "Deck 1" bottom up.
    pub name: String,
    /// The floor height of its largest level.
    pub level: f32,
    /// The heights of its other levels (sunken or raised parts beside the main one).
    pub sublevels: Vec<f32>,
    /// Lowest and highest walkable floor of the deck.
    pub min: f32,
    pub max: f32,
    /// Walkable floor seen from above, m².
    pub floor_area: f32,
    /// Area inside the outline, m².
    pub outline_area: f32,
    pub outline: Vec<Ring>,
}

/// A peak of walkable area by height (step 3), kept as a deck level or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    pub level: f32,
    /// Walkable floor that belongs to it, m².
    pub area: f32,
    pub deck: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    pub kind: &'static str,
    pub name: String,
    pub deck: Option<usize>,
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Port {
    pub name: String,
    /// The marker kind the port name says (`component` for power plants, coolers, ...).
    pub kind: Option<&'static str>,
    pub deck: Option<usize>,
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stats {
    pub triangles: usize,
    pub interior_triangles: usize,
    /// The triangles that could be floor ([`Geometry`]).
    pub used: &'static str,
    pub floor_triangles: usize,
    /// Floor triangle area (duplicates and stacked plates included), m².
    pub floor_area: f32,
    pub ramp_triangles: usize,
    pub ramp_area: f32,
    /// Floor seen from above, each surface once, m².
    pub floor_surface_area: f32,
    /// The part of it with `clearance` above, m².
    pub walkable_area: f32,
    /// Walkable floor in no deck (stairs, landings, small floors), m².
    pub loose_floor_area: f32,
    pub nodes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeckMap {
    pub up: Up,
    pub decks: Vec<Deck>,
    /// Every peak found (step 3), bottom up.
    pub levels: Vec<Level>,
    /// Walkable area by height: (bin bottom, m²), the bins with any.
    pub walkable_by_height: Vec<(f32, f32)>,
    pub markers: Vec<Marker>,
    pub ports: Vec<Port>,
    /// Interior node names (digits dropped) that are no marker kind, most frequent first:
    /// what the files call things, for choosing kinds.
    pub other_names: Vec<(String, usize)>,
    /// `kind: name` (digits dropped) of every node a kind matched, most frequent first,
    /// before one marker per object.
    pub marker_names: Vec<(String, usize)>,
    pub stats: Stats,
}

/// Name words that make a node a building part or a piece of something (a wall with a door
/// opening, a door's frame, a bed's screen, a lift shaft's beams): never a marker. Taken
/// from the Carrack's interior (2026-12-27), where kit pieces named after the room they
/// build (`anvl_crk_cargo_wall_low_a`, `anvl_crk_lift_beams_mod`) outnumber the objects.
const PARTS: &[&str] = &[
    "wall",
    "walls",
    "floor",
    "ceiling",
    "ceil",
    "frame",
    "doorframe",
    "doorway",
    "bulkhead",
    "trim",
    "cap",
    "kit",
    "bracket",
    "beams",
    "beam",
    "rail",
    "railing",
    "brace",
    "shaft",
    "greeble",
    "pipe",
    "pipes",
    "light",
    "striplight",
    "lamp",
    "ring",
    "connector",
    "doorconnection",
    "entrance",
    "separator",
    "handle",
    "mech",
    "bone",
    "ik",
    "anim",
    "rotation",
    "hinge",
    "piston",
    "pivot",
    "slider",
    "button",
    "helper",
    "roll",
    "access",
    "seataccess",
    "ui",
    "nozzle",
    "screen",
    "monitor",
    "slot",
    "control",
    "gear",
    "blastshield",
    "exterior",
    "interior",
    "rlgb",
    "slide",
    "walkway",
    "position",
];

/// The marker kind a node name says, by the words of its name (a placement named by its
/// geometry file: the file's name). Order matters: a `fire_extinguisher_door` is an
/// extinguisher, a lift door an elevator, a `med_bay_bed` medical.
pub fn kind_of(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let file = n.rsplit(['/', '\\']).next().unwrap_or(&n);
    let base = [".cga", ".cgf", ".cdf"]
        .iter()
        .find_map(|x| file.strip_suffix(x))
        .unwrap_or(file);
    let words: Vec<&str> = base
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |w: &[&str]| words.iter().any(|x| w.contains(x));
    let part = |w: &[&str]| w.iter().any(|x| base.contains(x));
    if n.starts_with("hardpoint_") {
        return part(&[
            "power_plant",
            "powerplant",
            "cooler",
            "shield_generator",
            "shield_gen",
            "quantum_drive",
            "quantumdrive",
            "life_support",
            "radar",
            "computer",
        ])
        .then_some("component");
    }
    if word(PARTS) {
        return None;
    }
    if part(&["fire_ext", "extinguisher"]) {
        Some("extinguisher")
    } else if part(&["fuse"]) {
        Some("fuse")
    } else if word(&["elevator", "liftcall", "liftgate"])
        || (word(&["lift"]) && word(&["door", "doors"]))
    {
        Some("elevator")
    } else if word(&["door", "doors", "safetydoors", "glassdoors"]) {
        Some("door")
    } else if word(&["toilet", "toilets", "toiletskit", "lavatory", "urinal"]) {
        Some("toilet")
    } else if part(&[
        "medbed",
        "med_bed",
        "med_bay_bed",
        "medical_bed",
        "xray_bed",
        "medgel",
    ]) {
        Some("medical")
    } else if word(&["ladder"]) {
        Some("ladder")
    } else if word(&["bed", "beds", "bunk", "bunkbed", "bunkbeds"]) {
        Some("bed")
    } else if word(&["seat", "chair", "bench", "stool", "couch", "sofa"]) {
        Some("seat")
    } else if word(&["terminal", "kiosk", "console"]) {
        Some("terminal")
    } else if part(&["cargogrid", "cargo_grid", "cargopod", "cargo_pod"]) {
        Some("cargo")
    } else if word(&["locker", "lockers", "suitlocker"]) || part(&["weapon_rack"]) {
        Some("locker")
    } else {
        None
    }
}

/// A name with its digits and trailing separators dropped (`door_01` -> `door`).
fn stem(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_ascii_digit()).collect();
    s.trim_matches(|c| c == '_' || c == '-' || c == ' ' || c == '.')
        .to_ascii_lowercase()
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(u: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// A plan cell: `(i, j)` covers `[i, i + 1) x [j, j + 1)` cells of `cell` metres.
type Cell = (i32, i32);

/// Samples less than this far apart (metres) in one cell are one surface.
const SAME_SURFACE: f32 = 0.05;
/// A triangle whose normal is within this cosine of level is a wall (no surface from above).
const WALL_COS: f32 = 0.1;

/// One surface sample in a plan cell.
#[derive(Clone, Copy)]
struct Sample {
    cell: Cell,
    h: f32,
    floor: bool,
}

/// Calls `out(cell, height)` for every cell centre that triangle `t` covers seen from above
/// (`t` as (height, plan) corners); a triangle smaller than a cell is sampled once, at its
/// middle.
fn sample_tri(t: [(f32, [f32; 2]); 3], cell: f32, out: &mut impl FnMut(Cell, f32)) {
    let (a, b, c) = (t[0].1, t[1].1, t[2].1);
    if !t
        .iter()
        .all(|p| p.0.is_finite() && p.1[0].is_finite() && p.1[1].is_finite())
    {
        return;
    }
    let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    let mut any = false;
    if d.abs() > 1e-12 {
        let (lo, hi) = (
            [a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1])],
            [a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1])],
        );
        let first = |v: f32| (v / cell - 0.5).ceil() as i32;
        let last = |v: f32| (v / cell - 0.5).floor() as i32;
        for j in first(lo[1])..=last(hi[1]) {
            for i in first(lo[0])..=last(hi[0]) {
                let q = [(i as f32 + 0.5) * cell, (j as f32 + 0.5) * cell];
                let wa = ((b[0] - q[0]) * (c[1] - q[1]) - (c[0] - q[0]) * (b[1] - q[1])) / d;
                let wb = ((c[0] - q[0]) * (a[1] - q[1]) - (a[0] - q[0]) * (c[1] - q[1])) / d;
                let wc = 1.0 - wa - wb;
                if wa >= -1e-5 && wb >= -1e-5 && wc >= -1e-5 {
                    out((i, j), wa * t[0].0 + wb * t[1].0 + wc * t[2].0);
                    any = true;
                }
            }
        }
    }
    if !any {
        let m = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        out(cell_of(m, cell), (t[0].0 + t[1].0 + t[2].0) / 3.0);
    }
}

fn cell_of(xy: [f32; 2], cell: f32) -> Cell {
    ((xy[0] / cell).floor() as i32, (xy[1] / cell).floor() as i32)
}

/// Walkable floor (step 2): (cell, floor height), and the floor seen from above, m².
fn walkable(scene: &Scene, s: &Settings, floor: &[bool]) -> (Vec<(Cell, f32)>, f32) {
    let split = |t: &[[f32; 3]; 3]| t.map(|p| s.up.split(p));
    let mut samples: Vec<Sample> = Vec::new();
    for (t, _) in scene.triangles.iter().zip(floor).filter(|x| *x.1) {
        sample_tri(split(t), s.cell, &mut |cell, h| {
            samples.push(Sample {
                cell,
                h,
                floor: true,
            })
        });
    }
    let floor_cells: HashSet<Cell> = samples.iter().map(|x| x.cell).collect();
    let ax = s.up.axis();
    for (t, _) in scene.triangles.iter().zip(floor).filter(|x| !*x.1) {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len <= 1e-9 || (n[ax] / len).abs() < WALL_COS {
            continue;
        }
        sample_tri(split(t), s.cell, &mut |cell, h| {
            if floor_cells.contains(&cell) {
                samples.push(Sample {
                    cell,
                    h,
                    floor: false,
                });
            }
        });
    }
    samples.sort_unstable_by(|a, b| a.cell.cmp(&b.cell).then(a.h.total_cmp(&b.h)));
    let mut out = Vec::new();
    let mut surfaces = 0usize;
    // (bottom, top, floor height: its lowest floor sample) of each surface in one cell,
    // bottom up.
    let mut col: Vec<(f32, f32, Option<f32>)> = Vec::new();
    for (k, x) in samples.iter().enumerate() {
        match col.last_mut() {
            Some(sf) if x.h <= sf.1 + SAME_SURFACE => {
                sf.1 = x.h;
                if x.floor && sf.2.is_none() {
                    sf.2 = Some(x.h);
                }
            }
            _ => col.push((x.h, x.h, x.floor.then_some(x.h))),
        }
        if samples.get(k + 1).is_none_or(|y| y.cell != x.cell) {
            for (i, sf) in col.iter().enumerate() {
                let Some(fh) = sf.2 else { continue };
                surfaces += 1;
                let free = col.get(i + 1).map_or(f32::INFINITY, |up| up.0 - sf.1);
                if free >= s.clearance {
                    out.push((x.cell, fh));
                }
            }
            col.clear();
        }
    }
    (out, surfaces as f32 * s.cell * s.cell)
}

/// Deck level heights (step 3, before the size rule): the peaks of walkable area.
fn find_levels(walk: &[(Cell, f32)], s: &Settings) -> Vec<f32> {
    let Some(lo) = walk.iter().map(|w| w.1).min_by(f32::total_cmp) else {
        return Vec::new();
    };
    let bin_of = |h: f32| ((h - lo) / s.bin).floor() as usize;
    let n = walk.iter().map(|w| bin_of(w.1)).max().unwrap_or(0) + 1;
    let mut count = vec![0usize; n];
    for w in walk {
        count[bin_of(w.1)] += 1;
    }
    let k = (s.smooth / s.bin).round() as usize;
    let window = |i: usize| i.saturating_sub(k)..=(i + k).min(n - 1);
    let mut smooth: Vec<usize> = (0..n).map(|i| window(i).map(|j| count[j]).sum()).collect();
    let sep = ((s.deck_gap / s.bin).round() as usize).max(1);
    let need = s.min_deck_area / (s.cell * s.cell);
    let mut levels = Vec::new();
    while let Some(i) = (0..n).max_by_key(|&i| (smooth[i], std::cmp::Reverse(i))) {
        if smooth[i] == 0 || (smooth[i] as f32) < need {
            break;
        }
        // The level is the fullest bin's height near the peak (a deck's flat floor, not
        // the average with its raised and sunken rooms).
        let full = window(i).max_by_key(|&j| count[j]).unwrap_or(i);
        let (sum, m) = walk
            .iter()
            .filter(|w| bin_of(w.1) == full)
            .fold((0f64, 0usize), |a, w| (a.0 + w.1 as f64, a.1 + 1));
        let level = (sum / m.max(1) as f64) as f32;
        // The fullest bin may sit off the smoothed peak: a level too near one found is
        // that one's floor, not a deck.
        let clear = m > 0 && levels.iter().all(|l: &f32| (l - level).abs() >= s.deck_gap);
        if clear {
            levels.push(level);
        }
        for at in if clear { vec![i, full] } else { vec![i] } {
            for v in &mut smooth[at.saturating_sub(sep - 1)..=(at + sep - 1).min(n - 1)] {
                *v = 0;
            }
        }
    }
    levels.sort_by(f32::total_cmp);
    levels
}

/// The nearest of `levels` (indices into `at`) to `h`, within `band`.
fn nearest(at: &[f32], levels: &[usize], h: f32, band: f32) -> Option<usize> {
    levels
        .iter()
        .copied()
        .filter(|&l| (at[l] - h).abs() <= band)
        .min_by(|&a, &b| (at[a] - h).abs().total_cmp(&(at[b] - h).abs()))
}

/// The deck map of a scene.
pub fn build(scene: &Scene, s: &Settings) -> DeckMap {
    let mut stats = Stats {
        triangles: scene.triangles.len(),
        nodes: scene.nodes.len(),
        ..Stats::default()
    };
    let interior = |t: usize| scene.nodes[scene.tri_node[t] as usize].interior;
    stats.interior_triangles = (0..scene.triangles.len()).filter(|t| interior(*t)).count();
    let flat_cos = s.flat_deg.to_radians().cos();
    let ramp_cos = s.ramp_deg.to_radians().cos();
    let ax = s.up.axis();
    // (triangle, area, flat)
    let classify = |only_interior: bool| {
        let mut out: Vec<(usize, f32, bool)> = Vec::new();
        for (i, t) in scene.triangles.iter().enumerate() {
            if only_interior && !interior(i) {
                continue;
            }
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len <= 1e-9 {
                continue;
            }
            let c = n[ax] / len;
            if c < ramp_cos {
                continue;
            }
            out.push((i, len / 2.0, c >= flat_cos));
        }
        out
    };
    let (walk, used) = match s.geometry {
        Geometry::All => (classify(false), "all"),
        Geometry::Interior => (classify(true), "interior"),
        Geometry::Auto => {
            let w = classify(true);
            if w.iter().any(|x| x.2) {
                (w, "interior")
            } else {
                (classify(false), "all")
            }
        }
    };
    stats.used = used;
    let mut is_floor = vec![false; scene.triangles.len()];
    for x in &walk {
        if x.2 {
            is_floor[x.0] = true;
            stats.floor_triangles += 1;
            stats.floor_area += x.1;
        } else {
            stats.ramp_triangles += 1;
            stats.ramp_area += x.1;
        }
    }
    drop(walk);
    let cell_area = s.cell * s.cell;
    let (walk, surface_area) = walkable(scene, s, &is_floor);
    drop(is_floor);
    stats.floor_surface_area = round2(surface_area);
    stats.walkable_area = round2(walk.len() as f32 * cell_area);

    // Levels, their floor, the size rule.
    let at = find_levels(&walk, s);
    let all: Vec<usize> = (0..at.len()).collect();
    let mut count = vec![0usize; at.len()];
    for w in &walk {
        if let Some(l) = nearest(&at, &all, w.1, s.band) {
            count[l] += 1;
        }
    }
    let biggest = count.iter().copied().max().unwrap_or(0) as f32 * cell_area;
    let need = s.min_deck_area.max(s.min_deck_share * biggest);
    let kept: Vec<usize> = all
        .iter()
        .copied()
        .filter(|&l| count[l] as f32 * cell_area >= need)
        .collect();
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); at.len()];
    for (k, w) in walk.iter().enumerate() {
        if let Some(l) = nearest(&at, &kept, w.1, s.band) {
            members[l].push(k);
        }
    }

    // Sub-levels: biggest first; a level mostly beside a near deck joins it.
    let mut order = kept.clone();
    order.sort_by_key(|&l| std::cmp::Reverse(members[l].len()));
    let mut groups: Vec<(Vec<usize>, HashSet<Cell>)> = Vec::new();
    for l in order {
        let cells: HashSet<Cell> = members[l].iter().map(|&k| walk[k].0).collect();
        let join = groups
            .iter()
            .enumerate()
            .filter(|(_, g)| (at[g.0[0]] - at[l]).abs() <= s.sublevel_height)
            .filter(|(_, g)| {
                cells.iter().filter(|c| g.1.contains(c)).count() as f32
                    <= s.sublevel_overlap * cells.len() as f32
            })
            .min_by(|a, b| {
                (at[a.1.0[0]] - at[l])
                    .abs()
                    .total_cmp(&(at[b.1.0[0]] - at[l]).abs())
            })
            .map(|(g, _)| g);
        match join {
            Some(g) => {
                groups[g].0.push(l);
                groups[g].1.extend(cells);
            }
            None => groups.push((vec![l], cells)),
        }
    }
    groups.sort_by(|a, b| at[a.0[0]].total_cmp(&at[b.0[0]]));

    let mut decks = Vec::new();
    let mut deck_of_level: Vec<Option<usize>> = vec![None; at.len()];
    // Per cell, the walkable floors of the decks: (height, deck).
    let mut floor_at: HashMap<Cell, Vec<(f32, usize)>> = HashMap::new();
    let mut in_decks = 0usize;
    for (index, (levels, cells)) in groups.iter().enumerate() {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut n = 0usize;
        for &l in levels {
            deck_of_level[l] = Some(index);
            for &k in &members[l] {
                let (c, h) = walk[k];
                lo = lo.min(h);
                hi = hi.max(h);
                n += 1;
                floor_at.entry(c).or_default().push((h, index));
            }
        }
        in_decks += n;
        let cells: Vec<Cell> = cells.iter().copied().collect();
        let mut g = Grid::from_cells(&cells, s.cell);
        g.close();
        g.drop_small(s.min_patch);
        let rings: Vec<Ring> = g
            .rings(s.simplify)
            .into_iter()
            .map(|r| Ring {
                hole: r.hole,
                points: r
                    .points
                    .iter()
                    .map(|p| [round2(p[0]), round2(p[1])])
                    .collect(),
            })
            .collect();
        let mut sublevels: Vec<f32> = levels[1..].iter().map(|&l| round2(at[l])).collect();
        sublevels.sort_by(f32::total_cmp);
        decks.push(Deck {
            index,
            name: format!("Deck {}", index + 1),
            level: round2(at[levels[0]]),
            sublevels,
            min: round2(lo),
            max: round2(hi),
            floor_area: round2(n as f32 * cell_area),
            outline_area: round2(g.area()),
            outline: rings,
        });
    }
    stats.loose_floor_area = round2((walk.len() - in_decks) as f32 * cell_area);
    stats.floor_area = round2(stats.floor_area);
    stats.ramp_area = round2(stats.ramp_area);
    let levels: Vec<Level> = (0..at.len())
        .map(|l| Level {
            level: round2(at[l]),
            area: round2(count[l] as f32 * cell_area),
            deck: deck_of_level[l],
        })
        .collect();
    let mut by_height: BTreeMap<i32, usize> = BTreeMap::new();
    for w in &walk {
        *by_height.entry((w.1 / s.bin).floor() as i32).or_default() += 1;
    }
    let walkable_by_height = by_height
        .into_iter()
        .map(|(b, n)| (round2(b as f32 * s.bin), round2(n as f32 * cell_area)))
        .collect();
    drop(walk);

    // Every level of every deck, bottom up: where a marker with no floor under it goes.
    let mut deck_levels: Vec<(f32, usize)> = (0..at.len())
        .filter_map(|l| deck_of_level[l].map(|d| (at[l], d)))
        .collect();
    deck_levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let place = |p: [f32; 3]| deck_of(&floor_at, &deck_levels, s, p);
    let mut markers: Vec<Marker> = Vec::new();
    let mut ports = Vec::new();
    let mut others: BTreeMap<String, usize> = BTreeMap::new();
    let mut matched: BTreeMap<String, usize> = BTreeMap::new();
    let mut marked = vec![false; scene.nodes.len()];
    for (i, n) in scene.nodes.iter().enumerate() {
        let kind = kind_of(&n.name);
        let pos = n.pos.map(round2);
        if n.name.to_ascii_lowercase().starts_with("hardpoint_") {
            ports.push(Port {
                name: n.name.clone(),
                kind,
                deck: place(n.pos),
                pos,
            });
            continue;
        }
        let Some(kind) = kind else {
            if n.interior && !n.name.is_empty() && !n.name.starts_with("interior_") {
                *others.entry(stem(&n.name)).or_default() += 1;
            }
            continue;
        };
        *matched
            .entry(format!("{kind}: {}", stem(&n.name)))
            .or_default() += 1;
        marked[i] = true;
        // One marker per object: not below another marker's node (a door's panel, a
        // seat's screen), not beside a marker of its kind (a cabinet and its extinguisher,
        // a lift's call console and its screen, the meshes of one bed).
        let mut up = n.parent;
        let mut part_of = false;
        while let Some(p) = up {
            if marked[p as usize] {
                part_of = true;
                break;
            }
            up = scene.nodes[p as usize].parent;
        }
        let r2 = s.marker_merge * s.marker_merge;
        let beside = markers.iter().any(|m| {
            m.kind == kind && {
                let d = sub(m.pos, n.pos);
                d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < r2
            }
        });
        if !part_of && !beside {
            markers.push(Marker {
                kind,
                name: n.name.clone(),
                deck: place(n.pos),
                pos,
            });
        }
    }
    let ranked = |m: BTreeMap<String, usize>| {
        let mut v: Vec<(String, usize)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(200);
        v
    };
    DeckMap {
        up: s.up,
        decks,
        levels,
        walkable_by_height,
        markers,
        ports,
        other_names: ranked(others),
        marker_names: ranked(matched),
        stats,
    }
}

/// A marker on the floor this far below it (metres) stands on that floor.
const ON_FLOOR_BELOW: f32 = 3.0;
/// A marker's origin may sit this far under the floor surface (metres).
const UNDER_FLOOR: f32 = 0.5;

/// The deck a point is on ([`build`] step 6): the deck of the highest walkable floor
/// under it (within 1 m across, nearest cells first), else the deck whose level is the
/// highest at or below it, else the lowest deck when it is less than `deck_gap` below it
/// (the Carrack's cargo pods sit 1.7 m under their floor).
fn deck_of(
    floor_at: &HashMap<Cell, Vec<(f32, usize)>>,
    levels: &[(f32, usize)],
    s: &Settings,
    p: [f32; 3],
) -> Option<usize> {
    let (h, xy) = s.up.split(p);
    let (ci, cj) = cell_of(xy, s.cell);
    let reach = (1.0 / s.cell).ceil() as i32;
    for r in 0..=reach {
        let mut best: Option<(f32, usize)> = None;
        for dj in -r..=r {
            for di in -r..=r {
                if di.abs().max(dj.abs()) != r {
                    continue;
                }
                for &(fh, d) in floor_at.get(&(ci + di, cj + dj)).into_iter().flatten() {
                    if fh <= h + UNDER_FLOOR
                        && fh >= h - ON_FLOOR_BELOW
                        && best.is_none_or(|b| fh > b.0)
                    {
                        best = Some((fh, d));
                    }
                }
            }
        }
        if let Some(b) = best {
            return Some(b.1);
        }
    }
    levels
        .iter()
        .rev()
        .find(|l| l.0 <= h + UNDER_FLOOR)
        .or_else(|| levels.first().filter(|l| l.0 - h <= s.deck_gap))
        .map(|l| l.1)
}

#[cfg(test)]
mod tests {
    use super::scene::{Scene, SceneNode};
    use super::*;

    /// A flat rectangle at height `h` (Z up), two triangles facing up.
    fn floor(x0: f32, y0: f32, x1: f32, y1: f32, h: f32) -> Vec<[[f32; 3]; 3]> {
        vec![
            [[x0, y0, h], [x1, y0, h], [x1, y1, h]],
            [[x0, y0, h], [x1, y1, h], [x0, y1, h]],
        ]
    }

    /// The same rectangle facing down (a ceiling).
    fn ceiling(x0: f32, y0: f32, x1: f32, y1: f32, h: f32) -> Vec<[[f32; 3]; 3]> {
        floor(x0, y0, x1, y1, h)
            .into_iter()
            .map(|t| [t[0], t[2], t[1]])
            .collect()
    }

    struct Build {
        scene: Scene,
    }

    impl Build {
        fn new() -> Self {
            let mut scene = Scene::default();
            scene.nodes.push(SceneNode {
                name: "interior_ship".into(),
                parent: None,
                pos: [0.0; 3],
                interior: true,
            });
            Build { scene }
        }
        fn node(&mut self, name: &str, parent: u32, pos: [f32; 3]) -> u32 {
            let interior = self.scene.nodes[parent as usize].interior;
            self.scene.nodes.push(SceneNode {
                name: name.into(),
                parent: Some(parent),
                pos,
                interior,
            });
            (self.scene.nodes.len() - 1) as u32
        }
        fn tris(&mut self, node: u32, tris: Vec<[[f32; 3]; 3]>) {
            for t in tris {
                self.scene.triangles.push(t);
                self.scene.tri_node.push(node);
            }
        }
        fn floor(&mut self, name: &str, t: Vec<[[f32; 3]; 3]>) {
            let n = self.node(name, 0, [0.0; 3]);
            self.tris(n, t);
        }
    }

    fn levels(m: &DeckMap) -> Vec<f32> {
        m.decks.iter().map(|d| d.level).collect()
    }

    #[test]
    fn two_flat_decks_are_two_decks_bottom_up() {
        let mut b = Build::new();
        b.floor("upper", floor(0.0, 0.0, 20.0, 8.0, 3.5));
        b.floor("lower", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 3.5]);
        assert_eq!(m.decks[1].name, "Deck 2");
        assert_eq!(m.decks[0].outline.len(), 1);
        assert!((m.decks[0].floor_area - 160.0).abs() < 0.1);
        assert!(
            (m.decks[0].outline_area - 160.0).abs() < 8.0,
            "{}",
            m.decks[0].outline_area
        );
        assert_eq!(m.stats.used, "interior");
        assert_eq!(m.stats.walkable_area, 320.0);
        assert_eq!(m.walkable_by_height, [(0.0, 160.0), (3.4, 160.0)]);
    }

    #[test]
    fn a_ramp_between_decks_makes_no_deck() {
        let mut b = Build::new();
        b.floor("lower", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("upper", floor(0.0, 0.0, 20.0, 8.0, 3.0));
        // 5 m long, 3 m up: about 31 degrees.
        b.floor(
            "ramp",
            vec![
                [[20.0, 0.0, 0.0], [25.0, 0.0, 3.0], [25.0, 2.0, 3.0]],
                [[20.0, 0.0, 0.0], [25.0, 2.0, 3.0], [20.0, 2.0, 0.0]],
            ],
        );
        // Stairs: 10 steps of 0.3 m, 1 m wide.
        let mut stairs = Vec::new();
        for k in 0..10 {
            let h = 0.3 * (k + 1) as f32;
            let x = -1.0 - 0.3 * k as f32;
            stairs.extend(floor(x - 0.3, 0.0, x, 1.0, h));
        }
        b.floor("stairs", stairs);
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 3.0]);
        assert_eq!(m.stats.ramp_triangles, 2);
        // The lower steps are the lower deck's floor, the upper ones the upper deck's: the
        // stairs never join the two.
        assert!(m.decks[0].max < m.decks[1].min, "{:?}", m.decks);
    }

    #[test]
    fn stairs_with_landings_do_not_chain_two_decks() {
        // The Carrack's failure: landings and steps of 2 m² or more less than 1 m apart
        // all the way up chained an 18 m tall "deck".
        let mut b = Build::new();
        b.floor("lower", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("upper", floor(0.0, 0.0, 20.0, 8.0, 4.0));
        for (k, h) in [0.8f32, 1.6, 2.4, 3.2].into_iter().enumerate() {
            let x = 20.0 + 1.5 * k as f32;
            b.floor("landing", floor(x, 0.0, x + 1.5, 2.0, h));
        }
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 4.0]);
        assert!(m.decks.iter().all(|d| d.max - d.min < 2.0), "{:?}", m.decks);
    }

    #[test]
    fn furniture_and_crate_tops_are_not_floor() {
        // A 2.6 m tall room under a deck: a crate stack 1.2 m tall over 24 m², a table.
        let mut b = Build::new();
        b.floor("room", floor(0.0, 0.0, 10.0, 8.0, 0.0));
        b.floor("room_ceiling", ceiling(0.0, 0.0, 10.0, 8.0, 2.6));
        b.floor("crates", floor(2.0, 2.0, 8.0, 6.0, 1.2));
        b.floor("table", floor(8.5, 0.5, 9.5, 1.5, 0.75));
        b.floor("upper", floor(0.0, 0.0, 10.0, 8.0, 3.0));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 3.0], "{:?}", m.levels);
        // The crates' footprint is not walkable (1.2 m above the floor, 1.4 m under the
        // ceiling); the table top is (1.85 m under it), the floor under the table not.
        assert!(
            (m.decks[0].floor_area - 56.0).abs() < 0.1,
            "{}",
            m.decks[0].floor_area
        );
        assert_eq!(m.decks[0].max, 0.75);
        assert_eq!(m.stats.floor_surface_area, 80.0 + 24.0 + 1.0 + 80.0);
    }

    #[test]
    fn duplicated_and_coincident_floors_count_once() {
        let mut b = Build::new();
        b.floor("floor", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("floor_lod", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("floor_damage", floor(0.0, 0.0, 20.0, 8.0, 0.01));
        b.floor("floor_underside", ceiling(0.0, 0.0, 20.0, 8.0, -0.02));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0]);
        assert_eq!(m.stats.floor_area, 480.0);
        assert_eq!(m.stats.floor_surface_area, 160.0);
        assert!((m.decks[0].floor_area - 160.0).abs() < 0.1);
    }

    #[test]
    fn a_sunken_bay_beside_a_deck_is_its_sublevel() {
        let mut b = Build::new();
        b.floor("lower", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("bay", floor(20.0, 0.0, 30.0, 8.0, -3.0));
        b.floor("upper", floor(0.0, 0.0, 20.0, 8.0, 3.5));
        let bay = b.node("CargoGrid_Bay", 0, [25.0, 4.0, -2.9]);
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 3.5]);
        assert_eq!(m.decks[0].sublevels, [-3.0]);
        assert_eq!((m.decks[0].min, m.decks[0].max), (-3.0, 0.0));
        assert_eq!(m.levels.len(), 3);
        assert!(m.levels.iter().all(|l| l.deck.is_some()));
        assert_eq!(m.markers[0].name, b.scene.nodes[bay as usize].name);
        assert_eq!(m.markers[0].deck, Some(0));
        // Under the upper deck it would be a deck of its own.
        let mut b = Build::new();
        b.floor("lower", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        b.floor("hold", floor(0.0, 0.0, 10.0, 8.0, -3.0));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [-3.0, 0.0]);
    }

    #[test]
    fn a_mezzanine_is_its_own_smaller_deck() {
        let mut b = Build::new();
        b.floor("hangar", floor(0.0, 0.0, 30.0, 20.0, 0.0));
        b.floor("mezzanine", floor(0.0, 0.0, 6.0, 20.0, 2.6));
        b.floor("top", floor(0.0, 0.0, 30.0, 20.0, 6.0));
        // Bed tops and a desk 0.5-0.8 m above the hangar floor stay part of it.
        b.floor("beds", floor(10.0, 0.0, 14.0, 2.0, 0.5));
        b.floor("desk", floor(15.0, 0.0, 16.0, 1.0, 0.8));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0, 2.6, 6.0]);
        assert!(m.decks[1].outline_area < m.decks[0].outline_area / 3.0);
        assert!(m.decks[0].max >= 0.5, "the bed tops are the hangar's");
        assert!(m.decks.iter().all(|d| d.sublevels.is_empty()));
    }

    fn b_marker(m: &DeckMap, name: &str) -> Option<usize> {
        m.markers
            .iter()
            .find(|x| x.name == name)
            .and_then(|x| x.deck)
    }

    #[test]
    fn markers_go_on_the_deck_of_the_floor_under_them() {
        let mut b = Build::new();
        b.floor("hangar", floor(0.0, 0.0, 30.0, 20.0, 0.0));
        b.floor("mezzanine", floor(0.0, 0.0, 6.0, 20.0, 2.6));
        b.floor("top", floor(0.0, 0.0, 30.0, 20.0, 6.0));
        let door = b.node("Door_Hangar_01", 0, [3.0, 5.0, 1.0]);
        b.node("door_panel", door, [3.0, 5.0, 1.2]);
        b.node("bed_crew", 0, [3.0, 5.0, 3.0]);
        // High on the hangar wall, outside the mezzanine: still the hangar.
        b.node("fire_extinguisher", 0, [20.0, 5.0, 2.8]);
        b.node("terminal_top", 0, [10.0, 10.0, 7.2]);
        b.node("Fuse_Box", 0, [10.0, 10.0, -0.5]);
        // Outside every floor, 4 m up: the deck whose level is the highest below it.
        b.node("Ladder_Hull", 0, [50.0, 50.0, 4.0]);
        b.node("hardpoint_power_plant", 0, [12.0, 10.0, 0.4]);
        b.node("hardpoint_seat_pilot", 0, [12.0, 10.0, 6.4]);
        b.node("crate_small_01", 0, [1.0, 1.0, 0.0]);
        b.node("crate_small_02", 0, [1.0, 1.0, 0.0]);
        let m = build(&b.scene, &Settings::default());
        let deck = |n: &str| b_marker(&m, n);
        assert_eq!(deck("Door_Hangar_01"), Some(0));
        assert_eq!(
            m.markers.iter().filter(|x| x.kind == "door").count(),
            1,
            "the panel is the door's"
        );
        assert_eq!(deck("bed_crew"), Some(1));
        assert_eq!(deck("fire_extinguisher"), Some(0));
        assert_eq!(deck("terminal_top"), Some(2));
        assert_eq!(deck("Fuse_Box"), Some(0), "just under the floor: on it");
        assert_eq!(deck("Ladder_Hull"), Some(1));
        assert_eq!(m.ports.len(), 2);
        assert_eq!(m.ports[0].kind, Some("component"));
        assert_eq!(m.ports[0].deck, Some(0));
        assert_eq!(m.ports[1].kind, None);
        assert_eq!(m.ports[1].deck, Some(2));
        assert_eq!(m.other_names[0], ("crate_small".to_string(), 2));
        assert!(
            m.marker_names
                .contains(&("door: door_panel".to_string(), 1))
        );
    }

    #[test]
    fn a_multi_mesh_object_is_one_marker() {
        let mut b = Build::new();
        b.floor("deck", floor(0.0, 0.0, 30.0, 20.0, 0.0));
        // An attached door entity and its moving parts.
        let door = b.node(
            "door_rn_roomconnector_breachable_openclose_test",
            0,
            [2.0, 2.0, 0.0],
        );
        b.node("anim_door_top", door, [2.0, 2.0, 1.0]);
        b.node("door_panel", door, [2.0, 2.0, 1.0]);
        // Placed meshes of one object side by side, each named after it.
        for (name, x) in [
            ("anvl_crk_console_liftcall", 10.0),
            ("anvl_crk_screen_liftcall", 10.0),
            ("objects/ships/test/doors/anvl_crk_door_lift.cga", 10.4),
            ("objects/ships/test/medbay/crk_med_bay_bed.cga", 15.0),
            ("crk_med_bay_bed_screen", 15.3),
            ("crk_crew_quarters_locker_start", 20.0),
            ("crk_crew_quarters_locker_mid", 20.45),
            ("crk_crew_quarters_locker_end", 20.9),
            (
                "objects/ships/test/doors/anvl_crk_door_single_window.cga",
                25.0,
            ),
            (
                "objects/ships/test/doors/anvl_crk_door_single_window.cga",
                28.0,
            ),
            // Building parts named after the room or thing they build: no marker.
            ("anvl_crk_cor_mid_wall_door_single", 5.0),
            ("anvl_crk_lift_beams_mod", 10.0),
            ("anvl_crk_cargo_wall_low_a", 12.0),
            ("medical_box__needle_a", 15.0),
            ("toilet_roll_a", 16.0),
        ] {
            b.node(name, 0, [x, 10.0, 0.0]);
        }
        let m = build(&b.scene, &Settings::default());
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for x in &m.markers {
            *kinds.entry(x.kind).or_default() += 1;
        }
        assert_eq!(
            kinds,
            BTreeMap::from([("door", 3), ("elevator", 1), ("locker", 1), ("medical", 1)]),
            "{:?}",
            m.markers
        );
        assert!(m.markers.iter().all(|x| x.deck == Some(0)));
    }

    #[test]
    fn tiny_floor_patches_make_no_deck_and_no_outline() {
        let mut b = Build::new();
        b.floor("deck", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        // A 0.5 x 0.5 shelf top far off, a 1.5 m² platform 4 m up: neither is a deck.
        b.floor("shelf", floor(40.0, 40.0, 40.5, 40.5, 0.1));
        b.floor("platform", floor(5.0, 5.0, 6.5, 6.0, 4.0));
        let m = build(&b.scene, &Settings::default());
        assert_eq!(levels(&m), [0.0]);
        assert_eq!(m.decks[0].outline.len(), 1, "{:?}", m.decks[0].outline);
        assert_eq!(m.stats.loose_floor_area, 1.5);
    }

    #[test]
    fn another_up_axis_cuts_the_same_decks() {
        // The two-deck ship turned Y-up: (x, y, z) -> (x, z, y).
        let mut b = Build::new();
        let turn = |t: Vec<[[f32; 3]; 3]>| -> Vec<[[f32; 3]; 3]> {
            t.into_iter()
                .map(|tri| tri.map(|p| [p[0], p[2], p[1]]))
                // Swapping two axes flips the winding: swap two corners back.
                .map(|tri| [tri[0], tri[2], tri[1]])
                .collect()
        };
        b.floor("lower", turn(floor(0.0, 0.0, 20.0, 8.0, 0.0)));
        b.floor("upper", turn(floor(0.0, 0.0, 20.0, 8.0, 3.5)));
        let z = build(&b.scene, &Settings::default());
        assert!(z.decks.is_empty(), "with Z up these are walls");
        let y = build(
            &b.scene,
            &Settings {
                up: Up::Y,
                ..Settings::default()
            },
        );
        assert_eq!(levels(&y), [0.0, 3.5]);
        assert_eq!(Up::parse(" Y "), Some(Up::Y));
        assert_eq!(Up::parse("w"), None);
    }

    #[test]
    fn hull_floors_count_only_when_the_interior_has_none() {
        let mut b = Build::new();
        let hull = {
            b.scene.nodes.push(SceneNode {
                name: "hull".into(),
                parent: None,
                pos: [0.0; 3],
                interior: false,
            });
            (b.scene.nodes.len() - 1) as u32
        };
        b.tris(hull, floor(0.0, 0.0, 20.0, 8.0, 5.0));
        let auto = build(&b.scene, &Settings::default());
        assert_eq!((levels(&auto), auto.stats.used), (vec![5.0], "all"));
        b.floor("inside", floor(0.0, 0.0, 20.0, 8.0, 0.0));
        let auto = build(&b.scene, &Settings::default());
        assert_eq!((levels(&auto), auto.stats.used), (vec![0.0], "interior"));
        let all = build(
            &b.scene,
            &Settings {
                geometry: Geometry::All,
                ..Settings::default()
            },
        );
        assert_eq!(levels(&all), [0.0, 5.0]);
        assert_eq!(all.stats.interior_triangles, 2);
    }

    #[test]
    fn a_glb_ship_end_to_end() {
        let s = scene::from_glb(&super::fixture::two_deck_ship()).unwrap();
        let m = build(&s, &Settings::default());
        assert_eq!(levels(&m), [0.0, 3.5]);
        assert_eq!(b_marker(&m, "Door_Airlock"), Some(0));
        assert_eq!(b_marker(&m, "Bed_Captain"), Some(1));
        assert_eq!(m.markers[1].pos, [5.0, 5.0, 4.0]);
        assert_eq!(
            (m.ports[0].kind, m.ports[0].deck),
            (Some("component"), Some(0))
        );
    }

    #[test]
    fn names_say_the_kind() {
        for (n, k) in [
            ("Fire_Extinguisher_Cabinet", Some("extinguisher")),
            ("fuse_box_a", Some("fuse")),
            ("Door_Airlock", Some("door")),
            ("Bed_Single", Some("bed")),
            ("Seat_Pilot", Some("seat")),
            ("Elevator_Panel", Some("elevator")),
            ("CargoGrid_Main", Some("cargo")),
            ("Toilet_01", Some("toilet")),
            ("MedBed_T1", Some("medical")),
            ("Kiosk_Terminal", Some("terminal")),
            ("hardpoint_cooler_left", Some("component")),
            ("hardpoint_door_left", None),
            ("embedded_light", None),
            ("pipe_straight", None),
            // What the Carrack's files call things (2026-12-27).
            (
                "objects/spaceships/ships/anvl/carrack/interior/doors/anvl_crk_door_single_window.cga",
                Some("door"),
            ),
            (
                "door_rn_roomconnector_breachable_openclose_ip_carrack_hanger",
                Some("door"),
            ),
            ("anvl_crk_cor_mid_wall_door_single", None),
            ("anvl_crk_garage_wall_door_hex", None),
            ("anvl_crk_cargo_wall_doorframe", None),
            (
                "objects/ships/x/doors/anvl_crk_door_lift.cga",
                Some("elevator"),
            ),
            ("anvl_crk_console_liftcall", Some("elevator")),
            ("terminal_elevator_1_b", Some("elevator")),
            ("anvl_crk_lift_beams_mod", None),
            ("anvl_crk_lift_hgr_wall_door_l", None),
            ("medical_box__needle_a", None),
            (
                "objects/ships/x/medbay/crk_med_bay_bed.cga",
                Some("medical"),
            ),
            ("medgel_container_universal_01.cga", Some("medical")),
            ("crk_med_bay_bed_screen", None),
            ("toilet_roll_a", None),
            ("crk_crew_quarters_toiletskit", Some("toilet")),
            ("crk_crew_quarters_toilets_wall_kit", None),
            ("crk_bathroom_toiletdoors.cga", None),
            ("anvl_crk_cargo_wall_low_a", None),
            ("anvl_crk_cargo_floor_main", None),
            ("anvl_carrack_cargopod", Some("cargo")),
            ("anvl_carrack_seataccess_pilot", None),
            ("anvl_carrack_scitem_seat_pilot", Some("seat")),
            ("anvl_crk_repair_workbench", None),
            ("crk_captains_drom_bedroom_wall_kit.cga", None),
            ("crew_quarters/crk_crew_quarters_bunkbed.cga", Some("bed")),
            ("subdeck/anvl_crk_airlock_suitlocker.cga", Some("locker")),
            ("crk_crew_quarters_locker_frame_mid", None),
            ("weapon_rack_anvl_carrack_armory_large", Some("locker")),
            ("anvl_crk_armoury_floor_xm", None),
            ("Fuse_subItem_standard", Some("fuse")),
            ("anvl_crk_srvc_ladder_rungs", Some("ladder")),
            ("anvl_crk_airlock_terminal", Some("terminal")),
            ("anvl_carrack_scitem_cart_console_access", None),
            ("screen_left", None),
            ("rlgb_door_left_slide_l", None),
            ("anvl_crk_cor_walkway_door_m", None),
            ("anvl_crk_airlock_suitlocker_interior", None),
            ("chair_position_z", None),
        ] {
            assert_eq!(kind_of(n), k, "{n}");
        }
        assert_eq!(stem("Door_01"), "door");
    }
}
