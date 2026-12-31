//! The reconciler: state evaluation, the transition table and holds (spec sections 5, 6).
//!
//! Owned by the host thread. A pass re-evaluates every plugin in start order, then performs
//! stops (reverse order) and starts (forward order), and repeats until nothing more changes
//! (a failed start changes its dependents). Then it reads activity lines, updates holds and
//! tells providers about demand, and publishes the list.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginRef, PluginState, ProviderState, Readiness, Reason,
    Report, SetupTarget, StopReason, SwitchOutcome, Unavailable, WaitCause,
};

use crate::audit::AuditKind;
use crate::grants;
use crate::host::{Msg, Shared, lock};
use crate::link::CtxLink;
use crate::status::{PluginStatus, SetOutcome, SetResult};

/// Shown for a panic in plugin code. The panic's own text is not shown: it can hold anything.
pub(crate) const PANIC_TEXT: &str = "the plugin stopped on an internal error";

/// Runs plugin code; a panic comes back as `None`.
fn guard<R>(f: impl FnOnce() -> R) -> Option<R> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

/// Per plugin, owned by the host thread.
struct Rt {
    avail: Availability,
    started: bool,
    run: u64,
    /// The failure text while `Failed`.
    failed: Option<String>,
    enabled: bool,
    state: PluginState,
    activity: Option<String>,
    /// The last `demand` value the plugin was told in this start.
    told: bool,
    /// Its implicit grants are in force (switch on, available).
    granted: bool,
    /// Read once at init: the row's settings link and the provider's pause note.
    setup: Option<SetupTarget>,
    note: Option<String>,
}

pub(crate) struct Core {
    shared: Arc<Shared>,
    plugins: Vec<Arc<dyn Plugin>>,
    rt: Vec<Rt>,
    tx: Sender<Msg>,
    /// Holders from outside the plugin set, per provider.
    external: BTreeMap<usize, BTreeSet<String>>,
}

fn stop_reason(state: &PluginState) -> StopReason {
    match state {
        PluginState::Off => StopReason::SwitchedOff,
        PluginState::Waiting(WaitCause::Own(_)) => StopReason::Blocked,
        PluginState::Failed { .. } => StopReason::Failed,
        PluginState::Waiting(WaitCause::Provider { .. })
        | PluginState::Unavailable(_)
        | PluginState::Running => StopReason::ProviderPaused,
    }
}

impl Core {
    pub(crate) fn new(shared: Arc<Shared>, plugins: Vec<Arc<dyn Plugin>>, tx: Sender<Msg>) -> Core {
        let rt = plugins
            .iter()
            .map(|_| Rt {
                avail: Availability::Available,
                started: false,
                run: 0,
                failed: None,
                enabled: false,
                state: PluginState::Off,
                activity: None,
                told: false,
                granted: false,
                setup: None,
                note: None,
            })
            .collect();
        Core {
            shared,
            plugins,
            rt,
            tx,
            external: BTreeMap::new(),
        }
    }

    fn n(&self) -> usize {
        self.plugins.len()
    }

