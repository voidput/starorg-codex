//! The sandboxed plugin package reader (task S4, `docs/plans/specs/plugin-sandbox.md` sections
//! 12 and 13, limits of `docs/plans/specs/v2-plugin-repo-structure.md` section 4).
//!
//! A package is one `<id>-<version>.scplugin` zip with `plugin.toml`, `plugin.wasm`, `LICENSE`,
//! `THIRD_PARTY_NOTICES.md`, an optional `assets/icon.svg` and optional cockpit content
//! (`crate::content`), and a detached minisign
//! signature as `tauri signer sign --app-version <version>` makes it (the minisign text wrapped
//! once in base64, prehashed `ED`, a tab-separated `version:` field in the trusted comment).
//!
//! [`read_package`] checks, in this order, and stops at the first failure: packed size and the
//! index's size, SHA-256 against the index, the signature by one of the given plugin keys
//! (legacy signatures refused), the signed `version:`; signed version equals the index
//! version; only then is the zip opened (count, names, links, nested archives, sizes while
//! unpacking); the manifest parses, its version equals the signed one, its id the expected
//! one; the version is not below the given minimum. [`read_package_within`] adds what the id's
//! [`Slot`] allows after all of that. [`read_file_package`] is the same for a package without an
//! index row (spec 22.6): the slot is the one whose key signed it, and the rest of what an index
//! row would say is the review's to check (`crate::review`).
//!
//! Keys are parameters (task S15 compiles the real ones in). No input panics this module; errors are a closed list whose text never
//! holds a byte of the package or the signature.

use std::fmt;
use std::io::{Cursor, Read};

use sha2::{Digest, Sha256};
use starorg_plugin_api::manifest::plain_label;
use starorg_plugin_api::{
    CeilingError, Manifest, PluginId, Rule, SettingField, Version, names_its_sign_in,
    within_ceiling, within_private_maximum,
};

use crate::content::{self, ContentItem};
use crate::private::PRIVATE_SLOTS;
use crate::sandbox::values;
use crate::text::clean;

/// Largest package file, packed (repo structure section 4).
pub const MAX_PACKED: u64 = 8 * 1024 * 1024;
/// Most entries in the zip, folders included (repo structure section 4).
pub const MAX_FILES: usize = 32;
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
/// Everything together, unpacked, counted while inflating. Since the cockpit content the caps of
/// the single files stay below it, so it is a backstop for a cap that is raised later.
pub const MAX_UNPACKED: u64 = 8 * 1024 * 1024;
/// Largest `.sig` file. A tauri signature is about 450 bytes.
pub const MAX_SIGNATURE: usize = 4096;

