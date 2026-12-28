//! Settings backup on the real backend over a synthetic fake install in a temp folder: off by
//! default and one key in `config.toml`; the first copy when it is turned on; list, compare,
//! restore, undo and delete over the contract; the copy Joystick slots may offer; and that no
//! file or controller name leaves the window. Made-up names and binds only.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::joysticks::*;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{
    DialogSlot, Dialogs, FileFilter, RealBackend, RealConfig, SourceFactory,
};
use starorg_codex_app::contract::settings_backup::*;
use starorg_codex_app::contract::types::{ChannelRef, ErrorCode};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::config::Config;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::fsutil;
use starorg_core::source::GameSource;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

const ID: &str = "tools.starorg.settingsbackup";
const LEFT: &str = "Example Grip Left  {00011D50-0000-0000-0000-504944564944}";
const RIGHT: &str = "Example Grip Right  {00021D50-0000-0000-0000-504944564944}";
const MAPS: &str = "user/client/0/Profiles/default/actionmaps.xml";
const FACE: &str = "user/client/0/customcharacters/Zzexample.chf";

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

/// Answers the folder dialog with this folder.
#[derive(Clone, Default)]
struct Pick(Arc<Mutex<Option<PathBuf>>>);
impl Dialogs for Pick {
    fn pick_folder(&self, _title: &str) -> Option<PathBuf> {
        self.0.lock().unwrap().clone()
    }
    fn pick_file(&self, _: &str, _: FileFilter) -> Option<PathBuf> {
        None
    }
    fn save_file(&self, _: &str, _: &str, _: FileFilter) -> Option<PathBuf> {
        None
    }
}

struct Fake {
    _t: tempfile::TempDir,
    base: PathBuf,
    game: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
    pick: Pick,
    /// The plugins hold it weakly.
    _shared: Arc<dyn Backend>,
}

fn put(at: &Path, text: &str) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

/// The controls file of an evening: `sticks` in their slots, 9 binds on slot 1, 5 on slot 2.
fn controls(sticks: &[&str]) -> String {
    let mut xml = String::from("<ActionMaps>\r\n <ActionProfiles profileName=\"default\">\r\n");
    for (i, s) in sticks.iter().enumerate() {
        xml += &format!(
            "  <options type=\"joystick\" instance=\"{}\" Product=\"{s}\"/>\r\n",
            i + 1
        );
    }
    xml += "  <actionmap name=\"example\">\r\n";
    for (slot, n) in [(1, 9), (2, 5)] {
        for i in 0..n {
            xml += &format!(
                "   <action name=\"v_{slot}_{i}\"><rebind input=\"js{slot}_button{i}\"/></action>\r\n"
            );
        }
    }
    xml + "  </actionmap>\r\n </ActionProfiles>\r\n</ActionMaps>\r\n"
}

fn fake() -> Fake {
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let game = base.join("games/StarCitizen");
    // Never LIVE: a game that runs on the machine of the tests would count for it.
    for (channel, branch) in [
        ("PTU", "sc-alpha-5.0.0-ptu"),
        ("EPTU", "sc-alpha-5.0.0-eptu"),
    ] {
        let d = game.join(channel);
        std::fs::create_dir_all(d.join("Data")).unwrap();
        std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
        put(
            &d.join("build_manifest.id"),
            &format!(
                r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}}}"#
            ),
        );
        put(&d.join("USER.cfg"), "r_Example = 1\r\n");
        put(&d.join(MAPS), &controls(&[LEFT, RIGHT]));
        put(&d.join(FACE), "made up");
        put(&d.join("user/client/0/combatrecordings/x.bin"), "x");
    }
    let dirs = AppDirs::under(&base.join("app"));
    let pick = Pick::default();
    let dialogs = DialogSlot::default();
    dialogs.set(pick.clone());
    let backend = Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(game.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs,
    }));
    let shared: Arc<dyn Backend> = backend.clone();
    backend.plugins_attach(Arc::downgrade(&shared));
    Fake {
        _t: t,
        base,
        game,
        dirs,
        backend,
        pick,
        _shared: shared,
    }
}

impl Fake {
    fn channel(&self, name: &str) -> ChannelRef {
        ChannelRef {
            install: self.backend.overview().unwrap().installs[0].id.clone(),
            channel: name.into(),
        }
    }

    fn switch(&self, id: &str, on: bool) {
        let r = self
            .backend
            .plugin_set_enabled(PluginSetRequest {
                id: id.into(),
                enabled: on,
                confirm: false,
            })
            .unwrap();
        assert_eq!(r.outcome, PluginSetOutcome::Done);
    }

