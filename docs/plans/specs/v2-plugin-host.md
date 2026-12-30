---
title: "2.x plugin host: manifests, dependencies, lifecycle and grants (P2)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-29
---

# 2.x plugin host: manifests, dependencies, lifecycle and grants (P2)

Phase P2 of [the 2.x framework](v2-plugin-framework.md). Covers the two crates
`starorg-plugin-api` and `starorg-plugin-host`: the manifest, the trait a built-in implements,
the dependency graph, the five states, holds, the capability broker, the contract commands and
the Plugins section in Settings. Draft; H1 to H16 are built (see "Built so far" under Tasks).

## Scope and non-goals

In scope

- `crates/starorg-plugin-api`: manifest types and parser, capability types, the `Plugin` trait,
  state and reason types, the API version. No I/O, no threads.
- `crates/starorg-plugin-host`: registry, graph check, lifecycle, hold counting, broker, audit
  list. No Tauri, no async runtime, no game knowledge.
- The app side: a `PluginBackend` contract half (real and mock), the `plugins` event, the
  Plugins section, and the mapping from existing `config.toml` keys to plugin switches.
- CI and release edits for the two crates.

Not in scope (owned elsewhere; this spec links, it does not restate)

| Topic | Owner |
|---|---|
| Signal catalogue, bus, sources, rate caps (P1) | v2-signals.md |
| Telemetry as a plugin; the shape of `ActionService` (`Press`, `ActionProvider`: section 6 there; the types live in this crate, section 7 and task H15) | v2-telemetry-plugin.md |
| Frame classes | v2-signals.md |
| Bridge and MCP adapter as plugins | v2-bridge-and-mcp-plugins.md |
| Device registry, HID broker, binding engine, profile schema 4 (P3) | v2-devices-and-bindings.md |
| Virpil driver (P3) | v2-virpil-leds.md |
| Threats, tier 3 review flow, signing | v2-threat-model.md |

Non-goals for P2

- Loading a plugin that is not compiled in (P5). The manifest is shaped so P5 adds fields and
  does not change or remove one (see "Room for P5").
- Grant prompts. Built-in grants are implied by the switch.
- Restart with backoff. A failed plugin stays failed until the user acts.
- A plugin-drawn settings form. `[settings]` is parsed and checked in P2. Since 2.1 its `bool`
  fields are rendered as **options** (section 9a); the other field types wait for a plugin that
  needs them.
- Moving any `config.toml` key, or writing any new file. The host keeps no state on disk in P2.
- Re-homing the LAN view, alert sounds or the OBS overlay. (The relay was here too; it became a
  built-in on 2026-12-23, owner decision.)

## Design

### 1. Crates

| Crate | Depends on | Linked by |
|---|---|---|
| `starorg-plugin-api` | `serde`, `toml`, `thiserror`, `starorg-signals` (family ids and source tags only) | host, app, later plugin crates |
| `starorg-plugin-host` | `starorg-plugin-api`, `starorg-signals`, `serde` | app only |

Both take `[lints] workspace = true`, so `unsafe_code = "forbid"` applies (`Cargo.toml:56-57`).
No new third-party dependency: the version string is parsed by hand (three numbers).
Neither crate may appear in the CLI or `starorg-mcp` trees (section 11).

In P2 the three built-ins (telemetry, bridge, MCP adapter) implement the trait inside
`app/src-tauri`, as the umbrella decided: telemetry spawns on Tauri's runtime
(`app/src-tauri/src/telemetry.rs:1746`), so it cannot leave the app crate yet.

### 2. Manifest

One TOML text per plugin. A built-in keeps it in a `plugin.toml` beside its code and embeds
it with `include_str!`. The same parser reads it at start-up and in the graph test, and will
read files in P5. Parsing is strict: an unknown key or table is an error, so a typo fails a
test and not a user's session.

```toml
[plugin]
id = "com.example.lights"        # reverse-DNS, 3+ labels, a-z 0-9 '-', at most 64 chars
name = "Example lights"          # shown in the Plugins list, at most 40 chars
description = "Shows game state on an example panel."   # one line, at most 120 chars
version = "0.1.0"                # MAJOR.MINOR.PATCH
api = "1"                        # plugin API major this manifest is written for
kind = ["sink"]                  # one or more, see below
experimental = true              # optional, default false: the row carries the badge
session_only = false             # optional, default false: true = the switch is never saved
min_app = "2.0.0"                # optional: older apps say "needs a newer app"
party = "third"                  # optional (2.2): "first" or "third", the Plugins list's group; not built in = third

[depends]
requires = ["tools.starorg.telemetry"]   # plugin ids; cannot run without them
optional = []                          # plugin ids; used when running, never waited for
holds = true                           # default false; see section 6

[capabilities]
signals = ["control.*", "alert.*", "game.*"]   # families to read; identity.* by exact id
signal_sources = ["game"]                      # default ["game"]; also "replay", "mock" (first-party built-ins only since S8)
net = []                                       # host names; empty = no network
storage = "64KiB"                              # own key-value space; absent = none
actions = false                                # may raise input events (P4)
hid = []                                       # shape owned by v2-devices-and-bindings.md
# built-in only: a manifest that is not compiled in and names one of these is refused
publish = []                                   # signal families this plugin fills
frames = []                                    # "raw", "bridge-v1"
trusted = []                                   # see the table below
# refused for every plugin in this version (threat model T19)
screen = false                                 # pictures of the game window; never third party

[settings]                                     # optional, declarative
# [settings.brightness]
# type = "int"            # bool | int | string | enum | port
# label = "Brightness"
# help = "0 is off."
# default = 2
# min = 0
# max = 3
# options = []            # enum only

[provides]                                     # reserved: must be absent or empty in api "1"
```

| Table | Key | Rule checked at parse |
|---|---|---|
| `[plugin]` | `id` | unique in the registry; never reused for another plugin |
| | `api` | must equal the host's `API_MAJOR` (`"1"`) |
| | `kind` | `provider` (fills signals), `sink`, `device`, `server` (serves a local client); `source` and `panel` are reserved names and refused in api `"1"` |
| | `session_only` | with `true` the host starts the plugin off at every app start |
| `[depends]` | `requires`, `optional` | strings only in api `"1"`; no id in both; not its own id |
| | `holds` | `true` needs a non-empty `requires` |
| `[capabilities]` | `frames` | the frame classes a built-in **reads** (`raw`, `bridge-v1`; v2-signals.md section 6). The plugin that fills them needs no key beyond owning the families in `publish` |
| | `signals` | each pattern matches at least one catalogue family; `*` alone is refused; a wildcard never covers `identity.*` |
| | `signal_sources` | subset of `game`, `replay`, `mock`. Since S8, `replay` and `mock` are for a first-party built-in only: the registry refuses them for any other plugin with `SealError::FirstPartyOnly` ([plugin sandbox](plugin-sandbox.md) sections 5 and 6) |
| | `net` | host names, no IP literals, no wildcards |
| | `kind = ["device"]` | `signals` must be empty (umbrella section 7) |
| | `screen` | a yes/no. The parser reads it; the registry refuses `true` for a third-party plugin (loaded, or a built-in with `party = "third"`) with "never given to a third-party plugin", and for a first-party built-in with "not available in this version" (threat model T19, R37; [mining auto-read](mining-auto-read.md)) |
| `[settings]` | field | `type` known, `default` of that type, inside `min`/`max`, one of `options` |
| `[provides]` | any key | refused in api `"1"` |

`trusted` names (built-in only, umbrella section 3.6):

| Name | Means |
|---|---|
| `install` | reads the game install folder |
| `user-cfg` | adds and removes its own line in `USER.cfg` |
| `user-folder` | writes a channel's `user/` folder and `USER.cfg`, on a restore the player confirmed ([Settings backup](v2-settings-backup-plugin.md)) |
| `pick-folder` | writes into the one folder the player picked with the system dialog; the path never comes from the plugin |
| `game-log` | reads `Game.log` and `logbackups/` |
| `game-exe` | reads the schema from `StarCitizen.exe` |
| `game-port` | connects to the game's loopback service |
| `app-data` | reads and writes the app's data folders |
| `game-data` | asks the app's game data queries |
| `listen-loopback` | opens a server on `127.0.0.1` |
| `press` | calls the host `ActionService` (v2-telemetry-plugin.md) |
| `net-user-address` | connects to the one address the user entered (the relay). `net` names hosts, and the app has none to name here; the parser stays as strict as it was for loaded plugins, which may not declare any `trusted` name |
| `services` | calls typed first-party service traits (umbrella 3.6, last point) |

For a built-in these are a declaration, not a sandbox: the code is ours, compiled in and
reviewed. They exist so the Plugins list and the audit list say what each built-in touches,
and so the same names are refused for anything loaded later. What the host does enforce for
built-ins is listed in section 7.

