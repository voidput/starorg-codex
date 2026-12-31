//! What is installed under `<data>/plugins`, and may it run: `installed.toml` and the stop list
//! (`index-state.json`), read again when a file changed. Read only; [`super::install`] writes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use starorg_core::source::plugin_index::{AtBuild, IndexState, StateError, state_path};
use starorg_plugin_api::manifest::{LinkDecl, OpenDecl, SignIn, ValueDecl};
use starorg_plugin_api::{Manifest, PluginId, Version, within_ceiling};
use starorg_plugin_host::content::ContentItem;
use starorg_plugin_host::installed::{self, Installed, InstalledError, installed_path};
use starorg_plugin_host::package::{KeyId, Member, Package, PackageError};
use starorg_plugin_host::private::{KeyStore, Unread, is_private_slot};
use starorg_plugin_host::sandbox::{Failure, PackageFacts, PackageState, package_state, values};
use starorg_plugin_wasm::{LoadError, Module};

use super::engine::{Loaded, load_failure};
use super::slots::{DEFAULT_MEMORY, SlotDef};

const TOO_MUCH: &str = "it asks for more than this app allows it";

type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Both files as last read.
struct Seen {
    stamps: [Stamp; 2],
    installed: Result<Installed, InstalledError>,
    index: Result<IndexState, StateError>,
}

/// The files are not the ones the user installed.
pub const CHANGED_FILE: Failure = Failure::Load("its files changed after it was installed");

/// Is the plugin Developer tools on? Asked at every look.
pub type Developer = Arc<dyn Fn() -> bool + Send + Sync>;

pub struct Packages {
    data: Option<PathBuf>,
    developer: Developer,
    /// The key ids of every row.
    keys: BTreeMap<PluginId, Vec<KeyId>>,
    /// There is a row for the official list's plugins. Without one the stop list decides nothing
    /// and nothing can repair it, so its file is not read.
    listed: bool,
    /// The user's own keys; `None`: this app takes no private plugins.
    private: Option<Arc<KeyStore>>,
    seen: Mutex<Option<Seen>>,
    /// Stopped while their files or grants change.
    changing: Mutex<BTreeSet<PluginId>>,
}

/// An installed package that was read and checked.
pub struct Checked {
    /// Of the package file all of this was read from.
    sha256: [u8; 32],
    manifest: Manifest,
    /// `None`: a package of content only.
    wasm: Option<Vec<u8>>,
    content: Vec<ContentItem>,
    /// The id inside a private plugin's package.
    own: Option<PluginId>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Seen {
    fn could_not_open(&self) -> bool {
        matches!(self.installed, Err(InstalledError::Io(_)))
            || matches!(self.index, Err(StateError::Io(_)))
    }
}

impl Packages {
    pub fn new(
        data: Option<PathBuf>,
        developer: Developer,
        slots: &'static [SlotDef],
        private: Option<Arc<KeyStore>>,
    ) -> Packages {
        let keys = slots.iter().filter_map(|s| {
            let ids = s.keys.iter().filter_map(|k| KeyId::of_public_key(k));
            Some((PluginId::parse(s.id).ok()?, ids.collect()))
        });
        Packages {
            data,
            developer,
            keys: keys.collect(),
            listed: slots.iter().any(|s| !s.is_private()),
            private,
            seen: Mutex::default(),
            changing: Mutex::default(),
        }
    }

    pub fn data(&self) -> Option<&Path> {
        self.data.as_deref()
    }

    pub fn private_keys(&self) -> Option<&Arc<KeyStore>> {
        self.private.as_ref()
    }

    pub fn developer(&self) -> bool {
        (self.developer)()
    }

    /// While `on`, `id` may not run, whatever its package is.
    pub fn set_changing(&self, id: &PluginId, on: bool) {
        let mut changing = lock(&self.changing);
        if on {
            changing.insert(id.clone());
        } else {
            changing.remove(id);
        }
    }

    pub fn is_changing(&self, id: &PluginId) -> bool {
        lock(&self.changing).contains(id)
    }

    /// Both files are read again at the next look, also when a change left their time and size.
    pub fn forget(&self) {
        *lock(&self.seen) = None;
    }

