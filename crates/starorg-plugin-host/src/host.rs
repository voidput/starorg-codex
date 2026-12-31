//! The host: one reconciler thread owns every transition (spec section 5).
//!
//! Commands and reports are messages to that thread. A command waits for its pass, so it
//! returns settled states. The thread is the only caller of plugin code, it calls a plugin
//! with no host lock held, and every call runs under `catch_unwind`.
//!
//! Locks: `Shared::view` and the small rings are leaves: nothing else is locked while one is
//! held, and no plugin code runs under them.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{JoinHandle, ThreadId};
use std::time::{SystemTime, UNIX_EPOCH};

use starorg_plugin_api::{API_MAJOR, Denied, LogLevel, Manifest, PluginId, PluginRef, Report};
use starorg_signals::Bus;
use starorg_signals::frames::FrameClass;

use crate::audit::{Audit, AuditEntry, AuditKind};
use crate::link::FrameReader;
use crate::reconcile::Core;
use crate::registry::{PluginOrigin, Registry, SealErrors, Sealed};
use crate::status::{PluginList, PluginStatus, SetOutcome, SetResult};

/// Unix seconds. Injected so tests have a fixed clock.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
/// Called with the whole list after every pass that changed a state, an activity line or a
/// hold. Runs on the host thread with no host lock held; it must not wait on the host.
pub type Sink = Arc<dyn Fn(&PluginList) + Send + Sync>;

/// Lines kept from [`starorg_plugin_api::PluginCtx::log`].
pub const LOG_LINES: usize = 200;
/// Lines one plugin may hold of [`LOG_LINES`].
pub const LOG_LINES_PER_PLUGIN: usize = 50;

/// Unicode format characters (category Cf) that change how text around them shows: bidi
/// embeddings, overrides, isolates and marks, zero-width joiners and spaces, the BOM.
pub(crate) fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// Longest kept log line, in characters.
pub const LOG_LINE_CHARS: usize = 200;

/// Holder names that are not plugin ids start with this (`host:bindings`).
pub const HOST_HOLDER_PREFIX: &str = "host:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub at: u64,
    pub plugin: PluginId,
    pub level: LogLevel,
    pub line: String,
}

/// What does not change after start, per plugin, in start order.
pub(crate) struct Static {
    pub(crate) manifest: Manifest,
    pub(crate) origin: PluginOrigin,
    /// The id as the bus wants a publisher owner: leaked once per registered plugin.
    pub(crate) owner: &'static str,
    pub(crate) requires: Vec<usize>,
    pub(crate) optional: Vec<usize>,
    pub(crate) used_by: Vec<usize>,
}

impl Static {
    pub(crate) fn plugin_ref(&self) -> PluginRef {
        PluginRef {
            id: self.manifest.id.clone(),
            name: self.manifest.name.clone(),
        }
    }
}

/// What other threads read: the last settled list and which start is live.
pub(crate) struct View {
    pub(crate) list: Vec<PluginStatus>,
    /// `Some(run)` while the plugin is started under that generation.
    pub(crate) live: Vec<Option<u64>>,
}

pub(crate) struct Shared {
    pub(crate) statics: Vec<Static>,
    pub(crate) index: HashMap<PluginId, usize>,
    pub(crate) bus: Bus,
    pub(crate) clock: Clock,
    pub(crate) error: Option<String>,
    pub(crate) view: Mutex<View>,
    pub(crate) sink: Mutex<Option<Sink>>,
    /// The next pass gives the list to the sink, whether or not it changed.
    pub(crate) republish: std::sync::atomic::AtomicBool,
    pub(crate) logs: Mutex<VecDeque<LogLine>>,
    pub(crate) audit: Mutex<Audit>,
    pub(crate) thread: Mutex<Option<ThreadId>>,
    /// Where plugin storage lives (H16). `None`: every `storage` call is refused.
    pub(crate) storage_dir: Option<PathBuf>,
    /// Where options are kept ([`crate::OptionStore`]). `None`: every option reads as its
    /// manifest default and none can be changed.
    pub(crate) options: Option<std::sync::Arc<dyn crate::OptionStore>>,
    /// One per plugin: storage read-change-write runs under it.
    pub(crate) storage_locks: crate::storage::Locks,
    /// Per plugin: every subscription and publisher handed out in its current start. Ended
    /// when it stops, so a handle the plugin kept reads and writes nothing afterwards.
    pub(crate) handles: Mutex<Vec<Vec<starorg_signals::Revoker>>>,
    /// Every plugin's state as the reconciler last computed it, updated inside a pass before
    /// its starts, so `ctx.dependency` called from a `start` reads the pass it runs in. Seeded
    /// with `Off`. A leaf lock.
    pub(crate) states: Mutex<Vec<starorg_plugin_api::PluginState>>,
    /// Per plugin: reports sent and not yet handled. At [`REPORTS_QUEUED`] more are dropped.
    pub(crate) reports: Vec<std::sync::atomic::AtomicUsize>,
    /// The device registry, once the app gives it ([`Host::set_devices`]): a stopped plugin's
    /// drivers are removed from it by the host.
    pub(crate) devices: Mutex<Option<starorg_devices::Registry>>,
}

