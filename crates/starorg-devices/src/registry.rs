//! The registry (spec section 4, task D4): which devices are open, the wanted state of every
//! output, and one worker thread per open interface.
//!
//! The engine sets outputs; the registry merges them into the wanted state of the device and
//! marks its workers dirty. A worker takes the latest frame when it gets to it, so a burst of
//! changes becomes one write, and it sends a frame only when it differs from the last one it
//! sent. No device I/O runs on the caller's thread, except `describe` while a device is opened
//! during [`Registry::scan`].
//!
//! Locks: `drivers`, `devices`, `wanted`, `seen` and the callbacks are leaves. No lock is held
//! while the registry waits for a worker, and a worker takes them only for a moment.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::driver::{DeviceDriver, DriverError, DriverSpec, OutputFrame};
use crate::guard::{Guard, MsClock, NEVER, Port, ReportPattern, system_clock};
use crate::id::DeviceId;
use crate::io::{Interface, IoError, Transport};
use crate::kinds::{Descriptor, OutputId, OutputState};

/// How long the registry waits for a driver's `describe`.
pub const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the registry waits for a worker to answer a release, a sync or a close. A worker
/// that does not answer in time is marked `error` and left behind (its thread ends when its
/// driver returns).
pub const ASK_TIMEOUT: Duration = Duration::from_secs(5);
/// Device threads alive per interface path at most when a new one would start: a describe or
/// a driver call that hangs past its timeout leaves its thread behind, and the path is not
/// opened again until that thread ends.
pub const MAX_THREADS_PER_PATH: usize = 1;
/// Devices the registry keeps (seen this session, and wanted states) at most.
pub const MAX_DEVICES: usize = 64;
/// How often a worker tries again after a write was dropped by the cap.
pub const RETRY: Duration = Duration::from_millis(50);
/// `Other` errors in a row before a device is in `Error`.
pub const OTHER_ERRORS: u32 = 3;

/// What the screen says about a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Connected,
    /// Seen this session, not plugged in now. Its wanted state is kept.
    Disconnected,
    /// The OS lists it but refuses to open it (Linux: no udev rule).
    NoAccess,
    /// Another program holds it.
    Busy,
    /// The device stopped answering. Tried again on replug or [`Registry::retry`].
    Error,
    /// The host refused a driver call: a driver bug. The owner should be marked failed.
    Refused,
}

impl DeviceState {
    pub const fn as_str(self) -> &'static str {
        match self {
            DeviceState::Connected => "connected",
            DeviceState::Disconnected => "disconnected",
            DeviceState::NoAccess => "no_access",
            DeviceState::Busy => "busy",
            DeviceState::Error => "error",
            DeviceState::Refused => "refused",
        }
    }
}

/// One device, as the screen and the engine see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceStatus {
    pub id: DeviceId,
    /// The plugin whose driver handles it.
    pub owner: String,
    /// The best state of its units (connected wins).
    pub state: DeviceState,
    /// From the last `describe`.
    pub descriptor: Option<Descriptor>,
    /// Units plugged in and open now. Two identical units with no serial both show its
    /// lights.
    pub connected: usize,
}

/// Called with the owner and a line of ids and counts (never bytes) for the audit list.
pub type RegistryAudit = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// Called after a device came, went or changed state.
pub type ChangeFn = Arc<dyn Fn() + Send + Sync>;

enum Cmd {
    Dirty,
    Release(Sender<()>),
    Sync(Sender<()>),
    Close { release: bool, reply: Sender<()> },
}

struct Instance {
    id: DeviceId,
    owner: String,
    path: String,
    state: DeviceState,
    descriptor: Option<Descriptor>,
    tx: Option<Sender<Cmd>>,
    join: Option<JoinHandle<()>>,
    /// A `Dirty` is waiting in the worker's queue: no second one is posted.
    dirty: Arc<AtomicBool>,
}