    pub(crate) fn run(&mut self, rx: Receiver<Msg>) {
        self.init();
        self.pass();
        while let Ok(first) = rx.recv() {
            let mut queue = vec![first];
            queue.extend(rx.try_iter());
            let mut dirty = false;
            for msg in queue {
                match msg {
                    Msg::Report { idx, run, report } => {
                        if let Some(q) = self.shared.reports.get(idx) {
                            q.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        }
                        self.report(idx, run, report);
                        dirty = true;
                    }
                    Msg::Sync { reply } => {
                        if dirty {
                            self.pass();
                            dirty = false;
                        }
                        let _ = reply.send(());
                    }
                    Msg::SetEnabled {
                        id,
                        on,
                        confirm,
                        reply,
                    } => {
                        let outcome = self.set_enabled(&id, on, confirm);
                        self.pass();
                        dirty = false;
                        let _ = reply.send(SetResult {
                            outcome,
                            list: self.shared.list(),
                        });
                    }
                    Msg::Nudge => dirty = true,
                    Msg::Refresh { reply } => {
                        self.pass();
                        dirty = false;
                        let _ = reply.send(());
                    }
                    Msg::OptionChanged { idx, reply } => {
                        if let Some(p) = self.plugins.get(idx) {
                            let p = p.clone();
                            guard(|| p.option_changed());
                        }
                        self.pass();
                        dirty = false;
                        let _ = reply.send(());
                    }
                    Msg::Retry { id, reply } => {
                        if let Some(i) = self.find(&id) {
                            self.rt[i].failed = None;
                        }
                        self.pass();
                        dirty = false;
                        let _ = reply.send(());
                    }
                    Msg::Hold {
                        provider,
                        holder,
                        on,
                        reply,
                    } => {
                        let answer = match self.find(&provider) {
                            None => Err(format!("no plugin {provider}")),
                            Some(i) => {
                                let set = self.external.entry(i).or_default();
                                if on {
                                    set.insert(holder);
                                } else {
                                    set.remove(&holder);
                                }
                                Ok(())
                            }
                        };
                        self.pass();
                        dirty = false;
                        let _ = reply.send(answer);
                    }
                    Msg::Shutdown { reply } => {
                        self.shutdown();
                        let _ = reply.send(());
                        return;
                    }
                }
            }
            if dirty {
                self.pass();
            }
        }
        self.shutdown();
    }

    fn find(&self, id: &str) -> Option<usize> {
        let id = starorg_plugin_api::PluginId::parse(id).ok()?;
        self.shared.index.get(&id).copied()
    }

    /// Availability is fixed for the process: read once. Session-only plugins start off.
    fn init(&mut self) {
        for i in 0..self.n() {
            let plugin = self.plugins[i].clone();
            match guard(|| plugin.availability()) {
                Some(a) => self.rt[i].avail = a,
                None => self.fail(i, PANIC_TEXT.into(), "panic"),
            }
            self.rt[i].setup = guard(|| plugin.setup()).flatten();
            self.rt[i].note = guard(|| plugin.pause_note())
                .flatten()
                .map(|n| n.chars().filter(|c| !c.is_control()).collect());
            if self.shared.statics[i].manifest.session_only
                && self.rt[i].avail == Availability::Available
                && guard(|| plugin.enabled()) == Some(true)
            {
                let _ = guard(|| plugin.set_enabled(false));
            }
        }
    }

    /// Records a failure once; later ones keep the first text.
    fn fail(&mut self, i: usize, text: String, what: &str) {
        if self.rt[i].failed.is_none() {
            self.rt[i].failed = Some(text);
            self.audit_failed(i, what);
        }
    }

    fn report(&mut self, i: usize, run: u64, report: Report) {
        let Some(rt) = self.rt.get(i) else {
            return;
        };
        if !rt.started || rt.run != run {
            return; // from an earlier start
        }
        if let Report::Failed(text) = report {
            self.fail(i, text, "report");
        }
    }

