//! Install, update, change and remove, from the official list and from a file (spec 22.5, 22.6
//! and 22.9.5). Packages are made here and signed by nobody ([`Package::unsigned`]), except the
//! signed fixture the whole path runs with; statements are the signed fixtures. No network.

use std::collections::BTreeMap;

use starorg_core::source::plugin_index::{
    BlockEntry, BuildBlock, Index, IndexEntry, RawStatement, ReasonCode, VersionRange,
    damaged_state_path, state_path,
};
use starorg_plugin_api::Manifest;

use super::*;
use crate::installed::installed_path;
use crate::package::{KeyId, PackageError, hex, sha256};
use crate::package_tests::{PACKAGE, SIG, zip_of};
use crate::review::{Change, Standing};

const LIGHTS: &str = "com.example.lights";
const OTHER: &str = "com.example.other";
const NOW: u64 = 1_800_000_000;

const PLUGIN_KEY: &str = include_str!("../tests/fixtures/package-v1/plugin-key.pub");
const SPARE_KEY: &str = include_str!("../tests/fixtures/package-v1/spare-key.pub");
const UPDATER_KEY: &str = include_str!("../tests/fixtures/package-v1/updater-key.pub");
const STATEMENT_KEY: &str = include_str!("../tests/fixtures/statement-v1/statement-key.pub");
/// For `com.example.lights`: counter 1, lowest version 1.0.0.
const STATEMENT: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s1.json");
const STATEMENT_SIG: &[u8] = include_bytes!("../tests/fixtures/statement-v1/s1.json.sig");

const NONE: AtBuild<'static> = AtBuild {
    min: &[],
    blocked: &[],
    lifted: &[],
};

type During = Box<dyn FnOnce(&Path) + Send>;

#[derive(Default)]
struct DeskState {
    now: u64,
    developer: bool,
    /// The answers of the user, first first; none left is a "Cancel".
    answers: Vec<bool>,
    asked: Vec<Ask>,
    /// What a read of the official list gives; `None`: offline.
    index: Option<Index>,
    /// Without the signed statement.
    no_statement: bool,
    /// With a statement whose signature is not its own.
    bad_statement: bool,
    files: BTreeMap<String, Vec<u8>>,
    requests: Vec<String>,
    /// `hold`, `resume`, `consent`, `removed` as they came.
    calls: Vec<String>,
    does_not_stop: bool,
    /// The consent cannot be ended on disk.
    consent_stays: bool,
    /// Changes the world while a plugin is told to stop.
    during_hold: Option<During>,
    /// Changes the world while a dialog is open.
    during: Option<During>,
    data: PathBuf,
}

struct Desk(Mutex<DeskState>);

impl Confirm for Desk {
    fn confirm(&self, ask: &Ask) -> bool {
        let mut s = lock(&self.0);
        s.asked.push(ask.clone());
        if let Some(during) = s.during.take() {
            during(&s.data);
        }
        !s.answers.is_empty() && s.answers.remove(0)
    }
}

impl Desk {
    fn call(&self, what: &str, id: &PluginId) {
        lock(&self.0).calls.push(format!("{what} {id}"));
    }
}

impl Side for Desk {
    fn now(&self) -> u64 {
        lock(&self.0).now
    }
    fn developer(&self) -> bool {
        lock(&self.0).developer
    }
    fn read_index(&self, ids: &[IndexId]) -> Option<IndexRead> {
        let s = lock(&self.0);
        let index = s.index.clone()?;
        let lights = ids.iter().find(|i| i.as_str() == LIGHTS);
        let raw = lights.filter(|_| !s.no_statement).map(|id| RawStatement {
            id: id.clone(),
            json: STATEMENT.to_vec(),
            signature: if s.bad_statement {
                b"x".to_vec()
            } else {
                STATEMENT_SIG.to_vec()
            },
        });
        Some(IndexRead {
            repo_id: 1,
            commit: "0".repeat(40),
            index,
            statements: raw.into_iter().collect(),
        })
    }
    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, String> {
        let mut s = lock(&self.0);
        s.requests.push(url.to_string());
        let body = s.files.get(url).cloned().ok_or("no such file")?;
        assert!(body.len() as u64 <= max);
        Ok(body)
    }
    fn hold(&self, id: &PluginId) -> bool {
        self.call("hold", id);
        let mut s = lock(&self.0);
        if let Some(during) = s.during_hold.take() {
            during(&s.data);
        }
        !s.does_not_stop
    }
    fn resume(&self, id: &PluginId) {
        self.call("resume", id);
    }
    fn consent_ended(&self, id: &PluginId) -> Result<(), String> {
        self.call("consent", id);
        if lock(&self.0).consent_stays {
            return Err("not saved".into());
        }
        Ok(())
    }
    fn removed(&self, id: &PluginId) -> Result<(), String> {
        self.call("removed", id);
        Ok(())
    }
    fn changed(&self) {}
}

struct Setup {
    _dir: tempfile::TempDir,
    data: PathBuf,
    desk: Arc<Desk>,
    app: Installer,
}

fn id(text: &str) -> PluginId {
    PluginId::parse(text).unwrap()
}

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// The most a package here may ask for.
const CEILING: &str = "net = [\"api.example.org\", \"hooks.example.com\", \"new.example.org\"]\n\
     log = \"raw\"\nstorage = \"1MiB\"\ndata = \"200MiB\"\nvalues = 8\nmemory = \"64MiB\"\n\
     content = [\"looks\", \"panels\", \"mfds\"]\nteam = true\nshared = [\"frame\", \"help\"]\n\
     user_origin = [\"ws\", \"auth\"]\nsign_in = true\nsecrets = [\"token\", \"door\"]\n";

fn toml(id: &str, version: &str, caps: &str) -> String {
    let telemetry = if caps.contains("log =") {
        "[depends]\nrequires = [\"tools.starorg.telemetry\"]\n"
    } else {
        ""
    };
    format!(
        "[plugin]\nid = \"{id}\"\nname = \"Name in the package\"\ndescription = \"Made up.\"\n\
         version = \"{version}\"\napi = \"1\"\nkind = [\"sink\"]\n{telemetry}[capabilities]\n{caps}\n"
    )
}

fn row(id: &str, repo: &'static str, keys: &[&str]) -> Row {
    let stub = toml(id, "0.0.0", CEILING).replace("Name in the package", "Lights");
    Row {
        slot: Slot {
            stub: Manifest::parse(&stub).unwrap(),
            keys: PluginKeys::new(keys, UPDATER_KEY).unwrap(),
            max_wasm: 1 << 20,
        },
        source: PluginSource {
            id: "com.example.lights",
            owner: "example",
            repo,
        },
        sent_per_day: 4 << 20,
    }
}

fn setup_with(at_build: AtBuild<'static>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().to_path_buf();
    let desk = Arc::new(Desk(Mutex::new(DeskState {
        now: NOW,
        data: data.clone(),
        ..DeskState::default()
    })));
    let rows = vec![
        row(LIGHTS, "lights", &[PLUGIN_KEY, STATEMENT_KEY]),
        row(OTHER, "other", &[SPARE_KEY]),
    ];
    let app = IndexVersion::new(2, 3, 0);
    let app = Installer::new(data.clone(), rows, at_build, app, desk.clone());
    Setup {
        _dir: dir,
        data,
        desk,
        app,
    }
}

fn setup() -> Setup {
    setup_with(NONE)
}

/// A package that asks for `caps`; `mark` makes the bytes another file.
fn pack_of(id: &str, version: &str, caps: &str, mark: &str, extra: &[(&str, &[u8])]) -> Package {
    let m = Manifest::parse(&toml(id, version, caps)).unwrap();
    // As many live values as it says.
    let values: String = (0..m.capabilities.values.unwrap_or(0))
        .map(|n| format!("[values.v{n}]\nkind = \"bool\"\n"))
        .collect();
    pack_from(&(toml(id, version, caps) + "\n" + &values), mark, extra)
}

/// Said to be signed by the key of its id's row.
fn pack_from(toml: &str, mark: &str, extra: &[(&str, &[u8])]) -> Package {
    let key = if toml.contains(OTHER) {
        SPARE_KEY
    } else {
        PLUGIN_KEY
    };
    let mut files: Vec<(&str, &[u8])> = vec![
        ("plugin.toml", toml.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("LICENSE", mark.as_bytes()),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ];
    files.extend_from_slice(extra);
    Package::unsigned(&zip_of(&files), KeyId::of_public_key(key).unwrap()).unwrap()
}

fn pack(version: &str, caps: &str) -> Package {
    pack_of(LIGHTS, version, caps, "MIT", &[])
}

fn entry(p: &Package) -> IndexEntry {
    let v = p.version();
    IndexEntry {
        version: IndexVersion::new(v.major, v.minor, v.patch),
        sha256: hex(&p.sha256),
        size: p.bytes.len() as u64,
        key_id: "0123456789ABCDEF".into(),
        min_app: IndexVersion::ZERO,
        yanked: false,
    }
}

fn index_of(entries: Vec<IndexEntry>) -> Index {
    let mut index = Index::default();
    index
        .plugins
        .insert(IndexId::parse(LIGHTS).unwrap(), entries);
    index
}

fn block(n: u64, versions: VersionRange) -> BlockEntry {
    BlockEntry {
        block: n,
        plugin: IndexId::parse(LIGHTS).unwrap(),
        versions,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    }
}

impl Setup {
    fn set(&self, change: impl FnOnce(&mut DeskState)) {
        change(&mut lock(&self.desk.0));
    }

    fn answers(&self, answers: &[bool]) {
        self.set(|s| {
            s.answers = answers.to_vec();
            s.asked.clear();
        });
    }

    /// The dialogs since the last [`Self::answers`].
    fn asked(&self) -> Vec<Ask> {
        lock(&self.desk.0).asked.clone()
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.desk.0).calls)
    }

    fn list(&self, packages: &[&Package]) {
        let entries = packages.iter().map(|p| entry(p)).collect();
        self.set(|s| s.index = Some(index_of(entries)));
    }

    fn review(&self, p: &Package) -> Result<Ticket, Refusal> {
        self.app.review_package(p.clone())
    }

    /// A reviewed file, installed with every dialog answered by "yes".
    fn install(&self, p: &Package, pick: Option<Pick>) {
        let t = self.review(p).unwrap();
        self.answers(&[true, true]);
        self.app.install(t.number, pick).unwrap();
    }

    fn installed(&self) -> Installed {
        Installed::read(&self.data).unwrap()
    }

    fn given(&self) -> Given {
        let i = self.installed();
        i.get(&id(LIGHTS)).unwrap().given.clone()
    }

    fn state(&self) -> PackageState {
        self.app.package_state(&id(LIGHTS))
    }
}

