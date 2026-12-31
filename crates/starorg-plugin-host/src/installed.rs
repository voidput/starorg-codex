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
//! <data>/plugins/packages/<id>/<version>/content/<kind>/... its cockpit content
//! ```
//!
//! `installed.toml` (format 3, section 22.5) holds, per installed id, the version, the package's
//! SHA-256, who signed it, where it came from, the grants that were given and which of them are
//! off; and per id ever installed the highest version seen with its SHA-256, which stays after
//! removal: the version floor. A version below it is refused, after a removal too (section 13,
//! "Update review"), and so are other bytes under the same version: one version is one file.
//! The one exception is a copy the official list never had, which the listed file replaces
//! (section 22.6). No shipped build wrote formats 1 and 2, so nothing reads them.
//!
//! A **private plugin** (section 22.15) stands here under its slot's id, with `origin =
//! "private"` and `signer = "private:<key id>"`. It has no `seen` row: a slot is used by one
//! plugin after another, so its floor is in `private.toml` (`crate::private`), by its own id.
//!
//! The package file is kept beside its unpacked members so the hash of `installed.toml` can be
//! checked at every load ([`load`]): the package file's SHA-256 must match, and every unpacked
//! file must equal its member of that package; any other file in the folder is a change too.
//!
//! Every path written is below the data folder given: ids are checked reverse-DNS names, the
//! other names are fixed, and a link in the way (a folder replaced by a symlink) is refused,
//! never written through. The app uses this with its cargo feature `sandbox` only (no shipped
//! build).

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use starorg_core::fsutil;
use starorg_plugin_api::{PluginId, Version};

use crate::package::{self, KeyId, Package, PackageError, Signer, hex, parse_sha256};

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
/// Longest grant string. A host name may have 253 characters, its path prefix 128.
pub const MAX_CAPABILITY_CHARS: usize = 400;

/// Longest `installed_at`: `2026-12-29T18:04:05Z`.
const TIME_LEN: usize = 20;

const FORMAT: i64 = 3;
const STAGING: &str = ".staging";
/// The folder a reinstall takes the place of, until the new one is in the list.
const REPLACED: &str = ".replaced";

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
    /// The version was seen before with other bytes.
    OtherBytes,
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
            InstalledError::OtherBytes => {
                f.write_str("Another file with this version is installed.")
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

/// Where a package came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The official index.
    Index,
    /// A file the user picked.
    File,
    /// A file signed with a key the user added on this PC (section 22.15): always with
    /// [`Signer::Private`], and in no other row.
    Private,
}

impl Origin {
    pub const fn as_str(self) -> &'static str {
        match self {
            Origin::Index => "index",
            Origin::File => "file",
            Origin::Private => "private",
        }
    }
}

/// What an install writes beside the package's own version and hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// The grants that were given, sorted, no repeats.
    pub capabilities: Vec<String>,
    /// The ones of them that are switched off.
    pub off: Vec<String>,
    pub origin: Origin,
    /// The official list had this version with this hash.
    pub listed: bool,
    /// Unix seconds.
    pub installed_at: u64,
    /// The user's limit for the plugin's database, in bytes: exactly with the grant `data`.
    pub data_limit: Option<u64>,
}

/// One installed plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledEntry {
    pub version: Version,
    /// The package file's SHA-256.
    pub sha256: [u8; 32],
    pub signer: Signer,
    pub given: Given,
}

impl InstalledEntry {
    /// The grants that are given and on.
    pub fn on(&self) -> Vec<String> {
        let off = &self.given.off;
        let given = self.given.capabilities.iter();
        given.filter(|c| !off.contains(c)).cloned().collect()
    }
}

/// The highest version seen for an id, installed or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub version: Version,
    /// `None` only for a floor that comes from a signed minimum (a list written anew).
    pub sha256: Option<[u8; 32]>,
    /// The official list had it. A copy it never had is replaced by the listed file.
    pub listed: bool,
}

