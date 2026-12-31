//! `private.toml`: the signing keys the user trusts on this PC, and every private plugin that was
//! ever installed with one (`docs/plans/specs/plugin-sandbox.md` section 22.15).
//!
//! ```text
//! <data>/plugins/private.toml
//!   mac = "<hex>"                 HMAC-SHA-256 of every byte after this line
//!   format = 1
//!   counter = 7                   one more at every write
//!   [[key]]     id, key, label, added
//!   [[plugin]]  slot, own_id, key, key_sha256, floor, floor_sha256, unverified
//! ```
//!
//! What this file says decides whose code runs, so another program that can write the user's
//! files must not be able to add a key to it, or put an older copy back. The key of the MAC and
//! the last counter are in the system's keyring ([`KeySafe`]). A file that does not fit them, or
//! is gone, counts as **no keys**: every private plugin stops, and nothing is written over by
//! itself ([`KeyStore::start_anew`] is the user's answer). Without a keyring there are no private
//! plugins.
//!
//! One `[[plugin]]` row for each private id, kept after an uninstall and after its key is
//! removed: an id belongs to the first key that installed it, and no version below `floor` comes
//! back. The key is its whole public key by hash, as another one can carry the same 64-bit id.
//! `slot` is there while the plugin is installed, or has saved data in that slot. `unverified`:
//! taken over from a list nobody vouches for ([`KeyStore::start_anew`]). Such a row refuses as
//! every other does, but the user can overrule it in the dialog of an install.
//!
//! **A private plugin's own id and the user's label are for the page of the main window and the
//! system dialogs only.** Everything else knows the slot's id. So `Debug` and every error here
//! leave both out.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use starorg_core::fsutil;
use starorg_plugin_api::{PluginId, Version};

use crate::installed::{self, InstalledError, PLUGINS_DIR, ensure_dirs, parse_time, time_text};
use crate::package::{KeyId, PluginKeys, PublicKeyLine, hex, parse_sha256, sha256};
use crate::registry::{BUILT_IN_PREFIX, LEGACY_BUILT_IN_PREFIX};

/// The list, in the plugins folder.
pub const PRIVATE_FILE: &str = "private.toml";
/// The slots private plugins run in. Aliases: they say nothing of what runs there.
pub const PRIVATE_SLOTS: [&str; 2] = ["tools.starorg.private1", "tools.starorg.private2"];
/// Most keys the user can add.
pub const MAX_KEYS: usize = 4;
/// Longest label of a key, in characters.
pub const MAX_LABEL: usize = 40;
/// The file is read only up to this size: some thousand ids.
const MAX_FILE: u64 = 1024 * 1024;
const FORMAT: i64 = 1;
/// How long a read waits for the keyring. A locked one can show a password prompt for as long as
/// the user likes, and the plugin host reads this list on its only thread.
const WAIT: Duration = Duration::from_secs(2);

/// Is `id` one of [`PRIVATE_SLOTS`]?
pub fn is_private_slot(id: &str) -> bool {
    PRIVATE_SLOTS.contains(&id)
}

/// The one keyring entry, and random bytes. The app's: this crate reads no keyring.
pub trait KeySafe: Send + Sync {
    /// `Ok(None)`: there is a keyring and it has no entry. `Err`: there is none, or it is locked.
    fn get(&self) -> Result<Option<String>, SafeError>;
    fn set(&self, text: &str) -> Result<(), SafeError>;
    /// From the system's random source.
    fn random(&self) -> Option<[u8; 32]>;
}

/// The keyring gave no answer. Why is not told: it is the system's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafeError;

/// Why the list says nothing now. No key counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unread {
    #[error("Private plugins need your system's password store (keyring), which does not answer.")]
    NoKeyring,
    #[error("The list of the makers you trust was changed or does not read.")]
    Damaged,
    /// It may be a good one.
    #[error("The list of the makers you trust cannot be opened.")]
    NotOpened,
}

