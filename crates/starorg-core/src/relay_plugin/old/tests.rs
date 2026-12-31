//! Made-up settings only.

use super::super::update_relay_plugin_prefs;
use super::*;
use crate::config::{RELAY_CONSENT, RelayLeaveAfter, RelayOnStart};

/// The launch decision of v2.1.0 (the same in v2.2.0), frozen: the reader of `[relay]`,
/// `sharing()`, `switched()`, `askable`, `restored` and both branches of `settle_launch`
/// (`crates/starorg-core/src/config.rs`, `app/src-tauri/src/relay/session.rs` at that tag). Do not
/// change it with today's code: it stands for apps that are installed already.
mod v2_1 {
    use toml::{Table, Value};

    #[derive(Clone, Default)]
    pub struct Prefs {
        pub plugin: bool,
        pub enabled: bool,
        pub consent: u32,
        pub team: bool,
        pub address: String,
        pub room: String,
        pub reconnect: bool,
        pub resume: (bool, bool),
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum Launch {
        Nothing,
        /// "Reconnect?" is on screen: (sharing, See my team).
        Asks(bool, bool),
        /// It joins by itself: (sharing, See my team).
        Joins(bool, bool),
    }

    pub fn read(file: &str) -> Prefs {
        let cfg: Table = toml::from_str(file).unwrap();
        let t = cfg.get("relay").and_then(Value::as_table);
        let get = |k: &str| t.and_then(|t| t.get(k));
        let on = |k: &str| get(k).and_then(Value::as_bool).unwrap_or(false);
        let text = |k: &str| {
            let s = get(k).and_then(Value::as_str);
            s.map(|s| s.trim().to_string()).unwrap_or_default()
        };
        let resume = get("resume").and_then(Value::as_array);
        let resumes = |k: &str| resume.is_some_and(|a| a.iter().any(|v| v.as_str() == Some(k)));
        Prefs {
            plugin: on("plugin"),
            enabled: on("enabled"),
            consent: get("consent")
                .and_then(Value::as_integer)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            team: on("team"),
            address: text("address"),
            room: text("room"),
            reconnect: get("on_start").and_then(Value::as_str) == Some("reconnect"),
            resume: (resumes("share"), resumes("team")),
        }
    }

    impl Prefs {
        pub fn sharing(&self) -> bool {
            self.enabled && self.consent >= 2
        }

        fn switched(self, on: bool) -> Self {
            Self {
                enabled: on,
                consent: if on { 2 } else { 0 },
                ..self
            }
        }

        /// The address parses (here: the ones of these tests) and the room is a room.
        fn askable(&self) -> bool {
            self.address.starts_with("https://") && !self.room.is_empty() && self.room.len() <= 32
        }

        fn restored(&self) -> Self {
            let (share, team) = self.resume;
            let mut next = if share {
                self.clone().switched(true)
            } else {
                self.clone()
            };
            next.team = self.team || team;
            next.resume = (false, false);
            next
        }
    }

    /// With the token and the password in the keyring, as a real user has them.
    pub fn launch(file: &str) -> Launch {
        let mut p = read(file);
        if !p.plugin {
            return Launch::Nothing;
        }
        // `load_prefs`: a switch without this version's consent reads as off.
        p.enabled = p.sharing();
        let on = (p.enabled, p.team);
        let any = |r: (bool, bool)| r.0 || r.1;
        if !p.reconnect {
            let resume = if any(on) { on } else { p.resume };
            return if any(resume) && p.askable() {
                Launch::Asks(resume.0, resume.1)
            } else {
                Launch::Nothing
            };
        }
        if any(p.resume) && p.askable() {
            p = p.restored();
        }
        if p.askable() && (p.sharing() || p.team) {
            Launch::Joins(p.sharing(), p.team)
        } else {
            Launch::Nothing
        }
    }
}
use v2_1::Launch;

struct Pc {
    _tmp: tempfile::TempDir,
    dirs: AppDirs,
}

impl Pc {
    fn new(relay: &str) -> Pc {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(tmp.path());
        let pc = Pc { _tmp: tmp, dirs };
        pc.write(relay);
        pc
    }

    /// As one of 2.0 to 2.2 leaves it.
    fn write(&self, relay: &str) {
        let file = self.dirs.config_toml();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let kept = self.cfg();
        let mut text = format!("installs = []\n\n[relay]\n{relay}");
        if let Some(t) = table(&kept) {
            let mut only = Table::new();
            only.insert("relay_plugin".into(), Value::Table(t.clone()));
            text.push_str(&format!("\n{}", toml::to_string(&only).unwrap()));
        }
        std::fs::write(file, text).unwrap();
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.dirs.config_toml()).unwrap()
    }

    fn cfg(&self) -> Config {
        Config::load(&self.dirs).unwrap()
    }

