//! When a blueprint or a contract was added to the game (spec first-seen-version).
//!
//! Two sources, merged per id ([`FirstSeen::added`]):
//!
//! 1. **The published index**, `first-seen.json` at the root of the dumps repository's
//!    `main` branch (schema [`SCHEMA`]): every published build in version order and, per kind,
//!    each id's first build, first LIVE build and (when it went away) last build. The app
//!    downloads it with the prebuilt game data switch (Settings -> Game, `[data]
//!    prebuilt_dumps`) and keeps the last good copy in its cache folder ([`index_path`]).
//!    Another schema is ignored quietly; a malformed file is refused and the old copy kept.
//! 2. **Local tracking** ([`Local`], [`local_path`]): the first build in which this install
//!    saw each id, written when the app reads a build's game data. Builds are ordered by
//!    version, not by when they were read. Every channel read before any channel's build
//!    changes is a baseline: everything in it is only "at or before" that build, never "added
//!    in" it; so is an id whose oldest build has no older build read before it. Never sent
//!    anywhere.
//!
//! The index wins when it has the id, else the local record, else nothing is known (a newer
//! build than the index, or the index off). Nothing here touches the network: the transport
//! is [`IndexTransport`], implemented in `starorg-net`, and the CLI and the MCP server never
//! call it.

use crate::appdirs::AppDirs;
use crate::fsutil;
use crate::source::SourceError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The one schema read. Any other one is ignored (not an error).
pub const SCHEMA: &str = "first-seen@1";
/// File name of the index, in the dumps repository and in the cache.
pub const FILE: &str = "first-seen.json";
/// Largest index accepted (it is about 250 KB).
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Most builds an index may list.
pub const MAX_BUILDS: usize = 2_000;
/// Most ids per kind, in the index and in the local file.
pub const MAX_IDS: usize = 200_000;
/// Most builds (build and channel) the local file keeps; past it new builds are not noted.
pub const MAX_LOCAL_BUILDS: usize = 1_000;
/// The local tracking file, in the data folder.
pub const LOCAL_FILE: &str = "first-seen-local.json";
/// Largest local file read.
pub const LOCAL_MAX_BYTES: u64 = 32 * 1024 * 1024;
/// How often the index is asked for again after a good answer.
pub const REFRESH_SECS: u64 = 24 * 60 * 60;
/// How soon after a failed request (offline, refused) it is tried again.
pub const RETRY_SECS: u64 = 60 * 60;

/// What an id is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Crafting blueprint records (`game-blueprints`).
    Blueprints,
    /// Contract-generator contracts (`game-contracts`).
    Contracts,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Blueprints, Kind::Contracts];

    fn key(self) -> &'static str {
        match self {
            Self::Blueprints => "blueprints",
            Self::Contracts => "contracts",
        }
    }
}

/// Where an [`AddedIn`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// The published index.
    Index,
    /// This install's own record.
    Local,
}

/// When one id (or the earliest of several) was added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedIn {
    /// The short game version for the headline (`5.0`). With `at_or_before`, the version it
    /// was there in or before.
    pub version: String,
    /// The first build it was seen in (`5.0.100.1`).
    pub build: String,
    /// Already in the oldest build known: only "`version` or earlier" is known.
    pub at_or_before: bool,
    /// The first LIVE build it was in, when known.
    pub live: Option<String>,
    /// Not on a LIVE build yet (only on PTU and other test channels so far).
    pub ptu_only: bool,
    /// Gone since: the first build without it, or `after <build>` (its last build) when the
    /// builds after that one were not published for this kind.
    pub removed: Option<String>,
    /// Builds before `build` were not published for this kind: it may date from this one on.
    pub earlier: Option<String>,
    pub origin: Origin,
}

// ------------------------------------------------------------------------------------------
// The published index
// ------------------------------------------------------------------------------------------

/// One build of the index.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IndexBuild {
    pub build: String,
    pub version: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub patch: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    first: usize,
    live: Option<usize>,
    last: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KindTable {
    /// Builds published for this kind, ascending.
    builds: Vec<usize>,
    baseline: usize,
    entries: HashMap<String, Entry>,
}

