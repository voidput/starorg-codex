//! The host side of a plugin's context, and the broker checks of spec section 7.
//!
//! One [`CtxLink`] per plugin start. Every call checks that its start is still live, so a
//! thread a plugin left behind after `stop` reaches nothing. Every refusal of `subscribe`,
//! `publisher` and a frame tap is an audit entry; the entry names ids, never values.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use starorg_plugin_api::{
    CtxBackend, Denied, FrameName, LogLevel, PluginId, PluginState, Report, Storage,
};
use starorg_signals::frames::{Frame, FrameClass, FrameTap};
use starorg_signals::{
    Access, Family, Publisher, Selector, SignalDef, SignalId, SubOptions, Subscription,
};

use crate::audit::AuditKind;
use crate::host::{Msg, Shared, lock};
use crate::registry::PluginOrigin;

pub(crate) struct CtxLink {
    shared: Arc<Shared>,
    idx: usize,
    run: u64,
    tx: Sender<Msg>,
}

/// What a plugin may read: its `signals`, cut by what some plugin publishes, cut by the
/// catalogue. Sorted ids.
struct Effective(Vec<SignalId>);

impl Access for Effective {
    fn allows(&self, def: &SignalDef) -> bool {
        SignalId::of(def.id).is_some_and(|id| self.0.binary_search(&id).is_ok())
    }
}

/// The family owned by some registered plugin's `publish`.
fn published(shared: &Shared, family: Family) -> bool {
    shared
        .statics
        .iter()
        .any(|s| s.manifest.capabilities.publish.contains(&family))
}

impl CtxLink {
    pub(crate) fn new(shared: Arc<Shared>, idx: usize, run: u64, tx: Sender<Msg>) -> CtxLink {
        CtxLink {
            shared,
            idx,
            run,
            tx,
        }
    }

    fn live(&self) -> bool {
        self.shared.live(self.idx, self.run)
    }

    fn deny(&self, what: &str, why: &str) -> Denied {
        self.shared.audit(self.idx, AuditKind::Denied, what);
        Denied::new(what, why)
    }

    fn effective(&self) -> Vec<SignalId> {
        let caps = &self.shared.statics[self.idx].manifest.capabilities;
        caps.selector()
            .ids()
            .iter()
            .copied()
            .filter(|id| published(&self.shared, id.def().family))
            .collect()
    }
}

impl CtxBackend for CtxLink {
    fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied> {
        // A pattern that does not parse is named by a placeholder: plugin text is not
        // copied into the audit list.
        let Ok(asked) = Selector::parse(&[pattern]) else {
            return Err(self.deny("<not a signal pattern>", "not a signal pattern"));
        };
        if !self.live() {
            return Err(self.deny(pattern, "the plugin is not running"));
        }
        let caps = &self.shared.statics[self.idx].manifest.capabilities;
        let listed = caps.selector().ids();
        if let Some(id) = asked
            .ids()
            .iter()
            .find(|id| listed.binary_search(id).is_err())
        {
            return Err(self.deny(
                pattern,
                &format!("{id} is not in the manifest's signals (identity signals by exact id)"),
            ));
        }
        if let Some(id) = asked
            .ids()
            .iter()
            .find(|id| !published(&self.shared, id.def().family))
        {
            return Err(self.deny(
                pattern,
                &format!("no plugin publishes {}.*", id.def().family.prefix()),
            ));
        }
        let opts = SubOptions {
            sources: caps.signal_sources,
            ..SubOptions::default()
        };
        let sub = self
            .shared
            .bus
            .subscribe(&asked, opts, &Effective(self.effective()))
            .map_err(|e| self.deny(pattern, &e.to_string()))?;
        if !self.shared.keep(self.idx, self.run, sub.revoker()) {
            return Err(self.deny(pattern, "the plugin is not running"));
        }
        Ok(sub)
    }

    fn publisher(&self, family: &str) -> Result<Publisher, Denied> {
        let stem = family.strip_suffix(".*").unwrap_or(family);
        let Some(fam) = Family::ALL.into_iter().find(|f| f.prefix() == stem) else {
            return Err(self.deny("<not a family>", "not a signal family"));
        };
        let what = format!("{}.*", fam.prefix());
        if !self.live() {
            return Err(self.deny(&what, "the plugin is not running"));
        }
        let st = &self.shared.statics[self.idx];
        if !st.manifest.capabilities.publish.contains(&fam) {
            return Err(self.deny(&what, "not in the manifest's publish"));
        }
        let publisher = self
            .shared
            .bus
            .publisher(st.owner, &[fam])
            .map_err(|e| self.deny(&what, &e.to_string()))?;
        if !self.shared.keep(self.idx, self.run, publisher.revoker()) {
            return Err(self.deny(&what, "the plugin is not running"));
        }
        Ok(publisher)
    }

    fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
        if !self.live() {
            return Err(Denied::new(id, "the plugin is not running"));
        }
        let st = &self.shared.statics[self.idx];
        let Some(&dep) = st
            .requires
            .iter()
            .chain(&st.optional)
            .find(|&&d| self.shared.statics[d].manifest.id.as_str() == id)
        else {
            return Err(Denied::new(id, "not in requires or optional"));
        };
        lock(&self.shared.states)
            .get(dep)
            .cloned()
            .ok_or_else(|| Denied::new(id, "no state yet"))
    }

    fn report(&self, report: Report) {
        use std::sync::atomic::Ordering;
        // A start that is over reports nothing, and one plugin cannot queue without bound.
        if !self.live() {
            return;
        }
        // Before the count: any report that is queued already brings it about.
        if report == Report::PageChanged {
            self.shared.republish.store(true, Ordering::SeqCst);
        }
        let queued = &self.shared.reports[self.idx];
        if queued.fetch_add(1, Ordering::SeqCst) >= crate::host::REPORTS_QUEUED {
            queued.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        let _ = self.tx.send(Msg::Report {
            idx: self.idx,
            run: self.run,
            report,
        });
    }

    fn log(&self, level: LogLevel, line: &str) {
        if self.live() {
            self.shared.push_log(self.idx, level, line);
        }
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn option(&self, key: &str) -> Option<bool> {
        crate::options::value(&self.shared, self.idx, key)
    }

    fn choice(&self, key: &str) -> Option<String> {
        crate::options::choice(&self.shared, self.idx, key)
    }

    fn storage(&self) -> Result<Storage, Denied> {
        if !self.live() {
            return Err(self.deny("storage", "the plugin is not running"));
        }
        let Some(cap) = self.shared.statics[self.idx].manifest.capabilities.storage else {
            return Err(self.deny("storage", "not in the manifest"));
        };
        let Some(dir) = self.shared.storage_dir.clone() else {
            return Err(Denied::new("storage", "this host keeps no plugin storage"));
        };
        Ok(Storage::new(Arc::new(crate::storage::Space {
            shared: self.shared.clone(),
            idx: self.idx,
            run: self.run,
            dir,
            cap,
        })))
    }
}

/// Which plugin and which start a context belongs to, if this host made it.
pub(crate) fn ctx_of(
    shared: &Arc<Shared>,
    ctx: &starorg_plugin_api::PluginCtx,
) -> Option<(usize, u64)> {
    let link = ctx.backend_any()?.downcast_ref::<CtxLink>()?;
    Arc::ptr_eq(&link.shared, shared).then_some((link.idx, link.run))
}

/// A refusal made by the runner of a sandboxed plugin (`crate::sandbox`), under the plugin the
/// context belongs to. Kept when its start is over: a late refusal is still one.
pub(crate) fn audit_denied(ctx: &starorg_plugin_api::PluginCtx, what: &str) {
    audit(ctx, AuditKind::Denied, what);
}

/// An entry under the plugin the context belongs to.
pub(crate) fn audit(ctx: &starorg_plugin_api::PluginCtx, kind: AuditKind, what: &str) {
    if let Some(link) = ctx.backend_any().and_then(|b| b.downcast_ref::<CtxLink>()) {
        link.shared.audit(link.idx, kind, what);
    }
}

/// One frame class for one built-in. Reads nothing while that plugin is not started; one
/// minted from a context reads only during that start.
pub struct FrameReader {
    shared: Arc<Shared>,
    idx: usize,
    /// `Some`: bound to that start.
    run: Option<u64>,
    class: FrameClass,
    tap: FrameTap,
}

impl FrameReader {
    pub fn class(&self) -> FrameClass {
        self.class
    }

    fn reading(&self) -> bool {
        match self.run {
            Some(run) => self.shared.live(self.idx, run),
            None => self.shared.started(self.idx),
        }
    }

    /// `None`: no stream, or the plugin is not started.
    pub fn latest(&self) -> Option<Frame> {
        if !self.reading() {
            return None;
        }
        self.tap.latest(self.class)
    }

    /// Blocks the caller's own thread until a frame newer than `after` is there.
    pub fn next(&self, after: u64, timeout: Duration) -> Option<Frame> {
        if !self.reading() {
            return None;
        }
        // Again after the wait: a plugin stopped while it waited gets nothing.
        self.tap
            .next(self.class, after, timeout)
            .filter(|_| self.reading())
    }
}

pub(crate) fn frame_tap(
    shared: &Arc<Shared>,
    id: &str,
    class: FrameClass,
) -> Result<FrameReader, Denied> {
    let idx = PluginId::parse(id)
        .ok()
        .and_then(|p| shared.index.get(&p).copied())
        .ok_or_else(|| Denied::new(id, "no such plugin"))?;
    tap_for(shared, idx, None, class)
}

/// A reader minted from a plugin's own context: that plugin, that start only.
pub(crate) fn frame_tap_for(
    shared: &Arc<Shared>,
    ctx: &starorg_plugin_api::PluginCtx,
    class: FrameClass,
) -> Result<FrameReader, Denied> {
    let (idx, run) =
        ctx_of(shared, ctx).ok_or_else(|| Denied::new("frames", "not a context of this host"))?;
    if !shared.live(idx, run) {
        return Err(Denied::new("frames", "the plugin is not running"));
    }
    tap_for(shared, idx, Some(run), class)
}

fn tap_for(
    shared: &Arc<Shared>,
    idx: usize,
    run: Option<u64>,
    class: FrameClass,
) -> Result<FrameReader, Denied> {
    let name = match class {
        FrameClass::Raw => FrameName::Raw,
        FrameClass::BridgeV1 => FrameName::BridgeV1,
    };
    let st = &shared.statics[idx];
    let refuse = |why: &str| {
        shared.audit(idx, AuditKind::Denied, &format!("frames:{}", name.as_str()));
        Err(Denied::new(name.as_str(), why))
    };
    if st.origin != PluginOrigin::BuiltIn {
        return refuse("frame classes are for built-in plugins only");
    }
    if !st.manifest.capabilities.frames.contains(&name) {
        return refuse("not in the manifest's frames");
    }
    Ok(FrameReader {
        shared: shared.clone(),
        idx,
        run,
        class,
        tap: shared.bus.frames(),
    })
}