struct Inner {
    transport: Arc<dyn Transport>,
    clock: MsClock,
    never: &'static [ReportPattern],
    drivers: Mutex<Vec<DriverSpec>>,
    devices: Mutex<Vec<Instance>>,
    wanted: Mutex<HashMap<DeviceId, BTreeMap<OutputId, OutputState>>>,
    /// Devices seen this session: owner and last descriptor, kept after unplug.
    seen: Mutex<BTreeMap<DeviceId, (String, Option<Descriptor>)>>,
    scan: Mutex<()>,
    audit: Mutex<Option<RegistryAudit>>,
    on_change: Mutex<Option<ChangeFn>>,
    /// Commands posted to workers (a test reads it).
    posted: AtomicU64,
    describe_ms: AtomicU64,
    ask_ms: AtomicU64,
    /// Device threads alive, per interface path.
    threads: Mutex<HashMap<String, Arc<AtomicUsize>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts a device thread for its path while it lives.
struct Alive(Arc<AtomicUsize>);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Inner {
    fn ask_timeout(&self) -> Duration {
        Duration::from_millis(self.ask_ms.load(Ordering::SeqCst))
    }

    fn describe_timeout(&self) -> Duration {
        Duration::from_millis(self.describe_ms.load(Ordering::SeqCst))
    }

    /// A counted slot for a new device thread on `path`, or `None` when too many are alive.
    fn thread_slot(&self, path: &str) -> Option<Alive> {
        let mut t = lock(&self.threads);
        let n = t.entry(path.to_string()).or_default().clone();
        if n.load(Ordering::SeqCst) >= MAX_THREADS_PER_PATH {
            return None;
        }
        n.fetch_add(1, Ordering::SeqCst);
        Some(Alive(n))
    }

    fn changed(&self) {
        let f = lock(&self.on_change).clone();
        if let Some(f) = f {
            f();
        }
    }

    fn audit(&self, owner: &str, what: &str) {
        let f = lock(&self.audit).clone();
        if let Some(f) = f {
            f(owner, what);
        }
    }

    /// The whole frame for one device: every output in descriptor order.
    fn frame(&self, id: &DeviceId, desc: &Descriptor) -> Vec<(OutputId, OutputState)> {
        let wanted = lock(&self.wanted);
        let w = wanted.get(id);
        desc.outputs
            .iter()
            .map(|o| {
                let st = w.and_then(|w| w.get(&o.id)).cloned().unwrap_or_default();
                (o.id.clone(), st)
            })
            .collect()
    }

