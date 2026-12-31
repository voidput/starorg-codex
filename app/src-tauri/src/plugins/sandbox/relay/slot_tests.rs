//! The relay's row of the slot table through the plugin host: a package installed, switched on,
//! failed, blocked and removed, and what each means for the relay host. The module is
//! WebAssembly text; the packages are signed by nobody; no socket is opened.

use std::sync::atomic::AtomicBool;

use starorg_core::appdirs::AppDirs;
use starorg_core::config::{Config, RELAY_CONSENT};
use starorg_core::relay_plugin::{
    relay_plugin_prefs, relay_plugin_secrets, update_relay_plugin_prefs,
};
use starorg_plugin_api::{Plugin, PluginCtx, PluginError, Readiness, StopReason, SwitchOutcome};
use starorg_relay::{Group, Selection};

use super::super::super::relay::{failed, host_over, turn_on};
use super::*;
use crate::contract::Backend;
use crate::contract::app_switches::{self, AppSwitch};
use crate::contract::mock::MockBackend;
use crate::contract::relay::{RelaySettings, RelaySettingsRequest, RelayTokenRequest};
use crate::plugins::{RELAY_ID, TELEMETRY_ID, TELEMETRY_MANIFEST};
use crate::relay::RelayHost;
use crate::tokens::MemoryStore;

#[path = "real_tests.rs"]
mod real;
#[path = "row_tests.rs"]
mod row;

/// The relay's own row, with the public test key in place of the one it does not have yet.
static RELAY_SLOTS: &[SlotDef] = &[SlotDef {
    keys: TEST_SLOTS[0].keys,
    ..SANDBOX_SLOTS[0]
}];

struct Telemetry(AtomicBool);

impl Plugin for Telemetry {
    fn manifest(&self) -> &'static str {
        TELEMETRY_MANIFEST
    }
    fn enabled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.0.store(on, Ordering::SeqCst);
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }
    fn start(&self, _: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }
    fn stop(&self, _: StopReason) {}
}

struct RelayApp {
    app: App,
    relay: RelayHost,
    dirs: AppDirs,
    /// The link to it is weak.
    _backend: Arc<dyn Backend>,
    _dir: tempfile::TempDir,
}

fn relay_app() -> RelayApp {
    relay_app_with(RELAY_SLOTS, Arc::new(|_| Ok(())))
}

fn relay_app_with(slots: &'static [SlotDef], browser: crate::relay::Browser) -> RelayApp {
    let dir = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(dir.path());
    let relay = host_over(
        &dirs,
        dir.path().join("tokens"),
        Arc::new(MemoryStore::default()),
        browser,
        Arc::new(starorg_plugin_net::SystemResolver),
    );
    app_around(relay, slots, dir)
}

/// The slot, the plugin host and the backend around a relay host.
fn app_around(relay: RelayHost, slots: &'static [SlotDef], dir: tempfile::TempDir) -> RelayApp {
    let dirs = AppDirs::under(dir.path());
    let backend: Arc<dyn Backend> = Arc::new(MockBackend::default().with_relay_host(relay.clone()));
    let telemetry = Arc::new(Telemetry(AtomicBool::new(true)));
    let app = app_with(slots, &dirs.data, vec![telemetry]);
    app.rt.attach(Arc::downgrade(&backend));
    RelayApp {
        app,
        relay,
        dirs,
        _backend: backend,
        _dir: dir,
    }
}

/// A relay package whose plugin answers its start with `start` and runs `body` at every event.
fn relay_pack(version: &str, start: &str, body: &str) -> Vec<u8> {
    let manifest = RELAY_SLOTS[0].stub.replace("0.0.0", version);
    zip_of(&[
        ("plugin.toml", manifest.as_bytes()),
        ("plugin.wasm", &guest("", start, "", body)),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ])
}

const QUIET: &str = "(i64.const 0)";

