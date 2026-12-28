//! The sandboxed plugin package reader (task S4, `docs/plans/specs/plugin-sandbox.md` sections
//! 12 and 13, limits of `docs/plans/specs/v2-plugin-repo-structure.md` section 4).
//!
//! A package is one `<id>-<version>.scplugin` zip with `plugin.toml`, `plugin.wasm`, `LICENSE`,
//! `THIRD_PARTY_NOTICES.md` and an optional `assets/icon.svg`, and a detached minisign
//! signature as `tauri signer sign --app-version <version>` makes it (the minisign text wrapped
//! once in base64, prehashed `ED`, a tab-separated `version:` field in the trusted comment).
//!
//! [`read_package`] checks, in this order, and stops at the first failure: packed size and the
//! index's size, SHA-256 against the index, the signature by one of the given plugin keys
//! (legacy signatures refused), the signed `version:`; signed version equals the index
//! version; only then is the zip opened (count, names, links, nested archives, sizes while
//! unpacking); the manifest parses, its version equals the signed one, its id the expected
//! one; the version is not below the given minimum. [`read_package_within`] adds the slot's
//! ceiling (task S8) after all of that.
//!
//! Keys are parameters (task S15 compiles the real ones in). Nothing here is called by the
//! running app yet. No input panics this module; errors are a closed list whose text never
//! holds a byte of the package or the signature.

use std::fmt;
use std::io::{Cursor, Read};

use sha2::{Digest, Sha256};
use starorg_plugin_api::{CeilingError, Manifest, PluginId, Rule, Version, within_ceiling};

/// Largest package file, packed (repo structure section 4).
pub const MAX_PACKED: u64 = 8 * 1024 * 1024;
/// Most entries in the zip, folders included (repo structure section 4).
pub const MAX_FILES: usize = 16;
/// Largest `plugin.wasm`, unpacked (section 7).
pub const MAX_WASM: u64 = 4 * 1024 * 1024;
/// Largest `plugin.toml`, unpacked.
pub const MAX_MANIFEST: u64 = 64 * 1024;
/// Largest `assets/icon.svg`, unpacked (repo structure section 4).
pub const MAX_ICON: u64 = 32 * 1024;
/// Largest `LICENSE`, unpacked.
pub const MAX_LICENSE: u64 = 256 * 1024;
/// Largest `THIRD_PARTY_NOTICES.md`, unpacked.
pub const MAX_NOTICES: u64 = 1024 * 1024;
/// All members together, unpacked: the zip bomb cap, below the sum of the members' caps.
/// Counted while inflating, never taken from the sizes the zip states.
pub const MAX_UNPACKED: u64 = 5 * 1024 * 1024;
/// Largest `.sig` file. A tauri signature is about 450 bytes.
pub const MAX_SIGNATURE: usize = 4096;

/// One file a package may hold. Every other name is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Member {
    Manifest,
    Wasm,
    License,
    Notices,
    Icon,
}

impl Member {
    pub const ALL: [Member; 5] = [
        Member::Manifest,
        Member::Wasm,
        Member::License,
        Member::Notices,
        Member::Icon,
    ];

    /// The path inside the zip, which is also the path below the package's folder on disk.
    pub const fn path(self) -> &'static str {
        match self {
            Member::Manifest => "plugin.toml",
            Member::Wasm => "plugin.wasm",
            Member::License => "LICENSE",
            Member::Notices => "THIRD_PARTY_NOTICES.md",
            Member::Icon => "assets/icon.svg",
        }
    }

    pub const fn required(self) -> bool {
        !matches!(self, Member::Icon)
    }

    pub const fn max_size(self) -> u64 {
        match self {
            Member::Manifest => MAX_MANIFEST,
            Member::Wasm => MAX_WASM,
            Member::License => MAX_LICENSE,
            Member::Notices => MAX_NOTICES,
            Member::Icon => MAX_ICON,
        }
    }

    fn from_path(path: &str) -> Option<Member> {
        Member::ALL.into_iter().find(|m| m.path() == path)
    }
}

/// The only folder entry a package may hold.
const ASSETS_DIR: &str = "assets/";