/// A parsed, checked index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub builds: Vec<IndexBuild>,
    kinds: BTreeMap<Kind, KindTable>,
}

#[derive(Deserialize)]
struct RawIndex {
    builds: Vec<IndexBuild>,
    #[serde(default)]
    kinds: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct RawKind {
    builds: Vec<usize>,
    baseline: usize,
    entries: HashMap<String, Vec<Option<usize>>>,
}

/// A build string or version: digits and dots only, short.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// An id: a record GUID or a short name, nothing that could be markup.
fn plain_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// `major.minor` of a version or build string, when the major version is a real one (the
/// oldest published build reads `1.0`, which says nothing).
pub fn short_version(v: &str) -> Option<String> {
    let mut it = v.split('.');
    let major: u32 = it.next()?.parse().ok()?;
    let minor: u32 = it.next()?.parse().ok()?;
    (major >= 2).then(|| format!("{major}.{minor}"))
}

impl Index {
    /// Read and check an index. `Ok(None)`: another schema (ignored quietly). `Err`: not a
    /// usable index of this schema (too big, not JSON, an index out of range ...).
    pub fn parse(bytes: &[u8]) -> Result<Option<Index>, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("more than {MAX_BYTES} bytes"));
        }
        let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("not JSON: {e}"))?;
        if v.get("_schema").and_then(Value::as_str) != Some(SCHEMA) {
            return Ok(None);
        }
        let raw: RawIndex = serde_json::from_value(v).map_err(|e| format!("bad shape: {e}"))?;
        let n = raw.builds.len();
        if n == 0 || n > MAX_BUILDS {
            return Err(format!("{n} builds"));
        }
        for b in &raw.builds {
            if !plain(&b.build) || !plain(&b.version) {
                return Err(format!("bad build {:?} / {:?}", b.build, b.version));
            }
            let short = |s: &Option<String>| s.as_ref().is_none_or(|s| s.len() <= 40);
            if !short(&b.channel) || !short(&b.patch) {
                return Err(format!("bad channel or patch of {}", b.build));
            }
        }
        let mut kinds = BTreeMap::new();
        for kind in Kind::ALL {
            let Some(k) = raw.kinds.get(kind.key()) else {
                continue;
            };
            let k: RawKind = serde_json::from_value(k.clone())
                .map_err(|e| format!("{}: bad shape: {e}", kind.key()))?;
            let at = |i: usize| -> Result<usize, String> {
                if i < n {
                    Ok(i)
                } else {
                    Err(format!("{}: build {i} of {n}", kind.key()))
                }
            };
            let mut builds = k
                .builds
                .iter()
                .map(|&i| at(i))
                .collect::<Result<Vec<_>, _>>()?;
            builds.sort_unstable();
            builds.dedup();
            let baseline = at(k.baseline)?;
            if builds.first() != Some(&baseline) {
                return Err(format!("{}: baseline is not its first build", kind.key()));
            }
            if k.entries.len() > MAX_IDS {
                return Err(format!("{}: {} ids", kind.key(), k.entries.len()));
            }
            let mut entries = HashMap::with_capacity(k.entries.len());
            for (id, e) in k.entries {
                if !plain_id(&id) {
                    return Err(format!("{}: bad id", kind.key()));
                }
                let (first, live, last) = match e.as_slice() {
                    [Some(f), l] => (*f, *l, None),
                    [Some(f), l, s] => (*f, *l, *s),
                    _ => return Err(format!("{}: bad entry for {id}", kind.key())),
                };
                let first = at(first)?;
                let live = live.map(at).transpose()?;
                let last = last.map(at).transpose()?;
                if live.is_some_and(|l| l < first) || last.is_some_and(|l| l < first) {
                    return Err(format!("{}: entry for {id} out of order", kind.key()));
                }
                entries.insert(id.to_ascii_lowercase(), Entry { first, live, last });
            }
            kinds.insert(
                kind,
                KindTable {
                    builds,
                    baseline,
                    entries,
                },
            );
        }
        Ok(Some(Index {
            builds: raw.builds,
            kinds,
        }))
    }

    /// Ids per kind (counts only).
    pub fn len(&self, kind: Kind) -> usize {
        self.kinds.get(&kind).map_or(0, |k| k.entries.len())
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.values().all(|k| k.entries.is_empty())
    }

    /// The headline version of build `i`: its own when it is a real one, else its patch's,
    /// else (for "or earlier" wording) the next build's that has one: a build listed before
    /// it in version order was there no later.
    fn headline(&self, i: usize, or_later: bool) -> Option<String> {
        let own = |b: &IndexBuild| {
            short_version(&b.version).or_else(|| b.patch.as_deref().and_then(short_version))
        };
        if let Some(v) = own(&self.builds[i]) {
            return Some(v);
        }
        if or_later {
            return self.builds[i + 1..].iter().find_map(own);
        }
        None
    }

    fn added(&self, kind: Kind, id: &str) -> Option<Ranked<usize>> {
        let t = self.kinds.get(&kind)?;
        let e = *t.entries.get(&id.to_ascii_lowercase())?;
        let baseline = e.first == t.baseline;
        // A first build without a trustworthy version (an old `1.x` tag) that is not the
        // baseline still answers from the index: "`<next real version>` or earlier".
        let (version, at_or_before) = match self.headline(e.first, baseline) {
            Some(v) => (v, baseline),
            None => (self.headline(e.first, true)?, true),
        };
        // The first build without it is named only when it is the next build of all; across
        // builds not published for this kind it went somewhere after its last sighting.
        let removed = e
            .last
            .map(|l| match t.builds.iter().copied().find(|&b| b > l) {
                Some(b) if b == l + 1 => self.builds[b].build.clone(),
                _ => format!("after {}", self.builds[l].build),
            });
        // Builds between the kind's previous build and the first sighting that were not
        // published for this kind: the id may date from the first of them.
        let earlier = (!at_or_before)
            .then(|| {
                let prev = t.builds.iter().copied().rfind(|&b| b < e.first)?;
                (prev + 1..e.first)
                    .find(|b| t.builds.binary_search(b).is_err())
                    .map(|b| self.builds[b].build.clone())
            })
            .flatten();
        let channel_known =
            |r: std::ops::Range<usize>| self.builds[r].iter().all(|b| b.channel.is_some());
        // The first LIVE build is said only when every build from the first sighting up to it
        // has a channel: older builds have none, so one of them may have been LIVE already.
        // Never for "or earlier" ones (it was there before the oldest build known).
        let live = e
            .live
            .filter(|&l| !at_or_before && channel_known(e.first..l));
        // PTU only: no build it was in is marked LIVE, and every one of them has a channel.
        let present_to = e.last.map_or(self.builds.len(), |l| l + 1);
        let ptu_only = e.live.is_none() && channel_known(e.first..present_to);
        Some(Ranked {
            first: e.first,
            live,
            last: e.last,
            added: AddedIn {
                version,
                build: self.builds[e.first].build.clone(),
                at_or_before,
                live: live.map(|l| self.builds[l].build.clone()),
                ptu_only,
                removed,
                earlier,
                origin: Origin::Index,
            },
        })
    }
}

