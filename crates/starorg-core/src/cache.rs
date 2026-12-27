//! Extraction cache (spec 4.2): `cache/<install-id>/<CHANNEL>/<cache-key>/`.
//!
//! - `<cache-key>` hashes the fingerprint (change number, `Data.p4k` size and mtime), the
//!   `GameData` schema number, the StarBreaker commit and the source, so an app update that
//!   changes the model layout never reads an old cache.
//! - Written into `<cache-key>.tmp-<pid>/`, files fsynced, then the directory is renamed.
//! - On every load `meta.json` is read and both files are hashed and compared. A mismatch
//!   deletes the entry.
//! - `base.ini` must start with the BOM and hold at least [`MIN_STOCK_KEYS`] keys, because
//!   validation compares our output against it.
//!
//! - `base.ini`, `gamedata.json` and `keyrefs.json` are stored gzipped (`<name>.gz`, about a
//!   seventh of the plain size; inflating a LIVE entry takes about 30 ms). `meta.json` hashes
//!   the uncompressed bytes. Entries written before compression (plain files) still load.
//! - A hit touches `meta.json`, so the storage cap ([`crate::storage`]) sees when the entry
//!   was last used.

use crate::discovery::Fingerprint;
use crate::fsutil;
use crate::groups::{KEYREFS_SCHEMA, KeyRefs};
use crate::ini::{BOM, StockIni};
use crate::model::{GAMEDATA_SCHEMA, GameData};
use crate::source::{Loaded, Origin, Warning};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MIN_STOCK_KEYS: usize = 50_000;
const META: &str = "meta.json";
const BASE: &str = "base.ini";
const GAMEDATA: &str = "gamedata.json";
/// Optional (addendum 8.2): entries written by a launch hook have none.
const KEYREFS: &str = "keyrefs.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyInputs {
    pub change: Option<u64>,
    pub p4k_size: u64,
    pub p4k_mtime_ns: u128,
    pub schema: u32,
    /// StarBreaker commit for local extraction.
    pub source_id: String,
    /// `local` or `dump`.
    pub source: String,
}

impl KeyInputs {
    pub fn local(fp: &Fingerprint, starbreaker_commit: &str) -> Self {
        Self {
            change: fp.change,
            p4k_size: fp.p4k_size,
            p4k_mtime_ns: fp.p4k_mtime_ns,
            schema: GAMEDATA_SCHEMA,
            source_id: starbreaker_commit.to_string(),
            source: "local".into(),
        }
    }

    pub fn key(&self) -> String {
        let text = serde_json::to_string(self).unwrap_or_default();
        fsutil::sha256_hex(text.as_bytes())[..24].to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Meta {
    inputs: KeyInputs,
    base_ini_sha256: String,
    gamedata_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keyrefs_sha256: Option<String>,
    origin: Origin,
    #[serde(default)]
    warnings: Vec<Warning>,
}

/// Why a cache entry was not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    Absent,
    /// Present but failed a check; it was deleted.
    Rejected(String),
}

fn check_stock(base: &[u8], min_keys: usize) -> Result<(), String> {
    if !base.starts_with(BOM) {
        return Err("base.ini has no BOM".into());
    }
    let keys = StockIni::parse(base.to_vec()).key_count();
    if keys < min_keys {
        return Err(format!("base.ini has {keys} keys, fewer than {min_keys}"));
    }
    Ok(())
}

pub fn entry_dir(channel_cache: &Path, inputs: &KeyInputs) -> PathBuf {
    channel_cache.join(inputs.key())
}

/// Load and verify an entry.
pub fn load(channel_cache: &Path, inputs: &KeyInputs, min_keys: usize) -> Result<Loaded, Miss> {
    let dir = entry_dir(channel_cache, inputs);
    if !dir.is_dir() {
        return Err(Miss::Absent);
    }
    match read_entry(&dir, inputs, min_keys) {
        Ok(l) => {
            fsutil::touch(&dir.join(META));
            Ok(l)
        }
        Err(why) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(Miss::Rejected(why))
        }
    }
}