fn quiet(version: &str) -> Package {
    pack(version, "storage = \"64KiB\"")
}

// --- From the list and from a file ------------------------------------------------------------

/// The signed fixture through both ways: the same review but for where it came from.
#[test]
fn file_and_index_use_one_review() {
    let bundle = zip_of(&[("a.scplugin", PACKAGE), ("a.scplugin.sig", SIG)]);
    let listed = IndexEntry {
        version: IndexVersion::new(1, 2, 0),
        sha256: hex(&sha256(PACKAGE)),
        size: PACKAGE.len() as u64,
        key_id: "0123456789ABCDEF".into(),
        min_app: IndexVersion::ZERO,
        yanked: false,
    };
    let s = setup();
    s.set(|d| {
        d.index = Some(index_of(vec![listed]));
        let url = "https://github.com/example/lights/releases/download/v1.2.0/\
                   com.example.lights-1.2.0.scplugin";
        d.files.insert(url.into(), PACKAGE.to_vec());
        d.files.insert(format!("{url}.sig"), SIG.to_vec());
    });
    let path = s.data.join("picked.zip");
    std::fs::write(&path, &bundle).unwrap();
    let file = s.app.review_file(&path).unwrap();
    let index = s.app.review_index(&id(LIGHTS)).unwrap();
    assert_eq!(index.review.origin, Origin::Index);
    assert_eq!(index.review.standing, Standing::Published);
    assert_eq!(index.review.name, "Lights", "the stub's name");
    let as_file = Review {
        origin: Origin::File,
        ..index.review.clone()
    };
    assert_eq!(file.review, as_file);
    // One review waits at a time.
    assert_eq!(s.app.install(file.number, None), Err(Refusal::TicketOver));
    s.app.install(index.number, None).unwrap();
    assert_eq!(s.given().origin, Origin::Index);
    assert!(s.given().listed);
    let e = s.installed().get(&id(LIGHTS)).unwrap().clone();
    let crate::package::Signer::StarOrg { key_id } = e.signer;
    assert!(PLUGIN_KEY.contains(&key_id.to_string()));
    assert_eq!(s.app.review_index(&id(LIGHTS)), Err(Refusal::NothingNewer));
    assert_eq!(s.app.review_file(&path), Err(Refusal::AlreadyInstalled));
}

#[test]
fn an_index_install_needs_a_valid_statement() {
    let s = setup();
    s.list(&[&quiet("1.0.0")]);
    s.set(|d| d.no_statement = true);
    assert_eq!(s.app.review_index(&id(LIGHTS)), Err(Refusal::NoList));
    s.set(|d| d.index = None);
    assert_eq!(s.app.review_index(&id(LIGHTS)), Err(Refusal::NoList));
    assert!(lock(&s.desk.0).requests.is_empty());
}

#[test]
fn file_listed_must_match() {
    let s = setup();
    let (listed, other) = (quiet("1.0.0"), pack_of(LIGHTS, "1.0.0", "", "other", &[]));
    s.list(&[&listed]);
    let t = s.review(&listed).unwrap();
    assert_eq!(t.review.standing, Standing::Published);
    s.set(|d| d.developer = true);
    let refused = Err(Refusal::NotThePublished(v("1.0.0")));
    assert_eq!(s.review(&other), refused, "not even with Developer tools");
    // The stored listing decides as well.
    s.set(|d| d.index = None);
    assert_eq!(s.review(&other), refused);
    let size = {
        let mut e = entry(&listed);
        e.size += 1;
        e
    };
    s.set(|d| d.index = Some(index_of(vec![size])));
    assert_eq!(s.review(&listed), refused);
}

#[test]
fn file_yanked_is_refused() {
    let s = setup();
    let p = quiet("1.0.0");
    let mut e = entry(&p);
    e.yanked = true;
    s.set(|d| d.index = Some(index_of(vec![e])));
    assert_eq!(s.review(&p), Err(Refusal::Yanked));
}

#[test]
fn file_older_than_published_is_refused() {
    let s = setup();
    let (old, new) = (quiet("1.0.0"), quiet("1.1.0"));
    s.list(&[&old, &new]);
    let refused = s.review(&old).unwrap_err();
    assert_eq!(refused, Refusal::OlderThanPublished(v("1.1.0")));
    assert_eq!(
        refused.to_string(),
        "Older than the published version 1.1.0"
    );
    // One this app cannot run, or one that was withdrawn, does not count.
    for change in [(|e| e.yanked = true) as fn(&mut IndexEntry), |e| {
        e.min_app = IndexVersion::new(2, 4, 0)
    }] {
        let mut newer = entry(&new);
        change(&mut newer);
        s.set(|d| d.index = Some(index_of(vec![entry(&old), newer])));
        assert!(s.review(&old).is_ok());
    }
    assert_eq!(s.review(&new), Err(Refusal::NeedsApp(v("2.4.0"))));
}

#[test]
fn file_unlisted_needs_developer_tools() {
    let s = setup();
    let p = quiet("1.1.0");
    s.list(&[&quiet("1.0.0")]);
    let refused = s.review(&p).unwrap_err();
    assert_eq!(refused.to_string(), "This version is not published.");
    s.set(|d| d.developer = true);
    let t = s.review(&p).unwrap();
    assert_eq!(t.review.standing, Standing::NotPublished);
    s.app.install(t.number, None).unwrap();
    assert!(!s.given().listed);
    assert_eq!(s.state(), PackageState::Ready);
    // Not for one without Developer tools, and a later read says so.
    s.set(|d| d.developer = false);
    assert_eq!(s.state(), PackageState::HeldNotListed);
    s.set(|d| d.now += 60);
    s.app.refresh();
    assert_eq!(s.state(), PackageState::NotThePublished);
}

#[test]
fn file_install_offline() {
    let s = setup();
    let (p, same_id) = (quiet("1.0.0"), quiet("0.9.0"));
    let t = s.review(&p).unwrap();
    assert_eq!(t.review.standing, Standing::NotChecked);
    s.app.install(t.number, None).unwrap();
    assert_eq!(s.state(), PackageState::HeldNotListed);
    // A read lists it with the same bytes: it starts, and is a published one.
    s.set(|d| d.now += 60);
    s.list(&[&p]);
    s.app.refresh();
    assert_eq!(s.state(), PackageState::Ready);
    assert!(s.given().listed);
    assert!(s.app.view(&id(LIGHTS)).unwrap().published);
    // From here on another hash under this version stops it.
    let other = pack_of(LIGHTS, "1.0.0", "", "other", &[]);
    s.list(&[&other]);
    s.calls();
    s.app.refresh();
    assert_eq!(s.state(), PackageState::NotThePublished);
    assert_eq!(s.calls(), [format!("consent {LIGHTS}")]);

    // The list names the plugin without this version: stopped.
    let s = setup();
    let t = s.review(&p).unwrap();
    s.app.install(t.number, None).unwrap();
    s.set(|d| d.now += 60);
    s.list(&[&same_id]);
    s.app.refresh();
    assert_eq!(s.state(), PackageState::NotThePublished);

    // A version in the stored listing installs and runs with no network at all.
    let s = setup();
    s.list(&[&p]);
    s.app.refresh();
    s.set(|d| d.index = None);
    let t = s.review(&p).unwrap();
    assert_eq!(t.review.standing, Standing::Published);
    s.app.install(t.number, None).unwrap();
    assert_eq!(s.state(), PackageState::Ready);
}

