//! `Game.log` / `logbackups/*.log` scan for owned blueprints (addendum §2 post-exit, §3).
//!
//! - A login line `<AccountLoginCharacterStatus_Character> Character: ... - geid G -
//!   accountId A - name N - state STATE_CURRENT` sets the current character of that file.
//!   `nickname="..." playerGEID=...` lines (other players) are ignored.
//! - Game build 5.0 sometimes writes the one character line of a session with
//!   `state STATE_UNSPECIFIED` (a freshly created character, for one). While a file has had no
//!   `STATE_CURRENT` line yet, a blueprint line goes to the character of its other character
//!   lines when exactly one distinct character (geid) appeared in them so far and its latest
//!   line says `STATE_UNSPECIFIED`. Two or more distinct characters: unattributed (no guess).
//!   A `STATE_CURRENT` line always wins from there on. A `STATE_CURRENT` line of another
//!   character later in the same read shows the file was not one character's session: the
//!   blueprint lines before it stay unattributed. A `STATE_CURRENT` line that only arrives in
//!   a later, incremental read cannot undo what an earlier read credited (a line is never
//!   revisited). Such a character is recorded in `characters.json` only once a blueprint is
//!   credited to it.
//! - `Added notification "Received Blueprint: <name>: "` belongs to the current character of
//!   the same file. Before any login line it is *unattributed*. The queue dump and
//!   `UpdateNotificationItem` lines repeat the text and are not counted. A blueprint credited
//!   to a character drops the matching entry (same name, same line time) from the
//!   unattributed set, so a re-read moves what an older rule left unattributed. The name ends
//!   at the quote before the toast id and queue note (`" [<n>] to queue.`), since a name can
//!   hold quotes itself (`Model-K2 "Dire Camo" Rifle`); a line without that end falls back
//!   to the first quote. A name of only quotes is no name.
//! - Both markers count only right after the line's `<time> [Notice] ` prefix (the blueprint
//!   text after `<SHUDEvent_OnNotification> `), so the same words quoted inside another line,
//!   such as a channel name another player chose, are ignored; this holds for character lines
//!   in every state. An optional `[SPAM <n>]` before `[Notice]` is allowed. Known limit: the
//!   game stamps each next line of a multi-line toast with its own `<time> `, so if a
//!   player-set name could hold a line break, its next line could copy a whole real line and
//!   still count. Not seen in logs; not guarded.
//! - Scans are incremental: per file we keep size, mtime, the hash of its first bytes, the
//!   offset after the last complete line, the character at that offset and the other
//!   character lines seen so far. The game renames `Game.log` into `logbackups/` on the next
//!   start; the head hash finds the old record so a rotated log is not read again.
//! - [`SCAN_RULE`] versions the attribution rule. When `scan.json` was written under an older
//!   rule, the store is backed up and every file record is marked; each marked log is then
//!   read once more from the start (a deadline leaves the rest marked for the next scan). Up
//!   to the old offset that read only moves lines the new rule credits and the older one left
//!   unattributed: characters are not recorded again (one the user forgot stays forgotten)
//!   and nothing else is added. Past the old offset it is an ordinary read. A line dated at or
//!   before a character's reset is refused as on any scan and then stays unattributed.
//! - [`SCAN_PARSER`] versions the blueprint line parser the same way: under an older one every
//!   log is read once more from the start (store backed up first, deadline-bounded). Up to the
//!   old offset that read only adds the names holding a quote, which the older parser cut at
//!   their first quote, where the attribution rules put them (a forgotten character stays
//!   forgotten, a reset refuses older lines). The cut name it stored for such a line (same
//!   line time, log source only, not a favourite) is noted in `scan.json` and removed by the
//!   first scan given the build's blueprint names ([`Store::known_names`]), unless it is a
//!   blueprint name itself (`Venture Arms` of `Venture Arms "Rust Society"`: the entry keeps
//!   only its earliest time, so a real line of that name may hide behind the cut one) or it
//!   was read whole from a line of its own in a scan meanwhile.
//! - A text patch that puts notes under an item's name breaks the toast over several log
//!   lines: the first line then ends at the name, with no quote after it (`Added notification
//!   "Received Blueprint: Overrun Module`, then the note lines, the last one with the toast id).
//!   Such a line is read up to its end ([`SCAN_PARSER`] 2). The lines after it carry no
//!   `[Notice] ` prefix and are not read. In the once-only re-read of a log an older parser
//!   read, such a line is added the same way as a name holding a quote; a line of a character
//!   that was never recorded is skipped there, since nothing tells it from one the user forgot.

use super::{Characters, OwnedSet, SCAN_JSON, SCHEMA, SOURCE_LOG, Source};
use crate::fsutil;
use crate::paths::resolve_ci;
use memchr::memmem;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Bytes hashed to recognise a file (the first lines hold the start time to the ms).
pub const HEAD_LEN: u64 = 4096;
/// Never read more than this from one file in one scan (logs are a few MB; a 1 GB log is
/// broken, not a session).
pub const MAX_READ: u64 = 512 << 20;

/// Version of the attribution rule. Bump when a change credits lines that older scans left
/// unattributed: the next scan reads every log again once (see the module docs).
/// 1: a file with only `STATE_UNSPECIFIED` lines of one character credits that character.
pub const SCAN_RULE: u32 = 1;

/// Version of the blueprint line parser. Bump when a change reads names that older scans
/// missed or cut: the next scan reads every log again once and adds only those lines.
/// 1: a name holding quotes (`Model-K2 "Mock Camo" Rifle`) is read whole; before, it was cut
/// at its first quote.
/// 2: a toast broken over several lines (no quote after the name on its first line) is read;
/// before, it was skipped.
pub const SCAN_PARSER: u32 = 2;

const LOGIN: &[u8] = b"<AccountLoginCharacterStatus_Character>";
const NOTIFY: &[u8] = b"<SHUDEvent_OnNotification>";
const BLUEPRINT: &[u8] = b"Added notification \"Received Blueprint: ";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileState {
    pub size: u64,
    pub mtime_ns: u128,
    /// After the last complete line read.
    pub offset: u64,
    pub head_len: u64,
    pub head_sha256: String,
    /// Current character at `offset` (from a `STATE_CURRENT` line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geid: Option<String>,
    /// Character lines in another state seen up to `offset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others: Option<Others>,
    /// `offset` was reached under an older [`SCAN_RULE`]: the next read starts at 0, and the
    /// bytes up to `offset` only move what that rule left unattributed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub older_rule: bool,
    /// `offset` was reached with a parser before [`SCAN_PARSER`] 1: the next read starts at 0,
    /// and the bytes up to `offset` only add the blueprint names that parser cut short.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub older_parser: bool,
    /// `offset` was reached with a parser before [`SCAN_PARSER`] 2: the next read starts at 0,
    /// and the bytes up to `offset` only add the toasts broken over several lines, which that
    /// parser skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub older_open: bool,
}

/// The character lines of a file that are not `STATE_CURRENT`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Others {
    /// One distinct character so far: its latest line.
    One(OtherLogin),
    /// Two or more distinct characters: nobody is credited.
    Many,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherLogin {
    pub geid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// The line said `STATE_UNSPECIFIED` (only that state is credited).
    pub unspecified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanState {
    pub schema: u32,
    /// [`SCAN_RULE`] the offsets were read with; missing (0) in a file an older version wrote.
    #[serde(default)]
    pub rule: u32,
    /// [`SCAN_PARSER`] the offsets were read with; missing (0) in a file an older version
    /// wrote.
    #[serde(default)]
    pub parser: u32,
    /// Keyed by path relative to the channel folder (`Game.log`, `logbackups/<name>`); a log of
    /// another channel sharing the store with `<CHANNEL>/` in front ([`store_log_files`]).
    #[serde(default)]
    pub files: BTreeMap<String, FileState>,
    /// Names the parser before [`SCAN_PARSER`] 1 cut at a quote, found by the once-only
    /// re-read and not removed yet: that waits for a scan given the build's blueprint names
    /// ([`Store::known_names`]), so a cut name that is a real blueprint of its own
    /// (`Venture Arms` of `Venture Arms "Rust Society"`) is never removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<CutName>,
}

impl Default for ScanState {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            rule: SCAN_RULE,
            parser: SCAN_PARSER,
            files: BTreeMap::new(),
            cut: Vec::new(),
        }
    }
}

/// A name the older parser stored cut at a quote, for one re-read line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutName {
    /// The character the line went to; `None`: unattributed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// [`super::normalize`] key of the cut name.
    pub key: String,
    /// The line time (the cut entry holds a log source of exactly this time).
    pub time: String,
}

/// The `state` of a character line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    Current,
    Unspecified,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Login {
        geid: String,
        account_id: Option<String>,
        name: String,
        time: Option<String>,
        state: LoginState,
    },
    Blueprint {
        /// As in the log, tags included, trailing `: ` removed.
        name: String,
        time: Option<String>,
        /// The line ended at the name, with no quote after it: a toast broken over several
        /// lines.
        open: bool,
    },
}

/// Result of parsing a buffer of complete and incomplete lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub events: Vec<Event>,
    /// Bytes up to and including the last `\n`.
    pub consumed: usize,
}

fn line_bounds(buf: &[u8], at: usize) -> (usize, Option<usize>) {
    let start = memchr::memrchr(b'\n', &buf[..at]).map_or(0, |p| p + 1);
    let end = memchr::memchr(b'\n', &buf[at..]).map(|p| at + p);
    (start, end)
}

fn line_time(line: &str) -> Option<String> {
    let rest = line.strip_prefix('<')?;
    let end = rest.find('>')?;
    (end <= 40).then(|| rest[..end].to_string())
}

fn field<'a>(line: &'a str, key: &str, stop: &str) -> Option<&'a str> {
    let at = line.find(key)? + key.len();
    let rest = &line[at..];
    let end = rest.find(stop).unwrap_or(rest.len());
    let v = rest[..end].trim();
    (!v.is_empty()).then_some(v)
}

/// The text after `<time> [Notice] <tag>` (the game may put `[SPAM <n>]` before `[Notice]`
/// on repeated lines), or `None` when the line has another shape. The markers only count at
/// this fixed position: the same text quoted inside another line (a channel name, a toast's
/// next line) is someone else's words.
fn after_tag<'a>(line: &'a str, tag: &[u8]) -> Option<&'a str> {
    let rest = line.trim_start_matches('\u{FEFF}').strip_prefix('<')?;
    let end = rest.find('>')?;
    if end > 40 {
        return None;
    }
    let mut rest = rest[end + 1..].trim_start();
    if let Some((n, after)) = rest.strip_prefix("[SPAM ").and_then(|r| r.split_once(']'))
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        rest = after.trim_start();
    }
    let rest = rest.strip_prefix("[Notice]")?;
    let rest = rest
        .trim_start()
        .strip_prefix(std::str::from_utf8(tag).ok()?)?;
    Some(rest.trim_start())
}

fn parse_login(line: &str) -> Option<Event> {
    if line.contains("nickname=\"") {
        return None;
    }
    let rest = after_tag(line, LOGIN)?.strip_prefix("Character:")?;
    let geid = field(rest, " geid ", " ")?;
    if !geid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let account_id = field(rest, " accountId ", " ")
        .filter(|a| a.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_string);
    let name = field(rest, " name ", " - state")?;
    let state = match field(rest, " - state ", " ") {
        Some("STATE_CURRENT") => LoginState::Current,
        Some("STATE_UNSPECIFIED") => LoginState::Unspecified,
        _ => LoginState::Other,
    };
    Some(Event::Login {
        geid: geid.to_string(),
        account_id,
        name: name.to_string(),
        time: line_time(line),
        state,
    })
}

/// The notification text after its opening quote: up to the `"` that is followed by
/// ` [<digits>] to queue.` (the toast id and the queue note, the end the mission parser
/// also needs), since the text itself can hold quotes (`Model-K2 "Mock Camo" Rifle`) and
/// even `" [2]`. A line without that end has another shape: up to the first quote, as
/// before [`SCAN_PARSER`] 1.
pub fn toast_text(rest: &str) -> Option<&str> {
    const QUEUE: &str = "] to queue.";
    rest.match_indices("\" [")
        .find(|&(at, _)| {
            let after = &rest[at + 3..];
            let n = after.bytes().take_while(u8::is_ascii_digit).count();
            n > 0 && after[n..].starts_with(QUEUE)
        })
        .map(|(at, _)| &rest[..at])
        .or_else(|| rest.find('"').map(|e| &rest[..e]))
}

/// A name as stored from the notification text: spaces and the trailing `:` trimmed.
fn toast_name(text: &str) -> &str {
    text.trim().trim_end_matches(':').trim()
}

/// A text with something to read: not empty, and not only quotes (`""`), which the parser
/// before [`SCAN_PARSER`] 1 read as nothing.
fn has_name(name: &str) -> bool {
    !name
        .trim_matches(|c: char| c == '"' || c == ':' || c.is_whitespace())
        .is_empty()
}

/// The name a parser before [`SCAN_PARSER`] 1 read for a blueprint line whose full name is
/// `name` (it stopped at the first quote); `None` when it read nothing or the same name.
pub fn legacy_name(name: &str) -> Option<&str> {
    let cut = toast_name(&name[..name.find('"')?]);
    (!cut.is_empty()).then_some(cut)
}

fn parse_blueprint(line: &str) -> Option<Event> {
    let needle = std::str::from_utf8(BLUEPRINT).ok()?;
    let rest = after_tag(line, NOTIFY)?.strip_prefix(needle)?;
    // No quote after the name: a toast broken over several lines, the name ends the line.
    let text = toast_text(rest);
    let name = toast_name(text.unwrap_or(rest));
    has_name(name).then(|| Event::Blueprint {
        name: name.to_string(),
        time: line_time(line),
        open: text.is_none(),
    })
}

