//! What there is to fly to: cities, outposts, caves, bunkers and the rest, on every body that turns.
//!
//! `data/places.json` is baked from StarOrg Lab's collected places (`scripts/build_nav_places.py`).
//! Each has a fixed spot in its body's own frame. Many have no name of their own ("Rock cave"), so a
//! place carries what is around it too.
//!
//! **Nothing here has an id.** The game's own ids change with most builds (80 of about 1,700 on
//! Nyx I survived one update), so a saved [`Destination`] is a body, a spot and a name, and finds its
//! place again by being near it ([`Atlas::again`]).

use crate::guide::guide;
use crate::{Body, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// A saved destination is a place of the data when one this near has the same name, metres.
pub const SAME_PLACE: f64 = 500.0;

/// Kind ids and what they are called.
pub const KINDS: &[(&str, &str)] = &[
    ("city", "City"),
    ("station", "Station"),
    ("outpost", "Outpost"),
    ("guildhall", "Guild hall"),
    ("hab", "Habitation"),
    ("logistics", "Logistics site"),
    ("mining", "Extraction site"),
    ("farm", "Farm"),
    ("construction", "Construction site"),
    ("science", "Research site"),
    ("survey", "Survey site"),
    ("security", "Security post"),
    ("compound", "Compound"),
    ("cache", "Outlaw stash"),
    ("bunker", "Bunker"),
    ("derelict", "Derelict"),
    ("cave", "Cave"),
    ("terraformer", "Terraformer"),
    ("graveyard", "Ship graveyard"),
    ("memorial", "Memorial"),
    ("meteorite", "Meteorite site"),
    ("camp", "Campsite"),
    ("probe", "Probe"),
    ("comm", "Comm array"),
    ("poi", "Point of interest"),
    ("other", "Site"),
];

/// A kind's name; "Site" for one this build does not know.
pub fn kind_label(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(id, _)| *id == kind)
        .map_or("Site", |(_, l)| l)
}

/// One place. `body` indexes [`Atlas::bodies`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "(usize, String, String, Vec3, String)")]
pub struct Place {
    pub body: usize,
    /// One of [`KINDS`].
    pub kind: String,
    pub name: String,
    /// In the body's own frame, metres.
    pub loc: Vec3,
    /// The settlement and region it belongs to; empty when the data names none.
    pub near: String,
}

impl From<(usize, String, String, Vec3, String)> for Place {
    fn from((body, kind, name, loc, near): (usize, String, String, Vec3, String)) -> Self {
        Self {
            body,
            kind,
            name,
            loc,
            near,
        }
    }
}

/// A named region of a body, with the kind of land it is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "(usize, String, String, Vec3)")]
pub struct Region {
    /// Indexes [`Atlas::bodies`].
    pub body: usize,
    pub name: String,
    /// `desert`, `alpine`, ...
    pub biome: String,
    /// Its middle, in the body's own frame, metres.
    pub loc: Vec3,
}

impl From<(usize, String, String, Vec3)> for Region {
    fn from((body, name, biome, loc): (usize, String, String, Vec3)) -> Self {
        Self {
            body,
            name,
            biome,
            loc,
        }
    }
}

/// Where to go, as it is saved or sent in a link. Any spot, not only a [`Place`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Destination {
    /// Body id (`Nyx1`).
    pub body: String,
    pub name: String,
    pub loc: Vec3,
}

/// Which places to look for. All default: every one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<'a> {
    /// Every word has to be in the name, kind, surroundings, body or system. Case does not matter.
    pub text: &'a str,
    /// Body id.
    pub body: Option<&'a str>,
    /// One of [`KINDS`].
    pub kind: Option<&'a str>,
    /// Where the pilot is: body id and spot. Places on that body come first, nearest first.
    pub from: Option<(&'a str, Vec3)>,
}

/// A place that matched, with its distance along the ground when [`Query::from`] is on its body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found<'a> {
    pub place: &'a Place,
    pub body: &'a Body,
    pub distance: Option<f64>,
}

/// The bodies and their places.
#[derive(Debug, Clone, Deserialize)]
pub struct Atlas {
    /// Game builds the two halves of the data come from.
    pub map_build: String,
    pub sites_build: String,
    pub bodies: Vec<Body>,
    /// Only Nyx I's are named in the data.
    pub regions: Vec<Region>,
    pub places: Vec<Place>,
}

static ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/places.json")).expect("places.json")
});

/// The baked data, read on first use.
pub fn atlas() -> &'static Atlas {
    &ATLAS
}

