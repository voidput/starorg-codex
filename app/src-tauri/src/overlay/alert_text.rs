//! The overlay's own alert words: a fixed title and short line per rule id, with only the
//! alert's single number filled in (docs/plans/specs/obs-overlay.md, "Projections").
//!
//! An alert's free text (`HubAlert::text`) can carry a shard, a place, a handle or a station:
//! it is never served. A rule with no entry here is never served either (fail closed); the
//! table test walks `alerts.default.json` so a new rule cannot be forgotten.

/// Which alert filter switch a rule falls under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// The ship and the suit: fuel, shields, hull, vitals.
    Ship,
    Combat,
    Mission,
    /// Server and connection.
    Session,
}

/// How the alert's number is written into the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Num {
    /// 0..1 as a whole percent.
    Pct,
    /// A whole number.
    Int,
    /// One decimal.
    Dec1,
}

/// One rule's overlay words: title, an optional line with `{value}`, the number's format and
/// its category. `crime`: shown only with the CrimeStat switch on. `location`: the alert itself
/// tells roughly where the player is; shown only with the Location switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub title: &'static str,
    pub text: Option<&'static str>,
    pub num: Num,
    pub category: Category,
    pub crime: bool,
    pub location: bool,
}

const fn e(title: &'static str, text: Option<&'static str>, num: Num, category: Category) -> Entry {
    Entry {
        title,
        text,
        num,
        category,
        crime: false,
        location: false,
    }
}

use Category::{Combat, Mission, Session, Ship};
use Num::{Dec1, Int, Pct};

/// Every rule of `alerts.default.json`, by id.
pub const TABLE: &[(&str, Entry)] = &[
    (
        "boost_low",
        e("Boost low", Some("Boost {value}%"), Pct, Ship),
    ),
    ("boost_empty", e("Boost depleted", None, Pct, Ship)),
    (
        "hydrogen_low",
        e("Hydrogen low", Some("Hydrogen {value}%"), Pct, Ship),
    ),
    (
        "hydrogen_critical",
        e("Hydrogen critical", Some("Hydrogen {value}%"), Pct, Ship),
    ),
    (
        "quantum_low",
        e("Quantum fuel low", Some("Quantum fuel {value}%"), Pct, Ship),
    ),
    (
        "shields_low",
        e("Shields low", Some("Shields {value}%"), Pct, Ship),
    ),
    ("shield_face_down", e("Shield face down", None, Int, Ship)),
    (
        "shield_emitters_lost",
        e("Shield emitters lost power", None, Int, Ship),
    ),
    (
        "hull_half",
        e("Hull damaged", Some("Hull {value}%"), Pct, Ship),
    ),
    (
        "hull_critical",
        e("Hull critical", Some("Hull {value}%"), Pct, Ship),
    ),
    ("missile_lock", e("Lock warning", None, Int, Combat)),
    ("missile_locked", e("Missile locked", None, Int, Combat)),
    ("missile_incoming", e("Missile inbound", None, Int, Combat)),
    ("hit_warning", e("Taking hits", None, Int, Combat)),
    ("proximity_warning", e("Proximity warning", None, Int, Ship)),
    (
        "oxygen_low",
        e("Oxygen low", Some("Oxygen {value}%"), Pct, Ship),
    ),
    (
        "health_half",
        e("Health low", Some("Health {value}"), Int, Combat),
    ),
    (
        "health_low",
        e("Health critical", Some("Health {value}"), Int, Combat),
    ),
    (
        "hunger_low",
        e("Food low", Some("Food {value}%"), Pct, Ship),
    ),
    (
        "hunger_critical",
        e("Food critical", Some("Food {value}%"), Pct, Ship),
    ),
    (
        "thirst_low",
        e("Drink low", Some("Drink {value}%"), Pct, Ship),
    ),
    (
        "thirst_critical",
        e("Drink critical", Some("Drink {value}%"), Pct, Ship),
    ),
    ("radiation", e("Radiation", None, Dec1, Ship)),
    (
        "radiation_critical",
        e("Radiation critical", None, Dec1, Ship),
    ),
    ("body_cold", e("Body cold", Some("{value} °C"), Dec1, Ship)),
    (
        "body_cold_critical",
        e("Body cold, critical", Some("{value} °C"), Dec1, Ship),
    ),
    ("body_hot", e("Body hot", Some("{value} °C"), Dec1, Ship)),
    (
        "body_hot_critical",
        e("Body hot, critical", Some("{value} °C"), Dec1, Ship),
    ),
    (
        "unbreathable",
        e("Unbreathable atmosphere", None, Int, Ship),
    ),
    ("gear_overspeed", e("Gear down at speed", None, Int, Ship)),
    ("g_load", e("High G, G-safe off", None, Int, Ship)),
    ("decoys_empty", e("Decoys empty", None, Int, Combat)),
    ("noise_empty", e("Noise empty", None, Int, Combat)),
    (
        "crimestat_raised",
        Entry {
            crime: true,
            ..e("CrimeStat raised", Some("CrimeStat {value}"), Int, Combat)
        },
    ),
    (
        "crimestat_high",
        Entry {
            crime: true,
            ..e("CrimeStat high", Some("CrimeStat {value}"), Int, Combat)
        },
    ),
    (
        "server_fps_low",
        e("Server FPS low", Some("Server FPS {value}"), Int, Session),
    ),
    (
        "ping_high",
        e("High ping", Some("Ping {value} ms"), Int, Session),
    ),
    (
        "packet_loss",
        e("Packet loss", Some("Packet loss {value}%"), Dec1, Session),
    ),
    (
        "leaving_armistice",
        // At a station or landing zone: a rough location.
        Entry {
            location: true,
            ..e("Leaving armistice", None, Int, Session)
        },
    ),
    ("session_join", e("Joined a server", None, Int, Session)),
    ("session_dropped", e("Disconnected", None, Int, Session)),
    (
        "session_hub_down",
        e("Backend hub down", None, Int, Session),
    ),
    ("session_hub_up", e("Backend hub back", None, Int, Session)),
    ("session_queue", e("Login queue", None, Int, Session)),
    ("qt_arrived", e("Quantum arrival", None, Int, Ship)),
    ("you_died", e("You died", None, Int, Combat)),
    ("you_down", e("You are down", None, Int, Combat)),
    ("corpse", e("Corpse nearby", None, Int, Combat)),
    ("contract_ready", e("Contract ready", None, Int, Mission)),
    ("refinery_done", e("Refinery job ready", None, Int, Mission)),
    // The margin (metres to the estimated floor) is not served: the title says enough.
    ("qt_available", e("Quantum available", None, Int, Ship)),
    ("pull_up", e("Pull up", None, Int, Ship)),
    (
        "heart_rate_high",
        e("Heart rate high", Some("{value} bpm"), Int, Ship),
    ),
    // The body part stays off the overlay: the title says enough.
    ("injury_severe", e("Severe injury", None, Int, Ship)),
    ("injury_moderate", e("Moderate injury", None, Int, Ship)),
    ("injury_minor", e("Minor injury", None, Int, Ship)),
];

