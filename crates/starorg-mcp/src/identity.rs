//! Which game data an archive holds: the `<fingerprint>` of a cached build folder.
//!
//! The launcher applies small patches under one version and change number, and most touch no
//! file the datasets read (audio, textures). The identity therefore covers the datasets'
//! inputs only ([`starorg_gamedata::inputs`]): name, size and checksum of each, from the
//! archive's directory, whatever their order and place. A patch that touches none of them
//! keeps the folder; one that adds, removes or changes one gets a new one.
//!
//! The checksum is the entry's CRC-32C of the content. An entry with content whose field is 0
//! counts by CIG's SHA-256 of its stored bytes instead; that hash is not used throughout, as
//! packing the same content again changes it.
//!
//! Walking the directory (about 490 MB) takes a moment, so the answer is remembered per
//! archive path, size and modification time: in memory, and in [`MEMO`] in the cache folder
//! for the next process. An archive modified in the last [`SETTLE`] is not remembered: it may
//! still be written to within the clock's resolution.
//!
//! When the directory cannot be read (the launcher is writing it, a p4k v2 container) the
//! archive's size and last bytes stand in ([`Identity::whole`] is then false), asked again
//! after [`RETRY`].

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use starorg_gamedata::inputs;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The memo file, in the dataset cache folder (`<app cache>/mcp`).
pub const MEMO: &str = "archive-identity.json";

/// Bumped when the identity is computed another way.
const FORMAT: u32 = 1;

/// How long an archive must have been left alone before its identity is remembered.
const SETTLE: Duration = Duration::from_secs(3);

/// How long an identity from the archive's end is used before its directory is tried again.
const RETRY: Duration = Duration::from_secs(60);

/// How much of the archive's end stands in for a directory that cannot be read.
pub(crate) const ARCHIVE_END: u64 = 64 * 1024;

/// An archive's size and modification time (nanoseconds since 1970).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub size: u64,
    pub modified_ns: u64,
}

impl Seen {
    pub fn of(p4k: &Path) -> Option<Self> {
        let m = std::fs::metadata(p4k).ok()?;
        let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            size: m.len(),
            modified_ns: u64::try_from(t.as_nanos()).ok()?,
        })
    }

    fn settled(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        now.abs_diff(u128::from(self.modified_ns)) >= SETTLE.as_nanos()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// 8 hex digits.
    pub id: String,
    /// It covers the inputs; false: only the archive's size and end.
    pub whole: bool,
}

#[derive(Serialize, Deserialize)]
struct Remembered {
    #[serde(flatten)]
    seen: Seen,
    /// What was covered ([`covers`]).
    covers: String,
    id: String,
}

type Walk = Box<dyn Fn(&Path) -> Result<Vec<inputs::Entry>, String> + Send + Sync>;

/// The identities known to this process.
pub struct Identities {
    known: Mutex<HashMap<PathBuf, (Seen, Identity, Instant)>>,
    walk: Walk,
}

static SHARED: LazyLock<Identities> = LazyLock::new(|| Identities::new(Box::new(inputs::entries)));

/// The archive's identity, remembered in `cache_dir` when given.
pub fn of(cache_dir: Option<&Path>, p4k: &Path) -> Identity {
    SHARED.of(cache_dir, p4k)
}

/// The archive's identity read again now, whatever is remembered.
pub fn again(cache_dir: Option<&Path>, p4k: &Path) -> Identity {
    SHARED.again(cache_dir, p4k)
}

impl Identities {
    fn new(walk: Walk) -> Self {
        Self {
            known: Mutex::default(),
            walk,
        }
    }

    fn of(&self, cache_dir: Option<&Path>, p4k: &Path) -> Identity {
        // Held while walking: threads asking together wait for one walk.
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = Seen::of(p4k);
        if let (Some(seen), Some((at, id, when))) = (seen, known.get(p4k))
            && *at == seen
            && (id.whole || when.elapsed() < RETRY)
        {
            return id.clone();
        }
        if let (Some(seen), Some(dir)) = (seen, cache_dir)
            && let Some(id) = recall(dir, p4k, seen)
        {
            known.insert(p4k.to_path_buf(), (seen, id.clone(), Instant::now()));
            return id;
        }
        self.walk(&mut known, seen, cache_dir, p4k)
    }

