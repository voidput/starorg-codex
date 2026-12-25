//! The line the game puts on the clipboard for `/showlocation`:
//! `Coordinates: x:-1234.5 y:678.9 z:10.0`, metres.
//!
//! Stricter than the Lab's paste box on purpose. That box reads what somebody pasted into it; this
//! reads whatever is on the clipboard while the game runs, so only text with one labelled x, y, z
//! counts, and three loose numbers do not.

use crate::Vec3;

/// Longest text looked at. The line is about 80 characters.
pub const MAX_TEXT: usize = 400;

/// The position in `text`; `None` when it holds none, more than one, or is too long to be the line.
pub fn showlocation(text: &str) -> Option<Vec3> {
    if text.len() > MAX_TEXT {
        return None;
    }
    let b = text.as_bytes();
    let mut found = None;
    let mut i = 0;
    while i < b.len() {
        let starts_word = i == 0 || !is_word(b[i - 1]);
        match starts_word.then(|| triple(text, i)).flatten() {
            Some((_, _)) if found.is_some() => return None,
            Some((v, end)) => {
                found = Some(v);
                i = end;
            }
            None => i += 1,
        }
    }
    found
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// `x:<n> y:<n> z:<n>` starting at byte `at`: the point and where it ends.
fn triple(text: &str, at: usize) -> Option<(Vec3, usize)> {
    let mut i = at;
    let mut out = [0.0; 3];
    for (n, axis) in out.iter_mut().zip(*b"xyz") {
        i = spaces(text, i);
        if !text.as_bytes().get(i)?.eq_ignore_ascii_case(&axis) {
            return None;
        }
        i = spaces(text, i + 1);
        if !matches!(text.as_bytes().get(i)?, b':' | b'=') {
            return None;
        }
        i = spaces(text, i + 1);
        let end = number_end(text, i);
        *n = text.get(i..end)?.parse().ok()?;
        i = end;
        // One comma or semicolon may stand between two of them.
        if axis != b'z' {
            i = spaces(text, i);
            if matches!(text.as_bytes().get(i), Some(b',' | b';')) {
                i += 1;
            }
        }
    }
    // "z:12abc" and "z:1.2.3" are not the line.
    if text
        .as_bytes()
        .get(i)
        .is_some_and(|c| is_word(*c) || *c == b'.')
    {
        return None;
    }
    let v = Vec3(out);
    v.is_finite().then_some((v, i))
}

fn spaces(text: &str, mut i: usize) -> usize {
    while text.as_bytes().get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// Where the number starting at `i` ends (`i` itself when there is none): sign, digits with at most
/// one point, and an exponent.
fn number_end(text: &str, start: usize) -> usize {
    let b = text.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let sign = |i: usize| i + usize::from(matches!(b.get(i), Some(b'+' | b'-')));
    let first = sign(start);
    let mut i = digits(first);
    let mut any = i > first;
    if b.get(i) == Some(&b'.') {
        let end = digits(i + 1);
        any |= end > i + 1;
        i = end;
    }
    if !any {
        return start;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let from = sign(i + 1);
        let end = digits(from);
        if end > from {
            i = end;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_games_line() {
        let v = |x, y, z| Some(Vec3::new(x, y, z));
        for (text, want) in [
            (
                "Coordinates: x:12850457093.5 y:-1234.25 z:0.0",
                v(12850457093.5, -1234.25, 0.0),
            ),
            ("x:1 y:2 z:3\n", v(1.0, 2.0, 3.0)),
            ("X: 1.5, Y: -2; Z: 3e2", v(1.5, -2.0, 300.0)),
            ("x=.5 y=+1. z=-0", v(0.5, 1.0, 0.0)),
            ("(x:1 y:2 z:3)", v(1.0, 2.0, 3.0)),
        ] {
            assert_eq!(showlocation(text), want, "{text}");
        }
    }

    #[test]
    fn drops_everything_else() {
        for text in [
            "",
            "hello",
            "1 2 3",
            "x:1 y:2",
            "x:1 z:3 y:2",
            "x: y:2 z:3",
            "x:. y:2 z:3",
            "max:1 y:2 z:3",
            "éx:1 y:2 z:3",
            "x:1 y:2 z:3abc",
            "x:1 y:2 z:3.4.5",
            "x:12,850,457 y:1 z:2",
            "x:1 y:2 z:1e999",
            "x:nan y:2 z:3",
            "x:1 y:2 z:3 x:4 y:5 z:6",
        ] {
            assert_eq!(showlocation(text), None, "{text}");
        }
        let long = format!("x:1 y:2 z:3{}", " ".repeat(MAX_TEXT));
        assert_eq!(showlocation(&long), None);
    }
}