    fn settle(&self) -> bool {
        settle_old_relay(&self.dirs).unwrap()
    }

    fn plugin(&self) -> RelayPrefs {
        relay_plugin_prefs(&self.cfg())
    }
}

/// A 2.2 user who set everything up; `rest` is what was on.
fn set_up(rest: &str) -> String {
    format!(
        "plugin = true\naddress = \"https://relay.example\"\nroom = \"Blue\"\n\
         room_id = \"0123456789abcdef0123456789abcdef\"\nmember_name = \"Test Pilot\"\n\
         leave_after_min = 15\n{rest}\n[relay.groups]\nship = true\nlocation = true\n"
    )
}

#[test]
fn downgrade_never_rejoins() {
    let cases = [
        // The room was left by the game-closed clock: both switches are off already.
        (
            "on_start = \"reconnect\"\nresume = [\"share\"]",
            Launch::Joins(true, false),
        ),
        (
            "on_start = \"reconnect\"\nresume = [\"team\"]",
            Launch::Joins(false, true),
        ),
        ("resume = [\"share\", \"team\"]", Launch::Asks(true, true)),
        // Left on when the app closed.
        (
            "enabled = true\nconsent = 2\nteam = true",
            Launch::Asks(true, true),
        ),
        (
            "enabled = true\nconsent = 2\non_start = \"reconnect\"",
            Launch::Joins(true, false),
        ),
        (
            "team = true\non_start = \"reconnect\"",
            Launch::Joins(false, true),
        ),
    ];
    for (rest, before) in cases {
        let pc = Pc::new(&set_up(rest));
        // The control: the frozen copy does decide.
        assert_eq!(v2_1::launch(&pc.text()), before, "{rest}");
        assert!(pc.settle(), "{rest}");
        assert_eq!(v2_1::launch(&pc.text()), Launch::Nothing, "{rest}");

        // The user goes on in 2.3, with everything there on: still nothing for the old app.
        assert!(answer_import(&pc.dirs, true).unwrap());
        update_relay_plugin_prefs(&pc.dirs, |p| {
            *p = p.clone().switched(true);
            p.team = true;
            p.on_start = RelayOnStart::Reconnect;
            p.resume = RelayResume {
                share: true,
                team: true,
            };
        })
        .unwrap();
        assert!(pc.plugin().sharing());
        assert!(!v2_1::read(&pc.text()).sharing());
        assert_eq!(v2_1::launch(&pc.text()), Launch::Nothing, "{rest}");
    }
}

#[test]
fn settle_switches_off_and_keeps_the_rest() {
    let pc = Pc::new(&set_up(
        "enabled = true\nconsent = 2\non_start = \"reconnect\"",
    ));
    let before = relay_prefs(&pc.cfg());
    assert!(pc.settle());
    let after = relay_prefs(&pc.cfg());
    assert_eq!(
        after,
        RelayPrefs {
            enabled: false,
            consent: 0,
            was_on: true,
            ..before
        }
    );
    // Settled: a second look writes nothing.
    let text = pc.text();
    assert!(!pc.settle());
    assert_eq!(pc.text(), text);

    // See my team alone, or a room to come back to, was not sharing.
    for rest in ["team = true", "resume = [\"share\"]"] {
        let pc = Pc::new(&set_up(rest));
        assert!(pc.settle());
        assert!(!relay_prefs(&pc.cfg()).was_on, "{rest}");
    }
    // 1.x: on without the consent of 2.x.
    let pc = Pc::new("enabled = true\n");
    assert!(pc.settle());
    assert!(relay_prefs(&pc.cfg()).was_on && !relay_prefs(&pc.cfg()).enabled);
}

#[test]
fn settle_writes_nothing_without_a_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(tmp.path());
    assert!(!settle_old_relay(&dirs).unwrap());
    assert!(!dirs.config_toml().exists());
    for rest in [
        "",
        "on_start = \"reconnect\"",
        "was_on = true",
        "resume = []",
    ] {
        let pc = Pc::new(&set_up(rest));
        let text = pc.text();
        assert!(!pc.settle(), "{rest}");
        assert_eq!(pc.text(), text, "{rest}");
    }
}

#[test]
fn settle_runs_at_every_start() {
    let pc = Pc::new(&set_up("team = true"));
    assert!(pc.settle());
    note_seen(&pc.dirs).unwrap();
    // A trip back to 2.2, with sharing started there, after every question was answered.
    pc.write(&set_up(
        "enabled = true\nconsent = 2\non_start = \"reconnect\"\nresume = [\"team\"]",
    ));
    assert_eq!(v2_1::launch(&pc.text()), Launch::Joins(true, true));
    assert!(pc.settle());
    assert_eq!(v2_1::launch(&pc.text()), Launch::Nothing);
    assert!(table(&pc.cfg()).unwrap().contains_key(NOTE_SEEN));
}

