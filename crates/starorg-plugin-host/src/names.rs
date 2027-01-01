//! What the app calls a private plugin (`docs/plans/specs/plugin-sandbox.md`, section 22.15.14):
//! the name in its signed manifest, unless that could pass for something else.
//!
//! The name is the maker's text. A name that is not taken refuses no package: the slot's own name
//! ("Private plugin 1") stands in. Pure: no file and no keyring.

use std::collections::BTreeSet;

use starorg_plugin_api::manifest::plain_label;

use crate::text::clean;

/// The longest name the app shows, in characters, the ellipsis and a number included.
pub const MAX_SHOWN_NAME: usize = 40;

/// Nobody else's plugin has these in its name.
const NOT_IN_A_NAME: [&str; 2] = ["StarOrg", "Star Citizen"];

/// A small letter or digit that is drawn like a Latin one, as that one. Not every script's: the
/// maker's label beside the name says whose it is.
fn plain_form(c: char) -> char {
    match c {
        '0' | 'ο' | 'о' | 'օ' => 'o',
        '1' | 'l' | 'ι' | 'і' | 'ı' | 'ӏ' => 'i',
        'α' | 'а' => 'a',
        'в' | 'β' => 'b',
        'с' | 'ϲ' => 'c',
        'ԁ' => 'd',
        'е' | 'ε' | 'ё' => 'e',
        'ɡ' | 'ց' => 'g',
        'н' | 'η' => 'h',
        'ј' => 'j',
        'к' | 'κ' => 'k',
        'м' | 'μ' => 'm',
        'ո' | 'ν' => 'n',
        'р' | 'ρ' => 'p',
        'г' => 'r',
        'ѕ' => 's',
        'т' | 'τ' => 't',
        'у' | 'υ' => 'y',
        'х' | 'χ' => 'x',
        'ζ' => 'z',
        // The full-width forms.
        '\u{FF10}' => 'o',
        '\u{FF11}' | '\u{FF4C}' => 'i',
        '\u{FF12}'..='\u{FF19}' | '\u{FF41}'..='\u{FF5A}' => {
            char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c)
        }
        _ => c,
    }
}

/// Letters that are another letter in a fancy shape: circled, bold, raised, joined. Only good for
/// a name that reads like one it is not.
fn fancy(c: char) -> bool {
    matches!(
        c,
        '\u{1D00}'..='\u{1DBF}'
            | '\u{2070}'..='\u{209F}'
            | '\u{2100}'..='\u{218F}'
            | '\u{2460}'..='\u{24FF}'
            | '\u{2776}'..='\u{2793}'
            | '\u{A720}'..='\u{A7FF}'
            | '\u{FB00}'..='\u{FB06}'
            | '\u{1D400}'..='\u{1D7FF}'
            | '\u{1F100}'..='\u{1F1FF}'
    )
}

/// `name` without case, spaces and punctuation: two names with the same one read alike.
fn fold(name: &str) -> String {
    let name = name.replace('&', "and");
    let small = name.chars().flat_map(char::to_lowercase);
    let small = small.filter(|c| c.is_alphanumeric());
    small.map(plain_form).collect()
}

/// At most `max` characters, the last one an ellipsis when something was cut.
fn cut(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let start: String = name.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", start.trim_end())
}

/// The names of the built-in plugins and the app's parts.
#[derive(Clone, Debug, Default)]
pub struct AppNames(BTreeSet<String>);

impl AppNames {
    pub fn new<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> AppNames {
        let folded = names.into_iter().map(|n| fold(n.as_ref()));
        AppNames(folded.filter(|n| !n.is_empty()).collect())
    }

    /// The name a package declares as the app shows it; `None`: it could mislead.
    pub fn shown(&self, declared: &str) -> Option<String> {
        // A hidden character or a sign no label may have: not taken out, but the whole name not
        // used.
        if !plain_label(declared) || declared.chars().any(fancy) {
            return None;
        }
        // Folds runs of spaces; nothing else is left to remove.
        let name = clean(declared, declared.len());
        let folded = fold(&name);
        if self.0.contains(&folded) || NOT_IN_A_NAME.iter().any(|p| folded.contains(&fold(p))) {
            return None;
        }
        Some(cut(&name, MAX_SHOWN_NAME))
    }
}