**Room for P5.** Nothing above changes meaning later. P5 adds: table-form entries in
`requires`/`optional` (`{ interface = "...", version = "1" }`) next to the string form, keys
under `[provides]`, a content hash and signature beside the file (not inside it). A P5
manifest that uses them sets `min_app`, so a 2.0 app refuses it with a plain message.

**Rules carried for later tiers** (v2-threat-model.md). Stated here so the phases that build
them add checks to this crate and not a second model:

- R10: the built-in ids are the compiled-in set. A loaded manifest (P5) that uses one of
  them, or the `tools.starorg.` prefix (or `com.voidput.`, the built-ins' prefix before
  2.0.0-alpha, kept reserved), is refused. A dependency on a built-in id resolves to
  the built-in only.
- R11: a `User` grant (P5) is stored against the plugin id plus its content hash, so a new
  artefact under an old id starts with nothing.
- R12: every row shows the id and the tier next to the name ("Built-in" for all rows in 2.0).
- R1, R4, R5 (P5): a tier 3 plugin reaches things only through host functions, one per
  capability; each call has a time and a memory budget and a trap marks the plugin failed;
  storage is per plugin, capped by `storage`, never readable by another plugin, removed on
  uninstall. **Amended 2026-12-29** ([plugin sandbox](plugin-sandbox.md) 22.9.5): not removed
  by itself any more. Uninstall asks whether to keep or delete the plugin's saved data, with
  no preset, and kept data is listed with its size and a Delete button. Reason: a sandboxed
  plugin may now keep a database of up to 10 GiB that is the player's own record.
- R22, R24 (P4, P5): a manifest that declares inputs together with `signals`, `net` or
  `[depends]` is refused; a tier 3 plugin is an output driver or an input driver for a
  device, never both.
- R16, R6 to R9 (P5): the `net` address-class check after resolution, hash pinning, the
  update diff, the version floor and no shared path with the app updater are built in this
  crate in P5. They are not designed in this spec.

Built-in manifests (ids are fixed from here on; grants and bindings refer to them). The first
three came in P2, Virpil LEDs and the relay in 2.0, Developer tools in 2.1; the host starts them
in this order:

| Id | Kind | Requires | Holds | Session only | Options |
|---|---|---|---|---|---|
| `tools.starorg.telemetry` | `provider` | none | no | no | none |
| `tools.starorg.bridge` | `sink`, `server` | `tools.starorg.telemetry` | yes | no | none |
| `tools.starorg.mcp` | `server` | none | no | yes | none |
| `tools.starorg.virpil` | `device` | `tools.starorg.telemetry` | no | no | none |
| `tools.starorg.relay` | `sink` | `tools.starorg.telemetry` | no | no | none |
| `tools.starorg.devtools` | `server` | none | no | no | `model_exports`, `sound_exports` |

Their capability lists are written in the sibling specs, in the keys and names of this
section. Developer tools (2.1) is Developer mode as a plugin: its switch is app.json
`dev.developer_mode`, where it was in 1.x; it owns the Explorer, Datasets, Diff and Files screens
and the developer-only settings, and starts nothing itself (the explorer and asset workers start
when a screen asks; switching it off stops them). Its kind is `server` for want of a better one:
its workers serve the app's own screens (**Open:** a kind for plugins that add screens, with
`panel` in P6). Its two options are off by default; a settings folder without its
`[plugins."tools.starorg.devtools"]` table reads both as Developer mode's value and saves them at
the first change of either option or of Developer mode, so a 1.x user with Developer mode on keeps
the export buttons.

### 3. The trait a built-in implements

A sketch of shape. Synchronous on purpose: the API crate has no async runtime, and a plugin
that needs one (telemetry) spawns inside the app as it does today.

```rust
pub const API_MAJOR: &str = "1";

pub trait Plugin: Send + Sync + 'static {
    /// The manifest text (`include_str!("plugin.toml")`).
    fn manifest(&self) -> &'static str;

    /// Fixed for the life of the process. `Unavailable` = not in this build.
    fn availability(&self) -> Availability { Availability::Available }

    /// The user's switch, read from where it lives today (section 8).
    fn enabled(&self) -> bool;
    /// Change the switch. `NeedsSetup` = cannot be done in one click (telemetry needs a
    /// channel and writes USER.cfg): nothing changed, the UI opens `SetupTarget`.
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError>;

    /// Can it run now, its own conditions only (port free, channel picked, game version).
    /// Cheap, no I/O that can block; called on every reconcile pass.
    fn readiness(&self) -> Readiness;

    /// Start and return quickly; long work goes to the plugin's own threads or tasks.
    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError>;
    /// Stop and release everything. Must not fail; called at most once per start.
    fn stop(&self, why: StopReason);

    /// Providers only: whether anybody holds this plugin now (section 6).
    fn demand(&self, _held: bool) {}
    /// One line for the row while running ("Streaming", "Idle: nothing needs the stream").
    fn activity(&self) -> Option<String> { None }
}

pub enum Availability { Available, Unavailable(Unavailable) }
pub enum Unavailable { NotInThisBuild, StoreBuild, Platform }
pub enum SwitchOutcome { Done, NeedsSetup(SetupTarget) }
pub enum Readiness { Ready, Blocked(Reason) }
pub enum StopReason { SwitchedOff, ProviderPaused, Blocked, Failed, AppExit }

pub struct Reason {
    pub code: String,            // stable, snake_case: "pick_channel", "port_in_use"
    pub text: String,            // a full sentence part, shown as is
    pub fix: Option<SetupTarget> // where the user fixes it (a Settings anchor)
}
```

The context is the only thing a plugin gets from the host. It carries no raw handle and no
way to reach another plugin's object.

```rust
#[derive(Clone)]
pub struct PluginCtx { /* plugin id + a handle into the host */ }

impl PluginCtx {
    pub fn id(&self) -> &PluginId;
    /// Read signals: the broker checks the pattern and the sources against the manifest.
    pub fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied>;
    /// Fill signals: only families in `publish`. Shape of `Publisher` is v2-signals.md's.
    pub fn publisher(&self, family: &str) -> Result<Publisher, Denied>;
    /// State of a plugin named in `requires` or `optional`; anything else is `Denied`.
    pub fn dependency(&self, id: &str) -> Result<PluginState, Denied>;
    /// Tell the host something changed. Only queues; safe to call under the plugin's locks.
    pub fn report(&self, r: Report);
    /// A line for Activity. No values from signals in it.
    pub fn log(&self, level: LogLevel, line: &str);
}

pub enum Report {
    ReadinessChanged,            // host calls readiness() again
    ActivityChanged,
    Failed(String),              // a plugin thread died or gave up
}
```

Rules that keep the host safe from a plugin:

- The host never calls a plugin while holding a host lock, and `report` never calls back into
  the plugin. This is the same rule as bus delivery outside the provider's locks (umbrella
  3.6; the lock in question is the one `forward` holds, `app/src-tauri/src/telemetry.rs:1270`).
- Every call into a plugin runs under `catch_unwind` (the release profile is `panic =
  "unwind"`, `Cargo.toml:64-65`). A panic marks the plugin failed; the app carries on.
- A panic in a thread the plugin spawned is the plugin's to catch and turn into
  `Report::Failed`. The host cannot see it otherwise.

Not on `PluginCtx`: frame taps, the action handle and typed services. The API crate never
names `FrameTap` (v2-signals.md section 6). A built-in gets them in the app crate when it is
registered: `Host::frame_tap(id, class)` and `Host::action_port(id)` check the manifest
(`frames`, `press`) and the origin `BuiltIn`; a typed service trait
(`TelemetryBridgeServices`, v2-bridge-and-mcp-plugins.md) is passed to the constructor of the
plugin that uses it. Assumption, Open 14.

### 4. Registry and dependency graph

`Registry::register_builtin(plugin)` is the only way in during 2.0. It sets the origin
`BuiltIn` itself; a manifest cannot claim it. `Registry::seal()` then checks the whole set and
returns every problem, not the first:

| Error | When |
|---|---|
| `BadManifest(id, why)` | any rule in section 2 |
| `DuplicateId` | two plugins with one id |
| `UnknownId(id, dep)` | `requires` or `optional` names an id not registered |
| `Cycle(path)` | a cycle over `requires` and `optional` edges together |
| `TwoOwners(family, a, b)` | two `publish` lists overlap, wildcards expanded against the catalogue |
| `BuiltInOnly(id, key)` | `publish`, `frames` or `trusted` on a plugin whose origin is not `BuiltIn` |
| `KindRule(id, why)` | a `device` kind with `signals`; `holds` without `requires` |

A plugin that is `Unavailable` is still registered with its manifest, so its row and its
dependents' reasons exist in every build.

