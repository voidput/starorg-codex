---
title: "2.x Live telemetry as a built-in plugin (P2)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-24
---

# 2.x Live telemetry as a built-in plugin (P2)

Draft, design stage. Nothing here is built. Phase P2 of the
[plugin framework](v2-plugin-framework.md): Live telemetry becomes the first built-in plugin,
as the plugin trait implemented inside the app module that hosts it today (`TelemetryHost`,
`app/src-tauri/src/telemetry.rs:738`). Two steps (publish after unlock, the golden harness) are
P1 work and land on 1.x first. The crate split comes later and is not in this spec.

## Scope and non-goals

In scope

- What the telemetry plugin owns and what the kernel owns.
- Its manifest, with the built-in-only capabilities it needs.
- Its blocked reasons, reported as `waiting(reason)`.
- Holds: one counting rule in place of `ScreenHolds`, `background_target` and the stream half
  of `telemetry_bridge_sync`, with the channel choice kept.
- Masking and the two frame classes.
- The telemetry side of the host `ActionService`: `TriggerGate` stays here.
- The lock change that lets it publish to a bus safely.
- Switching the plugin off, `USER.cfg` line included.
- A migration order in small steps, each with its golden test.

Not in scope (owned elsewhere, linked and not restated)

- The bus, the catalogue, value types, rate caps, source tags: [v2-signals.md](v2-signals.md).
- The plugin trait, manifest format, broker, states, dependency graph, the Plugins list, and
  the host crate's side of the `ActionService` (where `Press` lives, task H15):
  [v2-plugin-host.md](v2-plugin-host.md). The shape of the service is section 6 here.
- The bridge as a plugin, its server, its press ladder, the MCP adapter:
  [v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md).
- Devices and bindings: [v2-devices-and-bindings.md](v2-devices-and-bindings.md),
  [v2-virpil-leds.md](v2-virpil-leds.md). Threats: [v2-threat-model.md](v2-threat-model.md).

Non-goals for 2.0

- No new crate for telemetry. The stream is spawned on Tauri's async runtime
  (`telemetry.rs:1746`), so a separate crate needs a host spawn service first.
- No config key moves. `[experimental] telemetry` and its sub-switches stay where they are.
- No change to what any screen, the bridge, the relay or the LAN view shows or serves.
- No telemetry UI contributed through the plugin API. The Svelte screens stay first-party.
- No signal-to-action path. Nothing in this plugin presses an action because a value changed.

## Design

### 1. What the plugin owns

| Kernel (host, no game knowledge) | Telemetry plugin `tools.starorg.telemetry` |
|---|---|
| Signal bus and the fixed catalogue | Filling the catalogue: `control.*`, `ship.*`, `alert.*`, `mission.*`, `game.*`, `identity.*` |
| Broker, grants, audit list | gRPC client, dialer, passphrase sources (`telemetry_dial.rs`), port choice |
| Plugin states, dependency graph, hold counts per provider | Schema read from `StarCitizen.exe`, frames, the stale check (`telemetry.rs:1817`) |
| `ActionService`: builds the press origin, reads the triggers switch | `TriggerGate`: allowlist, hold range, in flight, debounce, `DANGEROUS` confirm |
| Start and stop order | Alert engine (`AlertHub`, `telemetry.rs:388`), ready alerts, controls resolver |
| | Game.log reader and folds, their three stores (sessions, usage, mission runs) |
| | History, recording, replay, the mock |
| | `USER.cfg` lines, eligibility (game 5.0 or newer) |
| | Masking, and the two built-in-only frame classes |

The Game.log folds cannot be a second plugin. `forward()` hands the frame's wallet balance,
server net values and vehicle to the folds (`telemetry.rs:1293-1320`), and the balance must not
leave that code.

Things that stay fields of `TelemetryHost` in 2.0: the relay tap (`relay`), the LAN host and
tap (`lan`, `lan_tap`), the hub (`hub`). The bridge server (`bridge`) leaves with the bridge
plugin ([v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md)).

### 2. Manifest

Built-ins carry their manifest as a `plugin.toml` embedded with `include_str!`; the graph
test in [v2-plugin-host.md](v2-plugin-host.md) reads it. Keys and `trusted` names are that
spec's (its section 2). Shape only:

```toml
[plugin]
id = "tools.starorg.telemetry"
name = "Live telemetry"
version = "2.0.0"
api = "1"
kind = ["provider"]                 # kind name from the host spec (its Open 7)

[depends]
requires = []

[capabilities]                      # the three keys below are built-in only
publish = ["control.*", "ship.*", "alert.*", "mission.*", "game.*", "identity.*"]
frames = []                         # it fills `raw` and `bridge-v1`; `frames` is the readers' key
trusted = [
  "install",                        # channel folders, build id, launch scripts
  "user-cfg",                       # three telemetry lines, one channel at a time
  "game-log",                       # Game.log and logbackups/
  "game-exe",                       # schema read from Bin64/StarCitizen.exe, cached
  "game-port",                      # the game's gRPC service, 127.0.0.1 only
  "app-data",                       # cache: schema files, 3 builds kept; data: recordings,
                                    # sessions, missions, sounds under telemetry/
  "game-data",                      # typed game data for the missions fold
]
```

The plugin registers the `ActionProvider` (section 6) with the host when it starts; no
manifest key names that.

| Capability | What it covers today | Code |
|---|---|---|
| `install` | Channel list, build and version, exe present | `starorg_core::telemetry::eligible`, `game_exe` |
| `user-cfg` | Write and remove `server.game.telemetry.enabled`, the triggers line, the displayinfo line; ledger | `configure_user_cfg`, `contract/real/telemetry.rs:422-524` |
| `game-log` | Tail with rotation, backups for history, head parse for the port | `gamelog/tail.rs`, `telemetry_dial.rs` |
| `game-exe` | Schema at run time; nothing CIG-derived in the repo | `starorg-telemetry/src/schema.rs` |
| `game-port` | Dial only; the plugin listens on nothing | `LoopbackAddr`, `contract/real/telemetry.rs:602` |
| `app-data` | The five folders above, unchanged paths | `starorg_core::storage` (`storage.rs:95-128`) |
| `game-data` | Cooldown table and missions index for the fold | `set_farm_inputs`, `telemetry.rs:1051` |

For compiled-in Rust a trusted capability is a declaration and an audit entry, not a sandbox.
The spec says so in [privacy](../../privacy.md). The value is that the Plugins list shows what
Live telemetry touches, and that the loader has a list to refuse for third parties.

The plugin also uses two things neither the umbrella's list nor the host's `trusted` table
names: the OS keyring slot for a remembered passphrase (`Slot::TelemetryPassphrase`) and the
async runtime. See Open 1.

Sub-switches (triggers, record, Game.log, people, sessions, missions, notifications, port) stay
plugin settings in `[experimental]`, edited on the screens that edit them today. They are not a
manifest `[settings]` form in 2.0.

### 3. States and blocked reasons

The host knows five states (umbrella 3.5). The plugin maps itself onto them with one pure
function over values it already has (`TelemetryStatus`, `contract/telemetry.rs:250`).

```rust
pub enum TelemetryBlock {
    NoChannel,                 // on, but no offered channel carries the telemetry line
    GameTooOld { channel: String, version: Option<String> },   // below 5.0
    NoSchema { reason: String },          // exe missing or unreadable
    Passphrase { tried: Vec<String> },    // source names only, never a value
    NoPassphraseYet,
    Port { log_port: u16, settings_port: u16 },   // unanswered port question
}

// The host computes the state (v2-plugin-host.md section 5). The plugin answers readiness;
// a TelemetryBlock maps to the host's Reason { code, text, fix }.
fn readiness(closed: bool, st: &TelemetryStatus) -> Readiness; // host type
```

| State | When | Text passed to dependents |
|---|---|---|
| `off` | `[experimental] telemetry` is off | "Live telemetry is off" |
| `waiting(NoChannel)` | On; `background_target` (`telemetry.rs:990`) finds no channel and no screen picked one | "Live telemetry: pick a channel" |
| `waiting(GameTooOld)` | The only channel with the line is not offered | "Live telemetry: game older than 5.0" |
| `waiting(NoSchema)` | `LinkStatus::NoSchema` | "Live telemetry: cannot read the game's program file" |
| `waiting(Passphrase)`, `waiting(NoPassphraseYet)` | `LinkStatus::PassphraseRefused`, `NoPassphraseYet` (`starorg-telemetry/src/live.rs:56`) | "Live telemetry: the game refused the passphrase" |
| `waiting(Port)` | `DialView::port_notice` is set (`telemetry_dial.rs:57`) | "Live telemetry: choose which port to use" |
| `running` | On and none of the above | none |
| `failed` | A stream, stale or reader thread ended by panic. Each of the three runs its body under `catch_unwind` and sends `Report::Failed` to the host, so a dead worker is never silent (threat model T13) | "Live telemetry stopped; switch it off and on" |
| `unavailable` | Never for telemetry: it is in every build | none |