/// Why a package was refused. A closed list: the text names the rule, never a byte of the
/// package or its signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageError {
    /// Larger than [`MAX_PACKED`].
    TooBigPacked,
    /// The size differs from the index's.
    WrongSize,
    /// The SHA-256 differs from the index's.
    WrongHash,
    /// No signature, or an empty one.
    Unsigned,
    /// The signature file does not decode, or does not verify by the key that made it.
    BadSignature,
    /// A legacy (not prehashed) signature.
    LegacySignature,
    /// Signed by a key that is not a plugin key (the app updater's among them).
    UnknownKey,
    /// The trusted comment has no `version:` field, more than one, or one that does not
    /// parse.
    SignedVersionMissing,
    /// The signed version differs from the index version.
    SignedVersionDiffersFromIndex,
    /// The signed version differs from the manifest's.
    SignedVersionDiffersFromManifest,
    /// Not a zip the reader can open.
    NotAZip,
    /// More than [`MAX_FILES`] entries.
    TooManyFiles,
    /// A path with `..`, a backslash, a drive or a control character.
    ZipSlip,
    /// A path that starts with `/`.
    AbsolutePath,
    /// A symbolic link entry.
    Symlink,
    /// A member that is itself an archive (zip, gzip and the like).
    NestedArchive,
    /// A name that is not one of [`Member`] (or the `assets/` folder).
    UnknownFile,
    /// One name twice.
    DuplicateFile,
    /// A required member is not there.
    MissingFile,
    /// Encrypted, or a compression other than stored and deflate.
    UnsupportedEntry,
    /// A member larger than its own cap, unpacked.
    MemberTooBig,
    /// The members together larger than [`MAX_UNPACKED`], unpacked.
    TooBigUnpacked,
    /// A member that does not inflate.
    BrokenEntry,
    /// `plugin.toml` breaks the rule named.
    Manifest(Rule),
    /// The manifest's id is not the one expected.
    WrongId,
    /// Below the minimum given (the version floor, the signed minimum or `MIN_AT_BUILD`).
    LowerVersion,
    /// Above the slot's ceiling, or a key no package has ([`read_package_within`]).
    Ceiling(CeilingError),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            PackageError::TooBigPacked => "the package is larger than 8 MiB",
            PackageError::WrongSize => "the package's size differs from the index",
            PackageError::WrongHash => "the package's SHA-256 differs from the index",
            PackageError::Unsigned => "the package is not signed",
            PackageError::BadSignature => "the package's signature is not valid",
            PackageError::LegacySignature => "the package's signature is a legacy signature",
            PackageError::UnknownKey => "the package is not signed by a plugin key",
            PackageError::SignedVersionMissing => "the signature names no single version",
            PackageError::SignedVersionDiffersFromIndex => {
                "the signed version differs from the index version"
            }
            PackageError::SignedVersionDiffersFromManifest => {
                "the signed version differs from the manifest version"
            }
            PackageError::NotAZip => "the package is not a zip file",
            PackageError::TooManyFiles => "the package holds more than 16 files",
            PackageError::ZipSlip => "the package holds a path that leaves its folder",
            PackageError::AbsolutePath => "the package holds an absolute path",
            PackageError::Symlink => "the package holds a link",
            PackageError::NestedArchive => "the package holds another archive",
            PackageError::UnknownFile => "the package holds a file that is not allowed",
            PackageError::DuplicateFile => "the package holds one file twice",
            PackageError::MissingFile => "the package lacks a required file",
            PackageError::UnsupportedEntry => "the package holds an encrypted or unsupported entry",
            PackageError::MemberTooBig => "a file in the package is larger than its limit",
            PackageError::TooBigUnpacked => "the package is larger than 5 MiB unpacked",
            PackageError::BrokenEntry => "a file in the package does not unpack",
            PackageError::Manifest(rule) => {
                // A unit variant of a closed enum: its Debug form is its name.
                return write!(f, "plugin.toml breaks the rule {rule:?}");
            }
            PackageError::WrongId => "the package's id is not the one expected",
            PackageError::LowerVersion => "the package's version is below the lowest allowed",
            PackageError::Ceiling(e) => return write!(f, "{e}"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for PackageError {}

/// Why a key list was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// No plugin key given.
    NoPluginKey,
    /// A key that is not a minisign Ed25519 public key line.
    BadKey,
    /// The app updater's key is in the plugin key list.
    UpdaterKeyIsAPluginKey,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            KeyError::NoPluginKey => "no plugin key was given",
            KeyError::BadKey => "a key is not a minisign public key",
            KeyError::UpdaterKeyIsAPluginKey => "the app updater's key is in the plugin key list",
        })
    }
}