/// Find login and blueprint events in the complete lines of `buf`.
pub fn parse(buf: &[u8]) -> Parsed {
    let consumed = memchr::memrchr(b'\n', buf).map_or(0, |p| p + 1);
    let body = &buf[..consumed];
    let mut hits: Vec<(usize, bool)> = memmem::find_iter(body, LOGIN)
        .map(|p| (p, true))
        .chain(memmem::find_iter(body, BLUEPRINT).map(|p| (p, false)))
        .collect();
    hits.sort_unstable();
    let mut events = Vec::new();
    let mut last_line = usize::MAX;
    for (at, login) in hits {
        let (start, end) = line_bounds(body, at);
        let Some(end) = end else { continue };
        if start == last_line {
            continue;
        }
        let raw = &body[start..end];
        let line = String::from_utf8_lossy(raw);
        let line = line.trim_end_matches('\r');
        let ev = if login {
            parse_login(line)
        } else {
            parse_blueprint(line)
        };
        if let Some(e) = ev {
            last_line = start;
            events.push(e);
        }
    }
    Parsed { events, consumed }
}

/// Everything the scan reads and updates for one channel.
#[derive(Debug, Clone, Default)]
pub struct Store {
    pub characters: Characters,
    /// Loaded on demand; only these are written back.
    pub sets: BTreeMap<String, OwnedSet>,
    pub unattributed: Option<OwnedSet>,
    pub scan: ScanState,
    dirty_sets: std::collections::BTreeSet<String>,
    /// Sets merged into another character: their files are removed on save.
    removed_sets: std::collections::BTreeSet<String>,
    dirty_unattributed: bool,
    dirty_characters: bool,
    dirty_scan: bool,
    /// Back the store up here before the next save writes anything (a merge or a rebuild).
    pub(crate) backup: Option<PathBuf>,
    /// A HOTFIX store an older version kept was merged in ([`super::shared::merge_into`]): its
    /// marker, written last by the next save.
    pub(crate) merged_marker: Option<(PathBuf, super::shared::Marker)>,
    /// [`super::normalize`] keys of the build's blueprint names, set by a caller that has
    /// them ([`super::catalog::names`]), only when [`Self::wants_known_names`]. With them, a
    /// scan removes the cut names in [`ScanState::cut`] that are no blueprint; without them,
    /// they wait.
    pub known_names: Option<BTreeSet<String>>,
    /// Finds the blueprints behind names another text mod wrote, set by a caller that has the
    /// build's names: a scan then ends with [`Self::resolve_names`].
    pub mod_names: Option<super::catalog::Resolver>,
}

impl Store {
    /// Cut names wait (or may come from the once-only re-read) for [`Self::known_names`].
    pub fn wants_known_names(&self) -> bool {
        self.scan.parser < SCAN_PARSER || !self.scan.cut.is_empty()
    }

    pub fn load(channel_data: &Path) -> Result<Self, String> {
        let scan: ScanState = fsutil::read_json(&super::dir(channel_data).join(SCAN_JSON))
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        Ok(Self {
            characters: super::read_characters(channel_data)?,
            scan,
            ..Self::default()
        })
    }

    pub fn set_mut(&mut self, channel_data: &Path, geid: &str) -> Result<&mut OwnedSet, String> {
        self.removed_sets.remove(geid);
        if !self.sets.contains_key(geid) {
            let s = super::load_set(channel_data, geid)?;
            self.sets.insert(geid.to_string(), s);
        }
        self.dirty_sets.insert(geid.to_string());
        Ok(self.sets.get_mut(geid).expect("inserted above"))
    }

    /// [`OwnedSet::rename_marks`] over every character; only sets that change are written.
    /// A set that does not read is left alone.
    pub fn rename_marks(
        &mut self,
        channel_data: &Path,
        name_of: &dyn Fn(&str) -> Option<String>,
    ) -> Result<usize, String> {
        let geids: Vec<String> = self.characters.characters.keys().cloned().collect();
        let mut changed = 0;
        for g in geids {
            let set = match self.sets.get(&g) {
                Some(s) => Ok(s.clone()),
                None => super::load_set(channel_data, &g),
            };
            let Ok(mut set) = set else { continue };
            let n = set.rename_marks(name_of);
            if n > 0 {
                *self.set_mut(channel_data, &g)? = set;
                changed += n;
            }
        }
        Ok(changed)
    }

    /// [`OwnedSet::resolve_names`] over every character; only sets that change are written.
    /// A set that does not read is left alone.
    pub fn resolve_names(
        &mut self,
        channel_data: &Path,
        names: &super::catalog::Resolver,
    ) -> Result<usize, String> {
        let geids: Vec<String> = self.characters.characters.keys().cloned().collect();
        let mut changed = 0;
        for g in geids {
            let set = match self.sets.get(&g) {
                Some(s) => Ok(s.clone()),
                None => super::load_set(channel_data, &g),
            };
            let Ok(mut set) = set else { continue };
            let n = set.resolve_names(names);
            if n > 0 {
                *self.set_mut(channel_data, &g)? = set;
                changed += n;
            }
        }
        Ok(changed)
    }

    /// Take a character's set out of the store; its file is removed on save.
    pub(crate) fn take_set(&mut self, channel_data: &Path, geid: &str) -> Result<OwnedSet, String> {
        let s = match self.sets.remove(geid) {
            Some(s) => s,
            None => super::load_set(channel_data, geid)?,
        };
        self.dirty_sets.remove(geid);
        self.removed_sets.insert(geid.to_string());
        Ok(s)
    }

    /// Ids whose set files the next save removes.
    pub fn removed_sets(&self) -> impl Iterator<Item = &str> {
        self.removed_sets.iter().map(String::as_str)
    }

    pub(crate) fn mark_scan(&mut self) {
        self.dirty_scan = true;
    }

    pub(crate) fn unattributed_mut(
        &mut self,
        channel_data: &Path,
    ) -> Result<&mut OwnedSet, String> {
        if self.unattributed.is_none() {
            self.unattributed = Some(super::load_unattributed(channel_data)?);
        }
        self.dirty_unattributed = true;
        Ok(self.unattributed.as_mut().expect("loaded above"))
    }

    /// A blueprint line was credited to a character: drop the unattributed entry an older
    /// read of the same line left (same name, same line time). Marks the set dirty only when
    /// something went. Returns true when it did.
    pub(crate) fn claim_unattributed(
        &mut self,
        channel_data: &Path,
        raw_name: &str,
        time: Option<&str>,
    ) -> Result<bool, String> {
        let Some(time) = time else { return Ok(false) };
        if self.unattributed.is_none() {
            self.unattributed = Some(super::load_unattributed(channel_data)?);
        }
        let set = self.unattributed.as_mut().expect("loaded above");
        let key = super::normalize(raw_name);
        let Some(e) = set.entries.get_mut(&key) else {
            return Ok(false);
        };
        let before = e.sources.len();
        e.sources
            .retain(|s| !(s.kind == SOURCE_LOG && s.time.as_deref() == Some(time)));
        if e.sources.len() == before {
            return Ok(false);
        }
        if e.sources.is_empty() {
            set.entries.remove(&key);
        }
        self.dirty_unattributed = true;
        Ok(true)
    }

    pub fn mark_characters(&mut self) {
        self.dirty_characters = true;
    }

    /// Write what changed. Merged-away sets are removed last, after the set they were merged
    /// into is written.
    pub fn save(&self, channel_data: &Path) -> Result<(), String> {
        let dirty = !self.dirty_sets.is_empty()
            || !self.removed_sets.is_empty()
            || self.dirty_unattributed
            || self.dirty_characters
            || self.dirty_scan
            || self.merged_marker.is_some();
        if dirty && let Some(b) = &self.backup {
            super::repair::backup(channel_data, b)?;
            if b.to_string_lossy().contains("-hotfix-merge") {
                super::shared::prune_merge_backups(channel_data);
            }
        }
        // An empty set that has no file yet is not written (a character with no blueprints
        // needs none).
        let needed = |s: &OwnedSet, p: Result<PathBuf, String>| -> Result<bool, String> {
            Ok(!s.entries.is_empty() || s.reset_at.is_some() || p?.exists())
        };
        for g in &self.dirty_sets {
            if let Some(s) = self.sets.get(g)
                && needed(s, super::set_path(channel_data, g))?
            {
                super::save_set(channel_data, s)?;
            }
        }
        if self.dirty_unattributed
            && let Some(u) = &self.unattributed
            && needed(
                u,
                Ok(super::dir(channel_data).join(super::UNATTRIBUTED_JSON)),
            )?
        {
            super::save_set(channel_data, u)?;
        }
        if self.dirty_characters {
            super::save_characters(channel_data, &self.characters)?;
        }
        // Also when nothing else changed: a setting saved before a merge still names the old id.
        super::repair::follow_aliases_in_setting(channel_data, &self.characters)?;
        if self.dirty_scan {
            fsutil::write_json(&super::dir(channel_data).join(SCAN_JSON), &self.scan)
                .map_err(|e| e.to_string())?;
        }
        for g in &self.removed_sets {
            let p = super::set_path(channel_data, g)?;
            match std::fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", p.display())),
            }
        }
        // Last: a save stopped before here merges the old HOTFIX store again next time, which
        // changes nothing it already took.
        // Its copy in this store first, then the one beside the old files.
        if let Some((p, m)) = &self.merged_marker {
            let copy = super::dir(channel_data).join(super::shared::MARKER_COPY);
            for p in [&copy, p] {
                fsutil::write_json(p, m).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScanReport {
    pub files: usize,
    pub files_read: usize,
    pub bytes_read: u64,
    pub logins: usize,
    /// New (character geid or `None` for unattributed, display name).
    pub new_blueprints: Vec<(Option<String>, String)>,
    /// Blueprint lines seen (including ones already known).
    pub blueprint_lines: usize,
    /// Character of the newest login line read in this scan.
    pub last_character: Option<String>,
    pub warnings: Vec<String>,
    /// Log files that could not be read (an error, or more new bytes than [`MAX_READ`]):
    /// whatever they hold is missing from this scan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
    /// Stopped early because the deadline passed; the rest is read next time.
    pub out_of_time: bool,
    /// "Import blueprints from Game.log" is off (`[sync] import_game_log`): no log was
    /// opened.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    /// Characters merged into another one after this scan (same account, new geid).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<super::repair::Merge>,
    /// Characters that share a name but not an account: kept apart, listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same_name: Vec<Vec<String>>,
    /// The one-time repair of an older store ran before this scan ([`super::repair::ensure`]).
    /// Set even when the import is off: the caller saves the store when it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repaired: Option<super::repair::Repaired>,
    /// The HOTFIX store an older version kept was merged into LIVE's before this scan
    /// ([`super::shared::merge_into`]). Set even when the import is off: the caller saves the
    /// store when it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotfix_merge: Option<super::shared::HotfixMerge>,
    /// A log recorded under an older [`SCAN_RULE`] was read again from the start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reread: bool,
    /// Entries this scan moved out of the unattributed set to a character that holds them
    /// (a line refused by the character's reset stays unattributed and is not counted).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub claimed: usize,
    /// A log recorded with an older [`SCAN_PARSER`] was read again from the start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reparsed: bool,
    /// Blueprint names that re-read added whole (an older parser had cut them at a quote).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub backfilled: usize,
    /// Cut names the older parser had stored, removed now that the whole name is held.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped_cut: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Log files of a channel: `logbackups/*.log` (oldest first), then `Game.log`.
pub fn log_files(channel_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Ok(r) = resolve_ci(channel_dir, &["logbackups"])
        && let Ok(rd) = std::fs::read_dir(&r.path)
    {
        let dir_name = r
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "logbackups".into());
        let mut v: Vec<(std::time::SystemTime, String, PathBuf)> = rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let ok = Path::new(&name)
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("log"));
                let mtime = e.metadata().ok()?.modified().ok()?;
                ok.then(|| (mtime, format!("{dir_name}/{name}"), e.path()))
            })
            .collect();
        v.sort();
        out.extend(v.into_iter().map(|(_, rel, p)| (rel, p)));
    }
    if let Ok(r) = resolve_ci(channel_dir, &["Game.log"])
        && r.path.is_file()
    {
        let rel = r
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Game.log".into());
        out.push((rel, r.path));
    }
    out
}

fn head_hash(f: &mut std::fs::File, len: u64) -> std::io::Result<String> {
    let mut buf = Vec::with_capacity(len as usize);
    f.seek(SeekFrom::Start(0))?;
    f.by_ref().take(len).read_to_end(&mut buf)?;
    if (buf.len() as u64) < len {
        return Ok(String::new());
    }
    Ok(fsutil::sha256_hex(&buf))
}

/// [`scan`] when the Game.log import is on (`[sync] import_game_log`, read from
/// `config.toml` by the caller); off, no log file is listed or opened and `store` is left as
/// it is.
pub fn scan_if(
    import_game_log: bool,
    channel_dir: &Path,
    channel_data: &Path,
    store: &mut Store,
    deadline: Option<Instant>,
) -> ScanReport {
    if !import_game_log {
        let mut rep = ScanReport {
            disabled: true,
            ..ScanReport::default()
        };
        match super::repair::ensure(channel_data, store) {
            Ok(r) => rep.repaired = r,
            Err(e) => rep
                .warnings
                .push(format!("repairing the blueprint store: {e}")),
        }
        merge_hotfix(channel_data, store, &mut rep);
        return rep;
    }
    scan(channel_dir, channel_data, store, deadline)
}