Rules

- Game not running is **not** a blocked reason. `GameNotRunning`, `Connecting` and
  `Unreachable` leave the plugin `running`; dependents see `game.running = false`.
- The first three reasons are known with no stream. The last three are known only while a hold
  has the dialer running, and clear at the next connection. With no hold the plugin is
  `running` and idle; the Plugins row says "idle: nothing is using the stream".
- The reason is a typed value plus one English line. The line never holds a handle, a path
  outside the install's channel name, or a passphrase.
- The umbrella names "port in use" as a telemetry reason. Telemetry binds no port; it only
  dials. The port reason here is the unanswered port question. A listening port that is taken
  is the bridge's own reason. See Open 2.

### 4. Holds

Today three mechanisms decide whether the stream runs with the screen closed:

| Today | What it does | Where |
|---|---|---|
| `ScreenHolds` | Set of window labels; last one out stops the stream; a replay is held by one window | `contract/telemetry.rs:1686-1775` |
| `Running.background` + `background_target` | One channel the bridge wants streamed with no screen; picks the channel that carries the line, the running one first | `telemetry.rs:365`, `:990`, `:1978` |
| `telemetry_bridge_sync` | Start, keep or stop that stream after any switch change; `attach` and `detach` so the bridge sees no gap | `contract/telemetry.rs:1440-1487`, `telemetry.rs:2015-2050` |
| `sync_telemetry_on` | Tells the relay the telemetry switch changed | `relay.rs:884`, called at `lib.rs:224` and `contract/real/telemetry.rs:541` |

2.0 keeps the behaviour and counts holds in one place inside the plugin.

```rust
pub enum HoldKind {
    /// A first-party window. Carries the channel the user picked and where its events go.
    Screen { channel: ChannelRef, sink: Sink },
    /// A dependent with `holds = true`, or the binding engine. No channel, no sink.
    Background,
}

pub struct HoldSet { /* holder id -> HoldKind; holder = window label or plugin id */ }

impl TelemetryPlugin {
    fn hold(&self, holder: &HolderId, kind: HoldKind) -> Result<(), TelemetryBlock>;
    fn release(&self, holder: &HolderId);
    fn reconcile(&self);   // the only code that starts, attaches, detaches or stops a stream
}
```

`reconcile` is the old sync with the bridge server half removed. It runs after every hold
change, every configure, every stop and at start-up, one at a time.

| Holds present | Stream | Channel | Sink attached | Recording |
|---|---|---|---|---|
| none | stopped | none | no | no |
| background only | running | `background_target(channels, running)` | no | no |
| screen only | running | the screen's channel | yes | if "Record sessions" is on |
| screen and background | running | the screen's channel | yes | if on |
| a replay playing | replaced by the replay | none | the playing window only | no |

- **The channel choice is not lost.** A background hold never names a channel. The plugin
  picks with `background_target`, unchanged: an offered channel whose `USER.cfg` carries the
  line, the one streaming now first. No such channel means `waiting(NoChannel)` and the hold is
  kept, so the stream starts when a channel is set up.
- **The screen wins.** A screen hold for another channel than the background one streams the
  screen's channel, as today (`telemetry_bridge_sync` returns early while attached). When the
  last screen hold goes and a background hold remains, `reconcile` detaches if the channel is
  the background one (same session number, no gap) and otherwise restarts on it.
- **Replay** keeps today's rule: it replaces the stream for every window and only the playing
  window holds it (`ScreenHolds::only`). Background holders get frames tagged `replay`, which
  each subscriber accepts or not ([v2-signals.md](v2-signals.md)).