/// Why nothing was changed. The text is for the window and holds no id and no label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PrivateError {
    #[error("{0}")]
    Unread(#[from] Unread),
    #[error("This version of StarOrg Codex takes no plugins from files.")]
    NotTaken,
    #[error(
        "This is not a minisign public key. Paste the line that starts with RW, or the whole .pub file."
    )]
    BadKey,
    #[error("Give the key a name.")]
    NoLabel,
    #[error("This key is already on the list.")]
    KnownKey,
    /// A key id is 64 bits that whoever makes the key can pick.
    #[error("This is another key with the id of a key this PC knows. It was not added.")]
    TwinKey,
    #[error("This is one of StarOrg's own keys. It cannot sign a private plugin.")]
    StarOrgKey,
    #[error("4 keys are the most. Remove one first.")]
    TooManyKeys,
    #[error("This key is not on the list.")]
    NoSuchKey,
    #[error("This plugin's id is reserved for StarOrg's own plugins.")]
    ReservedId,
    #[error("This plugin id belongs to another key on this PC.")]
    OtherKey,
    #[error("A newer version of this plugin was installed before.")]
    LowerVersion,
    #[error(
        "Both places for plugins from a file are in use. Uninstall one, or delete the saved data of a removed one."
    )]
    NoFreeSlot,
    #[error("The list of the makers you trust reads. Nothing was changed.")]
    NotDamaged,
    #[error("The list of the makers you trust could not be written. Nothing was changed.")]
    NotWritten,
}

/// A key the user added.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivateKey {
    pub id: KeyId,
    /// The public key as in the second line of a `.pub` file.
    line: String,
    /// The user's words for it.
    pub label: String,
    /// Unix seconds.
    pub added: u64,
}

impl PrivateKey {
    /// The same key under another name, cleaned like every name; without one it keeps its own.
    pub fn named(self, label: &str) -> PrivateKey {
        PrivateKey {
            label: clean_label(label).unwrap_or(self.label),
            ..self
        }
    }

    /// This key alone, for a package it came with and for reading one outside the app (`docs/private-plugins.md`).
    pub fn reader_key(&self) -> Result<PluginKeys, crate::package::KeyError> {
        PluginKeys::private(&[&self.line])
    }

    /// The SHA-256 of the whole public key: two keys can share an id, not this.
    fn sha256(&self) -> [u8; 32] {
        // A line that does not read never becomes a key.
        sha256(&PublicKeyLine::parse(&self.line).map_or_else(Vec::new, |l| l.key))
    }

    /// The same, in groups of four, for the user to compare.
    pub fn fingerprint(&self) -> String {
        let hex = hex(&self.sha256());
        let groups: Vec<&str> = (0..hex.len() / 4).map(|i| &hex[i * 4..i * 4 + 4]).collect();
        groups.join(" ")
    }
}

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PrivateKey({})", self.id)
    }
}

/// One private id that was ever installed.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivatePlugin {
    /// Where it is installed, or has saved data.
    pub slot: Option<PluginId>,
    /// The id inside its package.
    pub own_id: PluginId,
    /// The first key that installed it, for good, and the hash of the whole of it.
    pub key: KeyId,
    pub key_sha256: [u8; 32],
    /// The highest version ever installed, and its package's SHA-256.
    pub floor: Version,
    pub floor_sha256: [u8; 32],
    /// From a list that did not read: only the user can say whether it is right.
    pub unverified: bool,
}

impl fmt::Debug for PrivatePlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrivatePlugin")
            .field("slot", &self.slot)
            .field("key", &self.key)
            .field("floor", &self.floor)
            .finish_non_exhaustive()
    }
}

/// The contents of `private.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivateList {
    counter: u64,
    keys: Vec<PrivateKey>,
    plugins: Vec<PrivatePlugin>,
}

/// Where a package goes: [`PrivateList::place`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// One of [`PRIVATE_SLOTS`].
    pub slot: &'static str,
    /// Nothing of this id is in the slot now.
    pub new_owner: bool,
    /// Only by overruling an unverified row: [`PrivateList::place_over`].
    pub over: bool,
}

impl PrivateList {
    pub fn keys(&self) -> &[PrivateKey] {
        &self.keys
    }

    /// Did `key` install something here before? Its rows stay when it is removed.
    pub fn has_rows_of(&self, key: &PrivateKey) -> bool {
        let sha256 = key.sha256();
        let same = |p: &PrivatePlugin| p.key == key.id && p.key_sha256 == sha256;
        self.plugins.iter().any(same)
    }

    /// This list with one key more, for a review: nothing is written.
    pub fn with_key(&self, key: &PrivateKey) -> Result<PrivateList, PrivateError> {
        fits(self, key)?;
        let mut list = self.clone();
        list.keys.push(key.clone());
        Ok(list)
    }

    pub fn plugins(&self) -> &[PrivatePlugin] {
        &self.plugins
    }

    pub fn key(&self, id: KeyId) -> Option<&PrivateKey> {
        self.keys.iter().find(|k| k.id == id)
    }

    /// The plugin of a slot, installed or with saved data there.
    pub fn in_slot(&self, slot: &PluginId) -> Option<&PrivatePlugin> {
        self.plugins.iter().find(|p| p.slot.as_ref() == Some(slot))
    }

