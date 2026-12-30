//! Per-plugin key-value storage behind the `storage` capability (task H16).
//!
//! One file per plugin id, `<storage dir>/<plugin id>.kv`, under the folder the app gives the
//! host (its data folder). The file is never larger than the manifest's `storage` size: a
//! change that would make it larger is refused (`Full`), one that makes it smaller always
//! goes through. The file is chosen from the plugin's own id, so no plugin can name another
//! one's file. A 1.x build never reads these files.
//!
//! Format, one entry per line after a header, keys sorted:
//!
//! ```text
//! starorg-plugin-storage 1
//! device.ffff-0001=written
//! ```
//!
//! Keys cannot hold `=` and values hold no control character, so no escaping is needed. A file
//! that does not read in this form is never overwritten: every call fails with `Io`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use starorg_plugin_api::{StorageBackend, StorageError};

use crate::host::{Shared, lock};

const HEADER: &str = "starorg-plugin-storage 1";
/// A file is read only up to this size; a manifest cannot ask for more, and a cap is held to
/// it in any case.
const READ_LIMIT: u64 = starorg_plugin_api::MAX_STORAGE;

pub(crate) fn file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.kv"))
}

/// Moves files saved under the built-ins' old id prefix (`com.voidput.x.kv`) to the new one
/// (`tools.starorg.x.kv`). A file already under the new name wins: the old one is left as it
/// is. Best effort: a folder that cannot be read, or a rename that fails, changes nothing.
pub(crate) fn migrate_legacy_ids(dir: &Path) {
    use crate::registry::{BUILT_IN_PREFIX, LEGACY_BUILT_IN_PREFIX};
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name
            .strip_prefix(LEGACY_BUILT_IN_PREFIX)
            .and_then(|r| r.strip_suffix(".kv"))
        else {
            continue;
        };
        if rest.is_empty() || rest.contains(['/', '\\']) {
            continue;
        }
        let target = file(dir, &format!("{BUILT_IN_PREFIX}{rest}"));
        if !target.exists() {
            let _ = std::fs::rename(e.path(), target);
        }
    }
}

/// The text of a space; its length in bytes is what the cap counts.
fn encode(map: &BTreeMap<String, String>) -> String {
    if map.is_empty() {
        return String::new();
    }
    let mut s = String::from(HEADER);
    s.push('\n');
    for (k, v) in map {
        s.push_str(k);
        s.push('=');
        s.push_str(v);
        s.push('\n');
    }
    s
}

fn unreadable() -> StorageError {
    StorageError::Io("the stored data is not in the expected form".into())
}

fn io(e: std::io::Error) -> StorageError {
    // The kind only: a path is not passed back to the plugin.
    StorageError::Io(e.kind().to_string())
}

fn decode(text: &str) -> Result<BTreeMap<String, String>, StorageError> {
    let mut map = BTreeMap::new();
    if text.is_empty() {
        return Ok(map);
    }
    let mut lines = text.split_terminator('\n');
    if lines.next() != Some(HEADER) {
        return Err(unreadable());
    }
    for line in lines {
        let (k, v) = line.split_once('=').ok_or_else(unreadable)?;
        starorg_plugin_api::check_key(k).map_err(|_| unreadable())?;
        if v.chars().any(char::is_control) || map.insert(k.into(), v.into()).is_some() {
            return Err(unreadable());
        }
    }
    Ok(map)
}

fn read(path: &Path) -> Result<(BTreeMap<String, String>, u64), StorageError> {
    use std::io::Read;
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((BTreeMap::new(), 0)),
        Err(e) => return Err(io(e)),
    };
    let mut bytes = Vec::new();
    f.take(READ_LIMIT + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 > READ_LIMIT {
        return Err(unreadable());
    }
    let text = String::from_utf8(bytes).map_err(|_| unreadable())?;
    let map = decode(&text)?;
    Ok((map, text.len() as u64))
}

fn write(dir: &Path, path: &Path, map: &BTreeMap<String, String>) -> Result<(), StorageError> {
    if map.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir).map_err(io)?;
    let tmp = path.with_extension("kv.tmp");
    write_via(&tmp, path, encode(map).as_bytes()).map_err(io)
}

