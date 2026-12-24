//! LAN view in contract form (docs/plans/specs/telemetry-lan-view.md): the PC side of showing
//! Live telemetry on the player's own phone or tablet on the home network. Self-contained
//! like [`super::relay`]: types, the [`LanBackend`] half of the backend and the commands live
//! here; both backends implement it over [`crate::lan::LanHost`]. Mirrored in
//! `app/src/lib/contract/lan.ts`.
//!
//! - Off by default: `config.toml` `[lan]` holds the switch, a typed address (none: automatic)
//!   and the port. No secret and no device is in that file.
//! - Listens only while the switch and Live telemetry are both on, it has a private address
//!   of this PC (automatic: the one on the default route, [`crate::lan::automatic_address`];
//!   or the typed one, still on this PC), and the port is one Settings accepts
//!   ([`lan_port_problem`]).
//! - Every device is paired on purpose: the PC opens a pairing window, the device proves it
//!   saw the code, and the player accepts it on the PC ([`LanPairRequest`]). Each device can
//!   be removed alone; "Remove all" also replaces the one secret in the keyring.
//! - A build without the app's `lan` feature ([`crate::lan::LAN_AVAILABLE`]; it is in
//!   `default`, so every shipped build has it): `lan_status` says `available: false` and
//!   nothing else, every command that would change something fails with `not-implemented`,
//!   and no socket is ever opened. The window shows no LAN control.

use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};

/// Event name of [`LanEvent`].
pub const LAN_EVENT: &str = "lan";

/// `config.toml` `[lan]`, as Settings shows and saves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanSettings {
    /// The user's own switch (off by default).
    pub enabled: bool,
    /// A typed private IPv4 address to listen on; `null`: automatic (this PC's address on
    /// its default route, found at every start).
    pub bind: Option<String>,
    /// 1024-65535, not the game's or the bridge's port.
    pub port: u16,
}

impl Default for LanSettings {
    fn default() -> Self {
        Self::of(&starorg_core::config::LanPrefs::default())
    }
}

impl LanSettings {
    pub fn of(p: &starorg_core::config::LanPrefs) -> Self {
        Self {
            enabled: p.enabled,
            bind: p.bind.clone(),
            port: p.port,
        }
    }

    pub fn prefs(&self) -> starorg_core::config::LanPrefs {
        starorg_core::config::LanPrefs {
            enabled: self.enabled,
            bind: self.bind.clone(),
            port: self.port,
        }
    }
}

/// Where the address LAN view uses comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanAddressSource {
    /// Found by the app (no typed address).
    Automatic,
    /// Typed in Settings.
    Manual,
}

/// Where the server is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanState {
    /// The switch is off (or this build has no LAN view).
    Off,
    /// On, but Live telemetry is off.
    WaitingForTelemetry,
    /// On, but no automatic address can be used (no network, or not a private one: a public
    /// or CGNAT address, as some VPNs give).
    NoAddress,
    /// Listening on `url`.
    Listening,
    /// The port is taken by another program.
    PortInUse,
    /// The saved address is no longer on this PC (another network, a new lease).
    AddressGone,
    /// Any other reason (`error` says which).
    Failed,
}

/// A paired device as the PC lists it. No key, no address at rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDevice {
    /// 16 hex characters.
    pub id: String,
    /// The name the device gave (32 printable characters at most).
    pub name: String,
    /// Unix ms.
    pub added_ms: u64,
    /// Unix ms of the last signed request (kept to the minute); `null`: never.
    pub last_seen_ms: Option<u64>,
    /// "Allow actions" for this device (stage 5): off when paired; turned on only on the PC.
    pub allow_actions: bool,
    /// "Screens on this device": it may list and show screen designs (`crate::lan::screens`).
    pub screens: bool,
    /// The cockpit screen the PC set for it (`lan_device_screen`); `null`: the device chooses.
    /// The screen it shows now is not known here.
    pub screen: Option<String>,
    /// `qr` or `code`: how it was paired.
    pub paired_by: String,
    /// It has an open event stream now.
    pub connected: bool,
}

/// An open pairing window, for the PC's dialog. It carries the pairing secrets (the URL's
/// fragment and the typed code): only the PC's own window gets it, it is never logged, and
/// it is gone once the window closes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanPairing {
    /// `http://<ip>:<port>/#q=<secret>`: what the QR code holds (the fragment never leaves
    /// the device's browser).
    pub url: String,
    /// The address without the secret, for typing.
    pub plain_url: String,
    /// `XXXX-XXXX`.
    pub code: String,
    /// Unix ms when the window closes by itself.
    pub expires_ms: u64,
}

