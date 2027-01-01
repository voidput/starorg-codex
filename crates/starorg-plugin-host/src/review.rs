//! What the user is told before a sandboxed plugin is installed or updated, and what an
//! approval gives it (`docs/plans/specs/plugin-sandbox.md` sections 22.5, 22.6 and 22.9.2).
//!
//! Pure: no file and no network. A package from the official index and one from a file go
//! through the same [`review`]; the origin is an argument. Every text is made here from the
//! manifest's keys: no word comes from the package or the index, except the labels of its links
//! and buttons, which stand in quotes (section 22.16), and a private plugin's name, which
//! [`crate::names`] let through (section 22.15.14). Any other name is the stub's.
//!
//! An update is compared with **what was given** (`installed.toml`), never with the old
//! manifest: a declined log level stays declined.

use starorg_core::source::plugin_index::{
    AtBuild, IndexId, IndexState, IndexVersion, PluginState as Listed, ReasonCode,
};
use starorg_plugin_api::manifest::{
    LinkDecl, LinkParam, LinkParamKind, OPEN_SCREENS, OpenDecl, OpenTarget, net_within,
};
use starorg_plugin_api::{ContentGrant, LogGrant, Manifest, PluginId, SettingField, Version};

use crate::content::ContentItem;
use crate::installed::{Given, Installed, InstalledEntry, InstalledError, Origin};
use crate::package::{KeyId, Package, PackageError, Signer, hex};
use crate::private::PrivateError;
use crate::sandbox::{Granted, Unfit};
use crate::saved::DEFAULT_DATA_LIMIT;

/// Memory a plugin gets without asking, in bytes; more has a line in the review.
pub const PLAIN_MEMORY: u64 = 16 << 20;

/// Why nothing was installed or changed. The text is for the window.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("{0}")]
    Package(#[from] PackageError),
    #[error("{0}")]
    File(#[from] crate::bundle::FileError),
    #[error("{0}")]
    Installed(#[from] InstalledError),
    #[error("{0}")]
    Private(#[from] PrivateError),
    #[error("Already installed.")]
    AlreadyInstalled,
    #[error("{}", .0.line())]
    Blocked(ReasonCode),
    /// The official list has this version with other bytes.
    #[error("This file is not the published version {0}.")]
    NotThePublished(Version),
    #[error("This version was withdrawn.")]
    Yanked,
    #[error("Older than the published version {0}")]
    OlderThanPublished(Version),
    #[error("This version is not published.")]
    NotPublished,
    /// Below the signed minimum or this app release's.
    #[error("This version is older than the lowest one StarOrg still allows.")]
    BelowMinimum,
    #[error("This version needs StarOrg Codex {0} or later.")]
    NeedsApp(Version),
    /// The package asks for something this app gives no plugin.
    #[error(
        "This version of StarOrg Codex cannot give this plugin what it asks for. Update the app."
    )]
    CannotGive,
    #[error("The official list could not be read. Try again later.")]
    NoList,
    #[error("The plugin block list on this PC does not read.")]
    StopListUnreadable,
    #[error(
        "The plugin block list on this PC was written by a newer version of StarOrg Codex. Update the app."
    )]
    StopListNewer,
    /// A repair was asked for.
    #[error("The plugin block list on this PC is not damaged. Nothing was changed.")]
    StopListReads,
    #[error("There is no newer version.")]
    NothingNewer,
    #[error("This review is over. Start again.")]
    TicketOver,
    #[error("Pick what this plugin may read of the game's log.")]
    PickALevel,
    #[error("This plugin does not ask for that.")]
    NotAsked,
    #[error("The list of installed plugins reads. Nothing was removed.")]
    ListReads,
    /// It may be a good list: another user's file, or one that another program holds.
    #[error("The list of installed plugins cannot be opened. Nothing was removed.")]
    ListNotOpened,
    #[error("This is not the data of a removed plugin.")]
    NotRemoved,
    /// The user's answer in a dialog.
    #[error("Cancelled. Nothing was changed.")]
    Cancelled,
    #[error("Another plugin is being installed or changed.")]
    Busy,
    #[error("The plugin is still stopping. Try again.")]
    StillStopping,
    /// The app's own words: a download, a secret that could not be deleted.
    #[error("{0}")]
    Other(String),
}

impl From<Unfit> for Refusal {
    fn from(why: Unfit) -> Refusal {
        match why {
            Unfit::Withdrawn => Refusal::Yanked,
            Unfit::Older(v) => Refusal::OlderThanPublished(version(v)),
            Unfit::NeedsApp(v) => Refusal::NeedsApp(version(v)),
            Unfit::BelowMinimum => Refusal::BelowMinimum,
        }
    }
}

