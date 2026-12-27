//! Ship deck map, trial (spec `ship-deck-map`, the 2.2 spike): cut a ship's interior into
//! decks and place markers on them, from the triangles and nodes of a GLB export
//! ([`scene`]). Used only by `dev deckmap`; nothing here runs during dataset extraction
//! (kept out of `assets` so the dataset cache keys do not change).
//!
//! 1. Floor triangles: those whose normal is within `flat_deg` of up; steeper ones up to
//!    `ramp_deg` are ramps (counted, never a deck).
//! 2. Their area is binned by height (`bin` metres); bins holding at least `bin_min_area`
//!    are runs of floor, and runs less than `merge` metres apart are one band.
//! 3. A band with at least `min_deck_area` (and `min_deck_share` of the largest band) is a
//!    deck; its level is the height of its fullest bin.
//! 4. Each deck's floor is drawn into a grid from above ([`outline`]): cracks closed,
//!    patches and holes under `min_patch` dropped, rings traced and simplified.
//! 5. Markers are nodes whose names say what they are (doors, beds, ...); item ports are the
//!    `hardpoint_*` nodes. Each goes on the highest deck at or below it whose floor is under
//!    it (else the highest deck below, else the lowest deck).

#[cfg(any(test, feature = "synthetic-dcb"))]
pub mod fixture;
pub mod outline;
pub mod scene;
pub mod svg;