impl std::fmt::Debug for LanPairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanPairing")
            .field("plain_url", &self.plain_url)
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// `lan_pair_qr`: the open pairing window's URL ([`LanPairing::url`]) as a QR code, for the
/// PC's card. Drawn in Rust from our own data (`crate::lan::qr`): an SVG document, error
/// correction M, a quiet zone of 4 modules, black on white. The window shows it as an
/// `<img>` data URL, never as markup. It carries the pairing secret (as modules): never
/// logged, gone with the window.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanPairQr {
    /// `<svg ...>...</svg>`.
    pub svg: String,
    /// The window's `expires_ms` (which window this code is for).
    pub expires_ms: u64,
}

impl std::fmt::Debug for LanPairQr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanPairQr")
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// A device asks to pair: the PC's Accept / Decline dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanPairRequest {
    /// The request's id (`lan_pair_decide`).
    pub request: String,
    /// The name the device gave.
    pub name: String,
    /// Four digits the device shows too.
    pub check: String,
    /// The device's address now (memory only, never stored).
    pub from: String,
}

/// `lan_status`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LanStatus {
    /// LAN view is part of this build. `false`: every other field is empty and the window
    /// shows no LAN control ([`crate::lan::LAN_AVAILABLE`]).
    pub available: bool,
    pub settings: LanSettings,
    pub state: LanState,
    /// The address in use (listening on it, or the last one tried; a typed one while not
    /// started). `null`: none found yet.
    pub address: Option<String>,
    /// Where `address` comes from (automatic unless one is typed).
    pub address_source: LanAddressSource,
    /// `http://<ip>:<port>/` while listening.
    pub url: Option<String>,
    /// Why it is not listening (a port in use, an address gone, a refused address).
    pub error: Option<String>,
    /// Live telemetry is on (its own switch).
    pub telemetry_on: bool,
    pub devices: Vec<LanDevice>,
    pub max_devices: u32,
    /// The open pairing window, if any.
    pub pairing: Option<LanPairing>,
    /// How the last pairing window ended, while none is open and the PC still shows it:
    /// `"expired"` (its time ran out) or `"locked"` (closed after too many wrong codes). `null`
    /// for a window used, replaced or cancelled, after Cancel (or the drawer closing), and 15
    /// minutes after it ended.
    pub pair_ended: Option<String>,
    /// A device waiting for Accept or Decline.
    pub request: Option<LanPairRequest>,
    /// Event streams open now.
    pub streams: u32,
    /// What is never served to a device, whatever is switched on.
    pub never_served: Vec<String>,
}

impl LanStatus {
    /// The status of a build without LAN view: nothing read, everything off and empty.
    pub fn unavailable() -> Self {
        Self {
            available: false,
            settings: LanSettings::default(),
            state: LanState::Off,
            address: None,
            address_source: LanAddressSource::Automatic,
            url: None,
            error: None,
            telemetry_on: false,
            devices: Vec::new(),
            max_devices: 0,
            pairing: None,
            pair_ended: None,
            request: None,
            streams: 0,
            never_served: Vec::new(),
        }
    }
}

/// Payload of [`LAN_EVENT`]: something the PC's card shows changed (a pairing request came
/// or went, a device connected or was removed). The card reads `lan_status` again; a request
/// is carried so a dialog can open at once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LanEvent {
    pub request: Option<LanPairRequest>,
}

/// `lan_configure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanConfigureRequest {
    pub settings: LanSettings,
}

/// `lan_pair_decide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDecideRequest {
    pub request: String,
    pub accept: bool,
    /// With `accept`: "Screens on this device" from the start.
    #[serde(default)]
    pub screens: bool,
}

/// `lan_device_update`: `null` keeps a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDeviceUpdate {
    pub id: String,
    pub name: Option<String>,
    pub allow_actions: Option<bool>,
    #[serde(default)]
    pub screens: Option<bool>,
}

/// `lan_device_screen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDeviceScreen {
    pub id: String,
    /// A ready-made screen's id or one of the user's; `null`: the device chooses.
    pub screen: Option<String>,
}

/// `lan_device_remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDeviceRef {
    pub id: String,
}

