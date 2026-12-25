---
title: "2.x devices and bindings (P3)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-24
---

# 2.x devices and bindings (P3)

Phase P3 of [the 2.x framework](v2-plugin-framework.md). Covers the crate `starorg-devices`
(device identity, output and input kinds, the registry, the HID transport, the mock device), the
binding engine in the host (signal to output), where bindings are stored (profile schema 4), the
contract commands and the Devices screen. Draft: D1, D3 to D19 except D2 are built (see
"Built so far" under Tasks); D2 waits for a Store build on a test PC.

## Scope and non-goals

In scope

- `crates/starorg-devices`: identity, kinds, registry, driver trait, brokered HID, mock device.
- The binding engine, a module of `starorg-plugin-host`: signal to output, defaults, priority,
  blink, idle behaviour, the hold on the telemetry stream.
- `PROFILE_SCHEMA` 4 and the `[devices]` table; layout file export and import.
- Contract commands for devices and bindings, with the mock backend and samples.
- The Devices screen.
- Two verify items: the HID library, and HID access from the Store build.

Not in scope (owned elsewhere, not restated here)

- The signal catalogue, value types, rate caps and source tags: v2-signals.md.
- Manifests, grants, the audit list, plugin states, `holds`, the Plugins list: v2-plugin-host.md.
- The telemetry plugin and what it publishes: v2-telemetry-plugin.md.
- The Virpil driver, its report bytes, device tables and command allowlist: v2-virpil-leds.md.
- The threat model (hostile descriptors, a hostile layout file): v2-threat-model.md.
- Input to action (P4). Input kinds are declared here so P4 adds no type; nothing reads them.
  When P4 adds it, v2-threat-model.md R25 to R27 apply: a report the host itself read behind
  every input event, one event one press, a rate limit per device, nothing queued across
  plugin states, and the on-screen confirmation for `DANGEROUS` from any input.
- Anything the vendor's software does: axes, calibration, firmware, stored LED profiles.

Rules this design keeps

- No signal-to-action path. The engine has one direction: signal in, output state out. No
  binding type names an action. The stored binding is a closed kind: in P3 the only one is
  signal to output. An entry that carries an action, or any other kind, is refused on load
  and on import (not kept, not skipped silently), and a parse test pins it (threat model
  R29). P4 adds input to action as the second and last kind.
- `unsafe` stays forbidden (`Cargo.toml:57`); `starorg-devices` takes the workspace lints and the
  app crate gets no new `allow`.
- The CLI and `starorg-mcp` never link `starorg-devices` or the HID library. `starorg-core` only
  learns the schema number; it does not parse bindings.
- No `config.toml` key moves. One new key is proposed (Open 3).

## Design

### 1. Crates and who links what

| Crate | Gains | Depends on |
|---|---|---|
| `starorg-devices` (new) | identity, kinds, `Descriptor`, registry, `DeviceDriver`, `DeviceIo`, HID transport, mock device | `starorg-plugin-api` (the `hid` capability type), the HID library |
| `starorg-plugin-host` (from P2) | `bindings` module: stored types, defaults, the engine | `starorg-devices`, `starorg-signals` |
| `starorg-core` | `PROFILE_SCHEMA = 4`, one migration step | nothing new |
| `app/src-tauri` | `contract/devices.rs`, real and mock backends, event | the two above |

`starorg-devices` does not depend on `starorg-signals`: a driver never sees a signal, so the
crate that holds drivers cannot name one. The crate has no async runtime; it uses `std` threads,
as `starorg-bridge` and `starorg-lan` do.

The same PR that adds the crate adds its name and the HID library's name to the `cli-deps`
pattern (`.github/workflows/ci.yml:113`), to `FORBIDDEN` in
`crates/starorg-cli/tests/no_http.rs:11`, and its `Cargo.lock` entry to
`release-please-config.json`.

### 2. Device identity

A device is known by what it says about itself, never by where the OS put it.

```rust
pub struct DeviceId {
    pub vendor: u16,
    pub product: u16,
    /// Usage page of the interface the driver talks to (the control interface, not the joystick).
    pub usage_page: u16,
    /// Present only when the device reports one.
    pub serial: Option<String>,
}
// Text form, used as the key in the profile: "ffff:0001:ff00" or "ffff:0001:ff00/SN-0001".
```

- Never part of the identity: a `hidraw` number, a Windows device path, a bus or port number.
  The OS path lives only inside the transport, for the time the device is open.
- Where the OS does not give a usage page for an interface, the driver's match may name the USB
  interface number instead. Which of the two each OS gives is part of the library check (9).
- No serial and two identical devices plugged in: both match one stored entry and show the same
  lights. The screen says "2 connected, same settings" (Open 2).
- The serial is a hardware identifier. It is written to `profile.toml` on this PC only. It is
  left out of layout files, the audit list and the diagnostics report (those show
  vendor:product and a count).

### 3. Output and input kinds

```rust
pub enum OutputKind {
    Indicator { colour: ColourDepth },   // one LED
    Level { steps: u16 },                // bar or gauge
    Text { chars: u8 },
    Image { width: u16, height: u16 },   // declared; not bindable in P3
    Haptic,                              // declared; not bindable in P3
}
pub enum ColourDepth {
    OnOff,
    Brightness { levels: u16 },
    /// `bits` per channel; `levels` are the nominal 0..=255 values of each step, as measured.
    Rgb { bits: u8, levels: Vec<u8> },
}
pub enum InputKind { Button, Encoder, Axis }   // declared now, read in P4

pub struct Descriptor {
    pub model: String,            // driver's own table; "untested" families say so
    pub outputs: Vec<Output>,     // id ("led.4"), kind, label
    pub inputs: Vec<Input>,       // empty until P4
    pub layout: Vec<Group>,       // named groups of output ids, in display order
    pub mapped: bool,             // false: LEDs are shown by address, positions unknown
}
```

An output id is stable for a model and is what a binding stores. It comes from the driver's
table (for an LED, its address), not from a position on the screen.

What the engine asks a device to show:

```rust
pub enum OutputState {
    Release,                 // not ours: the device shows its own colour
    Off,                     // ours, dark
    Colour(Rgb8),            // already mapped to a colour the output can show
    Level(u16),
    Text(String),
}
```

`Release` and `Off` are different on purpose. An unbound LED is always `Release`.

### 4. Frame-based outputs

The registry keeps the wanted state of every output of every open device. The engine sets one
output at a time; the registry merges; the driver gets the whole frame.

