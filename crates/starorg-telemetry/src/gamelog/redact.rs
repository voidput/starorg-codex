//! A Game.log line without what is recognised as sign-in data, network addresses, account ids,
//! file paths and this PC's names (plugin-sandbox spec section 22.4.1). Pure.
//!
//! What stays, on purpose: handles, in-game ids (`geid`), ship, place, shard and region names.
//! The format is the game's and changes: this is a list of what is known, not a proof that
//! nothing else is in a line. It removes too much rather than too little.
//!
//! Every rule marks spans of the line as it came; overlapping spans become one and each is
//! replaced by a fixed marker, so no rule can hide something from another. That is repeated
//! until nothing changes, so cleaning a clean line changes nothing. Addresses are what
//! `std::net` reads as one. Work is linear in the length, and the length is capped.
//!
//! Two things no single line tells are learned from the log itself ([`Learned`]): the account id,
//! which later lines repeat without naming it, and the player's own handle, which stays although
//! this PC's user may have the same name.
//!
//! The start of the log describes this PC, partly in lines with a time stamp. No pattern here
//! knows those: the caller holds them back by [`super::RawLine::is_start`].

use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use super::{parse_ts, people, split_ts};

/// A longer line is not cleaned: a cut could split a value so that its rest is not recognised.
pub const CLEAN_MAX: usize = 4096;
/// Shortest name in [`Known`], in characters.
const KNOWN_MIN: usize = 3;
/// Digits of a number that is taken for an account id wherever it stands later: a shorter one is
/// too often something else.
const ID_DIGITS: std::ops::RangeInclusive<usize> = 4..=20;
/// Account ids, and handles, remembered from one log.
const LEARNED_MAX: usize = 16;
/// How deep a value in brackets is searched for an account id.
const LEARN_DEPTH: usize = 4;
/// Passes over a line before it is given up.
const ROUNDS: usize = 8;

/// A line without what [`redact`] removes. Made by that function only. `Debug` prints its
/// length.
#[derive(Clone, PartialEq, Eq)]
pub struct CleanLine(String);

impl CleanLine {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for CleanLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CleanLine({} bytes)", self.0.len())
    }
}

/// Names of this PC that a line must not hold: the OS user and the computer. `Debug` prints
/// their number.
#[derive(Clone, Default)]
pub struct Known(Vec<Vec<char>>);

impl Known {
    /// A name shorter than 3 characters is left out: it would take ordinary words.
    pub fn new<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Known {
        Known(
            names
                .into_iter()
                .map(|n| lower(n.as_ref().trim()).collect::<Vec<char>>())
                .filter(|n| n.len() >= KNOWN_MIN)
                .collect(),
        )
    }
}

impl fmt::Debug for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Known({})", self.0.len())
    }
}

/// What the lines of one log said so far: the account ids and the player's own handle. Kept as
/// hashes with a key of this run, because a comparison is all they are for: neither can be read
/// from here, and nothing of a line is kept. `Debug` prints numbers.
#[derive(Clone, PartialEq, Eq)]
pub struct Learned {
    key: u64,
    accounts: Vec<u64>,
    handles: Vec<u64>,
}

impl Default for Learned {
    fn default() -> Learned {
        Learned {
            key: RandomState::new().hash_one(0u8),
            accounts: Vec::new(),
            handles: Vec::new(),
        }
    }
}

impl fmt::Debug for Learned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Learned({}, {})",
            self.accounts.len(),
            self.handles.len()
        )
    }
}

impl Learned {
    /// Takes in one line of the log, also one of its start.
    pub(super) fn learn(this: &mut Arc<Learned>, line: &str) {
        let body = split_ts(line).1;
        if let Some(handle) = people::self_handle(body).and_then(people::clean_name) {
            let hash = this.hash(handle.as_bytes());
            if !this.handles.contains(&hash) {
                add_learned(&mut Arc::make_mut(this).handles, hash);
            }
        }
        // A longer line is not cleaned; its start may name the id all the same.
        let body = &body[..body.floor_char_boundary(CLEAN_MAX)];
        if names_account(body.as_bytes()) {
            account_ids(body, LEARN_DEPTH, &mut |id| {
                let hash = this.hash(id);
                if !this.accounts.contains(&hash) {
                    add_learned(&mut Arc::make_mut(this).accounts, hash);
                }
            });
        }
    }

    fn hash(&self, text: &[u8]) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(self.key, text), &mut h);
        std::hash::Hasher::finish(&h)
    }

    fn is_account(&self, digits: &[u8]) -> bool {
        ID_DIGITS.contains(&digits.len()) && self.accounts.contains(&self.hash(digits))
    }

    /// Spelled as the game spells it: this PC's name in other letters is not the handle.
    fn is_handle(&self, name: &str) -> bool {
        self.handles.contains(&self.hash(name.as_bytes()))
    }
}

/// The oldest goes when there is no room.
fn add_learned(to: &mut Vec<u64>, hash: u64) {
    if to.len() == LEARNED_MAX {
        to.remove(0);
    }
    to.push(hash);
}

/// Worth a look for an account id? Most lines are not.
fn names_account(line: &[u8]) -> bool {
    line.windows(4).any(|w| {
        [b"acco", b"acct", b"user", b"citi", b"cust"]
            .iter()
            .any(|k| w.eq_ignore_ascii_case(*k))
    })
}

