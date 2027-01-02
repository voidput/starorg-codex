//! Installing, updating, changing and removing sandboxed plugins
//! (`docs/plans/specs/plugin-sandbox.md` sections 13, 22.5, 22.6 and 22.9.5).
//!
//! One path into the sandbox, whatever the package came from:
//!
//! ```text
//! review_index --+-> bytes -> package reader -> review -> ticket (one, 5 minutes)
//! review_file  --+                                          |
//! install(ticket, pick) -> review again -> system dialogs -> stop the plugin -> write -> resume
//! ```
//!
//! - **The ticket holds the checked bytes.** The path or address is not opened again.
//! - **Nothing the window sends is a yes.** `install` takes the log level only; what needs a yes
//!   is asked through [`Confirm`], before anything is written, in the same call.
//! - **What decides is read again at install**: a block that arrived in between refuses.
//! - The plugin is stopped, and its memory gone, before its files change ([`Side::hold`]).
//!
//! A **private plugin** (section 22.15) takes the same path from a file, with the user's own keys
//! ([`Private`]) in place of a slot's: no list is read for it, its slot is one of the two private
//! ones, and `private.toml` is written before its files.
//!
//! What the app has to do itself (dialogs, requests, stopping a runner, secrets) is [`Side`].
//! No text here holds a path, a host name or a byte of a package.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use starorg_core::source::plugin_index::{
    AtBuild, IndexId, IndexRead, IndexState, IndexVersion, PluginSource, StateError,
};
use starorg_plugin_api::manifest::MAX_DATA;
use starorg_plugin_api::{ContentGrant, LogGrant, Manifest, PluginId, SettingField, Version};

use crate::bundle;
use crate::installed::{self, Given, Installed, InstalledEntry, InstalledError, Origin};
use crate::names::{self, AppNames};
use crate::package::{
    KeyId, MAX_PACKED, MAX_SIGNATURE, Package, PackageError, PluginKeys, PrivateLimits, Slot,
    read_file_package, read_package_within, read_private_package, wanted_app,
};
use crate::private::{KeyStore, PrivateError, PrivateKey, PrivateList, Unread};
use crate::review::{
    Ask, Facts, Pick, PrivateReview, Refusal, Review, asks, given, log_grant, review, with_maker,
};
use crate::sandbox::{Granted, InList, PackageFacts, PackageState, copy_of, package_state, unfit};
use crate::saved::{self, DataState};
use crate::statement::{expected, take_read, version};

/// How long a review can be answered, in seconds.
pub const TICKET_SECONDS: u64 = 5 * 60;

/// The questions only the user can answer. The app opens a system dialog from Rust; the window
/// has no part in it.
pub trait Confirm: Send + Sync {
    /// `true` only when the user pressed [`Ask::yes`].
    fn confirm(&self, ask: &Ask) -> bool;
}

/// What the app does for the installer.
pub trait Side: Confirm {
    /// Unix seconds.
    fn now(&self) -> u64;
    /// The plugin Developer tools is on.
    fn developer(&self) -> bool;
    /// One read of the official index with the statements of `ids`, within 5 seconds. `None`:
    /// no answer, or one that was refused.
    fn read_index(&self, ids: &[IndexId]) -> Option<IndexRead>;
    /// At most `max` bytes of a release file; an error is a text for the window.
    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, String>;
    /// Stops the plugin and keeps it stopped until [`Side::resume`]. `false`: its code still
    /// runs, so nothing may change.
    fn hold(&self, id: &PluginId) -> bool;
    /// The plugin may start again, if its package may run.
    fn resume(&self, id: &PluginId);
    /// What the user allowed this plugin's code beyond its grants is over: before every install,
    /// and at a block or a removal. A private plugin has nothing like it. Called again for as long as a block stands. An error, a text for the window: it is
    /// not over on disk, and nothing is installed.
    fn consent_ended(&self, id: &PluginId) -> Result<(), String>;
    /// The plugin is gone: its switch goes off and its secrets are deleted. An error is a text
    /// for the window.
    fn removed(&self, id: &PluginId) -> Result<(), String>;
    /// Another version takes the place of the private plugin `id`, which is stopped: every switch
    /// a package of it brought goes off, but those in `keep`. An error is a text for the window,
    /// and nothing is installed then.
    fn keep_switches(&self, id: &PluginId, keep: &[String]) -> Result<(), String>;
    /// The server the user enters for the private plugin `id`, which is stopped; `None`: none. A
    /// sign-in that is under way ends and the kept one is deleted before another address is there.
    /// Without a change nothing happens. An error is a text for the window.
    fn set_server(&self, id: &PluginId, host: Option<&str>) -> Result<(), String>;
    /// Something the plugin list shows has changed.
    fn changed(&self);
}

/// A slot and where its releases come from.
#[derive(Clone, Debug)]
pub struct Row {
    pub slot: Slot,
    pub source: PluginSource,
    /// Bytes it may send in a day.
    pub sent_per_day: u64,
}

/// A slot for a private plugin: no source and no key of its own.
#[derive(Clone, Debug)]
pub struct PrivateRow {
    /// Its id is the slot's.
    pub stub: Manifest,
    pub sent_per_day: u64,
}

/// Everything about private plugins. An installer without it takes none.
pub struct Private {
    pub rows: Vec<PrivateRow>,
    pub keys: Arc<KeyStore>,
    pub limits: PrivateLimits,
    /// The names no private plugin gets.
    pub names: AppNames,
}

/// What a page or a review needs of a slot of either kind.
struct Known<'a> {
    stub: &'a Manifest,
    sent_per_day: u64,
}

/// Keep or delete what a removed plugin saved. No default: the user answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Keep,
    Delete,
}

/// A review the user can answer once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub number: u64,
    pub review: Review,
}

struct Pending {
    number: u64,
    made: u64,
    package: Package,
    origin: Origin,
    read_now: bool,
    /// Its maker's key, which came with the file and is on no list yet.
    new_key: Option<PrivateKey>,
}

/// An installed plugin, as its page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledView {
    pub entry: InstalledEntry,
    /// The official list has this copy now, or had it when it was installed.
    pub published: bool,
    /// A newer version, or the published copy of this one, that the list offers.
    pub update: Option<Version>,
    /// The list was read and does not name this plugin at all.
    pub not_offered: bool,
    /// The list has withdrawn this version: no new install, and a warning for who has it.
    pub yanked: bool,
    /// From its manifest; `None`: its files do not read.
    pub asks: Option<Asks>,
    pub data: Option<DataView>,
    /// Everything it has saved on this PC, in bytes.
    pub saved: u64,
}

/// What an installed package's manifest asks for, as far as a page needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asks {
    pub log: Option<LogGrant>,
    /// Bytes; `None`: the 16 MiB every plugin gets.
    pub memory: Option<u64>,
    pub data: Option<u64>,
    pub data_schema: u32,
    /// Of each [`ContentGrant::ALL`].
    pub content: [usize; ContentGrant::ALL.len()],
    /// A private plugin's own switches.
    pub options: Vec<SettingField>,
    /// The name in a private plugin's manifest, as its maker wrote it.
    own_name: Option<String>,
}

/// The database of a plugin that may keep one, or that has one from an earlier version: then
/// `limit` and `asked` are 0, and deleting it is all there is to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataView {
    pub used: u64,
    pub limit: u64,
    pub asked: u64,
    pub state: DataState,
}

/// What a removed plugin left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub id: PluginId,
    pub bytes: u64,
}