impl RelayApp {
    fn row(&self) -> PluginInfo {
        let all = self.app.plugins_list().unwrap().plugins;
        all.into_iter().find(|p| p.id == RELAY_ID).unwrap()
    }
    fn list(&self, packages: &[(&str, &[u8])], blocks: &[BlockEntry]) {
        list_of(RELAY_ID, &self.dirs.data, packages, blocks);
        self.app.store.look(false);
    }
    fn install(&self, package: &[u8]) {
        // The system's own dialog: the plugin has a way out.
        self.app.answer(&[true]);
        let review = self.app.review(package);
        self.app
            .plugin_install(PluginInstallRequest {
                ticket: review.ticket,
                log: None,
            })
            .unwrap();
    }
    fn switch(&self, on: bool) {
        self.app
            .plugin_set_enabled(PluginSetRequest {
                id: RELAY_ID.into(),
                enabled: on,
                confirm: true,
            })
            .unwrap();
    }
    fn open(&self) {
        until("the gate opens", || self.relay.on());
        self.relay.join_starts();
    }
    /// Sharing and See my team on, with a sign-in and a password.
    fn share(&self) {
        let settings = RelaySettings {
            enabled: true,
            team: true,
            address: "wss://relay.example.org".into(),
            room: "alpha".into(),
            groups: Selection::none().with(Group::Ship),
            ..RelaySettings::default()
        };
        let password = Some("made-up-room-pass".into());
        self.relay
            .set_settings(RelaySettingsRequest { settings, password })
            .unwrap();
        let token = crate::relay::fake::TOKEN.into();
        self.relay.paste_token(RelayTokenRequest { token }).unwrap();
        assert_eq!(self.switches(), (true, true));
    }
    /// Sharing and See my team, as saved.
    fn switches(&self) -> (bool, bool) {
        let p = relay_plugin_prefs(&Config::load(&self.dirs).unwrap());
        assert!(!p.enabled || p.consent == RELAY_CONSENT);
        (p.enabled, p.team)
    }
    fn secrets(&self) -> usize {
        relay_plugin_secrets(&Config::load(&self.dirs).unwrap()).len()
    }
}