    /// Steps 1 to 6 of spec section 5, first match wins. `states` holds the new states of
    /// the plugins before `i` in start order, which include every `requires` plugin.
    fn evaluate(&mut self, i: usize, states: &[PluginState]) -> PluginState {
        // The switch is read first so the row shows it whatever the state; it decides
        // nothing before step 2.
        let plugin = self.plugins[i].clone();
        let on = guard(|| plugin.enabled());
        self.rt[i].enabled = on == Some(true);
        let st = &self.shared.statics[i];
        if let Availability::Unavailable(u) = &self.rt[i].avail {
            return PluginState::Unavailable(u.clone());
        }
        if let Some(&r) = st
            .requires
            .iter()
            .find(|&&r| matches!(states[r], PluginState::Unavailable(_)))
        {
            return PluginState::Unavailable(Unavailable::Provider(
                self.shared.statics[r].plugin_ref(),
            ));
        }
        let Some(on) = on else {
            self.fail(i, PANIC_TEXT.into(), "panic");
            return self.failed_state(i);
        };
        if !on {
            self.rt[i].failed = None;
            return PluginState::Off;
        }
        if let Some(&r) = st.requires.iter().find(|&&r| !states[r].is_running()) {
            self.rt[i].failed = None;
            let provider = &self.shared.statics[r];
            let (state, reason) = match &states[r] {
                PluginState::Off => (ProviderState::Off, None),
                PluginState::Waiting(WaitCause::Own(reason)) => {
                    (ProviderState::Waiting, Some(reason.clone()))
                }
                PluginState::Waiting(WaitCause::Provider { reason, .. }) => {
                    (ProviderState::Waiting, reason.clone())
                }
                PluginState::Failed { text } => (
                    ProviderState::Failed,
                    Some(Reason::new("failed", text.clone())),
                ),
                PluginState::Unavailable(_) | PluginState::Running => {
                    (ProviderState::Unavailable, None)
                }
            };
            return PluginState::Waiting(WaitCause::Provider {
                id: provider.manifest.id.clone(),
                name: provider.manifest.name.clone(),
                state,
                reason,
            });
        }
        let Some(readiness) = guard(|| plugin.readiness()) else {
            self.fail(i, PANIC_TEXT.into(), "panic");
            return self.failed_state(i);
        };
        if let Readiness::Blocked(reason) = readiness {
            self.rt[i].failed = None;
            return PluginState::Waiting(WaitCause::Own(reason));
        }
        if self.rt[i].failed.is_some() {
            return self.failed_state(i);
        }
        PluginState::Running
    }

    fn failed_state(&self, i: usize) -> PluginState {
        PluginState::Failed {
            text: self.rt[i]
                .failed
                .clone()
                .unwrap_or_else(|| PANIC_TEXT.into()),
        }
    }

    fn evaluate_all(&mut self) -> Vec<PluginState> {
        let mut states = Vec::with_capacity(self.n());
        for i in 0..self.n() {
            let s = self.evaluate(i, &states);
            states.push(s);
        }
        *lock(&self.shared.states) = states.clone();
        states
    }

    fn set_live(&self, i: usize, run: Option<u64>) {
        lock(&self.shared.view).live[i] = run;
    }

    fn start(&mut self, i: usize) {
        self.rt[i].run += 1;
        let run = self.rt[i].run;
        self.rt[i].started = true;
        self.rt[i].told = false;
        self.set_live(i, Some(run));
        let ctx = PluginCtx::new(
            self.shared.statics[i].manifest.id.clone(),
            Arc::new(CtxLink::new(self.shared.clone(), i, run, self.tx.clone())),
        );
        let plugin = self.plugins[i].clone();
        match guard(|| plugin.start(ctx)) {
            Some(Ok(())) => self.audit_lifecycle(i, true, "start"),
            Some(Err(e)) => {
                self.fail(i, e.text, "start");
                self.stop(i, StopReason::Failed);
            }
            None => {
                self.fail(i, PANIC_TEXT.into(), "panic");
                self.stop(i, StopReason::Failed);
            }
        }
    }

    fn stop(&mut self, i: usize, why: StopReason) {
        if !self.rt[i].started {
            return;
        }
        self.rt[i].started = false;
        self.rt[i].told = false;
        self.set_live(i, None);
        let plugin = self.plugins[i].clone();
        if guard(|| plugin.stop(why)).is_none() {
            self.audit_failed(i, "panic");
        }
        // What it was handed in this start reads and writes nothing from here on, and its
        // family claims are free for its next start.
        self.shared.revoke_all(i);
        // Its device drivers go with it (its devices are released and closed).
        let devices = lock(&self.shared.devices).clone();
        if let Some(r) = devices {
            r.remove_driver(self.shared.statics[i].manifest.id.as_str());
        }
        self.audit_lifecycle(i, false, stop_name(why));
    }