/// The contents of `installed.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    plugins: BTreeMap<PluginId, InstalledEntry>,
    /// Kept after removal.
    seen: BTreeMap<PluginId, Seen>,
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
        self.seen.get(id).map(|s| s.version)
    }

    /// Every installed plugin.
    pub fn plugins(&self) -> impl Iterator<Item = (&PluginId, &InstalledEntry)> {
        self.plugins.iter()
    }

    /// The highest version ever installed for `id` and its bytes.
    pub fn seen(&self, id: &PluginId) -> Option<Seen> {
        self.seen.get(id).copied()
    }

    /// A list without any plugin, for one that does not read: the floors are the ones given.
    pub fn with_floors(floors: impl IntoIterator<Item = (PluginId, Version)>) -> Installed {
        let zero = Version::new(0, 0, 0);
        let floors = floors.into_iter().filter(|(_, v)| *v > zero);
        let seen = |version| Seen {
            version,
            sha256: None,
            listed: false,
        };
        Installed {
            plugins: BTreeMap::new(),
            seen: floors.map(|(id, v)| (id, seen(v))).collect(),
        }
    }

    /// Changes what was given to an installed plugin, in memory.
    pub(crate) fn change(&mut self, id: &PluginId, change: impl FnOnce(&mut InstalledEntry)) {
        if let Some(entry) = self.plugins.get_mut(id) {
            change(entry);
        }
    }

    /// The official list has the installed version with these bytes: so does the floor.
    pub(crate) fn set_listed(&mut self, id: &PluginId) {
        self.change(id, |e| e.given.listed = true);
        let Some(entry) = self.plugins.get(id) else {
            return;
        };
        if let Some(seen) = self.seen.get_mut(id)
            && seen.version == entry.version
        {
            seen.listed = true;
        }
    }

    /// Refuses a version below the floor. Equal is allowed (a reinstall).
    pub fn check_not_lower(&self, id: &PluginId, version: Version) -> Result<(), InstalledError> {
        match self.floor(id) {
            Some(floor) if version < floor => Err(InstalledError::LowerVersion),
            _ => Ok(()),
        }
    }

    /// [`Self::check_not_lower`], and at the floor itself the same bytes, unless a listed file
    /// takes the place of a copy the official list never had.
    pub fn check_floor(
        &self,
        id: &PluginId,
        version: Version,
        sha256: &[u8; 32],
        listed: bool,
    ) -> Result<(), InstalledError> {
        self.check_not_lower(id, version)?;
        match self.seen.get(id) {
            Some(s)
                if s.version == version
                    && s.sha256.is_some_and(|h| h != *sha256)
                    && !(listed && !s.listed) =>
            {
                Err(InstalledError::OtherBytes)
            }
            _ => Ok(()),
        }
    }

    /// Records an install in memory: checks the floor and raises it.
    pub(crate) fn record(
        &mut self,
        id: PluginId,
        entry: InstalledEntry,
    ) -> Result<(), InstalledError> {
        if entry.signer.is_private() {
            // Its floor is the key list's.
            self.plugins.insert(id, entry);
            return Ok(());
        }
        let listed = entry.given.listed;
        self.check_floor(&id, entry.version, &entry.sha256, listed)?;
        // At the floor or above it: either way it is the highest now.
        let was_listed =
            (self.seen.get(&id)).is_some_and(|s| s.listed && s.version == entry.version);
        let seen = Seen {
            version: entry.version,
            sha256: Some(entry.sha256),
            listed: listed || was_listed,
        };
        self.seen.insert(id.clone(), seen);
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
        let file = std::fs::File::open(&path).map_err(io)?;
        let bytes = read_capped(file, MAX_INSTALLED_FILE).map_err(|e| match e {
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
        for (id, seen) in tables(&doc, "seen")? {
            let seen = Fields::of(seen, &["version", "sha256", "listed"])?;
            let hash = seen.0.get("sha256").map(|_| seen.hash("sha256"));
            let version = seen.version("version")?;
            let sha256 = hash.transpose()?;
            let listed = seen.bool("listed")?;
            out.seen.insert(
                id,
                Seen {
                    version,
                    sha256,
                    listed,
                },
            );
        }
        for (id, entry) in tables(&doc, "plugin")? {
            let e = Fields::of(entry, &ENTRY_KEYS)?;
            let origin = match e.str("origin")? {
                "index" => Origin::Index,
                "file" => Origin::File,
                "private" => Origin::Private,
                _ => return Err(corrupt),
            };
            let given = Given {
                capabilities: e.grants("capabilities")?,
                off: e.grants("off")?,
                origin,
                listed: e.bool("listed")?,
                installed_at: parse_time(e.str("installed_at")?).ok_or(corrupt)?,
                data_limit: match e.0.get("data_limit") {
                    None => None,
                    Some(n) => {
                        let n = n.as_integer().and_then(|n| u64::try_from(n).ok());
                        Some(n.ok_or(corrupt)?)
                    }
                },
            };
            let entry = InstalledEntry {
                version: e.version("version")?,
                sha256: e.hash("sha256")?,
                signer: parse_signer(e.str("signer")?).ok_or(corrupt)?,
                given,
            };
            check_given(&entry.given).map_err(|_| corrupt)?;
            let private = entry.signer.is_private();
            if private != (entry.given.origin == Origin::Private) || private && entry.given.listed {
                return Err(corrupt);
            }
            // An installed version above the floor, or other bytes under the floor's version,
            // means the file was edited by hand.
            let fits = out.seen.get(&id).is_some_and(|s| {
                s.version > entry.version
                    || (s.version == entry.version && s.sha256 == Some(entry.sha256))
            });
            if !fits && !private {
                return Err(corrupt);
            }
            out.plugins.insert(id, entry);
        }
        Ok(out)
    }

    /// The text of `installed.toml`. Every value is a checked id, version, hex text, time or
    /// grant, so none needs escaping.
    pub fn to_toml(&self) -> String {
        let list = |items: &[String]| {
            let quoted: Vec<String> = items.iter().map(|c| format!("\"{c}\"")).collect();
            quoted.join(", ")
        };
        let mut out = format!("format = {FORMAT}\n");
        for (id, e) in &self.plugins {
            let signer = match e.signer {
                Signer::StarOrg { key_id } => key_id.to_string(),
                Signer::Private { key_id } => format!("{PRIVATE_SIGNER}{key_id}"),
            };
            let g = &e.given;
            out.push_str(&format!(
                "\n[plugin.\"{id}\"]\nversion = \"{}\"\nsha256 = \"{}\"\nsigner = \"{signer}\"\n\
                 origin = \"{}\"\nlisted = {}\ninstalled_at = \"{}\"\ncapabilities = [{}]\n\
                 off = [{}]\n",
                e.version,
                hex(&e.sha256),
                g.origin.as_str(),
                g.listed,
                time_text(g.installed_at),
                list(&g.capabilities),
                list(&g.off),
            ));
            if let Some(limit) = g.data_limit {
                out.push_str(&format!("data_limit = {limit}\n"));
            }
        }
        for (id, s) in &self.seen {
            out.push_str(&format!("\n[seen.\"{id}\"]\nversion = \"{}\"\n", s.version));
            if let Some(hash) = &s.sha256 {
                out.push_str(&format!("sha256 = \"{}\"\n", hex(hash)));
            }
            out.push_str(&format!("listed = {}\n", s.listed));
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
        fsutil::write_via(
            &dir.join("installed.toml.tmp"),
            &target,
            self.to_toml().as_bytes(),
        )
        .map_err(io)
    }
}

const PRIVATE_SIGNER: &str = "private:";

fn parse_signer(text: &str) -> Option<Signer> {
    match text.strip_prefix(PRIVATE_SIGNER) {
        Some(id) => KeyId::parse(id).map(|key_id| Signer::Private { key_id }),
        None => KeyId::parse(text).map(|key_id| Signer::StarOrg { key_id }),
    }
}

const ENTRY_KEYS: [&str; 9] = [
    "version",
    "sha256",
    "signer",
    "origin",
    "listed",
    "installed_at",
    "capabilities",
    "off",
    "data_limit",
];

/// The tables below `key`, by plugin id; none without the key.
fn tables<'a>(
    doc: &'a toml::Table,
    key: &str,
) -> Result<Vec<(PluginId, &'a toml::Table)>, InstalledError> {
    let corrupt = InstalledError::Corrupt;
    let Some(all) = doc.get(key) else {
        return Ok(Vec::new());
    };
    let all = all.as_table().ok_or(corrupt)?.iter();
    all.map(|(id, t)| {
        let id = PluginId::parse(id).map_err(|_| corrupt)?;
        Ok((id, t.as_table().ok_or(corrupt)?))
    })
    .collect()
}

/// One table with no key but the ones named. Every value that is missing or of another form is
/// [`InstalledError::Corrupt`].
struct Fields<'a>(&'a toml::Table);