    fn seen(&self, data: &Path) -> MutexGuard<'_, Option<Seen>> {
        let mut seen = lock(&self.seen);
        // Before the read: a change during it is read again next time.
        let stamps = [stamp(&installed_path(data)), stamp(&state_path(data))];
        // A file that could not be opened (on Windows another program can hold it for a moment) is
        // tried again at every look: its time and size do not change when it is free again.
        if (seen.as_ref()).is_none_or(|s| s.stamps != stamps || s.could_not_open()) {
            *seen = Some(Seen {
                stamps,
                installed: Installed::read(data),
                index: match self.listed {
                    true => IndexState::load(data),
                    false => Ok(IndexState::default()),
                },
            });
        }
        seen
    }

    /// May the package of `id` run now?
    pub fn state(&self, id: &PluginId) -> PackageState {
        if self.is_changing(id) {
            return PackageState::Changing;
        }
        // Not while the files are held: it reads the app's settings.
        let developer = self.developer();
        let Some(data) = &self.data else {
            return PackageState::NotInstalled;
        };
        // The keyring is asked for a private plugin that is there and may run, and never while the
        // files are held.
        let private = self.private.as_ref();
        let private = (private.filter(|_| is_private_slot(id.as_str()))).map(|keys| {
            if developer && self.is_installed(id) {
                keys.read()
            } else {
                // Not asked: "not installed" and "needs Developer tools" come before it.
                Err(Unread::NotOpened)
            }
        });
        let seen = self.seen(data);
        let Some(s) = seen.as_ref() else {
            return PackageState::InstalledListUnreadable;
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let state = package_state(
            id,
            &PackageFacts {
                installed: s.installed.as_ref(),
                index: s.index.as_ref(),
                at_build: &AtBuild::COMPILED,
                app: super::app_version(),
                keys: self.keys.get(id).map_or(&[], Vec::as_slice),
                now: now.map_or(0, |d| d.as_secs()),
                developer,
                private: private.as_ref().map(|p| p.as_ref().map_err(|e| *e)),
            },
        );
        // There is no official list yet for a package made on this PC. Every other rule, a block
        // among them, was asked before the age of the list.
        #[cfg(feature = "local-package")]
        if developer && state == PackageState::ListTooOld {
            return PackageState::Ready;
        }
        state
    }

    /// The stop list is damaged, so that a repair would take it. Not one that a newer app wrote,
    /// or that cannot be opened, and none in an app without a row for the official list's plugins.
    pub fn stop_list_damaged(&self) -> bool {
        let Some(data) = &self.data else {
            return false;
        };
        let seen = self.seen(data);
        seen.as_ref()
            .is_some_and(|s| matches!(s.index, Err(StateError::Damaged)))
    }

    /// The strings of the grants that are given and on.
    pub fn grants(&self, id: &PluginId) -> Vec<String> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let seen = self.seen(data);
        let entry = seen
            .as_ref()
            .and_then(|s| s.installed.as_ref().ok()?.get(id));
        entry.map(|e| e.on()).unwrap_or_default()
    }

    /// Something is in the slot of `id`, whether or not it may run.
    pub fn is_installed(&self, id: &PluginId) -> bool {
        self.installed_file(id).is_some()
    }

    /// `installed.toml` does not read: what is installed is not known.
    pub fn list_unreadable(&self) -> bool {
        let Some(data) = &self.data else {
            return false;
        };
        let seen = self.seen(data);
        seen.as_ref().is_some_and(|s| s.installed.is_err())
    }

    /// Which file of the package of `id` is installed.
    pub fn installed_file(&self, id: &PluginId) -> Option<[u8; 32]> {
        let seen = self.seen(self.data.as_ref()?);
        let entry = seen.as_ref()?.installed.as_ref().ok()?.get(id);
        Some(entry?.sha256)
    }

    /// The user's limit for the id's database, in bytes.
    pub fn data_limit(&self, id: &PluginId) -> Option<u64> {
        let seen = self.seen(self.data.as_ref()?);
        let entry = seen.as_ref()?.installed.as_ref().ok()?.get(id);
        entry?.given.data_limit
    }

