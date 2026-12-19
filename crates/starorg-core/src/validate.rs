//! Validation of our output against **stock** (spec 7.3).
//!
//! Stock is not clean (unbalanced and nested EM tags, `%` everywhere), so every rule compares
//! a changed value with the stock value of the same key. Per-value rules drop one edit at a
//! time; whole-file rules stop the apply before anything is written.

use crate::ini::{BOM, StockIni};
use std::collections::{BTreeMap, HashMap};

/// Changed values longer than this get a warning (stock ships one of 16,026 bytes; Q9).
pub const WARN_LEN: usize = 16_000;
/// Hard limit per value.
pub const MAX_LEN: usize = 64 * 1024;

/// How a candidate value was made. Decides which rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Generator added a prefix and/or suffix around the stock value.
    GeneratedParts,
    /// Generator replaced the whole value.
    GeneratedWhole,
    /// Loc patch `set`.
    Set,
    Append,
    Prepend,
    Replace,
    /// Loc patch `append_from`; `borrows_stock` when the part came from another stock value
    /// (`from_part = stock | final`), which may bring variable tokens.
    AppendFrom {
        borrows_stock: bool,
    },
    /// `overrides.ini`.
    Override,
}

impl Op {
    fn whole_replacement(self) -> bool {
        matches!(self, Op::GeneratedWhole | Op::Set | Op::Override)
    }
    fn adds_text(self) -> bool {
        matches!(
            self,
            Op::GeneratedParts | Op::Append | Op::Prepend | Op::AppendFrom { .. }
        )
    }
    fn generated(self) -> bool {
        matches!(self, Op::GeneratedParts | Op::GeneratedWhole)
    }
    fn allowed_on_format_key(self) -> bool {
        matches!(self, Op::Set | Op::Replace | Op::Override)
    }
}

/// A rule that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    ControlChar,
    AddedEmUnbalanced,
    EmSignature,
    Variables,
    FormatSpecifiers,
    FormatKey,
    PercentRule,
    TooLong,
    /// Generated text holds a raw loc reference (`@item_Name...`) stock does not have.
    RawLocKey,
    /// Generated text says "PLACEHOLDER" where stock does not.
    PlaceholderText,
}

impl Rule {
    pub fn name(&self) -> &'static str {
        match self {
            Rule::ControlChar => "control-character",
            Rule::AddedEmUnbalanced => "added-em-unbalanced",
            Rule::EmSignature => "em-signature",
            Rule::Variables => "variable-tokens",
            Rule::FormatSpecifiers => "format-specifiers",
            Rule::FormatKey => "format-key",
            Rule::PercentRule => "percent-rule",
            Rule::TooLong => "too-long",
            Rule::RawLocKey => "raw-loc-key",
            Rule::PlaceholderText => "placeholder-text",
        }
    }
}

/// Per tag number: (unmatched opens, unmatched closes, nested opens).
pub type EmSignature = BTreeMap<u32, (u32, u32, u32)>;

/// Tokens of one value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tokens<'a> {
    pub variables: Vec<&'a str>,
    pub formats: Vec<&'a str>,
    pub literal_percent: usize,
    /// Per tag number; "nested" counts an open of tag n while tag n is already open.
    pub em: EmSignature,
    /// Some tag was opened while another (any number) was open.
    pub any_nesting: bool,
    /// The value ends while an EM tag is still open (CIG's "open tail" values).
    pub open_tail: bool,
}

impl Tokens<'_> {
    /// Balanced and nothing nested: what text we add must be.
    pub fn em_balanced(&self) -> bool {
        !self.any_nesting
            && self
                .em
                .values()
                .all(|&(o, c, n)| o == 0 && c == 0 && n == 0)
    }
}

