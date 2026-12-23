//! The stream overlay in contract form (docs/plans/specs/obs-overlay.md): local OBS Browser
//! Source pages of Live telemetry on `127.0.0.1`. Self-contained like [`super::lan`]: types,
//! the [`OverlayBackend`] half of the backend and the commands live here; both backends
//! implement it over [`crate::overlay::OverlayHost`]. Mirrored in
//! `app/src/lib/contract/overlay.ts`.
//!
//! - Off by default: `config.toml` `[overlay]` holds the switch, the port and, per overlay,
//!   only what differs from its preset. No secret is in that section; the overlay has none.
//! - Listens only while the switch and Live telemetry are both on, on a port Settings accepts
//!   ([`crate::overlay::overlay_port_problem`]).
//! - Privacy switches are saved and applied only here: no URL can set one.
//! - A build without the app's `overlay` feature ([`crate::overlay::OVERLAY_AVAILABLE`]; it is
//!   in `default`, so every shipped build has it): `overlay_status` says `available: false`
//!   and nothing else, every other command fails with `not-implemented`, and no socket is ever
//!   opened. The window's card says the overlay is not in this build.

use super::types::*;
use super::{BackendState, run};
use crate::overlay::views::{self, AlertFilter, Cosmetics, Privacy, Widgets};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Event name of [`OverlayEvent`].
pub const OVERLAY_EVENT: &str = "overlay";

/// Where the server is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayState {
    /// The switch is off (or this build has no stream overlay).
    Off,
    /// On, but Live telemetry is off.
    WaitingForTelemetry,
    Listening,
    /// The port is taken by another program (never another port: the OBS URL stays).
    PortInUse,
    /// Any other reason (`error` says which).
    Failed,
}

/// Pages connected to one overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayConnected {
    pub pages: u32,
}

/// One overlay as the card lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverlayViewInfo {
    /// `ship-bar`, `ship-card`, `alerts`, `mission`, `session`, `full`, `custom-1`..`custom-4`.
    pub id: String,
    pub name: String,
    /// The preset a custom slot was copied from.
    pub from: Option<String>,
    pub custom: bool,
    /// Differs from its preset.
    pub changed: bool,
    pub widgets: Widgets,
    pub cosmetics: Cosmetics,
    pub privacy: Privacy,
    pub alerts: AlertFilter,
    /// `http://127.0.0.1:<port>/o/<id>` (the default copy).
    pub url: String,
    /// The same with every cosmetic key written out.
    pub url_with_options: String,
    /// `W x H` for OBS's Width and Height fields.
    pub size: String,
    /// What it puts on stream, in words.
    pub shows: Vec<String>,
    /// Sensitive switches that are on (shown in a warning tone).
    pub sensitive: Vec<String>,
    pub connected: OverlayConnected,
}

/// `overlay_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverlayStatus {
    /// The stream overlay is part of this build. `false`: every other field is empty.
    pub available: bool,
    pub enabled: bool,
    pub port: u16,
    pub state: OverlayState,
    pub error: Option<String>,
    pub telemetry_on: bool,
    /// Listening, but no game channel to stream for the overlay: no offered channel has the
    /// telemetry line in `USER.cfg` and none streams now. Pages draw nothing until a channel
    /// is set up under Settings -> Live telemetry, or the Live telemetry page has streamed one
    /// while a page was connected (that stream goes on for the overlay after the Live page
    /// closes, as long as a page stays connected; with none, it stops with the Live page). No
    /// stream is started for a channel that was never set up.
    pub no_channel: bool,
    /// Pages connected now, in all. Live telemetry's stream runs for the overlay only while
    /// this is above 0 (and for 10 s after the last page left); listening with none: the card
    /// says it waits for a page.
    pub streams: u32,
    pub max_streams: u32,
    pub streams_per_id: u32,
    /// Sample data is on (real values reach no page).
    pub sample: bool,
    /// When sample data turns itself off (Unix ms).
    pub sample_ends_ms: Option<i64>,
    pub views: Vec<OverlayViewInfo>,
}

impl OverlayStatus {
    /// The status of a build without the stream overlay: nothing read, everything off.
    pub fn unavailable() -> Self {
        Self {
            available: false,
            enabled: false,
            port: starorg_core::config::OVERLAY_PORT,
            state: OverlayState::Off,
            error: None,
            telemetry_on: false,
            no_channel: false,
            streams: 0,
            max_streams: 0,
            streams_per_id: 0,
            sample: false,
            sample_ends_ms: None,
            views: Vec::new(),
        }
    }
}

/// Payload of [`OVERLAY_EVENT`]: pages connected or left, sample data turned on or off. The
/// card reads `overlay_status` again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverlayEvent {
    pub streams: u32,
    pub sample: bool,
}

/// `overlay_configure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayConfigureRequest {
    pub enabled: bool,
    pub port: u16,
}

/// `overlay_view_update`: each group given replaces the keys it names (`null`: unchanged).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayViewUpdate {
    pub id: String,
    #[serde(default)]
    pub widgets: Option<Value>,
    #[serde(default)]
    pub cosmetics: Option<Value>,
    #[serde(default)]
    pub privacy: Option<Value>,
    #[serde(default)]
    pub alerts: Option<Value>,
}