/// One file with a fixed name a package may hold. Every other name is refused, but for the
/// documents of `crate::content`.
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

    /// `plugin.wasm` is required by the manifest's say, once that is read
    /// ([`PackageError::MissingFile`]).
    pub const fn required(self) -> bool {
        !matches!(self, Member::Icon | Member::Wasm)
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
    /// A name that is not one of [`Member`], a content document or a folder of these.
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
    /// A document below `content/` that breaks a rule: too many, too large, not one JSON object.
    BadContent,
    /// A document names a live value that the manifest does not declare, or another plugin's.
    ContentValue,
    /// A kind of content in the manifest without a document, or the other way round.
    ContentKinds,
    /// `plugin.wasm` is larger than the id's slot allows.
    CodeTooBig,
    /// Signed by a slot's key, for an id this app has no slot for.
    NoSlot,
    /// Not a bundle: a zip with one `.scplugin`, its `.scplugin.sig` and maybe a `.pub`
    /// (`crate::bundle`).
    NotABundle,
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
            PackageError::UnknownKey => {
                "the package is not signed by a key StarOrg Codex knows, and the file does not \
                 bring its maker's key"
            }
            PackageError::SignedVersionMissing => "the signature names no single version",
            PackageError::SignedVersionDiffersFromIndex => {
                "the signed version differs from the index version"
            }
            PackageError::SignedVersionDiffersFromManifest => {
                "the signed version differs from the manifest version"
            }
            PackageError::NotAZip => "the package is not a zip file",
            PackageError::TooManyFiles => "the package holds more than 32 files",
            PackageError::ZipSlip => "the package holds a path that leaves its folder",
            PackageError::AbsolutePath => "the package holds an absolute path",
            PackageError::Symlink => "the package holds a link",
            PackageError::NestedArchive => "the package holds another archive",
            PackageError::UnknownFile => "the package holds a file that is not allowed",
            PackageError::DuplicateFile => "the package holds one file twice",
            PackageError::MissingFile => "the package lacks a required file",
            PackageError::UnsupportedEntry => "the package holds an encrypted or unsupported entry",
            PackageError::MemberTooBig => "a file in the package is larger than its limit",
            PackageError::TooBigUnpacked => "the package is larger than 8 MiB unpacked",
            PackageError::BrokenEntry => "a file in the package does not unpack",
            PackageError::Manifest(rule) => {
                // A unit variant of a closed enum: its Debug form is its name.
                return write!(f, "plugin.toml breaks the rule {rule:?}");
            }
            PackageError::WrongId => "the package's id is not the one expected",
            PackageError::LowerVersion => "the package's version is below the lowest allowed",
            PackageError::Ceiling(e) => return write!(f, "{e}"),
            PackageError::BadContent => "a cockpit content file in the package breaks a rule",
            PackageError::ContentValue => {
                "a cockpit content file names a live value that plugin.toml does not declare"
            }
            PackageError::ContentKinds => {
                "the package's cockpit content is not the kinds its manifest names"
            }
            PackageError::CodeTooBig => "the package's code is larger than this plugin may have",
            PackageError::NoSlot => {
                "This version of StarOrg Codex does not know this plugin. Update the app."
            }
            PackageError::NotABundle => {
                "This is not a StarOrg plugin file. Pick a .starorg file, or the .zip that holds \
                 one .scplugin file and its .scplugin.sig."
            }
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
    keys: Vec<(minisign_verify::PublicKey, KeyId)>,
    private: bool,
}

/// A minisign public key by its parts, whatever comment came with it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PublicKeyLine {
    pub(crate) id: KeyId,
    pub(crate) key: Vec<u8>,
    /// The second line of its `.pub` file.
    pub(crate) text: String,
}

impl PublicKeyLine {
    /// The key line, a whole `.pub` text, or that text wrapped once in base64: the `.pub` file
    /// `tauri signer generate` writes, as it wraps its signatures.
    pub(crate) fn parse(text: &str) -> Option<PublicKeyLine> {
        let wrapped = unbase64(text.trim()).and_then(|t| String::from_utf8(t).ok());
        let text = match &wrapped {
            Some(inner) if inner.starts_with("untrusted comment:") => inner,
            _ => text,
        };
        let (_, id) = public_key(text).ok()?;
        let text = key_line(text).to_string();
        let key = unbase64(&text)?.get(10..)?.to_vec();
        Some(PublicKeyLine { id, key, text })
    }
}

/// A minisign key id as minisign and the plugin index write it: 16 upper-case hex digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyId(u64);

impl KeyId {
    pub fn parse(text: &str) -> Option<KeyId> {
        let ok = text.len() == 16
            && (text.bytes()).all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
        ok.then(|| u64::from_str_radix(text, 16).ok().map(KeyId))?
    }

    /// The id of a minisign public key line or `.pub` text.
    pub fn of_public_key(text: &str) -> Option<KeyId> {
        public_key(text).ok().map(|(_, id)| id)
    }
}

impl fmt::Display for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016X}", self.0)
    }
}

/// Who signed a package. Another kind of signer would be another value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Signer {
    /// A key of the id's slot row.
    StarOrg { key_id: KeyId },
    /// A key the user added on this PC (`crate::private`). StarOrg has not seen the package.
    Private { key_id: KeyId },
}