/// Write `bytes` to `tmp`, sync it, rename it over `target`, sync the folder (as
/// `starorg_core::fsutil::write_via`, which this crate does not depend on). A leftover at
/// `tmp`, a link included (never what it points to), is removed first and `tmp` is created
/// new, so a planted link is never written through. On error `tmp` is removed.
fn write_via(tmp: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    match std::fs::remove_file(tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let result = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(tmp, target)?;
        #[cfg(unix)]
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::File::open(dir)?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

/// The file of a plugin id's space, for a service that keeps the entries itself
/// (`crate::sandbox`). The same file, format and limits as [`Space`]; the caller takes care
/// that only one of the two writes it, and holds the size to the grant with [`size`].
#[derive(Clone)]
pub struct SpaceFile {
    dir: PathBuf,
    path: PathBuf,
}

/// What the entries take in the file, in bytes.
pub fn size(map: &BTreeMap<String, String>) -> u64 {
    if map.is_empty() {
        return 0;
    }
    let lines: usize = map.iter().map(|(k, v)| k.len() + v.len() + 2).sum();
    (HEADER.len() + 1 + lines) as u64
}

impl SpaceFile {
    pub fn new(dir: &Path, id: &starorg_plugin_api::PluginId) -> SpaceFile {
        SpaceFile {
            dir: dir.to_path_buf(),
            path: file(dir, id.as_str()),
        }
    }

    /// Every entry; none without a file. A file of another form is an error, and stays as it is.
    pub fn read(&self) -> Result<BTreeMap<String, String>, StorageError> {
        Ok(read(&self.path)?.0)
    }

    /// Writes the whole file and syncs it.
    pub fn write(&self, map: &BTreeMap<String, String>) -> Result<(), StorageError> {
        write(&self.dir, &self.path, map)
    }
}

/// One plugin start's handle on its space. Refuses once that start is over.
pub(crate) struct Space {
    pub(crate) shared: Arc<Shared>,
    pub(crate) idx: usize,
    pub(crate) run: u64,
    pub(crate) dir: PathBuf,
    pub(crate) cap: u64,
}

impl Space {
    fn path(&self) -> PathBuf {
        file(
            &self.dir,
            self.shared.statics[self.idx].manifest.id.as_str(),
        )
    }

    fn live(&self) -> Result<(), StorageError> {
        if self.shared.live(self.idx, self.run) {
            Ok(())
        } else {
            Err(StorageError::NotRunning)
        }
    }

    /// Reads, changes and writes under the plugin's own lock.
    fn change(
        &self,
        f: impl FnOnce(&mut BTreeMap<String, String>) -> bool,
    ) -> Result<(), StorageError> {
        self.live()?;
        let _guard = lock(&self.shared.storage_locks[self.idx]);
        // Again under the lock: a stop or a remove_storage that came in between wins, so no
        // write lands after either.
        self.live()?;
        let path = self.path();
        let (mut map, before) = read(&path)?;
        if !f(&mut map) {
            return Ok(());
        }
        let cap = self.cap.min(READ_LIMIT);
        let after = encode(&map).len() as u64;
        if after > cap && after >= before {
            return Err(StorageError::Full { needed: after, cap });
        }
        write(&self.dir, &path, &map)
    }

    fn snapshot(&self) -> Result<(BTreeMap<String, String>, u64), StorageError> {
        self.live()?;
        let _guard = lock(&self.shared.storage_locks[self.idx]);
        self.live()?;
        read(&self.path())
    }
}

impl StorageBackend for Space {
    fn get(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self.snapshot()?.0.remove(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StorageError> {
        self.change(|m| m.insert(key.into(), value.into()).as_deref() != Some(value))
    }

    fn remove(&self, key: &str) -> Result<(), StorageError> {
        self.change(|m| m.remove(key).is_some())
    }

    fn keys(&self) -> Result<Vec<String>, StorageError> {
        Ok(self.snapshot()?.0.into_keys().collect())
    }

    fn usage(&self) -> Result<(u64, u64), StorageError> {
        Ok((self.snapshot()?.1, self.cap))
    }
}

/// Removes a plugin's file (uninstall, or the user clearing it). Refused while it runs.
pub(crate) fn remove(shared: &Shared, id: &str) -> Result<(), String> {
    let idx = starorg_plugin_api::PluginId::parse(id)
        .ok()
        .and_then(|p| shared.index.get(&p).copied())
        .ok_or_else(|| format!("no plugin {id}"))?;
    if shared.started(idx) {
        return Err("the plugin is running".into());
    }
    let Some(dir) = &shared.storage_dir else {
        return Ok(());
    };
    let _guard = lock(&shared.storage_locks[idx]);
    match std::fs::remove_file(file(dir, id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.kind().to_string()),
        _ => Ok(()),
    }
}

pub(crate) type Locks = Vec<Mutex<()>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_space_file_is_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let id = starorg_plugin_api::PluginId::parse("com.example.a").unwrap();
        let f = SpaceFile::new(dir.path(), &id);
        let mut map = f.read().unwrap();
        assert_eq!((map.len(), size(&map)), (0, 0));
        map.insert("a".into(), "é=1".into());
        map.insert("b.c".into(), String::new());
        assert_eq!(size(&map), encode(&map).len() as u64);
        f.write(&map).unwrap();
        assert_eq!(f.read().unwrap(), map);
        assert_eq!(read(&file(dir.path(), "com.example.a")).unwrap().0, map);
        std::fs::write(file(dir.path(), "com.example.a"), "other\n").unwrap();
        assert!(matches!(f.read(), Err(StorageError::Io(_))));
    }

    #[test]
    fn encode_and_decode_round_trip_and_odd_files_are_unreadable() {
        let mut m = BTreeMap::new();
        m.insert("b".to_string(), "x=y z".to_string());
        m.insert("a.1".to_string(), String::new());
        let text = encode(&m);
        assert_eq!(text, "starorg-plugin-storage 1\na.1=\nb=x=y z\n");
        assert_eq!(decode(&text).unwrap(), m);
        assert_eq!(decode("").unwrap(), BTreeMap::new());
        for bad in [
            "other 1\na=b\n",
            "starorg-plugin-storage 1\nnoequals\n",
            "starorg-plugin-storage 1\nA=b\n",
            "starorg-plugin-storage 1\na=b\na=c\n",
            "starorg-plugin-storage 1\na=\u{7}\n",
        ] {
            assert!(decode(bad).is_err(), "{bad:?}");
        }
    }
}
