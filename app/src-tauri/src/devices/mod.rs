//! Device lights in the app (docs/plans/specs/v2-devices-and-bindings.md, D12 to D18): one
//! [`starorg_devices::Registry`] and one binding engine per backend, behind the
//! [`crate::contract::devices`] commands.
//!
//! - **Off unless turned on.** `[experimental] devices` is the switch of the one device
//!   plugin (Virpil LEDs, `com.voidput.virpil`). While it is off no thread lights anything and
//!   no device is scanned; a build without the `virpil` feature, and the Store build, have no
//!   device plugin at all (a stand-in row says why).
//! - **Threads.** The engine ([`starorg_plugin_host::bindings::Bindings`]) lives on its own
//!   thread, the pump, and is reached only through a channel: nothing locks it, so nothing can
//!   lock it under the plugin host's sink. A second thread, the tick, scans every 2 s while
//!   the Devices screen is open or a binding exists, follows the streamed channel's profile
//!   and Live telemetry's state.
//! - **Exit.** [`DevicesRuntime::shutdown`] releases every device before the plugin host
//!   stops its plugins (`crate::run`).
//! - **Profile lock.** One mutex per channel, taken by every binding change and by
//!   `save_profile`, so the two never lose each other's change.

pub mod layout;
pub mod ops;
pub mod rules;
pub mod view;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use starorg_devices::{DeviceId, Interface, IoError, OutputId, RawIo, Registry, Transport};
use starorg_plugin_api::{Availability, Unavailable};
use starorg_plugin_host::bindings::{
    Bindings, DeviceMode, DevicesTable, HOLDER, HoldPort, Provider,
};
use starorg_signals::Bus;

use crate::contract::devices::DeviceBackend;
use crate::contract::devices::{DeviceProviderState, DevicesAvailability, DevicesEvent};
use crate::contract::types::ChannelRef;
use crate::plugins::{BackendLink, TELEMETRY_ID};

/// The device plugin's id: Virpil LEDs, the switch `[experimental] devices` in 2.0.
pub const VIRPIL_ID: &str = "com.voidput.virpil";
/// Its manifest, compiled into every build (a stand-in carries it where the crate is not
/// linked).
pub const VIRPIL_MANIFEST: &str =
    include_str!("../../../../crates/starorg-plugin-virpil/plugin.toml");

/// How often the registry is scanned while the screen is open or a binding exists.
pub const SCAN_EVERY: Duration = Duration::from_secs(2);
/// The screen counts as open this long after its last `devices_list`.
pub const SCREEN_OPEN: Duration = Duration::from_secs(6);
/// At most this often a [`DevicesEvent`] goes to the window (5 a second).
pub const EVENT_GAP: Duration = Duration::from_millis(200);
/// How long a command waits for the engine's answer (a Test).
pub const ASK: Duration = Duration::from_secs(3);
/// The pump wakes at least this often to read its commands.
pub const PUMP_STEP: Duration = Duration::from_millis(100);

