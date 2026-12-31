//! Installing and changing a package in the app: the dialogs, the running plugin and what the
//! window is told. What may be installed is tested in `starorg-plugin-host`. Packages are made
//! here and signed by nobody, except the package reader's signed fixture; no network, and no
//! real desktop dialog.

use std::path::PathBuf;

use starorg_core::source::plugin_index::{
    BlockEntry, Index, IndexEntry, IndexId, IndexRead, IndexState, IndexVersion, ReasonCode,
    VersionRange,
};
use starorg_plugin_api::PluginId;
use starorg_plugin_host::Host;
use starorg_plugin_host::package::hex;

use super::super::install::{Online, Store};
use super::*;
use crate::contract::packs::{PackDocument, PackKind};
use crate::contract::plugins::*;
use crate::contract::real::{DialogSlot, Dialogs, FileFilter};
use crate::contract::types::ErrorCode;

#[cfg(feature = "relay-plugin")]
#[path = "relay/slot_tests.rs"]
mod relay_slot;

#[cfg(not(feature = "store"))]
#[path = "private_tests.rs"]
mod private_tests;

const LIGHTS: &str = "com.example.lights";
/// Stands for anything a plugin saved.
const MARKER: &str = "made-up-saved-value";

#[derive(Default)]
struct DeskState {
    /// What the file dialog gives; `None`: the user closed it.
    pick: Option<PathBuf>,
    /// The answers, first first; none left is a "Cancel".
    answers: Vec<bool>,
    asked: Vec<(String, String)>,
}

#[derive(Clone, Default)]
struct Desk(Arc<Mutex<DeskState>>);

