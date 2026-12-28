//! A deck's outline seen from above: its walkable cells (or floor triangles drawn) in a grid
//! of square cells, one-cell cracks are closed, patches and holes smaller than
//! `min_patch` are dropped (filled), the edges between filled and empty cells are chained
//! into rings, and the rings are simplified (Douglas-Peucker). Outer rings run
//! counter-clockwise, holes clockwise (x right, y up).

use serde::Serialize;
use std::collections::HashMap;

/// One closed ring of an outline, in metres (the first point is not repeated at the end).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ring {
    pub hole: bool,
    pub points: Vec<[f32; 2]>,
}

/// The filled cells of one deck: the outline is traced from it, and markers are checked
/// against it.
#[derive(Debug, Clone)]
pub struct Grid {
    pub origin: [f32; 2],
    pub cell: f32,
    pub w: usize,
    pub h: usize,
    pub filled: Vec<bool>,
}

impl Grid {
    fn idx(&self, i: usize, j: usize) -> usize {
        j * self.w + i
    }

    fn get(&self, i: isize, j: isize) -> bool {
        i >= 0
            && j >= 0
            && (i as usize) < self.w
            && (j as usize) < self.h
            && self.filled[self.idx(i as usize, j as usize)]
    }

    /// Filled area, square metres.
    pub fn area(&self) -> f32 {
        self.filled.iter().filter(|f| **f).count() as f32 * self.cell * self.cell
    }

    /// Whether a filled cell lies within `slack` metres of `p`.
    pub fn near(&self, p: [f32; 2], slack: f32) -> bool {
        let r = (slack / self.cell).ceil() as isize;
        let ci = ((p[0] - self.origin[0]) / self.cell).floor() as isize;
        let cj = ((p[1] - self.origin[1]) / self.cell).floor() as isize;
        (-r..=r).any(|dj| (-r..=r).any(|di| self.get(ci + di, cj + dj)))
    }

    /// A grid with the plan cells `cells` filled (`(i, j)` covers `[i, i + 1) x [j, j + 1)`
    /// times `cell` metres), with a two-cell margin around them.
    pub fn from_cells(cells: &[(i32, i32)], cell: f32) -> Grid {
        let (Some(i0), Some(j0)) = (
            cells.iter().map(|c| c.0).min(),
            cells.iter().map(|c| c.1).min(),
        ) else {
            return Grid {
                origin: [0.0; 2],
                cell,
                w: 0,
                h: 0,
                filled: Vec::new(),
            };
        };
        let i1 = cells.iter().map(|c| c.0).max().unwrap_or(i0);
        let j1 = cells.iter().map(|c| c.1).max().unwrap_or(j0);
        let (w, h) = ((i1 - i0) as usize + 5, (j1 - j0) as usize + 5);
        let mut g = Grid {
            origin: [(i0 - 2) as f32 * cell, (j0 - 2) as f32 * cell],
            cell,
            w,
            h,
            filled: vec![false; w * h],
        };
        for c in cells {
            let k = g.idx((c.0 - i0 + 2) as usize, (c.1 - j0 + 2) as usize);
            g.filled[k] = true;
        }
        g
    }

