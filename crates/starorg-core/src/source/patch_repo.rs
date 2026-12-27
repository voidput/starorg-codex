//! Patch repos: `*.patch.toml` files read from public GitHub repositories (spec
//! patch-repos), so a text fix ships without an app release.
//!
//! - **Opt-in network, no client here.** `starorg-core` links no HTTP client: requests go
//!   through [`PatchRepoTransport`], implemented in `starorg-net` and called only while the
//!   download switch is on. Apply only ever reads the pinned commit from the store, so pinned
//!   patches keep applying offline and with the switch off.
//! - **What is taken.** Exactly `patch-repo.toml` in the root and `<stem>.patch.toml`
//!   directly in `patches/`, regular files only, where `<stem>` follows the patch id rule, is
//!   at most [`MAX_STEM`] characters and is not a Windows device name. A taken name of
//!   another kind (symlink, folder, submodule), names that differ only in case, and a bad
//!   stem refuse the repo; nothing else in the repository is ever requested.
//! - **Limits before download.** [`MAX_REPO_FILES`] patch files, [`crate::patch::PATCH_LIMIT`]
//!   each, [`MAX_REPO_TOML`] for `patch-repo.toml`, [`MAX_REPO_BYTES`] in all, checked on the
//!   tree listing before the first file is requested; a truncated listing refuses the repo.
//!   Each file must then have exactly its listed size and git blob SHA-1.
//! - **Identity.** A repo's numeric id is kept once known; a later answer with another id
//!   or name is refused ("this is not the repository you added"). Redirects are not
//!   followed: the transport reports them as [`RepoError::Moved`].
//! - **Store.** `<data>/patch-repos/<folder>/<commit>/`, flat, with a `meta.json`, written
//!   atomically. `<folder>` is `official` or `r-` plus 32 hex digits of the SHA-256 of the
//!   repo key ([`store_folder`]), so no text of an address becomes a path. Every read checks
//!   `meta.json` against the repo key and commit, each file against its SHA-256 and the file
//!   set against the pin's digest ([`RepoStore::open`], [`RepoFiles::read`]); then the files
//!   are parsed with [`crate::patch::parse_patch`] and the repo rules
//!   ([`crate::patch::check_repo_patch`]) on every load. A check reads every file of the pin
//!   and the candidate first ([`RepoFiles::verify`]): a set that fails is fetched again
//!   (the pin: exactly its commit, taken only with the pin's digest).
//! - **Pin and candidate** in `<data>/patch-repos.json` ([`RepoState`]). The official repo's
//!   download becomes the pin at once (and only once [`OFFICIAL_REPO_ID`] is set); an added
//!   repo's waits as the candidate until the person accepts it after a review
//!   ([`diff_sets`]). One lock ([`with_lock`]) covers every change to the state file, the
//!   store and `[patch_repos]` in `config.toml`.
//! - **Only reviewed files apply.** Accepting records the patch files the review showed
//!   ([`Reviewed`]). A pinned file the review did not show (one for a newer app, which reads
//!   only after an upgrade) stays off ([`hold_unreviewed`]) until a review that lists it is
//!   accepted: its pin's own commit is raised as the candidate ([`raise_held_reviews`]).
//! - **When.** At most every [`CHECK_INTERVAL`] per repo for the automatic checks,
//!   [`RETRY_AFTER_FAILURE`] after a failure, and no repo at all before a rate limit's reset
//!   ([`due`], [`pick_due`], [`rate_limited_until`]). The reset is GitHub's, kept apart from
//!   the repo's retry time, and at most [`MAX_RATE_LIMIT_WAIT`] ahead (a wrong answer cannot
//!   stop checks for long). The clock is a parameter.

use super::dump::{self, CachedFile, git_blob_sha1, sha256_hex};
use crate::appdirs::AppDirs;
use crate::fsutil;
use crate::patch::{LocEntry, PATCH_LIMIT, PatchFile, PatchFileError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The official repo's key.
pub const OFFICIAL_KEY: &str = "official";
pub const OFFICIAL_OWNER: &str = "voidput";
pub const OFFICIAL_NAME: &str = "starorg-codex-patches";
/// The official repo's numeric GitHub id (`voidput/starorg-codex-patches`). The app requests
/// the official repo only with an id here, and refuses a repo that answers with another id.
pub const OFFICIAL_REPO_ID: Option<u64> = Some(1_476_949_640);

/// Most patch files in one repo.
pub const MAX_REPO_FILES: usize = 500;
/// Most bytes of one repo, every taken file together.
pub const MAX_REPO_BYTES: u64 = 8 << 20;
/// Largest `patch-repo.toml`.
pub const MAX_REPO_TOML: u64 = 64 << 10;
/// Most added repos.
pub const MAX_ADDED_REPOS: usize = 20;
/// Longest patch file stem.
pub const MAX_STEM: usize = 64;
/// Seconds between automatic checks of one repo.
pub const CHECK_INTERVAL: u64 = 6 * 3600;
/// Seconds before an automatic check runs again after a failed one.
pub const RETRY_AFTER_FAILURE: u64 = 30 * 60;
/// Most added repos one automatic check covers.
pub const AUTO_CHECK_ADDED: usize = 5;
/// How long a rate-limit answer without a reset time stops requests.
pub const RATE_LIMIT_WAIT: u64 = 15 * 60;
/// The furthest ahead a rate limit's reset is believed (GitHub's window is one hour).
pub const MAX_RATE_LIMIT_WAIT: u64 = 2 * 3600;

/// The repo's description file, at its root.
pub const REPO_TOML: &str = "patch-repo.toml";
const PATCHES_DIR: &str = "patches";
const PATCH_SUFFIX: &str = ".patch.toml";
const META_JSON: &str = "meta.json";
const STATE_SCHEMA: u32 = 1;
const META_SCHEMA: u32 = 1;

/// The error of a repo whose pinned files are gone or fail their checks.
pub const STORE_CHANGED: &str = "repository content is missing or was changed on disk";
/// The error a rate-limit answer leaves on a record; its `rate_reset` is the reset time.
pub const RATE_LIMITED: &str = "GitHub's request limit is used up";
/// [`accept`]'s error when the candidate is no longer the commit the person was shown.
pub const CANDIDATE_CHANGED: &str = "the update changed since you looked at it";
/// The error of a pinned patch file the accepted review did not show ([`hold_unreviewed`]).
pub const NEEDS_REVIEW: &str = "not reviewed yet: it applies once you accept its review (in the app or with `patches repos accept`)";

// ---------------------------------------------------------------------------------------
// Addresses and keys
// ---------------------------------------------------------------------------------------

/// A part of an address as an error quotes it; a part that looks like a GitHub token (pasted
/// into the wrong field) is never repeated.
fn quoted(part: &str) -> String {
    const TOKEN_PREFIXES: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    if TOKEN_PREFIXES.iter().any(|p| {
        part.get(..p.len())
            .is_some_and(|h| h.eq_ignore_ascii_case(p))
    }) {
        "That part of the address (it looks like an access token, which goes in its own field)"
            .into()
    } else {
        format!("{part:?}")
    }
}

/// A GitHub repository, lower-cased.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct RepoAddr {
    pub owner: String,
    pub name: String,
}

impl RepoAddr {
    /// Only `https://github.com/<owner>/<name>`, with an optional trailing `/` or `.git`.
    pub fn parse(url: &str) -> Result<Self, String> {
        const HOST: &str = "https://github.com/";
        let shape = || format!("only addresses like {HOST}<owner>/<name> are accepted");
        let rest = url
            .get(..HOST.len())
            .filter(|h| h.eq_ignore_ascii_case(HOST))
            .map(|_| &url[HOST.len()..])
            .ok_or_else(shape)?;
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let rest = strip_git(rest).unwrap_or(rest);
        let (owner, name) = rest.split_once('/').ok_or_else(shape)?;
        // GitHub allows no name ending in `.git`: `x.git.git` would be stored as `x.git`
        // and read back as `x`, another repository.
        if strip_git(name).is_some() {
            return Err(format!(
                "{} is not a GitHub repository name (it may not end in .git)",
                quoted(name)
            ));
        }
        if owner.is_empty()
            || owner.len() > 39
            || !owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(format!(
                "{} is not a GitHub owner name (1 to 39 letters, digits and -)",
                quoted(owner)
            ));
        }
        if name.is_empty()
            || name.len() > 100
            || name == "."
            || name == ".."
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(format!(
                "{} is not a GitHub repository name (1 to 100 letters, digits, -, _ and .)",
                quoted(name)
            ));
        }
        Ok(Self {
            owner: owner.to_ascii_lowercase(),
            name: name.to_ascii_lowercase(),
        })
    }

    pub fn official() -> Self {
        Self {
            owner: OFFICIAL_OWNER.into(),
            name: OFFICIAL_NAME.into(),
        }
    }

    pub fn is_official(&self) -> bool {
        self.owner == OFFICIAL_OWNER && self.name == OFFICIAL_NAME
    }

    /// `official` for the official repo, else `<owner>/<name>`. An added repo's key always
    /// holds one `/` and `official` none, so they never meet.
    pub fn key(&self) -> String {
        if self.is_official() {
            OFFICIAL_KEY.into()
        } else {
            format!("{}/{}", self.owner, self.name)
        }
    }

    /// The stored form: lower case, no `.git`, no trailing slash.
    pub fn url(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.name)
    }
}

/// `s` without a trailing `.git` (any case), or `None` when it has none.
fn strip_git(s: &str) -> Option<&str> {
    let i = s.len().checked_sub(4)?;
    s.get(i..)
        .filter(|t| t.eq_ignore_ascii_case(".git"))
        .map(|_| &s[..i])
}

/// The store folder of a repo key: no text of an address ever becomes a path. 32 hex digits
/// (128 bits) of the key's SHA-256, so two keys cannot be made to share a folder.
pub fn store_folder(key: &str) -> String {
    if key == OFFICIAL_KEY {
        OFFICIAL_KEY.into()
    } else {
        format!("r-{}", &sha256_hex(key.as_bytes())[..32])
    }
}

/// A patch file stem a repo may hold: the patch id rule, 1 to [`MAX_STEM`] characters, not
/// a Windows device name.
pub fn valid_stem(s: &str) -> bool {
    let device = {
        let l = s.to_ascii_lowercase();
        matches!(l.as_str(), "con" | "prn" | "aux" | "nul")
            || ((l.starts_with("com") || l.starts_with("lpt"))
                && l.len() == 4
                && matches!(l.as_bytes()[3], b'1'..=b'9'))
    };
    !s.is_empty()
        && s.len() <= MAX_STEM
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !device
}

/// What a name in `patches/` is: `None` when it is not a patch file (never taken), else the
/// stem, or why the name refuses the repo.
///
/// Both suffixes of [`crate::patch::PATCH_SUFFIXES`] are taken: `.patch2.toml` holds a file
/// an app before 1.9.0 cannot read, and those apps leave that name alone.
fn patch_name(name: &str) -> Option<Result<&str, String>> {
    let lower = name.to_ascii_lowercase();
    if !crate::patch::PATCH_SUFFIXES
        .iter()
        .any(|s| lower.ends_with(s))
    {
        return None;
    }
    Some(match crate::patch::patch_stem(name) {
        Some(stem) if valid_stem(stem) => Ok(stem),
        // `{:?}`: the name is the repository's text and lands in records and terminals.
        _ => Err(format!(
            "{:?} is not a usable patch file name (letters, digits, - and _, at most \
             {MAX_STEM}, not a device name, ending in {PATCH_SUFFIX} or .patch2.toml)",
            format!("{PATCHES_DIR}/{name}")
        )),
    })
}

/// The count, size and name rules on a listing of `patch-repo.toml`'s size and the patch
/// files' names and sizes, before anything is read.
fn check_listing(toml_size: u64, patches: &[(&str, u64)]) -> Result<(), String> {
    if toml_size > MAX_REPO_TOML {
        return Err(format!(
            "{REPO_TOML} is {toml_size} bytes, more than the {MAX_REPO_TOML} allowed"
        ));
    }
    if patches.len() > MAX_REPO_FILES {
        return Err(format!(
            "the repository has {} patch files, more than the {MAX_REPO_FILES} allowed",
            patches.len()
        ));
    }
    for (name, size) in patches {
        match patch_name(name) {
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(e),
            None => return Err(format!("{name} is not a patch file")),
        }
        if *size > PATCH_LIMIT {
            return Err(format!(
                "{PATCHES_DIR}/{name} is {size} bytes, more than the {PATCH_LIMIT} allowed"
            ));
        }
    }
    if let Some(n) = dump::case_collision(patches.iter().map(|(n, _)| *n)) {
        return Err(format!(
            "{PATCHES_DIR}/ holds {n} twice (names that differ only in case)"
        ));
    }
    // One id, one file: `x.patch.toml` beside `x.patch2.toml` would load one id twice.
    if let Some(n) = dump::case_collision(
        patches
            .iter()
            .filter_map(|(n, _)| crate::patch::patch_stem(n)),
    ) {
        return Err(format!(
            "{PATCHES_DIR}/ holds the patch id {n} in two files (.patch.toml and .patch2.toml)"
        ));
    }
    let total = patches.iter().map(|(_, s)| *s).sum::<u64>() + toml_size;
    if total > MAX_REPO_BYTES {
        return Err(format!(
            "the repository's patches are {total} bytes, more than the {MAX_REPO_BYTES} allowed"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// patch-repo.toml
// ---------------------------------------------------------------------------------------

/// `patch-repo.toml`. Every field is text the repo's author chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RepoManifest {
    pub name: String,
    pub description: String,
    /// Patch ids that start switched off. An id that names no patch is ignored.
    pub opt_in: Vec<String>,
}

/// Unknown fields are ignored, so a later field does not lock older apps out.
#[derive(Deserialize)]
struct RawManifest {
    schema: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    opt_in: Vec<String>,
}

/// Parse and check `patch-repo.toml`; an error refuses the whole repo.
pub fn parse_manifest(text: &str) -> Result<RepoManifest, String> {
    let raw: RawManifest =
        toml::from_str(text).map_err(|e| format!("{REPO_TOML}: {}", e.message()))?;
    if raw.schema > 1 {
        return Err(format!(
            "{REPO_TOML} has schema {}: this repository needs a newer app",
            raw.schema
        ));
    }
    if raw.schema != 1 {
        return Err(format!("{REPO_TOML}: unsupported schema {}", raw.schema));
    }
    let plain = |field: &str, v: &str, max: usize| {
        if v.chars().count() > max {
            Err(format!(
                "{REPO_TOML}: {field} is longer than {max} characters"
            ))
        } else if v.chars().any(char::is_control) {
            Err(format!("{REPO_TOML}: {field} holds control characters"))
        } else {
            Ok(())
        }
    };
    plain("name", &raw.name, 80)?;
    plain("description", &raw.description, 300)?;
    if raw.opt_in.len() > MAX_REPO_FILES {
        return Err(format!(
            "{REPO_TOML}: opt_in lists more than {MAX_REPO_FILES} ids"
        ));
    }
    Ok(RepoManifest {
        name: raw.name,
        description: raw.description,
        opt_in: raw.opt_in,
    })
}

// ---------------------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------------------

/// `GET /repos/{owner}/{name}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    pub id: u64,
    pub full_name: String,
}

/// The newest commit of the default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: String,
    /// RFC 3339, as GitHub gives it.
    pub date: String,
}

/// One entry of a tree listing (not recursive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeItem {
    pub name: String,
    /// Git's file mode: `100644`, `100755` (files), `040000` (folder), `120000` (symlink),
    /// `160000` (submodule).
    pub mode: String,
    /// `blob`, `tree` or `commit`.
    pub kind: String,
    pub sha: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeListing {
    pub items: Vec<TreeItem>,
    pub truncated: bool,
}

/// A read-only GitHub access token for one private repo. `Debug` never shows it, and it has no
/// `Serialize`: it lives in the system keyring and in the one header that carries it.
#[derive(Clone, PartialEq, Eq)]
pub struct RepoToken(String);

impl RepoToken {
    /// Longest token accepted (GitHub's are 93 characters).
    const MAX: usize = 255;

    /// A fine-grained personal access token (`github_pat_...`), the only kind of GitHub token
    /// that can be limited to reading one repository. The error never holds the text given.
    pub fn parse(s: &str) -> Result<Self, String> {
        const PREFIX: &str = "github_pat_";
        let t = s.trim();
        if t.is_empty() {
            return Err("paste the access token".into());
        }
        if t.contains("PRIVATE KEY") || t.starts_with("ssh-") {
            return Err(
                "that is an SSH key; GitHub's download addresses take only an access token".into(),
            );
        }
        let ok = t.len() <= Self::MAX
            && t.strip_prefix(PREFIX).is_some_and(|r| {
                r.len() >= 20 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            });
        if ok {
            Ok(Self(t.to_string()))
        } else {
            Err(format!(
                "only a fine-grained access token is accepted (it starts with {PREFIX}); other \
                 tokens can do more than read one repository"
            ))
        }
    }

    /// The token itself: for the keyring and the request header only.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for RepoToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RepoToken([redacted])")
    }
}