impl Signer {
    pub fn key_id(&self) -> KeyId {
        match self {
            Signer::StarOrg { key_id } | Signer::Private { key_id } => *key_id,
        }
    }

    pub fn is_private(&self) -> bool {
        matches!(self, Signer::Private { .. })
    }
}

/// What the app says about one sandboxed id: the ceiling of its packages and who signs them.
#[derive(Clone, Debug)]
pub struct Slot {
    /// The stub manifest. Its id is the slot's.
    pub stub: Manifest,
    /// This row's keys and no other row's.
    pub keys: PluginKeys,
    /// The largest `plugin.wasm`, in bytes.
    pub max_wasm: u64,
}

impl Slot {
    pub fn id(&self) -> &PluginId {
        &self.stub.id
    }

    /// The ceiling, and the row's own cap of the code.
    fn check(&self, package: &Package) -> Result<(), PackageError> {
        within_ceiling(&package.manifest, &self.stub).map_err(PackageError::Ceiling)?;
        let code = package.member(Member::Wasm).map_or(0, <[u8]>::len);
        if code as u64 > self.max_wasm {
            return Err(PackageError::CodeTooBig);
        }
        Ok(())
    }
}

impl PluginKeys {
    /// `plugin_keys` and `updater_key` are minisign public key lines (the base64 line of a
    /// `.pub` file, or the whole `.pub` text).
    pub fn new(plugin_keys: &[&str], updater_key: &str) -> Result<PluginKeys, KeyError> {
        let (updater, _) = public_key(updater_key)?;
        let mut keys = Vec::with_capacity(plugin_keys.len());
        for text in plugin_keys {
            let key = public_key(text)?;
            if key.0 == updater {
                return Err(KeyError::UpdaterKeyIsAPluginKey);
            }
            keys.push(key);
        }
        if keys.is_empty() {
            return Err(KeyError::NoPluginKey);
        }
        Ok(PluginKeys {
            keys,
            private: false,
        })
    }

    /// The user's keys (`crate::private`, which refuses this app's own among them).
    pub(crate) fn private(lines: &[&str]) -> Result<PluginKeys, KeyError> {
        let keys: Result<Vec<_>, _> = lines.iter().map(|l| public_key(l)).collect();
        let keys = keys?;
        if keys.is_empty() {
            return Err(KeyError::NoPluginKey);
        }
        Ok(PluginKeys {
            keys,
            private: true,
        })
    }

    fn signer(&self, key_id: KeyId) -> Signer {
        if self.private {
            Signer::Private { key_id }
        } else {
            Signer::StarOrg { key_id }
        }
    }

    pub fn ids(&self) -> Vec<KeyId> {
        self.keys.iter().map(|(_, id)| *id).collect()
    }
}

/// The key line alone, or a `.pub` text whose second line it is.
fn key_line(text: &str) -> &str {
    let text = text.trim();
    text.lines().nth(1).unwrap_or(text).trim()
}

fn public_key(text: &str) -> Result<(minisign_verify::PublicKey, KeyId), KeyError> {
    // Parsed without its comment so two copies of one key compare equal.
    let line = key_line(text);
    let key = minisign_verify::PublicKey::from_base64(line).map_err(|_| KeyError::BadKey)?;
    // Two bytes of algorithm, eight of key id (little-endian), the key.
    let raw = unbase64(line).ok_or(KeyError::BadKey)?;
    let id = raw.get(2..10).and_then(|b| b.try_into().ok());
    let id = id.map(u64::from_le_bytes).ok_or(KeyError::BadKey)?;
    Ok((key, KeyId(id)))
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
    /// Whose key verified it.
    pub signer: Signer,
    /// A private package's own id. Its `manifest` has the slot's instead, and no word of the
    /// package, so that nothing that reads it can tell the plugin by its id or name.
    own: Option<PluginId>,
    /// The name a private package declares, as it is written there.
    own_name: Option<String>,
    files: Files,
}