type Cached = (PluginId, [u8; 32], Option<Asks>);

pub struct Installer {
    data: PathBuf,
    rows: Vec<Row>,
    /// The same slots, for the package reader.
    slots: Vec<Slot>,
    /// Kept apart from `rows`: whatever goes over those (a request, a statement, a block) never
    /// meets a private slot.
    private: Option<Private>,
    at_build: AtBuild<'static>,
    app: IndexVersion,
    side: Arc<dyn Side>,
    /// One change at a time, its dialogs included; and the review that waits for its answer.
    work: Mutex<Option<Pending>>,
    numbers: std::sync::atomic::AtomicU64,
    /// Held while one of the two files is read, changed and written; never during a dialog or a
    /// request.
    files: Mutex<()>,
    /// What the installed packages ask for, by their hash.
    asks: Mutex<Vec<Cached>>,
}

/// After a key, or all of them, was removed while `installed.toml` does not read.
const NOT_UNINSTALLED: &str = "Done, and nothing signed with a removed key runs any more. It is not \
                               uninstalled: the list of installed plugins does not read. Use \
                               \"Remove all sandboxed plugins\" for that.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a stop list cannot be used or repaired, for the window.
fn stop_list(e: StateError) -> Refusal {
    match e {
        StateError::Newer => Refusal::StopListNewer,
        StateError::NotDamaged => Refusal::StopListReads,
        StateError::Damaged | StateError::TooManyBlocks | StateError::Io(_) => {
            Refusal::StopListUnreadable
        }
    }
}

impl Installer {
    /// `data`: the app's data folder. `rows`: every slot of this app release.
    pub fn new(
        data: PathBuf,
        rows: Vec<Row>,
        at_build: AtBuild<'static>,
        app: IndexVersion,
        side: Arc<dyn Side>,
    ) -> Installer {
        Installer {
            data,
            slots: rows.iter().map(|r| r.slot.clone()).collect(),
            rows,
            private: None,
            at_build,
            app,
            side,
            work: Mutex::default(),
            numbers: std::sync::atomic::AtomicU64::new(1),
            files: Mutex::default(),
            asks: Mutex::default(),
        }
    }

    /// With slots for private plugins.
    pub fn with_private(mut self, private: Private) -> Installer {
        self.private = Some(private);
        self
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    fn known(&self, id: &PluginId) -> Result<Known<'_>, Refusal> {
        if let Some(row) = self.private_row(id) {
            return Ok(Known {
                stub: &row.stub,
                sent_per_day: row.sent_per_day,
            });
        }
        self.row(id).map(|row| Known {
            stub: &row.slot.stub,
            sent_per_day: row.sent_per_day,
        })
    }

    fn private_row(&self, id: &PluginId) -> Option<&PrivateRow> {
        let rows = &self.private.as_ref()?.rows;
        rows.iter().find(|r| r.stub.id == *id)
    }

    fn private_ids(&self) -> impl Iterator<Item = &PluginId> {
        let rows = self.private.iter().flat_map(|p| &p.rows);
        rows.map(|r| &r.stub.id)
    }

    /// Every slot, private or not.
    fn all_ids(&self) -> Vec<&PluginId> {
        let rows = self.rows.iter().map(|r| r.slot.id());
        rows.chain(self.private_ids()).collect()
    }

    fn row(&self, id: &PluginId) -> Result<&Row, Refusal> {
        let row = self.rows.iter().find(|r| r.slot.id() == id);
        row.ok_or(Refusal::Package(crate::package::PackageError::NoSlot))
    }