    fn again(&self, cache_dir: Option<&Path>, p4k: &Path) -> Identity {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        self.walk(&mut known, Seen::of(p4k), cache_dir, p4k)
    }

    fn walk(
        &self,
        known: &mut HashMap<PathBuf, (Seen, Identity, Instant)>,
        seen: Option<Seen>,
        cache_dir: Option<&Path>,
        p4k: &Path,
    ) -> Identity {
        known.remove(p4k);
        let id = match (self.walk)(p4k).and_then(|e| digest(&e)) {
            Ok(id) => Identity { id, whole: true },
            Err(_) => Identity {
                id: by_end(p4k),
                whole: false,
            },
        };
        if let Some(seen) = seen
            && seen.settled()
            && Seen::of(p4k) == Some(seen)
        {
            known.insert(p4k.to_path_buf(), (seen, id.clone(), Instant::now()));
            if let (Some(dir), true) = (cache_dir, id.whole) {
                remember(dir, p4k, seen, &id.id);
            }
        }
        id
    }
}

fn hex8(h: Sha256) -> String {
    h.finalize()[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What an identity covers, for the memo: another app version may read other files.
fn covers() -> String {
    let mut h = Sha256::new();
    h.update(format!("{FORMAT}:{}:", crate::store::CACHE_FORMAT));
    for g in inputs::globs() {
        h.update(g);
        h.update([0]);
    }
    hex8(h)
}

fn digest(entries: &[inputs::Entry]) -> Result<String, String> {
    if !entries
        .iter()
        .any(|e| e.name.to_ascii_lowercase().ends_with(".dcb"))
    {
        return Err("no DataCore in the archive's directory".into());
    }
    let mut h = Sha256::new();
    h.update(format!("inputs:{FORMAT}:{}:", crate::store::CACHE_FORMAT));
    for e in entries {
        h.update((e.name.len() as u64).to_le_bytes());
        h.update(&e.name);
        h.update(e.uncompressed_size.to_le_bytes());
        h.update(e.crc32.to_le_bytes());
        if e.crc32 == 0 && e.uncompressed_size > 0 {
            h.update(
                e.stored_sha256
                    .ok_or_else(|| format!("{} has no checksum", e.name))?,
            );
        }
    }
    Ok(hex8(h))
}

/// The archive's size and last bytes (the end of its index), or its modification time when
/// those cannot be read.
fn by_end(p4k: &Path) -> String {
    let meta = std::fs::metadata(p4k).ok();
    let len = meta.as_ref().map_or(0, std::fs::Metadata::len);
    let mut h = Sha256::new();
    h.update(format!("{len}:{}:", crate::store::CACHE_FORMAT));
    match archive_end(p4k) {
        Ok(end) => h.update(end),
        Err(_) => {
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            h.update(format!("mtime:{mtime}"));
        }
    }
    hex8(h)
}

/// The last [`ARCHIVE_END`] bytes of the archive (all of a smaller one).
fn archive_end(p4k: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p4k)?;
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(ARCHIVE_END)))?;
    let mut end = Vec::new();
    f.take(ARCHIVE_END).read_to_end(&mut end)?;
    Ok(end)
}

type Memo = BTreeMap<String, Remembered>;