- **Who holds** is decided by the umbrella: windows, the binding engine and the bridge hold;
  the relay and the LAN view do not. The host counts the background holders
  (`holds = true` dependents that run, and the binding engine) and calls `demand(held)` on
  the plugin when the set goes empty or non-empty (v2-plugin-host.md section 6). The plugin
  turns `demand(true)` into one `Background` entry in `HoldSet` under the holder name `host`,
  and `demand(false)` into its release.
- `ScreenHolds` stays as the Tauri managed state the window commands use; its methods forward
  to `HoldSet`. `start_for`, `release_for` and `replay_for` keep their signatures.
- `sync_telemetry_on` is called from one place, the plugin's enable and disable path, in place
  of the two call sites today. The relay (a built-in plugin since
  2026-12-23, holding nothing) reads the raw frame as before and still needs a live game
  link of its own.
- After `shutdown` (`Running.closed`) no hold starts anything.

### 5. Masking and the two frame classes

Today the hub keeps the frame unmasked and each consumer masks its own copy
(`telemetry_hub.rs`, `bridge::mask_frame` at `bridge.rs:172`). In 2.0 the plugin masks once and
the bus checks who may read.

| Class | Content | Readers in 2.0 | Grantable |
|---|---|---|---|
| `raw` | The frame as the game sent it | main window, display window, relay (through its own allowlist), LAN view (through its own projection, which also drops the tracked contract, `lan/project.rs:107`) | never |
| `bridge-v1` | `raw` with `MASKED` removed (`actor.state.uec_balance`, `actor.state.player_name`; `bridge.rs:93`), byte for byte what the 1.x routes serve | bridge plugin | never |
| typed families | Catalogue values | bindings, sinks, later third parties | per family; `identity.*` by name |

- `MASKED` and `mask_frame` move from `bridge.rs` into the telemetry module. The bridge calls
  the plugin's function; it no longer decides what is masked.
- `bridge-v1` is built once per frame ([v2-signals.md](v2-signals.md) section 6). Skipping
  the copy while nothing reads it is an optimisation left to S8.
- `bridge-v1` is **not** identity-free. It still carries the six paths in
  `FRAME_SERVED_AS_SENT` (`bridge.rs:98`): ship name, seat, tracked contract, shard id and
  name, game time. That is umbrella Open 10 and is not decided here.
- Typed families are filled from the parsed `Snapshot`, the controls resolver, the alert hub
  and the Game.log view. The plugin sets the class of each value. Text fields of `mission.*`
  are identity class, because a contract title can hold another player's handle
  (`lan/project.rs:14-17`).
- Never published in any class: the People list, entity ids, the passphrase, the dial address
  origin text, and the balance as a typed value outside `identity.*`.
- Every publish carries its source: `game`, `mock` or `replay`. Today that rule is spread over
  the code: the relay is fed by a live game stream only (`telemetry.rs:1358`), a replay fires
  no alerts, the hub hears all three. The tag makes it one rule.

### 6. Actions

Today the caller computes `triggers_active` from config and passes it in
(`TelemetryHost::trigger`, `telemetry.rs:2912-2917`; callers `contract/real/telemetry.rs:787`
and `telemetry_bridge_press`, `contract/telemetry.rs:1575-1584`). In 2.0 neither the origin nor
that flag can be supplied by a consumer.

```rust
// starorg-plugin-host (workspace lints: unsafe forbidden). Fields private, no public constructor.
pub struct Press {
    origin: Origin,          // Ui { window } | ApiClient { plugin } | DeviceInput { device, input, seq } (P4)
    action: String,
    hold_ms: Option<u32>,
    confirmed: bool,
    armed: bool,             // the host read the switches for this press
}

// Implemented by the telemetry plugin, registered with the host when it starts.
pub trait ActionProvider: Send + Sync {
    fn list(&self, armed: bool) -> TelemetryActions;
    fn press(&self, press: &Press) -> TelemetryTriggerResult;
}
```