```rust
pub struct OutputFrame<'a> { pub states: &'a [(OutputId, OutputState)] }  // every output, always

pub trait DeviceDriver: Send {
    /// Which interfaces this driver handles. Must be inside the plugin's `hid` grant.
    fn matches(&self) -> &[HidMatch];
    /// Read identity from an opened device and say what it has.
    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError>;
    /// Show this frame. Called only when the frame differs from the last one sent.
    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError>;
    /// Give every output back to the device.
    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError>;
}
```

- A `kind = device` plugin gets no signals. The trait has no method that carries a signal id or
  a value: by the time `render` runs, the engine has turned everything into `OutputState`.
- One worker thread per open device owns the driver and the handle. The engine posts "dirty";
  the worker takes the latest frame, so a burst of changes becomes one write. No device I/O
  runs on the bus delivery thread or under a provider lock.
- No keep-alive. A frame is sent on change, on open, and after a replug.
- `release` is called when the game stops, the plugin stops or fails, the telemetry provider
  fails, the last binding of the device is removed, the device is forgotten, and on app exit. Exit order: devices release before the
  telemetry shutdown in `RunEvent::Exit` (`app/src-tauri/src/lib.rs:267`).
- How a driver turns `Release` on a single output into bytes (and whether that needs a reset
  first) is the driver's: v2-virpil-leds.md.

### 5. HID transport and the brokered grant

The driver never holds a handle. It gets a `DeviceIo` the host built for one opened interface.

```rust
pub trait DeviceIo {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError>;
    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError>;
}
pub struct HidGrant { pub vendor: u16, pub usage_page: u16, pub feature_reports: Vec<u8> }
```

```toml
# in the plugin's manifest (shape from the umbrella spec, section 5.2)
hid = [{ vendor = 0xffff, usage_page = 0xff00, feature_reports = [0x02] }]
```

Checks, in this order, on every call:

1. **Refused list** (the never-send list of v2-threat-model.md, R34). A constant table in
   `starorg-devices` of reports that nothing may send,
   keyed by vendor, usage page and report id (and, where one report id carries several
   commands, a byte-prefix test). It is checked before the grant, so no manifest can switch it
   off, built-in or not. A unit test builds a grant that lists a refused report and asserts the
   write is still refused. Entries are added by driver specs (the Virpil flash report:
   v2-virpil-leds.md).
2. **Grant.** Vendor and usage page of the opened interface match, and the report id is listed.
   Anything not listed is refused. P3 has feature reports only: no output reports, no input
   reads, no raw descriptor access.
3. **Size.** Body length at most 64 bytes.
4. **Rate.** A token bucket per device: 20 writes a second, burst 5. Over the cap the write is
   dropped and counted; the worker then sends the newest frame, so the device ends in the
   right state. Reads share the bucket. Assumption (Open 10): a `release` is never dropped by
   the cap; it waits for the next token. v2-virpil-leds.md depends on that for its reset.

Reads are bounded: `get_feature` returns at most the length asked for, itself at most 64
bytes, and a driver parses a reply with length checks (threat model R33).

Opening: the host enumerates, keeps interfaces that match a running driver's `matches()` and
its grant, opens them, calls `describe`. A match is by vendor, product, usage page or
interface number, never by an OS device number. It closes them when the plugin stops or
fails. Enumeration runs
on a timer (2 s) while the Devices screen is open or any binding exists; no hotplug API is
needed. Every refusal goes to the audit list (ids and counts, no bytes).

Errors the transport tells apart, because the screen says different things:

| `IoError` | Cause | Device state |
|---|---|---|
| `NoAccess` | The OS lists the device but refuses to open it (Linux: no udev rule) | `no_access` |
| `Busy` | Another program holds it exclusively | `busy` |
| `Gone` | Unplugged or powered off | `disconnected` |
| `Refused` | Stopped by the checks above | driver bug; plugin marked `failed` |
| `Other` | Anything else, three times in a row | `error`, retried on replug or "Try again" |

### 6. Mock device

`starorg_devices::mock` is a transport and two drivers with no hardware behind them. It records
every report it is sent and every frame rendered.

| Mock | Identity | Outputs |
|---|---|---|
| Test panel | `ffff:0001:ff00/SN-0001` | 10 indicators, RGB 2 bits, two layout groups |
| Test strip | `ffff:0002:ff00` (no serial) | 4 on/off indicators, one 8-step level, one 6-character text |

It can be told to fail: `NoAccess` on open, `Gone` mid-session, a second unit with the same
identity. The engine tests, the contract mock backend and the Devices screen under
`mock-backend` all use it. It is compiled in always (it is small and has no I/O), but only
tests and the mock backend register it.

### 7. Bindings

A binding joins one signal to one output of one device.

```rust
pub struct Binding {
    pub output: OutputId,
    pub signal: SignalId,            // from the fixed catalogue (v2-signals.md)
    pub enabled: bool,               // default true
    pub priority: Option<i16>,       // None: the signal's default
    pub map: Option<Vec<Rule>>,      // None: the signal's defaults
}
pub struct Rule { pub when: When, pub show: Show, pub blink: Blink }
pub enum When {
    State(String),                   // a control state label, for example "DOWN"
    Caution,
    NoValue,                         // N/A, NO DATA, NO SHIP
    Active,                          // an alert is active
    Below(f64), AtLeast(f64),        // numeric signals, in the signal's unit
    Any,
}
pub enum Show { Colour(Rgb8), Off, Release, Pass, Level, Text }
pub enum Blink { None, Slow, Fast }  // 1 Hz and 2 Hz, 50 % on
```

`Pass` means "this binding has nothing to say now": the next binding on the same output
decides. `Level` and `Text` show the signal's own value (scaled by its declared range, or its
label cut to the output's width).

**Defaults.** One table in the host, used whenever `map` is absent. A binding made in one click
stores no map, so a better default in a later build reaches it (the same idea as the sparse
`[enhance]` table).

| Signal says | Shows | Default priority |
|---|---|---|
| control state, on (`State.on = true`) | green | 0 |
| control state, off | off | 0 |
| control state with `caution` | amber, slow blink | 0 |
| control tone `warn` / `crit` | amber / red; not reachable in catalogue version 1 (Open 11) | 0 |
| no value (N/A, NO DATA, NO SHIP) | release | 0 |
| alert active, `Info` / `Warn` / `Critical` | white / amber slow blink / red fast blink | 100 / 110 / 120 |
| alert not active | pass | n/a |
| numeric on a level or text output | level / text | 0 |

The tones and severities are the ones in the code today
(`crates/starorg-telemetry/src/controls/mod.rs:554`, `crates/starorg-telemetry/src/alerts.rs:58`).
`Tone` is per action, not per group: a control signal carries `key`, `on`, `caution` and
`pending` and no tone (v2-signals.md section 3). The capability gate (`NO MINING`) is per
action too and never reaches a binding.
The umbrella's example says `MAJOR`; the catalogue's names win (v2-signals.md).

