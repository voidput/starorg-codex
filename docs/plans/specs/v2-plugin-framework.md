---
title: "2.x: plugin framework and device integrations"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-28
---

# 2.x: plugin framework and device integrations

Draft, design stage. Nothing here is built. Sections marked **Open** wait for a decision;
sections marked **Verify** rest on facts not yet checked against hardware or current docs.

**2026-12-25 (owner).** P5 is cut down for 2.3 to one plugin: the telemetry relay leaves the
built-ins and runs in the sandbox ([plugin sandbox](plugin-sandbox.md),
[relay plugin](relay-plugin.md)). Research R2 is answered there: wasmi, core modules, an
interface of events and actions with no host function. Third-party plugins, plugin repositories
added by the user and the review flow stay in P5 and move after 2.3. "The relay joined the
built-ins" in section 10 holds for 2.0 to 2.2 only.

## 1. Why a 2.x

1.x grew integrations one at a time, each wired by hand into `app/src-tauri`: the telemetry
bridge (OpenDeck keys, Edge Dash), the relay, the LAN view, alert sounds, the OBS overlay in
progress. Each has its own switch, its own state, its own slice of `telemetry_hub.rs`. The next
requests are of the same kind and there are many of them: Virpil stick and panel LEDs, other
HOTAS and button boxes, RGB, bass shakers, Discord presence, voice tools.

2.x turns that into one framework:

- one **signal bus** every integration reads from, in place of per-feature reads of the hub;
- one **permission model**, in place of a switch per feature;
- one **binding layer** (game state to a light, a button to an action) owned by the app, so a
  device integration is a small driver and not a whole feature;
- a way for **others to add integrations** without an app release.

It is a major version because Live telemetry, the bridge and the MCP server move behind one
plugin switchboard with dependencies between them, the profile gains bindings (schema 4), and
the bridge becomes one client of a versioned plugin API. Config keys do not move in 2.0
(section 8).

## 2. Goals and non-goals

Goals

1. A Virpil device shows game state on its LEDs (gear, lights, power, shields, alerts), set up
   in the app, on Windows and Linux.
2. The same binding screen works for every later device with no new UI per vendor.
3. A plugin can do only what its manifest asks for and the user granted.
4. 1.x clients keep working: OpenDeck and Edge Dash read the bridge unchanged.
5. The command-line tool and the `starorg-mcp` crate never link the plugin host, the signal
   crate or a device library (same rule as the bridge; CI `cli-deps`). `starorg-codex mcp`
   keeps calling the library directly; the MCP *plugin* is the app's side only (section 3.7).

Non-goals (2.0)

- Plugins that change the generated `global.ini`. Output stays a pure function of inputs and
  `OUTPUT_VERSION`; enhancements and patches keep their own formats ([patch repos](patch-repos.md)).
- Plugins that read `Data.p4k` themselves. They ask the app's game data queries.
- Automation. No plugin presses a game action because telemetry changed (section 6).
- Replacing vendor software. Axis curves, button mapping and firmware stay in VPC Software.
- A plugin store with accounts, ratings or payment.

## 3. Shape

```text
                         app (Tauri shell)
  +-------------------------------------------------------------+
  |   telemetry plugin (stream, Game.log folds)    app events   |
  |          \                                     /            |
  |           +---------- signal bus -------------------+       |
  |                          |                                  |
  |   binding engine  <------+------>  capability broker        |
  |   (signal -> output,                (grants, masks,         |
  |    input -> action)                  audit log)             |
  |        |                                 |                  |
  |   device registry                  plugin host              |
  |   (outputs, inputs)        +---------+---------+----------+ |
  |        ^                   | built-in | sandboxed | API    | |
  |        |                   | (Rust)   | (third    | client | |
  |        +-------------------+          |  party)   | (HTTP) | |
  +-------------------------------------------------------------+
```

### 3.1 Signals

A signal is a named, typed, read-only value with a change stream. Plugins and bindings never
see raw frames by default.