/// One id's [`AddedIn`] with the order of its first, first LIVE and last builds (`K`: an index
/// into the index's builds, or a local build's version order), for merging several ids.
#[derive(Debug, Clone)]
struct Ranked<K> {
    first: K,
    live: Option<K>,
    /// Last build it was in, when gone since.
    last: Option<K>,
    added: AddedIn,
}

/// Several ids (one mission's contracts) as one: the headline (version, first build, "or
/// earlier", gap) of the earliest; the earliest first LIVE build of any; PTU only when all are;
/// removed only when all are, as of the last to go.
fn merge<K: Ord + Copy>(v: Vec<Ranked<K>>) -> Option<AddedIn> {
    let head = v.iter().min_by_key(|r| (r.first, !r.added.at_or_before))?;
    let mut a = head.added.clone();
    a.live = v
        .iter()
        .filter_map(|r| Some((r.live?, &r.added.live)))
        .min_by_key(|(k, _)| *k)
        .and_then(|(_, l)| l.clone());
    a.ptu_only = v.iter().all(|r| r.added.ptu_only);
    a.removed = if v.iter().all(|r| r.added.removed.is_some()) {
        v.iter()
            .max_by_key(|r| r.last)
            .and_then(|r| r.added.removed.clone())
    } else {
        None
    };
    Some(a)
}