/// What the official list says about the package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Published,
    /// Developer tools are on.
    NotPublished,
    /// No read of the list now, and no stored one names it: installed and held.
    NotChecked,
    /// Signed with the user's own key. The official list is not asked (spec 22.15).
    Private,
}

impl Standing {
    pub const fn as_str(self) -> &'static str {
        match self {
            Standing::Published => "published",
            Standing::NotPublished => "not_published",
            Standing::NotChecked => "not_checked",
            Standing::Private => "private",
        }
    }

    /// The first line of a review.
    pub const fn text(self) -> &'static str {
        match self {
            Standing::Published => "Published version",
            Standing::NotPublished => {
                "Not published. This file is not in StarOrg's official list. Only install it if \
                 you got it from StarOrg yourself."
            }
            Standing::NotChecked => {
                "Not checked yet: no connection to the official list. It will not start before \
                 that."
            }
            Standing::Private => {
                "Private plugin, not from StarOrg. StarOrg has not seen or checked this file."
            }
        }
    }
}

/// The user's choice for the game's log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Off,
    Level(LogGrant),
}

/// One grant in the words of spec 22.4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The kind of grant: `log`, `net`, ...
    pub kind: &'static str,
    pub text: String,
    /// More than what was given before. Always at a first install.
    pub more: bool,
}

/// A cockpit document against the installed package's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    New,
    Changed,
    Same,
    Gone,
}

impl Change {
    pub const fn as_str(self) -> &'static str {
        match self {
            Change::New => "new",
            Change::Changed => "changed",
            Change::Same => "same",
            Change::Gone => "gone",
        }
    }
}

/// One cockpit document of the package, or one the update takes away.
#[derive(Clone, PartialEq, Eq)]
pub struct ContentLine {
    pub kind: ContentGrant,
    pub name: String,
    pub change: Change,
    /// The document, for a new or changed widget, layout or overlay template: the window lists every button in it
    /// with its label and its real action, with the reader the designer uses for any import.
    pub document: Option<String>,
}

impl std::fmt::Debug for ContentLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (kind, change) = (self.kind.as_str(), self.change.as_str());
        write!(f, "ContentLine({kind} {} {change})", self.name)
    }
}

/// One switch of a private package, in its maker's words.
#[derive(Clone, PartialEq, Eq)]
pub struct OptionLine {
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    /// `Changed`: the label or the help reads otherwise.
    pub change: Change,
}

impl std::fmt::Debug for OptionLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OptionLine({})", self.change.as_str())
    }
}

/// One answer the user can give for the log, and what it leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelChoice {
    pub pick: Pick,
    /// Its line; `None` for off.
    pub text: Option<&'static str>,
    pub louder: Option<String>,
}

/// What the review of a private plugin says beside the rest (spec 22.15): words of the package
/// (its id, the name of the one before) and one of the user's (the key's label), so `Debug` leaves
/// them out.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivateReview {
    /// The id inside the package.
    pub own_id: PluginId,
    pub key_id: KeyId,
    pub label: String,
    /// It takes the place of another file with the same version.
    pub same_version: bool,
    /// What an old key list, which did not read, said of this id would refuse this file.
    pub over_old_list: bool,
    /// The fingerprint of its maker's key, when that key came with the file and is not on this
    /// PC's list yet: the yes to this install is the yes to the key too.
    pub new_maker: Option<String>,
    /// That key installed something here before, so it was on the list and was taken off it.
    pub removed_before: bool,
    /// What the app calls the installed version, when this one gets another name.
    pub previous_name: Option<String>,
}

impl std::fmt::Debug for PrivateReview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrivateReview({})", self.key_id)
    }
}

/// What the window shows. Nothing in it is a yes: the dialogs of [`asks`] are the backend's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub id: PluginId,
    /// What the app calls it once it is installed: the stub's name, or a private plugin's own.
    pub name: String,
    pub version: Version,
    pub sha256: [u8; 32],
    pub signer: Signer,
    pub origin: Origin,
    pub standing: Standing,
    /// The version it replaces.
    pub previous: Option<Version>,
    /// The listed file takes the place of a copy the list never had.
    pub replaces_unpublished: bool,
    pub lines: Vec<Line>,
    /// Kinds of grant the new version no longer asks for.
    pub dropped: Vec<&'static str>,
    pub content: Vec<ContentLine>,
    /// The switches a private package brings. What is not [`Change::Same`] is off after the
    /// install ([`Review::kept_switches`]).
    pub options: Vec<OptionLine>,
    /// Not empty: the user picks one (a first install, or a plugin that had no `log`).
    pub levels: Vec<LevelChoice>,
    /// The boxed line above all others, for what is given without a pick to make.
    pub louder: Option<String>,
    /// The limit its database gets, in bytes; `None`: it asks for none.
    pub data_limit: Option<u64>,
    /// Exactly for a private plugin.
    pub private: Option<PrivateReview>,
}

