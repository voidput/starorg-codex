//! `installed.toml` and the package folders of sandboxed plugins (task S4,
//! `docs/plans/specs/plugin-sandbox.md` section 13, layout of
//! `docs/plans/specs/v2-plugin-repo-structure.md` section 6).
//!
//! ```text
//! <data>/plugins/installed.toml
//! <data>/plugins/packages/<id>/<version>/package.scplugin   the checked package file
//! <data>/plugins/packages/<id>/<version>/plugin.toml        its members, unpacked
//! <data>/plugins/packages/<id>/<version>/plugin.wasm
//! <data>/plugins/packages/<id>/<version>/LICENSE
//! <data>/plugins/packages/<id>/<version>/THIRD_PARTY_NOTICES.md
//! <data>/plugins/packages/<id>/<version>/assets/icon.svg    when the package has one
//! ```
//!
//! `installed.toml` holds, per installed id, the version, the package's SHA-256 and the
//! granted capability list, and per id ever installed the highest version seen, which stays
//! after removal: the version floor. A version below it is refused, after a removal too
//! (section 13, "Update review").
//!
//! The package file is kept beside its unpacked members so the hash of `installed.toml` can be
//! checked at every load ([`load`]): the package file's SHA-256 must match, and every unpacked
//! file must equal its member of that package; any other file in the folder is a change too.
//!
//! Every path written is below the data folder given: ids are checked reverse-DNS names, the
//! other names are fixed, and a link in the way (a folder replaced by a symlink) is refused,
//! never written through. Nothing here is called by the running app yet.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use starorg_plugin_api::{PluginId, Version};

use crate::package::{self, Member, Package, PackageError, hex, parse_sha256};

/// The plugins folder below the data folder.
pub const PLUGINS_DIR: &str = "plugins";
/// The installed list, in [`PLUGINS_DIR`].
pub const INSTALLED_FILE: &str = "installed.toml";
/// The packages folder, in [`PLUGINS_DIR`].
pub const PACKAGES_DIR: &str = "packages";
/// The package file kept in each version folder.
pub const PACKAGE_FILE: &str = "package.scplugin";
/// `installed.toml` is read only up to this size.
pub const MAX_INSTALLED_FILE: u64 = 1024 * 1024;
/// Most capabilities in one grant.
pub const MAX_CAPABILITIES: usize = 64;
/// Longest capability name.
pub const MAX_CAPABILITY_CHARS: usize = 64;

const FORMAT: i64 = 1;
const STAGING: &str = ".staging";

/// Why reading, writing, installing, removing or loading failed. A closed list whose text
/// never holds file contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstalledError {
    /// A file system error.
    Io(std::io::ErrorKind),
    /// `installed.toml` is larger than [`MAX_INSTALLED_FILE`].
    TooBig,
    /// `installed.toml` does not read in its format. It is never overwritten.
    Corrupt,
    /// A capability name that is empty, too long, outside `a-z 0-9 _ . : -`, or too many.
    BadCapability,
    /// The version is below the highest one seen for the id.
    LowerVersion,
    /// The id is not installed.
    NotInstalled,
    /// At load: the package file's hash differs from `installed.toml`, or a file of its
    /// folder differs from the package, is missing or was added.
    ChangedFile,
    /// A link, or a file where a folder belongs, below the data folder.
    NotUnderData,
    /// The package fails the reader's checks.
    Package(PackageError),
}