**Nearest colour.** A stored colour is 8 bits a channel, whatever the device. At render time
each channel goes to the nearest entry of the output's `levels`. One exception: a colour that is
not black never maps to all-zero; the brightest channel is raised one step. So a layout file
made on one device still means something on another, and "dim red" does not turn into "off".
The picker on the screen offers only the colours the output can show.

**Priority and blink are host timers.** For each output the engine sorts its enabled bindings
by priority (ties: order in the file) and takes the first whose rule is not `Pass`. None left:
`Release`. Blink uses one clock for all devices, so LEDs blink together; the engine marks the
output dirty at each edge and the frame path does the rest. Blink is capped at 2 Hz. The clock
is injected, so tests do not sleep.

**Accepted sources.** Each device entry has `accept`, default `["game"]`. Values from a replay
or the mock generator are dropped by the engine before any rule runs, unless the user ticked
"Also follow replays and the test generator" for that device.

**What happens when**

| Situation | Outputs | Screen says |
|---|---|---|
| Game not running, or stream not connected | `idle` setting: `release` (default) or `off` | "Waiting for the game" |
| Telemetry plugin off or waiting | released | the provider's own reason, with a button to its setup |
| Stream up, signal has no value | the binding's `NoValue` rule (default release) | nothing special |
| Device unplugged | wanted state kept in memory | "Not connected". On replug: `describe`, then the whole frame |
| Devices switched off, or app quits | released | n/a |
| Binding's signal unknown to this build | binding skipped, kept in the file | "Made by a newer version" |
| Binding's output missing on this model | binding skipped, kept in the file | "This device has no such light" |
| Signal is `verified: false` | works | tag "Not confirmed in game yet" |

**Holding the stream.** The engine asks the host to hold the telemetry stream while at least
one enabled binding sits on an open device, and lets go when the count reaches zero (the `holds`
mechanism: v2-plugin-host.md). A stored binding for a device that is not plugged in holds
nothing. The engine never switches telemetry on: with the provider off it waits and shows why.
Today the only holder is the bridge's wish in `TelemetryHost::set_background`
(`app/src-tauri/src/telemetry.rs:1978`); the channel is still chosen as
`background_target` does (`app/src-tauri/src/telemetry.rs:990`).

**Test-light.** A player's click on the screen lights one output white for 2 s, then the engine
state returns. It works with the game closed. With telemetry off it works only if the device
plugin does not `require` telemetry: v2-virpil-leds.md assumes `requires` (its Open 3), and a
plugin that waits on its provider has no open device. It is a UI action on an output,
not a signal, and goes through the same grant and rate checks.

### 8. Storage: profile schema 4

`profile.toml` is one file per install and channel (`channels/<install-id>/<CHANNEL>/`,
`crates/starorg-core/src/appdirs.rs:215`), kept as a raw table so keys a build does not know
survive (`crates/starorg-core/src/state.rs:149`). So bindings are per channel; the engine uses
the profile of the channel being streamed (Open 1).

```toml
schema = 4
preset = "recommended"

[devices]
format = 1                       # version of this table, see below

[[devices.device]]
id = "ffff:0001:ff00/SN-0001"
label = "Left panel"             # optional, the user's own name
idle = "off"                     # optional; absent = "release"
accept = ["game", "replay"]      # optional; absent = ["game"]

[[devices.device.binding]]
output = "led.4"
signal = "control.gear"          # nothing else: follows the defaults

[[devices.device.binding]]
output = "led.4"
signal = "alert.example"
priority = 150                   # optional
enabled = false                  # optional; absent = true
map = [                          # optional; absent = defaults
  { when = "active", show = "#ff0000", blink = "fast" },
  { when = "any", show = "pass" },
]
```

- Sparse, as `[enhance]` is: a key at its default is not written; a device with no bindings
  and no options is removed; an empty `[devices]` is removed.
- `show` is `"#rrggbb"`, `"off"`, `"release"`, `"pass"`, `"level"` or `"text"`. `when` is
  `"caution"`, `"no_value"`, `"active"`, `"any"`, `{ state = "DOWN" }`, `{ below = 25.0 }` or
  `{ at_least = 25.0 }`.
- Limits on read: 32 devices, 256 bindings a device, 16 rules a map, labels 64 characters.
  Over a limit, or a wrong type: that entry is skipped with a warning in Activity; the rest
  loads. A key format 1 does not list is dropped with a warning (see "Built so far", D8).
- `Profile::hash` covers `[enhance]` only (`state.rs:326`), so a binding change never marks the
  applied text stale. A test pins that.

**Migration** (`Profile::migrate`, `state.rs:209`). Step 3 to 4 changes no setting: it sets
`schema = 4` and returns an empty `Migration`, so `migrate_profile_file` writes no backup
(`state.rs:393`). It must leave an existing `[devices]` table alone, because that case is real:

- A 1.x build reads a schema-4 file without complaint (`migrate` returns `None` for any
  `schema >= 3`, `state.rs:211`; `enhance_checked` reads only `schema`, `preset`, `enhance`,
  `state.rs:280`).
- When that 1.x build saves, it writes `schema = 3` and keeps the unknown `[devices]` table
  (`app/src-tauri/src/contract/real/convert.rs:543`).
- Back on 2.x the file is schema 3 with bindings in it. The migration must only raise the
  number.

That is why the table has its own `format`: the file's `schema` can go back to 3 under a 1.x
save, so it cannot be the version of the bindings. A build that meets a higher `format` shows
the devices read-only and does not write the table.

Writes. Binding commands load the file, replace `[devices]`, and save with
`Profile::save` (atomic, `state.rs:181`). `save_profile` (`contract/real/mod.rs:3043`) does its
own load-change-save with no lock, so the two could lose each other's change; both take one new
per-channel mutex. `copy_profile` goes through the contract `Profile` type and so does not copy
`[devices]`; that stays so, and "Copy lights from another channel" is its own action on the
Devices screen.

Parsing lives in `starorg-plugin-host`. `starorg-core` gains the constant, the migration step
and its doc line, nothing else, so the CLI reads and writes profiles as before.

**Layout file.** Export writes one device's bindings to a file the user picks:

```toml
[layout]
format = 1
device = "ffff:0001:ff00"        # no serial, no label
model = "Test panel"

[[binding]]
output = "led.4"
signal = "control.gear"
```

Import (threat model R31) reads a file the user picks (size cap 64 KiB, same limits as above), shows what it
would do ("12 lights, replaces the 3 you have on this device"), and replaces that device's
bindings on confirm. Vendor, product and usage page must match the target; bindings whose
output or signal this build does not know are listed and skipped. A layout file holds no path,
no command and no action, only the keys above.