impl<'a> Fields<'a> {
    fn of(table: &'a toml::Table, keys: &[&str]) -> Result<Fields<'a>, InstalledError> {
        if table.keys().any(|k| !keys.contains(&k.as_str())) {
            return Err(InstalledError::Corrupt);
        }
        Ok(Fields(table))
    }

    fn str(&self, key: &str) -> Result<&'a str, InstalledError> {
        let value = self.0.get(key).and_then(toml::Value::as_str);
        value.ok_or(InstalledError::Corrupt)
    }

    fn bool(&self, key: &str) -> Result<bool, InstalledError> {
        let value = self.0.get(key).and_then(toml::Value::as_bool);
        value.ok_or(InstalledError::Corrupt)
    }

    fn version(&self, key: &str) -> Result<Version, InstalledError> {
        Version::parse(self.str(key)?).map_err(|_| InstalledError::Corrupt)
    }

    fn hash(&self, key: &str) -> Result<[u8; 32], InstalledError> {
        parse_sha256(self.str(key)?).ok_or(InstalledError::Corrupt)
    }

    /// Checked, sorted, each once.
    fn grants(&self, key: &str) -> Result<Vec<String>, InstalledError> {
        let corrupt = InstalledError::Corrupt;
        let list = self.0.get(key).and_then(toml::Value::as_array);
        let items = list.ok_or(corrupt)?.iter();
        let texts: Option<Vec<String>> = items.map(|c| Some(c.as_str()?.to_string())).collect();
        check_capabilities(&texts.ok_or(corrupt)?).map_err(|_| corrupt)
    }
}