impl fmt::Display for InstalledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstalledError::Io(kind) => write!(f, "plugin files: {kind}"),
            InstalledError::TooBig => f.write_str("installed.toml is too large"),
            InstalledError::Corrupt => f.write_str("installed.toml does not read"),
            InstalledError::BadCapability => f.write_str("a granted capability is not valid"),
            InstalledError::LowerVersion => {
                f.write_str("a newer version of this plugin was installed before")
            }
            InstalledError::NotInstalled => f.write_str("the plugin is not installed"),
            InstalledError::ChangedFile => {
                f.write_str("the plugin's files changed after it was installed")
            }
            InstalledError::NotUnderData => {
                f.write_str("a link or a file is in the way in the plugins folder")
            }
            InstalledError::Package(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for InstalledError {}

impl From<PackageError> for InstalledError {
    fn from(e: PackageError) -> InstalledError {
        InstalledError::Package(e)
    }
}

fn io(e: std::io::Error) -> InstalledError {
    InstalledError::Io(e.kind())
}

/// One installed plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledEntry {
    pub version: Version,
    /// The package file's SHA-256.
    pub sha256: [u8; 32],
    /// The granted capabilities, sorted, no repeats.
    pub capabilities: Vec<String>,
}

/// The contents of `installed.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    plugins: BTreeMap<PluginId, InstalledEntry>,
    /// Highest version seen per id; kept after removal.
    seen: BTreeMap<PluginId, Version>,
}

impl Installed {
    pub fn get(&self, id: &PluginId) -> Option<&InstalledEntry> {
        self.plugins.get(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &PluginId> {
        self.plugins.keys()
    }

    /// The version floor: the highest version ever installed for `id`, removed or not.
    pub fn floor(&self, id: &PluginId) -> Option<Version> {
        self.seen.get(id).copied()
    }

    /// Refuses a version below the floor. Equal is allowed (a reinstall).
    pub fn check_not_lower(&self, id: &PluginId, version: Version) -> Result<(), InstalledError> {
        match self.floor(id) {
            Some(floor) if version < floor => Err(InstalledError::LowerVersion),
            _ => Ok(()),
        }
    }

    /// Records an install in memory: checks the floor and raises it.
    pub(crate) fn record(
        &mut self,
        id: PluginId,
        entry: InstalledEntry,
    ) -> Result<(), InstalledError> {
        self.check_not_lower(&id, entry.version)?;
        let floor = self.seen.entry(id.clone()).or_insert(entry.version);
        if entry.version > *floor {
            *floor = entry.version;
        }
        self.plugins.insert(id, entry);
        Ok(())
    }

    /// Removes the entry in memory; the floor stays.
    pub(crate) fn forget(&mut self, id: &PluginId) -> Option<InstalledEntry> {
        self.plugins.remove(id)
    }

    /// Reads `<data>/plugins/installed.toml`; a missing file is an empty list.
    pub fn read(data: &Path) -> Result<Installed, InstalledError> {
        let path = installed_path(data);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Installed::default()),
            Err(e) => return Err(io(e)),
            Ok(m) if !m.file_type().is_file() => return Err(InstalledError::NotUnderData),
            Ok(_) => {}
        }
        let bytes = read_capped(&path, MAX_INSTALLED_FILE).map_err(|e| match e {
            Capped::TooBig => InstalledError::TooBig,
            Capped::Io(e) => io(e),
        })?;
        let text = std::str::from_utf8(&bytes).map_err(|_| InstalledError::Corrupt)?;
        Installed::parse(text)
    }