/// Read and verify the entry in `dir`; changes nothing on disk.
fn read_entry(dir: &Path, inputs: &KeyInputs, min_keys: usize) -> Result<Loaded, String> {
    let meta: Meta = match fsutil::read_json(&dir.join(META)) {
        Ok(Some(m)) => m,
        Ok(None) => return Err("no meta.json".into()),
        Err(e) => return Err(e.to_string()),
    };
    if &meta.inputs != inputs {
        return Err("meta.json inputs differ from the key".into());
    }
    let (Ok(base), Ok(gd)) = (
        crate::gz::read_either(&dir.join(BASE)),
        crate::gz::read_either(&dir.join(GAMEDATA)),
    ) else {
        return Err("missing files".into());
    };
    if fsutil::sha256_hex(&base) != meta.base_ini_sha256 {
        return Err("base.ini hash mismatch".into());
    }
    if fsutil::sha256_hex(&gd) != meta.gamedata_sha256 {
        return Err("gamedata.json hash mismatch".into());
    }
    check_stock(&base, min_keys)?;
    let game_data: GameData =
        serde_json::from_slice(&gd).map_err(|e| format!("gamedata.json: {e}"))?;
    Ok(Loaded {
        keyrefs: load_keyrefs(dir, meta.keyrefs_sha256.as_deref()),
        base_ini: base,
        game_data,
        origin: meta.origin,
        warnings: meta.warnings,
    })
}

/// What a channel's cache holds of a build older than the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Earlier {
    /// No entry of an older build.
    None,
    /// An entry whose build has no change number, or two entries of the newest older build:
    /// which one is meant cannot be told.
    Ambiguous,
    /// The key inputs of the newest older build's entry.
    Entry(KeyInputs),
}

/// The entry of the newest build older than `change` in `channel_cache` (one channel of one
/// install), other than `current_key`. Ranked by the change number each entry's `meta.json`
/// was keyed with (`Data.RequestedP4ChangeNum`, one counter across branches), never by file
/// time. Entries of the same or a newer build are passed over, and so is one whose
/// `GameData` schema is outside `schemas`; a folder that is no readable entry is not looked at. Changes
/// nothing on disk.
pub fn earlier_entry(
    channel_cache: &Path,
    current_key: &str,
    change: u64,
    schemas: std::ops::RangeInclusive<u32>,
) -> Earlier {
    let Ok(rd) = std::fs::read_dir(channel_cache) else {
        return Earlier::None;
    };
    let mut older: Vec<KeyInputs> = Vec::new();
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == current_key || name.contains(".tmp-") || !e.path().is_dir() {
            continue;
        }
        let Ok(Some(meta)) = fsutil::read_json::<Meta>(&e.path().join(META)) else {
            continue;
        };
        if meta.inputs.key() != name {
            continue;
        }
        // Game data extracted in a form the caller cannot compare with the current build's
        // is no "build before".
        if !schemas.contains(&meta.inputs.schema) {
            continue;
        }
        match meta.inputs.change {
            None => return Earlier::Ambiguous,
            Some(c) if c < change => older.push(meta.inputs),
            Some(_) => {}
        }
    }
    let Some(newest) = older.iter().filter_map(|i| i.change).max() else {
        return Earlier::None;
    };
    let mut of_newest = older.into_iter().filter(|i| i.change == Some(newest));
    match (of_newest.next(), of_newest.next()) {
        (Some(i), None) => Earlier::Entry(i),
        _ => Earlier::Ambiguous,
    }
}

/// Read and verify an entry without using it: a failed check leaves it where it is (the next
/// store of the channel removes it) and a good one is not marked as used.
pub fn peek(channel_cache: &Path, inputs: &KeyInputs, min_keys: usize) -> Option<Loaded> {
    read_entry(&entry_dir(channel_cache, inputs), inputs, min_keys).ok()
}