/// [`super::shared::merge_into`], reported in `rep`.
fn merge_hotfix(channel_data: &Path, store: &mut Store, rep: &mut ScanReport) {
    match super::shared::merge_into(channel_data, store) {
        Ok(Some(m)) => rep.hotfix_merge = Some(m),
        Ok(None) => rep.hotfix_merge = super::shared::take_unannounced(channel_data, store),
        Err(e) => rep.warnings.push(e),
    }
}

/// The log files whose blueprints go to this channel's store ([`super::store_channels`]): the
/// channel's own, and for LIVE or HOTFIX the other one's from the folder beside it in the
/// install. Files of a channel other than the store's own are keyed `<CHANNEL>/<file>`.
pub fn store_log_files(channel_dir: &Path) -> Vec<(String, PathBuf)> {
    let Some(name) = channel_dir.file_name().and_then(|n| n.to_str()) else {
        return log_files(channel_dir);
    };
    let channels = super::store_channels(name);
    if channels.len() < 2 {
        return log_files(channel_dir);
    }
    let parent = channel_dir.parent().unwrap_or(Path::new(""));
    let mut out = Vec::new();
    for (i, ch) in channels.iter().enumerate() {
        let dir = if ch.eq_ignore_ascii_case(name) {
            channel_dir.to_path_buf()
        } else {
            match resolve_ci(parent, &[ch.as_str()]) {
                Ok(r) if r.path.is_dir() => r.path,
                _ => continue,
            }
        };
        let prefix = if i == 0 {
            String::new()
        } else {
            format!("{ch}/")
        };
        out.extend(
            log_files(&dir)
                .into_iter()
                .map(|(rel, p)| (format!("{prefix}{rel}"), p)),
        );
    }
    out
}

/// Scan one channel's logs into `store`, with the logs of every channel sharing its store
/// ([`store_log_files`]). Stops between files once `deadline` passes.
pub fn scan(
    channel_dir: &Path,
    channel_data: &Path,
    store: &mut Store,
    deadline: Option<Instant>,
) -> ScanReport {
    let mut rep = ScanReport::default();
    match super::repair::ensure(channel_data, store) {
        Ok(r) => rep.repaired = r,
        Err(e) => rep
            .warnings
            .push(format!("repairing the blueprint store: {e}")),
    }
    merge_hotfix(channel_data, store, &mut rep);
    let mut old = std::mem::take(&mut store.scan.files);
    if store.scan.rule < SCAN_RULE {
        // Read every log again once under the current rule (see the module docs). Each record
        // is kept and marked, so a deadline that stops this early leaves the rest marked for
        // the next scan instead of reading them as unseen files.
        if !old.is_empty() && store.backup.is_none() {
            store.backup = Some(super::repair::backup_dir(
                channel_data,
                &format!("rule-{SCAN_RULE}"),
            ));
        }
        for s in old.values_mut() {
            s.older_rule = true;
        }
        store.scan.rule = SCAN_RULE;
        store.dirty_scan = true;
    }
    if store.scan.parser < SCAN_PARSER {
        // Same once-only pass for names an older parser cut short: only those lines are added.
        if !old.is_empty() && store.backup.is_none() {
            store.backup = Some(super::repair::backup_dir(
                channel_data,
                &format!("parser-{SCAN_PARSER}"),
            ));
        }
        let cut_names = store.scan.parser < 1;
        for s in old.values_mut() {
            s.older_parser |= cut_names;
            s.older_open = true;
        }
        store.scan.parser = SCAN_PARSER;
        store.dirty_scan = true;
    }
    let mut new_files = BTreeMap::new();
    let mut newest_login: Option<(Option<String>, String)> = None;
    let mut claims: Vec<Claim> = Vec::new();
    let mut cut = CutNames::default();
    let files = store_log_files(channel_dir);
    rep.files = files.len();
    let mut stopped = false;
    for (rel, path) in files {
        if stopped || deadline.is_some_and(|d| Instant::now() >= d) {
            stopped = true;
            if let Some(s) = old.get(&rel) {
                new_files.insert(rel, s.clone());
            }
            continue;
        }
        match scan_file(
            &rel,
            &path,
            &old,
            channel_data,
            store,
            &mut rep,
            &mut newest_login,
            &mut claims,
            &mut cut,
        ) {
            Ok(Some(st)) => {
                new_files.insert(rel, st);
            }
            Ok(None) => {}
            Err(e) => {
                rep.warnings.push(format!("{rel}: {e}"));
                rep.unread.push(rel.clone());
                if let Some(s) = old.get(&rel) {
                    new_files.insert(rel, s.clone());
                }
            }
        }
    }
    rep.out_of_time = stopped;
    if new_files != old {
        store.dirty_scan = true;
    }
    store.scan.files = new_files;
    match super::repair::consolidate(channel_data, store) {
        Ok(c) => {
            rep.merged = c.merged;
            rep.same_name = c.same_name;
        }
        Err(e) => rep.warnings.push(format!("merging characters: {e}")),
    }
    // After the merge: a line given to a geid that was merged into a reset character can be
    // dropped by that reset, and then it was not credited.
    for c in claims {
        match settle_claim(channel_data, store, &c) {
            Ok(true) => rep.claimed += 1,
            Ok(false) => {}
            Err(e) => rep.warnings.push(format!("crediting {}: {e}", c.name)),
        }
    }
    note_cut_names(store, cut);
    if let Some(known) = store.known_names.take() {
        let pending = std::mem::take(&mut store.scan.cut);
        match drop_cut_names(channel_data, store, &pending, &known) {
            Ok(d) => {
                rep.dropped_cut = d;
                if !pending.is_empty() {
                    store.dirty_scan = true;
                }
            }
            Err(e) => {
                rep.warnings.push(format!("removing cut names: {e}"));
                store.scan.cut = pending;
            }
        }
        store.known_names = Some(known);
    }
    if let Some(names) = store.mod_names.take() {
        if let Err(e) = store.resolve_names(channel_data, &names) {
            rep.warnings.push(format!("matching blueprint names: {e}"));
        }
        store.mod_names = Some(names);
    }
    for (g, _) in &mut rep.new_blueprints {
        if let Some(x) = g {
            *x = store.characters.canonical(x);
        }
    }
    rep.last_character = newest_login.map(|(_, g)| store.characters.canonical(&g));
    rep
}

/// A blueprint line credited to a character in this scan; it may match an entry an older read
/// left unattributed.
struct Claim {
    owner: String,
    name: String,
    time: String,
}

/// Drop the unattributed entry of a credited line once the line is really held: the owner's
/// set (after merges) has the name and its reset does not refuse the line. Otherwise the
/// unattributed entry stays as it is. Returns true when an entry went.
fn settle_claim(channel_data: &Path, store: &mut Store, c: &Claim) -> Result<bool, String> {
    let owner = store.characters.canonical(&c.owner);
    let set = match store.sets.get(&owner) {
        Some(s) => s,
        None => store.set_mut(channel_data, &owner)?,
    };
    let held =
        set.entries.contains_key(&super::normalize(&c.name)) && !set.before_reset(Some(&c.time));
    if !held {
        return Ok(false);
    }
    store.claim_unattributed(channel_data, &c.name, Some(&c.time))
}

/// What the once-only re-read for an older [`SCAN_PARSER`] found about cut names.
#[derive(Debug, Default)]
struct CutNames {
    /// Per re-read line whose name holds a quote: the owner it went to (`None`: unattributed),
    /// the key of the name the older parser read instead, and the line time.
    cut: Vec<(Option<String>, String, String)>,
    /// Keys of names without a quote read in this scan: a cut name equal to one of them is
    /// also a real name of its own and stays.
    whole: BTreeSet<String>,
}

/// A stored entry that only the older parser's cut read of a line made: a log source of that
/// very line time and nothing else (no import, not a favourite).
fn only_cut_line(e: &super::OwnedEntry, time: &str) -> bool {
    !e.favorite
        && !e.sources.is_empty()
        && e.sources
            .iter()
            .all(|s| s.kind == SOURCE_LOG && s.time.as_deref() == Some(time))
}

/// Keep this scan's cut names in [`ScanState::cut`] until a scan has the blueprint names. A
/// name also read whole on a line of its own (no quote) in this scan is a real name: it is
/// not noted, and one noted before is forgotten.
fn note_cut_names(store: &mut Store, cut: CutNames) {
    let before = store.scan.cut.clone();
    for (owner, key, time) in cut.cut {
        let c = CutName { owner, key, time };
        if !cut.whole.contains(&c.key) && !store.scan.cut.contains(&c) {
            store.scan.cut.push(c);
        }
    }
    store.scan.cut.retain(|c| !cut.whole.contains(&c.key));
    if store.scan.cut != before {
        store.dirty_scan = true;
    }
}

/// Remove the cut names the older parser stored for the lines re-read whole: from the owner's
/// set (a forgotten character is left alone) and from the unattributed set (an older rule may
/// have left the line there). A cut name that is a blueprint of this build (`known`) stays:
/// the entry may hold a real line of that name too, since an entry keeps only the earliest
/// time per source kind, and its log may be gone. Returns the names removed.
fn drop_cut_names(
    channel_data: &Path,
    store: &mut Store,
    pending: &[CutName],
    known: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for CutName { owner, key, time } in pending {
        if known.contains(key) {
            continue;
        }
        let owner = owner.as_deref().map(|g| store.characters.canonical(g));
        for target in [owner, None] {
            let set = match &target {
                Some(g) if store.characters.characters.contains_key(g) => {
                    store.set_mut(channel_data, g)?
                }
                Some(_) => continue,
                None => store.unattributed_mut(channel_data)?,
            };
            if set.entries.get(key).is_some_and(|e| only_cut_line(e, time))
                && let Some(e) = set.entries.remove(key)
            {
                out.push(e.name);
            }
        }
    }
    Ok(out)
}

/// An unattributed entry an older read left for this line (same name, same line time).
fn unattributed_has(
    channel_data: &Path,
    store: &mut Store,
    raw_name: &str,
    time: Option<&str>,
) -> Result<bool, String> {
    let Some(time) = time else { return Ok(false) };
    if store.unattributed.is_none() {
        store.unattributed = Some(super::load_unattributed(channel_data)?);
    }
    let set = store.unattributed.as_ref().expect("loaded above");
    Ok(set
        .entries
        .get(&super::normalize(raw_name))
        .is_some_and(|e| {
            e.sources
                .iter()
                .any(|s| s.kind == SOURCE_LOG && s.time.as_deref() == Some(time))
        }))
}

