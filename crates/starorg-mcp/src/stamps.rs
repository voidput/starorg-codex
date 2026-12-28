//! Dataset stamps: what each cached dataset was made by.
//!
//! **Layout.** A build folder keeps its datasets in [`DIR`] (`<build folder>/by-code/`), one
//! file per dataset and code key: `<dataset>.<key>.json` ([`file`], key [`file_key`]: the
//! dataset's [`code_of`] and prebuilt rule, for the search index the keys of its inputs).
//! Two versions of the app (the installed app, its launch-hook CLI, an MCP server of another
//! build) that share the cache folder therefore keep a copy each of a dataset whose code
//! differs between them and share the one whose code is the same; neither replaces or judges
//! the other's file. Versions before this layout kept `<dataset>.json` and its stamp in the
//! build folder itself ([`legacy_file`]); such a file stamped for this code is taken over
//! ([`adopt`]: a hard link, or a copy, the earlier version keeps its own), the rest is left to
//! that version and to tidying (`crate::store::Store::tidy`).
//!
//! Beside every `<dataset>.<key>.json` sits `<dataset>.<key>.stamp`, a small JSON file:
//! the key the dataset was written under ([`expected_code`]), where it came from (`local`:
//! extracted from this computer's `Data.p4k`; `dump:<tag>@r<n>-<commit12>`, or
//! `dump:<tag>@<commit12>` for a dump without a checked revision: a verified prebuilt dataset
//! of the same build from `voidput/sc-gamedata-dumps`, [`crate::prebuilt`], with `dumpRef`,
//! the tag ref it was read under; `derived`: built from other datasets), and the size and
//! SHA-256 of the file it describes. A `dump:<tag>` stamp of an older version names no
//! revision: it is served until the tag could be asked, then taken again.
//!
//! A dataset is served only while its stamp is current ([`current`]): the key is the one this
//! app expects for it now and the file is the one the stamp describes. Anything else (no
//! stamp, another key, another file) is extracted again. One file per dataset, written after
//! the dataset with a temp file and a rename, and only when the file on disk is the one the
//! writer made ([`write`]'s `expect`), so a stamp never vouches for another process's file.
//!
//! A served file is replaced as a pair with its stamp ([`swap`]): the stamp first names the
//! new file as `next` beside the old one, then the new file is renamed into place, then the
//! stamp names it alone. A crash in between leaves a stamp that still vouches for whichever
//! file is there ([`keyed`] picks `next` when the file is that one).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/dataset_codes.rs"));

/// Bumped when a stamp's meaning changes (every stamp is then stale). 2: dump stamps carry
/// their acceptance rule, the search index its input files.
pub const STAMP_FORMAT: u32 = 2;

/// Suffix of a stamp file.
pub const EXT: &str = ".stamp";

/// `local` source: extracted from the channel's own `Data.p4k`.
pub const LOCAL: &str = "local";
/// `derived` source: built from other datasets of the folder (the search index).
pub const DERIVED: &str = "derived";
/// Prefix of a prebuilt dataset's source: `dump:<tag>@<revision>`.
pub const DUMP_PREFIX: &str = "dump:";

/// The source of a dataset taken from revision `revision` (`r3-9a387f3c0d1e`, or a short
/// commit id; [`crate::prebuilt::Fetched::revision`]) of the dump tagged `tag`:
/// `dump:<tag>@<revision>`.
pub fn dump_source(tag: &str, revision: &str) -> String {
    format!("{DUMP_PREFIX}{tag}@{revision}")
}

