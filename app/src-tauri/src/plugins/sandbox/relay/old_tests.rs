//! What 2.0 to 2.2 left on a PC, and the plugin (docs/plans/specs/relay-plugin.md, section 6):
//! made-up settings and records in a folder of their own, a keyring stand-in, and no network.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use starorg_core::appdirs::AppDirs;
use starorg_core::config::{Config, relay_prefs};
use starorg_core::relay_plugin::{relay_plugin_prefs, relay_plugin_secrets};
use starorg_plugin_host::sandbox::PackageState;
use starorg_plugin_net::SystemResolver;

use super::host_over;
use crate::contract::relay::{RelayAddressNeed, RelaySettings, RelaySettingsRequest};
use crate::contract::relay_slot::RelaySlotAnswer as Answer;
use crate::plugins::RELAY_ID;
use crate::relay::RelayHost;
use crate::relay::fake::TOKEN;
use crate::tokens::{Keyring, KeyringOrFile, Slot, StandIn, TokenStore, plugin_secret};

const HERE: &str = "https://relay.example";
const ELSEWHERE: &str = "https://other.example";

/// Counts every look into the stand-in.
struct Watched(Arc<StandIn>, AtomicUsize);

impl Watched {
    fn count(&self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

impl Keyring for Watched {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        self.count();
        self.0.get(slot)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        self.count();
        self.0.set(slot, secret)
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        self.count();
        self.0.delete(slot)
    }
    fn absent(&self, err: &keyring::Error) -> bool {
        self.0.absent(err)
    }
}

struct Pc {
    dir: tempfile::TempDir,
    keyring: Arc<Watched>,
}

impl Pc {
    /// A 2.2 user who set the relay up; `rest` is what was on. `refuse`: a keyring that holds its
    /// entries and refuses their delete.
    fn new(rest: &str, refuse: bool) -> Pc {
        let pc = Pc {
            dir: tempfile::tempdir().unwrap(),
            keyring: Arc::new(Watched(StandIn::new(true, refuse), AtomicUsize::new(0))),
        };
        let file = pc.dirs().config_toml();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = format!(
            "installs = []\n\n[relay]\nplugin = true\naddress = \"{HERE}\"\nroom = \"Blue\"\n\
             room_id = \"0123456789abcdef0123456789abcdef\"\n{rest}\n[relay.groups]\nship = true\n"
        );
        std::fs::write(file, text).unwrap();
        pc
    }

    fn dirs(&self) -> AppDirs {
        AppDirs::under(self.dir.path())
    }

    fn token_dir(&self) -> PathBuf {
        self.dir.path().join("tokens")
    }

    fn store(&self) -> KeyringOrFile {
        KeyringOrFile::with_keyring(self.token_dir(), self.keyring.clone())
    }

    /// The token and the password as 2.2 keeps them, for the relays named.
    fn signed_in(&self, token_of: &str, door_of: &str) {
        let token = json!({"origin": token_of, "token": TOKEN}).to_string();
        self.store().set(Slot::RelayToken, &token).unwrap();
        let door =
            json!({"origin": door_of, "room": "Blue", "kind": "password", "value": "made-up"});
        let door = door.to_string();
        self.store().set(Slot::RelayDoor, &door).unwrap();
        self.keyring.1.store(0, Ordering::SeqCst);
    }

    fn looks(&self) -> usize {
        self.keyring.1.load(Ordering::SeqCst)
    }

    /// A start of the app; the slot says what its package is.
    fn start(&self, package: PackageState) -> RelayHost {
        let browser: crate::relay::Browser = Arc::new(|_| panic!("nothing opens a browser"));
        let host = host_over(
            &self.dirs(),
            self.token_dir(),
            Arc::new(self.store()),
            browser,
            Arc::new(SystemResolver),
        );
        host.set_gate(package, false);
        host
    }

    fn cfg(&self) -> Config {
        Config::load(&self.dirs()).unwrap()
    }

    fn old(&self, slot: Slot) -> bool {
        self.store().get(slot).unwrap().is_some()
    }

    fn of_plugin(&self, parts: &[&str]) -> bool {
        self.old(Slot::PluginSecret(plugin_secret(parts)))
    }

