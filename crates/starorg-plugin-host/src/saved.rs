//! What a sandboxed plugin has saved on this PC (`docs/plans/specs/plugin-sandbox.md` sections
//! 22.4.3 and 22.9): its key-value file and its database. Sizes, states and deleting; never what
//! is in them. The database is looked at through the first bytes of its file only.
//!
//! ```text
//! <data>/plugins/<id>.kv                  the key-value file (`crate::storage`)
//! <data>/plugins/data/<id>/data.db        the database, and its journal while a write runs
//! <data>/plugins/data/<id>/damaged.db     the last one that did not read
//! ```

use std::io::Read;
use std::path::{Path, PathBuf};

use starorg_core::fsutil;
use starorg_plugin_api::PluginId;

use crate::installed::{InstalledError, PLUGINS_DIR, check_no_link, ensure_dirs, remove_entry};

/// The databases' folder, in the plugins folder.
pub const DATA_DIR: &str = "data";
pub const DATA_FILE: &str = "data.db";
pub const DAMAGED_FILE: &str = "damaged.db";
/// The limit an install gives a database whose plugin would like more, in bytes.
pub const DEFAULT_DATA_LIMIT: u64 = 50 << 20;

/// What a plugin's database file looks like from outside (spec 22.9.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataState {
    Ok,
    /// No file, or an empty one.
    New,
    /// Written by a newer version of the plugin than the installed one.
    Newer,
    Damaged,
    /// It is there and this user may not read it, or the disk does not. It may be a good one:
    /// nothing sets it aside but the user's "Start with an empty database".
    Unreadable,
}

impl DataState {
    pub const fn as_str(self) -> &'static str {
        match self {
            DataState::Ok => "ok",
            DataState::New => "new",
            DataState::Newer => "newer",
            DataState::Damaged => "damaged",
            DataState::Unreadable => "unreadable",
        }
    }
}

fn io(e: std::io::Error) -> InstalledError {
    InstalledError::Io(e.kind())
}

fn data_dir(data: &Path, id: &PluginId) -> PathBuf {
    data.join(PLUGINS_DIR).join(DATA_DIR).join(id.as_str())
}

fn kv_file(data: &Path, id: &PluginId) -> PathBuf {
    crate::storage::file(&data.join(PLUGINS_DIR), id.as_str())
}

/// The size of a plain file, 0 for anything else.
fn len(path: &Path) -> u64 {
    std::fs::symlink_metadata(path).map_or(0, |m| if m.is_file() { m.len() } else { 0 })
}

/// The path of the id's database for the app to open, absolute and made by the host alone. Its
/// folder is made; a link or a folder in the place of any part is refused. A write-ahead log is
/// never the host's, and SQLite would read one that lies there: it is removed first.
pub fn database_path(data: &Path, id: &PluginId) -> Result<PathBuf, InstalledError> {
    // The app's data folder itself may be behind a link (`/home` is one on some systems), which
    // SQLite's own check would refuse. Windows' form of a real path begins with `\\?\`, and
    // SQLite looks for no links there.
    let data = if cfg!(unix) {
        std::fs::canonicalize(data)
    } else {
        std::path::absolute(data)
    }
    .map_err(io)?;
    let dir = ensure_dirs(&data, &[PLUGINS_DIR, DATA_DIR, id.as_str()])?;
    for name in ["-wal", "-shm"] {
        remove_entry(&dir.join(format!("{DATA_FILE}{name}")))?;
    }
    let file = dir.join(DATA_FILE);
    for path in [&file, &dir.join(format!("{DATA_FILE}-journal"))] {
        match std::fs::symlink_metadata(path) {
            Ok(m) if !m.is_file() => return Err(InstalledError::NotUnderData),
            _ => {}
        }
    }
    Ok(for_sqlite(file))
}

/// Windows opens no path of 260 characters or more in its plain form (without a system setting),
/// and SQLite, unlike Rust's own calls, does not turn one into the long form by itself.
#[cfg(windows)]
fn for_sqlite(file: PathBuf) -> PathBuf {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    let len = file.as_os_str().encode_wide().count() + "-journal".len();
    let disk = matches!(file.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), Prefix::Disk(_)));
    if len < 260 || !disk {
        return file;
    }
    let mut long = std::ffi::OsString::from(r"\\?\");
    long.push(file);
    long.into()
}

#[cfg(not(windows))]
fn for_sqlite(file: PathBuf) -> PathBuf {
    file
}

/// The count of the id's writing today, beside its database.
pub fn usage_path(data: &Path, id: &PluginId) -> PathBuf {
    data_dir(data, id).join("usage.json")
}

/// Renames a database that does not read to `damaged.db`, over an older one. Nothing has it
/// open.
pub fn set_aside(data: &Path, id: &PluginId) -> Result<(), InstalledError> {
    let dir = ensure_dirs(data, &[PLUGINS_DIR, DATA_DIR, id.as_str()])?;
    let file = dir.join(DATA_FILE);
    if std::fs::symlink_metadata(&file).is_ok() {
        remove_entry(&dir.join(DAMAGED_FILE))?;
        fsutil::rename_retry(&file, &dir.join(DAMAGED_FILE)).map_err(io)?;
    }
    // A journal belongs to the file it was written for.
    remove_entry(&dir.join(format!("{DATA_FILE}-journal")))
}