    fn set_state(&self, path: &str, state: DeviceState) {
        {
            let mut devices = lock(&self.devices);
            if let Some(d) = devices.iter_mut().find(|d| d.path == path) {
                d.state = state;
                if state != DeviceState::Connected {
                    d.tx = None;
                }
            }
        }
        self.changed();
    }
}

fn state_of(e: &DriverError) -> DeviceState {
    match e {
        DriverError::Io(IoError::NoAccess) => DeviceState::NoAccess,
        DriverError::Io(IoError::Busy) => DeviceState::Busy,
        DriverError::Io(IoError::Gone) => DeviceState::Disconnected,
        DriverError::Io(IoError::Refused(_)) => DeviceState::Refused,
        _ => DeviceState::Error,
    }
}

/// Whether two matches can take the same interface.
fn overlap(a: &crate::driver::HidMatch, b: &crate::driver::HidMatch) -> bool {
    a.vendor == b.vendor
        && a.usage_page == b.usage_page
        && (a.product.is_none() || b.product.is_none() || a.product == b.product)
        && (a.interface.is_none() || b.interface.is_none() || a.interface == b.interface)
}

/// Runs one driver call; a panic in it is caught and returned as `None`.
fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

struct Worker {
    inner: Weak<Inner>,
    owner: String,
    dirty: Arc<AtomicBool>,
    id: DeviceId,
    path: String,
    desc: Descriptor,
    driver: Box<dyn DeviceDriver>,
    port: Port,
    last: Option<Vec<(OutputId, OutputState)>>,
    pending: bool,
    errors: u32,
}

/// What a flush left behind.
enum Flush {
    Done,
    Retry,
    Stop(DeviceState),
}

impl Worker {
    fn flush(&mut self) -> Flush {
        let Some(inner) = self.inner.upgrade() else {
            return Flush::Stop(DeviceState::Disconnected);
        };
        let frame = inner.frame(&self.id, &self.desc);
        if self.last.as_ref() == Some(&frame) {
            self.pending = false;
            return Flush::Done;
        }
        let (driver, port) = (&mut self.driver, &mut self.port);
        let Some(result) = guarded(|| driver.render(port, &OutputFrame { states: &frame })) else {
            inner.audit(&self.owner, "driver:panic render");
            // What reached the device before the panic is not known.
            self.last = None;
            return Flush::Stop(DeviceState::Error);
        };
        match result {
            Ok(()) => {
                self.last = Some(frame);
                self.pending = false;
                self.errors = 0;
                Flush::Done
            }
            Err(DriverError::Io(IoError::Limited)) => {
                self.pending = true;
                Flush::Retry
            }
            Err(e @ DriverError::Io(IoError::Other(_))) | Err(e @ DriverError::Protocol(_)) => {
                self.errors += 1;
                if self.errors >= OTHER_ERRORS {
                    Flush::Stop(state_of(&e))
                } else {
                    self.pending = true;
                    Flush::Retry
                }
            }
            Err(e) => Flush::Stop(state_of(&e)),
        }
    }

    /// Whether the last frame sent was every output released.
    fn shows_nothing(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|l| l.iter().all(|(_, s)| *s == OutputState::Release))
    }

    fn release(&mut self) {
        self.port.wait = true;
        let (driver, port) = (&mut self.driver, &mut self.port);
        let r = guarded(|| driver.release(port));
        self.port.wait = false;
        if r.is_none()
            && let Some(inner) = self.inner.upgrade()
        {
            inner.audit(&self.owner, "driver:panic release");
        }
        if matches!(r, Some(Ok(()))) {
            self.last = Some(
                self.desc
                    .outputs
                    .iter()
                    .map(|o| (o.id.clone(), OutputState::Release))
                    .collect(),
            );
        }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            let first = if self.pending {
                match rx.recv_timeout(RETRY) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return self.last_release(),
                }
            } else {
                match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return self.last_release(),
                }
            };
            let mut cmds: Vec<Cmd> = first.into_iter().collect();
            cmds.extend(rx.try_iter());
            for cmd in cmds {
                match cmd {
                    Cmd::Dirty => {
                        // Cleared before the flush reads the wanted state, so a change made
                        // after this point posts a new `Dirty`.
                        self.dirty.store(false, Ordering::SeqCst);
                        self.pending = true;
                    }
                    Cmd::Sync(reply) => {
                        if self.pending
                            && let Flush::Stop(s) = self.flush()
                        {
                            return self.stop(s, Some(reply));
                        }
                        let _ = reply.send(());
                    }
                    Cmd::Release(reply) => {
                        self.release();
                        self.pending = false;
                        let _ = reply.send(());
                    }
                    Cmd::Close { release, reply } => {
                        if release {
                            self.release();
                        }
                        let _ = reply.send(());
                        return;
                    }
                }
            }
            if self.pending
                && let Flush::Stop(s) = self.flush()
            {
                return self.stop(s, None);
            }
        }
    }

    /// On the way out without a release asked for (the registry dropped, the worker
    /// stopped on an error): give the outputs back if something of ours may show.
    fn last_release(&mut self) {
        if !self.shows_nothing() {
            self.release();
        }
    }

    fn stop(mut self, state: DeviceState, reply: Option<Sender<()>>) {
        // A gone device cannot be sent anything.
        if state != DeviceState::Disconnected {
            self.last_release();
        }
        if let Some(inner) = self.inner.upgrade() {
            inner.set_state(&self.path, state);
        }
        if let Some(r) = reply {
            let _ = r.send(());
        }
    }
}