    fn marks(&self, name: &str) -> [Option<String>; 2] {
        let at = [self.dirs().data.join(name), self.token_dir().join(name)];
        at.map(|p| std::fs::read_to_string(p).ok())
    }

    fn mark_old(&self, text: &str) {
        let at = self.dirs().data.join("relay-signed-out.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
}

fn warned(host: &RelayHost, what: &str) -> bool {
    host.take_log().iter().any(|(_, l)| l.contains(what))
}

#[test]
fn a_start_settles_the_old_table_and_opens_no_keyring() {
    let pc = Pc::new(
        "enabled = true\nconsent = 2\nteam = true\nresume = [\"share\"]\non_start = \"reconnect\"",
        false,
    );
    pc.signed_in(HERE, HERE);
    for _ in 0..2 {
        let host = pc.start(PackageState::NotInstalled);
        host.join_starts();
        let old = relay_prefs(&pc.cfg());
        assert!(!old.enabled && !old.team && old.consent == 0 && !old.resume.any() && old.was_on);
        assert_eq!(relay_plugin_prefs(&pc.cfg()), Default::default());
        // The note, and no question about an import before there is a plugin.
        let s = host.slot_facts();
        assert!(s.slot && s.note && s.saved_sign_in && s.import.is_none() && !s.left_in_keyring);
        assert!(!host.on());
        host.shutdown();
    }
    let host = pc.start(PackageState::NotInstalled);
    assert!(!host.slot_answer(Answer::NoteSeen).unwrap().note);
    assert!(!pc.start(PackageState::NotInstalled).slot_facts().note);
    assert!(host.slot_answer(Answer::UseSaved).is_err());
    assert_eq!(pc.looks(), 0);
    assert!(pc.old(Slot::RelayToken) && pc.old(Slot::RelayDoor));
}

/// Neither question while nobody can tell what the package is, or while it may not run.
#[test]
fn a_blocked_plugin_asks_nothing() {
    let pc = Pc::new("", false);
    let blocked =
        PackageState::BlockedByStarorg(starorg_core::source::plugin_index::ReasonCode::Security);
    let s = pc.start(blocked).slot_facts();
    assert!(!s.note && s.import.is_none() && s.saved_sign_in);
}

#[test]
fn the_import_takes_settings_and_sign_in_over_and_starts_nothing() {
    let pc = Pc::new("enabled = true\nconsent = 2\nteam = true", false);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::Ready);
    let s = host.slot_facts();
    let import = s.import.unwrap();
    assert_eq!(
        (import.relay.as_str(), import.room.as_str()),
        ("relay.example", "Blue")
    );
    assert!(!s.note);
    assert_eq!(pc.looks(), 0);

    let s = host.slot_answer(Answer::UseSaved).unwrap();
    assert!(s.import.is_none() && !s.note && !s.left_in_keyring);
    let p = relay_plugin_prefs(&pc.cfg());
    assert_eq!((p.address.as_str(), p.room.as_str()), (HERE, "Blue"));
    assert!(p.groups.ship && !p.enabled && !p.team && p.consent == 0 && !p.resume.any());
    assert!(!host.on());
    assert!(pc.of_plugin(&[RELAY_ID, "token", HERE]));
    assert!(pc.of_plugin(&[RELAY_ID, "door", HERE, "Blue"]));
    assert_eq!(relay_plugin_secrets(&pc.cfg()).len(), 2);
    assert!(!pc.old(Slot::RelayToken) && !pc.old(Slot::RelayDoor));
    // The old settings stay for 2.2; no mark was needed.
    assert_eq!(relay_prefs(&pc.cfg()).address, HERE);
    assert_eq!(pc.marks("relay-signed-out.json"), [None, None]);

    // The plugin switched on: signed in, and nothing is on.
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    let st = host.settled_status();
    assert!(st.sign_in.signed_in && st.door.is_some());
    assert!(!st.settings.enabled && !st.settings.team && st.ask.is_none() && !st.was_on);

    // Once: another answer changes nothing, and a later start does not ask.
    assert!(host.slot_answer(Answer::UseSaved).is_err());
    assert!(pc.start(PackageState::Ready).slot_facts().import.is_none());
    host.shutdown();
}

/// Each secret goes where its own record says, not where `[relay]` points.
#[test]
fn import_token_of_another_relay() {
    let pc = Pc::new("", false);
    pc.signed_in(ELSEWHERE, HERE);
    let host = pc.start(PackageState::Ready);
    host.slot_answer(Answer::UseSaved).unwrap();
    assert!(pc.of_plugin(&[RELAY_ID, "token", ELSEWHERE]));
    assert!(!pc.of_plugin(&[RELAY_ID, "token", HERE]));
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    assert!(!host.settled_status().sign_in.signed_in);
    host.shutdown();
}

#[test]
fn a_relay_signed_out_of_is_not_imported() {
    let other = json!({"signed_out": [ELSEWHERE]}).to_string();
    let this = json!({"signed_out": [HERE]}).to_string();
    let every = json!({"signed_out": ["*"]}).to_string();
    let let_in = json!({"signed_out": ["*", format!("!{HERE}")]}).to_string();
    for (marks, taken) in [
        (other.as_str(), true),
        (let_in.as_str(), true),
        (this.as_str(), false),
        (every.as_str(), false),
        // Marks nobody can read.
        ("{ not json", false),
    ] {
        let pc = Pc::new("", false);
        pc.signed_in(HERE, HERE);
        pc.mark_old(marks);
        let host = pc.start(PackageState::Ready);
        host.slot_answer(Answer::UseSaved).unwrap();
        assert_eq!(pc.of_plugin(&[RELAY_ID, "token", HERE]), taken, "{marks}");
        assert_eq!(
            pc.of_plugin(&[RELAY_ID, "door", HERE, "Blue"]),
            taken,
            "{marks}"
        );
        // The settings are no secret; the old entries go either way.
        assert_eq!(relay_plugin_prefs(&pc.cfg()).address, HERE);
        assert!(!pc.old(Slot::RelayToken) && !pc.old(Slot::RelayDoor));
    }
}

#[test]
fn a_record_that_does_not_read_is_not_imported() {
    let pc = Pc::new("", false);
    pc.store().set(Slot::RelayToken, "not a record").unwrap();
    let door = json!({"origin": HERE, "room": "Blue", "kind": "key", "value": "x"}).to_string();
    pc.store().set(Slot::RelayDoor, &door).unwrap();
    let host = pc.start(PackageState::Ready);
    host.slot_answer(Answer::UseSaved).unwrap();
    assert!(relay_plugin_secrets(&pc.cfg()).is_empty());
    assert!(!pc.old(Slot::RelayToken) && !pc.old(Slot::RelayDoor));
}

#[test]
fn import_delete_fails_marks_old() {
    let pc = Pc::new("", true);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::Ready);
    let s = host.slot_answer(Answer::UseSaved).unwrap();
    assert!(s.left_in_keyring && s.saved_sign_in && s.import.is_none());
    assert!(pc.old(Slot::RelayToken));
    let marks = pc.marks("relay-signed-out.json");
    assert!(marks[0].as_ref().unwrap().contains(HERE));
    assert!(warned(&host, "could not be removed from the keyring"));
    // The plugin's own copy counts all the same.
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    assert!(host.settled_status().sign_in.signed_in);
    host.shutdown();
}

#[test]
fn start_fresh_takes_nothing_and_touches_no_keyring() {
    let pc = Pc::new("", false);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::Ready);
    let s = host.slot_answer(Answer::StartFresh).unwrap();
    assert!(s.import.is_none() && s.saved_sign_in);
    assert_eq!(pc.looks(), 0);
    assert_eq!(relay_plugin_prefs(&pc.cfg()), Default::default());
    // Uninstalled and installed again: nothing is asked.
    for package in [PackageState::NotInstalled, PackageState::Ready] {
        let s = pc.start(package).slot_facts();
        assert!(!s.note && s.import.is_none());
    }
}

