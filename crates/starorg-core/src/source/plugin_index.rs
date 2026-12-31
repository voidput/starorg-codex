//! The sandboxed plugins' index, the signed statement and the sticky stop list (task S5 of
//! `docs/plans/specs/plugin-sandbox.md`, sections 13 and 14).
//!
//! Data and evaluation only, as [`super::patch_repo`] is: `starorg-core` links no HTTP client
//! (the CLI and the MCP server link this crate). Requests go through
//! [`PluginIndexTransport`], implemented in `starorg-net` (`plugin_index.rs`); the signature
//! check of a statement is minisign in `starorg-plugin-host` (`statement.rs`), which then calls
//! [`parse_statement`]. The app calls it with its cargo feature `sandbox` only, for the ids of its
//! slots, each with its own [`PluginSource`].
//!
//! - **The index** ([`parse_index`]): `index.json` of one repository, read like a patch repo
//!   ([`read_index`]): the pinned numeric repository id ([`INDEX_REPO_ID`], unset until S15,
//!   and nothing is requested while it is unset), the newest commit, the file at that commit,
//!   [`MAX_INDEX_BYTES`], no token, no redirect.
//! - **No words and no links from the index.** It is not signed. Only typed, checked fields
//!   are kept (ids, versions, hashes, sizes, key ids, dates, numbers and a closed reason code);
//!   any other key is never read. The download address and the notes link are built from the
//!   slot's compiled-in repository and the checked version ([`PluginSource`]); the text a
//!   block shows is compiled in ([`ReasonCode::text`]).
//! - **The signed statement** ([`Statement`]): a fixed [`STATEMENT_KIND`], so a package
//!   signature over a package can never pass for it; the id, a rising counter, the minimum
//!   version and the lifted block ids. [`IndexState::take_statement`] keeps the highest counter
//!   seen and refuses a lower one.
//! - **The stop list is sticky** ([`IndexState`], `<data>/plugins/index-state.json`): every
//!   block entry seen is stored as it was seen; one that disappears or changes in the index
//!   lifts nothing, a changed one is added. A block goes only by its id in the `lifted` list of
//!   the newest accepted statement for that plugin, or in [`LIFTED_AT_BUILD`]. The one other
//!   way is the user's repair of a damaged file ([`IndexState::rescue`],
//!   [`IndexState::replace_damaged`]), which a file that reads refuses.
//! - **The stored listing** ([`IndexState::listing`], spec 22.6): what the last good read with a
//!   valid statement listed for an id, so that a plugin file can be held to the official list
//!   without a network.
//! - **Compiled in**: [`MIN_AT_BUILD`], [`BLOCKED_AT_BUILD`] and [`LIFTED_AT_BUILD`], empty.
//! - **Evaluation** ([`IndexState::state`]) and the times of section 14 ([`read_before_start`],
//!   [`read_due`], [`list_too_old`]) are pure functions over the times passed in.
//!
//! No input panics this module. Error texts are fixed: they never hold a byte of the index or
//! the statement.

use super::patch_repo::{CommitInfo, RepoAddr, RepoError, RepoInfo};
use crate::fsutil;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------
// Compiled-in values
// ---------------------------------------------------------------------------------------

/// The index repository (section 13).
pub const INDEX_OWNER: &str = "voidput";
pub const INDEX_NAME: &str = "starorg-codex-plugins";
/// Its numeric GitHub id. `None` until task S15 compiles the real one in: while it is unset
/// [`read_index`] refuses before any request, so no shipped build asks for the index.
pub const INDEX_REPO_ID: Option<u64> = None;

/// The relay slot's id and the public repository its releases come from (relay plugin spec,
/// sections 3 and 5: tags `v*`, assets `tools.starorg.relay-<version>.scplugin` and `.sig`).
pub const RELAY_SOURCE: PluginSource = PluginSource {
    id: "tools.starorg.relay",
    owner: "voidput",
    repo: "starorg-codex-relay",
};

/// The lowest version a fresh install or an update may have, per plugin id, carried by this
/// app release (section 13). Empty: no minimum.
pub const MIN_AT_BUILD: &[(&str, IndexVersion)] = &[];
/// Blocks this app release carries for PCs that cannot reach GitHub (section 14). Empty.
pub const BLOCKED_AT_BUILD: &[BuildBlock] = &[];
/// Block ids this app release lifts (section 14, "or an app release that lists it"). Empty.
pub const LIFTED_AT_BUILD: &[u64] = &[];

/// The one link a blocked row opens (section 14): a page in the app's own repository. The page
/// is written with the window texts (task S11); nothing shows this link before then.
pub const BLOCK_HELP_URL: &str =
    "https://github.com/voidput/starorg-codex/blob/main/docs/plugin-blocks.md";
/// What a blocked row says before the reason's text.
pub const STOPPED_PREFIX: &str = "Stopped by StarOrg: ";

// ---------------------------------------------------------------------------------------
// Sizes and times
// ---------------------------------------------------------------------------------------

/// Largest `index.json`.
pub const MAX_INDEX_BYTES: u64 = 256 * 1024;
/// Largest `statement/<id>.json`.
pub const MAX_STATEMENT_BYTES: u64 = 16 * 1024;
/// Largest `statement/<id>.json.sig` (a tauri signature is about 450 bytes).
pub const MAX_STATEMENT_SIG_BYTES: u64 = 4096;
/// Largest package the index may name (the package reader's cap, repo structure section 4).
pub const MAX_PACKAGE_BYTES: u64 = 8 * 1024 * 1024;
/// Most plugins in the index.
pub const MAX_PLUGINS: usize = 64;
/// Most versions of one plugin in the index.
pub const MAX_VERSIONS: usize = 256;
/// Most `blocked` entries in one index.
pub const MAX_BLOCKS: usize = 1024;
/// Most block ids one statement lifts.
pub const MAX_LIFTED: usize = 1024;
/// Most block entries stored. A read that would store more is refused whole, so the old list
/// stays and, after [`NETWORK_STOP_AFTER`], a network plugin stops: never fewer blocks.
pub const MAX_STORED_BLOCKS: usize = 16 * 1024;
/// Largest `index-state.json`. Checked when a read or a statement is taken, not only when the
/// file is loaded: a state that would not load again is never made, so a stop list that was
/// stored can always be read back (16384 entries of the largest size do not fit; the byte cap
/// is the one that binds first).
pub const MAX_STATE_BYTES: u64 = 4 * 1024 * 1024;
/// Most block entries a repair keeps of a damaged file: beside them every index has room.
pub const MAX_RESCUED_BLOCKS: usize = MAX_STORED_BLOCKS - MAX_BLOCKS;
/// Most bytes of them. The rest of [`MAX_STATE_BYTES`] is for the fresh index, its listing and
/// the statements of the app's few plugins.
pub const MAX_RESCUED_BYTES: u64 = 3 * 1024 * 1024;