/// Bytes of the database now.
pub fn data_used(data: &Path, id: &PluginId) -> u64 {
    len(&data_dir(data, id).join(DATA_FILE))
}

/// Everything saved for the id, in bytes.
pub fn saved_size(data: &Path, id: &PluginId) -> u64 {
    let files = std::fs::read_dir(data_dir(data, id)).into_iter().flatten();
    let sizes = files.flatten().map(|f| len(&f.path()));
    len(&kv_file(data, id)).saturating_add(sizes.fold(0, u64::saturating_add))
}

/// What a failed read of a database says. One that another program holds for now, as a backup does
/// on Windows (sharing and lock violation), is `Ok`: SQLite says so when it opens the file.
fn unread(e: &std::io::Error) -> DataState {
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
        DataState::Ok
    } else {
        DataState::Unreadable
    }
}

/// The state of the database for a package that knows schemas up to `schema`. One that cannot be
/// read is never `Damaged`, so nothing is set aside by itself.
pub fn data_state(data: &Path, id: &PluginId, schema: u32) -> DataState {
    // The start of a SQLite file: its name, and at 60 the number the host keeps the schema in.
    const NAME: &[u8; 16] = b"SQLite format 3\0";
    const HEAD: usize = 100;
    let dir = data_dir(data, id);
    let path = dir.join(DATA_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return if len(&dir.join(DAMAGED_FILE)) > 0 {
                DataState::Damaged
            } else {
                DataState::New
            };
        }
        Ok(m) if m.is_file() && m.len() == 0 => return DataState::New,
        Ok(m) if m.is_file() => {}
        Ok(_) => return DataState::Damaged,
        Err(e) => return unread(&e),
    }
    let mut head = [0u8; HEAD];
    let read = std::fs::File::open(&path).and_then(|mut f| f.read_exact(&mut head));
    match &read {
        Err(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => return unread(e),
        _ => {}
    }
    let number = head.get(60..64).and_then(|b| b.try_into().ok());
    match (read, number.map(u32::from_be_bytes)) {
        // 2 at 18 or 19: it needs a write-ahead log, which the host never makes.
        (Ok(()), Some(n)) if head.starts_with(NAME) && head[18] != 2 && head[19] != 2 => {
            if n > schema {
                DataState::Newer
            } else {
                DataState::Ok
            }
        }
        // A crash in the very first write can leave a first page that never reached the disk. Its
        // journal is there then, and SQLite makes the file an empty one again when it opens it.
        (Ok(()) | Err(_), _)
            if head[18] != 2
                && head[19] != 2
                && len(&dir.join(format!("{DATA_FILE}-journal"))) > 0 =>
        {
            DataState::New
        }
        _ => DataState::Damaged,
    }
}

/// Deletes the database, a damaged one included, and nothing else. The plugin must not run.
pub fn delete_data(data: &Path, id: &PluginId) -> Result<(), InstalledError> {
    check_no_link(data, &[PLUGINS_DIR, DATA_DIR])?;
    remove_entry(&data_dir(data, id))
}

/// Deletes the database and the key-value file. The plugin must not run.
pub fn delete_saved(data: &Path, id: &PluginId) -> Result<(), InstalledError> {
    delete_data(data, id)?;
    check_no_link(data, &[PLUGINS_DIR])?;
    let kv = kv_file(data, id);
    remove_entry(&kv.with_extension("kv.tmp"))?;
    remove_entry(&kv)
}

/// "Start with an empty database": an empty file, which every database starts as. The old
/// one stays beside it. Only when there is no database that reads.
pub fn start_empty(data: &Path, id: &PluginId) -> Result<(), InstalledError> {
    let state = data_state(data, id, u32::MAX);
    if !matches!(state, DataState::Damaged | DataState::Unreadable) {
        return Ok(());
    }
    set_aside(data, id)?;
    std::fs::File::create_new(data_dir(data, id).join(DATA_FILE)).map_err(io)?;
    Ok(())
}

/// Has the id a database folder? Only a sandboxed plugin ever gets one.
pub fn has_data(data: &Path, id: &PluginId) -> bool {
    std::fs::symlink_metadata(data_dir(data, id)).is_ok_and(|m| m.is_dir())
}

