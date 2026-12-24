---
title: "2.x the telemetry bridge and the MCP server as built-in plugins (P2)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-24
---

# 2.x the telemetry bridge and the MCP server as built-in plugins (P2)

Draft. Nothing here is built. Phase P2 of [the 2.x framework](v2-plugin-framework.md): the
telemetry bridge and the app's side of the local MCP server become built-in plugins. They are
the two smallest features that exercise the plugin trait: one has a provider, a held stream
and a key-press route; the other has neither. What a client sees does not change.

## Scope and non-goals

In scope

- The bridge (`app/src-tauri/src/bridge.rs` over `crates/starorg-bridge`) as the built-in
  `tools.starorg.bridge`: manifest, lifecycle under the host, its frame subscription, its typed
  service calls, its key-press route through the host's action service, its states.
- The MCP adapter (`app/src-tauri/src/mcp.rs` over `crates/starorg-mcp`) as the built-in
  `tools.starorg.mcp`: manifest, lifecycle, session-only switch, token, Activity.
- The tests that hold both compatible with 1.x clients.

Not in scope, owned elsewhere

- The plugin trait, manifest format, states, dependency graph, broker, audit list, action
  service and the Plugins list in Settings: [v2-plugin-host.md](v2-plugin-host.md). This spec
  uses them and names what it needs from them.
- The bus, the catalogue and the two built-in frame classes: [v2-signals.md](v2-signals.md).
- The telemetry plugin (who starts the stream, the channel choice, `USER.cfg`, the gate,
  masking at the publisher): [v2-telemetry-plugin.md](v2-telemetry-plugin.md).
- Threats (a local page or a plugin reaching the bridge's routes, a model reading tool
  answers): [v2-threat-model.md](v2-threat-model.md).

Non-goals

- No new route, no changed route, no `/v2`, no token on the bridge (P4).
- No new MCP tool, no changed schema, no live-telemetry tool, no tool that presses anything.
- No new crate, no new dependency, no lock file change. Both plugins are trait implementations
  in the app crate (umbrella, section 8). `crates/starorg-bridge` and `crates/starorg-mcp` are
  not edited.
- No config key moves. `[bridge]` stays as it is; the MCP switch stays unsaved.
- The LAN view and the relay are not re-homed here (the relay later was, on 2026-12-23:
  [telemetry-relay.md](telemetry-relay.md)).

## Design

Host types and manifest keys in the sketches are those of
[v2-plugin-host.md](v2-plugin-host.md). `ActionPort`, the reader of 2.3 and the service trait
of 2.4 are handed to the plugin as that spec's section 3 assumes (its Open 14). Task ids are
`B` so they do not collide with other specs.

### 1. What both have in common

| | Bridge | MCP adapter |
|---|---|---|
| Plugin id | `tools.starorg.bridge` | `tools.starorg.mcp` |
| Code today | `BridgeHost` (`app/src-tauri/src/bridge.rs:1052`) | `McpHost` (`app/src-tauri/src/mcp.rs:35`) |
| Transport crate | `starorg-bridge`, unchanged | `starorg-mcp` feature `http`, unchanged |
| Listens on | `127.0.0.1:<[bridge] port>`, never another port | `127.0.0.1`, a free port |
| Client auth | none; Host, Origin and `Sec-Fetch-Site` guard (`crates/starorg-bridge/src/guard.rs:23`) | bearer token, new at every start |
| Needs | `tools.starorg.telemetry` | nothing |
| Switch saved | yes, `[bridge] enabled` | no |
| Typed commands kept | `telemetry_bridge_status`, `telemetry_bridge_configure`, `telemetry_bridge_triggers` (`contract/mod.rs:906-908`) | `mcp_status`, `set_mcp_enabled` (`contract/mod.rs:862-863`) |
| Settings card kept | `BridgeSection.svelte` | none since 2.0: its Plugins row (`McpPluginRow.svelte`) |

Both keep their typed commands. The bridge keeps its Settings card and the Plugins list links
to it. The MCP server's card is gone (2.0): its Plugins row is its one place, with the row's
switch, the memory question before it starts, and the connection details under it
(`McpPluginRow.svelte`, anchor `mcp-server`, `MCP_SETUP`). The contract types (`TelemetryBridgeStatus`,
`McpStatus`) do not change, so `samples.gen.json` does not change for them; that is itself a
compatibility check.

Both are built-ins: the grant is implied by the switch, and a 1.x user with `[bridge] enabled
= true` gets a running bridge after the update with no prompt (umbrella, section 4.2).

### 2. The bridge

#### 2.1 Manifest

