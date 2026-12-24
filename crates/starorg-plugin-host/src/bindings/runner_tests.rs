//! D10, D11 and D18 with a real host, the real bus and the mock device. Synthetic ids only.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use starorg_devices::mock::{MockEvent, MockTransport};
use starorg_devices::{OutputState, Registry};
use starorg_signals::{Batch, Bus, Family, SignalId, Source, State, Value};

use super::engine::sample;
use super::store::{self, DevicesTable};
use super::{Bindings, HOLDER, HostHold, Provider};
use crate::testing::{Log, Scripted, manifest};
use crate::{Host, Registry as Plugins};

const TELEMETRY: &str = "com.example.telemetry";
const LIGHTS: &str = "com.example.lights";

fn table(text: &str) -> DevicesTable {
    store::load(&text.parse().unwrap()).unwrap().0
}

const PANEL_TABLE: &str = "[devices]\nformat = 1\n[[devices.device]]\nid = \"ffff:0001:ff00/SN-0001\"\n[[devices.device.binding]]\noutput = \"led.0\"\nsignal = \"control.gear\"\n";

struct Fx {
    log: Log,
    host: Arc<Host>,
    t: MockTransport,
    panel: String,
    registry: Registry,
    b: Bindings,
    now: Arc<AtomicU64>,
    bus: Bus,
}

fn fx() -> Fx {
    let log = Log::default();
    let telemetry = Scripted::new(
        manifest(
            TELEMETRY,
            "provider",
            &[],
            false,
            "[capabilities]\npublish = [\"control.*\", \"game.*\"]\n",
        ),
        &log,
    );
    telemetry.set_switch(true);
    let mut r = Plugins::new();
    r.register_builtin(telemetry);
    let bus = Bus::new();
    let host = Arc::new(Host::with_clock(
        r.seal().unwrap(),
        bus.clone(),
        Arc::new(|| 1_798_000_000),
    ));
    log.take();
    let t = MockTransport::new();
    let registry = Registry::new(Arc::new(t.clone()));
    registry.add_driver(t.driver(LIGHTS)).unwrap();
    let panel = t.plug_panel();
    registry.scan().unwrap();
    registry.flush();
    t.take(&panel);
    let now = Arc::new(AtomicU64::new(0));
    let c = now.clone();
    let hold = Arc::new(HostHold {
        host: host.clone(),
        provider: TELEMETRY.into(),
    });
    let mut b = Bindings::new(
        registry.clone(),
        hold,
        Arc::new(move || c.load(Ordering::SeqCst)),
    )
    .with_bus(bus.clone());
    b.devices_changed();
    b.set_provider(Provider::Running);
    Fx {
        log,
        host,
        t,
        panel,
        registry,
        b,
        now,
        bus,
    }
}

fn held_by(host: &Host) -> Vec<String> {
    host.list()
        .plugins
        .iter()
        .find(|p| p.id == TELEMETRY)
        .unwrap()
        .held_by
        .clone()
}