/// Reports one plugin may have waiting for the host thread; more are dropped (a report only
/// asks for a pass, so a dropped one loses nothing the queued ones do not ask for).
pub const REPORTS_QUEUED: usize = 64;

/// A poisoned leaf lock still holds a consistent value: no plugin code runs under it.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(crate) fn live(&self, idx: usize, run: u64) -> bool {
        lock(&self.view).live[idx] == Some(run)
    }

    pub(crate) fn list(&self) -> PluginList {
        PluginList {
            api: API_MAJOR.to_string(),
            error: self.error.clone(),
            plugins: lock(&self.view).list.clone(),
        }
    }

    pub(crate) fn audit(&self, idx: usize, kind: AuditKind, what: &str) {
        let at = (self.clock)();
        lock(&self.audit).push(at, &self.statics[idx].manifest.id, kind, what);
    }

    /// Keeps a handle of start `run` so its stop can end it. `false` (and the handle is ended
    /// now): that start is over. Checked under the same lock [`Self::revoke_all`] takes, after
    /// the stop marked the start over, so no handle outlives its start.
    pub(crate) fn keep(&self, idx: usize, run: u64, r: starorg_signals::Revoker) -> bool {
        let mut handles = lock(&self.handles);
        if !self.live(idx, run) {
            drop(handles);
            r.revoke();
            return false;
        }
        // Handles the plugin dropped are forgotten, so a plugin that subscribes again and
        // again does not grow the list.
        handles[idx].retain(starorg_signals::Revoker::held);
        handles[idx].push(r);
        true
    }

    /// Ends every handle of the plugin's start. Called after it stopped.
    pub(crate) fn revoke_all(&self, idx: usize) {
        let taken = std::mem::take(&mut lock(&self.handles)[idx]);
        for r in taken {
            r.revoke();
        }
    }

    /// Started under any run: the plugin may use what it was granted now.
    pub(crate) fn started(&self, idx: usize) -> bool {
        lock(&self.view).live[idx].is_some()
    }

    pub(crate) fn push_log(&self, idx: usize, level: LogLevel, line: &str) {
        // No control character and no Unicode format character (bidi overrides and isolates,
        // zero-width ones): a line cannot reorder or hide what Activity shows around it.
        let line: String = line
            .chars()
            .filter(|c| !c.is_control() && !is_format_char(*c))
            .take(LOG_LINE_CHARS)
            .collect();
        let entry = LogLine {
            at: (self.clock)(),
            plugin: self.statics[idx].manifest.id.clone(),
            level,
            line,
        };
        let mut logs = lock(&self.logs);
        // One plugin keeps at most LOG_LINES_PER_PLUGIN lines: its oldest goes first, so a
        // chatty plugin never pushes out another's lines.
        if logs.iter().filter(|l| l.plugin == entry.plugin).count() >= LOG_LINES_PER_PLUGIN
            && let Some(i) = logs.iter().position(|l| l.plugin == entry.plugin)
        {
            logs.remove(i);
        }
        if logs.len() == LOG_LINES {
            logs.pop_front();
        }
        logs.push_back(entry);
    }
}

