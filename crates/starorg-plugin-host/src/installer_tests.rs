//! Install, update, change and remove, from the official list and from a file (spec 22.5, 22.6
//! and 22.9.5). Packages are made here and signed by nobody ([`Package::unsigned`]), except the
//! signed fixture the whole path runs with; statements are the signed fixtures. No network.

use std::collections::BTreeMap;

use starorg_core::source::plugin_index::{
    BlockEntry, BuildBlock, Index, IndexEntry, RawStatement, ReasonCode, VersionRange,
    damaged_state_path, state_path,
};
use starorg_plugin_api::{Manifest, Rule};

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
    /// The address the user entered; a change is a call too.
    server: Option<String>,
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
    fn keep_switches(&self, _: &PluginId, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn set_server(&self, id: &PluginId, host: Option<&str>) -> Result<(), String> {
        let new = host.map(str::to_string);
        if lock(&self.0).server != new {
            self.call(
                if host.is_some() {
                    "server"
                } else {
                    "no server"
                },
                id,
            );
            lock(&self.0).server = new;
        }
        Ok(())
    }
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
     content = [\"looks\", \"panels\", \"mfds\"]\nsign_in = true\nsecrets = [\"token\"]\n";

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
    let key_id = e.signer.key_id();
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
             log = \"redacted\"\nsign_in = true\nsecrets = [\"token\"]",
        ))
        .unwrap();
    let r = &t.review;
    let names: Vec<&str> = kinds(r).iter().map(|(k, _)| *k).collect();
    assert_eq!(
        names,
        ["log", "net", "net", "sign_in", "secrets", "storage"]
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
    assert_eq!((asks.content, asks.memory), ([2, 1, 1, 0], Some(64 << 20)));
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
        &["storage:1", "sign_in"],
    ] {
        assert_eq!(louder(quiet), None);
    }
    assert_eq!(
        louder(&["log:redacted", "net:b.example.org", "net:a.example.org/x/"]).unwrap(),
        "This plugin can read the game's log with your handle, other players' names and in-game \
         ids and can send to a.example.org and b.example.org. What it reads can leave this PC."
    );
    assert!(
        louder(&["log:events", "user_server", "net:z.example.org"])
            .unwrap()
            .contains("can send to z.example.org and the server whose address you enter.")
    );
    let raw = louder(&["log:raw", "net:a.example.org"]).unwrap();
    assert!(raw.contains(
        "the complete game log, with your server address and account id, your handle and other \
         players' names and ids and can send to a.example.org."
    ));
    let events = louder(&["log:events", "net:a.example.org"]).unwrap();
    assert!(events.contains("what happens in your game"));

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
                 data = \"10MiB\"\nvalues = 2\nsign_in = true";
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
    assert_eq!(more(&with("com/in/abc/", "com/in/")), ["net"]);
    assert_eq!(more(&with("com/in/abc/", "com/in/abc/deeper/")), [""; 0]);
    assert_eq!(more(&with("api.example", "new.example")), ["net"]);
    assert_eq!(more(&format!("{first}\nmemory = \"17MiB\"")), ["memory"]);
    assert_eq!(more(&format!("{first}\nmemory = \"16MiB\"")), [""; 0]);
    assert_eq!(
        more(&format!("{first}\nsecrets = [\"token\"]")),
        ["secrets"]
    );
    // The limit is the user's, so a larger wish is no news.
    assert_eq!(more(&with("10MiB", "200MiB")), [""; 0]);
    assert_eq!(update("storage = \"1KiB\"").dropped.len(), 4);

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
    let refused = |s: &Setup, p: &Package| {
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
    let s = setup();
    s.list(&[&quiet("1.0.0")]);
    s.install(&quiet("1.0.0"), None);
    s.list(&[&quiet("1.0.0"), &quiet("1.1.0")]);
    let old = s.installed();
    refused(&s, &quiet("1.1.0"));
    assert_eq!(s.installed(), old, "the old version is still there");
    assert_eq!(s.state(), PackageState::Ready);

    s.set(|d| d.consent_stays = true);
    s.app.uninstall(&id(LIGHTS), Saved::Keep).unwrap();
    refused(&s, &quiet("1.1.0"));
    assert!(s.installed().get(&id(LIGHTS)).is_none());
    s.install(&quiet("1.1.0"), None);
    assert_eq!(s.state(), PackageState::Ready);

    // The list that knew of it is damaged, and the new one has only the official list's floor.
    let s = setup();
    s.list(&[&quiet("1.0.0")]);
    s.install(&quiet("1.0.0"), None);
    std::fs::write(installed_path(&s.data), "damaged = [").unwrap();
    s.set(|d| d.consent_stays = true);
    s.answers(&[true]);
    s.app.remove_all().unwrap();
    let new = s.installed();
    assert!(new.get(&id(LIGHTS)).is_none());
    assert!(new.seen(&id(LIGHTS)).is_none_or(|s| s.sha256.is_none()));
    refused(&s, &quiet("1.0.0"));
    assert!(s.installed().get(&id(LIGHTS)).is_none());
    s.install(&quiet("1.0.0"), None);
    assert_eq!(s.state(), PackageState::Ready);
}