impl std::error::Error for KeyError {}

/// The plugin keys a package signature is checked against (current and spare). The app
/// updater's key never signs a plugin: [`PluginKeys::new`] refuses a list that holds it.
#[derive(Clone, Debug)]
pub struct PluginKeys {
    keys: Vec<minisign_verify::PublicKey>,
}

impl PluginKeys {
    /// `plugin_keys` and `updater_key` are minisign public key lines (the base64 line of a
    /// `.pub` file, or the whole `.pub` text).
    pub fn new(plugin_keys: &[&str], updater_key: &str) -> Result<PluginKeys, KeyError> {
        let updater = public_key(updater_key)?;
        let mut keys = Vec::with_capacity(plugin_keys.len());
        for text in plugin_keys {
            let key = public_key(text)?;
            if key == updater {
                return Err(KeyError::UpdaterKeyIsAPluginKey);
            }
            keys.push(key);
        }
        if keys.is_empty() {
            return Err(KeyError::NoPluginKey);
        }
        Ok(PluginKeys { keys })
    }
}

fn public_key(text: &str) -> Result<minisign_verify::PublicKey, KeyError> {
    // The key line alone, or a `.pub` text whose second line it is. Parsed without its
    // comment so two copies of one key compare equal.
    let line = match text.trim().lines().nth(1) {
        Some(second) => second,
        None => text.trim(),
    };
    minisign_verify::PublicKey::from_base64(line.trim()).map_err(|_| KeyError::BadKey)
}

/// What the index (and the caller) says the package must be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    /// The index id and the slot's id.
    pub id: PluginId,
    /// The index version.
    pub version: Version,
    /// The index size, in bytes.
    pub size: u64,
    /// The index SHA-256.
    pub sha256: [u8; 32],
    /// The lowest version allowed: the highest of the version floor of `installed.toml`, the
    /// signed minimum and `MIN_AT_BUILD`, as the caller computes it.
    pub minimum: Version,
}

/// A package that passed every check of the reader.
#[derive(Clone)]
pub struct Package {
    pub manifest: Manifest,
    /// The package file's SHA-256.
    pub sha256: [u8; 32],
    /// The package file itself, as checked.
    pub bytes: Vec<u8>,
    members: Vec<(Member, Vec<u8>)>,
}

impl fmt::Debug for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Package")
            .field("id", &self.manifest.id)
            .field("version", &self.manifest.version)
            .field("sha256", &hex(&self.sha256))
            .finish_non_exhaustive()
    }
}

impl Package {
    pub fn id(&self) -> &PluginId {
        &self.manifest.id
    }

    pub fn version(&self) -> Version {
        self.manifest.version
    }

    /// The unpacked bytes of one member, `None` for the optional icon when it is absent.
    pub fn member(&self, member: Member) -> Option<&[u8]> {
        self.members
            .iter()
            .find(|(m, _)| *m == member)
            .map(|(_, b)| b.as_slice())
    }

    pub fn members(&self) -> impl Iterator<Item = (Member, &[u8])> {
        self.members.iter().map(|(m, b)| (*m, b.as_slice()))
    }
}

/// Reads and checks one package and its `.sig` file. See the module text for the order.
pub fn read_package(
    bytes: &[u8],
    signature: &[u8],
    expected: &Expected,
    keys: &PluginKeys,
) -> Result<Package, PackageError> {
    let size = bytes.len() as u64;
    if size > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    if size != expected.size {
        return Err(PackageError::WrongSize);
    }
    let sha256 = sha256(bytes);
    if sha256 != expected.sha256 {
        return Err(PackageError::WrongHash);
    }
    let signed = verify_signature(bytes, signature, keys)?;
    if signed != expected.version {
        return Err(PackageError::SignedVersionDiffersFromIndex);
    }
    let members = read_archive(bytes)?;
    let manifest = manifest_of(&members)?;
    if manifest.version != signed {
        return Err(PackageError::SignedVersionDiffersFromManifest);
    }
    if manifest.id != expected.id {
        return Err(PackageError::WrongId);
    }
    if manifest.version < expected.minimum {
        return Err(PackageError::LowerVersion);
    }
    Ok(Package {
        manifest,
        sha256,
        bytes: bytes.to_vec(),
        members,
    })
}