/// Spec 22.6: what a review with the list would refuse does not start when the list comes later,
/// with Developer tools or without.
#[test]
fn a_held_copy_is_reviewed_by_the_read_that_lists_it() {
    let (p, newer, low) = (quiet("1.0.0"), quiet("1.0.1"), quiet("0.9.0"));
    let changed = |change: fn(&mut IndexEntry)| {
        let mut e = entry(&p);
        change(&mut e);
        e
    };
    let older = "older than the published version 1.0.1";
    for (n, (copy, entries, code, text)) in [
        (
            &p,
            vec![changed(|e| e.yanked = true), entry(&newer)],
            "withdrawn",
            "this version was withdrawn",
        ),
        (
            &p,
            vec![entry(&p), entry(&newer)],
            "older_than_published",
            older,
        ),
        (
            &p,
            vec![changed(|e| e.min_app = IndexVersion::new(2, 4, 0))],
            "needs_newer_app",
            "it needs StarOrg Codex 2.4.0 or later",
        ),
        // The signed minimum is 1.0.0.
        (
            &low,
            vec![entry(&low)],
            "below_minimum",
            "this version is older than the lowest one StarOrg still allows",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        for developer in [false, true] {
            let s = setup();
            let t = s.review(copy).unwrap();
            assert_eq!(t.review.standing, Standing::NotChecked);
            s.app.install(t.number, None).unwrap();
            s.set(|d| {
                d.now += 60;
                d.developer = developer;
                d.index = Some(index_of(entries.clone()));
            });
            s.calls();
            s.app.refresh();
            let state = s.state();
            assert_eq!((state.code(), state.text().as_str()), (code, text), "{n}");
            assert!(!s.given().listed, "row {n}");
            assert_eq!(s.calls(), [format!("consent {LIGHTS}")], "row {n}");
            // Nor at the next read.
            s.app.refresh();
            assert_eq!(s.state().code(), code, "row {n}");
            // The same file, reviewed on a fresh PC with the list, is refused.
            let online = setup();
            online.set(|d| d.index = Some(index_of(entries.clone())));
            assert!(online.review(copy).is_err(), "row {n}");
        }
    }

    // Once nothing stands against it any more it is a published one.
    let s = setup();
    let t = s.review(&p).unwrap();
    s.app.install(t.number, None).unwrap();
    let mut withdrawn = entry(&newer);
    s.set(|d| {
        d.now += 60;
        d.index = Some(index_of(vec![entry(&p), withdrawn.clone()]));
    });
    s.app.refresh();
    let view = s.app.view(&id(LIGHTS)).unwrap();
    assert_eq!(view.update, Some(v("1.0.1")));
    withdrawn.yanked = true;
    s.set(|d| d.index = Some(index_of(vec![entry(&p), withdrawn])));
    s.app.refresh();
    assert_eq!(s.state(), PackageState::Ready);
    assert!(s.given().listed);

    // From then on it goes on when it is withdrawn, and its page warns.
    assert!(!s.app.view(&id(LIGHTS)).unwrap().yanked);
    s.set(|d| d.index = Some(index_of(vec![changed(|e| e.yanked = true), entry(&newer)])));
    s.app.refresh();
    assert_eq!(s.state(), PackageState::Ready);
    assert!(s.app.view(&id(LIGHTS)).unwrap().yanked);
}

/// The package's own `min_app` is signed. The list's is not, and an unlisted file has none.
#[test]
fn the_packages_own_min_app_counts() {
    let needs = |app: &str| {
        let line = format!("api = \"1\"\nmin_app = \"{app}\"");
        pack_from(
            &toml(LIGHTS, "1.0.0", "").replace("api = \"1\"", &line),
            "MIT",
            &[],
        )
    };
    let (new, fits) = (needs("2.4.0"), needs("2.3.0"));
    let refused = Err(Refusal::NeedsApp(v("2.4.0")));
    // Listed, with a lower one in the list.
    let s = setup();
    s.list(&[&new]);
    assert_eq!(s.review(&new), refused);
    s.list(&[&fits]);
    assert!(s.review(&fits).is_ok());
    // Not listed, with Developer tools.
    let s = setup();
    s.list(&[&quiet("0.9.0")]);
    s.set(|d| d.developer = true);
    assert_eq!(s.review(&new), refused);
    // Offline.
    let s = setup();
    assert_eq!(s.review(&new), refused);
    assert!(s.review(&fits).is_ok());
}

/// A key this app release took out of the row: what it signed stops, whatever the list says.
#[test]
fn a_dropped_key_stops_what_it_signed() {
    let s = setup();
    let p = quiet("1.0.0");
    s.list(&[&p]);
    s.install(&p, None);
    assert_eq!(s.state(), PackageState::Ready);
    s.set(|d| d.developer = true);
    let rows = vec![row(LIGHTS, "lights", &[STATEMENT_KEY])];
    let app = IndexVersion::new(2, 3, 1);
    let next = Installer::new(s.data.clone(), rows, NONE, app, s.desk.clone());
    let state = next.package_state(&id(LIGHTS));
    assert_eq!(state, PackageState::KeyNotKnown);
    assert_eq!(state.code(), "key_not_known");
    s.calls();
    next.refresh();
    assert_eq!(s.calls(), [format!("consent {LIGHTS}")]);
    // It can still be removed.
    next.uninstall(&id(LIGHTS), Saved::Keep).unwrap();
}

#[test]
fn file_blocked_is_refused() {
    let s = setup();
    s.set(|d| d.developer = true);
    let p = quiet("1.1.0");
    // The list never had this version.
    let mut index = index_of(vec![entry(&quiet("1.0.0"))]);
    index.blocked = vec![block(3, VersionRange::All)];
    s.set(|d| d.index = Some(index));
    let refused = Err(Refusal::Blocked(ReasonCode::Security));
    assert_eq!(s.review(&p), refused);
    // Offline the block stands, and so does one of the app release.
    s.set(|d| d.index = None);
    assert_eq!(s.review(&p), refused);
    const BLOCKS: &[BuildBlock] = &[BuildBlock {
        block: 1,
        plugin: LIGHTS,
        versions: VersionRange::All,
        reason: ReasonCode::Security,
    }];
    let s = setup_with(AtBuild {
        blocked: BLOCKS,
        ..NONE
    });
    assert_eq!(s.review(&p), refused);
}

#[test]
fn below_the_signed_minimum_is_refused() {
    let s = setup();
    s.set(|d| d.developer = true);
    s.list(&[&quiet("1.0.0")]);
    assert_eq!(s.review(&quiet("0.9.0")), Err(Refusal::BelowMinimum));
}

#[test]
fn second_copy() {
    let s = setup();
    let p = quiet("1.0.0");
    s.install(&p, None);
    let before = std::fs::read(installed_path(&s.data)).unwrap();
    let refused = s.review(&p).unwrap_err();
    assert_eq!(refused.to_string(), "Already installed.");
    assert_eq!(std::fs::read(installed_path(&s.data)).unwrap(), before);
}

#[test]
fn same_version_other_bytes() {
    let s = setup();
    let other = pack_of(LIGHTS, "1.0.0", "", "other", &[]);
    s.install(&quiet("1.0.0"), None);
    let refused = Refusal::Installed(InstalledError::OtherBytes);
    assert_eq!(s.review(&other), Err(refused.clone()));
    assert_eq!(
        refused.to_string(),
        "Another file with this version is installed."
    );
    s.app.uninstall(&id(LIGHTS), Saved::Keep).unwrap();
    assert_eq!(s.review(&other), Err(refused));
    s.install(&quiet("1.0.0"), None);
}

#[test]
fn lower_version() {
    let s = setup();
    s.install(&quiet("1.1.0"), None);
    let refused = Err(Refusal::Installed(InstalledError::LowerVersion));
    assert_eq!(s.review(&quiet("1.0.0")), refused);
    s.app.uninstall(&id(LIGHTS), Saved::Delete).unwrap();
    assert_eq!(s.review(&quiet("1.0.0")), refused);
}

#[test]
fn other_id() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    s.install(&pack_of(OTHER, "0.1.0", "", "MIT", &[]), None);
    let i = s.installed();
    assert_eq!(i.get(&id(LIGHTS)).unwrap().version, v("1.0.0"));
    assert_eq!(i.get(&id(OTHER)).unwrap().version, v("0.1.0"));
    // Without a slot nothing installs.
    let stranger = pack_of("com.example.stranger", "1.0.0", "", "MIT", &[]);
    let refused = s.review(&stranger);
    assert_eq!(refused, Err(Refusal::Package(PackageError::NoSlot)));
}

#[test]
fn listed_hash_replaces_unlisted_file_hash() {
    let s = setup();
    let (handed_out, released) = (
        quiet("1.0.0"),
        pack_of(LIGHTS, "1.0.0", "storage = \"64KiB\"", "built by CI", &[]),
    );
    s.set(|d| d.developer = true);
    s.install(&handed_out, None);
    s.set(|d| d.now += 60);
    s.list(&[&released]);
    s.app.refresh();
    assert_eq!(s.state(), PackageState::NotThePublished);
    assert_eq!(s.app.view(&id(LIGHTS)).unwrap().update, Some(v("1.0.0")));
    let t = s.review(&released).unwrap();
    assert!(t.review.replaces_unpublished);
    s.app.install(t.number, None).unwrap();
    assert_eq!(s.state(), PackageState::Ready);
    let i = s.installed();
    assert_eq!(i.get(&id(LIGHTS)).unwrap().sha256, released.sha256);
    assert_eq!(i.seen(&id(LIGHTS)).unwrap().sha256, Some(released.sha256));
    assert!(installed::load(&s.data, &i, &id(LIGHTS)).is_ok());

    // Installed as listed: a list that changes its mind does not replace it.
    s.list(&[&handed_out]);
    let refused = Err(Refusal::Installed(InstalledError::OtherBytes));
    assert_eq!(s.review(&handed_out), refused);
    assert_eq!(s.state(), PackageState::NotThePublished);
}

