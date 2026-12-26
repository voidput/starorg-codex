//! Which star map place a contract is about, from its own words (spec mission-places). Pure: the
//! build's `game-starmap` document, its stock strings and its contracts in, [`ContractMap`] on the
//! rows of a [`MissionsView`] out. No file, no network; nothing here is kept or written.
//!
//! A wrong place is worse than none, so a name only counts when it is safe:
//! - whole words, letter case ignored; the longest name at a spot wins, also when that name turns
//!   out to be no use ("Pyro Gateway" never reads as "Pyro");
//! - it belongs to exactly one star map entry, within the contract's own systems when game data
//!   knows them. Entries without a system are generic ("Salvage", "Refuel Request"): never linked,
//!   but they make a name they share ambiguous. The same for a record whose id a link cannot carry;
//! - a name the game also writes in small letters is an ordinary word ("elsewhere", "windfall")
//!   and is skipped, as is a short one-word name;
//! - planets and moons that are a company too ("Hurston"), an ordinary word or short count only
//!   as a location: right after "on", "above"..., with nothing after them. An ordinary one also
//!   has to be spelled as on the map;
//! - the title of a contract that names a person (`~mission(TargetName)`) is not read at all.

use super::{ActiveMission, MissionsView, TEXT_MAX};
use serde::Serialize;
use serde_json::Value;
use starorg_core::ini::StockIni;
use starorg_core::model::{Contract, loc_key};
use std::collections::{HashMap, HashSet};

/// Places given per contract at most, in text order.
pub const MAX_PLACES: usize = 3;
/// Shorter names are never looked for.
const MIN_CHARS: usize = 4;
/// A one-word name under this many letters is too short to stand on its own.
const SHORT_WORD: usize = 6;
/// Planets that carry their company's name.
const COMPANIES: [&str; 4] = ["arccorp", "crusader", "hurston", "microtech"];
/// Words that make a careful name a location.
const LOCATED: [&str; 6] = ["on", "above", "near", "around", "orbiting", "over"];
/// Placeholders of a contract's title that a person's name takes the place of.
const PERSONS: [&str; 4] = ["targetname", "initiatorname", "client", "ambushtarget"];

/// One place of the star map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContractPlace {
    /// Its name as the game shows it.
    pub name: String,
    /// Its star map record without the type (`Stanton1_Lorville`): the Lab map's id.
    pub record: String,
    /// The star system it is in (`Stanton`).
    pub system: String,
}

/// Where a contract is, as far as its words or game data say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ContractMap {
    /// At most [`MAX_PLACES`], in text order.
    pub places: Vec<ContractPlace>,
    /// Only without a place: the one system game data gives the contract.
    pub system: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Plain,
    /// Only as a location; `spelled`: and only in the map's own spelling.
    Located {
        spelled: bool,
    },
    Never,
}

#[derive(Debug, Clone)]
struct Named {
    /// The name as shown, one space between words.
    shown: Vec<char>,
    /// `shown` folded, character by character.
    key: Vec<char>,
    usage: Use,
    /// Every entry of this name: its place, or `None` for one no link can name.
    at: Vec<Option<ContractPlace>>,
}

/// One build's place names, and the contracts whose title names a person.
#[derive(Debug, Clone, Default)]
pub struct PlaceIndex {
    /// By first character, longest first.
    names: HashMap<char, Vec<Named>>,
    persons: HashSet<String>,
}

/// Whether the Lab's map has an address for it.
fn linkable(system: &str, record: Option<&str>) -> bool {
    starorg_core::lab::place("LIVE", system, record).is_some()
}

