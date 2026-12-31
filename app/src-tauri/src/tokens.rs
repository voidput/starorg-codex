//! Where the app's secrets live: the StarOrg Tools sign-in token (addendum §5, one per
//! environment), the user's UEX API token, the telemetry relay's client token and room
//! password or invite (crate::relay), the game's telemetry passphrase when the user turned
//! on "Remember passphrase on this PC" (crate::telemetry_dial::remember), and OBS's WebSocket
//! password when the user ticked "Remember the password on this PC" (crate::overlay::obs), and
//! the access token of each private patch repository, and what a sandboxed plugin signed in with
//! (crate::plugins::sandbox::services::secrets).
//! The OS keyring (Windows Credential Manager,
//! the Secret Service on Linux), or, when there is none, an owner-only file in the app's
//! config folder. Never in `app.json`, `config.toml`, the log or diagnostics, and never
//! returned to the webview.

use crate::contract::types::{StarOrgEnv, TokenStoreKind};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Keyring service name; the entry's user is `starorg-tools-<environment>` or `uex`.
pub const SERVICE: &str = "starorg-codex";

/// Which secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// The StarOrg Tools token of an environment.
    StarOrg(StarOrgEnv),
    /// The UEX API token (Settings -> Online and privacy -> "Download UEX market prices").
    Uex,
    /// The Dumper's Repo sync key (Settings -> Online and privacy -> "Upload blueprints to
    /// Dumper's Repo").
    Dumpers,
    /// The telemetry relay's client token, with the relay it belongs to (crate::relay).
    RelayToken,
    /// The way into the relay room: its password or an invite code, with the relay and room
    /// it belongs to (crate::relay).
    RelayDoor,
    /// The game's telemetry passphrases the user chose to remember, per channel (opt-in;
    /// crate::telemetry_dial::remember).
    TelemetryPassphrase,
    /// LAN view's master secret (32 random bytes, hex): every paired device's key is derived
    /// from it (crate::lan::devices). "Remove all" replaces it.
    LanMaster,
    /// The password of OBS's WebSocket server, when the user ticked "Remember the password on
    /// this PC" on the stream overlay's Add to OBS (opt-in; crate::overlay::obs).
    ObsWebSocket,
    /// What `<data>/plugins/private.toml` is checked with (crate::plugins::sandbox::private): in
    /// the keyring only, never in a file.
    PrivatePluginKeys,
    /// The access token of one private patch repository ([`Slot::patch_repo`]).
    PatchRepo(u128),
    /// What the app keeps of a sandboxed plugin's sign-in ([`plugin_secret`]). A plugin that signs
    /// in at a host it names has it in the keyring only, never in a file; the relay's plugin, whose
    /// sign-in is the app's own as before, also in a file where there is no keyring, except on
    /// Windows.
    PluginSecret(u128),
}

/// The [`Slot::PluginSecret`] of a plugin's row, a secret's name and what it is for (a host, an
/// address and a room): 128 bits of their SHA-256, so the entry's name says nothing of them.
#[cfg(feature = "sandbox")]
pub(crate) fn plugin_secret(parts: &[&str]) -> u128 {
    // No part has a line break, so no two lists of parts read the same.
    let hash = starorg_core::fsutil::sha256_hex(parts.join("\n").as_bytes());
    u128::from_str_radix(&hash[..32], 16).expect("32 hex digits")
}

/// Deletes an entry that is in the keyring only. An error: it may still be there.
#[cfg(feature = "sandbox")]
pub(crate) fn delete_from_keyring(k: &dyn Keyring, slot: Slot) -> Result<(), String> {
    keyring_gone(k.delete(slot), || k.get(slot), |e| k.absent(e))
}

impl From<StarOrgEnv> for Slot {
    fn from(e: StarOrgEnv) -> Self {
        Self::StarOrg(e)
    }
}

impl Slot {
    /// The slot of the patch repository `key` (`<owner>/<name>`): 128 bits of the key's
    /// SHA-256, as its store folder, so no text of an address becomes a file name.
    pub fn patch_repo(key: &str) -> Self {
        let hash = starorg_core::fsutil::sha256_hex(key.as_bytes());
        Self::PatchRepo(u128::from_str_radix(&hash[..32], 16).expect("32 hex digits"))
    }