impl Dialogs for Desk {
    fn pick_folder(&self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_file(&self, _: &str, filter: FileFilter) -> Option<PathBuf> {
        assert_eq!(filter.extensions, ["starorg", "zip"]);
        self.0.lock().unwrap().pick.clone()
    }
    fn save_file(&self, _: &str, _: &str, _: FileFilter) -> Option<PathBuf> {
        None
    }
    fn confirm(&self, title: &str, text: &str, _yes: &str) -> bool {
        let mut s = self.0.lock().unwrap();
        s.asked.push((title.into(), text.into()));
        !s.answers.is_empty() && s.answers.remove(0)
    }
}

/// Offline unless a test puts an answer in; counts the tries.
#[derive(Default)]
struct Offline(AtomicUsize, Mutex<Option<IndexRead>>);

impl Online for Offline {
    fn read_index(&self, _: &[IndexId], _: &dyn Fn() -> Result<(), String>) -> Option<IndexRead> {
        self.0.fetch_add(1, Ordering::SeqCst);
        self.1.lock().unwrap().clone()
    }
    fn download(&self, _: &str, _: u64) -> Result<Vec<u8>, String> {
        Err("offline".into())
    }
}

/// The plugins' half of the backend over the store.
struct App {
    rt: PluginRuntime,
    bus: Bus,
    store: Arc<Store>,
    desk: Desk,
    online: Arc<Offline>,
}

impl PluginBackend for App {
    fn plugins_host(&self) -> &Host {
        self.rt.host()
    }
    fn plugins_packages(&self) -> Option<&dyn PluginPackages> {
        self.rt.packages()
    }
}

fn app(slots: &'static [SlotDef], data: &Path) -> App {
    app_with(slots, data, Vec::new())
}

/// [`app`] with built-ins before the slots.
fn app_with(
    slots: &'static [SlotDef],
    data: &Path,
    built_ins: Vec<Arc<dyn starorg_plugin_api::Plugin>>,
) -> App {
    let options = Arc::new(MemOptions::default());
    let mut r = app_registry();
    for p in built_ins {
        r.register_builtin(p);
    }
    let link = BackendLink::default();
    let slots = super::super::register(
        &mut r,
        slots,
        None,
        Some(data.to_path_buf()),
        Some(options.clone()),
        &link,
    );
    over(r, slots, link, options)
}

/// The app over what was registered.
fn over(
    r: starorg_plugin_host::Registry,
    slots: super::super::Registered,
    link: BackendLink,
    options: Arc<dyn starorg_plugin_host::OptionStore>,
) -> App {
    let host = HostOptions {
        options: Some(options),
        ..HostOptions::default()
    };
    let bus = Bus::new();
    let mut rt = PluginRuntime::with_options(r, bus.clone(), link, host);
    let online = Arc::new(Offline::default());
    let store = Store::with(slots, Arc::downgrade(&rt.host), online.clone()).unwrap();
    let desk = Desk::default();
    let dialogs = DialogSlot::default();
    dialogs.set(desk.clone());
    store.set_dialogs(dialogs);
    rt.store = Some(store.clone());
    App {
        rt,
        bus,
        store,
        desk,
        online,
    }
}

impl App {
    fn info(&self) -> PluginInfo {
        self.plugins_list().unwrap().plugins.remove(0)
    }
    fn package(&self) -> PluginPackage {
        self.info().package.unwrap()
    }
    fn review(&self, package: &[u8]) -> PluginReview {
        let package = Package::unsigned(package, key_id()).unwrap();
        let ticket = self.store.installer().review_unsigned(package).unwrap();
        (&ticket).into()
    }
    fn answer(&self, answers: &[bool]) {
        self.desk.0.lock().unwrap().answers = answers.to_vec();
    }
    fn asked(&self) -> usize {
        self.desk.0.lock().unwrap().asked.len()
    }
}

fn zip_of(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in members {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A package of the test slot that says `status` once it runs.
fn pack(version: &str, asks: &str, status: &str) -> Vec<u8> {
    let manifest = include_str!("test-slot.toml")
        .replace("0.0.0", version)
        .replace("storage = \"64KiB\"\nnet = [\"api.example.org\"]", asks);
    let start = format!(r#"[{{"t":"status","state":"{status}"}}]"#);
    zip_of(&[
        ("plugin.toml", manifest.as_bytes()),
        ("plugin.wasm", &guest("", &start, "", "(i64.const 0)")),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ])
}

fn now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.unwrap().as_secs()
}

/// The official list as a read with a valid statement left it: these packages, these blocks.
fn list(data: &Path, packages: &[(&str, &[u8])], blocks: &[BlockEntry]) {
    list_of(ID, data, packages, blocks);
}

fn list_of(id: &str, data: &Path, packages: &[(&str, &[u8])], blocks: &[BlockEntry]) {
    let id = IndexId::parse(id).unwrap();
    let entry = |(version, bytes): &(&str, &[u8])| IndexEntry {
        version: IndexVersion::parse(version).unwrap(),
        sha256: hex(&starorg_plugin_host::package::sha256(bytes)),
        size: bytes.len() as u64,
        key_id: "0123456789ABCDEF".into(),
        min_app: IndexVersion::ZERO,
        yanked: false,
    };
    let mut index = Index::default();
    index
        .plugins
        .insert(id.clone(), packages.iter().map(entry).collect());
    index.blocked = blocks.to_vec();
    let mut state = IndexState::load(data).unwrap();
    state.take_index(&index, now()).unwrap();
    state.take_listing(&index, &[id], now()).unwrap();
    state.save(data).unwrap();
}

fn code<T: std::fmt::Debug>(r: crate::contract::types::CmdResult<T>) -> ErrorCode {
    r.unwrap_err().code
}

/// Installed, running, updated, blocked and removed in one run of the app.
#[test]
fn install_and_block_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let a = app(TEST_SLOTS, data);
    let (one, two) = (
        pack("1.0.0", "", "waiting"),
        pack("1.0.1", "storage = \"64KiB\"", "connected"),
    );
    list(data, &[("1.0.0", &one)], &[]);
    assert_eq!(a.package().state, "not_installed");
    assert_eq!(a.package().installed, None);

    let review = a.review(&one);
    assert_eq!(review.standing, "published");
    assert_eq!((review.previous, review.levels.len()), (None, 0));
    let request = |ticket, log| PluginInstallRequest { ticket, log };
    let l = a.plugin_install(request(review.ticket, None)).unwrap();
    let info = l.plugins[0].package.clone().unwrap();
    assert_eq!(info.state, "ready");
    let installed = info.installed.unwrap();
    assert_eq!(installed.version, "1.0.0");
    assert_eq!(installed.origin, PluginPackageOrigin::File);
    assert!(installed.listed);
    // Once.
    let again = a.plugin_install(request(review.ticket, None));
    assert_eq!(code(again), ErrorCode::Stale);

    // An install does not turn it on.
    assert!(!a.info().enabled);
    let on = PluginSetRequest {
        id: ID.into(),
        enabled: true,
        confirm: false,
    };
    a.plugin_set_enabled(on.clone()).unwrap();
    let says = |what: &str| until(what, || a.info().activity.as_deref() == Some(what));
    says("Waiting");

    // The update runs at once, with what it was given.
    list(data, &[("1.0.0", &one), ("1.0.1", &two)], &[]);
    let info = a.package().installed.unwrap();
    assert_eq!(info.update.as_deref(), Some("1.0.1"));
    let review = a.review(&two);
    assert_eq!(review.previous.as_deref(), Some("1.0.0"));
    a.plugin_install(request(review.ticket, None)).unwrap();
    says("Connected");
    let info = a.package().installed.unwrap();
    assert_eq!((info.update, info.grants.len()), (None, 1));

    // A block that a read brings stops it by itself.
    let block = BlockEntry {
        block: 7,
        plugin: IndexId::parse(ID).unwrap(),
        versions: VersionRange::All,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    };
    list(data, &[("1.0.1", &two)], &[block]);
    a.store.look(false);
    match a.info().state {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Own { reason },
        } => assert_eq!(reason.code, "blocked_by_starorg"),
        other => panic!("{other:?}"),
    }
    assert_eq!(a.info().activity, None);
    assert_eq!(a.package().state, "blocked_by_starorg");

    // Removed: switched off, and what it saved stays because the user said so.
    std::fs::write(
        data.join("plugins").join(format!("{ID}.kv")),
        format!("starorg-plugin-storage 1\nkey\t{MARKER}\n"),
    )
    .unwrap();
    let gone = PluginUninstallRequest {
        id: ID.into(),
        saved: PluginSavedAnswer::Keep,
    };
    let l = a.plugin_uninstall(gone.clone()).unwrap();
    assert!(!l.plugins[0].enabled);
    assert_eq!(l.plugins[0].state, PluginStateInfo::Off);
    assert_eq!(a.package().state, "not_installed");
    let kept = a.plugins_kept_data().unwrap().items;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, ID);
    let left = a.plugin_delete_kept(PluginIdRequest { id: ID.into() });
    assert_eq!(left.unwrap().items, []);
    assert_eq!(code(a.plugin_uninstall(gone)), ErrorCode::Invalid);
    a.rt.shutdown();
}