    /// Parses the text of `installed.toml`. Unknown keys are refused.
    pub fn parse(text: &str) -> Result<Installed, InstalledError> {
        let doc: toml::Table = text.parse().map_err(|_| InstalledError::Corrupt)?;
        let corrupt = InstalledError::Corrupt;
        if doc
            .keys()
            .any(|k| !matches!(k.as_str(), "format" | "plugin" | "seen"))
        {
            return Err(corrupt);
        }
        if doc.get("format").and_then(toml::Value::as_integer) != Some(FORMAT) {
            return Err(corrupt);
        }
        let mut out = Installed::default();
        if let Some(seen) = doc.get("seen") {
            let seen = seen.as_table().ok_or(corrupt)?;
            for (id, v) in seen {
                let id = PluginId::parse(id).map_err(|_| corrupt)?;
                let v = Version::parse(v.as_str().ok_or(corrupt)?).map_err(|_| corrupt)?;
                out.seen.insert(id, v);
            }
        }
        if let Some(plugins) = doc.get("plugin") {
            let plugins = plugins.as_table().ok_or(corrupt)?;
            for (id, entry) in plugins {
                let id = PluginId::parse(id).map_err(|_| corrupt)?;
                let entry = entry.as_table().ok_or(corrupt)?;
                if entry
                    .keys()
                    .any(|k| !matches!(k.as_str(), "version" | "sha256" | "capabilities"))
                {
                    return Err(corrupt);
                }
                let version = entry
                    .get("version")
                    .and_then(toml::Value::as_str)
                    .and_then(|v| Version::parse(v).ok())
                    .ok_or(corrupt)?;
                let sha256 = entry
                    .get("sha256")
                    .and_then(toml::Value::as_str)
                    .and_then(parse_sha256)
                    .ok_or(corrupt)?;
                let mut capabilities = Vec::new();
                for c in entry
                    .get("capabilities")
                    .and_then(toml::Value::as_array)
                    .ok_or(corrupt)?
                {
                    capabilities.push(c.as_str().ok_or(corrupt)?.to_string());
                }
                let capabilities = check_capabilities(&capabilities).map_err(|_| corrupt)?;
                // An installed version above the floor means the file was edited by hand.
                if out.seen.get(&id).is_none_or(|floor| *floor < version) {
                    return Err(corrupt);
                }
                out.plugins.insert(
                    id,
                    InstalledEntry {
                        version,
                        sha256,
                        capabilities,
                    },
                );
            }
        }
        Ok(out)
    }

    /// The text of `installed.toml`. Every value is a checked id, version, hex hash or
    /// capability name, so none needs escaping.
    pub fn to_toml(&self) -> String {
        let mut out = format!("format = {FORMAT}\n");
        for (id, e) in &self.plugins {
            let caps: Vec<String> = e.capabilities.iter().map(|c| format!("\"{c}\"")).collect();
            out.push_str(&format!(
                "\n[plugin.\"{id}\"]\nversion = \"{}\"\nsha256 = \"{}\"\ncapabilities = [{}]\n",
                e.version,
                hex(&e.sha256),
                caps.join(", ")
            ));
        }
        out.push_str("\n[seen]\n");
        for (id, v) in &self.seen {
            out.push_str(&format!("\"{id}\" = \"{v}\"\n"));
        }
        out
    }

    /// Writes `<data>/plugins/installed.toml` (through a new temporary file and a rename).
    pub fn write(&self, data: &Path) -> Result<(), InstalledError> {
        let dir = ensure_dirs(data, &[PLUGINS_DIR])?;
        let target = dir.join(INSTALLED_FILE);
        if let Ok(m) = std::fs::symlink_metadata(&target)
            && !m.file_type().is_file()
        {
            return Err(InstalledError::NotUnderData);
        }
        write_via(
            &dir.join("installed.toml.tmp"),
            &target,
            self.to_toml().as_bytes(),
        )
        .map_err(io)
    }
}

/// Sorted, without repeats, each name checked.
fn check_capabilities(caps: &[String]) -> Result<Vec<String>, InstalledError> {
    if caps.len() > MAX_CAPABILITIES {
        return Err(InstalledError::BadCapability);
    }
    let mut out: Vec<String> = Vec::with_capacity(caps.len());
    for c in caps {
        let ok = !c.is_empty()
            && c.len() <= MAX_CAPABILITY_CHARS
            && c.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'_' | b'.' | b':' | b'-')
            });
        if !ok {
            return Err(InstalledError::BadCapability);
        }
        out.push(c.clone());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `<data>/plugins/installed.toml`.
pub fn installed_path(data: &Path) -> PathBuf {
    data.join(PLUGINS_DIR).join(INSTALLED_FILE)
}

/// `<data>/plugins/packages/<id>/<version>`.
pub fn package_dir(data: &Path, id: &PluginId, version: Version) -> PathBuf {
    data.join(PLUGINS_DIR)
        .join(PACKAGES_DIR)
        .join(id.as_str())
        .join(version.to_string())
}