### 9. Verify: the HID library

Candidate from the umbrella: the `hidapi` crate. Not checked yet; nothing below is confirmed.
The choice is recorded in `docs/decisions/` before D5 starts. It passes only if all hold:

| Check | Why |
|---|---|
| Its licence, and the licence of any C source it bundles, are in `deny.toml`'s allow list (`deny.toml:17`), and `scripts/gen-notices.sh` names the bundled code | `cargo deny` gate, notices gate |
| A backend with no libusb: `hidraw` on Linux, the native HID API on Windows, chosen by cargo features, with libusb not compiled at all | libusb would detach the joystick interface from the kernel and needs wider permissions |
| Feature report get and set by report id, with the caller's length (the Windows length is still unknown: v2-virpil-leds.md) | the only I/O P3 does |
| Enumeration gives vendor, product, serial, and usage page or interface number, on both OSes | identity (2) |
| Safe Rust API: no `unsafe` in our crates, no new lint `allow` | workspace rule |
| Builds on `ubuntu-latest` and `windows-latest` in CI and under `--features store`; any system package it needs is added to `ci.yml` and to the package dependencies in [linux](../../linux.md) | gates |
| Opening the control interface does not grab the joystick interface | the game and the vendor tool keep working |

If nothing passes, P3 stops there: our own backend would need `ioctl` and Win32 calls, which
means `unsafe` (Open 5).

### 10. Verify: HID access from the Store build

The Store package is a full-trust desktop app ([windows](../../windows.md), "Microsoft Store").
Whether such a package can open a vendor-page HID interface with no extra manifest entry is not
checked. Steps: build the MSIX, install it on a test PC, open a real
device, send one identity read. Outcomes: works (nothing to do); needs a manifest entry
(`app/scripts/msix.ts` gains it, and the Store listing text is reviewed); blocked (the Devices
plugin reports `unavailable` in the Store build and the screen says so, Open 6). Whatever the
outcome, the `--features store` clippy gate must compile the devices code.

### 11. Contract

A new `DeviceBackend` half of `Backend` (`app/src-tauri/src/contract/mod.rs:61`), in
`contract/devices.rs`, with `real/devices.rs`, `mock_devices.rs` and `tests_devices.rs`; on the
TS side `devices.ts` and `mock-devices.ts`. Each command is added to `contract_handler!`
(`mod.rs:481`), `COMMAND_NAMES` (`mod.rs:709`) and `COMMANDS` in `client.ts`.

| Command | In | Out |
|---|---|---|
| `devices_list` | channel | `DevicesStatus`: availability, provider state and reason, every connected or remembered device with its state |
| `device_outputs` | channel, device id | `DeviceDetail`: descriptor (outputs, layout, `mapped`), what each output shows now, the Linux rule text when the state is `no_access` |
| `device_bindings` | channel, device id | bindings with their effective rules (defaults filled in, colours as the device will show them) |
| `device_binding_save` | channel, device id, binding, index or none | the device's bindings |
| `device_binding_delete` | channel, device id, index | the device's bindings |
| `device_options_save` | channel, device id, label, idle, accept | `DeviceDetail` |
| `device_forget` | channel, device id | `DevicesStatus` (entry and its bindings removed) |
| `device_test_output` | device id, output id | nothing |
| `device_layout_export` / `device_layout_import` | channel, device id (file chosen in a native dialog) | path written / import preview, then the device's bindings |
| `device_bindings_copy` | from channel, to channel | `DevicesStatus` |

One event, `DEVICES_EVENT = "devices"`, in the style of `LAN_EVENT`
(`app/src-tauri/src/contract/lan.rs:26`): a device came, went or changed state, or an output's
shown state changed (at most 5 a second).

The signal list for the picker is one more command here: `signals_catalogue` (no input; id,
family, kind, class, `verified` and state keys of every signal, read from `starorg-signals`).
v2-signals.md adds no contract command in P1. Signals of class `Identity` are listed and
cannot be bound in 2.0 (no grant path exists for them).

Mock backend: the two mock devices from section 6, plus one remembered device that is not
connected and one in `no_access`, three bindings (one default, one with a map, one skipped for
an unknown signal). Samples are regenerated
(`UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app`).

### 12. Devices screen

A new screen `devices` in `app/src/lib/nav.ts`, badge "Experimental", component
`app/src/components/screens/DevicesScreen.svelte` with parts in `app/src/components/devices/`.

- **List** (left): one row per device: the user's label or the model, state dot, count of
  bound lights. Remembered devices that are not plugged in stay in the list, greyed.
- **Layout** (right): the descriptor's groups in order, each output a round dot showing what
  the device shows now. Unmapped models show a plain row "Light 1 ... Light n" by address and
  the line "Positions for this model are not mapped yet. Use Test to find a light."
- **Bind in one click**: click a dot, a picker opens (search, grouped by family, the
  "Not confirmed in game yet" tag), click a signal. The binding is saved with defaults and the
  dot shows it. "Customise" opens the rule list with a swatch grid of the colours that output
  can show. "Test" lights the output for 2 s. "Remove" unbinds.
- A dot with more than one binding shows a small count; the panel lists them in priority order.
- Channel: the screen follows the app's selected channel and says which: "Lights for LIVE".

States and copy (final wording at build; plain words, no vendor jargon):

| State | Text |
|---|---|
| Devices switched off | "Devices are off. Turn them on in Settings to light your hardware from the game." |
| On, nothing found | "No supported device found. Plug one in; it shows up here within a few seconds." |
| Connected, no bindings | "Click a light to choose what it shows." |
| Waiting for the game | "Waiting for the game. Your lights show the device's own colours until then." |
| Provider off or waiting | the telemetry plugin's reason, and "Open Live telemetry setup" |
| `no_access` (Linux) | "Linux does not let this app open the device yet. Save the rule below under the file name shown with it (for Virpil: `/etc/udev/rules.d/70-starorg-codex-virpil.rules`), run the two commands, then unplug the device and plug it in again. The app never changes system files for you." with Copy buttons |
| `busy` | "Another program is using this device. Close it and press Try again." |
| `error` | "The device stopped answering. Unplug it and plug it in again, or press Try again." |
| Not connected | "Not connected. Its lights are kept for next time." with "Forget this device" |
| Unavailable in this build | "Device lights are not part of this version." |
| Newer `format` | "These lights were set up in a newer version. They are shown here but cannot be changed." |