/// `update_block_and_uninstall_end_sharing` and `install_and_block_without_a_restart`, with the
/// relay host behind the slot. Live telemetry's stream is off here, so nothing connects.
#[test]
fn the_relay_follows_its_slot() {
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    let two = relay_pack("1.0.1", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    assert_eq!(a.row().package.unwrap().state, "not_installed");
    let refusal = a.relay.missing_plugin().unwrap();
    assert_eq!(refusal.reason, "needs_plugin");
    // The team parts of every window say the same, from the one answer they may ask for.
    use crate::contract::relay::HelpOff;
    let why = |a: &RelayApp| a.relay.team_for_window().unwrap().help.why_off;
    assert_eq!(why(&a), Some(HelpOff::NoPlugin));
    assert!(turn_on(&a.relay, a.app.rt.host()).is_err());

    // Installed: off. The switch opens the gate, and starts no sharing.
    a.install(&one);
    assert!(!a.row().enabled && !a.relay.on());
    assert_eq!(why(&a), Some(HelpOff::NotSharing));
    assert!(a.relay.missing_plugin().is_none());
    turn_on(&a.relay, a.app.rt.host()).unwrap();
    a.open();
    assert_eq!(a.switches(), (false, false));
    assert_eq!(a.row().state, PluginStateInfo::Running);
    a.share();
    // The row's line is the host's.
    assert!(a.row().activity.is_some());

    // Off: sharing with it; the rest stays.
    a.switch(false);
    assert!(!a.relay.on());
    assert_eq!((a.switches(), a.secrets()), ((false, true), 2));
    a.switch(true);
    a.open();
    a.share();

    // An update ends the consent, and the plugin runs again without it.
    a.list(&[("1.0.0", &one), ("1.0.1", &two)], &[]);
    a.install(&two);
    assert_eq!(a.switches(), (false, false));
    a.open();
    a.share();

    // A block.
    let block = BlockEntry {
        block: 7,
        plugin: IndexId::parse(RELAY_ID).unwrap(),
        versions: VersionRange::All,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    };
    a.list(&[("1.0.1", &two)], &[block]);
    until("the gate closes", || !a.relay.on());
    assert_eq!((a.switches(), a.secrets()), ((false, false), 2));
    let refusal = a.relay.missing_plugin().unwrap();
    assert_eq!(refusal.reason, "plugin_not_ready");

    // Removed: nothing that signs in stays.
    let gone = PluginUninstallRequest {
        id: RELAY_ID.into(),
        saved: PluginSavedAnswer::Delete,
    };
    a.app.plugin_uninstall(gone).unwrap();
    assert_eq!((a.switches(), a.secrets()), ((false, false), 0));
    assert!(!a.row().enabled);
    a.app.rt.shutdown();
}

/// The switch of a display while the plugin is off, held or gone: off stays off when the gate
/// opens again, with nothing to reconnect to, and the sign-in is kept.
#[test]
fn stop_sharing_works_behind_a_closed_gate() {
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.share();
    a.switch(false);
    until("the gate closes", || !a.relay.on());
    update_relay_plugin_prefs(&a.dirs, |p| {
        (p.enabled, p.consent) = (true, RELAY_CONSENT);
    })
    .unwrap();
    assert!(a.switches().0);
    // A display does not say "On" for it, and offers nothing that starts it.
    let relay = AppSwitch::Relay;
    let all = app_switches::read(a._backend.as_ref());
    let s = all.into_iter().find(|s| s.id == relay).unwrap();
    assert_eq!((s.on, s.phase, s.available), (Some(false), None, false));
    a.relay.stop_sharing().unwrap();
    assert_eq!((a.switches().0, a.secrets()), (false, 2));
    let saved = relay_plugin_prefs(&Config::load(&a.dirs).unwrap());
    assert!(!saved.resume.share);
    a.switch(true);
    a.open();
    assert!(!a.switches().0);
    a.app.rt.shutdown();
}

/// "Keep what it saved" is not for the sign-in and the room's password: they go either way, as the
/// dialog says.
#[test]
fn keeping_what_it_saved_keeps_no_sign_in() {
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.share();
    assert_eq!(a.secrets(), 2);
    let keep = PluginUninstallRequest {
        id: RELAY_ID.into(),
        saved: PluginSavedAnswer::Keep,
    };
    a.app.plugin_uninstall(keep).unwrap();
    assert_eq!((a.switches(), a.secrets()), ((false, false), 0));
    a.app.rt.shutdown();
}

/// An update whose end of the consent cannot be saved is not installed: the old version stays, and
/// neither this run nor the next hands its consent to the new one.
#[cfg(unix)]
#[test]
fn no_update_while_the_consent_cannot_be_ended() {
    use std::os::unix::fs::PermissionsExt;
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    let two = relay_pack("1.0.1", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.share();
    a.list(&[("1.0.0", &one), ("1.0.1", &two)], &[]);
    let mode =
        |m| std::fs::set_permissions(&a.dirs.config, std::fs::Permissions::from_mode(m)).unwrap();
    a.app.answer(&[true]);
    let review = a.app.review(&two);
    let install = |ticket| {
        a.app
            .plugin_install(PluginInstallRequest { ticket, log: None })
    };
    mode(0o555);
    let refused = install(review.ticket);
    mode(0o755);
    let why = refused.unwrap_err().message;
    assert!(why.contains("Nothing was installed"), "{why}");
    let version = |a: &RelayApp| a.row().package.unwrap().installed.unwrap().version;
    assert_eq!(version(&a), "1.0.0");
    assert!(!a.relay.is_running());
    a.install(&two);
    assert_eq!(version(&a), "1.0.1");
    assert_eq!(a.switches(), (false, false));
    a.app.rt.shutdown();
}

/// `three_overruns_fail_the_plugin`, the relay's part: the row says so, the gate is closed and
/// stays closed through later passes, and off and on starts it again.
#[test]
fn a_failed_plugin_closes_the_gate() {
    let a = relay_app();
    let bad = relay_pack(
        "1.0.0",
        r#"[{"t":"timer_set","slot":0,"after_ms":300}]"#,
        LOOP,
    );
    a.list(&[("1.0.0", &bad)], &[]);
    a.install(&bad);
    a.switch(true);
    a.open();
    until("it fails", || {
        matches!(a.row().state, PluginStateInfo::Failed { .. })
    });
    until("the gate closes", || !a.relay.on());
    a.app.rt.host().sync();
    a.app.rt.host().sync();
    a.relay.join_starts();
    assert!(!a.relay.on());
    assert!(a.relay.sign_in().is_err());
    assert_eq!(a.relay.team().team.count, 0);
    a.switch(false);
    a.switch(true);
    a.open();
    a.app.rt.shutdown();
}

/// Live telemetry off: the plugin waits for it, as the built-in relay does.
#[test]
fn it_needs_live_telemetry() {
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.app.rt.host().set_enabled(TELEMETRY_ID, false, true);
    a.app.rt.host().refresh();
    until("it waits", || {
        matches!(a.row().state, PluginStateInfo::Waiting { .. })
    });
    assert_eq!(a.relay.team().team.count, 0);
    assert!(!a.relay.is_running());
    a.app.rt.shutdown();
}

/// A file that is not the one the user installed takes the consent with it; another failure
/// only closes the gate.
#[test]
fn a_changed_file_ends_the_consent() {
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    a.switch(true);
    a.open();
    a.share();
    failed(&a.relay, &Failure::Work);
    assert!(!a.relay.on());
    assert_eq!(a.switches(), (true, true));
    failed(&a.relay, &super::super::super::packages::CHANGED_FILE);
    assert_eq!(a.switches(), (false, false));
    a.app.rt.shutdown();
}

/// The Microsoft Store build runs sandboxed plugins or none, by one constant; the relay host
/// is available in exactly the builds its slot is.
#[test]
fn the_store_build_follows_the_constant() {
    use super::super::super::{SANDBOX_IN_STORE, in_this_flavour};
    let a = relay_app();
    assert_eq!(
        in_this_flavour(),
        SANDBOX_IN_STORE || !cfg!(feature = "store")
    );
    assert_eq!(a.relay.available(), in_this_flavour());
    let unavailable = matches!(a.row().state, PluginStateInfo::Unavailable { .. });
    assert_eq!(unavailable, !in_this_flavour());
}

/// A package made on this PC, with no official list: only a build with `local-package` runs it,
/// and only with Developer tools on. A block counts there too.
#[test]
fn a_local_package_needs_its_own_build() {
    use super::super::super::packages::Packages;
    use starorg_plugin_host::sandbox::PackageState as S;
    let a = relay_app();
    let one = relay_pack("1.0.0", "[]", QUIET);
    a.list(&[("1.0.0", &one)], &[]);
    a.install(&one);
    let state = |developer: bool| {
        let data = Some(a.dirs.data.clone());
        let packages = Packages::new(data, Arc::new(move || developer), RELAY_SLOTS, None);
        packages.state(&PluginId::parse(RELAY_ID).unwrap())
    };
    assert_eq!((state(false), state(true)), (S::Ready, S::Ready));
    std::fs::remove_file(starorg_core::source::plugin_index::state_path(&a.dirs.data)).unwrap();
    let local = if cfg!(feature = "local-package") {
        S::Ready
    } else {
        S::ListTooOld
    };
    assert_eq!((state(false), state(true)), (S::ListTooOld, local));
    let block = BlockEntry {
        block: 7,
        plugin: IndexId::parse(RELAY_ID).unwrap(),
        versions: VersionRange::All,
        reason: ReasonCode::Security,
        date: "2026-12-29".into(),
    };
    a.list(&[], &[block]);
    assert_eq!(state(true), S::BlockedByStarorg(ReasonCode::Security));
    a.app.rt.shutdown();
}