/// Installs a package the reader passed, with the capabilities the user granted: writes its
/// folder, records it in `installed` and writes `installed.toml`, then removes the id's other
/// version folders. Refuses a version below the floor.
pub fn install(
    data: &Path,
    installed: &mut Installed,
    package: &Package,
    capabilities: &[String],
) -> Result<(), InstalledError> {
    let id = package.id().clone();
    let version = package.version();
    installed.check_not_lower(&id, version)?;
    let capabilities = check_capabilities(capabilities)?;

    let id_dir = ensure_dirs(data, &[PLUGINS_DIR, PACKAGES_DIR, id.as_str()])?;
    let staging = id_dir.join(STAGING);
    remove_entry(&staging)?;
    std::fs::create_dir(&staging).map_err(io)?;
    let written = (|| {
        write_new(&staging.join(PACKAGE_FILE), &package.bytes)?;
        for (member, body) in package.members() {
            let target = staging.join(member.path());
            if let Some(parent) = target.parent()
                && parent != staging
                && std::fs::symlink_metadata(parent).is_err()
            {
                std::fs::create_dir(parent)?;
            }
            write_new(&target, body)?;
        }
        sync_dir(&staging)
    })();
    if let Err(e) = written {
        let _ = remove_entry(&staging);
        return Err(io(e));
    }
    let final_dir = id_dir.join(version.to_string());
    remove_entry(&final_dir)?;
    std::fs::rename(&staging, &final_dir).map_err(io)?;
    sync_dir(&id_dir).map_err(io)?;

    let mut next = installed.clone();
    next.record(
        id,
        InstalledEntry {
            version,
            sha256: package.sha256,
            capabilities,
        },
    )?;
    next.write(data)?;
    *installed = next;

    // The pointer moved: the other version folders go.
    let keep = version.to_string();
    for e in std::fs::read_dir(&id_dir).map_err(io)?.flatten() {
        if e.file_name().to_str() != Some(keep.as_str()) {
            remove_entry(&e.path())?;
        }
    }
    Ok(())
}

/// Removes a plugin's package folder and its entry; the floor stays in `installed.toml`.
pub fn uninstall(
    data: &Path,
    installed: &mut Installed,
    id: &PluginId,
) -> Result<(), InstalledError> {
    let mut next = installed.clone();
    next.forget(id).ok_or(InstalledError::NotInstalled)?;
    next.write(data)?;
    *installed = next;
    let id_dir = data.join(PLUGINS_DIR).join(PACKAGES_DIR).join(id.as_str());
    check_no_link(data, &[PLUGINS_DIR, PACKAGES_DIR])?;
    remove_entry(&id_dir)
}

/// The check at every load: the kept package file's SHA-256 against `installed.toml`, the
/// zip and manifest checks again, the manifest's id and version against the entry, and every
/// file of the folder equal to its member (none missing, none added). Returns the package.
pub fn load(data: &Path, installed: &Installed, id: &PluginId) -> Result<Package, InstalledError> {
    let entry = installed.get(id).ok_or(InstalledError::NotInstalled)?;
    let version = entry.version.to_string();
    check_no_link(data, &[PLUGINS_DIR, PACKAGES_DIR, id.as_str(), &version])?;
    let dir = package_dir(data, id, entry.version);
    let changed = InstalledError::ChangedFile;

    let bytes = read_file(&dir.join(PACKAGE_FILE), package::MAX_PACKED)?;
    if package::sha256(&bytes) != entry.sha256 {
        return Err(changed);
    }
    let package = package::reread_installed(&bytes).map_err(|_| changed)?;
    if package.id() != id || package.version() != entry.version {
        return Err(changed);
    }

    // Exactly the package file, the members and (with an icon) the assets folder.
    let mut expected: Vec<&str> = vec![PACKAGE_FILE];
    let mut has_icon = false;
    for (member, _) in package.members() {
        match member {
            Member::Icon => has_icon = true,
            m => expected.push(m.path()),
        }
    }
    if has_icon {
        expected.push("assets");
        if !only_names(&dir.join("assets"), &["icon.svg"])? {
            return Err(changed);
        }
    }
    if !only_names(&dir, &expected)? {
        return Err(changed);
    }
    for (member, body) in package.members() {
        let on_disk = read_file(&dir.join(member.path()), member.max_size())?;
        if on_disk != body {
            return Err(changed);
        }
    }
    Ok(package)
}