/// Player data and a way out: only a yes in the system's own dialog installs it, and without
/// a dialog the answer is no.
#[test]
fn the_dialogs_are_the_backends() {
    let ask = |t: &str| t.replace("[capabilities]", "[capabilities]\nlog = \"raw\"");
    let stub: &'static str = ask(TEST_SLOTS[0].stub).leak();
    let slots: &'static [SlotDef] = vec![slot(ID, stub, TEST_SLOTS[0].keys)].leak();
    let dir = tempfile::tempdir().unwrap();
    let a = app(slots, dir.path());
    let asks = "net = [\"api.example.org\"]\nlog = \"raw\"";
    let one = pack("1.0.0", asks, "waiting");
    list(dir.path(), &[("1.0.0", &one)], &[]);
    let install = |log| {
        let review = a.review(&one);
        assert_eq!(review.levels.len(), 4);
        a.plugin_install(PluginInstallRequest {
            ticket: review.ticket,
            log,
        })
    };
    assert_eq!(code(install(None)), ErrorCode::NeedsDecision);
    assert_eq!(a.asked(), 0);
    assert_eq!(
        code(install(Some(PluginLogPick::Events))),
        ErrorCode::Cancelled
    );
    assert_eq!(a.asked(), 1);
    // The second of two dialogs is a no.
    a.answer(&[true, false]);
    assert_eq!(
        code(install(Some(PluginLogPick::Raw))),
        ErrorCode::Cancelled
    );
    assert_eq!(a.asked(), 3);
    assert_eq!(a.package().state, "not_installed");

    a.answer(&[true]);
    install(Some(PluginLogPick::Events)).unwrap();
    let log = |a: &App| a.package().installed.unwrap().log.unwrap();
    let level = |now| PluginLogLevel {
        now,
        asked: PluginLogPick::Raw,
    };
    assert_eq!(log(&a), level(PluginLogPick::Events));
    let set = |log| {
        a.plugin_set_log(PluginLogRequest { id: ID.into(), log })
            .map(drop)
    };
    // Up asks, down does not.
    assert_eq!(code(set(PluginLogPick::Raw)), ErrorCode::Cancelled);
    assert_eq!(log(&a), level(PluginLogPick::Events));
    let asked = a.asked();
    set(PluginLogPick::Off).unwrap();
    assert_eq!(log(&a), level(PluginLogPick::Off));
    assert_eq!(a.asked(), asked);

    // A field the window made up is no answer.
    let made_up = serde_json::json!({ "ticket": 1, "log": "raw", "confirmed": true });
    assert!(serde_json::from_value::<PluginInstallRequest>(made_up).is_err());
    a.rt.shutdown();
}

