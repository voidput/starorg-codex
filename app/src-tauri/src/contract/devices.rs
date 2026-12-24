//! Device lights in contract form (docs/plans/specs/v2-devices-and-bindings.md, section 11;
//! tasks D12, D13, D16): the devices the registry knows or the channel's profile remembers,
//! their lights, what each binding shows, and the commands that change them. Self-contained
//! like [`super::plugins`]: types, the [`DeviceBackend`] half of the backend and the commands
//! live here; both backends implement it over one [`crate::devices::DevicesRuntime`]. Mirrored
//! in `app/src/lib/contract/devices.ts`.
//!
//! - Everything is off unless the user turns `[experimental] devices` on (the switch of the
//!   one device plugin, Virpil LEDs); a build without the `virpil` feature and the Store build
//!   say "not in this version".
//! - Bindings live in the channel's `profile.toml` (`[devices]`, schema 4). Every change loads
//!   the file, replaces `[devices]` and saves it under the channel's profile lock, which
//!   `save_profile` takes too.
//! - Layout files and the diagnostics report never carry a serial number.

use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};

/// Event name of [`DevicesEvent`]: a device came, went or changed state, or an output's shown
/// state changed (at most 5 a second). The window reads `devices_list` again.
pub const DEVICES_EVENT: &str = "devices";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesEvent {
    /// `devices` (came, went, changed state) or `outputs` (what a light shows changed).
    pub reason: String,
}

/// Whether this build can light devices at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicesAvailability {
    Available,
    /// A build without the `virpil` feature: "Device lights are not part of this version."
    NotInThisBuild,
    /// The Microsoft Store build (HID access from the package is not checked yet).
    StoreBuild,
}

/// Live telemetry as the device screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceProviderState {
    Running,
    Off,
    Waiting,
    Failed,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProvider {
    pub state: DeviceProviderState,
    /// The provider's own reason (waiting, failed), shown as is.
    pub reason: Option<String>,
    /// Live telemetry's Settings anchor ("Open Live telemetry setup").
    pub setup: Option<String>,
}

/// A device's state on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStateName {
    Connected,
    /// Remembered or seen this session, not plugged in now.
    Disconnected,
    /// The system lists it but does not let the app open it (Linux: no udev rule).
    NoAccess,
    Busy,
    Error,
    /// The host refused a driver call (a driver bug; the plugin is stopped).
    Refused,
}

/// What a connected device with bindings is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceMode {
    /// Following the game.
    Live,
    /// The game is not running or the stream is not up: the device's idle setting.
    Idle,
    /// Live telemetry is not running: the device shows its own colours.
    Released,
    /// No binding this build can use.
    Unbound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceIdle {
    /// The device's own colours (default).
    Release,
    /// Dark.
    Off,
}

/// Where values that may light a device come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSource {
    Game,
    Replay,
    Mock,
}

/// How far the driver knows this model (Virpil, spec "Identity to model family").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSupportStatus {
    /// Measured on hardware.
    Measured,
    /// Known by family only: driven after "Try this device".
    Untested,
    /// Not supported yet: listed, never written to.
    Unknown,
    /// A product with no LEDs: listed, never written to.
    NoLeds,
}

/// The driver's own card for a device (V9). No serial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSupport {
    /// The device plugin (`tools.starorg.virpil`).
    pub plugin: String,
    pub status: DeviceSupportStatus,
    /// The driver table's model id, when one matched.
    pub model: Option<String>,
    pub leds: u32,
    /// The report length in use (id included), once one worked.
    pub report_len: Option<u8>,
    pub frames: u64,
    pub resets: u64,
    /// `permission`, `gone`, `refused`, `busy`, `other`, `protocol`.
    pub last_error: Option<String>,
    /// "Try this device" was answered yes in this run.
    pub tried: bool,
    /// False while the driver's byte layout is not measured in: nothing is sent to the
    /// device, its lights do nothing yet.
    pub lights_work: bool,
}