```toml
[plugin]
id = "tools.starorg.bridge"
name = "Telemetry bridge"
version = "1.0.0"
api = "1"
kind = ["sink", "server"]    # Open 3: none of the four kinds in the umbrella fits

[depends]
requires = ["tools.starorg.telemetry"]
holds = true                 # the stream runs with the Live telemetry screen closed

[capabilities]
signals = []
signal_sources = ["game", "replay", "mock"]   # Open 2
net = []
frames = ["bridge-v1"]       # built-in only: the 1.x bridge frame class; no typed signal family
trusted = [                  # built-in only
  "listen-loopback",         # port from [bridge] port
  "press",                   # may ask the action service for a press, origin fixed by the host
  "services",                # the typed service trait of 2.4
]
```

It asks for no typed signal family and no `identity.*`. What it serves comes from the
`bridge-v1` frame class, which no grant can give to a third party.

#### 2.2 What the 1.x frame carries

The frame class is today's bytes. Two fields are removed before anything is served: the
wallet balance and the player's own handle (`MASKED`, `bridge.rs:93`, `mask_frame`,
`bridge.rs:172`). Everything else is served as the game sends it. That includes, on routes
with **no token**:

| Frame field | What it is |
|---|---|
| `/vehicle/state/name` | the ship's name, which can end in an entity id |
| `/actor/state/seat_name` | the seat |
| `/actor/state/tracked_contract` | the tracked contract's text |
| `/game/debug/shard_id`, `/game/debug/shard_name` | the shard |
| `/header/game_time_unix_ms` | game time |

The list is `FRAME_SERVED_AS_SENT` (`bridge.rs:98-105`) and a test pins that the fields are
served (`bridge/tests.rs:822`). `/api/session` also serves the shard and region from Game.log
(`public_session`, `bridge.rs:186`). Any program on the PC that can open a loopback socket
reads these; the guard stops web pages, not programs.

The catalogue's `identity.*` is stricter than this. P2 keeps the bridge as it is, because the
OpenDeck plugin reads those keys and goal 4 of the umbrella is that 1.x clients keep working.
Whether that is acceptable for 2.0 is the owner's decision: **Open 1**. Nothing in this spec
makes the frame leakier or stricter.

#### 2.3 What it reads: the frame class

Today the routes and the pump read a `BridgeHub` handle. The `bridge-v1` class of
[v2-signals.md](v2-signals.md) is the masked frame alone, and the routes need more than the
frame: status, alerts, context, the Game.log view, history. The hub holds those and stays a
field of `TelemetryHost` in 2.0 ([v2-telemetry-plugin.md](v2-telemetry-plugin.md) section 1).
So the plugin reads through one read-only reader that the telemetry plugin implements over
the hub. Its frame is the `bridge-v1` value, and the host hands it only to a built-in whose
manifest lists `frames = ["bridge-v1"]` (assumption, Open 8). It gives the same reads as
today and nothing that writes:

| Read | Used by | Today |
|---|---|---|
| snapshot (frame, status, source, rate, events, context, control states, Game.log view) | `/api/snapshot`, `/events` | `hub.snapshot`, `bridge.rs:445` |
| change counter and wait | the pump | `hub.seq`, `hub.wait_change`, `bridge.rs:897`, `906` |
| history sample | `/api/history` | `hub.sample_now`, `bridge.rs:484` |
| ship class of the live frame | `/api/ship` | `hub.vehicle_class`, `bridge.rs:555` |
| whether a live frame exists | `/api/alerts` (`active`) | `hub.live_frame`, `bridge.rs:614` |
| recent alerts, alerts since an id, last id, boot id | `/api/alerts`, `alert` events | `hub.alerts`, `alerts_since`, `alert_last_id`, `boot`, `bridge.rs:605`, `921`, `898`, `626` |
| Game.log view | `/api/session`, `/api/signals` | `hub.gamelog`, `bridge.rs:845`, `847` |
| control states | `/api/control-states` | `hub.control_states`, `bridge.rs:858` |
| context | `/api/context` | `hub.context`, `bridge.rs:861` |

```rust
// Shape only. Built-in only; handed out with the `bridge-v1` frame class.
pub trait BridgeV1Reader: Send + Sync {
    fn seq(&self) -> u64;
    fn wait_change(&self, seen: u64, timeout: Duration) -> u64;
    fn snapshot(&self, caps: &dyn Fn(&str) -> Option<ShipCaps>) -> HubSnapshot;
    // ... the rest of the table, one method per row
}
```

Rules:

- The reader is pull with a wake, as today. The bus never calls into the bridge, so the
  provider's lock is never held across a route (umbrella, section 3.6).
- The two-field mask and the public session and signals views move to the publisher side with
  the frame class, so the bridge plugin never holds the balance or the handle. The bytes on
  the wire stay the same; the golden files check that (Tests and gates).