The app has one test, `plugins::compiled_in_manifests_are_valid`, that builds the registry
exactly as `run()` does and asserts `seal()` is clean. It runs in every flavour the gates
build (section 11). A broken graph fails the build, never a session. If `seal()` still fails
at run time, the host starts nothing and the Plugins section shows the error text; the rest
of the app works.

Order: start goes in topological order over `requires`; stop and app exit go in reverse.
`optional` edges never order a start.

### 5. States and lifecycle

A state is computed, never stored. Inputs: availability, the switch, the states of the
`requires` plugins, `readiness()`, and the result of the last start.

```rust
pub enum PluginState {
    Off,
    Waiting(WaitCause),
    Running,
    Failed { text: String },
    Unavailable(Unavailable),
}
pub enum WaitCause {
    /// A required plugin is not running. Its own reason comes along, never a bare "waiting".
    Provider { id: PluginId, name: String, state: ProviderState, reason: Option<Reason> },
    /// The plugin's own condition.
    Own(Reason),
}
pub enum ProviderState { Off, Waiting, Failed, Unavailable }
```

Evaluation order for one plugin, first match wins:

1. `availability()` is `Unavailable`, or a `requires` plugin is `Unavailable` -> `Unavailable`.
2. Switch off -> `Off`.
3. A `requires` plugin is not `Running` -> `Waiting(Provider{..})`, the first one in manifest
   order, with that provider's reason (its `Own` reason, or the reason it got from its own
   provider, or its failure text).
4. `readiness()` is `Blocked(r)` -> `Waiting(Own(r))`.
5. Last start failed, or the plugin reported `Failed`, and nothing changed since -> `Failed`.
6. Otherwise `Running` (the host calls `start` if it is not started).

| From | Event | To | Host does |
|---|---|---|---|
| `Off` | switch on, providers running, ready | `Running` | `start` |
| `Off` | switch on, a provider not running | `Waiting(Provider)` | nothing |
| `Off` | switch on, own condition unmet | `Waiting(Own)` | nothing |
| `Waiting` | cause cleared | `Running` | `start` |
| `Waiting` | cause changed | `Waiting` (new cause) | event to the UI |
| `Waiting` | switch off | `Off` | nothing |
| `Running` | switch off | `Off` | `stop(SwitchedOff)` |
| `Running` | a provider leaves `Running` | `Waiting(Provider)` | `stop(ProviderPaused)`; switch untouched |
| `Running` | `ReadinessChanged`, now blocked | `Waiting(Own)` | `stop(Blocked)` |
| `Running` | `start` error, panic, `Report::Failed` | `Failed` | `stop(Failed)`, audit entry |
| `Failed` | switch off | `Off` | nothing |
| `Failed` | "Try again", or a provider or readiness change | re-evaluated from step 1 | `start` if it lands on `Running` |
| any | app exit | (gone) | `stop(AppExit)` in reverse order |
| `Unavailable` | anything | `Unavailable` | nothing; the switch is disabled |

"Running" means the plugin can serve, not that the game is up. Live telemetry with the game
closed is `Running`; `game.running = false` is a signal value (v2-signals.md). "Pick a
channel", "game older than 5.0" and "port in use" are `Waiting(Own)` reasons.

One reconciler thread (`starorg-plugin-host`) owns all transitions. Commands and `report`
calls queue a pass; a pass re-evaluates every plugin in start order, then performs stops
(reverse order) and starts (forward order). `plugin_set_enabled` waits for its pass, so the
command returns settled states. This replaces the hand-written chain where
`telemetry_configure` and `telemetry_stop` call `telemetry_bridge_sync`
(`app/src-tauri/src/contract/telemetry.rs:1440`); how the bridge's part of that function
moves is v2-bridge-and-mcp-plugins.md's.

### 6. Pause, not disable; holds

**Pause.** Switching a provider off never touches a dependent's switch. The host stops the
running dependents first (reverse order), then calls the provider's `set_enabled(false)`.
For telemetry that is today's off path, which removes its line from `USER.cfg`
(`app/src-tauri/src/contract/real/telemetry.rs:422`), whoever waits on it. The dependents sit
in `Waiting(Provider{state: Off})` and start again, with no prompt, when the provider runs.

**Holds.** A hold answers one question for a provider: does anyone need my stream with no
screen open? The host keeps, per provider, a set of holder names; the provider is held while
the set is not empty.

| Holder | Name in the set | Present while |
|---|---|---|
| A plugin with `holds = true` | its plugin id | that plugin is `Running` (not `Waiting`, not `Off`), for each id in its `requires` |
| The binding engine (P3) | `host:bindings` | at least one active output binding reads the provider |
| First-party screens | none in the host set | they keep their own hold inside the telemetry plugin |

- The host calls `demand(held)` on the provider when the set goes empty or non-empty, outside
  its locks.
- A hold never starts a provider that is `Off` or `Waiting`, and never changes a switch.
- A hold carries no channel. The telemetry plugin picks the channel itself, as
  `background_target` does today (`app/src-tauri/src/telemetry.rs:990`).
- P2 effect: `want = st.settings.enabled && prefs.enabled`
  (`app/src-tauri/src/contract/telemetry.rs:1456`) becomes "telemetry is `Running` and held".
  A bridge with a refused port is `Waiting(Own)`, holds nothing, and no background stream
  runs for it, as today (`:1457-1459`).
- The Live telemetry screen and the display window keep `ScreenHolds`
  (`app/src-tauri/src/contract/telemetry.rs:1686`): a screen picks its channel, a background
  holder does not. The telemetry plugin streams while either kind holds.
- The relay is a built-in plugin since 2026-12-23 and holds nothing: it shares while something
  else streams. The LAN view is not a plugin in 2.0 and holds nothing.

### 7. Capability broker

A grant is `(plugin id, capability, scope, origin)`. Origin is `Implicit` or `User`.

- **Built-ins: implicit.** While a built-in's switch is on, every capability in its manifest
  is granted. Nothing is stored, nothing is asked. Switch off: no grants.
- **1.x users arrive granted.** The switch is the same `config.toml` key as in 1.x (section
  8), so a user who had the bridge on has the bridge on and granted after the update, with no
  migration step and no prompt. A test loads a 1.x config and asserts exactly that.
- **`User` grants** are for plugins that are not compiled in. No code path creates one in
  2.0; the type exists so P5 adds storage and a prompt, not a new model.

What the broker enforces in P2, built-ins included:

| Call | Check | On refusal |
|---|---|---|
| `subscribe(pattern)` | pattern inside the manifest's `signals`; inside what the owning provider lists in `publish`; `identity.*` only by exact listed id; values from sources not in `signal_sources` are dropped before delivery | `Denied`, audit entry |
| `publisher(family)` | family in the manifest's `publish` | `Denied`, audit entry |
| frame classes | class in `frames`, origin `BuiltIn` (v2-telemetry-plugin.md) | `Denied`, audit entry |
| `dependency(id)` | id in `requires` or `optional` | `Denied` |
| `ActionService` | `press` in `trusted`, origin `BuiltIn`; the origin of a press is built by the host (v2-telemetry-plugin.md) | refused, audit entry |
| registration | `publish`, `frames`, `trusted` need origin `BuiltIn` | `seal()` error |

**`ActionService`.** `Press` and its `Origin` live in this crate, with private fields, no
public constructor, no `Deserialize` and no `Default` (threat model R25). The host builds the
origin and reads the triggers switch for every press; a consumer can pass neither in. A
built-in with `press` gets an `ActionPort` whose origin is fixed to its own plugin id. Every
press is one audit entry (R28). The shape and the gate behind it are v2-telemetry-plugin.md
section 6; the task is H15.

A dependent never reads more than its provider may publish: the effective set is the
dependent's `signals`, cut by the provider's `publish`, cut by the catalogue. A dependency
does not add to it.

Not in P2: the HID broker (v2-devices-and-bindings.md), `net` checks and the louder prompt for
`identity.*` with `net` (P5, v2-threat-model.md). The manifest keys are parsed now so those
phases add checks, not fields.

**Audit list.** A ring of the newest 500 entries in memory, per app run:

```rust
pub struct AuditEntry {
    pub at: String,              // UTC, seconds
    pub plugin: PluginId,
    pub kind: AuditKind,         // Granted, Revoked, Denied, Started, Stopped, Failed, Press
    pub what: String,            // capability or family id, action name for Press
    pub count: u32,              // equal entries in a row are merged
}
```

It holds ids and counts, never a signal value, a frame, a token or a path. The Plugins
section shows it; the diagnostics report (`app/src-tauri/src/contract/real/diag.rs:637`) adds
plugin states and per-plugin counts by kind.

### 8. Existing config keys become switches (no key moves)

The host reads and writes no config itself. Each built-in's `enabled()` and `set_enabled()`
go to the place the switch lives today, through the code that owns it today.