    /// File name stem: `production`, `dev`, `uex`.
    fn name(self) -> Cow<'static, str> {
        let fixed = match self {
            Self::PatchRepo(id) => return format!("patch-repo-{id:032x}").into(),
            Self::PluginSecret(id) => return format!("plugin-secret-{id:032x}").into(),
            Self::StarOrg(StarOrgEnv::Production) => "production",
            Self::StarOrg(StarOrgEnv::Dev) => "dev",
            Self::Uex => "uex",
            Self::Dumpers => "dumpers-repo",
            Self::RelayToken => "relay",
            Self::RelayDoor => "relay-room",
            Self::TelemetryPassphrase => "telemetry-passphrase",
            Self::LanMaster => "lan-master",
            Self::ObsWebSocket => "obs-websocket",
            Self::PrivatePluginKeys => "private-plugin-keys",
        };
        fixed.into()
    }

    /// A value read back exactly as stored, never trimmed (a password may start or end with a
    /// space). The other slots hold tokens and keys, trimmed on read as before.
    fn exact(self) -> bool {
        matches!(self, Self::ObsWebSocket)
    }

    fn keyring_user(self) -> String {
        match self {
            Self::StarOrg(_) => format!("starorg-tools-{}", self.name()),
            Self::Uex => "uex".into(),
            Self::Dumpers => "dumpers-repo".into(),
            Self::RelayToken => "relay-token".into(),
            Self::RelayDoor => "relay-room".into(),
            Self::TelemetryPassphrase => "telemetry-passphrase".into(),
            Self::LanMaster => "lan-master".into(),
            Self::ObsWebSocket => "obs-websocket".into(),
            Self::PrivatePluginKeys => "private-plugin-keys".into(),
            Self::PatchRepo(_) | Self::PluginSecret(_) => self.name().into_owned(),
        }
    }

    /// Never written to a file on Windows, where a folder's rights are the user's to change.
    fn keyring_only_on_windows(self) -> bool {
        matches!(self, Self::PatchRepo(_) | Self::PluginSecret(_))
    }
}

pub trait TokenStore: Send + Sync {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String>;
    /// Returns where it was put.
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String>;
    /// Gone from every place it could be. Else where it may still be, and why.
    fn delete(&self, slot: Slot) -> Result<(), DeleteError>;
}

/// Where a failed [`TokenStore::delete`] may have left the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptIn {
    /// The OS keyring.
    Keyring,
    /// The owner-only file in the app's config folder.
    AppFolder,
    /// Both.
    KeyringAndAppFolder,
    /// A store that does not say (tests, the browser mock): either.
    Unknown,
}

impl KeptIn {
    /// The place as the user is told it: `the keyring`, `the app folder`, ...
    pub fn place(self) -> &'static str {
        match self {
            Self::Keyring => "the keyring",
            Self::AppFolder => "the app folder",
            Self::KeyringAndAppFolder => "the keyring and the app folder",
            Self::Unknown => "the keyring or the app folder",
        }
    }
}

impl std::fmt::Display for KeptIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.place())
    }
}

/// A failed [`TokenStore::delete`]: where the secret may still be ([`KeptIn`], typed, never
/// read back from the text) and what failed (`why`, never a secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteError {
    pub kept_in: KeptIn,
    pub why: String,
}

impl DeleteError {
    pub fn new(kept_in: KeptIn, why: impl Into<String>) -> Self {
        Self {
            kept_in,
            why: why.into(),
        }
    }
}

impl std::fmt::Display for DeleteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

/// A store that does not say where it failed: [`KeptIn::Unknown`].
impl From<String> for DeleteError {
    fn from(why: String) -> Self {
        Self::new(KeptIn::Unknown, why)
    }
}

impl From<&str> for DeleteError {
    fn from(why: &str) -> Self {
        Self::new(KeptIn::Unknown, why)
    }
}

/// Owner-only files `<dir>/<slot>.token` (0600 in a 0700 folder on Unix; on Windows the
/// per-user app folder's ACL).
pub struct FileStore {
    dir: PathBuf,
}

impl FileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn path(&self, slot: Slot) -> PathBuf {
        self.dir.join(format!("{}.token", slot.name()))
    }
}

#[cfg(unix)]
pub(crate) fn write_private(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

#[cfg(not(unix))]
pub(crate) fn write_private(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    starorg_core::fsutil::write_atomic(path, bytes)
}

impl TokenStore for FileStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        match std::fs::read_to_string(self.path(slot)) {
            // A password is kept exactly as typed (spaces are part of it); the tokens and keys
            // of the other slots are trimmed, as always.
            Ok(t) if slot.exact() && !t.is_empty() => Ok(Some((t, TokenStoreKind::File))),
            Ok(t) if !slot.exact() && !t.trim().is_empty() => {
                Ok(Some((t.trim().to_string(), TokenStoreKind::File)))
            }
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("token file: {e}")),
        }
    }

    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        write_private(&self.dir, &self.path(slot), token.as_bytes())
            .map_err(|e| format!("token file: {e}"))?;
        Ok(TokenStoreKind::File)
    }

    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        match std::fs::remove_file(self.path(slot)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(DeleteError::new(
                KeptIn::AppFolder,
                format!("token file: {e}"),
            )),
        }
    }
}

