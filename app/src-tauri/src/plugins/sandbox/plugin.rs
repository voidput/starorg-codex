//! A slot as a plugin of the host: its switch, may its package run, and the thread it runs on.

#[cfg(feature = "relay-plugin")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use starorg_plugin_api::wasm::{StatusState, StopReason as WireReason};
use starorg_plugin_api::{
    Availability, Manifest, Plugin, PluginCtx, PluginError, PluginId, Readiness, Report,
    StopReason, SwitchOutcome, Unavailable,
};
use starorg_plugin_host::OptionStore;
use starorg_plugin_host::sandbox::{
    Control, Ended, Failure, Granted, PackageState, Runner, RunnerParts, StatusBoard, SystemClock,
    Totals, audit_counts, audit_denied, run,
};

use super::engine::EngineGuest;
use super::packages::Packages;
use super::services::data::DataStart;
use super::services::{Services, Start};
use super::slots::{SWITCH, SlotDef};
use starorg_plugin_host::saved::DEFAULT_DATA_LIMIT;

/// How long a plugin gets to end by itself, its `stop` event included, before a running call is
/// cut short; and how long that may take.
const GRACE: Duration = Duration::from_millis(500);

/// In the row of a plugin that holds `log`, while nothing reads the log.
pub const LOG_IS_OFF: &str = "Game.log reading is off";

struct Running {
    control: Control,
    status: Arc<StatusBoard>,
    /// Closed when the thread is done and the plugin's code and memory are dropped.
    done: Mutex<Receiver<()>>,
    /// It holds `log`.
    reads_log: bool,
}

impl Running {
    fn is_over(&self, longest: Duration) -> bool {
        lock(&self.done).recv_timeout(longest) == Err(RecvTimeoutError::Disconnected)
    }
}

pub struct SlotPlugin {
    slot: &'static SlotDef,
    /// Its place in the table.
    rank: usize,
    packages: Arc<Packages>,
    totals: Arc<Totals>,
    options: Option<Arc<dyn OptionStore>>,
    services: Arc<Services>,
    running: Mutex<Option<Arc<Running>>>,
    /// It failed since its last start ([`Self::sync_relay`]).
    #[cfg(feature = "relay-plugin")]
    failed: Arc<AtomicBool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SlotPlugin {
    pub fn new(
        slot: &'static SlotDef,
        rank: usize,
        packages: Arc<Packages>,
        totals: Arc<Totals>,
        options: Option<Arc<dyn OptionStore>>,
        services: Arc<Services>,
    ) -> SlotPlugin {
        SlotPlugin {
            slot,
            rank,
            packages,
            totals,
            options,
            services,
            running: Mutex::default(),
            #[cfg(feature = "relay-plugin")]
            failed: Arc::default(),
        }
    }

    /// The relay host this slot's plugin works for; `None` for every other plugin.
    #[cfg(feature = "relay-plugin")]
    pub fn relay(&self) -> Option<crate::relay::RelayHost> {
        super::relay::of(self.slot, self.services.app())
    }

    /// Tells the relay host whether it may work: nothing of it does while the package may not
    /// run, the switch is off or the plugin failed.
    #[cfg(feature = "relay-plugin")]
    fn sync_relay(&self, on: bool) {
        if let Some(relay) = self.relay() {
            let state = self.state();
            let open = on && state == PackageState::Ready && !self.failed.load(Ordering::SeqCst);
            relay.set_gate(state, open);
        }
    }

    pub fn slot(&self) -> &'static SlotDef {
        self.slot
    }

    fn state(&self) -> PackageState {
        match PluginId::parse(self.slot.id) {
            Ok(id) => self.packages.state(&id),
            Err(_) => PackageState::NotInstalled,
        }
    }

    /// Is nothing of it left: no thread, no code, no memory? Waits up to `longest` for it.
    pub fn has_ended(&self, longest: Duration) -> bool {
        let running = lock(&self.running).clone();
        running.is_none_or(|r| r.is_over(longest))
    }