/// `overlay_view_duplicate`: copy a preset into a free custom slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayDuplicateRequest {
    pub from: String,
    pub to: String,
}

/// `overlay_view_reset` (a preset back to its defaults; a custom slot removed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayViewRef {
    pub id: String,
}

/// `overlay_url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayUrlRequest {
    pub id: String,
    pub with_options: bool,
}

/// `overlay_sample`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlaySampleRequest {
    pub on: bool,
}

/// `overlay_test_alert`: one sample card for one overlay, or for every overlay with alerts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayTestAlertRequest {
    #[serde(default)]
    pub id: Option<String>,
}

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

fn unknown_view() -> AppError {
    AppError::new(ErrorCode::NotFound, "No such overlay.")
}

/// Whether the overlay wants Live telemetry's stream with the Live page closed: its own switch
/// on in a build with it, listening, and at least one page with its event stream open
/// ([`crate::overlay::OverlayHost::wants_stream`]; the last page's leaving lets go only after
/// [`crate::stream_hold::RELEASE_GRACE`]).
pub fn overlay_wants_background(
    prefs: &starorg_core::config::OverlayPrefs,
    host: &crate::overlay::OverlayHost,
) -> bool {
    host.available() && prefs.enabled && host.wants_stream()
}

/// The stream-overlay half of the backend. Everything runs in
/// [`crate::overlay::OverlayHost`]; a backend says where its settings are and which ports are
/// taken.
pub trait OverlayBackend {
    fn overlay_host(&self) -> &crate::overlay::OverlayHost;
    /// `[overlay]` as saved.
    fn overlay_prefs(&self) -> starorg_core::config::OverlayPrefs;
    /// Save `[overlay]`.
    fn overlay_save(&self, prefs: &starorg_core::config::OverlayPrefs) -> CmdResult<()>;
    /// Live telemetry's switch and port, the bridge's port and LAN view's port.
    fn overlay_ports(&self) -> (bool, u16, u16, u16);
    /// One Activity line (start, stop, failure; never anything about a page).
    fn overlay_activity(&self, _line: &str, _warn: bool) {}

    /// Start, keep or stop the server for the switches as they are now; the saved views go to
    /// the host (open pages get a `config` event when they changed).
    fn overlay_sync(&self) {
        let host = self.overlay_host();
        if !host.available() {
            return;
        }
        let prefs = self.overlay_prefs();
        host.set_views(prefs.views.clone());
        let (telemetry_on, live, bridge, lan) = self.overlay_ports();
        let changes = if !(prefs.enabled && telemetry_on) {
            host.sync(None)
        } else if let Some(p) = crate::overlay::overlay_port_problem(prefs.port, live, bridge, lan)
        {
            host.refuse(&p)
        } else {
            host.sync(Some(prefs.port))
        };
        for c in changes {
            self.overlay_activity(&c.activity_line(), c.is_failure());
        }
    }

    fn overlay_status(&self) -> CmdResult<OverlayStatus> {
        let host = self.overlay_host();
        if !host.available() {
            return Ok(OverlayStatus::unavailable());
        }
        let prefs = self.overlay_prefs();
        host.set_views(prefs.views.clone());
        let (telemetry_on, ..) = self.overlay_ports();
        let mut st = host.status(prefs.enabled, prefs.port, telemetry_on);
        st.no_channel = st.state == OverlayState::Listening && !self.overlay_has_channel();
        Ok(st)
    }

    /// A game channel streams now, or one is set up to stream with the Live page closed
    /// ([`crate::telemetry::background_target`] with nothing running). The real and mock
    /// backends answer from Live telemetry; `true` elsewhere (no note).
    fn overlay_has_channel(&self) -> bool {
        true
    }

