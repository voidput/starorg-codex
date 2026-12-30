//! Joystick slots on the real backend over a synthetic fake install: off by default and one key
//! in `config.toml`; reads the two files and never changes the game folder; the saved order is
//! per channel in the app's own data. Made-up sticks and binds only.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::joysticks::*;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::types::ChannelRef;
use starorg_codex_app::joysticks::order::{Block, Gap, State};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

const ID: &str = "tools.starorg.joysticks";
const LEFT: &str = "Example Grip Left  {00011D50-0000-0000-0000-504944564944}";
const RIGHT: &str = "Example Grip Right  {00021D50-0000-0000-0000-504944564944}";
/// 2027-01-15T08:00:00Z.
const START: u64 = 1_800_000_000;

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    game: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
    /// The plugins hold it weakly.
    _shared: Arc<dyn Backend>,
}

fn backend(game: &Path, dirs: &AppDirs) -> Arc<RealBackend> {
    Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(game.to_path_buf()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    }))
}

fn fake() -> Fake {
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let game = base.join("games/StarCitizen");
    for (channel, branch) in [
        ("PTU", "sc-alpha-5.0.0-ptu"),
        ("EPTU", "sc-alpha-5.0.0-eptu"),
    ] {
        let d = game.join(channel);
        std::fs::create_dir_all(d.join("Data")).unwrap();
        std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
        std::fs::write(
            d.join("build_manifest.id"),
            format!(
                r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}}}"#
            ),
        )
        .unwrap();
    }
    let dirs = AppDirs::under(&base.join("app"));
    let backend = backend(&game, &dirs);
    let shared: Arc<dyn Backend> = backend.clone();
    backend.plugins_attach(Arc::downgrade(&shared));
    Fake {
        _t: t,
        game,
        dirs,
        backend,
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

    fn switch(&self, on: bool) {
        let r = self
            .backend
            .plugin_set_enabled(PluginSetRequest {
                id: ID.into(),
                enabled: on,
                confirm: false,
            })
            .unwrap();
        assert_eq!(r.outcome, PluginSetOutcome::Done);
    }

    fn read(&self, channel: &str) -> JoystickSlots {
        self.backend
            .joystick_slots(JoystickSlotsRequest {
                channel: self.channel(channel),
            })
            .unwrap()
    }

    /// The game's two files: `sticks` in their slots, 9 binds on slot 1 and 5 on slot 2, the
    /// controls written a minute into the session.
    fn play(&self, channel: &str, sticks: &[&str]) {
        // As on a Wine prefix made by hand: another spelling than the game's own.
        let d = self
            .game
            .join(channel)
            .join("USER/Client/0/Profiles/Default");
        std::fs::create_dir_all(&d).unwrap();
        let mut xml = String::from("<ActionMaps>\r\n <ActionProfiles profileName=\"default\">\r\n");
        let mut log =
            String::from("<2027-01-15T08:00:00.000Z> Log started on Fri Jan 15 08:00:00 2027\r\n");
        for (i, s) in sticks.iter().enumerate() {
            xml += &format!(
                "  <options type=\"joystick\" instance=\"{}\" Product=\"{s}\"/>\r\n",
                i + 1
            );
            log += &format!("<2027-01-15T08:00:04.000Z> - Connected joystick{i}: {s}\r\n");
        }
        log += "<2027-01-15T08:00:05.000Z> other\r\n";
        xml += "  <actionmap name=\"example\">\r\n";
        for (slot, n) in [(1, 9), (2, 5)] {
            for i in 0..n {
                xml += &format!(
                    "   <action name=\"v_{slot}_{i}\"><rebind input=\"js{slot}_button{i}\"/></action>\r\n"
                );
            }
        }
        xml += "  </actionmap>\r\n </ActionProfiles>\r\n</ActionMaps>\r\n";
        let write = |p: PathBuf, text: String, at: u64| {
            std::fs::write(&p, text).unwrap();
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(at))
                .unwrap();
        };
        write(d.join("actionmaps.xml"), xml, START + 60);
        write(self.game.join(channel).join("Game.log"), log, START + 1800);
    }
}

type Tree = BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>;

fn tree(dir: &Path, out: &mut Tree) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let at = p.metadata().unwrap().modified().unwrap();
        if p.is_dir() {
            out.insert(p.clone(), (Vec::new(), at));
            tree(&p, out);
        } else {
            out.insert(p.clone(), (std::fs::read(&p).unwrap(), at));
        }
    }
}

fn holds(dir: &Path, text: &str) -> Vec<PathBuf> {
    let mut t = Tree::new();
    tree(dir, &mut t);
    t.into_iter()
        .filter(|(_, (b, _))| String::from_utf8_lossy(b).contains(text))
        .map(|(p, _)| p)
        .collect()
}

#[test]
fn off_by_default_and_its_switch_is_one_key() {
    let f = fake();
    let l = f.backend.plugins_list().unwrap();
    let row = l.plugins.iter().find(|p| p.id == ID).unwrap();
    assert!(!row.enabled && row.experimental && row.grants.is_empty());
    let e = f
        .backend
        .joystick_slots(JoystickSlotsRequest {
            channel: f.channel("PTU"),
        })
        .unwrap_err();
    assert_eq!(e.message, "Joystick slots is off.");
    f.switch(true);
    let cfg = || std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(
        cfg().contains("[experimental]\njoystick_slots = true"),
        "{}",
        cfg()
    );
    f.switch(false);
    assert!(!cfg().contains("joystick") && !cfg().contains("[experimental]"));
}

