//! The app's plugin host (docs/plans/specs/v2-plugin-host.md): one
//! [`starorg_plugin_host::Host`] per backend, behind the [`crate::contract::plugins`] commands.
//!
//! The host runs plugin code on its own thread. A built-in reaches the app only through the
//! backend link the app sets once the backend is shared ([`PluginRuntime::attach`]); until
//! then every built-in reads as off and does nothing, so a backend built for a test runs no
//! plugin unless the test attaches it.

use std::sync::{Arc, OnceLock, Weak};

use starorg_plugin_api::Version;
use starorg_plugin_host::{Host, HostOptions, Registry};
use starorg_signals::Bus;

use crate::contract::Backend;
use crate::contract::plugin_packages::{PluginDataState, PluginPackages};

pub mod bridge;
pub mod devtools;
pub mod dumpers;
pub mod joysticks;
pub mod mcp;
pub mod nav;
pub mod options;
pub mod relay;
#[cfg(feature = "sandbox")]
pub mod sandbox;
pub mod settingsbackup;
pub mod telemetry;
pub mod tradelog;
pub mod virpil;

#[cfg(all(feature = "relay", feature = "relay-plugin"))]
compile_error!("the features `relay` and `relay-plugin` exclude each other: one relay per build");

/// Live telemetry's plugin id (fixed: grants and bindings refer to it).
pub const TELEMETRY_ID: &str = "tools.starorg.telemetry";
/// The telemetry bridge's plugin id.
pub const BRIDGE_ID: &str = "tools.starorg.bridge";
/// The local MCP server's plugin id.
pub const MCP_ID: &str = "tools.starorg.mcp";
/// The telemetry relay's plugin id.
pub const RELAY_ID: &str = "tools.starorg.relay";
/// Joystick slots' plugin id.
pub const JOYSTICKS_ID: &str = "tools.starorg.joysticks";
/// Navigation's plugin id.
pub const NAV_ID: &str = "tools.starorg.nav";
/// Settings backup's plugin id.
pub const SETTINGS_BACKUP_ID: &str = "tools.starorg.settingsbackup";
/// The Trade log's plugin id.
pub const TRADE_LOG_ID: &str = "tools.starorg.tradelog";
/// Developer tools' plugin id (Developer mode's switch).
pub const DEVTOOLS_ID: &str = "tools.starorg.devtools";
/// Dumper's Repo's plugin id (`network.dumpers`'s switch).
pub const DUMPERS_ID: &str = "tools.starorg.dumpers";

/// The built-ins' manifests, embedded; the graph test reads the same texts.
pub const TELEMETRY_MANIFEST: &str = include_str!("telemetry/plugin.toml");
pub const BRIDGE_MANIFEST: &str = include_str!("bridge/plugin.toml");
pub const MCP_MANIFEST: &str = include_str!("mcp/plugin.toml");
pub const RELAY_MANIFEST: &str = include_str!("relay/plugin.toml");
pub const JOYSTICKS_MANIFEST: &str = include_str!("joysticks/plugin.toml");
pub const NAV_MANIFEST: &str = include_str!("nav/plugin.toml");
pub const SETTINGS_BACKUP_MANIFEST: &str = include_str!("settingsbackup/plugin.toml");
pub const TRADE_LOG_MANIFEST: &str = include_str!("tradelog/plugin.toml");
pub const DEVTOOLS_MANIFEST: &str = include_str!("devtools/plugin.toml");
pub const DUMPERS_MANIFEST: &str = include_str!("dumpers/plugin.toml");

/// Settings anchors of the built-ins' own sections (`app/src/lib/settings.ts`): Live
/// telemetry's Connection card, the bridge's section, the MCP server's own row in Settings >
/// Add-ons > Plugins (its connection details live there, McpPluginRow.svelte).
pub const TELEMETRY_SETUP: &str = "telemetry";
pub const BRIDGE_SETUP: &str = "telemetry-bridge";
pub const MCP_SETUP: &str = "mcp-server";
/// The relay's entry (the Plugins list opens its setup, or Live > Sharing).
pub const RELAY_SETUP: &str = "tele-relay";