    /// Bytes this plugin has sent to its named hosts today (UTC), and how many it may send.
    pub fn sent_today(&self) -> (u64, u64) {
        self.services.sent_today(self.slot)
    }

    /// The handle on the running plugin, for the app's own code.
    pub fn control(&self) -> Option<Control> {
        lock(&self.running).as_ref().map(|r| r.control.clone())
    }

    fn start_now(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        let mut running = lock(&self.running);
        if running.as_ref().is_some_and(|r| !r.is_over(Duration::ZERO)) {
            return Err(PluginError::new("the plugin is still stopping"));
        }
        *running = None;
        let state = self.state();
        if state != PackageState::Ready {
            return Err(PluginError::new(state.text()));
        }
        let stub = Manifest::parse(self.slot.stub)
            .map_err(|_| PluginError::new("this app has no valid slot for the plugin"))?;
        let grants = self.packages.grants(&stub.id);
        if !grants.is_empty() && grants.iter().all(|g| g.starts_with("content:")) {
            let checked = self.packages.check(self.slot, &stub);
            if !checked.map_err(failed)?.has_code() {
                // Themes, widgets and layouts are all it is: nothing runs.
                return Ok(());
            }
        }
        let refused = |e: starorg_plugin_host::sandbox::GrantError| PluginError::new(e.to_string());
        let granted = Granted::parse(&grants).map_err(refused)?;

        let checked = if granted.data().is_some() || granted.value_count().is_some() {
            Some(self.packages.check(self.slot, &stub).map_err(failed)?)
        } else {
            None
        };
        let data = match (granted.data(), &checked) {
            (Some(most), Some(checked)) => {
                let limit = self.packages.data_limit(&stub.id);
                let limit = limit.unwrap_or(DEFAULT_DATA_LIMIT).min(most);
                let schema = checked.data_schema();
                Some(DataStart { limit, schema })
            }
            _ => None,
        };
        let values = checked.map(|c| c.values().to_vec()).unwrap_or_default();

        let load = {
            let (packages, slot) = (self.packages.clone(), self.slot);
            move || packages.load(slot, &stub)
        };
        let status = {
            let ctx = ctx.clone();
            StatusBoard::new(move || ctx.report(Report::ActivityChanged))
        };
        let reads_log = granted.log().is_some();
        let start = {
            let (ctx, changed) = (ctx.clone(), ctx.clone());
            Start {
                audit: Arc::new(move |scope, counts| audit_counts(&ctx, scope, counts)),
                changed: Arc::new(move || changed.report(Report::ActivityChanged)),
                data,
                values,
            }
        };
        let audit = ctx.clone();
        #[cfg_attr(not(feature = "relay-plugin"), allow(unused_mut))]
        let mut services = self.services.for_slot(self.slot, start);
        #[cfg(feature = "relay-plugin")]
        let relay = self.relay();
        #[cfg(feature = "relay-plugin")]
        if let Some(link) = relay.as_ref().and_then(|r| r.slot()) {
            services.push(Box::new(super::relay::service::RelayService::new(
                link.clone(),
            )));
        }
        let (runner, control) = Runner::new(RunnerParts {
            rank: self.rank,
            totals: self.totals.clone(),
            granted,
            guest: Box::new(EngineGuest::new(Box::new(load))),
            services,
            status: status.clone(),
            clock: Arc::new(SystemClock),
            random: Box::new(random),
            app_version: env!("CARGO_PKG_VERSION").into(),
            on_denied: Arc::new(move |scope, what| audit_denied(&audit, scope, what)),
        })
        .map_err(refused)?;

        #[cfg(feature = "relay-plugin")]
        let attached = relay
            .as_ref()
            .and_then(|r| r.slot())
            .map(|l| (l.clone(), l.attach(control.clone(), status.clone())));
        #[cfg(feature = "relay-plugin")]
        let failed_now = self.failed.clone();
        let (tx, done) = channel::<()>();
        std::thread::Builder::new()
            .name("sandboxed-plugin".into())
            .spawn(move || {
                // `run` holds back every panic of the runner, its services and the engine.
                let ended = run(runner);
                #[cfg(feature = "relay-plugin")]
                if let Some((link, no)) = attached {
                    link.detach(no);
                }
                drop(tx);
                if let Ended::Failed(why) = ended {
                    #[cfg(feature = "relay-plugin")]
                    {
                        failed_now.store(true, Ordering::SeqCst);
                        if let Some(relay) = relay {
                            super::relay::failed(&relay, &why);
                        }
                    }
                    ctx.report(Report::Failed(why.to_string()));
                }
            })
            .map_err(|_| PluginError::new("the plugin's thread could not be started"))?;
        *running = Some(Arc::new(Running {
            control,
            status,
            done: Mutex::new(done),
            reads_log,
        }));
        Ok(())
    }
}