pub(crate) enum Msg {
    SetEnabled {
        id: String,
        on: bool,
        confirm: bool,
        reply: Sender<SetResult>,
    },
    /// A pass, after the plugin was told.
    OptionChanged {
        idx: usize,
        reply: Sender<()>,
    },
    Retry {
        id: String,
        reply: Sender<()>,
    },
    Hold {
        provider: String,
        holder: String,
        on: bool,
        reply: Sender<Result<(), String>>,
    },
    Report {
        idx: usize,
        run: u64,
        report: Report,
    },
    Sync {
        reply: Sender<()>,
    },
    Refresh {
        reply: Sender<()>,
    },
    /// [`Host::nudger`]: a pass, with nobody waiting for it.
    Nudge,
    Shutdown {
        reply: Sender<()>,
    },
}

/// What a host is built with beyond the sealed registry and the bus.
#[derive(Clone, Default)]
pub struct HostOptions {
    /// Unix seconds. `None`: the system clock.
    pub clock: Option<Clock>,
    /// The folder for plugin storage (`storage` capability), under the app's data folder.
    /// `None`: no plugin gets storage.
    pub storage_dir: Option<PathBuf>,
    /// Where plugin options are kept. `None`: they read as their manifest defaults.
    pub options: Option<Arc<dyn crate::OptionStore>>,
}