    /// Is the very key that signed `plugin` on the list, and not another one with its id?
    pub fn has_key_of(&self, plugin: &PrivatePlugin) -> bool {
        let key = self.key(plugin.key);
        key.is_some_and(|k| k.sha256() == plugin.key_sha256)
    }

    fn of(&self, own_id: &PluginId) -> Option<&PrivatePlugin> {
        self.plugins.iter().find(|p| p.own_id == *own_id)
    }

    /// For the package reader. `None`: there is no key.
    pub fn reader_keys(&self) -> Option<PluginKeys> {
        let lines: Vec<&str> = self.keys.iter().map(|k| k.line.as_str()).collect();
        PluginKeys::private(&lines).ok()
    }

    /// The slot for version `version` of `own_id` signed by `key`, or why it is refused: the id is
    /// another key's, the version is below the floor, or both slots are taken. The same version
    /// with other bytes is an update; the review says so. `in_use`: slots with something in them,
    /// whatever this list says of them.
    pub fn place(
        &self,
        own_id: &PluginId,
        key: KeyId,
        version: Version,
        in_use: &[PluginId],
    ) -> Result<Place, PrivateError> {
        self.find_place(own_id, key, version, in_use, false)
    }

    /// The same, but a row that nobody vouches for refuses nothing: `over` says that it would
    /// have. For an install whose dialog says so.
    pub fn place_over(
        &self,
        own_id: &PluginId,
        key: KeyId,
        version: Version,
        in_use: &[PluginId],
    ) -> Result<Place, PrivateError> {
        self.find_place(own_id, key, version, in_use, true)
    }

    fn find_place(
        &self,
        own_id: &PluginId,
        key: KeyId,
        version: Version,
        in_use: &[PluginId],
        overrule: bool,
    ) -> Result<Place, PrivateError> {
        let key = self.key(key).ok_or(PrivateError::NoSuchKey)?;
        let mut row = self.of(own_id);
        let mut over = false;
        if let Some(found) = row {
            let same_key = found.key == key.id && found.key_sha256 == key.sha256();
            let refused = match (same_key, version < found.floor) {
                (false, _) => Some(PrivateError::OtherKey),
                (true, true) => Some(PrivateError::LowerVersion),
                (true, false) => None,
            };
            if let Some(e) = refused {
                if !(overrule && found.unverified) {
                    return Err(e);
                }
                over = true;
            }
            // What another key's plugin saved is not handed over.
            row = row.filter(|_| same_key);
        }
        let slots = || PRIVATE_SLOTS.into_iter();
        let mine = row.and_then(|r| r.slot.as_ref());
        if let Some(slot) = slots().find(|s| mine.is_some_and(|m| m.as_str() == *s)) {
            return Ok(Place {
                slot,
                new_owner: false,
                over,
            });
        }
        let taken = |s: &str| {
            let slots = self.plugins.iter().filter_map(|p| p.slot.as_ref());
            slots.chain(in_use).any(|t| t.as_str() == s)
        };
        let slot = slots().find(|s| !taken(s));
        Ok(Place {
            slot: slot.ok_or(PrivateError::NoFreeSlot)?,
            new_owner: true,
            over,
        })
    }

    /// The bytes under the MAC.
    fn body(&self) -> String {
        // The label is the only text with characters of its own.
        let text = |s: &str| toml::Value::String(s.into()).to_string();
        let mut out = format!("format = {FORMAT}\ncounter = {}\n", self.counter);
        for k in &self.keys {
            out.push_str(&format!(
                "\n[[key]]\nid = \"{}\"\nkey = \"{}\"\nlabel = {}\nadded = \"{}\"\n",
                k.id,
                k.line,
                text(&k.label),
                time_text(k.added),
            ));
        }
        for p in &self.plugins {
            out.push_str("\n[[plugin]]\n");
            if let Some(slot) = &p.slot {
                out.push_str(&format!("slot = \"{slot}\"\n"));
            }
            out.push_str(&format!(
                "own_id = \"{}\"\nkey = \"{}\"\nkey_sha256 = \"{}\"\nfloor = \"{}\"\n\
                 floor_sha256 = \"{}\"\n",
                p.own_id,
                p.key,
                hex(&p.key_sha256),
                p.floor,
                hex(&p.floor_sha256),
            ));
            if p.unverified {
                out.push_str("unverified = true\n");
            }
        }
        out
    }

