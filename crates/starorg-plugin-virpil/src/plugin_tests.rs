//! Task V8: the plugin registered with a real host, the binding engine and the mock transport
//! (a synthetic Virpil interface). `release` reaches the device as a reset on stop, pause,
//! unbind, quit and game exit. Synthetic layout and ids.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use starorg_devices::Registry;
use starorg_devices::mock::{MockEvent, MockTransport};
use starorg_plugin_api::{
    Manifest, Plugin, PluginCtx, PluginError, PluginKind, PluginState, Readiness, StopReason,
    SwitchOutcome,
};
use starorg_plugin_host::bindings::{Bindings, DevicesTable, HostHold, Provider, store};
use starorg_plugin_host::{Host, HostOptions, Registry as Plugins};
use starorg_signals::{Bus, SignalId, Source, State, Value};

use crate::proto::Layout;
use crate::table::Table;
use crate::testing::{PANEL_CMD, PANEL_REPLY, TEST_TABLE, reset_body};
use crate::{ID, MANIFEST, Switch, VirpilPlugin};

const TELEMETRY: &str = "tools.starorg.telemetry";
const DEVICE: &str = "3344:0001:ff00/TEST-1";

/// A stand-in for the telemetry provider: a switch and nothing else.
struct Telemetry {
    on: AtomicBool,
    log: Arc<Mutex<Vec<String>>>,
}

impl Plugin for Telemetry {
    fn manifest(&self) -> &'static str {
        "[plugin]\nid = \"tools.starorg.telemetry\"\nname = \"Telemetry\"\ndescription = \"Stand-in.\"\nversion = \"0.1.0\"\napi = \"1\"\nkind = [\"provider\"]\n[capabilities]\npublish = [\"control.*\", \"game.*\"]\n"
    }
    fn enabled(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.on.store(on, Ordering::SeqCst);
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        Readiness::Ready
    }
    fn start(&self, _ctx: PluginCtx) -> Result<(), PluginError> {
        Ok(())
    }
    fn stop(&self, why: StopReason) {
        self.log
            .lock()
            .unwrap()
            .push(format!("telemetry:stop({why:?})"));
    }
}

struct Fx {
    _dir: tempfile::TempDir,
    host: Arc<Host>,
    t: MockTransport,
    path: String,
    registry: Registry,
    b: Bindings,
    virpil: Arc<VirpilPlugin>,
    log: Arc<Mutex<Vec<String>>>,
}

fn state(host: &Host, id: &str) -> PluginState {
    host.list()
        .plugins
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
        .state
}

const BOUND: &str = "[devices]\nformat = 1\n[[devices.device]]\nid = \"3344:0001:ff00/TEST-1\"\n[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"control.gear\"\n";

fn bound() -> DevicesTable {
    store::load(&BOUND.parse().unwrap()).unwrap().0
}

fn samples(streaming: bool) -> Vec<(SignalId, starorg_signals::Sample)> {
    use starorg_plugin_host::bindings::engine::sample;
    let link = if streaming { "streaming" } else { "idle" };
    vec![
        (
            SignalId::of("game.link").unwrap(),
            sample(Value::State(State::key(link)), Source::Game, 0),
        ),
        (
            SignalId::of("control.gear").unwrap(),
            sample(
                Value::State(State {
                    on: Some(true),
                    ..State::key("DOWN")
                }),
                Source::Game,
                0,
            ),
        ),
    ]
}

/// Telemetry and Virpil running, the panel plugged in and described, one binding lit.
fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let t = MockTransport::new();
    let registry = Registry::new(Arc::new(t.clone()));
    let virpil = Arc::new(
        VirpilPlugin::new(registry.clone(), Switch::memory())
            .with_layout(Some(Layout::SYNTHETIC))
            .with_table(Table::parse(TEST_TABLE).unwrap())
            .with_timing(Arc::new(|| 0), Arc::new(|_| {})),
    );
    let mut plugins = Plugins::new();
    plugins.register_builtin(Arc::new(Telemetry {
        on: AtomicBool::new(true),
        log: log.clone(),
    }));
    plugins.register_builtin(virpil.clone());
    let bus = Bus::new();
    let host = Arc::new(Host::with_options(
        plugins.seal().unwrap(),
        bus.clone(),
        HostOptions {
            clock: Some(Arc::new(|| 1_798_000_000)),
            storage_dir: Some(dir.path().to_path_buf()),
            ..HostOptions::default()
        },
    ));
    assert_eq!(state(&host, ID), PluginState::Off, "off by default");
    host.set_enabled(ID, true, false);
    assert_eq!(state(&host, ID), PluginState::Running);
    let path = t.plug_as(0x3344, 0x0001, 0xff00, 1, Some("TEST-1"));
    t.reply(&path, 0x02, &PANEL_REPLY());
    // The joystick interface of the same device is never opened.
    let joystick = t.plug_as(0x3344, 0x0001, 0x0001, 0, Some("TEST-1"));
    registry.scan().unwrap();
    registry.flush();
    assert!(t.take(&joystick).is_empty());
    let dev = registry.devices();
    assert_eq!(dev.len(), 1);
    assert_eq!(dev[0].id.to_string(), DEVICE);
    assert_eq!(dev[0].descriptor.as_ref().unwrap().model, "Test panel");
    let hold = Arc::new(HostHold {
        host: host.clone(),
        provider: TELEMETRY.into(),
    });
    let mut b = Bindings::new(registry.clone(), hold, Arc::new(|| 0)).with_bus(bus);
    b.devices_changed();
    b.set_provider(Provider::Running);
    b.set_table(bound());
    b.on_samples(&samples(true));
    registry.flush();
    let sets = bodies(&t.take(&path));
    // Open: identity request; then the first frame of the binding.
    assert_eq!(sets.len(), 2, "{sets:02x?}");
    assert_eq!(sets[1][0], PANEL_CMD);
    Fx {
        _dir: dir,
        host,
        t,
        path,
        registry,
        b,
        virpil,
        log,
    }
}

