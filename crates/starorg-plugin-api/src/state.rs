//! State, reason, availability and report types (spec sections 3 and 5).
//!
//! A [`PluginState`] is computed by the host from availability, the switch, the states of the
//! `requires` plugins, readiness and the last start. It is never stored.

use std::fmt;

use crate::id::PluginId;

/// Where the user fixes something: a Settings anchor (`settings-live-telemetry`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SetupTarget(pub String);

impl SetupTarget {
    pub fn new(anchor: impl Into<String>) -> SetupTarget {
        SetupTarget(anchor.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a plugin cannot run now. Shown as is; a dependent's state carries its provider's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    /// Stable, snake_case: `pick_channel`, `port_in_use`.
    pub code: String,
    /// A full sentence part, shown as is: "pick a channel".
    pub text: String,
    pub fix: Option<SetupTarget>,
}

impl Reason {
    pub fn new(code: impl Into<String>, text: impl Into<String>) -> Reason {
        Reason {
            code: code.into(),
            text: text.into(),
            fix: None,
        }
    }

    pub fn with_fix(mut self, fix: SetupTarget) -> Reason {
        self.fix = Some(fix);
        self
    }
}

/// A plugin and its display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRef {
    pub id: PluginId,
    pub name: String,
}

/// Fixed for the life of the process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    Unavailable(Unavailable),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    NotInThisBuild,
    StoreBuild,
    Platform,
    /// A plugin in `requires` is unavailable (spec section 12: "with the provider named").
    /// Set by the host for a dependent; a plugin does not return it.
    Provider(PluginRef),
}

/// The answer to switching a plugin on or off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchOutcome {
    Done,
    /// Cannot be done in one click (telemetry needs a channel and writes `USER.cfg`): nothing
    /// changed, the UI opens the target.
    NeedsSetup(SetupTarget),
}

/// The plugin's own conditions only (port free, channel picked, game version).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    Blocked(Reason),
}

/// Why the host calls [`crate::Plugin::stop`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StopReason {
    SwitchedOff,
    /// A `requires` plugin left `Running`. The switch is untouched; it starts again when the
    /// provider is back.
    ProviderPaused,
    /// Its own readiness went to `Blocked`.
    Blocked,
    Failed,
    AppExit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginState {
    Off,
    Waiting(WaitCause),
    /// It can serve. Not "the game is up": live telemetry with the game closed is `Running`.
    Running,
    Failed {
        text: String,
    },
    Unavailable(Unavailable),
}

impl PluginState {
    pub fn is_running(&self) -> bool {
        matches!(self, PluginState::Running)
    }

    /// `off`, `waiting`, `running`, `failed`, `unavailable`.
    pub fn name(&self) -> &'static str {
        match self {
            PluginState::Off => "off",
            PluginState::Waiting(_) => "waiting",
            PluginState::Running => "running",
            PluginState::Failed { .. } => "failed",
            PluginState::Unavailable(_) => "unavailable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitCause {
    /// A required plugin is not running. Its own reason comes along, never a bare "waiting".
    Provider {
        id: PluginId,
        name: String,
        state: ProviderState,
        reason: Option<Reason>,
    },
    /// The plugin's own condition.
    Own(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProviderState {
    Off,
    Waiting,
    Failed,
    Unavailable,
}

/// What a plugin tells the host. Only queues; safe to send under the plugin's own locks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// The host calls `readiness()` again.
    ReadinessChanged,
    ActivityChanged,
    /// Something the app shows of the plugin beside its row in the host's list has changed (a
    /// sign-in it keeps, its first saved bytes): the list goes to the windows again, also when
    /// it reads the same.
    PageChanged,
    /// A plugin thread died or gave up.
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

/// A call into the plugin failed. The text is shown in the row; keep it free of values.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct PluginError {
    pub text: String,
}

impl PluginError {
    pub fn new(text: impl Into<String>) -> PluginError {
        PluginError { text: text.into() }
    }
}

/// The broker refused a call from a plugin.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub struct Denied {
    /// What was asked for: a pattern, a family, a plugin id, a frame class.
    pub what: String,
    pub why: String,
}

impl Denied {
    pub fn new(what: impl Into<String>, why: impl Into<String>) -> Denied {
        Denied {
            what: what.into(),
            why: why.into(),
        }
    }
}

impl fmt::Display for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "denied {}: {}", self.what, self.why)
    }
}
