//! The game's saved controls, `<CHANNEL>/user/client/0/Profiles/default/actionmaps.xml`:
//!
//! ```xml
//! <ActionMaps>
//!  <ActionProfiles version="1" profileName="default">
//!   <options type="joystick" instance="1" Product="NAME  {GUID}"/>
//!   <options type="joystick" instance="2"><flight_move_yaw invert="1"/></options>
//!   <deviceoptions name="NAME  {GUID}"><option input="x" saturation="0.85"/></deviceoptions>
//!   <actionmap name="..."><action name="..."><rebind input="js1_button4"/></action></actionmap>
//!  </ActionProfiles>
//! </ActionMaps>
//! ```
//!
//! `roxmltree` checks the XML; a file with a DOCTYPE is refused, so it can define no entity,
//! internal or external. Anything this module does not expect is an error, never a guess;
//! only what is odd in the flight parts ([`super::flight`]) is left out instead.

use std::collections::{BTreeMap, BTreeSet};

use super::{SLOT_MAX, Stick, flight, mark};

/// Largest file read. A real one is under 200 KB.
pub const READ_LIMIT: u64 = 4 << 20;
/// Most XML nodes kept (a real file has about 5000).
const NODES_MAX: u32 = 400_000;

/// What the game last saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// Slot to stick, only the slots that name one.
    pub sticks: BTreeMap<u32, Stick>,
    /// Binds per slot (a cleared one, `js1_ `, is none).
    pub counts: BTreeMap<u32, u32>,
    /// A mark per bind (action map, action and input, without the slot): tells which stick's
    /// binds a slot holds.
    pub marks: BTreeMap<u32, BTreeSet<u32>>,
    /// What moves the ship: the six moves, always all of them.
    pub flight: Vec<flight::Row>,
}

/// Why the file gives no table. Never the parser's own text: it can quote the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableError {
    /// Not UTF-8, not XML, a DOCTYPE, or not the game's layout.
    Unreadable,
    /// More than one profile and none is the default one.
    Profiles,
}

pub fn parse(bytes: &[u8]) -> Result<Table, TableError> {
    const BAD: TableError = TableError::Unreadable;
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: NODES_MAX,
            ..Default::default()
        },
    )
    .map_err(|_| BAD)?;
    let root = doc.root_element();
    if root.tag_name().name() != "ActionMaps" {
        return Err(BAD);
    }
    let profiles: Vec<_> = root
        .children()
        .filter(|n| n.has_tag_name("ActionProfiles"))
        .collect();
    let profile = match profiles.as_slice() {
        [] => return Err(BAD),
        [one] => *one,
        many => {
            let mut d = many
                .iter()
                .filter(|p| p.attribute("profileName") == Some("default"));
            match (d.next(), d.next()) {
                (Some(p), None) => *p,
                _ => return Err(TableError::Profiles),
            }
        }
    };

    let mut t = Table::default();
    let mut fly = flight::Saved::default();
    let mut seen = BTreeSet::new();
    for o in profile.children().filter(|n| n.has_tag_name("options")) {
        if o.attribute("type") != Some("joystick") {
            continue;
        }
        let slot = o
            .attribute("instance")
            .and_then(slot_number)
            .filter(|s| (1..=SLOT_MAX).contains(s))
            .ok_or(BAD)?;
        if !seen.insert(slot) {
            return Err(BAD);
        }
        if let Some(stick) = o.attribute("Product").and_then(Stick::parse) {
            t.sticks.insert(slot, stick);
        }
        for f in o.children().filter(|n| n.is_element()) {
            fly.option(slot, f.tag_name().name(), f.attribute("invert"));
        }
    }
    for d in profile
        .children()
        .filter(|n| n.has_tag_name("deviceoptions"))
    {
        let Some(stick) = d.attribute("name").and_then(Stick::parse) else {
            continue;
        };
        for o in d.children().filter(|n| n.has_tag_name("option")) {
            if let (Some(input), Some(s)) = (o.attribute("input"), o.attribute("saturation")) {
                fly.device_option(&stick, input, s);
            }
        }
    }
    for map in profile.children().filter(|n| n.has_tag_name("actionmap")) {
        for action in map.children().filter(|n| n.has_tag_name("action")) {
            for bind in action.children().filter(|n| n.has_tag_name("rebind")) {
                let Some((slot, input)) = bind.attribute("input").and_then(slot_bind) else {
                    continue;
                };
                if map.attribute("name") == Some(flight::MAP) {
                    fly.bind(action.attribute("name").unwrap_or_default(), slot, input);
                }
                if input.is_empty() {
                    continue;
                }
                *t.counts.entry(slot).or_default() += 1;
                t.marks.entry(slot).or_default().insert(mark(&[
                    map.attribute("name").unwrap_or_default(),
                    action.attribute("name").unwrap_or_default(),
                    input,
                ]));
            }
        }
    }
    t.flight = fly.rows(&t.sticks);
    Ok(t)
}

/// Digits only (`parse` alone takes a sign).
pub(super) fn slot_number(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// `js2_button4` is slot 2 and `button4`; `js2_ ` (cleared) is slot 2 and nothing. Other devices
/// are none.
fn slot_bind(input: &str) -> Option<(u32, &str)> {
    let (slot, rest) = input.trim_start().strip_prefix("js")?.split_once('_')?;
    let slot = slot_number(slot).filter(|s| (1..=SLOT_MAX).contains(s))?;
    Some((slot, rest.trim()))
}