/// The OS keyring as [`KeyringOrFile`] uses it: one entry per slot ([`SERVICE`],
/// [`Slot::keyring_user`]). [`OsKeyring`] in the app; tests a stand-in.
pub trait Keyring: Send + Sync {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error>;
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error>;
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error>;
    /// Whether `err` says there is no keyring service on this system at all (nothing could
    /// ever have been stored there), as opposed to one that refused or failed.
    fn absent(&self, err: &keyring::Error) -> bool;
}

/// The keyring of the `keyring` crate: Windows Credential Manager, the Secret Service on
/// Linux (over libdbus, `dbus-secret-service`).
pub struct OsKeyring;

impl OsKeyring {
    fn entry(slot: Slot) -> Result<keyring::Entry, keyring::Error> {
        keyring::Entry::new(SERVICE, &slot.keyring_user())
    }
}

impl Keyring for OsKeyring {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        Self::entry(slot)?.get_password()
    }

    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        Self::entry(slot)?.set_password(secret)
    }

    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        match Self::entry(slot) {
            Ok(e) => e.delete_credential(),
            // No entry can be made for the slot: `set` could never have put it there.
            Err(_) => Ok(()),
        }
    }

    fn absent(&self, err: &keyring::Error) -> bool {
        no_keyring_service(err)
    }
}

/// The D-Bus error a bus answers when nobody owns a name and nothing can be started for it.
#[cfg(target_os = "linux")]
const SERVICE_UNKNOWN: &str = "org.freedesktop.DBus.Error.ServiceUnknown";

/// Whether `err`, from the `keyring` crate, says this system has no keyring service.
///
/// Linux (keyring 3.6.3 with `sync-secret-service`, over `dbus-secret-service` 4.1 and the
/// `dbus` crate): every D-Bus failure, the connection included, is a `PlatformFailure`
/// wrapping `dbus_secret_service::Error::Dbus(dbus::Error)`; a locked item or a dismissed
/// unlock prompt is a `NoStorageAccess`, a hung or failing daemon a `PlatformFailure` with its
/// own D-Bus name (`NoReply`, `Spawn.*` for one that cannot start, ...). No keyring service:
/// the bus answered `ServiceUnknown` for the Secret Service (no daemon runs and none can be
/// started), or there is no session bus at all (checked with a connection of our own; the
/// error names of a failed connection are too varied to read).
///
/// Windows (`windows-native`): Credential Manager is part of the system; its failures are a
/// refusal or an error, never "absent" (`ERROR_NO_SUCH_LOGON_SESSION`, a logon session without
/// a credential store, is a `NoStorageAccess`: the user's vault, and a token in it, may still
/// be there for another session). Other systems use the `keyring` crate's in-memory mock,
/// which never fails.
fn no_keyring_service(err: &keyring::Error) -> bool {
    #[cfg(target_os = "linux")]
    {
        matches!(err, keyring::Error::PlatformFailure(_))
            && (dbus_error_name(err) == Some(SERVICE_UNKNOWN) || !session_bus())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = err;
        false
    }
}

/// The name of the first `dbus::Error` in `err`'s source chain.
#[cfg(target_os = "linux")]
fn dbus_error_name<'a>(err: &'a (dyn std::error::Error + 'static)) -> Option<&'a str> {
    let mut cur: Option<&'a (dyn std::error::Error + 'static)> = Some(err);
    while let Some(e) = cur {
        if let Some(d) = e.downcast_ref::<dbus::Error>() {
            return d.name();
        }
        cur = e.source();
    }
    None
}

/// A session bus can be reached now.
#[cfg(target_os = "linux")]
fn session_bus() -> bool {
    dbus::blocking::Connection::new_session().is_ok()
}

/// The OS keyring first, the file when the keyring cannot be used.
pub struct KeyringOrFile {
    keyring: std::sync::Arc<dyn Keyring>,
    file: FileStore,
    /// Windows: the fallback file gets no owner-only access list there, so a patch repo's
    /// token is never written to it (other slots keep the fallback, as before).
    windows: bool,
}

impl KeyringOrFile {
    pub fn new(file_dir: impl Into<PathBuf>) -> Self {
        Self::with_keyring(file_dir, std::sync::Arc::new(OsKeyring))
    }

    /// Over another keyring (tests: a stand-in that refuses, or is not there).
    pub fn with_keyring(
        file_dir: impl Into<PathBuf>,
        keyring: std::sync::Arc<dyn Keyring>,
    ) -> Self {
        Self {
            keyring,
            file: FileStore::new(file_dir),
            windows: cfg!(windows),
        }
    }

    /// Behave as on Windows or not (tests of the Windows rule on any system).
    #[cfg(test)]
    pub(crate) fn acting_as_windows(mut self, windows: bool) -> Self {
        self.windows = windows;
        self
    }