    /// Reads the installed package with every check of [`installed::load`] and holds it to the
    /// slot's stub, its cap of the code and this app's version. `stub`: the slot's, parsed.
    pub fn check(&self, slot: &SlotDef, stub: &Manifest) -> Result<Checked, Failure> {
        let not_installed = Failure::Load("it is not installed");
        let data = self.data.as_ref().ok_or(not_installed)?;
        let list = match self.seen(data).as_ref().map(|s| s.installed.clone()) {
            Some(Ok(list)) => list,
            _ => return Err(Failure::Load("the list of installed plugins does not read")),
        };
        let package = installed::load(data, &list, &stub.id).map_err(|e| {
            Failure::Load(match e {
                InstalledError::ChangedFile => return CHANGED_FILE,
                InstalledError::NotInstalled => "it is not installed",
                InstalledError::NotUnderData => "a link is in the way in the plugins folder",
                _ => "its files do not read",
            })
        })?;
        if slot.is_private() {
            self.check_private(&package, &stub.id)?;
        } else {
            within_ceiling(&package.manifest, stub).map_err(|_| Failure::Load(TOO_MUCH))?;
        }
        // Installed by a newer app than this one.
        let v = super::app_version();
        if !(package.manifest).fits_app(Version::new(v.major, v.minor, v.patch)) {
            return Err(Failure::Load("it needs a newer version of StarOrg Codex"));
        }
        let wasm = package.member(Member::Wasm).map(<[u8]>::to_vec);
        if wasm.as_ref().is_some_and(|w| w.len() > slot.wasm) {
            return Err(load_failure(LoadError::TooLarge));
        }
        Ok(Checked {
            sha256: package.sha256,
            content: package.content().to_vec(),
            own: package.own_id().cloned(),
            manifest: package.manifest,
            wasm,
        })
    }

    /// A private package is held to the compiled maximum again, and is the one the user reviewed
    /// for this slot.
    fn check_private(&self, package: &Package, slot: &PluginId) -> Result<(), Failure> {
        let limits = &super::private::LIMITS;
        limits.check(package).map_err(|e| match e {
            PackageError::CodeTooBig => load_failure(LoadError::TooLarge),
            _ => Failure::Load(TOO_MUCH),
        })?;
        let list = self.private.as_ref().and_then(|k| k.read().ok());
        let there = list.as_ref().and_then(|l| l.in_slot(slot));
        if there
            .is_none_or(|p| package.own_id() != Some(&p.own_id) || package.sha256 != p.floor_sha256)
        {
            return Err(Failure::Load(
                "it is not the plugin that was installed here",
            ));
        }
        Ok(())
    }

    /// [`Self::check`], and its code loaded.
    pub fn load(&self, slot: &SlotDef, stub: &Manifest) -> Result<Loaded, Failure> {
        let Checked { manifest, wasm, .. } = self.check(slot, stub)?;
        // The package reader lets only a package of content go without it.
        let wasm = wasm.ok_or(Failure::Load("it has no code"))?;
        let module = Module::load_capped(&wasm, memory_cap(slot, &manifest));
        Ok(Loaded {
            module: module.map_err(load_failure)?,
            manifest,
        })
    }
}

impl Checked {
    /// The highest schema number of its database that the package knows.
    /// Where the package signs in, when it names the host itself.
    pub fn sign_in(&self) -> Option<&SignIn> {
        self.manifest.sign_in.as_ref()
    }

    pub fn data_schema(&self) -> u32 {
        self.manifest.capabilities.data_schema
    }

    /// Whose its value ids are.
    pub fn slug(&self) -> Option<String> {
        values::slug_of(self.own.as_ref(), &self.manifest.id)
    }

    /// What the ids of its documents are made of: a private plugin's own id, so that a design
    /// finds them again in the other place.
    pub fn names_documents(&self) -> &str {
        self.own.as_ref().unwrap_or(&self.manifest.id).as_str()
    }

    /// The keys of a private plugin's own switches.
    pub fn switches(&self) -> Vec<String> {
        let own = self.own.is_some().then_some(&self.manifest.settings);
        own.into_iter().flatten().map(|f| f.key.clone()).collect()
    }

    /// The live values it declares, in name order.
    pub fn values(&self) -> &[ValueDecl] {
        &self.manifest.values
    }

    /// Which file this is. [`Packages::installed_file`] may be a newer one already.
    pub fn file(&self) -> [u8; 32] {
        self.sha256
    }

    /// The links it takes, in name order.
    pub fn links(&self) -> &[LinkDecl] {
        &self.manifest.links
    }

    /// The buttons on its page, in name order.
    pub fn opens(&self) -> &[OpenDecl] {
        &self.manifest.opens
    }

    /// Its cockpit content, sorted by kind and name.
    pub fn content(&self) -> &[ContentItem] {
        &self.content
    }

    pub fn has_code(&self) -> bool {
        self.wasm.is_some()
    }
}

/// What the package asks, or 16 MiB, and never more than its row allows.
fn memory_cap(slot: &SlotDef, manifest: &Manifest) -> usize {
    let asked = manifest.capabilities.memory;
    let asked = asked.map_or(DEFAULT_MEMORY, |n| usize::try_from(n).unwrap_or(usize::MAX));
    asked.min(slot.memory)
}