| Plugin | Switch | Where | `set_enabled(true)` | `set_enabled(false)` |
|---|---|---|---|---|
| `tools.starorg.telemetry` | `[experimental] telemetry` | `crates/starorg-core/src/telemetry.rs:50-51` | `NeedsSetup` (Live telemetry section): needs a channel, writes `USER.cfg` | today's off path: line removed from `USER.cfg`, then the key |
| `tools.starorg.bridge` | `[bridge] enabled` | `crates/starorg-core/src/config.rs:594-607` | saved; state follows from telemetry and the port | saved |
| `tools.starorg.mcp` | none: memory only, off at every start | `app/src-tauri/src/mcp.rs:3-8` | starts the server, new token | stops it |

- Sub-switches are not plugin switches and stay with their sections: `telemetry_port`,
  `telemetry_triggers`, `telemetry_record`, the Game.log family, the alert keys; `[bridge]
  port`, `allow_triggers`, `approved`.
- Keys keep their "default is no key" rule (`set_bridge_prefs`,
  `crates/starorg-core/src/config.rs:665-696`). P2 adds no key and no table.
- The existing commands stay and stay valid: `telemetry_configure`, the bridge save,
  `set_mcp_enabled` (`app/src-tauri/src/contract/mod.rs:282-284`). They and
  `plugin_set_enabled` end in the same switch code and the same reconcile pass, so the old
  sections and the new list cannot disagree.
- Downgrade: a 1.x build that reads a 2.0 `config.toml` sees the same switches in the same
  places. Nothing to migrate back.

### 9. Contract

A new half, `PluginBackend`, in `app/src-tauri/src/contract/plugins.rs`, added to the
`Backend` bundle (`app/src-tauri/src/contract/mod.rs:61-70`), following the relay half
(`relay_commands!` and `RELAY_COMMAND_NAMES`, `contract/relay.rs:428`, `:457`).

| Command | Request | Answer |
|---|---|---|
| `plugins_list` | none | `PluginList` |
| `plugin_set_enabled` | `{ id, enabled, confirm }` | `PluginSetResult` |
| `plugin_retry` | `{ id }` | `PluginList` |
| `plugins_audit` | none | `PluginAudit { entries }` |

**(12-29)** Twelve more for sandboxed plugins (`contract/plugin_packages.rs`,
[plugin sandbox spec](plugin-sandbox.md) 22.5 and 22.6): `plugin_review_index`,
`plugin_review_file`, `plugin_review_cancel`, `plugin_install`, `plugin_set_log`,
`plugin_set_data_limit`, `plugin_delete_data`, `plugin_start_empty`, `plugin_uninstall`,
`plugins_remove_all`, `plugins_kept_data`, `plugin_delete_kept`. No shipped build has such a
plugin: there each answers "not available in this version of the app", and
`PluginInfo.package` and `PluginList.packages` are absent. A thirteenth of the same kind,
`plugins_repair_stop_list` (12-29, no request, answers `PluginList`), repairs a damaged stop list
(plugin sandbox spec, section 14).

Event `plugins` (`PLUGINS_EVENT`): the whole `PluginList` after every pass that changed a
state, an activity line or a hold. The list is small; no partial updates.

```rust
pub struct PluginList { pub api: String, pub error: Option<String>, pub plugins: Vec<PluginInfo> }

pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub kinds: Vec<String>,
    pub experimental: bool,
    pub session_only: bool,
    pub enabled: bool,                 // the switch, whatever the state
    pub state: PluginStateInfo,        // tagged: { "state": "waiting", "cause": { .. } }
    pub activity: Option<String>,
    pub requires: Vec<PluginRef>,      // id + name
    pub optional: Vec<PluginRef>,
    pub used_by: Vec<PluginRef>,       // plugins that require this one
    pub held_by: Vec<String>,          // holder names, providers only
    pub grants: Vec<GrantInfo>,        // capability, scope, origin, in_use
    pub setup: Option<String>,         // Settings anchor of its own section
}

pub struct PluginSetResult {
    pub outcome: String,               // "done" | "needs_confirm" | "needs_setup" | "refused"
    pub pauses: Vec<PluginRef>,        // needs_confirm: running or waiting dependents, switch on
    pub setup: Option<String>,         // needs_setup: where to go
    pub message: Option<String>,       // refused: why
    pub list: PluginList,
}
```

- Switching a provider off with `confirm: false` while dependents are on changes nothing and
  answers `needs_confirm` with `pauses`. The UI shows the confirm and calls again with
  `confirm: true`. The list is computed in the host, so a dependent turned on in between is
  not missed.
- Registration, three hand-kept places: `contract_handler!` (`contract/mod.rs:481`),
  `COMMAND_NAMES` (`contract/mod.rs:711`) and `COMMANDS` in
  `app/src/lib/contract/client.ts:148`. TS types in a new `app/src/lib/contract/plugins.ts`.
- **Real backend** (`contract/real/plugins.rs`): owns one `Host`, built in `RealBackend` with
  the other hosts, sealed before `setup`; the event sink is set in `setup` like the relay's.
- **Mock backend** (`contract/mock_plugins.rs`): runs the real `starorg-plugin-host` over
  scripted plugins, so the samples come from the real state logic. The script covers every
  state: the three built-in ids (telemetry `waiting` with reason "pick a channel", bridge
  `waiting` on telemetry, MCP `off`), `com.example.overlay` `failed`, `com.example.lights`
  `unavailable`, and one `running` pair. All values synthetic.
- Samples: `tests.rs::samples()` (`contract/tests.rs:74`) gains the four commands;
  `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app` regenerates
  `samples.gen.json`; `samples.check.ts` type-checks it.
- App exit (`app/src-tauri/src/lib.rs:267-276`): `relay_host().shutdown()` stays by hand and
  runs before `host.shutdown()`, which stops plugins in reverse order (MCP, bridge,
  telemetry) and replaces the three hand-written lines. Today the MCP switch-off comes
  before the relay's shutdown; the two do not depend on each other.

### 9a. Options (2.1)

A plugin's own extra switches under its main switch. An option is a `bool` field of the
manifest's `[settings]` table: `label`, optional `help`, `default`. Nothing new in the manifest.

- **Kept by the app**, not by the host or the plugin: `[plugins."<id>"]` in `config.toml`, one
  boolean per key (`starorg_core::config::{plugin_options, set_plugin_options}`), written under
  the backend's config lock. The host takes a store (`starorg_plugin_host::OptionStore`,
  `HostOptions::options`); without one every option reads as its default and none can change.
  A key with no saved value reads as the manifest's `default`. A 1.x build keeps the table.
- **Read** by the plugin through `PluginCtx::option(key)` (false for a key it does not
  declare), by the app through `Host::option(id, key)`, by the UI through `PluginInfo.options`
  (`key`, `label`, `help`, `on`, in key order).
- **Changed** by `plugin_set_option { id, key, on } -> PluginList` (`Host::set_option`): an
  unknown plugin, a key that is not a `bool` field, or a host with no store is refused
  (`invalid`). A change never starts or stops the plugin; the pass after it sends the list.
- **Shown** on the plugin's own Settings page while it is on: a section "Options", open, one
  switch row each (`PluginOptions.svelte`, anchor `<plugin anchor>-<key>`). An option may ask a
  question before it turns on (`optionQuestion` in `lib/plugins.ts`, a memory warning); its row
  reads on while the question is open.
- **Choices** (2.2): an `enum` field is a row too, with a select of its `options`. Kept as text in the
  same table (`plugin_choices`, `set_plugin_choice`; `OptionStore::{get_choice, set_choice}`); a saved
  value the manifest no longer lists reads as the `default`. Read by `PluginCtx::choice(key)` and
  `Host::choice(id, key)`; in `PluginInfo.options` it has `choices` and `value` (`on` false); changed by
  `plugin_set_option { id, key, on, value }` (`Host::set_choice`; a value not in `options` is refused).
  First user: Navigation's "Stop guiding when this close".

### 10. Plugins section in Settings

A new card, `PluginsSection.svelte`, in Settings -> Advanced, above the Experimental card
(`app/src/components/settings/McpCard.svelte:76`). The existing sections (`TelemetrySection`,
`BridgeSection`) stay where they are in 2.0: they are each plugin's setup form. A row links to
its section; it does not copy it. Since 2.0 the card sits in Add-ons, and the MCP server has
no section of its own: its row holds the connection details (`McpPluginRow.svelte`), as the
relay's holds its controls.

Since 2.0's Settings tree every plugin has its own page under Plugins and the list is short and
nested; see [settings-tree](settings-tree.md), "Built so far". What follows is the first version.

Since 2.2 the list (and the rail under it) has two groups, **StarOrg** and **Other services and
makers**, each with its own "n of m plugins on". The group is data: `[plugin] party = "first" |
"third"` in the manifest (optional, rule `Party`), served as `PluginInfo.party`. The host decides:
a built-in is what its manifest says (first when silent), anything not built in is third party
whatever it claims (`PluginOrigin::party`). Built-ins: Virpil LEDs and Dumper's Repo are third
party, the rest first.