/// Read the list before a plugin starts when the last good read is older than this (1 h).
pub const READ_BEFORE_START_AFTER: u64 = 3600;
/// Read the list this often while a plugin runs (6 h).
pub const READ_EVERY: u64 = 6 * 3600;
/// Read again this long after a failed read (30 min).
pub const RETRY_AFTER_FAILURE: u64 = 30 * 60;
/// A plugin with a network capability stops connecting when no list could be read for this
/// long (7 days).
pub const NETWORK_STOP_AFTER: u64 = 7 * 24 * 3600;
/// A last good read up to this far in the future (a clock set back a little after it) still
/// counts; further, the list counts as too old until the next read.
pub const CLOCK_SLACK: u64 = 5 * 60;

/// The index format this app reads.
pub const INDEX_FORMAT: u64 = 1;
/// The `kind` of a signed statement. A package is a zip, its signature signs the zip, so a
/// package and its signature never parse as a statement.
pub const STATEMENT_KIND: &str = "starorg-codex-plugin-statement";
/// The index file at the root of the index repository.
pub const INDEX_PATH: &str = "index.json";
const STATEMENT_DIR: &str = "statement";
/// The state file, below `<data>/plugins/`.
pub const STATE_FILE: &str = "index-state.json";
/// The damaged state file that the last repair replaced, beside [`STATE_FILE`]. Never read.
pub const DAMAGED_STATE_FILE: &str = "index-state.damaged.json";
const PLUGINS_DIR: &str = "plugins";
/// 2 since the stored listing. No shipped build wrote 1, so nothing reads it.
const STATE_SCHEMA: u32 = 2;

// ---------------------------------------------------------------------------------------
// Ids and versions (the grammar of `starorg-plugin-api`, which this crate cannot link)
// ---------------------------------------------------------------------------------------

/// The longest plugin id.
pub const MAX_ID_LEN: usize = 64;

/// A plugin id: reverse-DNS, three or more labels of `a-z`, `0-9` and `-`, at most
/// [`MAX_ID_LEN`] characters, no label empty, starting or ending with `-`, or a Windows device
/// name. The rule of `starorg_plugin_api::PluginId`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct IndexId(String);

impl IndexId {
    pub fn parse(text: &str) -> Result<IndexId, IndexError> {
        if text.is_empty() || text.len() > MAX_ID_LEN {
            return Err(IndexError::BadId);
        }
        let labels: Vec<&str> = text.split('.').collect();
        if labels.len() < 3 {
            return Err(IndexError::BadId);
        }
        for label in labels {
            let chars_ok = !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !chars_ok || label.starts_with('-') || label.ends_with('-') || is_device(label) {
                return Err(IndexError::BadId);
            }
        }
        Ok(IndexId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IndexId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for IndexId {
    type Error = IndexError;
    fn try_from(s: String) -> Result<Self, IndexError> {
        IndexId::parse(&s)
    }
}

impl From<IndexId> for String {
    fn from(id: IndexId) -> String {
        id.0
    }
}

fn is_device(label: &str) -> bool {
    let b = label.as_bytes();
    matches!(label, "con" | "prn" | "aux" | "nul")
        || ((label.starts_with("com") || label.starts_with("lpt"))
            && b.len() == 4
            && b.get(3).is_some_and(u8::is_ascii_digit))
}

/// `MAJOR.MINOR.PATCH`: three decimal numbers, no leading zeros, no suffix (the rule of
/// `starorg_plugin_api::Version`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct IndexVersion {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl IndexVersion {
    pub const ZERO: IndexVersion = IndexVersion::new(0, 0, 0);

    pub const fn new(major: u64, minor: u64, patch: u64) -> IndexVersion {
        IndexVersion {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(text: &str) -> Result<IndexVersion, IndexError> {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 {
            return Err(IndexError::BadVersion);
        }
        let mut nums = [0u64; 3];
        for (slot, part) in nums.iter_mut().zip(parts) {
            let digits_ok = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            if !digits_ok || (part.len() > 1 && part.starts_with('0')) {
                return Err(IndexError::BadVersion);
            }
            *slot = part.parse().map_err(|_| IndexError::BadVersion)?;
        }
        Ok(IndexVersion::new(nums[0], nums[1], nums[2]))
    }
}

impl fmt::Display for IndexVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl TryFrom<String> for IndexVersion {
    type Error = IndexError;
    fn try_from(s: String) -> Result<Self, IndexError> {
        IndexVersion::parse(&s)
    }
}

impl From<IndexVersion> for String {
    fn from(v: IndexVersion) -> String {
        v.to_string()
    }
}

// ---------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------

/// Why an index was refused. A closed list: the text names the rule, never a byte of the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexError {
    /// Larger than [`MAX_INDEX_BYTES`].
    TooBig,
    /// Not JSON, or not the shape of the format.
    BadJson,
    /// A format number other than [`INDEX_FORMAT`].
    WrongFormat,
    /// More than [`MAX_PLUGINS`] plugins, [`MAX_VERSIONS`] versions or [`MAX_BLOCKS`] blocks.
    TooMany,
    /// A plugin id that breaks the id rule.
    BadId,
    /// A version that is not `MAJOR.MINOR.PATCH`.
    BadVersion,
    /// A SHA-256 that is not 64 hex digits.
    BadHash,
    /// A size of 0 or above [`MAX_PACKAGE_BYTES`].
    BadSize,
    /// A key id that is not 16 hex digits.
    BadKeyId,
    /// A date that is not `YYYY-MM-DD`.
    BadDate,
    /// A block id of 0.
    BadBlockId,
    /// A version range that is neither `"all"` nor `{"from", "to"}` with `from <= to`.
    BadRange,
    /// One plugin id, or one version of a plugin, twice.
    Duplicate,
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IndexError::TooBig => "the plugin index is larger than its limit",
            IndexError::BadJson => "the plugin index is not valid JSON of the expected shape",
            IndexError::WrongFormat => "the plugin index has a format this app does not read",
            IndexError::TooMany => "the plugin index has more entries than allowed",
            IndexError::BadId => "the plugin index holds a bad plugin id",
            IndexError::BadVersion => "the plugin index holds a bad version",
            IndexError::BadHash => "the plugin index holds a bad SHA-256",
            IndexError::BadSize => "the plugin index holds a bad size",
            IndexError::BadKeyId => "the plugin index holds a bad key id",
            IndexError::BadDate => "the plugin index holds a bad date",
            IndexError::BadBlockId => "the plugin index holds a bad block id",
            IndexError::BadRange => "the plugin index holds a bad version range",
            IndexError::Duplicate => "the plugin index names one entry twice",
        })
    }
}