impl Review {
    /// The switches that say what they said before: the only ones that stay as the user set them.
    pub fn kept_switches(&self) -> Vec<String> {
        let same = self.options.iter().filter(|o| o.change == Change::Same);
        same.map(|o| o.key.clone()).collect()
    }

    /// The first line.
    pub fn standing_text(&self) -> String {
        let text = self.standing.text();
        let Some(p) = &self.private else {
            return text.into();
        };
        let over = match p.over_old_list {
            true => {
                " Your old key list, which did not read, says that this id belongs to another key \
                 or that a newer version was installed before. Go on only if you know why."
            }
            false => "",
        };
        match p.new_maker {
            Some(_) if p.removed_before => format!(
                "{text} Its maker's key ({}) was on your list before and is not any more. If you \
                 removed it, do not go on unless you know why: whoever has a stolen key can sign \
                 with it. A plugin with the same id also gets what it saved here before.{over}",
                p.key_id
            ),
            Some(_) => format!(
                "{text} It is the first one from this maker on this PC (key {}). Only install it if \
                 you trust whoever gave it to you.{over}",
                p.key_id
            ),
            None => format!(
                "{text} It is signed with the key \"{}\" ({}), which you trust.{over}",
                p.label, p.key_id
            ),
        }
    }

    /// The name for a question that asks for a yes: a private plugin's has its maker beside it.
    pub fn asked_name(&self) -> String {
        match &self.private {
            Some(p) => with_maker(&self.name, &p.label),
            None => self.name.clone(),
        }
    }

    /// The dialog before every install or update of a private plugin, whatever it asks for.
    pub fn private_ask(&self) -> Option<Ask> {
        let p = self.private.as_ref()?;
        let what = match (self.previous, p.same_version) {
            (None, _) => String::new(),
            (Some(_), true) => "\n\nReplaces another file with the same version.".into(),
            (Some(v), false) => format!("\n\nReplaces version {v}."),
        };
        let renamed = p.previous_name.as_ref().map_or_else(String::new, |was| {
            let (now, was) = (quoted(&self.name), quoted(was));
            format!("\n\nIt is now called {now}. It was called {was}.")
        });
        let maker = p.new_maker.as_ref().map_or_else(String::new, |fingerprint| {
            format!(
                "\n\nThe maker's key, fingerprint (SHA-256):\n{fingerprint}\n\nYour yes also puts this \
                 key on your list of makers you trust. Whoever holds it can make more plugins and \
                 updates that this PC will offer to install. StarOrg cannot stop them. After your \
                 yes at install, such a plugin can read the game's log with your handle and other \
                 players' names, send that to an internet address it names or you enter, and sign you in there."
            )
        });
        Some(Ask {
            title: "Install this private plugin?".into(),
            text: format!(
                "{}\n\nName {}\nId {}\nVersion {}\nFile {}{what}{renamed}{maker}",
                self.standing_text(),
                quoted(&self.name),
                p.own_id,
                self.version,
                short_hash(&self.sha256),
            ),
            yes: "Install",
        })
    }
}

/// The name of a private plugin with the user's own label of its maker's key beside it.
pub fn with_maker(name: &str, label: &str) -> String {
    format!("{name} ({label})")
}

/// What decides about a package beside the package itself.
pub struct Facts<'a> {
    /// What the app calls it.
    pub name: &'a str,
    /// Bytes the plugin may send in a day.
    pub sent_per_day: u64,
    pub installed: &'a Installed,
    pub index: &'a IndexState,
    pub at_build: &'a AtBuild<'a>,
    pub app: IndexVersion,
    /// Unix seconds.
    pub now: u64,
    /// The official list was read for this review, with a valid statement for the id.
    pub read_now: bool,
    /// The plugin Developer tools is on.
    pub developer: bool,
    /// The installed package of the id, for what is new in its cockpit content.
    pub old: Option<&'a Package>,
    /// Bytes of the database this PC has for the id, installed or not.
    pub data_used: u64,
    /// Exactly for a package one of the user's keys signed: the key list lets it in here.
    pub private: Option<PrivateReview>,
}

fn version(v: IndexVersion) -> Version {
    crate::statement::version(v)
}

