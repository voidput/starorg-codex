//! The Plugins list on the real backend (docs/plans/specs/v2-plugin-host.md, H10 and H11)
//! against a synthetic fake install: the host is built with the backend, its list follows the
//! switches where they were in 1.x, and `config.toml` is never rewritten by the host. No real
//! game, no CIG file; the channels and builds are made up.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::telemetry::*;
use starorg_codex_app::contract::types::{ChannelRef, McpToggle};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use std::path::PathBuf;
use std::sync::Arc;

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

#[allow(dead_code)]
struct Fake {
    _t: tempfile::TempDir,
    lib: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
}

fn fake() -> Fake {
    fake_with(None)
}

/// [`fake`] over an `app.json` left by an older build.
fn fake_with(app_json: Option<&str>) -> Fake {
    // Never dial a real game that may be listening on this PC.
    let closed: Vec<u16> = (0..5)
        .map(|_| {
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        })
        .collect();
    starorg_core::telemetry::discover::test_set_fixed_ports(Some(closed));
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let lib = base.join("games/StarCitizen");
    let d = lib.join("PTU");
    std::fs::create_dir_all(d.join("Data")).unwrap();
    std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
    std::fs::write(
        d.join("build_manifest.id"),
        r#"{"Data":{"Branch":"sc-alpha-5.0.0-ptu","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}"#,
    )
    .unwrap();
    std::fs::write(d.join("USER.cfg"), "g_language = english\r\n").unwrap();
    let dirs = AppDirs::under(&base.join("app"));
    if let Some(text) = app_json {
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(dirs.config.join("app.json"), text).unwrap();
    }
    let backend = Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(lib.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    }));
    Fake {
        _t: t,
        lib,
        dirs,
        backend,
    }
}

impl Fake {
    fn ptu(&self) -> ChannelRef {
        ChannelRef {
            install: self.backend.overview().unwrap().installs[0].id.clone(),
            channel: "PTU".into(),
        }
    }

    /// Live telemetry on for PTU and the bridge on, through Settings' own commands, as a 1.x
    /// build leaves them.
    fn set_up_as_1x(&self) {
        self.backend
            .telemetry_configure(TelemetryConfigureRequest {
                target: Some(self.ptu()),
                settings: TelemetrySettings {
                    enabled: true,
                    port: starorg_core::telemetry::DEFAULT_PORT,
                    triggers: false,
                    record: false,
                    gamelog: false,
                    people: false,
                    sessions: false,
                    missions: false,
                },
                replace_other: false,
            })
            .unwrap();
        self.backend
            .telemetry_bridge_configure(TelemetryBridgeSettings {
                enabled: true,
                port: starorg_core::config::BRIDGE_PORT,
            })
            .unwrap();
        // A key this build does not know, as a newer or older build may leave one.
        let path = self.dirs.config_toml();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("\n[future_table]\nkept = \"yes\"\n");
        std::fs::write(&path, text).unwrap();
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.dirs.config_toml()).unwrap()
    }

    fn user_cfg(&self) -> String {
        std::fs::read_to_string(self.lib.join("PTU/USER.cfg")).unwrap()
    }

    fn set(&self, id: &str, enabled: bool, confirm: bool) -> PluginSetResult {
        self.backend
            .plugin_set_enabled(PluginSetRequest {
                id: id.into(),
                enabled,
                confirm,
            })
            .unwrap()
    }

    /// As `crate::run` does once the backend is shared.
    fn attach(&self) {
        let shared: Arc<dyn Backend> = self.backend.clone();
        self.backend.plugins_attach(Arc::downgrade(&shared));
    }
}