| Family | Examples | From |
|---|---|---|
| `control.*` | `control.gear` = `DOWN` (+ `caution`), `control.lights`, `control.power.shields` | the action-state map resolver (`starorg-telemetry/src/controls/`), already `Group · STATE` |
| `ship.*` | hull %, shield faces, fuel, speed, master mode | frame fields, numeric with unit and range |
| `alert.*` | active alerts with severity | `alerts.rs` |
| `mission.*` | active count, cooldown timers, server health | Game.log folds |
| `game.*` | running, channel, in ship, on foot | hub lifecycle |
| `identity.*` | handle, ship name, shard, balance | masked; own grant, never bundled |

Rules: a fixed catalogue with stable ids and a `since` version; `N/A`, `NO DATA` and `NO SHIP`
are first-class values, not errors; rate caps per family (control states on change, numeric at
most 10 Hz, default 2 Hz); unverified control groups (20 of 35 today) carry `verified: false`
so a binding screen can say so.

### 3.2 Devices: outputs and inputs

A device plugin is a **driver**. It declares what the hardware has; it does not decide what the
lights mean.

- Output kinds: `indicator` (on/off, RGB with a declared depth, brightness), `level` (bar or
  gauge), `text` (n characters), `image` (key display), `haptic` (pulse, intensity).
- Input kinds: `button` (down/up), `encoder` (steps), `axis` (read-only, for display only).
- A device has a stable id (vendor, product, serial when the device gives one), a label, a
  layout hint for the binding screen (named groups such as "Control Panel #2, row 1"), and a
  connection state.

### 3.3 Bindings (app-owned)

- **Signal to output**: `control.gear` -> LED 4, with a value map (`DOWN` green, `UP` off,
  `caution` amber blink). Defaults come from the signal (caution amber, `MAJOR` red) so a
  binding is one click; the user overrides per binding.
- **Input to action**: button 12 down -> `v_lights`. Goes through the existing `TriggerGate`
  unchanged: triggers switched on, the game's own allowlist, debounce, confirmation for
  `DANGEROUS`.