    pub(crate) fn pass(&mut self) {
        let n = self.n();
        for _ in 0..=n + 1 {
            let states = self.evaluate_all();
            let mut acted = false;
            for i in (0..n).rev() {
                if self.rt[i].started && !states[i].is_running() {
                    self.stop(i, stop_reason(&states[i]));
                    acted = true;
                }
            }
            for (i, state) in states.iter().enumerate() {
                if self.rt[i].started || !state.is_running() {
                    continue;
                }
                acted = true;
                let requires = &self.shared.statics[i].requires;
                if requires.iter().all(|&r| self.rt[r].started) {
                    self.start(i);
                }
            }
            if !acted {
                break;
            }
        }
        let states = self.evaluate_all();
        for (i, state) in states.into_iter().enumerate() {
            self.rt[i].activity = if state.is_running() {
                let plugin = self.plugins[i].clone();
                guard(|| plugin.activity()).flatten()
            } else {
                None
            };
            self.rt[i].state = state;
        }
        let holders = self.holders();
        for (i, set) in holders.iter().enumerate() {
            let held = !set.is_empty();
            if self.rt[i].started && self.rt[i].told != held {
                self.rt[i].told = held;
                let plugin = self.plugins[i].clone();
                if guard(|| plugin.demand(held)).is_none() {
                    self.audit_failed(i, "panic");
                }
            }
        }
        self.grants_pass();
        self.publish(holders);
    }

    /// Per provider: the plugins with `holds = true` that are running and require it, and the
    /// holders from outside the plugin set.
    fn holders(&self) -> Vec<BTreeSet<String>> {
        let mut out = vec![BTreeSet::new(); self.n()];
        for (j, st) in self.shared.statics.iter().enumerate() {
            if st.manifest.depends.holds && self.rt[j].state.is_running() {
                for &r in &st.requires {
                    out[r].insert(st.manifest.id.to_string());
                }
            }
        }
        for (&i, set) in &self.external {
            out[i].extend(set.iter().cloned());
        }
        out
    }

    fn publish(&mut self, holders: Vec<BTreeSet<String>>) {
        // Before the list is made: what changes from here on asks for the next pass.
        let asked = (self.shared.republish).swap(false, std::sync::atomic::Ordering::SeqCst);
        let refs = |ids: &[usize]| -> Vec<PluginRef> {
            ids.iter()
                .map(|&k| self.shared.statics[k].plugin_ref())
                .collect()
        };
        let list: Vec<PluginStatus> = self
            .shared
            .statics
            .iter()
            .zip(&self.rt)
            .zip(holders)
            .enumerate()
            .map(|(i, ((st, rt), held_by))| {
                let m = &st.manifest;
                PluginStatus {
                    id: m.id.to_string(),
                    name: m.name.clone(),
                    description: m.description.clone(),
                    version: m.version.to_string(),
                    kinds: m.kinds.clone(),
                    experimental: m.experimental,
                    session_only: m.session_only,
                    origin: st.origin,
                    party: st.origin.party(m.party),
                    enabled: rt.enabled,
                    state: rt.state.clone(),
                    activity: rt.activity.clone(),
                    requires: refs(&st.requires),
                    optional: refs(&st.optional),
                    used_by: refs(&st.used_by),
                    held_by: held_by.into_iter().collect(),
                    grants: self.grants(i),
                    setup: rt.setup.clone(),
                    note: rt.note.clone(),
                    options: crate::options::statuses(&self.shared, i),
                }
            })
            .collect();
        let changed = {
            let mut view = lock(&self.shared.view);
            let changed = view.list != list;
            view.list = list;
            changed
        };
        if changed || asked {
            let sink = lock(&self.shared.sink).clone();
            if let Some(sink) = sink {
                let list = self.shared.list();
                let _ = guard(|| sink(&list));
            }
        }
    }