#[test]
fn update_block_and_uninstall_end_sharing() {
    let consent = format!("consent {LIGHTS}");
    let ended = |s: &Setup| s.calls().iter().filter(|c| **c == consent).count();
    let s = setup();
    s.install(&quiet("1.0.0"), None);
    assert_eq!(
        ended(&s),
        1,
        "a first install, too: an old list may be lost"
    );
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

// --- Private plugins (spec 22.15) ------------------------------------------------------------

use crate::private::tests::TestSafe;
use crate::private::{PRIVATE_SLOTS, Reserved};
use crate::testkeys::TestKey;

const SHARE: &str = "org.example.share";
const LABEL: &str = "my own key";
const PRIVATE_CAPS: &str = "net = [\"api.example.org\"]\nlog = \"redacted\"\nstorage = \"64KiB\"";
const REDACTED: Option<Pick> = Some(Pick::Level(LogGrant::Redacted));

struct Own {
    s: Setup,
    key: TestKey,
    keys: Arc<KeyStore>,
}

/// Nothing on the list of keys yet. Developer tools stays off: it has no say in these.
fn own() -> Own {
    own_with(setup())
}

/// As in a release without a slot for the official list's plugins.
fn own_alone() -> Own {
    let mut s = setup();
    let app = IndexVersion::new(2, 3, 0);
    s.app = Installer::new(s.data.clone(), Vec::new(), NONE, app, s.desk.clone());
    own_with(s)
}

fn own_with(mut s: Setup) -> Own {
    let safe = Arc::new(TestSafe::default());
    let reserved = Reserved::new([UPDATER_KEY, PLUGIN_KEY], vec![id(LIGHTS)]);
    let keys = Arc::new(KeyStore::new(s.data.clone(), safe, reserved));
    let rows = PRIVATE_SLOTS.map(|slot| PrivateRow {
        stub: Manifest::parse(&toml(
            slot,
            "0.0.0",
            "log = \"redacted\"\ndata = \"200MiB\"",
        ))
        .unwrap(),
        sent_per_day: 16 << 20,
    });
    s.app = s.app.with_private(Private {
        rows: rows.into(),
        keys: keys.clone(),
        limits: PrivateLimits {
            max_wasm: 1 << 20,
            shared_host: |_| false,
        },
        names: crate::names::AppNames::new(["Trade log"]),
    });
    Own {
        s,
        key: TestKey::new(),
        keys,
    }
}

impl Own {
    fn bundle_of(
        &self,
        key: &TestKey,
        own: &str,
        version: &str,
        caps: &str,
        mark: &str,
    ) -> Vec<u8> {
        let toml = toml(own, version, caps);
        key.bundle(
            version,
            &[
                ("plugin.toml", toml.as_bytes()),
                ("plugin.wasm", b"\0asm\x01\0\0\0"),
                ("LICENSE", mark.as_bytes()),
                ("THIRD_PARTY_NOTICES.md", b"None.\n"),
            ],
        )
    }

    fn bundle(&self, own: &str, version: &str) -> Vec<u8> {
        self.bundle_of(&self.key, own, version, PRIVATE_CAPS, "MIT")
    }

    /// With the maker's key in the file.
    fn with_key(&self, own: &str, caps: &str, by: &TestKey, key: &str) -> Vec<u8> {
        let toml = toml(own, "1.0.0", caps);
        let files: [(&str, &[u8]); 4] = [
            ("plugin.toml", toml.as_bytes()),
            ("plugin.wasm", b"\0asm\x01\0\0\0"),
            ("LICENSE", b"MIT"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ];
        by.bundle_with("1.0.0", &files, key)
    }

    fn add(&self, key: &TestKey) -> KeyId {
        self.s.answers(&[true]);
        self.s.app.add_key(&key.line(), LABEL).unwrap()
    }

    fn install(&self, bundle: &[u8]) -> PluginId {
        let t = self.s.app.review_bundle(bundle).unwrap();
        self.s.answers(&[true, true]);
        let pick = REDACTED.filter(|_| !t.review.levels.is_empty());
        self.s.app.install(t.number, pick).unwrap()
    }

    fn save(&self, slot: &PluginId) {
        std::fs::write(self.s.data.join("plugins").join(format!("{slot}.kv")), "x").unwrap();
    }

    fn saved(&self, slot: &PluginId) -> bool {
        saved::saved_ids(&self.s.data).contains(slot)
    }

    fn state(&self, n: usize) -> PackageState {
        self.s.app.package_state(&id(PRIVATE_SLOTS[n]))
    }
}

/// A key the user added, and the dialog: neither alone installs anything.
#[test]
fn private_install_needs_key_and_dialog() {
    let o = own();
    let bundle = o.bundle(SHARE, "1.0.0");
    let unknown = Refusal::Package(PackageError::UnknownKey);
    let nothing = |o: &Own| {
        assert!(o.s.installed().plugins().next().is_none());
        assert_eq!(o.state(0), PackageState::NotInstalled);
    };
    // No key: a file signed by nobody this PC knows, whatever Developer tools says.
    for on in [true, false] {
        o.s.set(|s| s.developer = on);
        assert_eq!(o.s.app.review_bundle(&bundle).unwrap_err(), unknown);
    }
    // And none without the dialog.
    o.s.answers(&[false]);
    let e = o.s.app.add_key(&o.key.line(), LABEL).unwrap_err();
    assert_eq!(e, Refusal::Cancelled);
    assert!(o.keys.read().unwrap().keys().is_empty() && !o.keys.has_file());
    let ask = o.s.asked().remove(0);
    assert_eq!(ask.yes, "Trust this maker");
    let key_id = KeyId::of_public_key(&o.key.line()).unwrap();
    for part in [
        &key_id.to_string(),
        LABEL,
        "somebody you trust",
        "Fingerprint (SHA-256)",
        "other players' names",
    ] {
        assert!(ask.text.contains(part), "{part}: {}", ask.text);
    }
    assert_eq!(o.add(&o.key), key_id);

    // Each dialog has a "no", and the ticket is used up.
    for (answers, asked) in [(&[][..], 1), (&[true][..], 2), (&[false, true][..], 1)] {
        let t = o.s.app.review_bundle(&bundle).unwrap();
        o.s.answers(answers);
        let e = o.s.app.install(t.number, REDACTED).unwrap_err();
        assert_eq!(e, Refusal::Cancelled);
        assert_eq!(o.s.asked().len(), asked);
        o.s.answers(&[true, true]);
        let again = o.s.app.install(t.number, REDACTED).unwrap_err();
        assert_eq!(again, Refusal::TicketOver);
        nothing(&o);
    }
    // A level has to be picked, and only then is anything asked.
    let t = o.s.app.review_bundle(&bundle).unwrap();
    o.s.answers(&[true, true]);
    let e = o.s.app.install(t.number, None).unwrap_err();
    assert_eq!((e, o.s.asked().len()), (Refusal::PickALevel, 0));

    // The review and its dialogs.
    let t = o.s.app.review_bundle(&bundle).unwrap();
    let r = &t.review;
    assert_eq!(r.name, "Name in the package");
    assert_eq!((r.standing, r.origin), (Standing::Private, Origin::Private));
    assert_eq!(r.id.as_str(), PRIVATE_SLOTS[0]);
    assert_eq!(
        r.standing_text(),
        format!(
            "Private plugin, not from StarOrg. StarOrg has not seen or checked this file. It is signed with the \
             key \"{LABEL}\" ({key_id}), which you trust."
        )
    );
    assert!(
        r.levels
            .iter()
            .all(|l| l.pick != Pick::Level(LogGrant::Raw))
    );
    assert!(r.lines.iter().all(|l| !l.text.contains("list of stopped")));
    assert!(!format!("{t:?}").contains("example.share"));
    o.s.answers(&[true, true]);
    o.s.app.install(t.number, REDACTED).unwrap();
    let asked = o.s.asked();
    assert_eq!(asked[0].title, "Install this private plugin?");
    assert_eq!(asked[0].yes, "Install");
    assert!(asked[0].text.contains(SHARE) && asked[0].text.contains("Version 1.0.0"));
    assert!(asked[1].text.contains("api.example.org"));
    // The name is the maker's text: in quotes, or with the user's name for the maker beside it.
    let quoted = "Name \"\u{2068}Name in the package\u{2069}\"";
    assert!(asked[0].text.contains(quoted), "{}", asked[0].text);
    assert_eq!(asked[1].title, format!("Name in the package ({LABEL})"));
    assert_eq!(o.state(0), PackageState::Ready);

    // One without the louder pair has its dialog too.
    let quiet = o.bundle_of(
        &o.key,
        "org.example.quiet",
        "1.0.0",
        "storage = \"64KiB\"",
        "MIT",
    );
    let t = o.s.app.review_bundle(&quiet).unwrap();
    o.s.answers(&[false]);
    assert_eq!(
        o.s.app.install(t.number, None).unwrap_err(),
        Refusal::Cancelled
    );
    assert_eq!(o.s.asked().len(), 1);
}

const QUIET: &str = "storage = \"64KiB\"";

/// Picking the file is enough: the maker's key comes with it, and goes on the list with the one
/// yes, not before.
#[test]
fn a_new_makers_file_installs_after_one_yes() {
    let o = own();
    let bundle = o.with_key(SHARE, QUIET, &o.key, &o.key.wrapped_pub());
    let nothing = |o: &Own| {
        assert!(o.keys.read().unwrap().keys().is_empty() && !o.keys.has_file());
        assert!(o.s.installed().plugins().next().is_none());
    };
    // Looked at, and answered with a no.
    let t = o.s.app.review_bundle(&bundle).unwrap();
    nothing(&o);
    let key_id = KeyId::of_public_key(&o.key.line()).unwrap();
    let p = t.review.private.clone().unwrap();
    assert_eq!((p.key_id, p.label.as_str()), (key_id, SHARE));
    let fingerprint = p.new_maker.clone().unwrap();
    assert!(
        t.review
            .standing_text()
            .contains("first one from this maker")
    );
    assert!(!format!("{t:?}").contains("example.share"));
    o.s.answers(&[false]);
    let no = o.s.app.install(t.number, None).unwrap_err();
    assert_eq!(no, Refusal::Cancelled);
    nothing(&o);

    let t = o.s.app.review_bundle(&bundle).unwrap();
    o.s.asked();
    o.s.answers(&[true]);
    o.s.app.install(t.number, None).unwrap();
    let asked = o.s.asked();
    assert_eq!(asked.len(), 1);
    for part in [
        fingerprint.as_str(),
        "has not seen or checked",
        "you trust",
        "other players' names",
        "internet address",
        SHARE,
    ] {
        assert!(asked[0].text.contains(part), "{part}: {}", asked[0].text);
    }
    let list = o.keys.read().unwrap();
    assert_eq!((list.keys().len(), list.keys()[0].id), (1, key_id));
    assert_eq!(list.keys()[0].fingerprint(), fingerprint);
    assert_eq!(o.state(0), PackageState::Ready);

    // The next one of this maker is signed with a key that is known, with or without it inside.
    for next in [
        o.bundle_of(&o.key, SHARE, "1.1.0", QUIET, "MIT"),
        o.with_key("org.example.two", QUIET, &o.key, &o.key.line()),
    ] {
        let r = o.s.app.review_bundle(&next).unwrap().review;
        assert_eq!(r.private.unwrap().new_maker, None);
    }
}

/// A key that was taken off the list, stolen for example, never comes back as a new maker.
#[test]
fn a_removed_makers_file_says_that_it_was_here_before() {
    let o = own();
    let bundle = |id: &str| o.with_key(id, QUIET, &o.key, &o.key.line());
    let t = o.s.app.review_bundle(&bundle(SHARE)).unwrap();
    assert!(!t.review.private.as_ref().unwrap().removed_before);
    o.s.answers(&[true, true]);
    o.s.app.install(t.number, None).unwrap();
    let key = KeyId::of_public_key(&o.key.line()).unwrap();
    o.s.app.remove_key(key, Saved::Keep).unwrap();
    // Its other plugins too.
    for id in [SHARE, "org.example.two"] {
        let r = o.s.app.review_bundle(&bundle(id)).unwrap().review;
        let p = r.private.as_ref().unwrap();
        assert!(p.new_maker.is_some() && p.removed_before);
        let asked = r.private_ask().unwrap().text;
        for text in [r.standing_text(), asked] {
            assert!(text.contains("was on your list before"), "{text}");
            assert!(!text.contains("first one from this maker"), "{text}");
        }
    }
}

/// Made for a later app, with a key in its manifest this one does not know: the version is said, from
/// a new maker and from a known one. Not when the signature is somebody else's.
#[test]
fn a_file_for_a_later_app_says_which() {
    let o = own();
    let file = |by: &TestKey, line: &str, key: Option<&str>| {
        let toml = toml(SHARE, "1.0.0", QUIET).replace("api = \"1\"", line);
        assert!(toml.contains(line));
        let files: [(&str, &[u8]); 3] = [
            ("plugin.toml", toml.as_bytes()),
            ("LICENSE", b"MIT"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ];
        key.map_or_else(
            || by.bundle("1.0.0", &files),
            |key| by.bundle_with("1.0.0", &files, key),
        )
    };
    let later = "api = \"9\"\nmin_app = \"9.1.0\"\nsomething_new = true";
    let now = "api = \"9\"\nmin_app = \"2.0.0\"";
    let needs = Refusal::NeedsApp(v("9.1.0"));
    let refused = |bytes: Vec<u8>| o.s.app.review_bundle(&bytes).unwrap_err();
    let line = o.key.line();
    assert_eq!(refused(file(&o.key, later, Some(&line))), needs);
    assert_ne!(refused(file(&TestKey::new(), later, Some(&line))), needs);
    let rule = refused(file(&o.key, now, Some(&line)));
    assert!(
        matches!(rule, Refusal::Package(PackageError::Manifest(_))),
        "{rule:?}"
    );
    o.add(&o.key);
    assert_eq!(refused(file(&o.key, later, None)), needs);
}

/// The package could not be written: the key that came with it is not trusted either.
#[test]
fn a_failed_install_leaves_no_key() {
    let o = own();
    let t = |o: &Own| {
        let bundle = o.with_key(SHARE, QUIET, &o.key, &o.key.line());
        o.s.app.review_bundle(&bundle).unwrap().number
    };
    let ticket = t(&o);
    // A file where the folder of the packages has to be.
    let packages = o.s.data.join("plugins").join("packages");
    std::fs::create_dir_all(packages.parent().unwrap()).unwrap();
    std::fs::write(&packages, "x").unwrap();
    o.s.answers(&[true]);
    let failed = o.s.app.install(ticket, None).unwrap_err();
    assert_ne!(failed, Refusal::Cancelled);
    let list = o.keys.read().unwrap();
    assert!(list.keys().is_empty() && list.plugins().is_empty());
    std::fs::remove_file(&packages).unwrap();
    let ticket = t(&o);
    o.s.answers(&[true]);
    o.s.app.install(ticket, None).unwrap();
    assert_eq!(o.state(0), PackageState::Ready);
}

/// The key in a file opens nothing that a key added by hand would not, and vouches for nothing.
#[test]
fn a_key_in_a_file_is_held_to_every_rule() {
    let o = own();
    let refused = |own: &str, by: &TestKey, key: &str| {
        let e = o.s.app.review_bundle(&o.with_key(own, QUIET, by, key));
        e.map(|t| t.review).unwrap_err()
    };
    let package = Refusal::Package;
    let private = Refusal::Private;
    let other = TestKey::new();
    // Not the key it is signed with, one of the app's own, and none at all.
    let bad = package(PackageError::BadSignature);
    assert_eq!(refused(SHARE, &o.key, &other.line()), bad);
    assert_eq!(refused(SHARE, &o.key, &o.key.twin().line()), bad);
    let own_key = private(PrivateError::StarOrgKey);
    assert_eq!(refused(SHARE, &o.key, UPDATER_KEY), own_key);
    let none = package(PackageError::NotABundle);
    assert_eq!(refused(SHARE, &o.key, "made up"), none);
    // A reserved id, and more than a private plugin may ask for.
    let reserved = private(PrivateError::ReservedId);
    assert_eq!(refused(LIGHTS, &o.key, &o.key.line()), reserved);
    let raw = o.with_key(SHARE, "log = \"raw\"", &o.key, &o.key.line());
    let raw = o.s.app.review_bundle(&raw).unwrap_err();
    assert!(matches!(raw, Refusal::Package(PackageError::Ceiling(_))));
    assert!(!o.keys.has_file());

    // Of an id that another maker installed first, and by a twin of a known key.
    let key = o.add(&o.key);
    o.install(&o.bundle_of(&o.key, SHARE, "1.0.0", QUIET, "MIT"));
    let pinned = private(PrivateError::OtherKey);
    assert_eq!(refused(SHARE, &other, &other.line()), pinned);
    let twin = o.key.twin();
    assert_eq!(refused("org.example.two", &twin, &twin.line()), bad);
    // The known key inside, signed by somebody else.
    assert_eq!(refused("org.example.two", &other, &o.key.line()), bad);
    // The key is gone, its id is still its own.
    o.s.answers(&[true]);
    o.s.app.remove_key(key, Saved::Delete).unwrap();
    assert_eq!(refused(SHARE, &other, &other.line()), pinned);
    let twin_key = private(PrivateError::TwinKey);
    assert_eq!(refused("org.example.two", &twin, &twin.line()), twin_key);

    // The fifth.
    for _ in 0..4 {
        o.add(&TestKey::new());
    }
    let many = private(PrivateError::TooManyKeys);
    assert_eq!(refused("org.example.two", &other, &other.line()), many);
}

/// The key was added by hand while the review stood open: it said something else.
#[test]
fn a_key_added_meanwhile_ends_the_review() {
    let o = own();
    let bundle = o.with_key(SHARE, QUIET, &o.key, &o.key.line());
    let t = o.s.app.review_bundle(&bundle).unwrap();
    let key = o.keys.check_key(&o.key.line(), LABEL, 1).unwrap();
    o.keys.add_key(key).unwrap();
    o.s.answers(&[true]);
    let over = o.s.app.install(t.number, None).unwrap_err();
    assert_eq!(over, Refusal::TicketOver);
    assert_eq!(o.keys.read().unwrap().keys()[0].label, LABEL);
}

#[test]
fn a_private_update_is_reviewed_and_never_goes_back() {
    let o = own();
    let key = o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.1.0"));
    assert_eq!(slot.as_str(), PRIVATE_SLOTS[0]);
    let same = o.s.app.review_bundle(&o.bundle(SHARE, "1.1.0"));
    assert_eq!(same.unwrap_err(), Refusal::AlreadyInstalled);
    let review = |bundle: &[u8]| o.s.app.review_bundle(bundle).map(|t| t.review);
    let private = |e| Err(Refusal::Private(e));
    let older = o.bundle(SHARE, "1.0.9");
    assert_eq!(review(&older), private(PrivateError::LowerVersion));

    // The same version, other bytes: said in the review and in the dialog.
    let other = o.bundle_of(&o.key, SHARE, "1.1.0", PRIVATE_CAPS, "Other");
    let t = o.s.app.review_bundle(&other).unwrap();
    assert!(t.review.private.as_ref().unwrap().same_version);
    o.s.answers(&[true, true]);
    // What was given stands: no level to pick.
    o.s.app.install(t.number, None).unwrap();
    let text = &o.s.asked()[0].text;
    assert!(text.contains("Replaces another file with the same version."));
    assert_eq!(o.state(0), PackageState::Ready);
    o.install(&o.bundle(SHARE, "1.2.0"));
    assert!(o.s.asked()[0].text.contains("Replaces version 1.1.0."));

    // Another key of the user's cannot take the id over.
    let second = TestKey::new();
    o.add(&second);
    let theirs = o.bundle_of(&second, SHARE, "2.0.0", PRIVATE_CAPS, "MIT");
    assert_eq!(review(&theirs), private(PrivateError::OtherKey));
    // Nor can any key sign one of StarOrg's ids, or ask for more than a private plugin has.
    for own in [LIGHTS, "tools.starorg.other", PRIVATE_SLOTS[1]] {
        let b = o.bundle(own, "2.0.0");
        assert_eq!(review(&b), private(PrivateError::ReservedId), "{own}");
    }
    let raw = o.bundle_of(&o.key, "org.example.raw", "1.0.0", "log = \"raw\"", "MIT");
    assert!(matches!(
        review(&raw),
        Err(Refusal::Package(PackageError::Ceiling(_)))
    ));

    // Two slots: a third id finds none, also after an uninstall that keeps what was saved.
    let two = o.install(&o.bundle("org.example.two", "1.0.0"));
    let three = o.bundle("org.example.three", "1.0.0");
    assert_eq!(review(&three), private(PrivateError::NoFreeSlot));
    o.save(&two);
    o.s.app.uninstall(&two, Saved::Keep).unwrap();
    assert_eq!(review(&three), private(PrivateError::NoFreeSlot));
    assert_eq!(o.s.app.kept().len(), 1);
    o.s.app.delete_kept(&two).unwrap();
    assert_eq!(review(&three).unwrap().id, two);
    // The floor outlives the uninstall.
    let older = o.bundle("org.example.two", "0.9.0");
    assert_eq!(review(&older), private(PrivateError::LowerVersion));
    assert_eq!(o.keys.read().unwrap().keys()[0].id, key);
}

/// Spec 22.15.14: an update that is called something else says both names, and a name that could
/// mislead refuses nothing.
#[test]
fn an_update_with_another_name_says_so() {
    let o = own();
    o.add(&o.key);
    let called = |name: &str, version: &str| {
        let toml = toml(SHARE, version, PRIVATE_CAPS).replace("Name in the package", name);
        o.key.bundle(
            version,
            &[
                ("plugin.toml", toml.as_bytes()),
                ("plugin.wasm", b"\0asm\x01\0\0\0"),
                ("LICENSE", b"MIT"),
                ("THIRD_PARTY_NOTICES.md", b"None.\n"),
            ],
        )
    };
    let slot = o.install(&called("Flight notes", "1.0.0"));
    let shown = || o.s.app.shown_name(&slot);
    assert_eq!(shown().as_deref(), Some("Flight notes"));
    assert!(!o.s.asked()[0].text.contains("It was called"));

    let t =
        o.s.app
            .review_bundle(&called("Trip notes", "1.1.0"))
            .unwrap();
    let was = t.review.private.as_ref().unwrap().previous_name.as_deref();
    assert_eq!((&*t.review.name, was), ("Trip notes", Some("Flight notes")));
    assert!(!format!("{:?}", t.review.private).contains("notes"));
    o.s.answers(&[true, true]);
    o.s.app.install(t.number, None).unwrap();
    let said = "It is now called \"\u{2068}Trip notes\u{2069}\". It was called \"\u{2068}Flight \
                notes\u{2069}\".";
    assert!(
        o.s.asked()[0].text.contains(said),
        "{}",
        o.s.asked()[0].text
    );
    assert_eq!(shown().as_deref(), Some("Trip notes"));

    // The same name again: nothing to say.
    o.install(&called("Trip notes", "1.2.0"));
    assert!(!o.s.asked()[0].text.contains("It was called"));
    // The app's own: the slot's fixed name, which is the stub's.
    o.install(&called("Trade Log", "1.3.0"));
    assert!(o.s.asked()[0].text.contains("It was called"));
    assert_eq!(shown(), None);
    assert_eq!(o.state(0), PackageState::Ready);

    // The question on the plugin's page has the maker too.
    o.install(&called("Trip notes", "1.4.0"));
    o.s.app.set_log(&slot, Pick::Off).unwrap();
    o.s.answers(&[true, true]);
    o.s.app.set_log(&slot, REDACTED.unwrap()).unwrap();
    let title = format!("Trip notes ({LABEL})");
    assert!(o.s.asked().iter().all(|a| a.title == title), "{title}");
    assert!(!o.s.asked().is_empty());
}

/// The review names the place a private plugin signs in at, and says it again when that moves.
#[test]
fn a_named_sign_in_is_said_with_its_host() {
    let o = own();
    o.add(&o.key);
    let bundle = |version: &str, host: &str| {
        let caps = format!(
            "net = [\"api.example.org\", \"id.example.org\"]\nsign_in = true\n\
             secrets = [\"token\"]\n[sign_in]\nhost = \"{host}\"\nlogin = \"/in\"\n\
             token = \"/token\"\ntoken_body = \"json\""
        );
        o.bundle_of(&o.key, SHARE, version, &caps, "MIT")
    };
    let line = |bundle: &[u8]| {
        let r = o.s.app.review_bundle(bundle).unwrap().review;
        let line = r.lines.iter().find(|l| l.kind == "sign_in").unwrap();
        (line.text.clone(), line.more)
    };
    let said = |host: &str| {
        format!(
            "Sign-in: this plugin can open your browser at `{host}` when you press Connect, and \
             keep the sign-in it gets on this PC."
        )
    };
    let first = bundle("1.0.0", "api.example.org");
    assert_eq!(line(&first), (said("api.example.org"), true));
    o.install(&first);
    let same = bundle("1.1.0", "api.example.org");
    assert_eq!(line(&same), (said("api.example.org"), false));
    let moved = bundle("1.1.0", "id.example.org");
    assert_eq!(line(&moved), (said("id.example.org"), true));
}

/// A plugin whose server the user enters says so before the install, and again when an update
/// brings it. The address is changed with the plugin stopped, and goes when a version no longer
/// asks for one.
#[test]
fn a_server_the_user_enters_is_said_and_kept_only_while_asked_for() {
    const USERS: &str = "log = \"events\"\nsign_in = true\nsecrets = [\"token\"]\n\
        user_server = true\n[sign_in]\nlogin = \"/in\"\ntoken = \"/token\"\n\
        token_body = \"json\"";
    const NAMED: &str = "net = [\"api.example.org\"]\nsign_in = true\nsecrets = [\"token\"]\n\
        [sign_in]\nhost = \"api.example.org\"\nlogin = \"/in\"\ntoken = \"/token\"\n\
        token_body = \"json\"";
    let o = own();
    o.add(&o.key);
    let bundle = |version: &str, caps: &str| o.bundle_of(&o.key, SHARE, version, caps, "MIT");
    let review = |bundle: &[u8]| o.s.app.review_bundle(bundle).unwrap().review;
    let line = |r: &Review, kind: &str| {
        let line = r.lines.iter().find(|l| l.kind == kind).unwrap();
        (line.text.clone(), line.more)
    };
    let slot = o.install(&bundle("1.0.0", NAMED));
    assert_eq!(
        o.s.app.set_server(&slot, Some("me.example.org")),
        Err(Refusal::NotAsked)
    );

    let r = review(&bundle("1.1.0", USERS));
    let (text, more) = line(&r, "user_server");
    assert!(more && text.contains("Whoever runs that server can read what the plugin sends."));
    let (text, more) = line(&r, "sign_in");
    assert!(more && text.contains("at the server whose address you enter"));
    assert!(!format!("{r:?}").contains("user-server.invalid"));
    let most = r.levels.last().unwrap().louder.clone().unwrap();
    assert!(most.contains("can send to the server whose address you enter."));

    o.s.answers(&[true, true]);
    let t = o.s.app.review_bundle(&bundle("1.1.0", USERS)).unwrap();
    let pick = Some(Pick::Level(LogGrant::Events));
    o.s.app.install(t.number, pick).unwrap();
    o.s.calls();
    o.s.app.set_server(&slot, Some("me.example.org")).unwrap();
    let calls = ["hold", "server", "resume"].map(|c| format!("{c} {slot}"));
    assert_eq!(o.s.calls(), calls);
    o.s.set(|s| s.does_not_stop = true);
    let busy = o.s.app.set_server(&slot, None);
    assert_eq!(busy, Err(Refusal::StillStopping));
    o.s.set(|s| s.does_not_stop = false);
    assert!(!o.s.calls().iter().any(|c| c.contains("server")));

    // The next version has it too: nothing is asked again, and the address stays.
    let next = bundle("1.2.0", USERS);
    let r = review(&next);
    assert!(!line(&r, "user_server").1 && !line(&r, "sign_in").1);
    o.install(&next);
    assert_eq!(lock(&o.s.desk.0).server.as_deref(), Some("me.example.org"));
    // One that names its host: the address goes before the new files are there.
    let named = bundle("1.3.0", NAMED);
    assert!(review(&named).dropped.contains(&"user_server"));
    o.install(&named);
    assert_eq!(lock(&o.s.desk.0).server, None);
    let none = o.s.app.set_server(&id(OTHER), None);
    assert!(none.is_err());
}

/// Every link and button is a line of its own, and one that is new or changed asks again.
#[test]
fn links_and_buttons_are_said_and_asked_again_when_they_change() {
    const LINKS: &str = "links = true\nopens = true\n\
        [links.show]\nlabel = \"Show it\"\nopens_page = true\n\
        [links.add]\nlabel = \"Add a note\"\n\
        [links.add.params.note]\ntype = \"text\"\nrequired = true\n\
        [opens.docs]\nlabel = \"Read the manual\"\nurl = \"https://docs.example.org/a\"\n\
        [opens.mine]\nlabel = \"Where to mine\"\nscreen = \"mining\"\n";
    let o = own();
    o.add(&o.key);
    let bundle = |version: &str, caps: &str| o.bundle_of(&o.key, SHARE, version, caps, "MIT");
    let lines = |bundle: &[u8]| {
        let r = o.s.app.review_bundle(bundle).unwrap().review;
        let ours = r
            .lines
            .into_iter()
            .filter(|l| ["links", "opens"].contains(&l.kind));
        ours.map(|l| (l.text, l.more)).collect::<Vec<_>>()
    };
    let first = bundle("1.0.0", LINKS);
    assert_eq!(
        lines(&first),
        [
            "Link: a website or another app can hand this plugin \"\u{2068}Add a note\u{2069}\" (`add`) with \
             `note` (text, at most 200 characters). You are asked each time and see what it says.",
            "Link: a website or another app can ask to show this plugin's page in StarOrg Codex \
             (\"\u{2068}Show it\u{2069}\", `show`). You are asked first.",
            "Button: \"\u{2068}Read the manual\u{2069}\" on this plugin's page opens `https://docs.example.org/a` \
             in your browser when you press it.",
            "Button: \"\u{2068}Where to mine\u{2069}\" on this plugin's page shows Mining in StarOrg Codex when \
             you press it.",
        ]
        .map(|t| (t.to_string(), true))
    );
    o.install(&first);
    let more = |caps: &str| {
        let all = lines(&bundle("1.1.0", caps));
        all.iter().map(|(_, more)| *more).collect::<Vec<_>>()
    };
    assert_eq!(more(LINKS), [false; 4]);
    for (old, new, want) in [
        ("[links.show]", "[links.open]", [false, true, false, false]),
        ("Show it", "Show", [false, true, false, false]),
        ("params.note]", "params.text]", [true, false, false, false]),
        (
            "required = true",
            "max_length = 9",
            [true, false, false, false],
        ),
        (
            "docs.example.org",
            "example.net",
            [false, false, true, false],
        ),
        ("\"mining\"", "\"loot\"", [false, false, false, true]),
    ] {
        assert_eq!(more(&LINKS.replace(old, new)), want, "{new}");
    }

    // What a link takes is said with its limits, so an update shows what changed.
    let param = "type = \"text\"\nrequired = true\n";
    for (kind, said) in [
        (
            "type = \"text\"\nmax_length = 9\n",
            "text, at most 9 characters; may be left out",
        ),
        (
            "type = \"number\"\nmin = -1\nmax = 2.5\nrequired = true\n",
            "a number from -1 to 2.5",
        ),
        ("type = \"bool\"\n", "yes or no; may be left out"),
        (
            "type = \"choice\"\nchoices = [\"red\", \"blue\"]\n",
            "one of `red, blue`; may be left out",
        ),
    ] {
        let (text, more) = lines(&bundle("1.1.0", &LINKS.replace(param, kind))).remove(0);
        assert!(
            more && text.contains(&format!("`note` ({said}).")),
            "{text}"
        );
    }

    // A capability that declares nothing, and a whole shared site behind a button.
    let refused = |caps: &str| o.s.app.review_bundle(&bundle("1.1.0", caps)).unwrap_err();
    for (caps, rule) in [("links = true", Rule::Links), ("opens = true", Rule::Opens)] {
        let want = Refusal::Package(PackageError::Manifest(rule));
        assert_eq!(refused(caps), want, "{caps}");
    }
}

/// A package with everything of its own: an update marks what is new, and only that.
#[test]
fn an_update_marks_each_kind_by_itself() {
    const ALL: &str = "values = 1\ncontent = [\"looks\"]\nlinks = true\nopens = true\n\
        [values.a]\nkind = \"count\"\n\
        [settings.loud]\ntype = \"bool\"\nlabel = \"Loud\"\ndefault = false\n\
        [links.show]\nlabel = \"Show it\"\nopens_page = true\n\
        [opens.mine]\nlabel = \"Mining\"\nscreen = \"mining\"\n";
    let o = own();
    o.add(&o.key);
    let bundle = |version: &str, caps: &str| {
        let toml = toml(SHARE, version, caps);
        let mut files: Vec<(&str, &[u8])> = vec![
            ("plugin.toml", toml.as_bytes()),
            ("plugin.wasm", b"\0asm\x01\0\0\0"),
            ("LICENSE", b"MIT"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
            ("content/looks/a.json", b"{}"),
        ];
        if caps.contains("overlays") {
            files.push(("content/overlays/a.json", b"{}"));
        }
        o.key.bundle(version, &files)
    };
    let marks = |bundle: &[u8]| {
        let r = o.s.app.review_bundle(bundle).unwrap().review;
        r.lines.iter().map(|l| (l.kind, l.more)).collect::<Vec<_>>()
    };
    let kinds = ["values", "content", "options", "links", "opens"];
    assert_eq!(marks(&bundle("1.0.0", ALL)), kinds.map(|k| (k, true)));
    o.install(&bundle("1.0.0", ALL));
    assert_eq!(marks(&bundle("1.1.0", ALL)), kinds.map(|k| (k, false)));
    for (kind, old, new) in [
        ("values", "values = 1", "values = 2"),
        ("content", "[\"looks\"]", "[\"looks\", \"overlays\"]"),
        ("options", "\"Loud\"", "\"Louder\""),
        ("links", "Show it", "Show"),
        ("opens", "\"Mining\"", "\"Mine\""),
    ] {
        let mut caps = ALL.replace(old, new);
        if kind == "values" {
            caps += "[values.b]\nkind = \"count\"\n";
        }
        let want = kinds.map(|k| (k, k == kind));
        assert_eq!(marks(&bundle("1.1.0", &caps)), want, "{kind}");
    }
}

#[test]
fn removing_a_key_uninstalls_what_it_signed() {
    for what in [Saved::Keep, Saved::Delete] {
        let o = own();
        let (second, key) = (TestKey::new(), o.add(&o.key));
        o.add(&second);
        let mine = o.install(&o.bundle(SHARE, "1.0.0"));
        let other = o.bundle_of(&second, "org.example.two", "1.0.0", PRIVATE_CAPS, "MIT");
        let other = o.install(&other);
        o.save(&mine);
        o.save(&other);

        o.s.answers(&[false]);
        let e = o.s.app.remove_key(key, what).unwrap_err();
        assert_eq!(e, Refusal::Cancelled);
        assert_eq!(
            (o.state(0), o.state(1)),
            (PackageState::Ready, PackageState::Ready)
        );
        let ask = o.s.asked().remove(0);
        assert!(ask.text.contains(LABEL) && ask.text.contains("1 plugin signed with it"));
        assert!(ask.yes.contains(if what == Saved::Keep {
            "keep"
        } else {
            "delete"
        }));

        o.s.answers(&[true]);
        o.s.calls();
        o.s.app.remove_key(key, what).unwrap();
        assert_eq!(o.state(0), PackageState::NotInstalled);
        assert_eq!(o.state(1), PackageState::Ready);
        let calls = o.s.calls();
        // Held, its sign-in and switch gone, let go.
        assert_eq!(
            calls,
            [
                format!("hold {mine}"),
                format!("consent {mine}"),
                format!("removed {mine}"),
                format!("resume {mine}"),
            ]
        );
        assert_eq!(
            (o.saved(&mine), o.saved(&other)),
            (what == Saved::Keep, true)
        );
        let e =
            o.s.app
                .review_bundle(&o.bundle(SHARE, "2.0.0"))
                .unwrap_err();
        assert_eq!(e, Refusal::Package(PackageError::UnknownKey));
        // Added again, the floor still stands.
        o.add(&o.key);
        let e =
            o.s.app
                .review_bundle(&o.bundle(SHARE, "0.9.0"))
                .unwrap_err();
        assert_eq!(e, Refusal::Private(PrivateError::LowerVersion));
        assert_eq!(o.install(&o.bundle(SHARE, "1.0.0")), mine);
        assert_eq!(o.saved(&mine), what == Saved::Keep);
    }
}

/// A key that does not stop its plugin's removal: the plugin does not stop, and still never runs.
#[test]
fn a_removed_key_stops_a_plugin_that_could_not_be_removed() {
    let o = own();
    let key = o.add(&o.key);
    o.install(&o.bundle(SHARE, "1.0.0"));
    o.s.set(|s| s.does_not_stop = true);
    o.s.answers(&[true]);
    let e = o.s.app.remove_key(key, Saved::Keep).unwrap_err();
    assert_eq!(e, Refusal::StillStopping);
    assert_eq!(o.state(0), PackageState::PrivateKeyGone);
}

#[test]
fn a_changed_key_list_stops_every_private_plugin() {
    let o = own();
    // For the plugin of StarOrg's below, from a file that no list names.
    o.s.set(|s| s.developer = true);
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    o.save(&slot);
    o.s.install(&quiet("1.0.0"), None);
    o.s.answers(&[true]);
    let e = o.s.app.start_keys_anew(Saved::Keep).unwrap_err();
    assert_eq!(e, Refusal::Private(PrivateError::NotDamaged));

    let path = crate::private::private_path(&o.s.data);
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, good.replace(LABEL, "another")).unwrap();
    assert_eq!(o.state(0), PackageState::PrivateKeys(Unread::Damaged));
    assert_eq!(o.state(0).code(), "private_keys_unreadable");
    assert_eq!(
        o.s.state(),
        PackageState::Ready,
        "a plugin of StarOrg's goes on"
    );
    let e =
        o.s.app
            .review_bundle(&o.bundle(SHARE, "2.0.0"))
            .unwrap_err();
    assert_eq!(e, Refusal::Private(PrivateError::Unread(Unread::Damaged)));

    o.s.answers(&[false]);
    assert!(o.s.app.start_keys_anew(Saved::Keep).is_err());
    assert_eq!(o.state(0), PackageState::PrivateKeys(Unread::Damaged));
    o.s.answers(&[true]);
    o.s.app.start_keys_anew(Saved::Keep).unwrap();
    assert_eq!(o.state(0), PackageState::NotInstalled);
    assert_eq!(o.s.state(), PackageState::Ready);
    assert!(o.saved(&slot));
    // What it saved is still its own, and no other plugin's.
    o.add(&o.key);
    let two = o.s.app.review_bundle(&o.bundle("org.example.two", "1.0.0"));
    assert_eq!(two.unwrap().review.id.as_str(), PRIVATE_SLOTS[1]);
    assert_eq!(o.install(&o.bundle(SHARE, "1.0.0")), slot);
}

/// A false row in a damaged list neither runs anything nor shuts the user's own plugin out for
/// good: the review and the dialog say what it says, and the user decides.
#[test]
fn a_false_row_of_a_damaged_key_list_can_be_overruled() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    let path = crate::private::private_path(&o.s.data);
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        good.replace("floor = \"1.0.0\"", "floor = \"9.0.0\""),
    )
    .unwrap();
    // The plugin does not stop, so its files stay when the list is made anew.
    o.s.set(|s| s.does_not_stop = true);
    o.s.answers(&[true]);
    let e = o.s.app.start_keys_anew(Saved::Keep).unwrap_err();
    assert_eq!(e, Refusal::StillStopping);
    o.s.set(|s| s.does_not_stop = false);
    o.add(&o.key);
    assert_eq!(o.state(0), PackageState::NotTheInstalled);
    o.s.app.uninstall(&slot, Saved::Keep).unwrap();

    const SAID: &str = "Your old key list, which did not read, says";
    let t = o.s.app.review_bundle(&o.bundle(SHARE, "1.1.0")).unwrap();
    assert!(t.review.standing_text().contains(SAID));
    o.s.answers(&[false]);
    let e = o.s.app.install(t.number, REDACTED).unwrap_err();
    assert_eq!(e, Refusal::Cancelled);
    assert!(o.s.asked()[0].text.contains(SAID));
    o.install(&o.bundle(SHARE, "1.1.0"));
    assert_eq!(o.state(0), PackageState::Ready);
    let t = o.s.app.review_bundle(&o.bundle(SHARE, "1.2.0")).unwrap();
    assert!(!t.review.standing_text().contains(SAID));
    let e = o.s.app.review_bundle(&o.bundle(SHARE, "1.0.9"));
    assert_eq!(e.unwrap_err(), Refusal::Private(PrivateError::LowerVersion));
}

/// Nothing in the damaged file says whose the saved data is: no plugin gets it, and the dialog
/// does not promise it.
#[test]
fn data_without_an_owner_is_not_promised_back() {
    for (text, nobodys) in [(None, true), (Some("damaged"), true), (Some(""), false)] {
        let o = own();
        o.add(&o.key);
        let slot = o.install(&o.bundle(SHARE, "1.0.0"));
        o.save(&slot);
        let path = crate::private::private_path(&o.s.data);
        match text {
            None => std::fs::remove_file(&path).unwrap(),
            Some("") => {
                let good = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, good.replace(LABEL, "another")).unwrap();
            }
            Some(text) => std::fs::write(&path, text).unwrap(),
        }
        assert_eq!(o.s.app.keeps_nobodys(), nobodys);
        o.s.answers(&[true]);
        o.s.app.start_keys_anew(Saved::Keep).unwrap();
        let ask = o.s.asked().remove(0).text;
        assert_eq!(ask.contains("No plugin gets that data back"), nobodys);
        assert!(o.saved(&slot));
        o.add(&o.key);
        let again = o.install(&o.bundle(SHARE, "1.0.0"));
        assert_eq!(again == slot, !nobodys, "{again}");
        assert_eq!(o.saved(&again), !nobodys);
    }
}