The rule text comes from the driver as data (a vendor-id match on `hidraw` with `uaccess`; the
exact line is checked on hardware in v2-virpil-leds.md). The app shows it and never installs it.

## Tasks

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| D1 | S | none | HID library check (section 9); decision note in `docs/decisions/` | note merged; `cargo deny check` passes on a scratch branch with the dependency |
| D2 | S | D1 | Store build HID check (section 10) | result written into the decision note and [windows](../../windows.md) |
| D3 | M | P2 host | `starorg-devices` crate: identity, kinds, `Descriptor`, `OutputState`; CI pattern, `no_http.rs`, release-please edits | unit tests for `DeviceId` text round trip; `cli-deps` job; release-please check |
| D4 | M | D3 | Registry, worker thread per device, frame merge and diff, mock device | tests: one output set gives one whole frame; burst gives one write; replug resends |
| D5 | M | D1, D4 | HID transport behind `DeviceIo`: enumerate, open, feature get/set, error mapping | unit tests on the mock transport; `#[ignore]` hardware test |
| D6 | S | D5 | Guard: refused list, grant, size, rate | tests: refused wins over a grant; unlisted report refused; cap drops and the last frame still lands |
| D7 | S | none | `PROFILE_SCHEMA = 4`, migration step, doc comment history line | tests in `state.rs` (see Tests) |
| D8 | M | D3, D7 | Stored binding types, read with limits, sparse write, `format` | round-trip tests; over-limit and wrong-type entries skipped with a warning; an entry that names an action fails to parse (R29) |
| D9 | M | D4, D8, P1 bus | Engine: defaults, rule match, priority, nearest colour | golden: scripted mock signals give expected frames |
| D10 | S | D9 | Blink clock, accepted sources, idle and provider states | golden with an injected clock; replay source lights nothing by default |
| D11 | S | D9, P2 `holds` | Hold and release of the telemetry stream | test: count 0 to 1 takes the hold, unplug of the last device drops it |
| D12 | M | D9 | Contract types and commands (`signals_catalogue` included), real backend, per-channel profile mutex | contract tests; samples regenerated and committed |
| D13 | S | D12 | Mock backend and TS mock | `samples_match_the_committed_file`; `npm run check` |
| D14 | M | D13 | Devices screen: list, layout, one-click bind, test-light | `npm test` unit tests on the view model; manual run under `mock-backend` |
| D15 | M | D14 | Rule editor with swatches, priority list, options (label, idle, accept) | unit tests; manual |
| D16 | S | D12 | Layout export and import, copy from another channel | tests: serial never written; mismatch refused; unknown ids skipped and listed |
| D17 | S | D14 | Every state and its copy, including `no_access` with the rule | unit test per state against the mock |
| D18 | S | D4 | Release on exit, on stop, on last unbind | test with the mock: `release` recorded in each case, before telemetry shutdown |
| D19 | S | all | Docs (below), release note, AGENTS.md lines | docs review; frontmatter script run |

D7 can land on its own, early. v2-virpil-leds.md starts after D6.

### Built so far

D1, D3 to D11 and D18 are built in `crates/starorg-devices`, `crates/starorg-plugin-host`
(`src/bindings/`) and `crates/starorg-core` (schema 4). The app links none of it yet, so
behaviour is unchanged. Not built: D2 (needs a Store build on a test PC) and D12 to D17, D19
(contract, screen, layout files, docs). Where the spec left a choice open, the conservative
reading was taken; the points below are where the code differs from the sketches above or
adds to them.

HID library (D1)

- Decision note: [HID library](../../decisions/hid-library.md). `hidapi` 2.6.7 with
  `default-features = false` and the pure-Rust backends `linux-native-basic-udev` (sysfs and
  `hidraw`, no `libudev`) and `windows-native`. No libusb and no C is compiled; no system
  package is needed. It sits behind the `starorg-devices` feature `hid`, off by default, until
  the owner confirms and CI has run `cargo deny --all-features` and both OSes with the feature
  on. `cargo deny` was not run (not installed where this was built).

Crate and types (D3)

- `starorg-devices` depends on `starorg-plugin-api` (the `hid` entry type) and `thiserror`.
  `starorg-plugin-api` itself depends on `starorg-signals`, so the crate is in the graph, but
  `starorg-devices` cannot name it: `tests/no_signals.rs` checks the manifest and every source
  file.
- `DeviceId` text is strict: four lower-case hex digits each; a serial of at most 64
  characters with no control character and no leading or trailing space. A serial the OS
  reports outside that reads as no serial. `DeviceId::model()` drops the serial (layout files,
  audit, diagnostics).
- `OutputId` is `a-z`, `0-9`, `.`, `_`, `-`, at most 32 bytes. `Descriptor::check()` refuses
  twice an id, a layout entry naming no output, or more than 256 outputs; the registry treats
  a failing descriptor as a driver error.
- `HidMatch` always names a usage page, and "inside the grant" means the same vendor and usage
  page as a `hid` entry. The interface number is only an extra condition. Matching by
  interface number alone, where an OS gives no usage page, is not built: both backends give a
  usage page, and a match outside the grant's usage page could not be checked against it.

Registry, workers, transport (D4, D5)

- `Registry::scan()` enumerates once; the 2 s timer while the screen is open or a binding
  exists is the app's (D12). `flush()` waits until every worker has handled what was sent
  before it; tests and goldens use it.
- Units are kept by the OS path inside the registry, wanted state by `DeviceId`; `devices()`
  groups units by id with a `connected` count, and keeps devices seen this session as
  `disconnected` with their last descriptor.
- `describe` runs on the new worker thread; `scan` waits up to 5 s for it.
- States: `connected`, `disconnected`, `no_access`, `busy`, `error`, plus `refused` for a
  driver call the guard refused (a driver bug: the app marks the plugin failed). `no_access`
  and `busy` are tried again on every scan; `error` only after `retry(id)` or a replug.
  `Other` three times in a row is `error`.
- `release_device(id)` and `release_all()` clear the wanted state and wait for each unit's
  driver `release`. `remove_driver(owner)` (plugin stop or fail) and `shutdown()` (exit)
  release, then close.
- Transport errors from `hidapi` map to the kinds of section 5 by error kind; the library's
  text is never passed on (it can hold a device path). The hardware check is an `#[ignore]`
  test that only enumerates.

Guard (D6)

- `NEVER` is empty: the flash report's bytes are in the owner's notes, not in any spec, and
  the Virpil driver adds the entry. Tests use a synthetic pattern through a crate-internal
  constructor, so "refused wins over a grant" is tested without putting a made-up entry into
  the shipped list.
- Order: never-send, grant (report ids of the grants whose vendor and usage page match the
  opened interface), size (64), rate. Reads share the bucket and are cut to the length asked.
