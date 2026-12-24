//! The action service (spec section 7, task H15; shape from v2-telemetry-plugin.md section 6).
//!
//! A press reaches a game only through here. The host builds every [`Press`] and its
//! [`Origin`]: both have private fields, no public constructor, no `Default`, no `Clone` and
//! no `Deserialize`, so a consumer can supply neither (threat model R25). The triggers switch
//! is read by the host for every press, through the function the app gave when it built the
//! service; a consumer cannot pass it in. Every press is one audit entry, whatever the
//! outcome (R28).
//!
//! The provider (the telemetry plugin) implements [`ActionProvider`] and registers itself
//! while it runs. Its answer types are its own: the host crate knows no game.
//!
//! `Press` cannot be built outside this crate:
//!
//! ```compile_fail,E0451
//! let p = starorg_plugin_host::Press {
//!     origin: todo!(),
//!     action: "v_example".to_string(),
//!     hold_ms: None,
//!     confirmed: true,
//!     armed: true,
//! };
//! ```
//!
//! and neither can its origin:
//!
//! ```compile_fail,E0451
//! let o = starorg_plugin_host::Origin { kind: todo!() };
//! ```

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use starorg_plugin_api::{Denied, PluginId, Trusted};

use crate::audit::AuditKind;
use crate::host::{Shared, lock};
use crate::registry::PluginOrigin;

/// The saved triggers switch (`[experimental] telemetry` and `telemetry_triggers` in the
/// app), read once per press and per list. Given by the app when it builds the service.
pub type TriggersSwitch = Arc<dyn Fn() -> bool + Send + Sync>;

/// Longest action name the audit list copies. Longer or odd names are recorded as a
/// placeholder.
pub const AUDIT_ACTION_CHARS: usize = 64;

/// What kind of origin a press has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OriginKind {
    /// A window of the app (the press button and its confirm dialog).
    Ui,
    /// A built-in plugin that holds an [`ActionPort`] (the bridge for its API clients).
    ApiClient,
}

impl OriginKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            OriginKind::Ui => "ui",
            OriginKind::ApiClient => "api",
        }
    }
}

#[derive(Debug)]
enum OriginInner {
    Ui { window: String },
    ApiClient { plugin: PluginId },
}

/// Who asked for a press. Built by the host only. `DeviceInput` comes with P4 and needs a
/// report the host itself read (R25, second half).
#[derive(Debug)]
pub struct Origin {
    kind: OriginInner,
}

impl Origin {
    pub fn kind(&self) -> OriginKind {
        match self.kind {
            OriginInner::Ui { .. } => OriginKind::Ui,
            OriginInner::ApiClient { .. } => OriginKind::ApiClient,
        }
    }

    /// The window label of a `Ui` press.
    pub fn window(&self) -> Option<&str> {
        match &self.kind {
            OriginInner::Ui { window } => Some(window),
            OriginInner::ApiClient { .. } => None,
        }
    }

    /// The plugin of an `ApiClient` press.
    pub fn plugin(&self) -> Option<&PluginId> {
        match &self.kind {
            OriginInner::ApiClient { plugin } => Some(plugin),
            OriginInner::Ui { .. } => None,
        }
    }
}

/// One press, as the provider receives it. The provider still checks everything its gate
/// checks today (the game's list, hold range, in flight, debounce, `DANGEROUS` needs
/// `confirmed`).
#[derive(Debug)]
pub struct Press {
    origin: Origin,
    action: String,
    hold_ms: Option<u32>,
    confirmed: bool,
    armed: bool,
}

impl Press {
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn hold_ms(&self) -> Option<u32> {
        self.hold_ms
    }

    /// The origin's own path confirmed it (the window's dialog, or the bridge's approved list
    /// plus the client's `confirm`).
    pub fn confirmed(&self) -> bool {
        self.confirmed
    }

    /// The host read the triggers switch for this press and it was on. A press the switch
    /// refused never reaches the provider, so a provider only ever sees `true`; the gate
    /// still takes it.
    pub fn armed(&self) -> bool {
        self.armed
    }
}

/// What the audit list says about a provider's answer: a short snake_case word (`ok`,
/// `refused_debounced`, `error`, `unknown`). Anything else is recorded as `other`.
pub trait PressOutcome {
    fn audit_word(&self) -> String;
}

/// Implemented by the telemetry plugin and registered while it runs.
pub trait ActionProvider: Send + Sync + 'static {
    /// The provider's list of actions (`TelemetryActions` in the app).
    type Actions;
    /// The provider's answer to one press (`TelemetryTriggerResult` in the app).
    type Outcome: PressOutcome;

    fn list(&self, armed: bool) -> Self::Actions;
    fn press(&self, press: &Press) -> Self::Outcome;
}