#[test]
fn reads_saves_per_channel_and_never_changes_the_game_folder() {
    let f = fake();
    f.switch(true);
    assert_eq!(f.read("PTU").gap, Some(Gap::NoControlsFile));
    f.play("PTU", &[LEFT, RIGHT]);
    f.play("EPTU", &[LEFT, RIGHT]);
    let snapshot = || {
        let mut t = Tree::new();
        tree(&f.game, &mut t);
        t
    };
    let before = snapshot();

    let v = f.read("PTU");
    assert_eq!(v.state, State::NoSavedOrder);
    assert_eq!(v.session_at.as_deref(), Some("2027-01-15T08:00:00Z"));
    assert_eq!(v.controls_at.as_deref(), Some("2027-01-15T08:01:00Z"));
    assert_eq!(
        v.rows.iter().map(|r| (r.slot, r.binds)).collect::<Vec<_>>(),
        [(1, Some(9)), (2, Some(5))]
    );
    assert_eq!(v.flight.len(), 6);
    let pitch = &v.flight[0].inputs;
    assert!(pitch.len() == 1 && pitch[0].input == "y" && pitch[0].game_default);
    let v = f
        .backend
        .joystick_slots_save(JoystickSaveRequest {
            channel: f.channel("PTU"),
            stamp: v.stamp,
        })
        .unwrap();
    assert_eq!(v.state, State::Matches);
    assert_eq!(f.read("PTU").state, State::Matches);
    assert_eq!(f.read("EPTU").state, State::NoSavedOrder, "per channel");
    assert!(snapshot() == before, "the game folder is as it was");

    // One file of the app's own has the names, and none has a bind.
    let app = f.game.parent().unwrap().parent().unwrap().join("app");
    let named = holds(&app, "Example Grip");
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].ends_with("PTU/joystick-slots.json"));
    assert!(holds(&app, "v_1_").is_empty() && holds(&app, "button").is_empty());

    // The sticks trade places; the game is closed, so no line yet.
    f.play("PTU", &[RIGHT, LEFT]);
    let v = f.read("PTU");
    assert_eq!((v.state, v.game_running), (State::Moved, false));
    assert_eq!(v.blocks, [Block::GameNotRunning]);
    assert!(v.commands.is_empty());

    // Nothing of it in the report or in Activity's log.
    let d = f.backend.export_diagnostics().unwrap().text;
    assert!(d.contains("tools.starorg.joysticks: running, switch on"));
    assert!(!d.contains("Example Grip") && !d.contains("504944564944"));

    // A saved order that does not read says so and does not count.
    std::fs::write(&named[0], b"{").unwrap();
    let v = f.read("PTU");
    assert_eq!((v.state, v.saved_unreadable), (State::NoSavedOrder, true));
}

#[test]
fn files_that_are_too_large_or_no_files_are_answered() {
    let f = fake();
    f.switch(true);
    f.play("PTU", &[LEFT, RIGHT]);
    let xml = f
        .game
        .join("PTU/USER/Client/0/Profiles/Default/actionmaps.xml");
    let mut big = std::fs::read(&xml).unwrap();
    big.extend(vec![b' '; 5 << 20]);
    std::fs::write(&xml, big).unwrap();
    assert_eq!(f.read("PTU").gap, Some(Gap::ControlsUnreadable));
    std::fs::remove_file(&xml).unwrap();
    std::fs::create_dir(&xml).unwrap();
    assert_eq!(f.read("PTU").gap, Some(Gap::NoControlsFile));
    std::fs::remove_file(f.game.join("PTU/Game.log")).unwrap();
    f.play("EPTU", &[LEFT]);
    std::fs::remove_file(f.game.join("EPTU/Game.log")).unwrap();
    assert_eq!(f.read("EPTU").gap, Some(Gap::NoSession));
}

/// Reads the LIVE channel of a real install (`STARORG_GAME_DIR`), writes nothing there, and
/// prints states and numbers only, never a stick's name.
#[test]
#[ignore = "needs a real install: STARORG_GAME_DIR"]
fn reads_a_real_install() {
    let game = PathBuf::from(std::env::var_os("STARORG_GAME_DIR").expect("STARORG_GAME_DIR"));
    let t = tempfile::tempdir().unwrap();
    let b = backend(&game, &AppDirs::under(t.path()));
    b.joysticks_set_switch(true).unwrap();
    let install = b.overview().unwrap().installs[0].id.clone();
    let v = b
        .joystick_slots(JoystickSlotsRequest {
            channel: ChannelRef {
                install,
                channel: "LIVE".into(),
            },
        })
        .unwrap();
    println!(
        "{:?} gap {:?} running {} agree {:?} can_save {} session {:?} controls {:?}",
        v.state, v.gap, v.game_running, v.agree, v.can_save, v.session_at, v.controls_at
    );
    for r in &v.rows {
        println!(
            "js{}: stick {}, {:?} binds",
            r.slot,
            r.now.is_some(),
            r.binds
        );
    }
    for r in &v.flight {
        println!("{:?}: {:?}", r.mv, r.inputs);
    }
    assert_eq!(v.gap, None);
}
