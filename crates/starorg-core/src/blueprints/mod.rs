//! Owned blueprints per character (addendum §3) and the Smart Citizen import (addendum §4).
//!
//! Everything lives in the channel's data folder, `channels/<install-id>/<CHANNEL>/blueprints/`:
//!
//! | File | Content |
//! |---|---|
//! | `characters.json` | Characters seen in this channel's logs, keyed by `geid`; merged ids (`aliases`) and the store repair version |
//! | `<geid>.json` | That character's owned set |
//! | `unattributed.json` | Blueprints no character line of their log file names (see [`logscan`]) |
//! | `scan.json` | Attribution rule and parser versions; per log file: size, mtime, head hash, offset, character at the offset, other character lines seen |
//! | `import.json` | The last Smart Citizen export imported (path), for a re-import |
//! | `backups/<time>-<reason>/` | Copies of the JSON files above, taken before a merge, the one-time repair or a re-scan; never removed automatically |
//!
//! HOTFIX has no folder of its own: it uses LIVE's (`channels/<install-id>/LIVE/blueprints/`),
//! see [`store_channel`] and [`shared`].
//!
//! `geid`, `accountId` and handles are personal data: they stay in these files and in the
//! user's own terminal, are never uploaded, and are redacted in `doctor`.

pub mod catalog;
pub mod finder;
pub mod import;
pub mod logscan;
pub mod repair;
pub mod shared;

use crate::fsutil;
use crate::state::ChannelState;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 1;
pub const DIR: &str = "blueprints";
pub const CHARACTERS_JSON: &str = "characters.json";
pub const UNATTRIBUTED_JSON: &str = "unattributed.json";
pub const SCAN_JSON: &str = "scan.json";

/// Source kinds stored per entry.
pub const SOURCE_LOG: &str = "log";
pub const SOURCE_SMART_CITIZEN: &str = "import:smart-citizen";
/// The player said so ([`OwnedSet::mark`]). Source kinds are free text to every version, so an
/// older one keeps and shows it.
pub const SOURCE_MANUAL: &str = "manual";

/// What the key of a blueprint marked by hand starts with; the blueprint id follows. Such an
/// entry is about that one blueprint, whatever others share its name, so it is not filed under
/// the name. [`normalize`] gives lower case only: no name can be this key.
pub const MANUAL_KEY: &str = "ID:";

fn manual_key(id: &str) -> String {
    format!("{MANUAL_KEY}{}", id.to_ascii_lowercase())
}

/// Characters that are invisible in a name but break an exact comparison: the byte-order mark
/// a Windows editor puts in front of a file (and that ends up glued to the first name), and
/// zero-width spaces/joiners.
fn invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{FEFF}' | '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}'
    )
}

/// A name as it is stored and shown: invisible characters dropped, control characters
/// (a stray `\r` from a CRLF line) and runs of whitespace folded to one space, trimmed.
pub fn clean_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut space = false;
    for ch in name.chars() {
        if invisible(ch) {
            continue;
        }
        if ch.is_whitespace() || ch.is_control() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(ch);
    }
    out
}