fn em_tag(b: &[u8], i: usize) -> Option<(bool, u32, usize)> {
    // <EMn> or </EMn>
    let rest = &b[i..];
    let (close, start) = if rest.starts_with(b"</EM") {
        (true, 4)
    } else if rest.starts_with(b"<EM") {
        (false, 3)
    } else {
        return None;
    };
    let digits = rest[start..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digits == 0 || rest.get(start + digits) != Some(&b'>') {
        return None;
    }
    let n: u32 = std::str::from_utf8(&rest[start..start + digits])
        .ok()?
        .parse()
        .ok()?;
    Some((close, n, start + digits + 1))
}

fn format_spec(b: &[u8], i: usize) -> Option<usize> {
    // % [-+ 0#]* [0-9]* (.[0-9]+)? (ll|l|h)? [sSdiufFgGxXc]
    let mut j = i + 1;
    while j < b.len() && b"-+ 0#".contains(&b[j]) {
        j += 1;
    }
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j < b.len() && b[j] == b'.' {
        let k = j + 1;
        let mut m = k;
        while m < b.len() && b[m].is_ascii_digit() {
            m += 1;
        }
        if m == k {
            return None;
        }
        j = m;
    }
    if b[j..].starts_with(b"ll") {
        j += 2;
    } else if j < b.len() && (b[j] == b'l' || b[j] == b'h') {
        j += 1;
    }
    if j < b.len() && b"sSdiufFgGxXc".contains(&b[j]) {
        Some(j + 1)
    } else {
        None
    }
}

/// Split a value into the tokens of spec 7.3.
pub fn tokens(s: &str) -> Tokens<'_> {
    let b = s.as_bytes();
    let mut t = Tokens::default();
    let mut open: BTreeMap<u32, u32> = BTreeMap::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'~' => {
                let letters = b[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .count();
                if letters > 0
                    && b.get(i + 1 + letters) == Some(&b'(')
                    && let Some(close) = b[i + 2 + letters..].iter().position(|&c| c == b')')
                {
                    let end = i + 2 + letters + close + 1;
                    t.variables.push(&s[i..end]);
                    i = end;
                    continue;
                }
                i += 1;
            }
            b'%' => {
                if b.get(i + 1) == Some(&b'%') {
                    i += 2;
                } else if let Some(end) = format_spec(b, i) {
                    t.formats.push(&s[i..end]);
                    i = end;
                } else {
                    t.literal_percent += 1;
                    i += 1;
                }
            }
            b'<' => {
                if let Some((close, n, len)) = em_tag(b, i) {
                    let any_open = open.values().any(|&d| d > 0);
                    let sig = t.em.entry(n).or_default();
                    let depth = open.entry(n).or_default();
                    if close {
                        if *depth > 0 {
                            *depth -= 1;
                        } else {
                            sig.1 += 1;
                        }
                    } else {
                        if *depth > 0 {
                            sig.2 += 1;
                        }
                        if any_open {
                            t.any_nesting = true;
                        }
                        *depth += 1;
                    }
                    i += len;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    for (n, d) in open {
        t.em.entry(n).or_default().0 = d;
        t.open_tail |= d > 0;
    }
    t.em.retain(|_, v| *v != (0, 0, 0));
    t
}

/// `value` holds a control character (tab aside) more often than `stock` does. CIG's own
/// stray ones (PTU 5.0 has descriptions with a bare CR mid-line) stay as they were; only
/// one we would add fails.
fn adds_control_chars(stock: &str, value: &str) -> bool {
    let mut have: HashMap<char, usize> = HashMap::new();
    for c in stock.chars().filter(|c| c.is_control() && *c != '\t') {
        *have.entry(c).or_default() += 1;
    }
    value
        .chars()
        .filter(|c| c.is_control() && *c != '\t')
        .any(|c| match have.get_mut(&c) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
}

/// `a` contains all of `b` in order (as a subsequence).
fn has_in_order(a: &[&str], b: &[&str]) -> bool {
    let mut it = a.iter();
    b.iter().all(|x| it.any(|y| y == x))
}

/// Check one changed value. `added` is the text we added (prefix, suffix, appended part) for
/// the ops that add text. Stock always passes; `value == stock` is never checked.
pub fn check_value(stock: &str, value: &str, op: Op, added: &[&str]) -> Result<(), Rule> {
    if value.len() > MAX_LEN {
        return Err(Rule::TooLong);
    }
    if adds_control_chars(stock, value) {
        return Err(Rule::ControlChar);
    }
    let st = tokens(stock);
    let vt = tokens(value);
    if op.adds_text() && added.iter().any(|a| !tokens(a).em_balanced()) {
        return Err(Rule::AddedEmUnbalanced);
    }
    // Appending balanced text after CIG's open tail nests it inside their tag: only the
    // unmatched opens and closes must stay as stock has them (spec 7.3, `open-tail`).
    let balance = |t: &Tokens<'_>| -> BTreeMap<u32, (u32, u32)> {
        t.em.iter()
            .filter(|(_, (o, c, _))| *o > 0 || *c > 0)
            .map(|(k, (o, c, _))| (*k, (*o, *c)))
            .collect()
    };
    let em_ok = vt.em == st.em
        || (op.whole_replacement() && vt.em.values().all(|&(o, c, n)| o == 0 && c == 0 && n == 0))
        || (op.adds_text() && st.open_tail && balance(&vt) == balance(&st));
    if !em_ok {
        return Err(Rule::EmSignature);
    }
    let vars_ok = match op {
        Op::AppendFrom {
            borrows_stock: true,
        } => has_in_order(&vt.variables, &st.variables),
        _ => vt.variables == st.variables,
    };
    if !vars_ok {
        return Err(Rule::Variables);
    }
    if vt.formats != st.formats {
        return Err(Rule::FormatSpecifiers);
    }
    if !st.formats.is_empty() && (!op.allowed_on_format_key() || vt.literal_percent > 0) {
        return Err(Rule::FormatKey);
    }
    if op.generated() && added.iter().any(|a| !percent_rule_ok(a, true)) {
        return Err(Rule::PercentRule);
    }
    if op.generated() {
        added_text_ok(stock, added)?;
    }
    Ok(())
}

/// Raw loc references in `s`: `@` followed by an identifier with at least one `_`
/// (`@item_NameFoo`), the way the game shows a key it cannot resolve.
pub fn raw_loc_refs(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'@' {
            let len = b[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
                .count();
            let id = &s[i + 1..i + 1 + len];
            if id.contains('_') && id.bytes().any(|c| c.is_ascii_alphanumeric()) {
                out.push(&s[i..i + 1 + len]);
            }
            i += 1 + len;
        } else {
            i += 1;
        }
    }
    out
}

/// Generated text must not show the player a raw loc key or a placeholder (spec
/// missing-names): each `@key` and each "placeholder" (any case) in `added` must already be
/// in the stock value.
pub fn added_text_ok(stock: &str, added: &[&str]) -> Result<(), Rule> {
    let stock_refs = raw_loc_refs(stock);
    if added
        .iter()
        .flat_map(|a| raw_loc_refs(a))
        .any(|r| !stock_refs.contains(&r))
    {
        return Err(Rule::RawLocKey);
    }
    let has_ph = |t: &str| t.to_ascii_lowercase().contains("placeholder");
    if !has_ph(stock) && added.iter().any(|a| has_ph(a)) {
        return Err(Rule::PlaceholderText);
    }
    Ok(())
}

/// Spec 5.1: a `%` we write is followed by the end of the value, the two-character escape
/// `\n`, or two spaces. `at_end` says whether the end of `s` is the end of the value (false
/// for a prefix). `%%` and format specifiers are not literal signs.
pub fn percent_rule_ok(s: &str, at_end: bool) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        if b.get(i + 1) == Some(&b'%') {
            i += 2;
            continue;
        }
        if let Some(end) = format_spec(b, i) {
            i = end;
            continue;
        }
        let rest = &b[i + 1..];
        if !((rest.is_empty() && at_end) || rest.starts_with(b"\\n") || rest.starts_with(b"  ")) {
            return false;
        }
        i += 1;
    }
    true
}

/// A format key: its stock value has at least one format specifier.
pub fn is_format_value(stock: &str) -> bool {
    !tokens(stock).formats.is_empty()
}

/// A stock value the game fills in at run time: nothing but one or more `~mission(...)`
/// placeholders and whitespace (`~mission(Description)`, `~mission(Contractor|Title)`).
/// The game resolves such a value from the mission itself; text added next to it breaks that
/// (a blank title, objectives with empty items), so no generator may touch one. Text around
/// a placeholder (`Salvage: ~mission(Ship)`, `~mission(A) - ~mission(B)`) is not this.
/// `~Mission(` and `~mission (` count too: stock spells them that way in a few lines.
pub fn is_runtime_mission_value(stock: &str) -> bool {
    let mut rest = stock.trim_start();
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        if !rest
            .get(..8)
            .is_some_and(|h| h.eq_ignore_ascii_case("~mission"))
        {
            return false;
        }
        let Some(args) = rest[8..].trim_start().strip_prefix('(') else {
            return false;
        };
        let Some(close) = args.find(')') else {
            return false;
        };
        rest = args[close + 1..].trim_start();
    }
    true
}