    /// The cells of `tris` (2D) with a one-cell margin around them.
    pub fn raster(tris: &[[[f32; 2]; 3]], cell: f32) -> Grid {
        let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for t in tris {
            for p in t {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        if tris.is_empty() {
            return Grid {
                origin: [0.0; 2],
                cell,
                w: 0,
                h: 0,
                filled: Vec::new(),
            };
        }
        let origin = [lo[0] - 2.0 * cell, lo[1] - 2.0 * cell];
        let w = ((hi[0] - origin[0]) / cell).ceil() as usize + 3;
        let h = ((hi[1] - origin[1]) / cell).ceil() as usize + 3;
        let mut g = Grid {
            origin,
            cell,
            w,
            h,
            filled: vec![false; w * h],
        };
        let at = |v: f32, o: f32| ((v - o) / cell).floor().max(0.0) as usize;
        for t in tris {
            let (mut a, mut b) = ([usize::MAX; 2], [0usize; 2]);
            for p in t {
                for k in 0..2 {
                    let c = at(p[k], origin[k]);
                    a[k] = a[k].min(c);
                    b[k] = b[k].max(c);
                }
            }
            // Thin slivers still mark the cells of their corners (nudged inside, so a corner
            // on a cell line marks the cell of the triangle) and middle.
            let mid = [
                (t[0][0] + t[1][0] + t[2][0]) / 3.0,
                (t[0][1] + t[1][1] + t[2][1]) / 3.0,
            ];
            let nudged = t.map(|p| [p[0] + (mid[0] - p[0]) * 0.01, p[1] + (mid[1] - p[1]) * 0.01]);
            for p in nudged.iter().chain(std::iter::once(&mid)) {
                let k = g.idx(
                    at(p[0], origin[0]).min(w - 1),
                    at(p[1], origin[1]).min(h - 1),
                );
                g.filled[k] = true;
            }
            for j in a[1]..=b[1].min(h - 1) {
                for i in a[0]..=b[0].min(w - 1) {
                    let c = [
                        origin[0] + (i as f32 + 0.5) * cell,
                        origin[1] + (j as f32 + 0.5) * cell,
                    ];
                    if inside(t, c) {
                        let k = g.idx(i, j);
                        g.filled[k] = true;
                    }
                }
            }
        }
        g
    }

    /// Close one-cell cracks (dilate, then erode, 8 neighbours).
    pub fn close(&mut self) {
        let grow = |g: &Grid, want: bool| -> Vec<bool> {
            let mut out = g.filled.clone();
            for j in 0..g.h as isize {
                for i in 0..g.w as isize {
                    let any = (-1..=1).any(|dj| (-1..=1).any(|di| g.get(i + di, j + dj) == want));
                    if any {
                        out[g.idx(i as usize, j as usize)] = want;
                    }
                }
            }
            out
        };
        self.filled = grow(self, true);
        self.filled = grow(self, false);
    }

    /// Drop filled patches smaller than `min_area` and fill holes smaller than it (4
    /// neighbours; the empty area touching the border is never a hole).
    pub fn drop_small(&mut self, min_area: f32) {
        let min_cells = (min_area / (self.cell * self.cell)).ceil() as usize;
        for want in [true, false] {
            let mut seen = vec![false; self.filled.len()];
            for start in 0..self.filled.len() {
                if seen[start] || self.filled[start] != want {
                    continue;
                }
                let mut part = vec![start];
                let mut todo = vec![start];
                seen[start] = true;
                let mut border = false;
                while let Some(k) = todo.pop() {
                    let (i, j) = ((k % self.w) as isize, (k / self.w) as isize);
                    if i == 0 || j == 0 || i as usize == self.w - 1 || j as usize == self.h - 1 {
                        border = true;
                    }
                    for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (ni, nj) = (i + di, j + dj);
                        if ni < 0 || nj < 0 || ni as usize >= self.w || nj as usize >= self.h {
                            continue;
                        }
                        let n = self.idx(ni as usize, nj as usize);
                        if !seen[n] && self.filled[n] == want {
                            seen[n] = true;
                            todo.push(n);
                            part.push(n);
                        }
                    }
                }
                let small = part.len() < min_cells && (want || !border);
                if small {
                    for k in part {
                        self.filled[k] = !want;
                    }
                }
            }
        }
    }

    /// The boundary rings, simplified to `tolerance` metres; rings that end up with fewer
    /// than 3 points are left out.
    pub fn rings(&self, tolerance: f32) -> Vec<Ring> {
        // Directed edges between grid vertices, the filled cell on the left.
        let mut edges: Vec<((isize, isize), (isize, isize))> = Vec::new();
        for j in 0..self.h as isize {
            for i in 0..self.w as isize {
                if !self.get(i, j) {
                    continue;
                }
                if !self.get(i, j - 1) {
                    edges.push(((i, j), (i + 1, j)));
                }
                if !self.get(i + 1, j) {
                    edges.push(((i + 1, j), (i + 1, j + 1)));
                }
                if !self.get(i, j + 1) {
                    edges.push(((i + 1, j + 1), (i, j + 1)));
                }
                if !self.get(i - 1, j) {
                    edges.push(((i, j + 1), (i, j)));
                }
            }
        }
        let mut from: HashMap<(isize, isize), Vec<usize>> = HashMap::new();
        for (k, e) in edges.iter().enumerate() {
            from.entry(e.0).or_default().push(k);
        }
        let mut used = vec![false; edges.len()];
        let mut out = Vec::new();
        for first in 0..edges.len() {
            if used[first] {
                continue;
            }
            let mut ring: Vec<(isize, isize)> = Vec::new();
            let mut k = first;
            loop {
                used[k] = true;
                let (a, b) = edges[k];
                ring.push(a);
                let dir = (b.0 - a.0, b.1 - a.1);
                // At a corner where two cells touch diagonally, turn left first.
                let next = from.get(&b).and_then(|list| {
                    list.iter().copied().filter(|n| !used[*n]).max_by_key(|n| {
                        let e = edges[*n];
                        let d = (e.1.0 - e.0.0, e.1.1 - e.0.1);
                        dir.0 * d.1 - dir.1 * d.0
                    })
                });
                match next {
                    Some(n) => k = n,
                    None => break,
                }
            }
            let pts: Vec<[f32; 2]> = corners(&ring)
                .iter()
                .map(|v| {
                    [
                        self.origin[0] + v.0 as f32 * self.cell,
                        self.origin[1] + v.1 as f32 * self.cell,
                    ]
                })
                .collect();
            let hole = signed_area(&pts) < 0.0;
            let pts = simplify_ring(&pts, tolerance);
            if pts.len() >= 3 {
                out.push(Ring { hole, points: pts });
            }
        }
        out
    }
}

/// Whether `p` lies in triangle `t` (either winding, edges included).
fn inside(t: &[[f32; 2]; 3], p: [f32; 2]) -> bool {
    let s =
        |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
    let neg = d0 < 0.0 || d1 < 0.0 || d2 < 0.0;
    let pos = d0 > 0.0 || d1 > 0.0 || d2 > 0.0;
    !(neg && pos)
}

/// The ring without the points in the middle of straight runs.
fn corners(ring: &[(isize, isize)]) -> Vec<(isize, isize)> {
    let n = ring.len();
    (0..n)
        .filter(|&i| {
            let (p, c, q) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            (c.0 - p.0) * (q.1 - c.1) - (c.1 - p.1) * (q.0 - c.0) != 0
        })
        .map(|i| ring[i])
        .collect()
}

/// Shoelace area: positive counter-clockwise.
pub fn signed_area(p: &[[f32; 2]]) -> f32 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f32>()
        / 2.0
}