    /// Turned on, with the first copies there.
    fn on(&self) {
        self.switch(ID, true);
        let end = Instant::now() + Duration::from_secs(30);
        while ["PTU", "EPTU"].iter().any(|c| self.list(c).sets.is_empty()) {
            assert!(Instant::now() < end, "no first copy");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn list(&self, channel: &str) -> SettingsBackupList {
        self.backend
            .settings_backup_list(SettingsBackupRequest {
                channel: self.channel(channel),
            })
            .unwrap()
    }

    fn newest(&self, channel: &str) -> SettingsCopyRef {
        let l = self.list(channel);
        SettingsCopyRef {
            channel: self.channel(channel),
            set: l.sets[0].key.clone(),
            copy: l.sets[0].copies[0].id.clone(),
        }
    }

    fn now(&self, channel: &str) -> SettingsBackupMade {
        self.backend
            .settings_backup_now(SettingsBackupNowRequest {
                channel: Some(self.channel(channel)),
            })
            .unwrap()
    }

    fn restore(&self, from: &SettingsCopyRef, into: Option<&str>) -> SettingsRestored {
        let shown = self
            .backend
            .settings_backup_compare(SettingsCompareRequest {
                from: from.clone(),
                into: into.map(String::from),
            })
            .unwrap();
        self.backend
            .settings_backup_restore(SettingsRestoreRequest {
                from: from.clone(),
                into: into.map(String::from),
                files: None,
                stamp: shown.stamp,
            })
            .unwrap()
    }
}

#[test]
fn off_by_default_and_the_first_copy_comes_when_it_is_turned_on() {
    let f = fake();
    let l = f.backend.plugins_list().unwrap();
    let row = l.plugins.iter().find(|p| p.id == ID).unwrap();
    assert!(!row.enabled && row.grants.is_empty());
    let e = f
        .backend
        .settings_backup_list(SettingsBackupRequest {
            channel: f.channel("PTU"),
        })
        .unwrap_err();
    assert_eq!(e.message, "Settings backup is off.");
    assert!(!f.dirs.data.join("backups").exists(), "nothing before");

    f.on();
    let cfg = || std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(cfg().contains("settings_backup = true"), "{}", cfg());
    let v = f.list("PTU");
    assert_eq!(v.sets.len(), 1);
    assert_eq!(v.others, ["EPTU"]);
    let c = &v.sets[0].copies[0];
    assert_eq!((c.reason, c.files), (SettingsCopyReason::App, 3));
    assert_eq!(
        c.build.as_ref().and_then(|b| b.game_version.as_deref()),
        Some("5.0.0")
    );
    let o = f.backend.settings_backup_overview().unwrap();
    assert_eq!(o.newest.len(), 2);
    assert!(o.bytes > 0 && o.folder.is_none());

    f.switch(ID, false);
    assert!(!cfg().contains("settings_backup"));
    assert!(f.dirs.data.join("backups/settings").exists(), "copies stay");
}

/// An install with nothing to copy is never registered by a copy run, neither the one the plugin
/// takes when it starts nor Back up now: no id in config.toml for a game the player did not set
/// up. Once there is something, the install gets its id with the copy.
///
/// The switch is set on the backend and the plugin's start copy is called here, in order: a
/// plugin started through the Plugins list takes that copy on its own thread, and when it came
/// after `USER.cfg` was put back it made the copy this test counts (CI: made 0, same 1, the copy's
/// reason App). Nothing here may ask the plugin host for a pass (`plugins_list`): it would start
/// the plugin now that the switch is on.
#[test]
fn a_copy_run_registers_no_install_with_nothing_to_copy() {
    let f = fake();
    for ch in ["PTU", "EPTU"] {
        std::fs::remove_file(f.game.join(ch).join("USER.cfg")).unwrap();
        std::fs::remove_dir_all(f.game.join(ch).join("user")).unwrap();
    }
    f.backend.settings_backup_set_switch(true).unwrap();
    // config.toml as the app reads it; paths compared as the app stores them (on Windows
    // without the `\\?\` prefix, which `std::fs::canonicalize` adds).
    let installs = || Config::load(&f.dirs).unwrap().installs;
    let game = fsutil::canonicalize(&f.game).unwrap();
    let start = f
        .backend
        .settings_backup_auto(SettingsCopyReason::App, None, Some(u64::MAX))
        .unwrap();
    let now = f
        .backend
        .settings_backup_now(SettingsBackupNowRequest { channel: None })
        .unwrap();
    for made in [start, now] {
        assert_eq!((made.made, made.same, made.failed), (0, 0, 0), "{made:?}");
    }
    assert!(installs().is_empty(), "{:?}", installs());

    put(&f.game.join("PTU/USER.cfg"), "r_Example = 1\r\n");
    let made = f
        .backend
        .settings_backup_now(SettingsBackupNowRequest { channel: None })
        .unwrap();
    assert_eq!((made.made, made.same, made.failed), (1, 0, 0), "{made:?}");
    let all = installs();
    assert!(
        all.len() == 1 && fsutil::canonicalize(&all[0].path).is_ok_and(|p| p == game),
        "{all:?}, game {game:?}"
    );
    assert_eq!(
        f.list("PTU").sets[0].copies[0].reason,
        SettingsCopyReason::Manual
    );
}

#[test]
fn restore_undo_another_channel_and_delete() {
    let f = fake();
    f.on();
    let first = f.newest("PTU");
    let maps = f.game.join("PTU").join(MAPS);
    let good = std::fs::read_to_string(&maps).unwrap();
    assert_eq!(f.now("PTU").same, 1);
    put(&maps, "changed");
    assert_eq!(f.now("PTU").made, 1);
    assert_eq!(f.list("PTU").sets[0].copies[0].changed, [MAPS]);

    let r = f.restore(&first, None);
    assert_eq!(r.written, [MAPS]);
    assert_eq!(std::fs::read_to_string(&maps).unwrap(), good);
    f.restore(&r.before.unwrap(), None);
    assert_eq!(std::fs::read_to_string(&maps).unwrap(), "changed");

    let r = f.restore(&f.newest("EPTU"), Some("PTU"));
    assert_eq!(r.into, "PTU");
    assert_eq!(std::fs::read_to_string(&maps).unwrap(), good);
    assert_eq!(r.before.unwrap().set, "PTU");

    let n = f.list("PTU").sets[0].copies.len();
    let left = f.backend.settings_backup_delete(first.clone()).unwrap();
    assert_eq!(left.sets[0].copies.len(), n - 1);
    let e = f.backend.settings_backup_delete(first.clone()).unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    // A request cannot name a folder that is no copy of this channel.
    for (set, copy) in [("..", "x"), ("EPTU", &first.copy[..]), ("PTU", "../EPTU")] {
        let e = f
            .backend
            .settings_backup_delete(SettingsCopyRef {
                set: set.into(),
                copy: copy.into(),
                ..first.clone()
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound, "{set} {copy}");
    }

    // Privacy: the report, with Activity's lines in it, names no character and no stick.
    let d = f.backend.export_diagnostics().unwrap().text;
    assert!(d.contains("put back actionmaps.xml"), "{d}");
    for s in ["Zzexample", "Example Grip", "504944564944"] {
        assert!(!d.contains(s), "{s}");
    }
}

/// A restored USER.cfg without our `g_language = english` line on a set-up channel: kept as
/// restored, and the result and Activity say enhanced text waits for the next apply. A channel
/// that is not set up, or a USER.cfg with the line, has nothing to say.
#[test]
fn a_restored_user_cfg_without_the_language_line_is_said() {
    let f = fake();
    f.on();
    let first = f.newest("PTU");
    let cfg = f.game.join("PTU/USER.cfg");
    put(&cfg, "r_Example = 2\r\ng_language = english\r\n");
    let r = f.restore(&first, None);
    assert_eq!(r.written, ["USER.cfg"]);
    assert_eq!(r.note, None, "not set up: not ours to speak of");

    let id = f.channel("PTU").install;
    let state = starorg_core::state::ChannelState {
        consent: true,
        ..Default::default()
    };
    state.save(&f.dirs.channel_dir(&id, "PTU")).unwrap();
    put(&cfg, "r_Example = 2\r\ng_language = english\r\n");
    let r = f.restore(&first, None);
    assert_eq!(
        std::fs::read_to_string(&cfg).unwrap(),
        "r_Example = 1\r\n",
        "never rewritten"
    );
    let note = r.note.expect("a note");
    assert!(
        note.contains("g_language = english") && note.contains("next apply"),
        "{note}"
    );
    let d = f.backend.export_diagnostics().unwrap().text;
    assert!(d.contains("does not load until the next apply"), "{d}");

    // The copy has the line: nothing to say.
    put(&cfg, "g_language = english\r\n");
    f.now("PTU");
    let with = f.newest("PTU");
    put(&cfg, "r_Example = 3\r\n");
    assert_eq!(f.restore(&with, None).note, None);
}

#[test]
fn also_copies_to_the_picked_folder() {
    let f = fake();
    f.on();
    let sync = f.base.join("Sync");
    std::fs::create_dir_all(&sync).unwrap();
    // Not into the game or any of the app's own folders (the cache is pruned without asking).
    for d in [&f.dirs.config, &f.dirs.cache] {
        std::fs::create_dir_all(d.join("inner")).unwrap();
    }
    for bad in [
        f.game.join("PTU"),
        f.dirs.data.clone(),
        f.dirs.config.join("inner"),
        f.dirs.cache.join("inner"),
        f.dirs.cache.clone(),
    ] {
        *f.pick.0.lock().unwrap() = Some(bad.clone());
        let e = f.backend.settings_backup_pick_folder().unwrap_err();
        assert!(e.message.contains("app's own folders"), "{bad:?}: {e:?}");
    }
    *f.pick.0.lock().unwrap() = Some(sync.clone());
    let o = f.backend.settings_backup_pick_folder().unwrap();
    assert!(o.folder.is_some() && o.folder_there);
    f.now("PTU");
    let empty = || std::fs::read_dir(&sync).unwrap().next().is_none();
    assert!(empty(), "the option is off");
    f.backend
        .plugin_set_option(PluginOptionRequest {
            id: ID.into(),
            key: "copy_to_folder".into(),
            on: true,
            value: None,
        })
        .unwrap();
    assert!(!f.now("PTU").folder_failed);
    assert!(!empty());
    // The folder is gone: the app's own copy is still made, and the folder is not made again.
    std::fs::remove_dir_all(&sync).unwrap();
    put(&f.game.join("PTU").join(MAPS), "changed");
    let m = f.now("PTU");
    assert_eq!((m.made, m.folder_failed), (1, true));
    assert!(!sync.exists());
    let o = f.backend.settings_backup_overview().unwrap();
    assert!(o.folder.is_some() && !o.folder_there);
    assert!(
        f.backend
            .settings_backup_forget_folder()
            .unwrap()
            .folder
            .is_none()
    );
}

#[test]
fn joystick_slots_is_offered_only_a_copy_from_the_good_order_before_the_start() {
    let f = fake();
    let maps = f.game.join("PTU").join(MAPS);
    let session = |start: u64, sticks: &[&str]| {
        let at = |s: u64| starorg_core::fsutil::rfc3339(start + s).replace('Z', ".000Z");
        let mut log = format!("<{}> Log started on Fri Jan 15 08:00:00 2027\r\n", at(0));
        for (i, s) in sticks.iter().enumerate() {
            log += &format!("<{}> - Connected joystick{i}: {s}\r\n", at(4));
        }
        log += &format!("<{}> other\r\n", at(5));
        put(&f.game.join("PTU/Game.log"), &log);
        for (p, s) in [(maps.clone(), 60), (f.game.join("PTU/Game.log"), 1800)] {
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(start + s))
                .unwrap();
        }
    };
    let ask = || {
        f.backend.settings_backup_joysticks(SettingsBackupRequest {
            channel: f.channel("PTU"),
        })
    };
    let now = starorg_core::fsutil::unix_now();
    session(now - 86_400, &[LEFT, RIGHT]);
    f.on();
    assert_eq!(ask().unwrap_err().message, "Joystick slots is off.");
    f.switch("tools.starorg.joysticks", true);
    assert_eq!(ask().unwrap(), None, "no good order saved");
    let v = f
        .backend
        .joystick_slots(JoystickSlotsRequest {
            channel: f.channel("PTU"),
        })
        .unwrap();
    f.backend
        .joystick_slots_save(JoystickSaveRequest {
            channel: f.channel("PTU"),
            stamp: v.stamp,
        })
        .unwrap();
    // The copy is newer than the session it would have to be older than.
    assert_eq!(ask().unwrap(), None);

    // The next start has the sticks the other way round, and so has the newest copy.
    put(&maps, &controls(&[RIGHT, LEFT]));
    session(now + 3600, &[RIGHT, LEFT]);
    f.now("PTU");
    let c = ask().unwrap().unwrap();
    assert_eq!(c.file, MAPS);
    assert_ne!(c.from, f.newest("PTU"), "the newest has the wrong order");
    let r = f.restore(&c.from, None);
    assert_eq!(r.written, [MAPS]);
    assert_eq!(
        std::fs::read_to_string(&maps).unwrap(),
        controls(&[LEFT, RIGHT])
    );
}