/// The last sentence of Live telemetry's pause confirm.
pub const TELEMETRY_PAUSE_NOTE: &str = "The telemetry line is removed from USER.cfg.";

/// The backend as the built-ins see it: set once, weak, so a plugin never keeps the backend
/// alive.
pub type BackendLink = Arc<OnceLock<Weak<dyn Backend>>>;

/// The backend behind a link, while it lives.
pub fn backend(link: &BackendLink) -> Option<Arc<dyn Backend>> {
    link.get().and_then(Weak::upgrade)
}

/// A registry that refuses a manifest whose `min_app` is newer than this app.
pub fn app_registry() -> Registry {
    match Version::parse(env!("CARGO_PKG_VERSION")) {
        Ok(v) => Registry::for_app(v),
        Err(_) => Registry::new(),
    }
}

/// The compiled-in plugins, registered exactly as the app does: Live telemetry, the bridge,
/// the MCP server, Virpil LEDs (a stand-in without the `virpil` feature), the telemetry
/// relay (only with the `relay` feature: no row at all without it), Joystick slots, Navigation,
/// Settings backup, Trade log, Developer tools and Dumper's Repo, each over `link`;
/// Virpil's driver goes into `devices`' registry.
pub fn builtin_registry(link: &BackendLink, devices: &crate::devices::DevicesRuntime) -> Registry {
    let mut r = app_registry();
    r.register_builtin(Arc::new(telemetry::TelemetryPlugin::new(link.clone())));
    r.register_builtin(Arc::new(bridge::BridgePlugin::new(link.clone())));
    r.register_builtin(Arc::new(mcp::McpPlugin::new(link.clone())));
    virpil::register(&mut r, link, devices);
    if crate::relay::RELAY_AVAILABLE {
        r.register_builtin(Arc::new(relay::RelayPlugin::new(link.clone(), true)));
    }
    r.register_builtin(Arc::new(joysticks::JoysticksPlugin::new(link.clone())));
    r.register_builtin(Arc::new(nav::NavPlugin::new(link.clone())));
    r.register_builtin(Arc::new(settingsbackup::SettingsBackupPlugin::new(
        link.clone(),
    )));
    r.register_builtin(Arc::new(tradelog::TradeLogPlugin::new(link.clone())));
    r.register_builtin(Arc::new(devtools::DevtoolsPlugin::new(link.clone())));
    r.register_builtin(Arc::new(dumpers::DumpersPlugin::new(link.clone())));
    r
}

/// The host and the link its built-ins read the backend through.
pub struct PluginRuntime {
    host: Arc<Host>,
    link: BackendLink,
    /// Installing and changing sandboxed plugins, in a build that has some.
    #[cfg(feature = "sandbox")]
    store: Option<Arc<sandbox::install::Store>>,
}

impl PluginRuntime {
    /// Seals `registry` and starts the host. A registry that does not seal gives a host that
    /// runs nothing and shows why (`PluginList::error`); the rest of the app works.
    pub fn new(registry: Registry, bus: Bus, link: BackendLink) -> Self {
        Self::with_options(registry, bus, link, HostOptions::default())
    }

    /// [`Self::new`] with a clock or a storage folder (the mock: a fixed clock).
    pub fn with_options(
        registry: Registry,
        bus: Bus,
        link: BackendLink,
        options: HostOptions,
    ) -> Self {
        let host = match registry.seal() {
            Ok(sealed) => Host::with_options(sealed, bus, options),
            Err(errors) => Host::refused(errors, bus),
        };
        Self {
            host: Arc::new(host),
            link,
            #[cfg(feature = "sandbox")]
            store: None,
        }
    }

