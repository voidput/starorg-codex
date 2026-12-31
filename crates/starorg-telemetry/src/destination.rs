//! What sort of place a quantum jump ends at, from the destination's name. The name tells where
//! the player goes and stays in this module: only the word leaves it (`ship.quantum.destination_kind`).
//!
//! The frame gives a name and no type, so this goes by exclusion: the few worlds, stations and
//! rocks are known by name or by how names of their sort are built, and any other named place is
//! on the ground. The names are the game's English ones. A name with no Latin letter in it is
//! `marker`; another language in Latin letters may read as `surface`.
//!
//! The method and the first lists are from Stay On Target (`link/src/quantum.rs`, MIT, Copyright
//! (c) 2026 Stay On Target contributors, <https://github.com/Adobe-Wan/stay-on-target>; notice in
//! `THIRD_PARTY_NOTICES.md`). Changed here: Lagrange points, stars and beacons are `marker`,
//! asteroid bases and mining bases are `rocks`, clinics of a station are `station`, checked
//! against the names and types of the game's own star map.

/// The values of `ship.quantum.destination_kind`.
pub const KINDS: [&str; 5] = ["marker", "world", "station", "surface", "rocks"];

/// Planets and moons of Stanton, Pyro and Nyx.
const WORLDS: [&str; 33] = [
    "aberdeen",
    "adir",
    "arccorp",
    "arial",
    "bloom",
    "calliope",
    "cellin",
    "clio",
    "crusader",
    "daymar",
    "delamar",
    "euterpe",
    "fairo",
    "fuego",
    "green",
    "hurston",
    "ignis",
    "ita",
    "lyria",
    "magda",
    "microtech",
    "monox",
    "nyx i",
    "nyx ii",
    "nyx iii",
    "pyro i",
    "pyro iv",
    "pyro v",
    "terminus",
    "vatra",
    "vuur",
    "wala",
    "yela",
];
/// Stations whose names do not say so.
const STATIONS: [&str; 20] = [
    "baijini point",
    "checkmate",
    "covalex shipping hub gundo",
    "cry-astro service 042",
    "distress beacon",
    "dudley & daughters",
    "endgame",
    "everus harbor",
    "gaslight",
    "grim hex",
    "icc probe 126",
    "ins jericho",
    "levski",
    "megumi refueling",
    "orbituary",
    "patch city",
    "port tressler",
    "rat's nest",
    "rod's fuel 'n supplies",
    "security post kareah",
];
const STATION_STARTS: [&str; 4] = ["comm array", "pyam-farstat", "transit point", "r r "];
const ROCK_STARTS: [&str; 6] = [
    "glaciem",
    "keeger",
    "mining base #",
    "pyam-exhang",
    "pyam-supvisr",
    "rab-",
];
/// A star, or the whole system.
const STARS: [&str; 3] = ["nyx", "pyro", "stanton"];

/// `HUR L1`, `ARC L2-A`: a point in space with nothing named there.
fn lagrange(low: &str) -> bool {
    let Some((body, point)) = low.split_once(' ') else {
        return false;
    };
    let Some(rest) = point
        .strip_prefix('l')
        .and_then(|p| p.strip_prefix(['1', '2', '3', '4', '5']))
    else {
        return false;
    };
    body.len() == 3
        && body.bytes().all(|b| b.is_ascii_alphanumeric())
        && matches!(rest, "" | "-a" | "-b" | "-c" | "-d" | "-e")
}

/// One of [`KINDS`].
pub fn kind_of(name: &str) -> &'static str {
    let low = name.trim().to_lowercase();
    let word = |w: &str| low.split(|c: char| !c.is_alphanumeric()).any(|p| p == w);
    let starts = |list: &[&str]| list.iter().any(|s| low.starts_with(s));
    let is = |list: &[&str]| list.contains(&low.as_str());
    if !low.bytes().any(|b| b.is_ascii_alphabetic())
        || is(&STARS)
        || low.contains("jump point")
        || low.starts_with("om-")
        || lagrange(&low)
    {
        "marker"
    } else if is(&WORLDS) {
        "world"
    } else if starts(&ROCK_STARTS) || word("cluster") || word("asteroid") {
        "rocks"
    } else if is(&STATIONS)
        || starts(&STATION_STARTS)
        || word("station")
        || word("gateway")
        || word("relay")
    {
        "station"
    } else if word("beacon") || low == "party member" {
        "marker"
    } else {
        "surface"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_each_sort() {
        for (name, kind) in [
            ("microTech", "world"),
            (" Nyx I ", "world"),
            ("Port Tressler", "station"),
            ("HUR-L1 Green Glade Station", "station"),
            ("Pyro Gateway", "station"),
            ("Comm Array ST1-02", "station"),
            ("R R P1 L4", "station"),
            ("Distress Beacon", "station"),
            ("Transit Point Glaciem Alpha", "station"),
            ("Lorville", "surface"),
            ("Rayari Cantwell Research Outpost", "surface"),
            ("Glaciem 001", "rocks"),
            ("Cluster BGR-560", "rocks"),
            ("Asteroid Mining Base", "rocks"),
            ("Mining Base #01K-I43", "rocks"),
            ("RAB-ALPHA", "rocks"),
            ("Stanton - Pyro Jump Point", "marker"),
            ("OM-3", "marker"),
            ("ARC L1", "marker"),
            ("ARC L2-A", "marker"),
            ("Stanton", "marker"),
            ("Rendezvous Beacon", "marker"),
            ("Party Member", "marker"),
            ("赫斯顿", "marker"),
            ("", "marker"),
        ] {
            assert_eq!(kind_of(name), kind, "{name}");
            assert!(KINDS.contains(&kind));
        }
    }

    #[test]
    fn odd_text_is_no_lagrange_point() {
        for name in ["ARC L6", "ARC L", "ARC", "ARCC L1", "ARC L1-Z", "é L1"] {
            assert_eq!(kind_of(name), "surface", "{name}");
        }
    }
}