    /// The owner-only file copy of `slot` (tests).
    pub fn file_path(&self, slot: Slot) -> PathBuf {
        self.file.path(slot)
    }
}

impl TokenStore for KeyringOrFile {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        if let Ok(t) = self.keyring.get(slot)
            && !t.is_empty()
        {
            return Ok(Some((t, TokenStoreKind::Keyring)));
        }
        self.file.get(slot)
    }

    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        if self.keyring.set(slot, token).is_ok()
            // Some Secret Service setups accept a write and lose it; read it back.
            && self.keyring.get(slot).is_ok_and(|t| t == token)
        {
            let _ = self.file.delete(slot);
            return Ok(TokenStoreKind::Keyring);
        }
        // The keyring did not take it. An older entry there is read before the file (`get`)
        // and would win over this value: it goes first, and a keyring that still serves one
        // after that is an error (nothing written), never a "saved" over a value that comes
        // back at the next read.
        let _ = self.keyring.delete(slot);
        if self.keyring.get(slot).is_ok_and(|t| !t.is_empty()) {
            return Err(
                "keyring: it would not take the new value nor remove the older one \
                        it holds; nothing was changed"
                    .into(),
            );
        }
        if self.windows && slot.keyring_only_on_windows() {
            return Err(
                "Windows Credential Manager did not take the access token, and on Windows it \
                 is not written to a file instead; nothing was saved"
                    .into(),
            );
        }
        self.file.set(slot, token)
    }

    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        let k = &self.keyring;
        delete_everywhere(
            || keyring_gone(k.delete(slot), || k.get(slot), |e| k.absent(e)),
            &self.file,
            slot,
        )
    }
}

/// The delete of [`KeyringOrFile`]: the keyring entry (`keyring`), then the file, always both.
/// A keyring that keeps the entry never leaves a fallback copy in the file behind. Every place
/// that failed is named in the error, as [`KeptIn`] (from which delete failed, never from its
/// text) and in its text (`keyring: ...`, `token file: ...`).
fn delete_everywhere(
    keyring: impl FnOnce() -> Result<(), String>,
    file: &FileStore,
    slot: Slot,
) -> Result<(), DeleteError> {
    let keyring = keyring();
    let file = file.delete(slot);
    match (keyring, file) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(k), Ok(())) => Err(DeleteError::new(KeptIn::Keyring, k)),
        (Ok(()), Err(f)) => Err(DeleteError::new(KeptIn::AppFolder, f.why)),
        (Err(k), Err(f)) => Err(DeleteError::new(
            KeptIn::KeyringAndAppFolder,
            format!("{k}; {}", f.why),
        )),
    }
}

/// Whether a keyring entry is gone after `deleted`, the answer of its delete. Only a delete
/// that worked or found nothing says so. A keyring that refused access (a locked item whose
/// unlock prompt was dismissed) still holds it: an error, never "signed out" over a token that
/// comes back at the next read. Any other failure is checked with one read (`probe`): "no
/// entry" proves it gone, and so does a system with no keyring service at all (`absent` for
/// both answers: nothing could ever have been stored there, the file copy is all there was).
/// A read that fails otherwise (a keyring daemon there but not answering now) proves nothing:
/// the entry may be back when the daemon is, so it is an error as well.
fn keyring_gone(
    deleted: Result<(), keyring::Error>,
    probe: impl FnOnce() -> Result<String, keyring::Error>,
    absent: impl Fn(&keyring::Error) -> bool,
) -> Result<(), String> {
    match deleted {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err @ keyring::Error::NoStorageAccess(_)) => Err(format!("keyring: {err}")),
        Err(err) => match probe() {
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(read) if absent(&err) && absent(&read) => Ok(()),
            Ok(_) | Err(_) => Err(format!("keyring: {err}")),
        },
    }
}

/// In memory (tests, and the browser mock).
#[derive(Default)]
pub struct MemoryStore(Mutex<Vec<(Slot, String)>>);

impl TokenStore for MemoryStore {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|(e, _)| *e == slot)
            .map(|(_, t)| (t.clone(), TokenStoreKind::Keyring)))
    }

    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        let mut v = self.0.lock().unwrap_or_else(|p| p.into_inner());
        v.retain(|(e, _)| *e != slot);
        v.push((slot, token.to_string()));
        Ok(TokenStoreKind::Keyring)
    }

    fn delete(&self, slot: Slot) -> Result<(), DeleteError> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|(e, _)| *e != slot);
        Ok(())
    }
}