impl Plugin for SlotPlugin {
    fn manifest(&self) -> &'static str {
        self.slot.stub
    }

    fn availability(&self) -> Availability {
        if super::in_this_flavour() {
            Availability::Available
        } else {
            Availability::Unavailable(Unavailable::StoreBuild)
        }
    }

    /// Asked at every pass of the plugin host.
    fn enabled(&self) -> bool {
        let on = self
            .options
            .as_ref()
            .and_then(|o| o.get(self.slot.id, SWITCH))
            .unwrap_or(false);
        #[cfg(feature = "relay-plugin")]
        {
            if !on {
                self.failed.store(false, Ordering::SeqCst);
            }
            self.sync_relay(on);
        }
        on
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.options
            .as_ref()
            .ok_or_else(|| PluginError::new("this app keeps no plugin switches"))?
            .set(self.slot.id, SWITCH, on)
            .map_err(PluginError::new)?;
        #[cfg(feature = "relay-plugin")]
        if !on && let Some(relay) = self.relay() {
            relay.plugin_switched_off();
        }
        Ok(SwitchOutcome::Done)
    }

    fn readiness(&self) -> Readiness {
        self.state().readiness(None)
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        let started = self.start_now(ctx);
        #[cfg(feature = "relay-plugin")]
        {
            self.failed.store(started.is_err(), Ordering::SeqCst);
            self.sync_relay(true);
        }
        started
    }

    fn stop(&self, why: StopReason) {
        let Some(r) = lock(&self.running).clone() else {
            return;
        };
        let changing = PluginId::parse(self.slot.id).is_ok_and(|id| self.packages.is_changing(&id));
        r.control.stop(match why {
            // An update, a removal or another grant: the user's own doing.
            StopReason::Blocked if changing => WireReason::ModeChange,
            StopReason::SwitchedOff | StopReason::Failed => WireReason::SwitchedOff,
            StopReason::ProviderPaused => WireReason::ModeChange,
            StopReason::Blocked => WireReason::Blocked,
            StopReason::AppExit => WireReason::AppExit,
        });
        if !r.is_over(GRACE) {
            r.control.interrupt();
            // Still not over: it carries out nothing any more, and `start` refuses until it is.
            r.is_over(GRACE);
        }
    }

    fn activity(&self) -> Option<String> {
        let running = lock(&self.running).clone()?;
        if running.reads_log && !self.services.logs().is_reading() {
            return Some(LOG_IS_OFF.into());
        }
        #[cfg(feature = "relay-plugin")]
        if let Some(relay) = self.relay() {
            return Some(super::relay::activity(&relay));
        }
        let status = running.status.get()?;
        Some(
            match status.state {
                StatusState::Off => "Off",
                StatusState::Connecting => "Connecting",
                StatusState::Waiting => "Waiting",
                StatusState::Connected => "Connected",
                StatusState::NeedsSignIn => "Needs a sign-in",
                StatusState::Replaced => "Replaced by another connection",
                StatusState::Refused => "Refused",
                StatusState::Unreachable => "Not reachable",
            }
            .into(),
        )
    }
}

/// The text of a start that failed, as the runner's own thread reports it.
fn failed(why: Failure) -> PluginError {
    PluginError::new(why.to_string())
}

/// 32 bytes of the system's secure random numbers, as hex.
pub(super) fn random() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).ok()?;
    Some(starorg_plugin_host::package::hex(&b))
}