/// A key can always be taken away, whatever became of the list of installed plugins.
#[test]
fn a_key_goes_also_when_the_installed_list_does_not_read() {
    let o = own_alone();
    let key = o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    o.save(&slot);
    std::fs::write(installed_path(&o.s.data), "damaged = [").unwrap();
    o.s.answers(&[true]);
    let e = o.s.app.remove_key(key, Saved::Delete).unwrap_err();
    assert!(e.to_string().contains("Remove all sandboxed plugins"));
    assert!(o.s.asked()[0].text.contains("not uninstalled now"));
    assert!(o.keys.read().unwrap().keys().is_empty());
    assert_eq!(o.state(0), PackageState::InstalledListUnreadable);
    // And that is the way out it names, also with a damaged stop list: no slot here is on it.
    std::fs::write(state_path(&o.s.data), "damaged").unwrap();
    o.s.answers(&[true]);
    o.s.app.remove_all().unwrap();
    assert_eq!(o.state(0), PackageState::NotInstalled);
}

/// In a release without a slot for the official list's plugins, nothing can repair the stop list
/// and there is no block it could hold: it stops no private plugin there, and no removal.
#[test]
fn without_listed_slots_nothing_waits_for_the_stop_list() {
    let o = own_alone();
    o.add(&o.key);
    std::fs::write(state_path(&o.s.data), "damaged").unwrap();
    o.install(&o.bundle(SHARE, "1.0.0"));
    assert_eq!(o.state(0), PackageState::Ready);
    // With one, taking everything away still needs it.
    let o = own();
    o.add(&o.key);
    std::fs::write(state_path(&o.s.data), "damaged").unwrap();
    std::fs::write(installed_path(&o.s.data), "damaged = [").unwrap();
    assert_eq!(o.s.app.remove_all(), Err(Refusal::StopListUnreadable));
}