#[test]
fn the_host_is_built_with_the_backend_and_shuts_down_once() {
    let f = fake();
    f.attach();
    let l = f.backend.plugins_list().unwrap();
    assert_eq!(l.api, "1");
    assert_eq!(l.error, None);
    let ids: Vec<&str> = l.plugins.iter().map(|p| p.id.as_str()).collect();
    let mut want = vec![
        "tools.starorg.telemetry",
        "tools.starorg.bridge",
        "tools.starorg.mcp",
        "tools.starorg.virpil",
        "tools.starorg.relay",
        "tools.starorg.joysticks",
        "tools.starorg.nav",
        "tools.starorg.settingsbackup",
        "tools.starorg.tradelog",
        "tools.starorg.devtools",
        "tools.starorg.dumpers",
    ];
    // No row for the relay in a build without it; with `relay-plugin` it is a slot, after the
    // built-ins.
    want.retain(|id| *id != "tools.starorg.relay" || cfg!(feature = "relay"));
    if cfg!(feature = "relay-plugin") {
        want.push("tools.starorg.relay");
    }
    // The two places for plugins from a file, empty.
    if cfg!(all(feature = "sandbox", not(feature = "store"))) {
        want.extend(["tools.starorg.private1", "tools.starorg.private2"]);
    }
    assert_eq!(ids, want);
    // Nothing on in a new config: no grant, nothing started.
    assert!(l.plugins.iter().all(|p| !p.enabled && p.grants.is_empty()));
    assert!(f.backend.plugins_audit().unwrap().entries.is_empty());
    f.backend.plugins_host().shutdown();
    f.backend.plugins_host().shutdown();
    // After shutdown a switch is refused, never waited for.
    let r = f
        .backend
        .plugin_set_enabled(PluginSetRequest {
            id: "tools.starorg.mcp".into(),
            enabled: true,
            confirm: false,
        })
        .unwrap();
    assert_eq!(r.outcome, PluginSetOutcome::Refused);
}

fn row<'a>(l: &'a PluginList, id: &str) -> &'a PluginInfo {
    l.plugins.iter().find(|p| p.id == id).unwrap()
}

/// Spec section 7 and "Config untouched": a 1.x `config.toml` with telemetry and the bridge on
/// arrives on and granted, with no prompt and no write; switching the bridge off and on from
/// the list changes only `[bridge] enabled`.
#[test]
fn a_1x_config_arrives_on_and_granted_and_is_never_rewritten() {
    let f = fake();
    f.set_up_as_1x();
    let before = f.config();
    f.attach();
    let l = f.backend.plugins_list().unwrap();
    let t = row(&l, "tools.starorg.telemetry");
    let b = row(&l, "tools.starorg.bridge");
    assert!(t.enabled && b.enabled);
    assert!(!t.grants.is_empty() && !b.grants.is_empty());
    assert!(b.grants.iter().all(|g| g.origin == "implicit"));
    assert_eq!(t.state, PluginStateInfo::Running, "{:?}", t.state);
    assert_eq!(f.config(), before, "a pass writes nothing");
    f.set("tools.starorg.bridge", false, false);
    let off = f.config();
    assert!(!f.backend.telemetry_bridge_prefs().enabled);
    f.set("tools.starorg.bridge", true, false);
    let on = f.config();
    assert!(f.backend.telemetry_bridge_prefs().enabled);
    // Off is "no key" (an empty `[bridge]` goes): the two saves differ only in that table's
    // one line, and on again is the file as the 1.x build left it.
    let strip = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| !l.trim().is_empty() && *l != "[bridge]" && *l != "enabled = true")
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(strip(&off), strip(&on));
    assert!(on.contains("[bridge]\nenabled = true"));
    assert_eq!(on, before);
    assert!(on.contains("[future_table]"), "unknown tables are kept");
}

/// "Old and new paths agree" on the real backend.
#[test]
fn settings_paths_and_the_list_agree() {
    let f = fake();
    f.attach();
    f.backend
        .set_mcp_enabled(McpToggle { enabled: true })
        .unwrap();
    let l = f.backend.plugins_list().unwrap();
    assert!(row(&l, "tools.starorg.mcp").enabled);
    assert_eq!(row(&l, "tools.starorg.mcp").state, PluginStateInfo::Running);
    f.set("tools.starorg.mcp", false, false);
    assert!(!f.backend.mcp_status().unwrap().running);
    f.backend
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: true,
            port: starorg_core::config::BRIDGE_PORT,
        })
        .unwrap();
    assert!(row(&f.backend.plugins_list().unwrap(), "tools.starorg.bridge").enabled);
    f.set("tools.starorg.bridge", false, false);
    assert!(!f.backend.telemetry_bridge_prefs().enabled);
    assert_eq!(
        f.backend.telemetry_bridge_status().unwrap().state,
        TelemetryBridgeState::Off
    );
}