| Question | Answer |
|---|---|
| Who builds the origin? | The host. The `telemetry_trigger` command asks the service for a `Ui` press with the calling window's label. The bridge plugin holds a handle (`ActionPort`) that can only make `ApiClient` presses under its own id. A `DeviceInput` press (P4) needs a report the host itself read from the device (threat model R25). |
| Who computes triggers-on? | The host, per press, from the saved switches: `[experimental] telemetry` and `telemetry_triggers` (`Settings::triggers_active`, `contract/telemetry.rs:153`). It reads them through the same switch map it uses for plugin switches, so no key moves. |
| What does the plugin check? | Everything the gate checks today: armed, the game's own list, hold range, in flight across all origins, debounce from the game's answer, `DANGEROUS` needs `confirmed` (`telemetry.rs:2934-2957`). |
| Who decides `confirmed`? | The origin's own path, as today: the window's confirm dialog, or the bridge's approved list plus the client's `confirm`. The gate only requires it. |
| What is logged? | The host's audit list gets origin kind, action name and outcome. The Activity line stays (`contract/real/telemetry.rs:790`). |
| Mock and replay? | Unchanged: the mock answers itself, a replay has no game. A press reaches a game only when the stream's source is the game (threat model R32). |
| A press with no answer? | Reported as unknown in the result and the audit line, and never retried. Nothing is queued while the plugin is not `running`; a restart replays no input (threat model R26, T13). |

`TelemetryHost::trigger` and `actions` lose the `triggers_active` parameter and take `&Press`
or `armed` from the provider call. `TriggerGate` does not move.

The app crate is not on the workspace lints: it denies unsafe and allows it in two files
(`app/src-tauri/Cargo.toml:144-150`; `gpu.rs:174`, `update/store_probe.rs:68`). `Press` lives in
the host crate, where unsafe is forbidden. A test pins that no other file in the app crate
carries `allow(unsafe_code)`.

### 7. Publishing after the lock is released

Consistency note. The bus in [v2-signals.md](v2-signals.md) never calls subscriber code:
readers pull on their own threads. So the deadlock described below cannot come from that bus,
and its section 7 publishes with a simpler rule (copy under the lock, publish at the existing
point after it, drop by epoch, hub pushes left under the lock). Assumed in both specs: S8
uses that rule in P1, and the outbox below (LT2) is built only if delivery order across the
stream and Game.log threads must be exact. Where this section says "callback", read "a
subscriber thread right after `changes` returns". Open 10.

The problem, in today's code:

- `forward()` takes the `state` mutex and, still holding it, pushes the link or frame into the
  hub (`telemetry.rs:1277-1278`), runs the alert engine (`:1287`), pushes alerts into the hub
  (`:1292`), and locks the Game.log reader's state for the vehicle (`:1298`).
- The Game.log thread does the same: `hub.set_gamelog` and `hub.push_alerts` under `state`
  (`telemetry.rs:2649-2663`).
- `trigger()` takes `state` three times and again when the press is answered (`:2931`,
  `:2935`, `:2943`, `:2954`). So do `actions`, `current_event` and `control_states` callers.

It works today because the hub is passive: a mutex and a condvar, no callbacks. A bus that
calls subscribers from inside those pushes would run subscriber code under `state`. A
subscriber that presses an action, or reads the current event, then waits on a lock its own
thread holds.

The change: collect under the lock, publish after it, in the order the lock was taken.

```rust
/// Everything one critical section wants to tell the outside. Built under `state`, sent after.
struct Outbox {
    session: u64,
    source: SourceTag,                       // game | mock | replay
    link: Option<LinkStatus>,
    frame: Option<Arc<Frame>>,
    alerts: Vec<Alert>,
    context: Option<ContextView>,
    gamelog: Option<(Arc<GameLogView>, Vec<LogEvent>)>,
    lifecycle: Option<Lifecycle>,            // Begin { source text } | End
}

struct Outlet { queue: Mutex<(VecDeque<Outbox>, bool /* draining */)> }
```

1. Inside the `state` section the code computes as before, then pushes one `Outbox` onto the
   queue. Lock order is `state`, then the queue; the queue lock is held for the push only.
2. After `state` is released the thread drains: pop one item under the queue lock, release it,
   deliver, repeat. One thread drains at a time (the flag); a thread that finds a drain running
   leaves its item for it. Order of delivery is the order of the `state` sections, as today.
3. Delivery, with no telemetry lock held, in this fixed order: hub, bus (`raw`,
   `bridge-v1`, typed families), relay tap, history and latest frame, recorder, window
   sink and LAN tap. The last four are already outside the lock (`telemetry.rs:1350-1381`).