fn dist_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (x * x + y * y).sqrt()
}

fn dp(p: &[[f32; 2]], tol: f32, keep: &mut [bool], lo: usize, hi: usize) {
    if hi <= lo + 1 {
        return;
    }
    let (mut best, mut at) = (0.0, lo);
    for i in lo + 1..hi {
        let d = dist_to_segment(p[i], p[lo], p[hi]);
        if d > best {
            best = d;
            at = i;
        }
    }
    if best > tol {
        keep[at] = true;
        dp(p, tol, keep, lo, at);
        dp(p, tol, keep, at, hi);
    }
}

/// Douglas-Peucker on a closed ring: split at the point farthest from the first one.
pub fn simplify_ring(p: &[[f32; 2]], tol: f32) -> Vec<[f32; 2]> {
    if p.len() <= 3 || tol <= 0.0 {
        return p.to_vec();
    }
    let d = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    let far = (1..p.len())
        .max_by(|&a, &b| d(p[0], p[a]).total_cmp(&d(p[0], p[b])))
        .unwrap_or(1);
    let mut closed = p.to_vec();
    closed.push(p[0]);
    let mut keep = vec![false; closed.len()];
    keep[0] = true;
    keep[far] = true;
    dp(&closed, tol, &mut keep, 0, far);
    dp(&closed, tol, &mut keep, far, closed.len() - 1);
    closed.pop();
    closed
        .into_iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(x, _)| x)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> [[[f32; 2]; 3]; 2] {
        [
            [[x0, y0], [x1, y0], [x1, y1]],
            [[x0, y0], [x1, y1], [x0, y1]],
        ]
    }

    #[test]
    fn a_rectangle_is_one_counter_clockwise_ring_of_four_corners() {
        let mut g = Grid::raster(&rect(0.0, 0.0, 10.0, 4.0), 0.25);
        g.close();
        g.drop_small(1.0);
        assert!((g.area() - 40.0).abs() < 2.0, "{}", g.area());
        let r = g.rings(0.3);
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(!r[0].hole);
        assert_eq!(r[0].points.len(), 4, "{:?}", r[0].points);
        assert!(signed_area(&r[0].points) > 35.0);
    }

    #[test]
    fn a_hole_is_a_clockwise_ring_and_a_tiny_hole_is_filled() {
        // A 10x10 floor with a 4x4 stairwell, as four strips.
        let mut tris = Vec::new();
        tris.extend(rect(0.0, 0.0, 10.0, 3.0));
        tris.extend(rect(0.0, 7.0, 10.0, 10.0));
        tris.extend(rect(0.0, 3.0, 3.0, 7.0));
        tris.extend(rect(7.0, 3.0, 10.0, 7.0));
        let mut g = Grid::raster(&tris, 0.25);
        g.close();
        g.drop_small(1.0);
        let r = g.rings(0.3);
        assert_eq!(r.iter().filter(|x| x.hole).count(), 1, "{r:?}");
        assert_eq!(r.iter().filter(|x| !x.hole).count(), 1);
        // A 0.5 m gap is filled (under 1 m²).
        let mut tris = Vec::new();
        tris.extend(rect(0.0, 0.0, 10.0, 4.0));
        tris.extend(rect(0.0, 4.5, 10.0, 8.0));
        tris.extend(rect(0.0, 4.0, 4.0, 4.5));
        tris.extend(rect(4.5, 4.0, 10.0, 4.5));
        let mut g = Grid::raster(&tris, 0.25);
        g.close();
        g.drop_small(1.0);
        assert_eq!(g.rings(0.3).iter().filter(|x| x.hole).count(), 0);
    }

    #[test]
    fn small_patches_go_and_markers_find_the_floor() {
        let mut tris = rect(0.0, 0.0, 10.0, 10.0).to_vec();
        tris.extend(rect(20.0, 20.0, 20.5, 20.5));
        let mut g = Grid::raster(&tris, 0.25);
        g.close();
        g.drop_small(1.0);
        assert_eq!(g.rings(0.3).len(), 1);
        assert!(g.near([5.0, 5.0], 0.0));
        assert!(g.near([10.5, 5.0], 1.0));
        assert!(!g.near([20.2, 20.2], 0.5));
    }

    #[test]
    fn simplify_keeps_corners_and_drops_wobble() {
        let mut p = Vec::new();
        for i in 0..=20 {
            p.push([i as f32 * 0.5, if i % 2 == 0 { 0.0 } else { 0.05 }]);
        }
        p.push([10.0, 5.0]);
        p.push([0.0, 5.0]);
        let s = simplify_ring(&p, 0.2);
        assert_eq!(s.len(), 4, "{s:?}");
        assert!(Grid::raster(&[], 0.25).rings(0.3).is_empty());
    }

    #[test]
    fn cells_make_the_same_outline_as_their_floor() {
        // 10 x 4 m from cell -4 on: x -1..9, y 0..4.
        let cells: Vec<(i32, i32)> = (-4..36)
            .flat_map(|i| (0..16).map(move |j| (i, j)))
            .collect();
        let mut g = Grid::from_cells(&cells, 0.25);
        g.close();
        g.drop_small(1.0);
        assert_eq!(g.area(), 40.0);
        let r = g.rings(0.3);
        assert_eq!(r.len(), 1, "{r:?}");
        let xs: Vec<f32> = r[0].points.iter().map(|p| p[0]).collect();
        assert_eq!(xs.iter().copied().fold(f32::INFINITY, f32::min), -1.0);
        assert_eq!(xs.iter().copied().fold(f32::NEG_INFINITY, f32::max), 9.0);
        assert!(g.near([0.0, 2.0], 0.0) && !g.near([-3.0, 2.0], 0.5));
        assert!(Grid::from_cells(&[], 0.25).rings(0.3).is_empty());
    }
}