/// `installed.toml` and the package folder are files another program can write. The key list says
/// which copy the user installed.
#[test]
fn a_copy_put_in_a_private_slot_does_not_run() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    let old = o.s.installed();
    o.install(&o.bundle(SHARE, "1.1.0"));
    old.write(&o.s.data).unwrap();
    assert_eq!(o.state(0), PackageState::NotTheInstalled);
    // Said to be signed by a compiled-in key, or in a compiled-in row.
    let mut said = old.clone();
    let key_id = KeyId::of_public_key(PLUGIN_KEY).unwrap();
    said.change(&slot, |e| {
        e.signer = crate::package::Signer::StarOrg { key_id };
        e.given.origin = Origin::File;
    });
    std::fs::write(
        installed_path(&o.s.data),
        said.to_toml() + &format!("\n[seen.\"{slot}\"]\nversion = \"9.0.0\"\nlisted = true\n"),
    )
    .unwrap();
    assert_eq!(o.state(0), PackageState::KeyNotKnown);
    let text = old.to_toml().replace(slot.as_str(), LIGHTS);
    std::fs::write(installed_path(&o.s.data), text).unwrap();
    assert_eq!(o.s.state(), PackageState::KeyNotKnown);
}

#[test]
fn no_request_names_a_private_slot() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    // Nothing was read for the install, and with a private plugin alone nothing is due.
    assert!(!o.s.data.join("plugins").join("index-state.json").exists());
    assert!(!o.s.app.refresh_due());
    assert!(
        o.s.app
            .index_ids()
            .iter()
            .all(|i| !i.as_str().contains("private"))
    );
    assert_eq!(o.s.app.index_ids().len(), 2);
    for id in [&slot, &id(SHARE)] {
        let e = o.s.app.review_index(id).unwrap_err();
        assert_eq!(e, Refusal::Package(PackageError::NoSlot));
    }
    o.s.install(&quiet("1.0.0"), None);
    o.s.set(|s| s.now += 86_400);
    assert!(o.s.app.refresh_due());
    o.s.app.refresh();
    assert!(lock(&o.s.desk.0).requests.is_empty());
}