#[allow(clippy::too_many_arguments)]
fn scan_file(
    rel: &str,
    path: &Path,
    old: &BTreeMap<String, FileState>,
    channel_data: &Path,
    store: &mut Store,
    rep: &mut ScanReport,
    newest_login: &mut Option<(Option<String>, String)>,
    claims: &mut Vec<Claim>,
    cut: &mut CutNames,
) -> std::io::Result<Option<FileState>> {
    let mut f = std::fs::File::open(path)?;
    let meta = f.metadata()?;
    let size = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    // Continue where this file, or the file it was renamed from, stopped.
    let mut resume: Option<&FileState> = None;
    if let Some(s) = old.get(rel)
        && s.offset <= size
        && s.head_len <= size
        && head_hash(&mut f, s.head_len)? == s.head_sha256
    {
        if s.size == size
            && s.mtime_ns == mtime_ns
            && !s.older_rule
            && !s.older_parser
            && !s.older_open
        {
            return Ok(Some(s.clone()));
        }
        resume = Some(s);
    }
    if resume.is_none() {
        let mut lens: Vec<u64> = old.values().map(|s| s.head_len).collect();
        lens.sort_unstable();
        lens.dedup();
        'find: for len in lens.into_iter().filter(|l| *l > 0 && *l <= size) {
            let h = head_hash(&mut f, len)?;
            for s in old.values() {
                if s.head_len == len && s.head_sha256 == h && s.offset <= size {
                    resume = Some(s);
                    break 'find;
                }
            }
        }
    }
    // A record from an older rule is read again from the start. Up to its offset (`old_until`)
    // the older read already recorded the characters and the blueprints: a line there only
    // moves what that rule left unattributed, so a character the user forgot since does not
    // come back and nothing is added twice. A record from an older parser is read again the
    // same way; up to its offset a line only adds a name that parser cut at a quote or, for a
    // parser before 2, a toast broken over several lines.
    let (start, mut geid, mut others, old_until) = match resume {
        Some(s) if s.older_rule || s.older_parser || s.older_open => (0, None, None, s.offset),
        Some(s) => (
            s.offset,
            s.geid.as_deref().map(|g| store.characters.canonical(g)),
            s.others.clone(),
            0,
        ),
        None => (0, None, None, 0),
    };
    let older_rule = resume.is_some_and(|s| s.older_rule);
    let older_parser = resume.is_some_and(|s| s.older_parser);
    let older_open = resume.is_some_and(|s| s.older_open);
    // The character `others` credits, once recorded in this call.
    let mut adopted: Option<String> = None;
    let want = size - start;
    if want > MAX_READ {
        rep.warnings.push(format!(
            "{rel}: {want} new bytes, more than the {MAX_READ} byte limit; skipped"
        ));
        rep.unread.push(rel.to_string());
        return Ok(resume.cloned());
    }
    let mut buf = Vec::with_capacity(want as usize);
    f.seek(SeekFrom::Start(start))?;
    f.by_ref().take(want).read_to_end(&mut buf)?;
    rep.files_read += 1;
    rep.bytes_read += buf.len() as u64;
    if old_until > 0 {
        rep.reread |= older_rule;
        rep.reparsed |= older_parser || older_open;
    }
    // `old_until` is an offset a scan stored: the end of a complete line.
    let before = parse(&buf[..(old_until as usize).min(buf.len())]);
    let after = parse(&buf[before.consumed..]);
    let consumed = before.consumed + after.consumed;
    let reread_len = before.events.len();
    let events: Vec<Event> = before.events.into_iter().chain(after.events).collect();
    // The `STATE_CURRENT` lines of this read: one of another character after a line shows the
    // file was not one character's session.
    let currents: Vec<(usize, String)> = events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e {
            Event::Login {
                geid,
                state: LoginState::Current,
                ..
            } => super::clean_id(geid).map(|g| (i, store.characters.canonical(&g))),
            _ => None,
        })
        .collect();
    for (i, ev) in events.into_iter().enumerate() {
        let reread = i < reread_len;
        match ev {
            Event::Login {
                geid: g,
                account_id,
                name,
                time,
                state: LoginState::Current,
            } => {
                if reread {
                    // Recorded by the older read (or forgotten by the user since): not again.
                    if let Some(g) = super::clean_id(&g) {
                        geid = Some(store.characters.canonical(&g));
                    }
                } else if let Some(g) =
                    record_login(store, rep, newest_login, &g, account_id, &name, time)
                {
                    geid = Some(g);
                }
            }
            Event::Login {
                geid: g,
                account_id,
                name,
                time,
                state,
            } => {
                let Some(g) = super::clean_id(&g) else {
                    continue;
                };
                let line = OtherLogin {
                    geid: g,
                    account_id,
                    name,
                    time,
                    unspecified: state == LoginState::Unspecified,
                };
                let chars = &store.characters;
                others = Some(match others.take() {
                    None => Others::One(line),
                    Some(Others::One(prev))
                        if chars.canonical(&prev.geid) == chars.canonical(&line.geid) =>
                    {
                        Others::One(line)
                    }
                    Some(_) => Others::Many,
                });
                adopted = None;
            }
            Event::Blueprint { name, time, open } => {
                rep.blueprint_lines += 1;
                // The one UNSPECIFIED character this line may go to.
                let candidate = match (&geid, &others) {
                    (None, Some(Others::One(o))) if o.unspecified => {
                        let me = store.characters.canonical(&o.geid);
                        let other_later = currents.iter().any(|(j, g)| *j > i && *g != me);
                        (!other_later).then(|| o.clone())
                    }
                    _ => None,
                };
                // An older parser cut this name at its first quote: that read stored the cut
                // name (or nothing), never this one. A parser before 2 skipped a toast broken
                // over several lines.
                if reread && ((older_parser && name.contains('"')) || (older_open && open)) {
                    backfill_line(
                        rel,
                        channel_data,
                        store,
                        rep,
                        newest_login,
                        cut,
                        Backfill {
                            geid: geid.as_deref(),
                            candidate: candidate.as_ref(),
                            adopted: &mut adopted,
                            older_rule,
                        },
                        name,
                        time,
                    )
                    .map_err(std::io::Error::other)?;
                    continue;
                }
                if !name.contains('"') {
                    cut.whole.insert(super::normalize(&name));
                }
                if reread
                    && (!older_rule
                        || candidate.is_none()
                        || !unattributed_has(channel_data, store, &name, time.as_deref())
                            .map_err(std::io::Error::other)?)
                {
                    // The older read gave this line where it belongs under this rule too.
                    continue;
                }
                let owner = match (&geid, candidate) {
                    (Some(g), _) => Some(g.clone()),
                    (None, Some(o)) => {
                        if adopted.is_none() {
                            adopted = record_login(
                                store,
                                rep,
                                newest_login,
                                &o.geid,
                                o.account_id.clone(),
                                &o.name,
                                o.time.clone(),
                            );
                        }
                        adopted.clone()
                    }
                    (None, None) => None,
                };
                let line_time = time.clone();
                let src = Source {
                    kind: SOURCE_LOG.into(),
                    time,
                    marked: None,
                    file: Some(rel.to_string()),
                };
                let set = match &owner {
                    Some(g) => store.set_mut(channel_data, g),
                    None => store.unattributed_mut(channel_data),
                }
                .map_err(std::io::Error::other)?;
                if set.add(&name, src) {
                    rep.new_blueprints
                        .push((owner.clone(), super::strip_tags(&name).to_string()));
                }
                if let (Some(owner), Some(time)) = (owner, line_time)
                    && unattributed_has(channel_data, store, &name, Some(&time))
                        .map_err(std::io::Error::other)?
                {
                    claims.push(Claim { owner, name, time });
                }
            }
        }
    }
    let head_len = size.min(HEAD_LEN);
    Ok(Some(FileState {
        size,
        mtime_ns,
        offset: start + consumed as u64,
        head_len,
        head_sha256: head_hash(&mut f, head_len)?,
        geid,
        others,
        older_rule: false,
        older_parser: false,
        older_open: false,
    }))
}

/// Where a re-read line stands in its file.
struct Backfill<'a> {
    /// The `STATE_CURRENT` character at the line.
    geid: Option<&'a str>,
    /// The one UNSPECIFIED character the line may go to.
    candidate: Option<&'a OtherLogin>,
    /// The character `candidate` credits, once recorded in this read.
    adopted: &'a mut Option<String>,
    /// The file was also read under an older [`SCAN_RULE`].
    older_rule: bool,
}

/// A re-read line (up to the old offset of a log an older [`SCAN_PARSER`] read) whose name
/// holds a quote: add the whole name where the attribution rules put it. A character the user
/// forgot since stays forgotten (the line is skipped); a reset refuses an older line as on any
/// scan. The cut name the older read stored is noted for [`drop_cut_names`].
#[allow(clippy::too_many_arguments)]
fn backfill_line(
    rel: &str,
    channel_data: &Path,
    store: &mut Store,
    rep: &mut ScanReport,
    newest_login: &mut Option<(Option<String>, String)>,
    cut: &mut CutNames,
    at: Backfill<'_>,
    name: String,
    time: Option<String>,
) -> Result<(), String> {
    let known = |store: &Store, g: &str| store.characters.characters.contains_key(g);
    let owner = match (at.geid, at.candidate) {
        (Some(g), _) if known(store, g) => Some(g.to_string()),
        (Some(_), _) => return Ok(()),
        (None, Some(o)) => {
            let me = store.characters.canonical(&o.geid);
            if known(store, &me) {
                Some(me)
            } else if at.adopted.is_some() {
                at.adopted.clone()
            } else if at.older_rule
                && let Some(l) = legacy_name(&name)
                && unattributed_has(channel_data, store, l, time.as_deref())?
            {
                // The older rule left the cut name unattributed: the character was never
                // recorded, not forgotten. Credit it as that rule's re-read does.
                *at.adopted = record_login(
                    store,
                    rep,
                    newest_login,
                    &o.geid,
                    o.account_id.clone(),
                    &o.name,
                    o.time.clone(),
                );
                match at.adopted.clone() {
                    Some(g) => Some(g),
                    None => return Ok(()),
                }
            } else {
                return Ok(());
            }
        }
        (None, None) => None,
    };
    if let (Some(l), Some(t)) = (legacy_name(&name), &time) {
        cut.cut
            .push((owner.clone(), super::normalize(l), t.clone()));
    }
    let src = Source {
        kind: SOURCE_LOG.into(),
        time,
        marked: None,
        file: Some(rel.to_string()),
    };
    let set = match &owner {
        Some(g) => store.set_mut(channel_data, g)?,
        None => store.unattributed_mut(channel_data)?,
    };
    if set.add(&name, src) {
        rep.backfilled += 1;
        rep.new_blueprints
            .push((owner, super::strip_tags(&name).to_string()));
    }
    Ok(())
}

