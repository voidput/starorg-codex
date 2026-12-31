//! A slot as a plugin of the host: its switch, may its package run, and the thread it runs on.

use std::collections::BTreeMap;
#[cfg(feature = "relay-plugin")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use starorg_plugin_api::wasm::{MAX_OPTIONS, StatusState, StopReason as WireReason};
use starorg_plugin_api::{
    Availability, Manifest, Plugin, PluginCtx, PluginError, PluginId, Readiness, Report,
    SettingType, SettingValue, StopReason, SwitchOutcome, Unavailable,
};
use starorg_plugin_host::OptionStore;
use starorg_plugin_host::sandbox::{
    Control, Ended, Failure, Granted, PackageState, Runner, RunnerParts, StatusBoard, SystemClock,
    Totals, audit_counts, audit_denied, run,
};

use super::engine::EngineGuest;
use super::packages::Packages;
use super::services::data::DataStart;
use super::services::links::HandError;
use super::services::signin::{ClickError, SignInPhase};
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
    /// The keys of the switches a private package brings.
    own: Vec<String>,
    /// The switches it was last started with.
    options: Mutex<BTreeMap<String, bool>>,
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

    /// The plugin's switches: the `bool` settings of the slot's own manifest, and `own`, those of
    /// a private package. With the saved value or the default, which is off for `own`.
    pub(super) fn switches(&self, stub: &Manifest, own: &[String]) -> BTreeMap<String, bool> {
        let switches = stub.settings.iter().filter(|f| f.ty == SettingType::Bool);
        switches
            .take(MAX_OPTIONS)
            .map(|f| {
                let saved = self.options.as_ref();
                let saved = saved.and_then(|o| o.get(self.slot.id, &f.key));
                let default = f.default == SettingValue::Bool(true);
                (f.key.clone(), saved.unwrap_or(default))
            })
            .chain(own.iter().map(|key| (key.clone(), self.own_switch(key))))
            .collect()
    }

    /// A switch that a private package brings.
    pub fn own_switch(&self, key: &str) -> bool {
        let saved = self.options.as_ref();
        saved.and_then(|o| o.get(self.slot.id, key)) == Some(true)
    }

    /// The user changes one of those. The caller knows that the package has it.
    pub fn set_own_switch(&self, key: &str, on: bool) -> Result<(), String> {
        let options = self.options.as_ref();
        options
            .ok_or("this app keeps no plugin options")?
            .set(self.slot.id, key, on)?;
        self.option_changed();
        Ok(())
    }

    /// Switches off what an earlier package brought and `own`, the one that is there now, does
    /// not: a switch of the same name in a later one starts off.
    pub fn forget_other_switches(&self, own: &[String]) -> Result<(), String> {
        let (Some(options), Ok(stub)) = (&self.options, Manifest::parse(self.slot.stub)) else {
            return Ok(());
        };
        for key in options.keys(self.slot.id) {
            let known =
                key == SWITCH || stub.settings.iter().any(|f| f.key == key) || own.contains(&key);
            if !known && options.get(self.slot.id, &key) == Some(true) {
                options.set(self.slot.id, &key, false)?;
            }
        }
        Ok(())
    }

    /// Its switches as they are for a plugin that was never here.
    pub fn forget_switches(&self) -> Result<(), String> {
        let (Some(options), Ok(stub)) = (&self.options, Manifest::parse(self.slot.stub)) else {
            return Ok(());
        };
        for f in stub.settings.iter().filter(|f| f.ty == SettingType::Bool) {
            let default = f.default == SettingValue::Bool(true);
            if options
                .get(self.slot.id, &f.key)
                .is_some_and(|on| on != default)
            {
                options.set(self.slot.id, &f.key, default)?;
            }
        }
        self.forget_other_switches(&[])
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

    /// The user pressed Connect. The one way a sign-in starts.
    pub fn sign_in(&self) -> Result<(), ClickError> {
        self.services.sign_in(self.slot)
    }

    pub fn is_signed_in(&self) -> bool {
        self.services.is_signed_in(self.slot)
    }

    /// How far the sign-in is that the user last began.
    pub fn sign_in_phase(&self) -> SignInPhase {
        self.services.sign_in_phase(self.slot)
    }

    /// Deletes the plugin's sign-in, also with the plugin stopped, blocked or failed. A running
    /// one is told and starts again without it, whatever became of the entry.
    pub fn sign_out(&self) -> Result<(), String> {
        let gone = self.services.sign_out(self.slot);
        if let Some(control) = self.control() {
            control.sign_in_changed();
        }
        gone
    }

    /// The user said yes to a link: the running plugin gets its name and checked values.
    pub fn hand_link(
        &self,
        name: &str,
        values: crate::pluginlink::Values,
    ) -> Result<(), HandError> {
        self.services.hand_link(self.slot, name, values)
    }

    /// The user pressed a button of the plugin's page that leads to a web address.
    pub fn open_in_browser(&self, url: &str) -> Result<(), String> {
        self.services.open_in_browser(url)
    }

    /// What reads the game's log for the plugins.
    #[cfg(all(test, not(feature = "store")))]
    pub(super) fn logs(&self) -> &Arc<super::services::log::LogHub> {
        self.services.logs()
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
        if !grants.is_empty()
            && grants
                .iter()
                .all(|g| g.starts_with("content:") || g == "opens")
        {
            let checked = self.packages.check(self.slot, &stub);
            if !checked.map_err(failed)?.has_code() {
                // Themes, widgets, layouts and buttons are all it is: nothing runs.
                return Ok(());
            }
        }
        let refused = |e: starorg_plugin_host::sandbox::GrantError| PluginError::new(e.to_string());
        let granted = Granted::parse(&grants).map_err(refused)?;

        let signs_in = granted.has("sign_in") || granted.has("secrets");
        let checked = if self.slot.is_private()
            || signs_in
            || granted.data().is_some()
            || granted.value_count().is_some()
        {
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
        let sign_in = checked.as_ref().and_then(|c| c.sign_in().cloned());
        let slug = checked.as_ref().and_then(|c| c.slug());
        let own = (checked.as_ref()).map_or_else(Vec::new, |c| c.switches());
        let values = checked.map(|c| c.values().to_vec()).unwrap_or_default();

        let switches = self.switches(&stub, &own);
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
            // What its page shows: its row can read the same after it.
            let (ctx, changed) = (ctx.clone(), ctx.clone());
            Start {
                audit: Arc::new(move |scope, counts| audit_counts(&ctx, scope, counts)),
                changed: Arc::new(move || changed.report(Report::PageChanged)),
                data,
                values,
                slug,
                sign_in,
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
            options: switches.clone(),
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
            own,
            options: Mutex::new(switches),
        }));
        Ok(())
    }
}

impl Plugin for SlotPlugin {
    fn manifest(&self) -> &'static str {
        self.slot.stub
    }

    fn availability(&self) -> Availability {
        let here = if self.slot.is_private() {
            super::private_in_this_flavour()
        } else {
            super::in_this_flavour()
        };
        if here {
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

    fn option_changed(&self) {
        // Held, so that a start that has read the old values is done first.
        let running = lock(&self.running);
        let (Some(r), Ok(stub)) = (running.as_ref(), Manifest::parse(self.slot.stub)) else {
            return;
        };
        let now = self.switches(&stub, &r.own);
        let mut given = lock(&r.options);
        if *given != now {
            r.control.set_options(now.clone());
            *given = now;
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