    /// Unknown keys, repeats and more than the most are refused.
    fn parse(body: &str) -> Option<PrivateList> {
        let doc: toml::Table = body.parse().ok()?;
        only(&doc, &["format", "counter", "key", "plugin"])?;
        (doc.get("format")?.as_integer()? == FORMAT).then_some(())?;
        let mut out = PrivateList {
            counter: u64::try_from(doc.get("counter")?.as_integer()?).ok()?,
            ..PrivateList::default()
        };
        for t in tables(&doc, "key")? {
            only(t, &["id", "key", "label", "added"])?;
            let line = PublicKeyLine::parse(str_of(t, "key")?)?;
            let label = str_of(t, "label")?;
            let key = PrivateKey {
                id: line.id,
                line: line.text,
                label: label.into(),
                added: parse_time(str_of(t, "added")?)?,
            };
            let ok = KeyId::parse(str_of(t, "id")?) == Some(key.id)
                && clean_label(label).as_deref() == Some(label)
                && out.key(key.id).is_none()
                && out.keys.len() < MAX_KEYS;
            ok.then(|| out.keys.push(key))?;
        }
        for t in tables(&doc, "plugin")? {
            let p = plugin_of(t)?;
            let taken = p.slot.as_ref().is_some_and(|s| out.in_slot(s).is_some());
            (!taken && out.of(&p.own_id).is_none()).then(|| out.plugins.push(p))?;
        }
        Some(out)
    }
}

fn plugin_of(t: &toml::Table) -> Option<PrivatePlugin> {
    only(
        t,
        &[
            "slot",
            "own_id",
            "key",
            "key_sha256",
            "floor",
            "floor_sha256",
            "unverified",
        ],
    )?;
    let slot = match t.get("slot") {
        None => None,
        Some(s) => Some(s.as_str().filter(|s| is_private_slot(s))?),
    };
    Some(PrivatePlugin {
        slot: slot.and_then(|s| PluginId::parse(s).ok()),
        own_id: PluginId::parse(str_of(t, "own_id")?).ok()?,
        key: KeyId::parse(str_of(t, "key")?)?,
        floor: Version::parse(str_of(t, "floor")?).ok()?,
        floor_sha256: parse_sha256(str_of(t, "floor_sha256")?)?,
        key_sha256: parse_sha256(str_of(t, "key_sha256")?)?,
        unverified: match t.get("unverified") {
            None => false,
            Some(u) => u.as_bool()?,
        },
    })
}

fn only(t: &toml::Table, keys: &[&str]) -> Option<()> {
    t.keys().all(|k| keys.contains(&k.as_str())).then_some(())
}

fn str_of<'a>(t: &'a toml::Table, key: &str) -> Option<&'a str> {
    t.get(key)?.as_str()
}

fn tables<'a>(doc: &'a toml::Table, key: &str) -> Option<Vec<&'a toml::Table>> {
    match doc.get(key) {
        None => Some(Vec::new()),
        Some(all) => all.as_array()?.iter().map(toml::Value::as_table).collect(),
    }
}

/// The display rule of every shown name; `None`: nothing is left.
fn clean_label(label: &str) -> Option<String> {
    let label = crate::text::clean(label, MAX_LABEL);
    (!label.is_empty()).then_some(label)
}

/// What no private plugin may be or be signed with: this app's own.
#[derive(Clone, Default)]
pub struct Reserved {
    keys: Vec<PublicKeyLine>,
    ids: Vec<PluginId>,
}

impl Reserved {
    /// `keys`: the app updater's and every compiled-in row's, as `.pub` text or its key line.
    /// `ids`: every id in the registry. One that does not read reserves nothing.
    pub fn new<'a>(keys: impl IntoIterator<Item = &'a str>, ids: Vec<PluginId>) -> Reserved {
        let keys = keys.into_iter().filter_map(PublicKeyLine::parse);
        Reserved {
            keys: keys.collect(),
            ids,
        }
    }

    /// The same key, or another one under its id.
    fn has_key(&self, key: &PublicKeyLine) -> bool {
        self.keys.iter().any(|k| k.id == key.id || k.key == key.key)
    }

    fn has_id(&self, id: &PluginId) -> bool {
        let prefixes = [BUILT_IN_PREFIX, LEGACY_BUILT_IN_PREFIX];
        prefixes.iter().any(|p| id.as_str().starts_with(p)) || self.ids.contains(id)
    }
}

/// The keyring's entry: the MAC's key and the counter of the last file written.
#[derive(Clone)]
struct Secret {
    mac: [u8; 32],
    counter: u64,
}

impl Secret {
    fn text(&self) -> String {
        format!("{}:{}", hex(&self.mac), self.counter)
    }