    /// The compiled-in plugins over `bus`. They read as off until [`Self::attach`]. Plugin
    /// storage (Virpil's "written to" marker) goes to `storage_dir`; without one the device
    /// plugin cannot start. The host removes a stopped plugin's device drivers from
    /// `devices`' registry.
    pub fn builtins(
        bus: Bus,
        devices: &crate::devices::DevicesRuntime,
        storage_dir: Option<std::path::PathBuf>,
        options: Option<Arc<dyn starorg_plugin_host::OptionStore>>,
    ) -> Self {
        let link = BackendLink::default();
        #[cfg_attr(not(feature = "sandbox"), allow(unused_mut))]
        let mut registry = builtin_registry(&link, devices);
        // After the built-ins. Packages are read from the folder plugin storage is in.
        #[cfg(feature = "sandbox")]
        let slots = sandbox::register(
            &mut registry,
            sandbox::slots::SANDBOX_SLOTS,
            Some(sandbox::PrivateRows {
                slots: sandbox::private::PRIVATE_ROWS,
                safe: Arc::new(sandbox::private::SystemSafe::new()),
                sign_in: sandbox::services::signin::SignInParts::system(),
            }),
            storage_dir
                .as_deref()
                .and_then(std::path::Path::parent)
                .map(std::path::Path::to_path_buf),
            options.clone(),
            &link,
        );
        #[cfg_attr(not(feature = "sandbox"), allow(unused_mut))]
        let mut rt = Self::with_options(
            registry,
            bus,
            link,
            HostOptions {
                storage_dir,
                options,
                ..HostOptions::default()
            },
        );
        rt.host.set_devices(devices.registry().clone());
        #[cfg(feature = "sandbox")]
        {
            rt.store = sandbox::install::Store::new(slots, Arc::downgrade(&rt.host));
        }
        rt
    }

    /// The link the built-ins read the backend through.
    pub fn link(&self) -> &BackendLink {
        &self.link
    }