/// [`read_package`], then the capabilities against the slot stub's manifest, the ceiling
/// (section 13, "capabilities within the ceiling"; [`within_ceiling`]). The check the slot
/// makes before every install or update.
pub fn read_package_within(
    bytes: &[u8],
    signature: &[u8],
    expected: &Expected,
    keys: &PluginKeys,
    ceiling: &Manifest,
) -> Result<Package, PackageError> {
    let package = read_package(bytes, signature, expected, keys)?;
    within_ceiling(&package.manifest, ceiling).map_err(PackageError::Ceiling)?;
    Ok(package)
}

/// Opens a package already installed (its hash was checked against `installed.toml` by the
/// caller): the zip and manifest checks again, no signature (it was checked at install).
pub(crate) fn reread_installed(bytes: &[u8]) -> Result<Package, PackageError> {
    if bytes.len() as u64 > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    let members = read_archive(bytes)?;
    let manifest = manifest_of(&members)?;
    Ok(Package {
        manifest,
        sha256: sha256(bytes),
        bytes: bytes.to_vec(),
        members,
    })
}

fn manifest_of(members: &[(Member, Vec<u8>)]) -> Result<Manifest, PackageError> {
    let text = members
        .iter()
        .find(|(m, _)| *m == Member::Manifest)
        .map(|(_, b)| b.as_slice())
        .ok_or(PackageError::MissingFile)?;
    let text = std::str::from_utf8(text).map_err(|_| PackageError::Manifest(Rule::Syntax))?;
    Manifest::parse(text).map_err(|e| PackageError::Manifest(e.rule))
}

/// The signature check of section 12: base64-decode, `Signature::decode`, `verify(data, &sig,
/// false)` by one of the plugin keys, and only then read `version:` from the trusted comment.
/// Returns the signed version.
pub fn verify_signature(
    bytes: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
) -> Result<Version, PackageError> {
    let sig = verify_minisign(bytes, signature, keys)?;
    signed_version(sig.trusted_comment())
}

/// The minisign part of [`verify_signature`]: base64-decode, `Signature::decode`,
/// `verify(data, &sig, false)` by one of the plugin keys. Returns the verified signature, whose
/// trusted comment is then trusted. Also checks a signed statement (`statement.rs`).
pub(crate) fn verify_minisign(
    bytes: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
) -> Result<minisign_verify::Signature, PackageError> {
    if signature.iter().all(u8::is_ascii_whitespace) {
        return Err(PackageError::Unsigned);
    }
    if signature.len() > MAX_SIGNATURE {
        return Err(PackageError::BadSignature);
    }
    let text = std::str::from_utf8(signature).map_err(|_| PackageError::BadSignature)?;
    let inner = unbase64(text.trim()).ok_or(PackageError::BadSignature)?;
    let inner = String::from_utf8(inner).map_err(|_| PackageError::BadSignature)?;
    let sig = minisign_verify::Signature::decode(&inner).map_err(|_| PackageError::BadSignature)?;
    let mut outcome = PackageError::UnknownKey;
    let mut verified = false;
    for key in &keys.keys {
        match key.verify(bytes, &sig, false) {
            Ok(()) => {
                verified = true;
                break;
            }
            Err(minisign_verify::Error::UnexpectedKeyId) => {}
            Err(minisign_verify::Error::UnexpectedAlgorithm) => {
                outcome = PackageError::LegacySignature;
            }
            Err(_) => {
                if outcome == PackageError::UnknownKey {
                    outcome = PackageError::BadSignature;
                }
            }
        }
    }
    if !verified {
        return Err(outcome);
    }
    Ok(sig)
}