/// A keyring stand-in: `there: false` is a system without a keyring service (every call
/// fails the way no Secret Service on the bus does); `refuse` a keyring that holds its
/// entries and refuses their delete (a locked item, a dismissed prompt). Writes are taken
/// unless [`StandIn::writes`] says otherwise.
#[cfg(test)]
pub(crate) struct StandIn {
    there: bool,
    refuse: bool,
    writes: Mutex<Writes>,
    kept: Mutex<Vec<(String, String)>>,
}

/// What a [`StandIn`] does with a write.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writes {
    Take,
    /// Refused (a locked collection).
    Refuse,
    /// Answered "done" and lost (some Secret Service setups).
    Drop,
}

#[cfg(test)]
impl StandIn {
    pub(crate) fn new(there: bool, refuse: bool) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            there,
            refuse,
            writes: Mutex::new(Writes::Take),
            kept: Mutex::default(),
        })
    }

    /// From now on, writes do `w`.
    pub(crate) fn writes(&self, w: Writes) {
        *self.writes.lock().unwrap_or_else(|p| p.into_inner()) = w;
    }

    fn no_service() -> keyring::Error {
        keyring::Error::PlatformFailure("no secret service (synthetic)".into())
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Vec<(String, String)>> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[cfg(test)]
impl Keyring for StandIn {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        if !self.there {
            return Err(Self::no_service());
        }
        let user = slot.keyring_user();
        self.kept()
            .iter()
            .find(|(u, _)| *u == user)
            .map(|(_, v)| v.clone())
            .ok_or(keyring::Error::NoEntry)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        if !self.there {
            return Err(Self::no_service());
        }
        match *self.writes.lock().unwrap_or_else(|p| p.into_inner()) {
            Writes::Take => {}
            Writes::Refuse => {
                return Err(keyring::Error::NoStorageAccess(
                    "the collection is locked (synthetic)".into(),
                ));
            }
            Writes::Drop => return Ok(()),
        }
        let user = slot.keyring_user();
        let mut kept = self.kept();
        kept.retain(|(u, _)| *u != user);
        kept.push((user, secret.to_string()));
        Ok(())
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        if !self.there {
            return Err(Self::no_service());
        }
        if self.refuse {
            return Err(keyring::Error::NoStorageAccess(
                "the item is locked (synthetic)".into(),
            ));
        }
        let user = slot.keyring_user();
        self.kept().retain(|(u, _)| *u != user);
        Ok(())
    }
    fn absent(&self, err: &keyring::Error) -> bool {
        !self.there && matches!(err, keyring::Error::PlatformFailure(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV: Slot = Slot::StarOrg(StarOrgEnv::Dev);
    const PROD: Slot = Slot::StarOrg(StarOrgEnv::Production);

    #[test]
    fn file_store_is_per_environment_and_owner_only() {
        let t = tempfile::tempdir().unwrap();
        let s = FileStore::new(t.path().join("starorg-tokens"));
        assert_eq!(s.get(DEV).unwrap(), None);
        let secret = format!("value-{}", std::process::id());
        assert_eq!(s.set(DEV, &secret).unwrap(), TokenStoreKind::File);
        assert_eq!(
            s.get(DEV).unwrap(),
            Some((secret.clone(), TokenStoreKind::File))
        );
        assert_eq!(s.get(PROD).unwrap(), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&s.path(DEV)), 0o600);
            assert_eq!(mode(&t.path().join("starorg-tokens")), 0o700);
        }
        s.delete(DEV).unwrap();
        s.delete(DEV).unwrap();
        assert_eq!(s.get(DEV).unwrap(), None);
    }

    #[test]
    fn memory_store_replaces_per_environment() {
        let s = MemoryStore::default();
        s.set(PROD, "a").unwrap();
        s.set(PROD, "b").unwrap();
        s.set(DEV, "c").unwrap();
        assert_eq!(s.get(PROD).unwrap().unwrap().0, "b");
        s.delete(PROD).unwrap();
        assert!(s.get(PROD).unwrap().is_none());
        assert!(s.get(DEV).unwrap().is_some());
    }

    #[test]
    fn the_uex_token_has_its_own_file_and_keyring_entry() {
        let t = tempfile::tempdir().unwrap();
        let s = FileStore::new(t.path());
        assert_eq!(s.path(Slot::Uex), t.path().join("uex.token"));
        assert_eq!(Slot::Uex.keyring_user(), "uex");
        assert_eq!(DEV.keyring_user(), "starorg-tools-dev");
        s.set(Slot::Uex, "u").unwrap();
        s.set(PROD, "p").unwrap();
        s.delete(Slot::Uex).unwrap();
        assert_eq!(s.get(Slot::Uex).unwrap(), None);
        assert_eq!(s.get(PROD).unwrap().unwrap().0, "p");
    }

    #[test]
    fn each_patch_repo_has_its_own_file_and_keyring_entry() {
        let (a, b) = (Slot::patch_repo("a-b/c"), Slot::patch_repo("a/b-c"));
        assert_ne!(a, b);
        assert_ne!(a.keyring_user(), b.keyring_user());
        assert!(a.keyring_user().starts_with("patch-repo-"));
        assert_eq!(a.name().len(), "patch-repo-".len() + 32);
        let d = tempfile::tempdir().unwrap();
        let s = FileStore::new(d.path());
        s.set(a, "one").unwrap();
        s.set(b, "two").unwrap();
        s.delete(a).unwrap();
        assert_eq!(s.get(a).unwrap(), None);
        assert_eq!(s.get(b).unwrap().unwrap().0, "two");
    }

    #[cfg(feature = "sandbox")]
    #[test]
    fn a_plugin_secrets_entry_names_neither_plugin_nor_host() {
        let of = |slot, host| Slot::PluginSecret(plugin_secret(&[slot, "token", host]));
        let a = of("tools.starorg.one", "api.example.org");
        assert_ne!(a, of("tools.starorg.two", "api.example.org"));
        assert_ne!(a, of("tools.starorg.one", "other.example.org"));
        let user = a.keyring_user();
        assert!(user.starts_with("plugin-secret-") && !user.contains("example"));
        assert_eq!(user.len(), "plugin-secret-".len() + 32);
        // The same on every PC and in every version, or a kept sign-in is lost.
        assert_eq!(a, of("tools.starorg.one", "api.example.org"));
    }

    #[test]
    fn a_keyring_delete_counts_as_done_only_when_the_entry_is_gone() {
        use keyring::Error as K;
        let platform = || K::PlatformFailure("D-Bus: no reply".into());
        let locked = || K::NoStorageAccess("the item is locked".into());
        let unused = || -> Result<String, K> { panic!("no read needed") };
        let there = |_: &K| false;
        assert!(keyring_gone(Ok(()), unused, there).is_ok());
        assert!(keyring_gone(Err(K::NoEntry), unused, there).is_ok());
        // A locked item whose unlock prompt was dismissed: still there.
        assert!(keyring_gone(Err(locked()), unused, there).is_err());
        // Another failure: one read decides.
        assert!(keyring_gone(Err(platform()), || Ok("kept".into()), there).is_err());
        assert!(keyring_gone(Err(platform()), || Err(locked()), there).is_err());
        assert!(keyring_gone(Err(platform()), || Err(K::NoEntry), there).is_ok());
        // The daemon not answering the delete nor the read: nothing proves it gone (it may be
        // back with the daemon, and the token with it).
        assert!(keyring_gone(Err(platform()), || Err(platform()), there).is_err());
        // No keyring service on this system: nothing was ever stored there.
        let absent = |e: &K| matches!(e, K::PlatformFailure(_));
        assert!(keyring_gone(Err(platform()), || Err(platform()), absent).is_ok());
        // ... but only when both answers say so, and never over a refusal or a value read.
        assert!(keyring_gone(Err(platform()), || Err(locked()), absent).is_err());
        assert!(keyring_gone(Err(platform()), || Ok("kept".into()), absent).is_err());
        assert!(keyring_gone(Err(locked()), unused, |_: &K| true).is_err());
    }

    /// A D-Bus error inside the `keyring` crate's error, the way `dbus-secret-service` wraps it
    /// (its own error, whose source is the `dbus::Error`).
    #[cfg(target_os = "linux")]
    fn wrapped_dbus(name: &str) -> keyring::Error {
        #[derive(Debug)]
        struct Wrap(dbus::Error);
        impl std::fmt::Display for Wrap {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "DBus error: {}", self.0)
            }
        }
        impl std::error::Error for Wrap {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }
        keyring::Error::PlatformFailure(Box::new(Wrap(dbus::Error::new_custom(name, "synthetic"))))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn no_secret_service_on_the_bus_reads_as_no_keyring_service() {
        assert_eq!(
            dbus_error_name(&wrapped_dbus(SERVICE_UNKNOWN)),
            Some(SERVICE_UNKNOWN)
        );
        assert!(no_keyring_service(&wrapped_dbus(SERVICE_UNKNOWN)));
        // A refusal is never "absent", whatever it wraps.
        let locked = keyring::Error::NoStorageAccess(Box::new(dbus::Error::new_custom(
            SERVICE_UNKNOWN,
            "synthetic",
        )));
        assert!(!no_keyring_service(&locked));
        // A daemon there that does not answer: absent only when no session bus can be reached
        // at all (then nothing can hold a keyring entry for this session).
        let hung = wrapped_dbus("org.freedesktop.DBus.Error.NoReply");
        assert_eq!(no_keyring_service(&hung), !session_bus());
    }

    /// Review fix (5): on Windows the file fallback has no owner-only access list, so a
    /// patch repo's token is not written there; the other slots keep their fallback.
    #[test]
    fn on_windows_a_patch_repo_token_never_falls_back_to_the_file() {
        let t = tempfile::tempdir().unwrap();
        let none = StandIn::new(false, false);
        let s = KeyringOrFile::with_keyring(t.path().join("starorg-tokens"), none)
            .acting_as_windows(true);
        let repo = Slot::patch_repo("someorg/their-patches");
        let e = s.set(repo, "github_pat_synthetic").unwrap_err();
        assert!(e.contains("Credential Manager"), "{e}");
        assert!(!e.contains("github_pat_synthetic"));
        assert!(!s.file_path(repo).exists());
        assert_eq!(s.set(Slot::Uex, "synthetic").unwrap(), TokenStoreKind::File);
        // Elsewhere the file fallback (owner-only, 0600) stays for every slot.
        let s = KeyringOrFile::with_keyring(t.path().join("other"), StandIn::new(false, false))
            .acting_as_windows(false);
        assert_eq!(
            s.set(repo, "github_pat_synthetic").unwrap(),
            TokenStoreKind::File
        );
    }

    #[test]
    fn without_a_keyring_service_the_file_copy_is_all_and_its_removal_is_done() {
        let t = tempfile::tempdir().unwrap();
        let none = StandIn::new(false, false);
        let s = KeyringOrFile::with_keyring(t.path().join("starorg-tokens"), none);
        for slot in [PROD, Slot::Uex, Slot::RelayToken] {
            assert_eq!(
                s.set(slot, "synthetic-value").unwrap(),
                TokenStoreKind::File
            );
            assert!(s.file_path(slot).exists());
            s.delete(slot)
                .expect("no keyring service: the file was all there was");
            assert!(!s.file_path(slot).exists());
            assert_eq!(s.get(slot).unwrap(), None);
        }
    }

    #[test]
    fn a_keyring_that_refuses_the_delete_is_an_error_but_the_file_copy_goes() {
        let t = tempfile::tempdir().unwrap();
        let locked = StandIn::new(true, true);
        locked.set(Slot::Uex, "synthetic-kept").unwrap();
        let s = KeyringOrFile::with_keyring(t.path().join("starorg-tokens"), locked);
        FileStore::new(t.path().join("starorg-tokens"))
            .set(Slot::Uex, "synthetic-fallback")
            .unwrap();
        let e = s.delete(Slot::Uex).unwrap_err();
        assert_eq!(e.kept_in, KeptIn::Keyring);
        let e = e.why;
        assert!(e.starts_with("keyring:"), "{e}");
        assert!(
            !e.contains("synthetic-kept") && !e.contains("synthetic-fallback"),
            "a secret in the error"
        );
        assert!(
            !s.file_path(Slot::Uex).exists(),
            "the file copy was left behind"
        );
    }

    #[test]
    fn a_write_the_keyring_will_not_take_never_leaves_an_older_entry_there_to_win() {
        for w in [Writes::Refuse, Writes::Drop] {
            // The keyring lets its older entry go: the file holds the new value, read back.
            let t = tempfile::tempdir().unwrap();
            let k = StandIn::new(true, false);
            let s = KeyringOrFile::with_keyring(t.path().join("tok"), k.clone());
            assert_eq!(
                s.set(Slot::Uex, "synthetic-old").unwrap(),
                TokenStoreKind::Keyring
            );
            k.writes(w);
            assert_eq!(
                s.set(Slot::Uex, "synthetic-new").unwrap(),
                TokenStoreKind::File
            );
            assert_eq!(
                s.get(Slot::Uex).unwrap(),
                Some(("synthetic-new".into(), TokenStoreKind::File)),
                "{w:?}"
            );
            assert!(k.get(Slot::Uex).is_err(), "{w:?}: the older entry stayed");
            // It keeps the older entry too: an error, nothing written, never a secret in it.
            let t = tempfile::tempdir().unwrap();
            let k = StandIn::new(true, true);
            let s = KeyringOrFile::with_keyring(t.path().join("tok"), k.clone());
            s.set(Slot::Uex, "synthetic-old").unwrap();
            k.writes(w);
            let e = s.set(Slot::Uex, "synthetic-new").unwrap_err();
            assert!(e.starts_with("keyring:") && !e.contains("synthetic"), "{e}");
            assert!(!s.file_path(Slot::Uex).exists(), "{w:?}");
            assert_eq!(s.get(Slot::Uex).unwrap().unwrap().0, "synthetic-old");
        }
        // Nothing older there: a refused write goes to the file as before.
        let t = tempfile::tempdir().unwrap();
        let k = StandIn::new(true, true);
        k.writes(Writes::Refuse);
        let s = KeyringOrFile::with_keyring(t.path().join("tok"), k);
        assert_eq!(
            s.set(Slot::Uex, "synthetic-new").unwrap(),
            TokenStoreKind::File
        );
        assert_eq!(s.get(Slot::Uex).unwrap().unwrap().0, "synthetic-new");
    }

    #[test]
    fn a_keyring_that_keeps_the_entry_never_keeps_the_file_copy_too() {
        let t = tempfile::tempdir().unwrap();
        let file = FileStore::new(t.path().join("starorg-tokens"));
        file.set(Slot::RelayToken, "synthetic-fallback").unwrap();
        let r = delete_everywhere(
            || Err("keyring: the item is locked".into()),
            &file,
            Slot::RelayToken,
        );
        assert!(r.is_err(), "the keyring's refusal is reported");
        assert!(
            file.get(Slot::RelayToken).unwrap().is_none(),
            "the file copy was left behind"
        );
        // The file refuses too: both are named.
        std::fs::create_dir_all(file.path(Slot::RelayToken).join("busy")).unwrap();
        let e = delete_everywhere(
            || Err("keyring: the item is locked".into()),
            &file,
            Slot::RelayToken,
        )
        .unwrap_err();
        assert!(
            e.why.contains("keyring:") && e.why.contains("token file:"),
            "a failure dropped: {e}"
        );
        assert_eq!(e.kept_in, KeptIn::KeyringAndAppFolder);
        assert_eq!(e.kept_in.place(), "the keyring and the app folder");
        let e = delete_everywhere(|| Ok(()), &file, Slot::RelayToken).unwrap_err();
        assert_eq!(e.kept_in, KeptIn::AppFolder);
        assert_eq!(e.kept_in.place(), "the app folder");
        std::fs::remove_dir_all(file.path(Slot::RelayToken)).unwrap();
        // The place comes from which delete failed, never from the words of its error: a
        // keyring failure whose text happens to name a token file is the keyring alone.
        let e = delete_everywhere(
            || Err("keyring: the daemon said token file: busy".into()),
            &file,
            Slot::RelayToken,
        )
        .unwrap_err();
        assert_eq!(e.kept_in, KeptIn::Keyring, "{e}");
        assert_eq!(e.kept_in.place(), "the keyring");
        assert_eq!(
            DeleteError::from("refused").kept_in.place(),
            "the keyring or the app folder"
        );
        // Both gone: done.
        file.set(Slot::RelayToken, "synthetic-fallback").unwrap();
        assert!(delete_everywhere(|| Ok(()), &file, Slot::RelayToken).is_ok());
        assert!(file.get(Slot::RelayToken).unwrap().is_none());
    }

    #[test]
    fn the_relay_secrets_have_their_own_files_and_keyring_entries() {
        let t = tempfile::tempdir().unwrap();
        let s = FileStore::new(t.path().join("starorg-tokens"));
        assert_eq!(
            s.path(Slot::RelayToken),
            t.path().join("starorg-tokens").join("relay.token")
        );
        assert_eq!(Slot::RelayToken.keyring_user(), "relay-token");
        assert_eq!(Slot::RelayDoor.keyring_user(), "relay-room");
        assert_eq!(
            Slot::TelemetryPassphrase.keyring_user(),
            "telemetry-passphrase"
        );
        assert_eq!(
            s.path(Slot::TelemetryPassphrase),
            t.path()
                .join("starorg-tokens")
                .join("telemetry-passphrase.token")
        );
        s.set(Slot::RelayToken, "t").unwrap();
        s.set(Slot::RelayDoor, "d").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&s.path(Slot::RelayToken)), 0o600);
            assert_eq!(mode(&s.path(Slot::RelayDoor)), 0o600);
        }
        s.delete(Slot::RelayToken).unwrap();
        assert_eq!(s.get(Slot::RelayToken).unwrap(), None);
        assert_eq!(s.get(Slot::RelayDoor).unwrap().unwrap().0, "d");
    }

    #[test]
    fn the_obs_password_file_keeps_its_spaces_and_the_other_slots_are_trimmed_as_before() {
        let t = tempfile::tempdir().unwrap();
        let s = FileStore::new(t.path().join("starorg-tokens"));
        s.set(Slot::ObsWebSocket, " pass word ").unwrap();
        assert_eq!(
            s.get(Slot::ObsWebSocket)
                .unwrap()
                .map(|(v, _)| v)
                .as_deref(),
            Some(" pass word ")
        );
        std::fs::write(s.path(Slot::Uex), " tok\n").unwrap();
        assert_eq!(
            s.get(Slot::Uex).unwrap().map(|(v, _)| v).as_deref(),
            Some("tok")
        );
        std::fs::write(s.path(Slot::Uex), "  \n").unwrap();
        assert_eq!(s.get(Slot::Uex).unwrap(), None);
    }
}