/// Calls `f` with every number that a key such as `accountId` names, also inside the value of
/// another key.
fn account_ids(s: &str, depth: usize, f: &mut dyn FnMut(&[u8])) {
    let mut line = Line::new(s);
    line.keys();
    for (from, to) in &line.ids {
        if let Some(id) = number(&line.b[*from..*to]) {
            f(id);
        }
    }
    if depth > 0 {
        for (from, to) in &line.whole {
            account_ids(&s[*from..*to], depth - 1, f);
        }
    }
}

/// The digits of a value that is one number, perhaps with signs around it.
fn number(value: &[u8]) -> Option<&[u8]> {
    let from = value.iter().position(|b| word(*b))?;
    let rest = &value[from..];
    let id = &rest[..rest.iter().take_while(|b| b.is_ascii_digit()).count()];
    let ends = !rest[id.len()..].iter().any(|b| word(*b));
    (ends && ID_DIGITS.contains(&id.len()) && id.iter().any(|b| *b != b'0')).then_some(id)
}

fn lower(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase)
}

/// What a span is replaced by. Ordered: where spans meet, the first one names them all.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    SignIn,
    Code,
    Address,
    Account,
    Path,
    User,
}

impl Mark {
    const ALL: [Mark; 6] = [
        Mark::SignIn,
        Mark::Code,
        Mark::Address,
        Mark::Account,
        Mark::Path,
        Mark::User,
    ];

    const fn text(self) -> &'static str {
        match self {
            Mark::SignIn => "[removed:sign-in]",
            Mark::Code => "[removed:code]",
            Mark::Address => "[removed:address]",
            Mark::Account => "[removed:account]",
            Mark::Path => "[removed:path]",
            Mark::User => "[removed:user]",
        }
    }
}

/// `line` without what this module removes. `None`: not to be sent at all, because it has no
/// time stamp of the game (the header of the file, the rest of a value over several lines) or is
/// longer than [`CLEAN_MAX`]. `learned`: from this line and those before it.
pub fn redact(line: &str, known: &Known, learned: &Learned) -> Option<CleanLine> {
    if line.len() > CLEAN_MAX {
        return None;
    }
    let (ts, body) = split_ts(line);
    parse_ts(ts?)?;
    let head = &line[..line.len() - body.len()];
    let mut body = body.to_string();
    for _ in 0..ROUNDS {
        match clean(&body, known, learned) {
            Some(next) => body = next,
            None => return Some(CleanLine(format!("{head}{body}"))),
        }
    }
    None
}

/// How far the text a path may take goes: to a quote or the line's end.
#[derive(Clone, Copy, Default)]
struct Reach {
    limit: usize,
    last_slash: usize,
    /// The path stands between single quotes.
    single: bool,
}

struct Span {
    from: usize,
    to: usize,
    mark: Mark,
}

/// One pass; `None` when there is nothing to remove.
fn clean(s: &str, known: &Known, learned: &Learned) -> Option<String> {
    let mut line = Line::new(s);
    line.words();
    line.keys();
    line.accounts(learned);
    line.addresses();
    line.paths();
    line.names(s, known, learned);
    let Line { mut spans, .. } = line;
    if spans.is_empty() {
        return None;
    }
    spans.sort_by_key(|x| (x.from, x.to));
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    let mut spans = spans.into_iter().peekable();
    while let Some(mut span) = spans.next() {
        while let Some(next) = spans.next_if(|n| n.from < span.to) {
            span.to = span.to.max(next.to);
            span.mark = span.mark.min(next.mark);
        }
        out.push_str(&s[at..span.from]);
        out.push_str(span.mark.text());
        at = span.to;
    }
    out.push_str(&s[at..]);
    Some(out)
}

#[cfg(test)]
thread_local! {
    /// Bytes looked at, for the test that the work is linear.
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn step(_n: usize) {
    #[cfg(test)]
    STEPS.with(|s| s.set(s.get() + _n));
}

fn quote(b: u8) -> bool {
    matches!(b, b'"' | b'\'' | b'`')
}
fn opener(b: u8) -> bool {
    matches!(b, b'[' | b'(' | b'{' | b'<')
}
fn closer(b: u8) -> bool {
    matches!(b, b']' | b')' | b'}' | b'>')
}
fn space(b: u8) -> bool {
    b.is_ascii_whitespace() || b.is_ascii_control()
}
/// Part of a name: letters of any script, digits and `_`.
fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii()
}
fn base64(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'_' | b'-')
}

/// One pass over one line. Every cut is at an ASCII byte or the line's end, so it is a
/// character boundary.
struct Line<'a> {
    b: &'a [u8],
    /// For each position, the next space or comma at or after it.
    stop: Vec<usize>,
    /// For each position, the end of the marker that covers it, or 0.
    marker: Vec<usize>,
    spans: Vec<Span>,
    /// The values of keys that name an account id.
    ids: Vec<(usize, usize)>,
    /// The values of keys between quotes or brackets.
    whole: Vec<(usize, usize)>,
}