- `people` stays `null` and the routes in `NOT_SERVED` (`bridge.rs:131`) stay `404`.

#### 2.4 What it calls: typed services

The routes also call the backend through `Weak<dyn TelemetryBackend>` (`bridge.rs:64`).
These are not signals. They become one narrow built-in service trait, not brokered and never
offered to a sandboxed plugin (umbrella, section 3.6).

| Call today | Where | For | In 2.x |
|---|---|---|---|
| `telemetry_ship_caps(class)` | `bridge.rs:426` | `/api/ship`, `/api/ships?class=`, control states, snapshot | service |
| `telemetry_ship_classes()` | `bridge.rs:569` | `/api/ships` | service |
| `telemetry_alerts()` | `bridge.rs:433` | Notifications setting, active rules, rules summary | service |
| `telemetry_actions()` | `bridge.rs:519` | `/api/actions` | service |
| `telemetry_host().missions_health()` | `bridge.rs:638` | `/api/missions` (server health only) | service |
| `telemetry_bridge_prefs()` | `bridge.rs:717` | `allow_triggers`, `approved` | the plugin's own read of `[bridge]` (`bridge_prefs`, `crates/starorg-core/src/config.rs:640`); the host reads no config itself |
| `telemetry_bridge_press(name, hold, confirmed)` | `bridge.rs:752` | `POST /api/trigger` | action service (2.5) |
| `telemetry_bridge_activity(line, warn)` | `bridge.rs:391`, `399` | Activity lines for presses | host Activity sink (`PluginCtx::log`) |

It also uses data that is not a call and stays a plain import from `starorg-telemetry`: the
action-state map (`controls::MAP_JSON`, `bridge.rs:292`), the dangerous list
(`crate::telemetry::dangerous`, `bridge.rs:515`), `trigger::valid_action_name`,
`trigger::is_dangerous`, `MAX_HOLD_MS`, `STATUS_PREFIX`, and the alert rule defaults
(`rules_summary`, `bridge.rs:268`).

```rust
// Built-in only. Implemented by the telemetry plugin; handed to the bridge by the host.
pub trait TelemetryBridgeServices: Send + Sync {
    fn ship_caps(&self, class: &str) -> Option<ShipCaps>;
    fn ship_classes(&self) -> Vec<String>;
    fn alerts(&self) -> Option<TelemetryAlerts>;
    fn actions(&self) -> CmdResult<TelemetryActions>;
    fn missions_health(&self) -> Option<ServerHealth>;
}
```

The bridge keeps its own caches over these (ship capabilities 10 s, action list 30 s or 5 s
when empty, Notifications 1 s; `bridge.rs:74-82`). They are part of the observable timing and
do not move.

#### 2.5 Key presses

`POST /api/trigger` keeps its whole ladder and every status, code and message
(`Ctx::trigger`, `bridge.rs:665`; `gate_refusal`, `bridge.rs:774`). Two things change behind
it:

- Today the bridge's backend method reads "are game actions on" itself and passes it to the
  gate (`contract/telemetry.rs:1575-1584`). In 2.x the host computes it. The bridge cannot
  pass it in.
- The press goes to the host's action service through a handle the host made for this plugin.
  The origin is fixed inside the handle as an API client named by the plugin id. The bridge
  has no way to build another origin.

```rust
// Given to the plugin at start. No origin argument and no "triggers on" argument exist.
pub trait ActionPort: Send + Sync {
    fn press(&self, action: &str, hold_ms: Option<u32>, confirmed: bool) -> TelemetryTriggerResult;
}
```