pub fn entry(rule: &str) -> Option<&'static Entry> {
    TABLE.iter().find(|(id, _)| *id == rule).map(|(_, e)| e)
}

/// The served line: the table's text with the number filled in; `None` for a title-only rule
/// or when the alert has no usable number.
pub fn line(e: &Entry, value: Option<f64>) -> Option<String> {
    let t = e.text?;
    let v = value.filter(|v| v.is_finite())?;
    let n = match e.num {
        Num::Pct => format!("{}", (v * 100.0).round() as i64),
        Num::Int => format!("{}", v.round() as i64),
        Num::Dec1 => format!("{:.1}", v),
    };
    Some(t.replace("{value}", &n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_rule_has_an_entry_and_no_entry_is_stale() {
        let rules = starorg_telemetry::alerts::defaults();
        for r in &rules {
            assert!(entry(&r.id).is_some(), "no overlay words for rule {}", r.id);
        }
        for (id, _) in TABLE {
            assert!(rules.iter().any(|r| r.id == *id), "{id} is not a rule");
        }
    }

    #[test]
    fn table_text_has_only_the_number_placeholder() {
        for (id, e) in TABLE {
            for s in [Some(e.title), e.text].into_iter().flatten() {
                let rest = s.replace("{value}", "");
                assert!(!rest.contains('{') && !rest.contains('}'), "{id}: {s}");
            }
            assert!(!e.title.contains("{value}"), "{id}: titles carry no number");
        }
    }

    #[test]
    fn lines_fill_the_number_only() {
        let hull = entry("hull_critical").unwrap();
        assert_eq!(line(hull, Some(0.234)).as_deref(), Some("Hull 23%"));
        assert_eq!(line(hull, None), None);
        assert_eq!(line(hull, Some(f64::NAN)), None);
        let ping = entry("ping_high").unwrap();
        assert_eq!(line(ping, Some(212.4)).as_deref(), Some("Ping 212 ms"));
        assert_eq!(line(entry("you_died").unwrap(), Some(1.0)), None);
    }
}