/// The plugin host. One per app process.
pub struct Host {
    shared: Arc<Shared>,
    tx: Mutex<Option<Sender<Msg>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn system_clock() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Host {
    /// Seals the registry and starts the host. If `seal()` fails, the host runs nothing and
    /// [`PluginList::error`] carries every problem; the rest of the app works.
    pub fn from_registry(registry: Registry, bus: Bus) -> Host {
        match registry.seal() {
            Ok(sealed) => Host::new(sealed, bus),
            Err(errors) => Host::refused(errors, bus),
        }
    }

    /// Starts the host thread and runs the first pass before returning.
    pub fn new(sealed: Sealed, bus: Bus) -> Host {
        Host::with_clock(sealed, bus, Arc::new(system_clock))
    }

    pub fn with_clock(sealed: Sealed, bus: Bus, clock: Clock) -> Host {
        Host::with_options(
            sealed,
            bus,
            HostOptions {
                clock: Some(clock),
                ..HostOptions::default()
            },
        )
    }

    pub fn with_options(sealed: Sealed, bus: Bus, options: HostOptions) -> Host {
        let clock = options.clock.unwrap_or_else(|| Arc::new(system_clock));
        Host::start(
            Some(sealed),
            None,
            bus,
            clock,
            options.storage_dir,
            options.options,
        )
    }

    /// A host with no plugins that shows why.
    pub fn refused(errors: SealErrors, bus: Bus) -> Host {
        Host::start(
            None,
            Some(errors.to_string()),
            bus,
            Arc::new(system_clock),
            None,
            None,
        )
    }

    fn start(
        sealed: Option<Sealed>,
        error: Option<String>,
        bus: Bus,
        clock: Clock,
        storage_dir: Option<PathBuf>,
        options: Option<Arc<dyn crate::OptionStore>>,
    ) -> Host {
        if let Some(dir) = &storage_dir {
            crate::storage::migrate_legacy_ids(dir);
        }
        let nodes = sealed.map(|s| s.nodes).unwrap_or_default();
        let index: HashMap<PluginId, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.manifest.id.clone(), i))
            .collect();
        let at = |ids: &[PluginId]| -> Vec<usize> {
            ids.iter().filter_map(|id| index.get(id).copied()).collect()
        };
        let mut statics: Vec<Static> = nodes
            .iter()
            .map(|n| Static {
                manifest: n.manifest.clone(),
                origin: n.origin,
                owner: Box::leak(n.manifest.id.as_str().to_string().into_boxed_str()),
                requires: at(&n.manifest.depends.requires),
                optional: at(&n.manifest.depends.optional),
                used_by: Vec::new(),
            })
            .collect();
        for i in 0..statics.len() {
            for r in statics[i].requires.clone() {
                statics[r].used_by.push(i);
            }
        }
        let n = statics.len();
        let shared = Arc::new(Shared {
            statics,
            index,
            bus,
            clock,
            error,
            view: Mutex::new(View {
                list: Vec::new(),
                live: vec![None; n],
            }),
            sink: Mutex::new(None),
            republish: std::sync::atomic::AtomicBool::new(false),
            logs: Mutex::new(VecDeque::new()),
            audit: Mutex::new(Audit::default()),
            thread: Mutex::new(None),
            storage_dir,
            options,
            storage_locks: (0..n).map(|_| Mutex::new(())).collect(),
            handles: Mutex::new((0..n).map(|_| Vec::new()).collect()),
            states: Mutex::new(vec![starorg_plugin_api::PluginState::Off; n]),
            reports: (0..n).map(|_| Default::default()).collect(),
            devices: Mutex::new(None),
        });
        let (tx, rx) = channel();
        let plugins = nodes.into_iter().map(|n| n.plugin).collect();
        let mut core = Core::new(shared.clone(), plugins, tx.clone());
        let thread = std::thread::Builder::new()
            .name("plugin-host".into())
            .spawn(move || core.run(rx))
            .expect("spawn the plugin host thread");
        *lock(&shared.thread) = Some(thread.thread().id());
        let host = Host {
            shared,
            tx: Mutex::new(Some(tx)),
            thread: Mutex::new(Some(thread)),
        };
        host.sync();
        host
    }

    fn on_host_thread(&self) -> bool {
        *lock(&self.shared.thread) == Some(std::thread::current().id())
    }

    /// Sends a message that carries a reply sender and waits for the reply. `None`: the host
    /// is shut down, or this is the host thread (a sink calling back in), which must not wait
    /// on itself.
    fn ask<R>(&self, make: impl FnOnce(Sender<R>) -> Msg) -> Option<R> {
        if self.on_host_thread() {
            return None;
        }
        let (reply, answer) = channel();
        let tx = lock(&self.tx).clone()?;
        tx.send(make(reply)).ok()?;
        answer.recv().ok()
    }

    /// The last settled list.
    pub fn list(&self) -> PluginList {
        self.shared.list()
    }

    /// The user's switch. Switching a plugin off while plugins that require it are on asks
    /// for `confirm` first; with it, those are paused (stopped, switches kept) before the
    /// plugin's own `set_enabled(false)`. Returns after the pass, with settled states.
    pub fn set_enabled(&self, id: &str, on: bool, confirm: bool) -> SetResult {
        let id = id.to_string();
        self.ask(|reply| Msg::SetEnabled {
            id,
            on,
            confirm,
            reply,
        })
        .unwrap_or_else(|| SetResult {
            outcome: SetOutcome::Refused("the plugin host is not running".into()),
            list: self.list(),
        })
    }

    /// The value of one of a plugin's options ([`crate::OptionStore`]); `None` for an unknown
    /// plugin or a key that is not one of its options.
    pub fn option(&self, id: &str, key: &str) -> Option<bool> {
        let idx = *self.shared.index.get(&PluginId::parse(id).ok()?)?;
        crate::options::value(&self.shared, idx, key)
    }

    /// The user changes one of a plugin's options. Refused for an unknown plugin or key, and
    /// when the host has no store. The plugin is told ([`Plugin::option_changed`]) and stays
    /// started; a sandboxed one gets a fresh instance. Runs a pass so the list shows the new
    /// value.
    pub fn set_option(&self, id: &str, key: &str, on: bool) -> Result<PluginList, String> {
        let pid = PluginId::parse(id).map_err(|_| format!("{id} is not a plugin"))?;
        let idx = *self
            .shared
            .index
            .get(&pid)
            .ok_or_else(|| format!("{id} is not a plugin"))?;
        if crate::options::value(&self.shared, idx, key).is_none() {
            return Err(format!("{key} is not an option of {id}"));
        }
        let store = self
            .shared
            .options
            .clone()
            .ok_or_else(|| "this app keeps no plugin options".to_string())?;
        store.set(id, key, on)?;
        self.ask(|reply| Msg::OptionChanged { idx, reply });
        Ok(self.list())
    }

    /// The value of one of a plugin's choices (an `enum` field of its `[settings]`); `None` for an
    /// unknown plugin or a key that is not one of its choices.
    pub fn choice(&self, id: &str, key: &str) -> Option<String> {
        let idx = *self.shared.index.get(&PluginId::parse(id).ok()?)?;
        crate::options::choice(&self.shared, idx, key)
    }

    /// The user picks one of a plugin's choices. Refused for an unknown plugin, key or value, and
    /// when the host has no store. Never starts or stops anything; runs a pass so the list shows it.
    pub fn set_choice(&self, id: &str, key: &str, value: &str) -> Result<PluginList, String> {
        let pid = PluginId::parse(id).map_err(|_| format!("{id} is not a plugin"))?;
        let idx = *self
            .shared
            .index
            .get(&pid)
            .ok_or_else(|| format!("{id} is not a plugin"))?;
        let Some(values) = crate::options::choices(&self.shared, idx, key) else {
            return Err(format!("{key} is not a choice of {id}"));
        };
        if !values.iter().any(|v| v == value) {
            return Err(format!("{value} is not one of the choices of {key}"));
        }
        let store = self
            .shared
            .options
            .clone()
            .ok_or_else(|| "this app keeps no plugin options".to_string())?;
        store.set_choice(id, key, value)?;
        self.refresh();
        Ok(self.list())
    }

    /// "Try again" on a failed plugin: forgets the failure and runs a pass.
    pub fn retry(&self, id: &str) -> PluginList {
        let id = id.to_string();
        self.ask(|reply| Msg::Retry { id, reply });
        self.list()
    }

    /// A hold from outside the plugin set (`host:bindings`, P3). It never starts a provider
    /// and never changes a switch.
    pub fn set_hold(&self, provider: &str, holder: &str, on: bool) -> Result<(), String> {
        if !holder.starts_with(HOST_HOLDER_PREFIX) || holder.len() == HOST_HOLDER_PREFIX.len() {
            return Err(format!(
                "a holder outside the plugin set is named {HOST_HOLDER_PREFIX}<name>"
            ));
        }
        let (provider, holder) = (provider.to_string(), holder.to_string());
        self.ask(|reply| Msg::Hold {
            provider,
            holder,
            on,
            reply,
        })
        .unwrap_or_else(|| Err("the plugin host is not running".into()))
    }

    /// Runs a pass now and waits for it. For the app's own commands that change a plugin's
    /// conditions while it is not running (a channel picked, a port saved): such a plugin has
    /// no context to report through.
    pub fn refresh(&self) {
        self.ask(|reply| Msg::Refresh { reply });
    }

    /// Asks for a pass without waiting for it, from anywhere: under a lock a plugin's own calls
    /// take, on any thread, after [`Self::shutdown`] (then nothing happens). For a service of
    /// the app that changes by itself while its plugin is not running and has no context.
    pub fn nudger(&self) -> Arc<dyn Fn() + Send + Sync> {
        let tx = lock(&self.tx).clone();
        Arc::new(move || {
            if let Some(tx) = &tx {
                let _ = tx.send(Msg::Nudge);
            }
        })
    }

    /// [`Self::nudger`], after something that the app shows beside the host's own list changed:
    /// the pass gives the list to the sink also when it reads the same.
    pub fn republisher(&self) -> Arc<dyn Fn() + Send + Sync> {
        let (shared, nudge) = (self.shared.clone(), self.nudger());
        Arc::new(move || {
            (shared.republish).store(true, std::sync::atomic::Ordering::SeqCst);
            nudge();
        })
    }

    /// Waits until every message sent before this call is handled.
    pub fn sync(&self) {
        self.ask(|reply| Msg::Sync { reply });
    }

    /// Where the list goes after a pass that changed something, or that was asked to give it
    /// ([`Self::republisher`], [`starorg_plugin_api::Report::PageChanged`]).
    pub fn set_sink(&self, sink: Sink) {
        *lock(&self.shared.sink) = Some(sink);
    }

    /// The audit list, oldest first (at most [`crate::AUDIT_ENTRIES`]).
    pub fn audit(&self) -> Vec<AuditEntry> {
        lock(&self.shared.audit).entries()
    }

    /// A reader of one frame class for a built-in that lists it in `frames`. Built-in code in
    /// the app calls this when it registers the plugin; the reader returns frames only while
    /// that plugin is started. Not on `PluginCtx`: the API crate never names a frame tap.
    pub fn frame_tap(&self, id: &str, class: FrameClass) -> Result<FrameReader, Denied> {
        crate::link::frame_tap(&self.shared, id, class)
    }

    /// A frame reader minted from a plugin's own context: that plugin, that start only. The
    /// way to give a running built-in its frames; [`Self::frame_tap`] names a plugin by id and
    /// is for the app's own wiring.
    pub fn frame_tap_for(
        &self,
        ctx: &starorg_plugin_api::PluginCtx,
        class: FrameClass,
    ) -> Result<FrameReader, Denied> {
        crate::link::frame_tap_for(&self.shared, ctx, class)
    }

    /// The device registry device plugins add their drivers to. From then on the host
    /// removes a plugin's drivers whenever it stops, fails or panics.
    pub fn set_devices(&self, registry: starorg_devices::Registry) {
        *lock(&self.shared.devices) = Some(registry);
    }

    /// Adds a device driver for the plugin whose context this is: the owner is that plugin's
    /// id and the grants are its manifest's `hid`, both set here, never by the caller. Refused
    /// for a context this host did not make, a start that is over, or no registry.
    pub fn add_driver_for(
        &self,
        ctx: &starorg_plugin_api::PluginCtx,
        matches: Vec<starorg_devices::HidMatch>,
        make: starorg_devices::DriverFactory,
    ) -> Result<(), String> {
        let (idx, run) = crate::link::ctx_of(&self.shared, ctx)
            .ok_or_else(|| "not a context of this host".to_string())?;
        let registry = lock(&self.shared.devices)
            .clone()
            .ok_or_else(|| "no device registry".to_string())?;
        let m = &self.shared.statics[idx].manifest;
        let spec = starorg_devices::DriverSpec {
            owner: m.id.to_string(),
            grants: m
                .capabilities
                .hid
                .iter()
                .map(starorg_devices::HidGrant::from)
                .collect(),
            matches,
            make,
        };
        // Under the handles lock, as handles are: a stop that comes after this removes it, a
        // stop that came before refuses it.
        let _handles = lock(&self.shared.handles);
        if !self.shared.live(idx, run) {
            return Err("the plugin is not running".into());
        }
        registry.add_driver(spec)
    }

    /// The action service for one provider (H15). The app builds it once, with the reader of
    /// the saved triggers switch; the provider registers itself on it while it runs. The
    /// provider must be a built-in.
    pub fn action_service<P: crate::actions::ActionProvider>(
        &self,
        provider: &str,
        triggers: crate::actions::TriggersSwitch,
    ) -> Result<crate::actions::ActionService<P>, Denied> {
        crate::actions::service(&self.shared, provider, triggers)
    }

    /// Deletes a plugin's storage file (uninstall, or the user clearing it). Refused while the
    /// plugin is started.
    pub fn remove_storage(&self, id: &str) -> Result<(), String> {
        crate::storage::remove(&self.shared, id)
    }

    /// Reports of a plugin waiting for the host thread (tests, diagnostics).
    pub fn queued_reports(&self, id: &str) -> usize {
        PluginId::parse(id)
            .ok()
            .and_then(|p| self.shared.index.get(&p).copied())
            .map_or(0, |i| {
                self.shared.reports[i].load(std::sync::atomic::Ordering::SeqCst)
            })
    }

    /// Recent [`starorg_plugin_api::PluginCtx::log`] lines, oldest first.
    pub fn log_lines(&self) -> Vec<LogLine> {
        lock(&self.shared.logs).iter().cloned().collect()
    }

    /// Stops every started plugin in reverse start order with `AppExit`, each once, and ends
    /// the host thread. Later commands are refused. Safe to call twice.
    pub fn shutdown(&self) {
        if self.on_host_thread() {
            return;
        }
        if let Some(tx) = lock(&self.tx).take() {
            let (reply, answer) = channel();
            if tx.send(Msg::Shutdown { reply }).is_ok() {
                let _ = answer.recv();
            }
        }
        if let Some(thread) = lock(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shutdown();
    }
}