/// Store an entry atomically and remove older entries of the channel.
pub fn store(
    channel_cache: &Path,
    inputs: &KeyInputs,
    loaded: &Loaded,
    min_keys: usize,
) -> std::io::Result<()> {
    check_stock(&loaded.base_ini, min_keys).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(channel_cache)?;
    let key = inputs.key();
    let dir = channel_cache.join(&key);
    let tmp = channel_cache.join(format!("{key}.tmp-{}", std::process::id()));
    let gd = serde_json::to_vec(&loaded.game_data).map_err(std::io::Error::other)?;
    let kr = match &loaded.keyrefs {
        Some(k) => Some(serde_json::to_vec(k).map_err(std::io::Error::other)?),
        None => None,
    };
    let meta = Meta {
        inputs: inputs.clone(),
        base_ini_sha256: fsutil::sha256_hex(&loaded.base_ini),
        gamedata_sha256: fsutil::sha256_hex(&gd),
        keyrefs_sha256: kr.as_deref().map(fsutil::sha256_hex),
        origin: loaded.origin.clone(),
        warnings: loaded.warnings.clone(),
    };
    let result = (|| {
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        std::fs::create_dir_all(&tmp)?;
        if let Some(kr) = &kr {
            write_gz(&tmp.join(KEYREFS), kr)?;
        }
        write_gz(&tmp.join(BASE), &loaded.base_ini)?;
        write_gz(&tmp.join(GAMEDATA), &gd)?;
        write_synced(
            &tmp.join(META),
            &serde_json::to_vec_pretty(&meta).map_err(std::io::Error::other)?,
        )?;
        fsutil::fsync_dir(&tmp)?;
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        crate::fsutil::rename_retry(&tmp, &dir)?;
        fsutil::fsync_dir(channel_cache)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
        return result;
    }
    // Old entries of this channel are of no further use.
    if let Ok(rd) = std::fs::read_dir(channel_cache) {
        for e in rd.filter_map(Result::ok) {
            if e.file_name().to_string_lossy() != key {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(())
}

/// `<plain>.gz` with `bytes` compressed; a plain file of the same name is removed.
fn write_gz(plain: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_synced(&crate::gz::gz_path(plain), &crate::gz::compress(bytes)?)?;
    match std::fs::remove_file(plain) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    std::io::Write::write_all(&mut f, bytes)?;
    f.sync_all()
}

/// `keyrefs.json` of an entry when present, hashed as `meta.json` says and of the current
/// schema; anything else counts as absent (grouping is then approximate, nothing else).
fn load_keyrefs(dir: &Path, sha: Option<&str>) -> Option<KeyRefs> {
    let sha = sha?;
    let bytes = crate::gz::read_either(&dir.join(KEYREFS)).ok()?;
    if fsutil::sha256_hex(&bytes) != sha {
        return None;
    }
    serde_json::from_slice::<KeyRefs>(&bytes)
        .ok()
        .filter(|k| k.schema == KEYREFS_SCHEMA)
}

/// Add (or replace) `keyrefs.json` of an existing, verified entry: the file is written first,
/// then `meta.json` is replaced through a temp file and a rename. An entry that no longer
/// exists is not recreated.
pub fn add_keyrefs(
    channel_cache: &Path,
    inputs: &KeyInputs,
    keyrefs: &KeyRefs,
) -> std::io::Result<()> {
    let dir = entry_dir(channel_cache, inputs);
    let mut meta: Meta = fsutil::read_json(&dir.join(META))?
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no cache entry"))?;
    if &meta.inputs != inputs {
        return Err(std::io::Error::other("cache entry is for other inputs"));
    }
    let bytes = serde_json::to_vec(keyrefs).map_err(std::io::Error::other)?;
    write_gz(&dir.join(KEYREFS), &bytes)?;
    meta.keyrefs_sha256 = Some(fsutil::sha256_hex(&bytes));
    let tmp = dir.join(format!("{META}.tmp-{}", std::process::id()));
    write_synced(
        &tmp,
        &serde_json::to_vec_pretty(&meta).map_err(std::io::Error::other)?,
    )?;
    fsutil::rename_retry(&tmp, &dir.join(META))?;
    fsutil::fsync_dir(&dir)
}

/// The entry's `base.ini` path when a verified entry exists (used by `patches` to evaluate
/// without extracting).
pub fn has_entry(channel_cache: &Path, inputs: &KeyInputs) -> bool {
    entry_dir(channel_cache, inputs).join(META).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded() -> Loaded {
        let mut base = BOM.to_vec();
        for i in 0..10 {
            base.extend_from_slice(format!("k{i}=v\r\n").as_bytes());
        }
        Loaded {
            base_ini: base,
            game_data: GameData::default(),
            keyrefs: None,
            origin: Origin::LocalExtraction {
                starbreaker_commit: "c".into(),
            },
            warnings: vec![],
        }
    }

    fn inputs() -> KeyInputs {
        KeyInputs::local(
            &Fingerprint {
                change: Some(1),
                p4k_size: 2,
                p4k_mtime_ns: 3,
            },
            "c",
        )
    }

    #[test]
    fn store_load_and_tamper() {
        let t = tempfile::tempdir().unwrap();
        let i = inputs();
        assert_eq!(load(t.path(), &i, 5).unwrap_err(), Miss::Absent);
        store(t.path(), &i, &loaded(), 5).unwrap();
        assert_eq!(load(t.path(), &i, 5).unwrap().base_ini, loaded().base_ini);
        // Too few keys for the real threshold: rejected and deleted.
        assert!(matches!(load(t.path(), &i, 50_000), Err(Miss::Rejected(_))));
        assert!(!entry_dir(t.path(), &i).exists());
        store(t.path(), &i, &loaded(), 5).unwrap();
        let gz_base = crate::gz::gz_path(&entry_dir(t.path(), &i).join(BASE));
        assert!(gz_base.is_file(), "stored compressed");
        assert!(!entry_dir(t.path(), &i).join(BASE).exists());
        std::fs::write(
            &gz_base,
            crate::gz::compress(b"\xEF\xBB\xBFtampered").unwrap(),
        )
        .unwrap();
        assert!(matches!(load(t.path(), &i, 5), Err(Miss::Rejected(_))));
        // Keyrefs: absent, then added to the entry, then tampered (dropped, entry kept).
        store(t.path(), &i, &loaded(), 5).unwrap();
        assert_eq!(load(t.path(), &i, 5).unwrap().keyrefs, None);
        let mut b = crate::groups::KeyRefsBuilder::new();
        b.add(crate::groups::RefSource::default(), ["@k1"]);
        let kr = b.finish();
        add_keyrefs(t.path(), &i, &kr).unwrap();
        assert_eq!(load(t.path(), &i, 5).unwrap().keyrefs, Some(kr.clone()));
        let mut with = loaded();
        with.keyrefs = Some(kr.clone());
        store(t.path(), &i, &with, 5).unwrap();
        assert_eq!(load(t.path(), &i, 5).unwrap().keyrefs, Some(kr));
        std::fs::write(
            crate::gz::gz_path(&entry_dir(t.path(), &i).join(KEYREFS)),
            crate::gz::compress(b"{}").unwrap(),
        )
        .unwrap();
        let l = load(t.path(), &i, 5).unwrap();
        assert_eq!(l.keyrefs, None);
        // A different schema or source is a different key.
        let mut other = i.clone();
        other.schema += 1;
        assert_ne!(other.key(), i.key());
    }

    fn of_change(change: Option<u64>, commit: &str) -> KeyInputs {
        KeyInputs::local(
            &Fingerprint {
                change,
                p4k_size: 2,
                p4k_mtime_ns: 3,
            },
            commit,
        )
    }

    /// Entries written side by side (`store` would remove the others).
    fn put(channel_cache: &Path, i: &KeyInputs) {
        let t = tempfile::tempdir().unwrap();
        store(t.path(), i, &loaded(), 5).unwrap();
        std::fs::create_dir_all(channel_cache).unwrap();
        std::fs::rename(entry_dir(t.path(), i), entry_dir(channel_cache, i)).unwrap();
    }

    #[test]
    fn the_newest_older_build_is_picked_by_its_change_number() {
        let t = tempfile::tempdir().unwrap();
        let (live, ptu) = (t.path().join("LIVE"), t.path().join("PTU"));
        let current = of_change(Some(100), "c");
        let same = GAMEDATA_SCHEMA..=GAMEDATA_SCHEMA;
        let pick = |dir: &Path| earlier_entry(dir, &current.key(), 100, same.clone());
        // Nothing cached, then only the current key.
        assert_eq!(pick(&live), Earlier::None);
        put(&live, &current);
        assert_eq!(pick(&live), Earlier::None);
        // Only a newer build, and the same build read by another app version: none older.
        put(&live, &of_change(Some(120), "c"));
        put(&live, &of_change(Some(100), "older app"));
        assert_eq!(pick(&live), Earlier::None);
        // Another channel's older build is not this channel's.
        put(&ptu, &of_change(Some(90), "c"));
        assert_eq!(pick(&live), Earlier::None);
        // Older builds: the newest of them, whatever the file times say.
        let older = of_change(Some(90), "c");
        put(&live, &of_change(Some(50), "c"));
        put(&live, &older);
        let oldest = entry_dir(&live, &of_change(Some(50), "c")).join(META);
        fsutil::touch(&oldest);
        assert_eq!(pick(&live), Earlier::Entry(older.clone()));
        let l = peek(&live, &older, 5).unwrap();
        assert_eq!(l.base_ini, loaded().base_ini);
        // Leftovers of a write and stray folders are no entries.
        std::fs::create_dir_all(live.join(format!("{}.tmp-1", of_change(Some(95), "c").key())))
            .unwrap();
        std::fs::create_dir_all(live.join("notes")).unwrap();
        assert_eq!(pick(&live), Earlier::Entry(older.clone()));
        // A newer older build in another schema is passed over, not picked and not a tie.
        let mut other_form = of_change(Some(95), "c");
        other_form.schema += 1;
        put(&live, &other_form);
        let mut same_build = older.clone();
        same_build.schema += 1;
        put(&live, &same_build);
        assert_eq!(pick(&live), Earlier::Entry(older.clone()));
        // A caller that can compare that other schema gets its newer build.
        let wide = GAMEDATA_SCHEMA..=GAMEDATA_SCHEMA + 1;
        assert_eq!(
            earlier_entry(&live, &current.key(), 100, wide),
            Earlier::Entry(other_form.clone())
        );
        // Two entries of that build: which one is meant cannot be told.
        put(&live, &of_change(Some(90), "other commit"));
        assert_eq!(pick(&live), Earlier::Ambiguous);
        // A build without a change number cannot be ranked.
        let t2 = tempfile::tempdir().unwrap();
        put(t2.path(), &of_change(None, "c"));
        assert_eq!(
            earlier_entry(t2.path(), &current.key(), 100, same.clone()),
            Earlier::Ambiguous
        );
        // A broken entry is not used, and peeking leaves it where it is.
        std::fs::write(
            crate::gz::gz_path(&entry_dir(&live, &older).join(GAMEDATA)),
            crate::gz::compress(b"{}").unwrap(),
        )
        .unwrap();
        assert!(peek(&live, &older, 5).is_none());
        assert!(entry_dir(&live, &older).is_dir());
    }

    /// An entry written before compression (plain files) still loads, hashes unchanged.
    #[test]
    fn plain_entries_from_before_compression_load() {
        let t = tempfile::tempdir().unwrap();
        let i = inputs();
        store(t.path(), &i, &loaded(), 5).unwrap();
        let dir = entry_dir(t.path(), &i);
        for name in [BASE, GAMEDATA] {
            let gz = crate::gz::gz_path(&dir.join(name));
            let plain = crate::gz::read_either(&dir.join(name)).unwrap();
            std::fs::remove_file(gz).unwrap();
            std::fs::write(dir.join(name), plain).unwrap();
        }
        assert_eq!(load(t.path(), &i, 5).unwrap().base_ini, loaded().base_ini);
    }

    /// Real data, read only: `STARORG_REAL_CACHE=<cache entry dir> cargo test --release -p
    /// starorg-core --lib cache::tests::real_entry_load_time -- --ignored --nocapture`. Copies
    /// the entry to a temp folder, then times a load of the plain copy and of a gzip one.
    #[test]
    #[ignore = "needs a real cache entry in STARORG_REAL_CACHE"]
    fn real_entry_load_time() {
        let src = PathBuf::from(std::env::var("STARORG_REAL_CACHE").expect("STARORG_REAL_CACHE"));
        let meta: Meta = fsutil::read_json(&src.join(META)).unwrap().unwrap();
        let i = meta.inputs.clone();
        let t = tempfile::tempdir().unwrap();
        let dir = entry_dir(t.path(), &i);
        std::fs::create_dir_all(&dir).unwrap();
        for n in [META, BASE, GAMEDATA, KEYREFS] {
            let b = crate::gz::read_either(&src.join(n)).unwrap();
            std::fs::write(dir.join(n), b).unwrap();
        }
        let size = |d: &Path| crate::storage::usage(d).bytes;
        let time = |what: &str| {
            let s = std::time::Instant::now();
            let l = load(t.path(), &i, MIN_STOCK_KEYS).unwrap();
            println!(
                "{what}: load {:?}, {} bytes on disk",
                s.elapsed(),
                size(&dir)
            );
            l
        };
        let l = time("plain");
        store(t.path(), &i, &l, MIN_STOCK_KEYS).unwrap();
        let g = time("gzip");
        assert_eq!(g.base_ini, l.base_ini);
    }
}