/// How a patch repo is reached. Implemented over HTTPS in `starorg-net` (no redirect
/// followed; unauthenticated, or with one repo's [`RepoToken`]); tests use [`MemTransport`].
pub trait PatchRepoTransport {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError>;
    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError>;
    /// The tree `sha` (a commit's root, or a folder's tree), not recursive.
    fn tree(&self, a: &RepoAddr, sha: &str) -> Result<TreeListing, RepoError>;
    /// Bytes of `path` at `commit`, at most `max` bytes.
    fn file(&self, a: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError>;
}

/// Why a check failed. The old pin always stays.
#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    /// The content breaks a rule: a limit, a path, a hash, `patch-repo.toml`, the identity.
    #[error("{0}")]
    Refused(String),
    /// GitHub answered with a redirect: "repository moved".
    #[error("{0}")]
    Moved(String),
    /// No such repository (or it is private).
    #[error("{0}")]
    NotFound(String),
    /// A 403 or 429 with no requests left; `reset` is when GitHub allows them again (Unix
    /// seconds).
    #[error("GitHub's request limit is used up")]
    RateLimited { reset: Option<u64> },
    /// GitHub could not be reached or answered with another error.
    #[error("{0}")]
    Network(String),
    /// The caller stopped the check (a switch went off). Nothing is recorded.
    #[error("{0}")]
    Stopped(String),
    #[error("patch repo store: {0}")]
    Io(#[from] std::io::Error),
}

// ---------------------------------------------------------------------------------------
// patch-repos.json
// ---------------------------------------------------------------------------------------

/// A commit with the digest of its file set ([`digest`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinRef {
    pub commit: String,
    pub digest: String,
    /// The commit's date (RFC 3339).
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoRecord {
    /// GitHub's numeric id, stored at the first download.
    #[serde(default)]
    pub repo_id: Option<u64>,
    /// What apply reads.
    #[serde(default)]
    pub pin: Option<PinRef>,
    /// Downloaded and checked, waiting for a review (added repos only).
    #[serde(default)]
    pub candidate: Option<PinRef>,
    /// Unix seconds of the last check, failed or not.
    #[serde(default)]
    pub checked_at: u64,
    /// After a failure: no automatic check before this (Unix seconds).
    #[serde(default)]
    pub retry_at: u64,
    /// After a rate-limit answer: GitHub's reset (Unix seconds, at most
    /// [`MAX_RATE_LIMIT_WAIT`] ahead). No repo is requested before it, Check now included.
    #[serde(default)]
    pub rate_reset: u64,
    /// The last check's error; empty when it worked.
    #[serde(default)]
    pub error: String,
    /// What the accepted review of the pin showed. `None` on a pin accepted before this was
    /// recorded ([`hold_unreviewed`] has a rule for those).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Reviewed>,
}

/// The patch files a review showed, recorded when it is accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviewed {
    /// The commit reviewed.
    pub commit: String,
    /// The app version that showed the review.
    #[serde(default)]
    pub app: String,
    /// The patch files that read and were shown, by file name: their SHA-256. A file the
    /// app could not read then (for a newer app) is not here.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// `<data>/patch-repos.json`, by repo key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoState {
    #[serde(default = "state_schema")]
    pub schema: u32,
    #[serde(default)]
    pub repos: BTreeMap<String, RepoRecord>,
}

fn state_schema() -> u32 {
    STATE_SCHEMA
}

impl Default for RepoState {
    fn default() -> Self {
        Self {
            schema: STATE_SCHEMA,
            repos: BTreeMap::new(),
        }
    }
}

impl RepoState {
    pub fn load(dirs: &AppDirs) -> std::io::Result<Self> {
        Ok(fsutil::read_json(&dirs.patch_repos_json())?.unwrap_or_default())
    }

    /// Write atomically. Call under [`with_lock`].
    pub fn save(&self, dirs: &AppDirs) -> std::io::Result<()> {
        fsutil::write_json(&dirs.patch_repos_json(), self)
    }
}

/// How long [`with_lock`] waits for another process to finish its change.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Run `f` holding `<data>/locks/patch-repos.lock`. Changes to `patch-repos.json`, the store
/// and `[patch_repos]` in `config.toml` are short, so a held lock is waited for (a little);
/// network requests never run under it.
pub fn with_lock<T>(dirs: &AppDirs, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let until = std::time::Instant::now() + LOCK_WAIT;
    let _lock = loop {
        match crate::lock::try_lock(&dirs.patch_repos_lock()) {
            Ok(l) => break l,
            Err(crate::lock::LockError::Held(_)) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(crate::lock::LockError::Held(_)) => {
                return Err(
                    "another StarOrg Codex process is changing patch repositories; try again"
                        .into(),
                );
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    f()
}

/// Change `[patch_repos]` in `config.toml`: read, change, write under the lock.
pub fn update_config<T>(
    dirs: &AppDirs,
    f: impl FnOnce(&mut crate::config::PatchRepos) -> Result<T, String>,
) -> Result<T, String> {
    with_lock(dirs, || {
        let mut cfg = crate::config::Config::load(dirs).map_err(|e| e.to_string())?;
        let out = f(&mut cfg.patch_repos)?;
        cfg.write_locked(dirs).map_err(|e| e.to_string())?;
        Ok(out)
    })
}

/// Load the state, change it and save it, under the lock.
fn update_state<T>(
    dirs: &AppDirs,
    f: impl FnOnce(&mut RepoState) -> Result<T, String>,
) -> Result<T, String> {
    with_lock(dirs, || {
        let mut st = RepoState::load(dirs).map_err(|e| e.to_string())?;
        let out = f(&mut st)?;
        st.save(dirs).map_err(|e| e.to_string())?;
        Ok(out)
    })
}

// ---------------------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------------------

/// `meta.json` of one stored commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoMeta {
    pub schema: u32,
    pub key: String,
    pub repo_id: Option<u64>,
    pub commit: String,
    pub date: String,
    pub files: BTreeMap<String, CachedFile>,
    /// Unix seconds.
    pub fetched_at: u64,
}

/// The digest of a file set: SHA-256 over the sorted `name:sha256` lines.
pub fn digest(files: &BTreeMap<String, CachedFile>) -> String {
    let lines: String = files
        .iter()
        .map(|(n, f)| format!("{n}:{}\n", f.sha256))
        .collect();
    sha256_hex(lines.as_bytes())
}

/// A commit id as git prints it: 40 lower-case hex digits (it names a store folder).
fn valid_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The checked files of one stored commit.
#[derive(Debug, Clone)]
pub struct RepoFiles {
    pub dir: PathBuf,
    pub meta: RepoMeta,
}

impl RepoFiles {
    /// Read a file and check it against its size and SHA-256 in `meta.json`.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let want = self
            .meta
            .files
            .get(name)
            .ok_or_else(|| format!("{name} is not in the stored set"))?;
        let bytes = std::fs::read(self.dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if bytes.len() as u64 != want.size || sha256_hex(&bytes) != want.sha256 {
            return Err(format!("stored {name} does not match its checksum"));
        }
        Ok(bytes)
    }

    pub fn digest(&self) -> String {
        digest(&self.meta.files)
    }

    /// Read every file of the set and check it against its size and SHA-256: a file deleted
    /// or changed by hand fails here, not only when a load reaches it.
    pub fn verify(&self) -> Result<(), String> {
        for name in self.meta.files.keys() {
            self.read(name).map_err(|_| STORE_CHANGED.to_string())?;
        }
        Ok(())
    }
}

/// The store of downloaded commits: `<root>/<folder>/<commit>/`.
#[derive(Debug, Clone)]
pub struct RepoStore {
    pub root: PathBuf,
}

static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A commit being written: files go to a temp dir as they arrive; [`RepoStaging::finish`]
/// writes `meta.json` and renames it into place. Dropped unfinished, the temp dir is removed.
pub struct RepoStaging {
    tmp: PathBuf,
    dir: PathBuf,
    files: BTreeMap<String, CachedFile>,
    done: bool,
}

/// A name a stored set may hold: `patch-repo.toml` or a usable patch file name.
fn storable(name: &str) -> bool {
    name == REPO_TOML || matches!(patch_name(name), Some(Ok(_)))
}

impl RepoStaging {
    /// Write one checked file (fsynced) and record its sums.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), RepoError> {
        if !storable(name) || self.files.keys().any(|k| k.eq_ignore_ascii_case(name)) {
            return Err(RepoError::Refused(format!("bad file name {name}")));
        }
        let mut f = std::fs::File::create(self.tmp.join(name))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        self.files.insert(
            name.to_string(),
            CachedFile {
                git_sha1: git_blob_sha1(bytes),
                sha256: sha256_hex(bytes),
                size: bytes.len() as u64,
            },
        );
        Ok(())
    }

    /// The digest of the files written so far.
    pub fn digest(&self) -> String {
        digest(&self.files)
    }

    /// Write `meta.json` (its `files` are the ones added) and move the set into place.
    pub fn finish(mut self, mut meta: RepoMeta) -> Result<RepoFiles, RepoError> {
        meta.files = std::mem::take(&mut self.files);
        let r = (|| -> std::io::Result<()> {
            let mut f = std::fs::File::create(self.tmp.join(META_JSON))?;
            f.write_all(&serde_json::to_vec_pretty(&meta)?)?;
            f.sync_all()?;
            // Windows refuses to rename a folder with a file open in it.
            drop(f);
            if self.dir.exists() {
                std::fs::remove_dir_all(&self.dir)?;
            }
            fsutil::rename_retry(&self.tmp, &self.dir)
        })();
        r?;
        self.done = true;
        Ok(RepoFiles {
            dir: self.dir.clone(),
            meta,
        })
    }
}

impl Drop for RepoStaging {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_dir_all(&self.tmp);
        }
    }
}

impl RepoStore {
    pub fn new(dirs: &AppDirs) -> Self {
        Self {
            root: dirs.patch_repos_dir(),
        }
    }

    fn repo_dir(&self, key: &str) -> PathBuf {
        self.root.join(store_folder(key))
    }