4. Hub and bus pushes carry `session`. A push for a session that has ended is dropped, as the
   relay already does (`RelayTap`, `telemetry.rs:125-129`). `begin` and `stop` send their
   lifecycle item through the same queue, so a late frame cannot land after an end.
5. The wallet balance, server net and vehicle hand-over to the folds stay inside the `state`
   section. They are not publishing and call no outside code.

Guard: `lock(&self.state)` goes through one helper that counts depth per thread; delivery
asserts the count is zero in debug builds and tests. A test subscribes to the bus on the mock
stream and, from inside its callback, calls `press`, `current_event` and `control_states`; it
must finish within a timeout.

A press blocks on the game's answer. A subscriber must not press from inside a delivery
callback in production code; the binding engine queues presses on its own thread
([v2-devices-and-bindings.md](v2-devices-and-bindings.md)). The test above proves only that a
mistake there is slow, not stuck.

### 8. Internal consumers in 2.0

| Consumer | 2.0 | How it reads |
|---|---|---|
| Relay | internal, unchanged | `RelayTap` with `RelayFeed` (`telemetry.rs:114-129`), live game only, its own `Selection` allowlist |
| LAN view | internal, unchanged (assumes umbrella Open 2 does not re-home it) | `LanTap::offer` on every window event (`telemetry.rs:133`), `current_event` |
| Main and display windows | first-party | `Sink`, the `telemetry` event, `raw` |
| Bridge | built-in plugin | a read-only reader over the hub whose frame is `bridge-v1`; see [v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md) section 2.3 |

The bridge and the LAN view also call typed backend methods through
`Weak<dyn TelemetryBackend>` (`bridge.rs:638`, `lan.rs:511`): sessions, usage, missions, ship
capabilities. These stay. They are built-in service traits, not brokered, and never reach a
third-party plugin (umbrella 3.6).

Diagnostics keeps reading `gamelog_handles()` (`telemetry.rs:2844`) to redact handles.

### 9. Screens and commands

- The 42 commands in `TELEMETRY_COMMAND_NAMES` (`contract/telemetry.rs:2046`) keep their names,
  types, mock backends and samples. Moving them behind a generic plugin call would lose the
  sample type check.
- What changes behind them: `telemetry_start`, `telemetry_release`, `telemetry_stop` and the
  replay commands go through `HoldSet`; `telemetry_configure` goes through the plugin's enable
  and disable; `telemetry_trigger` and `telemetry_actions` go through the `ActionService`.
- The three bridge commands and the three display commands stay in the list.
- The sidebar entry stays gated on `telemetry.enabled`. The Plugins list links to the Live
  telemetry settings; it does not copy them.

### 10. Switching the plugin off

One function, two entrances: the Settings switch (`telemetry_configure` with `enabled: false`)
and the Plugins list.

1. The host pauses dependents first and tells the user which ones (umbrella 3.5). Their
   switches stay on. Their background holds are released.
2. `config.toml` is saved with telemetry off. Off always wins, as today
   (`contract/real/telemetry.rs:494-497`).
3. The stream stops, recording goes off, every hold is dropped.
4. The telemetry, triggers and displayinfo lines are removed from the channel that carries
   them, and from every other registered channel (`telemetry_release_others(None)`,
   `contract/real/telemetry.rs:203`). The displayinfo line is left alone when the user set it
   themselves, as today.
5. A `USER.cfg` that cannot be written is a warning in Activity and on the Plugins row. The
   plugin is still `off`. The warning names the file so the user can remove the line by hand.
6. The relay is told through `sync_telemetry_on`.

Stored history (sessions, usage, mission runs, recordings, sounds) stays readable while the
plugin is off. Quitting the app stops the stream and does not touch `USER.cfg`, as today.
Switching on from the Plugins list opens the telemetry setup; it is never one click, because a
channel must be picked and `USER.cfg` is written.

## Tasks