Order of checks, unchanged: transport guard, media type and size (`starorg-bridge`); body
shape; `[bridge] allow_triggers`; for a dangerous action, the user's approval in `[bridge]
approved` and the client's `"confirm": true`; then the shared gate (game actions on, the
game's own list, hold, in flight, debounce). The first four stay in the bridge because they
are the bridge's own switches. The gate stays in the telemetry plugin.

The rule that only a player starts an action is unchanged: a press happens only when a client
sends one request for one action (one request, one press; threat model R30). Nothing in the bridge reads a frame and then presses. The
plugin holds a reader and an `ActionPort`; a unit test asserts that no code path in the
plugin calls `press` except the trigger route handler (Tests and gates).

Activity lines stay word for word (`trigger_line`, `bridge.rs:804`; `refused_summary`,
`bridge.rs:362`; `BridgeChange::activity_line`, `bridge.rs:1013`), including the rule that
refusals after the first are counted for 10 s. The host's audit list also gets one entry per
press (plugin id, action name, result code), as it does for every origin.

#### 2.6 States

The typed `TelemetryBridgeState` (`contract/telemetry.rs:869`) stays for the Settings card.
The plugin state the host shows is derived from the same facts:

| Fact | Card state today | Plugin state | Reason text |
|---|---|---|---|
| `[bridge] enabled` is false | `off` | `off` | |
| Switch on, telemetry plugin off | `waiting` | `waiting` | the provider's own reason, passed through ("Waiting for Live telemetry, which is off.") |
| Switch on, telemetry on, no channel carries the telemetry line | `waiting` | `waiting` | the provider's reason ("Waiting for Live telemetry: pick a channel.") |
| Listening | `listening` | `running` | |
| Another program holds the port | `port_in_use` | `waiting` (own reason, code `port_in_use`) | "Port 8765 is already in use..." and never another port |
| Port below 1024 or equal to Live telemetry's port, typed into `config.toml` by hand | `failed` | `waiting` (own reason) | the text of `bridge_port_problem` (`contract/telemetry.rs:1613`) |
| The server thread died, or `start` failed for another cause | `failed` | `failed` | the error text, with "Try again" |
| App is quitting | stopped for good | stopped | `shutdown` never starts again (`bridge.rs:1153`) |

- `running` means the server listens. It does not mean the game runs: with no stream the
  routes answer with the "no stream" status as today.
- A port that cannot be used is the plugin's own `waiting` reason, as the umbrella (3.5) and
  [v2-plugin-host.md](v2-plugin-host.md) (section 5) class "port in use". It is reported once
  per reason and checked again at the bridge's own sync points (`bridge.rs:1110-1121`), which
  send `Report::ReadinessChanged`. The host adds no restart loop on top (its Open 9): a taken
  port would produce a line per retry.
- Switching the telemetry plugin off pauses the bridge and keeps `[bridge] enabled`. Switching
  it on again resumes it. No prompt.
- Stop order: the server leaves the lock before it is dropped, because stopping waits up to
  2 s for open connections (`bridge.rs:1086-1088`). The plugin's `stop` keeps that, so the
  Settings poll never waits on it (`bridge/tests.rs:949`).

#### 2.7 Lifecycle and the held stream

Today one function decides both the server and the background stream
(`telemetry_bridge_sync`, `contract/telemetry.rs:1440-1487`). It splits:

| Part today | Goes to |
|---|---|
| Is there a channel that can stream; pick it (`background_target`, `telemetry.rs:990`); start, keep or stop the screen-closed stream; hand over when the screen closes | telemetry plugin, driven by `holds = true` ([v2-telemetry-plugin.md](v2-telemetry-plugin.md)) |
| Check the port, listen, move to another port after a settings change, stop | bridge plugin (`BridgeHost::sync`, `refuse`, `bridge.rs:1078`, `1131`) |
| Activity lines for started, stopped, failed | bridge plugin, through the host Activity sink |
| `telemetry_lan_sync()` call at the top | stays where it is; the LAN view is not a plugin in 2.0 |

```rust
impl Plugin for BridgePlugin {
    fn manifest(&self) -> &'static str { include_str!("plugin.toml") }
    // [bridge] enabled, through the code that owns it today.
    fn enabled(&self) -> bool;
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError>;
    // The port check: Blocked(reason) for a port that cannot be used.
    fn readiness(&self) -> Readiness;
    // Provider ready: read [bridge], listen.
    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError>;
    // Provider gone, switch off, settings changed to another port, or app exit.
    fn stop(&self, why: StopReason);
}
```

The hold exists only while the bridge is `running`: it is released when the bridge is `off`,
`waiting` or `failed`. A bridge that cannot listen must
not keep a stream running for nobody; today no stream runs for a refused port
(`bridge/tests.rs:897`).

#### 2.8 Config

`[bridge]` is read and written exactly as now (`BridgePrefs`,
`crates/starorg-core/src/config.rs:594`):

```toml
[bridge]
enabled = true          # the plugin's switch
port = 8765             # absent or 0 reads as 8765
allow_triggers = false
approved = []           # dangerous actions the user approved, sorted, no repeats
```

Defaults are stored as no key, and unknown keys in the section are kept
(`config.rs:875-878`). The plugin's `enabled()` and `set_enabled()` read and write `[bridge]
enabled` through today's code; no `[plugins.*]` table is written. A 1.x build reading a 2.0
file sees the same four keys.

`[bridge] enabled` is also the switch that closes the unauthenticated 1.x routes. Any later
switch for them (P4) must be this key or sit above it, because a 1.x build ignores unknown
keys and would serve the routes again (threat model T14).

Kept from 1.x, as rules (threat model R13, R18): the transport guard (`Host`, `Origin`,
`Sec-Fetch-Site`) stays on every route, and the `bridge-v1` frame is served on the 1.x routes
only. When `/v2` is built (P4) it does not serve that frame, needs a per-client token on
every request, and keeps the action scope apart from the read scopes and off by default (R14,
R15); that design belongs to the P4 spec.

### 3. The MCP adapter

#### 3.1 Manifest

```toml
[plugin]
id = "tools.starorg.mcp"
name = "Local MCP server"
version = "1.0.0"
api = "1"
kind = ["server"]            # Open 3
session_only = true          # the switch is never saved; every app start begins off