#[test]
fn file_swapped_after_review() {
    let s = setup();
    let path = s.data.join("picked.zip");
    let bundle = zip_of(&[("a.scplugin", PACKAGE), ("a.scplugin.sig", SIG)]);
    std::fs::write(&path, bundle).unwrap();
    let t = s.app.review_file(&path).unwrap();
    std::fs::write(&path, b"something else").unwrap();
    s.app.install(t.number, None).unwrap();
    let i = s.installed();
    assert_eq!(i.get(&id(LIGHTS)).unwrap().sha256, sha256(PACKAGE));
}

/// A ticket is good once, for five minutes, and only the last one.
#[test]
fn tickets() {
    let s = setup();
    let over = Err(Refusal::TicketOver);
    let first = s.review(&quiet("1.0.0")).unwrap().number;
    let second = s.review(&quiet("1.0.0")).unwrap().number;
    assert_eq!(s.app.install(first, None), over);
    s.set(|d| d.now += TICKET_SECONDS + 1);
    assert_eq!(s.app.install(second, None), over);
    let third = s.review(&quiet("1.0.0")).unwrap().number;
    s.app.cancel(third + 1);
    s.app.cancel(third);
    assert_eq!(s.app.install(third, None), over);
    // A clock set back does not make one last longer.
    let fourth = s.review(&quiet("1.0.0")).unwrap().number;
    s.set(|d| d.now -= 1);
    assert_eq!(s.app.install(fourth, None), over);
    // A refused review leaves none behind.
    let fifth = s.review(&quiet("1.0.0")).unwrap().number;
    assert!(
        s.review(&pack_of("com.example.no", "1.0.0", "", "", &[]))
            .is_err()
    );
    assert_eq!(s.app.install(fifth, None), over);
    let last = s.review(&quiet("1.0.0")).unwrap().number;
    s.app.install(last, None).unwrap();
    assert_eq!(s.app.install(last, None), over);
}

// --- What the review says ---------------------------------------------------------------------

const LOG_AND_NET: &str = "net = [\"api.example.org\"]\nlog = \"raw\"";

fn kinds(r: &Review) -> Vec<(&'static str, bool)> {
    r.lines.iter().map(|l| (l.kind, l.more)).collect()
}

fn text_of(r: &Review, kind: &str) -> String {
    r.lines
        .iter()
        .find(|l| l.kind == kind)
        .unwrap()
        .text
        .clone()
}

#[test]
fn grant_lines() {
    let s = setup();
    let t = s
        .review(&pack(
            "1.0.0",
            "net = [\"api.example.org\", \"hooks.example.com/in/abc/\"]\nstorage = \"64KiB\"\n\
             log = \"redacted\"\nteam = true\nsign_in = true\nsecrets = [\"token\"]\n\
             shared = [\"frame\", \"help\"]\nuser_origin = [\"ws\"]",
        ))
        .unwrap();
    let r = &t.review;
    let names: Vec<&str> = kinds(r).iter().map(|(k, _)| *k).collect();
    assert_eq!(
        names,
        [
            "log",
            "shared",
            "team",
            "net",
            "net",
            "user_origin",
            "sign_in",
            "secrets",
            "storage"
        ]
    );
    assert!(r.lines.iter().all(|l| l.more));
    let net: Vec<&String> = (r.lines.iter())
        .filter(|l| l.kind == "net")
        .map(|l| &l.text)
        .collect();
    assert!(net[0].starts_with(
        "Internet: this plugin can send to and read from whoever receives at `api.example.org`. \
         StarOrg Codex does not check what it sends. It limits how often and how much: 4 MiB a day."
    ));
    assert!(net[0].contains("list of stopped plugins"));
    assert!(net[1].contains("at `hooks.example.com`, only under `/in/abc/`."));
    assert!(text_of(r, "storage").starts_with(
        "Saved data: this plugin can keep up to 64 KiB on this PC, also between runs."
    ));
    assert!(text_of(r, "log").contains("Your handle, other players' names"));
    // The name in the package is shown nowhere.
    assert!(!format!("{r:?}").contains("Name in the package"));
}

#[test]
fn lines_for_data_values_content_memory() {
    let s = setup();
    let panel = br#"{"button": "made up"}"#;
    let content: [(&str, &[u8]); 4] = [
        ("content/looks/a.json", b"{}"),
        ("content/looks/b.json", b"{}"),
        ("content/panels/p.json", panel),
        ("content/mfds/m.json", b"{}"),
    ];
    let caps = "data = \"200MiB\"\nvalues = 3\nmemory = \"64MiB\"\n\
                content = [\"looks\", \"panels\", \"mfds\"]";
    let t = s
        .review(&pack_of(LIGHTS, "1.0.0", caps, "", &content))
        .unwrap();
    let r = &t.review;
    assert_eq!(
        text_of(r, "data"),
        "Saved data: this plugin keeps a database on this PC. It would like up to 200 MiB and \
         starts with 50 MiB. Only you can raise that, on the plugin's page."
    );
    assert_eq!(
        text_of(r, "values"),
        "Live values: this plugin can show 3 values of its own in your cockpit windows on this PC."
    );
    assert_eq!(
        text_of(r, "content"),
        "Cockpit content: 2 themes, 1 widget and 1 layout for the designer. They are data that \
         StarOrg Codex draws."
    );
    assert_eq!(text_of(r, "memory"), "Memory: up to 64 MiB while it runs.");
    // The window lists the buttons of these with the designer's own reader.
    let shown: Vec<&str> = (r.content.iter())
        .filter(|c| c.document.is_some())
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(shown, ["p", "m"]);
    s.app.install(t.number, None).unwrap();
    let asks = s.app.view(&id(LIGHTS)).unwrap().asks.unwrap();
    assert_eq!((asks.content, asks.memory), ([2, 1, 1], Some(64 << 20)));
    // What every plugin gets is not worth a line.
    let small = s.review(&pack_of(OTHER, "1.0.0", "memory = \"16MiB\"", "", &[]));
    assert!(small.unwrap().review.lines.is_empty());
}

#[test]
fn louder_line_names_what_leaves() {
    let louder = |grants: &[&str]| {
        let g = Granted::parse(grants).unwrap();
        crate::review::louder_line(&g)
    };
    for quiet in [
        &["log:raw"][..],
        &["net:api.example.org"],
        &["net:api.example.org", "storage:1", "sign_in", "data:1"],
        &["shared:frame", "team"],
    ] {
        assert_eq!(louder(quiet), None);
    }
    assert_eq!(
        louder(&["log:redacted", "net:b.example.org", "net:a.example.org/x/"]).unwrap(),
        "This plugin can read the game's log with your handle, other players' names and in-game \
         ids and can send to a.example.org and b.example.org. What it reads can leave this PC."
    );
    let raw = louder(&["log:raw", "user_origin:ws"]).unwrap();
    assert!(raw.contains(
        "the complete game log, with your server address and account id, your handle and other \
         players' names and ids and can send to the address you enter."
    ));
    let all = louder(&["log:events", "shared:help", "team", "net:a.example.org"]).unwrap();
    for part in ["what happens in your game", "calls for help", "the team"] {
        assert!(all.contains(part), "{part}");
    }

    // In a review: for the most it asks, and for each level.
    let s = setup();
    let r = s.review(&pack("1.0.0", LOG_AND_NET)).unwrap().review;
    let picks: Vec<(Pick, bool)> = (r.levels.iter())
        .map(|l| (l.pick, l.louder.is_some()))
        .collect();
    assert_eq!(
        picks,
        [
            (Pick::Off, false),
            (Pick::Level(LogGrant::Events), true),
            (Pick::Level(LogGrant::Redacted), true),
            (Pick::Level(LogGrant::Raw), true),
        ]
    );
    assert!(r.louder.unwrap().contains("the complete game log"));
}

// --- Dialogs ----------------------------------------------------------------------------------