Steps LT1 to LT3 change no behaviour and can ship on 1.x. Ids are `LT` so they do not collide
with the threat ids (T1 to T16) in [v2-threat-model.md](v2-threat-model.md). Goldens come from the mock stream and
the synthetic Game.log lines only.

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| LT1 | M | none | The same harness and the same PR as S1 in [v2-signals.md](v2-signals.md); this row lists what it captures. Golden harness: run the mock stream with a fixed clock and sequence for N frames plus the mock Game.log; capture the outputs below | New goldens committed; test fails on any byte change |
| LT2 | M | LT1 | Only if Open 10 asks for it. `Outbox` and `Outlet`; `forward`, the Game.log thread, `begin`, `stop` and replay publish after `state` is released; session on hub pushes; lock-depth helper | All LT1 goldens unchanged; new re-entrancy test; late-frame-after-stop test |
| LT3 | S | LT1 | `MASKED` and `mask_frame` move to the telemetry module; the bridge calls them | Bridge route goldens unchanged; `FRAME_SERVED_AS_SENT` pin test and LAN canary unchanged |
| LT4 | M | S8 in [v2-signals.md](v2-signals.md), broker H8 | S8 already publishes `raw`, `bridge-v1` and the plain families with a source tag. This task adds what P1 leaves out: `identity.*` is filled, behind the broker's grant check (Open 5) | Golden of the catalogue fill for mock frames; a replay and a mock run produce no relay feed; LT1 goldens unchanged |
| LT5 | S | host types from [v2-plugin-host.md](v2-plugin-host.md) (H3) | `plugin.toml`; `TelemetryBlock`; `readiness` | Table test over every `LinkStatus` and channel case; manifest passes the host's graph test |
| LT6 | M | LT5, H15 in [v2-plugin-host.md](v2-plugin-host.md) | `ActionProvider`; `trigger` and `actions` take the host's `Press` and `armed`; both callers go through the service | Existing gate tests retargeted (`triggers_off_refuses_before_any_request`, `telemetry.rs:3622`); bridge ladder tests unchanged; `compile_fail` doc test that `Press` cannot be built outside the host; unsafe-allow pin test |
| LT7 | L | LT5 | `HoldSet` and `reconcile`; `ScreenHolds` forwards to it; the stream half of `telemetry_bridge_sync` is deleted | Existing window and bridge-stream tests pass unchanged in meaning (`contract/tests_telemetry.rs:1559-1651`, `:2410-2600`); new matrix test for the table in section 4; session number unchanged across detach and attach |
| LT8 | M | LT7 | Plugin trait implemented on a wrapper over `TelemetryHost`; enable and disable through the host; one `sync_telemetry_on` call site | Fake install tree: after disable from the Plugins path no channel's `USER.cfg` has the lines; unwritable `USER.cfg` gives a warning and state `off`; dependents report the provider's reason |
| LT9 | S | LT8 | Exit: the host stops dependents, then telemetry, in place of the hand-written order (`lib.rs:266-276`) | Test that nothing starts after shutdown and the order is dependents first |
| LT10 | S | LT8 | Docs below | Review; frontmatter script run |

What is golden in LT1 (all from the mock):

- the `TelemetryEvent` sequence a window sink receives, as JSON;
- the hub snapshot and its sequence counter after N frames; the hub's alert and event lists;
- every bridge `GET` route body and the first `/events` blocks for that hub state;
- the LAN view's projected event for the same events (feature `lan` in tests);
- the alert sequence with Notifications on, and the empty one with it off;
- recording bytes for the run (memory recorder).

The relay is not fed by the mock, by design. Its check is that `relay/tests.rs` passes
unchanged and that a mock run and a replay feed it nothing.

### Built so far

LT5 in part, with the host's H11 ([plugin host, "Built so far"](v2-plugin-host.md)): the
`plugin.toml` (with `description`, `experimental`, no `min_app`), `readiness_of` with its table
test, and a `Plugin` wrapper whose switch goes through `telemetry_configure`. `TelemetryBlock` is
not a type: the readiness function returns the host's `Reason` codes directly. LT6 to LT9 are not
built: the stream still follows `telemetry_bridge_sync` and the screens' holds, and `demand` does
nothing yet.

## Tests and gates

All gates in [AGENTS.md](../../../AGENTS.md) apply; the ones this work touches most:

- `cargo clippy` and `cargo test` in `app/src-tauri`, both flavours. The `store` build must
  compile with the plugin wrapper; telemetry is in every build.
- Contract: no command or type is renamed. If LT5 adds the blocked reason to a served type, run
  `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app` and commit the samples.