/// One row of the device list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    /// The key in the profile (`vvvv:pppp:uuuu` or with `/serial`).
    pub id: String,
    /// The same without the serial: what layout files and reports show.
    pub model_id: String,
    /// The user's own name.
    pub label: Option<String>,
    /// The driver's model name, once described.
    pub model: Option<String>,
    pub state: DeviceStateName,
    /// The channel's profile has an entry for it.
    pub remembered: bool,
    /// Units plugged in and open now (two identical units with no serial share one row).
    pub connected: u32,
    /// Lights with an enabled binding this build can use.
    pub bound: u32,
    /// Only for a connected device of the channel whose lights drive the devices now.
    pub mode: Option<DeviceMode>,
    pub support: Option<DeviceSupport>,
}

/// `devices_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesStatus {
    /// The channel whose lights this lists ("Lights for LIVE").
    pub channel: ChannelRef,
    pub availability: DevicesAvailability,
    /// `[experimental] devices`: the switch of the device plugin.
    pub enabled: bool,
    /// The device plugin can light anything at all in this version (Virpil's byte layout is not
    /// measured in yet): while false no text says that lights follow the game.
    pub lights_work: bool,
    /// Live telemetry, which the lights follow.
    pub provider: DeviceProvider,
    /// The channel whose lights drive the devices now (the streamed one).
    pub driving: Option<ChannelRef>,
    /// The `[devices]` table was written by a newer version: shown, never changed.
    pub read_only: bool,
    /// The table was refused as a whole (an entry that is not signal to light).
    pub load_error: Option<String>,
    /// Entries skipped or keys dropped on load (by position, never by serial).
    pub warnings: Vec<String>,
    pub devices: Vec<DeviceSummary>,
}

/// What an output shows now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputShown {
    /// The device's own colour.
    Release,
    Off,
    Colour {
        colour: String,
    },
    Level {
        level: u16,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKindName {
    Indicator,
    Level,
    Text,
    Image,
    Haptic,
}

/// One light (or gauge, or text field) of a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceOutput {
    /// Stable for the model (an LED's address): what a binding stores.
    pub id: String,
    pub label: String,
    pub kind: OutputKindName,
    /// `#rrggbb` of every colour this light can show (the swatch grid); empty for other
    /// kinds.
    pub colours: Vec<String>,
    pub steps: Option<u16>,
    pub chars: Option<u8>,
    /// The screen offers it in the picker (lights only in this version).
    pub bindable: bool,
    pub shown: OutputShown,
    /// Lit by Test now.
    pub testing: bool,
    /// Bindings on this output.
    pub bindings: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceGroup {
    pub name: String,
    pub outputs: Vec<String>,
}

/// The rule a user saves by hand on Linux so the app may open the device. The app shows it
/// and never installs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinuxRule {
    /// The file name to save it under.
    pub file: String,
    pub rule: String,
    /// Run after saving it.
    pub commands: Vec<String>,
    /// What the rule grants.
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceOptions {
    pub label: Option<String>,
    pub idle: DeviceIdle,
    pub accept: Vec<DeviceSource>,
}

/// `device_outputs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDetail {
    pub device: DeviceSummary,
    /// False: lights are shown by address, positions unknown.
    pub mapped: bool,
    pub outputs: Vec<DeviceOutput>,
    /// Named groups of output ids, in display order.
    pub groups: Vec<DeviceGroup>,
    /// Set while the state is `no_access` on Linux.
    pub linux_rule: Option<LinuxRule>,
    pub options: DeviceOptions,
    pub read_only: bool,
}

/// A rule's condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleWhen {
    /// A state key (`DOWN`; `ON` and `OFF` for a yes/no signal).
    State {
        key: String,
    },
    Caution,
    /// N/A, NO DATA, NO SHIP.
    NoValue,
    /// An alert is active.
    Active,
    Below {
        value: f64,
    },
    AtLeast {
        value: f64,
    },
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleBlink {
    None,
    Slow,
    Fast,
}

/// One rule of a binding's map. A key it does not list is refused: a rule joins a condition
/// to what a light shows and nothing else (threat model R29).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingRule {
    pub when: RuleWhen,
    /// `#rrggbb`, `off`, `release`, `pass`, `level` or `text`.
    pub show: String,
    pub blink: RuleBlink,
    /// The colour the light will really show (nearest it can); ignored on input.
    #[serde(default)]
    pub shown: Option<String>,
}