/// Why the host answered a press itself. Nothing reached the provider, except for
/// `Unknown`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PressError {
    /// The triggers switch, read for this press, is off.
    TriggersOff,
    /// No provider is registered, or its plugin is not running. Nothing is queued.
    NoProvider,
    /// The plugin that holds the port is not running.
    NotRunning,
    /// The provider panicked while it handled the press: the outcome is unknown. Never
    /// retried.
    Unknown,
}

impl PressError {
    pub const fn audit_word(&self) -> &'static str {
        match self {
            PressError::TriggersOff => "refused_triggers_off",
            PressError::NoProvider => "refused_no_provider",
            PressError::NotRunning => "refused_not_running",
            PressError::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for PressError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PressError::TriggersOff => "game actions are switched off",
            PressError::NoProvider => "nothing can press actions now",
            PressError::NotRunning => "the plugin is not running",
            PressError::Unknown => "the press was sent but its outcome is unknown",
        })
    }
}

impl std::error::Error for PressError {}

struct Inner<P: ActionProvider> {
    shared: Arc<Shared>,
    /// The provider plugin's index.
    provider_idx: usize,
    triggers: TriggersSwitch,
    provider: Mutex<Option<Arc<P>>>,
}

/// The host's action service: one per provider. Cheap to clone.
pub struct ActionService<P: ActionProvider> {
    inner: Arc<Inner<P>>,
}

impl<P: ActionProvider> Clone for ActionService<P> {
    fn clone(&self) -> Self {
        ActionService {
            inner: self.inner.clone(),
        }
    }
}

/// A built-in's handle for presses. Its origin is fixed to that plugin's id.
pub struct ActionPort<P: ActionProvider> {
    inner: Arc<Inner<P>>,
    idx: usize,
    /// `Some`: minted from a context, good for that start only.
    run: Option<u64>,
}

/// What the provider plugin gets: it can register itself and nothing else (no port for
/// another plugin, no press with a made-up origin).
pub struct ProviderSlot<P: ActionProvider> {
    inner: Arc<Inner<P>>,
}

impl<P: ActionProvider> ProviderSlot<P> {
    /// As [`ActionService::set_provider`].
    pub fn set(&self, provider: Option<Arc<P>>) {
        *lock(&self.inner.provider) = provider;
    }
}

fn index(shared: &Shared, id: &str) -> Option<usize> {
    PluginId::parse(id)
        .ok()
        .and_then(|p| shared.index.get(&p).copied())
}

/// An action name as the audit list may copy it.
fn audit_action(action: &str) -> &str {
    let ok = !action.is_empty()
        && action.len() <= AUDIT_ACTION_CHARS
        && action
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok { action } else { "<not an action name>" }
}

fn audit_word(word: &str) -> &str {
    let ok = !word.is_empty()
        && word.len() <= 32
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok { word } else { "other" }
}

pub(crate) fn service<P: ActionProvider>(
    shared: &Arc<Shared>,
    provider: &str,
    triggers: TriggersSwitch,
) -> Result<ActionService<P>, Denied> {
    let idx = index(shared, provider).ok_or_else(|| Denied::new(provider, "no such plugin"))?;
    if shared.statics[idx].origin != PluginOrigin::BuiltIn {
        shared.audit(idx, AuditKind::Denied, "actions:provider");
        return Err(Denied::new(
            provider,
            "an action provider must be a built-in plugin",
        ));
    }
    Ok(ActionService {
        inner: Arc::new(Inner {
            shared: shared.clone(),
            provider_idx: idx,
            triggers,
            provider: Mutex::new(None),
        }),
    })
}

impl<P: ActionProvider> ActionService<P> {
    /// The provider registers itself when it starts and passes `None` when it stops. A
    /// press while none is registered is refused, never queued.
    pub fn set_provider(&self, provider: Option<Arc<P>>) {
        *lock(&self.inner.provider) = provider;
    }

    /// The id of the provider plugin.
    pub fn provider_id(&self) -> &PluginId {
        &self.inner.shared.statics[self.inner.provider_idx]
            .manifest
            .id
    }

    /// The handle to give the provider plugin: it can only register itself. Hand this, not
    /// the service, to plugin code.
    pub fn provider_slot(&self) -> ProviderSlot<P> {
        ProviderSlot {
            inner: self.inner.clone(),
        }
    }

    /// A port for a built-in that lists `press` in `trusted`, named by id. For the app's own
    /// wiring only: plugin code gets its port from its context ([`Self::port_for`]).
    pub fn port(&self, id: &str) -> Result<ActionPort<P>, Denied> {
        let shared = &self.inner.shared;
        let idx = index(shared, id).ok_or_else(|| Denied::new(id, "no such plugin"))?;
        self.port_at(idx, None)
    }