/// The memo; empty when missing or damaged.
fn read_memo(dir: &Path) -> Memo {
    starorg_core::fsutil::read_json(&dir.join(MEMO))
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn recall(dir: &Path, p4k: &Path, seen: Seen) -> Option<Identity> {
    let r = read_memo(dir).remove(p4k.to_str()?)?;
    let hex = r.id.len() == 8 && r.id.bytes().all(|b| b.is_ascii_hexdigit());
    (hex && r.seen == seen && seen.settled() && r.covers == covers()).then_some(Identity {
        id: r.id,
        whole: true,
    })
}

/// Best effort: without it the next process walks the directory again. Two processes writing
/// at once can lose one entry, at the same price.
fn remember(dir: &Path, p4k: &Path, seen: Seen, id: &str) {
    let Some(key) = p4k.to_str() else { return };
    let mut memo = read_memo(dir);
    memo.retain(|p, _| Path::new(p).is_file());
    memo.insert(
        key.to_string(),
        Remembered {
            seen,
            covers: covers(),
            id: id.to_string(),
        },
    );
    let _ = starorg_core::fsutil::write_json(&dir.join(MEMO), &memo);
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_data::directory::synthetic::{archive, archive_with};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const DCB: (&str, &[u8]) = ("Data\\Game2.dcb", b"datacore");
    const INI: (&str, &[u8]) = ("Data\\Localization\\english\\global.ini", b"a=b");
    const POD: (&str, &[u8]) = ("Data\\ObjectContainers\\PU\\loc\\a.socpak", b"zip");
    const KIT: (&str, &[u8]) = ("Data\\Scripts\\Loadouts\\npc\\a.xml", b"<a/>");
    const SND: (&str, &[u8]) = ("Data\\Libs\\GameAudio\\a.xml", b"<s/>");

    fn put(p4k: &Path, bytes: &[u8], age: u64) {
        std::fs::write(p4k, bytes).unwrap();
        aged(p4k, age);
    }

    fn aged(p4k: &Path, age: u64) {
        std::fs::File::options()
            .write(true)
            .open(p4k)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(age))
            .unwrap();
    }

    fn id_of(bytes: &[u8]) -> Identity {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Data.p4k");
        put(&p, bytes, 100);
        of(None, &p)
    }

    #[test]
    fn only_the_inputs_count_not_their_place() {
        let base = id_of(&archive(&[DCB, INI, POD, KIT, SND], 0));
        assert!(base.whole);
        assert_eq!(base.id.len(), 8);
        let same = |files: &[(&str, &[u8])], lead| assert_eq!(id_of(&archive(files, lead)), base);
        same(&[SND, KIT, POD, INI, DCB], 0);
        same(&[DCB, INI, POD, KIT, SND], 5000);
        // Audio changed, removed, added.
        same(&[DCB, INI, POD, KIT, (SND.0, b"<other/>")], 0);
        same(&[DCB, INI, POD, KIT], 0);
        same(
            &[DCB, INI, POD, KIT, SND, ("Data\\Objects\\b.cgf", b"x")],
            0,
        );

        let mut ids = vec![base.id.clone()];
        for files in [
            vec![(DCB.0, &b"datacorE"[..]), INI, POD, KIT, SND],
            vec![DCB, (INI.0, b"a=c"), POD, KIT, SND],
            vec![DCB, INI, (POD.0, b"ziq"), KIT, SND],
            vec![DCB, INI, POD, (KIT.0, b"<b/>"), SND],
            // Removed, added, renamed.
            vec![DCB, INI, KIT, SND],
            vec![
                DCB,
                INI,
                POD,
                KIT,
                SND,
                ("Data\\Scripts\\Loadouts\\b.xml", b""),
            ],
            vec![
                DCB,
                INI,
                ("Data\\ObjectContainers\\PU\\loc\\b.socpak", b"zip"),
                KIT,
                SND,
            ],
        ] {
            let i = id_of(&archive(&files, 0));
            assert!(i.whole);
            assert!(!ids.contains(&i.id), "{files:?}");
            ids.push(i.id);
        }
    }

    #[test]
    fn an_input_without_a_crc_counts_by_its_hash() {
        let no_crc = |n: &str, d: &[u8]| if n == KIT.0 { 0 } else { starorg_data_crc(d) };
        let a = id_of(&archive_with(&[DCB, INI, KIT], 0, no_crc));
        let b = id_of(&archive_with(&[DCB, INI, (KIT.0, b"<b/>")], 0, no_crc));
        assert!(a.whole && b.whole);
        assert_ne!(a, b, "same name and size, both CRC 0");
    }

    /// Any checksum that follows the content.
    fn starorg_data_crc(d: &[u8]) -> u32 {
        d.iter()
            .fold(7, |h, b| h * 31u32 % 65_521 + u32::from(*b) + 1)
    }

    /// What the worker reads must match the archive's directory: bytes the launcher is
    /// replacing under it are an error, not data.
    #[test]
    fn the_worker_refuses_entries_that_do_not_match_their_checksum() {
        use starorg_gamedata::domain::FileSource;
        use starorg_gamedata::source::{self, ArchiveFiles};
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Data.p4k");
        put(&p, &archive(&[DCB, INI, KIT], 0), 100);
        let files = source::open(&p, true).unwrap();
        assert_eq!(files.dcb, DCB.1);
        let files = ArchiveFiles::new(files.archive.unwrap());
        assert_eq!(files.read(KIT.0).unwrap(), KIT.1);

        let mut bytes = std::fs::read(&p).unwrap();
        for (_, content) in [KIT, DCB] {
            let at = bytes
                .windows(content.len())
                .position(|w| w == content)
                .unwrap();
            bytes[at] ^= 1;
        }
        std::fs::write(&p, &bytes).unwrap();
        assert!(files.read(KIT.0).unwrap_err().contains("CRC"));
        assert!(source::open(&p, false).err().unwrap().contains("CRC"));
    }

    fn counting() -> (Identities, Arc<AtomicUsize>) {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        let walk = move |p: &Path| {
            c.fetch_add(1, Ordering::SeqCst);
            inputs::entries(p)
        };
        (Identities::new(Box::new(walk)), n)
    }

    #[test]
    fn walked_once_per_archive_and_kept_for_the_next_process() {
        let d = tempfile::tempdir().unwrap();
        let (p, cache) = (d.path().join("Data.p4k"), d.path().join("cache"));
        put(&p, &archive(&[DCB, INI, SND], 0), 100);
        let (a, walks) = counting();
        let id = a.of(Some(&cache), &p);
        assert_eq!(a.of(Some(&cache), &p), id);
        assert_eq!(walks.load(Ordering::SeqCst), 1, "from memory");

        // Another process: from the file.
        let (b, walks) = counting();
        assert_eq!(b.of(Some(&cache), &p), id);
        assert_eq!(walks.load(Ordering::SeqCst), 0);

        // Only touched: walked again, the same identity.
        aged(&p, 50);
        assert_eq!(b.of(Some(&cache), &p), id);
        assert_eq!(walks.load(Ordering::SeqCst), 1);

        // Stale after a patch.
        put(&p, &archive(&[DCB, (INI.0, b"a=c"), SND], 0), 40);
        let (c, walks) = counting();
        let patched = c.of(Some(&cache), &p);
        assert_ne!(patched, id);
        assert_eq!(walks.load(Ordering::SeqCst), 1);

        // Damaged, or written by a version that covers other files: computed again, repaired.
        let memo = cache.join(MEMO);
        let good = std::fs::read_to_string(&memo).unwrap();
        for bad in [
            "{".to_string(),
            good.replace(&patched.id, "../evil"),
            good.replace(&covers(), "00000000"),
        ] {
            assert_ne!(bad, good);
            std::fs::write(&memo, bad).unwrap();
            let (e, walks) = counting();
            assert_eq!(e.of(Some(&cache), &p), patched);
            assert_eq!(walks.load(Ordering::SeqCst), 1);
            assert_eq!(std::fs::read_to_string(&memo).unwrap(), good);
        }
    }

    #[test]
    fn an_archive_just_written_is_not_remembered() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Data.p4k");
        put(&p, &archive(&[DCB, INI], 0), 0);
        let (a, walks) = counting();
        a.of(Some(d.path()), &p);
        a.of(Some(d.path()), &p);
        assert_eq!(walks.load(Ordering::SeqCst), 2);
        assert!(!d.path().join(MEMO).exists());
    }

    #[test]
    fn without_a_readable_directory_the_size_and_end_stand_in() {
        // Never remembered on disk; a touched archive keeps it, another end or size does not.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Data.p4k");
        let mut bytes = vec![7u8; 3 * ARCHIVE_END as usize];
        let ask = |bytes: &[u8], age| {
            put(&p, bytes, age);
            of(Some(d.path()), &p)
        };
        let first = ask(&bytes, 100);
        assert!(!first.whole);
        assert_eq!(ask(&bytes, 50), first, "only touched");
        let at = bytes.len() - 100;
        bytes[at] = 8;
        let patched = ask(&bytes, 40);
        assert_ne!(patched, first);
        bytes.insert(0, 7);
        assert_ne!(ask(&bytes, 30), patched);
        assert!(!d.path().join(MEMO).exists());
        // A directory without a DataCore, a cut archive and none at all.
        assert!(!ask(&archive(&[INI, SND], 0), 20).whole);
        let whole = archive(&[DCB, INI], 0);
        assert!(!ask(&whole[..300], 20).whole);
        let none = of(None, &d.path().join("none"));
        assert_eq!((none.id.len(), none.whole), (8, false));
    }
}
