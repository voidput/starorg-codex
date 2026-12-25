//! The fitted guns of a frame by name (`weapons.weapons[]`), for the cockpit and the panels.
//!
//! The game sends four things about a gun: its entity name, `is_powered`, `ready_to_fire` and
//! `contained_in_preset`. No heat and no ammunition, so no state here says "overheated" or
//! "empty": a gun that cannot fire for either reason reads [`GunState::NotReady`].
//!
//! The entity name is the class with the number of that one item behind it
//! (`KLWE_LaserRepeater_S2_902136318936`). The number is dropped here, so what goes on is a model
//! name. [`GunNames`] has the build's own names for the classes; without it the class is tidied
//! ("KLWE Laser Repeater S2").

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// Most guns kept of one frame.
pub const MAX_GUNS: usize = 24;
/// Longest name, in characters.
pub const NAME_MAX: usize = 48;

/// What the game says about a gun. Off wins over ready: some seats send both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GunState {
    Ready,
    /// Powered, but it cannot fire now (another mode, overheated, empty: the game does not say).
    NotReady,
    /// Without power.
    Off,
    Unknown,
}

impl GunState {
    pub fn key(self) -> &'static str {
        match self {
            GunState::Ready => "ready",
            GunState::NotReady => "not_ready",
            GunState::Off => "off",
            GunState::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gun {
    /// The model's name; empty when the game sent none.
    pub name: String,
    pub state: GunState,
}

/// Gun class (lower case) to the build's name for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GunNames(HashMap<String, String>);

impl GunNames {
    /// From the `game-weapons` dataset (`shipWeapons[].{recordName,name}`); `None` when it names
    /// no gun.
    pub fn from_game_weapons(doc: &Value) -> Option<GunNames> {
        let names: HashMap<String, String> = doc["shipWeapons"]
            .as_array()?
            .iter()
            .filter_map(|w| {
                let class = w["recordName"].as_str()?.rsplit('.').next()?;
                let name = clean(w["name"].as_str()?);
                // An unresolved string key is no name.
                (!class.is_empty() && !name.is_empty() && !name.starts_with('@'))
                    .then(|| (class.to_ascii_lowercase(), name))
            })
            .collect();
        (!names.is_empty()).then_some(GunNames(names))
    }

    fn of(&self, class: &str) -> Option<&str> {
        self.0.get(&class.to_ascii_lowercase()).map(String::as_str)
    }
}

/// Printable text on one line, at most [`NAME_MAX`] characters.
fn clean(s: &str) -> String {
    let words: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").chars().take(NAME_MAX).collect()
}

/// An entity name without the number of that one item: `KLWE_LaserRepeater_S2_902136318936` is
/// `KLWE_LaserRepeater_S2`. A name of anything else stays as it is.
pub fn without_item_number(entity: &str) -> &str {
    match entity.rsplit_once('_') {
        Some((class, n))
            if !class.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            class
        }
        _ => entity,
    }
}

/// The class of an entity name: letters, digits, `_` and `-` only, without the item's number.
fn class_of(entity: &str) -> String {
    let kept: String = entity
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
        .take(120)
        .map(|c| if c == ' ' { '_' } else { c })
        .collect();
    let mut parts: Vec<&str> = kept.split('_').filter(|p| !p.is_empty()).collect();
    if parts
        .last()
        .is_some_and(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        parts.pop();
    }
    parts.join("_")
}

/// `KLWE_LaserRepeater_S2` as "KLWE Laser Repeater S2".
fn tidy(class: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in class.chars() {
        let c = if c == '_' { ' ' } else { c };
        if c.is_ascii_uppercase() && before.is_ascii_lowercase() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    clean(&out)
}

/// The guns the seat reports, in the game's order. Empty without a list or with an empty one:
/// some seats send none, which is "not reported", not "no guns".
pub fn of(raw: &Value, names: Option<&GunNames>) -> Vec<Gun> {
    let Some(list) = raw["weapons"]["weapons"].as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|g| g.is_object())
        .take(MAX_GUNS)
        .map(|g| {
            let class = class_of(g["name"].as_str().unwrap_or_default());
            Gun {
                name: names
                    .and_then(|n| n.of(&class))
                    .map_or_else(|| tidy(&class), str::to_owned),
                state: match (g["is_powered"].as_bool(), g["ready_to_fire"].as_bool()) {
                    (Some(false), _) => GunState::Off,
                    (_, Some(true)) => GunState::Ready,
                    (_, Some(false)) => GunState::NotReady,
                    _ => GunState::Unknown,
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names() -> GunNames {
        GunNames::from_game_weapons(&json!({"shipWeapons": [
            {"name": "Mock  Badger\nRepeater", "recordName": "EntityClassDefinition.MOCK_LaserRepeater_S2"},
            {"name": "@item_NameMOCK_None", "recordName": "EntityClassDefinition.MOCK_None_S1"},
            {"name": "No record"}
        ]}))
        .unwrap()
    }

    #[test]
    fn guns_read_by_name_and_state() {
        let raw = json!({"weapons": {"weapons": [
            {"name": "MOCK_LaserRepeater_S2_900000000001", "is_powered": true, "ready_to_fire": true},
            {"name": "MOCK_BallisticGatling_S3_900000000002", "is_powered": true, "ready_to_fire": false},
            {"name": "mock_laserrepeater_s2", "is_powered": false, "ready_to_fire": true},
            {"ready_to_fire": true},
            {"name": "MOCK_None_S1_7"},
            "odd"
        ]}});
        let got: Vec<(String, &str)> = of(&raw, Some(&names()))
            .into_iter()
            .map(|g| (g.name, g.state.key()))
            .collect();
        assert_eq!(
            got,
            [
                ("Mock Badger Repeater".to_owned(), "ready"),
                ("MOCK Ballistic Gatling S3".to_owned(), "not_ready"),
                ("Mock Badger Repeater".to_owned(), "off"),
                (String::new(), "ready"),
                ("MOCK None S1".to_owned(), "unknown"),
            ]
        );
        assert_eq!(of(&raw, None)[0].name, "MOCK Laser Repeater S2");
    }

    #[test]
    fn the_number_of_the_item_never_goes_on_and_odd_input_is_tamed() {
        let one = |name: Value| {
            let raw = json!({"weapons": {"weapons": [{"name": name}]}});
            of(&raw, None).remove(0).name
        };
        assert_eq!(one(json!("A_Gun_S1_123456789012")), "A Gun S1");
        assert_eq!(one(json!("<b>x</b>\u{202e}_9")), "bxb");
        assert_eq!(one(json!(5)), "");
        assert_eq!(one(json!("a".repeat(400))).chars().count(), NAME_MAX);
        let many = json!({"weapons": {"weapons": vec![json!({"name": "G"}); 90]}});
        assert_eq!(of(&many, None).len(), MAX_GUNS);
        for raw in [
            json!({}),
            json!({"weapons": {"weapons": []}}),
            json!({"weapons": 3}),
        ] {
            assert!(of(&raw, None).is_empty());
        }
        assert_eq!(
            GunNames::from_game_weapons(&json!({"shipWeapons": []})),
            None
        );
        assert_eq!(GunNames::from_game_weapons(&json!({})), None);
    }
}