    /// Save the switch and port; the server follows at once. A port the overlay cannot use is
    /// refused, except when the switch goes off with the saved port unchanged (a refused port
    /// typed into `config.toml` must not keep the switch from turning off).
    fn overlay_configure(&self, req: OverlayConfigureRequest) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        let saved = self.overlay_prefs();
        let (_, live, bridge, lan) = self.overlay_ports();
        if (req.enabled || req.port != saved.port)
            && let Some(p) = crate::overlay::overlay_port_problem(req.port, live, bridge, lan)
        {
            return Err(invalid(p));
        }
        let prefs = starorg_core::config::OverlayPrefs {
            enabled: req.enabled,
            port: req.port,
            ..saved
        };
        self.overlay_save(&prefs)?;
        self.overlay_sync();
        self.overlay_after_switch();
        self.overlay_status()
    }

    /// After the switch moved: the background stream follows (the real and mock backends run
    /// the telemetry bridge's sync, which asks [`overlay_wants_background`]; with the switch
    /// on, only a connected page makes it want the stream).
    fn overlay_after_switch(&self) {}

    fn overlay_views(&self) -> CmdResult<Vec<OverlayViewInfo>> {
        Ok(self.overlay_status()?.views)
    }

    /// Change one overlay's widgets, cosmetics, privacy switches or alert filter. Unknown keys
    /// and values out of range are refused; only differences from the preset are stored.
    fn overlay_view_update(&self, req: OverlayViewUpdate) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        let mut prefs = self.overlay_prefs();
        let v = views::find(&prefs.views, &req.id).ok_or_else(unknown_view)?;
        let mut patch = serde_json::Map::new();
        for (k, g) in [
            ("widgets", &req.widgets),
            ("cosmetics", &req.cosmetics),
            ("privacy", &req.privacy),
            ("alerts", &req.alerts),
        ] {
            if let Some(g) = g {
                if !g.is_object() {
                    return Err(invalid(format!("{k} must be an object.")));
                }
                patch.insert(k.into(), g.clone());
            }
        }
        let config = views::apply(&v, &Value::Object(patch)).map_err(invalid)?;
        if config.widgets.names().is_empty() {
            return Err(invalid("An overlay needs at least one widget."));
        }
        let t = views::to_table(&config, &views::base_of(&v), v.from.as_deref());
        prefs.views.insert(req.id.clone(), toml::Value::Table(t));
        self.overlay_save(&prefs)?;
        self.overlay_host().set_views(prefs.views.clone());
        self.overlay_status()
    }

    /// Copy a preset (as it is now) into a free custom slot.
    fn overlay_view_duplicate(&self, req: OverlayDuplicateRequest) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        if !views::is_preset(&req.from) {
            return Err(invalid("Only a preset can be copied."));
        }
        if !views::is_custom(&req.to) {
            return Err(invalid("Copies go into custom-1 to custom-4."));
        }
        let mut prefs = self.overlay_prefs();
        if views::find(&prefs.views, &req.to).is_some() {
            return Err(invalid("That custom slot is in use; reset it first."));
        }
        let src = views::find(&prefs.views, &req.from).ok_or_else(unknown_view)?;
        let base = views::base_of(&src);
        let t = views::to_table(&src.config, &base, Some(&req.from));
        prefs.views.insert(req.to.clone(), toml::Value::Table(t));
        self.overlay_save(&prefs)?;
        self.overlay_host().set_views(prefs.views.clone());
        self.overlay_status()
    }

    /// A preset back to its defaults; a custom slot removed (its pages get 404 and stay blank).
    fn overlay_view_reset(&self, req: OverlayViewRef) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        if !views::all_ids().any(|i| i == req.id) {
            return Err(unknown_view());
        }
        let mut prefs = self.overlay_prefs();
        prefs.views.remove(&req.id);
        self.overlay_save(&prefs)?;
        self.overlay_host().set_views(prefs.views.clone());
        self.overlay_status()
    }

    /// The OBS URL, built from the saved port: short (the default) or with every cosmetic key.
    fn overlay_url(&self, req: OverlayUrlRequest) -> CmdResult<String> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        let prefs = self.overlay_prefs();
        let v = views::find(&prefs.views, &req.id).ok_or_else(unknown_view)?;
        Ok(views::url(prefs.port, &v.id, &v.config, req.with_options))
    }

    /// Sample data on or off (on: every page shows synthetic values, real ones reach none).
    fn overlay_sample(&self, req: OverlaySampleRequest) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        self.overlay_host().set_sample(req.on);
        self.overlay_status()
    }

    /// One sample alert card for one overlay (or every overlay showing alerts). Display only.
    fn overlay_test_alert(&self, req: OverlayTestAlertRequest) -> CmdResult<OverlayStatus> {
        if !self.overlay_host().available() {
            return Err(crate::overlay::not_available());
        }
        if let Some(id) = &req.id
            && !views::all_ids().any(|i| i == id)
        {
            return Err(unknown_view());
        }
        self.overlay_host().test_alert(req.id.as_deref());
        self.overlay_status()
    }
}

macro_rules! overlay_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

overlay_commands! {
    overlay_status() -> OverlayStatus;
    overlay_configure(req: OverlayConfigureRequest) -> OverlayStatus;
    overlay_views() -> Vec<OverlayViewInfo>;
    overlay_view_update(req: OverlayViewUpdate) -> OverlayStatus;
    overlay_view_duplicate(req: OverlayDuplicateRequest) -> OverlayStatus;
    overlay_view_reset(req: OverlayViewRef) -> OverlayStatus;
    overlay_url(req: OverlayUrlRequest) -> String;
    overlay_sample(req: OverlaySampleRequest) -> OverlayStatus;
    overlay_test_alert(req: OverlayTestAlertRequest) -> OverlayStatus;
}

/// Command names, in handler order (the TS side's `OVERLAY_COMMANDS` matches).
pub const OVERLAY_COMMAND_NAMES: &[&str] = &[
    "overlay_status",
    "overlay_configure",
    "overlay_views",
    "overlay_view_update",
    "overlay_view_duplicate",
    "overlay_view_reset",
    "overlay_url",
    "overlay_sample",
    "overlay_test_alert",
];