/// The one way a file comes in: the picked path, the signature, the row's key.
#[test]
fn a_picked_file_is_reviewed() {
    let stub = include_str!("test-slot.toml")
        .replace(ID, LIGHTS)
        .replace("Sandbox test", "Lights of the slot");
    let slots: &'static [SlotDef] = vec![slot(LIGHTS, stub.leak(), TEST_SLOTS[0].keys)].leak();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/starorg-plugin-host/tests/fixtures/package-v1");
    let name = "com.example.lights-1.2.0.scplugin";
    let read = |name: &str| std::fs::read(fixtures.join(name)).unwrap();
    let (package, sig) = (read(name), read(&format!("{name}.sig")));

    let dir = tempfile::tempdir().unwrap();
    let a = app(slots, dir.path());
    assert_eq!(a.plugin_review_file().unwrap(), None, "nothing was picked");
    let pick = |path: PathBuf| a.desk.0.lock().unwrap().pick = Some(path);
    pick(dir.path().to_path_buf());
    assert_eq!(code(a.plugin_review_file()), ErrorCode::Invalid);

    let file = dir.path().join("picked.zip");
    let sig_name = format!("{name}.sig");
    let bundle = zip_of(&[(name, &package), (&sig_name, &sig)]);
    std::fs::write(&file, &bundle).unwrap();
    pick(file.clone());
    let review = a.plugin_review_file().unwrap().unwrap();
    assert_eq!(
        (review.id.as_str(), review.version.as_str()),
        (LIGHTS, "1.2.0")
    );
    // The stub's name, not the package's, and no read of the list to go by.
    assert_eq!(review.name, "Lights of the slot");
    assert_eq!(review.standing, "not_checked");
    assert_eq!(a.online.0.load(Ordering::SeqCst), 1);
    // The bytes were read once: what happens to the file now is nothing to the install.
    std::fs::write(&file, "changed").unwrap();
    let l = a
        .plugin_install(PluginInstallRequest {
            ticket: review.ticket,
            log: None,
        })
        .unwrap();
    assert!(l.packages.unwrap().from_file);
    let p = l.plugins[0].package.clone().unwrap();
    // Without Developer tools it waits for the list.
    assert_eq!(p.state, "held_not_listed");
    assert!(!p.installed.unwrap().listed);

    // Signed by a key of no row here.
    let other = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/starorg-plugin-host/tests/fixtures/package-v1/updater-key.sig");
    let bundle = zip_of(&[
        (name, &package),
        (&sig_name, &std::fs::read(other).unwrap()),
    ]);
    std::fs::write(&file, bundle).unwrap();
    let e = a.plugin_review_file().unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(!e.message.contains(dir.path().to_str().unwrap()));
    a.rt.shutdown();
}

/// What is on this PC from another release of the app: signed by a key that this one no longer
/// has in the row, or made for a newer app.
#[test]
fn an_installed_package_is_held_to_this_app() {
    let wasm = guest("", "", "", "(i64.const 0)");
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), &package_manifest(), &wasm, "");
    let slots: &'static [SlotDef] = vec![slot(ID, TEST_SLOTS[0].stub, &[SPARE_KEY])].leak();
    fresh_list(dir.path());
    let a = app(slots, dir.path());
    a.rt.host().set_enabled(ID, true, true);
    assert_eq!(a.package().state, "key_not_known");
    assert_eq!(blocked(&a.rt), "key_not_known");
    a.rt.shutdown();

    let dir = tempfile::tempdir().unwrap();
    let api = "api = \"1\"";
    let newer = package_manifest().replacen(api, &format!("{api}\nmin_app = \"99.0.0\""), 1);
    assert!(newer.contains("min_app"));
    install(dir.path(), &newer, &wasm, "");
    fresh_list(dir.path());
    let a = app(TEST_SLOTS, dir.path());
    a.rt.host().set_enabled(ID, true, true);
    assert!(failure(&a.rt).contains("it needs a newer version of StarOrg Codex"));
    a.rt.shutdown();
}

/// Before a plugin starts, a list older than an hour is read again; never for nothing.
#[test]
fn an_old_list_is_read_before_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let a = app(TEST_SLOTS, dir.path());
    let on = |id: &str| {
        a.plugin_set_enabled(PluginSetRequest {
            id: id.into(),
            enabled: true,
            confirm: false,
        })
        .unwrap()
    };
    let reads = || a.online.0.load(Ordering::SeqCst);
    on(ID);
    a.store.look(true);
    assert_eq!(reads(), 0, "nothing is installed");
    let wasm = guest("", "", "", "(i64.const 0)");
    install(dir.path(), &package_manifest(), &wasm, "");
    fresh_list(dir.path());
    on(ID);
    a.store.look(true);
    assert_eq!(reads(), 0, "read a moment ago");
    let mut state = IndexState::default();
    state.last_good_read = Some(now() - 2 * 3600);
    state.save(dir.path()).unwrap();
    a.store.look(false);
    on("tools.starorg.telemetry");
    assert_eq!(reads(), 0, "not due while it runs");
    on(ID);
    assert_eq!(reads(), 1);
    a.rt.shutdown();
}