/// What a package holds, unpacked.
#[derive(Clone, Debug, Default)]
pub(crate) struct Files {
    /// In [`Member::ALL`] order.
    pub(crate) members: Vec<(Member, Vec<u8>)>,
    /// Sorted by kind and name.
    pub(crate) content: Vec<ContentItem>,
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

    /// The id inside a private package: for the key list, the review and the plugin's own page.
    pub fn own_id(&self) -> Option<&PluginId> {
        self.own.as_ref()
    }

    /// The name a private package declares: its maker's text, for [`crate::names`] alone.
    pub(crate) fn own_name(&self) -> Option<&str> {
        self.own_name.as_deref()
    }

    /// A private package in the slot it goes to, or was installed in.
    pub(crate) fn in_slot(mut self, slot: &PluginId) -> Package {
        if self.own.is_some() {
            self.manifest.id = slot.clone();
        }
        self
    }

    pub fn version(&self) -> Version {
        self.manifest.version
    }

    /// The unpacked bytes of one member, `None` when it is absent: the icon, or the code of a
    /// package with cockpit content only.
    pub fn member(&self, member: Member) -> Option<&[u8]> {
        self.files
            .members
            .iter()
            .find(|(m, _)| *m == member)
            .map(|(_, b)| b.as_slice())
    }

    pub fn members(&self) -> impl Iterator<Item = (Member, &[u8])> {
        self.files.members.iter().map(|(m, b)| (*m, b.as_slice()))
    }

    /// Whose its value ids are.
    pub fn slug(&self) -> Option<String> {
        values::slug_of(self.own_id(), self.id())
    }

    /// The cockpit content, sorted by kind and name.
    pub fn content(&self) -> &[ContentItem] {
        &self.files.content
    }

    /// Every file by its path below the package's folder.
    pub fn files(&self) -> impl Iterator<Item = (String, &[u8])> {
        let members = self.members().map(|(m, b)| (m.path().to_string(), b));
        members.chain(self.content().iter().map(|c| (c.path(), c.json.as_slice())))
    }

    /// The zip and manifest checks, which no package is spared.
    fn open(bytes: &[u8], sha256: [u8; 32], signer: Signer) -> Result<Package, PackageError> {
        let files = read_archive(bytes)?;
        let mut manifest = manifest_of(&files.members)?;
        let mut own_name = None;
        let own = signer.is_private().then(|| {
            own_name = Some(std::mem::replace(
                &mut manifest.name,
                "Private plugin".into(),
            ));
            manifest.description.clear();
            let slot = PluginId::parse(PRIVATE_SLOTS[0]).unwrap_or_else(|_| manifest.id.clone());
            std::mem::replace(&mut manifest.id, slot)
        });
        let caps = &manifest.capabilities;
        // The count is what the user agrees to: a package names each one.
        if own.is_some() && !manifest.settings.iter().all(plain_words) {
            return Err(PackageError::Manifest(Rule::Settings));
        }
        if caps.values.unwrap_or_default() as usize != manifest.values.len() {
            return Err(PackageError::Manifest(Rule::Values));
        }
        if caps.links == manifest.links.is_empty() {
            return Err(PackageError::Manifest(Rule::Links));
        }
        if caps.opens == manifest.opens.is_empty() {
            return Err(PackageError::Manifest(Rule::Opens));
        }
        if !content::check_kinds(&caps.content, &files.content) {
            return Err(PackageError::ContentKinds);
        }
        if !(files.content.iter()).all(|c| content::check_values(&c.json, &manifest.values)) {
            return Err(PackageError::ContentValue);
        }
        let package = Package {
            sha256,
            bytes: bytes.to_vec(),
            signer,
            own,
            own_name,
            files,
            manifest,
        };
        if package.member(Member::Wasm).is_none()
            && !package.manifest.capabilities.is_content_only()
        {
            return Err(PackageError::MissingFile);
        }
        // Without code nobody reads a switch.
        if package.member(Member::Wasm).is_none() && !package.manifest.settings.is_empty() {
            return Err(PackageError::Manifest(Rule::Settings));
        }
        Ok(package)
    }

