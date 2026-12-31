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
//! What the app has to do itself (dialogs, requests, stopping a runner, secrets) is [`Side`].
//! No text here holds a path, a host name or a byte of a package.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use starorg_core::source::plugin_index::{
    AtBuild, IndexId, IndexRead, IndexState, IndexVersion, PluginSource, StateError,
};
use starorg_plugin_api::manifest::MAX_DATA;
use starorg_plugin_api::{ContentGrant, LogGrant, PluginId, Version};

use crate::bundle;
use crate::installed::{self, Given, Installed, InstalledEntry, InstalledError, Origin};
use crate::package::{
    MAX_PACKED, MAX_SIGNATURE, Package, PluginKeys, Slot, read_file_package, read_package_within,
};
use crate::review::{Ask, Facts, Pick, Refusal, Review, asks, given, log_grant, review};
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
    /// What the user allowed this plugin's code beyond its grants is over: an update, a block, a
    /// removal or the install after one. For the relay that ends sharing. Called again for as long as a block
    /// stands. An error, a text for the window: it is not over on disk, and nothing is installed.
    fn consent_ended(&self, id: &PluginId) -> Result<(), String>;
    /// The plugin is gone: its switch goes off and its secrets are deleted. An error is a text
    /// for the window.
    fn removed(&self, id: &PluginId) -> Result<(), String>;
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
    /// Themes, widgets and layouts.
    pub content: [usize; 3],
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
            at_build,
            app,
            side,
            work: Mutex::default(),
            numbers: std::sync::atomic::AtomicU64::new(1),
            files: Mutex::default(),
            asks: Mutex::default(),
        }
    }

    pub fn data(&self) -> &Path {
        &self.data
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
        let index = IndexState::load(&self.data).map_err(stop_list)?;
        Ok((installed, index))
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
                    !e.given.listed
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

    /// Is a read of the official list due? Never without a plugin that is installed.
    pub fn refresh_due(&self) -> bool {
        let Ok((installed, index)) = self.state() else {
            return false;
        };
        let any = installed.plugins().next().is_some();
        any && starorg_core::source::plugin_index::read_due(
            self.side.now(),
            index.last_good_read,
            index.last_failed_read,
        )
    }

    /// May the package of `id` run now?
    pub fn package_state(&self, id: &PluginId) -> PackageState {
        let keys = (self.row(id)).map_or_else(|_| Vec::new(), |r| r.slot.keys.ids());
        let _files = lock(&self.files);
        let installed = Installed::read(&self.data);
        let index = IndexState::load(&self.data);
        package_state(
            id,
            &PackageFacts {
                installed: installed.as_ref(),
                index: index.as_ref(),
                at_build: &self.at_build,
                app: self.app,
                keys: &keys,
                now: self.side.now(),
                developer: self.side.developer(),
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
        self.pend(&mut work, package, Origin::Index, true)
    }

    /// Reviews the file the user picked in the system's file dialog.
    pub fn review_file(&self, path: &Path) -> Result<Ticket, Refusal> {
        self.review_bundle(&bundle::read_file(path)?)
    }

    /// Reviews a file that is already read.
    pub fn review_bundle(&self, bytes: &[u8]) -> Result<Ticket, Refusal> {
        let b = bundle::read_bundle(bytes)?;
        let package = read_file_package(&b.package, &b.signature, &self.slots)?;
        self.review_package(package)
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
        self.pend(&mut work, package, Origin::File, read_now)
    }

    fn pend(
        &self,
        work: &mut Option<Pending>,
        package: Package,
        origin: Origin,
        read_now: bool,
    ) -> Result<Ticket, Refusal> {
        let review = self.look(&package, origin, read_now)?.1;
        let number = (self.numbers).fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *work = Some(Pending {
            number,
            made: self.side.now(),
            package,
            origin,
            read_now,
        });
        Ok(Ticket { number, review })
    }

    /// The review from both files as they are now.
    fn look(
        &self,
        package: &Package,
        origin: Origin,
        read_now: bool,
    ) -> Result<(Installed, Review), Refusal> {
        let (installed, index) = self.state()?;
        let row = self.row(package.id())?;
        // A copy that does not read can be updated; then every document counts as new.
        let old = installed::load(&self.data, &installed, package.id()).ok();
        let review = review(
            package,
            origin,
            &Facts {
                name: &row.slot.stub.name,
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
            let asks = asks(&review.name, &on, old.map(|_| p.package.version()))?;
            Ok((given, asks))
        };
        let (installed, review) = self.look(&p.package, p.origin, p.read_now)?;
        let (approved, asks) = what(&installed, &review)?;
        if !asks.iter().all(|a| self.side.confirm(a)) {
            return Err(Refusal::Cancelled);
        }
        self.held(&id, || {
            // A dialog can stand open for a long time: a block or a listing that came meanwhile
            // decides, and what was approved must still be what is written.
            let (mut installed, review) = self.look(&p.package, p.origin, p.read_now)?;
            if what(&installed, &review)? != (approved.clone(), asks) {
                return Err(Refusal::TicketOver);
            }
            // Every way from one code to another comes past here, so no consent goes over to it.
            // Also after a removal, which may not have been able to end it.
            if installed.get(&id).is_some() || installed.seen(&id).is_some() {
                self.side.consent_ended(&id).map_err(Refusal::Other)?;
            }
            let _files = lock(&self.files);
            installed::install(&self.data, &mut installed, &p.package, approved)?;
            Ok(())
        })?;
        Ok(id)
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
        let row = self.row(id)?;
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
            let asks = asks(&row.slot.stub.name, &wanted.on(), None)?;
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
        let most = self.row(id)?.slot.stub.capabilities.data.unwrap_or(0);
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

    /// Deletes the plugin's database; the plugin stays.
    pub fn delete_data(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        self.row(id)?;
        self.held(id, || Ok(saved::delete_data(&self.data, id)?))
    }

    /// After a database did not read: an empty one beside it.
    pub fn start_empty(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        self.row(id)?;
        self.held(id, || Ok(saved::start_empty(&self.data, id)?))
    }

    /// Removes the plugin: its package, grants and secrets, and what it saved unless that is
    /// kept. The version floor stays, and so does the day's count of what it sent.
    pub fn uninstall(&self, id: &PluginId, what: Saved) -> Result<(), Refusal> {
        let mut work = self.begin()?;
        *work = None;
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
        let index = IndexState::load(&self.data).map_err(stop_list)?;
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
        let ids: Vec<&PluginId> = self.rows.iter().map(|r| r.slot.id()).collect();
        // What takes the old list's place, once that was tried.
        let mut new = None;
        let result = if ids.iter().all(|id| self.side.hold(id)) {
            let floors = ids.iter().filter_map(|id| {
                let index_id = IndexId::parse(id.as_str()).ok()?;
                let floor = index.minimum(&index_id, &self.at_build);
                Some(((*id).clone(), version(floor)))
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
        let held: Vec<&PluginId> = self.rows.iter().map(|r| r.slot.id()).collect();
        let resume = Resume(self.side.as_ref(), held);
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
        self.row(id).is_ok() || installed.seen(id).is_some() || saved::has_data(&self.data, id)
    }

    /// Deletes what a removed plugin left.
    pub fn delete_kept(&self, id: &PluginId) -> Result<(), Refusal> {
        let _work = self.begin()?;
        let installed = self.installed()?;
        if installed.get(id).is_some() || !self.was_sandboxed(&installed, id) {
            return Err(Refusal::NotRemoved);
        }
        saved::delete_saved(&self.data, id)?;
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
        let listing = index.listing(&index_id);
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
            not_offered: listing.is_none() && index.last_good_read.is_some(),
            yanked: in_list.is_some_and(|e| e.yanked && e.sha256_bytes() == entry.sha256),
            asks,
            data,
            saved: saved::saved_size(&self.data, id),
            entry,
        })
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