impl std::error::Error for IndexError {}

/// Why a statement was refused (the signature is checked before, in `starorg-plugin-host`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementError {
    /// Larger than [`MAX_STATEMENT_BYTES`].
    TooBig,
    /// Not JSON of the statement's shape (an unknown key included).
    BadJson,
    /// `kind` is not [`STATEMENT_KIND`].
    WrongKind,
    /// The id is not the plugin the statement was read for.
    WrongId,
    /// A counter of 0.
    BadCounter,
    /// `min_version` is not `MAJOR.MINOR.PATCH`.
    BadVersion,
    /// A lifted block id of 0, one twice, or more than [`MAX_LIFTED`].
    BadLifted,
    /// Storing it would make the state file larger than [`MAX_STATE_BYTES`].
    NoRoom,
    /// A counter below the highest seen.
    CounterWentBack,
    /// The highest counter seen, with other content.
    CounterReused,
}

impl fmt::Display for StatementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StatementError::TooBig => "the signed statement is larger than its limit",
            StatementError::BadJson => "the signed statement is not of the expected shape",
            StatementError::WrongKind => "the signed file is not a statement",
            StatementError::WrongId => "the signed statement is for another plugin",
            StatementError::BadCounter => "the signed statement has a bad counter",
            StatementError::BadVersion => "the signed statement has a bad minimum version",
            StatementError::BadLifted => "the signed statement has a bad list of lifted blocks",
            StatementError::NoRoom => "the plugin stop list has no room for the signed statement",
            StatementError::CounterWentBack => {
                "the signed statement is older than one already seen"
            }
            StatementError::CounterReused => {
                "the signed statement reuses a counter with other content"
            }
        })
    }
}

impl std::error::Error for StatementError {}

/// Why the state file could not be read or written, or a read could not be stored.
#[derive(Debug, thiserror::Error)]
pub enum StateError {
    /// The file exists but is too big or not of its format. The caller treats every sandboxed
    /// plugin as stopped until the user repairs it.
    #[error("the plugin stop list on disk is damaged")]
    Damaged,
    /// Whole JSON with a higher schema number: a newer app wrote it. Not damage, so it is never
    /// repaired; the plugins are stopped all the same.
    #[error("the plugin stop list on disk was written by a newer version of the app")]
    Newer,
    /// A repair of a file that reads, or of none.
    #[error("the plugin stop list on disk is not damaged")]
    NotDamaged,
    /// A read would store more than [`MAX_STORED_BLOCKS`] block entries, or make the file
    /// larger than [`MAX_STATE_BYTES`].
    #[error("the plugin stop list would hold more entries than allowed")]
    TooManyBlocks,
    #[error("plugin stop list: {0}")]
    Io(#[from] std::io::Error),
}

// ---------------------------------------------------------------------------------------
// The index
// ---------------------------------------------------------------------------------------

/// One version of a plugin as the index lists it. Only checked fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexEntry {
    pub version: IndexVersion,
    /// 64 lower-case hex digits.
    pub sha256: String,
    pub size: u64,
    /// The minisign key id, 16 upper-case hex digits.
    pub key_id: String,
    pub min_app: IndexVersion,
    /// No new install, and a warning for those who have it (section 14).
    pub yanked: bool,
}

impl IndexEntry {
    fn well_formed(&self) -> bool {
        hex_lower(&self.sha256, 64).as_ref() == Some(&self.sha256)
            && hex_lower(&self.key_id, 16)
                .map(|k| k.to_ascii_uppercase())
                .as_ref()
                == Some(&self.key_id)
            && (1..=MAX_PACKAGE_BYTES).contains(&self.size)
    }

    /// The SHA-256 as bytes.
    pub fn sha256_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, slot) in out.iter_mut().enumerate() {
            let pair = self.sha256.get(i * 2..i * 2 + 2).unwrap_or("00");
            *slot = u8::from_str_radix(pair, 16).unwrap_or(0);
        }
        out
    }
}

/// The reason a block gives: a closed list. Any other code in the index is [`Other`], which
/// has one general text.
///
/// [`Other`]: ReasonCode::Other
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasonCode {
    Security,
    Terms,
    Broken,
    Withdrawn,
    Other,
}

impl ReasonCode {
    /// The code as the index writes it; anything else is [`ReasonCode::Other`].
    pub fn from_code(code: &str) -> ReasonCode {
        match code {
            "security" => ReasonCode::Security,
            "terms" => ReasonCode::Terms,
            "broken" => ReasonCode::Broken,
            "withdrawn" => ReasonCode::Withdrawn,
            _ => ReasonCode::Other,
        }
    }

    /// The compiled-in text of the reason.
    pub const fn text(self) -> &'static str {
        match self {
            ReasonCode::Security => "a security problem was found in this version.",
            ReasonCode::Terms => "this version breaks the game's or a service's terms.",
            ReasonCode::Broken => "this version does not work as it should.",
            ReasonCode::Withdrawn => "this version was withdrawn.",
            ReasonCode::Other => "this version is stopped for now.",
        }
    }

    /// The whole line of a blocked row: [`STOPPED_PREFIX`] and [`ReasonCode::text`].
    pub fn line(self) -> String {
        format!("{STOPPED_PREFIX}{}", self.text())
    }
}

/// The versions a block covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum VersionRange {
    All,
    /// `from` to `to`, both included.
    Span {
        from: IndexVersion,
        to: IndexVersion,
    },
}

impl VersionRange {
    pub fn contains(&self, v: IndexVersion) -> bool {
        match *self {
            VersionRange::All => true,
            VersionRange::Span { from, to } => from <= v && v <= to,
        }
    }