[depends]                    # none

[capabilities]
signals = []
net = []
frames = []
trusted = [                  # built-in only
  "listen-loopback",         # port 0: the system picks a free one
  "game-data",               # the app's game data store and its extraction worker
  "app-data",                # the owned-blueprint store and character names (Open 4)
]
```

No dependency, no signal, no frame class, no `press`. The manifest test asserts those four
for this id.

#### 3.2 What stays outside the plugin

- **The library.** `crates/starorg-mcp` is not edited and gains no dependency. It does not
  depend on `starorg-plugin-api`, `starorg-signals` or the host.
- **The command-line server.** `starorg-codex mcp` over stdio
  (`crates/starorg-cli/src/mcp_cmd.rs:302`) and `mcp --http` (`mcp_cmd.rs:75`) call the
  library directly, as now. They have no manifest, no switch and no host. The CLI links
  nothing new; CI `cli-deps` (`ci.yml:113-114`) and `no_http.rs` keep saying so.
- **The game data layer.** The Sources, UEX and Loot screens build `starorg_mcp::tools::Tools`
  themselves (`contract/real/dev.rs:601`, `real/uex.rs:208`, `real/loot.rs:13`). They work
  with the plugin off. Switching the plugin off stops the HTTP server and nothing else.
- **The extraction worker.** The app binary keeps answering the hidden worker argument
  (`app/src-tauri/src/lib.rs:339`). It is the binary's, not the plugin's.

#### 3.3 Lifecycle

`McpHost` keeps its code. The plugin is a thin wrapper that calls it.

| Host call | Does | Today |
|---|---|---|
| `start` | build the store config for the first install, make a token, listen on a free port | `McpHost::enable`, `mcp.rs:102`; config in `contract/real/mod.rs:4300` |
| `start` while running | nothing: same server, same token | `mcp.rs:105`, test at `mcp.rs:257` |
| `stop` | stop the server, clear the start time | `McpHost::disable`, `mcp.rs:163` |
| app exit | `stop`, before telemetry stops | `lib.rs:270` |

States: `off`, `running`, `failed` (the reason from `McpStatus.error`, for example no install
found or the socket could not be opened). It never shows `waiting`: it has no provider. It is
compiled into every build, so `unavailable` does not apply.

Three rules the host must keep for this plugin:

1. **Session-only switch.** The host does not save the enabled state and does not start the
   plugin at app start. There is no config key for it today and none is added.
2. **Never started by anything but the user's switch.** No restart after a failure, no start
   because another plugin lists it as `optional`. A restart would also make a new token and
   leave the client's saved one stale.
3. **A fresh token per start.** `new_token()` runs inside `start` (`mcp.rs:131`). The token is
   shown on the card, never written to the log, the audit list or diagnostics, and is not in
   the `claude mcp add` line or the setup prompt (`mcp.rs:249-252`).

#### 3.4 Activity

Unchanged. Start, stop, failed start and extraction notes go to Activity through `take_log`
(`mcp.rs:178`, drained in `contract/real/mod.rs:4364` under the MCP job kind). The card lists
the last 100 requests with time, method, tool, status and duration, never the arguments
(`mcp.rs:116-130`). Refused requests are counted, not listed.

The host's audit list gets start and stop only (plugin id, time). Requests do not go there.

#### 3.5 No live telemetry and no actions in 2.0

- **No telemetry tools.** A tool answer goes to the AI client, and a client that runs in the
  cloud sends it to its provider. Live values would leave the PC with no switch that says so.
  That needs its own design: tools declared as data that the host renders, never plugin code
  that could keep an identity value and return it later (umbrella, section 3.7; phase P6).
- It is also a build rule: `starorg-telemetry` is forbidden in the `starorg-mcp` tree
  (`ci.yml:113`), and the adapter has no dependency on the telemetry plugin.
- **A stable list.** The server tells clients its tool list does not change during a session
  (`listChanged: false`, `crates/starorg-mcp/src/protocol.rs:128`). Tools that come and go
  with a telemetry switch would break that.
- **No actions, ever by a model.** A tool call is a model's request, not a player's hand.
  Tool answers can also carry text from outside (wiki pages, price data with `--online`), and
  a client may approve tools without asking. A press tool would turn such text into a key
  press. The adapter's manifest has no `press`, and the manifest test fails if one is
  added.

#### 3.6 Owned blueprints and character names

Already true in 1.x: the `how_to_obtain` tool takes `owned_by`, and its answer names
characters; `"any"` lists every character name in the local store
(`crates/starorg-mcp/src/tools.rs:212`, `1685`). [mcp.md](../../mcp.md) says so under
"Security and privacy". The token protects the route; what the client does with the answer is
the client's.

P2 does not change this. Whether the app adds a grant for it is the owner's decision:
**Open 4**. The schema stays as it is either way, because a changed schema would break
"same tools, same schemas".

#### 3.7 What stays byte-compatible

| Thing | Where | Held by |
|---|---|---|
| Tool names, titles, descriptions, input schemas, annotations | `tools.rs:110` | new golden (B5) |
| Tool count with no online source: 16 | `crates/starorg-cli/tests/mcp.rs:90` | existing test |
| Server name `starorg-codex`, `listChanged: false` | `protocol.rs:128-129`, `setup.rs:9` | existing test (`crates/starorg-cli/tests/mcp.rs:88`) plus B6 |
| HTTP: path `/mcp`, loopback only, `401` without the token, 64-character token | `http.rs`; `mcp.rs:246-260` | existing test |
| `claude mcp add --transport http starorg-codex <url> --header 'Authorization: Bearer ${STARORG_MCP_CLIENT_TOKEN}'` | `setup.rs:19-23` | existing test (`setup.rs:106`) |
| `claude mcp add --scope user starorg-codex -- starorg-codex mcp` | `setup.rs:34` | new exact-string test (B6) |
| Claude Desktop entry through the pinned `mcp-remote@0.16.7` | `mcp.rs:52` | existing test (`mcp.rs:255`) |
| `STARORG_MCP_CLIENT_TOKEN` (client) and `STARORG_MCP_TOKEN` (fixed server token, CLI only) | `setup.rs:14`; `crates/starorg-cli/tests/mcp.rs:236` | existing test |
| Cache layout `<cache>/mcp/<channel>/<build>/` and the worker argument | `worker.rs` | existing tests |
| `McpStatus` fields | `contract/types.rs:2818` | contract samples |

## Tasks

Each task is one PR. P2 tasks start once the host trait and the action service exist
([v2-plugin-host.md](v2-plugin-host.md)) and the `bridge-v1` class is published
([v2-signals.md](v2-signals.md)). B1, B5 and B6 need neither and can land on 1.x first.

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| B1 | M | none | Part of the one P1 harness (S1 in [v2-signals.md](v2-signals.md)), same PR; this row is its bridge half. Bridge golden files from the mock: every `GET` route, the first `/events` blocks, an `alert` event, and the trigger ladder's answers, with status line and headers. Written on 1.x code, before anything moves | new test passes on `main`; files are synthetic; rerun with the update variable gives no diff |
| B2 | S | host trait (H3) | `tools.starorg.bridge` and `tools.starorg.mcp` manifests (`plugin.toml`, embedded) in the app crate; both in the compiled-in manifest list | host graph test (no cycle, no unknown id); manifest test of this spec (B8) |
| B3 | M | B1, `bridge-v1` class (S8), LT3 in [v2-telemetry-plugin.md](v2-telemetry-plugin.md) | The bridge reads through the `bridge-v1` reader in place of the `BridgeHub` handle. The public session and signals views move to the publisher; the mask already moved in LT3 | B1 goldens unchanged; `bridge/tests.rs` unchanged in what it asserts |
| B4 | M | B3 | `TelemetryBridgeServices` in place of `Weak<dyn TelemetryBackend>`; `[bridge]` read by the plugin itself; Activity through `PluginCtx::log` | B1 goldens; `bridge/tests.rs`; no `TelemetryBackend` import left in `bridge.rs` |
| B5 | S | none | MCP tool-list golden: names, and a SHA-256 of each tool's whole definition, for fixed synthetic channels, with and without the online tool sets | new test in `crates/starorg-mcp/tests/`; a changed description or schema fails it |
| B6 | S | none | Exact-string tests for the two `claude mcp add` lines and the server name | new unit tests in `setup.rs` |
| B7 | M | B4, action service (H15, LT6) | `POST /api/trigger` through `ActionPort`; the host computes "game actions on" and stamps the origin; one audit entry per press | B1 trigger goldens; `trigger_full_ladder` (`bridge/tests.rs:1078`) and the trigger tests after it; new origin test |
| B8 | S | B2 | Manifest tests: bridge requires telemetry, holds, asks for no typed signal; MCP has no dependency, no signal, no frame, no `press`, and is session-only | new unit tests |
| B9 | M | B7, host lifecycle (H6, H7), LT7 | `BridgePlugin`: `start`, `stop`, state mapping (2.6), hold released on `off` and `failed`. `telemetry_bridge_sync` shrinks to the server half; the stream half moves to the telemetry plugin | state tests (2.6 table, one test per row); `the_server_follows_the_switches...` (`bridge/tests.rs:714`), `a_taken_port...` (`:767`), `a_hand_edited_port...` (`:897`) |
| B10 | S | host lifecycle (H6) | `McpPlugin` over `McpHost`: `start`, `stop`, session-only, no restart; exit order kept | `mcp.rs` tests unchanged; new tests: a second host instance begins `off`; a failed start stays `failed` until the switch is used |
| B11 | S | B9, B10 | Plugins list rows for both, linking to the existing cards; `telemetry_bridge_*` and `mcp_*` commands unchanged | `npm run check`, `npm test`; contract samples show no diff for the two status types |
| B12 | S | B9, B10 | Docs (see below) and the 2.0.0-alpha release note lines | docs frontmatter script; links resolve |

### Built so far

B2, B8 and B10 in part, with the host's H11 ([plugin host, "Built so far"](v2-plugin-host.md)):
both manifests (with `description` and `experimental`), the manifest pins, and wrappers whose
switches go through the code Settings uses. The MCP switch is a memory-only flag in `McpHost`;
`McpStatus` and the samples for both status types did not change. B3 to B7 and B9 are not built:
the bridge reads `BridgeHub` and the server follows `telemetry_bridge_sync` as in 1.x.

## Tests and gates

Gates from [AGENTS.md](../../../AGENTS.md) that apply to every task: `cargo fmt --all
--check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test
--workspace --locked`; the app crate's clippy and tests; the Store flavour's clippy (both
plugins are compiled into it); `npm run check`, `npm test` and `npm run build` for B11. The
`cli-deps` job and `no_http.rs` must pass with **no edit made for this spec**: it adds no
crate. `cargo deny` and the notices check see no change, because the lock file does not
change. The contract samples are regenerated only if B11 adds a command; the two status
types must come out the same.

Not needed: `OUTPUT_VERSION` (no generated text changes), profile schema (no profile key),
the release-profile worker test (the CLI is not touched).

### Bridge

- **Golden (B1).** Files under `app/src-tauri/tests/fixtures/bridge-v1/`, one per route and
  case, each holding the status line, the headers the server sets and the body. Made from the
  mock stream and a synthetic Game.log view only; never from a recording of a session. The
  test compares bytes, so key order and number formatting are covered. A short fixed list of
  values that depend on the clock or the process is replaced before comparing (`log_age_s`,
  the history `t` column, the alert `boot` id, event times); the list is in the test and
  anything not on it must match exactly. The same files are the P1 check in
  [v2-signals.md](v2-signals.md); P2 reuses them and adds none of its own.
- **Kept as they are.** The 28 tests in `app/src-tauri/src/bridge/tests.rs`. The ones that
  matter most here: no balance, name or handle on any served route (`:227`); `404` for routes
  not served (`:349`); the served-as-sent fields (`:822`); only the two fields masked
  (`:981`); the full trigger ladder (`:1078`); a flood of refusals is one line and one count
  (`:1230`); no press without a stream (`:1330`); gate refusals map to the 1.x statuses
  (`:1346`). Their harness changes how the server is built, not what is asserted.
- **New.** One state test per row of the table in 2.6. A test that a press made through the
  bridge reaches the gate with the API-client origin and the bridge's plugin id, and that the
  bridge cannot supply "game actions on" (the type has no such argument, so this is a
  compile-time fact plus one behaviour test with the host switch off). A test that with the
  bridge `waiting` on its port, or `failed`, no hold is registered. A test that a stream from a source the plugin does
  not accept is not served (after Open 2 is answered).
- `crates/starorg-bridge` tests are untouched; the crate is not edited.

### MCP

- **Golden (B5).** `crates/starorg-mcp/tests/fixtures/tools.golden.json`: tool names in
  order and a hash per definition. It lives in the library's tests, so the stdio server, the
  CLI's HTTP server and the app's server are all covered by one file. It holds our own tool
  text only.
- **Kept as they are.** `app/src-tauri/src/mcp.rs` tests (off by default, loopback, `401`
  and `200`, same token on a second enable, new token after a restart, the log lines; a
  failed start stays off with the reason). `crates/starorg-cli/tests/mcp.rs` (stdio session,
  16 tools, the HTTP server from the command line, the client token variable, the setup
  prompt). `contract/tests.rs:704`.
- **New.** B6 exact strings. B8 manifest facts. B10: the plugin begins `off` in a fresh host
  whatever the last session did; the host never restarts it.
- **Build rule.** `cargo tree -p starorg-mcp --features http` and `-p starorg-cli` show no
  new line after P2. The reviewer of B10 checks the diff of `Cargo.lock` is empty.

Tests that need a real install stay `#[ignore]` and are not run for this work.