    fn parse(text: &str) -> Option<Secret> {
        let (mac, counter) = text.split_once(':')?;
        Some(Secret {
            mac: parse_sha256(mac)?,
            counter: counter.parse().ok()?,
        })
    }
}

/// What the keyring said, kept for as long as the app runs: nothing else writes that entry.
#[derive(Default)]
enum Safe {
    #[default]
    NotAsked,
    /// Asked on a thread of its own at that moment. `missed`: a reader gave up waiting.
    Asking { at: Instant, missed: bool },
    /// Not asked again before the user does something: every question can be a prompt.
    NoAnswer,
    /// `None`: no entry. An entry that does not read is no entry of this app: no file fits it.
    Entry(Option<Result<Secret, ()>>),
}

type Late = Box<dyn Fn() + Send + Sync>;

/// The keyring's entry, shared with the thread that reads it.
struct Asked {
    safe: Arc<dyn KeySafe>,
    /// Held for a moment only, never while the keyring is asked or written.
    entry: Mutex<Safe>,
    answered: Condvar,
    late: Mutex<LateCall>,
}

/// Who to tell of a late answer, and that one came before there was anybody.
#[derive(Default)]
struct LateCall {
    call: Option<Late>,
    due: bool,
}

impl Asked {
    /// What the keyring says, within [`WAIT`] of the question. One question at a time.
    fn secret(self: &Arc<Self>) -> Result<Option<Result<Secret, ()>>, Unread> {
        let mut entry = lock(&self.entry);
        if matches!(*entry, Safe::NotAsked) {
            let at = Instant::now();
            *entry = Safe::Asking { at, missed: false };
            let me = self.clone();
            let thread = std::thread::Builder::new().name("private-keys".into());
            if thread.spawn(move || me.ask()).is_err() {
                *entry = Safe::NoAnswer;
            }
        }
        loop {
            match &mut *entry {
                Safe::Entry(e) => return Ok(e.clone()),
                Safe::Asking { at, missed } => {
                    let left = WAIT.saturating_sub(at.elapsed());
                    if left.is_zero() {
                        *missed = true;
                        return Err(Unread::NoKeyring);
                    }
                    let waited = self.answered.wait_timeout(entry, left);
                    entry = waited.unwrap_or_else(PoisonError::into_inner).0;
                }
                Safe::NotAsked | Safe::NoAnswer => return Err(Unread::NoKeyring),
            }
        }
    }

    fn ask(&self) {
        /// Also when the keyring's library panics: nobody waits for good.
        struct Answer<'a>(&'a Asked, Safe);
        impl Drop for Answer<'_> {
            fn drop(&mut self) {
                let new = std::mem::replace(&mut self.1, Safe::NoAnswer);
                let mut entry = lock(&self.0.entry);
                let missed = matches!(*entry, Safe::Asking { missed: true, .. });
                if matches!(*entry, Safe::Asking { .. }) {
                    *entry = new;
                }
                drop(entry);
                self.0.answered.notify_all();
                if missed {
                    let mut late = lock(&self.0.late);
                    match &late.call {
                        Some(call) => call(),
                        None => late.due = true,
                    }
                }
            }
        }
        let mut answer = Answer(self, Safe::NoAnswer);
        if let Ok(text) = self.safe.get() {
            answer.1 = Safe::Entry(text.map(|t| Secret::parse(&t).ok_or(())));
        }
    }
}

/// Reads and writes `private.toml`. One change at a time.
pub struct KeyStore {
    data: PathBuf,
    reserved: Reserved,
    asked: Arc<Asked>,
    /// Held during a change, the keyring's writes included. A read never waits for it.
    changing: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `<data>/plugins/private.toml`.
pub fn private_path(data: &Path) -> PathBuf {
    data.join(PLUGINS_DIR).join(PRIVATE_FILE)
}

impl KeyStore {
    pub fn new(data: PathBuf, safe: Arc<dyn KeySafe>, reserved: Reserved) -> KeyStore {
        KeyStore {
            data,
            reserved,
            asked: Arc::new(Asked {
                safe,
                entry: Mutex::default(),
                answered: Condvar::new(),
                late: Mutex::default(),
            }),
            changing: Mutex::default(),
        }
    }

    /// `late` is called on another thread when the keyring answers after a read had already said
    /// that it does not: who asked may ask again.
    pub fn on_late_answer(&self, late: impl Fn() + Send + Sync + 'static) {
        let mut l = lock(&self.asked.late);
        if std::mem::take(&mut l.due) {
            late();
        }
        l.call = Some(Box::new(late));
    }