- A call made while a `release` runs waits for a token (polling the clock) for up to 2 s of
  real time and only then gives up with `Limited`; with a real clock a token comes within
  50 ms. A dropped frame write is counted and retried by the worker every 50 ms with the
  newest frame.
- Refusals reach the audit through `Registry::set_audit(owner, what)` as
  `hid:<reason> vvvv:pppp report 0xNN` (no bytes); drops are counted, not audited.
- `ONLY` (added with the Virpil driver): on an interface whose vendor and usage page it
  lists, only the listed report shapes pass; anything else is refused as `never_send`
  before the grant. It lists the Virpil LED interface (report `0x02`, bodies 36 to 38 bytes,
  reads up to 38), since the flash report's bytes are in no spec. Report id 0 (an
  unnumbered report) is refused for every tier.

Security review fixes (registry and guard)

- `add_driver`, `remove_driver` and `shutdown` take the scan lock; `open` keeps a unit only
  if its owner still has a driver; a scan releases and closes units whose owner has none.
- Every driver call runs under `catch_unwind` (audited `driver:panic <call>`); every worker
  exit not asked to skip it sends a best-effort release unless the last frame was all
  released.
- Asks and closes wait at most 5 s (`ASK_TIMEOUT`); a worker that does not answer is marked
  `error` and detached (`driver:hung`). Dirty marks are coalesced (one queued at most). A
  path whose thread still hangs is not opened again (`MAX_THREADS_PER_PATH` = 1).
- The seen list and the wanted states are capped at 64 (`MAX_DEVICES`), an id with no open
  unit giving its place. Two owners whose matches can take one interface: `add_driver`
  refuses the second (`hid:match_conflict`).
- The token bucket saturates on a clock jump.
- `DeviceDriver::opened(&DeviceId)` is called before `describe` (default no-op).

Profile schema 4 (D7)

- `Profile::migrate` runs its two old steps for files before schema 3 only; a schema-3 file
  only gets `schema = 4` and an empty `Migration` (no backup). Tests: nothing dropped, an
  existing `[devices]` kept as the same value and text, schema 4 untouched, `hash()` the same
  with and without `[devices]`.
- "Refused when newer": the profile's own `schema` is not refused by the core; a schema-5 file
  is left untouched, as a 1.x build leaves a schema-4 one (section 8 depends on that rule).
  What is refused is a newer `[devices] format`, which loads read-only and is never written.

Stored bindings (D8), `crates/starorg-plugin-host/src/bindings/store.rs`

- R29: any of `action`, `actions`, `press`, `input`, `inputs`, `kind`, `trigger`, `hold_ms`
  as a key anywhere in `[devices]`, at any depth (below a rule, inside a binding that would be
  skipped, under a key the format does not list), fails the whole load with an error that
  names the entry and the key. Nothing of the table is loaded or written then.
- Format 1 is an allowlist at every level: table `format`, `device`; device `id`, `label`,
  `idle`, `accept`, `binding`; binding `output`, `signal`, `enabled`, `priority`, `map`; rule
  `when`, `show`, `blink`; `when` `state`, `below`, `at_least`. Another key is dropped with a
  warning and never written back (this replaces the earlier "unknown keys are kept"; found in
  review).
- An entry skipped for a limit or a wrong type is written back on save with its listed keys
  only, so a save never loses data of this format. A device with a label over the limit is
  skipped as a whole (kept). A second device entry with an id already listed (a shared
  profile) is skipped the same way, with a warning; the engine also uses one entry per id.
- `format` absent reads as 1; a value that is not a version loads read-only, as a higher one.
- `when = { at_least = 25 }` accepts an integer and writes it back as `25.0`.

Engine (D9, D10), `crates/starorg-plugin-host/src/bindings/engine.rs`

- Defaults beyond the table of section 7: a state with no on/off reading (a mode, a lamp key)
  is off; a yes/no signal is green or off; an alert pulse passes; a number on a light is
  released; a text output shows the label of a state, number, yes/no or text; a level output
  shows numbers with a declared range (scaled) and counts (capped). The `warn` / `crit` tone
  row is dropped (Open 11). Alert pulses take their severity's priority too.
- A colour on a level or text output, or a level or text on a light, is `pass` for that
  binding.
- Nearest colour: when every channel would be zero, the brightest channel goes up one step,
  and so do channels tied with it, so a dim grey stays grey.
- "Stream up" is `game.link` reading `streaming` from a source the device accepts. A value
  from a source it does not accept reads as the bus's first value (no data; `game.link` off),
  so a replay-only stream leaves the device idle.
- Bindings to an `Identity` signal are skipped (no grant path in 2.0), as are unknown
  signals, missing outputs and image or haptic outputs; they stay in the file.
- Blink: slow is a 1000 ms period, fast 500 ms, lit in the first half, on the engine's clock.

Hold and releases (D11, D18), `crates/starorg-plugin-host/src/bindings/mod.rs`

- `Bindings` runs the engine: `set_table`, `set_provider`, `devices_changed`, `on_samples`,
  `step`, and `pump` (waits on its own bus subscription, every source, plain signals only,
  until the next blink edge at most). The provider state comes from the app (`set_provider`),
  read from the host's list.
- The hold goes through `HostHold` (`Host::set_hold(provider, "host:bindings", on)`), taken
  when the first usable binding sits on an open device and dropped when none does.
- A device gets one driver `release` when it enters a released mode: provider not running,
  `idle = "release"` while the stream is not up, or no usable binding left. `shutdown()`
  releases every device and stops the runner; the app calls it before the host's shutdown.
- The test-light and the per-channel choice of the table came with D12 and D14 (below).

App half (D12 to D17, D19)

- Contract `app/src-tauri/src/contract/devices.rs` (TS `devices.ts`): the commands of section 11
  plus `device_retry` ("Try again": `Registry::retry`, then a scan) and `device_try` (Virpil's
  "Try this device" answer). `device_layout_import` is one command in two steps: without a
  token it opens the dialog and answers a preview with a token; with the token it replaces the
  bindings (a token is used once; four previews are kept). `device_test_output` answers nothing
  and fails with the reason. Event `devices` with `{ reason: "devices" | "outputs" }`, at most 5
  a second; the window reads the list again. The screen also polls `devices_list` every 2 s.
- `BindingInput` and `BindingRule` refuse unknown keys (serde `deny_unknown_fields`), so an
  `action` key is refused at the IPC boundary before the store's R29 check.