// ------------------------------------------------------------------------------------------
// Local tracking
// ------------------------------------------------------------------------------------------

/// Schema of [`Local`] (2: builds ordered by version, several baseline builds).
pub const LOCAL_SCHEMA: u32 = 2;

/// One build this install read, in the order first read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalBuild {
    /// `Data.Version` (`5.0.100.1`).
    pub build: String,
    /// Short version from the branch (`5.0`), when known.
    #[serde(default)]
    pub version: Option<String>,
    /// The channel (`LIVE`, `PTU`, ...).
    pub channel: String,
}

/// Version order of a local build: its short version, then the build's own numbers after the
/// first two (an old `1.0.191.5` of branch 4.10 is a 4.10 build before `4.10.197.x`). `None`:
/// no version known, so it is older or newer than nothing.
type LocalOrder = (u32, u32, u64, u64);

impl LocalBuild {
    fn order(&self) -> Option<LocalOrder> {
        let v = self
            .version
            .clone()
            .or_else(|| short_version(&self.build))?;
        let mut v = v.split('.');
        let major = v.next()?.parse().ok()?;
        let minor = v.next()?.parse().ok()?;
        let mut n = self
            .build
            .split('.')
            .skip(2)
            .map(|x| x.parse::<u64>().unwrap_or(0));
        Some((major, minor, n.next().unwrap_or(0), n.next().unwrap_or(0)))
    }
}

/// One id: the oldest build (in version order) it was seen in and the oldest LIVE one
/// (indices into [`Local::builds`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSeen(pub u32, pub Option<u32>);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalKind {
    /// Builds read before any channel's build changed (the first run, and every channel met
    /// before an update): their ids are only "at or before" them.
    pub baseline: Vec<u32>,
    /// A channel's build has changed since the first read: a channel met from now on is no
    /// baseline.
    #[serde(default)]
    pub settled: bool,
    /// Every build read for the kind, in the order first read.
    pub read: Vec<u32>,
    pub ids: BTreeMap<String, LocalSeen>,
}

/// `first-seen-local.json`: what this install saw first where. Never sent anywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub schema: u32,
    pub builds: Vec<LocalBuild>,
    pub kinds: BTreeMap<Kind, LocalKind>,
}

fn is_live(channel: &str) -> bool {
    channel.eq_ignore_ascii_case("LIVE")
}