/// Why a port cannot be LAN view's: below 1024, the game's telemetry port, the bridge's or the
/// stream overlay's (all read at call time: they can change). The overlay refuses LAN view's
/// port the same way ([`crate::overlay::overlay_port_problem`]).
pub fn lan_port_problem(
    port: u16,
    live_port: u16,
    bridge_port: u16,
    overlay_port: u16,
) -> Option<String> {
    if port < 1024 {
        return Some(format!(
            "Port {port} is reserved by the system; pick 1024 to 65535."
        ));
    }
    if port == live_port {
        return Some(format!(
            "Port {port} is the game's telemetry port; pick another one."
        ));
    }
    if port == bridge_port {
        return Some(format!(
            "Port {port} is the telemetry bridge's port; pick another one."
        ));
    }
    if port == overlay_port {
        return Some(format!(
            "Port {port} is the stream overlay's port; pick another one."
        ));
    }
    None
}

/// The LAN view half of the backend. Everything runs in [`crate::lan::LanHost`]; a backend
/// says only where its settings are and whether Live telemetry is on.
pub trait LanBackend {
    /// The LAN host of this backend.
    fn lan_host(&self) -> &crate::lan::LanHost;
    /// `[lan]` as saved.
    fn lan_prefs(&self) -> starorg_core::config::LanPrefs;
    /// Save `[lan]`.
    fn lan_save(&self, prefs: &starorg_core::config::LanPrefs) -> CmdResult<()>;
    /// Live telemetry's switch and port, the bridge's port and the stream overlay's (for
    /// [`lan_port_problem`]).
    fn lan_telemetry(&self) -> (bool, u16, u16, u16);
    /// One Activity line (start, stop, pairing, removal; never a request).
    fn lan_activity(&self, _line: &str, _warn: bool) {}

    /// Start, keep or stop the server for the switches and address as they are now.
    fn lan_sync(&self) {
        let host = self.lan_host();
        if !host.available() {
            return;
        }
        let prefs = self.lan_prefs();
        let (telemetry_on, live_port, bridge_port, overlay_port) = self.lan_telemetry();
        let once = || {
            let found = || host.find_address();
            let ports = (live_port, bridge_port, overlay_port);
            match crate::lan::want(&prefs, telemetry_on, ports, found) {
                Ok(want) => host.sync(want),
                Err(reason) => host.refuse(&reason),
            }
        };
        let mut changes = once();
        // The automatic address went between the lookup and the bind (a new lease, a VPN
        // coming up): look again once.
        if prefs.bind.is_none() && host.address_gone() {
            changes.extend(once());
        }
        for c in changes {
            self.lan_activity(&c.activity_line(), c.is_failure());
        }
    }

    fn lan_status(&self) -> CmdResult<LanStatus> {
        let host = self.lan_host();
        if !host.available() {
            return Ok(LanStatus::unavailable());
        }
        let (telemetry_on, ..) = self.lan_telemetry();
        Ok(host.status(LanSettings::of(&self.lan_prefs()), telemetry_on))
    }