    /// Is there a list, whatever it holds? Asks no keyring.
    pub fn has_file(&self) -> bool {
        std::fs::symlink_metadata(private_path(&self.data)).is_ok()
    }

    /// Was the keyring asked already? Then a read brings up no prompt of its own accord.
    pub fn was_asked(&self) -> bool {
        !matches!(*lock(&self.asked.entry), Safe::NotAsked)
    }

    /// The list as it is now. A key of this app's own does not count, whoever put it there. It
    /// takes [`WAIT`] at most, and no time at all once the keyring answered or let that pass.
    pub fn read(&self) -> Result<PrivateList, Unread> {
        self.read_with().map(|(l, _)| l)
    }

    /// Asks a keyring that gave no answer again at the next read. Only for what the user does:
    /// a locked keyring shows a prompt for every question.
    pub fn ask_again(&self) {
        let mut entry = lock(&self.asked.entry);
        match &mut *entry {
            Safe::NoAnswer => *entry = Safe::NotAsked,
            // The prompt still stands: another moment for its answer.
            Safe::Asking { at, .. } => *at = Instant::now(),
            Safe::NotAsked | Safe::Entry(_) => {}
        }
    }

    fn read_with(&self) -> Result<(PrivateList, Option<Secret>), Unread> {
        let secret = (self.asked.secret()?.transpose()).map_err(|()| Unread::Damaged)?;
        let Some(bytes) = self.file()? else {
            return match &secret {
                // The first file was never written.
                None => Ok((PrivateList::default(), None)),
                Some(s) if s.counter == 0 => Ok((PrivateList::default(), secret)),
                Some(_) => Err(Unread::Damaged),
            };
        };
        let secret = secret.ok_or(Unread::Damaged)?;
        let mut list = open(&bytes, &secret).ok_or(Unread::Damaged)?;
        let own = |k: &PrivateKey| {
            let line = PublicKeyLine::parse(&k.line);
            line.is_none_or(|l| self.reserved.has_key(&l))
        };
        list.keys.retain(|k| !own(k));
        Ok((list, Some(secret)))
    }