#[test]
fn remove_saved_sign_in_needs_no_plugin_and_marks_first() {
    let pc = Pc::new("", false);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::NotInstalled);
    let s = host.forget_saved().unwrap();
    assert!(!s.left_in_keyring && s.note);
    assert!(!pc.old(Slot::RelayToken) && !pc.old(Slot::RelayDoor));
    let old = relay_prefs(&pc.cfg());
    assert_eq!((old.address.as_str(), old.room_id), (HERE, None));
    // Kept, in both files, for a keyring that loses a delete.
    for name in ["relay-signed-out.json", "relay-plugin-signed-out.json"] {
        for text in pc.marks(name) {
            assert!(text.unwrap().contains("\"*\""), "{name}");
        }
    }

    // A keyring that refuses: said, and marked all the same.
    let pc = Pc::new("", true);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::NotInstalled);
    let e = host.forget_saved().unwrap_err();
    assert!(e.message.contains("marked as signed out"), "{}", e.message);
    assert!(pc.marks("relay-signed-out.json")[0].is_some());
    assert!(host.slot_facts().left_in_keyring);
    // The next install takes nothing of it.
    let host = pc.start(PackageState::Ready);
    host.slot_answer(Answer::UseSaved).unwrap();
    assert!(relay_plugin_secrets(&pc.cfg()).is_empty());
}