impl<'a> Line<'a> {
    fn new(s: &'a str) -> Line<'a> {
        let b = s.as_bytes();
        let mut stop = vec![b.len(); b.len() + 1];
        for i in (0..b.len()).rev() {
            stop[i] = if space(b[i]) || b[i] == b',' {
                i
            } else {
                stop[i + 1]
            };
        }
        let mut marker = vec![0; b.len() + 1];
        for (i, _) in s.match_indices("[removed:") {
            if let Some(m) = Mark::ALL.iter().find(|m| s[i..].starts_with(m.text())) {
                let end = i + m.text().len();
                marker[i..end].fill(end);
            }
        }
        step(3 * b.len());
        Line {
            b,
            stop,
            marker,
            spans: Vec::new(),
            ids: Vec::new(),
            whole: Vec::new(),
        }
    }

    /// The first position from `i` on that `take` does not hold for, or that is in a marker.
    fn run(&self, i: usize, take: impl Fn(u8) -> bool) -> usize {
        let mut j = i;
        while j < self.b.len() && self.marker[j] == 0 && take(self.b[j]) {
            j += 1;
        }
        step(j - i + 1);
        j
    }

    fn at(&self, i: usize) -> Option<u8> {
        self.b.get(i).copied()
    }

    /// The byte before `i`, unless a marker is there.
    fn before(&self, i: usize) -> Option<u8> {
        i.checked_sub(1)
            .filter(|p| self.marker[*p] == 0)
            .and_then(|p| self.at(p))
    }

    fn add(&mut self, from: usize, to: usize, mark: Mark) {
        // A span never cuts a marker: it takes the whole of one it reaches into.
        let to = to.max(self.marker[to.saturating_sub(1)]);
        // Markers and signs alone are nothing to remove.
        let mut i = from;
        while i < to {
            if self.marker[i] != 0 {
                i = self.marker[i];
            } else if word(self.b[i]) {
                break;
            } else {
                i += 1;
            }
        }
        step(i.saturating_sub(from));
        if i < to {
            self.spans.push(Span { from, to, mark });
        }
    }

    /// Calls `f` with every longest run of `take`.
    fn runs(&mut self, take: fn(u8) -> bool, mut f: impl FnMut(&mut Self, usize, usize)) {
        let mut i = 0;
        while i < self.b.len() {
            let end = self.run(i, take);
            if end > i {
                f(self, i, end);
                i = end;
            } else {
                i = self.marker[i].max(i + 1);
            }
        }
    }

    // --- Words that are secret by their shape ------------------------------------------------

    fn words(&mut self) {
        // Long runs of base64 or hex, and UUIDs.
        self.runs(base64, |l, from, to| {
            let run = &l.b[from..to];
            if run.len() >= 32 && secret_run(run) {
                l.add(from, to, Mark::Code);
                return;
            }
            let mut i = 0;
            while i + 36 <= run.len() {
                step(1);
                if uuid(&run[i..i + 36]) {
                    l.add(from + i, from + i + 36, Mark::Code);
                    i += 36;
                } else {
                    i += 1;
                }
            }
        });
        // JWTs: three parts between dots.
        self.runs(
            |b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'),
            |l, from, to| {
                if jwt(&l.b[from..to]) {
                    l.add(from, to, Mark::SignIn);
                }
            },
        );
        // E-mail addresses.
        self.runs(
            |b| word(b) || matches!(b, b'@' | b'.' | b'+' | b'-' | b'%'),
            |l, from, to| {
                let run = &l.b[from..to];
                if let Some(at) = memchr::memrchr(b'@', run)
                    && at > 0
                    && memchr::memchr(b'.', &run[at + 1..]).is_some_and(|dot| dot > 0)
                {
                    l.add(from, to, Mark::SignIn);
                }
            },
        );
    }

    // --- The value of a key --------------------------------------------------------------------

    fn keys(&mut self) {
        let mut i = 0;
        while i < self.b.len() {
            let part = |b: u8| word(b) || b == b'@';
            let mut end = self.run(i, part);
            if end == i {
                i = self.marker[i].max(i + 1);
                continue;
            }
            // `account-id`, `session.id`: one name of several parts.
            let from = i;
            let mut last = i;
            while matches!(self.at(end), Some(b'-' | b'.')) && self.marker[end] == 0 {
                let next = self.run(end + 1, part);
                if next == end + 1 {
                    break;
                }
                (last, end) = (end + 1, next);
            }
            i = end;
            let Some((mark, key_end)) = self.key_at(from, last, end) else {
                continue;
            };
            let start = from;
            if let Some((from, to, whole)) = self.value(key_end) {
                self.add(from, to, mark);
                if mark == Mark::Account && account_key(&self.b[start..key_end]) {
                    self.ids.push((from, to));
                }
                // What is between quotes or brackets is gone; a word may itself be a key.
                if whole {
                    self.whole.push((from, to));
                    i = to;
                }
            }
        }
    }

    /// What the value of the name at `from..end` is, and where the name ends when words such as
    /// `Id` follow it (`Account Id: 7`). `last`: the start of the name's last part.
    fn key_at(&self, from: usize, last: usize, end: usize) -> Option<(Mark, usize)> {
        let tail = &self.b[last..end];
        let mut mark = key(tail);
        if mark.is_none() && last > from {
            // A key in an earlier part (`session-id 7`, `account.main=7`). Without an id word at
            // the end it needs a sign, and names stay.
            mark = key(&self.b[from..last]).filter(|m| {
                id_word(tail) || self.says(end) && (*m == Mark::Address || !name_word(tail))
            });
            if mark.is_none() && plain_id(tail) && user(&self.b[from..last - 1]) {
                mark = Some(Mark::Account);
            }
        }
        let mut to = end;
        for _ in 0..3 {
            let Some((at, next)) = self.id_word_after(to) else {
                break;
            };
            if mark.is_none() && user(tail) && plain_id(&self.b[at..next]) {
                mark = Some(Mark::Account);
            }
            to = next;
        }
        Some((mark?, to))
    }

    /// Does `:`, `=` or a bracket follow the name that ends at `end`, perhaps in quotes?
    fn says(&self, end: usize) -> bool {
        let i = self.run(end, |b| b == b'\\' || quote(b));
        matches!(self.at(i), Some(b'[' | b'(' | b'{'))
            || matches!(self.at(self.run(i, space)), Some(b':' | b'='))
    }

    /// Where the id word after spaces at `i` is, unless it is the start of a longer value.
    fn id_word_after(&self, i: usize) -> Option<(usize, usize)> {
        let from = self.run(i, space);
        if from == i {
            return None;
        }
        let mut to = self.run(from, word);
        if to == from && self.at(from) == Some(b'#') {
            to += 1;
        }
        let ends = self.at(to).is_none_or(|b| {
            space(b) || quote(b) || opener(b) || closer(b) || matches!(b, b':' | b'=' | b'\\')
        });
        (to > from && ends && id_word(&self.b[from..to])).then_some((from, to))
    }

    /// Where the value of the key that ends at `end` is: `key=value`, `key: value`,
    /// `key[value]`, `key "value"`, `"key": "value"` and `key value`. The flag: it was between
    /// quotes or brackets.
    fn value(&self, end: usize) -> Option<(usize, usize, bool)> {
        // The closing quote of a JSON key, perhaps escaped.
        let mut i = end;
        let after_slashes = self.run(i, |b| b == b'\\');
        if let Some(q) = self.at(after_slashes).filter(|b| quote(*b)) {
            let next = self.run(after_slashes + 1, space);
            if matches!(self.at(next), Some(b':' | b'=')) {
                i = after_slashes + 1;
            } else if after_slashes > i
                || q != b'"'
                || next > after_slashes + 1
                || !self.at(next).is_some_and(word)
            {
                // The end of a quoted text, not the start of a value.
                return None;
            }
        }
        i = self.run(i, space);
        let spaced = i > end;
        let mut said = false;
        if matches!(self.at(i), Some(b':' | b'=')) && self.marker[i] == 0 {
            // `Auth::Login` is a name, `=>` and `==` are written for `=`.
            if self.b[i] == b':' && self.at(i + 1) == Some(b':') {
                return None;
            }
            i = self.run(i, |b| matches!(b, b':' | b'='));
            if self.at(i) == Some(b'>') {
                i += 1;
            }
            i = self.run(i, space);
            said = true;
        }
        if i >= self.b.len() {
            return None;
        }
        if self.marker[i] != 0 {
            // Gone already, unless the word goes on.
            let rest = self.marker[i];
            return (self.at(rest).is_some_and(word)).then(|| (rest, self.stop[rest], false));
        }
        let open = self.run(i, |b| b == b'\\');
        let first = self.at(open)?;
        if quote(first) {
            let from = open + 1;
            let to = self.closing_quote(from, first, open > i);
            return Some((from, to, true));
        }
        if opener(first) && self.marker[open] == 0 {
            // `key<` alone is a comparison or a tag.
            if first == b'<' && !said && !spaced {
                return None;
            }
            return Some((open + 1, self.closing_bracket(open + 1), true));
        }
        if !said && !spaced {
            return None;
        }
        let mut to = self.stop[i];
        // `Authorization: Bearer <value>`.
        if [&b"bearer"[..], b"basic", b"digest", b"token"]
            .iter()
            .any(|w| self.b[i..to].eq_ignore_ascii_case(w))
        {
            let next = self.run(to, space);
            if next < self.b.len() && self.marker[next] == 0 {
                to = self.stop[next].max(next);
            }
        }
        // What closes around the word stays.
        while to > i && (closer(self.b[to - 1]) || quote(self.b[to - 1]) || self.b[to - 1] == b'.')
        {
            to -= 1;
        }
        let value = &self.b[i..to];
        step(value.len().min(64));
        // ` - ` and `|` are no value.
        if !value.iter().take(64).any(|b| word(*b)) || kept_key(value) {
            return None;
        }
        Some((i, to, false))
    }

    /// The quote that ends a value, or the line's end. In a string that is itself inside a
    /// string, `\"` ends it.
    fn closing_quote(&self, from: usize, q: u8, escaped: bool) -> usize {
        let mut i = from;
        while i < self.b.len() {
            if self.b[i] == b'\\' && !escaped {
                i += 2;
                continue;
            }
            if self.b[i] == q {
                break;
            }
            i += 1;
        }
        let i = i.min(self.b.len());
        step(i - from + 1);
        if escaped && i > from && self.b[i - 1] == b'\\' {
            i - 1
        } else {
            i
        }
    }

    /// The bracket that ends a value, whatever is nested in it, or the line's end.
    fn closing_bracket(&self, from: usize) -> usize {
        let mut depth = 0usize;
        let mut i = from;
        while i < self.b.len() {
            if self.marker[i] != 0 {
                i = self.marker[i];
                continue;
            }
            if opener(self.b[i]) {
                depth += 1;
            } else if closer(self.b[i]) {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            i += 1;
        }
        step(i - from + 1);
        i
    }

    // --- Account ids that no key names ---------------------------------------------------------

    fn accounts(&mut self, learned: &Learned) {
        // `Subscribing player 1234567`: the friends service has the account id there. A number
        // after `player` in any other line is an in-game id and stays.
        let mut before = 0..0;
        self.runs(word, |l, from, to| {
            let name = &l.b[from..to];
            let follows = before.end < from
                && l.run(before.end, space) == from
                && [&b"player"[..], b"user", b"friend"]
                    .iter()
                    .any(|k| name.eq_ignore_ascii_case(k));
            if follows && subscribes(&l.b[before.clone()]) {
                let at = l.run(to, |b| {
                    space(b) || quote(b) || opener(b) || matches!(b, b'=' | b':' | b'\\')
                });
                let end = l.run(at, |b| b.is_ascii_digit());
                if at > to && end > at && !l.at(end).is_some_and(word) {
                    l.add(at, end, Mark::Account);
                }
            }
            before = from..to;
        });
        // What an earlier line, or this one, named as the account id. Digits next to it make it
        // another number.
        if !learned.accounts.is_empty() {
            self.runs(
                |b| b.is_ascii_digit(),
                |l, from, to| {
                    step(to - from);
                    if learned.is_account(&l.b[from..to]) {
                        l.add(from, to, Mark::Account);
                    }
                },
            );
        }
    }

    // --- Addresses -----------------------------------------------------------------------------

    fn addresses(&mut self) {
        // IPv4, alone or with a port.
        self.runs(
            |b| b.is_ascii_digit() || b == b'.',
            |l, from, to| {
                let run = &l.b[from..to];
                let lead = run.iter().take_while(|b| **b == b'.').count();
                let tail = run[lead..].iter().rev().take_while(|b| **b == b'.').count();
                if ipv4(&run[lead..run.len() - tail]) {
                    let end = if tail == 0 { l.port(to) } else { to };
                    l.add(from + lead, end, Mark::Address);
                } else if let Some(host) = without_port(&run[lead..run.len() - tail], b".")
                    && ipv4(host)
                {
                    // `192.0.2.7.443`
                    l.add(from + lead, to, Mark::Address);
                }
            },
        );
        // IPv6 and MAC addresses.
        self.runs(
            |b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.'),
            |l, from, to| {
                if l.at(to).is_some_and(word) {
                    return;
                }
                let run = &l.b[from..to];
                step(run.len());
                let whole = (!l.before(from).is_some_and(word)).then_some(0);
                // `from:2001:db8::17`: the first `:` belongs to the word before it.
                let after = memchr::memchr(b':', run).map(|n| n + 1);
                let Some(skip) = whole.into_iter().chain(after).find(|n| address(&run[*n..]))
                else {
                    return;
                };
                let from = from + skip;
                let mut end = to;
                if l.at(end) == Some(b'%') {
                    end = l.run(end + 1, |b| word(b) || b == b'-');
                }
                // `[address]:port`.
                if l.before(from) == Some(b'[')
                    && l.at(end) == Some(b']')
                    && l.port(end + 1) > end + 1
                {
                    l.add(from - 1, l.port(end + 1), Mark::Address);
                } else {
                    l.add(from, end, Mark::Address);
                }
            },
        );
        self.runs(
            |b| b.is_ascii_hexdigit() || b == b'-',
            |l, from, to| {
                if mac(&l.b[from..to], b'-') {
                    l.add(from, to, Mark::Address);
                }
            },
        );
        // `host.name:port`.
        self.runs(
            |b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'),
            |l, from, to| {
                let end = l.port(to);
                if end > to && l.b[from..to].contains(&b'.') {
                    l.add(from, end, Mark::Address);
                }
            },
        );
        // Whole URLs.
        let mut i = 0;
        while let Some(at) = memchr::memmem::find(&self.b[i..], b"://").map(|n| n + i) {
            let scheme = self.b[i..at]
                .iter()
                .rev()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
                .count();
            let mut end = self.run(at, |b| !space(b) && !quote(b) && !matches!(b, b'<' | b'>'));
            // Brackets that were opened before the URL.
            let count = |f: fn(u8) -> bool| self.b[at..end].iter().filter(|b| f(**b)).count();
            let mut extra = count(closer).saturating_sub(count(opener));
            while extra > 0 && end > at + 3 && closer(self.b[end - 1]) {
                end -= 1;
                extra -= 1;
            }
            step(2 * (end - at));
            self.add(at - scheme, end, Mark::Address);
            i = end.max(at + 3);
        }
        step(self.b.len());
    }

    /// The end of `:port` at `i`, or `i`.
    fn port(&self, i: usize) -> usize {
        if self.at(i) != Some(b':') {
            return i;
        }
        let end = i
            + 1
            + self.b[i + 1..]
                .iter()
                .take(6)
                .take_while(|b| b.is_ascii_digit())
                .count();
        let digits = end - i - 1;
        if (1..=5).contains(&digits) && !self.at(end).is_some_and(word) {
            end
        } else {
            i
        }
    }

    // --- Paths and names -----------------------------------------------------------------------

    fn paths(&mut self) {
        let mut reach = Reach::default();
        let mut i = 0;
        while i < self.b.len() {
            step(1);
            if self.marker[i] == 0 && self.path_starts(i) {
                let end = self.path_end(i, &mut reach);
                self.add(i, end, Mark::Path);
                i = end.max(i + 1);
            } else {
                i += 1;
            }
        }
    }

    fn path_starts(&self, i: usize) -> bool {
        let slash = |b: Option<u8>| matches!(b, Some(b'\\' | b'/'));
        let free = !self.before(i).is_some_and(word);
        match self.b[i] {
            b'\\' => {
                self.at(i + 1) == Some(b'\\')
                    && self.before(i) != Some(b'\\')
                    && self.at(i + 2).is_some_and(|b| !space(b) && !quote(b))
            }
            b'/' => {
                if !free || self.before(i) == Some(b'/') {
                    return false;
                }
                let part = |b: u8| !space(b) && !quote(b) && b != b'/' && !closer(b) && !opener(b);
                let end = self.run(i + 1, part);
                end > i + 1 && self.at(end) == Some(b'/') && self.at(end + 1).is_some_and(part)
            }
            b if b.is_ascii_alphabetic() => {
                free && self.at(i + 1) == Some(b':') && slash(self.at(i + 2))
            }
            _ => false,
        }
    }

    /// A path ends at a quote, a bracket or the line's end, so a folder name with a space is in
    /// it. A bracket or an apostrophe inside a folder name (`Program Files (x86)`) does not end
    /// it while a separator follows.
    fn path_end(&self, start: usize, reach: &mut Reach) -> usize {
        let single = self.before(start) == Some(b'\'');
        let ends = |j: usize| match self.b[j] {
            b'"' | b'`' => true,
            b'\'' => single || !self.at(j + 1).is_some_and(word),
            _ => false,
        };
        // The end found for an earlier path holds for one that starts before it.
        if start >= reach.limit || reach.single != single {
            let mut limit = start;
            let mut last_slash = start;
            while limit < self.b.len() && self.marker[limit] == 0 && !ends(limit) {
                if matches!(self.b[limit], b'\\' | b'/') {
                    last_slash = limit;
                }
                limit += 1;
            }
            step(limit - start);
            *reach = Reach {
                limit,
                last_slash,
                single,
            };
        }
        let Reach {
            limit, last_slash, ..
        } = *reach;
        let mut depth = 0usize;
        for j in start..limit {
            step(1);
            if opener(self.b[j]) {
                if j > last_slash {
                    return j;
                }
                depth += 1;
            } else if closer(self.b[j]) {
                if depth == 0 {
                    return j;
                }
                depth -= 1;
            }
        }
        limit
    }

    fn names(&mut self, s: &str, known: &Known, learned: &Learned) {
        for name in &known.0 {
            let mut i = 0;
            while i < self.b.len() {
                if self.marker[i] != 0 || !s.is_char_boundary(i) || self.before(i).is_some_and(word)
                {
                    i += 1;
                    continue;
                }
                let mut left = name.iter();
                let mut want = left.next();
                let mut end = i;
                for c in s[i..].chars() {
                    step(1);
                    if want.is_none()
                        || !c.to_lowercase().all(|c| {
                            let same = want == Some(&c);
                            want = left.next();
                            same
                        })
                    {
                        break;
                    }
                    end += c.len_utf8();
                    if want.is_none() {
                        break;
                    }
                }
                let whole = want.is_none()
                    && lower(&s[i..end]).eq(name.iter().copied())
                    && !self.at(end).is_some_and(word);
                if whole {
                    if !learned.is_handle(&s[i..end]) || self.names_the_pc(i, end) {
                        self.add(i, end, Mark::User);
                    }
                    i = end;
                } else {
                    i += 1;
                }
            }
        }
    }

    /// Is the name at `from..to`, spelled as the player's handle, plainly not the player? In a
    /// piece of a path, in a longer name with `-` (a handle may hold one), in the name of a PC in
    /// a network, and after a key that says so. Any other place counts as the handle.
    fn names_the_pc(&self, from: usize, to: usize) -> bool {
        let slash = |b: Option<u8>| matches!(b, Some(b'/' | b'\\'));
        let before = self.before(from);
        let after = self.at(to).filter(|_| self.marker[to] == 0);
        let next = self.at(to + 1);
        // `\"name\"` is a quoted name, not a path.
        slash(before)
            || slash(after) && !(after == Some(b'\\') && next.is_some_and(quote))
            || after == Some(b'@')
            || after == Some(b'-') && next.is_some_and(word)
            || before == Some(b'-') && self.before(from - 1).is_some_and(word)
            || after == Some(b'.') && {
                let end = self.run(to + 1, word);
                [&b"local"[..], b"localdomain", b"lan", b"home", b"internal"]
                    .iter()
                    .any(|k| self.b[to + 1..end].eq_ignore_ascii_case(k))
            }
            || self.after_pc_key(from)
    }

    /// `COMPUTERNAME=`, `User Name: `, `machine [`, `USER=` before `at`.
    fn after_pc_key(&self, at: usize) -> bool {
        // Back over what `take` holds for, at most `max` bytes.
        let back = |to: usize, max: usize, take: fn(u8) -> bool| {
            let mut i = to;
            while i > 0 && to - i < max && self.marker[i - 1] == 0 && take(self.b[i - 1]) {
                i -= 1;
            }
            step(to - i + 1);
            i
        };
        let part = |b: u8| word(b) || matches!(b, b'-' | b'.');
        let end = back(at, 8, |b| {
            space(b) || quote(b) || opener(b) || matches!(b, b'=' | b':' | b'\\')
        });
        if end == at {
            return false;
        }
        let from = back(end, 32, part);
        if &self.b[from..end] == b"USER" && self.b[end..at].contains(&b'=') {
            return true;
        }
        // `User Name`: the word before belongs to it.
        let gap = back(from, 1, space);
        let first = if gap < from {
            back(gap, 32, part)
        } else {
            from
        };
        let plain = |from: usize| -> Vec<u8> {
            let all = self.b[from..end].iter();
            all.filter(|b| b.is_ascii_alphanumeric())
                .map(u8::to_ascii_lowercase)
                .collect()
        };
        let last = plain(from);
        [&b"home"[..], b"pc", b"desktop", b"computer", b"machine"].contains(&&last[..])
            || [last, plain(first)].iter().any(|key| {
                [
                    "username",
                    "osuser",
                    "windowsuser",
                    "logname",
                    "loginname",
                    "computername",
                    "machinename",
                    "workstation",
                    "userprofile",
                    "userdomain",
                ]
                .iter()
                .any(|k| key.ends_with(k.as_bytes()))
            })
    }
}

// ---------------------------------------------------------------------------------------------
// What a word is
// ---------------------------------------------------------------------------------------------

/// What the value of a key with this name is.
fn key(name: &[u8]) -> Option<Mark> {
    // Names in a log are short; what is longer is judged by its start.
    let name = &name[..name.len().min(128)];
    let low = name.to_ascii_lowercase();
    step(low.len() * 4);
    let has = |any: &[&str]| {
        any.iter()
            .any(|k| memchr::memmem::find(&low, k.as_bytes()).is_some())
    };
    if has(&[
        "token",
        "ticket",
        "auth",
        "session",
        "password",
        "passwd",
        "secret",
        "cookie",
        "jwt",
        "sso",
        "credential",
        "bearer",
    ]) {
        return Some(Mark::SignIn);
    }
    if has(&[
        "account", "acct", "userid", "user_id", "citizen", "customer",
    ]) {
        return Some(Mark::Account);
    }
    // The short names only as a part of their own: `ip` is in `ship`, `port` in `report`.
    let address = has(&["addr", "hostname", "endpoint", "ipv4", "ipv6"])
        || [
            "serverport",
            "remoteport",
            "localport",
            "hostport",
            "serverip",
            "remoteip",
            "localip",
            "publicip",
            "clientip",
            "hostip",
        ]
        .iter()
        .any(|k| low == k.as_bytes())
        || parts(name).any(|p| {
            [&b"port"[..], b"ip", b"host", b"server"]
                .iter()
                .any(|k| p.eq_ignore_ascii_case(k))
        });
    address.then_some(Mark::Address)
}

/// `remoteServerPort`, `REMOTE_port1` -> their parts.
fn parts(name: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = name;
    std::iter::from_fn(move || {
        let skip = rest.iter().take_while(|b| !b.is_ascii_alphabetic()).count();
        rest = &rest[skip..];
        if rest.is_empty() {
            return None;
        }
        let upper = rest.iter().take_while(|b| b.is_ascii_uppercase()).count();
        let lower = rest[upper..]
            .iter()
            .take_while(|b| b.is_ascii_lowercase())
            .count();
        // `IPAddress`: the last capital belongs to the next part.
        let n = if upper > 1 && lower > 0 {
            upper - 1
        } else {
            upper + lower
        };
        let (part, tail) = rest.split_at(n);
        rest = tail;
        Some(part)
    })
}

/// The second word of a key's name: `Account Id`, `session-key`, `auth code`.
fn id_word(w: &[u8]) -> bool {
    [
        &b"id"[..],
        b"ids",
        b"no",
        b"nr",
        b"num",
        b"number",
        b"#",
        b"key",
        b"code",
        b"value",
        b"string",
        b"hash",
        b"data",
        b"guid",
        b"uuid",
    ]
    .iter()
    .any(|k| w.eq_ignore_ascii_case(k))
}

fn plain_id(w: &[u8]) -> bool {
    [&b"id"[..], b"ids", b"number", b"#"]
        .iter()
        .any(|k| w.eq_ignore_ascii_case(k))
}

/// Does a key with this name hold an account id, not just something of an account?
fn account_key(name: &[u8]) -> bool {
    let low: Vec<u8> = name[..name.len().min(128)]
        .iter()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(u8::to_ascii_lowercase)
        .collect();
    let has = |k: &str| memchr::memmem::find(&low, k.as_bytes()).is_some();
    let ends = |k: &&str| low.ends_with(k.as_bytes());
    (has("account") || has("acct"))
        && ["account", "acct", "id", "ids", "no", "nr", "num", "number"]
            .iter()
            .any(ends)
        || ["userid", "usernumber", "citizenid", "customerid"]
            .iter()
            .any(ends)
}

/// `Subscribing`, `unsubscribed`.
fn subscribes(w: &[u8]) -> bool {
    w.windows(8).any(|p| p.eq_ignore_ascii_case(b"subscrib"))
}

/// `user` is a key only before `id`: `user-id`, `User ID`.
fn user(w: &[u8]) -> bool {
    w.len() >= 4 && w[w.len() - 4..].eq_ignore_ascii_case(b"user")
}

/// The key of a value that stays.
fn name_word(w: &[u8]) -> bool {
    [
        &b"handle"[..],
        b"nickname",
        b"name",
        b"player",
        b"playergeid",
        b"geid",
        b"shard",
    ]
    .iter()
    .any(|k| w.eq_ignore_ascii_case(k))
}

/// `handle[...]` after a key of ours is not that key's value: names stay.
fn kept_key(value: &[u8]) -> bool {
    let n = value.iter().take(16).take_while(|b| word(**b)).count();
    matches!(value.get(n), Some(b'[' | b'=' | b':')) && name_word(&value[..n])
}

/// 32 or more characters of base64 or hex: a run without a separator always is one. With `_`,
/// `-` or `/` in it, it is a name (`TEST_Freighter_Heavy_000000000001`) while each part reads as
/// a word, a number or a short mix (`use1b`), and a new word starts inside it no more often than
/// in `LaserCannon` or `CSCActorCorpseUtils`. Nothing with a `+` is a name.
fn secret_run(run: &[u8]) -> bool {
    step(run.len());
    let secret = |part: &[u8]| {
        let mut changes = 0;
        let mut words = 0;
        for (i, w) in part.windows(2).enumerate() {
            let [a, b] = [w[0], w[1]];
            changes += usize::from(a.is_ascii_digit() != b.is_ascii_digit());
            // `rC` of `LaserCannon`, `CAc` of `CSCActor`.
            let after = part.get(i + 2).is_some_and(u8::is_ascii_lowercase);
            words += usize::from(
                b.is_ascii_uppercase()
                    && (a.is_ascii_lowercase() || a.is_ascii_uppercase() && after),
            );
        }
        part.len() >= 32
            || changes > if part.len() <= 8 { 2 } else { 1 }
            || words > part.len().div_ceil(8)
    };
    run.contains(&b'+') || run.split(|b| matches!(b, b'_' | b'-' | b'/')).any(secret)
}

fn uuid(b: &[u8]) -> bool {
    b.iter().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => *c == b'-',
        _ => c.is_ascii_hexdigit(),
    })
}