    /// A package nobody signed, for tests that need more packages than there are signed
    /// fixtures; `key_id` is whose it is said to be. In no build of the app: the feature is asked for by dev-dependencies only.
    #[cfg(any(test, feature = "test-packages"))]
    pub fn unsigned(bytes: &[u8], key_id: KeyId) -> Result<Package, PackageError> {
        Package::open(bytes, sha256(bytes), Signer::StarOrg { key_id })
    }
}

/// The label and help of a private plugin's option stand in quotes in the review, as a link's label
/// does: the same signs.
fn plain_words(f: &SettingField) -> bool {
    let plain = |s: &str| plain_label(s) && clean(s, s.len()) == s;
    plain(&f.label) && f.help.as_deref().is_none_or(plain)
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
    let (signed, signer) = verify_signature(bytes, signature, keys)?;
    if signed != expected.version {
        return Err(PackageError::SignedVersionDiffersFromIndex);
    }
    let package = Package::open(bytes, sha256, signer)?;
    if package.version() != signed {
        return Err(PackageError::SignedVersionDiffersFromManifest);
    }
    if *package.id() != expected.id {
        return Err(PackageError::WrongId);
    }
    if package.version() < expected.minimum {
        return Err(PackageError::LowerVersion);
    }
    Ok(package)
}

/// [`read_package`] with the slot's keys, then what the slot allows: its stub is the ceiling
/// (section 13, "capabilities within the ceiling"; [`within_ceiling`]), and its cap of the code.
/// The check before every install or update from the index.
pub fn read_package_within(
    bytes: &[u8],
    signature: &[u8],
    expected: &Expected,
    slot: &Slot,
) -> Result<Package, PackageError> {
    let package = read_package(bytes, signature, expected, &slot.keys)?;
    slot.check(&package)?;
    Ok(package)
}

/// A package from a file, without an index row. The slot is the one whose key signed it (no key
/// is in two rows), and the package must be for that slot's id. The version floor, the signed
/// minimum and the official list are the review's to check.
pub fn read_file_package(
    bytes: &[u8],
    signature: &[u8],
    slots: &[Slot],
) -> Result<Package, PackageError> {
    if bytes.len() as u64 > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    let mut verified = Err(PackageError::UnknownKey);
    for slot in slots {
        match verify_signature(bytes, signature, &slot.keys) {
            Ok((version, signer)) => {
                verified = Ok((slot, version, signer));
                break;
            }
            Err(PackageError::UnknownKey) => {}
            Err(e) => verified = Err(e),
        }
    }
    let (slot, signed, signer) = verified?;
    let package = Package::open(bytes, sha256(bytes), signer)?;
    if package.version() != signed {
        return Err(PackageError::SignedVersionDiffersFromManifest);
    }
    if package.id() != slot.id() {
        return Err(if slots.iter().any(|s| s.id() == package.id()) {
            PackageError::UnknownKey
        } else {
            PackageError::NoSlot
        });
    }
    slot.check(&package)?;
    Ok(package)
}

/// A package from a file that a key of the user's signed (section 22.15): the same checks, then
/// the compiled maximum of a private plugin and `max_wasm` in place of a slot's ceiling. Which
/// slot it goes to is not known yet ([`Package::in_slot`]); whether its id may be one of a
/// private plugin is the key list's to say.
pub fn read_private_package(
    bytes: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
    limits: &PrivateLimits,
) -> Result<Package, PackageError> {
    if bytes.len() as u64 > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    let (signed, signer) = verify_signature(bytes, signature, keys)?;
    if !signer.is_private() {
        return Err(PackageError::UnknownKey);
    }
    let package = Package::open(bytes, sha256(bytes), signer)?;
    if package.version() != signed {
        return Err(PackageError::SignedVersionDiffersFromManifest);
    }
    limits.check(&package)?;
    Ok(package)
}