/// A whole-file failure: a bug in our writer. Nothing is written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    #[error("output does not start with the UTF-8 BOM")]
    NoBom,
    #[error("output is not valid UTF-8")]
    NotUtf8,
    #[error("output has {got} lines, stock has {want}")]
    LineCount { got: usize, want: usize },
    #[error("line {0}: line ending differs from stock")]
    LineEnding(usize),
    #[error("line {0}: key differs from stock")]
    KeyChanged(usize),
    #[error("line {0}: added line is not a new key")]
    BadAddedLine(usize),
}

/// Whole-file rules on the rendered bytes.
///
/// The BOM rule holds whatever stock looks like (spec 7.3): the game's own file starts with
/// one, so a stock without it means the input is wrong, and nothing is written.
pub fn check_file(stock: &StockIni, out: &[u8]) -> Result<(), FileError> {
    check_file_with(stock, out, 0)
}

/// [`check_file`] for an output with `added` new keys after the stock lines
/// ([`crate::ini::Edits::add`]): every stock line keeps its key and ending (a last line
/// without an ending may gain one), and each added line is a key stock lacks, once.
pub fn check_file_with(stock: &StockIni, out: &[u8], added: usize) -> Result<(), FileError> {
    if !out.starts_with(BOM) {
        return Err(FileError::NoBom);
    }
    if std::str::from_utf8(out).is_err() {
        return Err(FileError::NotUtf8);
    }
    let rendered = StockIni::parse(out.to_vec());
    let n = stock.line_count();
    if rendered.line_count() != n + added {
        return Err(FileError::LineCount {
            got: rendered.line_count(),
            want: n + added,
        });
    }
    for i in 0..n {
        let gained_ending = added > 0 && i + 1 == n && stock.line_ending(i) == Some(&[][..]);
        if stock.line_ending(i) != rendered.line_ending(i) && !gained_ending {
            return Err(FileError::LineEnding(i + 1));
        }
        if stock.key_at(i) != rendered.key_at(i) {
            return Err(FileError::KeyChanged(i + 1));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for i in n..n + added {
        let ok = rendered.key_at(i).is_some_and(|k| {
            crate::ini::is_addable_key(k)
                && stock
                    .find(k)
                    .is_err_and(|e| matches!(e, crate::ini::IniError::UnknownKey(_)))
                && seen.insert(crate::ini::fold_key(k))
        });
        if !ok {
            return Err(FileError::BadAddedLine(i + 1));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_parsing() {
        let t = tokens("~mission(Location|Address) has %s and %.2f, 25% and %% <EM4>x</EM4>");
        assert_eq!(t.variables, vec!["~mission(Location|Address)"]);
        assert_eq!(t.formats, vec!["%s", "%.2f"]);
        assert_eq!(t.literal_percent, 1);
        assert!(t.em_balanced());
        let t = tokens("%ls %S %i %d %u %02i %-5d %lld %hx");
        assert_eq!(t.formats.len(), 9, "{:?}", t.formats);
        let t = tokens("<EM4>open <EM3>inner</EM3> </EM2> <EM4>again");
        assert_eq!(t.em[&4], (2, 0, 1));
        assert!(!t.em.contains_key(&3));
        assert_eq!(t.em[&2], (0, 1, 0));
        assert!(t.any_nesting && !t.em_balanced());
        assert!(!tokens("<EM3>a</EM3><EM4>b</EM4>").any_nesting);
        assert!(tokens("text <EM4>open").open_tail);
        assert!(!tokens("<EM4>a</EM4>").open_tail);
        assert!(tokens("<EM>not a tag <EMx>").em.is_empty());
        assert!(tokens("~ not a var ~x(").variables.is_empty());
    }

    #[test]
    fn stock_shapes_pass_when_unchanged_signature() {
        // Stock has an unbalanced open tag; appending balanced text keeps the signature.
        let stock = "Desc <EM4>open tail";
        let added = "\\n\\n<EM3>STATS</EM3>";
        let value = format!("{stock}{added}");
        assert_eq!(check_value(stock, &value, Op::Append, &[added]), Ok(()));
        // A full replacement may repair CIG's tags.
        assert_eq!(
            check_value(stock, "Desc <EM4>fixed</EM4>", Op::Override, &[]),
            Ok(())
        );
        // ...but a partial edit may not change the signature.
        assert_eq!(
            check_value(stock, "Desc <EM4>open</EM4>", Op::Replace, &[]),
            Err(Rule::EmSignature)
        );
    }

    #[test]
    fn each_rule_drops_the_bad_value() {
        let s = "Go to ~mission(Location) now";
        assert_eq!(
            check_value(s, "x\u{1}", Op::Override, &[]),
            Err(Rule::ControlChar)
        );
        assert_eq!(
            check_value(s, "a\tb ~mission(Location)", Op::Override, &[]),
            Ok(())
        );
        // CIG's own stray CR stays (PTU 5.0 descriptions); one more of ours does not.
        let cr = "Gloves.\r\\n\\nCamo.";
        assert_eq!(
            check_value(
                cr,
                &format!("{cr}\\n\\nA: 1"),
                Op::GeneratedParts,
                &["\\n\\nA: 1"]
            ),
            Ok(())
        );
        assert_eq!(
            check_value(cr, &format!("{cr}\r"), Op::GeneratedParts, &["\r"]),
            Err(Rule::ControlChar)
        );
        assert_eq!(
            check_value(s, "Go now", Op::Override, &[]),
            Err(Rule::Variables)
        );
        assert_eq!(
            check_value(s, &format!("{s} <EM4>x"), Op::Append, &[" <EM4>x"]),
            Err(Rule::AddedEmUnbalanced)
        );
        // Borrowed stock text may bring extra variables.
        let added = " ~action(Use)";
        assert_eq!(
            check_value(
                s,
                &format!("{s}{added}"),
                Op::AppendFrom {
                    borrows_stock: true
                },
                &[added]
            ),
            Ok(())
        );
        assert_eq!(
            check_value(s, &format!("{s}{added}"), Op::Append, &[added]),
            Err(Rule::Variables)
        );
        // Format keys.
        let f = "Deals %i damage";
        assert_eq!(check_value(f, "Deals %i dmg", Op::Override, &[]), Ok(()));
        assert_eq!(
            check_value(f, "Deals %i dmg 5%", Op::Override, &[]),
            Err(Rule::FormatKey)
        );
        assert_eq!(
            check_value(f, "Deals %d damage", Op::Override, &[]),
            Err(Rule::FormatSpecifiers)
        );
        assert_eq!(
            check_value(f, "Deals %i damage!", Op::Append, &["!"]),
            Err(Rule::FormatKey)
        );
        // Percent rule for generated text.
        assert_eq!(
            check_value("a", "a 25%  b", Op::GeneratedParts, &[" 25%  b"]),
            Ok(())
        );
        assert_eq!(
            check_value("a", "a 25% b", Op::GeneratedParts, &[" 25% b"]),
            Err(Rule::PercentRule)
        );
        assert_eq!(
            check_value("a", &"x".repeat(MAX_LEN + 1), Op::Override, &[]),
            Err(Rule::TooLong)
        );
    }

    #[test]
    fn generated_text_never_adds_raw_keys_or_placeholders() {
        assert_eq!(
            raw_loc_refs("a @item_NameFoo_01, b@x c @LOC_EMPTY mail@host"),
            vec!["@item_NameFoo_01", "@LOC_EMPTY"]
        );
        for added in [" [Owned] @item_NameX_1", "\\nGet: @items_commodities_ice"] {
            assert_eq!(
                check_value("p", &format!("p{added}"), Op::GeneratedParts, &[added]),
                Err(Rule::RawLocKey),
                "{added}"
            );
        }
        assert_eq!(
            check_value(
                "p",
                "<= PLACEHOLDER =>",
                Op::GeneratedWhole,
                &["<= PLACEHOLDER =>"]
            ),
            Err(Rule::PlaceholderText)
        );
        assert_eq!(
            check_value(
                "p",
                "p - placeholder",
                Op::GeneratedParts,
                &[" - placeholder"]
            ),
            Err(Rule::PlaceholderText)
        );
        // What stock already has is not ours: kept.
        let stock = "Use @ui_key_thing here";
        assert_eq!(
            check_value(
                stock,
                &format!("{stock} @ui_key_thing"),
                Op::GeneratedParts,
                &[" @ui_key_thing"]
            ),
            Ok(())
        );
        // A bare `@` or an address-like `@word` is fine; user layers are not checked.
        assert_eq!(
            check_value("p", "p @ 5", Op::GeneratedParts, &[" @ 5"]),
            Ok(())
        );
        assert_eq!(check_value("p", "@item_NameX_1", Op::Override, &[]), Ok(()));
    }

    #[test]
    fn added_lines_after_stock() {
        let stock = StockIni::parse(b"\xEF\xBB\xBFa=1\r\nb,P=2".to_vec());
        let ok = b"\xEF\xBB\xBFa=1\r\nb,P=2\r\nnew_key=x\r\n";
        assert_eq!(check_file_with(&stock, ok, 1), Ok(()));
        // Without the count it is a line-count failure.
        assert!(matches!(
            check_file(&stock, ok),
            Err(FileError::LineCount { .. })
        ));
        // An added line that repeats a stock key, or a comment, is refused.
        for bad in [
            &b"\xEF\xBB\xBFa=1\r\nb,P=2\r\nA=x\r\n"[..],
            &b"\xEF\xBB\xBFa=1\r\nb,P=2\r\n;c=x\r\n"[..],
        ] {
            assert_eq!(
                check_file_with(&stock, bad, 1),
                Err(FileError::BadAddedLine(3))
            );
        }
        let twice = b"\xEF\xBB\xBFa=1\r\nb,P=2\r\nn=x\r\nN=y\r\n";
        assert_eq!(
            check_file_with(&stock, twice, 2),
            Err(FileError::BadAddedLine(4))
        );
    }

    #[test]
    fn whole_file_rules() {
        let stock = StockIni::parse(b"\xEF\xBB\xBFa=1\r\nb,P=2\r\n".to_vec());
        assert_eq!(check_file(&stock, stock.as_bytes()), Ok(()));
        assert_eq!(
            check_file(&stock, b"a=1\r\nb,P=2\r\n"),
            Err(FileError::NoBom)
        );
        assert_eq!(
            check_file(&stock, b"\xEF\xBB\xBFa=1\r\nb,P=2\n"),
            Err(FileError::LineEnding(2))
        );
        assert_eq!(
            check_file(&stock, b"\xEF\xBB\xBFa=1\r\nb=2\r\n"),
            Err(FileError::KeyChanged(2))
        );
        assert!(matches!(
            check_file(&stock, b"\xEF\xBB\xBFa=1\r\nx\r\nb,P=2\r\n"),
            Err(FileError::LineCount { .. })
        ));
        assert_eq!(
            check_file(&stock, b"\xEF\xBB\xBFa=\xFF\r\nb,P=2\r\n"),
            Err(FileError::NotUtf8)
        );
        // A BOM-less stock does not make a BOM-less output acceptable.
        let no_bom = StockIni::parse(b"a=1\r\nb,P=2\r\n".to_vec());
        assert_eq!(
            check_file(&no_bom, no_bom.as_bytes()),
            Err(FileError::NoBom)
        );
        assert!(percent_rule_ok("25%", true));
        assert!(!percent_rule_ok("25%", false));
        assert!(percent_rule_ok("%s and 100%%", false));
    }

    #[test]
    fn runtime_mission_values() {
        for v in [
            "~mission(Description)",
            "~mission(title)",
            "~mission(Contractor|AssassinationTitle)",
            "~mission(Title)~mission(Item)",
            "~mission(A) ~mission(B|c)",
            "  ~mission(Contractor|X)  ",
            "\t~mission(X)\n",
            "~Mission(MissionPickupType|PickupType)",
            "~mission (description)",
        ] {
            assert!(is_runtime_mission_value(v), "{v:?}");
        }
        for v in [
            "",
            "   ",
            "Serious Salvage Offer: ~mission(Ship)",
            "~mission(A) - ~mission(Reward)",
            "~mission(Title) (~mission(Item))",
            "~mission(Item).",
            "#~mission(item|serialNumber)",
            "~mission(Location) <EM4>x</EM4>",
            "~mission(Description)\\n",
            "~mission(unclosed",
            "~missionary(X)",
            "~mission",
            "plain text",
        ] {
            assert!(!is_runtime_mission_value(v), "{v:?}");
        }
    }
}