- Runtime `app/src-tauri/src/devices/`: one `Registry` and one `Bindings` per backend.
  `Bindings` lives on its own thread (`devices-pump`), reached only through a channel: table,
  provider, devices changed, Test, sync, shutdown. A second thread (`devices-tick`) runs a round
  every 2 s: the engine starts with the switch on and a device plugin available and stops (one
  release of every device) when either goes; the engine's table is the streamed channel's
  (`TelemetryHost::target`, else `background_target`), reloaded when that channel changes or a
  command saves it; the provider is Live telemetry's plugin row (running or not); the registry
  is scanned while the screen asked within 6 s or the table has a device. The screen's first
  command after a while runs a round at once and waits for the engine (`sync`), so it never
  opens empty and the samples are stable.
- The hold: `AppHold` takes `host:bindings` on Live telemetry (the Plugins list shows it) and
  sets `DevicesRuntime::wants_stream`, which `background_choice` ORs with the overlay's wish
  (`telemetry_devices_wants`), so a binding on an open device keeps the background stream
  running. The telemetry built-in itself still owns nothing (H11).
- Per-channel profile mutex: `DevicesRuntime::profile_lock`, taken by every binding change
  (`ops::edit`: load, change `[devices]`, write sparse, save) and by `save_profile`. The real
  backend writes `[devices]` into the file as it is on disk, every other key kept.
- Test-light (D14) is in the engine: `Bindings::test_output` lights an indicator with the white
  nearest the light can show (a level output its top step, a text output `TEST`) for
  `TEST_MS` = 2000 on the engine's clock, whatever the mode; the pump wakes for its end. It is
  refused for a device that is not connected, an output it does not have, image and haptic.
- A yes/no signal now answers to `When::State("ON")` and `When::State("OFF")` in a map (the
  words a text output shows), so a user's map can tell true from false.
- Effective rules: a binding with no map comes with `defaults` (the defaults table in words,
  each with the colour the light really shows) and `seed` (the defaults written out as rules
  where a rule can say them: caution, each state key, no value; alerts by severity; numbers
  below a quarter of the range), where Customise starts. Every rule carries `shown`, the nearest
  colour on that light.
- Picker: level and text outputs are listed, not bindable from the screen (Open 7);
  `bindable: false` in `DeviceOutput`, and `device_binding_save` refuses them on a described
  device. On a device that is not plugged in any light id is taken (its descriptor comes on the
  next connect).
- Remembered devices: entries of the channel's table the registry has not seen this session are
  listed as `disconnected` with `remembered`. `device_forget` removes the entry; a device seen
  this session stays listed (the registry has no forget).
- Layout files (D16, `devices/layout.rs`): export as section 8 (`[layout]` first, then
  `[[binding]]`; no label, idle or accept). Import: 64 KiB, only `layout` and `binding` at the top
  and `format`, `device`, `model` in `[layout]`; a newer `format`, a `device` with a serial, or
  another vendor, product or usage page is refused; the bindings go through `store::load` (R29
  at any depth, the allowlist, the limits); unknown and identity signals and lights the
  connected device lacks are listed and skipped. "Copy lights from another channel" replaces the
  target's whole `[devices]`.
- `[experimental] devices` in `config.toml` (`devices::switch_of`/`set_switch`, off is no key)
  is the switch of the device plugin; the row is Virpil LEDs (v2-virpil-leds.md). Without the
  app feature `virpil` the registry's transport finds nothing (`NoDevices`) and the row is
  `NotInThisBuild`; with `store` it is `StoreBuild` (D2 not done). Only `virpil` turns on
  `starorg-devices/hid`; the default and Store builds link no `hidapi` (checked with
  `cargo tree`).