One row per plugin, in start order:

| Part | Content |
|---|---|
| Name, badge | `name`; "Experimental" when set |
| Description | one line from the manifest |
| State | text chip, never colour alone (table below) |
| Switch | the plugin's switch; disabled only when unavailable |
| Needs | "Needs: Live telemetry" (from `requires`) |
| Used by | "Used by: Telemetry bridge" (from `used_by`) |
| Settings | link to the plugin's own section |
| Details (closed by default) | id, tier ("Built-in" in 2.0), version, what it may do (grants in plain words), "Keeps Live telemetry running with its screen closed" when it holds |

| State | Chip | Line under it |
|---|---|---|
| off | Off | none |
| running | On | the activity line, if any |
| waiting, provider | Waiting | "Waiting for Live telemetry: pick a channel." with the link "Open Live telemetry settings" |
| waiting, provider off | Waiting | "Waiting for Live telemetry, which is off." |
| waiting, own | Waiting | the reason: "Port 8765 is in use." with the link to its section |
| failed | Stopped | "Stopped after an error: <text>" with the button "Try again" |
| unavailable | Not in this version | "This build does not include it." Store build: "Not in the Microsoft Store version." |

Session-only plugins add: "Off again at every start of the app."

Confirm when a provider with dependents is switched off:

> **Turn off Live telemetry?**
> This also pauses: Telemetry bridge.
> Paused plugins keep their switches and start again when Live telemetry is back on.
> The telemetry line is removed from USER.cfg.
> [Turn off] [Cancel]

The last sentence comes from the provider (a `note` on its row data), not from the host; only
telemetry has one. With no dependents on, there is no confirm.

Switching on a dependent whose provider is off saves the dependent's switch (state: waiting),
then shows:

> **Telemetry bridge needs Live telemetry**
> Live telemetry is off. Setting it up takes a game channel and adds one line to that
> channel's USER.cfg.
> [Open Live telemetry setup] [Not now]

Other rules: the switch has `aria-describedby` on its state line (the pattern the relay
section uses for its field hints, `app/src/components/telemetry/RelayPanel.svelte:207`); a
state change moves no focus;
the audit list is a plain table (time, plugin, what happened, count) behind "Show activity".
If `PluginList.error` is set, the card shows that text and no rows.

### 11. CI and release edits, per new crate

Each of the two crates lands with these in the same PR:

| File | Edit |
|---|---|
| `Cargo.toml:5` | add the crate to `members`; add it to `[workspace.dependencies]` with the "desktop app only, never the CLI or the MCP server" comment used for the bridge (`:25-26`) |
| crate `Cargo.toml` | `[lints] workspace = true`; `publish.workspace = true`; version from the workspace |
| `.github/workflows/ci.yml:113` | add the crate name to the `bad=` pattern of `cli-deps` (`starorg-plugin-api`, `starorg-plugin-host`; `starorg-signals` arrives with P1) |
| `crates/starorg-cli/tests/no_http.rs:11-24` | add the name to `FORBIDDEN`. The walker reads `crates/<name>/Cargo.toml` (`:33-36`), which is why plugin crates live under `crates/` |
| `release-please-config.json` | one `Cargo.lock` entry per crate in `extra-files`; the step at `ci.yml:162` fails without it |
| `AGENTS.md` | a row in the Layout table with the "CLI and MCP crates must never depend on it" sentence |

One more CI edit, once, with the graph test: the Store line (`ci.yml:88`) runs
`cargo test --locked --features store --lib update`, which would skip the plugin tests. It
becomes `cargo test --locked --features store --lib -- update plugins`, and the same line in
AGENTS.md's gates changes with it.

One more test, once, with H1 (threat model T16): it walks `crates/*/Cargo.toml` and fails on
a crate without `[lints] workspace = true`. The count of `allow(unsafe_code)` in the app
crate (two) is pinned by v2-telemetry-plugin.md LT6.

No new third-party dependency, so `deny.toml` and `THIRD_PARTY_NOTICES.md` do not change;
`scripts/gen-notices.sh --check` confirms.

### 12. Store flavour and cargo features

- The host and the API crate have no cargo features. They build the same in every flavour.
- A plugin behind a cargo feature keeps its manifest and a small stand-in compiled in every
  build; the stand-in answers `Unavailable(NotInThisBuild)` (or `StoreBuild`, `Platform`) and
  never starts. This is the generic form of `RELAY_AVAILABLE`
  (`app/src-tauri/src/relay.rs:62`) and `LAN_AVAILABLE` (`app/src-tauri/src/lan.rs:66`).
- A dependent of an unavailable plugin is unavailable too, with the provider named.
- In P2 no shipped plugin is unavailable: the Store flavour (`store = ["dep:windows"]`,
  `app/src-tauri/Cargo.toml`) differs only in updates, and telemetry, the bridge and MCP are
  in both. The state is exercised by scripted plugins in tests and the mock. The first real
  user is Virpil (P3, feature-gated; Store HID access is unknown, v2-virpil-leds.md).
- The Store package redirects the app folders (`docs/windows.md:17`). The host writes no file
  in P2, so nothing changes there.

