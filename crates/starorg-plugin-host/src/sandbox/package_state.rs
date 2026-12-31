//! May the package of a slot run now? From the installed list, the stop list and what the
//! official list said, all already read: no file here.

use starorg_core::source::plugin_index::{
    AtBuild, IndexEntry, IndexId, IndexState, IndexVersion, Listing, PluginState as Listed,
    ReasonCode, StateError,
};
use starorg_plugin_api::{PluginId, Readiness, Reason, SetupTarget};

use super::grants::Granted;
use crate::installed::{Installed, InstalledEntry, InstalledError};
use crate::package::KeyId;
use crate::private::{PrivateList, Unread};

/// The state of a slot's package. Each but `Ready` has a fixed code and text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageState {
    Ready,
    NotInstalled,
    /// By the stop list or this app release. No override.
    BlockedByStarorg(ReasonCode),
    /// It can send data off this PC and the stop list was not read for 7 days.
    ListTooOld,
    /// `index-state.json` does not read: no sandboxed plugin runs, since no block is known.
    /// A connection does not help; a damaged file is repaired by the user.
    StopListUnreadable,
    /// A newer app wrote `index-state.json`: no sandboxed plugin runs. No repair takes it.
    StopListNewer,
    /// Installed from a file that no read of the official list has shown yet.
    HeldNotListed,
    /// The official list has this version with other bytes, or has the plugin without it.
    NotThePublished,
    /// No review has held it to the official list, and one would refuse it now.
    Unfit(Unfit),
    /// This app release no longer has the key that signed it.
    KeyNotKnown,
    /// A private plugin while the plugin Developer tools is off (spec 22.15).
    NeedsDeveloperTools,
    /// The list of the user's keys says nothing now: no private plugin runs.
    PrivateKeys(Unread),
    /// The user's key that signed it is not on the list any more.
    PrivateKeyGone,
    /// Not the copy the user installed: `installed.toml` or the files were changed.
    NotTheInstalled,
    /// It is being installed, updated, removed or given other grants right now.
    Changing,
    /// `installed.toml` does not read: no sandboxed plugin runs, since no floor is known.
    InstalledListUnreadable,
    /// `installed.toml` cannot be opened. It may be a good one, so nothing replaces it.
    InstalledListNotOpened,
}

impl PackageState {
    /// The readiness code; stable.
    pub const fn code(self) -> &'static str {
        match self {
            PackageState::Ready => "ready",
            PackageState::NotInstalled => "not_installed",
            PackageState::BlockedByStarorg(_) => "blocked_by_starorg",
            PackageState::ListTooOld => "list_too_old",
            PackageState::StopListUnreadable => "stop_list_unreadable",
            PackageState::StopListNewer => "stop_list_newer",
            PackageState::HeldNotListed => "held_not_listed",
            PackageState::NotThePublished => "not_the_published",
            PackageState::Unfit(why) => why.code(),
            PackageState::KeyNotKnown => "key_not_known",
            PackageState::NeedsDeveloperTools => "needs_developer_tools",
            PackageState::PrivateKeys(Unread::NoKeyring) => "needs_keyring",
            PackageState::PrivateKeys(Unread::Damaged) => "private_keys_unreadable",
            PackageState::PrivateKeys(Unread::NotOpened) => "private_keys_not_opened",
            PackageState::PrivateKeyGone => "private_key_gone",
            PackageState::NotTheInstalled => "not_the_installed",
            PackageState::Changing => "changing",
            PackageState::InstalledListUnreadable => "installed_list_unreadable",
            PackageState::InstalledListNotOpened => "installed_list_not_opened",
        }
    }

    pub fn text(self) -> String {
        match self {
            PackageState::Ready => String::new(),
            PackageState::NotInstalled => "not installed".into(),
            PackageState::BlockedByStarorg(reason) => reason.line(),
            PackageState::ListTooOld => {
                "waiting for the stop list: connect to the internet once".into()
            }
            PackageState::StopListUnreadable => {
                "the plugin block list on this PC does not read".into()
            }
            PackageState::StopListNewer => "a newer version of StarOrg Codex wrote the plugin \
                                            block list on this PC: update the app"
                .into(),
            PackageState::HeldNotListed => {
                "waiting for the official list: connect to the internet once".into()
            }
            PackageState::NotThePublished => "this copy is not the published one".into(),
            PackageState::Unfit(why) => why.text(),
            PackageState::KeyNotKnown => {
                "signed by a key this version of StarOrg Codex no longer accepts".into()
            }
            PackageState::NeedsDeveloperTools => {
                "Private plugins run only while Developer tools is on".into()
            }
            PackageState::PrivateKeys(Unread::NoKeyring) => {
                "your system's password store (keyring) does not answer".into()
            }
            PackageState::PrivateKeys(Unread::Damaged) => {
                "the list of your private plugin keys was changed or does not read".into()
            }
            PackageState::PrivateKeys(Unread::NotOpened) => {
                "the list of your private plugin keys cannot be opened".into()
            }
            PackageState::PrivateKeyGone => "its key is not on your list any more".into(),
            PackageState::NotTheInstalled => "this copy is not the one you installed".into(),
            PackageState::Changing => "it is being changed".into(),
            PackageState::InstalledListUnreadable => {
                "the list of installed plugins does not read".into()
            }
            PackageState::InstalledListNotOpened => {
                "the list of installed plugins cannot be opened".into()
            }
        }
    }

    pub fn readiness(self, fix: Option<SetupTarget>) -> Readiness {
        if self == PackageState::Ready {
            return Readiness::Ready;
        }
        let reason = Reason::new(self.code(), self.text());
        Readiness::Blocked(match fix {
            Some(fix) => reason.with_fix(fix),
            None => reason,
        })
    }
}