use outline::{Grid, Ring};
use scene::Scene;
use serde::Serialize;
use std::collections::BTreeMap;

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
    /// Height bin, metres.
    pub bin: f32,
    /// Floor area a bin needs to count, m².
    pub bin_min_area: f32,
    /// Runs of floor closer than this (metres) are one band.
    pub merge: f32,
    /// Floor area a deck needs, m².
    pub min_deck_area: f32,
    /// ...and this share of the largest deck's.
    pub min_deck_share: f32,
    /// Outline grid cell, metres.
    pub cell: f32,
    /// Floor patches and holes smaller than this are dropped, m².
    pub min_patch: f32,
    /// Outline simplification tolerance, metres.
    pub simplify: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            up: Up::Z,
            geometry: Geometry::Auto,
            flat_deg: 10.0,
            ramp_deg: 40.0,
            bin: 0.2,
            bin_min_area: 2.0,
            merge: 1.0,
            min_deck_area: 8.0,
            min_deck_share: 0.03,
            cell: 0.25,
            min_patch: 1.0,
            simplify: 0.3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Deck {
    /// 0 = lowest.
    pub index: usize,
    /// "Deck 1" bottom up.
    pub name: String,
    /// The floor height (the fullest height bin).
    pub level: f32,
    /// Lowest and highest floor point of the deck.
    pub min: f32,
    pub max: f32,
    /// Floor triangle area, m².
    pub floor_area: f32,
    /// Area inside the outline, m².
    pub outline_area: f32,
    pub outline: Vec<Ring>,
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
    pub floor_area: f32,
    pub ramp_triangles: usize,
    pub ramp_area: f32,
    /// Floor area in no deck (stairs, furniture tops, small floors).
    pub loose_floor_area: f32,
    pub nodes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeckMap {
    pub up: Up,
    pub decks: Vec<Deck>,
    pub markers: Vec<Marker>,
    pub ports: Vec<Port>,
    /// Interior node names (digits dropped) that are no marker kind, most frequent first:
    /// what the files call things, for choosing kinds.
    pub other_names: Vec<(String, usize)>,
    pub stats: Stats,
}

/// The marker kind a node name says, by words in it (lowercase). Order matters: a
/// `fire_extinguisher_door` is an extinguisher, a `bed_door` a door.
pub fn kind_of(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    if n.starts_with("hardpoint_") {
        return has(&[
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
    if has(&["fire_ext", "extinguisher"]) {
        Some("extinguisher")
    } else if has(&["fuse"]) {
        Some("fuse")
    } else if has(&["toilet", "lavatory", "urinal"]) {
        Some("toilet")
    } else if has(&["medbed", "med_bed", "medical"]) {
        Some("medical")
    } else if has(&["elevator", "lift_"]) {
        Some("elevator")
    } else if has(&["door"]) {
        Some("door")
    } else if has(&["ladder"]) {
        Some("ladder")
    } else if has(&["bed"]) && !has(&["embed"]) {
        Some("bed")
    } else if has(&["seat", "chair", "bench"]) {
        Some("seat")
    } else if has(&["terminal", "kiosk", "console", "screen", "mfd"]) {
        Some("terminal")
    } else if has(&["cargogrid", "cargo_grid", "cargo"]) {
        Some("cargo")
    } else if has(&["locker", "armory", "armoury", "weapon_rack", "suit_"]) {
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

struct Band {
    tris: Vec<usize>,
    level: f32,
    area: f32,
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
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
    // (triangle, height, area, flat)
    let classify = |only_interior: bool| {
        let mut out: Vec<(usize, f32, f32, bool)> = Vec::new();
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
            let h = (t[0][ax] + t[1][ax] + t[2][ax]) / 3.0;
            out.push((i, h, len / 2.0, c >= flat_cos));
        }
        out
    };
    let (walk, used) = match s.geometry {
        Geometry::All => (classify(false), "all"),
        Geometry::Interior => (classify(true), "interior"),
        Geometry::Auto => {
            let w = classify(true);
            if w.iter().any(|x| x.3) {
                (w, "interior")
            } else {
                (classify(false), "all")
            }
        }
    };
    stats.used = used;
    let floors: Vec<(usize, f32, f32)> = walk
        .iter()
        .filter(|x| x.3)
        .map(|x| (x.0, x.1, x.2))
        .collect();
    for x in walk.iter().filter(|x| !x.3) {
        stats.ramp_triangles += 1;
        stats.ramp_area += x.2;
    }
    stats.floor_triangles = floors.len();
    stats.floor_area = floors.iter().map(|f| f.2).sum();

    let bands = cut_bands(&floors, s);
    let biggest = bands.iter().map(|b| b.area).fold(0.0, f32::max);
    let need = s.min_deck_area.max(s.min_deck_share * biggest);
    let kept: Vec<Band> = bands.into_iter().filter(|b| b.area >= need).collect();
    let in_decks: f32 = kept.iter().map(|b| b.area).sum();
    stats.loose_floor_area = round2(stats.floor_area - in_decks);
    stats.floor_area = round2(stats.floor_area);
    stats.ramp_area = round2(stats.ramp_area);

    let mut decks = Vec::new();
    let mut grids = Vec::new();
    for (index, b) in kept.iter().enumerate() {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let flat: Vec<[[f32; 2]; 3]> = b
            .tris
            .iter()
            .map(|&t| {
                let tri = scene.triangles[t];
                let mut out = [[0.0; 2]; 3];
                for (k, p) in tri.iter().enumerate() {
                    let (h, xy) = s.up.split(*p);
                    lo = lo.min(h);
                    hi = hi.max(h);
                    out[k] = xy;
                }
                out
            })
            .collect();
        let mut g = Grid::raster(&flat, s.cell);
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
        decks.push(Deck {
            index,
            name: format!("Deck {}", index + 1),
            level: round2(b.level),
            min: round2(lo),
            max: round2(hi),
            floor_area: round2(b.area),
            outline_area: round2(g.area()),
            outline: rings,
        });
        grids.push(g);
    }

    let place = |p: [f32; 3]| deck_of(&decks, &grids, s, p);
    let mut markers = Vec::new();
    let mut ports = Vec::new();
    let mut others: BTreeMap<String, usize> = BTreeMap::new();
    let mut node_kind: Vec<Option<&'static str>> = vec![None; scene.nodes.len()];
    for (i, n) in scene.nodes.iter().enumerate() {
        let kind = kind_of(&n.name);
        node_kind[i] = kind;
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
        // One marker per thing: not again below a node of the same kind (a door's parts).
        let mut up = n.parent;
        let mut repeat = false;
        while let Some(p) = up {
            if node_kind[p as usize] == Some(kind) {
                repeat = true;
                break;
            }
            up = scene.nodes[p as usize].parent;
        }
        if !repeat {
            markers.push(Marker {
                kind,
                name: n.name.clone(),
                deck: place(n.pos),
                pos,
            });
        }
    }
    let mut other_names: Vec<(String, usize)> = others.into_iter().collect();
    other_names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    other_names.truncate(200);
    DeckMap {
        up: s.up,
        decks,
        markers,
        ports,
        other_names,
        stats,
    }
}

/// Bands of floor by height ([`build`] steps 2 and 3, before the size rule).
fn cut_bands(floors: &[(usize, f32, f32)], s: &Settings) -> Vec<Band> {
    if floors.is_empty() {
        return Vec::new();
    }
    let lo = floors.iter().map(|f| f.1).fold(f32::INFINITY, f32::min);
    let bin_of = |h: f32| ((h - lo) / s.bin).floor() as usize;
    let n = floors.iter().map(|f| bin_of(f.1)).max().unwrap_or(0) + 1;
    let mut area = vec![0f32; n];
    for f in floors {
        area[bin_of(f.1)] += f.2;
    }
    // Runs of full bins, joined when closer than `merge`.
    let gap_bins = (s.merge / s.bin).round() as usize;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (b, a) in area.iter().enumerate() {
        if *a < s.bin_min_area {
            continue;
        }
        match runs.last_mut() {
            Some(r) if b - r.1 <= gap_bins => r.1 = b,
            _ => runs.push((b, b)),
        }
    }
    // A triangle in a run's bins (one bin of slack each side) belongs to it.
    let mut bands: Vec<Band> = runs
        .iter()
        .map(|&(a, b)| {
            let full = (a..=b)
                .max_by(|x, y| area[*x].total_cmp(&area[*y]))
                .unwrap_or(a);
            let (mut hs, mut w) = (0f32, 0f32);
            for f in floors.iter().filter(|f| bin_of(f.1) == full) {
                hs += f.1 * f.2;
                w += f.2;
            }
            Band {
                tris: Vec::new(),
                level: if w > 0.0 {
                    hs / w
                } else {
                    lo + full as f32 * s.bin
                },
                area: 0.0,
            }
        })
        .collect();
    for f in floors {
        let b = bin_of(f.1);
        if let Some(k) = runs.iter().position(|&(a, z)| b + 1 >= a && b <= z + 1) {
            bands[k].tris.push(f.0);
            bands[k].area += f.2;
        }
    }
    bands
}

/// The deck a point is on ([`build`] step 5).
fn deck_of(decks: &[Deck], grids: &[Grid], s: &Settings, p: [f32; 3]) -> Option<usize> {
    if decks.is_empty() {
        return None;
    }
    let (h, xy) = s.up.split(p);
    let below: Vec<usize> = (0..decks.len())
        .filter(|&d| decks[d].level <= h + 0.3)
        .collect();
    below
        .iter()
        .rev()
        .copied()
        .find(|&d| grids[d].near(xy, 1.0))
        .or_else(|| below.last().copied())
        .or(Some(0))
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
        assert!(m.stats.loose_floor_area > 0.0, "the stairs are loose floor");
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
    }

    fn b_marker(m: &DeckMap, name: &str) -> Option<usize> {
        m.markers
            .iter()
            .find(|x| x.name == name)
            .and_then(|x| x.deck)
    }

    #[test]
    fn markers_go_on_the_nearest_deck_below_them() {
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
        assert_eq!(deck("Fuse_Box"), Some(0), "below every deck: the lowest");
        assert_eq!(m.ports.len(), 2);
        assert_eq!(m.ports[0].kind, Some("component"));
        assert_eq!(m.ports[0].deck, Some(0));
        assert_eq!(m.ports[1].kind, None);
        assert_eq!(m.ports[1].deck, Some(2));
        assert_eq!(m.other_names[0], ("crate_small".to_string(), 2));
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
            ("Screen_Terminal", Some("terminal")),
            ("hardpoint_cooler_left", Some("component")),
            ("hardpoint_door_left", None),
            ("embedded_light", None),
            ("pipe_straight", None),
        ] {
            assert_eq!(kind_of(n), k, "{n}");
        }
        assert_eq!(stem("Door_01"), "door");
    }
}