impl Atlas {
    pub fn body(&self, id: &str) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// The places that match, best first, at most `limit`: near ones, then those whose name starts
    /// with the text, then by name.
    pub fn find(&self, q: &Query, limit: usize) -> Vec<Found<'_>> {
        let text = q.text.trim().to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut out: Vec<Found> = self
            .places
            .iter()
            .filter(|p| q.kind.is_none_or(|k| p.kind == k))
            .filter_map(|place| Some((place, self.bodies.get(place.body)?)))
            .filter(|(_, b)| q.body.is_none_or(|id| b.id == id))
            .filter(|(p, b)| {
                words.is_empty() || {
                    let hay = [&p.name, kind_label(&p.kind), &p.near, &b.name, &b.system]
                        .join(" ")
                        .to_lowercase();
                    words.iter().all(|w| hay.contains(w))
                }
            })
            .map(|(place, body)| Found {
                place,
                body,
                distance: q
                    .from
                    .filter(|(id, _)| *id == body.id)
                    .and_then(|(_, at)| Some(guide(at, place.loc, body.radius)?.distance)),
            })
            .collect();
        let starts = |f: &Found| !text.is_empty() && f.place.name.to_lowercase().starts_with(&text);
        out.sort_by(|a, b| {
            let far = |f: &Found| f.distance.unwrap_or(f64::INFINITY);
            far(a)
                .total_cmp(&far(b))
                .then_with(|| starts(b).cmp(&starts(a)))
                .then_with(|| a.place.name.cmp(&b.place.name))
        });
        out.truncate(limit);
        out
    }

    /// The place a saved destination means in this data: the nearest with its name within
    /// [`SAME_PLACE`]. `None`: a spot of the pilot's own, or a place an update removed.
    pub fn again(&self, d: &Destination) -> Option<&Place> {
        self.places
            .iter()
            .filter(|p| p.name == d.name && self.bodies.get(p.body).is_some_and(|b| b.id == d.body))
            .map(|p| (p, p.loc.distance(d.loc)))
            .filter(|(_, m)| *m <= SAME_PLACE)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_baked_data_is_whole() {
        let a = atlas();
        assert_eq!(a.bodies.len(), 28);
        assert!(a.places.len() > 2_800, "{}", a.places.len());
        let clock = crate::Clock::default();
        for b in &a.bodies {
            assert!(clock.turn(b, 1_798_200_000_000).is_some(), "{}", b.id);
            assert!(b.grid > b.radius && b.radius > 0.0, "{}", b.id);
        }
        assert_eq!(a.regions.len(), 8);
        assert!(a.regions.iter().all(|r| a.bodies[r.body].id == "Nyx1"));
        for p in &a.places {
            let b = &a.bodies[p.body];
            assert!(KINDS.iter().any(|(k, _)| *k == p.kind), "{p:?}");
            assert!(!p.name.trim().is_empty(), "{p:?}");
            // On the ground, or in low orbit: never deep inside the body or out of its zone.
            let r = p.loc.len();
            assert!(r > b.radius * 0.9 && r < b.grid, "{p:?} on {}", b.id);
        }
    }

    #[test]
    fn finds_by_words_in_any_order() {
        let a = atlas();
        let names = |text| -> Vec<&str> {
            let q = Query {
                text,
                ..Query::default()
            };
            let found = a.find(&q, 5);
            found.iter().map(|f| f.place.name.as_str()).collect()
        };
        assert_eq!(names("lorville"), ["Lorville"]);
        assert_eq!(names("HURSTON city"), ["Lorville"]);
        assert_eq!(names("babbage new"), ["New Babbage"]);
        assert!(names("no such place").is_empty());
        assert_eq!(names("cave").len(), 5, "at most the limit");
    }

    #[test]
    fn the_nearest_of_a_kind_comes_first() {
        let a = atlas();
        let at = Vec3::new(-693_000.0, -722_000.0, 26_000.0);
        let q = Query {
            kind: Some("cave"),
            from: Some(("Nyx1", at)),
            ..Query::default()
        };
        let found = a.find(&q, 20);
        assert_eq!(found.len(), 20);
        assert!(found.iter().all(|f| f.place.kind == "cave"));
        assert!(found.iter().all(|f| f.body.id == "Nyx1"));
        let d: Vec<f64> = found.iter().map(|f| f.distance.unwrap()).collect();
        assert!(d.is_sorted(), "{d:?}");
    }

    #[test]
    fn a_saved_place_is_found_again_after_an_update() {
        let a = atlas();
        let q = Query {
            text: "lorville",
            ..Query::default()
        };
        let p = a.find(&q, 1)[0].place;
        let mut d = Destination {
            body: "Stanton1".into(),
            name: p.name.clone(),
            loc: p.loc + Vec3::new(60.0, -60.0, 0.0),
        };
        assert_eq!(a.again(&d), Some(p));
        d.body = "Stanton2".into();
        assert_eq!(a.again(&d), None, "another body");
        d.body = "Stanton1".into();
        d.loc = p.loc + Vec3::new(5_000.0, 0.0, 0.0);
        assert_eq!(a.again(&d), None, "too far off");
    }
}