/// Do two names read the same?
pub fn alike(a: &str, b: &str) -> bool {
    fold(a) == fold(b)
}

/// `name` with the number of its slot, for two plugins with the same one.
pub fn numbered(name: &str, number: usize) -> String {
    let number = format!(" ({number})");
    format!("{}{number}", cut(name, MAX_SHOWN_NAME - number.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> AppNames {
        AppNames::new([
            "Live telemetry",
            "Trade log",
            "Mining",
            "Missions & stats",
            "Private plugin 1",
        ])
    }

    #[test]
    fn a_plain_name_is_shown_as_it_is() {
        for name in [
            "Log counter",
            "Журнал рейсов",
            "航行日誌",
            "R&D: cargo (beta) 2.0",
            "Mining helper",
        ] {
            assert_eq!(app().shown(name).as_deref(), Some(name));
        }
        // Runs of spaces only look like more.
        let name = app().shown(" Log   counter ");
        assert_eq!(name.as_deref(), Some("Log counter"));
    }

    #[test]
    fn a_name_of_the_app_is_not_shown() {
        for name in [
            "Live telemetry",
            "LIVE TELEMETRY",
            "live-telemetry",
            "LiveTelemetry!",
            " Trade  Log",
            "M1ning",
            "Missions and stats",
            "\u{041C}ining",
            "\u{FF2D}ining",
            "private plugin 1",
        ] {
            assert_eq!(app().shown(name), None, "{name}");
        }
    }

    #[test]
    fn no_name_holds_starorg_or_the_game() {
        for name in [
            "StarOrg",
            "My StarOrg helper",
            "star org tools",
            "S.t.a.r.O.r.g",
            "Star0rg",
            "St\u{0430}r\u{043E}rg",
            "Star Citizen log",
            "starcitizen",
            "STAR-CITIZEN 2",
            "Star C1tizen",
        ] {
            assert_eq!(app().shown(name), None, "{name}");
        }
    }

    #[test]
    fn hidden_and_invisible_names_are_not_shown() {
        for name in [
            "",
            "   ",
            "...",
            "\u{3164}",
            "Log\u{202E}counter",
            "Log\u{200B}counter",
            "Log\u{2066}counter",
            "Log\ncounter",
            "Log\u{7}counter",
            "Log\u{FE0F} counter",
            "Log\u{00A0}counter",
            // Markup, quotes and fancy letters.
            "<b>Log</b>",
            "Log \"counter\"",
            "Log ''counter",
            "\u{24C1}og counter",
            "\u{1D40B}og counter",
        ] {
            assert_eq!(app().shown(name), None, "{name:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut() {
        let name = app().shown(&"Counter ".repeat(9)).unwrap();
        assert!(name.chars().count() <= MAX_SHOWN_NAME);
        assert!(name.ends_with('…'));
        let forty = "ü".repeat(40);
        assert_eq!(app().shown(&forty), Some(forty));
        let long = "ü".repeat(41);
        assert_eq!(app().shown(&long), Some(format!("{}…", "ü".repeat(39))));
        // No space in front of the ellipsis.
        let at_a_space = format!("{} {}", "a".repeat(38), "b".repeat(9));
        let cut = format!("{}…", "a".repeat(38));
        assert_eq!(app().shown(&at_a_space), Some(cut));
    }

    #[test]
    fn two_of_one_name_get_a_number() {
        assert!(alike("Log counter", "LOG-COUNTER"));
        assert!(!alike("Log counter", "Log counter 2"));
        assert_eq!(numbered("Log counter", 2), "Log counter (2)");
        let long = numbered(&"x".repeat(40), 2);
        assert_eq!(long.chars().count(), MAX_SHOWN_NAME);
        assert!(long.ends_with("… (2)"));
    }
}