/// The rows of spec 22.6, from the floor to the official list.
fn standing(p: &Package, origin: Origin, f: &Facts<'_>) -> Result<Standing, Refusal> {
    let id = IndexId::parse(p.id().as_str()).map_err(|_| PackageError::NoSlot)?;
    let v = p.version();
    let at = IndexVersion::new(v.major, v.minor, v.patch);
    let same = |e: &InstalledEntry| e.version == v && e.sha256 == p.sha256;
    if f.installed.get(p.id()).is_some_and(same) {
        return Err(Refusal::AlreadyInstalled);
    }
    if p.signer.is_private() != f.private.is_some()
        || f.private.is_some() != (origin == Origin::Private)
    {
        return Err(PackageError::UnknownKey.into());
    }
    if f.private.is_some() {
        needs_app(p, f)?;
        return Ok(Standing::Private);
    }
    // With every block this PC has seen, also one of a version the list never had.
    let state = f
        .index
        .state_with(f.at_build, &id, at, f.now, f.index.last_good_read);
    if let Listed::Blocked { reason } = state {
        return Err(Refusal::Blocked(reason));
    }
    if at < f.index.minimum(&id, f.at_build) {
        return Err(Refusal::BelowMinimum);
    }
    // The package's own word is signed; the list's, further down, is not.
    needs_app(p, f)?;
    let listing = f.index.listing(&id);
    let entry = listing.and_then(|l| l.entry(at));
    let equal =
        entry.is_some_and(|e| e.sha256_bytes() == p.sha256 && e.size == p.bytes.len() as u64);
    f.installed.check_floor(p.id(), v, &p.sha256, equal)?;
    let (Some(listing), Some(entry)) = (listing, entry) else {
        return match (origin, f.read_now, f.developer) {
            (Origin::Index | Origin::Private, ..) => Err(Refusal::NoList),
            (Origin::File, _, true) => Ok(Standing::NotPublished),
            (Origin::File, true, false) => Err(Refusal::NotPublished),
            (Origin::File, false, false) => Ok(Standing::NotChecked),
        };
    };
    if !equal {
        return Err(Refusal::NotThePublished(v));
    }
    match Unfit::of(entry, listing, f.app) {
        Some(why) => Err(why.into()),
        None => Ok(Standing::Published),
    }
}

fn needs_app(p: &Package, f: &Facts<'_>) -> Result<(), Refusal> {
    match p.manifest.min_app {
        Some(min) if !p.manifest.fits_app(version(f.app)) => Err(Refusal::NeedsApp(min)),
        _ => Ok(()),
    }
}

/// Everything the user is shown about `package`, or why it cannot be installed. The package has
/// passed the reader.
pub fn review(package: &Package, origin: Origin, f: &Facts<'_>) -> Result<Review, Refusal> {
    let standing = standing(package, origin, f)?;
    let old = f.installed.get(package.id());
    let asked =
        Granted::parse(&Granted::asked(&package.manifest)).map_err(|_| Refusal::CannotGive)?;
    let given = match old {
        Some(e) => Granted::parse(&e.given.capabilities).unwrap_or_default(),
        None => Granted::default(),
    };
    let picks = asked.log().filter(|_| given.log().is_none());
    let choice = |pick| {
        let louder = grants_after(&package.manifest, old, Some(pick))
            .ok()
            .and_then(|g| louder_line(&g));
        let text = match pick {
            Pick::Off => None,
            Pick::Level(l) => Some(log_line(l)),
        };
        LevelChoice { pick, text, louder }
    };
    let levels = picks.map_or_else(Vec::new, |most| {
        let up_to = LogGrant::ALL.into_iter().filter(|l| *l <= most);
        let all = std::iter::once(Pick::Off).chain(up_to.map(Pick::Level));
        all.map(choice).collect()
    });
    let louder = match levels.last() {
        // The most it asks for, until the user picks.
        Some(most) => most.louder.clone(),
        None => louder_line(&grants_after(&package.manifest, old, None)?),
    };
    // The user's stands. A first one is never below what an earlier install left here.
    let data_limit = asked.data().map(|most| {
        let user = old.and_then(|e| e.given.data_limit);
        user.unwrap_or(most.min(DEFAULT_DATA_LIMIT).max(f.data_used))
    });
    let mut dropped: Vec<&'static str> = given.names().filter(|n| !asked.has(n)).collect();
    dropped.dedup();
    Ok(Review {
        id: package.id().clone(),
        name: f.name.to_string(),
        version: package.version(),
        sha256: package.sha256,
        signer: package.signer,
        origin,
        standing,
        previous: old.map(|e| e.version),
        replaces_unpublished: (f.installed.seen(package.id())).is_some_and(|s| {
            s.version == package.version() && s.sha256.is_some_and(|h| h != package.sha256)
        }),
        lines: lines(package, f.old, &asked, &given, f.sent_per_day, data_limit),
        dropped,
        content: content_changes(package, f.old.map_or(&[][..], Package::content)),
        options: option_changes(package, f.old),
        levels,
        louder,
        data_limit,
        private: f.private.clone(),
    })
}