/// Whatever is called with whatever, `raw` or player data with a way out is on only after the
/// dialog of that very call.
#[test]
fn raw_and_louder_need_the_backend_dialog() {
    let p = pack("1.0.0", LOG_AND_NET);
    let nothing = |s: &Setup| {
        assert!(!installed_path(&s.data).exists());
        assert!(!s.data.join("plugins/packages").exists());
    };
    for (pick, dialogs) in [
        (Pick::Off, 0),
        (Pick::Level(LogGrant::Events), 1),
        (Pick::Level(LogGrant::Redacted), 1),
        (Pick::Level(LogGrant::Raw), 2),
    ] {
        // Cancel in any of them installs nothing, and uses the ticket up.
        for yes in 0..dialogs {
            let s = setup();
            let t = s.review(&p).unwrap();
            s.answers(&vec![true; yes]);
            let r = s.app.install(t.number, Some(pick));
            assert_eq!(r, Err(Refusal::Cancelled));
            assert_eq!(s.asked().len(), yes + 1);
            assert!(s.calls().is_empty(), "nothing is stopped for a cancel");
            nothing(&s);
            s.answers(&[true, true]);
            let again = s.app.install(t.number, Some(pick));
            assert_eq!(again, Err(Refusal::TicketOver));
        }
        let s = setup();
        let t = s.review(&p).unwrap();
        s.answers(&vec![true; dialogs]);
        s.app.install(t.number, Some(pick)).unwrap();
        let asked = s.asked();
        assert_eq!(asked.len(), dialogs);
        let buttons: Vec<&str> = asked.iter().map(|a| a.yes).collect();
        assert_eq!(
            buttons,
            ["Allow", "Allow the complete log"][..dialogs].to_vec()
        );
        let g = s.given();
        assert_eq!(g.off.is_empty(), pick != Pick::Off);
    }
    // Without a pick, or with one nobody asked for: refused before any dialog.
    let s = setup();
    let t = s.review(&p).unwrap();
    assert_eq!(s.app.install(t.number, None), Err(Refusal::PickALevel));
    let events = pack("1.0.0", "net = [\"api.example.org\"]\nlog = \"events\"");
    for (package, pick) in [
        (&events, Pick::Level(LogGrant::Raw)),
        (&quiet("1.0.0"), Pick::Level(LogGrant::Events)),
        (&quiet("1.0.0"), Pick::Off),
    ] {
        let t = s.review(package).unwrap();
        s.answers(&[true, true]);
        assert_eq!(s.app.install(t.number, Some(pick)), Err(Refusal::NotAsked));
        assert!(s.asked().is_empty());
    }
    nothing(&s);

    // The page's switch: off at install, then up. Every step up asks, no step down does.
    let t = s.review(&p).unwrap();
    s.app.install(t.number, Some(Pick::Off)).unwrap();
    for (pick, dialogs) in [
        (Pick::Level(LogGrant::Raw), 2),
        (Pick::Level(LogGrant::Events), 0),
        (Pick::Level(LogGrant::Redacted), 1),
        (Pick::Off, 0),
        (Pick::Level(LogGrant::Redacted), 1),
        (Pick::Level(LogGrant::Raw), 2),
    ] {
        if dialogs > 0 {
            let before = s.given();
            s.answers(&vec![true; dialogs - 1]);
            let id = id(LIGHTS);
            assert_eq!(s.app.set_log(&id, pick), Err(Refusal::Cancelled));
            assert_eq!(s.given(), before);
        }
        s.answers(&[true, true]);
        s.app.set_log(&id(LIGHTS), pick).unwrap();
        assert_eq!(s.asked().len(), dialogs, "{pick:?}");
    }
}

/// A block that arrives while a dialog is open refuses the install.
#[test]
fn a_block_during_the_dialog_wins() {
    let s = setup();
    let t = s.review(&pack("1.0.0", LOG_AND_NET)).unwrap();
    s.answers(&[true]);
    s.set(|d| {
        d.during = Some(Box::new(|data| {
            let index = Index {
                blocked: vec![block(9, VersionRange::All)],
                ..Index::default()
            };
            let mut state = IndexState::load(data).unwrap();
            state.take_index(&index, NOW).unwrap();
            state.save(data).unwrap();
        }));
    });
    let r = s.app.install(t.number, Some(Pick::Level(LogGrant::Events)));
    assert_eq!(r, Err(Refusal::Blocked(ReasonCode::Security)));
    assert!(s.installed().get(&id(LIGHTS)).is_none());
    // Held for the change, and let go again.
    let want = ["hold", "resume"].map(|c| format!("{c} {LIGHTS}"));
    assert_eq!(s.calls(), want);
}

#[test]
fn a_plugin_that_does_not_stop_is_not_changed() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    s.set(|d| d.does_not_stop = true);
    let t = s.review(&quiet("1.1.0")).unwrap();
    let still = Refusal::StillStopping;
    assert_eq!(s.app.install(t.number, None), Err(still.clone()));
    let id = id(LIGHTS);
    assert_eq!(s.app.uninstall(&id, Saved::Delete), Err(still));
    assert_eq!(s.installed().get(&id).unwrap().version, v("1.0.0"));
}

// --- Updates ----------------------------------------------------------------------------------

#[test]
fn update_compares_with_what_was_given() {
    let s = setup();
    let first = "net = [\"api.example.org\", \"hooks.example.com/in/abc/\"]\nstorage = \"64KiB\"\n\
                 data = \"10MiB\"\nvalues = 2\nshared = [\"frame\"]\nsign_in = true\n\
                 user_origin = [\"ws\"]";
    s.install(&pack("1.0.0", first), None);
    let update = |caps: &str| s.review(&pack("1.1.0", caps)).unwrap().review;
    let r = update(first);
    assert_eq!(r.previous, Some(v("1.0.0")));
    assert!(r.lines.iter().all(|l| !l.more), "{:?}", r.lines);
    assert!(r.dropped.is_empty());

    let more = |caps: &str| -> Vec<&'static str> {
        let mut k: Vec<_> = (update(caps).lines.iter())
            .filter(|l| l.more)
            .map(|l| l.kind)
            .collect();
        k.dedup();
        k
    };
    let with = |from: &str, to: &str| {
        let caps = first.replace(from, to);
        assert_ne!(caps, first);
        caps
    };
    assert_eq!(more(&with("64KiB", "65KiB")), ["storage"]);
    assert_eq!(more(&with("64KiB", "1KiB")), [""; 0]);
    assert_eq!(more(&with("values = 2", "values = 3")), ["values"]);
    assert_eq!(more(&with("\"frame\"", "\"frame\", \"help\"")), ["shared"]);
    assert_eq!(
        more(&with("[\"ws\"]", "[\"ws\", \"auth\"]")),
        ["user_origin"]
    );
    assert_eq!(more(&with("com/in/abc/", "com/in/")), ["net"]);
    assert_eq!(more(&with("com/in/abc/", "com/in/abc/deeper/")), [""; 0]);
    assert_eq!(more(&with("api.example", "new.example")), ["net"]);
    assert_eq!(more(&format!("{first}\nmemory = \"17MiB\"")), ["memory"]);
    assert_eq!(more(&format!("{first}\nmemory = \"16MiB\"")), [""; 0]);
    assert_eq!(more(&format!("{first}\nteam = true")), ["team"]);
    assert_eq!(
        more(&format!("{first}\nsecrets = [\"token\"]")),
        ["secrets"]
    );
    // The limit is the user's, so a larger wish is no news.
    assert_eq!(more(&with("10MiB", "200MiB")), [""; 0]);
    assert_eq!(update("storage = \"1KiB\"").dropped.len(), 6);

    // The user gave less than the manifest asked: that is what counts.
    let mut i = s.installed();
    i.change(&id(LIGHTS), |e| {
        e.given.capabilities.retain(|c| c != "net:api.example.org");
    });
    i.write(&s.data).unwrap();
    assert_eq!(more(first), ["net"]);

    // Approving gives them; a grant that was off stays off.
    i.change(&id(LIGHTS), |e| e.given.off = vec!["storage:65536".into()]);
    i.write(&s.data).unwrap();
    s.install(&pack("1.1.0", &with("64KiB", "128KiB")), None);
    let g = s.given();
    assert!(g.capabilities.contains(&"net:api.example.org".to_string()));
    assert_eq!(g.off, ["storage:131072"]);
}

#[test]
fn declined_level_is_not_raised_by_update() {
    let logs = |level: &str| format!("log = \"{level}\"");
    for (given, asked, want) in [
        (Pick::Level(LogGrant::Events), "raw", "log:events"),
        (Pick::Level(LogGrant::Raw), "redacted", "log:redacted"),
        (Pick::Level(LogGrant::Redacted), "raw", "log:redacted"),
    ] {
        let s = setup();
        s.install(&pack("1.0.0", &logs("raw")), Some(given));
        let t = s.review(&pack("1.1.0", &logs(asked))).unwrap();
        assert!(t.review.levels.is_empty(), "not asked again");
        s.answers(&[]);
        // A level sent along with an update is refused, not taken.
        let raise = Some(Pick::Level(LogGrant::Raw));
        assert_eq!(s.app.install(t.number, raise), Err(Refusal::NotAsked));
        s.install(&pack("1.1.0", &logs(asked)), None);
        assert_eq!(s.given().capabilities, [want]);
        assert!(s.given().off.is_empty());
    }
    // Declined altogether: off, and off after the update.
    let s = setup();
    s.install(&pack("1.0.0", &logs("redacted")), Some(Pick::Off));
    s.install(&pack("1.1.0", &logs("raw")), None);
    assert_eq!(s.given().off, ["log:events"]);
    // No longer asked, then asked anew: picked as at an install.
    s.install(&pack("1.2.0", ""), None);
    assert!(s.given().capabilities.is_empty());
    let t = s.review(&pack("1.3.0", &logs("events"))).unwrap();
    assert_eq!(t.review.levels.len(), 2);
    assert_eq!(s.app.install(t.number, None), Err(Refusal::PickALevel));
}

#[test]
fn update_asks_again_for_player_data_with_a_way_out() {
    let s = setup();
    s.install(
        &pack("1.0.0", LOG_AND_NET),
        Some(Pick::Level(LogGrant::Raw)),
    );
    let new = pack("1.1.0", LOG_AND_NET);
    let t = s.review(&new).unwrap();
    assert!(t.review.lines.iter().all(|l| !l.more), "nothing is more");
    s.calls();
    for answers in [&[][..], &[true]] {
        let t = s.review(&new).unwrap();
        s.answers(answers);
        assert_eq!(s.app.install(t.number, None), Err(Refusal::Cancelled));
        assert_eq!(s.installed().get(&id(LIGHTS)).unwrap().version, v("1.0.0"));
    }
    assert!(
        s.calls().is_empty(),
        "the old version goes on, with its consent"
    );
    s.install(&new, None);
    let asked = s.asked();
    assert_eq!(asked.len(), 2);
    for ask in &asked {
        let first = "This is new plugin code (version 1.1.0). ";
        assert!(ask.text.starts_with(first), "{}", ask.text);
    }
    // The log is off: nothing to ask.
    s.app.set_log(&id(LIGHTS), Pick::Off).unwrap();
    s.install(&pack("1.2.0", LOG_AND_NET), None);
    assert!(s.asked().is_empty());
}