/// The device registry. One per app process; cheap to clone.
#[derive(Clone)]
pub struct Registry {
    inner: Arc<Inner>,
}

impl Registry {
    pub fn new(transport: Arc<dyn Transport>) -> Registry {
        Registry::with_clock(transport, system_clock())
    }

    /// With the clock the write cap counts on.
    pub fn with_clock(transport: Arc<dyn Transport>, clock: MsClock) -> Registry {
        Registry::build(transport, clock, NEVER)
    }

    pub(crate) fn build(
        transport: Arc<dyn Transport>,
        clock: MsClock,
        never: &'static [ReportPattern],
    ) -> Registry {
        Registry {
            inner: Arc::new(Inner {
                transport,
                clock,
                never,
                drivers: Mutex::new(Vec::new()),
                devices: Mutex::new(Vec::new()),
                wanted: Mutex::new(HashMap::new()),
                seen: Mutex::new(BTreeMap::new()),
                scan: Mutex::new(()),
                audit: Mutex::new(None),
                on_change: Mutex::new(None),
                posted: AtomicU64::new(0),
                describe_ms: AtomicU64::new(DESCRIBE_TIMEOUT.as_millis() as u64),
                ask_ms: AtomicU64::new(ASK_TIMEOUT.as_millis() as u64),
                threads: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Where refusals go: the owner and a line of ids and counts.
    pub fn set_audit(&self, f: RegistryAudit) {
        *lock(&self.inner.audit) = Some(f);
    }

    /// Test hook: the describe and ask timeouts.
    #[cfg(test)]
    pub(crate) fn set_timeouts(&self, describe: Duration, ask: Duration) {
        let ms = |d: Duration| d.as_millis() as u64;
        self.inner.describe_ms.store(ms(describe), Ordering::SeqCst);
        self.inner.ask_ms.store(ms(ask), Ordering::SeqCst);
    }

    /// Test hook: devices with a wanted state.
    #[cfg(test)]
    pub(crate) fn wanted_len(&self) -> usize {
        lock(&self.inner.wanted).len()
    }

    /// Test hook: commands posted to workers so far.
    #[cfg(test)]
    pub(crate) fn posted(&self) -> u64 {
        self.inner.posted.load(Ordering::SeqCst)
    }

    pub fn set_on_change(&self, f: ChangeFn) {
        *lock(&self.inner.on_change) = Some(f);
    }

    /// A running device plugin's driver. Every match must be inside its grant; a second spec
    /// for the same owner replaces the first (its open devices are closed first).
    pub fn add_driver(&self, spec: DriverSpec) -> Result<(), String> {
        // Not while a scan opens devices: the driver list a scan works from stays the one in
        // force until it ends.
        let _scan = lock(&self.inner.scan);
        // Two plugins on one interface: refused, not first-registered-wins.
        let conflict = lock(&self.inner.drivers).iter().find_map(|d| {
            (d.owner != spec.owner)
                .then(|| {
                    spec.matches
                        .iter()
                        .find(|m| d.matches.iter().any(|o| overlap(m, o)))
                        .map(|m| (m.clone(), d.owner.clone()))
                })
                .flatten()
        });
        if let Some((m, other)) = conflict {
            self.inner.audit(
                &spec.owner,
                &format!(
                    "hid:match_conflict {:04x}:{:04x} {other}",
                    m.vendor, m.usage_page
                ),
            );
            return Err(format!(
                "the match {:04x}:{:04x} is already the driver of {other}",
                m.vendor, m.usage_page
            ));
        }
        if let Some(m) = spec.matches.iter().find(|m| !m.inside(&spec.grants)) {
            self.inner.audit(
                &spec.owner,
                &format!(
                    "hid:match_outside_grant {:04x}:{:04x}",
                    m.vendor, m.usage_page
                ),
            );
            return Err(format!(
                "the match {:04x}:{:04x} is not inside the plugin's hid grant",
                m.vendor, m.usage_page
            ));
        }
        self.remove_locked(&spec.owner);
        lock(&self.inner.drivers).push(spec);
        Ok(())
    }

    /// The plugin stopped or failed: its devices are released and closed. Waits for a scan
    /// that is opening devices, so none is left open through the removed driver.
    pub fn remove_driver(&self, owner: &str) {
        let _scan = lock(&self.inner.scan);
        self.remove_locked(owner);
    }

    fn remove_locked(&self, owner: &str) {
        lock(&self.inner.drivers).retain(|d| d.owner != owner);
        self.close_where(|i| i.owner == owner, true);
    }

    /// Releases and closes every open device, and forgets the drivers. For app exit; the
    /// registry can be used again after it. Waits for a running scan first.
    pub fn shutdown(&self) {
        let _scan = lock(&self.inner.scan);
        lock(&self.inner.drivers).clear();
        self.close_where(|_| true, true);
    }

    fn has_driver(&self, owner: &str) -> bool {
        lock(&self.inner.drivers).iter().any(|d| d.owner == owner)
    }

    fn close_where(&self, pick: impl Fn(&Instance) -> bool, release: bool) {
        let gone: Vec<Instance> = {
            let mut devices = lock(&self.inner.devices);
            let (gone, keep) = std::mem::take(&mut *devices).into_iter().partition(pick);
            *devices = keep;
            gone
        };
        if gone.is_empty() {
            return;
        }
        let wait = self.inner.ask_timeout();
        for mut i in gone {
            let mut answered = true;
            if let Some(tx) = i.tx.take() {
                let (reply, answer) = channel();
                if tx.send(Cmd::Close { release, reply }).is_ok() {
                    // A closed channel is a worker that already ended: joined, not hung.
                    answered = !matches!(answer.recv_timeout(wait), Err(RecvTimeoutError::Timeout));
                }
            }
            if let Some(j) = i.join.take() {
                if answered {
                    let _ = j.join();
                } else {
                    // A hung driver: its thread is left to end on its own.
                    self.inner.audit(&i.owner, "driver:hung close");
                }
            }
        }
        self.inner.changed();
    }

    /// Enumerates once: opens interfaces that match a driver, closes the ones that are gone,
    /// and tries `no_access` and `busy` units again. The owner (the app) calls this on a timer
    /// while the Devices screen is open or any binding exists.
    pub fn scan(&self) -> Result<(), IoError> {
        let _scan = lock(&self.inner.scan);
        let listed = self.inner.transport.enumerate()?;
        let drivers = lock(&self.inner.drivers).clone();
        let mut changed = false;
        // Units whose owner has no driver any more: released and closed.
        let orphans: Vec<String> = lock(&self.inner.devices)
            .iter()
            .filter(|i| !drivers.iter().any(|d| d.owner == i.owner))
            .map(|i| i.path.clone())
            .collect();
        if !orphans.is_empty() {
            self.close_where(|i| orphans.contains(&i.path), true);
            changed = true;
        }
        // Gone: closed without a release (nothing can be sent), wanted state kept.
        {
            let gone: Vec<String> = lock(&self.inner.devices)
                .iter()
                .filter(|i| !listed.iter().any(|l| l.path == i.path))
                .map(|i| i.path.clone())
                .collect();
            if !gone.is_empty() {
                self.close_where(|i| gone.contains(&i.path), false);
                changed = true;
            }
        }
        for iface in &listed {
            let Some(spec) = drivers
                .iter()
                .find(|d| d.matches.iter().any(|m| m.matches(iface)))
            else {
                continue;
            };
            let retry = {
                let devices = lock(&self.inner.devices);
                match devices.iter().find(|i| i.path == iface.path) {
                    None => true,
                    Some(i) => matches!(i.state, DeviceState::NoAccess | DeviceState::Busy),
                }
            };
            if retry {
                self.close_where(|i| i.path == iface.path, false);
                self.open(spec, iface);
                changed = true;
            }
        }
        if changed {
            self.inner.changed();
        }
        Ok(())
    }

    /// "Try again" on a device in `error`: closes its units so the next scan opens them.
    pub fn retry(&self, id: &DeviceId) -> Result<(), IoError> {
        self.close_where(
            |i| &i.id == id && matches!(i.state, DeviceState::Error | DeviceState::Refused),
            false,
        );
        self.scan()
    }

    /// Ids with a unit in the registry now.
    fn open_ids(&self) -> Vec<DeviceId> {
        lock(&self.inner.devices)
            .iter()
            .map(|i| i.id.clone())
            .collect()
    }

    /// Room for `id` in the devices seen this session: an id with no unit is forgotten (with
    /// its wanted state) when the list is full. False: every kept id has a unit.
    fn make_room(&self, id: &DeviceId) -> bool {
        let open = self.open_ids();
        let evicted = {
            let mut seen = lock(&self.inner.seen);
            if seen.contains_key(id) || seen.len() < MAX_DEVICES {
                return true;
            }
            let Some(old) = seen.keys().find(|k| !open.contains(k)).cloned() else {
                return false;
            };
            seen.remove(&old);
            old
        };
        lock(&self.inner.wanted).remove(&evicted);
        true
    }

    fn open(&self, spec: &DriverSpec, iface: &Interface) {
        let id = iface.id();
        if !self.make_room(&id) {
            self.inner.audit(&spec.owner, "devices:too_many");
            return;
        }
        let mut inst = Instance {
            id: id.clone(),
            owner: spec.owner.clone(),
            path: iface.path.clone(),
            state: DeviceState::Error,
            descriptor: None,
            tx: None,
            join: None,
            dirty: Arc::new(AtomicBool::new(false)),
        };
        let slot = self.inner.thread_slot(&iface.path);
        let opened = match slot {
            // A thread of this path still hangs in its driver: not opened again until it ends.
            None => Err(IoError::Other(
                "a driver call on this device still hangs".into(),
            )),
            Some(_) => self.inner.transport.open(iface),
        };
        match opened {
            Err(e) => inst.state = state_of(&DriverError::Io(e)),
            Ok(raw) => {
                let mut guard = Guard::with_never(
                    iface.vendor,
                    iface.usage_page,
                    &spec.grants,
                    self.inner.clock.clone(),
                    self.inner.never,
                );
                let weak = Arc::downgrade(&self.inner);
                let owner = spec.owner.clone();
                guard.set_audit(Arc::new(move |what: &str| {
                    if let Some(inner) = weak.upgrade() {
                        inner.audit(&owner, what);
                    }
                }));
                let mut port = Port::new(raw, guard);
                let mut driver = (spec.make)();
                let (tx, rx) = channel();
                let (dtx, drx) = channel();
                let weak = Arc::downgrade(&self.inner);
                let (wid, wpath) = (id.clone(), iface.path.clone());
                let wowner = spec.owner.clone();
                let wdirty = inst.dirty.clone();
                let alive = slot;
                let join = std::thread::Builder::new()
                    .name("device".into())
                    .spawn(move || {
                        let _alive = alive;
                        let described = guarded(|| {
                            driver.opened(&wid);
                            driver.describe(&mut port)
                        });
                        let desc = match described {
                            Some(d) => d,
                            None => {
                                if let Some(inner) = weak.upgrade() {
                                    inner.audit(&wowner, "driver:panic describe");
                                }
                                Err(DriverError::Protocol(
                                    "the driver stopped on a panic".into(),
                                ))
                            }
                        };
                        let desc = desc.and_then(|d| match d.check() {
                            Ok(()) => Ok(d),
                            Err(e) => Err(DriverError::Protocol(e)),
                        });
                        let desc = match desc {
                            Ok(d) => {
                                let _ = dtx.send(Ok(d.clone()));
                                d
                            }
                            Err(e) => {
                                let _ = dtx.send(Err(e));
                                return;
                            }
                        };
                        Worker {
                            inner: weak,
                            owner: wowner,
                            dirty: wdirty,
                            id: wid,
                            path: wpath,
                            desc,
                            driver,
                            port,
                            last: None,
                            // A frame is sent on open.
                            pending: true,
                            errors: 0,
                        }
                        .run(rx)
                    });
                match join {
                    Err(_) => inst.state = DeviceState::Error,
                    Ok(join) => match drx.recv_timeout(self.inner.describe_timeout()) {
                        Ok(Ok(desc)) => {
                            inst.state = DeviceState::Connected;
                            inst.descriptor = Some(desc.clone());
                            inst.tx = Some(tx);
                            inst.join = Some(join);
                            lock(&self.inner.seen).insert(id, (spec.owner.clone(), Some(desc)));
                        }
                        Ok(Err(e)) => {
                            inst.state = state_of(&e);
                            let _ = join.join();
                        }
                        // A driver stuck in describe: its thread is left to end on its own.
                        Err(_) => inst.state = DeviceState::Error,
                    },
                }
            }
        }
        if inst.state != DeviceState::Connected {
            lock(&self.inner.seen)
                .entry(inst.id.clone())
                .or_insert_with(|| (spec.owner.clone(), None));
        }
        // The owner's driver may have gone while `describe` ran: then the unit is not kept.
        let kept = {
            let mut devices = lock(&self.inner.devices);
            if self.has_driver(&inst.owner) {
                devices.push(inst);
                None
            } else {
                Some(inst)
            }
        };
        if let Some(inst) = kept {
            let path = inst.path.clone();
            lock(&self.inner.devices).push(inst);
            self.close_where(|i| i.path == path, true);
        }
    }

    /// Every device seen this session, by id.
    pub fn devices(&self) -> Vec<DeviceStatus> {
        let seen = lock(&self.inner.seen).clone();
        let devices = lock(&self.inner.devices);
        let rank = |s: DeviceState| match s {
            DeviceState::Connected => 0,
            DeviceState::Refused => 1,
            DeviceState::Error => 2,
            DeviceState::Busy => 3,
            DeviceState::NoAccess => 4,
            DeviceState::Disconnected => 5,
        };
        seen.into_iter()
            .map(|(id, (owner, descriptor))| {
                let units: Vec<&Instance> = devices.iter().filter(|i| i.id == id).collect();
                let state = units
                    .iter()
                    .map(|i| i.state)
                    .min_by_key(|s| rank(*s))
                    .unwrap_or(DeviceState::Disconnected);
                let connected = units
                    .iter()
                    .filter(|i| i.state == DeviceState::Connected)
                    .count();
                DeviceStatus {
                    id,
                    owner,
                    state,
                    descriptor,
                    connected,
                }
            })
            .collect()
    }

    /// Marks the device's units dirty. At most one `Dirty` waits in a worker's queue.
    fn post_dirty(&self, id: &DeviceId) {
        for i in lock(&self.inner.devices).iter().filter(|i| &i.id == id) {
            if let Some(tx) = &i.tx
                && !i.dirty.swap(true, Ordering::SeqCst)
            {
                self.inner.posted.fetch_add(1, Ordering::SeqCst);
                if tx.send(Cmd::Dirty).is_err() {
                    i.dirty.store(false, Ordering::SeqCst);
                }
            }
        }
    }

    /// Merges these outputs into the device's wanted state and marks its units dirty. The
    /// state is kept while the device is unplugged.
    pub fn set_outputs(&self, id: &DeviceId, states: &[(OutputId, OutputState)]) {
        let open = self.open_ids();
        {
            let mut wanted = lock(&self.inner.wanted);
            if !wanted.contains_key(id) && wanted.len() >= MAX_DEVICES {
                // Full: a device with no unit gives its place; if every one has a unit, the
                // change is dropped.
                let Some(old) = wanted.keys().find(|k| !open.contains(k)).cloned() else {
                    return;
                };
                wanted.remove(&old);
            }
            let w = wanted.entry(id.clone()).or_default();
            for (o, s) in states {
                if *s == OutputState::Release {
                    w.remove(o);
                } else {
                    w.insert(o.clone(), s.clone());
                }
            }
            if w.is_empty() {
                wanted.remove(id);
            }
        }
        self.post_dirty(id);
    }

    /// The wanted state of a device's outputs (unbound ones are absent: `Release`).
    pub fn wanted(&self, id: &DeviceId) -> BTreeMap<OutputId, OutputState> {
        lock(&self.inner.wanted)
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    fn ask(&self, pick: impl Fn(&Instance) -> bool, make: impl Fn(Sender<()>) -> Cmd) {
        let answers: Vec<_> = lock(&self.inner.devices)
            .iter()
            .filter(|i| pick(i))
            .filter_map(|i| {
                let tx = i.tx.as_ref()?;
                let (reply, answer) = channel();
                self.inner.posted.fetch_add(1, Ordering::SeqCst);
                tx.send(make(reply)).ok()?;
                // The flag is one worker's own: a unit opened again on this path has another.
                Some((i.dirty.clone(), answer))
            })
            .collect();
        let until = std::time::Instant::now() + self.inner.ask_timeout();
        let (mut hung, mut ended) = (Vec::new(), Vec::new());
        for (worker, a) in answers {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match a.recv_timeout(left) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => hung.push(worker),
                // The worker stopped before it reached this ask, and set the unit's state on
                // its way out (`disconnected` for one unplugged): that state stands.
                Err(RecvTimeoutError::Disconnected) => ended.push(worker),
            }
        }
        if hung.is_empty() && ended.is_empty() {
            return;
        }
        // A worker that did not answer: marked `error` and detached; its thread ends when
        // its driver returns, and the path is not opened again before that.
        let owners: Vec<String> = {
            let mut devices = lock(&self.inner.devices);
            devices
                .iter_mut()
                .filter(|d| {
                    let is = |w: &Arc<AtomicBool>| Arc::ptr_eq(w, &d.dirty);
                    // Ended without a word (its thread died): still `connected`, so an error.
                    hung.iter().any(is)
                        || (d.state == DeviceState::Connected && ended.iter().any(is))
                })
                .map(|d| {
                    d.state = DeviceState::Error;
                    d.tx = None;
                    d.join = None;
                    d.owner.clone()
                })
                .collect()
        };
        if owners.is_empty() {
            return;
        }
        for o in owners {
            self.inner.audit(&o, "driver:hung");
        }
        self.inner.changed();
    }

    /// Gives every output of the device back to it (the driver's `release`), and forgets its
    /// wanted state. Waits until each open unit has done it. A release waits for a token of
    /// the write cap; it is never dropped.
    pub fn release_device(&self, id: &DeviceId) {
        lock(&self.inner.wanted).remove(id);
        self.ask(|i| &i.id == id, Cmd::Release);
    }

    /// [`Self::release_device`] for every device (the game stopped, the provider failed).
    pub fn release_all(&self) {
        lock(&self.inner.wanted).clear();
        self.ask(|_| true, Cmd::Release);
    }

    /// Waits until every open unit has handled what was sent before this call (and tried to
    /// send its latest frame).
    pub fn flush(&self) {
        self.ask(|_| true, Cmd::Sync);
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Workers hold only a weak reference; dropping the senders ends them.
        for i in self
            .devices
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .iter_mut()
        {
            i.tx = None;
        }
    }
}