    fn valid(&self) -> bool {
        match *self {
            VersionRange::All => true,
            VersionRange::Span { from, to } => from <= to,
        }
    }
}

/// One `blocked` entry, as seen. No text and no link.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockEntry {
    /// Never used twice.
    pub block: u64,
    pub plugin: IndexId,
    pub versions: VersionRange,
    pub reason: ReasonCode,
    /// `YYYY-MM-DD`.
    pub date: String,
}

impl BlockEntry {
    /// What the types alone do not check.
    fn well_formed(&self) -> bool {
        self.block != 0
            && self.versions.valid()
            && plain_date(&self.date).as_ref() == Some(&self.date)
    }
}

/// A block compiled into an app release ([`BLOCKED_AT_BUILD`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildBlock {
    pub block: u64,
    pub plugin: &'static str,
    pub versions: VersionRange,
    pub reason: ReasonCode,
}

/// A checked `index.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub plugins: BTreeMap<IndexId, Vec<IndexEntry>>,
    pub blocked: Vec<BlockEntry>,
}

impl Index {
    /// The entry of one version of a plugin.
    pub fn entry(&self, id: &IndexId, v: IndexVersion) -> Option<&IndexEntry> {
        self.plugins.get(id)?.iter().find(|e| e.version == v)
    }

    /// The newest version of a plugin that is not yanked, at least `minimum`, and whose
    /// `min_app` is at most `app`.
    pub fn newest_installable(
        &self,
        id: &IndexId,
        minimum: IndexVersion,
        app: IndexVersion,
    ) -> Option<&IndexEntry> {
        newest_of(self.plugins.get(id)?, minimum, app)
    }
}

fn newest_of(
    versions: &[IndexEntry],
    minimum: IndexVersion,
    app: IndexVersion,
) -> Option<&IndexEntry> {
    versions
        .iter()
        .filter(|e| !e.yanked && e.version >= minimum && e.min_app <= app)
        .max_by_key(|e| e.version)
}

/// What the last good read with a valid statement listed for one id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// When that read was, in Unix seconds.
    pub read_at: u64,
    pub versions: Vec<IndexEntry>,
}

impl Listing {
    pub fn entry(&self, v: IndexVersion) -> Option<&IndexEntry> {
        self.versions.iter().find(|e| e.version == v)
    }

    /// As [`Index::newest_installable`].
    pub fn newest_installable(
        &self,
        minimum: IndexVersion,
        app: IndexVersion,
    ) -> Option<&IndexEntry> {
        newest_of(&self.versions, minimum, app)
    }
}

#[derive(Deserialize)]
struct RawFormat {
    format: u64,
}

// Known keys only: any other key of the index (a name, a text, a URL) is skipped unread.
#[derive(Deserialize)]
struct RawIndex {
    plugins: Vec<RawPlugin>,
    blocked: Vec<RawBlock>,
}

#[derive(Deserialize)]
struct RawPlugin {
    id: String,
    versions: Vec<RawVersion>,
}

#[derive(Deserialize)]
struct RawVersion {
    version: String,
    sha256: String,
    size: u64,
    key_id: String,
    min_app: String,
    yanked: bool,
}

#[derive(Deserialize)]
struct RawBlock {
    block: u64,
    plugin: String,
    versions: serde_json::Value,
    reason: String,
    date: String,
}

/// Parses and checks `index.json`. Every known field is checked; one bad field refuses the
/// whole index (the old state stays). A reason code outside the closed list becomes
/// [`ReasonCode::Other`]. Unknown keys are never read.
pub fn parse_index(bytes: &[u8]) -> Result<Index, IndexError> {
    if bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(IndexError::TooBig);
    }
    let format: RawFormat = serde_json::from_slice(bytes).map_err(|_| IndexError::BadJson)?;
    if format.format != INDEX_FORMAT {
        return Err(IndexError::WrongFormat);
    }
    let raw: RawIndex = serde_json::from_slice(bytes).map_err(|_| IndexError::BadJson)?;
    if raw.plugins.len() > MAX_PLUGINS || raw.blocked.len() > MAX_BLOCKS {
        return Err(IndexError::TooMany);
    }
    let mut index = Index::default();
    for p in raw.plugins {
        let id = IndexId::parse(&p.id)?;
        if p.versions.len() > MAX_VERSIONS {
            return Err(IndexError::TooMany);
        }
        let mut versions: Vec<IndexEntry> = Vec::with_capacity(p.versions.len());
        for v in p.versions {
            let e = IndexEntry {
                version: IndexVersion::parse(&v.version)?,
                sha256: hex_lower(&v.sha256, 64).ok_or(IndexError::BadHash)?,
                size: v.size,
                key_id: hex_lower(&v.key_id, 16)
                    .ok_or(IndexError::BadKeyId)?
                    .to_ascii_uppercase(),
                min_app: IndexVersion::parse(&v.min_app)?,
                yanked: v.yanked,
            };
            if e.size == 0 || e.size > MAX_PACKAGE_BYTES {
                return Err(IndexError::BadSize);
            }
            if versions.iter().any(|o| o.version == e.version) {
                return Err(IndexError::Duplicate);
            }
            versions.push(e);
        }
        if index.plugins.insert(id, versions).is_some() {
            return Err(IndexError::Duplicate);
        }
    }
    for b in raw.blocked {
        if b.block == 0 {
            return Err(IndexError::BadBlockId);
        }
        let entry = BlockEntry {
            block: b.block,
            plugin: IndexId::parse(&b.plugin)?,
            versions: raw_range(&b.versions)?,
            reason: ReasonCode::from_code(&b.reason),
            date: plain_date(&b.date).ok_or(IndexError::BadDate)?,
        };
        index.blocked.push(entry);
    }
    Ok(index)
}

/// `"all"`, or `{"from": "x.y.z", "to": "x.y.z"}` with exactly those keys and `from <= to`.
fn raw_range(v: &serde_json::Value) -> Result<VersionRange, IndexError> {
    match v {
        serde_json::Value::String(s) if s == "all" => Ok(VersionRange::All),
        serde_json::Value::Object(m) if m.len() == 2 => {
            let get = |k: &str| {
                m.get(k)
                    .and_then(serde_json::Value::as_str)
                    .ok_or(IndexError::BadRange)
                    .and_then(|s| IndexVersion::parse(s).map_err(|_| IndexError::BadRange))
            };
            let r = VersionRange::Span {
                from: get("from")?,
                to: get("to")?,
            };
            if r.valid() {
                Ok(r)
            } else {
                Err(IndexError::BadRange)
            }
        }
        _ => Err(IndexError::BadRange),
    }
}

