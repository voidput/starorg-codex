//! Joystick slots (the built-in plugin `tools.starorg.joysticks`; user guide, "Joysticks"):
//! which stick the game has in which slot (js1, js2, ...), how many binds each slot has, and
//! whether that is the order the user saved as good.
//!
//! Pure: text and times in, a view out. The two backends read the files
//! (`contract/real/joysticks.rs`, `contract/mock_joysticks.rs`).
//!
//! - [`actionmaps`] reads the game's saved controls (`actionmaps.xml`): the stick per slot and
//!   the binds per slot, as the game last wrote them.
//! - [`flight`] says what moves the ship in that file: slot and axis per move.
//! - [`gamelog`] reads the sticks the game named at its last start (`Game.log`).
//! - [`order`] compares both with the saved order and works out the swaps.
//!
//! Nothing here, and nothing that calls it, writes to the game folder, sends a console command
//! or presses a key. Stick names stay out of errors and logs: every error is a fixed code.

pub mod actionmaps;
pub mod flight;
pub mod gamelog;
pub mod order;
#[cfg(test)]
mod tests;

/// A stick as the game names it: `NAME  {GUID}` in both files. The GUID is the product's
/// (vendor and product id), not the unit's: two sticks of one model have the same one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stick {
    pub name: String,
    /// Upper case, without braces; empty when the game gave none.
    pub guid: String,
}

/// Longest name kept, in characters (a real one has about 30).
const NAME_MAX: usize = 120;

/// Highest slot number accepted; the game writes 8.
pub const SLOT_MAX: u32 = 64;

impl Stick {
    /// Parses `NAME  {GUID}`. A last `{...}` that is no GUID is part of the name. `None` for a
    /// text with neither.
    pub fn parse(text: &str) -> Option<Stick> {
        let text = text.trim();
        let (name, guid) = match text.strip_suffix('}').and_then(|t| t.rsplit_once('{')) {
            Some((name, guid)) if is_guid(guid) => (name, guid.to_ascii_uppercase()),
            _ => (text, String::new()),
        };
        // One space for each run of white space or control characters.
        let name: String = name
            .split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(NAME_MAX)
            .collect();
        (!name.is_empty() || !guid.is_empty()).then_some(Stick { name, guid })
    }
}

/// `8-4-4-4-12` hex digits.
fn is_guid(s: &str) -> bool {
    let mut parts = s.split('-');
    [8, 4, 4, 4, 12].iter().all(|n| {
        parts
            .next()
            .is_some_and(|p| p.len() == *n && p.bytes().all(|b| b.is_ascii_hexdigit()))
    }) && parts.next().is_none()
}

/// 32-bit FNV-1a: names a bind or an order without keeping its text.
pub(crate) fn mark(parts: &[&str]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for p in parts {
        for b in p.bytes().chain(std::iter::once(0)) {
            h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }
    h
}