/// Why the official list does not let a version be installed (spec 22.6, the first row, and the
/// signed minimum). A review refuses with it. A copy that was installed without the list is
/// stopped by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// `yanked`.
    Withdrawn,
    /// This newer one is listed and can be installed.
    Older(IndexVersion),
    /// The lowest app version the list names for it.
    NeedsApp(IndexVersion),
    /// Below the signed minimum or this app release's.
    BelowMinimum,
}

impl Unfit {
    const fn code(self) -> &'static str {
        match self {
            Unfit::Withdrawn => "withdrawn",
            Unfit::Older(_) => "older_than_published",
            Unfit::NeedsApp(_) => "needs_newer_app",
            Unfit::BelowMinimum => "below_minimum",
        }
    }

    fn text(self) -> String {
        match self {
            Unfit::Withdrawn => "this version was withdrawn".into(),
            Unfit::Older(v) => format!("older than the published version {v}"),
            Unfit::NeedsApp(v) => format!("it needs StarOrg Codex {v} or later"),
            Unfit::BelowMinimum => {
                "this version is older than the lowest one StarOrg still allows".into()
            }
        }
    }

    /// What stands against the listed version `entry`; its hash is the caller's to compare.
    pub(crate) fn of(entry: &IndexEntry, listing: &Listing, app: IndexVersion) -> Option<Unfit> {
        if entry.yanked {
            return Some(Unfit::Withdrawn);
        }
        if entry.min_app > app {
            return Some(Unfit::NeedsApp(entry.min_app));
        }
        let newest = listing.newest_installable(IndexVersion::ZERO, app)?;
        (newest.version > entry.version).then_some(Unfit::Older(newest.version))
    }
}

/// What stands against an installed copy that no review found in the official list. One that was
/// installed as listed goes on: stopping it is what a block is for.
pub(crate) fn unfit(
    entry: &InstalledEntry,
    listing: Option<&Listing>,
    minimum: IndexVersion,
    app: IndexVersion,
) -> Option<Unfit> {
    if entry.given.listed {
        return None;
    }
    let at = index_version(entry);
    if at < minimum {
        return Some(Unfit::BelowMinimum);
    }
    let listing = listing?;
    Unfit::of(listing.entry(at)?, listing, app)
}

fn index_version(entry: &InstalledEntry) -> IndexVersion {
    let v = entry.version;
    IndexVersion::new(v.major, v.minor, v.patch)
}

/// What [`package_state`] decides from.
pub struct PackageFacts<'a> {
    /// `installed.toml` as read.
    pub installed: Result<&'a Installed, &'a InstalledError>,
    /// `index-state.json` as read. When it does not read, no block can be ruled out, so every
    /// plugin waits, one without a way out too. An empty one from an app without a slot for the
    /// official list's plugins: there is no block for that file to hold.
    pub index: Result<&'a IndexState, &'a StateError>,
    pub at_build: &'a AtBuild<'a>,
    /// This app's version.
    pub app: IndexVersion,
    /// The keys of the id's row in this app release.
    pub keys: &'a [KeyId],
    /// Unix seconds.
    pub now: u64,
    /// The plugin Developer tools is on: a copy the official list never had runs.
    pub developer: bool,
    /// Exactly for a private slot: the user's keys as read. Nobody has to be asked for them while
    /// Developer tools is off.
    pub private: Option<Result<&'a PrivateList, Unread>>,
}