/// Exactly `len` hex digits, lower-cased.
fn hex_lower(s: &str, len: usize) -> Option<String> {
    (s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

/// `YYYY-MM-DD` with a month 01 to 12 and a day 01 to 31.
fn plain_date(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| {
        b.get(r.clone())
            .filter(|d| d.iter().all(u8::is_ascii_digit))
            .and_then(|_| s.get(r))
            .and_then(|t| t.parse::<u32>().ok())
    };
    let ok = b.len() == 10
        && b.get(4) == Some(&b'-')
        && b.get(7) == Some(&b'-')
        && digits(0..4).is_some()
        && digits(5..7).is_some_and(|m| (1..=12).contains(&m))
        && digits(8..10).is_some_and(|d| (1..=31).contains(&d));
    ok.then(|| s.to_string())
}

// ---------------------------------------------------------------------------------------
// The signed statement
// ---------------------------------------------------------------------------------------

/// A statement whose signature was checked (by `starorg-plugin-host`) and whose content
/// passed [`parse_statement`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub id: IndexId,
    pub counter: u64,
    pub min_version: IndexVersion,
    /// Block ids, sorted, each once.
    pub lifted: Vec<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStatementJson {
    kind: String,
    id: String,
    counter: u64,
    min_version: String,
    lifted: Vec<u64>,
}

/// Parses the signed bytes of `statement/<id>.json`. Call only on bytes whose signature was
/// checked first (`starorg_plugin_host::statement::verify_statement`). Strict: every key is
/// required and no other key is allowed.
pub fn parse_statement(bytes: &[u8], expected: &IndexId) -> Result<Statement, StatementError> {
    if bytes.len() as u64 > MAX_STATEMENT_BYTES {
        return Err(StatementError::TooBig);
    }
    let raw: RawStatementJson =
        serde_json::from_slice(bytes).map_err(|_| StatementError::BadJson)?;
    if raw.kind != STATEMENT_KIND {
        return Err(StatementError::WrongKind);
    }
    if raw.id != expected.as_str() {
        return Err(StatementError::WrongId);
    }
    if raw.counter == 0 {
        return Err(StatementError::BadCounter);
    }
    let min_version =
        IndexVersion::parse(&raw.min_version).map_err(|_| StatementError::BadVersion)?;
    let lifted = lifted_set(&raw.lifted).ok_or(StatementError::BadLifted)?;
    Ok(Statement {
        id: expected.clone(),
        counter: raw.counter,
        min_version,
        lifted,
    })
}

/// Sorted, each once, no 0, at most [`MAX_LIFTED`].
fn lifted_set(ids: &[u64]) -> Option<Vec<u64>> {
    if ids.len() > MAX_LIFTED || ids.contains(&0) {
        return None;
    }
    let set: BTreeSet<u64> = ids.iter().copied().collect();
    (set.len() == ids.len()).then(|| set.into_iter().collect())
}

// ---------------------------------------------------------------------------------------
// Download address and notes link
// ---------------------------------------------------------------------------------------

/// A slot's compiled-in plugin id and public repository. The download address and the notes
/// link are built from it and a checked version, never from the index (section 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PluginSource {
    pub id: &'static str,
    pub owner: &'static str,
    pub repo: &'static str,
}

impl PluginSource {
    /// `https://github.com/<owner>/<repo>/releases/download/v<version>/<id>-<version>.scplugin`.
    pub fn package_url(&self, v: IndexVersion) -> String {
        format!(
            "https://github.com/{}/{}/releases/download/v{v}/{}-{v}.scplugin",
            self.owner, self.repo, self.id
        )
    }

    /// The package's `.sig` beside it.
    pub fn signature_url(&self, v: IndexVersion) -> String {
        format!("{}.sig", self.package_url(v))
    }

    /// `https://github.com/<owner>/<repo>/releases/tag/v<version>`: the notes link of the
    /// update dialog.
    pub fn notes_url(&self, v: IndexVersion) -> String {
        format!(
            "https://github.com/{}/{}/releases/tag/v{v}",
            self.owner, self.repo
        )
    }
}

// ---------------------------------------------------------------------------------------
// Reading the index (through a transport)
// ---------------------------------------------------------------------------------------

/// The index repository.
pub fn index_addr() -> RepoAddr {
    RepoAddr {
        owner: INDEX_OWNER.into(),
        name: INDEX_NAME.into(),
    }
}

/// `statement/<id>.json`.
pub fn statement_path(id: &IndexId) -> String {
    format!("{STATEMENT_DIR}/{id}.json")
}

/// `statement/<id>.json.sig`.
pub fn statement_sig_path(id: &IndexId) -> String {
    format!("{}.sig", statement_path(id))
}

/// The only paths ever requested from the index repository: [`INDEX_PATH`], and the statement
/// and its signature of a valid id.
pub fn valid_index_path(p: &str) -> bool {
    if p == INDEX_PATH {
        return true;
    }
    let Some(rest) = p.strip_prefix("statement/") else {
        return false;
    };
    let id = rest
        .strip_suffix(".json.sig")
        .or_else(|| rest.strip_suffix(".json"));
    id.is_some_and(|i| IndexId::parse(i).is_ok())
}

/// How the index repository is reached: implemented over HTTPS in `starorg-net` (no token, no
/// redirect followed); tests use their own.
pub trait PluginIndexTransport {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError>;
    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError>;
    /// Bytes of `path` at `commit`, at most `max` bytes; `path` is one [`valid_index_path`]
    /// accepts.
    fn file(&self, a: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError>;
}

/// A statement as read, not yet checked. `Debug` shows lengths only.
#[derive(Clone, PartialEq, Eq)]
pub struct RawStatement {
    pub id: IndexId,
    pub json: Vec<u8>,
    /// Empty when the repository has no `.sig` for it.
    pub signature: Vec<u8>,
}

impl fmt::Debug for RawStatement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawStatement")
            .field("id", &self.id)
            .field("json_bytes", &self.json.len())
            .field("signature_bytes", &self.signature.len())
            .finish()
    }
}