/// Themes, widgets and layouts only: nothing runs, and nothing fails.
#[test]
fn a_package_of_content_runs_nothing() {
    // A button on its page needs no code: the app opens the address.
    let ask = "content = [\"looks\"]\nopens = true";
    let button = "\n[opens.manual]\nlabel = \"Manual\"\nurl = \"https://docs.example.org/a\"\n";
    let stub: &'static str = include_str!("test-slot.toml")
        .replace("storage = \"64KiB\"\nnet = [\"api.example.org\"]", ask)
        .leak();
    let stub: &'static str = format!("{stub}{button}").leak();
    let slots: &'static [SlotDef] = vec![slot(ID, stub, TEST_SLOTS[0].keys)].leak();
    let dir = tempfile::tempdir().unwrap();
    let a = app(slots, dir.path());
    let manifest = stub.replace("0.0.0", "1.0.0");
    let one = zip_of(&[
        ("plugin.toml", manifest.as_bytes()),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ("content/looks/night.json", b"{}"),
    ]);
    list(dir.path(), &[("1.0.0", &one)], &[]);
    let review = a.review(&one);
    assert_eq!(review.content.len(), 1);
    a.plugin_install(PluginInstallRequest {
        ticket: review.ticket,
        log: None,
    })
    .unwrap();
    assert_eq!(a.package().installed.unwrap().content.looks, 1);
    a.rt.host().set_enabled(ID, true, true);
    assert_eq!(a.info().state, PluginStateInfo::Running);
    assert_eq!(a.info().activity, None);
    let shown = a.store.links().declared(ID).unwrap();
    assert_eq!(shown.opens.len(), 1);
    assert!(shown.links.is_empty());
    a.rt.host().set_enabled(ID, false, true);
    assert_eq!(a.info().state, PluginStateInfo::Off);
    a.rt.shutdown();
}

/// "Remove all sandboxed plugins", for a list that does not read and only then.
#[test]
fn a_damaged_list_is_said_and_can_be_started_anew() {
    let dir = tempfile::tempdir().unwrap();
    let a = app(TEST_SLOTS, dir.path());
    let wasm = guest("", "", "", "(i64.const 0)");
    install(dir.path(), &package_manifest(), &wasm, "");
    a.answer(&[true]);
    assert_eq!(code(a.plugins_remove_all()), ErrorCode::Invalid);
    let file = dir.path().join("plugins/installed.toml");
    std::fs::write(&file, "damaged").unwrap();
    let unreadable = |l: PluginList| l.packages.unwrap().list_unreadable;
    assert!(unreadable(a.plugins_list().unwrap()));
    a.answer(&[]);
    assert_eq!(code(a.plugins_remove_all()), ErrorCode::Cancelled);
    assert_eq!(std::fs::read(&file).unwrap(), b"damaged");
    a.answer(&[true]);
    assert!(!unreadable(a.plugins_remove_all().unwrap()));
    assert_eq!(a.package().state, "not_installed");
    a.rt.shutdown();
}