/// A copy loaded before the settle, saved after it.
#[test]
fn a_stale_save_cannot_switch_sharing_back_on() {
    let pc = Pc::new(&set_up("enabled = true\nconsent = 2"));
    let stale = pc.cfg();
    assert!(pc.settle());
    answer_import(&pc.dirs, true).unwrap();
    stale.save(&pc.dirs).unwrap();
    assert!(!relay_prefs(&pc.cfg()).enabled);
    assert_eq!(pc.plugin().address, "https://relay.example");
}

#[test]
fn import_never_copies_resume() {
    // Not settled on purpose: the import itself must not carry any of it over.
    let pc = Pc::new(&set_up(
        "enabled = true\nconsent = 2\nteam = true\non_start = \"reconnect\"\n\
         resume = [\"share\", \"team\"]",
    ));
    let old = relay_prefs(&pc.cfg());
    assert!(old.sharing() && old.consent == RELAY_CONSENT);
    assert!(answer_import(&pc.dirs, true).unwrap());
    let new = pc.plugin();
    assert_eq!(
        new,
        RelayPrefs {
            address: "https://relay.example".into(),
            room: "Blue".into(),
            room_id: Some("0123456789abcdef0123456789abcdef".into()),
            member_name: Some("Test Pilot".into()),
            groups: old.groups,
            on_start: RelayOnStart::Reconnect,
            leave_after: RelayLeaveAfter::minutes(15),
            ..RelayPrefs::default()
        }
    );
    for key in ["consent", "sharing", "team", "resume"] {
        assert!(!table(&pc.cfg()).unwrap().contains_key(key), "{key}");
    }
}

#[test]
fn each_question_is_asked_once() {
    let asks = |pc: &Pc, installed| {
        let m = migration(&pc.cfg(), installed);
        (m.note, m.import)
    };
    // The note, then the import once the plugin is there.
    let pc = Pc::new(&set_up(""));
    assert_eq!(asks(&pc, false), (true, false));
    assert_eq!(asks(&pc, true), (false, true));
    note_seen(&pc.dirs).unwrap();
    assert_eq!(asks(&pc, false), (false, false));
    assert_eq!(asks(&pc, true), (false, true));
    // "Start fresh": nothing is taken, and nothing is asked again after a reinstall.
    assert!(answer_import(&pc.dirs, false).unwrap());
    assert_eq!(pc.plugin(), RelayPrefs::default());
    assert_eq!(
        (asks(&pc, true), asks(&pc, false)),
        ((false, false), (false, false))
    );
    assert!(!answer_import(&pc.dirs, true).unwrap());
    assert_eq!(pc.plugin(), RelayPrefs::default());

    // Settings of its own (a join link): never asked, nothing overwritten.
    let pc = Pc::new(&set_up(""));
    update_relay_plugin_prefs(&pc.dirs, |p| p.address = "https://other.example".into()).unwrap();
    assert_eq!(
        (asks(&pc, true), asks(&pc, false)),
        ((false, false), (false, false))
    );
    assert!(!answer_import(&pc.dirs, true).unwrap());
    assert_eq!(pc.plugin().address, "https://other.example");

    // The address forgotten with an uninstall is not offered back from the old table.
    forget_relay_plugin_address(&pc.dirs).unwrap();
    assert_eq!(pc.plugin().address, "");
    assert_eq!(
        (asks(&pc, true), asks(&pc, false)),
        ((false, false), (false, false))
    );
    assert_eq!(relay_prefs(&pc.cfg()).address, "https://relay.example");

    // Never set up: no address, no question.
    let pc = Pc::new("plugin = true\n");
    assert_eq!(
        (asks(&pc, true), asks(&pc, false)),
        ((false, false), (false, false))
    );
}

#[test]
fn a_saved_sign_in_is_offered_for_removal_while_a_table_is_there() {
    let pc = Pc::new(&set_up(""));
    assert!(migration(&pc.cfg(), false).saved);
    forget_old_room_id(&pc.dirs).unwrap();
    let old = relay_prefs(&pc.cfg());
    assert_eq!((old.room_id, old.room.as_str()), (None, "Blue"));
    set_old_left(&pc.dirs, true).unwrap();
    assert!(migration(&pc.cfg(), false).left);
    set_old_left(&pc.dirs, false).unwrap();
    assert!(!migration(&pc.cfg(), false).left);

    let pc = Pc::new("");
    assert!(!migration(&pc.cfg(), false).saved);
    super::super::note_relay_plugin_secret(&pc.dirs, "aa", true).unwrap();
    assert!(migration(&pc.cfg(), false).saved);
}