/// One line of the defaults a binding with no map follows (read only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultLine {
    pub text: String,
    pub show: String,
    pub blink: RuleBlink,
    pub shown: Option<String>,
}

/// Why a stored binding does nothing on this device. It stays in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingSkip {
    /// "Made by a newer version".
    UnknownSignal,
    /// "This device has no such light".
    NoSuchOutput,
    /// Identity signals cannot be bound in this version.
    IdentitySignal,
    /// Image and haptic outputs cannot be bound in this version.
    NotBindable,
}

/// One stored binding with its effective rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceBinding {
    /// Position in the device's list (what save and delete take).
    pub index: u32,
    pub output: String,
    pub signal: String,
    pub enabled: bool,
    /// `None`: the signal's default.
    pub priority: Option<i16>,
    /// What decides the order on the output (higher first; ties keep the file's order).
    pub effective_priority: i16,
    /// The user's own map; `None`: the defaults below.
    pub rules: Option<Vec<BindingRule>>,
    pub defaults: Vec<DefaultLine>,
    /// Where "Customise" starts when there is no map yet.
    pub seed: Vec<BindingRule>,
    pub skipped: Option<BindingSkip>,
    /// False: "Not confirmed in game yet".
    pub verified: bool,
}

/// `device_bindings` and the answer of every binding change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceBindings {
    pub device: String,
    pub read_only: bool,
    pub bindings: Vec<DeviceBinding>,
}

/// One signal a light can follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalInfo {
    pub id: String,
    /// `control`, `ship`, `alert`, `mission`, `game`, `identity`.
    pub family: String,
    /// `bool`, `state`, `number`, `count`, `ratios`, `alert_level`, `alert_pulse`, `pulse`,
    /// `time`, `text`.
    pub kind: String,
    /// `plain` or `identity`.
    pub class: String,
    /// False: "Not confirmed in game yet".
    pub verified: bool,
    /// The keys a rule can name (`ON` and `OFF` for a yes/no signal).
    pub states: Vec<String>,
    pub unit: Option<String>,
    /// Alerts: `info`, `warn`, `critical`.
    pub severity: Option<String>,
    /// Reads "no ship" outside a vehicle.
    pub needs_ship: bool,
    /// False for identity signals (no grant path in this version) and retired ones.
    pub bindable: bool,
}

/// `signals_catalogue`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalsCatalogue {
    pub version: u32,
    pub signals: Vec<SignalInfo>,
}

/// `devices_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesListRequest {
    pub channel: ChannelRef,
}

/// One device of one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRequest {
    pub channel: ChannelRef,
    pub device: String,
}

/// A binding as the screen sends it. A key it does not list (an action, an input) is refused
/// (threat model R29): a binding joins a signal to a light and nothing else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingInput {
    pub output: String,
    pub signal: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: Option<i16>,
    /// `None`: follow the defaults (a one-click binding).
    #[serde(default)]
    pub rules: Option<Vec<BindingRule>>,
}

fn yes() -> bool {
    true
}

/// The binding the screen showed at an index: a change is refused (`stale`) when another one
/// is there now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingExpect {
    pub output: String,
    pub signal: String,
}

/// `device_binding_save`: `index` replaces that binding; `None` adds one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceBindingSaveRequest {
    pub channel: ChannelRef,
    pub device: String,
    pub binding: BindingInput,
    #[serde(default)]
    pub index: Option<u32>,
    /// With `index`: the binding that is there.
    #[serde(default)]
    pub expect: Option<BindingExpect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceBindingDeleteRequest {
    pub channel: ChannelRef,
    pub device: String,
    pub index: u32,
    #[serde(default)]
    pub expect: Option<BindingExpect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceOptionsRequest {
    pub channel: ChannelRef,
    pub device: String,
    pub label: Option<String>,
    pub idle: DeviceIdle,
    pub accept: Vec<DeviceSource>,
}

/// `device_test_output`: lights one output white for 2 s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceTestRequest {
    pub device: String,
    pub output: String,
}

/// `device_try`: the answer to "Did a light change?" for an untested model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceTryRequest {
    pub device: String,
    pub works: bool,
}