/// The one `version:` field of a tab-separated trusted comment.
fn signed_version(trusted_comment: &str) -> Result<Version, PackageError> {
    let mut found = None;
    for field in trusted_comment.split('\t') {
        if let Some(v) = field.strip_prefix("version:") {
            if found.is_some() {
                return Err(PackageError::SignedVersionMissing);
            }
            found = Some(v);
        }
    }
    let text = found.ok_or(PackageError::SignedVersionMissing)?;
    Version::parse(text).map_err(|_| PackageError::SignedVersionMissing)
}

/// The zip checks: entry count, names, links, nested archives, encryption and compression,
/// each member's cap and the total unpacked cap (counted while inflating). Returns the
/// members in [`Member::ALL`] order.
pub(crate) fn read_archive(bytes: &[u8]) -> Result<Vec<(Member, Vec<u8>)>, PackageError> {
    if bytes.len() as u64 > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    // The end of central directory record, read here: one that ends the file exactly, single
    // disk, no zip64, its central directory right before it.
    let eocd = find_eocd(bytes).ok_or(PackageError::NotAZip)?;
    if usize::from(eocd.records) > MAX_FILES {
        return Err(PackageError::TooManyFiles);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::NotAZip)?;
    // Every rule binds the archive the zip reader really reads, not only the record found
    // above: the reader can choose another record (one appended inside the comment, or an
    // earlier one when the last is broken). It keeps one entry per name, and counts the raw
    // central directory records of the record it used.
    if zip.has_duplicate_names() {
        return Err(PackageError::DuplicateFile);
    }
    if zip.len() > MAX_FILES {
        return Err(PackageError::TooManyFiles);
    }
    if zip.len() != usize::from(eocd.records) {
        return Err(PackageError::DuplicateFile);
    }
    // The same central directory (start, entry count, nothing prepended) and the same comment
    // as the record found above, so the entries read are the ones that record describes.
    if zip.offset() != 0
        || zip.central_directory_start() != u64::from(eocd.cd_offset)
        || zip.comment() != eocd.comment
    {
        return Err(PackageError::NotAZip);
    }
    let mut members: Vec<(Member, Vec<u8>)> = Vec::new();
    let mut seen_assets_dir = false;
    let mut total: u64 = 0;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| PackageError::NotAZip)?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| PackageError::ZipSlip)?;
        check_path(name)?;
        if entry.is_symlink() {
            return Err(PackageError::Symlink);
        }
        if entry.encrypted() {
            return Err(PackageError::UnsupportedEntry);
        }
        if !matches!(
            entry.compression(),
            zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
        ) {
            return Err(PackageError::UnsupportedEntry);
        }
        if name == ASSETS_DIR && entry.is_dir() {
            if seen_assets_dir {
                return Err(PackageError::DuplicateFile);
            }
            seen_assets_dir = true;
            continue;
        }
        let Some(member) = Member::from_path(name) else {
            return Err(if looks_like_archive_name(name) {
                PackageError::NestedArchive
            } else {
                PackageError::UnknownFile
            });
        };
        if entry.is_dir() {
            return Err(PackageError::UnknownFile);
        }
        if members.iter().any(|(m, _)| *m == member) {
            return Err(PackageError::DuplicateFile);
        }
        // Read at most one byte past the cap, whatever the zip states.
        let cap = member.max_size();
        let mut body = Vec::new();
        (&mut entry)
            .take(cap + 1)
            .read_to_end(&mut body)
            .map_err(|_| PackageError::BrokenEntry)?;
        let len = body.len() as u64;
        total = total.saturating_add(len);
        if total > MAX_UNPACKED {
            return Err(PackageError::TooBigUnpacked);
        }
        if len > cap {
            return Err(PackageError::MemberTooBig);
        }
        if is_archive(&body) {
            return Err(PackageError::NestedArchive);
        }
        members.push((member, body));
    }
    if Member::ALL
        .into_iter()
        .filter(|m| m.required())
        .any(|m| !members.iter().any(|(have, _)| *have == m))
    {
        return Err(PackageError::MissingFile);
    }
    members.sort_by_key(|(m, _)| *m);
    Ok(members)
}

/// The parts of an end of central directory record the reader compares with the zip crate.
struct Eocd<'a> {
    /// The total record count.
    records: u16,
    /// Where the central directory starts.
    cd_offset: u32,
    /// The archive comment.
    comment: &'a [u8],
}

