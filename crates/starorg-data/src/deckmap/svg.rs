//! One SVG per deck, for eyeballing the trial: the outline, the markers by kind (a dot with
//! the node name as its tooltip) and the item ports. Every deck shares one frame, so the
//! pictures line up. The plan's first axis runs right, the second up (Z-up ships: x right,
//! +y, the nose, at the top).

use super::{DeckMap, Up};
use std::fmt::Write;

/// A marker kind's colour.
fn colour(kind: &str) -> &'static str {
    match kind {
        "door" => "#4fc3f7",
        "elevator" => "#81d4fa",
        "ladder" => "#b3e5fc",
        "bed" => "#ce93d8",
        "seat" => "#9575cd",
        "terminal" => "#80cbc4",
        "cargo" => "#ffb74d",
        "extinguisher" => "#ef5350",
        "fuse" => "#fff176",
        "toilet" => "#a1887f",
        "medical" => "#66bb6a",
        "locker" => "#90a4ae",
        "component" => "#ff8a65",
        _ => "#e0e0e0",
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The SVG of deck `d` (`None` when there is no such deck).
pub fn deck_svg(m: &DeckMap, d: usize, title: &str) -> Option<String> {
    let deck = m.decks.get(d)?;
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in m
        .decks
        .iter()
        .flat_map(|d| &d.outline)
        .flat_map(|r| &r.points)
    {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if !lo[0].is_finite() {
        lo = [0.0; 2];
        hi = [1.0; 2];
    }
    let pad = 4.0;
    let (w, h) = (hi[0] - lo[0] + 2.0 * pad, hi[1] - lo[1] + 2.0 * pad);
    let scale = (1200.0 / w.max(h)).max(1.0);
    let px = |p: [f32; 2]| ((p[0] - lo[0] + pad) * scale, (hi[1] - p[1] + pad) * scale);
    let (sw, sh) = (w * scale, h * scale + 40.0);
    let mut s = String::new();
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{sw:.0}" height="{sh:.0}" viewBox="0 0 {sw:.0} {sh:.0}" font-family="sans-serif">"##
    );
    let _ = writeln!(s, r##"<rect width="100%" height="100%" fill="#0b0f14"/>"##);
    let mut path = String::new();
    for r in &deck.outline {
        for (i, p) in r.points.iter().enumerate() {
            let (x, y) = px(*p);
            let _ = write!(path, "{}{x:.1},{y:.1} ", if i == 0 { "M" } else { "L" });
        }
        path.push_str("Z ");
    }
    let _ = writeln!(
        s,
        r##"<path d="{path}" fill="#16324a" fill-rule="evenodd" stroke="#4fc3f7" stroke-width="2"/>"##
    );
    let axis = match m.up {
        Up::Z => "x right, +y (fore) up",
        Up::Y => "x right, +z up",
        Up::X => "y right, +z up",
    };
    let _ = writeln!(
        s,
        r##"<text x="10" y="{:.0}" fill="#e0e0e0" font-size="16">{} - {} (level {:.2} m, {:.0} m²) - {axis}</text>"##,
        sh - 14.0,
        esc(title),
        esc(&deck.name),
        deck.level,
        deck.outline_area
    );
    for mk in m.markers.iter().filter(|x| x.deck == Some(d)) {
        let (_, xy) = m.up.split(mk.pos);
        let (x, y) = px(xy);
        let _ = writeln!(
            s,
            r##"<circle cx="{x:.1}" cy="{y:.1}" r="5" fill="{}"><title>{}: {}</title></circle>"##,
            colour(mk.kind),
            mk.kind,
            esc(&mk.name)
        );
    }
    for p in m.ports.iter().filter(|x| x.deck == Some(d)) {
        let (_, xy) = m.up.split(p.pos);
        let (x, y) = px(xy);
        let c = p.kind.map(colour).unwrap_or("#607d8b");
        let _ = writeln!(
            s,
            r##"<rect x="{:.1}" y="{:.1}" width="7" height="7" fill="none" stroke="{c}"><title>port: {}</title></rect>"##,
            x - 3.5,
            y - 3.5,
            esc(&p.name)
        );
    }
    s.push_str("</svg>\n");
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, SceneNode};
    use super::super::{Settings, build};
    use super::*;

    #[test]
    fn a_deck_svg_has_its_outline_and_its_markers_only() {
        let mut s = Scene::default();
        s.nodes.push(SceneNode {
            name: "interior_x".into(),
            parent: None,
            pos: [0.0; 3],
            interior: true,
        });
        for (name, z) in [("door_<a>", 0.5), ("bed_b", 3.5)] {
            s.nodes.push(SceneNode {
                name: name.into(),
                parent: Some(0),
                pos: [2.0, 2.0, z],
                interior: true,
            });
        }
        for h in [0.0f32, 3.0] {
            for t in [
                [[0.0, 0.0, h], [10.0, 0.0, h], [10.0, 6.0, h]],
                [[0.0, 0.0, h], [10.0, 6.0, h], [0.0, 6.0, h]],
            ] {
                s.triangles.push(t);
                s.tri_node.push(0);
            }
        }
        let m = build(&s, &Settings::default());
        assert_eq!(m.decks.len(), 2);
        let svg = deck_svg(&m, 0, "Test & ship").unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("<path d=\"M"));
        assert!(svg.contains("door: door_&lt;a&gt;") && !svg.contains("bed_b"));
        assert!(svg.contains("Test &amp; ship - Deck 1"));
        assert!(deck_svg(&m, 2, "x").is_none());
    }
}