## Tasks

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| H1 | S | P1 (`starorg-signals`) | Empty `starorg-plugin-api` crate with the six edits of section 11; the crate-lint test | `cli-deps` job, `no_http` test and the release-please step pass; the lint test fails on a crate made without the workspace lints (tried once, not committed) |
| H2 | M | H1 | Manifest types, strict parser, every rule of section 2 | unit tests: one good fixture per kind, one bad fixture per rule, error names the key |
| H3 | S | H2 | State, reason, availability and report types; `Plugin` trait; `PluginCtx` as a trait-backed handle | compiles with a scripted test plugin; doc test of a minimal plugin |
| H4 | S | H1 | Empty `starorg-plugin-host` crate with the six edits | same three checks as H1 |
| H5 | M | H3, H4 | Registry, `seal()`, all graph errors, start order | unit tests: cycle, unknown id, duplicate, two owners, built-in-only key, order of a 4-node graph |
| H6 | L | H5 | Reconciler thread, state evaluation, transition table, `catch_unwind`, reasons passed through | table-driven tests over scripted plugins, one case per row of section 5; a panicking plugin leaves the others running |
| H7 | M | H6 | Hold sets and `demand` | tests: holder waiting holds nothing; two holders, one leaves; hold never starts an off provider |
| H8 | M | H6 | Broker checks of section 7, implicit grants, audit ring | tests: each refusal row; source filter; grants empty when off; ring merges and caps at 500 |
| H9 | M | H6 | Contract half, types, four commands, event, mock over scripted plugins, TS types and mock, samples | `samples_match_the_committed_file`, command-name tests, `npm run check` |
| H10 | M | H9 | Real backend: `Host` in `RealBackend`, sink in `setup`, `host.shutdown()` at exit, with no plugin registered yet | app tests; the list is empty and the card is hidden when empty |
| H11 | S | H10, sibling specs' trait impls | Register telemetry, bridge and MCP; `compiled_in_manifests_are_valid`; Store test filter edit | the test in default and `--features store` runs; 1.x config test (section 7) |
| H12 | M | H9 | `PluginsSection.svelte`, both confirms, audit table | Node unit tests for the state-to-text map and the confirm text; `npm run build`; manual pass on the mock backend |
| H13 | S | H8, H10 | Plugin states and audit counts in the diagnostics report | golden of the report section from the mock |
| H14 | S | H11, H12 | Docs (below) and release notes | review; links resolve; frontmatter script run |
| H15 | M | H8 | `ActionService` in the host crate: `Press` and `Origin` (private fields), `ActionPort` per plugin, `ActionProvider` registration, the triggers switch read per press, one audit entry per press. Needed by LT6 (v2-telemetry-plugin.md) and B7 (v2-bridge-and-mcp-plugins.md) | `compile_fail` doc test: `Press` cannot be built outside the crate; a press with the switch off is refused before the provider is called; audit entry test |
| H16 | S | H8 | P3, not P2: the per-plugin key-value store behind `storage` (a capped file per plugin id under the app's data folder). First user: V7 in v2-virpil-leds.md. See Open 15 | tests: cap enforced; one plugin cannot read another's keys; removed with the plugin |

H1 to H8 change no behaviour and can merge one at a time. H9 and H10 add commands nobody
calls yet. H11 is the step that puts the three features under the host and needs the sibling
specs' work done.

### Built so far

H1 to H8 are built in `crates/starorg-plugin-api` and `crates/starorg-plugin-host`. Nothing
registers a plugin and nothing in the app links either crate yet, so behaviour is unchanged.
Both crates have the six edits of section 11; the crate-lint test (T16) is
`crates/starorg-plugin-api/tests/workspace_lints.rs`. The Store test filter edit waits for H11,
as section 11 says. The code differs from the sketches above in these points.

Crates

- No `serde` in either crate: nothing is serialized before H9, whose contract types live in
  the app. The API crate takes `starorg-signals`, `toml` and `thiserror`; the host takes the
  API crate and `starorg-signals`, plus `serde_json` (already in the workspace) as a
  dev-dependency for frame bodies in tests. No new third-party crate.

Manifest (H2)

- `description` is required, as section 2 shows it. The sibling specs' manifest sketches
  leave it out; H11's `plugin.toml` files must add it.
- Every error carries the dotted key (`capabilities.net`, `settings.port.default`) and a
  `Rule`. The parser stops at the first problem in one manifest; `seal()` still lists every
  manifest's problem.
- Stricter than the table, where it said nothing: an id label does not start or end with `-`;
  `version` and `min_app` take no leading zeros and no suffix; `name` and `description` are
  one line with no leading or trailing space; a value listed twice in any list is refused;
  `signal_sources = []` is refused (leave the key out for game only).
- `publish` takes whole families only (`control.*`). The bus gives one publisher per family,
  so `TwoOwners` compares families; `ship.fuel.*` is refused.
- `net` also refuses `localhost`, `*.localhost`, a name whose last label starts with a digit
  (`127.1` reads as an address), and anything with a port, scheme or path. The address-class
  check after resolution stays P5's.
- `storage` takes `B`, `KiB` or `MiB`; zero is refused; there is no upper bound yet (H16).
- `hid` entries take exactly `vendor`, `usage_page` and a non-empty `feature_reports`.
- `[settings]`: a field name is snake_case, at most 32 characters; `label` is required (one
  line, at most 40), `help` one line; `default` is required; `min` and `max` are for `int`
  and `port` only, `options` for `enum` only.
- `keyring` (Open 14) is not added: it is refused like any unknown `trusted` name.
- `holds` without `requires` and `device` with `signals` are refused by the parser; `seal()`
  reports those two as `KindRule` and every other parse error as `BadManifest`.

Trait and types (H3)

- `Unavailable` has a fourth variant, `Provider(PluginRef)`, set by the host on a dependent
  of an unavailable plugin, so the row can name the provider (section 12).
- `PluginCtx` wraps an `Arc<dyn CtxBackend>`; `PluginCtx::new` is public because the host is
  another crate. A context made elsewhere reaches only the backend it was made with.
- `ctx.publisher` takes `"control"` or `"control.*"`.

Registry (H5)

- `Registry::for_app(version)` also refuses a manifest whose `min_app` is newer
  (`BadManifest`); `Registry::new()` skips that check.
- `PluginOrigin::Loaded` exists for the built-in-only rules; only a crate-internal
  `register` (used by tests) makes one. A loaded plugin with a `tools.starorg.` or `com.voidput.` id
  is refused (R10). A host moves plugin storage saved under a `com.voidput.` id to its
  `tools.starorg.` name when it starts (`storage::migrate_legacy_ids`). `PluginOrigin::tier()` gives the R12 text.
- A cycle is reported once per cycle, as a path that repeats its first id.

Host (H6, H7)

- Extra calls beyond section 5: `Host::refresh()` runs a pass and waits (a plugin that is not
  running has no context to report through, so the app's own commands that change its
  conditions call this); `sync()` waits for queued reports; `set_hold(provider,
  "host:<name>", on)` is the binding engine's hold; `set_sink` takes the `plugins` event;
  `from_registry` and `refused` give a host that runs nothing and carries the `seal()` text.
  `Host::new` returns after the first pass. A command sent from the host thread itself (a
  sink calling back) is refused instead of waiting on itself.
- "Nothing changed since" (step 5) is read as: the failure is forgotten when the evaluation
  reaches the switch being off, a required plugin not running, or the plugin's own readiness
  being blocked. A `ReadinessChanged` report with readiness unchanged does not retry (Open 9:
  no retry by themselves).
- A failed or panicking `start` is followed by one `stop(Failed)`, so a half-started plugin
  can release what it took.
- A panic's own message is never shown; the row reads "the plugin stopped on an internal
  error".
- The switch is read before availability, so an unavailable row still shows it; it decides
  nothing before step 2.
- Session-only: at host start, a session-only plugin that reports its switch on is switched
  off once.
- `demand` is told only to a started provider: after its start if it is held, then on every
  change; a stop resets it without a call.
- The pause confirm lists dependents through any number of `requires` hops.

Broker and audit (H8)

- `subscribe` refuses a signal whose family no registered plugin lists in `publish`. Until
  H11 registers telemetry (which publishes every family), that is every signal.
- A grant is in force while the switch is on and the plugin is not unavailable, waiting
  included. `in_use` means the plugin is running; subscriptions are not counted one by one.
- `Host::frame_tap(id, class)` returns a `FrameReader` fixed to that class. It can be taken
  at registration and reads nothing while the plugin is not started.
- An audit entry names ids, capability names and counts. A pattern that is not a signal
  pattern is recorded as `<not a signal pattern>`; a failure is recorded by where it came
  from (`start`, `panic`, `report`), its text stays in the row. Merged entries keep the
  newest time.
- `PluginCtx::log` lines go to a 200-line ring (`Host::log_lines`), control characters
  removed, at most 200 characters each. Where Activity shows them is H9's.
- Not built here, as planned: `setup` and the provider's confirm `note` of the row data (H9),
  `ActionService` (H15), storage (H16).

Action service (H15), `crates/starorg-plugin-host/src/actions.rs`

- `ActionProvider` has two associated types, `Actions` and `Outcome` (`Outcome: PressOutcome`,
  which gives the audit word). The sketch names `TelemetryActions` and
  `TelemetryTriggerResult`, which live in the app crate; the host knows no game, so the
  provider brings its own answer types. The service is generic over the provider.
- `Origin` is a struct with a private inner enum and read-only accessors (`kind()`,
  `window()`, `plugin()`); `OriginKind` is `Ui` or `ApiClient`. `Press` has private fields,
  no `Clone`, `Default` or `Deserialize`. Two `compile_fail` doc tests pin that neither can be
  built outside the crate. `DeviceInput` waits for P4.
- Built by `Host::action_service::<P>(provider_id, triggers)`. `triggers` is the function the
  app passes once, at build time, that reads the saved switches; it is called for every press
  and every list, and a reader that panics reads as off. The provider plugin must be a
  built-in. The provider registers itself with `set_provider(Some(..))` while it runs.
- The port is `ActionService::port(id)`, not `Host::action_port(id)`: the port's type follows
  the provider's. It needs origin `BuiltIn` and `press` in `trusted`; a refusal is audited as
  `Denied` `trusted:press`.
- Order for a press: the presser is running (ports only) -> the switch is on -> a provider is
  registered and its plugin is running -> the provider is called with no host lock held,
  under `catch_unwind`. A refusal before the provider returns `PressError` (`NotRunning`,
  `TriggersOff`, `NoProvider`); nothing is queued. A provider panic is `Unknown` and is never
  retried. A press the host lets through always has `armed() == true`.
- One audit entry per press, kind `Press`: the plugin is the presser for an `ApiClient` press
  and the provider for a `Ui` press; `what` is `<ui|api> <action> <outcome>`. An action name
  that is not lower-case snake case (at most 64 bytes) is recorded as `<not an action name>`;
  an outcome word that is not snake case as `other`. The window label is not recorded.
- The game-source check (R32) and the gate's own checks stay in the provider, as section 6 of
  v2-telemetry-plugin.md says.

Plugin storage (H16), `crates/starorg-plugin-host/src/storage.rs`

- A plugin reaches its space with `PluginCtx::storage()`, which returns
  `starorg_plugin_api::Storage`. `CtxBackend` gained `storage()` with a default that refuses,
  so other backends compile unchanged. A manifest with no `storage` is `Denied` and audited.
- Values are one line of text (no control character); keys are 1 to 64 bytes of `a-z`, `0-9`,
  `.`, `_`, `-`, `:`. The space is chosen from the plugin's id, never from a name it passes.
- One file per plugin, `<storage dir>/<plugin id>.kv`: a header line, then `key=value` lines,
  sorted, written atomically. The cap is the file's size in bytes. A change that would make
  the file larger than the cap is refused (`Full`); one that makes it smaller always goes
  through. A file that does not read in this form is never overwritten: every call fails.
- The folder comes from the app: `Host::with_options(.., HostOptions { storage_dir, .. })`.
  With none, every storage call is refused. The host's own state stays in memory.
- A handle belongs to one start: after `stop` it answers `NotRunning`.
- "Removed with the plugin": `Host::remove_storage(id)` deletes the file and is refused while
  the plugin is started. Built-ins have no uninstall in 2.0; the P5 uninstall calls it.

Contract, real backend and registration (H9, H10, H11), app crate

- `Plugin` gained `setup()` and `pause_note()` (defaults `None`), read once at host start into
  `PluginStatus.setup` and `.note` (control characters removed from the note). That is where
  the row's `setup` anchor and the confirm `note` come from.
- The contract half is `contract/plugins.rs` with the types of section 9 plus `tier` on a row
  (R12) and `PluginStateInfo` tagged `{"state": ..}`, a waiting cause tagged `{"kind":
  "provider"|"own"}`, `unavailable` with `why` and the provider. `plugin_retry` takes `{ id }`.
  `PluginBackend` has default methods over `plugins_host()` and `plugins_attach()`.
  `plugins_list` runs a host pass first (`Host::refresh`), so a condition that changed with no
  command is read again.
- `plugin_set_enabled` is the one command that is not plain: after `done` it emits the
  `telemetry-status` event with `from: "plugins"`, so Live telemetry's own section re-reads.
- `crate::plugins::PluginRuntime` (`app/src-tauri/src/plugins/`) holds the host and a
  `BackendLink` (`OnceLock<Weak<dyn Backend>>`). Built in `RealBackend::new` on the telemetry
  host's signal bus; the app sets the link once the backend is shared (`plugins_attach` in
  `lib.rs`). Until then every built-in reads as off and does nothing, so the many test backends
  run no plugin. The sink (`plugins` event) is set in `setup`.