    /// The plugins that require `i`, directly or through others.
    fn dependents(&self, i: usize) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let mut todo = vec![i];
        while let Some(k) = todo.pop() {
            for &d in &self.shared.statics[k].used_by {
                if out.insert(d) {
                    todo.push(d);
                }
            }
        }
        out
    }

    fn set_enabled(&mut self, id: &str, on: bool, confirm: bool) -> SetOutcome {
        let Some(i) = self.find(id) else {
            return SetOutcome::Refused(format!("no plugin {id}"));
        };
        if let PluginState::Unavailable(_) = self.rt[i].state {
            return SetOutcome::Refused("not available in this version of the app".into());
        }
        if !on {
            let pauses: Vec<usize> = self
                .dependents(i)
                .into_iter()
                .filter(|&d| {
                    self.rt[d].enabled
                        && matches!(
                            self.rt[d].state,
                            PluginState::Running | PluginState::Waiting(_)
                        )
                })
                .collect();
            if !pauses.is_empty() && !confirm {
                return SetOutcome::NeedsConfirm {
                    pauses: pauses
                        .iter()
                        .map(|&d| self.shared.statics[d].plugin_ref())
                        .collect(),
                };
            }
            // Pause: running dependents stop first, in reverse start order.
            let all = self.dependents(i);
            for d in (0..self.n()).rev() {
                if all.contains(&d) {
                    self.stop(d, StopReason::ProviderPaused);
                }
            }
        }
        let plugin = self.plugins[i].clone();
        match guard(|| plugin.set_enabled(on)) {
            Some(Ok(SwitchOutcome::Done)) => SetOutcome::Done,
            Some(Ok(SwitchOutcome::NeedsSetup(target))) => SetOutcome::NeedsSetup(target),
            Some(Err(e)) => SetOutcome::Refused(e.text),
            None => {
                self.fail(i, PANIC_TEXT.into(), "panic");
                SetOutcome::Refused(PANIC_TEXT.into())
            }
        }
    }

    fn shutdown(&mut self) {
        for i in (0..self.n()).rev() {
            self.stop(i, StopReason::AppExit);
        }
        for i in 0..self.n() {
            self.set_live(i, None);
        }
    }

    fn audit_lifecycle(&self, i: usize, started: bool, what: &str) {
        let kind = if started {
            AuditKind::Started
        } else {
            AuditKind::Stopped
        };
        self.shared.audit(i, kind, what);
    }

    fn audit_failed(&self, i: usize, what: &str) {
        self.shared.audit(i, AuditKind::Failed, what);
    }

    /// Grants follow the switch: on and available grants every manifest entry, off revokes
    /// them. One audit entry per entry and change.
    fn grants_pass(&mut self) {
        for i in 0..self.n() {
            let want =
                self.rt[i].enabled && !matches!(self.rt[i].state, PluginState::Unavailable(_));
            if want == self.rt[i].granted {
                continue;
            }
            self.rt[i].granted = want;
            let kind = if want {
                AuditKind::Granted
            } else {
                AuditKind::Revoked
            };
            for g in grants::implicit(&self.shared.statics[i].manifest, false) {
                self.shared.audit(i, kind, &grants::what(&g));
            }
        }
    }

    fn grants(&self, i: usize) -> Vec<crate::status::Grant> {
        if !self.rt[i].granted {
            return Vec::new();
        }
        grants::implicit(
            &self.shared.statics[i].manifest,
            self.rt[i].state.is_running(),
        )
    }
}

fn stop_name(why: StopReason) -> &'static str {
    match why {
        StopReason::SwitchedOff => "switched_off",
        StopReason::ProviderPaused => "provider_paused",
        StopReason::Blocked => "blocked",
        StopReason::Failed => "failed",
        StopReason::AppExit => "app_exit",
    }
}