    /// `None`: there is no file.
    fn file(&self) -> Result<Option<Vec<u8>>, Unread> {
        let path = private_path(&self.data);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Unread::NotOpened),
            Ok(m) if !m.file_type().is_file() || m.len() > MAX_FILE => return Err(Unread::Damaged),
            Ok(_) => {}
        }
        fsutil::open_retry(&path)
            .ok()
            .and_then(|f| installed::read_at_most(f, MAX_FILE))
            .map(Some)
            .ok_or(Unread::NotOpened)
    }

    /// Changes the list and writes it. On an error the list is what it was.
    fn change<R>(
        &self,
        change: impl FnOnce(&mut PrivateList) -> Result<R, PrivateError>,
    ) -> Result<R, PrivateError> {
        let _one = lock(&self.changing);
        let (mut list, secret) = self.read_with()?;
        let out = change(&mut list)?;
        let secret = match secret {
            Some(s) => s,
            None => self.new_secret()?,
        };
        self.write(list, secret)?;
        Ok(out)
    }

    /// A fresh MAC key, in the keyring before any file is made with it.
    fn new_secret(&self) -> Result<Secret, PrivateError> {
        let secret = Secret {
            mac: self.asked.safe.random().ok_or(PrivateError::NotWritten)?,
            counter: 0,
        };
        self.keep(&secret)?;
        Ok(secret)
    }

    /// Puts `secret` in the keyring.
    fn keep(&self, secret: &Secret) -> Result<(), PrivateError> {
        let (text, safe) = (secret.text(), &self.asked.safe);
        // An error can come after the entry was made.
        let there = || safe.get().ok().flatten().as_deref() == Some(text.as_str());
        if safe.set(&text).is_err() && !there() {
            return Err(Unread::NoKeyring.into());
        }
        *lock(&self.asked.entry) = Safe::Entry(Some(Ok(secret.clone())));
        Ok(())
    }

    /// The file first, then the keyring's counter: a stop in between leaves a file that is newer
    /// than the counter, which reads.
    fn write(&self, mut list: PrivateList, secret: Secret) -> Result<(), PrivateError> {
        let old = self.file().ok().flatten();
        list.counter = list.counter.max(secret.counter) + 1;
        let next = Secret {
            counter: list.counter,
            ..secret
        };
        let not_written = |_| PrivateError::NotWritten;
        self.put(seal(&list.body(), &next.mac).as_bytes())
            .map_err(not_written)?;
        self.keep(&next).inspect_err(|_| {
            // The old counter stands, so the old file has to.
            let _ = match &old {
                Some(bytes) => self.put(bytes),
                None => installed::remove_entry(&private_path(&self.data)),
            };
        })
    }

    fn put(&self, bytes: &[u8]) -> Result<(), InstalledError> {
        let dir = ensure_dirs(&self.data, &[PLUGINS_DIR])?;
        let target = dir.join(PRIVATE_FILE);
        if std::fs::symlink_metadata(&target).is_ok_and(|m| !m.file_type().is_file()) {
            return Err(InstalledError::NotUnderData);
        }
        fsutil::write_via(&dir.join("private.toml.tmp"), &target, bytes)
            .map_err(|e| InstalledError::Io(e.kind()))
    }

    // -----------------------------------------------------------------------------------
    // Keys
    // -----------------------------------------------------------------------------------

    /// The key of a pasted `.pub` text, checked against the list, for the dialog that asks.
    pub fn check_key(&self, text: &str, label: &str, now: u64) -> Result<PrivateKey, PrivateError> {
        let line = PublicKeyLine::parse(text).ok_or(PrivateError::BadKey)?;
        let key = PrivateKey {
            id: line.id,
            line: line.text.clone(),
            label: clean_label(label).ok_or(PrivateError::NoLabel)?,
            added: now,
        };
        if self.reserved.has_key(&line) {
            return Err(PrivateError::StarOrgKey);
        }
        fits(&self.read()?, &key)?;
        Ok(key)
    }

    /// Adds a key of [`Self::check_key`]. The caller has asked the user.
    pub fn add_key(&self, key: PrivateKey) -> Result<(), PrivateError> {
        self.change(|list| {
            fits(list, &key)?;
            list.keys.push(key);
            Ok(())
        })
    }

    /// Takes a key away. The ids it signed stay its own, with their floors.
    pub fn remove_key(&self, id: KeyId) -> Result<(), PrivateError> {
        self.change(|list| {
            list.key(id).ok_or(PrivateError::NoSuchKey)?;
            list.keys.retain(|k| k.id != id);
            Ok(())
        })
    }

    // -----------------------------------------------------------------------------------
    // Plugins
    // -----------------------------------------------------------------------------------

    /// May a private plugin have this id at all?
    pub fn check_id(&self, own_id: &PluginId) -> Result<(), PrivateError> {
        if self.reserved.has_id(own_id) {
            return Err(PrivateError::ReservedId);
        }
        Ok(())
    }

    /// Records the package that is about to be written to `slot`: pins the id, raises the floor.
    /// `over`: the user overruled an unverified row in a dialog ([`PrivateList::place_over`]).
    /// `new_key`: the maker's key, which the user said yes to in the same dialog. It goes on the
    /// list in the same write as the plugin, or not at all.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        slot: &PluginId,
        own_id: &PluginId,
        key: KeyId,
        version: Version,
        sha256: [u8; 32],
        over: bool,
        new_key: Option<&PrivateKey>,
    ) -> Result<(), PrivateError> {
        self.check_id(own_id)?;
        self.change(|list| {
            if let Some(key) = new_key {
                fits(list, key)?;
                list.keys.push(key.clone());
            }
            let key_sha256 = list.key(key).ok_or(PrivateError::NoSuchKey)?.sha256();
            let place = list.find_place(own_id, key, version, &[], over)?;
            let free = place.new_owner && list.in_slot(slot).is_none();
            if place.slot != slot.as_str() && !(free && is_private_slot(slot.as_str())) {
                return Err(PrivateError::NoFreeSlot);
            }
            let row = PrivatePlugin {
                slot: Some(slot.clone()),
                own_id: own_id.clone(),
                key,
                key_sha256,
                floor: version,
                floor_sha256: sha256,
                unverified: false,
            };
            match list.plugins.iter_mut().find(|p| p.own_id == *own_id) {
                Some(p) => *p = row,
                None => list.plugins.push(row),
            }
            Ok(())
        })
    }

    /// Back to `was`, the row before [`Self::record`], when the package could not be written, and
    /// without the key that came with it.
    pub fn restore(
        &self,
        own_id: &PluginId,
        was: Option<PrivatePlugin>,
        new_key: Option<KeyId>,
    ) -> Result<(), PrivateError> {
        self.change(|list| {
            list.keys.retain(|k| Some(k.id) != new_key);
            list.plugins.retain(|p| p.own_id != *own_id);
            list.plugins.extend(was);
            Ok(())
        })
    }

    /// Nothing of a plugin is in `slot` any more; its row stays without one.
    pub fn free(&self, slot: &PluginId) -> Result<(), PrivateError> {
        if self.read()?.in_slot(slot).is_none() {
            return Ok(());
        }
        self.change(|list| {
            for p in &mut list.plugins {
                p.slot.take_if(|s| s == slot);
            }
            Ok(())
        })
    }

    /// The rows that still read in a file nobody vouches for, as [`Self::start_anew`] takes them
    /// over.
    fn salvaged(&self) -> Vec<PrivatePlugin> {
        let mut plugins: Vec<PrivatePlugin> = Vec::new();
        if let Ok(Some(bytes)) = self.file() {
            for mut p in salvage(&bytes) {
                p.slot
                    .take_if(|s| plugins.iter().any(|q| q.slot.as_ref() == Some(s)));
                if !plugins.iter().any(|q| q.own_id == p.own_id) {
                    plugins.push(p);
                }
            }
        }
        plugins
    }

    /// Would `slot` still have an owner after [`Self::start_anew`]? Without one nobody gets what
    /// is saved there.
    pub fn keeps_owner(&self, slot: &PluginId) -> bool {
        self.salvaged()
            .iter()
            .any(|p| p.slot.as_ref() == Some(slot))
    }

    /// For a list that does not read, and only then: a new one without any key. The rows that
    /// still read keep their key and floor, so no older version comes back by this, and their
    /// slot, for what the plugin saved there. They are marked: another program can have written
    /// them, and a false one must not refuse the user's plugin for good.
    pub fn start_anew(&self) -> Result<(), PrivateError> {
        let _one = lock(&self.changing);
        match self.read_with() {
            Ok(_) => return Err(PrivateError::NotDamaged),
            Err(Unread::Damaged) => {}
            Err(e) => return Err(e.into()),
        }
        let list = PrivateList {
            plugins: self.salvaged(),
            ..PrivateList::default()
        };
        let path = private_path(&self.data);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
            installed::remove_entry(&path).map_err(|_| PrivateError::NotWritten)?;
        }
        let secret = self.new_secret()?;
        self.write(list, secret)
    }
}