/// A character id (`geid`, `accountId`) as stored: digits only once invisible characters,
/// `\r` and spaces are dropped; `None` when anything else is left.
pub fn clean_id(id: &str) -> Option<String> {
    let s: String = id
        .chars()
        .filter(|c| !invisible(*c) && !c.is_whitespace() && !c.is_control())
        .collect();
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

/// Drop every leading `[...]` group (Smart Citizen's Tag Builder prefixes such as
/// `[CIV-S3-A]` or `[H]`, repeatable), then trim.
pub fn strip_tags(name: &str) -> &str {
    let mut s = name.trim_start();
    while s.starts_with('[') {
        match s.find(']') {
            Some(end) => s = s[end + 1..].trim_start(),
            None => break,
        }
    }
    s.trim()
}

/// Matching key: tags stripped, quotes and apostrophes unified, whitespace (and control
/// characters such as a stray `\r`) collapsed, invisible characters dropped, lower case.
pub fn normalize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut space = false;
    let name: String = name.chars().filter(|c| !invisible(*c)).collect();
    for ch in strip_tags(&name).chars() {
        let ch = match ch {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{2032}' | '`' | '\u{00B4}'
            | '\u{02BC}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{2033}' => '"',
            c => c,
        };
        if ch.is_whitespace() || ch.is_control() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.extend(ch.to_lowercase());
    }
    out
}

/// Where an entry came from. One per kind; the earliest time wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: String,
    /// Log line time, or the export's `exportedAt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// When the player marked it ([`SOURCE_MANUAL`]). Not `time`: nobody knows when it was
    /// received, and no reader (an older version, a StarOrg push) may take this for that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marked: Option<String>,
    /// Log file (relative to the channel folder) for `log`; `HOTFIX/<file>` for a HOTFIX log
    /// in LIVE's store ([`logscan::store_log_files`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedEntry {
    /// Display name with tags stripped.
    pub name: String,
    /// Matched `GameData` blueprint ids (empty for log entries until matched; several when
    /// the name was ambiguous).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ambiguous: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    #[serde(default)]
    pub sources: Vec<Source>,
}

impl OwnedEntry {
    pub fn add_source(&mut self, src: Source) {
        match self.sources.iter_mut().find(|s| s.kind == src.kind) {
            Some(s) => {
                if let Some(t) = &src.time
                    && s.time.as_ref().is_none_or(|old| t < old)
                {
                    s.time = src.time;
                    s.file = src.file;
                }
                s.marked = match (s.marked.take(), src.marked) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
            None => self.sources.push(src),
        }
    }

    /// Marked by hand (the player said so, whatever else says it too).
    pub fn manual(&self) -> bool {
        self.sources.iter().any(|s| s.kind == SOURCE_MANUAL)
    }

    /// When it was received, as far as a source says so: never the time of a mark.
    pub fn received(&self) -> Option<&str> {
        self.sources.iter().filter_map(|s| s.time.as_deref()).min()
    }

    /// When the player marked it by hand.
    pub fn marked(&self) -> Option<&str> {
        self.sources
            .iter()
            .filter_map(|s| s.marked.as_deref())
            .min()
    }
}

/// One character's (or the unattributed) owned set, keyed by [`normalize`]d name; an entry marked
/// by hand is keyed by its blueprint id ([`OwnedSet::mark`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedSet {
    pub schema: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geid: Option<String>,
    /// The set was reset at this time (RFC 3339, UTC): a source dated at or before it is not
    /// taken, so a re-scan of old logs or an old export does not bring the entries back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<String>,
    #[serde(default)]
    pub entries: BTreeMap<String, OwnedEntry>,
}

/// `time` is at or before `at`, to the second. Both are RFC 3339 in UTC (a log line has
/// milliseconds, other sources may not), so the first 19 characters compare as text.
pub fn at_or_before(time: &str, at: &str) -> bool {
    let cut = |t: &str| t.get(..19).map_or_else(|| t.to_string(), str::to_string);
    cut(time) <= cut(at)
}

impl OwnedSet {
    pub fn new(geid: Option<&str>) -> Self {
        Self {
            schema: SCHEMA,
            geid: geid.map(str::to_string),
            reset_at: None,
            entries: BTreeMap::new(),
        }
    }

    /// A source with this time is from before the set's reset and must not count.
    pub fn before_reset(&self, time: Option<&str>) -> bool {
        match (&self.reset_at, time) {
            (Some(at), Some(t)) => at_or_before(t, at),
            _ => false,
        }
    }

    /// Reset the set at `at`: every source dated at or before it, or with no date, goes, and
    /// entries left with no source go with it. Later sources are held back by
    /// [`before_reset`](Self::before_reset). Returns the display names removed.
    pub fn reset(&mut self, at: &str) -> Vec<String> {
        let removed = self.drop_sources(at, true);
        self.reset_at = Some(at.to_string());
        removed
    }

    /// Drop the sources dated at or before `at` (and the undated ones with `undated`);
    /// entries left with no source go. Returns the display names removed.
    fn drop_sources(&mut self, at: &str, undated: bool) -> Vec<String> {
        let mut removed = Vec::new();
        self.entries.retain(|_, e| {
            e.sources
                .retain(|s| match s.time.as_deref().or(s.marked.as_deref()) {
                    Some(t) => !at_or_before(t, at),
                    None => !undated,
                });
            let keep = !e.sources.is_empty();
            if !keep {
                removed.push(e.name.clone());
            }
            keep
        });
        // A name can also have entries marked by hand: listed once, and only when all are gone.
        let mut seen: BTreeSet<String> =
            self.entries.values().map(|e| normalize(&e.name)).collect();
        removed.retain(|n| seen.insert(normalize(n)));
        removed
    }

    /// The player owns blueprint `id`, called `name`: an entry of its own, so nothing is said
    /// about another blueprint of that name, and an entry that name already has (from a log, an
    /// import, StarOrg Tools; perhaps ambiguous) stays as it is. `now` is RFC 3339, UTC. A mark
    /// always counts, also right after a reset. Returns false when it was marked already.
    pub fn mark(&mut self, id: &str, name: &str, now: &str) -> bool {
        if self.is_marked(id) {
            return false;
        }
        // In the very second of the reset (or before one dated ahead) the time would read as
        // from before it: such a mark has none.
        let marked = (!self.before_reset(Some(now))).then(|| now.to_string());
        self.entries.insert(
            manual_key(id),
            OwnedEntry {
                name: clean_name(strip_tags(name)),
                ids: vec![id.to_string()],
                ambiguous: false,
                favorite: false,
                sources: vec![Source {
                    kind: SOURCE_MANUAL.into(),
                    time: None,
                    marked,
                    file: None,
                }],
            },
        );
        true
    }

    /// Blueprint `id` was marked by hand.
    pub fn is_marked(&self, id: &str) -> bool {
        self.entries.values().any(|e| marks(e, id))
    }

    /// Take the mark of exactly blueprint `id` back. What a log, an import or StarOrg Tools says
    /// stays. Returns false when there was no mark.
    pub fn unmark(&mut self, id: &str) -> bool {
        let mut done = false;
        self.entries.retain(|_, e| {
            if marks(e, id) {
                done = true;
                e.sources.retain(|s| s.kind != SOURCE_MANUAL);
            }
            !e.sources.is_empty()
        });
        done
    }

    /// Give every mark the name its blueprint has now (`name_of` an id; `None` = not in the
    /// build, left as it is), so one the game renamed is not counted beside the log line that
    /// has the new name. Returns how many changed.
    pub fn rename_marks(&mut self, name_of: &dyn Fn(&str) -> Option<String>) -> usize {
        let mut changed = 0;
        for (_, e) in self
            .entries
            .iter_mut()
            .filter(|(k, _)| k.starts_with(MANUAL_KEY))
        {
            let Some(n) = e.ids.first().and_then(|i| name_of(i)) else {
                continue;
            };
            let n = clean_name(strip_tags(&n));
            if !n.is_empty() && n != e.name {
                e.name = n;
                changed += 1;
            }
        }
        changed
    }

    /// Give the entries whose name another text mod wrote the id of their blueprint
    /// ([`catalog::Resolver`]); the name stays as logged. One whose blueprint the set also has
    /// under its own name joins that entry. Returns how many entries changed.
    pub fn resolve_names(&mut self, names: &catalog::Resolver) -> usize {
        let found: Vec<(String, catalog::Resolved)> = self
            .entries
            .iter()
            .filter(|(k, e)| !k.starts_with(MANUAL_KEY) && !e.ambiguous)
            .filter_map(|(k, _)| Some((k.clone(), names.resolve(k)?)))
            .collect();
        let mut changed = 0;
        for (k, r) in found {
            let e = &self.entries[&k];
            if !e.ids.is_empty() && !e.ids.iter().any(|i| i.eq_ignore_ascii_case(&r.id)) {
                continue;
            }
            // Under its own name already, or marked by hand (keyed by id; counts and lists
            // join a mark to the entry of its name): one blueprint, one entry.
            let join = r.unique
                && (self.is_marked(&r.id)
                    || self.entries.get(&r.key).is_some_and(|e| !e.ambiguous));
            if join && let Some(e) = self.entries.remove(&k) {
                let own = self.entries.entry(r.key).or_insert_with(|| OwnedEntry {
                    name: clean_name(strip_tags(&r.name)),
                    ids: vec![r.id],
                    ambiguous: false,
                    favorite: false,
                    sources: Vec::new(),
                });
                own.favorite |= e.favorite;
                for s in e.sources {
                    own.add_source(s);
                }
                changed += 1;
            } else if let Some(e) = self.entries.get_mut(&k).filter(|e| e.ids.is_empty()) {
                e.ids.push(r.id);
                changed += 1;
            }
        }
        changed
    }

    /// The blueprints the set holds, by key -> display name: one marked by hand that a log, an
    /// import or StarOrg Tools also names is there once, under the name.
    pub fn held(&self) -> BTreeMap<String, String> {
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        let mut by_name: BTreeSet<String> = BTreeSet::new();
        for (k, e) in &self.entries {
            if !k.starts_with(MANUAL_KEY) {
                out.insert(k.clone(), e.name.clone());
                continue;
            }
            // The first mark of a name is that name; further ones are other blueprints.
            let n = normalize(&e.name);
            if by_name.insert(n.clone()) {
                out.entry(n).or_insert_with(|| e.name.clone());
            } else {
                out.insert(k.clone(), e.name.clone());
            }
        }
        out
    }

    /// How many blueprints the set holds ([`held`](Self::held)).
    pub fn count(&self) -> usize {
        self.held().len()
    }

    /// The entries as a list to show: a mark is told in the line of the entry of its name, so
    /// one blueprint is not listed twice. An ambiguous entry stays apart: the mark says which
    /// one is owned, the entry does not.
    pub fn listed(mut self) -> Vec<OwnedEntry> {
        let keys: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.starts_with(MANUAL_KEY))
            .cloned()
            .collect();
        let mut told = BTreeSet::new();
        for k in keys {
            let n = normalize(&self.entries[&k].name);
            if self.entries.get(&n).is_some_and(|e| !e.ambiguous)
                && told.insert(n.clone())
                && let Some(m) = self.entries.remove(&k)
            {
                let e = self.entries.get_mut(&n).expect("just seen");
                for s in m.sources {
                    e.add_source(s);
                }
            }
        }
        self.entries.into_values().collect()
    }

    /// Union in one name; returns true when the name was new. A source from before a reset
    /// is not taken.
    pub fn add(&mut self, raw_name: &str, src: Source) -> bool {
        let key = normalize(raw_name);
        if key.is_empty() || self.before_reset(src.time.as_deref()) {
            return false;
        }
        let mut new = false;
        let e = self.entries.entry(key).or_insert_with(|| {
            new = true;
            OwnedEntry {
                name: clean_name(strip_tags(raw_name)),
                ids: Vec::new(),
                ambiguous: false,
                favorite: false,
                sources: Vec::new(),
            }
        });
        e.add_source(src);
        new
    }

    /// Union another set's entries into this one: sources kept (earliest time per kind),
    /// ids unioned, favourite and ambiguous flags kept. Returns how many names were new.
    pub fn absorb(&mut self, mut other: OwnedSet) -> usize {
        // The newer reset counts for both: what either set dropped stays dropped.
        let at = match (self.reset_at.take(), other.reset_at.take()) {
            (Some(a), Some(b)) => Some(if at_or_before(&a, &b) { b } else { a }),
            (a, b) => a.or(b),
        };
        if let Some(at) = at {
            // Undated sources stay: they were taken after a reset, or nothing dates them.
            self.drop_sources(&at, false);
            other.drop_sources(&at, false);
            self.reset_at = Some(at);
        }
        let mut new = 0;
        for (k, e) in other.entries {
            match self.entries.get_mut(&k) {
                Some(mine) => mine.absorb(e),
                None => {
                    new += 1;
                    self.entries.insert(k, e);
                }
            }
        }
        new
    }

    /// Re-key every entry with the current [`normalize`] and clean its display name, merging
    /// entries that now share a key. Returns how many entries changed key, name or merged.
    pub fn rekey(&mut self) -> usize {
        let mut changed = 0;
        let old = std::mem::take(&mut self.entries);
        for (k, mut e) in old {
            // Marked by hand: the key is the blueprint id, not the name.
            let nk = if k.starts_with(MANUAL_KEY) {
                k.clone()
            } else {
                normalize(&e.name)
            };
            let nk = if nk.is_empty() { normalize(&k) } else { nk };
            if nk.is_empty() {
                changed += 1;
                continue;
            }
            let name = clean_name(&e.name);
            if nk != k || name != e.name {
                changed += 1;
                e.name = name;
            }
            match self.entries.get_mut(&nk) {
                Some(mine) => {
                    changed += 1;
                    mine.absorb(e);
                }
                None => {
                    self.entries.insert(nk, e);
                }
            }
        }
        changed
    }
}

fn marks(e: &OwnedEntry, id: &str) -> bool {
    e.manual() && e.ids.iter().any(|i| i.eq_ignore_ascii_case(id))
}

impl OwnedEntry {
    fn absorb(&mut self, e: OwnedEntry) {
        for s in e.sources {
            self.add_source(s);
        }
        let had_ids = !self.ids.is_empty() && !e.ids.is_empty();
        for id in e.ids {
            if !self.ids.contains(&id) {
                self.ids.push(id);
            }
        }
        self.ids.sort();
        // Two matches that disagree are a guess either way: listed, never marked.
        self.ambiguous |= e.ambiguous || (had_ids && self.ids.len() > 1);
        self.favorite |= e.favorite;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// Latest name seen.
    pub name: String,
    /// Time of the newest character line that counted for it (log time, RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Characters {
    #[serde(default)]
    pub characters: BTreeMap<String, Character>,
    /// Ids merged into another character (old geid -> kept geid): the same account's character
    /// after a reset or a wipe gets a new geid (see [`repair`]). Log lines and settings that
    /// name an old id resolve through this.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aliases: BTreeMap<String, String>,
    /// Version of the one-time store repair ([`repair::REPAIR_VERSION`]) already run.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub repair: u32,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

impl Characters {
    /// Only the merges of `all` (the channels of one install; the first says it wins), to
    /// resolve an id with [`canonical`](Self::canonical). A geid is the same character on every
    /// channel, so a merge seen on one joins the character up on the others too.
    pub fn merges<'a>(all: impl IntoIterator<Item = &'a Characters>) -> Characters {
        let mut out = Characters::default();
        for c in all {
            for (from, to) in &c.aliases {
                out.aliases
                    .entry(from.clone())
                    .or_insert_with(|| to.clone());
            }
        }
        out
    }

    /// The kept id for `geid` (itself unless it was merged into another).
    pub fn canonical(&self, geid: &str) -> String {
        let mut g = geid;
        // Bounded: a cycle (hand-edited file) stops instead of looping.
        for _ in 0..8 {
            match self.aliases.get(g) {
                Some(n) if n != g => g = n,
                _ => break,
            }
        }
        g.to_string()
    }

    /// Record a login line; keeps the latest name. Ids and names are cleaned first (a CRLF
    /// log or a pasted value must not make a second character) and merged ids resolve to
    /// the character they were merged into.
    /// Returns the id the line counts for, `None` when the id is not a number.
    pub fn seen(
        &mut self,
        geid: &str,
        account_id: Option<&str>,
        name: &str,
        time: Option<&str>,
    ) -> Option<String> {
        let geid = clean_id(geid)?;
        let geid = self.canonical(&geid);
        let account_id = account_id.and_then(clean_id);
        let account_id = account_id.as_deref();
        let name = clean_name(name);
        let name = name.as_str();
        let c = self
            .characters
            .entry(geid.clone())
            .or_insert_with(|| Character {
                account_id: None,
                name: name.to_string(),
                last_seen: None,
            });
        let newer = match (time, &c.last_seen) {
            (Some(t), Some(old)) => t >= old.as_str(),
            (Some(_), None) => true,
            (None, _) => c.last_seen.is_none(),
        };
        if newer {
            c.name = name.to_string();
            if let Some(t) = time {
                c.last_seen = Some(t.to_string());
            }
        }
        if let Some(a) = account_id {
            c.account_id = Some(a.to_string());
        }
        Some(geid)
    }

    /// The character of the newest session.
    pub fn newest(&self) -> Option<&str> {
        self.characters
            .iter()
            .max_by(|a, b| a.1.last_seen.cmp(&b.1.last_seen))
            .map(|(g, _)| g.as_str())
    }

    /// Resolve `<name|geid>`. A name must match exactly one geid (case-insensitive). A merged
    /// geid resolves to the character it was merged into.
    pub fn resolve(&self, who: &str) -> Result<String, ResolveError> {
        let who = clean_name(who);
        let who = who.as_str();
        let g = self.canonical(who);
        if self.characters.contains_key(&g) {
            return Ok(g);
        }
        let key = normalize(who);
        let hits: Vec<&String> = self
            .characters
            .iter()
            .filter(|(_, c)| normalize(&c.name) == key)
            .map(|(g, _)| g)
            .collect();
        match hits.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(ResolveError::Unknown(who.to_string())),
            _ => Err(ResolveError::Ambiguous(who.to_string(), hits.len())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    #[error("no character {0} in this channel's logs (run `blueprints scan` or play once)")]
    Unknown(String),
    #[error("the name {0} matches {1} characters; give the geid instead")]
    Ambiguous(String, usize),
}

/// The `[Owned]` source for an apply (addendum §3 "active character").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The character of the newest session in this channel's logs (default).
    Auto,
    /// Union over every known character.
    Any,
    /// One character, by geid.
    Character(String),
}

impl Choice {
    /// From `channel.toml`'s `active_character` (or `--character`). Names are resolved.
    pub fn parse(value: Option<&str>, chars: &Characters) -> Result<Self, ResolveError> {
        match value.map(str::trim) {
            None | Some("") | Some("auto") => Ok(Self::Auto),
            Some("any") => Ok(Self::Any),
            Some(who) => chars.resolve(who).map(Self::Character),
        }
    }
}

/// What an apply uses for `[Owned]` markers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Selection {
    /// `auto`, `any` or `character`.
    pub mode: String,
    /// geid(s) whose sets were used.
    pub characters: Vec<String>,
    /// `auto` only: the newest character had no owned blueprints while another one had some,
    /// so that one's set is used instead ([`auto_character`]). The newest character's geid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_from: Option<String>,
    /// Sets of other characters that could not be read while picking for `auto`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Normalised names.
    #[serde(skip)]
    pub names: BTreeSet<String>,
    /// Matched `GameData` blueprint ids (lower case), from entries an import matched.
    #[serde(skip)]
    pub ids: BTreeSet<String>,
    pub count: usize,
    /// Names an import matched to several blueprints: listed, never marked (addendum §4).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ambiguous: usize,
    /// Empty when the set is empty, so channels without blueprint data never look stale.
    pub hash: String,
}

/// Channels that keep no blueprint store of their own, and the channel whose store they use.
/// HOTFIX is a hotfix build of LIVE: the same persistent universe and account, so a blueprint
/// learned there is owned on LIVE too. PTU, EPTU and TECH-PREVIEW are separate universes.
pub const SHARED_STORES: &[(&str, &str)] = &[("HOTFIX", "LIVE")];

/// The channel whose blueprint store `channel` uses (any case in, upper case out for a shared
/// one): `LIVE` for HOTFIX, the channel itself for every other one. The one place that decides
/// it: [`dir`], the blueprint lock ([`crate::appdirs::AppDirs::blueprint_lock`]) and the log
/// scan ([`logscan::scan`]) follow it.
pub fn store_channel(channel: &str) -> &str {
    SHARED_STORES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(channel))
        .map_or(channel, |(_, owner)| owner)
}

/// The channels whose blueprints go to `channel`'s store, `channel` itself first: LIVE and
/// HOTFIX for either of them, the channel alone for every other one.
pub fn store_channels(channel: &str) -> Vec<String> {
    let owner = store_channel(channel);
    let mut out = vec![owner.to_string()];
    out.extend(
        SHARED_STORES
            .iter()
            .filter(|(_, o)| o.eq_ignore_ascii_case(owner))
            .map(|(c, _)| (*c).to_string()),
    );
    out
}

/// The `blueprints/` folder a channel data folder (`channels/<install-id>/<CHANNEL>/`) reads
/// and writes: its own, or the one of the channel it shares a store with ([`store_channel`]),
/// beside it.
pub fn dir(channel_data: &Path) -> PathBuf {
    match channel_data.file_name().and_then(|n| n.to_str()) {
        Some(n) if store_channel(n) != n => channel_data.with_file_name(store_channel(n)).join(DIR),
        _ => own_dir(channel_data),
    }
}

/// The `blueprints/` folder inside this channel data folder, shared or not. A HOTFIX one only
/// holds what an older version wrote there ([`shared`]).
pub fn own_dir(channel_data: &Path) -> PathBuf {
    channel_data.join(DIR)
}

/// The channel data folders of every channel reading this one's store, the owner's first
/// (`[LIVE, HOTFIX]` for either; just `channel_data` for any other channel or layout).
pub fn store_data_dirs(channel_data: &Path) -> Vec<PathBuf> {
    match channel_data.file_name().and_then(|n| n.to_str()) {
        Some(n) => store_channels(n)
            .iter()
            .map(|c| {
                if c.eq_ignore_ascii_case(n) {
                    channel_data.to_path_buf()
                } else {
                    channel_data.with_file_name(c)
                }
            })
            .collect(),
        None => vec![channel_data.to_path_buf()],
    }
}

/// The "character for [Owned] tags" setting (`active_character`) of this channel's store: one
/// for LIVE and HOTFIX, kept in LIVE's `channel.toml`. Until it is first set there by a
/// version that shares it, an explicit HOTFIX value counts while LIVE's is `auto` (an older
/// version kept one per channel); after that HOTFIX's own key is ignored (and left as it
/// is, for a downgrade).
pub fn active_setting(channel_data: &Path) -> std::io::Result<Option<String>> {
    let dirs = store_data_dirs(channel_data);
    let owner = ChannelState::load(&dirs[0])?;
    if owner.active_character.is_some() || owner.active_character_shared {
        return Ok(owner.active_character);
    }
    for d in dirs.iter().skip(1) {
        if let Some(v) = ChannelState::load(d).ok().and_then(|s| s.active_character) {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// Set [`active_setting`]. A HOTFIX-only install gets a LIVE `channel.toml` holding just this
/// (not set up: no consent, no setup time).
pub fn set_active_setting(channel_data: &Path, value: Option<String>) -> std::io::Result<()> {
    let dirs = store_data_dirs(channel_data);
    let mut st = ChannelState::load(&dirs[0])?;
    st.active_character = value;
    st.active_character_shared = dirs.len() > 1;
    std::fs::create_dir_all(&dirs[0])?;
    st.save(&dirs[0])
}

fn set_path(channel_data: &Path, geid: &str) -> Result<PathBuf, String> {
    if geid.is_empty() || !geid.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(format!("bad character id {geid:?}"));
    }
    Ok(dir(channel_data).join(format!("{geid}.json")))
}

/// The characters of the channel's store. The first read after an update also merges the
/// HOTFIX store an older version kept into LIVE's ([`shared::ensure_merged`]; skipped while
/// another reader or writer holds the store, the next read or scan does it).
pub fn load_characters(channel_data: &Path) -> Result<Characters, String> {
    // A failure leaves both stores as they were; the scan reports it.
    let _ = shared::ensure_merged(channel_data);
    read_characters(channel_data)
}

/// [`load_characters`] without the merge (for the writers, which hold the store's lock).
pub(crate) fn read_characters(channel_data: &Path) -> Result<Characters, String> {
    fsutil::read_json(&dir(channel_data).join(CHARACTERS_JSON))
        .map(Option::unwrap_or_default)
        .map_err(|e| e.to_string())
}

pub fn save_characters(channel_data: &Path, c: &Characters) -> Result<(), String> {
    fsutil::write_json(&dir(channel_data).join(CHARACTERS_JSON), c).map_err(|e| e.to_string())
}

pub fn load_set(channel_data: &Path, geid: &str) -> Result<OwnedSet, String> {
    let p = set_path(channel_data, geid)?;
    fsutil::read_json(&p)
        .map(|o| o.unwrap_or_else(|| OwnedSet::new(Some(geid))))
        .map_err(|e| format!("{}: {e}", p.display()))
}

pub fn save_set(channel_data: &Path, set: &OwnedSet) -> Result<(), String> {
    let p = match &set.geid {
        Some(g) => set_path(channel_data, g)?,
        None => dir(channel_data).join(UNATTRIBUTED_JSON),
    };
    fsutil::write_json(&p, set).map_err(|e| format!("{}: {e}", p.display()))
}

pub fn load_unattributed(channel_data: &Path) -> Result<OwnedSet, String> {
    fsutil::read_json(&dir(channel_data).join(UNATTRIBUTED_JSON))
        .map(|o| o.unwrap_or_else(|| OwnedSet::new(None)))
        .map_err(|e| e.to_string())
}

/// The owned names an apply uses, for `choice` (`None` = the channel setting).
/// Whose set `auto` uses: the character of the newest session, unless its set is empty and
/// another character's is not; then the most recently seen character that owns something.
/// A reset can give a new geid on a new account, which nothing proves is the same character
/// (see [`repair`]): falling back keeps the `[Owned]` markers instead of marking nothing.
/// Returns the [`AutoPick`].
///
/// A set that does not read (a truncated file, an id that cannot name a file) counts as owning
/// nothing and is reported in `warnings`: it must not stop a status or an apply.
pub fn auto_character(channel_data: &Path, chars: &Characters) -> Result<AutoPick, String> {
    let mut pick = AutoPick::default();
    let Some(newest) = chars.newest() else {
        return Ok(pick);
    };
    let newest_count = match load_set(channel_data, newest) {
        Ok(s) => s.count(),
        Err(e) => {
            pick.warnings.push(format!(
                "owned blueprints of {} not read, counted as none: {e}",
                chars.characters[newest].name
            ));
            0
        }
    };
    let mut others: Vec<(&String, &Character)> = chars
        .characters
        .iter()
        .filter(|(g, _)| g.as_str() != newest)
        .collect();
    others.sort_by(|a, b| b.1.last_seen.cmp(&a.1.last_seen).then_with(|| a.0.cmp(b.0)));
    let mut counts: Vec<(String, usize)> = Vec::new();
    for (g, c) in others {
        match load_set(channel_data, g) {
            Ok(s) => counts.push((g.clone(), s.count())),
            Err(e) => pick.warnings.push(format!(
                "owned blueprints of {} not read, counted as none: {e}",
                c.name
            )),
        }
    }
    let used = if newest_count > 0 {
        (newest.to_string(), newest_count)
    } else if let Some((g, n)) = counts.iter().find(|(_, n)| *n > 0) {
        pick.fallback_from = Some(newest.to_string());
        (g.clone(), *n)
    } else {
        (newest.to_string(), 0)
    };
    // Another character owns far more than the one used: "Any of my characters" may be meant.
    pick.larger = counts
        .iter()
        .filter(|(g, n)| *g != used.0 && *n >= 5 && *n >= used.1.saturating_mul(2) + 5)
        .max_by_key(|(_, n)| *n)
        .map(|(g, _)| g.clone());
    pick.used = Some(used.0);
    Ok(pick)
}

/// What `auto` picked ([`auto_character`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoPick {
    /// The character whose set is used.
    pub used: Option<String>,
    /// The newest character, when it owns nothing and was passed over.
    pub fallback_from: Option<String>,
    /// A character (not merged with the used one) that owns far more than it.
    pub larger: Option<String>,
    /// Other characters' sets that could not be read.
    pub warnings: Vec<String>,
}

/// How the warning starts when a stored setting names a character the store no longer has.
pub const SETTING_GONE: &str = "the character chosen for [Owned] tags is no longer known";

/// [`select`] for a stored choice (the channel's `active_character`, or the one-off pick an
/// apply remembered): one that names a character the store no longer has (forgotten, perhaps
/// on the channel sharing this store) falls back to `auto` with a warning instead of failing.
/// A choice the user just typed goes to [`select`], which says the name is unknown.
pub fn select_setting(channel_data: &Path, setting: Option<&str>) -> Result<Selection, String> {
    let chars = load_characters(channel_data)?;
    match Choice::parse(setting, &chars) {
        Ok(_) => select(channel_data, setting),
        Err(e) => {
            let mut s = select(channel_data, None)?;
            s.warnings.insert(
                0,
                format!("{SETTING_GONE} ({e}); the newest session's character is used"),
            );
            Ok(s)
        }
    }
}

pub fn select(channel_data: &Path, choice_value: Option<&str>) -> Result<Selection, String> {
    let chars = load_characters(channel_data)?;
    let choice = Choice::parse(choice_value, &chars).map_err(|e| e.to_string())?;
    let mut fallback_from = None;
    let mut warnings = Vec::new();
    let (mode, geids): (&str, Vec<String>) = match &choice {
        Choice::Auto => {
            let p = auto_character(channel_data, &chars)?;
            fallback_from = p.fallback_from;
            warnings = p.warnings;
            ("auto", p.used.into_iter().collect())
        }
        Choice::Any => ("any", chars.characters.keys().cloned().collect()),
        Choice::Character(g) => ("character", vec![g.clone()]),
    };
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut ambiguous = BTreeSet::new();
    // Names of the blueprints marked by hand, by id: only the id marks (another blueprint may
    // have the name), the name is for the count.
    let mut marked: BTreeMap<String, String> = BTreeMap::new();
    for g in &geids {
        // A set that does not read marks nothing; the apply says so instead of failing.
        let set = match load_set(channel_data, g) {
            Ok(s) => s,
            Err(e) => {
                let name = chars
                    .characters
                    .get(g)
                    .map_or(g.as_str(), |c| c.name.as_str());
                let w = format!("owned blueprints of {name} not read, counted as none: {e}");
                if !warnings.contains(&w) {
                    warnings.push(w);
                }
                continue;
            }
        };
        for (k, e) in set.entries {
            // An ambiguous match lists every candidate; marking by its name or by any of its
            // ids would be a guess, so it marks nothing until it is resolved.
            if e.ambiguous {
                ambiguous.insert(k);
                continue;
            }
            ids.extend(e.ids.iter().map(|i| i.to_ascii_lowercase()));
            if k.starts_with(MANUAL_KEY) {
                marked.insert(k, normalize(&e.name));
                continue;
            }
            names.insert(k);
        }
    }
    // Another character's set may own the name unambiguously.
    ambiguous.retain(|k| !names.contains(k));
    let mut by_name: BTreeMap<&str, usize> = BTreeMap::new();
    for n in marked.values() {
        *by_name.entry(n).or_default() += 1;
    }
    let count = names.len()
        + by_name
            .into_iter()
            .map(|(n, k)| k - usize::from(names.contains(n)))
            .sum::<usize>();
    let hash = if names.is_empty() && ambiguous.is_empty() && ids.is_empty() {
        String::new()
    } else {
        let mut joined: Vec<&str> = names.iter().map(String::as_str).collect();
        if !ids.is_empty() {
            joined.push("\0ids");
            joined.extend(ids.iter().map(String::as_str));
        }
        if !ambiguous.is_empty() {
            joined.push("\0ambiguous");
            joined.extend(ambiguous.iter().map(String::as_str));
        }
        fsutil::sha256_hex(joined.join("\n").as_bytes())
    };
    Ok(Selection {
        mode: mode.into(),
        characters: geids,
        fallback_from,
        warnings,
        count,
        ambiguous: ambiguous.len(),
        names,
        ids,
        hash,
    })
}

impl Selection {
    /// Also own the blueprints whose names another text mod wrote ([`catalog::Resolver`]), for
    /// a store no scan has matched yet. `hash` stays the stored set's.
    pub fn resolve_names(&mut self, names: &catalog::Resolver) {
        let found: Vec<String> = self
            .names
            .iter()
            .filter_map(|n| names.resolve(n))
            .map(|r| r.id.to_ascii_lowercase())
            .collect();
        self.ids.extend(found);
    }
}

/// The selected owned set feeds the mission generator's `[Owned]` markers (spec 6.5): a
/// blueprint is owned when its id or record name was matched on import, or when its
/// display name normalises to an owned name (log entries carry names only).
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl crate::enhance::owned::OwnedBlueprints for Selection {
    fn owns(&self, bp: &crate::enhance::owned::BlueprintRef<'_>) -> bool {
        (!bp.id.is_empty() && self.ids.contains(&bp.id.to_ascii_lowercase()))
            || (!bp.record.is_empty() && self.ids.contains(&bp.record.to_ascii_lowercase()))
            || (bp.name_unique && !bp.name.is_empty() && self.names.contains(&normalize(bp.name)))
    }
    fn known(&self) -> bool {
        !self.ids.is_empty() || !self.names.is_empty()
    }
    fn state(&self, bp: &crate::enhance::owned::BlueprintRef<'_>) -> crate::enhance::owned::Owned {
        use crate::enhance::owned::Owned;
        if self.owns(bp) {
            Owned::Yes
        } else if !bp.name_unique && !bp.name.is_empty() && self.names.contains(&normalize(bp.name))
        {
            Owned::Unsure
        } else {
            Owned::No
        }
    }
}

#[cfg(test)]
mod manual_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_repeated_leading_tags() {
        assert_eq!(strip_tags("[CIV-S3-A] 7CA 'Nargun'"), "7CA 'Nargun'");
        assert_eq!(strip_tags("  [H] [E-S2]  ADP Core "), "ADP Core");
        assert_eq!(strip_tags("Plain Name"), "Plain Name");
        assert_eq!(strip_tags("Name [tail]"), "Name [tail]");
        assert_eq!(strip_tags("[unclosed Name"), "[unclosed Name");
    }

    #[test]
    fn mod_names_get_their_blueprint_id_or_join_its_name() {
        let names = catalog::Resolver::new(catalog::BlueprintCatalog::blueprints(
            &catalog::ListCatalog::parse(
                "bp_craft_a_s01_x\tMock Drive\nbp_craft_b_s02_x\tTwin\nbp_craft_b_s03_x\tTwin\n",
            ),
        ));
        let src = |kind: &str, time: &str| Source {
            kind: kind.into(),
            time: Some(time.into()),
            marked: None,
            file: None,
        };
        let mut set = OwnedSet::new(Some("1001"));
        for n in ["S1A Mock Drive", "I3B Twin", "Nowhere"] {
            set.add(n, src(SOURCE_LOG, "2026-05-17T00:00:00Z"));
        }
        assert_eq!(set.resolve_names(&names), 2);
        assert_eq!(set.resolve_names(&names), 0, "settled");
        let e = &set.entries["s1a mock drive"];
        assert_eq!(
            (e.name.as_str(), &e.ids[..]),
            ("S1A Mock Drive", &["bp_craft_a_s01_x".to_string()][..])
        );
        assert_eq!(set.entries["i3b twin"].ids, vec!["bp_craft_b_s03_x"]);
        assert!(set.entries["nowhere"].ids.is_empty());
        // An import names it as the game does: one blueprint, both sources.
        set.add(
            "Mock Drive",
            src(SOURCE_SMART_CITIZEN, "2026-12-29T00:00:00Z"),
        );
        assert_eq!(set.resolve_names(&names), 1);
        assert!(!set.entries.contains_key("s1a mock drive"));
        let e = &set.entries["mock drive"];
        assert_eq!(e.sources.len(), 2);
        assert_eq!(e.received(), Some("2026-05-17T00:00:00Z"));
        assert_eq!(set.count(), 3);
        // Marked by hand while it showed as missing: still one blueprint.
        let mut set = OwnedSet::new(Some("1001"));
        set.mark("bp_craft_a_s01_x", "Mock Drive", "2026-12-01T00:00:00Z");
        set.add("S1A Mock Drive", src(SOURCE_LOG, "2026-05-17T00:00:00Z"));
        assert_eq!(set.count(), 2);
        assert_eq!(set.resolve_names(&names), 1);
        assert_eq!(set.count(), 1);
        assert!(set.is_marked("bp_craft_a_s01_x"));
        let listed = set.listed();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].name.as_str(), listed[0].sources.len()),
            ("Mock Drive", 2)
        );
    }

    #[test]
    fn normalizes_quotes_space_case() {
        assert_eq!(
            normalize("[L]  Foo\u{2019}s   \u{201C}Bar\u{201D}  Mk II"),
            "foo's \"bar\" mk ii"
        );
        assert_eq!(normalize("7CA `Nargun\u{00B4}"), "7ca 'nargun'");
        assert_eq!(normalize("[H]"), "");
    }

    #[test]
    fn characters_resolve_and_newest() {
        let mut c = Characters::default();
        c.seen("111", Some("9"), "Alpha", Some("2026-01-01T00:00:00.000Z"));
        c.seen("222", Some("9"), "Beta", Some("2026-02-01T00:00:00.000Z"));
        c.seen("333", None, "beta", Some("2026-01-15T00:00:00.000Z"));
        assert_eq!(c.newest(), Some("222"));
        assert_eq!(c.resolve("alpha").unwrap(), "111");
        assert_eq!(c.resolve("333").unwrap(), "333");
        assert!(matches!(
            c.resolve("BETA"),
            Err(ResolveError::Ambiguous(_, 2))
        ));
        assert!(matches!(c.resolve("Gamma"), Err(ResolveError::Unknown(_))));
        // Older line does not overwrite the latest name.
        c.seen("111", None, "OldAlpha", Some("2025-01-01T00:00:00.000Z"));
        assert_eq!(c.characters["111"].name, "Alpha");
        c.seen("111", None, "NewAlpha", Some("2026-03-01T00:00:00.000Z"));
        assert_eq!(c.characters["111"].name, "NewAlpha");
        assert_eq!(c.newest(), Some("111"));
    }

    #[test]
    fn select_modes_and_empty_hash() {
        let d = tempfile::tempdir().unwrap();
        let s = select(d.path(), None).unwrap();
        assert_eq!((s.mode.as_str(), s.count, s.hash.as_str()), ("auto", 0, ""));
        let mut c = Characters::default();
        c.seen("111", None, "Alpha", Some("2026-01-01T00:00:00Z"));
        c.seen("222", None, "Beta", Some("2026-02-01T00:00:00Z"));
        save_characters(d.path(), &c).unwrap();
        let src = || Source {
            kind: SOURCE_LOG.into(),
            time: None,
            marked: None,
            file: None,
        };
        let mut a = OwnedSet::new(Some("111"));
        a.add("[H] Thing One", src());
        save_set(d.path(), &a).unwrap();
        let mut b = OwnedSet::new(Some("222"));
        b.add("Thing Two", src());
        b.add("thing  one", src());
        save_set(d.path(), &b).unwrap();
        let auto = select(d.path(), None).unwrap();
        assert_eq!(auto.characters, vec!["222".to_string()]);
        assert_eq!(auto.count, 2);
        assert!(!auto.hash.is_empty());
        let alpha = select(d.path(), Some("alpha")).unwrap();
        assert_eq!(alpha.count, 1);
        let any = select(d.path(), Some("any")).unwrap();
        assert_eq!(any.count, 2);
        assert_eq!(any.hash, auto.hash);
        assert!(select(d.path(), Some("nobody")).is_err());
        // A stored setting naming a character that is gone falls back to auto, with a warning.
        let kept = select_setting(d.path(), Some("111")).unwrap();
        assert_eq!(
            (kept.characters.clone(), kept.warnings.len()),
            (vec!["111".into()], 0)
        );
        let gone = select_setting(d.path(), Some("333")).unwrap();
        assert_eq!(gone.mode, "auto");
        assert_eq!(gone.hash, auto.hash);
        assert!(gone.warnings[0].starts_with(SETTING_GONE), "{gone:?}");
    }

    #[test]
    fn set_path_rejects_odd_ids() {
        assert!(set_path(Path::new("/x"), "../etc").is_err());
        assert!(set_path(Path::new("/x"), "").is_err());
        assert!(set_path(Path::new("/x"), "12345").is_ok());
    }

    #[test]
    fn add_source_keeps_earliest() {
        let mut s = OwnedSet::new(Some("1"));
        let t = |x: &str| Source {
            kind: SOURCE_LOG.into(),
            time: Some(x.into()),
            marked: None,
            file: Some(x.into()),
        };
        assert!(s.add("X", t("2026-02")));
        assert!(!s.add("x", t("2026-01")));
        assert!(!s.add("X", t("2026-03")));
        let e = &s.entries["x"];
        assert_eq!(e.sources.len(), 1);
        assert_eq!(e.sources[0].time.as_deref(), Some("2026-01"));
    }

    #[test]
    fn stray_windows_characters_do_not_make_new_keys() {
        assert_eq!(normalize("Test Helmet\r"), "test helmet");
        assert_eq!(
            normalize("\u{FEFF}[H] Test\u{200B} Helmet\u{00A0}"),
            "test helmet"
        );
        assert_eq!(clean_name(" Test_Pilot\r\n"), "Test_Pilot");
        assert_eq!(clean_id("\u{FEFF}1001\r"), Some("1001".into()));
        assert_eq!(clean_id("10 01"), Some("1001".into()));
        assert_eq!(clean_id("abc"), None);
        assert_eq!(clean_id("\r"), None);
        let mut c = Characters::default();
        assert_eq!(
            c.seen("1001\r", Some("77\r"), "Test_Pilot\r", Some("t1"))
                .as_deref(),
            Some("1001")
        );
        c.seen("\u{FEFF}1001", Some("77"), " Test_Pilot", Some("t2"));
        assert_eq!(c.characters.len(), 1);
        assert_eq!(c.characters["1001"].name, "Test_Pilot");
        assert_eq!(c.characters["1001"].account_id.as_deref(), Some("77"));
        assert_eq!(c.resolve("test_pilot\r").unwrap(), "1001");
        assert!(c.seen("x1", None, "Bad", None).is_none());
    }

    #[test]
    fn merged_ids_resolve_and_seen_follows_aliases() {
        let mut c = Characters::default();
        c.seen("2002", Some("77"), "Pilot", Some("t2"));
        c.aliases.insert("1001".into(), "2002".into());
        assert_eq!(c.resolve("1001").unwrap(), "2002");
        assert_eq!(
            c.seen("1001", Some("77"), "Pilot", Some("t1")).as_deref(),
            Some("2002")
        );
        assert_eq!(c.characters.len(), 1);
        // A hand-edited cycle stops.
        c.aliases.insert("2002".into(), "1001".into());
        let _ = c.canonical("1001");
        // Old files without the new fields still read.
        let old: Characters = serde_json::from_str(r#"{"characters":{"5":{"name":"N"}}}"#).unwrap();
        assert_eq!((old.repair, old.aliases.len()), (0, 0));
        let back = serde_json::to_string(&old).unwrap();
        assert!(
            !back.contains("aliases") && !back.contains("repair"),
            "{back}"
        );
    }
}