/// `off` names only what was given, and a limit stands exactly with the grant `data`.
fn check_given(g: &Given) -> Result<(), InstalledError> {
    let has_data = g.capabilities.iter().any(|c| c.starts_with("data:"));
    let ok = g.off.iter().all(|c| g.capabilities.contains(c)) && g.data_limit.is_some() == has_data;
    // A TOML number has a sign.
    let small = g.data_limit.is_none_or(|n| n <= i64::MAX as u64);
    (ok && small)
        .then_some(())
        .ok_or(InstalledError::BadCapability)
}

/// `2026-12-29T18:04:05Z`, for a time up to the year 9999.
pub fn time_text(unix: u64) -> String {
    // The last second of 9999.
    let unix = unix.min(253_402_300_799);
    let (days, secs) = (unix / 86_400, unix % 86_400);
    // Days to a date of the Gregorian calendar, in eras of 400 years that start on 1 March.
    let z = days + 719_468;
    let (era, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let m = (5 * day_of_year + 2) / 153;
    let d = day_of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let y = year + era * 400 + u64::from(month <= 2);
    let (h, min, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    format!("{y:04}-{month:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// What [`time_text`] wrote, and nothing else.
pub(crate) fn parse_time(text: &str) -> Option<u64> {
    let part = |from: usize, len: usize| -> Option<u64> {
        let digits = text.get(from..from + len)?;
        digits.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        digits.parse().ok()
    };
    if text.len() != TIME_LEN {
        return None;
    }
    let (y, month, d) = (part(0, 4)?, part(5, 2)?, part(8, 2)?);
    if y < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&d) {
        return None;
    }
    let (y, m) = if month > 2 {
        (y, month - 3)
    } else {
        (y - 1, month + 9)
    };
    let (era, year) = (y / 400, y % 400);
    let day = year * 365 + year / 4 - year / 100 + (153 * m + 2) / 5 + d - 1;
    let days = (era * 146_097 + day).checked_sub(719_468)?;
    let unix = days * 86_400 + part(11, 2)? * 3600 + part(14, 2)? * 60 + part(17, 2)?;
    // The way back finds every date and form that is not one.
    (time_text(unix) == text).then_some(unix)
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
            // The name of a grant in lower case; its value may hold a path prefix, so any
            // visible ASCII but the two characters that mean something in a TOML string.
            && c.split(':').next().is_some_and(|name| {
                name.bytes()
                    .all(|b| b.is_ascii_lowercase() || matches!(b, b'0'..=b'9' | b'_' | b'.' | b'-'))
            })
            && c.bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\'));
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

/// Installs a package the reader passed, with what the user gave it: writes its folder, records
/// it in `installed` and writes `installed.toml`, then removes the id's other version folders.
/// Refuses a version below the floor, and other bytes at the floor ([`Installed::check_floor`]).
/// On an error what was installed before is still there. A folder that cannot be removed at the
/// end (Windows removes no file another program holds) is no error: nothing reads it, and the
/// next install tries again.
pub fn install(
    data: &Path,
    installed: &mut Installed,
    package: &Package,
    given: Given,
) -> Result<(), InstalledError> {
    let id = package.id().clone();
    let version = package.version();
    if package.signer.is_private() != (given.origin == Origin::Private) {
        return Err(InstalledError::Package(PackageError::UnknownKey));
    }
    if !package.signer.is_private() {
        installed.check_floor(&id, version, &package.sha256, given.listed)?;
    }
    let given = Given {
        capabilities: check_capabilities(&given.capabilities)?,
        off: check_capabilities(&given.off)?,
        ..given
    };
    check_given(&given)?;

    let id_dir = ensure_dirs(data, &[PLUGINS_DIR, PACKAGES_DIR, id.as_str()])?;
    let staging = id_dir.join(STAGING);
    remove_entry(&staging)?;
    std::fs::create_dir(&staging).map_err(io)?;
    let written = (|| {
        write_new(&staging.join(PACKAGE_FILE), &package.bytes)?;
        for (path, body) in package.files() {
            let target = staging.join(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            write_new(&target, body)?;
        }
        fsutil::fsync_dir(&staging)
    })();
    if let Err(e) = written {
        let _ = remove_entry(&staging);
        return Err(io(e));
    }
    let keep = version.to_string();
    let final_dir = id_dir.join(&keep);
    let replaced = id_dir.join(REPLACED);
    let mut set_aside = false;
    let placed = (|| {
        remove_entry(&replaced)?;
        if std::fs::symlink_metadata(&final_dir).is_ok() {
            fsutil::rename_retry(&final_dir, &replaced).map_err(io)?;
            set_aside = true;
        }
        fsutil::rename_retry(&staging, &final_dir).map_err(io)?;
        fsutil::fsync_dir(&id_dir).map_err(io)?;

        let mut next = installed.clone();
        next.record(
            id,
            InstalledEntry {
                version,
                sha256: package.sha256,
                signer: package.signer,
                given,
            },
        )?;
        next.write(data)?;
        *installed = next;
        Ok(())
    })();
    if let Err(e) = placed {
        let _ = remove_entry(&staging);
        if set_aside {
            let _ = remove_entry(&final_dir);
            let _ = fsutil::rename_retry(&replaced, &final_dir);
        }
        return Err(e);
    }

    // The pointer moved: the other version folders go.
    for e in std::fs::read_dir(&id_dir).into_iter().flatten().flatten() {
        if e.file_name().to_str() != Some(keep.as_str()) {
            let _ = remove_entry(&e.path());
        }
    }
    Ok(())
}

/// Removes a plugin's package folder and its entry; the floor stays in `installed.toml`. After
/// an error with the entry gone from `installed`, only files that nothing reads are left.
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

/// Writes `list` in place of one that does not read, and removes every package folder.
pub(crate) fn start_anew(data: &Path, list: &Installed) -> Result<(), InstalledError> {
    let path = installed_path(data);
    check_no_link(data, &[PLUGINS_DIR, PACKAGES_DIR])?;
    // A rename takes a file's place, so there is no moment without a list.
    if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        remove_entry(&path)?;
    }
    list.write(data)?;
    remove_entry(&data.join(PLUGINS_DIR).join(PACKAGES_DIR))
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
    let package = package::reread_installed(&bytes, entry.signer).map_err(|_| changed)?;
    let package = package.in_slot(id);
    if package.id() != id || package.version() != entry.version {
        return Err(changed);
    }

    // Exactly the package file, its files and their folders.
    let mut expected: Vec<(String, bool)> = vec![(PACKAGE_FILE.to_string(), false)];
    for (path, _) in package.files() {
        for (at, _) in path.match_indices('/') {
            expected.push((path[..at].to_string(), true));
        }
        expected.push((path, false));
    }
    expected.sort();
    expected.dedup();
    let mut found = Vec::new();
    if !walk(&dir, "", expected.len(), &mut found)? {
        return Err(changed);
    }
    found.sort();
    if found != expected {
        return Err(changed);
    }
    for (path, body) in package.files() {
        if read_file(&dir.join(path), body.len() as u64)? != body {
            return Err(changed);
        }
    }
    Ok(package)
}

/// Every file and folder below `dir` by its path with `/`, and is it a folder. `false`: more
/// than `most` of them, a link, or a name that is not text.
fn walk(
    dir: &Path,
    at: &str,
    most: usize,
    out: &mut Vec<(String, bool)>,
) -> Result<bool, InstalledError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io(e)),
    };
    for e in entries {
        let e = e.map_err(io)?;
        let kind = e.file_type().map_err(io)?;
        let name = e.file_name();
        let Some(name) = name.to_str().filter(|_| kind.is_dir() || kind.is_file()) else {
            return Ok(false);
        };
        let path = format!("{at}{name}");
        out.push((path.clone(), kind.is_dir()));
        if out.len() > most {
            return Ok(false);
        }
        if kind.is_dir() && !walk(&e.path(), &format!("{path}/"), most, out)? {
            return Ok(false);
        }
    }
    Ok(true)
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
    // The plugin fails for good at its start when a file of it does not open.
    let file = fsutil::open_retry(path).map_err(io)?;
    read_capped(file, cap).map_err(|e| match e {
        Capped::TooBig => InstalledError::ChangedFile,
        Capped::Io(e) => io(e),
    })
}

enum Capped {
    TooBig,
    Io(std::io::Error),
}

fn read_capped(f: std::fs::File, cap: u64) -> Result<Vec<u8>, Capped> {
    let mut out = Vec::new();
    f.take(cap + 1).read_to_end(&mut out).map_err(Capped::Io)?;
    if out.len() as u64 > cap {
        return Err(Capped::TooBig);
    }
    Ok(out)
}

/// The whole file; `None` when it is longer than `cap` or does not read.
pub(crate) fn read_at_most(f: std::fs::File, cap: u64) -> Option<Vec<u8>> {
    read_capped(f, cap).ok()
}

/// Creates `data/<parts...>` one folder at a time; refuses a link or a file in the way.
/// The data folder itself is the caller's and must exist.
pub(crate) fn ensure_dirs(data: &Path, parts: &[&str]) -> Result<PathBuf, InstalledError> {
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
pub(crate) fn check_no_link(data: &Path, parts: &[&str]) -> Result<(), InstalledError> {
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
pub(crate) fn remove_entry(path: &Path) -> Result<(), InstalledError> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
        Ok(m) if m.file_type().is_dir() => fsutil::remove_dir_retry(path).map_err(io),
        Ok(_) => fsutil::remove_retry(path).map_err(io),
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
