//! Text that is not ours (Game.log, frames, a device's name) made safe to draw in a line.

/// Unicode's format characters (Cf) and the line and paragraph separators (Zl, Zp), plus the
/// invisible fillers that render as nothing. Listed by hand: no Unicode tables in this crate.
pub fn is_format_or_separator(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180E | 0x3164 | 0xFEFF
        | 0xFFA0
        | 0x0600..=0x0605 | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F
        | 0xFE00..=0xFE0F | 0xFFF0..=0xFFFB
        | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0000..=0xE0FFF)
}

/// `s` as one line of visible text: every kind of white space (line breaks too) a plain space,
/// control and format characters (bidi overrides, zero-width and the like) out.
pub fn visible(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_format_or_separator(*c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::visible;

    #[test]
    fn hidden_characters_go_and_words_stay_apart() {
        assert_eq!(visible("Haul\u{202e} to\u{200b} A\u{7}"), "Haul to A");
        assert_eq!(
            visible("one\ttwo\u{2028}three\u{a0}four"),
            "one two three four"
        );
        assert_eq!(visible("Größe 0/8 «é» 日本"), "Größe 0/8 «é» 日本");
    }
}