/// The tag and revision of a `dump:` source (`None` revision: a stamp written before
/// revisions were recorded).
pub fn dump_parts(source: &str) -> Option<(&str, Option<&str>)> {
    let rest = source.strip_prefix(DUMP_PREFIX)?;
    Some(match rest.split_once('@') {
        Some((tag, rev)) => (tag, Some(rev)),
        None => (rest, None),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    /// [`expected_code`] when it was written.
    pub code: String,
    /// [`LOCAL`], [`DERIVED`] or `dump:<tag>@<revision>` ([`dump_source`]).
    pub source: String,
    pub bytes: u64,
    pub sha256: String,
    /// A prebuilt dataset: the dump tag's ref when it was read
    /// ([`starorg_core::source::dump::DumpTransport::tag_ref`]); the same ref later means the
    /// same revision, so checking it takes one request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dump_ref: Option<String>,
    /// The file replacing this one, while [`swap`] runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Box<Stamp>>,
}

impl Stamp {
    /// The dump tag of a prebuilt dataset.
    pub fn dump_tag(&self) -> Option<&str> {
        dump_parts(&self.source).map(|p| p.0)
    }

    /// The dump revision of a prebuilt dataset (`r3-<commit12>` or a short commit id), when
    /// its stamp names one.
    pub fn dump_revision(&self) -> Option<&str> {
        dump_parts(&self.source).and_then(|p| p.1)
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn raw_code(dataset: &str) -> Option<&'static str> {
    DATASET_CODES
        .iter()
        .find(|(d, _)| *d == dataset)
        .map(|(_, c)| *c)
}

thread_local! {
    /// [`with_code_variant`]'s variant on this thread.
    static VARIANT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` as another version of the code would (tests only: every [`code_of`] on this
/// thread mixes `variant` in, so two "versions" can share one cache folder in one process).
#[doc(hidden)]
pub fn with_code_variant<T>(variant: &str, f: impl FnOnce() -> T) -> T {
    let before = VARIANT.with(|v| v.replace(Some(variant.to_string())));
    struct Restore(Option<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let b = self.0.take();
            VARIANT.with(|v| *v.borrow_mut() = b);
        }
    }
    let _r = Restore(before);
    f()
}

/// The code key of a dataset: the hash of the code that writes it (`build.rs`), the cache
/// format and the stamp format. A dataset `build.rs` does not know gets a key of every
/// dataset's code, so it is still extracted again whenever any of that code changes.
pub fn code_of(dataset: &str) -> String {
    let mut h = Sha256::new();
    h.update(format!(
        "{}:{STAMP_FORMAT}:{dataset}:",
        crate::store::CACHE_FORMAT
    ));
    if let Some(v) = VARIANT.with(|v| v.borrow().clone()) {
        h.update(format!("variant {v}:"));
    }
    match raw_code(dataset) {
        Some(c) => h.update(c),
        None => {
            for (d, c) in DATASET_CODES {
                h.update(format!("{d}={c};"));
            }
        }
    }
    hex(&h.finalize()[..8])
}

/// The key a stamp of `dataset` from `source` must carry in `dir` now: [`code_of`], plus for
/// a prebuilt dataset the rule it was accepted under ([`crate::prebuilt::rule_key`]: a
/// changed rule takes it again or extracts it), and for the search index the files it was
/// built from (the item-tags and ships stamps' SHA-256).
pub fn expected_code(dir: &Path, dataset: &str, source: &str) -> String {
    let base = code_of(dataset);
    let mut extra = String::new();
    if source.starts_with(DUMP_PREFIX) {
        extra.push_str(&crate::prebuilt::rule_key(dataset));
    }
    if dataset == starorg_gamedata::search_index::NAME {
        for input in ["game-item-tags", "game-ships"] {
            extra.push_str(&keyed(dir, input).map(|s| s.sha256).unwrap_or_default());
            extra.push(';');
        }
    }
    if extra.is_empty() {
        return base;
    }
    let mut h = Sha256::new();
    h.update(base);
    h.update(extra);
    hex(&h.finalize()[..8])
}

/// The keyed datasets' folder of a build folder (see the module docs).
pub const DIR: &str = "by-code";

/// `<dir>/by-code`.
pub fn data_dir(dir: &Path) -> PathBuf {
    dir.join(DIR)
}

/// Every dataset a build folder can hold: the extractable ones and the search index.
pub fn datasets() -> Vec<&'static str> {
    let mut v = crate::worker::extractable();
    v.push(starorg_gamedata::search_index::NAME);
    v
}

/// The key in a dataset's file name: its [`code_of`] and the rule a prebuilt copy is taken
/// under ([`crate::prebuilt::rule_key`]), both fixed by this code; for the search index, the
/// keys of the two files it is built from. Versions that agree on it share the file.
pub fn file_key(dataset: &str) -> String {
    let mut h = Sha256::new();
    h.update(code_of(dataset));
    if dataset == starorg_gamedata::search_index::NAME {
        for input in ["game-item-tags", "game-ships"] {
            h.update(format!(";{}", file_key(input)));
        }
    } else {
        h.update(format!(";{}", crate::prebuilt::rule_key(dataset)));
    }
    hex(&h.finalize()[..8])
}

/// `<dataset>.<key>`: a dataset's file name without its extension.
pub fn stem(dataset: &str) -> String {
    format!("{dataset}.{}", file_key(dataset))
}

/// The key of this code's obtain hints file in a build folder: the code that builds them
/// (`HINTS_CODE`) and every dataset's [`file_key`].
pub fn hints_key() -> String {
    let mut h = Sha256::new();
    h.update(env!("HINTS_CODE"));
    for d in datasets() {
        h.update(format!(";{d}={}", file_key(d)));
    }
    hex(&h.finalize()[..8])
}

/// `<dir>/by-code/<dataset>.<key>.json`: this code's file of a dataset.
pub fn file(dir: &Path, dataset: &str) -> PathBuf {
    data_dir(dir).join(format!("{}.json", stem(dataset)))
}

/// `<dir>/by-code/<dataset>.<key>.stamp`.
pub fn path(dir: &Path, dataset: &str) -> PathBuf {
    data_dir(dir).join(format!("{}{EXT}", stem(dataset)))
}

/// `<dir>/<dataset>.json`: where versions before the keyed layout kept a dataset.
pub fn legacy_file(dir: &Path, dataset: &str) -> PathBuf {
    dir.join(format!("{dataset}.json"))
}

/// `<dir>/<dataset>.stamp`: the stamp of a [`legacy_file`].
pub fn legacy_path(dir: &Path, dataset: &str) -> PathBuf {
    dir.join(format!("{dataset}{EXT}"))
}

fn read_at(stamp: &Path) -> Option<Stamp> {
    let b = std::fs::read(stamp).ok()?;
    serde_json::from_slice(&b).ok()
}

/// The stamp beside a dataset, as written (current or not).
pub fn read(dir: &Path, dataset: &str) -> Option<Stamp> {
    read_at(&path(dir, dataset))
}

/// The stamp of a dataset's [`legacy_file`], as written.
pub fn read_legacy(dir: &Path, dataset: &str) -> Option<Stamp> {
    read_at(&legacy_path(dir, dataset))
}

/// SHA-256 of bytes, lower-case hex.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// SHA-256 and size of a file.
pub fn file_sum(file: &Path) -> std::io::Result<(String, u64)> {
    let bytes = std::fs::read(file)?;
    Ok((sha256(&bytes), bytes.len() as u64))
}

/// Stamp this code's file of a dataset ([`file`]) as it is now, from `source`. `expect`: the SHA-256 of what
/// the writer wrote; when the file on disk is another (a second process replaced it
/// meanwhile) nothing is stamped and this fails. Written with a temp file and a rename.
pub fn write(
    dir: &Path,
    dataset: &str,
    source: &str,
    expect: Option<&str>,
) -> std::io::Result<Stamp> {
    let (sha256, bytes) = file_sum(&file(dir, dataset))?;
    if let Some(e) = expect
        && e != sha256
    {
        return Err(std::io::Error::other(format!(
            "{dataset}.json was replaced by another process before it was stamped"
        )));
    }
    let s = Stamp {
        code: expected_code(dir, dataset, source),
        source: source.to_string(),
        bytes,
        sha256,
        dump_ref: None,
        next: None,
    };
    put(dir, dataset, &s)?;
    Ok(s)
}

/// Write a stamp file as given (temp file and rename).
fn put(dir: &Path, dataset: &str, s: &Stamp) -> std::io::Result<()> {
    let text = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    let target = path(dir, dataset);
    let tmp = data_dir(dir).join(format!("{}{EXT}.tmp-{}", stem(dataset), std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = starorg_core::fsutil::rename_retry(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Replace this code's file of a dataset ([`file`]) with `new_file` (a finished temp file in
/// [`data_dir`]) and its
/// stamp from `source` as one pair: the stamp names the new file as `next` first, the file
/// is renamed into place, then the stamp names it alone. At every step the stamp vouches for
/// the file on disk, the old one or the new one ([`keyed`]); a failed rename leaves the old
/// pair and removes the temp file.
pub fn swap(
    dir: &Path,
    dataset: &str,
    new_file: &Path,
    source: &str,
    dump_ref: Option<&str>,
) -> std::io::Result<Stamp> {
    let (sha256, bytes) = file_sum(new_file)?;
    let new = Stamp {
        code: expected_code(dir, dataset, source),
        source: source.to_string(),
        bytes,
        sha256,
        dump_ref: dump_ref.map(str::to_string),
        next: None,
    };
    let file = file(dir, dataset);
    if let Some(mut old) = read(dir, dataset).filter(|_| file.is_file()) {
        old.next = Some(Box::new(new.clone()));
        if let Err(e) = put(dir, dataset, &old) {
            let _ = std::fs::remove_file(new_file);
            return Err(e);
        }
    }
    if let Err(e) = starorg_core::fsutil::rename_retry(new_file, &file) {
        let _ = std::fs::remove_file(new_file);
        return Err(e);
    }
    put(dir, dataset, &new)?;
    Ok(new)
}

/// Point a prebuilt dataset's stamp at the dump tag's ref now (the same revision, pushed
/// again), so the next check is one request again. Only while the file is the stamped one.
pub fn set_dump_ref(dir: &Path, dataset: &str, dump_ref: &str) -> std::io::Result<()> {
    let Some(mut s) = read(dir, dataset).filter(|s| s.next.is_none()) else {
        return Ok(());
    };
    s.dump_ref = Some(dump_ref.to_string());
    put(dir, dataset, &s)
}

/// The stamp when its key is the one expected now (file not checked; while [`swap`] runs,
/// the stamp of whichever file has the size on disk).
pub fn keyed(dir: &Path, dataset: &str) -> Option<Stamp> {
    keyed_at(dir, dataset, read(dir, dataset)?, &file(dir, dataset))
}

/// [`keyed`] of a dataset's [`legacy_file`] and its stamp.
pub fn legacy_keyed(dir: &Path, dataset: &str) -> Option<Stamp> {
    keyed_at(
        dir,
        dataset,
        read_legacy(dir, dataset)?,
        &legacy_file(dir, dataset),
    )
}

fn keyed_at(dir: &Path, dataset: &str, s: Stamp, file: &Path) -> Option<Stamp> {
    let len = std::fs::metadata(file).ok().map(|m| m.len());
    effective(s, len).filter(|s| s.code == expected_code(dir, dataset, &s.source))
}

/// Of a stamp and its `next`, the one for a file of `len` bytes (the stamp itself when
/// neither or both fit).
fn effective(mut s: Stamp, len: Option<u64>) -> Option<Stamp> {
    let next = s.next.take();
    match next {
        Some(n) if len == Some(n.bytes) && len != Some(s.bytes) => Some(*n),
        _ => Some(s),
    }
}

/// Why this code's file of a dataset ([`file`]) is not current: missing, no stamp, a stamp
/// of another key, or a file other than the one stamped. `Ok` with the stamp when it may be
/// served (the caller adds its own rules for prebuilt datasets,
/// [`crate::store::Store::is_current`]). Reads and hashes the file.
pub fn current(dir: &Path, dataset: &str) -> Result<Stamp, String> {
    current_at(dir, dataset, &file(dir, dataset), &path(dir, dataset))
}

/// [`current`] of a dataset's [`legacy_file`] (the layout before keys): its stamp must name
/// this code's key for it.
pub fn legacy_current(dir: &Path, dataset: &str) -> Result<Stamp, String> {
    current_at(
        dir,
        dataset,
        &legacy_file(dir, dataset),
        &legacy_path(dir, dataset),
    )
}

fn current_at(dir: &Path, dataset: &str, file: &Path, stamp: &Path) -> Result<Stamp, String> {
    if !file.is_file() {
        return Err(format!("{dataset} is not cached"));
    }
    let mut s = read_at(stamp).ok_or_else(|| format!("{dataset} has no stamp"))?;
    // Neither the stamp nor the one a swap is putting in place names this code: no need to
    // hash the file (another version's, often large).
    let names = |x: &Stamp| x.code == expected_code(dir, dataset, &x.source);
    if !names(&s) && !s.next.as_deref().is_some_and(names) {
        return Err(format!("{dataset} was made by other code"));
    }
    let (sha, bytes) = file_sum(file).map_err(|e| format!("{}: {e}", file.display()))?;
    // While a swap runs: the new file's stamp once it is in place.
    if let Some(n) = s.next.take()
        && n.bytes == bytes
        && n.sha256 == sha
    {
        s = *n;
    }
    if s.code != expected_code(dir, dataset, &s.source) {
        return Err(format!("{dataset} was made by other code"));
    }
    if bytes != s.bytes || sha != s.sha256 {
        return Err(format!("{dataset} is not the file its stamp describes"));
    }
    Ok(s)
}

/// Take over a dataset's [`legacy_file`] whose stamp `s` ([`legacy_current`]) names this
/// code: a hard link to it (a copy where links are not possible) is put in place as this
/// code's file with its stamp, as one pair ([`swap`]). The legacy file and its stamp stay for
/// the version that wrote them.
pub fn adopt(dir: &Path, dataset: &str, s: &Stamp) -> std::io::Result<Stamp> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    std::fs::create_dir_all(data_dir(dir))?;
    let tmp = data_dir(dir).join(format!(
        "{}.json.tmp-adopt-{}-{}",
        stem(dataset),
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let from = legacy_file(dir, dataset);
    if std::fs::hard_link(&from, &tmp).is_err()
        && let Err(e) = std::fs::copy(&from, &tmp)
    {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let (sha, _) = file_sum(&tmp)?;
    // Used now, for tidying and the storage cap (a link keeps the earlier file's time).
    crate::store::touch_file(&tmp);
    if sha != s.sha256 {
        // Replaced by its version meanwhile.
        let _ = std::fs::remove_file(&tmp);
        return Err(std::io::Error::other(format!(
            "{dataset}.json was replaced while it was taken over"
        )));
    }
    swap(dir, dataset, &tmp, &s.source, s.dump_ref.as_deref())
}

/// A stamp's key names this code ([`expected_code`]), its file has the stamped size, and a
/// prebuilt one is not [`crate::prebuilt::known_bad`] (no hashing).
fn looks(dir: &Path, dataset: &str, s: Option<Stamp>, file: &Path) -> bool {
    let len = std::fs::metadata(file)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len());
    let Some(s) = s
        .and_then(|s| effective(s, len))
        .filter(|s| s.code == expected_code(dir, dataset, &s.source))
    else {
        return false;
    };
    if s.dump_tag()
        .is_some_and(|t| crate::prebuilt::known_bad(t, dataset).is_some())
    {
        return false;
    }
    len == Some(s.bytes)
}

/// [`current`] when the file's size alone matches its stamp (no hashing), and a prebuilt
/// dataset is not one [`crate::prebuilt::known_bad`]: for listings.
pub fn looks_current(dir: &Path, dataset: &str) -> bool {
    looks(dir, dataset, read(dir, dataset), &file(dir, dataset))
}

/// The datasets of a build folder this code may serve, as [`looks_current`] judges them,
/// with their files: this code's file, else a [`legacy_file`] stamped for this code (not
/// taken over yet; read only, for listings of an older build). Search index included.
pub fn listed(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    datasets()
        .into_iter()
        .filter_map(|d| {
            if looks_current(dir, d) {
                Some((d, file(dir, d)))
            } else {
                let f = legacy_file(dir, d);
                looks(dir, d, read_legacy(dir, d), &f).then_some((d, f))
            }
        })
        .collect()
}

/// A digest of this code's stamps in a build folder (code and file of each dataset): a value
/// built from the folder's datasets is current while this is the same. Other versions'
/// files and stamps do not count: their writes never make this code's values stale.
pub fn digest(dir: &Path) -> String {
    let mut h = Sha256::new();
    for d in datasets() {
        if let Some(s) = read(dir, d) {
            h.update(format!("{d}={}:{}:{};", s.code, s.sha256, s.source));
        }
    }
    hex(&h.finalize()[..8])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write this code's file of `dataset` in build folder `d`.
    fn put_file(d: &Path, dataset: &str, body: &str) {
        std::fs::create_dir_all(data_dir(d)).unwrap();
        std::fs::write(file(d, dataset), body).unwrap();
    }

    fn modules(dataset: &str) -> &'static str {
        DATASET_MODULES
            .iter()
            .find(|(d, _)| *d == dataset)
            .map(|(_, m)| *m)
            .unwrap_or_default()
    }

    #[test]
    fn every_dataset_has_its_own_code_key() {
        let mut all = crate::worker::extractable();
        all.push(starorg_gamedata::search_index::NAME);
        for d in &all {
            assert!(raw_code(d).is_some(), "build.rs gives {d} no key");
        }
        assert_eq!(
            DATASET_CODES.len(),
            all.len(),
            "build.rs keys exactly the datasets: {DATASET_CODES:?}"
        );
        // Domains of their own code get keys of their own.
        assert_ne!(code_of("game-ships"), code_of("game-loot"));
        assert_ne!(code_of("game-strings-english"), code_of("game-ships"));
        assert_eq!(code_of("game-nope").len(), 16);
    }

    #[test]
    fn code_keys_cover_the_modules_a_domain_uses_and_not_the_query_layer() {
        let ships: Vec<&str> = modules("game-ships").split(' ').collect();
        for m in [
            "domains/ships",
            "domains/components",
            "helpers_ships",
            "records",
            "pipeline",
        ] {
            assert!(ships.contains(&m), "game-ships lacks {m}: {ships:?}");
        }
        assert!(modules("game-starmap").contains("domains/socpak"));
        assert!(modules("game-refining").contains("domains/commodities"));
        for (d, m) in DATASET_MODULES {
            assert!(
                !m.split(' ')
                    .any(|x| x.starts_with("query") || x == "fixtures"),
                "{d}: {m}"
            );
            assert!(
                // The paints name vehicles exactly as game-ships does, so they use its code.
                !m.contains("domains/ships") || ["game-ships", "game-paints"].contains(d),
                "{d}: {m}"
            );
        }
    }

    /// The `_schema` stamp and the diffs' schema corrections live outside the extraction code
    /// (`starorg_gamedata::schemas`, `starorg_core::schema_corrections`): changing either must
    /// not extract any dataset again.
    #[test]
    fn schema_stamps_and_corrections_are_not_in_any_code_key() {
        for (d, m) in DATASET_MODULES {
            assert!(!m.split(' ').any(|x| x == "schemas"), "{d}: {m}");
        }
        assert!(
            !CORE_MODULES.split(' ').any(|x| x == "schema_corrections"),
            "{CORE_MODULES}"
        );
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for f in [
            "starorg-gamedata/src/domain.rs",
            "starorg-gamedata/src/pipeline.rs",
            "starorg-gamedata/src/output.rs",
            "starorg-mcp/src/extract.rs",
        ] {
            let text = std::fs::read_to_string(dir.join(f)).unwrap();
            assert!(!text.contains("schemas::"), "{f}");
        }
    }

    /// `build.rs` leaves the query layer out of the keys, so a domain that used it would keep
    /// a stale dataset after a change there. What both need lives in a helper module.
    #[test]
    fn no_domain_uses_the_query_layer() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../starorg-gamedata/src/domains");
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap().path();
            let text = std::fs::read_to_string(&f).unwrap();
            assert!(!text.contains("crate::query"), "{}", f.display());
        }
    }

    #[test]
    fn stamp_vouches_only_for_the_file_it_describes() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        assert!(current(d, "game-loot").is_err());
        put_file(d, "game-loot", "{}");
        assert!(current(d, "game-loot").unwrap_err().contains("no stamp"));
        // Another process's file: not stamped.
        assert!(write(d, "game-loot", LOCAL, Some("00")).is_err());
        assert!(read(d, "game-loot").is_none());
        let s = write(d, "game-loot", LOCAL, Some(&sha256(b"{}"))).unwrap();
        assert_eq!(current(d, "game-loot").unwrap(), s);
        assert!(looks_current(d, "game-loot"));
        let before = digest(d);
        // Replaced since: refused.
        put_file(d, "game-loot", "{ }");
        assert!(
            current(d, "game-loot")
                .unwrap_err()
                .contains("not the file")
        );
        // Other code: refused.
        let mut other = s.clone();
        other.code = "0000000000000000".into();
        std::fs::write(path(d, "game-loot"), serde_json::to_vec(&other).unwrap()).unwrap();
        assert!(current(d, "game-loot").unwrap_err().contains("other code"));
        assert!(!looks_current(d, "game-loot"));
        assert_ne!(digest(d), before);
        // A dump stamp carries its rule: not the local key.
        let dump = write(d, "game-loot", &dump_source("4.10.201.48085", "r3"), None).unwrap();
        assert_eq!(dump.source, "dump:4.10.201.48085@r3");
        assert_eq!(dump.dump_tag(), Some("4.10.201.48085"));
        assert_eq!(dump.dump_revision(), Some("r3"));
        // A stamp of an older version: the tag, no revision.
        assert_eq!(
            dump_parts("dump:4.10.201.48085"),
            Some(("4.10.201.48085", None))
        );
        assert_eq!(dump_parts(LOCAL), None);
        assert_ne!(dump.code, code_of("game-loot"));
        assert!(current(d, "game-loot").is_ok());
        // A known-bad dump is never listed.
        put_file(d, "game-ships", "{}");
        write(d, "game-ships", "dump:4.10.200.58746", None).unwrap();
        assert!(!looks_current(d, "game-ships"));
    }

    #[test]
    fn a_swap_keeps_a_valid_pair_at_every_step() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let src = |r: &str| dump_source("4.10.201.48085", r);
        put_file(d, "game-loot", "{\"v\":1}");
        let old = write(d, "game-loot", &src("r2-aaaaaaaaaaaa"), None).unwrap();
        // Swapped in: the new pair, with its ref.
        std::fs::write(data_dir(d).join("new.tmp"), "{\"v\":22}").unwrap();
        let new = swap(
            d,
            "game-loot",
            &data_dir(d).join("new.tmp"),
            &src("r3-bbbbbbbbbbbb"),
            Some("ref3"),
        )
        .unwrap();
        assert!(!data_dir(d).join("new.tmp").exists());
        assert_eq!(current(d, "game-loot").unwrap(), new);
        assert_eq!(
            keyed(d, "game-loot").unwrap().dump_ref.as_deref(),
            Some("ref3")
        );
        // A crash after the stamp named `next` but before the rename: the old pair holds.
        let mut pending = old.clone();
        pending.next = Some(Box::new(new.clone()));
        put_file(d, "game-loot", "{\"v\":1}");
        put(d, "game-loot", &pending).unwrap();
        assert_eq!(current(d, "game-loot").unwrap(), old);
        assert_eq!(keyed(d, "game-loot").unwrap().source, old.source);
        // ... and after the rename, before the final stamp: the new pair holds.
        put_file(d, "game-loot", "{\"v\":22}");
        assert_eq!(current(d, "game-loot").unwrap(), new);
        assert_eq!(keyed(d, "game-loot").unwrap().source, new.source);
        // Neither file: refused.
        put_file(d, "game-loot", "{\"v\":333}");
        assert!(current(d, "game-loot").is_err());
        // A failed swap (no temp file): the old pair is untouched.
        put_file(d, "game-loot", "{\"v\":1}");
        put(d, "game-loot", &old).unwrap();
        assert!(
            swap(
                d,
                "game-loot",
                &data_dir(d).join("gone.tmp"),
                &src("r4-c"),
                None
            )
            .is_err()
        );
        assert_eq!(current(d, "game-loot").unwrap(), old);
        // The ref moves on its own when the same revision was pushed again.
        set_dump_ref(d, "game-loot", "ref3b").unwrap();
        assert_eq!(
            read(d, "game-loot").unwrap().dump_ref.as_deref(),
            Some("ref3b")
        );
        assert!(current(d, "game-loot").is_ok());
    }

    /// A stamp file for `file` as a version before the keyed layout wrote it, with `code`.
    fn legacy_stamp(d: &Path, dataset: &str, code: String) {
        let (sha256, bytes) = file_sum(&legacy_file(d, dataset)).unwrap();
        let s = Stamp {
            code,
            source: LOCAL.into(),
            bytes,
            sha256,
            dump_ref: None,
            next: None,
        };
        std::fs::write(legacy_path(d, dataset), serde_json::to_vec(&s).unwrap()).unwrap();
    }

    #[test]
    fn each_code_version_has_its_own_file_and_takes_over_a_legacy_one_stamped_for_it() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let index = starorg_gamedata::search_index::NAME;
        let ours = file(d, "game-loot");
        let theirs = with_code_variant("other", || file(d, "game-loot"));
        assert_ne!(ours, theirs);
        assert_eq!(ours.parent(), theirs.parent());
        assert_eq!(ours.parent(), Some(data_dir(d).as_path()));
        assert_eq!(
            file(d, "game-loot"),
            ours,
            "the variant ends with its closure"
        );
        assert_ne!(file_key(index), with_code_variant("x", || file_key(index)));
        assert_ne!(hints_key(), with_code_variant("x", hints_key));
        // A legacy file stamped for this code: taken over, the legacy pair stays.
        std::fs::write(legacy_file(d, "game-loot"), "{}").unwrap();
        legacy_stamp(d, "game-loot", expected_code(d, "game-loot", LOCAL));
        assert_eq!(listed(d), vec![("game-loot", legacy_file(d, "game-loot"))]);
        let s = legacy_current(d, "game-loot").unwrap();
        assert!(
            with_code_variant("other", || legacy_current(d, "game-loot"))
                .unwrap_err()
                .contains("other code")
        );
        let new = adopt(d, "game-loot", &s).unwrap();
        assert_eq!(current(d, "game-loot").unwrap(), new);
        assert_eq!(
            (new.code.as_str(), new.sha256.as_str()),
            (s.code.as_str(), s.sha256.as_str())
        );
        assert!(legacy_file(d, "game-loot").is_file() && legacy_path(d, "game-loot").is_file());
        assert_eq!(listed(d), vec![("game-loot", ours.clone())]);
        // Another version's writes leave this code's digest alone.
        let before = digest(d);
        with_code_variant("other", || {
            put_file(d, "game-loot", "[]");
            write(d, "game-loot", LOCAL, None).unwrap();
            assert!(current(d, "game-loot").is_ok());
        });
        assert_eq!(digest(d), before);
        assert!(current(d, "game-loot").is_ok());
        // Replaced by its version between the check and the take-over: refused, nothing left.
        std::fs::write(legacy_file(d, "game-mining"), "{}").unwrap();
        legacy_stamp(d, "game-mining", expected_code(d, "game-mining", LOCAL));
        let s = legacy_current(d, "game-mining").unwrap();
        std::fs::write(legacy_file(d, "game-mining"), "[]").unwrap();
        assert!(adopt(d, "game-mining", &s).is_err());
        assert!(!file(d, "game-mining").exists());
        assert!(
            std::fs::read_dir(data_dir(d))
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().contains(".tmp-")),
            "no temp file left"
        );
    }

    #[test]
    fn the_search_index_is_bound_to_the_files_it_was_built_from() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let name = starorg_gamedata::search_index::NAME;
        for f in ["game-item-tags", "game-ships", name] {
            put_file(d, f, "{}");
        }
        write(d, "game-item-tags", LOCAL, None).unwrap();
        write(d, "game-ships", LOCAL, None).unwrap();
        write(d, name, DERIVED, None).unwrap();
        assert!(current(d, name).is_ok());
        put_file(d, "game-ships", "{\"v\":2}");
        write(d, "game-ships", LOCAL, None).unwrap();
        assert!(current(d, name).is_err(), "ships changed: built again");
    }
}