/// LT8: switched off from the list, Live telemetry goes through Settings' own off path: the
/// bridge pauses (its switch kept), and no channel's `USER.cfg` keeps the line.
#[test]
fn telemetry_off_from_the_list_removes_the_user_cfg_line() {
    let f = fake();
    f.set_up_as_1x();
    f.attach();
    assert!(f.user_cfg().contains("telemetry"));
    let r = f.set("tools.starorg.telemetry", false, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsConfirm);
    assert!(f.user_cfg().contains("telemetry"), "nothing changed yet");
    let r = f.set("tools.starorg.telemetry", false, true);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(!f.user_cfg().contains("server.game.telemetry"));
    assert!(!f.backend.telemetry_status().unwrap().settings.enabled);
    let b = row(&r.list, "tools.starorg.bridge");
    assert!(b.enabled, "the bridge keeps its switch");
    match &b.state {
        PluginStateInfo::Waiting {
            cause: PluginWaitCause::Provider { state, .. },
        } => assert_eq!(*state, PluginProviderState::Off),
        s => panic!("{s:?}"),
    }
    // Switching it on from the list needs its setup: nothing written.
    let r = f.set("tools.starorg.telemetry", true, false);
    assert_eq!(r.outcome, PluginSetOutcome::NeedsSetup);
    assert!(!f.user_cfg().contains("server.game.telemetry"));
}

/// H13: the report lists each plugin's state and audit counts, by id only.
#[test]
fn diagnostics_list_the_plugins() {
    let f = fake();
    f.set_up_as_1x();
    f.attach();
    let d = f.backend.export_diagnostics().unwrap();
    assert!(d.text.contains("## Plugins\napi 1\n"), "{}", d.text);
    assert!(
        d.text
            .contains("tools.starorg.telemetry: running, switch on; audit: granted")
    );
    assert!(d.text.contains("tools.starorg.mcp: off, switch off"));
}

/// An assistant's drafts go after 14 days: at the app's start with the switch off too, and when
/// it is turned off. Younger ones wait on.
#[test]
fn old_cockpit_drafts_go_at_the_start_and_with_the_switch() {
    use starorg_mcp::designs::drafts::{Drafts, FOLDER, Kind, MAX_AGE, NewDraft};
    let f = fake();
    let put = || {
        Drafts::new(&f.dirs)
            .put(NewDraft {
                id: None,
                round: None,
                kind: Kind::Look,
                name: "Night".into(),
                replaces: None,
                own: Default::default(),
                found: vec![],
                document: serde_json::json!({"format": "starorg-codex-layout"}),
            })
            .unwrap()
            .id
    };
    let file = |id: &str| f.dirs.data.join(FOLDER).join(format!("{id}.json"));
    let age = |id: &str, by| {
        std::fs::File::options()
            .write(true)
            .open(file(id))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - by)
            .unwrap();
    };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    let (old, young) = (put(), put());
    age(&old, MAX_AGE + day);
    age(&young, MAX_AGE - day);
    // The switch was never on in this run.
    f.backend.design_drafts_housekeeping();
    assert!(!file(&old).exists() && file(&young).exists());

    let b: &dyn Backend = f.backend.as_ref();
    b.set_mcp_design_drafts(McpToggle { enabled: true })
        .unwrap();
    let old = put();
    age(&old, MAX_AGE + day);
    b.set_mcp_design_drafts(McpToggle { enabled: false })
        .unwrap();
    assert!(!file(&old).exists() && file(&young).exists());
}

const DEVTOOLS: &str = "tools.starorg.devtools";

fn exports(l: &PluginList) -> Vec<(String, bool)> {
    row(l, DEVTOOLS)
        .options
        .iter()
        .map(|o| (o.key.clone(), o.on))
        .collect()
}