/// "Repair the plugin block list", for a stop list that is damaged and only then. The plugin
/// that ran before runs again by itself, or stays stopped by a block of the fresh list.
#[test]
fn a_damaged_stop_list_is_said_and_can_be_repaired() {
    let dir = tempfile::tempdir().unwrap();
    let a = app(TEST_SLOTS, dir.path());
    let wasm = guest("", "", "", "(i64.const 0)");
    install(dir.path(), &package_manifest(), &wasm, "");
    a.rt.host().set_enabled(ID, true, true);
    let damaged = |l: PluginList| l.packages.unwrap().stop_list_damaged;
    a.answer(&[true]);
    assert_eq!(code(a.plugins_repair_stop_list()), ErrorCode::Invalid);
    assert_eq!(a.asked(), 0);

    let file = dir.path().join("plugins/index-state.json");
    std::fs::write(&file, r#"{"schema":3}"#).unwrap();
    a.rt.host().refresh();
    assert_eq!(a.package().state, "stop_list_newer");
    assert!(a.package().text.contains("update the app"));
    assert!(!damaged(a.plugins_list().unwrap()), "a newer app wrote it");

    std::fs::write(&file, "damaged").unwrap();
    a.rt.host().refresh();
    assert!(damaged(a.plugins_list().unwrap()));
    assert_eq!(a.package().state, "stop_list_unreadable");
    a.answer(&[]);
    assert_eq!(code(a.plugins_repair_stop_list()), ErrorCode::Cancelled);
    a.answer(&[true]);
    assert_eq!(code(a.plugins_repair_stop_list()), ErrorCode::Invalid);
    assert_eq!(std::fs::read(&file).unwrap(), b"damaged", "offline");
    assert_ne!(a.info().state, PluginStateInfo::Running);

    let fresh = |blocked| IndexRead {
        repo_id: 1,
        commit: "0".repeat(40),
        index: Index {
            blocked,
            ..Index::default()
        },
        statements: Vec::new(),
    };
    *a.online.1.lock().unwrap() = Some(fresh(Vec::new()));
    a.answer(&[true]);
    let l = a.plugins_repair_stop_list().unwrap();
    assert!(!damaged(l));
    assert_eq!(a.package().state, "ready");
    assert_eq!(a.info().state, PluginStateInfo::Running);

    std::fs::write(&file, "damaged").unwrap();
    a.rt.host().refresh();
    *a.online.1.lock().unwrap() = Some(fresh(vec![BlockEntry {
        block: 7,
        plugin: IndexId::parse(ID).unwrap(),
        versions: VersionRange::All,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    }]));
    a.answer(&[true]);
    a.plugins_repair_stop_list().unwrap();
    assert_eq!(a.package().state, "blocked_by_starorg");
    assert_ne!(a.info().state, PluginStateInfo::Running);
    a.rt.shutdown();
}

/// Spec 22.9.5: what plugins save stays on this PC. The report has the id, the size and the
/// state; a settings backup reads the game's folders and nothing of the app's.
#[test]
fn plugin_data_is_in_no_backup_or_report() {
    let ask = |t: &str| t.replace("[capabilities]", "[capabilities]\ndata = \"100MiB\"");
    let stub: &'static str = ask(TEST_SLOTS[0].stub).leak();
    let slots: &'static [SlotDef] = vec![slot(ID, stub, TEST_SLOTS[0].keys)].leak();
    let dir = tempfile::tempdir().unwrap();
    let a = app(slots, dir.path());
    let one = pack("1.0.0", "data = \"100MiB\"", "waiting");
    list(dir.path(), &[("1.0.0", &one)], &[]);
    let review = a.review(&one);
    a.plugin_install(PluginInstallRequest {
        ticket: review.ticket,
        log: None,
    })
    .unwrap();
    let id = PluginId::parse(ID).unwrap();
    starorg_plugin_host::saved::start_empty(dir.path(), &id).unwrap();
    let folder = dir.path().join("plugins/data").join(ID);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(starorg_plugin_host::saved::DATA_FILE);
    std::fs::write(&file, MARKER).unwrap();
    let saved = a.package().installed.unwrap().data.unwrap();
    assert_eq!(saved.state, PluginDataState::Damaged);
    assert_eq!((saved.limit, saved.asked), (50 << 20, 100 << 20));
    let all = a.package().installed.unwrap().saved_bytes;
    assert_eq!(all, MARKER.len() as u64);

    let report = crate::plugins::diagnostics_section(a.rt.host())
        + &crate::plugins::packages_section(a.rt.host(), a.rt.packages());
    assert!(!report.contains(MARKER));
    let line = format!("{ID}: ready; data {} bytes, damaged\n", MARKER.len());
    assert!(report.contains(&line), "{report}");
    assert!(!report.contains(dir.path().to_str().unwrap()));

    // The app's folder beside a game folder, and even inside it.
    use crate::settings_backup::{ChannelDir, files, sets};
    let channel = dir.path().join("LIVE");
    std::fs::create_dir_all(channel.join("user/client/0")).unwrap();
    std::fs::write(channel.join("USER.cfg"), "made up\n").unwrap();
    std::fs::create_dir_all(channel.join("plugins/data").join(ID)).unwrap();
    std::fs::write(channel.join("plugins/data").join(ID).join("x"), MARKER).unwrap();
    let sets = sets(&[ChannelDir {
        name: "LIVE".into(),
        dir: channel,
    }]);
    let mut names = Vec::new();
    for set in sets {
        let read = files::read(&set, files::Patience(Duration::ZERO));
        names.extend(read.files.iter().map(|f| f.path.clone()));
        for f in read.files {
            assert!(!f.path.contains("plugins"), "{}", f.path);
            assert!(!String::from_utf8_lossy(&f.bytes).contains(MARKER));
        }
    }
    assert_eq!(names, ["USER.cfg"]);
    // Its own command: the database goes, the plugin stays, and only then an empty one is new.
    let mine = PluginIdRequest { id: ID.into() };
    a.plugin_delete_data(mine).unwrap();
    let saved = a.package().installed.unwrap().data.unwrap();
    assert_eq!((saved.state, saved.used), (PluginDataState::New, 0));
    assert_eq!(a.package().installed.unwrap().saved_bytes, 0);
    let set = |bytes| {
        let req = PluginDataLimitRequest {
            id: ID.into(),
            bytes,
        };
        a.plugin_set_data_limit(req).unwrap();
        a.package().installed.unwrap().data.unwrap().limit
    };
    // Never above the slot's.
    assert_eq!((set(80 << 20), set(u64::MAX)), (80 << 20, 100 << 20));
    a.rt.shutdown();
}

// --- Cockpit content and live values -----------------------------------------------------------

const PANEL: &str = "content/panels/desk.json";

/// A slot whose row allows `caps`, and a package of it that asks for the same.
fn with_caps(caps: &str) -> &'static [SlotDef] {
    let stub = include_str!("test-slot.toml")
        .replace("storage = \"64KiB\"\nnet = [\"api.example.org\"]", caps);
    vec![slot(ID, stub.leak(), TEST_SLOTS[0].keys)].leak()
}

/// Named "Made up by the package": never a word the window shows.
fn made(version: &str, caps: &str, wasm: Option<&[u8]>, files: &[(&str, &[u8])]) -> Vec<u8> {
    let manifest = include_str!("test-slot.toml")
        .replace("0.0.0", version)
        .replace(
            "name = \"Sandbox test\"",
            "name = \"Made up by the package\"",
        )
        .replace("storage = \"64KiB\"\nnet = [\"api.example.org\"]", caps);
    let mut all: Vec<(&str, &[u8])> = vec![
        ("plugin.toml", manifest.as_bytes()),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ];
    all.extend(wasm.map(|w| ("plugin.wasm", w)));
    all.extend_from_slice(files);
    zip_of(&all)
}