- `cli-deps` and `crates/starorg-cli/tests/no_http.rs`: this spec adds no crate. The CLI and
  `starorg-mcp` must still not reach `starorg-telemetry`, `starorg-signals` or the host.
- `npm run check`, `npm test`, `npm run build`: the screens do not change; they must pass as is.
- Tests that need a real install stay `#[ignore]`. No golden comes from a recording of a real
  session: a real frame holds a handle, a shard and a balance.
- New tests are listed per task above. Fixtures use synthetic values only (mock ship class,
  made-up channel builds, no handle).

## Docs to update when built

- [user guide](../../user-guide.md): Live telemetry appears in the Plugins list; what "pauses"
  means for the bridge and devices; switching off removes the `USER.cfg` lines.
- [privacy](../../privacy.md): the built-in-only capabilities of Live telemetry as a list; the
  two frame classes and who reads them; that a trusted capability is a declaration, not a
  sandbox.
- [telemetry bridge](../../telemetry-bridge.md): masking is done by the telemetry plugin; the
  served bytes are the same.
- [Linux](../../linux.md) and [Windows](../../windows.md): no change expected; check the
  `USER.cfg` and keyring paragraphs still read correctly.
- Release notes: 2.0.0-alpha line "Live telemetry is now a built-in plugin; settings and
  behaviour unchanged; no config key moved". LT2 and LT3 on 1.x need no note (no visible change).
- [live telemetry spec](live-telemetry.md) and [sc-telemetry port](sc-telemetry-port.md): a
  pointer to this spec where they describe `telemetry_bridge_sync` and the trigger entry.

## Open

1. **Trusted capabilities the lists do not name.** The plugin also needs the keyring slot for
   a remembered passphrase and a spawn on the async runtime. Typed game data for the missions
   fold is covered by the host's `game-data`. The host's `trusted` table has no keyring name
   ([v2-plugin-host.md](v2-plugin-host.md) Open 14). Recommendation: add `keyring` there as a
   built-in-only name; treat the runtime as part of being compiled into the app, not a
   capability.
2. **"Port in use" as a telemetry reason.** Telemetry never listens. Recommendation: the
   telemetry port reason is the unanswered port question (`waiting(Port)`); "port in use"
   belongs to the bridge and is worded in its spec. The umbrella's example text changes.
3. **Passphrase refused: `waiting` or `running`?** Designed here as `waiting`, because
   dependents get no data and the user must act. It is only known while something holds the
   stream. Recommendation: keep as designed.
4. **Idle is `running`.** With no hold the plugin shows `running` with "idle" beside it.
   Recommendation: keep five states; do not add a sixth for idle.
5. **`identity.*` values with no reader.** In 2.0 nothing holds an identity grant.
   Recommendation: the plugin fills `identity.*` only while a subscriber with that grant
   exists, so the balance and handle are not copied into the bus for nobody.
6. **Replay and mock on the 1.x bridge.** The hub hears replay and mock frames today and the
   bridge serves them. The umbrella's default is game only per subscriber. Recommendation: the
   bridge plugin accepts all three sources so its output does not change; devices and sinks
   keep the default. Owned by [v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md).
7. **A screen on another channel than the background one.** Today the screen wins and the
   bridge serves that channel while the screen is open. Recommendation: keep; say so in the
   user guide.
8. **Manifest kind.** The umbrella lists device, sink, source and panel. Designed here with
   `kind = ["provider"]`. Recommendation: add `provider` for built-ins that own signal
   families.
9. **Carried from the umbrella, assumed and not decided here:** Open 2 (LAN view not re-homed
   in P2), Open 10 (`bridge-v1` keeps ship name and shard), Open 12 (config keys stay),
   Open 13 (the plugin can be switched off fully, `USER.cfg` lines removed), and the order of
   P1 against the OBS overlay and bridge-parity work (LT1 to LT3 assumed to land first).
10. **Outbox or the simpler rule.** Section 7 here and section 7 of
    [v2-signals.md](v2-signals.md) (its Open 11) design two ways to publish outside the
    `state` lock. Assumed in both: S8's rule in P1; LT2 only if order across threads must be
    exact. Recommendation: start with S8 and let the lock tests (S9) decide. If LT2 is
    dropped, the session number on hub pushes and the late-frame-after-stop test move to S8.