/// The first 12 characters of a package's SHA-256, as the window shows it.
pub fn short_hash(sha256: &[u8; 32]) -> String {
    let mut text = hex(sha256);
    text.truncate(12);
    text
}

/// The grants a package gets, and which of them are off. `pick` is needed exactly when the
/// package asks for the log and the plugin had none.
///
/// - `log` is the lower of the level given before and the one asked now; never raised here.
/// - Any other grant is given as asked. One that was off stays off.
/// - A declined log is stored as `log:events`, switched off: an update does not ask again.
pub fn give(
    manifest: &Manifest,
    old: Option<&InstalledEntry>,
    pick: Option<Pick>,
) -> Result<(Vec<String>, Vec<String>), Refusal> {
    let before = old.map(|e| Granted::parse(&e.given.capabilities).unwrap_or_default());
    let off = old.map_or(&[][..], |e| &e.given.off);
    let was_off = |text: &str| {
        let same = |o: &String| match (text.strip_prefix("net:"), o.strip_prefix("net:")) {
            (Some(new), Some(old)) => net_within(new, old),
            (None, None) if one_value(text) => kind(text) == kind(o),
            _ => text == o,
        };
        off.iter().any(same)
    };
    let (mut given, mut now_off) = (Vec::new(), Vec::new());
    let level = manifest.capabilities.log;
    let had = before.as_ref().and_then(Granted::log);
    if (level.is_none() || had.is_some()) && pick.is_some() {
        return Err(Refusal::NotAsked);
    }
    for text in Granted::asked(manifest) {
        let (text, is_off) = match (kind(&text), level) {
            ("log", Some(asked)) => match (had, pick) {
                (Some(had), _) => (log_grant(had.min(asked)), was_off(&text)),
                (None, Some(Pick::Off)) => (log_grant(LogGrant::Events), true),
                (None, Some(Pick::Level(l))) if l <= asked => (log_grant(l), false),
                (None, Some(_)) => return Err(Refusal::NotAsked),
                (None, None) => return Err(Refusal::PickALevel),
            },
            _ => {
                let is_off = was_off(&text);
                (text, is_off)
            }
        };
        if is_off {
            now_off.push(text.clone());
        }
        given.push(text);
    }
    given.sort();
    now_off.sort();
    Ok((given, now_off))
}

fn kind(text: &str) -> &str {
    text.split_once(':').map_or(text, |(k, _)| k)
}

/// Is it a kind a plugin holds with one value?
fn one_value(text: &str) -> bool {
    matches!(
        kind(text),
        "log" | "storage" | "data" | "values" | "content" | "memory"
    )
}

pub(crate) fn log_grant(level: LogGrant) -> String {
    format!("log:{}", level.as_str())
}

/// The grants that are on after an approval.
fn grants_after(
    manifest: &Manifest,
    old: Option<&InstalledEntry>,
    pick: Option<Pick>,
) -> Result<Granted, Refusal> {
    let (given, off) = give(manifest, old, pick)?;
    let on: Vec<String> = given.into_iter().filter(|g| !off.contains(g)).collect();
    Granted::parse(&on).map_err(|_| Refusal::CannotGive)
}

/// What an install writes for the package.
pub fn given(
    package: &Package,
    old: Option<&InstalledEntry>,
    pick: Option<Pick>,
    review: &Review,
    now: u64,
) -> Result<Given, Refusal> {
    let (capabilities, off) = give(&package.manifest, old, pick)?;
    Ok(Given {
        capabilities,
        off,
        origin: review.origin,
        listed: review.standing == Standing::Published,
        installed_at: now,
        data_limit: review.data_limit,
    })
}

/// A question only the user can answer, in a system dialog the backend opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub title: String,
    pub text: String,
    /// The button that says yes. The other one is "Cancel".
    pub yes: &'static str,
}

/// The dialogs for the grants that will be on (spec 22.5), in order; empty: none is needed.
/// `new_code`: the version, when an update brings them.
pub fn asks(name: &str, on: &[String], new_code: Option<Version>) -> Result<Vec<Ask>, Refusal> {
    let on = Granted::parse(on).map_err(|_| Refusal::CannotGive)?;
    let first = new_code.map_or(String::new(), |v| {
        format!("This is new plugin code (version {v}). ")
    });
    let mut out = Vec::new();
    if let Some(line) = louder_line(&on) {
        out.push(Ask {
            title: name.to_string(),
            text: format!("{first}{line}"),
            yes: "Allow",
        });
    }
    if on.log() == Some(LogGrant::Raw) {
        out.push(Ask {
            title: name.to_string(),
            text: format!("{first}{}", log_line(LogGrant::Raw)),
            yes: "Allow the complete log",
        });
    }
    Ok(out)
}