impl App {
    fn install(&self, package: &[u8]) {
        let review = self.review(package);
        let (ticket, log) = (review.ticket, None);
        self.plugin_install(PluginInstallRequest { ticket, log })
            .unwrap();
    }
    fn switch(&self, on: bool) {
        self.rt.host().set_enabled(ID, on, true);
        self.rt.host().sync();
    }
    fn documents(&self, kind: PackKind) -> Vec<PackDocument> {
        self.plugins_packages().unwrap().documents(kind)
    }
}

const CONTENT: &str = "content = [\"looks\", \"panels\"]";

#[test]
fn content_name_is_the_stubs() {
    let dir = tempfile::tempdir().unwrap();
    let a = app(with_caps(CONTENT), dir.path());
    let text = br#"{"kind":"panel","made":"up"}"#;
    let files: &[(&str, &[u8])] = &[("content/looks/night.json", b"{}"), (PANEL, text)];
    let one = made("1.0.0", CONTENT, None, files);
    list(dir.path(), &[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    let docs = a.documents(PackKind::Panel);
    let [d] = docs.as_slice() else {
        panic!("{docs:?}")
    };
    assert_eq!(
        (d.pack.as_str(), d.pack_name.as_str()),
        (ID, "Sandbox test")
    );
    assert_eq!((d.name.as_str(), d.plugin, d.local), ("desk", true, false));
    // As it is in the package: reading it is the designer's, as for an import.
    assert_eq!(d.text.as_bytes(), text);
    assert_eq!(a.documents(PackKind::Look).len(), 1);
    for kind in [PackKind::Mfd, PackKind::Sounds, PackKind::Overlay] {
        assert!(a.documents(kind).is_empty());
    }
    assert!(!format!("{docs:?}").contains("Made up by"));
    a.rt.shutdown();
}

/// An official slot's overlay templates come the same way, and only where its ceiling has them.
#[test]
fn overlay_templates_of_an_official_plugin() {
    let caps = "content = [\"overlays\"]";
    let dir = tempfile::tempdir().unwrap();
    let a = app(with_caps(caps), dir.path());
    let one = made(
        "1.0.0",
        caps,
        None,
        &[("content/overlays/strip.json", b"{\"o\":1}")],
    );
    list(dir.path(), &[("1.0.0", &one)], &[]);
    a.install(&one);
    assert!(a.documents(PackKind::Overlay).is_empty(), "off");
    a.switch(true);
    let docs = a.documents(PackKind::Overlay);
    assert_eq!(docs.len(), 1);
    assert_eq!(
        (docs[0].kind, docs[0].plugin, docs[0].text.as_str()),
        (PackKind::Overlay, true, "{\"o\":1}")
    );
    a.switch(false);
    assert!(a.documents(PackKind::Overlay).is_empty(), "off again");
    a.rt.shutdown();
}

/// The same after an update and a reinstall; another plugin's, kind's or file's is another.
#[test]
fn content_ids_are_stable_and_never_taken() {
    let dir = tempfile::tempdir().unwrap();
    let a = app(with_caps(CONTENT), dir.path());
    let files: &[(&str, &[u8])] = &[("content/looks/desk.json", b"{}"), (PANEL, b"{}")];
    let changed: &[(&str, &[u8])] = &[
        ("content/looks/desk.json", b"{\"a\":1}"),
        ("content/panels/added.json", b"{}"),
        (PANEL, b"{\"b\":2}"),
    ];
    let (one, two) = (
        made("1.0.0", CONTENT, None, files),
        made("1.0.1", CONTENT, None, changed),
    );
    list(dir.path(), &[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    let id = |kind| {
        let docs = a.documents(kind);
        let d = docs.iter().find(|d| d.name == "desk").unwrap();
        (d.id.clone(), d.text.clone())
    };
    let first = id(PackKind::Panel);
    assert_eq!(first.0.len(), 16);
    assert!(first.0.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(first.0, id(PackKind::Look).0, "each kind has its own");
    list(dir.path(), &[("1.0.0", &one), ("1.0.1", &two)], &[]);
    a.install(&two);
    a.rt.host().sync();
    let second = id(PackKind::Panel);
    assert_eq!(second.0, first.0);
    assert_ne!(second.1, first.1);
    a.plugin_uninstall(PluginUninstallRequest {
        id: ID.into(),
        saved: PluginSavedAnswer::Delete,
    })
    .unwrap();
    assert!(a.documents(PackKind::Panel).is_empty());
    a.install(&two);
    a.switch(true);
    assert_eq!(id(PackKind::Panel).0, first.0);

    use super::super::install::document_id;
    use starorg_plugin_api::ContentGrant::{Looks, Panels};
    assert_eq!(document_id(ID, Panels, "desk"), first.0);
    let others = [
        document_id(LIGHTS, Panels, "desk"),
        document_id(ID, Looks, "desk"),
        document_id(ID, Panels, "desk2"),
    ];
    assert!(others.iter().all(|o| *o != first.0));
    a.rt.shutdown();
}

/// Listed only while the plugin is installed, on, not blocked and whole; the windows are told
/// of each change once.
#[test]
fn content_follows_the_plugin_state() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let a = app(with_caps(CONTENT), data);
    let files: &[(&str, &[u8])] = &[("content/looks/night.json", b"{}"), (PANEL, b"{}")];
    let one = made("1.0.0", CONTENT, None, files);
    let shown = || a.documents(PackKind::Panel).len();
    let told = || a.plugins_packages().unwrap().documents_changed();
    assert_eq!((shown(), told()), (0, false), "not installed");
    list(data, &[("1.0.0", &one)], &[]);
    a.install(&one);
    assert_eq!((shown(), told()), (0, false), "installed, and off");
    a.switch(true);
    assert_eq!((shown(), told(), told()), (1, true, false), "on");
    a.switch(false);
    assert_eq!((shown(), told(), told()), (0, true, false), "off");
    a.switch(true);
    assert_eq!((shown(), told()), (1, true));

    // Held while it is changed.
    let id = PluginId::parse(ID).unwrap();
    a.store.packages().set_changing(&id, true);
    assert_eq!((shown(), told()), (0, true), "held");
    a.store.packages().set_changing(&id, false);
    assert_eq!((shown(), told()), (1, true));

    // Blocked by the official list.
    let block = BlockEntry {
        block: 7,
        plugin: IndexId::parse(ID).unwrap(),
        versions: VersionRange::All,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    };
    list(data, &[("1.0.0", &one)], &[block]);
    a.rt.host().refresh();
    a.rt.host().sync();
    assert_ne!(a.package().state, "ready");
    assert_eq!((shown(), told()), (0, true), "blocked");
    a.rt.shutdown();

    // A file that is not the installed one is not handed out.
    let dir = tempfile::tempdir().unwrap();
    let a = app(with_caps(CONTENT), dir.path());
    list(dir.path(), &[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    assert_eq!(a.documents(PackKind::Panel).len(), 1);
    let file = dir.path().join("plugins/packages").join(ID).join("1.0.0");
    std::fs::write(file.join(PANEL), b"{\"other\":1}").unwrap();
    assert!(a.documents(PackKind::Panel).is_empty());
    assert!(a.documents(PackKind::Look).is_empty(), "none of it");
    a.rt.shutdown();
}

/// From the package to the answer of this PC's windows, and nowhere near the signal bus.
#[test]
fn a_package_sets_its_live_values() {
    let caps = "values = 2\n[values.note]\nkind = \"text\"\n\
                [values.queue]\nkind = \"number\"\nunit = \"s\"\nmin = 0\nmax = 60";
    let dir = tempfile::tempdir().unwrap();
    let a = app(with_caps("values = 8"), dir.path());
    let packages = || a.plugins_packages().unwrap();
    let source = || packages().value_sources().remove(0);
    assert_eq!(source().name, "Sandbox test");
    assert_eq!((source().installed, source().values.len()), (false, 0));

    let say = format!(r#"[{{"t":"value_set","values":[{{"name":"note","v":"{MARKER}"}}]}}]"#);
    let wasm = guest("", &say, "", "(i64.const 0)");
    let one = made("1.0.0", caps, Some(&wasm), &[]);
    list(dir.path(), &[("1.0.0", &one)], &[]);
    a.install(&one);
    // Declared, and nobody runs.
    assert_eq!((source().installed, source().values.len()), (true, 2));
    assert_eq!(source().slug, "sandboxtest");
    let queue = PluginValueKind::Number {
        unit: "s".into(),
        min: 0.0,
        max: 60.0,
    };
    assert_eq!(source().values[1].kind, queue);
    assert!(packages().values().1.is_empty());

    let seq = a.bus.seq();
    a.switch(true);
    until("it is set", || {
        packages().values().1.get("plugin.sandboxtest.note") == Some(&MARKER.into())
    });
    let (revision, values) = packages().values();
    assert_eq!(values["plugin.sandboxtest.queue"], serde_json::Value::Null);
    assert_eq!(a.bus.seq(), seq, "nothing came on the bus");
    let host = a.rt.host();
    let told = format!("{:?}{:?}{:?}", host.list(), host.audit(), host.log_lines());
    assert!(!told.contains(MARKER));
    a.switch(false);
    assert!(packages().values().1.is_empty());
    assert!(packages().values().0 > revision);
    assert!(source().installed);
    a.rt.shutdown();
}