- The telemetry relay (`tools.starorg.relay`, 2026-12-23): a sink over `RelayHost`, last in the
  registry. Its switch is its own key, `[relay] plugin`, and is not Start sharing (owner,
  2026-12-24): a plugin that is off is gone from the window but for one line and a link; details in [telemetry-relay.md](telemetry-relay.md#as-a-plugin-built-2026-12-23). It
  added `Host::nudger()`: a queued pass other code may ask for while it holds its own locks.
- Exit: the relay's shutdown, then `host.shutdown()`. The three hand-written lines (MCP off,
  `telemetry_shutdown`, `telemetry_stop`) stay after it as no-ops for what the host stopped:
  the built-ins do not own the stream or the bridge server yet (LT7, LT9, B9), and a plugin the
  host never started (a waiting telemetry) gets no `stop`.
- The mock (`contract/mock_plugins.rs`) runs the real host over `MockPlugin`s with a fixed
  clock (audit times stable in the samples); the built-ins use their real manifests.
  `MockBackend::with_builtin_plugins()` swaps in the real built-ins for tests. TS mirror
  `plugins.ts`, `mock-plugins.ts` (`&plugins=none|error|packages`), `Transport.onPlugins`.
- **The built-ins are wrappers, not owners (H11).** LT5 to LT9 and B3 to B10 are not built, so:
  - `tools.starorg.telemetry`: `enabled()` is `[experimental] telemetry`; `set_enabled(true)`
    answers `NeedsSetup("telemetry")`; `set_enabled(false)` calls `telemetry_configure` with the
    switch off for the channel carrying the line (Settings' own off path: `USER.cfg` lines
    removed, the relay told). `readiness()` is `readiness_of` over `TelemetryStatus`, the link
    status and the port notice (codes `pick_channel`, `game_too_old`, `no_schema`, `passphrase`,
    `port_question`; texts from v2-telemetry-plugin.md section 3). `start`, `stop` and
    `demand` change nothing: the stream still follows `telemetry_bridge_sync` and the screens'
    holds. Activity: "Streaming" or "Idle: nothing is using the stream".
  - `tools.starorg.bridge`: `enabled()` is `[bridge] enabled`; `set_enabled` saves it through
    `telemetry_bridge_save` and runs `telemetry_bridge_sync`, as Settings does. A hand-edited
    bad port is `waiting` (`port_not_usable`), a taken port `waiting` (`port_in_use`), another
    failed start `failed` (from `start`, or reported from `activity()` when found later).
    The server itself still follows the sync, so with telemetry `waiting` for a passphrase
    the row reads waiting while the server may listen (the card shows listening).
  - `tools.starorg.mcp`: the switch is a new memory-only flag in `McpHost` (`McpHost::switch`,
    `Backend::mcp_switch`), set by `enable` and cleared by `disable`, so both entrances read
    one switch; `McpStatus` is unchanged. A failed start leaves the switch on and the row
    `failed`; Settings' card shows its switch off with "Not started: ..." (its switch follows
    `running`, as in 1.x). `start` reports a fresh attempt's result and only retries when no
    attempt happened since (that is "Try again"). `stop(AppExit)` switches it off.
  - The old paths run a host pass: `set_mcp_enabled` and every `telemetry_bridge_sync` (which
    `telemetry_configure` and `telemetry_bridge_configure` end in) call `Host::refresh`
    through `TelemetryBackend::telemetry_plugins_changed`; on the host's own thread that is a
    no-op.
  - Every pass reads `telemetry_status()` (the real backend reads the channels' `USER.cfg`
    files). Passes run on commands, reports and these refreshes only, never on a timer.
- `compiled_in_manifests_are_valid`, the manifest pins (B8, LT5) and the readiness table are in
  `plugins::tests`; the Store line in `ci.yml` and AGENTS.md is now
  `cargo test --locked --features store --lib -- update plugins`. The 1.x config test, the
  old/new paths tests and the LT8 `USER.cfg` test are in `tests/real_plugins.rs` and
  `contract/tests_plugins.rs`.

Plugins card (H12)

- `PluginsSection.svelte` sits in Settings -> Advanced above the Experimental (MCP) card; a rail
  child `plugins` and a search entry were added. Every string is in `lib/plugins.ts`. Settings
  links go through `revealSetting` with the category found from the anchor. The provider
  confirm opens the provider's own section; the pause confirm calls again with `confirm`.
  Dialogs are the app's `Dialog` (bits-ui locks the page scroll itself; there is no separate
  scroll-lock hook in this app). Not checked by hand in a window: only `npm run check`, the
  node tests and `npm run build`.

Diagnostics (H13)

- `plugins::diagnostics_section` adds `## Plugins` before "Recent log" in both backends' report:
  per plugin its id, switch, state name with only a reason code or the provider's id, and audit
  counts by kind. No failure, reason or activity text. Golden:
  `app/src-tauri/tests/fixtures/plugins/diagnostics-section.txt` (regenerated with
  `UPDATE_CONTRACT_SAMPLES=1`); `diagnostics_section_holds_no_player_data` feeds a handle, a
  path, a balance and a token through every plugin text.

Security fixes found in review

- Revocation (`fix(signals)`, `fix(plugin-host)`): every bus `Publisher` and `Subscription` has
  a token and a `Revoker`; the host keeps the revokers of each start and ends them after
  `stop`, so a handle a plugin kept reads and writes nothing, and its family claim is free for
  the next start. A handle issued while its start ends is refused.
- Audit list: refusals sit in a part of their own (100 of the 500) that cannot evict starts,
  grants or presses; equal entries merge across the list (not only in a row), moving to the
  newest place; one plugin holds at most 16 distinct refusals, the rest count in one
  `<more refused>` entry. `ctx.report` from an ended start is dropped at send and one plugin
  queues at most 64 reports (`REPORTS_QUEUED`).
- `ctx.dependency` reads the reconciler's states as each pass computes them (seeded `Off`), so
  a call inside the first `start` no longer indexes an empty list on the host thread.
- Storage: a manifest `storage` above 16 MiB (`MAX_STORAGE`, the read limit) is refused and a
  cap is clamped to it; the temp file is created new after removing a leftover (a planted link
  is never written through), synced, renamed, and the folder synced; `live()` is checked again
  under the plugin's lock.
- `audit_word` runs under `catch_unwind` (falls back to `other`); `HoldPort::set_hold` returns a
  `Result` and the engine's `held` follows only a hold the host took; log lines drop Unicode
  format characters and one plugin keeps at most 50 (`LOG_LINES_PER_PLUGIN`);
  `FrameReader::next` checks the start again after the wait.
- Ownership: `Host::frame_tap_for(ctx, class)`, `ActionService::port_for(ctx)` and
  `Host::add_driver_for(ctx, matches, make)` mint from the plugin's own context and bind to that
  start (`CtxBackend::as_any`, `PluginCtx::backend_any`: only the host's own type downcasts, so
  a context made elsewhere is refused whatever id it claims). A driver's owner and grants come
  from the manifest. `ActionService::provider_slot()` gives the provider a handle that can only
  register itself. `Host::set_devices(registry)`: the host removes a plugin's drivers whenever
  it stops, fails or panics. The id-named `frame_tap` and `port` remain for the app's own
  wiring; nothing in the app calls either yet. A Windows device name (`con`, `prn`, `aux`,
  `nul`, `com0`-`com9`, `lpt0`-`lpt9`) is refused as an id label.