/// "a, b and c".
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The boxed line for grants that hold player data and a way out together; `None` for others.
pub fn louder_line(on: &Granted) -> Option<String> {
    if !on.can_leak() {
        return None;
    }
    let mut what: Vec<String> = Vec::new();
    what.extend(on.log().map(|l| {
        match l {
            LogGrant::Events => "what happens in your game, with ship types and place names",
            LogGrant::Redacted => {
                "the game's log with your handle, other players' names and in-game ids"
            }
            LogGrant::Raw => {
                "the complete game log, with your server address and account id, your handle and \
                 other players' names and ids"
            }
        }
        .to_string()
    }));
    let mut to: Vec<String> = on.net().map(|n| n.host.to_string()).collect();
    to.sort();
    to.dedup();
    if on.has("user_server") {
        to.push("the server whose address you enter".into());
    }
    Some(format!(
        "This plugin can read {} and can send to {}. What it reads can leave this PC.",
        list(&what),
        list(&to)
    ))
}

/// The install line of a log level.
pub const fn log_line(level: LogGrant) -> &'static str {
    match level {
        LogGrant::Events => {
            "Game events: this plugin is told what happens in your game (a ship arrives, you \
             respawn, a zone notice), with ship types and place names. No player names and no \
             ids."
        }
        LogGrant::Redacted => {
            "Game log with player names: this plugin reads the lines the game writes to its log. \
             Your handle, other players' names and in-game ids stay in. StarOrg Codex removes \
             what it recognises as sign-in data, network addresses, account ids and file paths, \
             and leaves out the start of the log with this PC's details. The log's format is the \
             game's and changes; a new kind of line can carry something that is not recognised."
        }
        LogGrant::Raw => {
            "Complete game log: this plugin reads the lines of the game's log with nothing \
             removed. That includes the address of the game server you are on, your account id, \
             your handle and character ids, other players' names and ids, session ids, and the \
             details of this PC the game writes there (hardware, system version, file paths with \
             your user name). If the game ever writes a sign-in secret to its log, this plugin \
             gets it too. Very long lines are shortened and lines can be skipped when there are \
             too many."
        }
    }
}

/// `64 KiB`, `50 MiB`, `1.5 GiB`; rounded up, so a line never says less than is asked for.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")];
    let Some((unit, name)) = UNITS.into_iter().find(|(u, _)| bytes >= *u) else {
        return format!("{bytes} bytes");
    };
    let tenths = (u128::from(bytes) * 10).div_ceil(u128::from(unit));
    match tenths % 10 {
        0 => format!("{} {name}", tenths / 10),
        t => format!("{}.{t} {name}", tenths / 10),
    }
}

/// `1 theme, 2 widgets and 1 layout`.
pub fn content_counts(items: &[ContentItem]) -> String {
    let counts = ContentGrant::ALL.into_iter().filter_map(|kind| {
        let n = items.iter().filter(|i| i.kind == kind).count();
        let word = match kind {
            ContentGrant::Looks => "theme",
            ContentGrant::Panels => "widget",
            ContentGrant::Mfds => "layout",
            ContentGrant::Overlays => "overlay template",
        };
        let s = if n == 1 { "" } else { "s" };
        (n > 0).then(|| format!("{n} {word}{s}"))
    });
    list(&counts.collect::<Vec<_>>())
}

/// With a plugin that can send, the stop list is read whatever the update switch says (22.3).
const STOP_LIST: &str = " While it is installed, StarOrg Codex reads the list of stopped \
                         plugins from the internet, whatever \"Check for updates\" says.";