/// A list that names a private slot is about something else: it neither publishes the plugin nor
/// stops it.
#[test]
fn a_private_slot_is_never_listed_or_held() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    let entry = o.s.installed().get(&slot).unwrap().clone();
    let index_id = IndexId::parse(slot.as_str()).unwrap();
    let listed = IndexEntry {
        version: IndexVersion::new(1, 0, 0),
        sha256: hex(&entry.sha256),
        size: 1,
        key_id: "0123456789ABCDEF".into(),
        min_app: IndexVersion::ZERO,
        yanked: true,
    };
    let newer = IndexEntry {
        version: IndexVersion::new(9, 0, 0),
        yanked: false,
        ..listed.clone()
    };
    let mut index = index_of(vec![]);
    index.plugins.insert(index_id.clone(), vec![listed, newer]);
    index.blocked.push(BlockEntry {
        plugin: index_id,
        ..block(1, VersionRange::All)
    });
    o.s.set(|s| s.index = Some(index));
    o.s.app.refresh();
    // A year without a list, too.
    o.s.set(|s| s.now += 366 * 86_400);
    assert_eq!(o.state(0), PackageState::Ready);
    let view = o.s.app.view(&slot).unwrap();
    assert_eq!(
        (view.published, view.update, view.not_offered, view.yanked),
        (false, None, false, false)
    );
    assert!(!view.entry.given.listed);
    assert!(o.s.installed().seen(&slot).is_none());
    // A damaged stop list stops it like every other: what is broken there is not known.
    std::fs::write(state_path(&o.s.data), "x").unwrap();
    assert_eq!(o.state(0), PackageState::StopListUnreadable);
}