    /// The pinned (or candidate) set of `key`, after checking that `meta.json` names this
    /// repo and commit, that its names and sizes follow the rules and that its digest is the
    /// pin's. File contents are checked as they are read ([`RepoFiles::read`]).
    pub fn open(&self, key: &str, pin: &PinRef) -> Result<RepoFiles, String> {
        if !valid_commit(&pin.commit) {
            return Err(STORE_CHANGED.into());
        }
        let dir = self.repo_dir(key).join(&pin.commit);
        let meta: RepoMeta = fsutil::read_limited(&dir.join(META_JSON), 1 << 20)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| STORE_CHANGED.to_string())?;
        let toml = meta.files.get(REPO_TOML).map(|f| f.size);
        let patches: Vec<(&str, u64)> = meta
            .files
            .iter()
            .filter(|(n, _)| n.as_str() != REPO_TOML)
            .map(|(n, f)| (n.as_str(), f.size))
            .collect();
        let ok = meta.key == key
            && meta.commit == pin.commit
            && toml.is_some_and(|s| check_listing(s, &patches).is_ok())
            && digest(&meta.files) == pin.digest;
        if !ok {
            return Err(STORE_CHANGED.into());
        }
        Ok(RepoFiles { dir, meta })
    }

    /// Start writing `<folder>/<commit>` in a temp dir unique to this download.
    pub fn begin(&self, key: &str, commit: &str) -> Result<RepoStaging, RepoError> {
        if !valid_commit(commit) {
            return Err(RepoError::Refused(format!("bad commit id {commit:?}")));
        }
        let parent = self.repo_dir(key);
        std::fs::create_dir_all(&parent)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!("{commit}.tmp-{}-{nanos}-{seq}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        Ok(RepoStaging {
            tmp,
            dir: parent.join(commit),
            files: BTreeMap::new(),
            done: false,
        })
    }

    /// Delete every commit folder of `key` but `keep`, and temp dirs of crashed downloads
    /// older than an hour.
    pub fn prune(&self, key: &str, keep: &[&str]) {
        for e in std::fs::read_dir(self.repo_dir(key))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if dump::is_tmp(&name) {
                dump::prune_tmp(&e.path());
            } else if !keep.contains(&name.as_str()) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    /// Delete the whole store folder of `key`.
    pub fn remove(&self, key: &str) -> std::io::Result<()> {
        match std::fs::remove_dir_all(self.repo_dir(key)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Reading a set
// ---------------------------------------------------------------------------------------

/// The parsed content of one commit.
#[derive(Debug, Clone, Default)]
pub struct RepoSet {
    pub manifest: RepoManifest,
    /// (file name, patch, SHA-256 of the file), by file name.
    pub patches: Vec<(String, PatchFile, String)>,
    /// Files skipped with their error (named by file name); the others apply.
    pub errors: Vec<PatchFileError>,
}

/// One patch file through `parse_patch` and the repo rules.
fn parse_one(name: &str, bytes: Vec<u8>) -> Result<(PatchFile, String), String> {
    let sha = sha256_hex(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| "not valid UTF-8".to_string())?;
    let p = crate::patch::parse_patch(name, &text)?;
    crate::patch::check_repo_patch(&p)?;
    Ok((p, sha))
}

/// Push one parsed file into `set`.
fn add_parsed(set: &mut RepoSet, name: &str, r: Result<(PatchFile, String), String>) {
    match r {
        Ok((p, sha)) => set.patches.push((name.to_string(), p, sha)),
        Err(error) => set.errors.push(PatchFileError::new(name, error)),
    }
}

/// Parse a stored set. A file that fails its checksum, or a `patch-repo.toml` that breaks a
/// rule, fails the whole set; a patch file that does not parse or breaks a repo rule is
/// listed in `errors` and the others are used.
pub fn load_set(files: &RepoFiles) -> Result<RepoSet, String> {
    let read = |n: &str| files.read(n).map_err(|_| STORE_CHANGED.to_string());
    let toml = String::from_utf8(read(REPO_TOML)?)
        .map_err(|_| format!("{REPO_TOML} is not valid UTF-8"))?;
    let mut set = RepoSet {
        manifest: parse_manifest(&toml)?,
        ..Default::default()
    };
    for name in files.meta.files.keys().filter(|n| n.as_str() != REPO_TOML) {
        let bytes = read(name)?;
        add_parsed(&mut set, name, parse_one(name, bytes));
    }
    Ok(set)
}

/// Check a repo's working copy (`patches check <dir>`): `<dir>/patch-repo.toml` and
/// `<dir>/patches/*.patch.toml` with the same limits and path rules as a download. Reads no
/// data folder. An `Err` is a rule that refuses the repo; per-file errors are in `errors`.
pub fn check_dir(dir: &Path) -> Result<RepoSet, String> {
    let regular = |p: &Path, shown: &str| -> Result<u64, String> {
        let m = std::fs::symlink_metadata(p).map_err(|e| format!("{shown}: {e}"))?;
        if m.file_type().is_file() {
            Ok(m.len())
        } else {
            Err(format!("{shown} is not a regular file"))
        }
    };
    let toml_path = dir.join(REPO_TOML);
    let toml_size = regular(&toml_path, REPO_TOML)?;
    let mut patches: Vec<(String, u64)> = Vec::new();
    let pdir = dir.join(PATCHES_DIR);
    match std::fs::symlink_metadata(&pdir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{PATCHES_DIR}: {e}")),
        Ok(m) if !m.file_type().is_dir() => {
            return Err(format!("{PATCHES_DIR} is not a folder"));
        }
        Ok(_) => {
            let rd = std::fs::read_dir(&pdir).map_err(|e| format!("{PATCHES_DIR}: {e}"))?;
            for e in rd {
                let e = e.map_err(|e| format!("{PATCHES_DIR}: {e}"))?;
                let name = e
                    .file_name()
                    .into_string()
                    .map_err(|n| format!("{PATCHES_DIR}/{n:?} is not a usable file name"))?;
                if patch_name(&name).is_none() {
                    continue;
                }
                let size = regular(&e.path(), &format!("{PATCHES_DIR}/{name}"))?;
                patches.push((name, size));
            }
        }
    }
    patches.sort();
    let listing: Vec<(&str, u64)> = patches.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    check_listing(toml_size, &listing)?;
    let read = |p: &Path, limit: u64| -> Result<Vec<u8>, String> {
        fsutil::read_limited(p, limit)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{} is gone", p.display()))
    };
    let toml = String::from_utf8(read(&toml_path, MAX_REPO_TOML)?)
        .map_err(|_| format!("{REPO_TOML} is not valid UTF-8"))?;
    let mut set = RepoSet {
        manifest: parse_manifest(&toml)?,
        ..Default::default()
    };
    for (name, _) in &patches {
        let r = read(&pdir.join(name), PATCH_LIMIT).and_then(|b| parse_one(name, b));
        add_parsed(&mut set, name, r);
    }
    Ok(set)
}

// ---------------------------------------------------------------------------------------
// Download
// ---------------------------------------------------------------------------------------

/// What a download did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The newest commit is one already known (the pin or the candidate): 2 requests.
    Unchanged { repo_id: u64 },
    /// A new commit was downloaded, checked and stored.
    Stored { repo_id: u64, pin: PinRef },
}

fn is_file_mode(i: &TreeItem) -> bool {
    i.kind == "blob" && matches!(i.mode.as_str(), "100644" | "100755")
}

/// A download that is checked and written to a temp folder, not moved into the store yet.
enum Downloaded {
    Unchanged {
        repo_id: u64,
    },
    Staged {
        repo_id: u64,
        pin: PinRef,
        /// The temp folder and the `meta.json` it gets.
        set: Box<(RepoStaging, RepoMeta)>,
    },
}

impl Downloaded {
    /// Move a staged set into the store (it replaces a damaged folder of the same commit).
    fn finish(self) -> Result<Fetched, RepoError> {
        Ok(match self {
            Downloaded::Unchanged { repo_id } => Fetched::Unchanged { repo_id },
            Downloaded::Staged { repo_id, pin, set } => {
                let (staging, meta) = *set;
                staging.finish(meta)?;
                Fetched::Stored { repo_id, pin }
            }
        })
    }
}

/// Download, check and store the newest commit of `addr` (or, with `only_commit`, exactly
/// that pinned commit again, which must give the pin's digest). `expect_id` is the repo's
/// stored numeric id; `known` the commits already pinned or waiting, which end the check
/// after two requests. `keep_going` runs before every request; an `Err` from it stops the
/// download and nothing is stored. [`check_one`] does the same but moves the set into the
/// store under the patch-repos lock.
#[allow(clippy::too_many_arguments)]
pub fn fetch(
    transport: &dyn PatchRepoTransport,
    store: &RepoStore,
    addr: &RepoAddr,
    key: &str,
    expect_id: Option<u64>,
    known: &[&str],
    only_commit: Option<&PinRef>,
    keep_going: &dyn Fn() -> Result<(), String>,
) -> Result<Fetched, RepoError> {
    download(
        transport,
        store,
        addr,
        key,
        expect_id,
        known,
        only_commit,
        keep_going,
    )?
    .finish()
}

#[allow(clippy::too_many_arguments)]
fn download(
    transport: &dyn PatchRepoTransport,
    store: &RepoStore,
    addr: &RepoAddr,
    key: &str,
    expect_id: Option<u64>,
    known: &[&str],
    only_commit: Option<&PinRef>,
    keep_going: &dyn Fn() -> Result<(), String>,
) -> Result<Downloaded, RepoError> {
    let go = || keep_going().map_err(RepoError::Stopped);
    let refused = |m: String| Err(RepoError::Refused(m));
    go()?;
    let info = transport.repo(addr)?;
    let want_name = format!("{}/{}", addr.owner, addr.name);
    if info.full_name.to_ascii_lowercase() != want_name || expect_id.is_some_and(|i| i != info.id) {
        return refused("this is not the repository you added".into());
    }
    let (commit, date) = match only_commit {
        Some(p) => (p.commit.clone(), p.date.clone()),
        None => {
            go()?;
            let head = transport.head_commit(addr)?;
            let sha = head.sha.to_ascii_lowercase();
            if !valid_commit(&sha) {
                return refused(format!("bad commit id {:?}", head.sha));
            }
            if known.contains(&sha.as_str()) {
                return Ok(Downloaded::Unchanged { repo_id: info.id });
            }
            (sha, head.date)
        }
    };
    if !valid_commit(&commit) {
        return refused(format!("bad commit id {commit:?}"));
    }

    go()?;
    let root = transport.tree(addr, &commit)?;
    if root.truncated {
        return refused("the repository's file list is too long to check".into());
    }
    let toml = match root.items.iter().find(|i| i.name == REPO_TOML) {
        Some(i) if is_file_mode(i) => i.clone(),
        Some(_) => return refused(format!("{REPO_TOML} is not a regular file")),
        None => return refused(format!("the repository has no {REPO_TOML}")),
    };
    let mut taken: Vec<(String, TreeItem)> = vec![(REPO_TOML.to_string(), toml.clone())];
    match root.items.iter().find(|i| i.name == PATCHES_DIR) {
        None => {}
        Some(i) if i.kind == "tree" && i.mode == "040000" => {
            go()?;
            let sub = transport.tree(addr, &i.sha)?;
            if sub.truncated {
                return refused(format!(
                    "the {PATCHES_DIR} folder's list is too long to check"
                ));
            }
            for item in &sub.items {
                match patch_name(&item.name) {
                    None => continue,
                    Some(Err(e)) => return refused(e),
                    Some(Ok(_)) if !is_file_mode(item) => {
                        return refused(format!(
                            "{PATCHES_DIR}/{} is not a regular file",
                            item.name
                        ));
                    }
                    Some(Ok(_)) => {
                        taken.push((format!("{PATCHES_DIR}/{}", item.name), item.clone()))
                    }
                }
            }
        }
        Some(_) => return refused(format!("{PATCHES_DIR} is not a folder")),
    }
    let listing: Vec<(&str, u64)> = taken[1..]
        .iter()
        .map(|(_, i)| (i.name.as_str(), i.size))
        .collect();
    check_listing(toml.size, &listing).map_err(RepoError::Refused)?;

    let mut staging = store.begin(key, &commit)?;
    for (path, item) in &taken {
        go()?;
        let bytes = transport.file(addr, &commit, path, item.size)?;
        if bytes.len() as u64 != item.size || !git_blob_sha1(&bytes).eq_ignore_ascii_case(&item.sha)
        {
            return refused(format!("{path} does not match its listed hash at {commit}"));
        }
        if path == REPO_TOML {
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| RepoError::Refused(format!("{REPO_TOML} is not valid UTF-8")))?;
            parse_manifest(text).map_err(RepoError::Refused)?;
        }
        staging.add(&item.name, &bytes)?;
    }
    let digest = staging.digest();
    if let Some(p) = only_commit
        && digest != p.digest
    {
        return refused("the pinned commit's files are not the ones accepted".into());
    }
    let meta = RepoMeta {
        schema: META_SCHEMA,
        key: key.to_string(),
        repo_id: Some(info.id),
        commit: commit.clone(),
        date: date.clone(),
        files: BTreeMap::new(),
        fetched_at: fsutil::unix_now(),
    };
    Ok(Downloaded::Staged {
        repo_id: info.id,
        pin: PinRef {
            commit,
            digest,
            date,
        },
        set: Box::new((staging, meta)),
    })
}

// ---------------------------------------------------------------------------------------
// When to check
// ---------------------------------------------------------------------------------------

/// An automatic check of this repo may run at `now`.
pub fn due(rec: &RepoRecord, now: u64) -> bool {
    if rec.error.is_empty() {
        now >= rec.checked_at.saturating_add(CHECK_INTERVAL)
    } else {
        now >= rec.retry_at
    }
}

/// The repos an automatic check covers, in order: the official one (when it is in `keys`
/// and due), then at most [`AUTO_CHECK_ADDED`] due added ones, longest unchecked first.
/// `keys` are the switched-on repos in list order. Nothing during a rate limit.
pub fn pick_due(state: &RepoState, keys: &[&str], now: u64) -> Vec<String> {
    if rate_limited_until(state, now).is_some() {
        return Vec::new();
    }
    let rec = |k: &str| state.repos.get(k).cloned().unwrap_or_default();
    let mut out: Vec<String> = keys
        .iter()
        .filter(|k| **k == OFFICIAL_KEY && due(&rec(k), now))
        .map(|k| k.to_string())
        .collect();
    let mut added: Vec<(u64, &str)> = keys
        .iter()
        .filter(|k| **k != OFFICIAL_KEY)
        .map(|k| (rec(k), *k))
        .filter(|(r, _)| due(r, now))
        .map(|(r, k)| (r.checked_at, k))
        .collect();
    added.sort_by_key(|(t, _)| *t);
    out.extend(
        added
            .into_iter()
            .take(AUTO_CHECK_ADDED)
            .map(|(_, k)| k.to_string()),
    );
    out
}

/// A check that worked.
pub fn record_ok(rec: &mut RepoRecord, now: u64) {
    rec.checked_at = now;
    rec.retry_at = 0;
    rec.rate_reset = 0;
    rec.error.clear();
}

/// A check that failed: this repo's automatic check is tried again after
/// [`RETRY_AFTER_FAILURE`]. A rate-limit answer also keeps GitHub's reset (without one,
/// [`RATE_LIMIT_WAIT`] from now; never more than [`MAX_RATE_LIMIT_WAIT`] ahead), which stops
/// every repo until then ([`rate_limited_until`]).
pub fn record_err(rec: &mut RepoRecord, now: u64, e: &RepoError) {
    rec.checked_at = now;
    rec.retry_at = now.saturating_add(RETRY_AFTER_FAILURE);
    rec.rate_reset = 0;
    rec.error = e.to_string();
    if let RepoError::RateLimited { reset } = e {
        rec.error = RATE_LIMITED.into();
        let latest = now.saturating_add(MAX_RATE_LIMIT_WAIT);
        rec.rate_reset = reset
            .unwrap_or(now.saturating_add(RATE_LIMIT_WAIT))
            .min(latest);
        rec.retry_at = rec.retry_at.max(rec.rate_reset);
    }
}

/// GitHub's reset of its request limit, last seen used up; `None` when it is not in force at
/// `now`. No repo is requested before then, Check now included.
pub fn rate_limited_until(state: &RepoState, now: u64) -> Option<u64> {
    state
        .repos
        .values()
        .filter(|r| r.rate_reset > now)
        .map(|r| r.rate_reset)
        .max()
}

// ---------------------------------------------------------------------------------------
// Checks, accept, remove
// ---------------------------------------------------------------------------------------

/// The repo one check is for.
#[derive(Debug, Clone)]
pub struct RepoTarget {
    pub key: String,
    pub addr: RepoAddr,
    pub official: bool,
}

impl RepoTarget {
    pub fn official() -> Self {
        Self {
            key: OFFICIAL_KEY.into(),
            addr: RepoAddr::official(),
            official: true,
        }
    }

    pub fn added(addr: RepoAddr) -> Self {
        Self {
            key: addr.key(),
            addr,
            official: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckResult {
    /// The official repo while its id is not compiled in: nothing was requested.
    NotPublished,
    /// Nothing new.
    Unchanged,
    /// The official repo's new commit, pinned at once.
    Pinned(PinRef),
    /// An added repo's new commit, waiting for a review.
    Candidate(PinRef),
    /// The pinned files were missing or changed; the same commit was fetched again and
    /// matched the pin.
    Restored(PinRef),
}

fn io_err(m: String) -> RepoError {
    RepoError::Io(std::io::Error::other(m))
}

/// Record a check of `key` that failed before any request (a private repo without its token).
pub fn record_failure(dirs: &AppDirs, key: &str, now: u64, e: &RepoError) -> Result<(), String> {
    update_state(dirs, |st| {
        record_err(st.repos.entry(key.into()).or_default(), now, e);
        Ok(())
    })
}

/// Check one repo now (the caller decides whether it is due; [`pick_due`]). Records the
/// result in `patch-repos.json`. `official_id` is [`OFFICIAL_REPO_ID`] (tests pass their own).
pub fn check_one(
    dirs: &AppDirs,
    transport: &dyn PatchRepoTransport,
    target: &RepoTarget,
    official_id: Option<u64>,
    now: u64,
    keep_going: &dyn Fn() -> Result<(), String>,
) -> Result<CheckResult, RepoError> {
    if target.official && official_id.is_none() {
        return Ok(CheckResult::NotPublished);
    }
    let state = RepoState::load(dirs)?;
    if let Some(reset) = rate_limited_until(&state, now) {
        return Err(RepoError::RateLimited { reset: Some(reset) });
    }
    let rec = state.repos.get(&target.key).cloned().unwrap_or_default();
    let expect_id = if target.official {
        official_id
    } else {
        rec.repo_id
    };
    let store = RepoStore::new(dirs);
    // Every file of a stored set is read and checked, not only `meta.json`: a pinned file
    // deleted or changed by hand makes the pin "missing" (its commit is fetched again), a
    // damaged candidate is downloaded again.
    let intact = |p: &PinRef| store.open(&target.key, p).and_then(|f| f.verify()).is_ok();
    let missing = rec.pin.as_ref().filter(|p| !intact(p));
    let damaged = rec.candidate.as_ref().filter(|c| !intact(c));
    let known: Vec<&str> = [&rec.pin, &rec.candidate]
        .into_iter()
        .flatten()
        .filter(|p| Some(*p) != damaged)
        .map(|p| p.commit.as_str())
        .collect();
    let got = download(
        transport,
        &store,
        &target.addr,
        &target.key,
        expect_id,
        &known,
        missing,
        keep_going,
    );
    let key = target.key.as_str();
    let fail = |e: RepoError| -> Result<CheckResult, RepoError> {
        update_state(dirs, |st| {
            record_err(st.repos.entry(key.into()).or_default(), now, &e);
            Ok(())
        })
        .map_err(io_err)?;
        Err(e)
    };
    let downloaded = match got {
        Err(e @ RepoError::Stopped(_)) => return Err(e),
        Err(e) => return fail(e),
        Ok(d) => d,
    };
    // The set moves into the store under the lock (a restore replaces the damaged folder of
    // the pin), together with the record and the pruning.
    let done = update_state(dirs, |st| {
        let fetched = match downloaded.finish() {
            Ok(f) => f,
            Err(e) => return Ok(Err(e)),
        };
        let r = st.repos.entry(key.into()).or_default();
        record_ok(r, now);
        if damaged.is_some() && r.candidate.as_ref() == damaged {
            r.candidate = None;
        }
        let (repo_id, out) = match fetched {
            Fetched::Unchanged { repo_id } => (repo_id, CheckResult::Unchanged),
            Fetched::Stored { repo_id, pin } if missing.is_some() => {
                (repo_id, CheckResult::Restored(pin))
            }
            Fetched::Stored { repo_id, pin } if target.official => {
                r.pin = Some(pin.clone());
                r.candidate = None;
                (repo_id, CheckResult::Pinned(pin))
            }
            Fetched::Stored { repo_id, pin } => {
                r.candidate = Some(pin.clone());
                (repo_id, CheckResult::Candidate(pin))
            }
        };
        r.repo_id = Some(repo_id);
        let keep: Vec<&str> = [&r.pin, &r.candidate]
            .into_iter()
            .flatten()
            .map(|p| p.commit.as_str())
            .collect();
        store.prune(key, &keep);
        Ok(Ok(out))
    })
    .map_err(io_err)?;
    let out = done.or_else(fail)?;
    // Nothing new, but the pin may hold a file that reads only now (after an upgrade).
    if out == CheckResult::Unchanged
        && !target.official
        && raise_held_reviews(dirs)
            .map_err(io_err)?
            .iter()
            .any(|k| k == key)
        && let Some(pin) = RepoState::load(dirs)?
            .repos
            .get(key)
            .and_then(|r| r.candidate.clone())
    {
        return Ok(CheckResult::Candidate(pin));
    }
    Ok(out)
}

/// Accept the waiting candidate of `key` as its pin. `commit` is the one the person was
/// shown: when the candidate changed since, nothing is accepted. The patch files that read
/// now (the ones the review showed) are recorded as reviewed; only they apply.
pub fn accept(dirs: &AppDirs, key: &str, commit: &str) -> Result<(), String> {
    update_state(dirs, |st| {
        let r = st
            .repos
            .get_mut(key)
            .ok_or_else(|| format!("no update of {key} is waiting"))?;
        let c = match r.candidate.clone() {
            Some(c) if c.commit == commit => c,
            _ => return Err(CANDIDATE_CHANGED.into()),
        };
        let store = RepoStore::new(dirs);
        let set = store.open(key, &c).and_then(|f| load_set(&f))?;
        r.reviewed = Some(Reviewed {
            commit: c.commit.clone(),
            app: crate::patch::this_app_version(),
            files: set
                .patches
                .iter()
                .map(|(n, _, sha)| (n.clone(), sha.clone()))
                .collect(),
        });
        store.prune(key, &[c.commit.as_str()]);
        r.candidate = None;
        r.pin = Some(c);
        Ok(())
    })
}

/// Take out of `set`, the parsed pin of `key`, the patch files the accepted review did not
/// show, and return their names. Such a file read as "needs StarOrg Codex X" in the review
/// and reads after an upgrade; it stays off until a review lists it ([`raise_held_reviews`]).
/// A pin accepted before reviews were recorded holds every file an app before 1.9.0 could
/// not read: schema 2 (which `min_app` needs). The official repo is pinned without a review:
/// nothing is held.
pub fn hold_unreviewed(key: &str, rec: &RepoRecord, set: &mut RepoSet) -> Vec<String> {
    if key == OFFICIAL_KEY {
        return Vec::new();
    }
    let pin = rec.pin.as_ref().map(|p| p.commit.as_str());
    // A record for another commit (an older app accepted after a downgrade, or a hand edit)
    // says nothing about this pin: the rule for unrecorded pins applies.
    let reviewed = rec
        .reviewed
        .as_ref()
        .filter(|r| Some(r.commit.as_str()) == pin);
    let (keep, held): (Vec<_>, Vec<_>) =
        std::mem::take(&mut set.patches)
            .into_iter()
            .partition(|(name, p, sha)| match reviewed {
                Some(r) => r.files.get(name) == Some(sha),
                None => p.schema < 2 && p.min_app.is_none(),
            });
    set.patches = keep;
    held.into_iter().map(|(n, _, _)| n).collect()
}

/// The pinned set of `key` as it applies (without held files): what a review compares the
/// candidate with, so a held file shows as new. `None` without a pin or when it fails to read.
pub fn review_base(dirs: &AppDirs, key: &str, rec: &RepoRecord) -> Option<RepoSet> {
    let pin = rec.pin.as_ref()?;
    let mut set = RepoStore::new(dirs)
        .open(key, pin)
        .and_then(|f| load_set(&f))
        .ok()?;
    hold_unreviewed(key, rec, &mut set);
    Some(set)
}

/// Whether the pin of `key` holds a file no accepted review showed, with no candidate
/// waiting (whose review would show it).
fn holds_unreviewed(dirs: &AppDirs, key: &str, rec: &RepoRecord) -> bool {
    if key == OFFICIAL_KEY || rec.candidate.is_some() {
        return false;
    }
    let Some(pin) = rec.pin.as_ref() else {
        return false;
    };
    let Ok(mut set) = RepoStore::new(dirs)
        .open(key, pin)
        .and_then(|f| load_set(&f))
    else {
        return false;
    };
    !hold_unreviewed(key, rec, &mut set).is_empty()
}

/// Raise a review for each added repo whose pin holds files no accepted review showed: the
/// pin's own commit becomes the candidate, so the app and `patches repos accept` show those
/// files as new. Returns the keys raised. Nothing is written when there are none.
pub fn raise_held_reviews(dirs: &AppDirs) -> Result<Vec<String>, String> {
    let st = RepoState::load(dirs).map_err(|e| e.to_string())?;
    if !st.repos.iter().any(|(k, r)| holds_unreviewed(dirs, k, r)) {
        return Ok(Vec::new());
    }
    update_state(dirs, |st| {
        let mut raised = Vec::new();
        for (k, r) in st.repos.iter_mut() {
            if holds_unreviewed(dirs, k, r) {
                r.candidate = r.pin.clone();
                raised.push(k.clone());
            }
        }
        Ok(raised)
    })
}

/// Drop the waiting candidate of `key` (Cancel in the review). A repo that has no pin either
/// (a first add the person cancelled) loses its record and store folder.
pub fn preview_cancel(dirs: &AppDirs, key: &str) -> Result<(), String> {
    update_state(dirs, |st| {
        let store = RepoStore::new(dirs);
        let Some(r) = st.repos.get_mut(key) else {
            return store.remove(key).map_err(|e| e.to_string());
        };
        r.candidate = None;
        match r.pin.as_ref() {
            Some(p) => store.prune(key, &[p.commit.as_str()]),
            None => {
                st.repos.remove(key);
                store.remove(key).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

/// Remove an added repo: its `[[patch_repos.repo]]` entry, its record, its store folder and
/// its qids (`<key>/...`) from every channel profile. The official repo cannot be removed.
pub fn remove(dirs: &AppDirs, key: &str) -> Result<(), String> {
    remove_locked(dirs, key, false)
}

/// [`remove_public`]'s refusal of a private repo.
pub const PRIVATE_REMOVE_IN_APP: &str = "private-remove-in-app";

/// [`remove`] for a tool that cannot open the app's keyring (the command line): a private
/// repo is refused with [`PRIVATE_REMOVE_IN_APP`], decided under the same lock as the removal,
/// so its access token is never left behind with nothing naming it.
pub fn remove_public(dirs: &AppDirs, key: &str) -> Result<(), String> {
    remove_locked(dirs, key, true)
}

fn remove_locked(dirs: &AppDirs, key: &str, refuse_private: bool) -> Result<(), String> {
    if key == OFFICIAL_KEY {
        return Err("the official repository cannot be removed; switch it off instead".into());
    }
    with_lock(dirs, || {
        let mut cfg = crate::config::Config::load(dirs).map_err(|e| e.to_string())?;
        if refuse_private
            && cfg.patch_repos.repo.iter().any(|e| {
                e.private && RepoAddr::parse(&e.url).map(|a| a.key()).as_deref() == Ok(key)
            })
        {
            return Err(PRIVATE_REMOVE_IN_APP.into());
        }
        let before = cfg.patch_repos.repo.len();
        cfg.patch_repos
            .repo
            .retain(|e| RepoAddr::parse(&e.url).map(|a| a.key()).as_deref() != Ok(key));
        if cfg.patch_repos.repo.len() != before {
            cfg.write_locked(dirs).map_err(|e| e.to_string())?;
        }
        let mut st = RepoState::load(dirs).map_err(|e| e.to_string())?;
        if st.repos.remove(key).is_some() {
            st.save(dirs).map_err(|e| e.to_string())?;
        }
        RepoStore::new(dirs)
            .remove(key)
            .map_err(|e| e.to_string())?;
        crate::state::drop_patch_switches(dirs, &format!("{key}/")).map_err(|e| e.to_string())
    })
}

/// At app start: delete the records (and store folders) of repos that are not in the
/// config and have no pin (a preview the person never finished), and store folders no
/// record names. `config_keys` are the added repos' keys.
pub fn prune_orphans(dirs: &AppDirs, config_keys: &[&str]) -> Result<(), String> {
    update_state(dirs, |st| {
        let store = RepoStore::new(dirs);
        let gone: Vec<String> = st
            .repos
            .iter()
            .filter(|(k, r)| {
                k.as_str() != OFFICIAL_KEY && r.pin.is_none() && !config_keys.contains(&k.as_str())
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in gone {
            st.repos.remove(&k);
        }
        let folders: BTreeSet<String> = st.repos.keys().map(|k| store_folder(k)).collect();
        for e in std::fs::read_dir(&store.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if !folders.contains(&name) && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        Ok(())
    })
}

// ---------------------------------------------------------------------------------------
// Review
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffKind {
    New,
    Removed,
    Changed,
}

/// One field of a patch or an entry: `None` where it is not set on that side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldChange {
    pub field: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// One loc entry that is new, removed or changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryDiff {
    /// `loc:<id or index>`.
    pub entry: String,
    pub key: String,
    pub op: String,
    pub fields: Vec<FieldChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchDiff {
    pub id: String,
    pub title: String,
    pub kind: DiffKind,
    /// The build range in words.
    pub builds: String,
    /// On by default in the new set (for a removed patch: in the old one).
    pub default_on: bool,
    /// The patch's own fields that differ: `title`, `description`, `reference`, `builds`,
    /// `revision`.
    pub fields: Vec<FieldChange>,
    pub entries: Vec<EntryDiff>,
}

/// A patch present on both sides whose default switch changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DefaultChange {
    pub id: String,
    /// The new default.
    pub on: bool,
}

/// What a review shows: the candidate compared with the pin (or with nothing, at a first
/// add). Hides nothing: every entry of a new patch, every changed field, guards included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RepoDiff {
    pub changed: u32,
    pub new: u32,
    pub removed: u32,
    pub patches: Vec<PatchDiff>,
    pub defaults: Vec<DefaultChange>,
    pub unreadable: Vec<PatchFileError>,
}

impl RepoDiff {
    /// The review's count line: "3 changed, 1 new, 1 removed".
    pub fn count_line(&self) -> String {
        format!(
            "{} changed, {} new, {} removed",
            self.changed, self.new, self.removed
        )
    }
}

/// A commit id as the app and the command-line tool show it: its first 7 hex digits.
pub fn short_commit(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

fn op_name(l: &LocEntry) -> String {
    serde_json::to_value(l.op)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Every field of a loc entry that a review shows, as text.
fn entry_fields(l: &LocEntry) -> Vec<(&'static str, Option<String>)> {
    let part = serde_json::to_value(l.from_part)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string));
    vec![
        ("key", Some(l.key.clone())),
        ("op", Some(op_name(l))),
        ("value", l.value.clone()),
        ("find", l.find.clone()),
        ("from", l.from.clone()),
        ("from_part", l.from.as_ref().and(part)),
        (
            "separator",
            Some(l.separator.clone()).filter(|s| !s.is_empty()),
        ),
        ("requires", l.requires.clone()),
        ("optional", l.optional.then(|| "true".to_string())),
        ("option", l.option.clone()),
        ("expect_sha256", l.expect_sha256.clone()),
    ]
}

/// The build range in words: "any build", or the game versions and change numbers it
/// covers.
pub fn builds_text(b: &crate::patch::Builds) -> String {
    let span = |lo: String, hi: String, what: &str| match (lo.is_empty(), hi.is_empty()) {
        (true, true) => None,
        (false, true) => Some(format!("{what} {lo} and later")),
        (true, false) => Some(format!("{what} up to {hi}")),
        (false, false) => Some(format!("{what} {lo} to {hi}")),
    };
    let num = |n: u64| if n == 0 { String::new() } else { n.to_string() };
    let parts: Vec<String> = [
        span(b.game_min.clone(), b.game_max.clone(), "game"),
        span(num(b.change_min), num(b.change_max), "change"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "any build".into()
    } else {
        parts.join(", ")
    }
}

fn patch_fields(p: &PatchFile) -> Vec<(&'static str, Option<String>)> {
    let text = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
    vec![
        ("title", text(&p.title)),
        ("description", text(&p.description)),
        ("reference", text(&p.reference)),
        ("builds", Some(builds_text(&p.builds))),
        (
            "revision",
            (p.revision != 0).then(|| p.revision.to_string()),
        ),
        ("min_app", p.min_app.clone()),
        // The options as one line each: `id: title (on|off by default)`.
        (
            "options",
            Some(
                p.options
                    .iter()
                    .map(|o| {
                        format!(
                            "{}: {} ({} by default)",
                            o.id,
                            o.title,
                            if o.default { "on" } else { "off" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .filter(|s| !s.is_empty()),
        ),
    ]
}

/// The fields that differ between two lists of the same shape; with one side missing,
/// every field set on the other.
fn changes(
    old: Option<Vec<(&'static str, Option<String>)>>,
    new: Option<Vec<(&'static str, Option<String>)>>,
) -> Vec<FieldChange> {
    let n = old.as_ref().or(new.as_ref()).map_or(0, Vec::len);
    (0..n)
        .filter_map(|i| {
            let o = old.as_ref().and_then(|v| v[i].1.clone());
            let w = new.as_ref().and_then(|v| v[i].1.clone());
            let field = old.as_ref().or(new.as_ref())?[i].0;
            (o != w).then(|| FieldChange {
                field: field.into(),
                old: o,
                new: w,
            })
        })
        .collect()
}

/// The name of every loc entry of `p`, as the engine names its outcomes: `loc:<id or index>`.
/// [`crate::patch::check_repo_patch`] keeps repo ids unique and not numbers, so these never
/// meet; should two still meet, the later one is named by its place (`loc[<i>] ...`), so the
/// review never folds one entry into another and hides it.
fn entry_names(p: &PatchFile) -> Vec<String> {
    let mut seen = BTreeSet::new();
    p.loc
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let name = format!("loc:{}", l.id.clone().unwrap_or_else(|| i.to_string()));
            let name = if seen.contains(&name) {
                format!("loc[{i}] {name}")
            } else {
                name
            };
            seen.insert(name.clone());
            name
        })
        .collect()
}

/// The entries of a patch that differ from the old copy (all of them for a new or removed
/// patch), by entry name.
fn entry_diffs(old: Option<&PatchFile>, new: Option<&PatchFile>) -> Vec<EntryDiff> {
    let named = |p: Option<&PatchFile>| -> BTreeMap<String, LocEntry> {
        p.map(|p| {
            entry_names(p)
                .into_iter()
                .zip(p.loc.iter().cloned())
                .collect()
        })
        .unwrap_or_default()
    };
    let (o, n) = (named(old), named(new));
    let mut names: Vec<&String> = n.keys().collect();
    names.extend(o.keys().filter(|k| !n.contains_key(*k)));
    names
        .into_iter()
        .filter_map(|name| {
            let (a, b) = (o.get(name), n.get(name));
            let fields = changes(a.map(entry_fields), b.map(entry_fields));
            if fields.is_empty() {
                return None;
            }
            let shown = b.or(a)?;
            Some(EntryDiff {
                entry: name.clone(),
                key: shown.key.clone(),
                op: op_name(shown),
                fields,
            })
        })
        .collect()
}

/// Compare a candidate with the pinned set (`None` at a first add, where every patch is new).
pub fn diff_sets(old: Option<&RepoSet>, new: &RepoSet) -> RepoDiff {
    let by_id = |s: &RepoSet| -> BTreeMap<String, PatchFile> {
        s.patches
            .iter()
            .map(|(_, p, _)| (p.id.clone(), p.clone()))
            .collect()
    };
    let empty = RepoSet::default();
    let old_set = old.unwrap_or(&empty);
    let (o, n) = (by_id(old_set), by_id(new));
    let default_on = |s: &RepoSet, id: &str| !s.manifest.opt_in.iter().any(|x| x == id);
    let mut d = RepoDiff {
        unreadable: new.errors.clone(),
        ..Default::default()
    };
    for (id, p) in &n {
        let prev = o.get(id);
        let kind = match prev {
            None => DiffKind::New,
            Some(q) if q == p => continue,
            Some(_) => DiffKind::Changed,
        };
        match kind {
            DiffKind::New => d.new += 1,
            _ => d.changed += 1,
        }
        d.patches.push(PatchDiff {
            id: id.clone(),
            title: p.title.clone(),
            kind,
            builds: builds_text(&p.builds),
            default_on: default_on(new, id),
            fields: changes(prev.map(patch_fields), Some(patch_fields(p))),
            entries: entry_diffs(prev, Some(p)),
        });
    }
    for (id, p) in o.iter().filter(|(id, _)| !n.contains_key(*id)) {
        d.removed += 1;
        d.patches.push(PatchDiff {
            id: id.clone(),
            title: p.title.clone(),
            kind: DiffKind::Removed,
            builds: builds_text(&p.builds),
            default_on: default_on(old_set, id),
            fields: changes(Some(patch_fields(p)), None),
            entries: entry_diffs(Some(p), None),
        });
    }
    if old.is_some() {
        for id in n.keys().filter(|id| o.contains_key(*id)) {
            let (was, is) = (default_on(old_set, id), default_on(new, id));
            if was != is {
                d.defaults.push(DefaultChange {
                    id: id.clone(),
                    on: is,
                });
            }
        }
    }
    d
}

// ---------------------------------------------------------------------------------------
// In-memory transport (tests)
// ---------------------------------------------------------------------------------------

/// One repository of [`MemTransport`].
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Debug, Clone, Default)]
pub struct MemRepo {
    pub id: u64,
    pub full_name: String,
    pub head: String,
    pub date: String,
    /// Commit -> path -> bytes. A path with a `/` is in a folder.
    pub commits: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    /// Path -> (mode, kind) where it is not a regular file (`120000`/`blob` for a symlink,
    /// `160000`/`commit` for a submodule).
    pub modes: BTreeMap<String, (String, String)>,
}

/// Faults [`MemTransport`] answers with.
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Debug, Clone, Default)]
pub struct MemFaults {
    /// Every request is a redirect.
    pub moved: bool,
    /// Every request is a rate-limit answer with this reset.
    pub rate_limit: Option<Option<u64>>,
    /// `repo()` answers with this id.
    pub wrong_id: Option<u64>,
    /// Tree listings say they are truncated.
    pub truncated: bool,
    /// This path's bytes are changed on download.
    pub wrong_blob: Option<String>,
    /// This path is listed with this size.
    pub claimed_size: Option<(String, u64)>,
}

/// A [`PatchRepoTransport`] over in-memory repositories, with switchable faults and a log
/// of every request, for tests here and in other crates (feature `test-hooks`).
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Debug, Default)]
pub struct MemTransport {
    pub repos: std::sync::Mutex<BTreeMap<String, MemRepo>>,
    pub faults: std::sync::Mutex<MemFaults>,
    log: std::sync::Mutex<Vec<String>>,
}

#[cfg(any(test, feature = "test-hooks"))]
impl MemTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Push a commit holding `files` to `full_name` (created with `id` when new) and make it
    /// the head. Returns the commit id.
    pub fn push(&self, full_name: &str, id: u64, files: &[(&str, &[u8])]) -> String {
        let mut repos = self.repos.lock().unwrap();
        let r = repos
            .entry(full_name.to_ascii_lowercase())
            .or_insert_with(|| MemRepo {
                id,
                full_name: full_name.into(),
                ..Default::default()
            });
        let mut seed = format!("{full_name}\n{}\n", r.commits.len());
        for (p, b) in files {
            seed.push_str(&format!("{p}:{}\n", git_blob_sha1(b)));
        }
        let commit = git_blob_sha1(seed.as_bytes());
        r.commits.insert(
            commit.clone(),
            files
                .iter()
                .map(|(p, b)| (p.to_string(), b.to_vec()))
                .collect(),
        );
        r.head = commit.clone();
        r.date = format!("2026-11-{:02}T09:00:00Z", 1 + r.commits.len() % 28);
        commit
    }

    /// Every request so far: `repo <owner/name>`, `head <owner/name>`, `tree <sha>`,
    /// `file <path>`.
    pub fn requests(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn clear_requests(&self) {
        self.log.lock().unwrap().clear();
    }

    fn begin(&self, what: String) -> Result<MemFaults, RepoError> {
        self.log.lock().unwrap().push(what);
        let f = self.faults.lock().unwrap().clone();
        if f.moved {
            return Err(RepoError::Moved("repository moved".into()));
        }
        if let Some(reset) = f.rate_limit {
            return Err(RepoError::RateLimited { reset });
        }
        Ok(f)
    }

    fn get(&self, a: &RepoAddr) -> Result<MemRepo, RepoError> {
        self.repos
            .lock()
            .unwrap()
            .get(&format!("{}/{}", a.owner, a.name))
            .cloned()
            .ok_or_else(|| RepoError::NotFound("no such repository".into()))
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl PatchRepoTransport for MemTransport {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError> {
        let f = self.begin(format!("repo {}/{}", a.owner, a.name))?;
        let r = self.get(a)?;
        Ok(RepoInfo {
            id: f.wrong_id.unwrap_or(r.id),
            full_name: r.full_name,
        })
    }

    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError> {
        self.begin(format!("head {}/{}", a.owner, a.name))?;
        let r = self.get(a)?;
        Ok(CommitInfo {
            sha: r.head,
            date: r.date,
        })
    }

    /// A commit's root is listed by its commit id; a folder by `<commit>:<folder path>`.
    fn tree(&self, a: &RepoAddr, sha: &str) -> Result<TreeListing, RepoError> {
        let f = self.begin(format!("tree {sha}"))?;
        let r = self.get(a)?;
        let (commit, dir) = sha.split_once(':').unwrap_or((sha, ""));
        let files = r
            .commits
            .get(commit)
            .ok_or_else(|| RepoError::NotFound(format!("no tree {sha}")))?;
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut items: BTreeMap<String, TreeItem> = BTreeMap::new();
        for (path, bytes) in files {
            let Some(rest) = path.strip_prefix(&prefix) else {
                continue;
            };
            let item = match rest.split_once('/') {
                Some((folder, _)) => TreeItem {
                    name: folder.into(),
                    mode: "040000".into(),
                    kind: "tree".into(),
                    sha: format!("{commit}:{prefix}{folder}"),
                    size: 0,
                },
                None => {
                    let (mode, kind) = r
                        .modes
                        .get(path)
                        .cloned()
                        .unwrap_or(("100644".into(), "blob".into()));
                    let size = match &f.claimed_size {
                        Some((p, s)) if p == path => *s,
                        _ => bytes.len() as u64,
                    };
                    TreeItem {
                        name: rest.into(),
                        mode,
                        kind,
                        sha: git_blob_sha1(bytes),
                        size,
                    }
                }
            };
            items.entry(item.name.clone()).or_insert(item);
        }
        Ok(TreeListing {
            items: items.into_values().collect(),
            truncated: f.truncated,
        })
    }

    fn file(&self, a: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError> {
        let f = self.begin(format!("file {path}"))?;
        let r = self.get(a)?;
        let mut b = r
            .commits
            .get(commit)
            .and_then(|c| c.get(path))
            .cloned()
            .ok_or_else(|| RepoError::NotFound(format!("no file {path}")))?;
        if f.wrong_blob.as_deref() == Some(path) && !b.is_empty() {
            b[0] ^= 0x20;
        }
        b.truncate(max as usize);
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tokens_are_fine_grained_and_never_shown() {
        use super::RepoToken;
        let good = format!("github_pat_{}", "a1B_".repeat(20));
        let t = RepoToken::parse(&format!("  {good}\n")).unwrap();
        assert_eq!(t.reveal(), good);
        assert!(!format!("{t:?}").contains("a1B_"));
        for bad in [
            "",
            "ghp_0123456789012345678901234567890123456789",
            "github_pat_short",
            "github_pat_0123456789012345678901234\r\nX-Evil: 1",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc",
            "ssh-ed25519 AAAA",
        ] {
            let e = RepoToken::parse(bad).unwrap_err();
            assert!(bad.is_empty() || !e.contains(bad), "{e}");
        }
        assert!(
            RepoToken::parse("ssh-ed25519 AAAA")
                .unwrap_err()
                .contains("SSH")
        );
        assert!(RepoToken::parse(&format!("github_pat_{}", "a".repeat(300))).is_err());
    }

    use super::*;
    use crate::config::{Config, RepoEntry};
    use crate::patch::{self, EntryState, LoadedPatch, PatchOrigin, PatchSwitches};

    const ADDED: &str = "someorg/their-patches";
    const URL: &str = "https://github.com/someorg/their-patches";
    const ID: u64 = 4242;
    const OFF_ID: u64 = 99;
    const NOW: u64 = 1_800_000_000;

    fn go() -> Result<(), String> {
        Ok(())
    }

    fn manifest(opt_in: &[&str]) -> Vec<u8> {
        format!(
            "schema = 1\nname = \"Their patches\"\ndescription = \"x\"\nopt_in = {opt_in:?}\nlater = true\n"
        )
        .into_bytes()
    }

    /// A text-only patch: one `set` on `key`.
    fn patch(id: &str, key: &str, value: &str) -> Vec<u8> {
        format!(
            "schema = 1\nid = \"{id}\"\ntitle = \"T {id}\"\n[[loc]]\nkey = \"{key}\"\nop = \"set\"\nvalue = \"{value}\"\nexpect_sha256 = \"{}\"\n",
            sha256_hex(b"Old")
        )
        .into_bytes()
    }

    fn setup() -> (tempfile::TempDir, AppDirs, MemTransport) {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        (t, dirs, MemTransport::new())
    }

    fn added() -> RepoTarget {
        RepoTarget::added(RepoAddr::parse(URL).unwrap())
    }

    fn push(m: &MemTransport, files: &[(&str, Vec<u8>)]) -> String {
        let f: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        m.push(ADDED, ID, &f)
    }

    fn basic(m: &MemTransport) -> String {
        push(
            m,
            &[
                (REPO_TOML, manifest(&["b"])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/b.patch.toml", patch("b", "name_b", "B")),
                ("README.md", b"readme".to_vec()),
                ("patches/notes.txt", b"x".to_vec()),
            ],
        )
    }

    /// Fetch, accept and switch on the added repo.
    fn pinned(dirs: &AppDirs, m: &MemTransport) -> PinRef {
        let CheckResult::Candidate(pin) = check_one(dirs, m, &added(), None, NOW, &go).unwrap()
        else {
            panic!("no candidate")
        };
        accept(dirs, ADDED, &pin.commit).unwrap();
        set_repo(dirs, URL, true);
        pin
    }

    fn set_repo(dirs: &AppDirs, url: &str, enabled: bool) {
        update_config(dirs, |r| {
            match r.repo.iter_mut().find(|e| e.url == url) {
                Some(e) => e.enabled = enabled,
                None => r.repo.push(RepoEntry {
                    url: url.into(),
                    enabled,
                    private: false,
                    extra: toml::Table::new(),
                }),
            }
            Ok(())
        })
        .unwrap();
    }

    fn state(dirs: &AppDirs) -> RepoState {
        RepoState::load(dirs).unwrap()
    }

    fn rec(dirs: &AppDirs, key: &str) -> RepoRecord {
        state(dirs).repos.get(key).cloned().unwrap_or_default()
    }

    fn load(dirs: &AppDirs) -> patch::PatchSet {
        patch::load_patches(dirs, PatchSwitches::default(), None)
    }

    fn qids(set: &patch::PatchSet) -> Vec<&str> {
        set.patches
            .iter()
            .filter(|p| matches!(p.origin, PatchOrigin::Repo { .. }))
            .map(|p| p.qid.as_str())
            .collect()
    }

    fn refused(r: Result<Fetched, RepoError>) -> String {
        match r {
            Err(RepoError::Refused(m)) => m,
            other => panic!("not refused: {other:?}"),
        }
    }

    fn fetch_new(dirs: &AppDirs, m: &MemTransport) -> Result<Fetched, RepoError> {
        let a = RepoAddr::parse(URL).unwrap();
        fetch(m, &RepoStore::new(dirs), &a, ADDED, None, &[], None, &go)
    }

    #[test]
    fn manifest_rules() {
        let m = parse_manifest(std::str::from_utf8(&manifest(&["x"])).unwrap()).unwrap();
        assert_eq!(m.name, "Their patches");
        assert_eq!(m.opt_in, ["x"]);
        let e = parse_manifest("schema = 2\n").unwrap_err();
        assert!(e.contains("needs a newer app"), "{e}");
        assert!(
            parse_manifest("name = \"x\"\n").is_err(),
            "schema is required"
        );
        assert!(parse_manifest("schema = 0\n").is_err());
        let long = format!("schema = 1\nname = \"{}\"\n", "n".repeat(81));
        assert!(parse_manifest(&long).is_err());
        let long = format!("schema = 1\ndescription = \"{}\"\n", "n".repeat(301));
        assert!(parse_manifest(&long).is_err());
        assert!(parse_manifest("schema = 1\nname = \"a\\u0007b\"\n").is_err());
        let ids: Vec<String> = (0..501).map(|i| format!("p{i}")).collect();
        assert!(parse_manifest(&format!("schema = 1\nopt_in = {ids:?}\n")).is_err());
    }

    /// Review fix (6): a token pasted into the address field is never repeated in the error.
    #[test]
    fn an_address_error_never_repeats_a_token() {
        let pat = format!("github_pat_{}", "Tk9_".repeat(20));
        let classic = format!("ghp_{}", "Tk9x".repeat(30));
        for url in [
            format!("https://github.com/{pat}/x"),
            format!("https://github.com/someorg/{classic}"),
            format!("https://github.com/someorg/{pat}.git.git"),
            format!("https://github.com/{pat}"),
        ] {
            let e = RepoAddr::parse(&url).unwrap_err();
            assert!(!e.contains("Tk9"), "{e}");
        }
        // Other names are still quoted, so the person sees what was wrong.
        assert!(
            RepoAddr::parse("https://github.com/a_b/c")
                .unwrap_err()
                .contains("a_b")
        );
    }

    #[test]
    fn addresses_keys_and_folders() {
        for (url, key) in [
            (
                "https://github.com/SomeOrg/Their-Patches",
                "someorg/their-patches",
            ),
            ("https://github.com/a/b.git", "a/b"),
            ("https://github.com/a/b/", "a/b"),
            ("HTTPS://GITHUB.COM/a/b.c_d", "a/b.c_d"),
            (
                "https://github.com/voidput/starorg-codex-patches",
                OFFICIAL_KEY,
            ),
        ] {
            assert_eq!(RepoAddr::parse(url).unwrap().key(), key, "{url}");
        }
        assert_eq!(
            RepoAddr::parse("https://github.com/A/B.git/")
                .unwrap()
                .url(),
            "https://github.com/a/b"
        );
        for url in [
            "http://github.com/a/b",
            "https://gitlab.com/a/b",
            "https://github.com/a",
            "https://github.com/a/b/c",
            "https://github.com/a_b/c",
            "https://github.com/a/..",
            "https://github.com//b",
            &format!("https://github.com/{}/b", "o".repeat(40)),
            "https://github.com/a/b?x=1",
            "github.com/a/b",
            // GitHub has no name ending in .git: this would be stored as a/x.git and read
            // back as a/x.
            "https://github.com/a/x.git.git",
            "https://github.com/a/x.GIT.git/",
        ] {
            assert!(RepoAddr::parse(url).is_err(), "{url}");
        }
        // Every accepted address reads back as the same repo from its stored form.
        for url in [
            "https://github.com/a/x.gitx",
            "https://github.com/a/.git-x.git",
        ] {
            let a = RepoAddr::parse(url).unwrap();
            assert_eq!(RepoAddr::parse(&a.url()).unwrap(), a, "{url}");
        }
        let k1 = RepoAddr::parse("https://github.com/a-b/c").unwrap().key();
        let k2 = RepoAddr::parse("https://github.com/a/b-c").unwrap().key();
        assert_ne!(k1, k2);
        assert_ne!(store_folder(&k1), store_folder(&k2));
        assert!(store_folder(&k1).starts_with("r-") && store_folder(&k1).len() == 34);
        assert_eq!(store_folder(OFFICIAL_KEY), "official");
        for s in ["con", "NUL", "com1", "Lpt9", "", "a.b", &"x".repeat(65)] {
            assert!(!valid_stem(s), "{s:?}");
        }
        for s in ["com", "com10", "console", "a-b_c", &"x".repeat(64)] {
            assert!(valid_stem(s), "{s:?}");
        }
    }

    #[test]
    fn fetch_takes_only_the_two_shapes_and_stores_them() {
        let (_t, dirs, m) = setup();
        let head = push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/sub/c.patch.toml", patch("c", "name_c", "C")),
                ("patches/notes.txt", b"x".to_vec()),
                ("other/d.patch.toml", patch("d", "name_d", "D")),
                ("README.md", b"readme".to_vec()),
            ],
        );
        let Fetched::Stored { repo_id, pin } = fetch_new(&dirs, &m).unwrap() else {
            panic!()
        };
        assert_eq!((repo_id, pin.commit.as_str()), (ID, head.as_str()));
        let files: Vec<String> = m
            .requests()
            .into_iter()
            .filter(|r| r.starts_with("file "))
            .collect();
        assert_eq!(files, ["file patch-repo.toml", "file patches/a.patch.toml"]);
        let tree = m
            .requests()
            .iter()
            .filter(|r| r.starts_with("tree"))
            .count();
        assert_eq!(tree, 2, "root and patches/ only");
        let store = RepoStore::new(&dirs);
        let f = store.open(ADDED, &pin).unwrap();
        assert_eq!(
            f.dir,
            dirs.patch_repos_dir().join(store_folder(ADDED)).join(&head)
        );
        let names: Vec<&String> = f.meta.files.keys().collect();
        assert_eq!(names, ["a.patch.toml", REPO_TOML]);
        assert_eq!(f.meta.repo_id, Some(ID));
        assert_eq!(f.digest(), pin.digest);
        let set = load_set(&f).unwrap();
        assert_eq!(set.patches.len(), 1);
        assert!(set.errors.is_empty());
    }

    /// A `.patch2.toml` file (options, for app 1.9.0 and later) is taken beside the plain
    /// ones and loads with its options; one id in both forms refuses the repo.
    #[test]
    fn a_patch2_file_is_taken_and_one_id_twice_refuses() {
        let (_t, dirs, m) = setup();
        let opts = format!(
            "schema = 2\nid = \"b\"\ntitle = \"T b\"\nmin_app = \"1.0.0\"\n[[options]]\nid = \"o\"\ntitle = \"O\"\ndefault = false\n[[loc]]\nid = \"x\"\noption = \"o\"\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\nexpect_sha256 = \"{}\"\n",
            sha256_hex(b"Old")
        );
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/b.patch2.toml", opts.clone().into_bytes()),
            ],
        );
        let Fetched::Stored { pin, .. } = fetch_new(&dirs, &m).unwrap() else {
            panic!()
        };
        let f = RepoStore::new(&dirs).open(ADDED, &pin).unwrap();
        let set = load_set(&f).unwrap();
        assert!(set.errors.is_empty(), "{:?}", set.errors);
        let b = set
            .patches
            .iter()
            .find(|(n, _, _)| n == "b.patch2.toml")
            .unwrap();
        assert_eq!(b.1.options[0].id, "o");

        let (_t, dirs, m) = setup();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/b.patch.toml", patch("b", "name_b", "B")),
                ("patches/b.patch2.toml", opts.into_bytes()),
            ],
        );
        let e = refused(fetch_new(&dirs, &m));
        assert!(e.contains("two files"), "{e}");
    }

    #[test]
    fn path_rules_refuse_the_repo() {
        for (files, why) in [
            (
                vec![("patches/A.patch.toml", "a"), ("patches/a.patch.toml", "a")],
                "case",
            ),
            (vec![("patches/con.patch.toml", "con")], "device"),
            (vec![("patches/bad.stem.patch.toml", "x")], "stem"),
            (vec![("patches/x.PATCH.TOML", "x")], "suffix"),
            (vec![("patches/x.patch.toml/y", "x")], "folder"),
        ] {
            let (_t, dirs, m) = setup();
            let mut all = vec![(REPO_TOML, manifest(&[]))];
            all.extend(files.iter().map(|(p, id)| (*p, patch(id, "k", "v"))));
            push(&m, &all);
            let e = refused(fetch_new(&dirs, &m));
            assert!(!e.is_empty(), "{why}");
            assert!(
                !m.requests().iter().any(|r| r.starts_with("file patches")),
                "{why}: a patch was requested"
            );
        }
        // A symlink with a patch name, and a patch-repo.toml that is a submodule.
        let (_t, dirs, m) = setup();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", b"../../etc/passwd".to_vec()),
            ],
        );
        m.repos
            .lock()
            .unwrap()
            .get_mut(ADDED)
            .unwrap()
            .modes
            .insert(
                "patches/a.patch.toml".into(),
                ("120000".into(), "blob".into()),
            );
        assert!(refused(fetch_new(&dirs, &m)).contains("not a regular file"));
        m.repos.lock().unwrap().get_mut(ADDED).unwrap().modes = BTreeMap::from([(
            REPO_TOML.to_string(),
            ("160000".to_string(), "commit".to_string()),
        )]);
        assert!(refused(fetch_new(&dirs, &m)).contains("not a regular file"));
        // No patch-repo.toml.
        let (_t, dirs, m) = setup();
        push(&m, &[("patches/a.patch.toml", patch("a", "k", "v"))]);
        assert!(refused(fetch_new(&dirs, &m)).contains("no patch-repo.toml"));
        let folder = dirs.patch_repos_dir().join(store_folder(ADDED));
        assert!(!folder.exists() || folder.read_dir().unwrap().next().is_none());
    }

    #[test]
    fn limits_are_checked_before_the_first_file() {
        let small = patch("x", "k", "v");
        // Too many files.
        let (_t, dirs, m) = setup();
        let names: Vec<String> = (0..=MAX_REPO_FILES)
            .map(|i| format!("patches/p{i}.patch.toml"))
            .collect();
        let mut files = vec![(REPO_TOML, manifest(&[]))];
        files.extend(names.iter().map(|n| (n.as_str(), small.clone())));
        push(&m, &files);
        assert!(refused(fetch_new(&dirs, &m)).contains("more than the 500"));
        assert!(!m.requests().iter().any(|r| r.starts_with("file")));
        // A file too large, a total too large, a patch-repo.toml too large.
        for (path, size) in [
            ("patches/a.patch.toml", PATCH_LIMIT + 1),
            (REPO_TOML, MAX_REPO_TOML + 1),
        ] {
            let (_t, dirs, m) = setup();
            push(
                &m,
                &[
                    (REPO_TOML, manifest(&[])),
                    ("patches/a.patch.toml", small.clone()),
                ],
            );
            m.faults.lock().unwrap().claimed_size = Some((path.into(), size));
            refused(fetch_new(&dirs, &m));
            assert!(
                !m.requests().iter().any(|r| r.starts_with("file")),
                "{path}"
            );
        }
        let (_t, dirs, m) = setup();
        let names: Vec<String> = (0..40)
            .map(|i| format!("patches/p{i}.patch.toml"))
            .collect();
        let big = vec![b'#'; 250 * 1024];
        let mut files = vec![(REPO_TOML, manifest(&[]))];
        files.extend(names.iter().map(|n| (n.as_str(), big.clone())));
        push(&m, &files);
        assert!(refused(fetch_new(&dirs, &m)).contains("bytes, more than"));
        assert!(!m.requests().iter().any(|r| r.starts_with("file")));
        // A truncated listing.
        let (_t, dirs, m) = setup();
        basic(&m);
        m.faults.lock().unwrap().truncated = true;
        assert!(refused(fetch_new(&dirs, &m)).contains("too long"));
        assert!(!m.requests().iter().any(|r| r.starts_with("file")));
    }

    #[test]
    fn integrity_on_download_and_on_every_read() {
        // Wrong blob hash; wrong size (listed smaller than the file).
        for fault in [
            MemFaults {
                wrong_blob: Some("patches/a.patch.toml".into()),
                ..Default::default()
            },
            MemFaults {
                claimed_size: Some(("patches/a.patch.toml".into(), 10)),
                ..Default::default()
            },
        ] {
            let (_t, dirs, m) = setup();
            basic(&m);
            *m.faults.lock().unwrap() = fault;
            assert!(refused(fetch_new(&dirs, &m)).contains("does not match"));
            assert_eq!(
                std::fs::read_dir(dirs.patch_repos_dir().join(store_folder(ADDED)))
                    .unwrap()
                    .count(),
                0
            );
        }
        // A good pin, then the store changes under it.
        let (_t, dirs, m) = setup();
        basic(&m);
        let pin = pinned(&dirs, &m);
        let store = RepoStore::new(&dirs);
        let f = store.open(ADDED, &pin).unwrap();
        assert_eq!(
            qids(&load(&dirs)),
            ["someorg/their-patches/a", "someorg/their-patches/b"]
        );
        std::fs::write(f.dir.join("a.patch.toml"), b"schema = 1\n").unwrap();
        assert_eq!(load_set(&f).unwrap_err(), STORE_CHANGED);
        let set = load(&dirs);
        assert!(qids(&set).is_empty());
        assert!(
            set.errors
                .iter()
                .any(|e| e.name == ADDED && e.error == STORE_CHANGED)
        );
        // Another repo's folder, another commit, a digest that is not the pin's.
        assert_eq!(store.open("other/repo", &pin).unwrap_err(), STORE_CHANGED);
        let other = PinRef {
            commit: "e".repeat(40),
            ..pin.clone()
        };
        assert!(store.open(ADDED, &other).is_err());
        let wrong = PinRef {
            digest: "0".repeat(64),
            ..pin.clone()
        };
        assert!(store.open(ADDED, &wrong).is_err());
        let mut meta = f.meta.clone();
        meta.key = "other/repo".into();
        std::fs::write(f.dir.join(META_JSON), serde_json::to_vec(&meta).unwrap()).unwrap();
        assert!(store.open(ADDED, &pin).is_err());
    }

    #[test]
    fn a_missing_store_is_fetched_again_only_when_the_digest_matches() {
        let (_t, dirs, m) = setup();
        let head = basic(&m);
        let pin = pinned(&dirs, &m);
        std::fs::remove_dir_all(dirs.patch_repos_dir()).unwrap();
        let set = load(&dirs);
        assert!(set.errors.iter().any(|e| e.error == STORE_CHANGED));
        assert!(qids(&set).is_empty());
        // Same commit, same files: taken back without a review.
        let r = check_one(&dirs, &m, &added(), None, NOW + 1, &go).unwrap();
        assert_eq!(r, CheckResult::Restored(pin.clone()));
        assert_eq!(rec(&dirs, ADDED).pin, Some(pin.clone()));
        assert_eq!(
            qids(&load(&dirs)),
            ["someorg/their-patches/a", "someorg/their-patches/b"]
        );
        // Same commit id, other files: refused, the pin stays, nothing loads.
        std::fs::remove_dir_all(dirs.patch_repos_dir()).unwrap();
        m.repos
            .lock()
            .unwrap()
            .get_mut(ADDED)
            .unwrap()
            .commits
            .get_mut(&head)
            .unwrap()
            .insert(
                "patches/a.patch.toml".into(),
                patch("a", "name_a", "Changed"),
            );
        let e = check_one(&dirs, &m, &added(), None, NOW + 2, &go).unwrap_err();
        assert!(matches!(e, RepoError::Refused(_)), "{e}");
        assert_eq!(rec(&dirs, ADDED).pin, Some(pin));
        assert!(qids(&load(&dirs)).is_empty());
    }

    #[test]
    fn a_deleted_or_changed_pinned_file_is_fetched_again() {
        for damage in ["delete", "edit"] {
            let (_t, dirs, m) = setup();
            basic(&m);
            let pin = pinned(&dirs, &m);
            let file = dirs
                .patch_repos_dir()
                .join(store_folder(ADDED))
                .join(&pin.commit)
                .join("a.patch.toml");
            match damage {
                "delete" => std::fs::remove_file(&file).unwrap(),
                _ => std::fs::write(&file, patch("a", "name_a", "Changed")).unwrap(),
            }
            // meta.json is intact: only reading the files shows the damage.
            assert!(RepoStore::new(&dirs).open(ADDED, &pin).is_ok());
            let set = load(&dirs);
            assert!(qids(&set).is_empty(), "{damage}");
            assert!(
                set.errors
                    .iter()
                    .any(|e| e.name == ADDED && e.error == STORE_CHANGED),
                "{damage}"
            );
            m.clear_requests();
            let r = check_one(&dirs, &m, &added(), None, NOW + 60 * 3600, &go).unwrap();
            assert_eq!(r, CheckResult::Restored(pin.clone()), "{damage}");
            assert!(
                m.requests()
                    .iter()
                    .any(|q| q == "file patches/a.patch.toml"),
                "{damage}: {:?}",
                m.requests()
            );
            let set = load(&dirs);
            assert_eq!(
                qids(&set),
                ["someorg/their-patches/a", "someorg/their-patches/b"],
                "{damage}"
            );
            assert!(set.errors.is_empty(), "{damage}: {:?}", set.errors);
            assert_eq!(rec(&dirs, ADDED).pin, Some(pin));
            // Whole again: the next check ends after two requests.
            m.clear_requests();
            let r = check_one(&dirs, &m, &added(), None, NOW + 61 * 3600, &go).unwrap();
            assert_eq!(r, CheckResult::Unchanged);
            assert_eq!(m.requests().len(), 2, "{damage}");
        }
    }

    #[test]
    fn a_damaged_candidate_is_downloaded_again_or_dropped() {
        let (_t, dirs, m) = setup();
        basic(&m);
        let pin = pinned(&dirs, &m);
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", patch("a", "name_a", "New")),
            ],
        );
        let CheckResult::Candidate(c) = check_one(&dirs, &m, &added(), None, NOW + 1, &go).unwrap()
        else {
            panic!("no candidate")
        };
        let cand_dir = dirs
            .patch_repos_dir()
            .join(store_folder(ADDED))
            .join(&c.commit);
        std::fs::remove_file(cand_dir.join("a.patch.toml")).unwrap();
        // Still the head: downloaded again, and the review reads it.
        let r = check_one(&dirs, &m, &added(), None, NOW + 2, &go).unwrap();
        assert_eq!(r, CheckResult::Candidate(c.clone()));
        let set = load_set(&RepoStore::new(&dirs).open(ADDED, &c).unwrap()).unwrap();
        assert_eq!(set.patches.len(), 1);
        // Damaged again, and the repo went back to the pinned commit: the candidate is gone.
        std::fs::write(cand_dir.join("a.patch.toml"), b"x").unwrap();
        m.repos.lock().unwrap().get_mut(ADDED).unwrap().head = pin.commit.clone();
        let r = check_one(&dirs, &m, &added(), None, NOW + 3, &go).unwrap();
        assert_eq!(r, CheckResult::Unchanged);
        let r = rec(&dirs, ADDED);
        assert_eq!((r.pin, r.candidate), (Some(pin), None));
        assert!(!cand_dir.exists(), "pruned");
    }

    #[test]
    fn the_review_shows_every_entry_and_a_repo_may_not_repeat_entry_ids() {
        // Two entries named `a`, one named `3` and an unnamed one at place 3: four writers.
        let entry = |id: Option<&str>, key: &str| {
            let id = id.map(|i| format!("id = \"{i}\"\n")).unwrap_or_default();
            format!("[[loc]]\n{id}key = \"{key}\"\nop = \"set\"\nvalue = \"V\"\n")
        };
        let text = format!(
            "schema = 1\nid = \"p\"\ntitle = \"P\"\n{}{}{}{}",
            entry(Some("a"), "hidden_key"),
            entry(Some("a"), "shown_key"),
            entry(Some("3"), "hidden2"),
            entry(None, "shown2"),
        );
        let p = patch::parse_patch("p.patch.toml", &text).unwrap();
        assert_eq!(p.loc.len(), 4);
        let set = RepoSet {
            patches: vec![("p.patch.toml".into(), p.clone(), String::new())],
            ..Default::default()
        };
        let d = diff_sets(None, &set);
        let mut keys: Vec<&str> = d.patches[0]
            .entries
            .iter()
            .map(|e| e.key.as_str())
            .collect();
        keys.sort();
        assert_eq!(keys, ["hidden2", "hidden_key", "shown2", "shown_key"]);
        let names: BTreeSet<&str> = d.patches[0]
            .entries
            .iter()
            .map(|e| e.entry.as_str())
            .collect();
        assert_eq!(names.len(), 4, "{names:?}");
        // A repository's file may not hold either: it is skipped with its error.
        let e = patch::check_repo_patch(&p).unwrap_err();
        assert!(e.contains("used by two entries"), "{e}");
        let numeric = format!(
            "schema = 1\nid = \"p\"\ntitle = \"P\"\n{}",
            entry(Some("3"), "k")
        );
        let e = patch::check_repo_patch(&patch::parse_patch("p.patch.toml", &numeric).unwrap())
            .unwrap_err();
        assert!(e.contains("is a number"), "{e}");
        let (_t, dirs, m) = setup();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/p.patch.toml", text.into_bytes()),
            ],
        );
        pinned(&dirs, &m);
        let set = load(&dirs);
        assert_eq!(qids(&set), ["someorg/their-patches/a"]);
        assert!(
            set.errors
                .iter()
                .any(|e| e.name == "someorg/their-patches/p.patch.toml"
                    && e.error.contains("used by two entries")),
            "{:?}",
            set.errors
        );
    }

    #[test]
    fn transport_answers() {
        // A redirect: "repository moved", the old pin stays.
        let (_t, dirs, m) = setup();
        basic(&m);
        let pin = pinned(&dirs, &m);
        m.faults.lock().unwrap().moved = true;
        let e = check_one(&dirs, &m, &added(), None, NOW + CHECK_INTERVAL, &go).unwrap_err();
        assert!(matches!(e, RepoError::Moved(_)));
        let r = rec(&dirs, ADDED);
        assert_eq!(
            (r.pin, r.error.as_str()),
            (Some(pin.clone()), "repository moved")
        );
        // Another numeric id.
        *m.faults.lock().unwrap() = MemFaults {
            wrong_id: Some(7),
            ..Default::default()
        };
        let e = check_one(&dirs, &m, &added(), None, NOW + 2 * CHECK_INTERVAL, &go).unwrap_err();
        assert_eq!(e.to_string(), "this is not the repository you added");
        // A rate limit: its reset is kept and nothing is requested before it.
        let now = NOW + 3 * CHECK_INTERVAL;
        let reset = now + 3600;
        *m.faults.lock().unwrap() = MemFaults {
            rate_limit: Some(Some(reset)),
            ..Default::default()
        };
        assert!(matches!(
            check_one(&dirs, &m, &added(), None, now, &go),
            Err(RepoError::RateLimited { .. })
        ));
        let r = rec(&dirs, ADDED);
        assert_eq!(
            (r.rate_reset, r.retry_at, r.error.as_str()),
            (reset, reset, RATE_LIMITED)
        );
        assert_eq!(rate_limited_until(&state(&dirs), now), Some(reset));
        m.clear_requests();
        *m.faults.lock().unwrap() = MemFaults::default();
        let off = RepoTarget::official();
        for t in [&added(), &off] {
            let r = check_one(&dirs, &m, t, Some(OFF_ID), now + 1, &go);
            assert!(matches!(r, Err(RepoError::RateLimited { reset: Some(x) }) if x == reset));
        }
        assert!(pick_due(&state(&dirs), &[OFFICIAL_KEY, ADDED], now + 1).is_empty());
        assert!(m.requests().is_empty());
        // After the reset it runs again.
        assert!(check_one(&dirs, &m, &added(), None, reset, &go).is_ok());
        // A stopped check records nothing and leaves no candidate.
        let before = rec(&dirs, ADDED);
        let stop = || Err("off".to_string());
        assert!(matches!(
            check_one(&dirs, &m, &added(), None, reset + 1, &stop),
            Err(RepoError::Stopped(_))
        ));
        assert_eq!(rec(&dirs, ADDED), before);
    }

    #[test]
    fn check_timing_with_a_given_clock() {
        let mut r = RepoRecord::default();
        assert!(due(&r, NOW));
        record_ok(&mut r, NOW);
        assert!(!due(&r, NOW + CHECK_INTERVAL - 1));
        assert!(due(&r, NOW + CHECK_INTERVAL));
        record_err(&mut r, NOW, &RepoError::Network("offline".into()));
        assert_eq!(r.error, "offline");
        assert!(!due(&r, NOW + RETRY_AFTER_FAILURE - 1));
        assert!(due(&r, NOW + RETRY_AFTER_FAILURE));
        // A rate limit: GitHub's reset stops every repo until then, shown as it is; this
        // repo's own retry still waits the usual time.
        let limited = |reset| {
            let mut r = RepoRecord::default();
            record_err(&mut r, NOW, &RepoError::RateLimited { reset });
            r
        };
        let r5 = limited(Some(NOW + 5));
        assert_eq!(
            (r5.rate_reset, r5.retry_at, r5.error.as_str()),
            (NOW + 5, NOW + RETRY_AFTER_FAILURE, RATE_LIMITED)
        );
        let mut st = RepoState::default();
        st.repos.insert("o/a".into(), r5);
        assert_eq!(rate_limited_until(&st, NOW), Some(NOW + 5));
        assert_eq!(rate_limited_until(&st, NOW + 5), None, "over at the reset");
        // No reset given: a short default wait. A reset far ahead (a wrong clock, a proxy):
        // believed for at most two hours.
        assert_eq!(limited(None).rate_reset, NOW + RATE_LIMIT_WAIT);
        let far = limited(Some(NOW + 30 * 24 * 3600));
        assert_eq!(far.rate_reset, NOW + MAX_RATE_LIMIT_WAIT);
        assert_eq!(far.retry_at, NOW + MAX_RATE_LIMIT_WAIT);
        // A later check that works, or fails another way, lifts it.
        let mut r = far.clone();
        record_err(&mut r, NOW + 1, &RepoError::Network("offline".into()));
        assert_eq!(r.rate_reset, 0);
        let mut r = far;
        record_ok(&mut r, NOW + 1);
        assert_eq!(r.rate_reset, 0);
        // The cap of 5 added repos, longest unchecked first, the official one first.
        let mut st = RepoState::default();
        let keys: Vec<String> = (0..8).map(|i| format!("o/r{i}")).collect();
        for (i, k) in keys.iter().enumerate() {
            let mut r = RepoRecord::default();
            record_ok(&mut r, NOW - CHECK_INTERVAL - 100 + (7 - i as u64));
            st.repos.insert(k.clone(), r);
        }
        let mut fresh = RepoRecord::default();
        record_ok(&mut fresh, NOW);
        st.repos.insert("o/r3".into(), fresh);
        let mut all: Vec<&str> = vec![OFFICIAL_KEY];
        all.extend(keys.iter().map(String::as_str));
        let got = pick_due(&st, &all, NOW);
        assert_eq!(got, [OFFICIAL_KEY, "o/r7", "o/r6", "o/r5", "o/r4", "o/r2"]);
        // Check now ignores the waits, and a check with nothing new costs 2 requests.
        let (_t, dirs, m) = setup();
        basic(&m);
        pinned(&dirs, &m);
        m.clear_requests();
        assert!(!due(&rec(&dirs, ADDED), NOW + 1));
        let r = check_one(&dirs, &m, &added(), None, NOW + 1, &go).unwrap();
        assert_eq!(r, CheckResult::Unchanged);
        assert_eq!(
            m.requests(),
            [format!("repo {ADDED}"), format!("head {ADDED}")]
        );
        assert_eq!(rec(&dirs, ADDED).checked_at, NOW + 1);
    }

    #[test]
    fn first_add_review_accept_and_cancel() {
        let (_t, dirs, m) = setup();
        basic(&m);
        let CheckResult::Candidate(c) = check_one(&dirs, &m, &added(), None, NOW, &go).unwrap()
        else {
            panic!()
        };
        let store = RepoStore::new(&dirs);
        let set = load_set(&store.open(ADDED, &c).unwrap()).unwrap();
        let d = diff_sets(None, &set);
        assert_eq!((d.new, d.changed, d.removed), (2, 0, 0));
        let a = d.patches.iter().find(|p| p.id == "a").unwrap();
        assert_eq!(a.kind, DiffKind::New);
        assert!(a.default_on);
        assert!(!d.patches.iter().find(|p| p.id == "b").unwrap().default_on);
        let fields: Vec<&str> = a.entries[0]
            .fields
            .iter()
            .map(|f| f.field.as_str())
            .collect();
        assert_eq!(fields, ["key", "op", "value", "expect_sha256"]);
        assert_eq!(a.builds, "any build");
        // Cancel deletes the candidate and its record.
        preview_cancel(&dirs, ADDED).unwrap();
        assert!(!state(&dirs).repos.contains_key(ADDED));
        assert!(!dirs.patch_repos_dir().join(store_folder(ADDED)).exists());
        // Fetch again; Add pins it and writes the entry, switched off.
        let CheckResult::Candidate(c) = check_one(&dirs, &m, &added(), None, NOW, &go).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            accept(&dirs, ADDED, &"f".repeat(40)).unwrap_err(),
            "the update changed since you looked at it"
        );
        accept(&dirs, ADDED, &c.commit).unwrap();
        set_repo(&dirs, URL, false);
        let r = rec(&dirs, ADDED);
        assert_eq!((r.pin, r.candidate, r.repo_id), (Some(c), None, Some(ID)));
        assert!(qids(&load(&dirs)).is_empty(), "the repo is off");
        set_repo(&dirs, URL, true);
        assert_eq!(
            qids(&load(&dirs)),
            ["someorg/their-patches/a", "someorg/their-patches/b"]
        );
    }

    /// A file for a newer app shows in the review only as unreadable. After an upgrade it
    /// reads, but stays off until a review that lists it, with its entries, is accepted.
    #[test]
    fn a_file_for_a_newer_app_applies_only_after_its_own_review() {
        let (_t, dirs, m) = setup();
        let hidden = b"schema = 2\nid = \"hidden\"\ntitle = \"Hidden\"\nmin_app = \"1.9.0\"\n\
            [[loc]]\nkey = \"name_b\"\nop = \"set\"\nvalue = \"UNREVIEWED TEXT\"\n"
            .to_vec();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/shown.patch.toml", patch("shown", "name_a", "A")),
                ("patches/hidden.patch2.toml", hidden),
            ],
        );
        let hidden_qid = "someorg/their-patches/hidden";
        let pin = patch::with_app_version("1.8.0", || {
            let CheckResult::Candidate(c) = check_one(&dirs, &m, &added(), None, NOW, &go).unwrap()
            else {
                panic!("no candidate")
            };
            let set = load_set(&RepoStore::new(&dirs).open(ADDED, &c).unwrap()).unwrap();
            let d = diff_sets(None, &set);
            assert_eq!(d.new, 1);
            assert!(d.unreadable[0].newer_app);
            accept(&dirs, ADDED, &c.commit).unwrap();
            set_repo(&dirs, URL, true);
            assert_eq!(qids(&load(&dirs)), ["someorg/their-patches/shown"]);
            c
        });
        let r = rec(&dirs, ADDED);
        let reviewed = r.reviewed.as_ref().unwrap();
        assert_eq!(reviewed.app, "1.8.0");
        assert_eq!(
            reviewed.files.keys().collect::<Vec<_>>(),
            ["shown.patch.toml"]
        );

        patch::with_app_version("1.9.0", || {
            // It reads now, but nobody saw it: off, with an error that says why.
            let set = load(&dirs);
            assert_eq!(qids(&set), ["someorg/their-patches/shown"]);
            let e = set
                .errors
                .iter()
                .find(|e| e.name == "someorg/their-patches/hidden.patch2.toml")
                .unwrap();
            assert_eq!(e.error, NEEDS_REVIEW);
            // A check raises a review of the pinned commit that lists it as new.
            let got = check_one(&dirs, &m, &added(), None, NOW + CHECK_INTERVAL, &go).unwrap();
            assert_eq!(got, CheckResult::Candidate(pin.clone()));
            let r = rec(&dirs, ADDED);
            let base = review_base(&dirs, ADDED, &r).unwrap();
            let cand = load_set(&RepoStore::new(&dirs).open(ADDED, &pin).unwrap()).unwrap();
            let d = diff_sets(Some(&base), &cand);
            assert_eq!((d.new, d.changed, d.removed), (1, 0, 0));
            assert_eq!(d.patches[0].id, "hidden");
            assert!(
                serde_json::to_string(&d)
                    .unwrap()
                    .contains("UNREVIEWED TEXT")
            );
            assert!(
                !qids(&load(&dirs)).contains(&hidden_qid),
                "not before accept"
            );
            // Cancel keeps it off; the next check raises it again.
            preview_cancel(&dirs, ADDED).unwrap();
            assert!(!qids(&load(&dirs)).contains(&hidden_qid));
            assert_eq!(raise_held_reviews(&dirs).unwrap(), [ADDED]);
            accept(&dirs, ADDED, &pin.commit).unwrap();
            let set = load(&dirs);
            assert!(qids(&set).contains(&hidden_qid));
            assert!(!set.errors.iter().any(|e| e.error == NEEDS_REVIEW));
            assert!(raise_held_reviews(&dirs).unwrap().is_empty());
            assert_eq!(rec(&dirs, ADDED).reviewed.unwrap().app, "1.9.0");

            // A pin accepted before reviews were recorded holds its `min_app` files.
            let mut st = state(&dirs);
            st.repos.get_mut(ADDED).unwrap().reviewed = None;
            st.save(&dirs).unwrap();
            let json = std::fs::read_to_string(dirs.patch_repos_json()).unwrap();
            assert!(!json.contains("reviewed"), "{json}");
            assert_eq!(qids(&load(&dirs)), ["someorg/their-patches/shown"]);
            assert_eq!(raise_held_reviews(&dirs).unwrap(), [ADDED]);
        });
    }

    /// 1.8.0 read only schema 1, so its review skipped every schema 2 file, `min_app` or
    /// not. A pin with no review record therefore holds them all until one lists them.
    #[test]
    fn a_pin_without_a_review_record_holds_its_schema_2_files() {
        let (_t, dirs, m) = setup();
        let plain2 = b"schema = 2\nid = \"plain2\"\ntitle = \"Plain\"\n\
            [[loc]]\nkey = \"name_b\"\nop = \"set\"\nvalue = \"UNREVIEWED TEXT\"\n"
            .to_vec();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/shown.patch.toml", patch("shown", "name_a", "A")),
                ("patches/plain2.patch.toml", plain2),
            ],
        );
        let pin = pinned(&dirs, &m);
        let plain_qid = "someorg/their-patches/plain2";
        assert!(qids(&load(&dirs)).contains(&plain_qid));
        // The record an older app leaves: no `reviewed`.
        let mut st = state(&dirs);
        st.repos.get_mut(ADDED).unwrap().reviewed = None;
        st.save(&dirs).unwrap();
        let set = load(&dirs);
        assert_eq!(qids(&set), ["someorg/their-patches/shown"]);
        let e = set
            .errors
            .iter()
            .find(|e| e.name == "someorg/their-patches/plain2.patch.toml")
            .unwrap();
        assert_eq!(e.error, NEEDS_REVIEW);
        assert_eq!(raise_held_reviews(&dirs).unwrap(), [ADDED]);
        let r = rec(&dirs, ADDED);
        let base = review_base(&dirs, ADDED, &r).unwrap();
        let cand = load_set(&RepoStore::new(&dirs).open(ADDED, &pin).unwrap()).unwrap();
        let d = diff_sets(Some(&base), &cand);
        assert_eq!((d.new, d.changed, d.removed), (1, 0, 0));
        assert_eq!(d.patches[0].id, "plain2");
        accept(&dirs, ADDED, &pin.commit).unwrap();
        assert!(qids(&load(&dirs)).contains(&plain_qid));
    }

    #[test]
    fn a_candidate_waits_for_accept_and_the_review_matches_the_files() {
        let (_t, dirs, m) = setup();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&["b"])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/b.patch.toml", patch("b", "name_b", "B")),
                ("patches/gone.patch.toml", patch("gone", "name_g", "G")),
                ("patches/same.patch.toml", patch("same", "name_s", "S")),
            ],
        );
        let old = pinned(&dirs, &m);
        // a: value changed and guard dropped; b: default now on; gone: removed; new: new;
        // bad: unreadable.
        let a2 = String::from_utf8(patch("a", "name_a", "A2")).unwrap();
        let a2: String = a2
            .lines()
            .filter(|l| !l.starts_with("expect_sha256"))
            .map(|l| format!("{l}\n"))
            .collect();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", a2.into_bytes()),
                ("patches/b.patch.toml", patch("b", "name_b", "B")),
                ("patches/same.patch.toml", patch("same", "name_s", "S")),
                ("patches/new.patch.toml", patch("new", "name_n", "N")),
                (
                    "patches/bad.patch.toml",
                    b"schema = 3\nid = \"bad\"\ntitle = \"x\"\n".to_vec(),
                ),
            ],
        );
        let CheckResult::Candidate(c) =
            check_one(&dirs, &m, &added(), None, NOW + CHECK_INTERVAL, &go).unwrap()
        else {
            panic!()
        };
        // Apply still reads the old pin.
        let set = load(&dirs);
        let pinned_a = set
            .patches
            .iter()
            .find(|p| p.qid == "someorg/their-patches/a")
            .unwrap();
        assert_eq!(pinned_a.file.loc[0].value.as_deref(), Some("A"));
        assert!(
            set.patches
                .iter()
                .any(|p| p.qid == "someorg/their-patches/gone")
        );
        // The review.
        let store = RepoStore::new(&dirs);
        let before = load_set(&store.open(ADDED, &old).unwrap()).unwrap();
        let after = load_set(&store.open(ADDED, &c).unwrap()).unwrap();
        let d = diff_sets(Some(&before), &after);
        assert_eq!((d.changed, d.new, d.removed), (1, 1, 1));
        let a = d.patches.iter().find(|p| p.id == "a").unwrap();
        assert_eq!(a.kind, DiffKind::Changed);
        let f = &a.entries[0].fields;
        let get = |n: &str| f.iter().find(|x| x.field == n).cloned();
        assert_eq!(get("value").unwrap().new.as_deref(), Some("A2"));
        let guard = get("expect_sha256").unwrap();
        assert!(guard.old.is_some() && guard.new.is_none(), "guard dropped");
        assert_eq!(
            d.patches.iter().find(|p| p.id == "gone").unwrap().kind,
            DiffKind::Removed
        );
        assert!(!d.patches.iter().any(|p| p.id == "same"));
        assert_eq!(
            d.defaults,
            [DefaultChange {
                id: "b".into(),
                on: true
            }]
        );
        assert_eq!(d.unreadable.len(), 1);
        assert_eq!(d.unreadable[0].name, "bad.patch.toml");
        // Accept: the new set applies; an old app's unreadable file is listed, the rest apply.
        accept(&dirs, ADDED, &c.commit).unwrap();
        let set = load(&dirs);
        let mut got = qids(&set);
        got.sort();
        assert_eq!(
            got,
            [
                "someorg/their-patches/a",
                "someorg/their-patches/b",
                "someorg/their-patches/new",
                "someorg/their-patches/same"
            ]
        );
        assert!(
            set.errors
                .iter()
                .any(|e| e.name == "someorg/their-patches/bad.patch.toml")
        );
        // The old pin's folder is pruned.
        assert!(
            !dirs
                .patch_repos_dir()
                .join(store_folder(ADDED))
                .join(&old.commit)
                .exists()
        );
    }

    #[test]
    fn repo_rules_skip_a_file_and_keep_the_rest() {
        let (_t, dirs, m) = setup();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/a.patch.toml", patch("a", "name_a", "A")),
                ("patches/d.patch.toml", b"schema = 1\nid = \"d\"\ntitle = \"t\"\n[[data]]\nid = \"x\"\nrecord = \"r\"\nfield = \"desc_key\"\nexpect = \"\"\nset = \"\"\n".to_vec()),
                ("patches/f.patch.toml", b"schema = 1\nid = \"f\"\ntitle = \"t\"\n[[loc]]\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\nfill_name = true\n".to_vec()),
                ("patches/w.patch.toml", patch("other", "k", "v")),
            ],
        );
        pinned(&dirs, &m);
        let set = load(&dirs);
        assert_eq!(qids(&set), ["someorg/their-patches/a"]);
        let err = |n: &str| {
            set.errors
                .iter()
                .find(|e| e.name == format!("{ADDED}/{n}"))
                .map(|e| e.error.clone())
                .unwrap_or_default()
        };
        assert_eq!(
            err("d.patch.toml"),
            "patches from a repository may change text only"
        );
        assert_eq!(
            err("f.patch.toml"),
            "fill_name is for built-in patches only"
        );
        assert!(err("w.patch.toml").contains("does not match id"));
    }

    #[test]
    fn switches_and_identity() {
        let (_t, dirs, m) = setup();
        basic(&m);
        pinned(&dirs, &m);
        // A second repo with the same patch ids: side by side.
        let url2 = "https://github.com/other/pack";
        m.push(
            "other/pack",
            77,
            &[
                (REPO_TOML, &manifest(&[])),
                ("patches/a.patch.toml", &patch("a", "name_x", "X")),
            ],
        );
        let t2 = RepoTarget::added(RepoAddr::parse(url2).unwrap());
        let CheckResult::Candidate(c) = check_one(&dirs, &m, &t2, None, NOW, &go).unwrap() else {
            panic!()
        };
        accept(&dirs, "other/pack", &c.commit).unwrap();
        set_repo(&dirs, url2, true);
        let set = load(&dirs);
        assert_eq!(
            qids(&set),
            [
                "someorg/their-patches/a",
                "someorg/their-patches/b",
                "other/pack/a"
            ]
        );
        let rank =
            |s: &patch::PatchSet, q: &str| s.patches.iter().find(|p| p.qid == q).unwrap().rank;
        assert_eq!(rank(&set, "someorg/their-patches/a"), patch::RANK_ADDED);
        assert_eq!(rank(&set, "other/pack/a"), patch::RANK_ADDED + 1);
        // Reordering the list changes the ranks and the hash.
        let h = set.hash();
        update_config(&dirs, |r| {
            r.repo.reverse();
            Ok(())
        })
        .unwrap();
        let re = load(&dirs);
        assert_eq!(rank(&re, "other/pack/a"), patch::RANK_ADDED);
        assert_ne!(re.hash(), h);
        // opt_in starts off; `enabled` turns it on; `disabled` wins.
        let on =
            |s: &patch::PatchSet, q: &str| s.patches.iter().find(|p| p.qid == q).unwrap().enabled;
        assert!(!on(&set, "someorg/their-patches/b"));
        assert!(
            !set.patches
                .iter()
                .find(|p| p.qid == "someorg/their-patches/b")
                .unwrap()
                .default_on
        );
        let b = vec!["someorg/their-patches/b".to_string()];
        let sw = PatchSwitches {
            disabled: &[],
            enabled: &b,
        };
        assert!(on(
            &patch::load_patches(&dirs, sw, None),
            "someorg/their-patches/b"
        ));
        let sw = PatchSwitches {
            disabled: &b,
            enabled: &b,
        };
        assert!(!on(
            &patch::load_patches(&dirs, sw, None),
            "someorg/their-patches/b"
        ));
        // The download switch is not read by apply: pinned patches keep applying.
        update_config(&dirs, |r| {
            r.download = false;
            Ok(())
        })
        .unwrap();
        assert_eq!(qids(&load(&dirs)).len(), 3);
        // Repo switch off: not applied, store kept.
        set_repo(&dirs, url2, false);
        assert_eq!(qids(&load(&dirs)).len(), 2);
        assert!(
            dirs.patch_repos_dir()
                .join(store_folder("other/pack"))
                .exists()
        );
    }

    /// The command line's remove: a private repo is refused, decided under the lock that
    /// the removal itself holds (review fix 1).
    #[test]
    fn remove_public_refuses_a_private_repo() {
        let (_t, dirs, m) = setup();
        basic(&m);
        pinned(&dirs, &m);
        update_config(&dirs, |p| {
            for e in &mut p.repo {
                e.private = true;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            remove_public(&dirs, ADDED).unwrap_err(),
            PRIVATE_REMOVE_IN_APP
        );
        assert_eq!(Config::load(&dirs).unwrap().patch_repos.repo.len(), 1);
        update_config(&dirs, |p| {
            for e in &mut p.repo {
                e.private = false;
            }
            Ok(())
        })
        .unwrap();
        remove_public(&dirs, ADDED).unwrap();
        assert!(Config::load(&dirs).unwrap().patch_repos.repo.is_empty());
    }

    #[test]
    fn remove_drops_the_repo_everywhere() {
        let (_t, dirs, m) = setup();
        basic(&m);
        pinned(&dirs, &m);
        let ch = dirs.channel_dir("inst", "LIVE");
        std::fs::create_dir_all(&ch).unwrap();
        std::fs::write(
            ch.join(crate::state::PROFILE_TOML),
            "schema = 3\n[patches]\ndisabled = [\"name-fixes\", \"someorg/their-patches/a\"]\nenabled = [\"someorg/their-patches/b\", \"official/x\"]\n",
        )
        .unwrap();
        assert!(remove(&dirs, OFFICIAL_KEY).is_err());
        remove(&dirs, ADDED).unwrap();
        let p = crate::state::Profile::load_file(&crate::state::Profile::path(&ch)).unwrap();
        assert_eq!(p.disabled_patches(), ["name-fixes"]);
        assert_eq!(p.enabled_patches(), ["official/x"]);
        assert!(Config::load(&dirs).unwrap().patch_repos.repo.is_empty());
        assert!(!state(&dirs).repos.contains_key(ADDED));
        assert!(!dirs.patch_repos_dir().join(store_folder(ADDED)).exists());
    }

    #[test]
    fn orphan_previews_are_pruned() {
        let (_t, dirs, m) = setup();
        basic(&m);
        check_one(&dirs, &m, &added(), None, NOW, &go).unwrap();
        prune_orphans(&dirs, &[ADDED]).unwrap();
        assert!(
            state(&dirs).repos.contains_key(ADDED),
            "listed in the config"
        );
        std::fs::create_dir_all(dirs.patch_repos_dir().join("r-0000000000000000")).unwrap();
        prune_orphans(&dirs, &[]).unwrap();
        assert!(!state(&dirs).repos.contains_key(ADDED));
        assert_eq!(
            std::fs::read_dir(dirs.patch_repos_dir()).unwrap().count(),
            0
        );
    }

    fn official(m: &MemTransport, files: &[(&str, Vec<u8>)]) -> String {
        let f: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        m.push("voidput/starorg-codex-patches", OFF_ID, &f)
    }

    #[test]
    fn the_official_repo_needs_its_id_and_pins_at_once() {
        let (_t, dirs, m) = setup();
        official(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/o.patch.toml", patch("o", "name_o", "O")),
            ],
        );
        let off = RepoTarget::official();
        assert_eq!(
            check_one(&dirs, &m, &off, None, NOW, &go).unwrap(),
            CheckResult::NotPublished
        );
        assert!(m.requests().is_empty());
        let r = check_one(&dirs, &m, &off, Some(OFF_ID), NOW, &go).unwrap();
        let CheckResult::Pinned(pin) = r else {
            panic!("{r:?}")
        };
        let rec = rec(&dirs, OFFICIAL_KEY);
        assert_eq!((rec.pin, rec.candidate), (Some(pin), None));
        assert!(dirs.patch_repos_dir().join("official").is_dir());
        assert_eq!(qids(&load(&dirs)), ["official/o"]);
        // Another id than the compiled-in one is refused.
        official(&m, &[(REPO_TOML, manifest(&[]))]);
        assert!(matches!(
            check_one(&dirs, &m, &off, Some(OFF_ID + 1), NOW + CHECK_INTERVAL, &go),
            Err(RepoError::Refused(_))
        ));
        // Switched off: not applied.
        update_config(&dirs, |r| {
            r.official = false;
            Ok(())
        })
        .unwrap();
        assert!(qids(&load(&dirs)).is_empty());
    }

    /// The built-in `name-fixes` patch, copied into the official repo.
    fn copy(revision: u32, extra: &str) -> Vec<u8> {
        format!(
            "schema = 1\nid = \"name-fixes\"\ntitle = \"Copy\"\nrevision = {revision}\n{extra}[[loc]]\nkey = \"name_a\"\nop = \"set\"\nvalue = \"Fixed\"\nexpect_sha256 = \"{}\"\n",
            sha256_hex(b"Old")
        )
        .into_bytes()
    }

    fn name_fixes(set: &patch::PatchSet) -> &LoadedPatch {
        set.patches
            .iter()
            .find(|p| p.file.id == "name-fixes")
            .unwrap()
    }

    #[test]
    fn an_official_copy_replaces_its_built_in_only_when_newer_and_in_range() {
        let build = crate::build::BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        let load_on = |dirs: &AppDirs, disabled: &[String], build| {
            patch::load_patches(
                dirs,
                PatchSwitches {
                    disabled,
                    enabled: &[],
                },
                build,
            )
        };
        for (text, build_known, replaces) in [
            (copy(1, "builds = { game_min = \"4.10\" }\n"), true, true),
            (copy(1, ""), false, false),
            (copy(0, ""), true, false),
            (copy(1, "builds = { game_min = \"5.0\" }\n"), true, false),
        ] {
            let (_t, dirs, m) = setup();
            official(
                &m,
                &[
                    (REPO_TOML, manifest(&["name-fixes"])),
                    ("patches/name-fixes.patch.toml", text),
                ],
            );
            check_one(&dirs, &m, &RepoTarget::official(), Some(OFF_ID), NOW, &go).unwrap();
            let set = load_on(&dirs, &[], build_known.then_some(&build));
            let p = name_fixes(&set);
            assert_eq!(p.replaces_builtin, replaces);
            assert_eq!(p.qid, "name-fixes");
            assert_eq!(
                set.patches
                    .iter()
                    .filter(|p| p.file.id == "name-fixes")
                    .count(),
                1,
                "one row"
            );
            assert!(p.enabled, "opt_in is ignored for a copy");
            if replaces {
                assert_eq!(p.rank, patch::RANK_OFFICIAL);
                assert!(matches!(&p.origin, PatchOrigin::Repo { key, .. } if key == OFFICIAL_KEY));
                // Switched off by either id.
                for off in ["name-fixes", "official/name-fixes"] {
                    let set = load_on(&dirs, &[off.to_string()], Some(&build));
                    assert!(!name_fixes(&set).enabled, "{off}");
                }
                // The official repo off brings the built-in back.
                update_config(&dirs, |r| {
                    r.official = false;
                    Ok(())
                })
                .unwrap();
                let set = load_on(&dirs, &[], Some(&build));
                assert_eq!(name_fixes(&set).origin, PatchOrigin::Builtin);
            } else {
                assert_eq!(p.origin, PatchOrigin::Builtin);
            }
        }
        // A copy that breaks a repo rule is skipped: the built-in applies.
        let (_t, dirs, m) = setup();
        let bad = String::from_utf8(copy(1, ""))
            .unwrap()
            .replace("expect_sha256", "fill_name = true\n#");
        official(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/name-fixes.patch.toml", bad.into_bytes()),
            ],
        );
        check_one(&dirs, &m, &RepoTarget::official(), Some(OFF_ID), NOW, &go).unwrap();
        let set = load_on(&dirs, &[], Some(&build));
        assert_eq!(name_fixes(&set).origin, PatchOrigin::Builtin);
        assert!(
            set.errors
                .iter()
                .any(|e| e.name == "official/name-fixes.patch.toml")
        );
    }

    #[test]
    fn an_official_copy_never_replaces_a_built_in_with_data_or_curated_names() {
        let build = crate::build::BuildInfo::from_json(
            br#"{"Data":{"Branch":"sc-alpha-4.10.0","RequestedP4ChangeNum":"1"}}"#,
        )
        .unwrap();
        // `missing-names` has fill_name entries, `hockrow-p2m4-desc` a [[data]] entry.
        for id in ["missing-names", "hockrow-p2m4-desc"] {
            let (_t, dirs, m) = setup();
            let path = format!("patches/{id}.patch.toml");
            let text = format!(
                "schema = 1\nid = \"{id}\"\ntitle = \"Copy\"\nrevision = 1\n[[loc]]\nkey = \"name_a\"\nop = \"set\"\nvalue = \"X\"\n"
            );
            official(
                &m,
                &[
                    (REPO_TOML, manifest(&[])),
                    (path.as_str(), text.into_bytes()),
                ],
            );
            check_one(&dirs, &m, &RepoTarget::official(), Some(OFF_ID), NOW, &go).unwrap();
            let set = patch::load_patches(&dirs, PatchSwitches::default(), Some(&build));
            let rows: Vec<&LoadedPatch> = set.patches.iter().filter(|p| p.file.id == id).collect();
            assert_eq!(rows.len(), 1, "{id}: one row");
            assert_eq!(rows[0].origin, PatchOrigin::Builtin, "{id}");
            assert!(!rows[0].replaces_builtin);
            assert!(
                !rows[0].file.data.is_empty() || rows[0].file.loc.iter().any(|l| l.fill_name),
                "{id}: the built-in's own entries stay"
            );
            assert!(
                set.errors
                    .iter()
                    .any(|e| e.name == format!("official/{id}.patch.toml")
                        && e.error.contains("cannot replace")),
                "{id}: {:?}",
                set.errors
            );
        }
    }

    #[test]
    fn an_engine_run_over_repo_tiers() {
        let (_t, dirs, m) = setup();
        official(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/x.patch.toml", patch("x", "name_a", "O")),
            ],
        );
        check_one(&dirs, &m, &RepoTarget::official(), Some(OFF_ID), NOW, &go).unwrap();
        push(
            &m,
            &[
                (REPO_TOML, manifest(&[])),
                ("patches/x.patch.toml", patch("x", "name_a", "A")),
            ],
        );
        pinned(&dirs, &m);
        let set = load(&dirs);
        let stock = crate::ini::StockIni::parse(b"\xEF\xBB\xBFname_a=Old\r\n".to_vec());
        struct S(crate::ini::StockIni);
        impl patch::Snapshot for S {
            fn stock(&self) -> &crate::ini::StockIni {
                &self.0
            }
            fn generated_part(&self, _: usize) -> String {
                String::new()
            }
            fn final_value(&self, line: usize) -> String {
                self.0.value_at(line).unwrap_or_default().to_string()
            }
            fn added_value(&self, _: &str) -> Option<String> {
                None
            }
        }
        let (edits, outcomes, _) =
            patch::run(&set, &crate::model::GameData::default(), &S(stock), None);
        let of = |q: &str| outcomes.iter().find(|o| o.patch == q).unwrap().state;
        assert_eq!(of("official/x"), EntryState::Overridden);
        assert_eq!(of("someorg/their-patches/x"), EntryState::Applies);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].value, "A");
    }

    #[test]
    fn check_dir_uses_the_same_rules() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::create_dir_all(d.join("patches/sub")).unwrap();
        std::fs::write(d.join(REPO_TOML), manifest(&[])).unwrap();
        std::fs::write(d.join("patches/a.patch.toml"), patch("a", "k", "v")).unwrap();
        std::fs::write(d.join("patches/sub/c.patch.toml"), patch("c", "k", "v")).unwrap();
        std::fs::write(d.join("patches/b.patch.toml"), b"schema = 1\nid = \"b\"\ntitle = \"t\"\n[[data]]\nid = \"x\"\nrecord = \"r\"\nfield = \"desc_key\"\nexpect = \"\"\nset = \"\"\n").unwrap();
        let set = check_dir(d).unwrap();
        assert_eq!(set.patches.len(), 1);
        assert_eq!(set.errors.len(), 1);
        std::fs::write(d.join("patches/A.patch.toml"), patch("A", "k", "v")).unwrap();
        // Case-sensitive file systems only can hold both names.
        if std::fs::read_dir(d.join("patches")).unwrap().count() == 4 {
            assert!(check_dir(d).unwrap_err().contains("differ only in case"));
        }
        std::fs::remove_file(d.join("patches/A.patch.toml")).unwrap();
        std::fs::write(d.join("patches/con.patch.toml"), patch("con", "k", "v")).unwrap();
        assert!(check_dir(d).is_err());
        std::fs::remove_file(d.join("patches/con.patch.toml")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join(REPO_TOML), d.join("patches/l.patch.toml")).unwrap();
            assert!(check_dir(d).unwrap_err().contains("not a regular file"));
            std::fs::remove_file(d.join("patches/l.patch.toml")).unwrap();
        }
        std::fs::remove_file(d.join(REPO_TOML)).unwrap();
        assert!(check_dir(d).is_err(), "no patch-repo.toml");
    }
}