/// One line for each grant, in the order the user should read them.
fn lines(
    package: &Package,
    old: Option<&Package>,
    asked: &Granted,
    given: &Granted,
    per_day: u64,
    data_limit: Option<u64>,
) -> Vec<Line> {
    let mut out = Vec::new();
    let mut add = |kind, text: String, more| out.push(Line { kind, text, more });
    if let Some(level) = asked.log() {
        // What an approval gives; with nothing given yet, what the plugin would like.
        let level = given.log().map_or(level, |had| had.min(level));
        add("log", log_line(level).into(), given.log().is_none());
    }
    for (at, n) in asked.net().enumerate() {
        let entry = |host: &str, prefix: Option<&str>| match prefix {
            Some(p) => format!("{host}{p}"),
            None => host.to_string(),
        };
        let only = n
            .prefix
            .map_or(String::new(), |p| format!(", only under `{p}`"));
        let text = format!(
            "Internet: this plugin can send to and read from whoever receives at `{}`{only}. \
             StarOrg Codex does not check what it sends. It limits how often and how much: {} a \
             day.{}",
            n.host,
            size_text(per_day),
            // No list has a private plugin.
            if at == 0 && !package.signer.is_private() {
                STOP_LIST
            } else {
                ""
            },
        );
        let covered = given
            .net()
            .any(|g| net_within(&entry(n.host, n.prefix), &entry(g.host, g.prefix)));
        add("net", text, !covered);
    }
    if asked.has("user_server") {
        let text = format!(
            "Your server: this plugin can send to and read from one server whose address you enter \
             on its page. Whoever runs that server can read what the plugin sends. StarOrg Codex \
             does not check what it sends. It limits how often and how much: {} a day. The plugin \
             is not told the address.",
            size_text(per_day),
        );
        add("user_server", text, !given.has("user_server"));
    }
    if asked.has("sign_in") {
        let at = &package.manifest.sign_in;
        let text = match at {
            Some(_) if asked.has("user_server") => {
                "Sign-in: this plugin can open your browser at the server whose address you enter \
                 when you press Connect, and keep the sign-in it gets on this PC."
                    .into()
            }
            Some(at) => format!(
                "Sign-in: this plugin can open your browser at `{}` when you press Connect, and \
                 keep the sign-in it gets on this PC.",
                at.host
            ),
            None => "Sign-in: this plugin can open your browser for a sign-in, when you click \
                     for it."
                .into(),
        };
        // Another place to sign in at is news, also with nothing new granted.
        let moved = old.is_some_and(|o| o.manifest.sign_in != *at);
        add("sign_in", text, moved || !given.has("sign_in"));
    }
    if asked.has("secrets") {
        let text = "Sign-in data: StarOrg Codex keeps this plugin's sign-in in your system's \
                    password store.";
        add("secrets", text.into(), !given.has("secrets"));
    }
    if let Some(bytes) = asked.storage() {
        let kept = if asked.has("log") {
            " What it saved stays when you lower what it may read of the game's log."
        } else {
            ""
        };
        let text = format!(
            "Saved data: this plugin can keep up to {} on this PC, also between runs.{kept}",
            size_text(bytes)
        );
        add("storage", text, given.storage() < Some(bytes));
    }
    if let Some(bytes) = asked.data() {
        let starts = match data_limit {
            Some(limit) if limit != bytes => format!("starts with {}", size_text(limit)),
            _ => "starts with that".into(),
        };
        let text = format!(
            "Saved data: this plugin keeps a database on this PC. It would like up to {} and \
             {starts}. Only you can raise that, on the plugin's page.",
            size_text(bytes)
        );
        // A larger one is not more: the limit is the user's.
        add("data", text, !given.has("data"));
    }
    if let Some(n) = asked.value_count() {
        let s = if n == 1 { "" } else { "s" };
        let text = format!(
            "Live values: this plugin can show {n} value{s} of its own in your cockpit windows on \
             this PC."
        );
        add("values", text, given.value_count() < Some(n));
    }
    let kinds = asked.content();
    if !kinds.is_empty() {
        let text = format!(
            "Cockpit content: {} for the designer. They are data that StarOrg Codex draws.{}",
            content_counts(package.content()),
            if kinds.contains(&ContentGrant::Overlays) {
                " An overlay template is only shown once you make an overlay of your own from it."
            } else {
                ""
            },
        );
        let had = given.content();
        add("content", text, kinds.iter().any(|k| !had.contains(k)));
    }
    if package.signer.is_private() && !package.manifest.settings.is_empty() {
        let n = package.manifest.settings.len();
        let options = option_changes(package, old);
        let with = |c| options.iter().filter(|o| o.change == c).count();
        let what = if n == 1 {
            "1 switch of its own on its page. It is off until you turn it on.".into()
        } else {
            format!("{n} switches of its own on its page. They are off until you turn them on.")
        };
        let again = match with(Change::Changed) {
            0 => String::new(),
            1 => " 1 of them says something else than before and is switched off.".into(),
            n => format!(" {n} of them say something else than before and are switched off."),
        };
        let more = with(Change::New) + with(Change::Changed) > 0;
        add("options", format!("Options: {what}{again}"), more);
    }
    if let Some(bytes) = asked.memory().filter(|n| *n > PLAIN_MEMORY) {
        let text = format!("Memory: up to {} while it runs.", size_text(bytes));
        add(
            "memory",
            text,
            given.memory().unwrap_or(PLAIN_MEMORY) < bytes,
        );
    }
    // Against the old package: the grants say only that it has some.
    let old = old.map(|o| &o.manifest);
    if asked.has("links") {
        for l in &package.manifest.links {
            let had = given.has("links") && old.is_some_and(|o| o.links.contains(l));
            add("links", link_line(l), !had);
        }
    }
    if asked.has("opens") {
        for o in &package.manifest.opens {
            let had = given.has("opens") && old.is_some_and(|old| old.opens.contains(o));
            add("opens", open_line(o), !had);
        }
    }
    out
}