/// One read of the index repository.
#[derive(Clone, Debug)]
pub struct IndexRead {
    pub repo_id: u64,
    pub commit: String,
    pub index: Index,
    /// The statements found for the ids asked, in their order; a missing one is left out.
    pub statements: Vec<RawStatement>,
}

/// Reads the index and the statements of `ids` at the newest commit. `expect_id` is
/// [`INDEX_REPO_ID`] (tests pass their own): `None` refuses before any request, another id
/// or name in the answer refuses the read. `keep_going` runs before every request. On any
/// error nothing is returned, so the caller's state stays as it was.
pub fn read_index(
    t: &dyn PluginIndexTransport,
    addr: &RepoAddr,
    expect_id: Option<u64>,
    ids: &[IndexId],
    keep_going: &dyn Fn() -> Result<(), String>,
) -> Result<IndexRead, RepoError> {
    let go = || keep_going().map_err(RepoError::Stopped);
    let Some(want) = expect_id else {
        return Err(RepoError::Refused(
            "no plugin index repository is compiled into this build".into(),
        ));
    };
    go()?;
    let info = t.repo(addr)?;
    let name = format!("{}/{}", addr.owner, addr.name);
    if info.id != want || info.full_name.to_ascii_lowercase() != name {
        return Err(RepoError::Refused("this is not the plugin index".into()));
    }
    go()?;
    let head = t.head_commit(addr)?;
    let commit = head.sha.to_ascii_lowercase();
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(RepoError::Refused(
            "the plugin index's commit id is bad".into(),
        ));
    }
    go()?;
    let bytes = t.file(addr, &commit, INDEX_PATH, MAX_INDEX_BYTES)?;
    let index = parse_index(&bytes).map_err(|e| RepoError::Refused(e.to_string()))?;
    let mut statements = Vec::new();
    for id in ids {
        go()?;
        let json = match t.file(addr, &commit, &statement_path(id), MAX_STATEMENT_BYTES) {
            Ok(b) => b,
            Err(RepoError::NotFound(_)) => continue,
            Err(e) => return Err(e),
        };
        go()?;
        let signature = match t.file(
            addr,
            &commit,
            &statement_sig_path(id),
            MAX_STATEMENT_SIG_BYTES,
        ) {
            Ok(b) => b,
            Err(RepoError::NotFound(_)) => Vec::new(),
            Err(e) => return Err(e),
        };
        statements.push(RawStatement {
            id: id.clone(),
            json,
            signature,
        });
    }
    Ok(IndexRead {
        repo_id: info.id,
        commit,
        index,
        statements,
    })
}

// ---------------------------------------------------------------------------------------
// When to read
// ---------------------------------------------------------------------------------------

/// The age of the last good read at `now`; `None` when there is none, or when it lies more
/// than [`CLOCK_SLACK`] ahead of `now`.
fn age(now: u64, last_good_read: Option<u64>) -> Option<u64> {
    let last = last_good_read?;
    if last > now.saturating_add(CLOCK_SLACK) {
        return None;
    }
    Some(now.saturating_sub(last))
}

/// Read the list before the plugin starts: no good read, or one older than
/// [`READ_BEFORE_START_AFTER`].
pub fn read_before_start(now: u64, last_good_read: Option<u64>) -> bool {
    age(now, last_good_read).is_none_or(|a| a >= READ_BEFORE_START_AFTER)
}

/// A read is due while the plugin runs: [`RETRY_AFTER_FAILURE`] after a failure that came
/// after the last good read, else [`READ_EVERY`] after the last good read.
/// A last good read more than [`CLOCK_SLACK`] ahead of `now` counts as none here too, so a
/// failure after a clock set back still waits [`RETRY_AFTER_FAILURE`].
pub fn read_due(now: u64, last_good_read: Option<u64>, last_failed_read: Option<u64>) -> bool {
    let good = last_good_read.filter(|g| *g <= now.saturating_add(CLOCK_SLACK));
    if let Some(f) = last_failed_read
        && good.is_none_or(|g| f >= g)
    {
        return now < f || now >= f.saturating_add(RETRY_AFTER_FAILURE);
    }
    age(now, good).is_none_or(|a| a >= READ_EVERY)
}

/// No list could be read for [`NETWORK_STOP_AFTER`] (or never): a plugin with a network
/// capability stops connecting.
pub fn list_too_old(now: u64, last_good_read: Option<u64>) -> bool {
    age(now, last_good_read).is_none_or(|a| a >= NETWORK_STOP_AFTER)
}

// ---------------------------------------------------------------------------------------
// The sticky stop list and the statement state
// ---------------------------------------------------------------------------------------

/// The newest statement accepted for one plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatementRecord {
    pub counter: u64,
    pub min_version: IndexVersion,
    pub lifted: Vec<u64>,
}

/// What the compiled-in lists are; [`AtBuild::COMPILED`] in the app, others in tests.
#[derive(Clone, Copy, Debug)]
pub struct AtBuild<'a> {
    pub min: &'a [(&'a str, IndexVersion)],
    pub blocked: &'a [BuildBlock],
    pub lifted: &'a [u64],
}

impl AtBuild<'static> {
    pub const COMPILED: AtBuild<'static> = AtBuild {
        min: MIN_AT_BUILD,
        blocked: BLOCKED_AT_BUILD,
        lifted: LIFTED_AT_BUILD,
    };
}

/// May a plugin run (section 14)?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginState {
    Allowed,
    /// A block covers this version and no signed lift names it. The row shows
    /// [`ReasonCode::line`]; there is no override.
    Blocked {
        reason: ReasonCode,
    },
    /// No list could be read for [`NETWORK_STOP_AFTER`]: a plugin with a network capability
    /// (every sandboxed plugin of 2.3: the relay slot) stops connecting and says so.
    ListTooOld,
}

/// `<data>/plugins/index-state.json`: every block entry seen, the newest statement per plugin
/// and the times of the last good and the last failed read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexState {
    schema: u32,
    pub last_good_read: Option<u64>,
    pub last_failed_read: Option<u64>,
    /// Sorted, each entry once; never shortened while the file reads.
    blocks: Vec<BlockEntry>,
    statements: BTreeMap<IndexId, StatementRecord>,
    listing: BTreeMap<IndexId, Listing>,
}