impl fmt::Debug for KeyStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyStore(..)")
    }
}

/// Can `key` be put on `list`?
fn fits(list: &PrivateList, key: &PrivateKey) -> Result<(), PrivateError> {
    let sha256 = key.sha256();
    match list.key(key.id) {
        Some(known) if known.sha256() == sha256 => return Err(PrivateError::KnownKey),
        Some(_) => return Err(PrivateError::TwinKey),
        None => {}
    }
    // The ids of a removed key are still its own. A row nobody vouches for keeps no key out.
    let twin = |p: &PrivatePlugin| p.key == key.id && p.key_sha256 != sha256 && !p.unverified;
    if list.plugins.iter().any(twin) {
        return Err(PrivateError::TwinKey);
    }
    if list.keys.len() >= MAX_KEYS {
        return Err(PrivateError::TooManyKeys);
    }
    Ok(())
}

/// The rows of a file nobody vouches for: only what limits a plugin is taken from them.
fn salvage(bytes: &[u8]) -> Vec<PrivatePlugin> {
    let text = String::from_utf8_lossy(bytes);
    let doc: toml::Table = text.parse().unwrap_or_default();
    let rows = doc.get("plugin").and_then(toml::Value::as_array);
    let rows = rows.into_iter().flatten().filter_map(toml::Value::as_table);
    let rows = rows.filter_map(plugin_of);
    rows.map(|p| PrivatePlugin {
        unverified: true,
        ..p
    })
    .collect()
}

const MAC_LINE: &str = "mac = \"";

fn seal(body: &str, key: &[u8; 32]) -> String {
    let mac = hex(&hmac_sha256(key, body.as_bytes()));
    format!("{MAC_LINE}{mac}\"\n{body}")
}

/// The list in `bytes`, if this app wrote it and it is not older than the keyring's counter.
fn open(bytes: &[u8], secret: &Secret) -> Option<PrivateList> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (first, body) = text.split_once('\n')?;
    let mac = parse_sha256(first.strip_prefix(MAC_LINE)?.strip_suffix('"')?)?;
    if !same(&mac, &hmac_sha256(&secret.mac, body.as_bytes())) {
        return None;
    }
    PrivateList::parse(body).filter(|l| l.counter >= secret.counter)
}

/// In the same time wherever they differ.
fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    std::hint::black_box(a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

/// RFC 2104 over SHA-256.
fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = sha256(&[&block.map(|b| b ^ 0x36)[..], data].concat());
    sha256(&[&block.map(|b| b ^ 0x5c)[..], &inner].concat())
}

#[cfg(test)]
#[path = "private_tests.rs"]
pub(crate) mod tests;