/// Is the installed copy the one the official list has (spec 22.6)?
pub(crate) enum InList {
    Listed,
    /// No read since it was installed names its version.
    Unknown,
    Another,
}

pub(crate) fn copy_of(entry: &InstalledEntry, listing: Option<&Listing>) -> InList {
    let at = index_version(entry);
    let Some(listing) = listing else {
        return if entry.given.listed {
            InList::Listed
        } else {
            InList::Unknown
        };
    };
    match listing.entry(at) {
        Some(e) if e.sha256_bytes() == entry.sha256 => InList::Listed,
        Some(_) => InList::Another,
        // A listed version can leave the list; stopping it is what a block is for.
        None if entry.given.listed => InList::Listed,
        None if listing.read_at > entry.given.installed_at => InList::Another,
        None => InList::Unknown,
    }
}

pub fn package_state(id: &PluginId, facts: &PackageFacts<'_>) -> PackageState {
    let installed = match facts.installed {
        Ok(installed) => installed,
        Err(InstalledError::Io(_)) => return PackageState::InstalledListNotOpened,
        Err(_) => return PackageState::InstalledListUnreadable,
    };
    let Some(entry) = installed.get(id) else {
        return PackageState::NotInstalled;
    };
    let index = match facts.index {
        Ok(index) => index,
        Err(StateError::Newer) => return PackageState::StopListNewer,
        Err(_) => return PackageState::StopListUnreadable,
    };
    if let Some(keys) = facts.private {
        return private_state(id, entry, facts.developer, keys);
    }
    if entry.signer.is_private() {
        return PackageState::KeyNotKnown;
    }
    // The two id rules are the same; an id only one of them takes is never let through.
    let Ok(index_id) = IndexId::parse(id.as_str()) else {
        return PackageState::StopListUnreadable;
    };
    let at = index_version(entry);
    let listed = index.state_with(
        facts.at_build,
        &index_id,
        at,
        facts.now,
        index.last_good_read,
    );
    if let Listed::Blocked { reason } = listed {
        return PackageState::BlockedByStarorg(reason);
    }
    if !facts.keys.contains(&entry.signer.key_id()) {
        return PackageState::KeyNotKnown;
    }
    let listing = index.listing(&index_id);
    let in_list = listing.and_then(|l| l.entry(at));
    let copy = copy_of(entry, listing);
    // Another file under this version is published: not even with Developer tools.
    if matches!(copy, InList::Another) && (in_list.is_some() || !facts.developer) {
        return PackageState::NotThePublished;
    }
    // As a review would, also with Developer tools.
    let minimum = index.minimum(&index_id, facts.at_build);
    if let Some(why) = unfit(entry, listing, minimum, facts.app) {
        return PackageState::Unfit(why);
    }
    if matches!(copy, InList::Unknown) && !facts.developer {
        return PackageState::HeldNotListed;
    }
    // Grants that do not parse start nothing anyway; until then the stricter reading.
    let way_out = Granted::parse(&entry.on()).map_or(true, |g| g.has_way_out());
    if listed == Listed::ListTooOld && way_out {
        return PackageState::ListTooOld;
    }
    PackageState::Ready
}

/// A private plugin (spec 22.15): the official list has no say in it, so no block, no minimum and
/// no age of the list. What was written at its install is held to the list of the user's keys,
/// which another program cannot write.
fn private_state(
    slot: &PluginId,
    entry: &InstalledEntry,
    developer: bool,
    keys: Result<&PrivateList, Unread>,
) -> PackageState {
    if !entry.signer.is_private() {
        return PackageState::KeyNotKnown;
    }
    if !developer {
        return PackageState::NeedsDeveloperTools;
    }
    let keys = match keys {
        Ok(keys) => keys,
        Err(why) => return PackageState::PrivateKeys(why),
    };
    let key = entry.signer.key_id();
    // A row that nobody vouches for can name a file the user never installed.
    let row = keys.in_slot(slot).filter(|p| {
        let same = p.floor == entry.version && p.floor_sha256 == entry.sha256;
        p.key == key && same && !p.unverified
    });
    let Some(row) = row else {
        return PackageState::NotTheInstalled;
    };
    if !keys.has_key_of(row) {
        return PackageState::PrivateKeyGone;
    }
    PackageState::Ready
}