- Bindings live in the profile, per device id, exportable as a file (share a panel layout).
- Blink, priority (an alert overrides a state on the same LED) and "game not running" behaviour
  (off, or restore the device's own colours) are binding-engine features, written once.

This is the part that makes vendor two cheap: WinWing, Stream Deck, OpenRGB or a DIY Arduino
box need a driver, not a feature.

### 3.4 Other plugin kinds

| Kind | Gets | Examples |
|---|---|---|
| Device driver | device I/O scoped to declared ids | Virpil, WinWing, Stream Deck direct, serial button box |
| Sink | signals out | OBS overlay, Discord presence, webhook, bass shaker audio |
| Source | answers a typed query | price providers (UEX today), wiki lookups |
| Panel | a sandboxed view in the app | a custom MFD page, an org dashboard |

2.0 commits to device drivers and sinks. Sources and panels are designed for (manifest fields
reserved) and built later.

### 3.5 Plugins depend on plugins

Decided 2026-12-22: a plugin can need another plugin. The OBS overlay needs telemetry; so do
the bridge and the Virpil bindings.

```toml
[depends]
requires = ["tools.starorg.telemetry"]     # cannot run without it
optional = ["tools.starorg.mcp"]           # uses it when it is there
holds = true                              # keeps the provider's stream running, screen closed
```

- A dependency names a **plugin id**. Versioned interfaces ("anything that provides
  `telemetry.signals@1`") wait for third-party plugins (P5): built-ins are compiled together,
  so there is nothing to negotiate yet. `[provides]` is a reserved manifest table.
- The graph of compiled-in manifests is checked by a unit test: a cycle, an unknown id or two
  owners of one signal family fails the build, not the user's session.
- States: `off`, `waiting(reason)`, `running`, `failed`, `unavailable` (not in this build, for
  example a Store or feature-gated build). A provider's own reason passes through: "Live
  telemetry: pick a channel", "game older than 5.0". (The bridge has its own: "port in use".) A dependent never shows a
  bare "waiting".
- Switching a provider off **pauses** its dependents and keeps their switches. Switching it on
  again resumes them. The confirm says what stops: "This also pauses: OBS overlay, Virpil
  LEDs". Switching telemetry off still removes its line from `USER.cfg`, whoever waits on it.
- Enabling a dependent whose provider is off opens the provider's setup; it is never one
  click, because Live telemetry needs a channel and writes `USER.cfg`.
- `holds`: who keeps the stream alive with the Live telemetry screen closed. The host UI, the
  binding engine (any active LED binding) and the bridge hold; the relay (a built-in plugin
  since 2026-12-23) and the LAN view do not. **Open:** the OBS overlay.
- A dependent sees no more than the provider is allowed to publish to it. Dependencies do not
  widen grants.
- Each subscriber says which sources it accepts: `game`, `replay`, `mock`. Default game only,
  so a replay does not light LEDs, feed the overlay or reach the bridge unless asked.

### 3.6 Live telemetry is a plugin

Decided 2026-12-22. The kernel is the signal bus, the catalogue, the broker, lifecycle and the
action service. **It does no game I/O.** The telemetry plugin owns the gRPC client, the schema
read from `StarCitizen.exe`, frames, alerts, the controls resolver, the Game.log folds,
recording, replay and the mock.

- **The catalogue stays in the host** (`starorg-signals`), fixed and versioned. The plugin
  fills it. Otherwise bindings, grants and the binding screen would point at ids that do not
  exist while telemetry is off.
- **The plugin masks, the bus checks grants.** Only the telemetry code knows which fields
  carry a handle or a balance. It publishes the typed families, plus two frame classes that
  only built-ins can read and no grant can give: the raw frame (main window, display window,
  relay) and the frame as the 1.x bridge serves it, byte for byte.
- That 1.x bridge frame is **not** identity-free: it carries the ship's name, the seat, the
  tracked contract and the shard, on routes with no token. The catalogue's `identity.*`
  is stricter than the bridge has ever been. **Open** (section 10).
- Some families that are not `identity.*` can still carry a name: a contract title can hold
  another player's handle. `mission.*` text fields are classed as identity.
- **Trusted capabilities.** The telemetry plugin needs what section 7 forbids to others:
  the install folder, `USER.cfg`, `Game.log`, `StarCitizen.exe`, the game's loopback port, the
  app's data folders. These are built-in-only capabilities; a third-party manifest that asks
  for one is refused.
- **Actions.** `TriggerGate` stays with the telemetry plugin (it needs the game's allowlist),
  behind a host `ActionService`. Only the host builds the origin of a press and decides
  whether triggers are on; a consumer cannot pass either in. No binding type maps a signal to
  an action.
- **Delivery happens outside the provider's locks.** Today one mutex is held across the hub
  push, alerts and folds, and a press takes the same lock; a bus that called subscribers under
  it could deadlock.
- **The screens stay first-party.** Live telemetry's Svelte screens and its 42 commands remain
  in the app; a built-in plugin does not contribute UI. Panels are a later phase.
- **First as a trait, then as a crate.** In 2.0 the plugin is the plugin trait implemented in
  the app module that hosts telemetry today (it spawns on Tauri's async runtime, so a separate
  crate needs a host spawn service first). The crate split follows.
- Not every dependency is a signal: the bridge and the LAN view also call typed backend
  methods (sessions, usage, missions, ship capabilities). Those built-in service traits are
  not brokered and never reach a third-party plugin.

### 3.7 The MCP server is a plugin

Decided 2026-12-22, with one limit set by how it runs today: the command-line tool starts it
over stdio as a child of the AI client, and may link neither GTK nor an HTTP client.

- `starorg-mcp` stays a library and links nothing new. `starorg-codex mcp` is unchanged: same
  tools, same schemas, same `claude mcp add` line.
- The **plugin** is the app's side: a thin adapter that gives the server a manifest, a place
  in the Plugins list and lifecycle under the host. Its switch stays session-only (every app
  start begins with it off) and the token is new at every start.
- No telemetry tools and no actions in 2.0. An AI client asking "what is my ship doing" sends
  live values to a model outside this PC, which needs its own design (declarative tools the
  host renders, never plugin code that can stash and return identity values). An MCP tool
  never presses a game action: a model's request is not a player's hand.
- Already true and to be written down: the `owned_by` tool serves character names to the
  client today. **Open** whether that gets a grant in the app.
- The tool list stays stable; the server does not announce list changes today.

## 4. Plugin runtime

Three tiers, one manifest and one capability model for all.

1. **Built-in** (Rust, in the workspace, compiled in). Implements the host trait directly.
   First-party only. Virpil starts here: it exercises the whole framework with no loader, no
   sandbox and no distribution to design first.
2. **API client** (out of process, loopback). What OpenDeck and Edge Dash are today. 2.x adds a
   versioned `/v2` surface with a per-client token and scopes; the unauthenticated 1.x routes
   stay as a "sc-telemetry compatible" built-in that can be switched off.
3. **Sandboxed** (third party, loaded by the app): WebAssembly, option A below
   (decided 2026-12-22).

| Option | For | Against |
|---|---|---|
| A. WebAssembly, host functions per capability (**chosen**) | Real sandbox: a plugin can touch only what the broker hands it. One artefact for Windows and Linux. No unsafe in our code. Fits the Store (data-like, no native code download; **Verify** policy) | A runtime dependency (size, licence audit, `cargo deny`). Device I/O must be proxied by the host. Authors need a wasm toolchain |
| B. Child process, JSON-RPC over stdio | Any language, crash isolation, simple to write, same shape as MCP | No sandbox: installing a plugin is running a stranger's program with the user's rights. Per-OS binaries. Weak fit for the Store and for the privacy promise |
| C. Native library (`cdylib`) | Fastest | Needs `unsafe`, no isolation, ABI churn. Rejected |
| D. First-party only, no loader in 2.0 | Smallest step, zero new attack surface | Others cannot add integrations; every device waits for us |

Decided: 2.0 ships tiers 1 and 2, with the manifest and broker shaped for a WebAssembly tier
3; the loader follows once the capability set has survived two or three built-ins. The broker
is the same code in every tier, so nothing is thrown away.

Still to settle for tier 3 (research task R2, before P5): which engine (a JIT runtime with the
component model and typed interfaces, or a small pure-Rust interpreter; plugin work is a few
events a second, so speed is not the deciding point; size, licence, `cargo deny` and
maintenance are), the interface definition format, per-call time and memory budgets, and the
Store policy check.

### 4.1 Manifest (all tiers)

```toml
[plugin]
id = "tools.starorg.virpil"          # reverse-DNS, stable
name = "Virpil LEDs"
version = "0.1.0"
api = "1"                           # plugin API major
kind = ["device"]

[capabilities]
# a device plugin gets no signals: the binding engine feeds it output values (section 7)
hid = [{ vendor = 0x3344, usage_page = 0xFF00, feature_reports = [0x02] }]
actions = false                                 # may raise input events that bind to actions
net = []                                        # hosts; empty means no network
storage = "64KiB"

# a sink, for comparison:
# signals = ["control.*", "alert.*", "game.*"]  # identity.* must be listed by name

[settings]                          # declarative; the app renders the form
# typed fields, no plugin-drawn UI. Since 2.1 the bool fields are options: extra switches on
# the plugin's Settings page, kept in config.toml [plugins."<id>"] (v2-plugin-host.md, 9a)
```

### 4.2 Capability broker

- A grant is per plugin, per capability, listed under Settings. For a **built-in** it is
  implied by switching the plugin on, and a 1.x user's enabled features arrive granted: an app
  update must not stop the bridge until someone answers a prompt. Prompts start with
  third-party plugins, where a new version asking for more waits for a new grant.
- `identity.*` and `net` together get a separate, louder prompt: that pair is how a handle
  leaves the PC. Default answer no.
- Device access is brokered: the host opens the device, checks the id against the manifest,
  rate-limits writes, and closes it when the plugin stops. A plugin never holds a raw handle.
- Every grant, denial and action press is in an audit list the user can read and that the
  diagnostics report includes (ids and counts, no values).
- Lifecycle: discovered -> verified -> enabled -> running -> stopped / failed. A plugin that
  panics, traps or overruns its time budget is stopped and marked failed; the app carries on.

## 5. Virpil as the first plugin

What the user gets in the first cut: connect a Virpil grip or Control Panel; the Devices screen
lists it with its LEDs; bind LEDs to control states and alerts; lights follow the game; when
the game closes the device goes back to its own colours. Decided 2026-12-22: LEDs only. Button
input bound to game actions (section 6) comes later. Out of scope: anything VPC Software does
(axes, calibration, firmware, button logic, stored LED profiles).

### 5.1 What is known (research R1, 2026-12-22)

From the owner's Virpil research (notes outside this repo: `~/git/virpil/docs/hardware/`,
`vpc-protocol.md` is the main one). **HW** = seen on hardware, Linux `hidraw`; **SW** = learned
from the vendor's tool, not yet seen on hardware.

| Fact | Status |
|---|---|
| Vendor id `0x3344`. LED control is HID **feature** reports on USB interface 1 (usage page `0xFF00`), apart from the joystick interface | HW |
| Report id `0x02`, 37 bytes with the id on current firmware: id, command, address (2), length, 32-byte buffer | HW (Linux). Windows length untested; the vendor tool sends 38 and retries 39 (SW) |
| An LED frame is one byte per LED, indexed by the LED's address. `0x00` leaves the LED to the firmware; otherwise an override with 2 bits each of red, green, blue | HW |
| 64 colours (4 levels per channel). Full-level red, green, blue, white checked by eye; the two middle levels not | HW, partly |
| A frame is the whole state: each one replaces the last. Colours stay until changed; no keep-alive | HW |
| No blink in this path: the host resends frames on a timer | SW |
| A reset command returns every LED to the device's own profile colours | HW |
| Giving back one LED may need the reset first; a plain zero may not release it | SW, untested |
| Which frame command a device takes (panel or base, Prime grip, older grip, aux) follows from identity codes read from the device | HW for panel and Prime grips; SW for the rest |
| No firmware or profile setting is needed for external control | HW |
| Linux: `hidraw` works with a udev rule for the vendor id; match by vendor, product and interface 1, never by `hidraw` number | HW |
| The same interface can also read button and axis state, and has a flash read/write report | HW (read); flash SW only, never sent |

Hardware on hand: two Constellation ALPHA Prime grips (left and right, on WarBRD-D bases, 9
LEDs each), Control Panel #3 (10 LEDs, all ten addresses mapped to buttons by eye), R1 pedals
(no LEDs). No throttle. LED counts for other families are known from the vendor's tool only.

Not yet known: Windows at all; behaviour while VPC software or the game (native, or under
Wine/Proton) has the device open; behaviour across replug and power cycle; where each of the
nine grip LEDs sits; the Microsoft Store build's HID access (`docs/windows.md`).

### 5.2 What that means for the framework

- **Outputs are frame-based.** The device registry keeps the wanted state of every LED on a
  device and the driver sends whole frames. The binding engine works per LED; the registry
  merges. Blink and priority are host timers (section 3.3), which is what the device needs
  anyway.
- **Colour depth is declared per output** (2 bits per channel here). The binding screen offers
  only the 64 colours the device shows, and the app maps a default colour to the nearest one.
- **Unbound LEDs stay the firmware's.** The driver writes `0x00` for every LED with no binding,
  so a user's own profile colours survive on the LEDs they did not bind.
- **Stop means reset.** Game closed, plugin stopped, app quitting or device unbound: send the
  reset so the device shows its own colours. Also on the first frame after a per-LED release,
  until the plain-zero release is tested.
- **The HID grant is narrower than a device id.** Vendor and product are not enough: the same
  interface carries a flash-write report. A `hid` capability names the usage page and the
  report ids, and the Virpil driver has its own allowlist of commands (identity read, LED
  frames, reset). The flash report is never sent, by anything, and the broker refuses it even
  for a built-in.

  ```toml
  hid = [{ vendor = 0x3344, usage_page = 0xFF00, feature_reports = [0x02] }]
  ```

- **Device tables are ours.** Model names, LED counts and address-to-position maps are written
  from our own measurements and restated facts, as data in the plugin. The vendor's device
  database is not shipped. Families nobody has measured are listed as "untested" and show LEDs
  by address until a tester maps them.
- **Writes are rate-capped** by the broker (a frame is 37 bytes; a blink needs a few a second).
- **Linux**: the Devices screen detects the permission error and shows the udev rule to copy;
  the app never installs one. [linux](../../linux.md) gets a section.
- **Later, inputs**: button state can be read from the same interface without opening the
  joystick interface, so the P4 input path needs no second device grant.

### 5.3 Before building (rest of R1)

1. Windows: report length, and writing while VPC Configurator or the game is running.
2. Linux with the game running under Wine/Proton.
3. Per-LED release without a reset; replug and power cycle.
4. Map the nine grip LEDs.
5. HID library: candidate `hidapi` (`hidraw` and Windows native backends, no libusb); licence
   against `deny.toml`; no `unsafe` in our code. It lives in `starorg-devices`, which the CLI
   and MCP never depend on.
6. Provenance note for the repo: the protocol facts were worked out for interoperability by
   reading the vendor's tool and measuring our own devices; no vendor code or data files are
   copied. **Open:** whether that is enough for a public MIT repo and the Store, or whether to
   ask Virpil first (section 10).

## 6. Actions and the player-initiated rule

The app's standing rule ([port discovery](telemetry-port-discovery.md)): only player-initiated
actions; a telemetry update must never press anything. Plugins make that easier to break, so
the framework enforces it and does not rely on plugin authors:

- A plugin cannot call "trigger action". It can only **raise an input event** on a device
  input it declared (`button 12 down`).
- The binding engine, not the plugin, maps that input to an action and calls `TriggerGate`.
- One input event, one press. No macros, no sequences, no timers, no repeat-while-held beyond
  the game's own hold on holdable actions.
- Input events are rate-limited per device and logged in the audit list. An input source that
  fires with no hardware behind it (a sink or a panel) cannot declare inputs at all in 2.0.
- `DANGEROUS` actions keep their confirmation; a hardware button cannot skip it. **Open:**
  whether a two-button chord or a guarded switch may count as the confirmation.

A sandboxed plugin could still fake a hardware event. That is why input drivers stay
first-party or individually reviewed until there is a better answer (**Open**).

## 7. Privacy and security

- Same defaults as 1.x: everything off; masked values stay masked; nothing leaves the PC
  unless the user turned on a thing that says so.
- [Privacy](../../privacy.md) gets a section per capability and the rule that a plugin's own
  network use is the plugin author's, named in the grant prompt.
- No third-party plugin reads `Game.log`, the install folder, the profile or another plugin's
  storage (built-in-only capabilities, section 3.6).
- A third-party `net` grant never reaches loopback, private or link-local addresses, checked
  after name resolution. Otherwise a plugin reads the unauthenticated bridge, or posts to its
  trigger route, with no identity or action grant at all.
- **Amended 2026-12-29** ([plugin sandbox](plugin-sandbox.md) section 22). The two rules above
  stand for third-party plugins. For a sandboxed plugin signed by a compiled-in StarOrg key the
  first one is narrowed: it still never opens `Game.log`, but it may be granted the **host's**
  read of it at one of three levels (events; lines with sign-in data, network addresses,
  account ids and file paths removed; the full line as a separate grant with its own confirm),
  each named at install. The second one is now built for manifest-named hosts as written here, with no
  confirm that opens a private address. A log or player-data grant together with a network
  grant gets its own louder line, confirmed in a system dialog, at install and at every update.
  A `net` entry may name a path prefix after the host.
  **Second amendment of the same day** (22.9 to 22.12): such a plugin may also keep one SQLite
  database of its own, sized by the user; bring looks, panels and layouts as data in its signed
  package; and give its own values under `plugin.<slug>.`, which are never on the signal bus.
  `publish` stays refused in every package.
- `kind = device` plugins get no signals: the binding engine feeds them output values. Input
  drivers (P4) get no signals, no `net` and no dependencies, so a second plugin cannot tell
  them when to fire.
- Plugins never affect the generated text; `OUTPUT_VERSION` is not theirs to change.
- Every plugin crate takes the workspace lints (`unsafe_code = "forbid"`). The rule that only
  the host can build a press origin rests on that.
- Third-party plugins (tier 3): pinned by content hash, every update waits for a review of the
  capability diff, the same trust flow as an added patch repo. **Open:** signing (minisign, as
  the updater uses) required, or hash pinning alone.
- Threat model to write before any loader is built: malicious plugin, compromised plugin
  repo, plugin impersonating another id, local web page reaching `/v2`, a device with hostile
  descriptors.

## 8. Crates and code moves

| New | Owns | Depends on it |
|---|---|---|
| `starorg-signals` | signal catalogue, typed values, change streams, rate caps. No I/O | telemetry consumers, host, bindings |
| `starorg-plugin-api` | manifest, capability types, host trait, API version | host, built-ins |
| `starorg-plugin-host` | registry, lifecycle, broker, audit, binding engine | app only |
| `starorg-devices` | device registry, HID transport, output and input kinds | host, device built-ins; app only |
| `crates/starorg-plugin-virpil` | the Virpil driver | host (feature-gated) |

- `telemetry_hub.rs` (1042 lines) becomes a publisher onto the signal bus, inside the
  telemetry plugin. The bridge becomes a subscriber. The relay (a built-in plugin since
  2026-12-23) and the LAN view (internal) keep reading the built-in raw frame in 2.0.
- In 2.0 telemetry, the bridge and the MCP adapter are plugin-trait implementations in the app
  crate. `starorg-plugin-host` and `starorg-devices` are new crates from the start; a crate per
  plugin comes later.
- Each new crate lands with three edits in the same PR: its name in the CI `cli-deps`
  pattern (`ci.yml`), in `crates/starorg-cli/tests/no_http.rs` (whose walker reads only
  `crates/<name>/`, so a top-level `plugins/` folder would escape it: plugin crates live under
  `crates/`), and in `release-please-config.json`.
- **No config keys move in 2.0.** `[experimental] telemetry`, `[bridge]` and the rest stay
  where they are and the host maps them to plugin switches. `config.toml` has no version key,
  and a 1.x build reading a migrated file would see telemetry off while its line is still in
  the game's `USER.cfg`. This replaces the `[plugins.*]` migration in section 1.
- Bindings live in the profile: `PROFILE_SCHEMA` 4, a migration in `Profile::migrate`, tests
  and a release note.
- New workspace crates need their `Cargo.lock` entries in `release-please-config.json`.
- Contract: new commands for plugins, devices and bindings in `app/src-tauri/src/contract/`,
  with mock backends and regenerated samples.
- UI: a **Devices** screen (list, LED layout, bind) and a **Plugins** section in Settings
  (enable, grants, audit).

## 9. Phases

| Phase | Ships | Version |
|---|---|---|
| P0 | This spec agreed; decision notes in `docs/decisions/`; rest of R1; threat model | none |
| P1 | `starorg-signals` and the bus; telemetry publishes to it after its lock is released; existing consumers unchanged in output | 1.x |
| P2 | Host, broker, manifests, dependency graph and states; telemetry, the bridge and the MCP adapter as built-in plugins; Plugins list in Settings | 2.0.0-alpha |
| P3 | `starorg-devices`, binding engine, Devices screen, Virpil LEDs (experimental switch) | 2.0.0 |
| P4 | Device inputs to actions; `/v2` API with tokens and scopes; OBS overlay as a plugin | 2.1 |
| P5 | Sandboxed third-party plugins, interface-versioned dependencies, plugin repos, review flow | 2.2 |
| P6 | Sources, panels, live-data tools for MCP | later |

P1 can land on 1.x before the OBS overlay and bridge-parity work, or after it; **Open:** order
against those two.

## 10. Open decisions

Decided 2026-12-22:

- Third-party runtime: WebAssembly sandbox (section 4).
- Scope of 2.0: the signal bus; Live telemetry, the bridge and the MCP adapter as built-ins;
  then devices. Alert sounds and the OBS overlay stay as they are until later. The relay
  joined the built-ins on 2026-12-23 and ships in 2.0 (owner). Developer mode becomes the
  Developer tools built-in in 2.1, with options (a plugin's own extra switches;
  v2-plugin-host.md, section 9a); "Show internal names" (ids and paths) is a Look setting, not
  part of it.
- Virpil first cut: LEDs only; buttons later.

- Live telemetry is a plugin; the kernel does no game I/O (section 3.6).
- Plugins depend on plugins (section 3.5).
- The MCP server is a plugin, as an app-side adapter over the unchanged library (section 3.7).

Still open:

1. WebAssembly engine and interface format (R2, section 4).
2. (Settled by the later decisions: telemetry and the MCP adapter are the features re-homed
   with the bridge. The LAN view stays internal.)
3. Virpil provenance: ship the driver on our own measurements and restated protocol
   facts, or ask Virpil first (section 5.3).
4. Distribution for third parties: plugin repos on the patch-repo model, a curated list in
   the app, or manual files only.
5. Dangerous-action confirmation from hardware (section 6).
6. Signing for third-party plugins (section 7).
7. Whether `/v2` replaces the unauthenticated bridge by default in 2.0, with the old routes
   opt-in, or the other way round.
8. Names: "plugin", "integration" or "add-on" in the UI.
9. Does the OBS overlay keep the telemetry stream running with the screen closed (section 3.5)?
10. The 1.x bridge frame carries ship name and shard on routes with no token. Keep as is in
    2.0, or bring `/v2` forward from P4 (section 3.6)?
11. `owned_by` serves character names to an AI client today. Add a grant in the app, or leave?
12. Config keys stay in place for all of 2.0 (recommended), or move to `[plugins.<id>]` with
    the downgrade problem solved first?
13. Can the user switch the telemetry plugin off completely, `USER.cfg` line removed, as
    today? (Assumed yes.)
14. Does 2.0.0 wait for Virpil (P3), or ship at P2 with Virpil in 2.1?

## 11. Verification (per phase, to be filled in)

- P1: golden tests that every existing consumer (bridge routes, relay frames, LAN view, alerts)
  produces byte-identical output before and after the move to the bus. Goldens come from the
  mock only, never from a recording of a real session (handle, shard, balance).
- P2: a unit test over the compiled-in manifests (no cycle, no unknown id, one owner per
  signal family); state tests for provider off, provider blocked, provider not in this build.
- P3: a mock device in `starorg-devices` so the binding engine and the Devices screen are
  tested with no hardware; the Virpil driver tested against recorded report bytes made by us.
- Real hardware checks are `#[ignore]` and manual, as install-dependent tests are today.

## 12. Specs

| Spec | Phase | Covers |
|---|---|---|
| [v2-threat-model.md](v2-threat-model.md) | P0 | Assets, trust levels, 16 threats, and the rules each other spec must contain |
| [v2-signals.md](v2-signals.md) | P1 | `starorg-signals`: the catalogue (version 1, 151 signals), the bus, the two built-in frame classes, the publisher in today's telemetry code |
| [v2-plugin-host.md](v2-plugin-host.md) | P2 | `starorg-plugin-api` and `starorg-plugin-host`: manifest, plugin trait, dependency graph, states, holds, broker, audit list, Plugins section |
| [v2-telemetry-plugin.md](v2-telemetry-plugin.md) | P2 | Live telemetry as the built-in `tools.starorg.telemetry`: trusted capabilities, blocked reasons, holds, masking, the action gate, switching off |
| [v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md) | P2 | The telemetry bridge and the app's MCP adapter as built-ins, with 1.x clients unchanged |
| [v2-devices-and-bindings.md](v2-devices-and-bindings.md) | P3 | `starorg-devices`, the brokered HID transport, the binding engine, profile schema 4, the Devices screen |
| [v2-virpil-leds.md](v2-virpil-leds.md) | P3 | The Virpil LED driver: detection, device table, frames and reset, the rest of research R1 |
| [v2-plugin-repo-structure.md](v2-plugin-repo-structure.md) | P2 to P5 | Where plugins live: built-in layout in this workspace, third-party repositories (tier 2 and tier 3), the SDK repository, the plugin index, the installed layout on disk |
| [v2-panel-designer.md](v2-panel-designer.md) | 2.0 to 2.1 | User-made panels from elements bound to signals, looks for display surfaces, the designer, overlays from panels, page logic |
| [v2-content-packs.md](v2-content-packs.md) | 2.0 to 2.2 | Data-only add-ons: sounds, looks, panels, layouts; the container, the Packs list, export |