fn bodies(events: &[MockEvent]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            MockEvent::Set { report, body } => {
                assert_eq!(*report, 0x02);
                Some(body.clone())
            }
            _ => None,
        })
        .collect()
}

fn just_a_reset(f: &Fx) {
    assert_eq!(bodies(&f.t.take(&f.path)), [reset_body(36)]);
}

#[test]
fn the_manifest_parses_as_a_device_plugin_with_the_one_hid_grant() {
    let m = Manifest::parse(MANIFEST).unwrap();
    assert_eq!(m.id.as_str(), ID);
    assert_eq!(m.kinds, [PluginKind::Device]);
    assert!(m.experimental);
    assert!(m.capabilities.signals.is_empty());
    assert!(m.capabilities.net.is_empty());
    assert!(!m.capabilities.actions);
    assert_eq!(m.capabilities.storage, Some(64 * 1024));
    assert_eq!(m.capabilities.hid.len(), 1);
    let h = &m.capabilities.hid[0];
    assert_eq!((h.vendor, h.usage_page), (0x3344, 0xff00));
    assert_eq!(h.feature_reports, [0x02]);
    assert_eq!(m.depends.requires.len(), 1);
    assert!(!m.depends.holds);
}

#[test]
fn the_host_graph_seals_with_telemetry_and_refuses_without_it() {
    let t = MockTransport::new();
    let registry = Registry::new(Arc::new(t));
    let mut alone = Plugins::new();
    alone.register_builtin(Arc::new(VirpilPlugin::new(registry, Switch::memory())));
    assert!(alone.seal().is_err(), "requires a telemetry provider");
}

#[test]
fn release_on_plugin_stop() {
    let f = fx();
    f.host.set_enabled(ID, false, false);
    assert_eq!(state(&f.host, ID), PluginState::Off);
    just_a_reset(&f);
    // The driver is gone: a scan opens nothing.
    f.registry.scan().unwrap();
    assert!(f.t.take(&f.path).is_empty());
}

#[test]
fn release_on_pause_when_telemetry_stops() {
    let f = fx();
    let r = f.host.set_enabled(TELEMETRY, false, true);
    assert!(
        matches!(state(&f.host, ID), PluginState::Waiting(_)),
        "{r:?}"
    );
    just_a_reset(&f);
}

#[test]
fn release_on_unbind() {
    let mut f = fx();
    f.b.set_table(DevicesTable::new());
    just_a_reset(&f);
}

#[test]
fn release_on_game_exit() {
    let mut f = fx();
    f.b.on_samples(&samples(false));
    f.registry.flush();
    just_a_reset(&f);
}

#[test]
fn release_on_quit_before_the_provider_stops() {
    let mut f = fx();
    f.b.shutdown();
    just_a_reset(&f);
    f.host.shutdown();
    // The driver's own stop finds nothing left to give back.
    let rest = f.t.take(&f.path);
    assert!(rest.is_empty(), "{rest:?}");
    assert!(
        f.log
            .lock()
            .unwrap()
            .contains(&"telemetry:stop(AppExit)".to_string())
    );
}

#[test]
fn a_crash_then_a_new_run_resets_first() {
    // The app dies with a frame showing: no release. The next run's open resets first.
    let f = fx();
    let marker_dir = f._dir.path().to_path_buf();
    drop(f.b);
    // Without a release: the transport stays, the registry is simply forgotten.
    let t = f.t.clone();
    let path = f.path.clone();
    std::mem::forget(f.registry);
    std::mem::forget(f.host);
    let _ = f.virpil.diagnostics();
    let registry = Registry::new(Arc::new(t.clone()));
    let virpil = Arc::new(
        VirpilPlugin::new(registry.clone(), Switch::memory())
            .with_layout(Some(Layout::SYNTHETIC))
            .with_table(Table::parse(TEST_TABLE).unwrap())
            .with_timing(Arc::new(|| 0), Arc::new(|_| {})),
    );
    let mut plugins = Plugins::new();
    plugins.register_builtin(Arc::new(Telemetry {
        on: AtomicBool::new(true),
        log: Arc::default(),
    }));
    plugins.register_builtin(virpil);
    let host = Host::with_options(
        plugins.seal().unwrap(),
        Bus::new(),
        HostOptions {
            clock: Some(Arc::new(|| 1_798_000_000)),
            storage_dir: Some(marker_dir),
            ..HostOptions::default()
        },
    );
    host.set_enabled(ID, true, false);
    t.take(&path);
    registry.scan().unwrap();
    registry.flush();
    let sets = bodies(&t.take(&path));
    assert_eq!(sets[0], reset_body(36), "{sets:02x?}");
    assert_eq!(sets[1][0], 0xa1, "then the identity read");
}