/// The package's own words, in quotes and in a direction of their own (U+2068 to U+2069), so that
/// they cannot reorder the app's. The manifest lets no such character into a label.
fn quoted(label: &str) -> String {
    format!("\"\u{2068}{label}\u{2069}\"")
}

/// What a parameter takes, with its limits.
fn param_text(p: &LinkParam) -> String {
    let takes = match &p.kind {
        LinkParamKind::Text { max_chars } => format!("text, at most {max_chars} characters"),
        LinkParamKind::Number { min, max } => format!("a number from {min} to {max}"),
        LinkParamKind::Bool => "yes or no".into(),
        LinkParamKind::Choice { choices } => format!("one of `{}`", choices.join(", ")),
    };
    let left_out = if p.required { "" } else { "; may be left out" };
    format!("`{}` ({takes}{left_out})", p.name)
}

/// One link the plugin takes, with everything an update could change about it. The label is the
/// package's.
fn link_line(l: &LinkDecl) -> String {
    let (label, name) = (quoted(&l.label), &l.name);
    if l.opens_page {
        return format!(
            "Link: a website or another app can ask to show this plugin's page in StarOrg Codex \
             ({label}, `{name}`). You are asked first."
        );
    }
    let names: Vec<String> = l.params.iter().map(param_text).collect();
    let with = match names.is_empty() {
        true => String::new(),
        false => format!(" with {}", list(&names)),
    };
    format!(
        "Link: a website or another app can hand this plugin {label} (`{name}`){with}. You \
         are asked each time and see what it says."
    )
}

/// One button on the plugin's page. The label is the package's.
fn open_line(o: &OpenDecl) -> String {
    let label = quoted(&o.label);
    match &o.target {
        OpenTarget::Web { host, path } => format!(
            "Button: {label} on this plugin's page opens `https://{host}{path}` in your \
             browser when you press it."
        ),
        OpenTarget::Screen(name) => {
            let screen = OPEN_SCREENS.iter().find(|(n, _)| n == name);
            let screen = screen.map_or("", |(_, label)| label);
            format!(
                "Button: {label} on this plugin's page shows {screen} in StarOrg Codex when you \
                 press it."
            )
        }
    }
}

/// The switches of a private package against those of the installed one.
fn option_changes(new: &Package, old: Option<&Package>) -> Vec<OptionLine> {
    if !new.signer.is_private() {
        return Vec::new();
    }
    let old = old.map_or(&[][..], |o| &o.manifest.settings);
    let new = &new.manifest.settings[..];
    let line = |f: &SettingField, change| OptionLine {
        key: f.key.clone(),
        label: f.label.clone(),
        help: f.help.clone(),
        change,
    };
    let mut out: Vec<OptionLine> = (new.iter())
        .map(|f| {
            let change = match old.iter().find(|o| o.key == f.key) {
                None => Change::New,
                Some(o) if (&o.label, &o.help) == (&f.label, &f.help) => Change::Same,
                Some(_) => Change::Changed,
            };
            line(f, change)
        })
        .collect();
    let gone = (old.iter()).filter(|o| new.iter().all(|f| f.key != o.key));
    out.extend(gone.map(|o| line(o, Change::Gone)));
    out
}

fn content_changes(package: &Package, old: &[ContentItem]) -> Vec<ContentLine> {
    let (new, slug) = (package.content(), package.slug());
    let find = |all: &[ContentItem], i: &ContentItem| {
        let same = |o: &&ContentItem| o.kind == i.kind && o.name == i.name;
        all.iter().find(same).map(|o| o.sha256)
    };
    let mut out: Vec<ContentLine> = Vec::new();
    for i in new {
        let change = match find(old, i) {
            None => Change::New,
            Some(h) if h == i.sha256 => Change::Same,
            Some(_) => Change::Changed,
        };
        let shown = i.kind != ContentGrant::Looks && change != Change::Same;
        out.push(ContentLine {
            kind: i.kind,
            name: i.name.clone(),
            change,
            document: shown.then(|| i.text(slug.as_deref())).flatten(),
        });
    }
    out.extend(
        (old.iter().filter(|o| find(new, o).is_none())).map(|o| ContentLine {
            kind: o.kind,
            name: o.name.clone(),
            change: Change::Gone,
            document: None,
        }),
    );
    out
}
