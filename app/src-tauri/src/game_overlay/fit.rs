//! Where a design's parts and the window go on the monitor (docs/plans/specs/game-overlay.md,
//! "Scale and place"). Pure, and the only place this sum is done: the page is told the outcome.
//!
//! One factor for both ways, so nothing is stretched. Logical px throughout.

use super::{Area, Place};
use serde_json::{Value as Json, json};
use starorg_core::config::{GameOverlayAnchor as Anchor, GameOverlayFit as Fit, GameOverlayPrefs};
use std::collections::BTreeMap;

/// Kept free around the parts, for a glow or an edge drawn over a part's own rectangle.
const MARGIN: f64 = 8.0;

/// A part's id and its x, y, width and height as fractions of the canvas.
pub type Placed = (String, [f64; 4]);

/// The window's place, and each part's upper left corner counted from the window's.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub place: Place,
    pub page: String,
    /// Canvas px to logical px.
    pub k: f64,
    pub parts: Vec<(String, [f64; 2])>,
}

impl Layout {
    /// The `place` message.
    pub fn to_json(&self, opacity: f64) -> Json {
        let parts: serde_json::Map<String, Json> = self
            .parts
            .iter()
            .map(|(id, at)| (id.clone(), json!(at)))
            .collect();
        json!({
            "page": self.page, "w": self.place.on.width, "h": self.place.on.height,
            "k": self.k, "opacity": opacity, "parts": parts,
        })
    }
}

/// What is laid out.
pub struct Canvas<'a> {
    pub w: u32,
    pub h: u32,
    /// The page shown and its parts, those not showing now too: one coming and going moves
    /// nothing.
    pub page: &'a str,
    pub parts: &'a [Placed],
    /// The places of every page's parts: the factor is one for the whole design.
    pub all: &'a [[f64; 4]],
}

/// A design on a monitor, in logical px counted from the monitor's corner.
struct Fitted {
    k: f64,
    monitor: (f64, f64),
    /// x, y, width and height.
    room: [f64; 4],
    canvas: (f64, f64),
}

impl Fitted {
    fn new(monitor: Area, (w, h): (u32, u32), all: &[[f64; 4]], p: &GameOverlayPrefs) -> Self {
        let (mw, mh) = (f64::from(monitor.width), f64::from(monitor.height));
        let (dw, dh) = (f64::from(w), f64::from(h));
        let mut k = (mw / dw).min(mh / dh) * p.scale;
        for [_, _, w, h] in all {
            k = k.min(mw / (w * dw)).min(mh / (h * dh));
        }
        let (rw, rh) = match p.fit {
            Fit::Keep => ((dw * k).min(mw), (dh * k).min(mh)),
            Fit::Spread => (mw, mh),
        };
        let (ax, ay) = anchor(p.anchor);
        Self {
            k,
            monitor: (mw, mh),
            room: [(mw - rw) * ax, (mh - rh) * ay, rw, rh],
            canvas: (dw, dh),
        }
    }

    /// Where a part is.
    fn rect(&self, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
        // A part's share of the free way: 0 at the near edge, 1 at the far one.
        let along = |at: f64, len: f64, room: f64, size: f64| {
            let f = if len < 1.0 { at / (1.0 - len) } else { 0.5 };
            f.clamp(0.0, 1.0) * (room - size)
        };
        let [rx, ry, rw, rh] = self.room;
        let (pw, ph) = (w * self.canvas.0 * self.k, h * self.canvas.1 * self.k);
        [rx + along(x, w, rw, pw), ry + along(y, h, rh, ph), pw, ph]
    }

    /// Canvas px to logical px, as a page is told.
    fn told_k(&self) -> f64 {
        (self.k * 1e5).round() / 1e5
    }
}