## Docs to update when built

| Doc | Change |
|---|---|
| [telemetry-bridge.md](../../telemetry-bridge.md) | "When it listens": the bridge is a plugin that needs Live telemetry; switching Live telemetry off pauses it and keeps its switch. States named as in the Plugins list. Routes, masking and key-press sections unchanged. If Open 2 goes to "game only": replays are no longer served |
| [mcp.md](../../mcp.md) | The app's server appears in the Plugins list; the switch is still not saved. A line that `starorg-codex mcp` is not a plugin and is unchanged. "Security and privacy": no live telemetry and no actions, and why |
| [user-guide.md](../../user-guide.md) | "Telemetry bridge" and the MCP part of Settings: where the switch now also shows, what "paused" means |
| [privacy.md](../../privacy.md) | Bridge row and section: state the served-as-sent fields by name (ship name, seat, tracked contract, shard) and that the routes have no token. MCP section: owned blueprints and character names, unchanged, with the result of Open 4 |
| [linux.md](../../linux.md), [windows.md](../../windows.md) | No change: ports, paths and the Store build behave as before. Check the Store notes still read true |
| Release notes, 2.0.0-alpha | OpenDeck and Edge Dash need no change. `[bridge]` keys unchanged. The MCP setup lines unchanged. Any behaviour change from Open 2 |
| `docs/Home.md`, `docs/README.md` | Index entries for this spec |