    /// A port minted from a plugin's own context: it presses as that plugin, during that start
    /// only. Refused for a context this host did not make or whose start is over.
    pub fn port_for(&self, ctx: &starorg_plugin_api::PluginCtx) -> Result<ActionPort<P>, Denied> {
        let shared = &self.inner.shared;
        let (idx, run) = crate::link::ctx_of(shared, ctx)
            .ok_or_else(|| Denied::new("press", "not a context of this host"))?;
        if !shared.live(idx, run) {
            return Err(Denied::new("press", "the plugin is not running"));
        }
        self.port_at(idx, Some(run))
    }

    fn port_at(&self, idx: usize, run: Option<u64>) -> Result<ActionPort<P>, Denied> {
        let shared = &self.inner.shared;
        let st = &shared.statics[idx];
        let refuse = |why: &str| {
            shared.audit(idx, AuditKind::Denied, "trusted:press");
            Err(Denied::new("press", why))
        };
        if st.origin != PluginOrigin::BuiltIn {
            return refuse("presses are for built-in plugins only");
        }
        if !st.manifest.capabilities.trusted.contains(&Trusted::Press) {
            return refuse("press is not in the manifest's trusted");
        }
        Ok(ActionPort {
            inner: self.inner.clone(),
            idx,
            run,
        })
    }

    /// A press from a window of the app. `window` is the window's label, given by the app's
    /// command handler (never by a client).
    pub fn press_ui(
        &self,
        window: &str,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
    ) -> Result<P::Outcome, PressError> {
        let origin = Origin {
            kind: OriginInner::Ui {
                window: window.to_string(),
            },
        };
        self.inner
            .press(self.inner.provider_idx, origin, action, hold_ms, confirmed)
    }

    /// The provider's list, with the switch read now. `None`: no provider is running.
    pub fn list(&self) -> Option<P::Actions> {
        let armed = self.inner.armed();
        let provider = self.inner.running_provider()?;
        catch_unwind(AssertUnwindSafe(|| provider.list(armed))).ok()
    }
}

impl<P: ActionProvider> ActionPort<P> {
    /// The plugin this port presses for.
    pub fn plugin(&self) -> &PluginId {
        &self.inner.shared.statics[self.idx].manifest.id
    }

    /// One press, origin `ApiClient` under this port's plugin id. No origin argument and no
    /// switch argument: the host fills both.
    pub fn press(
        &self,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
    ) -> Result<P::Outcome, PressError> {
        let origin = Origin {
            kind: OriginInner::ApiClient {
                plugin: self.plugin().clone(),
            },
        };
        let running = match self.run {
            Some(run) => self.inner.shared.live(self.idx, run),
            None => self.inner.shared.started(self.idx),
        };
        if !running {
            self.inner.audit_press(
                self.idx,
                &origin,
                action,
                PressError::NotRunning.audit_word(),
            );
            return Err(PressError::NotRunning);
        }
        self.inner
            .press(self.idx, origin, action, hold_ms, confirmed)
    }
}

impl<P: ActionProvider> Inner<P> {
    /// The switch, read now. A switch reader that panics reads as off.
    fn armed(&self) -> bool {
        catch_unwind(AssertUnwindSafe(|| (self.triggers)())).unwrap_or(false)
    }

    fn running_provider(&self) -> Option<Arc<P>> {
        if !self.shared.started(self.provider_idx) {
            return None;
        }
        lock(&self.provider).clone()
    }

    /// The entry names the presser (`idx`), the origin kind, the action and the outcome.
    fn audit_press(&self, idx: usize, origin: &Origin, action: &str, outcome: &str) {
        let what = format!(
            "{} {} {}",
            origin.kind().as_str(),
            audit_action(action),
            audit_word(outcome)
        );
        self.shared.audit(idx, AuditKind::Press, &what);
    }

    fn press(
        &self,
        idx: usize,
        origin: Origin,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
    ) -> Result<P::Outcome, PressError> {
        let result = self.press_inner(origin, action, hold_ms, confirmed);
        let (origin, outcome) = match &result {
            // Provider code: a panic there still leaves the press audited, as `other`.
            (origin, Ok(o)) => (
                origin,
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| o.audit_word()))
                    .unwrap_or_else(|_| "other".to_string()),
            ),
            (origin, Err(e)) => (origin, e.audit_word().to_string()),
        };
        self.audit_press(idx, origin, action, &outcome);
        result.1
    }

    fn press_inner(
        &self,
        origin: Origin,
        action: &str,
        hold_ms: Option<u32>,
        confirmed: bool,
    ) -> (Origin, Result<P::Outcome, PressError>) {
        if !self.armed() {
            return (origin, Err(PressError::TriggersOff));
        }
        let Some(provider) = self.running_provider() else {
            return (origin, Err(PressError::NoProvider));
        };
        let press = Press {
            origin,
            action: action.to_string(),
            hold_ms,
            confirmed,
            armed: true,
        };
        // No host lock is held here: the provider may take its own locks and wait on the game.
        let answer = catch_unwind(AssertUnwindSafe(|| provider.press(&press)));
        (press.origin, answer.map_err(|_| PressError::Unknown))
    }
}