#[test]
fn a_freed_slot_hands_nothing_to_the_next_plugin() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "3.0.0"));
    o.save(&slot);
    o.s.app.uninstall(&slot, Saved::Delete).unwrap();
    o.s.calls();
    let next = o.install(&o.bundle("org.example.next", "1.0.0"));
    assert_eq!(next, slot);
    // Its switch, options and secrets are cleared before the new files are there.
    assert_eq!(
        o.s.calls(),
        [
            format!("hold {slot}"),
            format!("consent {slot}"),
            format!("removed {slot}"),
            format!("resume {slot}")
        ]
    );
    assert!(!o.saved(&slot));
    // Neither the floor nor the grants of the one before.
    assert_eq!(o.state(0), PackageState::Ready);
    let list = o.keys.read().unwrap();
    assert_eq!(
        list.in_slot(&slot).unwrap().own_id.as_str(),
        "org.example.next"
    );
    assert_eq!(list.plugins().len(), 2);
    // An update of the same plugin clears nothing.
    o.install(&o.bundle("org.example.next", "1.1.0"));
    assert!(!o.s.calls().iter().any(|c| c.starts_with("removed")));
}

#[test]
fn a_private_install_that_fails_leaves_the_old_copy() {
    let o = own();
    o.add(&o.key);
    let slot = o.install(&o.bundle(SHARE, "1.0.0"));
    let t = o.s.app.review_bundle(&o.bundle(SHARE, "1.1.0")).unwrap();
    // Something is in the way of the new folder.
    let staging = (o.s.data.join("plugins/packages")).join(slot.as_str());
    let aside = o.s.data.join("aside");
    let was = staging.clone();
    o.s.answers(&[true, true]);
    o.s.set(|s| {
        s.during_hold = Some(Box::new(move |_| {
            std::fs::rename(&was, &aside).unwrap();
            std::fs::write(&was, "x").unwrap();
        }));
    });
    assert!(o.s.app.install(t.number, None).is_err());
    std::fs::remove_file(&staging).unwrap();
    std::fs::rename(o.s.data.join("aside"), &staging).unwrap();
    assert_eq!(o.state(0), PackageState::Ready);
    assert_eq!(o.keys.read().unwrap().plugins()[0].floor, v("1.0.0"));
}