impl Local {
    /// The local file, or an empty record when there is none or it cannot be read (it is
    /// written again from the next read).
    pub fn load(path: &Path) -> Local {
        fsutil::read_limited(path, LOCAL_MAX_BYTES)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<Local>(&b).ok())
            .filter(|l| l.schema == LOCAL_SCHEMA && l.consistent())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        fsutil::write_atomic(path, &bytes)
    }

    fn consistent(&self) -> bool {
        let n = self.builds.len() as u32;
        self.builds.len() <= MAX_LOCAL_BUILDS
            && self.kinds.values().all(|k| {
                k.baseline.iter().chain(&k.read).all(|&b| b < n)
                    && k.ids.len() <= MAX_IDS
                    && k.ids.values().all(|s| s.0 < n && s.1.is_none_or(|l| l < n))
            })
    }

    fn order(&self, b: u32) -> Option<LocalOrder> {
        self.builds.get(b as usize)?.order()
    }

    /// `a` is an older build than `b` (both with a known version).
    fn older(&self, a: u32, b: u32) -> bool {
        matches!((self.order(a), self.order(b)), (Some(x), Some(y)) if x < y)
    }

    /// Note the ids of `kind` in `build`. Every channel read before any channel's build
    /// changes is a baseline; an id keeps the oldest build (by version, not by when it was
    /// read) it was seen in. `true` when anything changed (then save it).
    pub fn record<'a>(
        &mut self,
        kind: Kind,
        build: &LocalBuild,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> bool {
        if !plain(&build.build) || build.channel.is_empty() || build.channel.len() > 40 {
            return false;
        }
        self.schema = LOCAL_SCHEMA;
        let mut changed = false;
        let b = match self
            .builds
            .iter()
            .position(|x| x.build == build.build && x.channel == build.channel)
        {
            Some(i) => i as u32,
            None if self.builds.len() < MAX_LOCAL_BUILDS => {
                self.builds.push(build.clone());
                changed = true;
                (self.builds.len() - 1) as u32
            }
            None => return false,
        };
        let live = is_live(&build.channel).then_some(b);
        let mut k = self.kinds.remove(&kind).unwrap_or_default();
        if !k.read.contains(&b) {
            let same_channel = |r: &u32| self.builds[*r as usize].channel == build.channel;
            if k.read.iter().any(same_channel) {
                k.settled = true;
            }
            if !k.settled {
                k.baseline.push(b);
            }
            k.read.push(b);
            changed = true;
        }
        for id in ids {
            if !plain_id(id) {
                continue;
            }
            let id = id.to_ascii_lowercase();
            let room = k.ids.len() < MAX_IDS;
            match k.ids.get_mut(&id) {
                Some(s) => {
                    if self.older(b, s.0) {
                        s.0 = b;
                        changed = true;
                    }
                    if live.is_some() && s.1.is_none_or(|l| self.older(b, l)) && s.1 != live {
                        s.1 = live;
                        changed = true;
                    }
                }
                None if room => {
                    k.ids.insert(id, LocalSeen(b, live));
                    changed = true;
                }
                None => {}
            }
        }
        self.kinds.insert(kind, k);
        changed
    }

    fn added(&self, kind: Kind, id: &str) -> Option<Ranked<(Option<LocalOrder>, u32)>> {
        let k = self.kinds.get(&kind)?;
        let s = *k.ids.get(&id.to_ascii_lowercase())?;
        let b = self.builds.get(s.0 as usize)?;
        let version = b.version.clone().or_else(|| short_version(&b.build))?;
        // "Added in" only when an older build of the kind was read (and so lacked it) and its
        // first build is no baseline; else only "at or before".
        let at_or_before = k.baseline.contains(&s.0) || !k.read.iter().any(|&r| self.older(r, s.0));
        // Not on LIVE yet only when a LIVE build no older than it was read and lacked it.
        let ptu_only = s.1.is_none()
            && !at_or_before
            && k.read.iter().any(|&r| {
                is_live(&self.builds[r as usize].channel)
                    && matches!((self.order(r), b.order()), (Some(x), Some(y)) if x >= y)
            });
        let key = |i: u32| (self.order(i), i);
        Some(Ranked {
            first: key(s.0),
            live: s.1.map(key),
            last: None,
            added: AddedIn {
                version,
                build: b.build.clone(),
                at_or_before,
                live: s
                    .1
                    .and_then(|l| self.builds.get(l as usize))
                    .map(|x| x.build.clone()),
                ptu_only,
                removed: None,
                earlier: None,
                origin: Origin::Local,
            },
        })
    }
}

// ------------------------------------------------------------------------------------------
// Both
// ------------------------------------------------------------------------------------------

/// The index (when the switch is on and a copy is cached) and the local record.
#[derive(Debug, Clone, Default)]
pub struct FirstSeen {
    pub index: Option<Index>,
    pub local: Local,
}

impl FirstSeen {
    /// The index wins when it has the id, else the local record, else `None`.
    pub fn added(&self, kind: Kind, id: &str) -> Option<AddedIn> {
        if let Some(r) = self.index.as_ref().and_then(|i| i.added(kind, id)) {
            return Some(r.added);
        }
        self.local.added(kind, id).map(|r| r.added)
    }