/// With the plugin on and sharing set up: everything it signs in with goes, and sharing ends.
#[test]
fn remove_saved_sign_in_ends_the_plugins_too() {
    let pc = Pc::new("", false);
    pc.signed_in(HERE, HERE);
    let host = pc.start(PackageState::Ready);
    host.slot_answer(Answer::UseSaved).unwrap();
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    let settings = RelaySettings {
        enabled: true,
        team: true,
        ..host.settled_status().settings
    };
    host.set_settings(RelaySettingsRequest {
        settings,
        password: None,
    })
    .unwrap();
    assert!(relay_plugin_prefs(&pc.cfg()).sharing());

    host.forget_saved().unwrap();
    let p = relay_plugin_prefs(&pc.cfg());
    assert!(!p.enabled && !p.team && !p.resume.any());
    assert!(relay_plugin_secrets(&pc.cfg()).is_empty());
    assert!(!pc.of_plugin(&[RELAY_ID, "token", HERE]));
    // The next pass of the plugin host.
    assert!(!host.on());
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    let st = host.settled_status();
    assert!(!st.sign_in.signed_in && st.door.is_none() && !st.settings.enabled);
    // A new sign-in counts again.
    let token = TOKEN.into();
    host.paste_token(crate::contract::relay::RelayTokenRequest { token })
        .unwrap();
    assert!(host.settled_status().sign_in.signed_in);
    host.shutdown();
}

#[test]
fn an_uninstall_may_forget_the_address() {
    let pc = Pc::new("", false);
    let host = pc.start(PackageState::Ready);
    host.slot_answer(Answer::UseSaved).unwrap();
    assert!(host.slot_answer(Answer::ForgetAddress).is_err());
    host.set_gate(PackageState::NotInstalled, false);
    let s = host.slot_answer(Answer::ForgetAddress).unwrap();
    assert!(!s.note && s.import.is_none());
    assert_eq!(relay_plugin_prefs(&pc.cfg()).address, "");
    assert_eq!(relay_prefs(&pc.cfg()).address, HERE);
}

/// `relay_check_address` and `relay_confirm_address`: by class, and for that address alone.
#[test]
fn a_relay_on_this_pc_or_network_needs_the_users_word() {
    let pc = Pc::new("", false);
    let host = pc.start(PackageState::Ready);
    host.set_gate(PackageState::Ready, true);
    host.join_starts();
    let save = |address: &str| {
        let settings = RelaySettings {
            address: address.into(),
            room: "Blue".into(),
            ..RelaySettings::default()
        };
        host.set_settings(RelaySettingsRequest {
            settings,
            password: None,
        })
        .unwrap();
        host.check_address().unwrap()
    };
    assert_eq!(host.check_address().unwrap(), RelayAddressNeed::default());
    let need = |n: &RelayAddressNeed| (n.private, n.loopback);
    let home = save("https://192.168.7.7:8443");
    assert_eq!(need(&home), (true, false));
    let here = save("http://127.0.0.1:8787");
    assert_eq!(need(&here), (false, true));
    // What was shown is not the address any more.
    assert!(host.allow_address(&home).is_err());
    assert_eq!(need(&host.check_address().unwrap()), (false, true));
    host.allow_address(&here).unwrap();
    assert_eq!(need(&host.check_address().unwrap()), (false, false));
    // Another one is asked about again.
    assert_eq!(need(&save("https://192.168.7.7:8443")), (true, false));
    host.shutdown();
}