/// Developer mode on in 1.x: Developer tools arrives on with both exports on, and they stay
/// on after it is switched off and on again (saved at the switch, in config.toml).
#[test]
fn developer_mode_on_before_arrives_with_both_exports_on() {
    let f = fake_with(Some(r#"{"dev":{"developer_mode":true}}"#));
    f.attach();
    let l = f.backend.plugins_list().unwrap();
    assert!(row(&l, DEVTOOLS).enabled);
    let both = |on: bool| {
        vec![
            ("model_exports".to_string(), on),
            ("sound_exports".to_string(), on),
        ]
    };
    assert_eq!(exports(&l), both(true));
    assert!(
        !f.dirs.config_toml().exists() || !f.config().contains("[plugins"),
        "reading saves nothing"
    );
    let r = f.set(DEVTOOLS, false, false);
    assert_eq!(r.outcome, PluginSetOutcome::Done);
    assert!(!f.backend.get_settings().unwrap().advanced.developer_mode);
    assert!(
        f.config().contains("[plugins.\"tools.starorg.devtools\"]"),
        "{}",
        f.config()
    );
    f.set(DEVTOOLS, true, false);
    assert_eq!(exports(&f.backend.plugins_list().unwrap()), both(true));
    f.backend.plugins_host().shutdown();
}

/// A new user: Developer tools off, and switching it on leaves both exports off.
#[test]
fn a_new_user_turns_developer_tools_on_with_both_exports_off() {
    let f = fake();
    f.attach();
    assert!(!row(&f.backend.plugins_list().unwrap(), DEVTOOLS).enabled);
    f.set(DEVTOOLS, true, false);
    assert!(f.backend.get_settings().unwrap().advanced.developer_mode);
    let l = f.backend.plugins_list().unwrap();
    assert!(row(&l, DEVTOOLS).enabled);
    assert!(exports(&l).iter().all(|(_, on)| !on), "{:?}", exports(&l));
    let l = f
        .backend
        .plugin_set_option(PluginOptionRequest {
            id: DEVTOOLS.into(),
            key: "model_exports".into(),
            on: true,
            value: None,
        })
        .unwrap();
    assert_eq!(exports(&l)[0], ("model_exports".to_string(), true));
    f.backend.plugins_host().shutdown();
}

/// A build without the relay (the default since 2.3) over what a 2.2 build left behind with
/// sharing on and consented to: the app starts, streams and saves other settings, and the relay
/// is neither asked nor read. `[relay]`, the signed-out marks and the kept secrets stay as they
/// were, byte for byte, for 2.2 or the plugin to come.
#[cfg(not(any(feature = "relay", feature = "relay-plugin")))]
mod without_the_relay {
    use super::*;
    use starorg_codex_app::contract::relay::RelayBackend;
    use starorg_codex_app::contract::types::TokenStoreKind;
    use starorg_codex_app::relay::{RelayAuth, RelayDeps, SignInFail};
    use starorg_codex_app::tokens::{DeleteError, Slot, TokenStore};
    use starorg_relay::{ClientToken, RelayAddress, TokenGrant};
    use std::sync::atomic::{AtomicU32, Ordering};

    const LEFT_BY_2_2: &str = "\n[relay]\nplugin = true\nenabled = true\nconsent = 2\nteam = true\n\
        address = \"wss://relay.example.org\"\nroom = \"alpha\"\nmember_name = \"Test Pilot\"\n\
        room_id = \"0123456789abcdef0123456789abcdef\"\non_start = \"reconnect\"\n\
        leave_after_min = 5\nresume = [\"share\", \"team\"]\nkept_by_a_newer_build = 7\n\n\
        [relay.groups]\nship = true\nlocation = true\n";

    /// Counts every keyring call, sign-in, renewal and question to the relay.
    struct Counts(Arc<AtomicU32>);

    impl Counts {
        fn hit(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl TokenStore for Counts {
        fn get(&self, _: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
            self.hit();
            Err("not to be read".into())
        }
        fn set(&self, _: Slot, _: &str) -> Result<TokenStoreKind, String> {
            self.hit();
            Err("not to be written".into())
        }
        fn delete(&self, _: Slot) -> Result<(), DeleteError> {
            self.hit();
            Ok(())
        }
    }

    impl RelayAuth for Counts {
        fn sign_in(
            &self,
            _: &RelayAddress,
            _: &dyn Fn(&str) -> Result<(), String>,
            _: &dyn Fn() -> bool,
        ) -> Result<TokenGrant, SignInFail> {
            self.hit();
            Err(SignInFail::Cancelled)
        }
        fn refresh(&self, _: &RelayAddress, _: &ClientToken) -> Result<TokenGrant, String> {
            self.hit();
            Err("not to be asked".into())
        }
        fn answers(&self, _: &RelayAddress) -> Result<(), String> {
            self.hit();
            Err("not to be asked".into())
        }
        fn my_rooms(&self, _: &RelayAddress, _: &ClientToken) -> starorg_relay::MyRooms {
            self.hit();
            starorg_relay::MyRooms::NotSupported
        }
    }

    fn relay_table(f: &Fake) -> toml::Value {
        f.config().parse::<toml::Table>().unwrap()["relay"].clone()
    }

    #[test]
    fn a_setup_left_sharing_by_2_2_sends_nothing_and_stays_as_it_was() {
        let mut f = fake();
        let path = f.dirs.config_toml();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, LEFT_BY_2_2).unwrap();
        // The marks, their second copy and the secrets where a PC without a keyring keeps them.
        let tokens = f.dirs.config.join("starorg-tokens");
        let kept: Vec<(PathBuf, &str)> = vec![
            (
                f.dirs.data.join("relay-signed-out.json"),
                "{\"relays\":[\"https://old.example.org\"]}",
            ),
            (tokens.join("relay-signed-out.json"), "{\"relays\":[]}"),
            (tokens.join("relay.token"), "synthetic-token"),
            (tokens.join("relay-room.token"), "synthetic-room"),
        ];
        for (p, text) in &kept {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let before = relay_table(&f);
        let calls = Arc::new(AtomicU32::new(0));
        let (spawned, opened) = (calls.clone(), calls.clone());
        let deps = RelayDeps {
            tokens: Arc::new(Counts(calls.clone())),
            auth: Arc::new(Counts(calls.clone())),
            spawn: Arc::new(move |_, _, _| {
                spawned.fetch_add(1, Ordering::SeqCst);
                panic!("no connection in a build without the relay")
            }),
            browser: Arc::new(move |_| {
                opened.fetch_add(1, Ordering::SeqCst);
                Err("not to be opened".into())
            }),
            // `config.toml` and the marks as the app has them.
            ..RelayDeps::system(f.dirs.clone(), tokens.clone())
        };
        let backend = Arc::try_unwrap(f.backend).ok().expect("not shared yet");
        f.backend = Arc::new(backend.with_relay(deps));

        // As `crate::run`, in its order.
        let host = f.backend.relay_host().clone();
        host.settle_launch();
        host.sync_telemetry_on(|| f.backend.relay_telemetry_on());
        host.settle_update();
        host.settle_left_on();
        f.attach();
        let list = f.backend.plugins_list().unwrap();
        assert_eq!(list.error, None);
        assert!(!list.plugins.iter().any(|p| p.id.contains("relay")));
        assert!(!f.backend.relay_status().unwrap().available);
        assert_eq!(relay_table(&f), before, "a start changes nothing");

        // Other settings are saved: the app's, Live telemetry's, the bridge's, a plugin's switch.
        let mut s = f.backend.get_settings().unwrap();
        s.network.check_updates = !s.network.check_updates;
        f.backend.save_settings(s).unwrap();
        f.set_up_as_1x();
        f.set("tools.starorg.bridge", false, false);
        f.set("tools.starorg.nav", true, false);
        host.set_telemetry_on(true);
        host.reconcile();
        assert_eq!(
            relay_table(&f),
            before,
            "saving other settings keeps [relay]"
        );
        for (p, text) in &kept {
            assert_eq!(
                &std::fs::read_to_string(p).unwrap(),
                text,
                "{}",
                p.display()
            );
        }
        assert!(!host.is_running());
        f.backend.plugins_host().shutdown();
        host.shutdown();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "nothing asked, read or sent"
        );
    }
}