fn hundredths(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Where the parts of a `w` by `h` canvas show, counted from the monitor's corner: the factor, and
/// x, y, width and height by page and part. `all` as in [`Canvas`].
pub fn on_monitor<'a>(
    monitor: Area,
    size: (u32, u32),
    all: &[[f64; 4]],
    pages: impl Iterator<Item = (&'a str, Vec<Placed>)>,
    p: &GameOverlayPrefs,
) -> (f64, BTreeMap<String, BTreeMap<String, [f64; 4]>>) {
    let f = Fitted::new(monitor, size, all, p);
    let rects = pages
        .map(|(page, parts)| {
            let parts = parts
                .into_iter()
                .map(|(id, at)| (id, f.rect(at).map(hundredths)))
                .collect();
            (page.to_owned(), parts)
        })
        .collect();
    (f.told_k(), rects)
}

/// Lay `c` out on `monitor`. `fixed`: the window takes the whole room whatever the page is, for a
/// route where each move costs something.
pub fn layout(monitor: Area, c: &Canvas, p: &GameOverlayPrefs, fixed: bool) -> Layout {
    let f = Fitted::new(monitor, (c.w, c.h), c.all, p);
    let ((mw, mh), [rx, ry, rw, rh]) = (f.monitor, f.room);
    let boxes: Vec<(&str, [f64; 4])> = c
        .parts
        .iter()
        .map(|(id, at)| (id.as_str(), f.rect(*at)))
        .collect();
    let edge = |low: usize, far: bool| {
        let all = boxes
            .iter()
            .map(move |(_, b)| if far { b[low] + b[low + 2] } else { b[low] });
        if far {
            all.fold(f64::MIN, f64::max) + MARGIN
        } else {
            all.fold(f64::MAX, f64::min) - MARGIN
        }
    };
    let (x0, y0, x1, y1) = if fixed || boxes.is_empty() {
        (rx, ry, rx + rw, ry + rh)
    } else {
        (edge(0, false), edge(1, false), edge(0, true), edge(1, true))
    };
    // Whole px, outwards, on the monitor. A hair over a whole number is that number.
    let low = |v: f64| (v + 1e-6).floor().max(0.0);
    let high = |v: f64, m: f64| (v - 1e-6).ceil().min(m);
    let (x0, y0) = (low(x0), low(y0));
    let on = Area {
        x: x0 as i32,
        y: y0 as i32,
        width: (high(x1, mw) - x0).max(1.0) as i32,
        height: (high(y1, mh) - y0).max(1.0) as i32,
    };
    Layout {
        place: Place { monitor, on },
        page: c.page.to_owned(),
        k: f.told_k(),
        parts: boxes
            .into_iter()
            .map(|(id, b)| {
                (
                    id.to_owned(),
                    [hundredths(b[0] - x0), hundredths(b[1] - y0)],
                )
            })
            .collect(),
    }
}

fn anchor(a: Anchor) -> (f64, f64) {
    match a {
        Anchor::TopLeft => (0.0, 0.0),
        Anchor::Top => (0.5, 0.0),
        Anchor::TopRight => (1.0, 0.0),
        Anchor::Left => (0.0, 0.5),
        Anchor::Center => (0.5, 0.5),
        Anchor::Right => (1.0, 0.5),
        Anchor::BottomLeft => (0.0, 1.0),
        Anchor::Bottom => (0.5, 1.0),
        Anchor::BottomRight => (1.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4096 x 1728 at 1.25.
    const WIDE: Area = Area {
        x: 0,
        y: 0,
        width: 3277,
        height: 1382,
    };

    fn prefs() -> GameOverlayPrefs {
        GameOverlayPrefs::default()
    }

    fn corners() -> Vec<Placed> {
        [
            ("tl", [0.0, 0.0, 0.2, 0.1]),
            ("tr", [0.8, 0.0, 0.2, 0.1]),
            ("bl", [0.0, 0.9, 0.2, 0.1]),
            ("br", [0.8, 0.9, 0.2, 0.1]),
        ]
        .map(|(id, at)| (id.to_owned(), at))
        .to_vec()
    }

    fn lay_on(m: Area, size: (u32, u32), parts: &[Placed], p: &GameOverlayPrefs) -> Layout {
        let all: Vec<_> = parts.iter().map(|x| x.1).collect();
        let c = Canvas {
            w: size.0,
            h: size.1,
            page: "page-1",
            parts,
            all: &all,
        };
        layout(m, &c, p, false)
    }

    fn lay(parts: &[Placed], p: &GameOverlayPrefs) -> Layout {
        lay_on(WIDE, (1920, 1080), parts, p)
    }

    /// The parts as rectangles on the monitor.
    fn rects(l: &Layout, parts: &[Placed], (w, h): (f64, f64)) -> Vec<[f64; 4]> {
        l.parts
            .iter()
            .zip(parts)
            .map(|((_, at), (_, r))| {
                [
                    at[0] + f64::from(l.place.on.x),
                    at[1] + f64::from(l.place.on.y),
                    r[2] * w * l.k,
                    r[3] * h * l.k,
                ]
            })
            .collect()
    }

    #[test]
    fn a_16_by_9_design_sits_in_the_middle_of_a_21_by_9_monitor() {
        let l = lay(&corners(), &prefs());
        assert!((l.k - 1382.0 / 1080.0).abs() < 1e-4, "{}", l.k);
        // 2457 wide, 410 free on each side; the margin on top of that.
        assert_eq!((l.place.on.x, l.place.on.width), (402, 2473));
        assert_eq!((l.place.on.y, l.place.on.height), (0, 1382));
        assert_eq!(l.parts[0].0, "tl");
        assert!((l.parts[0].1[0] - 8.06).abs() < 0.02, "{:?}", l.parts[0]);
    }

    #[test]
    fn it_goes_to_the_corner_the_player_chose() {
        let at = |a| {
            let p = GameOverlayPrefs {
                anchor: a,
                scale: 0.5,
                ..prefs()
            };
            let on = lay(&corners(), &p).place.on;
            (on.x, on.y, on.x + on.width, on.y + on.height)
        };
        let (x, y, ..) = at(Anchor::TopLeft);
        assert_eq!((x, y), (0, 0));
        let (.., x, y) = at(Anchor::BottomRight);
        assert_eq!((x, y), (3277, 1382));
        let (_, y0, _, y1) = at(Anchor::Left);
        assert!((y0 - (1382 - y1)).abs() <= 1, "{y0} {y1}");
    }

    #[test]
    fn spread_puts_corner_parts_in_the_corners_and_stretches_nothing() {
        let p = GameOverlayPrefs {
            fit: Fit::Spread,
            ..prefs()
        };
        let parts = corners();
        let l = lay(&parts, &p);
        assert_eq!(l.place, Place::whole(WIDE));
        let r = rects(&l, &parts, (1920.0, 1080.0));
        assert_eq!((r[0][0], r[0][1]), (0.0, 0.0));
        assert!((r[3][0] + r[3][2] - 3277.0).abs() < 0.1);
        assert!((r[3][1] + r[3][3] - 1382.0).abs() < 0.1);
        for x in &r {
            assert!((x[2] / x[3] - 384.0 / 108.0).abs() < 1e-6);
        }
    }

    /// Up to the size that fits the monitor, parts that did not overlap still do not.
    #[test]
    fn no_new_overlap() {
        let parts: Vec<Placed> = [
            [0.0, 0.1, 0.3, 0.2],
            [0.3, 0.1, 0.1, 0.2],
            [0.4, 0.05, 0.6, 0.3],
            [0.0, 0.35, 0.5, 0.65],
            [0.5, 0.35, 0.5, 0.65],
        ]
        .iter()
        .enumerate()
        .map(|(i, r)| (format!("p{i}"), *r))
        .collect();
        for fit in [Fit::Keep, Fit::Spread] {
            for scale in [0.25, 0.6, 1.0] {
                let p = GameOverlayPrefs {
                    fit,
                    scale,
                    ..prefs()
                };
                let r = rects(&lay(&parts, &p), &parts, (1920.0, 1080.0));
                for (i, a) in r.iter().enumerate() {
                    for b in &r[i + 1..] {
                        let over =
                            |n: usize| (a[n] + a[n + 2]).min(b[n] + b[n + 2]) - a[n].max(b[n]);
                        assert!(
                            over(0) < 0.05 || over(1) < 0.05,
                            "{fit:?} {scale}: {a:?} {b:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_part_never_leaves_the_monitor_however_large_the_scale() {
        for size in [(1920, 1080), (1080, 1920), (3840, 360)] {
            for r in [
                [0.0, 0.0, 1.0, 0.2],
                [0.4, 0.4, 0.6, 0.6],
                [0.9, 0.9, 0.1, 0.1],
            ] {
                for fit in [Fit::Keep, Fit::Spread] {
                    let p = GameOverlayPrefs {
                        scale: 2.0,
                        fit,
                        ..prefs()
                    };
                    let parts = [("a".to_owned(), r)];
                    let l = lay_on(WIDE, size, &parts, &p);
                    let b = rects(&l, &parts, (f64::from(size.0), f64::from(size.1)))[0];
                    assert!(b[0] >= -0.01 && b[0] + b[2] <= 3277.05, "{size:?} {b:?}");
                    assert!(b[1] >= -0.01 && b[1] + b[3] <= 1382.05, "{size:?} {b:?}");
                    assert_eq!(l.place.area(), l.place.on, "whole and on the monitor");
                }
            }
        }
    }

    #[test]
    fn the_window_is_the_box_around_the_page_or_one_fixed_size() {
        let strip = [("s".to_owned(), [0.0, 0.0, 1.0, 0.1])];
        let l = lay(&strip, &prefs());
        assert_eq!((l.place.on.y, l.place.on.height), (0, 147));
        let c = Canvas {
            w: 1920,
            h: 1080,
            page: "page-1",
            parts: &strip,
            all: &[strip[0].1],
        };
        let fixed = layout(WIDE, &c, &prefs(), true).place.on;
        assert_eq!((fixed.y, fixed.height), (0, 1382));
        assert_eq!((fixed.x, fixed.width), (410, 2457));
        // No part: the room, so a page without parts is no error.
        assert_eq!(lay(&[], &prefs()).place.on, fixed);
    }

    #[test]
    fn the_message_names_the_parts() {
        let l = lay(&corners()[..1], &prefs());
        let j = l.to_json(0.8);
        assert_eq!(j["opacity"], 0.8);
        assert_eq!(j["page"], "page-1");
        assert!(j["parts"]["tl"][0].is_number());
    }

    /// What arranging starts from is where the parts show.
    #[test]
    fn on_the_whole_monitor_the_parts_are_where_the_window_puts_them() {
        let parts = corners();
        let all: Vec<_> = parts.iter().map(|x| x.1).collect();
        for (fit, scale) in [(Fit::Keep, 1.0), (Fit::Keep, 0.5), (Fit::Spread, 0.7)] {
            let p = GameOverlayPrefs {
                fit,
                scale,
                ..prefs()
            };
            let pages = [("page-1", parts.clone()), ("empty", vec![])];
            let (k, on) = on_monitor(WIDE, (1920, 1080), &all, pages.into_iter(), &p);
            let l = lay(&parts, &p);
            assert_eq!(k, l.k);
            assert!(on["empty"].is_empty());
            for ((id, _), want) in parts.iter().zip(rects(&l, &parts, (1920.0, 1080.0))) {
                for (a, b) in on["page-1"][id].iter().zip(want) {
                    assert!((a - b).abs() < 0.05, "{id}: {a} {b}");
                }
            }
        }
    }

    /// `screen` in the contract's fixture: the canvas the page makes for this monitor shows the
    /// part where it was.
    #[test]
    fn a_canvas_of_the_monitors_shape_shows_each_part_where_it_was() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../../fixtures/game-overlay-arrange.json"
        ))
        .unwrap();
        let cases = fixture["screen"].as_array().unwrap();
        assert!(cases.len() >= 6);
        for c in cases {
            let size = |of: &str| {
                let n = |k: &str| c[of][k].as_u64().unwrap() as u32;
                (n("w"), n("h"))
            };
            let four = |of: &str| -> [f64; 4] { serde_json::from_value(c[of].clone()).unwrap() };
            let (w, h) = size("monitor");
            let monitor = Area {
                x: 0,
                y: 0,
                width: w as i32,
                height: h as i32,
            };
            let part = four("part");
            let pages = [("p", vec![("a".to_owned(), part)])].into_iter();
            let (_, on) = on_monitor(monitor, size("canvas"), &[part], pages, &prefs());
            for (got, want) in on["p"]["a"].iter().zip(four("rect")) {
                assert!((got - want).abs() <= 0.5, "{}: {got} {want}", c["name"]);
            }
        }
    }
}