fn streaming_gear_down() -> Vec<(SignalId, starorg_signals::Sample)> {
    vec![
        (
            SignalId::of("game.link").unwrap(),
            sample(Value::State(State::key("streaming")), Source::Game, 0),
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

#[test]
fn the_first_binding_on_an_open_device_takes_the_hold_and_the_last_unplug_drops_it() {
    let mut f = fx();
    assert!(held_by(&f.host).is_empty());
    // A stored binding for a device that is not plugged in holds nothing.
    f.b.set_table(table(&PANEL_TABLE.replace("SN-0001", "SN-0002")));
    assert!(!f.b.holding());
    assert!(held_by(&f.host).is_empty());
    f.b.set_table(table(PANEL_TABLE));
    assert!(f.b.holding());
    assert_eq!(held_by(&f.host), [HOLDER]);
    f.t.unplug(&f.panel);
    f.registry.scan().unwrap();
    f.b.devices_changed();
    assert!(!f.b.holding());
    assert!(held_by(&f.host).is_empty());
    // The hold never switched the provider on or off.
    assert!(f.log.take().iter().all(|l| !l.contains("set_enabled")));
}

#[test]
fn replay_lights_nothing_unless_the_device_accepts_it() {
    let mut f = fx();
    f.b.set_table(table(PANEL_TABLE));
    let replay: Vec<_> = streaming_gear_down()
        .into_iter()
        .map(|(id, mut s)| {
            s.source = Source::Replay;
            (id, s)
        })
        .collect();
    f.b.on_samples(&replay);
    f.registry.flush();
    assert!(f.t.frames(&f.panel).is_empty());
    let accepting = PANEL_TABLE.replace(
        "SN-0001\"\n",
        "SN-0001\"\naccept = [\"game\", \"replay\"]\n",
    );
    f.b.set_table(table(&accepting));
    f.registry.flush();
    let frames = f.t.frames(&f.panel);
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0][0].1,
        OutputState::Colour(starorg_devices::Rgb8::new(0, 255, 0))
    );
}

#[test]
fn release_on_last_unbind_on_plugin_stop_and_on_exit_before_the_provider_stops() {
    let mut f = fx();
    f.b.set_table(table(PANEL_TABLE));
    f.b.on_samples(&streaming_gear_down());
    f.registry.flush();
    assert_eq!(f.t.frames(&f.panel).len(), 1);
    // Last unbind.
    f.b.set_table(DevicesTable::new());
    assert!(f.t.take(&f.panel).contains(&MockEvent::Release));
    assert!(!f.b.holding());
    // Plugin stop: the app removes its driver; the registry releases its devices.
    f.b.set_table(table(PANEL_TABLE));
    f.registry.flush();
    f.t.take(&f.panel);
    f.registry.remove_driver(LIGHTS);
    assert!(f.t.take(&f.panel).contains(&MockEvent::Release));
    f.b.devices_changed();
    assert!(!f.b.holding());
    // Exit: devices first, then the host stops the provider.
    f.registry.add_driver(f.t.driver(LIGHTS)).unwrap();
    f.registry.scan().unwrap();
    f.b.devices_changed();
    f.registry.flush();
    f.t.take(&f.panel);
    f.b.shutdown();
    assert!(f.t.take(&f.panel).contains(&MockEvent::Release));
    assert!(f.log.take().iter().all(|l| !l.contains("stop")));
    assert!(held_by(&f.host).is_empty());
    f.host.shutdown();
    assert_eq!(f.log.take(), ["telemetry:stop(AppExit)"]);
    // Nothing is sent after the exit release.
    f.b.on_samples(&streaming_gear_down());
    f.registry.flush();
    assert!(f.t.take(&f.panel).is_empty());
}

#[test]
fn the_provider_stopping_releases_and_its_return_relights() {
    let mut f = fx();
    f.b.set_table(table(PANEL_TABLE));
    f.b.on_samples(&streaming_gear_down());
    f.registry.flush();
    f.t.take(&f.panel);
    f.b.set_provider(Provider::NotRunning);
    assert_eq!(f.t.take(&f.panel).last(), Some(&MockEvent::Release));
    f.b.set_provider(Provider::Running);
    f.registry.flush();
    assert_eq!(f.t.frames(&f.panel).len(), 1);
}

#[test]
fn values_from_the_bus_reach_the_device_and_blink_edges_wake_the_pump() {
    let mut f = fx();
    f.b.set_table(table(PANEL_TABLE));
    let publisher = f
        .bus
        .publisher("com.example.telemetry", &[Family::Control, Family::Game])
        .unwrap();
    let epoch = publisher.begin(Source::Game, 0);
    let mut batch = Batch::new();
    batch
        .set(
            SignalId::of("game.link").unwrap(),
            Value::State(State::key("streaming")),
        )
        .set(
            SignalId::of("control.gear").unwrap(),
            Value::State(State {
                caution: true,
                ..State::key("DEPLOYING")
            }),
        );
    publisher.publish(epoch, Source::Game, 0, batch);
    f.b.pump(Duration::from_millis(200));
    f.registry.flush();
    let amber = OutputState::Colour(starorg_devices::Rgb8::new(255, 170, 0));
    let frames = f.t.frames(&f.panel);
    assert_eq!(frames.last().unwrap()[0].1, amber);
    // Slow blink: the next edge is at 500 ms on the engine's clock.
    assert_eq!(f.b.next_edge(), Some(500));
    f.now.store(500, Ordering::SeqCst);
    f.b.pump(Duration::from_millis(1));
    f.registry.flush();
    assert_eq!(f.t.frames(&f.panel).last().unwrap()[0].1, OutputState::Off);
}

/// Review finding: `held` was set even when the host refused the hold, so the engine never
/// asked again.
#[test]
fn a_refused_hold_is_not_counted_and_is_asked_again() {
    let mut f = fx();
    let refused = Arc::new(HostHold {
        host: f.host.clone(),
        provider: "com.example.nobody".into(),
    });
    let mut b = Bindings::new(f.registry.clone(), refused, Arc::new(|| 0)).with_bus(f.bus.clone());
    b.devices_changed();
    b.set_provider(Provider::Running);
    b.set_table(table(PANEL_TABLE));
    assert!(!b.holding(), "the host refused it");
    // The engine of the fixture, through the real provider, holds.
    f.b.set_table(table(PANEL_TABLE));
    assert!(f.b.holding());
}

/// D14: Test lights one output white for 2 s with the game closed and no binding, then gives
/// it back to the device; on a driven device the engine's state comes back.
#[test]
fn test_lights_white_for_two_seconds_then_the_engine_state_returns() {
    let mut f = fx();
    let panel = starorg_devices::DeviceId {
        vendor: 0xffff,
        product: 0x0001,
        usage_page: 0xff00,
        serial: Some("SN-0001".into()),
    };
    let led = |n: u8| starorg_devices::OutputId::new(&format!("led.{n}")).unwrap();
    let white = OutputState::Colour(starorg_devices::Rgb8::new(255, 255, 255));
    // No binding, provider off, game closed: it still lights.
    f.b.set_provider(Provider::NotRunning);
    f.b.test_output(&panel, &led(3)).unwrap();
    f.registry.flush();
    let frames = f.t.frames(&f.panel);
    assert_eq!(frames.last().unwrap()[3].1, white);
    assert_eq!(f.b.testing(), [(panel.clone(), led(3))]);
    assert_eq!(f.b.next_edge(), Some(super::TEST_MS));
    f.now.store(super::TEST_MS, Ordering::SeqCst);
    f.b.step();
    f.registry.flush();
    assert_eq!(
        f.t.frames(&f.panel).last().unwrap()[3].1,
        OutputState::Release
    );
    assert!(f.b.testing().is_empty());
    // A driven output: white for the test, then the engine's green again.
    f.b.set_provider(Provider::Running);
    f.b.set_table(table(PANEL_TABLE));
    f.b.on_samples(&streaming_gear_down());
    f.registry.flush();
    f.t.take(&f.panel);
    f.b.test_output(&panel, &led(0)).unwrap();
    // The write cap (burst 5) is spent by now: the newest frame lands within a retry or two.
    std::thread::sleep(Duration::from_millis(300));
    f.registry.flush();
    assert_eq!(f.t.frames(&f.panel).last().unwrap()[0].1, white);
    f.now.store(2 * super::TEST_MS, Ordering::SeqCst);
    f.b.step();
    std::thread::sleep(Duration::from_millis(300));
    f.registry.flush();
    assert_eq!(
        f.t.frames(&f.panel).last().unwrap()[0].1,
        OutputState::Colour(starorg_devices::Rgb8::new(0, 255, 0))
    );
    // Refused: an output the device does not have, a device that is not connected.
    assert!(f.b.test_output(&panel, &led(42)).is_err());
    f.t.unplug(&f.panel);
    f.registry.scan().unwrap();
    assert!(f.b.test_output(&panel, &led(0)).is_err());
    // Nothing after the exit release.
    f.b.shutdown();
    assert!(f.b.test_output(&panel, &led(0)).is_err());
}