    /// Save the switch, address and port; the server follows at once. A port Settings
    /// refuses and a typed address that is not a private IPv4 address are refused here; no
    /// address (`null` or blank) is automatic and stores no key. As with the overlay, a refused
    /// port is let through when the switch goes off with the saved port unchanged (a clash
    /// typed into `config.toml` must not keep LAN view from turning off).
    fn lan_configure(&self, req: LanConfigureRequest) -> CmdResult<LanStatus> {
        if !self.lan_host().available() {
            return Err(crate::lan::not_available());
        }
        let s = req.settings;
        let saved_port = self.lan_prefs().port;
        let (_, live_port, bridge_port, overlay_port) = self.lan_telemetry();
        if (s.enabled || s.port != saved_port)
            && let Some(p) = lan_port_problem(s.port, live_port, bridge_port, overlay_port)
        {
            return Err(AppError::new(ErrorCode::Invalid, p));
        }
        let bind = match s.bind.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
            Some(b) => {
                Some(crate::lan::parse_bind(b).map_err(|e| AppError::new(ErrorCode::Invalid, e))?)
            }
            None => None,
        };
        let prefs = starorg_core::config::LanPrefs {
            enabled: s.enabled,
            bind: bind.map(|b| b.to_string()),
            port: s.port,
        };
        self.lan_save(&prefs)?;
        self.lan_sync();
        self.lan_status()
    }

    /// Open a pairing window (120 s, one device). Only while listening.
    fn lan_pair_begin(&self) -> CmdResult<LanStatus> {
        self.lan_host().pair_begin()?;
        self.lan_status()
    }

    /// "New code": the open (or run-out) window is replaced by a fresh one in one step: a new
    /// code and QR, the countdown from the start. The old code stops working at once; a device
    /// still holding it hears that it expired. Refused while a device waits for Accept or
    /// Decline (answer it first).
    fn lan_pair_renew(&self) -> CmdResult<LanStatus> {
        self.lan_host().pair_renew()?;
        self.lan_activity(
            "LAN view: new pairing code (the old one no longer works)",
            false,
        );
        self.lan_status()
    }

    /// The QR code of the pairing window open now; `null` when none is open (or this build has
    /// no LAN view). A new window has a new secret, so a new code: the card asks again for
    /// each window.
    fn lan_pair_qr(&self) -> CmdResult<Option<LanPairQr>> {
        Ok(self.lan_host().pair_qr())
    }

    fn lan_pair_cancel(&self) -> CmdResult<LanStatus> {
        self.lan_host().pair_cancel();
        self.lan_status()
    }

    /// Accept or decline the device waiting in the pairing window.
    fn lan_pair_decide(&self, req: LanDecideRequest) -> CmdResult<LanStatus> {
        if let Some((name, screens)) =
            self.lan_host()
                .pair_decide_with(&req.request, req.accept, req.screens)?
        {
            let with = if screens { " (screens on)" } else { "" };
            self.lan_activity(&format!("LAN view: paired {name}{with}"), false);
        }
        self.lan_status()
    }

    /// Rename a device or flip its "Allow actions" switch (the window asks before turning it
    /// on). Turning it off ends the device's sessions at once. Activity notes what changed.
    fn lan_device_update(&self, req: LanDeviceUpdate) -> CmdResult<LanStatus> {
        let mut lines =
            self.lan_host()
                .device_update(&req.id, req.name.as_deref(), req.allow_actions)?;
        if let Some(on) = req.screens {
            lines.extend(self.lan_host().device_screens(&req.id, on)?);
        }
        for l in lines {
            self.lan_activity(&l, false);
        }
        self.lan_status()
    }

    /// Set the cockpit screen of one device; it opens there at once, or when the device comes
    /// back. The same screen again counts as a new "open it now". Refused (`invalid`) for a
    /// screen a device cannot open and while the device's screens are off.
    fn lan_device_screen(&self, req: LanDeviceScreen) -> CmdResult<LanStatus> {
        let line = self.lan_host().device_screen(&req.id, req.screen)?;
        self.lan_activity(&line, false);
        self.lan_status()
    }

    /// Remove one device: its sessions and streams end at once.
    fn lan_device_remove(&self, req: LanDeviceRef) -> CmdResult<LanStatus> {
        if let Some(name) = self.lan_host().device_remove(&req.id)? {
            self.lan_activity(&format!("LAN view: removed {name}"), false);
        }
        self.lan_status()
    }

    /// Remove every device and replace the secret they were derived from.
    fn lan_devices_clear(&self) -> CmdResult<LanStatus> {
        let n = self.lan_host().devices_clear()?;
        self.lan_activity(
            &format!("LAN view: removed all devices ({n}) and replaced the pairing secret"),
            false,
        );
        self.lan_status()
    }
}

macro_rules! lan_commands {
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

lan_commands! {
    lan_status() -> LanStatus;
    lan_configure(req: LanConfigureRequest) -> LanStatus;
    lan_pair_begin() -> LanStatus;
    lan_pair_renew() -> LanStatus;
    lan_pair_qr() -> Option<LanPairQr>;
    lan_pair_cancel() -> LanStatus;
    lan_pair_decide(req: LanDecideRequest) -> LanStatus;
    lan_device_update(req: LanDeviceUpdate) -> LanStatus;
    lan_device_screen(req: LanDeviceScreen) -> LanStatus;
    lan_device_remove(req: LanDeviceRef) -> LanStatus;
    lan_devices_clear() -> LanStatus;
}

/// Command names, in handler order (the TS client's `LAN_COMMANDS` matches).
pub const LAN_COMMAND_NAMES: &[&str] = &[
    "lan_status",
    "lan_configure",
    "lan_pair_begin",
    "lan_pair_renew",
    "lan_pair_qr",
    "lan_pair_cancel",
    "lan_pair_decide",
    "lan_device_update",
    "lan_device_screen",
    "lan_device_remove",
    "lan_devices_clear",
];