## Open

Each is designed under the stated assumption. None is decided here.

1. **The 1.x frame on routes with no token** (umbrella, open decision 10). The bridge serves
   the ship's name, the seat, the tracked contract and the shard to any program on the PC.
   Assumed: kept as is for 2.0. Recommendation: keep it for 2.0, because the OpenDeck plugin
   reads those keys; name the fields on the plugin's row and in privacy; let the 1.x routes
   be switched off when `/v2` with tokens arrives in P4. The other choice is to bring `/v2`
   forward, which moves P4 work into 2.0.
2. **Mock and replay streams on the bridge.** Today the bridge serves whatever stream runs,
   including the synthetic stream and a replay (`source` in the snapshot says which;
   [telemetry-bridge.md](../../telemetry-bridge.md) documents the `502` for a press during a
   replay). The umbrella (section 3.5) says a replay does not reach the bridge unless asked.
   Assumed, the same in [v2-telemetry-plugin.md](v2-telemetry-plugin.md) (Open 6) and
   [v2-threat-model.md](v2-threat-model.md) (R32): the bridge asks for all three sources in
   2.0, so no 1.x client sees a change and the mock goldens (B1) stay valid after B3. The
   other choice: game only, plus `mock` when the app itself was started on the synthetic
   source, with replays not served and a release note; that would be the one place P2
   changes what a 1.x client can see. The first draft of this spec recommended the other
   choice; the telemetry spec recommends the assumption. The owner decides.