/// What is the same for every private plugin.
#[derive(Clone, Copy)]
pub struct PrivateLimits {
    /// The largest `plugin.wasm`, in bytes.
    pub max_wasm: u64,
    /// Is it a host anybody can have a place on ([`within_private_maximum`])?
    pub shared_host: fn(&str) -> bool,
}

impl PrivateLimits {
    /// At install, and at every start.
    pub fn check(&self, package: &Package) -> Result<(), PackageError> {
        within_private_maximum(&package.manifest, self.shared_host)
            .map_err(PackageError::Ceiling)?;
        names_its_sign_in(&package.manifest).map_err(PackageError::Ceiling)?;
        let code = package.member(Member::Wasm).map_or(0, <[u8]>::len);
        if code as u64 > self.max_wasm {
            return Err(PackageError::CodeTooBig);
        }
        Ok(())
    }
}

/// Opens a package already installed (its hash was checked against `installed.toml` by the
/// caller): the zip and manifest checks again, no signature (it was checked at install, by
/// `signer`).
pub(crate) fn reread_installed(bytes: &[u8], signer: Signer) -> Result<Package, PackageError> {
    Package::open(bytes, sha256(bytes), signer)
}

/// The app version a package asks for, read when the package as a whole does not read: one made for
/// a later app can hold what this one does not know. Looks at nothing else; say nothing about a
/// package whose signature was not checked.
pub(crate) fn wanted_app(bytes: &[u8]) -> Option<Version> {
    #[derive(serde::Deserialize)]
    struct Wants {
        plugin: Table,
    }
    #[derive(serde::Deserialize)]
    struct Table {
        min_app: String,
    }
    if bytes.len() as u64 > MAX_PACKED {
        return None;
    }
    let mut zip = open_zip(bytes, 1024).ok()?;
    let mut entry = zip.by_name("plugin.toml").ok()?;
    let cap = Member::Manifest.max_size();
    let text = read_entry(&mut entry, cap).ok()?;
    if text.len() as u64 > cap {
        return None;
    }
    let wants: Wants = toml::from_str(std::str::from_utf8(&text).ok()?).ok()?;
    Version::parse(&wants.plugin.min_app).ok()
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
/// Returns the signed version and whose key it was.
pub fn verify_signature(
    bytes: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
) -> Result<(Version, Signer), PackageError> {
    let (sig, key_id) = verify_minisign(bytes, signature, keys)?;
    let version = signed_version(sig.trusted_comment())?;
    Ok((version, keys.signer(key_id)))
}

/// The minisign part of [`verify_signature`]: base64-decode, `Signature::decode`,
/// `verify(data, &sig, false)` by one of the plugin keys. Returns the verified signature, whose
/// trusted comment is then trusted, and that key's id. Also checks a signed statement (`statement.rs`).
pub(crate) fn verify_minisign(
    bytes: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
) -> Result<(minisign_verify::Signature, KeyId), PackageError> {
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
    let mut verified = None;
    for (key, id) in &keys.keys {
        match key.verify(bytes, &sig, false) {
            Ok(()) => {
                verified = Some(*id);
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
    Ok((sig, verified.ok_or(outcome)?))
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

/// Opens a zip of at most `max_entries` entries whose directory is the one the checks here saw.
pub(crate) fn open_zip(
    bytes: &[u8],
    max_entries: usize,
) -> Result<zip::ZipArchive<Cursor<&[u8]>>, PackageError> {
    // The end of central directory record, read here: one that ends the file exactly, single
    // disk, no zip64, its central directory right before it.
    let eocd = find_eocd(bytes).ok_or(PackageError::NotAZip)?;
    if usize::from(eocd.records) > max_entries {
        return Err(PackageError::TooManyFiles);
    }
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::NotAZip)?;
    // Every rule binds the archive the zip reader really reads, not only the record found
    // above: the reader can choose another record (one appended inside the comment, or an
    // earlier one when the last is broken). It keeps one entry per name, and counts the raw
    // central directory records of the record it used.
    if zip.has_duplicate_names() {
        return Err(PackageError::DuplicateFile);
    }
    if zip.len() > max_entries {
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
    Ok(zip)
}

/// The rules for one entry, whatever it is: its name, no link, not encrypted, stored or
/// deflated. Returns the name.
pub(crate) fn check_entry(
    entry: &zip::read::ZipFile<'_, Cursor<&[u8]>>,
) -> Result<String, PackageError> {
    let name = std::str::from_utf8(entry.name_raw()).map_err(|_| PackageError::ZipSlip)?;
    check_path(name)?;
    if entry.is_symlink() {
        return Err(PackageError::Symlink);
    }
    let plain = matches!(
        entry.compression(),
        zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
    );
    if entry.encrypted() || !plain {
        return Err(PackageError::UnsupportedEntry);
    }
    Ok(name.to_string())
}

/// Reads an entry up to one byte past `cap`, whatever size the zip states.
pub(crate) fn read_entry(
    entry: &mut zip::read::ZipFile<'_, Cursor<&[u8]>>,
    cap: u64,
) -> Result<Vec<u8>, PackageError> {
    let mut body = Vec::new();
    entry
        .take(cap + 1)
        .read_to_end(&mut body)
        .map_err(|_| PackageError::BrokenEntry)?;
    Ok(body)
}

/// The zip checks: entry count, names, links, nested archives, encryption and compression,
/// each file's cap and the total unpacked cap (counted while inflating).
pub(crate) fn read_archive(bytes: &[u8]) -> Result<Files, PackageError> {
    if bytes.len() as u64 > MAX_PACKED {
        return Err(PackageError::TooBigPacked);
    }
    let mut zip = open_zip(bytes, MAX_FILES)?;
    let mut files = Files::default();
    let mut folders: Vec<String> = Vec::new();
    let mut total: u64 = 0;
    let mut documents: u64 = 0;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| PackageError::NotAZip)?;
        let name = check_entry(&entry)?;
        if entry.is_dir() && (name == ASSETS_DIR || content::is_folder(&name)) {
            if folders.contains(&name) {
                return Err(PackageError::DuplicateFile);
            }
            folders.push(name);
            continue;
        }
        let member = Member::from_path(&name);
        let document = content::from_path(&name);
        if member.is_none() && document.is_none() {
            return Err(if looks_like_archive_name(&name) {
                PackageError::NestedArchive
            } else {
                PackageError::UnknownFile
            });
        }
        if entry.is_dir() {
            return Err(PackageError::UnknownFile);
        }
        let twice = files.members.iter().any(|(m, _)| Some(*m) == member)
            || (files.content.iter()).any(|c| document == Some((c.kind, c.name.as_str())));
        if twice {
            return Err(PackageError::DuplicateFile);
        }
        let cap = member.map_or(content::MAX_DOCUMENT, Member::max_size);
        let body = read_entry(&mut entry, cap)?;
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
        if let Some(member) = member {
            files.members.push((member, body));
        } else if let Some((kind, name)) = document {
            documents = documents.saturating_add(len);
            if files.content.len() == content::MAX_DOCUMENTS
                || documents > content::MAX_DOCUMENTS_SIZE
            {
                return Err(PackageError::BadContent);
            }
            files.content.push(ContentItem::new(kind, name, body)?);
        }
    }
    if Member::ALL
        .into_iter()
        .filter(|m| m.required())
        .any(|m| !files.members.iter().any(|(have, _)| *have == m))
    {
        return Err(PackageError::MissingFile);
    }
    files.members.sort_by_key(|(m, _)| *m);
    files
        .content
        .sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    Ok(files)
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