#[test]
fn update_names_content_changes() {
    let s = setup();
    let caps = "content = [\"looks\", \"panels\"]";
    let of = |version, files: &[(&str, &[u8])]| pack_of(LIGHTS, version, caps, "", files);
    let look: (&str, &[u8]) = ("content/looks/a.json", b"{}");
    s.install(
        &of(
            "1.0.0",
            &[
                look,
                ("content/panels/kept.json", b"{\"n\":1}"),
                ("content/panels/gone.json", b"{}"),
            ],
        ),
        None,
    );
    let r = s
        .review(&of(
            "1.1.0",
            &[
                look,
                ("content/panels/kept.json", b"{\"n\":2}"),
                ("content/panels/new.json", b"{\"n\":3}"),
            ],
        ))
        .unwrap()
        .review;
    let got: Vec<(&str, Change, Option<&str>)> = (r.content.iter())
        .map(|c| (c.name.as_str(), c.change, c.document.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            ("a", Change::Same, None),
            ("kept", Change::Changed, Some("{\"n\":2}")),
            ("new", Change::New, Some("{\"n\":3}")),
            ("gone", Change::Gone, None),
        ]
    );
    assert_eq!(kinds(&r), [("content", false)]);
}

// --- The plugin's page --------------------------------------------------------------------------

#[test]
fn log_level_switch() {
    let s = setup();
    let lights = id(LIGHTS);
    let p = pack("1.0.0", "log = \"redacted\"\nstorage = \"1KiB\"");
    s.install(&p, Some(Pick::Level(LogGrant::Events)));
    let set = |pick| s.app.set_log(&lights, pick);
    s.calls();
    let restart = ["hold", "resume"].map(|c| format!("{c} {LIGHTS}"));

    set(Pick::Off).unwrap();
    assert_eq!(s.given().off, ["log:events"]);
    assert_eq!(s.calls(), restart, "each change is a new start");
    set(Pick::Off).unwrap();
    assert!(s.calls().is_empty(), "no change, no restart");
    // Without a way out nothing louder is to be said.
    s.answers(&[]);
    set(Pick::Level(LogGrant::Redacted)).unwrap();
    assert_eq!(s.given().capabilities, ["log:redacted", "storage:1024"]);
    assert!(s.given().off.is_empty());
    set(Pick::Level(LogGrant::Events)).unwrap();
    // Not above what the installed package asks, whatever the user says.
    s.answers(&[true, true]);
    assert_eq!(set(Pick::Level(LogGrant::Raw)), Err(Refusal::NotAsked));
    assert!(s.asked().is_empty());
    assert_eq!(s.given().capabilities, ["log:events", "storage:1024"]);

    s.install(&pack_of(OTHER, "1.0.0", "", "", &[]), None);
    let other = s.app.set_log(&id(OTHER), Pick::Level(LogGrant::Events));
    assert_eq!(other, Err(Refusal::NotAsked));
}

#[test]
fn data_limit_is_the_users() {
    let s = setup();
    let lights = id(LIGHTS);
    s.install(&pack("1.0.0", "data = \"100MiB\""), None);
    assert_eq!(s.given().data_limit, Some(50 << 20));
    let set = |bytes| s.app.set_data_limit(&lights, bytes).unwrap();
    s.answers(&[]);
    assert_eq!(set(60 << 20), 60 << 20);
    assert!(s.asked().is_empty(), "no dialog");
    // The slot allows 200 MiB, and never less than what is in use.
    assert_eq!(set(u64::MAX), 200 << 20);
    let dir = s.data.join("plugins/data").join(LIGHTS);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.db"), vec![0; 5000]).unwrap();
    assert_eq!(set(0), 5000);
    assert_eq!(s.given().data_limit, Some(5000));
    // No update moves it.
    s.install(&pack("1.1.0", "data = \"200MiB\""), None);
    assert_eq!(s.given().data_limit, Some(5000));
    s.install(&pack("1.2.0", "data = \"1KiB\""), None);
    assert_eq!(s.given().data_limit, Some(5000));
    // A small wish is the first limit.
    let s = setup();
    s.install(&pack("1.0.0", "data = \"1MiB\""), None);
    assert_eq!(s.given().data_limit, Some(1 << 20));
    s.install(&pack("1.1.0", ""), None);
    assert_eq!(s.given().data_limit, None);
    let refused = s.app.set_data_limit(&lights, 1);
    assert_eq!(refused, Err(Refusal::NotAsked));
}

/// What an earlier install left is never above the first limit of the next one, and is shown
/// also when the installed version asks for no database.
#[test]
fn data_left_here_is_counted_and_shown() {
    let s = setup();
    let lights = id(LIGHTS);
    s.install(&pack("1.0.0", "data = \"100MiB\""), None);
    let dir = s.data.join("plugins/data").join(LIGHTS);
    std::fs::create_dir_all(&dir).unwrap();
    let used = 60 << 20;
    // Without writing 60 MiB.
    let file = std::fs::File::create(dir.join("data.db")).unwrap();
    file.set_len(used).unwrap();
    drop(file);
    s.app.uninstall(&lights, Saved::Keep).unwrap();

    let again = pack("1.0.0", "data = \"100MiB\"");
    let t = s.review(&again).unwrap();
    assert!(text_of(&t.review, "data").contains("starts with 60 MiB."));
    s.app.install(t.number, None).unwrap();
    assert_eq!(s.given().data_limit, Some(used));

    std::fs::write(dir.join("data.db"), database(2)).unwrap();
    std::fs::write(s.data.join("plugins/com.example.lights.kv"), "x").unwrap();
    s.install(&pack("1.1.0", ""), None);
    let view = s.app.view(&lights).unwrap();
    assert_eq!(view.saved, 4097);
    let left = DataView {
        used: 4096,
        limit: 0,
        asked: 0,
        state: DataState::Ok,
    };
    assert_eq!(view.data, Some(left));
    // A later version that asks again finds it.
    s.install(&pack("1.2.0", "data = \"1KiB\"\ndata_schema = 2"), None);
    assert_eq!(s.given().data_limit, Some(4096));
    s.install(&pack("1.3.0", ""), None);
    s.app.delete_data(&lights).unwrap();
    let view = s.app.view(&lights).unwrap();
    assert_eq!((view.data, view.saved), (None, 1));
}

fn database(schema: u32) -> Vec<u8> {
    let mut b = b"SQLite format 3\0".to_vec();
    b.resize(4096, 0);
    b[60..64].copy_from_slice(&schema.to_be_bytes());
    b
}

#[test]
fn uninstall_removes_one_id() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    s.install(
        &pack_of(OTHER, "1.0.0", "storage = \"1KiB\"", "", &[]),
        None,
    );
    let usage = s.data.join("plugins/usage");
    std::fs::create_dir_all(&usage).unwrap();
    for name in [LIGHTS, OTHER] {
        std::fs::write(usage.join(format!("{name}.json")), "{}").unwrap();
        std::fs::write(s.data.join(format!("plugins/{name}.kv")), "x").unwrap();
    }
    s.calls();
    s.app.uninstall(&id(LIGHTS), Saved::Delete).unwrap();
    let want = ["hold", "consent", "removed", "resume"].map(|c| format!("{c} {LIGHTS}"));
    assert_eq!(s.calls(), want);
    let i = s.installed();
    assert!(i.get(&id(LIGHTS)).is_none());
    assert_eq!(i.floor(&id(LIGHTS)), Some(v("1.0.0")));
    assert!(i.get(&id(OTHER)).is_some());
    for (path, there) in [
        ("plugins/packages/com.example.lights", false),
        ("plugins/com.example.lights.kv", false),
        ("plugins/usage/com.example.lights.json", true),
        ("plugins/packages/com.example.other", true),
        ("plugins/com.example.other.kv", true),
    ] {
        assert_eq!(s.data.join(path).exists(), there, "{path}");
    }
    let again = s.app.uninstall(&id(LIGHTS), Saved::Delete);
    assert_eq!(again, Err(Refusal::Installed(InstalledError::NotInstalled)));
}

/// Windows removes no file that another program holds. The plugin is off the list by then, so the
/// rest of the removal is done all the same, and the user is told of the file.
#[cfg(windows)]
#[test]
fn uninstall_goes_on_past_a_file_in_use() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    let kv = s.data.join("plugins/com.example.lights.kv");
    std::fs::write(&kv, "x").unwrap();
    let packages = s.data.join("plugins/packages");
    let wasm = packages.join(LIGHTS).join("1.0.0/plugin.wasm");
    s.calls();
    let held = crate::windows_tests::hold(&wasm);
    let done = s.app.uninstall(&id(LIGHTS), Saved::Delete);
    assert!(matches!(
        done,
        Err(Refusal::Installed(InstalledError::Io(_)))
    ));
    assert!(s.installed().get(&id(LIGHTS)).is_none() && !kv.exists());
    let want = ["hold", "consent", "removed", "resume"].map(|c| format!("{c} {LIGHTS}"));
    assert_eq!(s.calls(), want);

    // The same for a new list in the place of a damaged one.
    std::fs::write(installed_path(&s.data), "damaged = [").unwrap();
    s.answers(&[true]);
    assert!(s.app.remove_all().is_err());
    assert_eq!(s.installed().plugins().count(), 0);
    assert!(s.calls().contains(&format!("removed {LIGHTS}")));
    drop(held);
    s.install(&quiet("1.0.0"), None);
    s.app.uninstall(&id(LIGHTS), Saved::Delete).unwrap();
    assert!(!packages.join(LIGHTS).exists());
}