impl Default for IndexState {
    fn default() -> Self {
        Self {
            schema: STATE_SCHEMA,
            last_good_read: None,
            last_failed_read: None,
            blocks: Vec::new(),
            statements: BTreeMap::new(),
            listing: BTreeMap::new(),
        }
    }
}

/// `<data>/plugins/index-state.json`.
pub fn state_path(data: &Path) -> PathBuf {
    data.join(PLUGINS_DIR).join(STATE_FILE)
}

/// `<data>/plugins/index-state.damaged.json`.
pub fn damaged_state_path(data: &Path) -> PathBuf {
    data.join(PLUGINS_DIR).join(DAMAGED_STATE_FILE)
}

/// At most one byte more than [`MAX_STATE_BYTES`] of the state file; `None`: there is none.
fn state_bytes(data: &Path) -> Result<Option<Vec<u8>>, StateError> {
    use std::io::Read;
    let file = match std::fs::File::open(state_path(data)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(StateError::Io(e)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STATE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// Copies the state file to [`damaged_state_path`], of one over [`MAX_STATE_BYTES`] only that
/// much from its start: a huge one must not fill the disk. A copy, not a rename: without a state file the PC would count as a fresh one with no block.
fn keep_aside(data: &Path) -> std::io::Result<()> {
    use std::io::Read;
    let tmp = data
        .join(PLUGINS_DIR)
        .join(format!(".{DAMAGED_STATE_FILE}.tmp-{}", std::process::id()));
    match std::fs::remove_file(&tmp) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let copied = (|| {
        let mut from = std::fs::File::open(state_path(data))?.take(MAX_STATE_BYTES);
        let mut to = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        std::io::copy(&mut from, &mut to)?;
        to.sync_all()?;
        drop(to);
        fsutil::rename_retry(&tmp, &damaged_state_path(data))?;
        fsutil::fsync_dir(&data.join(PLUGINS_DIR))
    })();
    if copied.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    copied
}

impl IndexState {
    /// Reads the state below `data`; a missing file is a fresh state (no list read yet).
    pub fn load(data: &Path) -> Result<IndexState, StateError> {
        match state_bytes(data)? {
            Some(bytes) => IndexState::parse(&bytes),
            None => Ok(IndexState::default()),
        }
    }

    fn parse(bytes: &[u8]) -> Result<IndexState, StateError> {
        #[derive(Deserialize)]
        struct Schema {
            schema: u64,
        }
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(StateError::Damaged);
        }
        match serde_json::from_slice::<IndexState>(bytes) {
            Ok(state) if state.well_formed() => Ok(state),
            _ => Err(match serde_json::from_slice::<Schema>(bytes) {
                Ok(s) if s.schema > u64::from(STATE_SCHEMA) => StateError::Newer,
                _ => StateError::Damaged,
            }),
        }
    }

    /// What a repair starts from: a fresh state with every block entry of the damaged file that
    /// still reads. Only a damaged file has one ([`StateError::NotDamaged`], and the errors of
    /// [`IndexState::load`]). Writes nothing.
    ///
    /// - An entry is kept when the file is whole JSON and the entry passes every check of
    ///   [`IndexState::load`] by itself. It can only stop something. No entry is picked out of
    ///   text that is not JSON: nothing would say where one ends.
    /// - At most [`MAX_RESCUED_BLOCKS`] entries and [`MAX_RESCUED_BYTES`] are kept, those with
    ///   the highest block ids, so that an overfull file never leaves the fresh list no room.
    /// - No statement is kept. Its signature is not in the file, so a changed one cannot be told
    ///   from a good one, and it would do harm: lift a block, or, with a counter that is too
    ///   high, refuse every later statement for good. The listing and the times come from the
    ///   next read.
    pub fn rescue(data: &Path) -> Result<IndexState, StateError> {
        let bytes = state_bytes(data)?.ok_or(StateError::NotDamaged)?;
        match IndexState::parse(&bytes) {
            Ok(_) => return Err(StateError::NotDamaged),
            Err(StateError::Damaged) => {}
            Err(e) => return Err(e),
        }
        let mut fresh = IndexState::default();
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Ok(fresh);
        }
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let entries = json.get("blocks").and_then(serde_json::Value::as_array);
        let kept: BTreeSet<BlockEntry> = entries
            .into_iter()
            .flatten()
            .filter_map(|e| BlockEntry::deserialize(e).ok())
            .filter(BlockEntry::well_formed)
            .collect();
        let mut bytes = 0;
        for entry in kept.into_iter().rev().take(MAX_RESCUED_BLOCKS) {
            // And the comma after it.
            bytes += serde_json::to_vec(&entry).map_or(MAX_RESCUED_BYTES, |v| v.len() as u64) + 1;
            if bytes > MAX_RESCUED_BYTES {
                break;
            }
            fresh.blocks.push(entry);
        }
        fresh.blocks.reverse();
        Ok(fresh)
    }

    /// Writes this state in place of a damaged file, which is first copied to
    /// [`damaged_state_path`] (an older one there is replaced). Refused, with nothing written,
    /// when the file is not damaged. On any error the damaged file is still in its place, so
    /// there is no moment without a stop list.
    pub fn replace_damaged(&self, data: &Path) -> Result<(), StateError> {
        IndexState::rescue(data)?;
        self.encode()?;
        keep_aside(data)?;
        self.save(data)
    }

    /// Writes the state below `data`, atomically. A state larger than [`MAX_STATE_BYTES`] is
    /// refused and nothing is written, so the file on disk always loads again.
    pub fn save(&self, data: &Path) -> Result<(), StateError> {
        let bytes = self.encode()?;
        fsutil::write_atomic(&state_path(data), &bytes)?;
        Ok(())
    }

    /// The file's bytes (compact JSON); [`StateError::TooManyBlocks`] above [`MAX_STATE_BYTES`].
    fn encode(&self) -> Result<Vec<u8>, StateError> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(StateError::TooManyBlocks);
        }
        Ok(bytes)
    }

    fn well_formed(&self) -> bool {
        let sorted = self.blocks.windows(2).all(|w| matches!(w, [a, b] if a < b));
        self.schema == STATE_SCHEMA
            && self.blocks.len() <= MAX_STORED_BLOCKS
            && sorted
            && self.blocks.iter().all(BlockEntry::well_formed)
            && self
                .statements
                .values()
                .all(|r| r.counter != 0 && lifted_set(&r.lifted).as_ref() == Some(&r.lifted))
            && self.listing.values().all(|l| {
                let each: BTreeSet<_> = l.versions.iter().map(|e| e.version).collect();
                each.len() == l.versions.len() && l.versions.iter().all(IndexEntry::well_formed)
            })
    }

    /// Every block entry seen.
    pub fn blocks(&self) -> &[BlockEntry] {
        &self.blocks
    }

    /// The newest statement accepted for `id`.
    pub fn statement(&self, id: &IndexId) -> Option<&StatementRecord> {
        self.statements.get(id)
    }

    /// What the last good read with a valid statement listed for `id`; `None`: no such read, or
    /// the index did not name the id.
    pub fn listing(&self, id: &IndexId) -> Option<&Listing> {
        self.listing.get(id)
    }

    /// Stores what `index` lists for `ids`. The caller passes the ids whose statement in the
    /// same read was valid: the index itself is not signed. An id the index does not name is
    /// forgotten. Refused, with nothing changed, when the file would be larger than
    /// [`MAX_STATE_BYTES`].
    pub fn take_listing(
        &mut self,
        index: &Index,
        ids: &[IndexId],
        now: u64,
    ) -> Result<(), StateError> {
        let mut next = self.clone();
        for id in ids {
            match index.plugins.get(id) {
                Some(versions) => {
                    let versions = versions.clone();
                    let listing = Listing {
                        read_at: now,
                        versions,
                    };
                    next.listing.insert(id.clone(), listing);
                }
                None => {
                    next.listing.remove(id);
                }
            }
        }
        next.encode()?;
        *self = next;
        Ok(())
    }

    /// Stores a good read of the index: each block entry not stored exactly so is added (an
    /// entry that disappeared or changed lifts nothing), and the read time. Refused whole, with
    /// nothing changed, when the store would exceed [`MAX_STORED_BLOCKS`] entries or its file
    /// [`MAX_STATE_BYTES`].
    pub fn take_index(&mut self, index: &Index, now: u64) -> Result<(), StateError> {
        let mut all: BTreeSet<BlockEntry> = self.blocks.iter().cloned().collect();
        all.extend(index.blocked.iter().cloned());
        if all.len() > MAX_STORED_BLOCKS {
            return Err(StateError::TooManyBlocks);
        }
        let next = IndexState {
            schema: STATE_SCHEMA,
            last_good_read: Some(now),
            last_failed_read: None,
            blocks: all.into_iter().collect(),
            statements: self.statements.clone(),
            listing: self.listing.clone(),
        };
        next.encode()?;
        *self = next;
        Ok(())
    }

    /// A read that failed (network, another repository, a refused index): only the time is
    /// kept, so the next read comes [`RETRY_AFTER_FAILURE`] later. Blocks and statements stay.
    pub fn record_failure(&mut self, now: u64) {
        self.last_failed_read = Some(now);
    }

    /// Takes a checked statement: a higher counter replaces the stored one, the same counter
    /// with the same content changes nothing, and anything else is refused with nothing
    /// changed; so is one that would make the file larger than [`MAX_STATE_BYTES`].
    pub fn take_statement(&mut self, s: &Statement) -> Result<(), StatementError> {
        let rec = StatementRecord {
            counter: s.counter,
            min_version: s.min_version,
            lifted: s.lifted.clone(),
        };
        match self.statements.get(&s.id) {
            Some(old) if s.counter < old.counter => Err(StatementError::CounterWentBack),
            Some(old) if s.counter == old.counter && *old != rec => {
                Err(StatementError::CounterReused)
            }
            _ => {
                let old = self.statements.insert(s.id.clone(), rec);
                if self.encode().is_ok() {
                    return Ok(());
                }
                match old {
                    Some(o) => self.statements.insert(s.id.clone(), o),
                    None => self.statements.remove(&s.id),
                };
                Err(StatementError::NoRoom)
            }
        }
    }

    /// The lowest version a fresh install or an update of `id` may have: the highest of the
    /// signed minimum seen and the app release's minimum.
    pub fn minimum(&self, id: &IndexId, at_build: &AtBuild<'_>) -> IndexVersion {
        let signed = self
            .statements
            .get(id)
            .map(|r| r.min_version)
            .unwrap_or_default();
        let built = at_build
            .min
            .iter()
            .filter(|(p, _)| *p == id.as_str())
            .map(|(_, v)| *v)
            .max()
            .unwrap_or_default();
        signed.max(built)
    }

    /// Is block `block` of plugin `id` lifted: in the newest statement of that plugin, or in
    /// the app release's list.
    fn lifted(&self, id: &IndexId, block: u64, at_build: &AtBuild<'_>) -> bool {
        at_build.lifted.contains(&block)
            || self
                .statements
                .get(id)
                .is_some_and(|r| r.lifted.contains(&block))
    }

    /// [`IndexState::state_with`] with the compiled-in lists.
    pub fn state(
        &self,
        id: &IndexId,
        version: IndexVersion,
        now: u64,
        last_good_read: Option<u64>,
    ) -> PluginState {
        self.state_with(&AtBuild::COMPILED, id, version, now, last_good_read)
    }

    /// May version `version` of `id` run at `now`? A block (stored or compiled in) that covers
    /// it and is not lifted wins (the lowest block id gives the reason); else the list is too
    /// old after [`NETWORK_STOP_AFTER`] without a good read; else allowed.
    pub fn state_with(
        &self,
        at_build: &AtBuild<'_>,
        id: &IndexId,
        version: IndexVersion,
        now: u64,
        last_good_read: Option<u64>,
    ) -> PluginState {
        let stored = self
            .blocks
            .iter()
            .filter(|b| b.plugin == *id && b.versions.contains(version))
            .map(|b| (b.block, b.reason));
        let built = at_build
            .blocked
            .iter()
            .filter(|b| b.plugin == id.as_str() && b.versions.contains(version))
            .map(|b| (b.block, b.reason));
        let first = stored
            .chain(built)
            .filter(|(block, _)| !self.lifted(id, *block, at_build))
            .min_by_key(|(block, _)| *block);
        if let Some((_, reason)) = first {
            return PluginState::Blocked { reason };
        }
        if list_too_old(now, last_good_read) {
            return PluginState::ListTooOld;
        }
        PluginState::Allowed
    }
}

#[cfg(test)]
#[path = "plugin_index_tests.rs"]
mod tests;