/// `[experimental] devices` in `config.toml`: off unless set (the default is stored as no key).
pub fn switch_of(cfg: &starorg_core::config::Config) -> bool {
    cfg.extra
        .get("experimental")
        .and_then(|t| t.as_table())
        .and_then(|t| t.get("devices"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

/// Sets `[experimental] devices`, keeping the table's other keys. Off removes the key.
pub fn set_switch(cfg: &mut starorg_core::config::Config, on: bool) {
    let entry = cfg
        .extra
        .entry("experimental")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let t = entry.as_table_mut().expect("made a table above");
    if on {
        t.insert("devices".into(), toml::Value::Boolean(true));
    } else {
        t.remove("devices");
    }
    if t.is_empty() {
        cfg.extra.remove("experimental");
    }
}

/// Whether this build has a device plugin: the `virpil` feature, not the Store flavour.
pub fn availability() -> Availability {
    if cfg!(feature = "store") {
        Availability::Unavailable(Unavailable::StoreBuild)
    } else if cfg!(feature = "virpil") {
        Availability::Available
    } else {
        Availability::Unavailable(Unavailable::NotInThisBuild)
    }
}

pub fn availability_name(a: &Availability) -> DevicesAvailability {
    match a {
        Availability::Available => DevicesAvailability::Available,
        Availability::Unavailable(Unavailable::StoreBuild) => DevicesAvailability::StoreBuild,
        Availability::Unavailable(_) => DevicesAvailability::NotInThisBuild,
    }
}

/// A transport that finds nothing: every build without the HID transport.
pub struct NoDevices;

impl Transport for NoDevices {
    fn enumerate(&self) -> Result<Vec<Interface>, IoError> {
        Ok(Vec::new())
    }

    fn open(&self, _iface: &Interface) -> Result<Box<dyn RawIo>, IoError> {
        Err(IoError::Gone)
    }
}

/// The registry over the system's HID devices: the `virpil` build outside the Store flavour,
/// else one that finds nothing (the default and the Store builds never link `hidapi`).
pub fn system_registry() -> Registry {
    #[cfg(all(feature = "virpil", not(feature = "store")))]
    if let Ok(t) = starorg_devices::hid::HidTransport::new() {
        return Registry::new(Arc::new(t));
    }
    Registry::new(Arc::new(NoDevices))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where [`DevicesEvent`]s go.
pub type DevicesSink = Arc<dyn Fn(&DevicesEvent) + Send + Sync>;

/// The engine's hold on the telemetry stream: the Plugins list shows it (`host:bindings`),
/// and the stream itself follows the background sync, which asks
/// [`DevicesRuntime::wants_stream`].
struct AppHold {
    link: BackendLink,
    wants: Arc<AtomicBool>,
}

impl HoldPort for AppHold {
    fn set_hold(&self, on: bool) -> Result<(), String> {
        let b = crate::plugins::backend(&self.link).ok_or("the app is not ready")?;
        let r = b.plugins_host().set_hold(TELEMETRY_ID, HOLDER, on);
        if r.is_ok() && self.wants.swap(on, Ordering::SeqCst) != on {
            // Off the engine's thread: a stream start reads the game's schema.
            let _ = std::thread::Builder::new()
                .name("devices-stream-sync".into())
                .spawn(move || {
                    let _ = b.telemetry_bridge_sync();
                });
        }
        r
    }
}

enum Msg {
    Table(Box<DevicesTable>),
    Provider(Provider),
    Devices,
    Test(DeviceId, OutputId, Sender<Result<(), String>>),
    /// Answered once everything sent before it is applied and published.
    Sync(Sender<()>),
    Shutdown(Sender<()>),
}

/// What the pump last saw, for the screen.
#[derive(Default)]
struct View {
    modes: HashMap<DeviceId, DeviceMode>,
    testing: Vec<(DeviceId, OutputId)>,
}

struct Inner {
    registry: Registry,
    bus: Bus,
    link: Mutex<BackendLink>,
    pump: Mutex<Option<(Sender<Msg>, JoinHandle<()>)>>,
    tick: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
    view: Mutex<View>,
    /// The channel whose table the engine has.
    driving: Mutex<Option<ChannelRef>>,
    provider: Mutex<Option<Provider>>,
    /// The engine's table has a device: scan with the screen closed too.
    table_devices: AtomicBool,
    screen_at: Mutex<Option<Instant>>,
    wants: Arc<AtomicBool>,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    sink: Mutex<Option<DevicesSink>>,
    emitted: Mutex<Option<Instant>>,
    /// An event held back by [`EVENT_GAP`], sent by the pump's next round.
    pending: AtomicBool,
    /// Layout imports previewed and not yet confirmed, by token (the newest few).
    imports: Mutex<Vec<(String, Pending)>>,
    next_token: std::sync::atomic::AtomicU64,
    closed: AtomicBool,
    #[cfg(feature = "virpil")]
    virpil: std::sync::OnceLock<Arc<starorg_plugin_virpil::VirpilPlugin>>,
}

impl Inner {
    fn emit(&self, reason: &str) {
        let now = Instant::now();
        {
            let mut last = lock(&self.emitted);
            if last.is_some_and(|t| now.duration_since(t) < EVENT_GAP) {
                self.pending.store(true, Ordering::SeqCst);
                return;
            }
            *last = Some(now);
        }
        self.pending.store(false, Ordering::SeqCst);
        let sink = lock(&self.sink).clone();
        if let Some(s) = sink {
            s(&DevicesEvent {
                reason: reason.into(),
            });
        }
    }

    fn send(&self, m: Msg) -> bool {
        lock(&self.pump)
            .as_ref()
            .is_some_and(|(tx, _)| tx.send(m).is_ok())
    }
}

/// A previewed layout import: which channel and device, and the bindings it brings.
#[derive(Clone)]
pub struct Pending {
    pub channel: ChannelRef,
    pub device: DeviceId,
    pub bindings: Vec<starorg_plugin_host::bindings::Binding>,
}

/// Previews kept at once; an older one has to be read again.
const IMPORTS_KEPT: usize = 4;

/// The device registry, the engine's thread and the tick, for one backend.
pub struct DevicesRuntime {
    inner: Arc<Inner>,
}

impl DevicesRuntime {
    /// Nothing runs until [`Self::tick`] finds the switch on.
    pub fn new(registry: Registry, bus: Bus) -> Self {
        let inner = Arc::new(Inner {
            registry: registry.clone(),
            bus,
            link: Mutex::new(BackendLink::default()),
            pump: Mutex::new(None),
            tick: Mutex::new(None),
            view: Mutex::new(View::default()),
            driving: Mutex::new(None),
            provider: Mutex::new(None),
            table_devices: AtomicBool::new(false),
            screen_at: Mutex::new(None),
            wants: Arc::new(AtomicBool::new(false)),
            locks: Mutex::new(HashMap::new()),
            sink: Mutex::new(None),
            emitted: Mutex::new(None),
            pending: AtomicBool::new(false),
            imports: Mutex::new(Vec::new()),
            next_token: std::sync::atomic::AtomicU64::new(1),
            closed: AtomicBool::new(false),
            #[cfg(feature = "virpil")]
            virpil: std::sync::OnceLock::new(),
        });
        let weak: Weak<Inner> = Arc::downgrade(&inner);
        registry.set_on_change(Arc::new(move || {
            if let Some(i) = weak.upgrade() {
                i.send(Msg::Devices);
                i.emit("devices");
            }
        }));
        Self { inner }
    }

    pub fn registry(&self) -> &Registry {
        &self.inner.registry
    }

    /// Where [`DevicesEvent`]s go (the window, set in `setup`).
    pub fn set_sink(&self, sink: DevicesSink) {
        *lock(&self.inner.sink) = Some(sink);
    }

    /// The Virpil plugin this backend registered (its diagnostics and "Try this device").
    #[cfg(feature = "virpil")]
    pub fn set_virpil(&self, p: Arc<starorg_plugin_virpil::VirpilPlugin>) {
        let _ = self.inner.virpil.set(p);
    }

    #[cfg(feature = "virpil")]
    pub fn virpil(&self) -> Option<&Arc<starorg_plugin_virpil::VirpilPlugin>> {
        self.inner.virpil.get()
    }

    /// The backend is shared now: the tick thread starts (it does nothing while the switch is
    /// off). A second call changes nothing.
    pub fn attach(&self, link: BackendLink) {
        *lock(&self.inner.link) = link.clone();
        let mut tick = lock(&self.inner.tick);
        if tick.is_some() || self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        let (tx, rx) = channel::<()>();
        let weak = Arc::downgrade(&self.inner);
        let join = std::thread::Builder::new()
            .name("devices-tick".into())
            .spawn(move || tick_loop(weak, link, rx))
            .expect("start the devices tick thread");
        *tick = Some((tx, join));
    }

    pub fn attached(&self) -> bool {
        lock(&self.inner.tick).is_some()
    }

    /// Asks the tick thread for a round now (the switch or a table changed).
    pub fn wake(&self) {
        if let Some((tx, _)) = lock(&self.inner.tick).as_ref() {
            let _ = tx.send(());
        }
    }

    /// The Devices screen asked for the list: scans run while it is open. `true` when it was
    /// closed until now.
    pub fn screen_seen(&self) -> bool {
        let mut at = lock(&self.inner.screen_at);
        let was_open = at.is_some_and(|t| t.elapsed() < SCREEN_OPEN);
        *at = Some(Instant::now());
        !was_open
    }

    fn screen_open(&self) -> bool {
        lock(&self.inner.screen_at).is_some_and(|t| t.elapsed() < SCREEN_OPEN)
    }

    /// The channel's profile lock (`install/channel`).
    pub fn profile_lock(&self, ch: &ChannelRef) -> Arc<Mutex<()>> {
        let key = format!("{}/{}", ch.install, ch.channel);
        lock(&self.inner.locks).entry(key).or_default().clone()
    }

    /// Keeps a previewed import until it is confirmed; returns its token.
    pub fn keep_import(&self, p: Pending) -> String {
        let n = self.inner.next_token.fetch_add(1, Ordering::SeqCst);
        let token = format!("layout-{n}");
        let mut list = lock(&self.inner.imports);
        list.push((token.clone(), p));
        while list.len() > IMPORTS_KEPT {
            list.remove(0);
        }
        token
    }

    /// The previewed import of this token (taken: a token is used once).
    pub fn take_import(&self, token: &str) -> Option<Pending> {
        let mut list = lock(&self.inner.imports);
        let i = list.iter().position(|(t, _)| t == token)?;
        Some(list.remove(i).1)
    }

    /// The engine has a binding on an open device: the telemetry stream should run.
    pub fn wants_stream(&self) -> bool {
        self.inner.wants.load(Ordering::SeqCst)
    }

    /// The channel whose lights drive the devices now.
    pub fn driving(&self) -> Option<ChannelRef> {
        lock(&self.inner.driving).clone()
    }

    /// The engine's mode of each device with bindings, as of its last round.
    pub fn modes(&self) -> HashMap<DeviceId, DeviceMode> {
        lock(&self.inner.view).modes.clone()
    }

    /// Outputs lit by Test now.
    pub fn testing(&self, id: &DeviceId) -> Vec<OutputId> {
        lock(&self.inner.view)
            .testing
            .iter()
            .filter(|(d, _)| d == id)
            .map(|(_, o)| o.clone())
            .collect()
    }

    pub fn running(&self) -> bool {
        lock(&self.inner.pump).is_some()
    }

    /// A channel's table changed: the engine takes it when it drives that channel.
    pub fn table_changed(&self, ch: &ChannelRef, table: &DevicesTable) {
        if lock(&self.inner.driving).as_ref() == Some(ch) {
            self.inner
                .table_devices
                .store(!table.devices.is_empty(), Ordering::SeqCst);
            self.inner.send(Msg::Table(Box::new(table.clone())));
        }
        self.inner.emit("devices");
    }

    /// Waits until the engine has applied everything sent before (the screen's first look
    /// after a round). Returns at once while the engine is off.
    pub fn sync(&self) {
        let (tx, rx) = channel();
        if self.inner.send(Msg::Sync(tx)) {
            let _ = rx.recv_timeout(ASK);
        }
    }

    /// Lights one output white for 2 s through the engine (its frame goes through the grant
    /// and the write cap like any other).
    pub fn test(&self, id: &DeviceId, output: &OutputId) -> Result<(), String> {
        let (tx, rx) = channel();
        if !self.inner.send(Msg::Test(id.clone(), output.clone(), tx)) {
            return Err("Device lights are off.".into());
        }
        let r = rx
            .recv_timeout(ASK)
            .unwrap_or_else(|_| Err("the device did not answer in time".into()));
        self.inner.emit("outputs");
        r
    }

    /// One round: start or stop the engine with the switch, follow the streamed channel and
    /// Live telemetry, scan while the screen is open or a binding exists. The tick thread
    /// calls it every 2 s; the screen's first `devices_list` calls it at once.
    /// Returns whether the engine runs now.
    pub fn tick<B: DeviceBackend + ?Sized>(&self, b: &B) -> bool {
        if self.inner.closed.load(Ordering::SeqCst) {
            return false;
        }
        if !(b.devices_switch() && b.devices_availability() == DevicesAvailability::Available) {
            self.stop_pump();
            return false;
        }
        self.ensure_pump();
        let ch = b.devices_engine_channel();
        let changed = {
            let mut d = lock(&self.inner.driving);
            let changed = *d != ch;
            *d = ch.clone();
            changed
        };
        if changed {
            let table = ch
                .as_ref()
                .map(|c| ops::engine_table(b, c))
                .unwrap_or_default();
            self.inner
                .table_devices
                .store(!table.devices.is_empty(), Ordering::SeqCst);
            self.inner.send(Msg::Table(Box::new(table)));
        }
        let p = match b.devices_provider().state {
            DeviceProviderState::Running => Provider::Running,
            _ => Provider::NotRunning,
        };
        let sent = {
            let mut last = lock(&self.inner.provider);
            let fresh = *last != Some(p);
            *last = Some(p);
            fresh
        };
        if sent {
            self.inner.send(Msg::Provider(p));
            self.inner.emit("devices");
        }
        if self.screen_open() || self.inner.table_devices.load(Ordering::SeqCst) {
            let _ = self.inner.registry.scan();
        }
        true
    }

    fn ensure_pump(&self) {
        let mut pump = lock(&self.inner.pump);
        if pump.is_some() {
            return;
        }
        let hold = Arc::new(AppHold {
            link: lock(&self.inner.link).clone(),
            wants: self.inner.wants.clone(),
        });
        let start = Instant::now();
        let mut engine = Bindings::new(
            self.inner.registry.clone(),
            hold,
            Arc::new(move || start.elapsed().as_millis() as u64),
        )
        .with_bus(self.inner.bus.clone());
        engine.devices_changed();
        let (tx, rx) = channel();
        let weak = Arc::downgrade(&self.inner);
        let join = std::thread::Builder::new()
            .name("devices-pump".into())
            .spawn(move || pump_loop(engine, rx, weak))
            .expect("start the devices engine thread");
        *pump = Some((tx, join));
        // A new engine starts from nothing: the table and the provider are sent again.
        *lock(&self.inner.driving) = None;
        *lock(&self.inner.provider) = None;
    }

    /// The switch went off (or the app quits): every device is released, the hold dropped,
    /// the engine's thread ends.
    fn stop_pump(&self) {
        let taken = lock(&self.inner.pump).take();
        if let Some((tx, join)) = taken {
            let (reply, answer) = channel();
            if tx.send(Msg::Shutdown(reply)).is_ok() {
                let _ = answer.recv_timeout(Duration::from_secs(5));
            }
            drop(tx);
            let _ = join.join();
            *lock(&self.inner.view) = View::default();
            *lock(&self.inner.driving) = None;
            *lock(&self.inner.provider) = None;
            self.inner.table_devices.store(false, Ordering::SeqCst);
            self.inner.emit("devices");
        }
    }

    /// App exit: the engine releases every device (before the plugin host stops Live
    /// telemetry and the device plugin), the tick ends, the registry closes every device.
    /// Nothing starts again.
    pub fn shutdown(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        if let Some((tx, join)) = lock(&self.inner.tick).take() {
            drop(tx);
            let _ = join.join();
        }
        self.stop_pump();
        self.inner.registry.shutdown();
    }
}

impl Drop for DevicesRuntime {
    fn drop(&mut self) {
        // The pump holds only a weak reference to the runtime; ending it releases the devices
        // it lit. The tick ends when its sender goes.
        self.inner.closed.store(true, Ordering::SeqCst);
        lock(&self.inner.tick).take();
        self.stop_pump();
    }
}

fn tick_loop(weak: Weak<Inner>, link: BackendLink, rx: Receiver<()>) {
    // While devices are off the tick sleeps until it is woken (the switch changed, the screen
    // asked): nothing is read every 2 s, not even the switch.
    let mut active = true;
    loop {
        let woke = if active {
            rx.recv_timeout(SCAN_EVERY)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match woke {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(inner) = weak.upgrade() else { return };
        if inner.closed.load(Ordering::SeqCst) {
            return;
        }
        drop(inner);
        if let Some(b) = crate::plugins::backend(&link) {
            active = b.devices_runtime().tick(b.as_ref());
        }
    }
}

fn pump_loop(mut engine: Bindings, rx: Receiver<Msg>, weak: Weak<Inner>) {
    loop {
        let mut handled = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Table(t)) => engine.set_table(*t),
                Ok(Msg::Provider(p)) => engine.set_provider(p),
                Ok(Msg::Devices) => engine.devices_changed(),
                Ok(Msg::Test(id, out, reply)) => {
                    let r = engine.test_output(&id, &out);
                    // The screen reads "testing" right after the answer.
                    if let Some(inner) = weak.upgrade() {
                        publish(&engine, &inner);
                    }
                    let _ = reply.send(r);
                }
                Ok(Msg::Sync(reply)) => {
                    if let Some(inner) = weak.upgrade() {
                        publish(&engine, &inner);
                    }
                    let _ = reply.send(());
                }
                Ok(Msg::Shutdown(reply)) => {
                    engine.shutdown();
                    let _ = reply.send(());
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    engine.shutdown();
                    return;
                }
            }
            handled = true;
        }
        if handled && let Some(inner) = weak.upgrade() {
            publish(&engine, &inner);
        }
        engine.pump(PUMP_STEP);
        let Some(inner) = weak.upgrade() else {
            engine.shutdown();
            return;
        };
        publish(&engine, &inner);
    }
}

/// What the engine shows now, for the screen; an event when it changed.
fn publish(engine: &Bindings, inner: &Inner) {
    let modes: HashMap<DeviceId, DeviceMode> = engine
        .engine()
        .table()
        .devices
        .iter()
        .filter_map(|e| engine.engine().mode(&e.id).map(|m| (e.id.clone(), m)))
        .collect();
    let testing = engine.testing();
    let changed = {
        let mut v = lock(&inner.view);
        let changed = v.modes != modes || v.testing != testing;
        v.modes = modes;
        v.testing = testing;
        changed
    };
    if changed {
        inner.emit("outputs");
    } else if inner.pending.load(Ordering::SeqCst) {
        inner.emit("devices");
    }
}

/// The diagnostics report's Devices section (V9): the switch, and per device its id without
/// the serial, state, units, bound lights and the driver's own lines. Never a serial, a
/// label, a path or a value.
pub fn diagnostics_section<B: DeviceBackend + ?Sized>(b: &B) -> String {
    use std::fmt::Write as _;
    let rt = b.devices_runtime();
    let mut out = format!(
        "## Devices\nswitch {}, {}\n",
        if b.devices_switch() { "on" } else { "off" },
        match b.devices_availability() {
            DevicesAvailability::Available => "available",
            DevicesAvailability::NotInThisBuild => "not in this build",
            DevicesAvailability::StoreBuild => "not in the Store build",
        }
    );
    for d in rt.registry().devices() {
        let _ = write!(
            out,
            "{}: {}, {} unit(s)",
            d.id.model(),
            d.state.as_str(),
            d.connected
        );
        if let Some(s) = b.devices_support(&d.id) {
            let _ = write!(
                out,
                "; {} {}, model {}, {} LEDs, report length {}, frames {}, resets {}, last error {}",
                s.plugin,
                serde_json::to_value(s.status)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                s.model.as_deref().unwrap_or("none"),
                s.leds,
                s.report_len.map_or("none".to_string(), |l| l.to_string()),
                s.frames,
                s.resets,
                s.last_error.as_deref().unwrap_or("none"),
            );
        }
        out.push('\n');
    }
    out.push('\n');
    out
}

/// The Virpil card of a device (V9): what the driver's table says about it and its counters.
/// No serial: the diagnostics are keyed by the id without it.
#[cfg(feature = "virpil")]
pub fn virpil_support(
    rt: &DevicesRuntime,
    id: &DeviceId,
) -> Option<crate::contract::devices::DeviceSupport> {
    use crate::contract::devices::{DeviceSupport, DeviceSupportStatus};
    if id.vendor != rules::VIRPIL_VENDOR {
        return None;
    }
    let p = rt.virpil()?;
    let key = id.model().to_string();
    let diag = p
        .diagnostics()
        .into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, d)| d)
        .unwrap_or_default();
    Some(DeviceSupport {
        plugin: VIRPIL_ID.into(),
        status: match diag.status {
            "measured" => DeviceSupportStatus::Measured,
            "untested" => DeviceSupportStatus::Untested,
            "no_leds" => DeviceSupportStatus::NoLeds,
            _ => DeviceSupportStatus::Unknown,
        },
        model: diag.model,
        leds: diag.leds as u32,
        report_len: diag.report_len,
        frames: diag.frames,
        resets: diag.resets,
        last_error: diag.last_error.map(str::to_owned),
        tried: p.tried(id),
        lights_work: p.lights_work(),
    })
}

/// "Try this device" answered: an untested Virpil model is driven from now on (this run).
#[cfg(feature = "virpil")]
pub fn virpil_set_tried(
    rt: &DevicesRuntime,
    id: &DeviceId,
    on: bool,
) -> crate::contract::types::CmdResult<()> {
    let p = rt
        .virpil()
        .filter(|_| id.vendor == rules::VIRPIL_VENDOR)
        .ok_or_else(|| ops::invalid("This device has nothing to try."))?;
    p.set_tried(id, on);
    Ok(())
}