/// A listed file takes the place of a copy with the same version. When the list cannot be
/// written, the copy is back.
#[test]
fn a_reinstall_that_fails_leaves_the_old_copy() {
    let s = setup();
    let old = pack_of(LIGHTS, "1.0.0", "", "old", &[]);
    let new = pack_of(LIGHTS, "1.0.0", "", "new", &[]);
    s.install(&old, None);
    let mut list = s.installed();
    let given = Given {
        listed: true,
        ..s.given()
    };
    // A folder where the new list is written first.
    let tmp = s.data.join("plugins/installed.toml.tmp");
    std::fs::create_dir(&tmp).unwrap();
    installed::install(&s.data, &mut list, &new, given.clone()).unwrap_err();
    assert_eq!(list, s.installed());
    let there = installed::load(&s.data, &list, &id(LIGHTS)).unwrap();
    assert_eq!(there.sha256, old.sha256);
    std::fs::remove_dir(&tmp).unwrap();
    installed::install(&s.data, &mut list, &new, given).unwrap();
    let there = installed::load(&s.data, &list, &id(LIGHTS)).unwrap();
    assert_eq!(there.sha256, new.sha256);
    let folder = s.data.join("plugins/packages").join(LIGHTS);
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
}

/// A list that reads again when the user answers was only held for a moment.
#[test]
fn a_list_that_reads_again_is_not_started_anew() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    let path = installed_path(&s.data);
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, "damaged = [").unwrap();
    s.answers(&[true]);
    let back = good.clone();
    s.set(|d| {
        d.during = Some(Box::new(move |data| {
            std::fs::write(installed_path(data), back).unwrap();
        }));
    });
    assert_eq!(s.app.remove_all(), Err(Refusal::ListReads));
    assert_eq!(std::fs::read(&path).unwrap(), good);

    // Or while the plugins stop, whether they do or not: nothing is taken from any of them.
    for (stops, want) in [(true, Refusal::ListReads), (false, Refusal::StillStopping)] {
        std::fs::write(&path, "damaged = [").unwrap();
        s.answers(&[true]);
        s.calls();
        let back = good.clone();
        s.set(|d| {
            d.does_not_stop = !stops;
            d.during_hold = Some(Box::new(move |data| {
                std::fs::write(installed_path(data), back).unwrap();
            }));
        });
        assert_eq!(s.app.remove_all(), Err(want));
        assert_eq!(std::fs::read(&path).unwrap(), good);
        let calls = s.calls();
        let ended = |c: &&String| c.starts_with("removed") || c.starts_with("consent");
        assert_eq!(calls.iter().find(ended), None);
        assert_eq!(calls.iter().filter(|c| c.starts_with("resume")).count(), 2);
    }
}

/// A list that cannot be opened may be a good one: no question, and nothing is removed.
#[cfg(unix)]
#[test]
fn a_list_that_cannot_be_opened_is_not_started_anew() {
    use std::os::unix::fs::PermissionsExt;
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    let path = installed_path(&s.data);
    let good = std::fs::read(&path).unwrap();
    let mode = |m| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0);
    if std::fs::File::open(&path).is_ok() {
        return; // root reads everything
    }
    s.answers(&[true]);
    assert_eq!(s.app.remove_all(), Err(Refusal::ListNotOpened));
    assert!(s.asked().is_empty());
    assert_eq!(s.state(), PackageState::InstalledListNotOpened);
    mode(0o600);
    assert_eq!(std::fs::read(&path).unwrap(), good);
    assert!(s.data.join("plugins/packages").join(LIGHTS).exists());
}

#[test]
fn uninstall_keeps_or_deletes_data_as_answered() {
    for what in [Saved::Keep, Saved::Delete] {
        let s = setup();
        let lights = id(LIGHTS);
        let p = pack(
            "1.0.0",
            "data = \"1MiB\"\ndata_schema = 2\nstorage = \"1KiB\"",
        );
        s.install(&p, None);
        let dir = s.data.join("plugins/data").join(LIGHTS);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("data.db"), database(2)).unwrap();
        let kv = s.data.join("plugins/com.example.lights.kv");
        std::fs::write(&kv, "x").unwrap();
        // A built-in plugin's file is nobody's kept data.
        std::fs::write(s.data.join("plugins/tools.starorg.bridge.kv"), "x").unwrap();
        assert!(s.app.kept().is_empty(), "it is installed");

        s.app.uninstall(&lights, what).unwrap();
        let there = what == Saved::Keep;
        assert_eq!((dir.exists(), kv.exists()), (there, there));
        let kept: Vec<(String, u64)> = (s.app.kept().into_iter())
            .map(|k| (k.id.to_string(), k.bytes))
            .collect();
        if !there {
            assert!(kept.is_empty());
            continue;
        }
        assert_eq!(kept, [(LIGHTS.to_string(), 4097)]);
        // Found again at the next install, by the rule of the schema number.
        s.install(&p, None);
        let state = || s.app.view(&lights).unwrap().data.unwrap().state;
        assert_eq!(state(), DataState::Ok);
        s.install(&pack("1.1.0", "data = \"1MiB\""), None);
        assert_eq!(state(), DataState::Newer);
        let installed = s.app.delete_kept(&lights);
        assert_eq!(installed, Err(Refusal::NotRemoved));
        s.app.uninstall(&lights, Saved::Keep).unwrap();
        s.app.delete_kept(&lights).unwrap();
        assert!(s.app.kept().is_empty() && !dir.exists() && !kv.exists());
        let bridge = s.app.delete_kept(&id("tools.starorg.bridge"));
        assert_eq!(bridge, Err(Refusal::NotRemoved));
    }
}

#[test]
fn a_damaged_database_waits_for_the_user() {
    let s = setup();
    let lights = id(LIGHTS);
    s.install(&pack("1.0.0", "data = \"1MiB\""), None);
    let dir = s.data.join("plugins/data").join(LIGHTS);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("damaged.db"), "junk").unwrap();
    let state = || s.app.view(&lights).unwrap().data.unwrap().state;
    assert_eq!(state(), DataState::Damaged);
    s.app.start_empty(&lights).unwrap();
    assert_eq!(state(), DataState::New);
    s.app.delete_data(&lights).unwrap();
    assert!(!dir.exists());
    assert!(s.installed().get(&lights).is_some());
}

// --- A damaged list, blocks ---------------------------------------------------------------------

#[test]
fn a_damaged_installed_list_stops_all_and_is_kept() {
    let s = setup();
    s.list(&[&quiet("1.0.0")]);
    s.install(&quiet("1.0.0"), None);
    let kv = s.data.join("plugins/com.example.lights.kv");
    std::fs::write(&kv, "x").unwrap();
    assert_eq!(s.app.remove_all(), Err(Refusal::ListReads));
    let path = installed_path(&s.data);
    std::fs::write(&path, "damaged = [").unwrap();
    for id in [LIGHTS, OTHER].map(id) {
        let state = s.app.package_state(&id);
        assert_eq!(state, PackageState::InstalledListUnreadable);
        assert!(s.app.view(&id).is_none());
        assert!(s.app.uninstall(&id, Saved::Delete).is_err());
    }
    let corrupt = Err(Refusal::Installed(InstalledError::Corrupt));
    assert_eq!(s.review(&quiet("1.1.0")), corrupt);
    s.app.refresh();
    s.answers(&[]);
    assert_eq!(s.app.remove_all(), Err(Refusal::Cancelled));
    let asked = s.asked();
    assert!(asked[0].text.contains("is lost"));
    assert_eq!(std::fs::read(&path).unwrap(), b"damaged = [");
    assert!(kv.exists());

    s.answers(&[true]);
    s.app.remove_all().unwrap();
    let i = s.installed();
    assert_eq!(i.plugins().count(), 0);
    // The signed minimum this PC has seen is the new floor.
    assert_eq!(i.floor(&id(LIGHTS)), Some(v("1.0.0")));
    assert_eq!(i.floor(&id(OTHER)), None);
    assert!(!s.data.join("plugins/packages").exists());
    assert!(kv.exists(), "what it saved stays");
    s.install(&quiet("1.0.0"), None);
}

/// The stop list on disk is not written over when it does not read.
#[test]
fn a_damaged_stop_list_is_kept() {
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    std::fs::write(state_path(&s.data), "damaged").unwrap();
    s.list(&[&quiet("1.0.0")]);
    assert!(s.app.refresh().is_empty());
    assert_eq!(std::fs::read(state_path(&s.data)).unwrap(), b"damaged");
    assert_eq!(s.review(&quiet("1.1.0")), Err(Refusal::StopListUnreadable));
    assert_eq!(s.state(), PackageState::StopListUnreadable);
}