/// Record a character line in `characters.json`; returns the id it counts for.
fn record_login(
    store: &mut Store,
    rep: &mut ScanReport,
    newest_login: &mut Option<(Option<String>, String)>,
    geid: &str,
    account_id: Option<String>,
    name: &str,
    time: Option<String>,
) -> Option<String> {
    let g = store
        .characters
        .seen(geid, account_id.as_deref(), name, time.as_deref())?;
    rep.logins += 1;
    store.mark_characters();
    if newest_login
        .as_ref()
        .is_none_or(|(t, _)| time.as_ref().is_some_and(|nt| Some(nt) >= t.as_ref()))
    {
        *newest_login = Some((time, g.clone()));
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    const L1: &str = "<2026-01-02T03:04:05.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name Test_Pilot - state STATE_CURRENT [Team_GameServices][Login]\n";
    const L2: &str = "<2026-01-02T05:00:00.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 2002 - accountId 77 - name Alt_Pilot - state STATE_CURRENT [Team_GameServices][Login]\n";
    fn bp(t: &str, name: &str) -> String {
        format!(
            "<{t}> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [62] to queue. New queue size: 3, MissionId: [0] [Team_CoreGameplayFeatures][Missions][Comms]\n<{t}>    \"Received Blueprint: {name}: \" [62]\n<{t}> [Notice] <UpdateNotificationItem> Notification \"Received Blueprint: {name}: \" [62], Action: Next [Team]\n"
        )
    }

    #[test]
    fn parse_events_and_ignores() {
        let text = format!(
            "{}<2026-01-02T03:05:00.000Z> nickname=\"Other\" playerGEID=999 <AccountLoginCharacterStatus_Character> geid 5 - name X - state STATE_CURRENT\n<t> <AccountLoginCharacterStatus_Character> Character: geid 3003 - accountId 1 - name Ghost - state STATE_UNSPECIFIED\n{L1}{}partial line \"Received Blueprint: Cut",
            bp("2026-01-02T03:00:00.000Z", "[H] Early Helmet"),
            bp(
                "2026-01-02T03:06:00.000Z",
                "Tailwind Flight Suit Raider Camo"
            ),
        );
        let p = parse(text.as_bytes());
        assert_eq!(p.consumed, text.rfind('\n').unwrap() + 1);
        assert_eq!(
            p.events,
            vec![
                Event::Blueprint {
                    name: "[H] Early Helmet".into(),
                    time: Some("2026-01-02T03:00:00.000Z".into()),
                    open: false,
                },
                Event::Login {
                    geid: "1001".into(),
                    account_id: Some("77".into()),
                    name: "Test_Pilot".into(),
                    time: Some("2026-01-02T03:04:05.000Z".into()),
                    state: LoginState::Current,
                },
                Event::Blueprint {
                    name: "Tailwind Flight Suit Raider Camo".into(),
                    time: Some("2026-01-02T03:06:00.000Z".into()),
                    open: false,
                },
            ]
        );
    }

    fn bp_names(text: &str) -> Vec<String> {
        parse(text.as_bytes())
            .events
            .into_iter()
            .filter_map(|e| match e {
                Event::Blueprint { name, .. } => Some(name),
                Event::Login { .. } => None,
            })
            .collect()
    }

    /// The game writes some names with quotes inside (`Model-K2 "Dire Camo" Rifle` shape):
    /// the name ends at the quote before the toast id, not at its first quote.
    #[test]
    fn names_with_quotes_are_read_whole() {
        let t = "2026-01-02T03:00:00.000Z";
        let one = |name: &str| bp_names(&bp(t, name));
        assert_eq!(
            one("Mock-K9 \"Test Camo\" Rifle"),
            ["Mock-K9 \"Test Camo\" Rifle"]
        );
        assert_eq!(
            one("Mockbow \"Night Owl\" LMG"),
            ["Mockbow \"Night Owl\" LMG"]
        );
        assert_eq!(
            one("Mock: Edition \"Red\" Rifle"),
            ["Mock: Edition \"Red\" Rifle"]
        );
        assert_eq!(
            one("Mock Rifle \"Red\""),
            ["Mock Rifle \"Red\""],
            "ends with a quote"
        );
        assert_eq!(one("Mock \"A\" [x] Rifle"), ["Mock \"A\" [x] Rifle"]);
        // A toast id inside the name: only the one followed by `to queue.` ends it.
        assert_eq!(one("Mock \"A\" [2] Rifle"), ["Mock \"A\" [2] Rifle"]);
        // Only quotes: nothing to read, as the parser before SCAN_PARSER 1 read nothing.
        assert!(one("\"\"").is_empty());
        assert!(one(" \" \" ").is_empty());
        assert_eq!(one("\"Quoted\" Start"), ["\"Quoted\" Start"]);
        // Extra spaces before the colon, and a name ending with a quote and no colon.
        let head = format!("<{t}> [Notice] <SHUDEvent_OnNotification> Added notification ");
        let text = format!(
            "{head}\"Received Blueprint: Mock Compensator1  : \" [97] to queue. New queue size: 2, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_X][Missions][Comms]\r\n\
             {head}\"Received Blueprint: Mock Rifle \"Blue\"\" [98] to queue.\r\n"
        );
        assert_eq!(
            bp_names(&text),
            ["Mock Compensator1", "Mock Rifle \"Blue\""]
        );
        // CRLF lines.
        assert_eq!(
            bp_names(&bp(t, "Mock-K9 \"Test Camo\" Rifle").replace('\n', "\r\n")),
            ["Mock-K9 \"Test Camo\" Rifle"]
        );
        // A line still being written: not read, as before.
        let cut = format!("{head}\"Received Blueprint: Mock-K9 \"Test Camo\" Rifle: \" [2");
        let p = parse(cut.as_bytes());
        assert!(p.events.is_empty() && p.consumed == 0);
        let cut =
            format!("{head}\"Received Blueprint: Mock-K9 \"Test Camo\" Rifle: \" [231] to queue.");
        assert!(parse(cut.as_bytes()).events.is_empty());
        // No toast id after the text (another shape): up to the first quote, as before.
        assert_eq!(
            bp_names(&format!("{head}\"Received Blueprint: Old Shape: \" done\n")),
            ["Old Shape"]
        );
        assert_eq!(
            bp_names(&format!(
                "{head}\"Received Blueprint: Mock \"X\" Rifle: \" [id]\n"
            )),
            ["Mock"]
        );
        // What the parser before SCAN_PARSER 1 read.
        assert_eq!(legacy_name("Mock-K9 \"Test Camo\" Rifle"), Some("Mock-K9"));
        assert_eq!(legacy_name("Mock: \"Red\" Rifle"), Some("Mock"));
        assert_eq!(legacy_name("\"Quoted\" Start"), None);
        assert_eq!(legacy_name("Plain"), None);
        // The whole name matches a record written with curly quotes or double spaces.
        assert_eq!(
            crate::blueprints::normalize("Mock-K9 \u{201C}Test Camo\u{201D}  Rifle"),
            crate::blueprints::normalize("Mock-K9 \"Test Camo\" Rifle")
        );
    }

    #[test]
    fn markers_quoted_inside_other_lines_are_ignored() {
        let fake_bp = "Added notification \"Received Blueprint: Forged Rifle: \"";
        let fake_login = "<AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 6666 - accountId 1 - name Evil_Pilot - state STATE_CURRENT";
        let t = "<2026-01-02T03:07:00.000Z>";
        let text = format!(
            "{L1}\
             {t} [Notice] <SHUDEvent_OnNotification> Added notification \"You have joined channel 'Ship : {fake_bp}'.: \" [5] to queue.\n\
             {t} TestPilot_X has joined the channel '{fake_bp}'.: \" [5] to queue.\n\
             {t} [Notice] <Voice> Joined channel=\"{fake_bp}\" id 5\n\
             {t} [Notice] <SHUDEvent_OnNotification> Added notification \"TestPilot_X has joined the channel '{fake_login}'.: \" [6]\n\
             {t} TestPilot_X has joined '{fake_login}'.\n\
             {t} [Notice] <Voice> channel=\"{fake_login}\"\n\
             {}",
            bp("2026-01-02T03:08:00.000Z", "Real Helmet"),
        );
        let p = parse(text.as_bytes());
        let names: Vec<_> = p
            .events
            .iter()
            .map(|e| match e {
                Event::Login { name, .. } | Event::Blueprint { name, .. } => name.as_str(),
            })
            .collect();
        assert_eq!(names, ["Test_Pilot", "Real Helmet"]);
    }

    #[test]
    fn anchored_markers_allow_extra_whitespace() {
        let text = "<2026-01-02T03:04:05.000Z>  [Notice]\t<AccountLoginCharacterStatus_Character>  Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name Test_Pilot - state STATE_CURRENT\r\n<2026-01-02T03:05:00.000Z>  [Notice]  <SHUDEvent_OnNotification>  Added notification \"Received Blueprint: Arms One: \" [1]\r\n";
        let p = parse(text.as_bytes());
        assert_eq!(p.events.len(), 2, "{:?}", p.events);
    }

    #[test]
    fn spam_throttled_lines_still_count() {
        for spam in ["[SPAM 3]", "[SPAM 3] "] {
            let text = format!(
                "<2026-01-02T03:04:05.000Z> {spam}[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 77 - name Test_Pilot - state STATE_CURRENT\n\
                 <2026-01-02T03:05:00.000Z> {spam}[Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: Arms One: \" [1] to queue.\n\
                 <2026-01-02T03:06:00.000Z> [SPAM x] [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: Not Digits: \" [1] to queue.\n"
            );
            let names: Vec<_> = parse(text.as_bytes())
                .events
                .into_iter()
                .map(|e| match e {
                    Event::Login { name, .. } | Event::Blueprint { name, .. } => name,
                })
                .collect();
            assert_eq!(names, ["Test_Pilot", "Arms One"], "{spam}");
        }
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let ch = d.path().join("LIVE");
        std::fs::create_dir_all(ch.join("logbackups")).unwrap();
        let data = d.path().join("data");
        (d, ch, data)
    }

    fn run(ch: &Path, data: &Path) -> ScanReport {
        let mut s = Store::load(data).unwrap();
        let r = scan(ch, data, &mut s, None);
        s.save(data).unwrap();
        r
    }

    /// [`run`] with these blueprint names known (as a caller with the build's data sets them).
    fn run_known(ch: &Path, data: &Path, names: &[&str]) -> ScanReport {
        let mut s = Store::load(data).unwrap();
        s.known_names = Some(
            names
                .iter()
                .map(|n| crate::blueprints::normalize(n))
                .collect(),
        );
        let r = scan(ch, data, &mut s, None);
        s.save(data).unwrap();
        r
    }

    /// `<game>/{LIVE,HOTFIX}` with one session each, and `<data>/channels/i/{LIVE,HOTFIX}`.
    fn live_and_hotfix() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("game");
        let (live, hot) = (game.join("LIVE"), game.join("HOTFIX"));
        for ch in [&live, &hot] {
            std::fs::create_dir_all(ch.join("logbackups")).unwrap();
        }
        std::fs::write(
            live.join("Game.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Live Gun")),
        )
        .unwrap();
        std::fs::write(
            hot.join("Game.log"),
            format!("{L1}{}", bp("2026-01-03T03:06:00.000Z", "Hotfix Gun")),
        )
        .unwrap();
        let data = d.path().join("data/channels/i");
        (d, live, hot, data.join("LIVE"), data.join("HOTFIX"))
    }

    fn owned(data: &Path, g: &str) -> Vec<String> {
        crate::blueprints::load_set(data, g)
            .unwrap()
            .entries
            .into_keys()
            .collect()
    }

    #[test]
    fn a_live_or_hotfix_scan_reads_both_logs_into_lives_store() {
        for from_hotfix in [false, true] {
            let (_d, live, hot, live_data, hot_data) = live_and_hotfix();
            let (ch, data) = if from_hotfix {
                (&hot, &hot_data)
            } else {
                (&live, &live_data)
            };
            let r = run(ch, data);
            assert_eq!(r.files, 2, "{from_hotfix}");
            assert_eq!(owned(&live_data, "1001"), ["hotfix gun", "live gun"]);
            assert_eq!(owned(&hot_data, "1001"), owned(&live_data, "1001"));
            assert!(
                !hot_data.join("blueprints").exists(),
                "HOTFIX keeps no store"
            );
            let st: ScanState = fsutil::read_json(&live_data.join("blueprints").join(SCAN_JSON))
                .unwrap()
                .unwrap();
            let keys: Vec<&str> = st.files.keys().map(String::as_str).collect();
            assert_eq!(keys, ["Game.log", "HOTFIX/Game.log"]);
            let set = crate::blueprints::load_set(&live_data, "1001").unwrap();
            assert_eq!(
                set.entries["hotfix gun"].sources[0].file.as_deref(),
                Some("HOTFIX/Game.log")
            );
            // The other channel's scan then reads nothing new.
            let other = if from_hotfix {
                (&live, &live_data)
            } else {
                (&hot, &hot_data)
            };
            let r2 = run(other.0, other.1);
            assert_eq!((r2.files, r2.files_read), (2, 0), "{from_hotfix}");
        }
    }

    #[test]
    fn hotfix_alone_and_ptu_alone() {
        let (_d, _live, hot, live_data, hot_data) = live_and_hotfix();
        std::fs::remove_dir_all(hot.with_file_name("LIVE")).unwrap();
        let r = run(&hot, &hot_data);
        assert_eq!(r.files, 1);
        assert_eq!(owned(&live_data, "1001"), ["hotfix gun"]);
        // PTU reads only its own logs, into its own store.
        let ptu = hot.with_file_name("PTU");
        std::fs::create_dir_all(&ptu).unwrap();
        std::fs::write(
            ptu.join("Game.log"),
            format!("{L1}{}", bp("2026-01-04T03:06:00.000Z", "Ptu Gun")),
        )
        .unwrap();
        let ptu_data = live_data.with_file_name("PTU");
        assert_eq!(run(&ptu, &ptu_data).files, 1);
        assert_eq!(owned(&ptu_data, "1001"), ["ptu gun"]);
        assert_eq!(owned(&live_data, "1001"), ["hotfix gun"]);
    }

    #[test]
    fn a_rescan_of_either_channel_keeps_the_others_log_blueprints() {
        let (_d, live, hot, live_data, hot_data) = live_and_hotfix();
        run(&live, &live_data);
        for (ch, data) in [(&hot, &hot_data), (&live, &live_data)] {
            for replace in [false, true] {
                let mut s = Store::load(data).unwrap();
                let r =
                    crate::blueprints::repair::rebuild_from_logs(ch, data, &mut s, replace, None)
                        .unwrap();
                assert_eq!(r.replace_refusal(), None);
                s.save(data).unwrap();
                assert_eq!(owned(&live_data, "1001"), ["hotfix gun", "live gun"]);
            }
        }
    }

    #[test]
    fn a_scan_merges_the_old_hotfix_store_first() {
        let (_d, live, hot, live_data, hot_data) = live_and_hotfix();
        // An older version scanned HOTFIX into HOTFIX's own folder.
        let mut old = Store::default();
        let old_dir = crate::blueprints::own_dir(&hot_data);
        std::fs::create_dir_all(&old_dir).unwrap();
        let off = live.with_file_name("LIVE.off");
        std::fs::rename(&live, &off).unwrap();
        let _ = scan(&hot, &hot_data.with_file_name("elsewhere"), &mut old, None);
        std::fs::rename(&off, &live).unwrap();
        // It keyed HOTFIX's files as its own.
        old.scan.files = std::mem::take(&mut old.scan.files)
            .into_iter()
            .map(|(k, v)| (k.trim_start_matches("HOTFIX/").to_string(), v))
            .collect();
        let mut set = crate::blueprints::OwnedSet::new(Some("1001"));
        set.add(
            "Only In The Old Store",
            Source {
                kind: SOURCE_LOG.into(),
                time: Some("2025-12-01T00:00:00.000Z".into()),
                marked: None,
                file: Some("logbackups/gone.log".into()),
            },
        );
        fsutil::write_json(&old_dir.join("1001.json"), &set).unwrap();
        fsutil::write_json(&old_dir.join("characters.json"), &old.characters).unwrap();
        fsutil::write_json(&old_dir.join(SCAN_JSON), &old.scan).unwrap();
        let r = run(&live, &live_data);
        let m = r.hotfix_merge.expect("merged");
        assert_eq!((m.from.as_str(), m.into.as_str()), ("HOTFIX", "LIVE"));
        assert_eq!(m.scan_records, 1);
        assert_eq!(
            r.files_read, 1,
            "HOTFIX's log was read by the older version already"
        );
        assert_eq!(
            owned(&live_data, "1001"),
            ["live gun", "only in the old store"]
        );
        // Off: still merged (and saved by the caller).
        let (_d2, live2, _hot2, live_data2, hot_data2) = live_and_hotfix();
        let old_dir2 = crate::blueprints::own_dir(&hot_data2);
        std::fs::create_dir_all(&old_dir2).unwrap();
        fsutil::write_json(&old_dir2.join("characters.json"), &old.characters).unwrap();
        fsutil::write_json(&old_dir2.join("1001.json"), &set).unwrap();
        let mut s = Store::load(&live_data2).unwrap();
        let r = scan_if(false, &live2, &live_data2, &mut s, None);
        assert!(r.disabled && r.hotfix_merge.is_some());
        s.save(&live_data2).unwrap();
        assert_eq!(owned(&live_data2, "1001"), ["only in the old store"]);
    }

    #[test]
    fn import_off_reads_no_log() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "[L] Arms One")),
        )
        .unwrap();
        let mut s = Store::load(&data).unwrap();
        let r = scan_if(false, &ch, &data, &mut s, None);
        assert!(r.disabled);
        assert_eq!((r.files, r.files_read, r.bytes_read), (0, 0, 0));
        assert!(s.characters.characters.is_empty() && s.scan.files.is_empty());
        assert!(
            serde_json::to_value(&r).unwrap()["disabled"]
                .as_bool()
                .unwrap()
        );
        // On: the same call reads it.
        let r = scan_if(true, &ch, &data, &mut s, None);
        assert!(!r.disabled);
        assert_eq!((r.files_read, r.new_blueprints.len()), (1, 1));
        assert!(serde_json::to_value(&r).unwrap().get("disabled").is_none());
    }

    #[test]
    fn attribution_incremental_and_rotation() {
        let (_d, ch, data) = setup();
        let game = ch.join("Game.log");
        let pad = format!(
            "<2026-01-02T03:00:00.000Z> BackupNameAttachment=\" Build(1) A\"\n{}",
            "x".repeat(5000)
        );
        std::fs::write(
            &game,
            format!(
                "{pad}\n{}{L1}{}",
                bp("2026-01-02T03:01:00.000Z", "[H] Early Helmet"),
                bp("2026-01-02T03:06:00.000Z", "[L] Arms One")
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!((r.files_read, r.logins, r.new_blueprints.len()), (1, 1, 2));
        assert_eq!(r.last_character.as_deref(), Some("1001"));
        let set = crate::blueprints::load_set(&data, "1001").unwrap();
        assert_eq!(set.entries.keys().collect::<Vec<_>>(), vec!["arms one"]);
        let un = crate::blueprints::load_unattributed(&data).unwrap();
        assert_eq!(un.entries.keys().collect::<Vec<_>>(), vec!["early helmet"]);

        // Unchanged: nothing read.
        let r = run(&ch, &data);
        assert_eq!((r.files_read, r.bytes_read), (0, 0));

        // Appended lines: only the new bytes are read; still the same character.
        let before = std::fs::metadata(&game).unwrap().len();
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&game)
            .unwrap();
        std::io::Write::write_all(
            &mut f,
            bp("2026-01-02T04:00:00.000Z", "Legs Two").as_bytes(),
        )
        .unwrap();
        drop(f);
        let r = run(&ch, &data);
        assert_eq!(r.files_read, 1);
        assert_eq!(
            r.bytes_read,
            std::fs::metadata(&game).unwrap().len() - before
        );
        assert_eq!(
            r.new_blueprints,
            vec![(Some("1001".into()), "Legs Two".into())]
        );

        // Rotation: the game moves Game.log into logbackups and starts a new one.
        std::fs::rename(
            &game,
            ch.join("logbackups/Game Build(1) 02 Jan 26 (03 00 00).log"),
        )
        .unwrap();
        std::fs::write(
            &game,
            format!(
                "<2026-01-02T05:00:00.000Z> start\n{L2}{}",
                bp("2026-01-02T05:10:00.000Z", "Arms One")
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.files, 2);
        assert_eq!(
            r.files_read, 2,
            "rotated file is resumed at its old offset, new Game.log read"
        );
        assert_eq!(r.blueprint_lines, 1, "the rotated file has no new lines");
        assert_eq!(
            r.new_blueprints,
            vec![(Some("2002".into()), "Arms One".into())]
        );
        assert_eq!(r.last_character.as_deref(), Some("2002"));
        let st: ScanState = fsutil::read_json(&data.join("blueprints/scan.json"))
            .unwrap()
            .unwrap();
        assert_eq!(st.files.len(), 2);
        let alt = crate::blueprints::load_set(&data, "2002").unwrap();
        assert_eq!(alt.entries.len(), 1);
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.newest(), Some("2002"));

        // Idempotent.
        let r = run(&ch, &data);
        assert_eq!((r.files_read, r.new_blueprints.len()), (0, 0));
    }

    #[test]
    fn truncated_log_is_read_again() {
        let (_d, ch, data) = setup();
        let game = ch.join("Game.log");
        std::fs::write(
            &game,
            format!(
                "<2026-01-01T00:00:00.000Z> a\n{L1}{}",
                bp("2026-01-01T00:01:00.000Z", "One")
            ),
        )
        .unwrap();
        run(&ch, &data);
        std::fs::write(
            &game,
            format!(
                "<2026-02-01T00:00:00.000Z> b\n{}",
                bp("2026-02-01T00:01:00.000Z", "Two")
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![(None, "Two".into())],
            "new file, no login yet"
        );
    }

    #[test]
    fn deadline_stops_between_files() {
        let (_d, ch, data) = setup();
        std::fs::write(ch.join("Game.log"), format!("{L1}{}", bp("t", "One"))).unwrap();
        let mut s = Store::load(&data).unwrap();
        let r = scan(&ch, &data, &mut s, Some(Instant::now()));
        assert!(r.out_of_time);
        assert_eq!(r.files_read, 0);
    }

    /// A Windows `Game.log`: UTF-8 BOM, CRLF lines. The character is reset between sessions
    /// (same account and name, new geid): one character, not two, holding both sessions'
    /// blueprints.
    #[test]
    fn crlf_log_and_a_reset_character_stay_one() {
        let (_d, ch, data) = setup();
        let reset = L1.replace("geid 1001", "geid 3003");
        let crlf = |t: String| t.replace('\n', "\r\n");
        std::fs::write(
            ch.join("logbackups/old.log"),
            format!(
                "\u{FEFF}{}",
                crlf(format!(
                    "{L1}{}",
                    bp("2026-01-02T03:06:00.000Z", "[L] Arms One")
                ))
            ),
        )
        .unwrap();
        std::fs::write(
            ch.join("Game.log"),
            crlf(format!(
                "<2026-03-01T00:00:00.000Z> start\n{}{}",
                reset.replace("2026-01-02T03:04:05.000Z", "2026-03-01T00:01:00.000Z"),
                bp("2026-03-01T00:02:00.000Z", "Legs Two")
            )),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.logins, 2);
        assert_eq!(r.merged.len(), 1, "{r:?}");
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.characters.len(), 1);
        let (g, c) = chars.characters.iter().next().unwrap();
        assert_eq!((g.as_str(), c.name.as_str()), ("3003", "Test_Pilot"));
        assert_eq!(chars.aliases["1001"], "3003");
        let set = crate::blueprints::load_set(&data, "3003").unwrap();
        assert_eq!(
            set.entries.keys().collect::<Vec<_>>(),
            vec!["arms one", "legs two"]
        );
        let sel = crate::blueprints::select(&data, None).unwrap();
        assert_eq!(sel.count, 2, "newest session owns both");

        // Re-reading everything from scratch keeps one character.
        let mut s = Store::load(&data).unwrap();
        let rb = super::super::repair::rebuild_from_logs(&ch, &data, &mut s, false, None).unwrap();
        s.save(&data).unwrap();
        assert!(!rb.changes(), "{rb:?}");
        assert_eq!(
            crate::blueprints::load_characters(&data)
                .unwrap()
                .characters
                .len(),
            1
        );
    }

    /// Same name on two accounts: kept apart, listed for a notice.
    #[test]
    fn same_name_on_another_account_is_listed_not_merged() {
        let (_d, ch, data) = setup();
        let other = L2
            .replace("accountId 77", "accountId 88")
            .replace("Alt_Pilot", "test_pilot");
        std::fs::write(ch.join("Game.log"), format!("{L1}{other}")).unwrap();
        let r = run(&ch, &data);
        assert!(r.merged.is_empty());
        assert_eq!(r.same_name, vec![vec!["1001".to_string(), "2002".into()]]);
        assert_eq!(
            crate::blueprints::load_characters(&data)
                .unwrap()
                .characters
                .len(),
            2
        );
    }

    /// After a reset the old log lines no longer count: not on the next scan, not on a
    /// re-scan from the start (with or without replace), and not under the character's new
    /// geid. A line written after the reset does.
    #[test]
    fn a_reset_survives_a_rescan_of_the_old_logs() {
        use super::super::repair::{rebuild_from_logs, reset_character};
        let (_d, ch, data) = setup();
        let old_log = format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Arms One"));
        std::fs::write(ch.join("Game.log"), &old_log).unwrap();
        run(&ch, &data);
        let disk = || crate::blueprints::load_set(&data, "1001").unwrap();
        assert_eq!(disk().entries.len(), 1);

        let mut s = Store::load(&data).unwrap();
        let r = reset_character(&data, &mut s, "1001", "2026-02-01T00:00:00Z").unwrap();
        assert_eq!(r.removed, vec!["Arms One"]);
        s.save(&data).unwrap();
        assert!(disk().entries.is_empty());

        for replace in [false, true] {
            let mut s = Store::load(&data).unwrap();
            let r = rebuild_from_logs(&ch, &data, &mut s, replace, None).unwrap();
            assert!(!r.changes(), "replace {replace}: {r:?}");
            s.save(&data).unwrap();
            assert!(disk().entries.is_empty(), "replace {replace}");
            assert_eq!(disk().reset_at.as_deref(), Some("2026-02-01T00:00:00Z"));
        }

        // A new session after the wipe: a new geid, one new blueprint. The characters merge
        // and only the new blueprint is owned.
        let login = L1
            .replace("geid 1001", "geid 3003")
            .replace("2026-01-02T03:04:05.000Z", "2026-03-01T00:01:00.000Z");
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{old_log}{login}{}",
                bp("2026-03-01T00:02:00.000Z", "Legs Two")
            ),
        )
        .unwrap();
        run(&ch, &data);
        let set = crate::blueprints::load_set(&data, "3003").unwrap();
        assert_eq!(set.entries.keys().collect::<Vec<_>>(), vec!["legs two"]);
        assert_eq!(set.reset_at.as_deref(), Some("2026-02-01T00:00:00Z"));
    }

    /// A build 5.0 character line: same shape, `STATE_UNSPECIFIED`.
    fn unspec(t: &str, geid: &str, name: &str) -> String {
        format!(
            "<{t}> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid {geid} - accountId 77 - name {name} - state STATE_UNSPECIFIED [Team_GameServices][Login]\n"
        )
    }

    fn set_names(data: &Path, geid: &str) -> Vec<String> {
        crate::blueprints::load_set(data, geid)
            .unwrap()
            .entries
            .into_keys()
            .collect()
    }

    fn unattributed_names(data: &Path) -> Vec<String> {
        crate::blueprints::load_unattributed(data)
            .unwrap()
            .entries
            .into_keys()
            .collect()
    }

    #[test]
    fn one_unspecified_character_is_credited() {
        let (_d, ch, data) = setup();
        let game = ch.join("Game.log");
        std::fs::write(
            &game,
            format!(
                "{}{}{}",
                bp("2026-05-01T00:00:30.000Z", "Before Login"),
                unspec("2026-05-01T00:01:00.000Z", "4004", "Test_Pilot"),
                bp("2026-05-01T00:02:00.000Z", "Arms One"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![
                (None, "Before Login".into()),
                (Some("4004".into()), "Arms One".into())
            ]
        );
        assert_eq!(r.last_character.as_deref(), Some("4004"));
        assert_eq!(set_names(&data, "4004"), ["arms one"]);
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.characters["4004"].name, "Test_Pilot");
        assert_eq!(unattributed_names(&data), ["before login"]);

        // Appended later: the stored file state still knows the one character.
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&game)
            .unwrap();
        std::io::Write::write_all(
            &mut f,
            bp("2026-05-01T00:03:00.000Z", "Legs Two").as_bytes(),
        )
        .unwrap();
        drop(f);
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![(Some("4004".into()), "Legs Two".into())]
        );
        // The same character again on its own line is still one character.
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&game)
            .unwrap();
        std::io::Write::write_all(
            &mut f,
            format!(
                "{}{}",
                unspec("2026-05-01T00:04:00.000Z", "4004", "Test_Pilot"),
                bp("2026-05-01T00:05:00.000Z", "Core Three")
            )
            .as_bytes(),
        )
        .unwrap();
        drop(f);
        run(&ch, &data);
        assert_eq!(
            set_names(&data, "4004"),
            ["arms one", "core three", "legs two"]
        );
    }

    #[test]
    fn two_unspecified_characters_stay_unattributed() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}{}",
                unspec("2026-05-01T00:01:00.000Z", "4004", "Test_Pilot"),
                unspec("2026-05-01T00:01:01.000Z", "5005", "Alt_Pilot"),
                bp("2026-05-01T00:02:00.000Z", "Arms One"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.new_blueprints, vec![(None, "Arms One".into())]);
        assert_eq!(r.logins, 0);
        assert!(
            crate::blueprints::load_characters(&data)
                .unwrap()
                .characters
                .is_empty(),
            "no guess, no character recorded"
        );
        assert_eq!(unattributed_names(&data), ["arms one"]);
    }

    /// A line in another state counts as a distinct character too, and is never credited.
    #[test]
    fn other_states_are_never_credited() {
        let (_d, ch, data) = setup();
        let deleted = unspec("2026-05-01T00:01:00.000Z", "4004", "Test_Pilot")
            .replace("STATE_UNSPECIFIED", "STATE_DELETED");
        std::fs::write(
            ch.join("Game.log"),
            format!("{deleted}{}", bp("2026-05-01T00:02:00.000Z", "Arms One")),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.new_blueprints, vec![(None, "Arms One".into())]);
    }

    /// UNSPECIFIED, then CURRENT of another character in the same read: the file was not one
    /// character's session, so lines between them stay unattributed; lines after the CURRENT
    /// line go to it; a later UNSPECIFIED line does not take over again.
    #[test]
    fn current_wins_from_its_line_on() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}{L1}{}{}{}",
                unspec("2026-01-02T03:00:00.000Z", "4004", "Ghost_Pilot"),
                bp("2026-01-02T03:01:00.000Z", "Between Lines"),
                bp("2026-01-02T03:06:00.000Z", "After Current"),
                unspec("2026-01-02T03:07:00.000Z", "4004", "Ghost_Pilot"),
                bp("2026-01-02T03:08:00.000Z", "Still Current"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![
                (None, "Between Lines".into()),
                (Some("1001".into()), "After Current".into()),
                (Some("1001".into()), "Still Current".into()),
            ]
        );
        assert_eq!(set_names(&data, "1001"), ["after current", "still current"]);
        assert_eq!(unattributed_names(&data), ["between lines"]);
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.characters.keys().collect::<Vec<_>>(), ["1001"]);
    }

    /// A later CURRENT line of the same character does not undo the credit.
    #[test]
    fn a_later_current_line_of_the_same_character_keeps_the_credit() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}{L1}",
                unspec("2026-01-02T03:00:00.000Z", "1001", "Test_Pilot"),
                bp("2026-01-02T03:01:00.000Z", "Between Lines"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![(Some("1001".into()), "Between Lines".into())]
        );
    }

    /// A well-formed UNSPECIFIED line next to a CURRENT one (another character on the
    /// account): CURRENT wins, the other character gets nothing and is not recorded.
    #[test]
    fn unspecified_next_to_current_is_ignored() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{L1}{}{}",
                unspec("2026-01-02T03:04:06.000Z", "3003", "Ghost"),
                bp("2026-01-02T03:06:00.000Z", "Arms One"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(
            r.new_blueprints,
            vec![(Some("1001".into()), "Arms One".into())]
        );
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.characters.keys().collect::<Vec<_>>(), ["1001"]);
    }

    /// An UNSPECIFIED character line quoted inside a chat/channel name or a
    /// `nickname=... playerGEID=...` line (another player) does not count.
    #[test]
    fn spoofed_unspecified_lines_are_ignored() {
        let fake = "<AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 6666 - accountId 1 - name Evil_Pilot - state STATE_UNSPECIFIED";
        let t = "<2026-01-02T03:07:00.000Z>";
        let text = format!(
            "{t} [Notice] <SHUDEvent_OnNotification> Added notification \"TestPilot_X has joined the channel '{fake}'.: \" [6]\n\
             {t} TestPilot_X has joined '{fake}'.\n\
             {t} [Notice] <Voice> channel=\"{fake}\"\n\
             {t} [Notice] nickname=\"Other\" playerGEID=999 {fake}\n\
             {t} [Notice] {fake} nickname=\"Other\" playerGEID=999\n\
             {}",
            bp("2026-01-02T03:08:00.000Z", "Real Helmet"),
        );
        let p = parse(text.as_bytes());
        assert!(
            p.events
                .iter()
                .all(|e| matches!(e, Event::Blueprint { .. })),
            "{:?}",
            p.events
        );
        let (_d, ch, data) = setup();
        std::fs::write(ch.join("Game.log"), &text).unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.new_blueprints, vec![(None, "Real Helmet".into())]);
        assert!(
            crate::blueprints::load_characters(&data)
                .unwrap()
                .characters
                .is_empty()
        );
    }

    /// A store scanned under the old rule (no `rule` in scan.json) left a blueprint of an
    /// UNSPECIFIED-only log unattributed. The next scan reads every log again once: the
    /// blueprint moves to the character, a reset character gets nothing back from before its
    /// reset, and the scan after that reads nothing.
    #[test]
    fn old_rule_store_is_reread_once() {
        use super::super::repair::reset_character;
        let (_d, ch, data) = setup();
        let bdir = crate::blueprints::dir(&data);
        // An older session of a CURRENT character, reset afterwards.
        std::fs::write(
            ch.join("logbackups/old.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Old Rifle")),
        )
        .unwrap();
        run(&ch, &data);
        let mut s = Store::load(&data).unwrap();
        reset_character(&data, &mut s, "1001", "2026-02-01T00:00:00Z").unwrap();
        s.save(&data).unwrap();
        let keep = |n: &str| std::fs::read(bdir.join(n)).unwrap();
        let (chars_before, set_before) = (keep("characters.json"), keep("1001.json"));

        // Build 5.0 sessions: one UNSPECIFIED line of the same character (same account and
        // name, new geid after the reset), and a fresh alt in its own log.
        std::fs::write(
            ch.join("logbackups/new.log"),
            format!(
                "{}{}{}",
                unspec("2026-03-01T00:00:00.000Z", "4004", "Test_Pilot"),
                bp("2026-03-01T00:01:00.000Z", "Old Rifle"),
                bp("2026-03-01T00:02:00.000Z", "New Legs"),
            ),
        )
        .unwrap();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}",
                unspec("2026-03-02T00:00:00.000Z", "5005", "Fresh_Pilot"),
                bp("2026-03-02T00:01:00.000Z", "Fresh Thing"),
            ),
        )
        .unwrap();
        // What the old rule left: scan.json at the end of every log (taken from a scan),
        // the characters and set from before, those blueprints unattributed.
        run(&ch, &data);
        for e in std::fs::read_dir(&bdir).unwrap().flatten() {
            if e.file_type().unwrap().is_file() && e.file_name() != "scan.json" {
                std::fs::remove_file(e.path()).unwrap();
            }
        }
        std::fs::write(bdir.join("characters.json"), chars_before).unwrap();
        std::fs::write(bdir.join("1001.json"), set_before).unwrap();
        let mut un = OwnedSet::new(None);
        for (n, t, f) in [
            ("Old Rifle", "2026-03-01T00:01:00.000Z", "Game.log"),
            ("New Legs", "2026-03-01T00:02:00.000Z", "Game.log"),
            ("Fresh Thing", "2026-03-02T00:01:00.000Z", "Game.log"),
            (
                "Kept Unknown",
                "2025-12-01T00:00:00.000Z",
                "logbackups/gone.log",
            ),
        ] {
            un.add(
                n,
                Source {
                    kind: SOURCE_LOG.into(),
                    time: Some(t.into()),
                    marked: None,
                    file: Some(f.into()),
                },
            );
        }
        crate::blueprints::save_set(&data, &un).unwrap();
        let scan_json = data.join("blueprints/scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&scan_json).unwrap().unwrap();
        v.as_object_mut().unwrap().remove("rule");
        fsutil::write_json(&scan_json, &v).unwrap();
        assert_eq!(Store::load(&data).unwrap().scan.rule, 0);

        // Without the re-read, nothing would change: every log is at its end.
        let r = run(&ch, &data);
        assert!(r.reread);
        assert_eq!(r.files_read, 3);
        assert_eq!(r.claimed, 3, "{r:?}");
        // The reset character and its new geid are one; its reset keeps the pre-reset line
        // of `old.log` out, the post-reset one of the same name counts.
        let chars = crate::blueprints::load_characters(&data).unwrap();
        let me = chars.canonical("4004");
        assert_eq!(chars.canonical("1001"), me);
        let set = crate::blueprints::load_set(&data, &me).unwrap();
        assert_eq!(set.reset_at.as_deref(), Some("2026-02-01T00:00:00Z"));
        assert_eq!(
            set.entries.keys().collect::<Vec<_>>(),
            ["new legs", "old rifle"]
        );
        assert_eq!(
            set.entries["old rifle"].sources[0].time.as_deref(),
            Some("2026-03-01T00:01:00.000Z"),
            "the post-reset line, not the old one"
        );
        assert_eq!(set_names(&data, "5005"), ["fresh thing"]);
        assert_eq!(
            unattributed_names(&data),
            ["kept unknown"],
            "an entry whose log is gone stays"
        );
        let st = Store::load(&data).unwrap();
        assert_eq!(st.scan.rule, SCAN_RULE);

        // Once only.
        let r = run(&ch, &data);
        assert!(!r.reread);
        assert_eq!((r.files_read, r.new_blueprints.len()), (0, 0));
    }

    /// Make the store look as if an older version (no `rule`) wrote `scan.json`.
    fn to_old_rule(data: &Path) {
        let p = data.join("blueprints/scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&p).unwrap().unwrap();
        v.as_object_mut().unwrap().remove("rule");
        fsutil::write_json(&p, &v).unwrap();
        assert_eq!(Store::load(data).unwrap().scan.rule, 0);
    }

    fn log_entry(name: &str, time: &str, file: &str) -> (String, Source) {
        (
            name.to_string(),
            Source {
                kind: SOURCE_LOG.into(),
                time: Some(time.into()),
                marked: None,
                file: Some(file.into()),
            },
        )
    }

    fn backups(data: &Path) -> usize {
        std::fs::read_dir(crate::blueprints::dir(data).join(super::super::repair::BACKUPS))
            .map_or(0, |r| r.count())
    }

    /// A pre-reset line the older rule left unattributed: the re-read neither credits it nor
    /// reports it as credited; it stays unattributed. The re-read backs the store up first.
    #[test]
    fn reread_does_not_claim_a_line_a_reset_refuses() {
        use super::super::repair::reset_character;
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("logbackups/a.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Arms One")),
        )
        .unwrap();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}",
                unspec("2026-01-10T00:00:00.000Z", "1001", "Test_Pilot"),
                bp("2026-01-10T00:01:00.000Z", "Pre Reset"),
            ),
        )
        .unwrap();
        run(&ch, &data);
        let mut s = Store::load(&data).unwrap();
        reset_character(&data, &mut s, "1001", "2026-02-01T00:00:00Z").unwrap();
        // What the older rule left: the UNSPECIFIED-only line unattributed.
        let (n, src) = log_entry("Pre Reset", "2026-01-10T00:01:00.000Z", "Game.log");
        s.unattributed_mut(&data).unwrap().add(&n, src);
        s.save(&data).unwrap();
        to_old_rule(&data);
        let before = backups(&data);

        let r = run(&ch, &data);
        assert!(r.reread);
        assert_eq!(r.claimed, 0, "{r:?}");
        assert!(set_names(&data, "1001").is_empty());
        assert_eq!(unattributed_names(&data), ["pre reset"]);
        assert_eq!(backups(&data), before + 1, "backed up before the re-read");
    }

    /// The line goes to a new geid that is then merged into a reset character: the merge drops
    /// it, so it was not credited.
    #[test]
    fn a_claim_dropped_by_a_merge_into_a_reset_character_is_not_counted() {
        use super::super::repair::reset_character;
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("logbackups/a.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Arms One")),
        )
        .unwrap();
        run(&ch, &data);
        let mut s = Store::load(&data).unwrap();
        reset_character(&data, &mut s, "1001", "2026-02-01T00:00:00Z").unwrap();
        let (n, src) = log_entry("Pre Reset", "2026-01-10T00:01:00.000Z", "Game.log");
        s.unattributed_mut(&data).unwrap().add(&n, src);
        s.save(&data).unwrap();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}",
                unspec("2026-01-10T00:00:00.000Z", "4004", "Test_Pilot"),
                bp("2026-01-10T00:01:00.000Z", "Pre Reset"),
            ),
        )
        .unwrap();
        let r = run(&ch, &data);
        assert_eq!(r.merged.len(), 1, "{r:?}");
        assert_eq!(r.claimed, 0, "{r:?}");
        let me = crate::blueprints::load_characters(&data)
            .unwrap()
            .canonical("1001");
        assert!(set_names(&data, &me).is_empty());
        assert_eq!(unattributed_names(&data), ["pre reset"]);
    }

    /// A character the user forgot stays forgotten through the one-time re-read, also when a
    /// deadline splits the re-read over two scans; an unattributed line of a log with one
    /// UNSPECIFIED character still moves.
    #[test]
    fn reread_does_not_bring_back_a_forgotten_character() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("logbackups/a.log"),
            format!("{L2}{}", bp("2026-01-02T05:01:00.000Z", "Alt Rifle")),
        )
        .unwrap();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{}",
                unspec("2026-03-01T00:00:00.000Z", "4004", "Fresh_Pilot"),
                bp("2026-03-01T00:01:00.000Z", "Fresh Thing"),
            ),
        )
        .unwrap();
        run(&ch, &data);
        // Forget 2002 as the app does: record and set file go, scan.json stays.
        let bdir = crate::blueprints::dir(&data);
        let mut chars = crate::blueprints::load_characters(&data).unwrap();
        chars.characters.remove("2002").unwrap();
        chars.characters.remove("4004").unwrap();
        crate::blueprints::save_characters(&data, &chars).unwrap();
        std::fs::remove_file(bdir.join("2002.json")).unwrap();
        std::fs::remove_file(bdir.join("4004.json")).unwrap();
        // The older rule had left the UNSPECIFIED-only line unattributed.
        let mut un = OwnedSet::new(None);
        let (n, src) = log_entry("Fresh Thing", "2026-03-01T00:01:00.000Z", "Game.log");
        un.add(&n, src);
        crate::blueprints::save_set(&data, &un).unwrap();
        to_old_rule(&data);

        // Out of time before any file: the records stay, marked for the next scan.
        let mut s = Store::load(&data).unwrap();
        let r = scan(&ch, &data, &mut s, Some(Instant::now()));
        s.save(&data).unwrap();
        assert_eq!(r.files_read, 0);
        let st = Store::load(&data).unwrap().scan;
        assert_eq!(st.rule, SCAN_RULE);
        assert_eq!(st.files.len(), 2);
        assert!(st.files.values().all(|f| f.older_rule), "{st:?}");

        let r = run(&ch, &data);
        assert!(r.reread);
        assert_eq!(r.files_read, 2);
        assert_eq!(r.claimed, 1, "{r:?}");
        assert_eq!(
            r.new_blueprints,
            vec![(Some("4004".into()), "Fresh Thing".into())]
        );
        let chars = crate::blueprints::load_characters(&data).unwrap();
        assert_eq!(chars.characters.keys().collect::<Vec<_>>(), ["4004"]);
        assert!(!bdir.join("2002.json").exists());
        assert!(unattributed_names(&data).is_empty());
        let st = Store::load(&data).unwrap().scan;
        assert!(st.files.values().all(|f| !f.older_rule));

        let r = run(&ch, &data);
        assert!(!r.reread);
        assert_eq!(r.files_read, 0);
    }

    /// A store an older parser wrote: names with quotes were cut at the first quote. The next
    /// scan reads every log again once and adds only those names whole, where the attribution
    /// rules put them; the cut names go, a forgotten character stays forgotten, a cut name that
    /// is also a real name of its own stays, and nothing else changes.
    #[test]
    fn older_parser_store_gets_quoted_names_once() {
        let (_d, ch, data) = setup();
        let bdir = crate::blueprints::dir(&data);
        let (camo, gray, owl, loose, gone) = (
            "Mock-K9 \"Test Camo\" Rifle",
            "Mock-K9 \"Gray Paint\" Rifle",
            "Mockbow \"Night Owl\" LMG",
            "Loose \"Quote\" Helmet",
            "Alt \"Gone\" Rifle",
        );
        std::fs::write(
            ch.join("logbackups/a.log"),
            format!(
                "{L1}{}{}{}{}{}",
                bp("2026-01-02T03:06:00.000Z", camo),
                bp("2026-01-02T03:07:00.000Z", gray),
                bp("2026-01-02T03:08:00.000Z", "Arms One"),
                bp("2026-01-02T03:09:00.000Z", owl),
                bp("2026-01-02T03:10:00.000Z", "Mockbow"),
            ),
        )
        .unwrap();
        std::fs::write(
            ch.join("logbackups/b.log"),
            format!("{L2}{}", bp("2026-01-02T05:01:00.000Z", gone)),
        )
        .unwrap();
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "<2026-01-03T00:00:00.000Z> start\n{}",
                bp("2026-01-03T00:01:00.000Z", loose)
            ),
        )
        .unwrap();
        run(&ch, &data);

        // What the older parser left: the cut names, 2002 forgotten since, no `parser` in
        // scan.json.
        let src = |t: &str, f: &str| Source {
            kind: SOURCE_LOG.into(),
            time: Some(t.into()),
            marked: None,
            file: Some(f.into()),
        };
        let mut mine = OwnedSet::new(Some("1001"));
        for (n, t) in [
            ("Mock-K9", "2026-01-02T03:06:00.000Z"),
            ("Arms One", "2026-01-02T03:08:00.000Z"),
            ("Mockbow", "2026-01-02T03:09:00.000Z"),
        ] {
            mine.add(n, src(t, "logbackups/a.log"));
        }
        mine.add(
            "Imported Rifle",
            Source {
                kind: crate::blueprints::SOURCE_SMART_CITIZEN.into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        crate::blueprints::save_set(&data, &mine).unwrap();
        let mut un = OwnedSet::new(None);
        un.add("Loose", src("2026-01-03T00:01:00.000Z", "Game.log"));
        crate::blueprints::save_set(&data, &un).unwrap();
        let mut chars = crate::blueprints::load_characters(&data).unwrap();
        chars.characters.remove("2002").unwrap();
        crate::blueprints::save_characters(&data, &chars).unwrap();
        std::fs::remove_file(bdir.join("2002.json")).unwrap();
        let scan_json = bdir.join("scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&scan_json).unwrap().unwrap();
        v.as_object_mut().unwrap().remove("parser");
        fsutil::write_json(&scan_json, &v).unwrap();
        let st = Store::load(&data).unwrap().scan;
        assert_eq!((st.parser, st.rule), (0, SCAN_RULE));
        let chars_before = std::fs::read(bdir.join("characters.json")).unwrap();
        let arms_before = mine.entries["arms one"].clone();
        let before = backups(&data);

        let r = run(&ch, &data);
        assert!(r.reparsed && !r.reread, "{r:?}");
        assert_eq!(r.files_read, 3);
        assert_eq!(r.backfilled, 4, "{r:?}");
        assert_eq!(
            r.new_blueprints,
            vec![
                (Some("1001".into()), camo.to_string()),
                (Some("1001".into()), gray.to_string()),
                (Some("1001".into()), owl.to_string()),
                (None, loose.to_string()),
            ]
        );
        // Without the build's blueprint names the cut names wait in scan.json.
        assert!(r.dropped_cut.is_empty(), "{r:?}");
        assert!(set_names(&data, "1001").contains(&"mock-k9".to_string()));
        let mut waiting: Vec<_> = Store::load(&data)
            .unwrap()
            .scan
            .cut
            .into_iter()
            .map(|c| c.key)
            .collect();
        waiting.sort();
        waiting.dedup();
        assert_eq!(
            waiting,
            ["loose", "mock-k9"],
            "\"mockbow\" has a line of its own"
        );

        // A later scan with them removes the cut names that are no blueprint.
        let r = run_known(&ch, &data, &["Arms One", "Mockbow", camo, gray, owl, loose]);
        assert_eq!(r.files_read, 0);
        let mut dropped = r.dropped_cut.clone();
        dropped.sort();
        assert_eq!(dropped, ["Loose", "Mock-K9"]);
        assert!(Store::load(&data).unwrap().scan.cut.is_empty());
        assert_eq!(
            set_names(&data, "1001"),
            [
                "arms one",
                "imported rifle",
                "mock-k9 \"gray paint\" rifle",
                "mock-k9 \"test camo\" rifle",
                "mockbow",
                "mockbow \"night owl\" lmg",
            ]
        );
        let set = crate::blueprints::load_set(&data, "1001").unwrap();
        assert_eq!(set.entries["arms one"], arms_before, "untouched");
        assert_eq!(set.entries["mock-k9 \"test camo\" rifle"].name, camo);
        assert_eq!(unattributed_names(&data), ["loose \"quote\" helmet"]);
        assert!(
            !bdir.join("2002.json").exists(),
            "forgotten stays forgotten"
        );
        assert_eq!(
            std::fs::read(bdir.join("characters.json")).unwrap(),
            chars_before,
            "no character recorded again"
        );
        assert_eq!(backups(&data), before + 1, "backed up first");
        let st = Store::load(&data).unwrap().scan;
        assert_eq!(st.parser, SCAN_PARSER);
        assert!(st.files.values().all(|f| !f.older_parser));

        // Once only.
        let r = run(&ch, &data);
        assert!(!r.reparsed);
        assert_eq!((r.files_read, r.new_blueprints.len()), (0, 0));
    }

    /// A cut name that is a blueprint of its own is never removed: its entry may also hold a
    /// real line of that name (an entry keeps the earliest time per source kind), from a log
    /// gone since or read in another scan.
    #[test]
    fn cut_name_that_is_a_blueprint_stays() {
        let (_d, ch, data) = setup();
        let owl = "Mockbow \"Night Owl\" LMG";
        std::fs::write(
            ch.join("logbackups/a.log"),
            format!("{L1}{}", bp("2026-01-02T03:09:00.000Z", owl)),
        )
        .unwrap();
        std::fs::write(
            ch.join("logbackups/b.log"),
            format!("{L1}{}", bp("2026-01-02T04:10:00.000Z", "Mockbow")),
        )
        .unwrap();
        run(&ch, &data);
        // The older parser's store: `Mockbow` from both lines (earliest time: the cut one),
        // no whole name; b.log is gone since.
        let bdir = crate::blueprints::dir(&data);
        let mut set = crate::blueprints::load_set(&data, "1001").unwrap();
        set.entries
            .remove(&crate::blueprints::normalize(owl))
            .unwrap();
        let e = set.entries.get_mut("mockbow").unwrap();
        e.sources[0].time = Some("2026-01-02T03:09:00.000Z".into());
        e.sources[0].file = Some("logbackups/a.log".into());
        crate::blueprints::save_set(&data, &set).unwrap();
        std::fs::remove_file(ch.join("logbackups/b.log")).unwrap();
        let p = bdir.join("scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&p).unwrap().unwrap();
        v.as_object_mut().unwrap().remove("parser");
        fsutil::write_json(&p, &v).unwrap();

        let r = run_known(&ch, &data, &["Mockbow", owl]);
        assert!(r.reparsed && r.backfilled == 1, "{r:?}");
        assert!(r.dropped_cut.is_empty(), "{r:?}");
        assert_eq!(
            set_names(&data, "1001"),
            ["mockbow", "mockbow \"night owl\" lmg"]
        );
        assert!(Store::load(&data).unwrap().scan.cut.is_empty());
    }

    /// A deadline splits the once-only re-read: the files not reached stay marked.
    #[test]
    fn older_parser_reread_survives_a_deadline() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Mock \"X\" Rifle")),
        )
        .unwrap();
        run(&ch, &data);
        let bdir = crate::blueprints::dir(&data);
        std::fs::remove_file(bdir.join("1001.json")).unwrap();
        let p = bdir.join("scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&p).unwrap().unwrap();
        v.as_object_mut().unwrap().remove("parser");
        fsutil::write_json(&p, &v).unwrap();

        let mut s = Store::load(&data).unwrap();
        let r = scan(&ch, &data, &mut s, Some(Instant::now()));
        s.save(&data).unwrap();
        assert_eq!(r.files_read, 0);
        let st = Store::load(&data).unwrap().scan;
        assert_eq!(st.parser, SCAN_PARSER);
        assert!(st.files.values().all(|f| f.older_parser), "{st:?}");

        let r = run(&ch, &data);
        assert!(r.reparsed);
        assert_eq!(set_names(&data, "1001"), ["mock \"x\" rifle"]);
    }

    /// A toast broken over several lines by a text patch, as the game writes it: the first
    /// line, the note lines, the queue dump that repeats it and the update line.
    fn bp_open(t: &str, name: &str) -> String {
        let note = format!(
            "<{t}> \r\n<{t}> <EM3>WHERE TO GET</EM3>\r\n<{t}> <EM4>Reward:</EM4> Mock Contract [BP]: \" [129]"
        );
        format!(
            "<{t}> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}\r\n{note} to queue. New queue size: 2, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]\r\n<{t}>    \"Received Blueprint: {name}\r\n{note}\r\n<{t}> [Notice] <UpdateNotificationItem> Notification \"Received Blueprint: {name}\r\n{note}, Action: Next [Team]\r\n"
        )
    }

    #[test]
    fn toast_broken_over_lines_is_read_once() {
        let t = "2026-01-02T03:06:00.000Z";
        let p = parse(bp_open(t, "Mock Module").as_bytes());
        assert_eq!(
            p.events,
            vec![Event::Blueprint {
                name: "Mock Module".into(),
                time: Some(t.into()),
                open: true,
            }]
        );
        // Another toast broken the same way is no blueprint; a name of nothing is no name.
        let head = format!("<{t}> [Notice] <SHUDEvent_OnNotification> Added notification ");
        assert!(bp_names(&format!("{head}\"Contract Accepted: Mock Run\r\n")).is_empty());
        assert!(bp_names(&format!("{head}\"Received Blueprint: \r\n")).is_empty());
        // The first line still being written: not read.
        let cut = format!("{head}\"Received Blueprint: Mock Mod");
        assert!(parse(cut.as_bytes()).events.is_empty());
    }

    /// A store read by parser 1 gets the broken toasts once; a name with quotes, which that
    /// parser read whole, is not touched.
    #[test]
    fn parser_1_store_gets_broken_toasts_once() {
        let (_d, ch, data) = setup();
        let quoted = "Mock-K9 \"Test Camo\" Rifle";
        std::fs::write(
            ch.join("Game.log"),
            format!(
                "{}{L1}{}{}{}",
                bp_open("2026-01-02T03:00:00.000Z", "Early Module"),
                bp("2026-01-02T03:06:00.000Z", quoted),
                bp_open("2026-01-02T03:07:00.000Z", "Mock Module"),
                bp("2026-01-02T03:08:00.000Z", "Arms One"),
            ),
        )
        .unwrap();
        run(&ch, &data);
        assert_eq!(
            set_names(&data, "1001"),
            ["arms one", "mock module", "mock-k9 \"test camo\" rifle"]
        );
        assert_eq!(unattributed_names(&data), ["early module"]);

        // What parser 1 left: neither broken toast, `parser` 1 in scan.json.
        let bdir = crate::blueprints::dir(&data);
        let mut mine = crate::blueprints::load_set(&data, "1001").unwrap();
        mine.entries.remove("mock module").unwrap();
        crate::blueprints::save_set(&data, &mine).unwrap();
        let mut un = crate::blueprints::load_unattributed(&data).unwrap();
        un.entries.remove("early module").unwrap();
        crate::blueprints::save_set(&data, &un).unwrap();
        let p = bdir.join("scan.json");
        let mut v: serde_json::Value = fsutil::read_json(&p).unwrap().unwrap();
        v["parser"] = 1.into();
        fsutil::write_json(&p, &v).unwrap();

        let r = run(&ch, &data);
        assert!(r.reparsed && !r.reread, "{r:?}");
        assert_eq!(r.backfilled, 2, "{r:?}");
        assert_eq!(
            set_names(&data, "1001"),
            ["arms one", "mock module", "mock-k9 \"test camo\" rifle"]
        );
        assert_eq!(unattributed_names(&data), ["early module"]);
        let st = Store::load(&data).unwrap().scan;
        assert_eq!(st.parser, SCAN_PARSER);
        assert!(st.cut.is_empty(), "{st:?}");
        assert!(st.files.values().all(|f| !f.older_open && !f.older_parser));

        let r = run(&ch, &data);
        assert!(!r.reparsed && r.backfilled == 0, "{r:?}");
    }

    /// Re-scan from scratch: the log part is rebuilt, an imported entry stays; a dry run
    /// (no save) writes nothing; `replace` drops the import too.
    #[test]
    fn rebuild_keeps_imports_unless_replace() {
        let (_d, ch, data) = setup();
        std::fs::write(
            ch.join("Game.log"),
            format!("{L1}{}", bp("2026-01-02T03:06:00.000Z", "Arms One")),
        )
        .unwrap();
        run(&ch, &data);
        let mut s = Store::load(&data).unwrap();
        let set = s.set_mut(&data, "1001").unwrap();
        set.add(
            "Imported Rifle",
            Source {
                kind: crate::blueprints::SOURCE_SMART_CITIZEN.into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        // A name the log no longer has (as if the old scan had read a line wrongly).
        set.add(
            "Ghost Entry",
            Source {
                kind: SOURCE_LOG.into(),
                time: None,
                marked: None,
                file: Some("Game.log".into()),
            },
        );
        s.save(&data).unwrap();
        let disk = || crate::blueprints::load_set(&data, "1001").unwrap();
        let before = disk();

        let mut dry = Store::load(&data).unwrap();
        let r = super::super::repair::rebuild_from_logs(&ch, &data, &mut dry, false, None).unwrap();
        assert_eq!(r.characters.len(), 1);
        assert_eq!(r.characters[0].removed, vec!["Ghost Entry"]);
        assert!(r.characters[0].added.is_empty());
        assert_eq!(disk(), before, "dry run: nothing written");

        let mut s = Store::load(&data).unwrap();
        super::super::repair::rebuild_from_logs(&ch, &data, &mut s, false, None).unwrap();
        s.save(&data).unwrap();
        assert_eq!(
            disk().entries.keys().collect::<Vec<_>>(),
            vec!["arms one", "imported rifle"]
        );
        let backups = crate::blueprints::dir(&data).join(super::super::repair::BACKUPS);
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);

        let mut s = Store::load(&data).unwrap();
        let r = super::super::repair::rebuild_from_logs(&ch, &data, &mut s, true, None).unwrap();
        s.save(&data).unwrap();
        assert_eq!(r.characters[0].removed, vec!["Imported Rifle"]);
        assert_eq!(disk().entries.keys().collect::<Vec<_>>(), vec!["arms one"]);
    }
}