fn fold(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' => '\'',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// One space between words (the game's own spaces include no-break ones).
fn chars_of(s: &str) -> Vec<char> {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `t[from..to]` stands on its own: no letter or digit beside it, nor behind a hyphen
/// (`SMCA-6` is not in `SMCA-6-B`).
fn whole(t: &[char], from: usize, to: usize) -> bool {
    let word = |i: Option<usize>| i.and_then(|i| t.get(i)).is_some_and(|c| is_word(*c));
    let hyphen = |i: Option<usize>| i.and_then(|i| t.get(i)) == Some(&'-');
    let before = from.checked_sub(1);
    !(word(before)
        || hyphen(before) && word(from.checked_sub(2))
        || word(Some(to))
        || hyphen(Some(to)) && word(Some(to + 1)))
}

/// Right after a word of [`LOCATED`], and the clause ends there.
fn located(folded: &[char], from: usize, to: usize) -> bool {
    let ends = folded
        .get(to)
        .is_none_or(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')'));
    let before: String = folded[..from].iter().collect();
    ends && before.ends_with(' ')
        && before
            .split_whitespace()
            .next_back()
            .is_some_and(|w| LOCATED.contains(&w))
}

/// The names of `wanted` the game's own strings also write in small letters throughout
/// (a hyphen counts as a space).
fn ordinary(stock: &StockIni, wanted: &HashSet<String>) -> HashSet<String> {
    let first = |s: &str| s.find(|c: char| !c.is_alphanumeric()).unwrap_or(s.len());
    let mut by_word: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in wanted {
        by_word.entry(&n[..first(n)]).or_default().push(n);
    }
    let mut out = HashSet::new();
    for (_, _, text) in stock.entries() {
        let mut word_before = false;
        let mut skip_to = 0;
        for (i, c) in text.char_indices() {
            if i < skip_to {
                continue;
            }
            // `\n` in a string is written as a backslash and an n: a new word starts after it.
            if c == '\\' {
                skip_to = i + 2;
                word_before = false;
                continue;
            }
            let starts = !word_before && c.is_lowercase();
            word_before = is_word(c);
            if !starts {
                continue;
            }
            let rest = &text[i..];
            let Some(names) = by_word.get(&rest[..first(rest)]) else {
                continue;
            };
            for n in names {
                let same = rest.len() >= n.len()
                    && rest
                        .bytes()
                        .zip(n.bytes())
                        .all(|(a, b)| a == b || (a == b'-' && b == b' '));
                if same
                    && !rest
                        .get(n.len()..)
                        .and_then(|r| r.chars().next())
                        .is_some_and(is_word)
                {
                    out.insert((*n).to_owned());
                }
            }
        }
    }
    out
}

impl PlaceIndex {
    /// Index a `game-starmap` document. `None` when it lists no place.
    pub fn build(starmap: &Value, stock: &StockIni, contracts: &[Contract]) -> Option<Self> {
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        // key -> (name shown, some entry is a planet or moon, entries)
        type Entry = (Vec<char>, bool, Vec<Option<ContractPlace>>);
        let mut all: HashMap<String, Entry> = HashMap::new();
        for l in starmap.get("locations")?.as_array()? {
            let shown = chars_of(text(l, "displayName").trim().trim_matches('"'));
            if shown.len() < MIN_CHARS {
                continue;
            }
            let record = text(l, "recordName");
            let record = record.strip_prefix("StarMapObject.").unwrap_or(&record);
            let system = text(l, "system");
            // A few records have a space or an apostrophe in their id: the map link takes none.
            let place = linkable(&system, Some(record)).then(|| ContractPlace {
                name: shown.iter().collect(),
                record: record.to_owned(),
                system,
            });
            let body = matches!(text(l, "type").as_str(), "Planet" | "Moon");
            let key: String = shown.iter().copied().map(fold).collect();
            let e = all.entry(key).or_insert_with(|| (shown, false, Vec::new()));
            e.1 |= body;
            e.2.push(place);
        }
        let ordinary = ordinary(stock, &all.keys().cloned().collect());
        let mut names: HashMap<char, Vec<Named>> = HashMap::new();
        for (key, (shown, body, at)) in all {
            let one_word = !key.contains(' ');
            let short = one_word && shown.len() < SHORT_WORD;
            // "Pyro I": the last word could be the pronoun.
            let letter = key
                .rsplit(' ')
                .next()
                .is_some_and(|w| w.chars().count() == 1);
            let common = ordinary.contains(&key);
            let usage = if body && (common || short || letter || COMPANIES.contains(&key.as_str()))
            {
                Use::Located { spelled: common }
            } else if !body && (common || short) {
                Use::Never
            } else {
                Use::Plain
            };
            let key: Vec<char> = key.chars().collect();
            names.entry(key[0]).or_default().push(Named {
                shown,
                key,
                usage,
                at,
            });
        }
        for v in names.values_mut() {
            v.sort_by_key(|n| std::cmp::Reverse(n.key.len()));
        }
        let persons = contracts
            .iter()
            .filter(|c| {
                let title = c.title_key.as_deref().and_then(loc_key);
                let title = title.and_then(|k| stock.value(k)).unwrap_or_default();
                title
                    .to_lowercase()
                    .split("~mission(")
                    .skip(1)
                    .any(|p| PERSONS.iter().any(|w| p.starts_with(w)))
            })
            .map(|c| c.debug_name.to_ascii_lowercase())
            .collect();
        (!names.is_empty()).then_some(Self { names, persons })
    }

    /// The places `text` names, within `systems` when there are any.
    pub fn find(&self, text: &str, systems: &[String]) -> Vec<ContractPlace> {
        // A text cut at the cap may end inside a longer name.
        let cut = text.chars().count() >= TEXT_MAX;
        let t = chars_of(text);
        let f: Vec<char> = t.iter().copied().map(fold).collect();
        let mut out: Vec<ContractPlace> = Vec::new();
        let mut i = 0;
        while i < f.len() && out.len() < MAX_PLACES {
            let hit = self.names.get(&f[i]).and_then(|names| {
                names
                    .iter()
                    .find(|n| f[i..].starts_with(&n.key) && whole(&f, i, i + n.key.len()))
            });
            let Some(n) = hit else {
                i += 1;
                continue;
            };
            let end = i + n.key.len();
            let safe = match n.usage {
                Use::Plain => true,
                Use::Never => false,
                Use::Located { spelled } => {
                    located(&f, i, end) && (!spelled || t[i..end] == n.shown[..])
                }
            };
            if safe
                && !(cut && end == f.len())
                && let Some(p) = n.only(systems)
                && !out.contains(p)
            {
                out.push(p.clone());
            }
            i = end;
        }
        out
    }

    fn map_of(&self, m: &ActiveMission) -> Option<ContractMap> {
        let systems = m.details.as_ref().map_or(&[][..], |d| &d.systems);
        let mut places = m
            .objective
            .as_deref()
            .map(|o| self.find(o, systems))
            .unwrap_or_default();
        if places.is_empty() && !self.names_a_person(m) {
            places = self.find(&m.title, systems);
        }
        let system = match systems {
            [one] if places.is_empty() && linkable(one, None) => Some(one.clone()),
            _ => None,
        };
        (!places.is_empty() || system.is_some()).then_some(ContractMap { places, system })
    }

    /// The title may be a person's name: game data says so, or it is a bounty game data
    /// cannot be asked about.
    fn names_a_person(&self, m: &ActiveMission) -> bool {
        match m.contract.as_deref() {
            Some(c) => self.persons.contains(&c.to_ascii_lowercase()),
            None => m
                .mission_type
                .as_deref()
                .is_some_and(|t| t.to_ascii_lowercase().contains("bounty")),
        }
    }

    /// Give every open contract of `view` its place or system (after
    /// [`super::tracked::overlay`] and [`super::details::MissionsIndex::annotate`], whose
    /// objective and systems it reads).
    pub fn annotate(&self, view: &mut MissionsView) {
        for m in &mut view.active {
            m.map = self.map_of(m);
        }
    }
}

impl Named {
    /// The one place of this name, within `systems` when there are any.
    fn only(&self, systems: &[String]) -> Option<&ContractPlace> {
        let mut found = self.at.iter().filter(|p| match p {
            Some(p) if !systems.is_empty() => {
                systems.iter().any(|s| s.eq_ignore_ascii_case(&p.system))
            }
            _ => true,
        });
        let first = found.next()?.as_ref();
        found.next().is_none().then_some(first)?
    }
}

#[cfg(test)]
mod tests;
