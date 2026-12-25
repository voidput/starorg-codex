//! Text from a pack is plain text (v2-content-packs.md section 7): control characters,
//! direction overrides and isolates, and invisible joiners are removed, runs of white space
//! become one space, and the result is capped. Nothing in it is ever markup or a path.

/// Characters that can make shown text say something else than it reads: bidirectional
/// embeddings, overrides and isolates, the marks, and the zero-width characters.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// `s` as shown text: no control or hidden characters, white space folded, trimmed, at most
/// `max` characters.
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max * 4));
    let mut space = false;
    let mut n = 0;
    for c in s.chars() {
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if c.is_control() || hidden(c) {
            continue;
        }
        if space {
            if n + 1 >= max {
                break;
            }
            out.push(' ');
            n += 1;
            space = false;
        }
        if n >= max {
            break;
        }
        out.push(c);
        n += 1;
    }
    out
}

/// [`clean`], `None` when nothing is left.
pub fn clean_opt(s: Option<&str>, max: usize) -> Option<String> {
    s.map(|s| clean(s, max)).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_controls_overrides_and_folds_space() {
        assert_eq!(
            clean("  Night\u{202E}kcap  \t flight\u{0007}\n", 60),
            "Nightkcap flight"
        );
        assert_eq!(clean("a\u{2066}b\u{2069}c\u{200B}d\u{FEFF}", 60), "abcd");
        assert_eq!(clean("\u{061C}\u{200F}", 60), "");
        assert_eq!(clean_opt(Some(" \u{202D} "), 10), None);
    }

    #[test]
    fn caps_by_characters_never_mid_char() {
        assert_eq!(clean("ééééé", 3), "ééé");
        assert_eq!(clean("ab cd", 3), "ab");
        assert_eq!(clean("abc", 3).chars().count(), 3);
    }
}