/// A binding a layout file has that this import leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutSkipped {
    pub output: String,
    pub signal: String,
    pub why: BindingSkip,
}

/// `device_layout_export`: where the file went (`None`: the save dialog was cancelled).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceLayoutExport {
    pub path: Option<String>,
    pub file_name: String,
    /// Bindings written.
    pub lights: u32,
}

/// What an import would do ("12 lights, replaces the 3 you have on this device").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutPreview {
    /// Send it back to replace the device's bindings.
    pub token: String,
    pub model: Option<String>,
    /// Bindings the import brings.
    pub lights: u32,
    /// Bindings the device has now, which it replaces.
    pub replaces: u32,
    pub skipped: Vec<LayoutSkipped>,
    pub warnings: Vec<String>,
}

/// `device_layout_import`: a preview first; with its token, the device's bindings after.
/// Both `None`: the open dialog was cancelled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceLayoutImport {
    pub preview: Option<LayoutPreview>,
    pub bindings: Option<DeviceBindings>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceLayoutImportRequest {
    pub channel: ChannelRef,
    pub device: String,
    /// `None`: pick a file and preview it. A preview's token: replace the bindings.
    #[serde(default)]
    pub token: Option<String>,
}

/// `device_bindings_copy`: every device's lights of `from` replace those of `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesCopyRequest {
    pub from: ChannelRef,
    pub to: ChannelRef,
}

/// The Devices half of the backend. The default methods hold the logic; a backend gives the
/// runtime, the profile file and the plugin rows.
pub trait DeviceBackend {
    /// The one device runtime of this backend.
    fn devices_runtime(&self) -> &crate::devices::DevicesRuntime;
    /// What names the channel's `profile.toml` whichever id the caller knows its install by
    /// (one lock and one engine table a file).
    fn devices_channel_key(&self, ch: &ChannelRef) -> String {
        format!("{}/{}", ch.install, ch.channel)
    }
    /// The channel's `profile.toml` as a table (empty when there is none yet). The caller holds
    /// the channel's profile lock.
    fn devices_profile(&self, ch: &ChannelRef) -> CmdResult<toml::Table>;
    /// Writes the channel's `profile.toml` (the caller holds the channel's profile lock).
    fn devices_profile_save(&self, ch: &ChannelRef, table: &toml::Table) -> CmdResult<()>;
    /// Whether this build can light devices.
    fn devices_availability(&self) -> DevicesAvailability;
    /// Whether the device plugin can light anything in this version.
    fn devices_lights_work(&self) -> bool;
    /// `[experimental] devices`.
    fn devices_switch(&self) -> bool;
    /// Saves `[experimental] devices` (the Plugins list's switch of Virpil LEDs).
    fn devices_set_switch(&self, on: bool) -> CmdResult<()>;
    /// Live telemetry as the screen shows it.
    fn devices_provider(&self) -> DeviceProvider;
    /// The channel the stream runs for, or would run for (`None`: none).
    fn devices_engine_channel(&self) -> Option<ChannelRef>;
    /// The driver's own card for a device (Virpil); `None` for others.
    fn devices_support(&self, _id: &starorg_devices::DeviceId) -> Option<DeviceSupport> {
        None
    }
    /// "Try this device": drive an untested model from now on (this run), or not.
    fn devices_set_tried(&self, _id: &starorg_devices::DeviceId, _on: bool) -> CmdResult<()> {
        Err(AppError::new(
            ErrorCode::Invalid,
            "This device has nothing to try.",
        ))
    }
    /// Where a layout file goes (a native save dialog); `None`: cancelled.
    fn devices_pick_save(&self, file_name: &str) -> Option<std::path::PathBuf>;
    /// Which layout file to read (a native open dialog); `None`: cancelled.
    fn devices_pick_open(&self) -> Option<std::path::PathBuf>;
    /// Writes a layout file the user picked.
    fn devices_write_file(&self, path: &std::path::Path, text: &str) -> CmdResult<()>;
    /// Reads a layout file the user picked, at most `limit` bytes.
    fn devices_read_file(&self, path: &std::path::Path, limit: u64) -> CmdResult<String>;