/// Three parts of base64url between dots. Names with dots have that form too, so the first one
/// starts as every JWT does (`{"` in base64), or all are long and mixed.
fn jwt(run: &[u8]) -> bool {
    let mut parts = run.split(|b| *b == b'.');
    let (Some(a), Some(b), Some(c), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let all = [a, b, c];
    all.iter().all(|p| !p.is_empty())
        && (a.starts_with(b"ey")
            || all.iter().all(|p| p.len() >= 10) && run.iter().any(u8::is_ascii_digit))
}

/// As `std::net` reads it, with leading zeros taken off (`010.000.000.001`).
fn ipv4(run: &[u8]) -> bool {
    if !(7..=15).contains(&run.len()) {
        return false;
    }
    let plain: Vec<&str> = run
        .split(|b| *b == b'.')
        .map(|p| {
            let p = std::str::from_utf8(p).unwrap_or_default();
            let short = p.trim_start_matches('0');
            if short.is_empty() && !p.is_empty() {
                "0"
            } else {
                short
            }
        })
        .collect();
    plain.join(".").parse::<Ipv4Addr>().is_ok()
}

/// `host` of `host:443`, for the signs given.
fn without_port<'a>(run: &'a [u8], signs: &[u8]) -> Option<&'a [u8]> {
    let digits = run
        .iter()
        .rev()
        .take(6)
        .take_while(|b| b.is_ascii_digit())
        .count();
    let host = &run[..run.len() - digits];
    let (sign, host) = host.split_last()?;
    ((1..=5).contains(&digits) && signs.contains(sign)).then_some(host)
}

/// An IPv6 or MAC address, perhaps with a sign or a port after it.
fn address(run: &[u8]) -> bool {
    let short = &run[..run.len().saturating_sub(1)];
    [Some(run), Some(short), without_port(run, b":.")]
        .into_iter()
        .flatten()
        .any(|r| ipv6(r) || mac(r, b':'))
}

fn ipv6(run: &[u8]) -> bool {
    run.len() <= 45
        && std::str::from_utf8(run).is_ok_and(|s| {
            s.parse::<Ipv6Addr>().is_ok() || s.parse::<IpAddr>().is_ok_and(|a| a.is_ipv6())
        })
}

fn mac(run: &[u8], separator: u8) -> bool {
    run.len() == 17
        && run.iter().enumerate().all(|(i, b)| {
            if i % 3 == 2 {
                *b == separator
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests;