Joystick slots (2026-12-24), the first built-in with no 1.x history

- `tools.starorg.joysticks` (`app/src-tauri/src/plugins/joysticks/`), kind `sink`, needs no other
  plugin. It runs nothing: its page asks, the backend reads two game files and answers. Trusted:
  `install`, `game-log`, `app-data`. Its switch is a new key, `[experimental] joystick_slots`.
- The pure part is `app/src-tauri/src/joysticks/`: `actionmaps.rs` (roxmltree, DOCTYPE refused, size
  and node caps), `gamelog.rs`, `order.rs` (states, the reasons for no swap, the swaps). Contract:
  `contract/joysticks.rs`, two commands, `joystick_slots` and `joystick_slots_save`.
- `pp_resortdevices joystick A B` moves binds, not sticks: saved controls files from before and
  after show the binds of two slots traded and the sticks in the slots `Game.log` gave them. So the
  swaps take the binds from the saved slots to the current ones. For a ring of three or more sticks
  the order of the lines matters.
- The saved order keeps a mark per bind, not only stick names. The names look the same before and
  after a swap, so without the marks the page would offer the same swap again and undo it.
- The saved order is in the app's channel folder and not in plugin storage: that is only open while
  a plugin runs, and it has no channels.
- Not proven without real sticks: when the game writes `actionmaps.xml` after the command, and that
  three or more lines in a row do what the simulation in `joysticks/tests.rs` says.

## Tests and gates

All AGENTS.md gates apply; the ones this work is most likely to trip:

- `cargo clippy --workspace --all-targets --locked -- -D warnings` and
  `cargo test --workspace --locked` for the two crates (both are workspace members).
- The app crate's clippy and tests, default and `--features store` (with the filter edit).
- `cargo deny --workspace check` (no new dependency expected).
- `cli-deps` and `crates/starorg-cli/tests/no_http.rs`.
- The release-please step (`ci.yml:162`).
- `npm run check`, `npm test`, `npm run build` in `app/`.
- Contract samples: regenerate and commit.

New tests, beyond the task table:

- **Config untouched.** Load a 1.x `config.toml` fixture (synthetic: telemetry and bridge on,
  unknown extra keys), build the host with the real switch adapters over a temp folder, run a
  pass, save: the file is byte-identical. Then switch the bridge off and on: only `[bridge]
  enabled` differs between the two saves.
- **Old and new paths agree.** `set_mcp_enabled(true)` then `plugins_list`: MCP row is on.
  `plugin_set_enabled(bridge, false)` then the bridge prefs read: off.
- **Provider reasons.** Provider off, provider waiting with an own reason, provider failed,
  provider unavailable: the dependent's cause carries the right text each time and is never
  empty.
- **Exit order.** Scripted plugins record `stop` calls: reverse start order, each once.
- **No value in the audit.** A property-style test feeds signal values through a denied and a
  granted subscribe and asserts no entry text contains them.

Golden files: the plugin rows in `samples.gen.json`, the diagnostics section (H13) and the
manifest fixtures. All come from the mock and from scripted plugins with synthetic ids and
texts. No golden is made from a real session, a real `config.toml` or a recording.

Nothing here needs a game install; no `#[ignore]` test is added.

## Docs to update when built

| Doc | Change |
|---|---|
| [user guide](../../user-guide.md) | new "Plugins" part under "Settings worth knowing": the list, the five states, what pausing means, that Live telemetry, the bridge and the MCP server are now rows with the same switches as before. Short cross-links from "Live telemetry" and "Telemetry bridge" |
| [privacy](../../privacy.md) | a "Plugins" section: built-in plugins are part of the app; a switch is the grant; what each `trusted` name means; the audit list holds ids and counts and stays in memory. The telemetry, bridge and MCP sections keep their text and gain one line each |
| [MCP](../../mcp.md), [telemetry bridge](../../telemetry-bridge.md) | one paragraph each: the switch also appears in the Plugins list; nothing else changed |
| [Linux](../../linux.md) | nothing in P2 |
| [Windows](../../windows.md) | Store notes: one line, the Store version has the same plugins as the direct download in 2.0.0-alpha |
| [CI](../../ci.md), [release](../../release.md) | `cli-deps` now also forbids the plugin crates; the two new `Cargo.lock` entries; the Store test filter |
| `AGENTS.md`, `app/README.md` | layout rows for the two crates; `contract/plugins.rs` and the mock |
| Release notes | 2.0.0-alpha: Plugins list; no setting moved, a 1.x `config.toml` works unchanged in both directions; no profile schema change in this phase; no `OUTPUT_VERSION` change |
| `docs/Home.md`, `docs/README.md` | index entries for this spec |

## Open

Umbrella items this spec designs under. None is decided here.

1. **UI name** (umbrella open 8). Assumed "Plugins" in every string above. Recommendation:
   keep "Plugins"; the strings sit in one map, so a rename is one file.
2. **Second 1.x feature in P2** (umbrella open 2). Assumed none beyond telemetry, the bridge
   and the MCP adapter, as the P2 row of the phase table lists; the LAN view and the relay
   stay internal. Recommendation: keep it so. If the LAN view is added, it is the first real
   `unavailable` row (feature `lan`), and section 12 already covers it. **Decided 2026-12-23
   (owner):** the relay is a built-in plugin in 2.0; the LAN view stays internal.
3. **Config keys stay in place for all of 2.0** (umbrella open 12). Assumed yes; section 8
   depends on it.
4. **Telemetry can be switched off completely, `USER.cfg` line removed** (umbrella open 13).
   Assumed yes; section 6 depends on it.
5. **Does the OBS overlay hold the stream** (umbrella open 9). Not needed in P2. `holds` is
   one manifest line per plugin, so either answer costs nothing here.
6. **`owned_by` and a grant** (umbrella open 11). Assumed unchanged. Recommendation: the MCP
   row's details say in plain words that the server can answer with character names from
   game data, whatever is decided about a grant. Wording is v2-bridge-and-mcp-plugins.md's.

New questions from this spec:

7. **Kind names.** The umbrella lists device, sink, source and panel. Telemetry and the MCP
   adapter fit none. This spec adds `provider` and `server`. Recommendation: accept both.
8. **Audit list: memory only, or a file?** Recommendation: memory only in 2.0 (500 entries,
   gone at exit), copied into the diagnostics report on request. A file is one more thing
   holding activity history on disk; revisit with third-party plugins.
9. **Failed plugins: retry by themselves?** Recommendation: no in 2.0. A "Try again" button,
   and a re-check when a provider or the plugin's own readiness changes. Backoff restarts
   mean re-dialling the game with no one asking.
10. **Where the sections live.** Recommendation: keep Live telemetry, bridge and MCP sections
    in the Experimental card for 2.0 and put the Plugins card above it with links. Moving the
    forms into the rows is a larger UI change with no gain for three plugins.
11. **Values of `[settings]` for plugins with no 1.x key** (first needed in P3).
    Decided in 2.1 for `bool` fields (options, section 9a): a new `[plugins."<id>"]` table in
    `config.toml`. It adds keys and moves
    none; a 1.x build keeps unknown tables on write
    (`crates/starorg-core/src/config.rs:37-39`). The **switch** of the first plugin with no
    1.x key is a separate question. Assumed in v2-devices-and-bindings.md (Open 3) and
    v2-virpil-leds.md (Open 10): one new key, `[experimental] devices`, off by default, which
    in 2.0 is the switch of the one device plugin, `tools.starorg.virpil`. Whether later device
    plugins get their own key is not decided.
12. **Store test filter.** Section 11 changes a gate line in `ci.yml` and AGENTS.md.
    Recommendation: accept; otherwise the graph test never runs in the Store flavour.
13. **Cutting `2.0.0-alpha`.** `release-please-config.json` has `"prerelease": false` and one
    version for the workspace. Recommendation: decide the alpha mechanics (a prerelease
    branch, or P2 behind a switch on 1.x until P3) before H11 merges, since H11 is the first
    user-visible step.
14. **How a built-in reaches frame taps, the action handle and typed services, and two
    trusted names nobody listed.** Assumed: `Host::frame_tap` and `Host::action_port`, called
    from the app crate at registration; services passed to constructors (section 3). The
    telemetry plugin also needs the OS keyring slot for a remembered passphrase
    (v2-telemetry-plugin.md Open 1); the table in section 2 has no name for it.
    Recommendation: accept the two calls; add `keyring` to the `trusted` names.
15. **Plugin storage.** `storage` is parsed in P2 and the host writes no file in P2. The
    Virpil driver needs a small store in P3 (its "written to" marker). Assumed: H16, a capped
    file per plugin id under the app's data folder, which a 1.x build never reads.
    Recommendation: build it in P3 with the first user, not before.