    fn begin(&self) -> Result<MutexGuard<'_, Option<Pending>>, Refusal> {
        match self.work.try_lock() {
            Ok(g) => Ok(g),
            Err(TryLockError::Poisoned(e)) => Ok(e.into_inner()),
            Err(TryLockError::WouldBlock) => Err(Refusal::Busy),
        }
    }

    /// The installed list alone, for what no block has a say in: it works with a damaged stop
    /// list too.
    fn installed(&self) -> Result<Installed, Refusal> {
        let _files = lock(&self.files);
        Ok(Installed::read(&self.data)?)
    }

    /// Both files as they are now.
    fn state(&self) -> Result<(Installed, IndexState), Refusal> {
        let _files = lock(&self.files);
        let installed = Installed::read(&self.data)?;
        let index = self.stop_list().map_err(stop_list)?;
        Ok((installed, index))
    }

    /// The stop list, for what it decides. Without a slot for the official list's plugins it
    /// decides nothing: then its file is not read, as a damaged one could not be repaired either.
    fn stop_list(&self) -> Result<IndexState, StateError> {
        match self.rows.is_empty() {
            true => Ok(IndexState::default()),
            false => IndexState::load(&self.data),
        }
    }

    // -----------------------------------------------------------------------------------
    // The official list
    // -----------------------------------------------------------------------------------

    /// Every slot's id.
    fn index_ids(&self) -> Vec<IndexId> {
        let ids = self.rows.iter().map(|r| r.slot.id().as_str());
        ids.filter_map(|id| IndexId::parse(id).ok()).collect()
    }

    /// The keys that may sign the statement of `id`.
    fn statement_keys(&self, id: &IndexId) -> Option<&PluginKeys> {
        let row = (self.rows.iter()).find(|r| r.slot.id().as_str() == id.as_str());
        row.map(|r| &r.slot.keys)
    }

    /// Reads the official index and the statements of every slot, stores what is new and
    /// applies it to what is installed. Returns the ids whose statement was valid.
    pub fn refresh(&self) -> Vec<IndexId> {
        let read = self.side.read_index(&self.index_ids());
        let valid = {
            let _files = lock(&self.files);
            self.store_read(read)
        };
        self.apply_blocks();
        self.side.changed();
        valid
    }

    fn store_read(&self, read: Option<IndexRead>) -> Vec<IndexId> {
        // A stop list that does not read is not written over: its blocks would be gone. Only the
        // user can have it repaired.
        let Ok(mut state) = IndexState::load(&self.data) else {
            return Vec::new();
        };
        let now = self.side.now();
        let keys = |id: &IndexId| self.statement_keys(id);
        let valid = read.and_then(|r| take_read(&mut state, &r, keys, now).ok());
        if valid.is_none() {
            state.record_failure(now);
        }
        if state.save(&self.data).is_err() {
            return Vec::new();
        }
        self.release_listed(&state);
        valid.unwrap_or_default()
    }

    /// A copy that waited for the list is a published one from now on, if a review would still
    /// take it. Called with the files held.
    fn release_listed(&self, state: &IndexState) {
        if let Ok(mut installed) = Installed::read(&self.data) {
            let waiting: Vec<PluginId> = (installed.plugins())
                .filter(|(id, e)| {
                    let Ok(id) = IndexId::parse(id.as_str()) else {
                        return false;
                    };
                    let (listing, minimum) =
                        (state.listing(&id), state.minimum(&id, &self.at_build));
                    !e.signer.is_private()
                        && !e.given.listed
                        && matches!(copy_of(e, listing), InList::Listed)
                        && unfit(e, listing, minimum, self.app).is_none()
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in &waiting {
                installed.set_listed(id);
            }
            if !waiting.is_empty() {
                // Written again at the next read if this fails.
                let _ = installed.write(&self.data);
            }
        }
    }

    /// The consent to a plugin that may not run any more is over.
    fn apply_blocks(&self) {
        for row in &self.rows {
            let id = row.slot.id();
            if matches!(
                self.package_state(id),
                PackageState::BlockedByStarorg(_)
                    | PackageState::NotThePublished
                    | PackageState::Unfit(_)
                    | PackageState::KeyNotKnown
            ) {
                // It may not run, and this is said again at the next read.
                let _ = self.side.consent_ended(id);
            }
        }
    }

    /// Is a read of the official list due? Never without a plugin that is installed. A private
    /// one is not in it.
    pub fn refresh_due(&self) -> bool {
        let Ok((installed, index)) = self.state() else {
            return false;
        };
        let any = installed.plugins().any(|(_, e)| !e.signer.is_private());
        any && starorg_core::source::plugin_index::read_due(
            self.side.now(),
            index.last_good_read,
            index.last_failed_read,
        )
    }

    /// May the package of `id` run now?
    pub fn package_state(&self, id: &PluginId) -> PackageState {
        let keys = (self.row(id)).map_or_else(|_| Vec::new(), |r| r.slot.keys.ids());
        let developer = self.side.developer();
        let _files = lock(&self.files);
        let installed = Installed::read(&self.data);
        let private = (self.private.as_ref()).filter(|_| self.private_row(id).is_some());
        // The keyring is asked only for a plugin that is there.
        let there = installed.as_ref().is_ok_and(|i| i.get(id).is_some());
        let list = private.map(|p| match there {
            true => p.keys.read(),
            false => Ok(PrivateList::default()),
        });
        let index = self.stop_list();
        package_state(
            id,
            &PackageFacts {
                installed: installed.as_ref(),
                index: index.as_ref(),
                at_build: &self.at_build,
                app: self.app,
                keys: &keys,
                now: self.side.now(),
                developer,
                private: list.as_ref().map(|l| l.as_ref().map_err(|e| *e)),
            },
        )
    }

    // -----------------------------------------------------------------------------------
    // Review and install
    // -----------------------------------------------------------------------------------

    /// Reviews the newest version the official list offers for `id`: a first install, or an
    /// update. Reads the list and downloads the package.
    pub fn review_index(&self, id: &PluginId) -> Result<Ticket, Refusal> {
        let mut work = self.begin()?;
        *work = None;
        let row = self.row(id)?;
        let index_id = IndexId::parse(id.as_str())
            .map_err(|_| Refusal::Package(crate::package::PackageError::NoSlot))?;
        if !self.refresh().contains(&index_id) {
            return Err(Refusal::NoList);
        }
        let (installed, index) = self.state()?;
        let minimum = index.minimum(&index_id, &self.at_build);
        let entry = index
            .listing(&index_id)
            .and_then(|l| l.newest_installable(minimum, self.app))
            .ok_or(Refusal::NotPublished)?;
        if let Some(e) = installed.get(id)
            && (e.version > version(entry.version)
                || (e.version == version(entry.version) && e.sha256 == entry.sha256_bytes()))
        {
            return Err(Refusal::NothingNewer);
        }
        let want = expected(&index_id, entry, minimum, installed.floor(id))
            .ok_or(Refusal::Package(crate::package::PackageError::NoSlot))?;
        if entry.size > MAX_PACKED {
            return Err(crate::package::PackageError::TooBigPacked.into());
        }
        let get = |url: String, max| self.side.download(&url, max).map_err(Refusal::Other);
        let signature = get(
            row.source.signature_url(entry.version),
            MAX_SIGNATURE as u64,
        )?;
        let bytes = get(row.source.package_url(entry.version), entry.size)?;
        let package = read_package_within(&bytes, &signature, &want, &row.slot)?;
        self.pend(&mut work, package, Origin::Index, true, None)
    }

    /// Reviews the file the user picked in the system's file dialog.
    pub fn review_file(&self, path: &Path) -> Result<Ticket, Refusal> {
        self.review_bundle(&bundle::read_file(path)?)
    }

    /// Reviews a file that is already read.
    pub fn review_bundle(&self, bytes: &[u8]) -> Result<Ticket, Refusal> {
        let b = bundle::read_bundle(bytes)?;
        match read_file_package(&b.package, &b.signature, &self.slots) {
            Ok(package) => self.review_package(package),
            Err(PackageError::UnknownKey) => self.review_private(&b),
            Err(e) => Err(self.or_needs_app(&b, e)),
        }
    }

    /// Why a file does not read. A signed one for a later app says so, not the rule it breaks here.
    fn or_needs_app(&self, b: &bundle::Bundle, e: PackageError) -> Refusal {
        let unproven = matches!(
            e,
            PackageError::Unsigned
                | PackageError::BadSignature
                | PackageError::UnknownKey
                | PackageError::TooBigPacked
        );
        match wanted_app(&b.package) {
            Some(min) if !unproven && min > version(self.app) => Refusal::NeedsApp(min),
            _ => e.into(),
        }
    }

    /// A file that no compiled-in key signed: a key on the user's list may have, or the one that
    /// came with it. That one is only looked at here, and on the list with the user's yes.
    fn review_private(&self, b: &bundle::Bundle) -> Result<Ticket, Refusal> {
        let unknown = || Refusal::from(PackageError::UnknownKey);
        let private = self.private.as_ref().ok_or_else(unknown)?;
        private.keys.ask_again();
        let list = match private.keys.read() {
            Ok(list) => list,
            // Without a list there is no key it could be signed with.
            Err(Unread::NoKeyring) if !private.keys.has_file() && b.key.is_none() => {
                return Err(unknown());
            }
            Err(e) => return Err(PrivateError::from(e).into()),
        };
        let known = list
            .reader_keys()
            .map_or(Err(PackageError::UnknownKey), |keys| {
                read_private_package(&b.package, &b.signature, &keys, &private.limits)
            });
        let (package, new_key) = match (known, &b.key) {
            (Err(PackageError::UnknownKey), Some(text)) => {
                let (package, key) = self.new_maker_package(private, b, text)?;
                (package, Some(key))
            }
            (known, _) => (known.map_err(|e| self.or_needs_app(b, e))?, None),
        };
        let mut work = self.begin()?;
        *work = None;
        self.free_unused();
        let own_id = package.own_id().ok_or_else(unknown)?;
        private.keys.check_id(own_id)?;
        let list = Self::list_with(private, new_key.as_ref())?;
        let place = list.place_over(
            own_id,
            package.signer.key_id(),
            package.version(),
            &self.private_in_use()?,
        )?;
        let slot = PluginId::parse(place.slot).map_err(|_| unknown())?;
        let package = package.in_slot(&slot);
        self.pend(&mut work, package, Origin::Private, false, new_key)
    }

    /// A package signed with the key that came with it, held to every rule of a key that is
    /// added by hand. It is called by the plugin's id, as nobody has named it yet.
    fn new_maker_package(
        &self,
        private: &Private,
        b: &bundle::Bundle,
        text: &str,
    ) -> Result<(Package, PrivateKey), Refusal> {
        let key = match private.keys.check_key(text, "plugin", self.side.now()) {
            // On the list, and it did not sign this.
            Err(PrivateError::KnownKey) => return Err(PackageError::BadSignature.into()),
            Err(PrivateError::BadKey) => return Err(PackageError::NotABundle.into()),
            key => key?,
        };
        let reader = key.reader_key().map_err(|_| PackageError::NotABundle)?;
        let package = read_private_package(&b.package, &b.signature, &reader, &private.limits)
            .map_err(|e| match e {
                PackageError::UnknownKey => PackageError::BadSignature.into(),
                e => self.or_needs_app(b, e),
            })?;
        let own_id = package.own_id().ok_or(PackageError::UnknownKey)?;
        let key = key.named(own_id.as_str());
        Ok((package, key))
    }

    /// The list of keys as it is now, and as it would be with `new_key`.
    fn list_with(private: &Private, new_key: Option<&PrivateKey>) -> Result<PrivateList, Refusal> {
        let list = private.keys.read().map_err(PrivateError::from)?;
        match new_key {
            None => Ok(list),
            Some(key) => match list.with_key(key) {
                // It was added by hand since the file was read: the review said something else.
                Err(PrivateError::KnownKey) => Err(Refusal::TicketOver),
                list => Ok(list?),
            },
        }
    }

    /// The private slots with a plugin or saved data in them.
    fn private_in_use(&self) -> Result<Vec<PluginId>, Refusal> {
        let installed = self.installed()?;
        let saved = saved::saved_ids(&self.data);
        let used = |id: &&PluginId| installed.get(id).is_some() || saved.contains(id);
        Ok(self.private_ids().filter(used).cloned().collect())
    }

    /// A slot with nothing in it is nobody's. One that could not be freed is tried again before
    /// the next plugin looks for a place.
    fn free_unused(&self) {
        let (Some(private), Ok(used)) = (&self.private, self.private_in_use()) else {
            return;
        };
        if private.keys.has_file() {
            for id in self.private_ids().filter(|id| !used.contains(id)) {
                let _ = private.keys.free(id);
            }
        }
    }

    /// What the review says of a private package, from the key list as it is now.
    fn private_review(
        &self,
        package: &Package,
        new_key: Option<&PrivateKey>,
    ) -> Result<Option<PrivateReview>, Refusal> {
        if !package.signer.is_private() {
            return Ok(None);
        }
        let unknown = || Refusal::from(PackageError::UnknownKey);
        let private = self.private.as_ref().ok_or_else(unknown)?;
        let own_id = package.own_id().ok_or_else(unknown)?;
        let list = Self::list_with(private, new_key)?;
        let key_id = package.signer.key_id();
        let key = list.key(key_id).ok_or(PrivateError::NoSuchKey)?;
        private.keys.check_id(own_id)?;
        let version = package.version();
        let place = list.place_over(own_id, key_id, version, &self.private_in_use()?)?;
        if place.slot != package.id().as_str() {
            return Err(Refusal::TicketOver);
        }
        let row = list.in_slot(package.id());
        Ok(Some(PrivateReview {
            own_id: own_id.clone(),
            key_id,
            label: key.label.clone(),
            same_version: row
                .is_some_and(|p| p.floor == version && p.floor_sha256 != package.sha256),
            over_old_list: place.over,
            new_maker: new_key.map(PrivateKey::fingerprint),
            removed_before: new_key.is_some_and(|k| list.has_rows_of(k)),
            previous_name: None,
        }))
    }

    /// Reviews a package nobody signed, for tests ([`Package::unsigned`]).
    #[cfg(any(test, feature = "test-packages"))]
    pub fn review_unsigned(&self, package: Package) -> Result<Ticket, Refusal> {
        self.review_package(package)
    }

    fn review_package(&self, package: Package) -> Result<Ticket, Refusal> {
        let mut work = self.begin()?;
        *work = None;
        // Due or not. No answer does not refuse the file.
        let valid = self.refresh();
        let read_now = valid.iter().any(|i| i.as_str() == package.id().as_str());
        self.pend(&mut work, package, Origin::File, read_now, None)
    }

    fn pend(
        &self,
        work: &mut Option<Pending>,
        package: Package,
        origin: Origin,
        read_now: bool,
        new_key: Option<PrivateKey>,
    ) -> Result<Ticket, Refusal> {
        let review = self.look(&package, origin, read_now, new_key.as_ref())?.1;
        let number = (self.numbers).fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *work = Some(Pending {
            number,
            made: self.side.now(),
            package,
            origin,
            read_now,
            new_key,
        });
        Ok(Ticket { number, review })
    }

    /// The review from both files as they are now.
    fn look(
        &self,
        package: &Package,
        origin: Origin,
        read_now: bool,
        new_key: Option<&PrivateKey>,
    ) -> Result<(Installed, Review), Refusal> {
        let (installed, index) = self.state()?;
        let row = self.known(package.id())?;
        let mut private = self.private_review(package, new_key)?;
        // A copy that does not read can be updated; then every document counts as new.
        let old = installed::load(&self.data, &installed, package.id()).ok();
        let mut name = row.stub.name.clone();
        if let Some(p) = &mut private {
            (name, p.previous_name) = self.names_of(package, old.as_ref(), &installed, row.stub)?;
        }
        let review = review(
            package,
            origin,
            &Facts {
                name: &name,
                sent_per_day: row.sent_per_day,
                installed: &installed,
                index: &index,
                at_build: &self.at_build,
                app: self.app,
                now: self.side.now(),
                read_now,
                developer: self.side.developer(),
                old: old.as_ref(),
                data_used: saved::data_used(&self.data, package.id()),
                private,
            },
        )?;
        Ok((installed, review))
    }

    /// Forgets the review that waits, if it is `ticket`.
    pub fn cancel(&self, ticket: u64) {
        if let Ok(mut work) = self.begin()
            && work.as_ref().is_some_and(|p| p.number == ticket)
        {
            *work = None;
        }
    }

    /// Installs or updates what `ticket` holds. `pick`: the log level, exactly when the review
    /// offers levels. The ticket is used up whatever comes of it.
    pub fn install(&self, ticket: u64, pick: Option<Pick>) -> Result<PluginId, Refusal> {
        let mut work = self.begin()?;
        let now = self.side.now();
        let p = work
            .take_if(|p| p.number == ticket)
            .filter(|p| now >= p.made && now - p.made <= TICKET_SECONDS)
            .ok_or(Refusal::TicketOver)?;
        let id = p.package.id().clone();
        let what = |installed: &Installed, review: &Review| -> Result<(Given, Vec<Ask>), Refusal> {
            let old = installed.get(&id);
            let given = given(&p.package, old, pick, review, now)?;
            let on = (given.capabilities.iter()).filter(|c| !given.off.contains(c));
            let on: Vec<String> = on.cloned().collect();
            let mut all = Vec::from_iter(review.private_ask());
            all.extend(asks(
                &review.asked_name(),
                &on,
                old.map(|_| p.package.version()),
            )?);
            Ok((given, all))
        };
        let new_key = p.new_key.as_ref();
        let (installed, review) = self.look(&p.package, p.origin, p.read_now, new_key)?;
        let (approved, asks) = what(&installed, &review)?;
        let options = review.options;
        if !asks.iter().all(|a| self.side.confirm(a)) {
            return Err(Refusal::Cancelled);
        }
        self.held(&id, || {
            // A dialog can stand open for a long time: a block or a listing that came meanwhile
            // decides, and what was approved must still be what is written.
            let (mut installed, review) = self.look(&p.package, p.origin, p.read_now, new_key)?;
            if what(&installed, &review)? != (approved.clone(), asks) || review.options != options {
                return Err(Refusal::TicketOver);
            }
            // Every way to new code comes past here, so no consent goes over to it. Not only when
            // the list knows the plugin: a removal or a damaged list may not have been able to end it.
            self.side.consent_ended(&id).map_err(Refusal::Other)?;
            if let Some(private) = &review.private {
                let keep = review.kept_switches();
                return self.install_private(
                    &mut installed,
                    &p.package,
                    private,
                    new_key,
                    &keep,
                    approved,
                );
            }
            let _files = lock(&self.files);
            installed::install(&self.data, &mut installed, &p.package, approved)?;
            Ok(())
        })?;
        Ok(id)
    }

    /// The key list first, then the files: a stop in between leaves a plugin that does not run,
    /// never one whose id and floor are not on the list. A new maker's key goes on the list with it.
    fn install_private(
        &self,
        installed: &mut Installed,
        package: &Package,
        review: &PrivateReview,
        new_key: Option<&PrivateKey>,
        keep: &[String],
        given: Given,
    ) -> Result<(), Refusal> {
        let (slot, own_id) = (package.id(), &review.own_id);
        let keys = &(self.private.as_ref())
            .ok_or(PackageError::UnknownKey)?
            .keys;
        let list = keys.read().map_err(PrivateError::from)?;
        let was = list.plugins().iter().find(|p| p.own_id == *own_id).cloned();
        if was.as_ref().and_then(|p| p.slot.as_ref()) != Some(slot) {
            // Its switch, options and secrets are the next plugin's to set, not the last one's
            // to leave. Nothing with a size is there: such a slot is in use.
            self.side.removed(slot).map_err(Refusal::Other)?;
            saved::delete_saved(&self.data, slot)?;
        }
        // Before the new code is there: it never runs with a switch that meant something else.
        self.side
            .keep_switches(slot, keep)
            .map_err(Refusal::Other)?;
        if !package.manifest.capabilities.user_server {
            self.side.set_server(slot, None).map_err(Refusal::Other)?;
        }
        let version = package.version();
        let over = review.over_old_list;
        let sha256 = package.sha256;
        keys.record(slot, own_id, review.key_id, version, sha256, over, new_key)?;
        // Not held below: the keyring can take its time.
        let written = {
            let _files = lock(&self.files);
            installed::install(&self.data, installed, package, given)
        };
        if let Err(e) = written {
            // Else the copy that is still there would not be the one on the list.
            let back = keys.restore(own_id, was, new_key.map(|k| k.id));
            return Err(match (back, new_key) {
                (Err(_), Some(_)) => Refusal::Other(format!(
                    "{e} Its maker may still be on the list of makers you trust: look there, and \
                     remove it if you do not want it."
                )),
                _ => e.into(),
            });
        }
        Ok(())
    }

    /// Runs `change` with the plugin stopped.
    fn held(
        &self,
        id: &PluginId,
        change: impl FnOnce() -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        /// Also when `change` panics: a plugin is never held for good.
        struct Resume<'a>(&'a dyn Side, &'a PluginId);
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                self.0.resume(self.1);
                self.0.changed();
            }
        }
        let stopped = self.side.hold(id);
        let _resume = Resume(self.side.as_ref(), id);
        if !stopped {
            return Err(Refusal::StillStopping);
        }
        change()
    }

    // -----------------------------------------------------------------------------------
    // Changes to an installed plugin
    // -----------------------------------------------------------------------------------

    /// Changes one entry of `installed.toml` and writes it.
    fn change(
        &self,
        id: &PluginId,
        change: impl FnOnce(&mut InstalledEntry),
    ) -> Result<(), Refusal> {
        let _files = lock(&self.files);
        let mut installed = Installed::read(&self.data)?;
        if installed.get(id).is_none() {
            return Err(InstalledError::NotInstalled.into());
        }
        installed.change(id, change);
        installed.write(&self.data)?;
        Ok(())
    }

    /// The log level on the plugin's page: off and down at once, up to what the installed
    /// package asks only through the dialogs of an install. The plugin starts afresh with it.
    pub fn set_log(&self, id: &PluginId, pick: Pick) -> Result<(), Refusal> {
        let _work = self.begin()?;
        let installed = self.installed()?;
        let entry = installed
            .get(id)
            .ok_or(InstalledError::NotInstalled)?
            .clone();
        let row = self.known(id)?;
        let on = |entry: &InstalledEntry| Granted::parse(&entry.on()).ok().and_then(|g| g.log());
        let had = Granted::parse(&entry.given.capabilities)
            .ok()
            .and_then(|g| g.log())
            .ok_or(Refusal::NotAsked)?;
        let next = |e: &mut InstalledEntry| {
            let is_log = |c: &String| c.starts_with("log:");
            let level = match pick {
                Pick::Off => had,
                Pick::Level(l) => l,
            };
            e.given.capabilities.retain(|c| !is_log(c));
            e.given.capabilities.push(log_grant(level));
            e.given.capabilities.sort();
            e.given.off.retain(|c| !is_log(c));
            if pick == Pick::Off {
                e.given.off.push(log_grant(level));
                e.given.off.sort();
            }
        };
        let mut wanted = entry.clone();
        next(&mut wanted);
        if wanted == entry {
            return Ok(());
        }
        if on(&wanted) > on(&entry) {
            let asked = installed::load(&self.data, &installed, id)?
                .manifest
                .capabilities;
            if on(&wanted) > asked.log {
                return Err(Refusal::NotAsked);
            }
            let name = (self.shown_name(id)).unwrap_or_else(|| row.stub.name.clone());
            let name = match self.maker(id) {
                Some(maker) => with_maker(&name, &maker),
                None => name,
            };
            let asks = asks(&name, &wanted.on(), None)?;
            if !asks.iter().all(|a| self.side.confirm(a)) {
                return Err(Refusal::Cancelled);
            }
        }
        self.held(id, || self.change(id, next))
    }

    /// The user's limit for the plugin's database, held between what it uses now and what its
    /// slot allows. Returns the limit in force.
    pub fn set_data_limit(&self, id: &PluginId, bytes: u64) -> Result<u64, Refusal> {
        let _work = self.begin()?;
        let most = self.known(id)?.stub.capabilities.data.unwrap_or(0);
        let installed = self.installed()?;
        let entry = installed.get(id).ok_or(InstalledError::NotInstalled)?;
        entry.given.data_limit.ok_or(Refusal::NotAsked)?;
        let limit = bytes
            .min(most)
            .min(MAX_DATA)
            .max(saved::data_used(&self.data, id));
        self.held(id, || self.change(id, |e| e.given.data_limit = Some(limit)))?;
        Ok(limit)
    }

    /// The address of the server the user enters, for a plugin that was given `user_server`;
    /// `None` takes it away. The plugin is stopped meanwhile and starts afresh. `host` is checked
    /// by the caller and is in no error.
    pub fn set_server(&self, id: &PluginId, host: Option<&str>) -> Result<(), Refusal> {
        let _work = self.begin()?;
        self.known(id)?;
        let installed = self.installed()?;
        let entry = installed.get(id).ok_or(InstalledError::NotInstalled)?;
        let given = Granted::parse(&entry.given.capabilities).unwrap_or_default();
        if !given.has("user_server") {
            return Err(Refusal::NotAsked);
        }
        self.held(id, || {
            self.side.set_server(id, host).map_err(Refusal::Other)
        })
    }

    /// Deletes the plugin's database; the plugin stays.
    pub fn delete_data(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        self.known(id)?;
        self.held(id, || Ok(saved::delete_data(&self.data, id)?))
    }

    /// After a database did not read: an empty one beside it.
    pub fn start_empty(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        self.known(id)?;
        self.held(id, || Ok(saved::start_empty(&self.data, id)?))
    }

    /// Removes the plugin: its package, grants and secrets, and what it saved unless that is
    /// kept. The version floor stays, and so does the day's count of what it sent.
    pub fn uninstall(&self, id: &PluginId, what: Saved) -> Result<(), Refusal> {
        let mut work = self.begin()?;
        *work = None;
        self.uninstall_one(id, what)
    }

    fn uninstall_one(&self, id: &PluginId, what: Saved) -> Result<(), Refusal> {
        self.held(id, || {
            let files = {
                let _files = lock(&self.files);
                let mut installed = Installed::read(&self.data)?;
                if installed.get(id).is_none() {
                    return Err(InstalledError::NotInstalled.into());
                }
                // `removed` ends it again below and tells an error; the code goes either way.
                let _ = self.side.consent_ended(id);
                let files = installed::uninstall(&self.data, &mut installed, id);
                if installed.get(id).is_some() {
                    return Ok(files?);
                }
                // It is off the list: a file that another program holds stops nothing below, and
                // is told at the end.
                files
            };
            let erased = match what {
                Saved::Keep => Ok(()),
                Saved::Delete => saved::delete_saved(&self.data, id),
            };
            if self.private_row(id).is_some() {
                self.free_unused();
            }
            self.side.removed(id).map_err(Refusal::Other)?;
            erased?;
            Ok(files?)
        })
    }

    /// Only a list that does not read is started anew: not one that reads, and not one that
    /// cannot be opened, which may be a good one.
    fn list_is_damaged(&self) -> Result<(), Refusal> {
        match Installed::read(&self.data) {
            Ok(_) => Err(Refusal::ListReads),
            Err(InstalledError::Io(_)) => Err(Refusal::ListNotOpened),
            Err(_) => Ok(()),
        }
    }

    /// For a list of installed plugins that does not read: takes every sandboxed plugin away
    /// and starts a new list. What the old one alone knew is lost, and the dialog says so. What
    /// the plugins saved stays. Refused while the list reads, or cannot be opened.
    pub fn remove_all(&self) -> Result<(), Refusal> {
        let mut work = self.begin()?;
        *work = None;
        self.list_is_damaged()?;
        let index = self.stop_list().map_err(stop_list)?;
        let ask = Ask {
            title: "Remove all sandboxed plugins".into(),
            text: "The list of installed plugins does not read. This removes every sandboxed \
                   plugin and starts a new list. What only the old list knew is lost: what you \
                   allowed each plugin, and which versions were installed before, so an older \
                   version can be installed again if StarOrg still allows it. What the plugins \
                   saved stays."
                .into(),
            yes: "Remove all",
        };
        if !self.side.confirm(&ask) {
            return Err(Refusal::Cancelled);
        }
        let ids = self.all_ids();
        // What takes the old list's place, once that was tried.
        let mut new = None;
        let result = if ids.iter().all(|id| self.side.hold(id)) {
            let floors = self.rows.iter().filter_map(|row| {
                let id = row.slot.id();
                let index_id = IndexId::parse(id.as_str()).ok()?;
                let floor = index.minimum(&index_id, &self.at_build);
                Some((id.clone(), version(floor)))
            });
            let list = Installed::with_floors(floors);
            let _files = lock(&self.files);
            // The dialog can stand open for a long time: the file is judged again.
            self.list_is_damaged().and_then(|()| {
                for id in &ids {
                    // As in `uninstall`.
                    let _ = self.side.consent_ended(id);
                }
                Ok(installed::start_anew(&self.data, new.insert(list))?)
            })
        } else {
            Err(Refusal::StillStopping)
        };
        let removed = |id: &&PluginId| self.side.removed(id).map_err(Refusal::Other);
        let erased = match &result {
            // Every one, also after one that could not.
            Ok(()) => ids.iter().map(removed).fold(Ok(()), Result::and),
            // The new list is there, only a package's file could not be removed.
            Err(_) if new.is_some() && Installed::read(&self.data).ok() == new => {
                ids.iter().map(removed).fold(Ok(()), Result::and)
            }
            Err(_) => Ok(()),
        };
        self.free_unused();
        for id in &ids {
            self.side.resume(id);
        }
        self.side.changed();
        result.and(erased)
    }

    /// For a stop list that is damaged, and only then: a fresh official list, checked as every
    /// read is, takes its place. Every block that still reads is kept ([`IndexState::rescue`]);
    /// what only the damaged file knew is forgotten, and the dialog says so. The damaged file is
    /// kept beside the new one. On every refusal the damaged file is still in its place, so no
    /// plugin starts before the new list is written.
    pub fn repair_stop_list(&self) -> Result<(), Refusal> {
        /// Also when the repair panics: no plugin is held for good.
        struct Resume<'a>(&'a dyn Side, Vec<&'a PluginId>);
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                for id in &self.1 {
                    self.0.resume(id);
                }
                self.0.changed();
            }
        }
        let mut work = self.begin()?;
        *work = None;
        {
            let _files = lock(&self.files);
            IndexState::rescue(&self.data).map_err(stop_list)?;
        }
        let ask = Ask {
            title: "Repair the plugin block list".into(),
            text: "The list of plugin versions that StarOrg has stopped is damaged on this PC, so \
                   no sandboxed plugin runs. This downloads a fresh official list and puts it in \
                   the place of the damaged one. What only the damaged list knew is forgotten: \
                   blocks that are no longer on the official list, except those that can still be \
                   read, and which signed statements were seen before. What you installed and \
                   allowed, and what the plugins saved, stays. A copy of the damaged file is kept, \
                   of a very large one only its beginning. If the fresh list cannot be read and \
                   checked, nothing is changed."
                .into(),
            yes: "Repair",
        };
        if !self.side.confirm(&ask) {
            return Err(Refusal::Cancelled);
        }
        let ids = self.index_ids();
        let read = self.side.read_index(&ids).ok_or(Refusal::NoList)?;
        let resume = Resume(self.side.as_ref(), self.all_ids());
        if !resume.1.iter().all(|id| self.side.hold(id)) {
            return Err(Refusal::StillStopping);
        }
        {
            let _files = lock(&self.files);
            // The dialog can stand open for a long time: the file is judged again.
            let mut state = IndexState::rescue(&self.data).map_err(stop_list)?;
            let keys = |id: &IndexId| self.statement_keys(id);
            let no_room = || Refusal::Other("The fresh list has too many entries.".into());
            let valid =
                take_read(&mut state, &read, keys, self.side.now()).map_err(|_| no_room())?;
            // The statements seen before are gone, so this read has to bring them: one for each
            // plugin it lists, and none that is refused.
            let found = read.statements.iter().map(|s| &s.id);
            let listed = ids.iter().filter(|id| read.index.plugins.contains_key(*id));
            if !found.chain(listed).all(|id| valid.contains(id)) {
                return Err(Refusal::NoList);
            }
            state.replace_damaged(&self.data).map_err(|e| match e {
                StateError::TooManyBlocks => no_room(),
                StateError::Io(_) => {
                    Refusal::Other("The new plugin block list could not be written.".into())
                }
                e => stop_list(e),
            })?;
            self.release_listed(&state);
        }
        self.apply_blocks();
        Ok(())
    }

    // -----------------------------------------------------------------------------------
    // The user's signing keys (spec 22.15)
    // -----------------------------------------------------------------------------------

    fn key_store(&self) -> Result<&KeyStore, Refusal> {
        let private = self.private.as_ref();
        Ok(&private.ok_or(PrivateError::NotTaken)?.keys)
    }

    /// The user's keys and what they signed, for the page. `None`: this app takes no private
    /// plugins. A keyring that gave no answer is not asked again by it: the page reads this
    /// whenever the plugin list changes.
    pub fn private_list(&self) -> Option<Result<PrivateList, Unread>> {
        Some(self.private.as_ref()?.keys.read())
    }

    /// "Try again" at a keyring that gave no answer: it is asked once more, and what waits for it
    /// is looked at again.
    pub fn retry_keys(&self) -> Result<(), Refusal> {
        let keys = self.key_store()?;
        keys.ask_again();
        // Here, not in the plugin host's pass that follows.
        let _ = keys.read();
        self.side.changed();
        Ok(())
    }

    /// Adds a signing key, after the dialog that says what it lets in.
    pub fn add_key(&self, text: &str, label: &str) -> Result<KeyId, Refusal> {
        let _work = self.begin()?;
        let keys = self.key_store()?;
        keys.ask_again();
        let key = keys.check_key(text, label, self.side.now())?;
        let ask = Ask {
            title: "Trust this maker?".into(),
            text: format!(
                "Key {}, \"{}\".\nFingerprint (SHA-256) {}\n\nWhoever holds the private half of this key can make plugins \
                 that this PC will install. StarOrg has not seen or checked those plugins and \
                 cannot stop them. After you approve it at install, such a plugin can read the \
                 game's log with your handle and other players' names, send that to an internet \
                 address it names, and sign you in there.\n\nOnly add your own key, or \
                 one of somebody you trust.",
                key.id,
                key.label,
                key.fingerprint()
            ),
            yes: "Trust this maker",
        };
        if !self.side.confirm(&ask) {
            return Err(Refusal::Cancelled);
        }
        let id = key.id;
        keys.add_key(key)?;
        self.side.changed();
        Ok(id)
    }

    /// Removes a signing key and uninstalls what it signed. The version floors stay.
    pub fn remove_key(&self, id: KeyId, what: Saved) -> Result<(), Refusal> {
        let mut work = self.begin()?;
        *work = None;
        let keys = self.key_store()?;
        keys.ask_again();
        let list = keys.read().map_err(PrivateError::from)?;
        let label = &list.key(id).ok_or(PrivateError::NoSuchKey)?.label;
        // A key can always be taken away, also when nobody can say what it signed.
        let signed = self.installed_private(|k| k == id).ok();
        let what_goes = match signed.as_ref().map(Vec::len) {
            None => "The list of installed plugins does not read, so what this key signed is not \
                     uninstalled now. It does not run any more."
                .into(),
            Some(0) => "No plugin signed with it is installed.".into(),
            Some(1) => format!(
                "1 plugin signed with it is stopped and uninstalled now, and its sign-in is \
                 deleted. {}",
                Self::saved_text(what)
            ),
            Some(n) => format!(
                "{n} plugins signed with it are stopped and uninstalled now, and their sign-ins \
                 are deleted. {}",
                Self::saved_text(what)
            ),
        };
        let ask = Ask {
            title: "Remove this maker's key?".into(),
            text: format!("Remove the key \"{label}\" ({id})?\n\n{what_goes}"),
            yes: match (signed.as_ref().is_none_or(Vec::is_empty), what) {
                (true, _) => "Remove",
                (false, Saved::Keep) => "Remove, keep saved data",
                (false, Saved::Delete) => "Remove, delete saved data",
            },
        };
        if !self.side.confirm(&ask) {
            return Err(Refusal::Cancelled);
        }
        // The key first: whatever fails below, what it signed does not run any more.
        keys.remove_key(id)?;
        match signed {
            Some(signed) => self.uninstall_all(&signed, what),
            None => {
                self.side.changed();
                Err(Refusal::Other(NOT_UNINSTALLED.into()))
            }
        }
    }

    /// For a list of keys that was changed or does not read: a new one without any key. Every
    /// private plugin is uninstalled.
    pub fn start_keys_anew(&self, what: Saved) -> Result<(), Refusal> {
        let mut work = self.begin()?;
        *work = None;
        let keys = self.key_store()?;
        keys.ask_again();
        match keys.read() {
            Ok(_) => return Err(PrivateError::NotDamaged.into()),
            Err(Unread::Damaged) => {}
            Err(e) => return Err(PrivateError::from(e).into()),
        }
        let saved = match what {
            Saved::Keep if self.keeps_nobodys() => {
                "What was saved on this PC stays, but this list does not say any more which plugin \
                 all of it is from. No plugin gets that data back. It keeps a place for private \
                 plugins in use until you delete it under \"Data of removed plugins\"."
            }
            _ => Self::saved_text(what),
        };
        let ask = Ask {
            title: "Start the list of makers anew".into(),
            text: format!(
                "The list of the makers you trust was changed by something else than StarOrg \
                 Codex, or does not read. This removes every maker from the list and \
                 uninstalls every private plugin; their sign-ins are deleted. {saved} You can \
                 install your plugins again afterwards."
            ),
            yes: match what {
                Saved::Keep => "Start anew, keep saved data",
                Saved::Delete => "Start anew, delete saved data",
            },
        };
        if !self.side.confirm(&ask) {
            return Err(Refusal::Cancelled);
        }
        keys.start_anew()?;
        let Ok(installed) = self.installed_private(|_| true) else {
            self.side.changed();
            return Err(Refusal::Other(NOT_UNINSTALLED.into()));
        };
        self.uninstall_all(&installed, what)
    }

    /// Would starting the damaged key list anew leave saved data that no plugin gets back,
    /// because its row does not read either?
    pub fn keeps_nobodys(&self) -> bool {
        let Some(private) = &self.private else {
            return false;
        };
        let saved = saved::saved_ids(&self.data);
        let mut rows = self.private_ids().filter(|id| saved.contains(id));
        rows.any(|id| !private.keys.keeps_owner(id))
    }

    const fn saved_text(what: Saved) -> &'static str {
        match what {
            Saved::Keep => "What was saved on this PC stays.",
            Saved::Delete => "What was saved on this PC is deleted too.",
        }
    }

    /// The private slots whose installed plugin one of the keys signed.
    fn installed_private(&self, by: impl Fn(KeyId) -> bool) -> Result<Vec<PluginId>, Refusal> {
        let installed = self.installed()?;
        let all = installed.plugins();
        let of = all.filter(|(_, e)| e.signer.is_private() && by(e.signer.key_id()));
        Ok(of.map(|(id, _)| id.clone()).collect())
    }

    /// Every one, also after one that could not. The first error is told.
    fn uninstall_all(&self, ids: &[PluginId], what: Saved) -> Result<(), Refusal> {
        let all = ids.iter().map(|id| self.uninstall_one(id, what));
        let result = all.fold(Ok(()), Result::and);
        self.side.changed();
        result
    }

    // -----------------------------------------------------------------------------------
    // What the pages show
    // -----------------------------------------------------------------------------------

    /// What removed plugins left on this PC.
    pub fn kept(&self) -> Vec<Kept> {
        let Ok(installed) = self.installed() else {
            return Vec::new();
        };
        saved::saved_ids(&self.data)
            .into_iter()
            .filter(|id| installed.get(id).is_none() && self.was_sandboxed(&installed, id))
            .map(|id| Kept {
                bytes: saved::saved_size(&self.data, &id),
                id,
            })
            .collect()
    }

    /// Built-in plugins keep a key-value file in the same folder.
    fn was_sandboxed(&self, installed: &Installed, id: &PluginId) -> bool {
        self.known(id).is_ok() || installed.seen(id).is_some() || saved::has_data(&self.data, id)
    }

    /// Deletes what a removed plugin left.
    pub fn delete_kept(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        let installed = self.installed()?;
        if installed.get(id).is_some() || !self.was_sandboxed(&installed, id) {
            return Err(Refusal::NotRemoved);
        }
        saved::delete_saved(&self.data, id)?;
        if self.private_row(id).is_some() {
            self.free_unused();
        }
        self.side.changed();
        Ok(())
    }

    /// Everything a page says about the installed `id`; `None`: it is not installed. With a
    /// damaged stop list it says nothing of the official list.
    pub fn view(&self, id: &PluginId) -> Option<InstalledView> {
        let installed = self.installed().ok()?;
        let entry = installed.get(id)?.clone();
        let index = {
            let _files = lock(&self.files);
            IndexState::load(&self.data).unwrap_or_default()
        };
        let index_id = IndexId::parse(id.as_str()).ok()?;
        // Whatever a list says under a private slot's id is about another plugin.
        let private = entry.signer.is_private();
        let listing = index.listing(&index_id).filter(|_| !private);
        let minimum = index.minimum(&index_id, &self.at_build);
        let update = listing
            .and_then(|l| l.newest_installable(minimum, self.app))
            .filter(|n| {
                let v = version(n.version);
                v > entry.version
                    || (v == entry.version
                        && !entry.given.listed
                        && n.sha256_bytes() != entry.sha256)
            });
        let asks = self.asks(&installed, id, &entry);
        let schema = asks.as_ref().map_or(1, |a| a.data_schema);
        let data = match entry.given.data_limit {
            Some(limit) => Some((limit, schema)),
            // An earlier version's. Which schema it has says nothing any more.
            None => saved::has_data(&self.data, id).then_some((0, u32::MAX)),
        };
        let data = data.map(|(limit, schema)| DataView {
            used: saved::data_used(&self.data, id),
            limit,
            asked: Granted::parse(&entry.given.capabilities)
                .ok()
                .and_then(|g| g.data())
                .unwrap_or(0),
            state: saved::data_state(&self.data, id, schema),
        });
        let at = IndexVersion::new(
            entry.version.major,
            entry.version.minor,
            entry.version.patch,
        );
        let in_list = listing.and_then(|l| l.entry(at));
        Some(InstalledView {
            published: matches!(copy_of(&entry, listing), InList::Listed),
            update: update.map(|n| version(n.version)),
            not_offered: listing.is_none() && index.last_good_read.is_some() && !private,
            yanked: in_list.is_some_and(|e| e.yanked && e.sha256_bytes() == entry.sha256),
            asks,
            data,
            saved: saved::saved_size(&self.data, id),
            entry,
        })
    }

    /// What the app calls the private plugin in the slot `id` (spec 22.15.14): its own name, with
    /// the slot's number when the other one has the same. `None`: the slot's fixed name, for an
    /// empty slot, a package that does not read or is not the one on the key list, and a name that
    /// could mislead. Fit for the plugin host's thread.
    pub fn shown_name(&self, id: &PluginId) -> Option<String> {
        let (installed, list) = self.private_lists(id)?;
        let name = self.own_name(&installed, &list, id)?;
        Some(self.beside_the_other(name, &installed, &list, id))
    }

    /// The user's label of the key that signed the private plugin in the slot `id`.
    pub fn maker(&self, id: &PluginId) -> Option<String> {
        let (installed, list) = self.private_lists(id)?;
        let key = installed.get(id)?.signer.key_id();
        Some(list.key(key)?.label.clone())
    }

    /// Both lists, when a private plugin is in the slot `id`: the keyring is asked only for one
    /// that is there.
    fn private_lists(&self, id: &PluginId) -> Option<(Installed, PrivateList)> {
        self.private_row(id)?;
        let installed = self.installed().ok()?;
        installed.get(id)?;
        let list = self.private.as_ref()?.keys.read().ok()?;
        Some((installed, list))
    }

    /// The name of the installed package itself, whatever the other slot has.
    fn own_name(&self, installed: &Installed, list: &PrivateList, id: &PluginId) -> Option<String> {
        let entry = installed.get(id)?;
        // The very file the user said yes to.
        list.in_slot(id)
            .filter(|p| p.key == entry.signer.key_id() && p.floor_sha256 == entry.sha256)?;
        let declared = self.asks(installed, id, entry)?.own_name?;
        self.private.as_ref()?.names.shown(&declared)
    }

    fn beside_the_other(
        &self,
        name: String,
        installed: &Installed,
        list: &PrivateList,
        id: &PluginId,
    ) -> String {
        let same = (self.private_ids())
            .filter(|other| *other != id)
            .filter_map(|other| self.own_name(installed, list, other))
            .any(|other| names::alike(&other, &name));
        let place = self.private_ids().position(|i| i == id);
        match place.filter(|_| same) {
            Some(at) => names::numbered(&name, at + 1),
            None => name,
        }
    }

    /// The names a review gives the private `package`: once it is installed, and the one of the
    /// version it replaces when that is another.
    fn names_of(
        &self,
        package: &Package,
        old: Option<&Package>,
        installed: &Installed,
        stub: &Manifest,
    ) -> Result<(String, Option<String>), Refusal> {
        let private = self.private.as_ref().ok_or(PackageError::UnknownKey)?;
        let list = private.keys.read().map_err(PrivateError::from)?;
        let name = |p: &Package| match p.own_name().and_then(|n| private.names.shown(n)) {
            Some(name) => self.beside_the_other(name, installed, &list, &stub.id),
            None => stub.name.clone(),
        };
        let now = name(package);
        let was = old.map(name).filter(|was| *was != now);
        Ok((now, was))
    }

    /// The switches the installed private plugin `id` brings. Fit for the plugin host's thread.
    pub fn options(&self, id: &PluginId) -> Vec<SettingField> {
        let Ok(installed) = self.installed() else {
            return Vec::new();
        };
        let entry = installed.get(id).filter(|e| e.signer.is_private()).cloned();
        let asks = entry.and_then(|e| self.asks(&installed, id, &e));
        asks.map(|a| a.options).unwrap_or_default()
    }

    /// Read from the package once for each hash.
    fn asks(&self, installed: &Installed, id: &PluginId, entry: &InstalledEntry) -> Option<Asks> {
        let mut cached = lock(&self.asks);
        if let Some((.., asks)) = cached
            .iter()
            .find(|(i, h, _)| i == id && *h == entry.sha256)
        {
            return asks.clone();
        }
        let asks = installed::load(&self.data, installed, id).ok().map(|p| {
            let c = &p.manifest.capabilities;
            let count = |k| p.content().iter().filter(|i| i.kind == k).count();
            Asks {
                log: c.log,
                memory: c.memory,
                data: c.data,
                data_schema: c.data_schema,
                content: ContentGrant::ALL.map(count),
                options: match p.signer.is_private() {
                    true => p.manifest.settings.clone(),
                    false => Vec::new(),
                },
                own_name: p.own_name().map(str::to_string),
            }
        });
        cached.retain(|(i, ..)| i != id);
        // One that did not read is tried again.
        if asks.is_some() {
            cached.push((id.clone(), entry.sha256, asks.clone()));
        }
        asks
    }
}

#[cfg(test)]
#[path = "installer_tests.rs"]
mod tests;