    /// Several ids as one (the contracts of one mission, see [`merge`]): over the index when
    /// it has any of them, else over the local record.
    pub fn earliest<'a>(
        &self,
        kind: Kind,
        ids: impl IntoIterator<Item = &'a str> + Clone,
    ) -> Option<AddedIn> {
        if let Some(ix) = &self.index
            && let Some(a) = merge(
                ids.clone()
                    .into_iter()
                    .filter_map(|id| ix.added(kind, id))
                    .collect(),
            )
        {
            return Some(a);
        }
        merge(
            ids.into_iter()
                .filter_map(|id| self.local.added(kind, id))
                .collect(),
        )
    }
}

// ------------------------------------------------------------------------------------------
// Files and refresh
// ------------------------------------------------------------------------------------------

/// How the index is downloaded (GitHub in `starorg-net`; in memory in tests).
pub trait IndexTransport {
    /// The published index's bytes, at most `max`.
    fn index(&self, max: u64) -> Result<Vec<u8>, SourceError>;
}

/// The cached copy: `<cache>/first-seen/first-seen.json`.
pub fn index_path(dirs: &AppDirs) -> PathBuf {
    dirs.cache.join("first-seen").join(FILE)
}

fn checked_path(dirs: &AppDirs) -> PathBuf {
    dirs.cache.join("first-seen").join("checked.json")
}

/// The local tracking file: `<data>/first-seen-local.json`.
pub fn local_path(dirs: &AppDirs) -> PathBuf {
    dirs.data.join(LOCAL_FILE)
}

/// The cached index, when there is a usable one. Reads the cache only (no network): the CLI
/// and the MCP server may call it.
pub fn cached_index(dirs: &AppDirs) -> Option<Index> {
    let b = fsutil::read_limited(&index_path(dirs), MAX_BYTES).ok()??;
    Index::parse(&b).ok().flatten()
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Checked {
    at: u64,
    ok: bool,
    /// The try stored a copy (another schema answers `ok` without one).
    #[serde(default)]
    stored: bool,
}

/// Whether the index should be asked for again at `now` (unix seconds): a day after an answer
/// (a good copy or another schema), an hour after a failed try, at once when never asked or
/// the copy stored last time is gone.
pub fn due(dirs: &AppDirs, now: u64) -> bool {
    let c: Option<Checked> = fsutil::read_json(&checked_path(dirs)).ok().flatten();
    match c {
        None => true,
        Some(c) if c.stored && !index_path(dirs).is_file() => true,
        Some(c) => {
            let wait = if c.ok { REFRESH_SECS } else { RETRY_SECS };
            now < c.at || now - c.at >= wait
        }
    }
}

/// What [`refresh`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refreshed {
    /// A new copy was stored (ids per kind).
    Stored { blueprints: usize, contracts: usize },
    /// The published file has another schema: nothing stored, the old copy kept.
    OtherSchema,
}

/// Ask for the index once and store it when it is a good one; the old copy stays on any
/// failure. The time of the try is noted for [`due`] either way.
pub fn refresh(dirs: &AppDirs, t: &dyn IndexTransport, now: u64) -> Result<Refreshed, String> {
    let res = t
        .index(MAX_BYTES)
        .map_err(|e| e.to_string())
        .and_then(|b| match Index::parse(&b)? {
            None => Ok(Refreshed::OtherSchema),
            Some(ix) => {
                fsutil::write_atomic(&index_path(dirs), &b).map_err(|e| e.to_string())?;
                Ok(Refreshed::Stored {
                    blueprints: ix.len(Kind::Blueprints),
                    contracts: ix.len(Kind::Contracts),
                })
            }
        });
    let _ = fsutil::write_json(
        &checked_path(dirs),
        &Checked {
            at: now,
            ok: res.is_ok(),
            stored: matches!(res, Ok(Refreshed::Stored { .. })),
        },
    );
    res
}

#[cfg(test)]
#[path = "first_seen_tests.rs"]
mod tests;