    /// A host with no plugin: an empty list, and the Plugins card stays hidden.
    pub fn empty(bus: Bus) -> Self {
        Self::new(app_registry(), bus, BackendLink::default())
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    /// Installing and changing sandboxed plugins; `None` in a build without any.
    pub fn packages(&self) -> Option<&dyn PluginPackages> {
        #[cfg(feature = "sandbox")]
        if let Some(store) = &self.store {
            return Some(store.as_ref());
        }
        None
    }

    /// Where the system dialogs of an install come from.
    pub fn set_dialogs(&self, dialogs: crate::contract::real::DialogSlot) {
        #[cfg(feature = "sandbox")]
        if let Some(store) = &self.store {
            store.set_dialogs(dialogs);
        }
        #[cfg(not(feature = "sandbox"))]
        drop(dialogs);
    }

    /// The backend is shared now: the built-ins can reach it. Runs a pass, so the list shows
    /// the switches as saved. A second call changes nothing.
    pub fn attach(&self, b: Weak<dyn Backend>) {
        // The relay changes by itself (its connection): a change asks for a pass.
        if let Some(b) = b.upgrade() {
            b.relay_host().set_on_change(self.host.nudger());
        }
        #[cfg_attr(not(feature = "sandbox"), allow(unused_variables))]
        let first = self.link.set(b).is_ok();
        self.host.refresh();
        #[cfg(feature = "sandbox")]
        if let Some(store) = self.store.as_ref().filter(|_| first) {
            store.start_looking();
        }
    }

    /// The app quits: every plugin stops in reverse start order, each once; nothing starts
    /// again.
    pub fn shutdown(&self) {
        self.host.shutdown();
    }
}

/// The diagnostics report's Plugins section (spec section 7, H13): per plugin its id, its
/// switch, its state name with only a fixed code (a reason's code, the provider's id), and its
/// audit counts by kind. Never a failure's text, an activity line, a reason's text, a grant's
/// scope beyond the manifest, a value or a path: nothing a player or this PC can be found by.
pub fn diagnostics_section(host: &Host) -> String {
    use starorg_plugin_api::{PluginState, WaitCause};
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    let list = host.list();
    let mut out = format!("## Plugins\napi {}\n", list.api);
    if list.error.is_some() {
        out.push_str("host refused the compiled-in plugins (nothing runs)\n");
    }
    let mut counts: BTreeMap<(String, &'static str), u64> = BTreeMap::new();
    for e in host.audit() {
        *counts
            .entry((e.plugin.to_string(), e.kind.as_str()))
            .or_default() += u64::from(e.count);
    }
    for p in &list.plugins {
        let state = match &p.state {
            PluginState::Waiting(WaitCause::Own(r)) => format!("waiting ({})", code(&r.code)),
            PluginState::Waiting(WaitCause::Provider { id, .. }) => format!("waiting for {id}"),
            s => s.name().to_owned(),
        };
        let switch = if p.enabled { "on" } else { "off" };
        let _ = write!(out, "{}: {state}, switch {switch}", p.id);
        let audit: Vec<String> = counts
            .iter()
            .filter(|((id, _), _)| *id == p.id)
            .map(|((_, kind), n)| format!("{kind} {n}"))
            .collect();
        if !audit.is_empty() {
            let _ = write!(out, "; audit: {}", audit.join(", "));
        }
        out.push('\n');
    }
    out.push('\n');
    out
}

/// The report's lines on sandboxed plugins: per plugin its id, the state of its package and the
/// size and state of its database. Nothing without one.
pub fn packages_section(host: &Host, packages: Option<&dyn PluginPackages>) -> String {
    use std::fmt::Write as _;
    let Some(packages) = packages else {
        return String::new();
    };
    let mut out = String::from("## Plugin packages\n");
    for row in host.list().plugins {
        let Some(p) = packages.package(&row.id) else {
            continue;
        };
        let _ = write!(out, "{}: {}", row.id, code(&p.state));
        if let Some(d) = p.installed.and_then(|i| i.data) {
            let state = match d.state {
                PluginDataState::Ok => "ok",
                PluginDataState::New => "new",
                PluginDataState::Newer => "newer",
                PluginDataState::Damaged => "damaged",
                PluginDataState::Unreadable => "unreadable",
            };
            let _ = write!(out, "; data {} bytes, {state}", d.used);
        }
        out.push('\n');
    }
    out.push('\n');
    out
}

/// A reason code as the report shows it: snake case only, anything else a placeholder.
fn code(c: &str) -> &str {
    if !c.is_empty()
        && c.len() <= 40
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        c
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_plugin_api::{Manifest, PluginKind, Readiness, Trusted};

    /// Built as `crate::run` builds it; a broken graph fails here, never in a session. Runs in
    /// every flavour the gates build (the Store line filters on `plugins`).
    #[test]
    fn compiled_in_manifests_are_valid() {
        let link = BackendLink::default();
        let devices = crate::devices::DevicesRuntime::new(
            starorg_devices::Registry::new(Arc::new(crate::devices::NoDevices)),
            Bus::new(),
        );
        let r = builtin_registry(&link, &devices);
        let sealed = r.seal().unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<&str> = sealed.order().iter().map(|i| i.as_str()).collect();
        let mut want = vec![
            TELEMETRY_ID,
            BRIDGE_ID,
            MCP_ID,
            crate::devices::VIRPIL_ID,
            RELAY_ID,
            JOYSTICKS_ID,
            NAV_ID,
            SETTINGS_BACKUP_ID,
            TRADE_LOG_ID,
            DEVTOOLS_ID,
            DUMPERS_ID,
        ];
        // The relay is a plugin only of a build with its feature: elsewhere it has no row.
        want.retain(|id| *id != RELAY_ID || cfg!(feature = "relay"));
        assert_eq!(order, want);
    }

    /// Every built-in says which group of the Plugins list it is in; the app's own are first
    /// party, the ones that work with someone else's service or hardware third party.
    #[test]
    fn every_built_in_states_its_party() {
        use starorg_plugin_api::Party;
        for (text, want) in [
            (TELEMETRY_MANIFEST, Party::First),
            (BRIDGE_MANIFEST, Party::First),
            (MCP_MANIFEST, Party::First),
            (RELAY_MANIFEST, Party::First),
            (JOYSTICKS_MANIFEST, Party::First),
            (NAV_MANIFEST, Party::First),
            (SETTINGS_BACKUP_MANIFEST, Party::First),
            (TRADE_LOG_MANIFEST, Party::First),
            (DEVTOOLS_MANIFEST, Party::First),
            (crate::devices::VIRPIL_MANIFEST, Party::Third),
            (DUMPERS_MANIFEST, Party::Third),
        ] {
            let m = Manifest::parse(text).unwrap();
            assert_eq!(m.party, Some(want), "{}", m.id);
            // Screen capture (threat model T19) is granted to no plugin in this version.
            assert!(!m.capabilities.screen, "{}", m.id);
        }
    }

    /// B8 and LT5: what each built-in asks for, pinned.
    #[test]
    fn the_built_in_manifests_ask_for_what_their_specs_say() {
        let t = Manifest::parse(TELEMETRY_MANIFEST).unwrap();
        assert_eq!(t.id.as_str(), TELEMETRY_ID);
        assert_eq!(t.kinds, [PluginKind::Provider]);
        assert!(t.depends.requires.is_empty());
        assert!(t.capabilities.signals.is_empty());
        assert_eq!(t.capabilities.publish.len(), 6);
        assert!(!t.capabilities.trusted.contains(&Trusted::Press));
        assert!(!t.session_only);

        let b = Manifest::parse(BRIDGE_MANIFEST).unwrap();
        assert_eq!(b.id.as_str(), BRIDGE_ID);
        assert_eq!(
            b.depends
                .requires
                .iter()
                .map(|i| i.as_str())
                .collect::<Vec<_>>(),
            [TELEMETRY_ID]
        );
        assert!(b.depends.holds);
        assert!(b.capabilities.signals.is_empty(), "no typed signal family");
        assert!(b.capabilities.publish.is_empty());
        assert!(!b.session_only);

        let m = Manifest::parse(MCP_MANIFEST).unwrap();
        assert_eq!(m.id.as_str(), MCP_ID);
        assert!(m.depends.requires.is_empty() && m.depends.optional.is_empty());
        assert!(m.capabilities.signals.is_empty());
        assert!(m.capabilities.frames.is_empty());
        assert!(m.capabilities.publish.is_empty());
        assert!(!m.capabilities.trusted.contains(&Trusted::Press));
        assert!(!m.capabilities.actions);
        assert!(m.session_only);

        // Joystick slots reads and nothing else: no signal, network, key press or USER.cfg.
        let j = Manifest::parse(JOYSTICKS_MANIFEST).unwrap();
        assert_eq!(j.id.as_str(), JOYSTICKS_ID);
        assert!(j.depends.requires.is_empty() && j.depends.optional.is_empty());
        assert_eq!(
            j.capabilities.trusted,
            [Trusted::Install, Trusted::GameLog, Trusted::AppData]
        );
        assert!(j.capabilities.signals.is_empty() && j.capabilities.publish.is_empty());
        assert!(j.capabilities.net.is_empty() && !j.capabilities.actions);
        assert!(!j.session_only);
        // Navigation reads a few signals and publishes its own; the clipboard is an option.
        let n = Manifest::parse(NAV_MANIFEST).unwrap();
        assert_eq!(n.id.as_str(), NAV_ID);
        assert!(n.depends.requires.is_empty() && !n.depends.holds);
        assert!(n.capabilities.trusted.is_empty() && n.capabilities.net.is_empty());
        assert_eq!(n.capabilities.publish, [starorg_signals::Family::Nav]);
        assert_eq!(n.capabilities.signals.len(), 9);
        assert!(!n.capabilities.actions && !n.session_only);
        // Settings backup writes on a restore only; it needs no plugin, goes nowhere, and stays
        // off until the player turns it on.
        let s = Manifest::parse(SETTINGS_BACKUP_MANIFEST).unwrap();
        assert_eq!(s.id.as_str(), SETTINGS_BACKUP_ID);
        assert!(s.depends.requires.is_empty() && s.depends.optional.is_empty());
        assert_eq!(
            s.capabilities.trusted,
            [
                Trusted::Install,
                Trusted::UserFolder,
                Trusted::AppData,
                Trusted::PickFolder
            ]
        );
        assert_eq!(s.capabilities.signals, ["game.running", "game.channel"]);
        assert!(s.capabilities.publish.is_empty() && s.capabilities.net.is_empty());
        assert!(!s.capabilities.actions && !s.session_only);
        let defaults: Vec<(&str, bool)> = s
            .settings
            .iter()
            .map(|f| {
                (
                    f.key.as_str(),
                    f.default == starorg_plugin_api::SettingValue::Bool(true),
                )
            })
            .collect();
        for (key, on) in [
            (settingsbackup::AT_GAME_START, true),
            (settingsbackup::AT_GAME_EXIT, true),
            (settingsbackup::AT_APP_START, true),
            (settingsbackup::COPY_TO_FOLDER, false),
        ] {
            assert!(defaults.contains(&(key, on)), "{key}");
        }
        // The Trade log reads the log and writes its own file; amounts have no way out of it.
        let g = Manifest::parse(TRADE_LOG_MANIFEST).unwrap();
        assert_eq!(g.id.as_str(), TRADE_LOG_ID);
        assert!(g.depends.requires.is_empty() && g.depends.optional.is_empty());
        assert_eq!(
            g.capabilities.trusted,
            [
                Trusted::Install,
                Trusted::GameLog,
                Trusted::AppData,
                Trusted::GameData
            ]
        );
        assert!(g.capabilities.signals.is_empty() && g.capabilities.publish.is_empty());
        assert!(g.capabilities.net.is_empty() && !g.capabilities.actions);
        assert!(g.settings.is_empty() && !g.session_only);
        let d = Manifest::parse(DEVTOOLS_MANIFEST).unwrap();
        assert_eq!(d.id.as_str(), DEVTOOLS_ID);
        assert!(d.depends.requires.is_empty() && d.depends.optional.is_empty());
        assert!(d.capabilities.signals.is_empty() && d.capabilities.publish.is_empty());
        assert!(d.capabilities.net.is_empty(), "no network of its own");
        assert!(!d.capabilities.trusted.contains(&Trusted::Press));
        assert!(!d.session_only);
        let keys: Vec<&str> = d.settings.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, devtools::OPTIONS);
        // Dumper's Repo: its one host and what it reads; no signal, key press or USER.cfg.
        let u = Manifest::parse(DUMPERS_MANIFEST).unwrap();
        assert_eq!(u.id.as_str(), DUMPERS_ID);
        assert_eq!(u.capabilities.net, [starorg_net::dumpers::HOST]);
        assert_eq!(
            u.capabilities.trusted,
            [Trusted::GameLog, Trusted::AppData, Trusted::GameData]
        );
        assert!(u.capabilities.signals.is_empty() && u.capabilities.publish.is_empty());
        assert!(u.depends.requires.is_empty() && !u.capabilities.actions);
        assert!(u.settings.is_empty() && !u.session_only);
        for x in [&t, &b, &m, &j, &n, &s, &g, &d, &u] {
            assert!(x.min_app.is_none(), "a 1.x-numbered app must load it");
            assert!(x.experimental);
        }
    }

    /// LT5: the table of section 3 over every link status and channel case.
    #[test]
    fn telemetry_readiness_table() {
        use crate::contract::mock::MockBackend;
        use crate::contract::telemetry::{CvarState, TelemetryBackend};
        use starorg_telemetry::live::LinkStatus as L;
        let mut st = MockBackend::default().telemetry_status().unwrap();
        let code = |r: Readiness| match r {
            Readiness::Ready => "ready".to_string(),
            Readiness::Blocked(r) => {
                assert_eq!(r.fix.as_ref().map(|f| f.as_str()), Some(TELEMETRY_SETUP));
                r.code
            }
        };
        let ok = L::Connected;
        for c in &mut st.channels {
            c.telemetry_line.state = CvarState::Missing;
        }
        assert_eq!(
            code(telemetry::readiness_of(&st, None, &ok, false)),
            "pick_channel"
        );
        // Only a channel older than 5.0 carries the line.
        let old = st.channels.iter().position(|c| !c.offered).unwrap();
        st.channels[old].telemetry_line.state = CvarState::Set;
        assert_eq!(
            code(telemetry::readiness_of(&st, None, &ok, false)),
            "game_too_old"
        );
        // An offered channel carries it.
        let new = st.channels.iter().position(|c| c.offered).unwrap();
        st.channels[new].telemetry_line.state = CvarState::Set;
        for (link, want) in [
            (L::Disabled, "ready"),
            (L::Connecting, "ready"),
            (L::Connected, "ready"),
            (L::GameNotRunning, "ready"),
            (L::Unreachable { reason: "x".into() }, "ready"),
            (L::NoSchema { reason: "x".into() }, "no_schema"),
            (L::PassphraseRefused { tried: vec![] }, "passphrase"),
            (L::NoPassphraseYet, "passphrase"),
        ] {
            assert_eq!(code(telemetry::readiness_of(&st, None, &link, false)), want);
        }
        assert_eq!(
            code(telemetry::readiness_of(&st, None, &ok, true)),
            "port_question"
        );
        // A screen streams a channel: no channel question even with no line.
        st.channels[new].telemetry_line.state = CvarState::Missing;
        st.channels[old].telemetry_line.state = CvarState::Missing;
        let r = crate::contract::types::ChannelRef {
            install: st.channels[new].install.clone(),
            channel: st.channels[new].channel.clone(),
        };
        assert_eq!(
            code(telemetry::readiness_of(&st, Some(&r), &ok, false)),
            "ready"
        );
    }

    /// H13: the report's section, golden from the mock's scripted plugins.
    #[test]
    fn diagnostics_section_golden_from_the_mock() {
        use crate::contract::plugins::PluginBackend;
        let b = crate::contract::mock::MockBackend::default();
        let text = diagnostics_section(b.plugins_host());
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/plugins/diagnostics-section.txt");
        if std::env::var_os("UPDATE_CONTRACT_SAMPLES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        let want = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert_eq!(
            text,
            want,
            "{} is out of date: run UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app",
            path.display()
        );
        assert!(
            crate::contract::Backend::export_diagnostics(&b)
                .unwrap()
                .text
                .contains("## Plugins\napi 1\n")
        );
    }

    /// H13: whatever a plugin's texts hold (a handle, a path, a balance, a token), the section
    /// carries none of it.
    #[test]
    fn diagnostics_section_holds_no_player_data() {
        use starorg_plugin_api::{
            Plugin, PluginCtx, PluginError, Reason, StopReason, SwitchOutcome,
        };
        const SECRETS: [&str; 5] = [
            "Syn_Pilot_42",
            "/home/synthetic-user/StarCitizen",
            "1234567 aUEC",
            "0f1e2d3c4b5a69788796a5b4c3d2e1f0",
            "Port 8765",
        ];
        struct Leaky {
            manifest: &'static str,
            blocked: bool,
        }
        impl Plugin for Leaky {
            fn manifest(&self) -> &'static str {
                self.manifest
            }
            fn enabled(&self) -> bool {
                true
            }
            fn set_enabled(&self, _: bool) -> Result<SwitchOutcome, PluginError> {
                Ok(SwitchOutcome::Done)
            }
            fn readiness(&self) -> Readiness {
                if self.blocked {
                    Readiness::Blocked(Reason::new(
                        "Syn_Pilot_42 /home/synthetic-user/StarCitizen",
                        SECRETS.join(" "),
                    ))
                } else {
                    Readiness::Ready
                }
            }
            fn start(&self, _: PluginCtx) -> Result<(), PluginError> {
                Err(PluginError::new(SECRETS.join(" ")))
            }
            fn stop(&self, _: StopReason) {}
            fn activity(&self) -> Option<String> {
                Some(SECRETS.join(" "))
            }
        }
        let mut r = app_registry();
        r.register_builtin(Arc::new(Leaky {
            manifest: "[plugin]\nid = \"com.example.failing\"\nname = \"Failing\"\n\
                       description = \"Fails.\"\nversion = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n",
            blocked: false,
        }));
        r.register_builtin(Arc::new(Leaky {
            manifest: "[plugin]\nid = \"com.example.blocked\"\nname = \"Blocked\"\n\
                       description = \"Waits.\"\nversion = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n",
            blocked: true,
        }));
        let rt = PluginRuntime::new(r, Bus::new(), BackendLink::default());
        let text = diagnostics_section(rt.host());
        assert!(
            text.contains("com.example.failing: failed, switch on"),
            "{text}"
        );
        assert!(
            text.contains("com.example.blocked: waiting (other)"),
            "{text}"
        );
        for s in SECRETS {
            assert!(!text.contains(s), "{s} in {text}");
        }
    }
}