- Exit (D18): `DevicesRuntime::shutdown` (engine shutdown: every device released, the hold
  dropped; then the registry's shutdown) runs before `host.shutdown()` in `RunEvent::Exit`.
- Diagnostics: a `## Devices` section after `## Plugins` in both backends: the switch, the
  availability, per device its id without the serial, state, units and the driver's lines.
- Linux rule text: kept in the app (`devices/rules.rs`, by vendor), not in the driver, because
  the mock and a build without the crate show the card too.
- The Devices screen (D14, D15, D17): `DevicesScreen.svelte`, parts in
  `components/devices/`; every word in `lib/devices.ts` (node tests `tests/devices.test.ts` over
  the Rust samples and the TS mock). It sits at the end of the Cockpit group (shown with Live
  telemetry on) but is not a Cockpit page: it opens with Live telemetry off and says why the
  lights wait. Choices use 44 px buttons (`Choice.svelte`) instead of `Segmented`; dialogs are
  the app's `Dialog` (bits-ui locks the page scroll). Headless renders of every state under the
  mock were looked at; none is committed.
- Mock (`contract/mock_devices.rs`, D13): the real registry and engine over `MockTransport`
  with the test panel (three bindings on LIVE: one-click, mapped with priority 150, an unknown
  signal), the strip, a remembered "Left panel", and three made-up Virpil-like devices (vendor
  `0x3344`, made-up products): not supported yet, an untested family with 8 lights by address,
  and one in `no_access`. Their driver describes from the product id and writes nothing. The
  mock's switch is on, so the screen shows devices; TS mock states `&devices=off|unavailable|
  store|waiting|telemetryoff|empty|live|readonly|busy|error`.
- Tests: `contract/tests_devices.rs` (every state, effective rules, what a binding may be,
  sparse writes, read-only and refused tables, Test through the registry, layout round trip with
  no serial, copy, diagnostics with no serial, IPC, TS mirror), `devices/layout.rs`,
  `devices/view.rs`, `devices/rules.rs`, `tests/real_devices.rs` (real backend: off by default in
  each flavour, the config key, `profile.toml` shared with `save_profile`), and the host's
  `runner_tests` and `bindings_tables` for the test-light and `ON`/`OFF`.
- Review fixes (they replace what is said above where the two differ):
  - The HID library starts at the first scan (`HidTransport`), so nothing is listed while
    devices are off. Tests give the real backend its registry (`with_device_registry`).
  - The profile lock is keyed by the install's folder and channel (`devices_channel_key`: an
    install has another id before it is registered) and taken by every writer of
    `profile.toml`: binding changes, `save_profile`, `save_ship_names`, setup and the migration
    on every read. Nothing else in the app replaces the file (a restore puts back game text).
    It is taken before the fleet lock. The engine gets its table under it, on load and on save,
    so it never keeps an older one. A file changed by hand or by the command-line tool reaches
    the engine at the next channel or switch change.
  - `config.toml` saves share one lock in the app (`RealBackend::config_lock`): the Plugins
    switches run on the plugin host's thread. Not covered: the relay's own saves, the patch
    repository commands (their own file lock) and another process.
  - The hold is asked on a thread of its own (`AppHold`), so the engine never waits for the
    host; switching off releases every light before the host takes the driver away; stops wait
    6 s at most and leave a thread that hangs on a device to end by itself.
  - Events held back by the gap are sent by a timer, engine or not.
  - A change or removal of a binding names the output and signal it expects at that index
    (`expect`; `stale` when another one is there). An import replaces only what its preview
    counted, and skips outputs the screen does not offer (`not_bindable`).
  - `DevicesStatus.lights_work` (and each device's own) gates every text that says lights follow
    the game; it is false while `Layout::MEASURED` is `None`.
- Not built: D2 (Store HID check). Not checked by hand in a window: only the node tests,
  `npm run check`, `npm run build` and headless renders of the mock.

## Tests and gates

All AGENTS.md gates apply. The ones this work can break:

- `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace
  --locked` on Linux and Windows (new crate, new host module).
- Both app lines, including `--features store`: the devices code must compile there.
- `cargo deny --workspace check` and `scripts/gen-notices.sh` (new dependency, lock file).
- `cli-deps` and `no_http.rs` (new forbidden names).
- Contract samples (`UPDATE_CONTRACT_SAMPLES=1`), then `npm run check`, `npm test`,
  `npm run build`.
- The release-please entry for the new crate.

New tests

- `state.rs`: a schema-3 file becomes 4 with nothing dropped and no backup; a schema-3 file
  that already has `[devices]` keeps it byte for byte; a schema-4 file is untouched; `hash()`
  is the same with and without `[devices]`; the existing assertions that expect `schema = 3`
  (`state.rs:669`) move to 4.
- `convert.rs`: `store_profile` keeps `[devices]`.
- Guard, registry, engine, storage and layout tests as listed in the task table.
- A dependency test: `starorg-devices` does not name `starorg-signals`.

Golden (from the mock only, synthetic ids, no recording of a real session)

- `crates/starorg-plugin-host/tests/fixtures/bindings/*.json`: a scripted list of signal
  changes and clock ticks in, the frames the mock device received out.
- The nearest-colour table for 2-bit RGB: all 64 targets and a fixed list of inputs.
- The default table (section 7) as a snapshot, so a change to a default is a visible diff.
- Contract samples, as today.

Hardware checks are `#[ignore]`, manual, and never run in CI.

## Docs to update when built

- [user guide](../../user-guide.md): a Devices section (connect, bind, test, share a layout,
  what the lights do when the game is closed).
- [privacy](../../privacy.md): device lights send nothing off the PC; the serial number is
  stored in `profile.toml` and left out of layout files and the diagnostics report; what the
  audit list records.
- [linux](../../linux.md): the udev rule, where to save it, that the app never installs it;
  any new system package.
- [windows](../../windows.md): running next to the vendor's software; the Store result from D2.
- [release](../../release.md), "Profile compatibility": schema 4 and `[devices]`, and what an
  older build does with them.
- Release notes: profile schema 4; going back to 1.x keeps the lights in the file but shows
  none; the new experimental switch.
- `AGENTS.md`: the layout row for `starorg-devices`, "Profile schema (now 4)", the forbidden
  list for the CLI and MCP.
- `docs/Home.md` and `docs/README.md`: index entries for the new decision note.
- `THIRD_PARTY_NOTICES.md` through `scripts/gen-notices.sh`.

## Open

Assumptions taken from the umbrella's own open list (not decided here): 2.0.0 includes P3
(its 14); the UI says "Devices" and "plugin" (its 8); the Virpil provenance question (its 3)
does not block this spec, which is built and tested on the mock device.

1. **Bindings are per channel.** The profile is per install and channel, so lights set up for
   one channel do not exist in another. Recommendation: keep them in the profile as decided,
   use the streamed channel's profile, and ship "Copy lights from another channel" (D16).
   The other choice is one app-wide file, which undoes the profile decision.
2. **Two identical devices with no serial.** Recommendation: both show the same lights in 2.0
   and the screen says so. A USB port path as a tie-break is stable only until the user moves
   a plug, so it is left out.
3. **The Devices switch.** A new plugin needs a saved switch and no key may move. The
   registry and the engine are host code, not a plugin; the plugin is the device driver.
   Assumed, the same in v2-plugin-host.md (Open 11) and v2-virpil-leds.md (Open 10): one new
   key, `[experimental] devices`, off by default, which in 2.0 is the switch of the one
   device plugin (`tools.starorg.virpil`) and what "Devices are off" on the screen reads.
   Whether a second device plugin gets its own key is not decided. Recommendation: the one
   key for 2.0.
4. **Idle default.** Recommendation: `release` (the device's own colours) when the game is not
   running, with `off` as the per-device choice.
5. **No HID library passes section 9.** Recommendation: stop and bring it back to the owner;
   do not write a backend that needs `unsafe`.
6. **Store build cannot open HID.** Recommendation: ship the Store build with Devices
   `unavailable` and say so in the Store listing notes, and do not hold 2.0.0 for it.
7. **Level and text outputs in P3.** No hardware on hand has them. Recommendation: build and
   test them in the engine on the mock, and leave them out of the screen's picker until a real
   device has one. Image and haptic stay declared only.
8. **Replay driving lights.** Recommendation: keep the per-device tick box, off by default,
   so a tester can check a layout from a recording with the game closed.
9. **Higher `format` from a newer build.** Recommendation: read-only, never rewritten, as
   section 8 says; the other choice is best-effort editing, which can drop keys.
10. **The write cap and `release`.** This spec: 20 writes a second, burst 5, for every
    driver. v2-virpil-leds.md asks that a reset is never refused. Assumed in both: `release`
    waits for a token and is never dropped; a driver may be slower than the cap, never
    faster. Recommendation: as assumed.
11. **Tone for control groups.** The default table has a `warn` / `crit` row, but a group
    signal has no tone (only `caution`). Assumed: the row is dead until the catalogue gives
    groups a level. Recommendation: drop the row for P3; `ship.lamp.*` states (`minor`,
    `major`) cover the amber and red case.
12. **Alert bindings with Notifications Off** (v2-signals.md Open 5). `alert.*` reads `N/A`
    while Notifications is Off, so an alert binding shows nothing. Assumed: P3 mirrors that.
    Recommendation (from the signals spec): let an active alert binding keep the alert engine
    evaluating without delivering toasts.
13. **Where the driver traits live.** Here: `starorg-devices`, next to the HID transport.
    v2-virpil-leds.md would rather build and test its driver without the HID library.
    Assumed: traits in `starorg-devices`; the driver's tests use the mock transport.
    Recommendation: put the HID transport behind a cargo feature of `starorg-devices` only if
    the library's build cost shows up in the driver's test runs.