/// Ids that have something saved, sorted. Built-in plugins keep a key-value file in the same
/// folder: the caller leaves them out.
pub fn saved_ids(data: &Path) -> Vec<PluginId> {
    let plugins = data.join(PLUGINS_DIR);
    let names = |dir: &Path, folders: bool| -> Vec<String> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries
            .filter(|e| {
                (e.file_type()).is_ok_and(|t| if folders { t.is_dir() } else { t.is_file() })
            })
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    };
    let files = names(&plugins, false);
    let files = files.iter().filter_map(|n| n.strip_suffix(".kv"));
    let folders = names(&plugins.join(DATA_DIR), true);
    let mut out: Vec<PluginId> = files
        .chain(folders.iter().map(String::as_str))
        .filter_map(|n| PluginId::parse(n).ok())
        .filter(|id| saved_size(data, id) > 0)
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> PluginId {
        PluginId::parse("com.example.lights").unwrap()
    }

    /// The first bytes of a database whose schema number is `schema`.
    pub(crate) fn database(schema: u32) -> Vec<u8> {
        let mut b = b"SQLite format 3\0".to_vec();
        b.resize(4096, 0);
        b[60..64].copy_from_slice(&schema.to_be_bytes());
        b
    }

    #[test]
    fn states_of_a_database_file() {
        let data = tempfile::tempdir().unwrap();
        let data = data.path();
        let dir = data_dir(data, &id());
        std::fs::create_dir_all(&dir).unwrap();
        let state = || data_state(data, &id(), 3);
        assert_eq!(state(), DataState::New);
        for (bytes, want) in [
            (database(3), DataState::Ok),
            (database(4), DataState::Newer),
            (b"SQLite format 3\0".to_vec(), DataState::Damaged),
            (vec![b'x'; 4096], DataState::Damaged),
            (Vec::new(), DataState::New),
        ] {
            std::fs::write(dir.join(DATA_FILE), bytes).unwrap();
            assert_eq!(state(), want);
        }
        // With a journal beside it SQLite has the last word, but for one that wants a log.
        let journal = dir.join("data.db-journal");
        for (len, want) in [(0, DataState::Damaged), (512, DataState::New)] {
            std::fs::write(&journal, vec![1; len]).unwrap();
            for bytes in [vec![0; 4096], vec![0; 50]] {
                std::fs::write(dir.join(DATA_FILE), bytes).unwrap();
                assert_eq!(state(), want);
            }
        }
        let mut log = database(3);
        log[18] = 2;
        std::fs::write(dir.join(DATA_FILE), log).unwrap();
        assert_eq!(state(), DataState::Damaged);
        std::fs::remove_file(journal).unwrap();
        std::fs::write(dir.join(DATA_FILE), "").unwrap();
        std::fs::rename(dir.join(DATA_FILE), dir.join(DAMAGED_FILE)).unwrap();
        std::fs::write(dir.join(DAMAGED_FILE), "made up").unwrap();
        assert_eq!(state(), DataState::Damaged);
        start_empty(data, &id()).unwrap();
        assert_eq!(state(), DataState::New);
        assert_eq!(saved_size(data, &id()), 7, "the damaged one stays");
        // A file that is there and does not read becomes the damaged one.
        std::fs::write(dir.join(DATA_FILE), "not one").unwrap();
        start_empty(data, &id()).unwrap();
        assert_eq!(std::fs::read(dir.join(DAMAGED_FILE)).unwrap(), b"not one");
        // One that reads is left alone, whatever its schema is.
        std::fs::write(dir.join(DATA_FILE), database(9)).unwrap();
        start_empty(data, &id()).unwrap();
        assert_eq!(state(), DataState::Newer);
        assert_eq!(data_used(data, &id()), 4096);
        assert_eq!(saved_ids(data), [id()]);
        std::fs::write(kv_file(data, &id()), "x").unwrap();
        delete_data(data, &id()).unwrap();
        assert_eq!(saved_size(data, &id()), 1);
        delete_saved(data, &id()).unwrap();
        assert!(saved_ids(data).is_empty());
    }

    /// A file this user may not read: said, left where it is, and the user has a way out.
    #[cfg(unix)]
    #[test]
    fn a_database_that_cannot_be_opened_is_said() {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().unwrap();
        let data = data.path();
        let dir = data_dir(data, &id());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(DATA_FILE);
        std::fs::write(&file, database(1)).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o0)).unwrap();
        if std::fs::File::open(&file).is_ok() {
            return; // root reads everything
        }
        let state = || data_state(data, &id(), 1);
        assert_eq!(state(), DataState::Unreadable);
        assert!(file.exists() && !dir.join(DAMAGED_FILE).exists());
        start_empty(data, &id()).unwrap();
        assert_eq!(state(), DataState::New);
        assert_eq!(len(&dir.join(DAMAGED_FILE)), 4096, "the old one stays");
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_deleted_through_a_link() {
        let root = tempfile::tempdir().unwrap();
        let (data, outside) = (root.path().join("a"), root.path().join("b"));
        std::fs::create_dir_all(outside.join(id().as_str())).unwrap();
        std::fs::create_dir_all(data.join("plugins")).unwrap();
        std::os::unix::fs::symlink(&outside, data.join("plugins/data")).unwrap();
        assert_eq!(
            delete_saved(&data, &id()).unwrap_err(),
            InstalledError::NotUnderData
        );
        assert!(outside.join(id().as_str()).is_dir());
    }
}