/// What no block has a say in works without the stop list.
#[test]
fn a_damaged_stop_list_does_not_lock_the_rest() {
    let s = setup();
    let (lights, other) = (id(LIGHTS), id(OTHER));
    let caps = "log = \"redacted\"\ndata = \"1MiB\"";
    s.install(&pack("1.0.0", caps), Some(Pick::Level(LogGrant::Events)));
    s.install(&pack_of(OTHER, "1.0.0", "", "", &[]), None);
    let kv = s.data.join("plugins/com.example.other.kv");
    std::fs::write(&kv, "x").unwrap();
    s.app.uninstall(&other, Saved::Keep).unwrap();
    std::fs::write(state_path(&s.data), "damaged").unwrap();

    s.app.set_log(&lights, Pick::Off).unwrap();
    assert_eq!(s.given().off, ["log:events"]);
    assert_eq!(s.app.set_data_limit(&lights, 4096), Ok(4096));
    let kept: Vec<PluginId> = s.app.kept().into_iter().map(|k| k.id).collect();
    assert_eq!(kept, std::slice::from_ref(&other));
    s.app.delete_kept(&other).unwrap();
    assert!(!kv.exists());
    // Its page is there, and says nothing of the list.
    let view = s.app.view(&lights).unwrap();
    assert!(!view.published && !view.not_offered && view.update.is_none());
    assert_eq!(s.state(), PackageState::StopListUnreadable);
    s.app.uninstall(&lights, Saved::Delete).unwrap();
    assert_eq!(std::fs::read(state_path(&s.data)).unwrap(), b"damaged");
}

/// The user's repair: a fresh list in the place of the damaged one, the blocks that still read
/// kept, and what is installed judged by both.
#[test]
fn a_damaged_stop_list_is_repaired_from_a_fresh_list() {
    let s = setup();
    let one = quiet("1.0.0");
    s.list(&[&one]);
    s.install(&one, None);
    s.install(&pack_of(OTHER, "1.0.0", "", "", &[]), None);
    let path = state_path(&s.data);
    // Block 1 is on the list; 2 (of the other plugin) only in the file.
    let mut gone = block(2, VersionRange::All);
    gone.plugin = IndexId::parse(OTHER).unwrap();
    let old = Index {
        blocked: vec![block(1, VersionRange::All), gone],
        ..Index::default()
    };
    let mut state = IndexState::load(&s.data).unwrap();
    state.take_index(&old, NOW).unwrap();
    state.save(&s.data).unwrap();
    let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    j["extra"] = 1.into();
    let damaged = j.to_string();
    std::fs::write(&path, &damaged).unwrap();
    assert_eq!(s.state(), PackageState::StopListUnreadable);

    s.set(|d| d.now += 60);
    s.answers(&[true]);
    s.calls();
    s.app.repair_stop_list().unwrap();
    let asked = s.asked();
    assert_eq!((asked.len(), asked[0].yes), (1, "Repair"));
    assert!(asked[0].text.contains("is forgotten"));
    let state = IndexState::load(&s.data).unwrap();
    assert_eq!(state.last_good_read, Some(NOW + 60));
    let blocks: Vec<u64> = state.blocks().iter().map(|b| b.block).collect();
    assert_eq!(blocks, [1, 2]);
    let lights = IndexId::parse(LIGHTS).unwrap();
    assert_eq!(state.statement(&lights).unwrap().counter, 1);
    assert!(state.listing(&lights).is_some());
    let kept = damaged_state_path(&s.data);
    assert_eq!(std::fs::read(&kept).unwrap(), damaged.as_bytes());
    // Judged before anything may start again.
    for id in [LIGHTS, OTHER].map(id) {
        assert!(matches!(
            s.app.package_state(&id),
            PackageState::BlockedByStarorg(_)
        ));
    }
    let calls: Vec<String> = ["hold", "consent", "resume"]
        .iter()
        .flat_map(|c| [LIGHTS, OTHER].map(|id| format!("{c} {id}")))
        .collect();
    assert_eq!(s.calls(), calls);

    // Nothing of it can be read: what is not on the fresh list is forgotten.
    std::fs::write(&path, "damaged").unwrap();
    s.answers(&[true]);
    s.app.repair_stop_list().unwrap();
    assert!(IndexState::load(&s.data).unwrap().blocks().is_empty());
    assert_eq!(std::fs::read(&kept).unwrap(), b"damaged");
    assert_eq!(s.state(), PackageState::Ready);
}

#[test]
fn a_repair_that_cannot_finish_changes_nothing() {
    let s = setup();
    let one = quiet("1.0.0");
    s.list(&[&one]);
    s.install(&one, None);
    let path = state_path(&s.data);
    let healthy = std::fs::read(&path).unwrap();
    // A list that reads: not even a question.
    s.answers(&[true]);
    assert_eq!(s.app.repair_stop_list(), Err(Refusal::StopListReads));
    assert!(s.asked().is_empty());
    std::fs::write(&path, r#"{"schema":3}"#).unwrap();
    assert_eq!(s.app.repair_stop_list(), Err(Refusal::StopListNewer));
    assert_eq!(s.review(&quiet("1.1.0")), Err(Refusal::StopListNewer));
    assert_eq!(s.state(), PackageState::StopListNewer);
    assert!(s.asked().is_empty());

    std::fs::write(&path, "damaged").unwrap();
    s.calls();
    type Change = fn(&mut DeskState);
    let cases: [(Change, bool, Refusal); 5] = [
        (|_| {}, false, Refusal::Cancelled),
        (|d| d.index = None, true, Refusal::NoList),
        (|d| d.bad_statement = true, true, Refusal::NoList),
        (|d| d.no_statement = true, true, Refusal::NoList),
        (|d| d.does_not_stop = true, true, Refusal::StillStopping),
    ];
    for (change, yes, want) in cases {
        s.set(|d| {
            d.index = Some(index_of(vec![entry(&one)]));
            (d.bad_statement, d.no_statement, d.does_not_stop) = (false, false, false);
            change(d);
        });
        s.answers(&[yes]);
        assert_eq!(s.app.repair_stop_list(), Err(want.clone()));
        assert_eq!(std::fs::read(&path).unwrap(), b"damaged", "{want:?}");
        assert!(!damaged_state_path(&s.data).exists());
        assert_eq!(s.state(), PackageState::StopListUnreadable);
        // Whatever was held may go on.
        let calls = s.calls();
        let count = |c: &str| calls.iter().filter(|x| x.starts_with(c)).count();
        assert!(count("hold") == 0 || count("resume") == 2);
    }

    // Healthy again while the question stands open: its blocks are not dropped.
    s.set(|d| {
        d.does_not_stop = false;
        let back = healthy.clone();
        d.during = Some(Box::new(move |data| {
            std::fs::write(state_path(data), back).unwrap();
        }));
    });
    s.answers(&[true]);
    assert_eq!(s.app.repair_stop_list(), Err(Refusal::StopListReads));
    assert_eq!(std::fs::read(&path).unwrap(), healthy);
}

/// The consent of the old code is never left for new code: without its end on disk nothing is
/// written, and a removal goes on but the next install asks for the end again.
#[test]
fn nothing_is_installed_over_a_consent_that_stays() {
    let consent = format!("consent {LIGHTS}");
    let s = setup();
    s.list(&[&quiet("1.0.0")]);
    s.install(&quiet("1.0.0"), None);
    s.list(&[&quiet("1.0.0"), &quiet("1.1.0")]);
    let old = s.installed();
    let refused = |p: &Package| {
        s.set(|d| d.consent_stays = true);
        let t = s.review(p).unwrap();
        s.answers(&[true, true]);
        s.calls();
        let got = s.app.install(t.number, None);
        assert_eq!(got, Err(Refusal::Other("not saved".into())));
        let want = [
            format!("hold {LIGHTS}"),
            consent.clone(),
            format!("resume {LIGHTS}"),
        ];
        assert_eq!(s.calls(), want);
        s.set(|d| d.consent_stays = false);
    };
    refused(&quiet("1.1.0"));
    assert_eq!(s.installed(), old, "the old version is still there");
    assert_eq!(s.state(), PackageState::Ready);

    s.set(|d| d.consent_stays = true);
    s.app.uninstall(&id(LIGHTS), Saved::Keep).unwrap();
    refused(&quiet("1.1.0"));
    assert!(s.installed().get(&id(LIGHTS)).is_none());
    s.install(&quiet("1.1.0"), None);
    assert_eq!(s.state(), PackageState::Ready);
}

#[test]
fn update_block_and_uninstall_end_sharing() {
    let consent = format!("consent {LIGHTS}");
    let ended = |s: &Setup| s.calls().iter().filter(|c| **c == consent).count();
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    assert_eq!(ended(&s), 0, "a first install ends nothing");
    s.install(&quiet("1.1.0"), None);
    assert_eq!(ended(&s), 1);
    let index = Index {
        blocked: vec![block(1, VersionRange::All)],
        ..Index::default()
    };
    s.set(|d| d.index = Some(index));
    s.app.refresh();
    assert_eq!(ended(&s), 1);
    assert!(matches!(s.state(), PackageState::BlockedByStarorg(_)));
    s.app.uninstall(&id(LIGHTS), Saved::Keep).unwrap();
    assert_eq!(ended(&s), 1);
}

#[test]
fn reads_are_due_only_with_a_plugin_installed() {
    let s = setup();
    assert!(!s.app.refresh_due());
    s.list(&[&quiet("1.0.0")]);
    s.install(&quiet("1.0.0"), None);
    assert!(!s.app.refresh_due(), "the review has just read it");
    s.set(|d| d.now += 7 * 3600);
    assert!(s.app.refresh_due());
    s.set(|d| d.index = None);
    s.app.refresh();
    assert!(!s.app.refresh_due(), "a failure waits half an hour");
    let v = s.app.view(&id(LIGHTS)).unwrap();
    assert!(v.published && !v.not_offered && v.update.is_none());
}