/// True when the folder holds exactly `names`, each a file except `assets`, a folder.
fn only_names(dir: &Path, names: &[&str]) -> Result<bool, InstalledError> {
    let mut found = 0usize;
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io(e)),
    };
    for e in entries {
        let e = e.map_err(io)?;
        let name = e.file_name();
        let Some(name) = name.to_str() else {
            return Ok(false);
        };
        if !names.contains(&name) {
            return Ok(false);
        }
        let kind = e.file_type().map_err(io)?;
        let right_kind = if name == "assets" {
            kind.is_dir()
        } else {
            kind.is_file()
        };
        if !right_kind {
            return Ok(false);
        }
        found += 1;
    }
    Ok(found == names.len())
}

/// Reads a file that must be a plain file (not a link) of at most `cap` bytes; anything else
/// is a changed file.
fn read_file(path: &Path, cap: u64) -> Result<Vec<u8>, InstalledError> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => return Err(InstalledError::ChangedFile),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(InstalledError::ChangedFile);
        }
        Err(e) => return Err(io(e)),
    }
    read_capped(path, cap).map_err(|e| match e {
        Capped::TooBig => InstalledError::ChangedFile,
        Capped::Io(e) => io(e),
    })
}

enum Capped {
    TooBig,
    Io(std::io::Error),
}

fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, Capped> {
    let f = std::fs::File::open(path).map_err(Capped::Io)?;
    let mut out = Vec::new();
    f.take(cap + 1).read_to_end(&mut out).map_err(Capped::Io)?;
    if out.len() as u64 > cap {
        return Err(Capped::TooBig);
    }
    Ok(out)
}

/// Creates `data/<parts...>` one folder at a time; refuses a link or a file in the way.
/// The data folder itself is the caller's and must exist.
fn ensure_dirs(data: &Path, parts: &[&str]) -> Result<PathBuf, InstalledError> {
    match std::fs::metadata(data) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(InstalledError::NotUnderData),
        Err(e) => return Err(io(e)),
    }
    let mut dir = data.to_path_buf();
    for part in parts {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => return Err(InstalledError::NotUnderData),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match std::fs::create_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(InstalledError::NotUnderData);
                }
                Err(e) => return Err(io(e)),
            },
            Err(e) => return Err(io(e)),
        }
    }
    Ok(dir)
}

/// Refuses a link or a file in place of any existing folder of `data/<parts...>`. Missing
/// folders are fine (nothing to go through).
fn check_no_link(data: &Path, parts: &[&str]) -> Result<(), InstalledError> {
    let mut dir = data.to_path_buf();
    for part in parts {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => return Err(InstalledError::NotUnderData),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io(e)),
        }
    }
    Ok(())
}

/// Removes a file, a link (never what it points to) or a folder tree; missing is fine.
fn remove_entry(path: &Path) -> Result<(), InstalledError> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
        Ok(m) if m.file_type().is_dir() => std::fs::remove_dir_all(path).map_err(io),
        Ok(_) => std::fs::remove_file(path).map_err(io),
    }
}

/// Creates a new file (never opens an existing one or a link) and syncs it.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Write `bytes` to `tmp`, sync it, rename it over `target`, sync the folder (as
/// `storage::write_via`). A leftover at `tmp`, a link included, is removed first and `tmp`
/// is created new. On error `tmp` is removed.
fn write_via(tmp: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::remove_file(tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let result = (|| {
        write_new(tmp, bytes)?;
        std::fs::rename(tmp, target)?;
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            sync_dir(dir)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}