    fn devices_list(&self, req: DevicesListRequest) -> CmdResult<DevicesStatus> {
        crate::devices::ops::list(self, &req.channel)
    }

    fn device_outputs(&self, req: DeviceRequest) -> CmdResult<DeviceDetail> {
        crate::devices::ops::detail(self, &req.channel, &req.device)
    }

    fn device_bindings(&self, req: DeviceRequest) -> CmdResult<DeviceBindings> {
        crate::devices::ops::bindings(self, &req.channel, &req.device)
    }

    fn device_binding_save(&self, req: DeviceBindingSaveRequest) -> CmdResult<DeviceBindings> {
        crate::devices::ops::save_binding(self, &req)
    }

    fn device_binding_delete(&self, req: DeviceBindingDeleteRequest) -> CmdResult<DeviceBindings> {
        crate::devices::ops::delete_binding(self, &req)
    }

    fn device_options_save(&self, req: DeviceOptionsRequest) -> CmdResult<DeviceDetail> {
        crate::devices::ops::save_options(self, &req)
    }

    fn device_forget(&self, req: DeviceRequest) -> CmdResult<DevicesStatus> {
        crate::devices::ops::forget(self, &req.channel, &req.device)
    }

    fn device_test_output(&self, req: DeviceTestRequest) -> CmdResult<()> {
        crate::devices::ops::test(self, &req)
    }

    /// "Try again" on a device that is busy, stopped answering or was stopped: its units are
    /// closed and opened again by a scan now.
    fn device_retry(&self, req: DeviceRequest) -> CmdResult<DevicesStatus> {
        crate::devices::ops::retry(self, &req.channel, &req.device)
    }

    fn device_try(&self, req: DeviceTryRequest) -> CmdResult<()> {
        let id = crate::devices::ops::parse_id(&req.device)?;
        self.devices_set_tried(&id, req.works)
    }

    fn device_layout_export(&self, req: DeviceRequest) -> CmdResult<DeviceLayoutExport> {
        crate::devices::ops::layout_export(self, &req.channel, &req.device)
    }

    fn device_layout_import(
        &self,
        req: DeviceLayoutImportRequest,
    ) -> CmdResult<DeviceLayoutImport> {
        crate::devices::ops::layout_import(self, &req)
    }

    fn device_bindings_copy(&self, req: DevicesCopyRequest) -> CmdResult<DevicesStatus> {
        crate::devices::ops::copy(self, &req.from, &req.to)
    }

    fn signals_catalogue(&self) -> CmdResult<SignalsCatalogue> {
        Ok(crate::devices::view::catalogue())
    }
}

macro_rules! device_commands {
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

device_commands! {
    devices_list(req: DevicesListRequest) -> DevicesStatus;
    device_outputs(req: DeviceRequest) -> DeviceDetail;
    device_bindings(req: DeviceRequest) -> DeviceBindings;
    device_binding_save(req: DeviceBindingSaveRequest) -> DeviceBindings;
    device_binding_delete(req: DeviceBindingDeleteRequest) -> DeviceBindings;
    device_options_save(req: DeviceOptionsRequest) -> DeviceDetail;
    device_forget(req: DeviceRequest) -> DevicesStatus;
    device_test_output(req: DeviceTestRequest) -> ();
    device_retry(req: DeviceRequest) -> DevicesStatus;
    device_try(req: DeviceTryRequest) -> ();
    device_layout_export(req: DeviceRequest) -> DeviceLayoutExport;
    device_layout_import(req: DeviceLayoutImportRequest) -> DeviceLayoutImport;
    device_bindings_copy(req: DevicesCopyRequest) -> DevicesStatus;
    signals_catalogue() -> SignalsCatalogue;
}

/// Command names, in handler order (the TS side's `DEVICE_COMMANDS` matches).
pub const DEVICE_COMMAND_NAMES: &[&str] = &[
    "devices_list",
    "device_outputs",
    "device_bindings",
    "device_binding_save",
    "device_binding_delete",
    "device_options_save",
    "device_forget",
    "device_test_output",
    "device_retry",
    "device_try",
    "device_layout_export",
    "device_layout_import",
    "device_bindings_copy",
    "signals_catalogue",
];