/// The last end of central directory record that ends the file exactly (its comment included).
/// `None` without one, for a multi-disk zip, for zip64 (a package never needs it) and when the
/// central directory does not end right where the record starts (no room for zip64 records or
/// other bytes between them).
fn find_eocd(bytes: &[u8]) -> Option<Eocd<'_>> {
    const SIG: &[u8; 4] = b"PK\x05\x06";
    const LEN: usize = 22;
    let u16_at = |at: usize| -> Option<u16> {
        let b = bytes.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes([*b.first()?, *b.get(1)?]))
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([
            *b.first()?,
            *b.get(1)?,
            *b.get(2)?,
            *b.get(3)?,
        ]))
    };
    let last = bytes.len().checked_sub(LEN)?;
    let first = last.saturating_sub(usize::from(u16::MAX));
    for at in (first..=last).rev() {
        if bytes.get(at..at + 4) != Some(SIG.as_slice()) {
            continue;
        }
        let comment = usize::from(u16_at(at + 20)?);
        if at + LEN + comment != bytes.len() {
            continue;
        }
        let disk = u16_at(at + 4)?;
        let cd_disk = u16_at(at + 6)?;
        let on_disk = u16_at(at + 8)?;
        let total = u16_at(at + 10)?;
        let cd_size = u32_at(at + 12)?;
        let cd_offset = u32_at(at + 16)?;
        if disk != 0
            || cd_disk != 0
            || on_disk != total
            || total == u16::MAX
            || cd_size == u32::MAX
            || cd_offset == u32::MAX
        {
            return None;
        }
        let cd_end = u64::from(cd_offset).checked_add(u64::from(cd_size))?;
        if cd_end != at as u64 {
            return None;
        }
        return Some(Eocd {
            records: total,
            cd_offset,
            comment: bytes.get(at + LEN..)?,
        });
    }
    None
}

/// Refuses paths that could leave the package's folder on any system.
fn check_path(name: &str) -> Result<(), PackageError> {
    if name.starts_with('/') {
        return Err(PackageError::AbsolutePath);
    }
    let bytes = name.as_bytes();
    let drive = bytes.len() >= 2
        && bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':');
    if name.is_empty()
        || drive
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
        || name.split('/').any(|part| part == ".." || part == ".")
    {
        return Err(PackageError::ZipSlip);
    }
    Ok(())
}

fn looks_like_archive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".zip",
        ".scplugin",
        ".jar",
        ".gz",
        ".tgz",
        ".tar",
        ".7z",
        ".rar",
        ".xz",
        ".bz2",
        ".zst",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

/// The magic bytes of the archive and compressed formats a member must not be.
fn is_archive(body: &[u8]) -> bool {
    const MAGICS: [&[u8]; 9] = [
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"PK\x07\x08",
        b"\x1f\x8b",
        b"7z\xbc\xaf\x27\x1c",
        b"Rar!\x1a\x07",
        b"\xfd7zXZ\x00",
        b"BZh",
        b"\x28\xb5\x2f\xfd",
    ];
    MAGICS.iter().any(|m| body.starts_with(m))
        || body.get(257..262).is_some_and(|ustar| ustar == b"ustar")
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Lower-case hex of a hash.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    out
}

/// 64 lower-case hex digits to a hash; `None` for anything else.
pub fn parse_sha256(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (slot, [hi, lo]) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *slot = (hex_digit(*hi)? << 4) | hex_digit(*lo)?;
    }
    Some(out)
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Strict standard base64 with padding (RFC 4648 section 4), as tauri writes a `.sig` file.
pub(crate) fn unbase64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let quads = bytes.len() / 4;
    for (i, quad) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let last = i + 1 == quads;
        let mut vals = [0u8; 4];
        let mut pad = 0;
        for (slot, &c) in vals.iter_mut().zip(quad) {
            if c == b'=' {
                pad += 1;
                continue;
            }
            if pad > 0 {
                return None;
            }
            *slot = base64_value(c)?;
        }
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let [a, b, c, d] = vals;
        out.push((a << 2) | (b >> 4));
        if pad < 2 {
            out.push((b << 4) | (c >> 2));
        }
        if pad < 1 {
            out.push((c << 6) | d);
        }
    }
    Some(out)
}

fn base64_value(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