3. **Plugin kind.** Neither plugin is a device, sink, source or panel. Assumed: a kind
   `server` (a loopback listener), built-in only. Recommendation: add it to the manifest
   format in [v2-plugin-host.md](v2-plugin-host.md); it carries no rights by itself.
4. **`owned_by` and character names** (umbrella, open decision 11). Assumed: left as in 1.x.
   Recommendation: leave it for 2.0, show one line on the plugin's row ("answers can include
   your character names and owned blueprints"), and decide a grant together with live-data
   tools in P6. If a grant is wanted sooner, do it as a store option the app sets, so the
   tool schema and the CLI stay as they are.
5. **Does a failed bridge get retried by the host?** Assumed: no host retry; the bridge
   checks its port again at its own sync points as today. Recommendation: keep that. It
   matches [v2-plugin-host.md](v2-plugin-host.md) Open 9 (no restart by the host in 2.0).
6. **Where the cards live.** Decided: `BridgeSection` stays in Live telemetry and the
   Plugins list links to it. The MCP server showed twice (its card in Advanced and its row),
   so its card went: the row holds its connection details (`McpPluginRow.svelte`).
7. **Version shown for a built-in.** The manifests here say `1.0.0`; the telemetry one says
   `2.0.0` and the Virpil one `0.1.0`. Recommendation: show the app's version for built-ins
   and keep the manifest field for the API check only.
8. **What rides with the `bridge-v1` class.** [v2-signals.md](v2-signals.md) defines the
   class as the masked frame only. The routes also need status, alerts, context, the
   Game.log view and history. Assumed (2.3): a read-only reader over the hub, implemented by
   the telemetry plugin and given out with the frame class. The other choice is to rebuild
   those views from typed signals, which cannot give the same bytes. Recommendation: the
   reader, until `/v2` (P4).
