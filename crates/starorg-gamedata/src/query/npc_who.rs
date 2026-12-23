//! (ours) Who an NPC is, as far as its record's name says: the gang or company of a
//! combatant record.
//!
//! Combatant records are named `V2_Combatant_<side>_<role words>_<gang>[_<variant>...]`:
//! the side (`Criminal` or `Lawful`), then the role (`Heavy_LMG_Elite`), then the gang or
//! company (`FirstLegion`, `Covalex`), and sometimes variant words after it (`HighSec`,
//! `DefendAreaAssignable`). A trailing word is a variant when the record without it exists
//! too (`..._Covalex_HighSec` beside `..._Covalex`), so [`combatant_gangs`] strips those and
//! reads the gang from the last word left. No list of gangs or variants is kept here.
//!
//! [`gang_name`] reads the gang word: a `Generic...` word is the side's own label
//! (`Outlaws`, `Security`), else the organization's name from the string table
//! (`<word>_RepUI_Name`), else the word split ([`spaced_words`]: `FirstLegion` -> `First
//! Legion`).

use std::collections::{HashMap, HashSet};

/// The side a combatant record names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    /// `Criminal`: gangs, outlaws.
    Outlaw,
    /// `Lawful`: security forces, companies' guards.
    Security,
}

impl Side {
    /// The side's own label, for its `Generic...` gang.
    pub fn label(self) -> &'static str {
        match self {
            Side::Outlaw => "Outlaws",
            Side::Security => "Security",
        }
    }
}

/// A combatant's side and gang word (`FirstLegion`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gang {
    pub side: Side,
    pub word: String,
}

const PREFIX: &str = "v2_combatant_";

/// The gang of every combatant record among `classes` (lower-case class -> its gang), by
/// the rule in the module docs. Other records are not in the map.
pub fn combatant_gangs<'a>(classes: impl IntoIterator<Item = &'a str>) -> HashMap<String, Gang> {
    let all: Vec<&str> = classes.into_iter().collect();
    let known: HashSet<String> = all.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut out = HashMap::new();
    for class in all {
        let lower = class.to_ascii_lowercase();
        if !lower.starts_with(PREFIX) {
            continue;
        }
        let words: Vec<&str> = class.split('_').collect();
        // V2, Combatant, side, at least one role word, the gang.
        if words.len() < 5 {
            continue;
        }
        let side = match words[2].to_ascii_lowercase().as_str() {
            "criminal" => Side::Outlaw,
            "lawful" => Side::Security,
            _ => continue,
        };
        let mut end = words.len();
        while end > 5 && known.contains(&words[..end - 1].join("_").to_ascii_lowercase()) {
            end -= 1;
        }
        out.insert(
            lower,
            Gang {
                side,
                word: words[end - 1].to_string(),
            },
        );
    }
    out
}

/// `FirstLegion` -> `First Legion`, `GenericOutlaws_2` -> `Generic Outlaws 2`: words split at
/// a lower-to-upper case change, a letter-digit change and `_`.
pub fn spaced_words(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
        } else {
            if let Some(p) = prev {
                let split = (c.is_ascii_uppercase() && p.is_ascii_lowercase())
                    || (c.is_ascii_digit() && p.is_ascii_alphabetic())
                    || (c.is_ascii_alphabetic() && p.is_ascii_digit());
                if split {
                    out.push(' ');
                }
            }
            out.push(c);
        }
        prev = Some(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Suffix of the string-table key that names an organization in the reputation screens
/// (`ShatteredBlade_RepUI_Name`).
pub const ORG_NAME_SUFFIX: &str = "_RepUI_Name";

/// A readable name for a gang: its side's label for a `Generic...` word, else the
/// organization's own name when the string table has `<word>_RepUI_Name` (`lookup` takes a
/// key and answers its text, any case), else the words ([`spaced_words`]).
pub fn gang_name(g: &Gang, lookup: impl Fn(&str) -> Option<String>) -> String {
    if g.word.to_ascii_lowercase().starts_with("generic") {
        return g.side.label().to_string();
    }
    if let Some(n) = lookup(&format!("{}{ORG_NAME_SUFFIX}", g.word))
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && !n.starts_with('@'))
    {
        return n;
    }
    spaced_words(&g.word)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic: made-up gangs, roles and variant words.
    const CLASSES: &[&str] = &[
        "V2_Combatant_Criminal_Heavy_Elite_ZebraClub",
        "V2_Combatant_Criminal_Heavy_Elite_ZebraClub_BrightGrade",
        "V2_Combatant_Criminal_Heavy_Elite_TokenRun_ZebraClub",
        "V2_Combatant_Criminal_Heavy_Elite_TokenRun_ZebraClub_BrightGrade",
        "V2_Combatant_Lawful_Light_Scout_OrchidRing",
        "V2_Combatant_Lawful_Light_Scout_GenericLawful",
        "V2_Combatant_Criminal_Light_Scout_GenericOutlaws",
        // A variant word whose base record is missing stays the gang word.
        "V2_Combatant_Criminal_Captain_LoneStar",
        "V2_Combatant_Neutral_Light_Scout_OrchidRing",
        "PU_Human_Enemy_ZebraClub",
    ];

    #[test]
    fn gangs_come_from_the_last_word_with_variants_stripped() {
        let g = combatant_gangs(CLASSES.iter().copied());
        let word = |c: &str| {
            g.get(&c.to_ascii_lowercase())
                .map(|x| (x.side, x.word.as_str()))
        };
        assert_eq!(word(CLASSES[0]), Some((Side::Outlaw, "ZebraClub")));
        assert_eq!(word(CLASSES[1]), Some((Side::Outlaw, "ZebraClub")));
        assert_eq!(word(CLASSES[3]), Some((Side::Outlaw, "ZebraClub")));
        assert_eq!(word(CLASSES[4]), Some((Side::Security, "OrchidRing")));
        assert_eq!(word(CLASSES[7]), Some((Side::Outlaw, "LoneStar")));
        // No side, or no combatant record: no gang.
        assert_eq!(word(CLASSES[8]), None);
        assert_eq!(word(CLASSES[9]), None);
        assert_eq!(g.len(), 8);
    }

    #[test]
    fn gang_names_come_from_the_side_the_string_table_or_the_words() {
        let table = |k: &str| {
            (k.eq_ignore_ascii_case("ZebraClub_RepUI_Name")).then(|| "The Zebra Club".to_string())
        };
        let g = |side, w: &str| Gang {
            side,
            word: w.into(),
        };
        assert_eq!(
            gang_name(&g(Side::Outlaw, "ZebraClub"), table),
            "The Zebra Club"
        );
        assert_eq!(
            gang_name(&g(Side::Security, "OrchidRing"), table),
            "Orchid Ring"
        );
        assert_eq!(
            gang_name(&g(Side::Security, "GenericLawful"), table),
            "Security"
        );
        assert_eq!(
            gang_name(&g(Side::Outlaw, "GenericOutlaws"), table),
            "Outlaws"
        );
        assert_eq!(spaced_words("Gang_2B"), "Gang 2 B");
        // An empty or unresolved string falls back.
        assert_eq!(
            gang_name(&g(Side::Outlaw, "OrchidRing"), |_| Some("@x".into())),
            "Orchid Ring"
        );
    }
}
