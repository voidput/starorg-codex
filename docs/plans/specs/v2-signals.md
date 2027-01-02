---
title: "2.x signals: the catalogue and the bus (P1)"
tags: [docs, plans, specs]
status: active
updated: 2027-01-01
---

# 2.x signals: the catalogue and the bus (P1)

Phase P1 of [the 2.x plugin framework](v2-plugin-framework.md). It adds one crate,
`starorg-signals`: a fixed list of named, typed values (the catalogue) and the place they are
published to and read from (the bus). Today's telemetry code fills the bus. P1 ships on 1.x:
no new screen, no new switch, no config key, and no consumer's output changes.

## Scope and non-goals

In scope

- The crate `crates/starorg-signals`: catalogue, value types, bus, rate caps. No I/O, no
  async runtime, no game knowledge beyond the names in the catalogue.
- The first catalogue (version 1), written out below.
- The two frame classes that only built-in code may read.
- A publisher in the telemetry code: `forward()` (`app/src-tauri/src/telemetry.rs:1270`), the
  stale thread (`telemetry.rs:1818`), the Game.log thread (`run_gamelog`,
  `telemetry.rs:2469`) and the stream start and stop paths.
- Golden tests, from the mock only, that pin every existing consumer before the change.

Not in scope (owned elsewhere)

- Grants, manifests, the broker, plugin states and dependencies: `v2-plugin-host.md`.
- Telemetry as a plugin trait, `holds`, the action service: `v2-telemetry-plugin.md`.
- The bridge and the MCP adapter reading the bus: `v2-bridge-and-mcp-plugins.md`.
- Bindings and devices: `v2-devices-and-bindings.md`, `v2-virpil-leds.md`.
- Attack cases: `v2-threat-model.md`.

Non-goals

- No consumer moves to the bus in P1 (assumption, see Open 1). The bridge still reads
  `BridgeHub`; the windows and the LAN view still get `TelemetryEvent`. P1 proves the bus carries the same facts; P2 switches readers.
- No signal can cause a game action. The bus has no call that reaches `TriggerGate`, and no
  value type carries an action name.
- No provider-defined signals. Ids come from the catalogue only; a publish for an unknown id
  is a programming error and fails a test. No third-party plugin fills a family in 2.x:
  `publish` is a built-in-only manifest key (`v2-plugin-host.md`; threat model R23).
- Ship capabilities, sessions, usage and mission history stay typed service calls, not signals
  (umbrella section 3.6, last point).

## Design

### 1. Crate and dependencies

```text
starorg-signals        serde, serde_json, thiserror. std only: Mutex and Condvar.
   ^         ^
   |         +-- starorg-telemetry   new module publish.rs: frame and views -> Batch (pure)
   |
   +-- app/src-tauri   owns the one Bus; wires the publisher; P2: plugin host
```

- `starorg-telemetry` gains a normal dependency on `starorg-signals`. Nothing else in the
  workspace does. `starorg-core`, `starorg-cli` and `starorg-mcp` never link it.
- `[lints] workspace = true`, so `unsafe_code = "forbid"` applies (`Cargo.toml:56-57`).
- The same PR adds the name to the CI `cli-deps` pattern (`.github/workflows/ci.yml:113`),
  to `FORBIDDEN` in `crates/starorg-cli/tests/no_http.rs:11`, to the workspace members and
  dependencies (`Cargo.toml:5`), and to `release-please-config.json`.

### 2. Catalogue

A signal has a stable id, a family, a value kind, a class and a `since` version. The catalogue
is a `static` table compiled into the crate. It exists whether telemetry runs or not, so a
binding or a grant can name an id while the game is closed.

```rust
pub const CATALOGUE_VERSION: u32 = 1;

pub enum Family { Control, Ship, Alert, Mission, Game, Identity }

pub enum Class {
    Plain,
    /// Can name a person, an account or a place in time. Needs its own grant, by exact id.
    Identity,
}

pub enum Kind {
    Bool,
    /// One of a closed list of keys ("UP", "DOWN"). The list is in the catalogue.
    State { keys: &'static [&'static str] },
    Number { unit: Unit, min: Option<f64>, max: Option<f64>, step: f64 },
    Count,
    /// A short list of 0..1 values (shield faces).
    Ratios { max_len: u8 },
    /// Holds while a rule's condition holds.
    AlertLevel { severity: Severity },
    /// Fires and is over. The value is a counter that only goes up.
    AlertPulse { severity: Severity },
    TimeMs,
    Text { max_chars: u16 },
}

pub struct SignalDef {
    pub id: &'static str,          // "control.gear"
    pub family: Family,
    pub kind: Kind,
    pub class: Class,
    pub since: u32,                // catalogue version that added it
    pub verified: bool,            // false: never seen changing in a real session
    pub needs_ship: bool,          // reads NO SHIP outside a vehicle
    pub retired: Option<u32>,      // catalogue version that retired it; reads N/A from then
}
```

Rules

1. An id is never renamed and never reused. A signal that goes away is marked `retired` and
   reads `N/A`. New signals are added with `since = CATALOGUE_VERSION` after a bump.
2. Kind and class never change for an id, with one exception: a class may go from `Identity`
   to `Plain`. Loosening breaks nobody; tightening would break stored grants. So when in
   doubt a new signal starts as `Identity`.
3. `verified` is information, not contract. It may flip without a version bump.
4. A wildcard (`control.*`) never matches an `Identity` signal, whatever its family. This is
   how `mission.*` text fields are covered: they sit in `mission.*` and carry
   `Class::Identity`.
5. Each family has one publisher (section 5). In P1 the telemetry code owns all six.
6. A committed file `crates/starorg-signals/tests/fixtures/catalogue.golden.json` lists id,
   kind, class and since. A test fails on any change that is not an append, a retire or a
   loosened class.

### 3. Values

```rust
pub enum Value {
    /// No stream, a stale stream, or a source this subscriber did not ask for.
    NoData,
    /// The signal needs a vehicle and the player is in none.
    NoShip,
    /// "N/A": this build or ship does not have the field, or the rule is switched off.
    NotAvailable,
    Bool(bool),
    State(State),
    Number(f64),
    Count(u32),
    Ratios(Arc<[f32]>),
    Alert { active: bool, value: Option<f64> },
    Pulse { count: u64 },
    TimeMs(i64),
    Text(Arc<str>),
}

pub struct State {
    pub key: &'static str,   // one of Kind::State.keys
    pub on: Option<bool>,    // two-state groups only
    pub caution: bool,       // a state the pilot normally does not want
    pub pending: bool,       // still settling
}

pub struct Sample {
    pub value: Value,
    pub seq: u64,            // bus sequence number of the batch that last changed it
    pub at_ms: u64,          // Unix ms of that batch
    pub source: Source,
}

pub enum Source { Game, Replay, Mock }
```

- `NoData`, `NoShip` and `NotAvailable` are values. A reader never gets an error for them and
  never has to guess from an empty string. They follow the resolver's existing order: no data,
  then no ship, then absent (`crates/starorg-telemetry/src/controls/mod.rs:865-921`).
- No display text and no colour in a value. `State.key` is the map's own label; colours and
  blink are the binding engine's defaults (`v2-devices-and-bindings.md`).
- Alert text is never a value: a rendered message can hold a contract title. A subscriber
  gets the rule's id (the signal id), its severity (catalogue) and the number that fired it.
- Numbers are rounded to the catalogue's `step` before the change test, so a fuel value that
  jitters in the fourth decimal is not a change.

### 4. The first catalogue (version 1)

151 signals. All have `since = 1`.

**control.\*** (35): one per group of the action-state map
(`crates/starorg-telemetry/data/action_state_map.json`, 35 groups, 15 verified). Kind is
`State` with the group's labels as keys, except `control.g_meter` (`Number`, G). All have
`needs_ship = true` except the two operator signals. `verified` and `caution` come from the
map. A test in `starorg-telemetry` pins this table against `MAP_JSON`: same count, same
labels, same verified flags.

| Signal id | Map group | Map kind | Verified |
|---|---|---|---|
| `control.lights` | `lights` | bool | yes |
| `control.gear` | `gear` | enum | yes |
| `control.vtol` | `vtol` | enum | no |
| `control.transform` | `transform` | enum | no |
| `control.ifcs.g_safe` | `gsafe` | availability | yes |
| `control.ifcs.esp` | `esp` | availability | yes |
| `control.ifcs.proximity_assist` | `prox` | availability | no |
| `control.ifcs.decoupled` | `decoupled` | availability | yes |
| `control.ifcs.speed_limiter` | `speed_limiter` | availability | no |
| `control.ifcs.gravity_comp` | `gravity_comp` | availability | no |
| `control.ifcs.stability` | `stability` | availability | no |
| `control.ifcs.core` | `ifcs_core` | availability | no |
| `control.ifcs.wind_comp` | `wind_comp` | availability | no |
| `control.ifcs.command` | `command` | availability | no |
| `control.master_mode` | `master` | enum | yes |
| `control.power.main` | `power` | bool | no |
| `control.power.shields` | `power_shields` | bool | yes |
| `control.power.thrusters` | `power_thrusters` | bool | yes |
| `control.power.weapons` | `power_weapons` | bool | yes |
| `control.light_amp` | `light_amp` | bool | yes |
| `control.adv_hud` | `adv_hud` | bool | no |
| `control.doors` | `doors` | enum | no |
| `control.door_locks` | `door_locks` | enum | no |
| `control.g_meter` | `gmeter` | value | yes |
| `control.quantum_drive` | `qdrive` | annunciator | no |
| `control.radar` | `radar` | annunciator | no |
| `control.weapons.gimbals` | `gimbals` | bool | yes |
| `control.weapons.magnified_ui` | `magnified_ui` | bool | no |
| `control.weapons.stagger` | `stagger` | bool | no |
| `control.weapons.pip_fade` | `pip_fade` | bool | no |
| `control.weapons.precision_lines` | `prec_lines` | bool | no |
| `control.weapons.pip_lag` | `pip_lag` | bool | yes |
| `control.weapons.pip_single` | `pip_single` | bool | no |
| `control.operator_mode` | `operator` | enum | yes |
| `control.operator_guns` | `operator_guns` | any_bool | yes |

A control signal is the state of the **group**, not of one button. "Lit" depends on which
action a key holds and stays in `action_state` (`controls/mod.rs:847`). The capability gate
(`NO MINING`) is per action too and is not a signal value. `starorg-telemetry` gets one new
public function, `controls::group_state(index, group, frame)`, that shares the path, state
and caution code with `action_state`.

**ship.\*** (30): instrument readings from `Snapshot.ship`
(`crates/starorg-telemetry/src/frames.rs:213`). All `needs_ship = true`. A field that a
control group already reads (gear, lights, master mode, G-safe, the four mapped power
switches) is **not** repeated here: one fact, one id. The two annunciator groups above read
the same field as two of the lamps below; that overlap is kept, because the ten lamps are
one set on a real panel.

| Signal id | Kind | From (`Ship` field) |
|---|---|---|
| `ship.speed` | Number m/s, step 1 | `speed` |
| `ship.vertical_speed` | Number m/s, step 1 | `vsi` |
| `ship.heading` | Number degrees, step 1 | `heading` |
| `ship.altitude` | Number m, step 10 | `altitude` |
| `ship.g` | Number G, step 0.1 | `g` |
| `ship.g_peak` | Number G, step 0.1 | `g_peak` |
| `ship.hull` | Number 0..1, step 0.01 | `hull` |
| `ship.shield` | Number 0..1, step 0.01 | `shield` |
| `ship.shield.faces` | Ratios, at most 8 | `shield_faces` |
| `ship.fuel.hydrogen` | Number 0..1, step 0.01 | `hydrogen_fuel` |
| `ship.fuel.quantum` | Number 0..1, step 0.01 | `quantum_fuel` |
| `ship.boost` | Number 0..1, step 0.01 | `boost` |
| `ship.vehicle_type` | State `ship`, `ground`, `gravlev`, `boat` | `vehicle_type` |
| `ship.class` | Text 64 | `class_name` (a model, not a name the player chose) |
| `ship.lamp.<key>` (10) | State `off`, `nominal`, `minor`, `major`, `unknown`; `pending` = flashing | `lamps`, keys in `LAMP_KEYS` (`frames.rs:144`): `pwr`, `wpn`, `thr`, `shld`, `cool`, `qdrv`, `radr`, `prox`, `hit`, `misl` |
| `ship.countermeasures.decoy` | Count | `countermeasures.decoy` |
| `ship.countermeasures.noise` | Count | `countermeasures.noise` |
| `ship.quantum.state` | State `off`, `idle`, `aligning`, `traveling`, `cooldown` | `quantum.state` |
| `ship.quantum.spool` | Number 0..1, step 0.01 | `quantum.spool` |
| `ship.quantum.calibration` | Number 0..1, step 0.01 | `quantum.calibration` |
| `ship.quantum.eta` | Number s, step 1, unverified | `quantum.eta_s` |

Left out of version 1: the five power switches with no map group, the quantum destination and
distance (never seen in a real frame, `frames.rs:187-192`), and the player's vitals (Open 3).

**alert.\*** (51): one per rule of `crates/starorg-telemetry/data/alerts.default.json`,
`alert.<rule id>`, plus three summaries. Users can change or switch off a rule but cannot add
one, so the rule ids are a closed list. A test pins catalogue against file.

| Signals | Kind | Rules |
|---|---|---|
| 39 frame rules | `AlertLevel`, severity from the rule | `boost_low`, `boost_empty`, `hydrogen_low`, `hydrogen_critical`, `quantum_low`, `shields_low`, `shield_face_down`, `shield_emitters_lost`, `hull_half`, `hull_critical`, `missile_warning`, `hit_warning`, `proximity_warning`, `oxygen_low`, `health_half`, `health_low`, `hunger_low`, `hunger_critical`, `thirst_low`, `thirst_critical`, `radiation`, `radiation_critical`, `body_cold`, `body_cold_critical`, `body_hot`, `body_hot_critical`, `unbreathable`, `gear_overspeed`, `g_load`, `decoys_empty`, `noise_empty`, `crimestat_raised`, `crimestat_high`, `server_fps_low`, `ping_high`, `packet_loss` |
| 12 event rules | `AlertPulse` | `leaving_armistice`, `session_join`, `session_dropped`, `session_hub_down`, `session_hub_up`, `session_queue`, `qt_arrived`, `you_died`, `you_down`, `corpse`, `contract_ready`, `refinery_done` |
| `alert.active.count` | Count | how many level alerts hold |
| `alert.active.severity` | State `none`, `info`, `warn`, `critical` | the worst one that holds |
| `alert.fired` | Pulse | any alert fired (level or event) |

- A level is `active` while the rule is in `AlertEngine::active_now`
  (`crates/starorg-telemetry/src/alerts.rs:924`). `supersedes` applies as it does today.
- A pulse counts up once for each `Alert` the engine returns for that rule. Test alerts
  (`test: true`) and Game.log sounds (`sound_only`) are never published.
- With Notifications Off every `alert.*` level reads `N/A` on the bus. The engine runs all the
  same, and the user's own screens read its result beside the bus (`SignalFeed::screens`,
  `contract::signals::view`). A rule the user
  switched off reads `N/A`. A replay fires no alerts today, so they read `N/A` there too.
  Whether lights should follow alerts with toasts off is Open 5.

**mission.\*** (10): from the missions fold (`MissionsView`,
`crates/starorg-telemetry/src/gamelog/missions.rs:614`). `N/A` while "Missions" is off.

| Signal id | Kind | Class |
|---|---|---|
| `mission.active.count` | Count | Plain |
| `mission.tracked.objectives_done` | Count | Plain |
| `mission.tracked.objectives_total` | Count | Plain |
| `mission.tracked.ends_at` | TimeMs | Plain |
| `mission.tracked.title` | Text 96 | **Identity** |
| `mission.tracked.objective` | Text 160 | **Identity** |
| `mission.cooldown.running.count` | Count | Plain |
| `mission.cooldown.next_ready_at` | TimeMs | Plain |
| `mission.server.health` | State `ok`, `degraded`, `bad`, `unknown` | Plain |
| `mission.server.score` | Number 0..100, step 1 | Plain |

Per-contract timers are keyed by a title, so only the two summaries are signals in version 1.

**game.\*** (15): the stream's own state and the player's context.

| Signal id | Kind | From |
|---|---|---|
| `game.link` | State `off`, `starting`, `connecting`, `waiting`, `streaming`, `stale`, `ended` | hub status strings (`app/src-tauri/src/telemetry_hub.rs:43-49`) plus the stale check |
| `game.running` | Bool | `game.link` is `streaming` |
| `game.channel` | Text 24 | the stream's channel (`LIVE`) |
| `game.mode` | State `offline`, `loading`, `menu`, `onfoot`, `eva`, `pilot`, `gunner`, `crew` | `ContextView.mode` (`crates/starorg-telemetry/src/context.rs:122`) |
| `game.in_ship` | Bool | mode is `pilot`, `gunner` or `crew` |
| `game.on_foot` | Bool | mode is `onfoot` or `eva` |
| `game.locomotion` | Text 24 | `ActorInfo.locomotion` |
| `game.armistice` | Bool | `Place.armistice`, else the Game.log signal |
| `game.crime_stat` | Count, unverified above 0 | `ActorInfo.crime_stat` |
| `game.perf.fps` | Number, step 1, unverified | `ClientPerf.fps` |
| `game.perf.frame_time` | Number ms, step 0.1, unverified | `ClientPerf.frame_time_ms` |
| `game.perf.gpu_time` | Number ms, step 0.1, unverified | `ClientPerf.gpu_ms` |
| `game.net.ping` | Number ms, step 1, unverified | `ServerNet.ping_ms` |
| `game.net.packet_loss` | Number %, step 0.1, unverified | `ServerNet.packet_loss_pct` |
| `game.net.server_fps` | Number, step 1, unverified | `ServerNet.server_fps` |

`game.link` and `game.running` are the only signals that never read `NoData`: with no stream
they read `off` and `false`.

**identity.\*** (7): every one is `Class::Identity`.

| Signal id | Kind | What |
|---|---|---|
| `identity.handle` | Text 64 | the player's own handle |
| `identity.balance` | Number, step 1 | the wallet balance |
| `identity.ship_name` | Text 64 | the vehicle's name as the frame gives it |
| `identity.seat` | Text 40 | the seat label (`ActorInfo.seat`) |
| `identity.shard` | Text 16 | the short shard label |
| `identity.shard_id` | Text 64 | the full shard id |
| `identity.location` | Text 48 | the innermost place name (`Place.name`); see Open 4 |

**In P1 no `Identity` signal is filled.** They are in the catalogue and read `NoData`. Today
these values exist only inside the raw frame and the folds: the balance goes into the
missions fold "and nowhere else" (`telemetry.rs:1302-1304`). Nothing in 1.x may read
identity from the bus, so P1 does not copy it into a second place. Filling starts in P2, when the broker can check a grant
(`v2-plugin-host.md`). Other people's handles (the People panel) are never signals.

**Version 2** (`CATALOGUE_VERSION` 2, 36 signals, all plain, appended; the panels of
[v2-panel-designer.md](v2-panel-designer.md), "Built-in parity", need them). Every value is one the
frame or the Game.log fold already carries: nothing new is parsed. The app's snapshot type did not
grow; what it lacks is read from the frame's own JSON in `publish.rs`, so no stream changed.

| Signals | Kind | Source |
|---|---|---|
| `actor.health`, `.oxygen`, `.food`, `.drink` | Number 0..1 | `actor.vitals` (health is 0..100 there) |
| `actor.heart_rate`, `.body_temperature`, `.gravity`, `.intoxication` | bpm, °C, G, Count | `actor.vitals` |
| `actor.environment.temperature`, `.radiation`, `.breathable` | °C, Number, Bool | `actor.environment` |
| `ship.altitude_radar`, `ship.atmosphere`, `ship.landed`, `ship.cruise` | m, kg/m³, Bool, Bool | `vehicle.state.flight` |
| `ship.boost.engaged`, `ship.boost.critical` | Bool | `instruments.boost` |
| `ship.guns.total`, `ship.guns.ready` | Count | `weapons.weapons[]`: ready and not without power; an empty list is N/A |
| `ship.power.coolers`, `.life_support`, `.sensors`, `.shield_emitters`, `.gravity_generators` | State OFF, ON | the five power switches with no control group; off is a caution, except the gravity generators, which many ships do not have |
| `ship.quantum.distance`, `ship.quantum.progress` | m, 0..1 (unverified) | the distance left; progress counts from the longest distance seen in the jump (`JumpProgress`, one per stream in the feed) |
| `ship.quantum.floor` | State `clear`, `low` | the altitude against `frame.qt_floor`. A word only: the height, with the altitude, would name the body |
| `mission.tracked.present` | Bool | the tracked contract |
| `mission.session.play_time`, `.accepted`, `.completed`, `.not_completed`, `.deaths`, `.disconnects`, `.blueprints`, `.ships_lost` | s, Counts | the session card's counts. No amount: wallet changes stay out |

**Version 3** (`CATALOGUE_VERSION` 3, 81 signals, all plain, appended): Game.log as events, times,
counts and states, `game.log.*`. The folds already read every line behind them; nothing new is
parsed. They read `NoData` while "Read Game.log events" is off, and the contract and blueprint ones
`N/A` while "Missions" is off.

| Signals | Kind | Source |
|---|---|---|
| `game.log.contract_accepted`, `.contract_completed`, `.contract_failed`, `.contract_shared`, `.blueprint_received` | Pulse | the missions fold; failed is only what the game calls failed (not given up, withdrawn or out of time) |
| `game.log.spawned`, `.respawned`, `.ship_destroyed`, `.ship_lost` | Pulse | the spawn and `Vehicle Destroyed` lines; lost is a ship you flew, disabled counts as neither |
| `game.log.quantum_routed`, `.quantum_arrived` | Pulse | your own route and arrival |
| `game.log.armistice_entered`, `.armistice_left`, `.monitored_entered`, `.monitored_left`, `.jurisdiction_changed`, `.refinery_done` | Pulse | the HUD notices; the first jurisdiction on a server is no change |
| `game.log.session_joined`, `.session_left`, `.disconnected`, `.atc_called` | Pulse | the session fold; lines to one ATC within 10 s are one call |
| each of those 21 with `.since` | s | since the newest one, by the log's time; `N/A` before the first |
| `game.log.in_session`, `.place`, `.session_time` | Bool; State `menu`, `game`, `arena`; s | the session fold |
| `game.log.queue_position`, `.ships_nearby`, `.disconnects` | Count | login queue (`N/A` outside it); ships streamed in, no class; disconnects in this Game.log |
| `game.log.last_event` | Text 40 | one of 21 fixed phrases and its number: `Contract accepted (3)` |
| `game.log.watch1` to `watch8`, each with `.count`, `.since`, `.active` | Pulse, Count, s, Bool | the user's log watches; `.count` reads `N/A` when the watch is not set up |

- `gamelog/marks.rs` turns kept events into marks (which, how often, when), `gamelog/watch.rs`
  matches the watches, `publish::LogSignals` makes the batch, once a poll (500 ms) and only when
  something changed. A signal has at most one pulse a poll; `.count` has every match.
- A pulse is news: an event more than 30 s old (a log read from its start) has its time and count
  but no pulse. While a long log is caught up nothing is published. With the game closed, times
  and states read `N/A`; counts stay.
- They do not come from a frame, so a stale stream leaves them (`Publisher::frames_stale`). They
  are in `game.*`, so a wildcard for that family matches them; none can name anything.
- Nothing of it is in the Game.log view the windows, the bridge and the LAN view get, so
  no stream golden changed.

The family `actor` is the seventh. A plugin that reads `game.*` does not get it: it is its own grant.

**Version 4** (`CATALOGUE_VERSION` 4, 18 signals, all plain, appended): the two new alert rules, and the seat's
first eight guns in the game's order, `weapons.weapons[]`.

| Signals | Kind | Source |
|---|---|---|
| `alert.pull_up`, `alert.heart_rate_high` | AlertLevel | the rules of the same names ([telemetry-alerts](../../telemetry-alerts.md)) |
| `ship.gun1.name` to `ship.gun8.name` | Text 48 | the model: the build's name for the class (cached `game-weapons`), else the class tidied ("KLWE Laser Repeater S2") |
| `ship.gun1.state` to `ship.gun8.state` | State `ready`, `not_ready`, `off`, `unknown` | `is_powered` false is off, else `ready_to_fire` |

- The game sends no heat and no ammunition per gun, so no state says so: such a gun reads
  `not_ready`. A slot without a gun reads `N/A`; `ship.guns.total` has how many there are.
- The entity name ends in the number of that one item: it is dropped before anything is published
  as a signal (`starorg-telemetry` `guns.rs`), so the text is a model name and the class stays
  plain. A paired device gets them as other ship data, and its raw frame without that number too;
  the bridge's raw frame keeps the game's own names.

**Version 5** (`CATALOGUE_VERSION` 5, 6 signals, all plain, appended): injuries from Game.log's
HUD notices ([telemetry-injuries](telemetry-injuries.md)).

| Signals | Kind | Source |
|---|---|---|
| `alert.injury_severe`, `alert.injury_moderate`, `alert.injury_minor` | AlertPulse | the rules of the same names ([telemetry-alerts](../../telemetry-alerts.md)) |
| `game.log.injuries` | Text 64 | the parts and tiers shown, worst first: `TORSO T1 · L ARM T3`; words from a fixed list (a part the app does not know reads `OTHER`), so plain; `N/A` when none |
| `game.log.injuries.count` | Count | the parts shown |
| `game.log.injuries.worst` | State `none`, `minor`, `other`, `moderate`, `severe` | the worst severity shown |

- The player's own body, like the vitals: a paired device gets them. A part is no longer shown 30
  minutes after its last notice; respawn, death, the menu and a new log clear them. With the
  game closed they read `N/A`.

**Version 6** (`CATALOGUE_VERSION` 6, 30 signals, all `Class::Identity`, appended): `nav.*`, from the plugin
Navigation ([nav-game-overlay.md](nav-game-overlay.md)): the step, the destination, the way to it and six
places around the pilot. They say where the player is, so no wildcard, stream, light or bridge gets
them; a cockpit window and a paired device get them only through the plugin's own two switches
(`OwnScreens.position`, `telemetry_signals_device`).

**Version 7** (`CATALOGUE_VERSION` 7, 349 signals, 27 appended, a ninth family so the family mask is a
`u16`): `nav.sun`, `nav.sun.rise`, `nav.sun.set`, `nav.sun.day`, the light at the destination,
`Class::Identity` like the rest of `nav.*`; and the family `timers.*` (23 signals, all `Class::Plain`):
the hangars, the vault door, the count and six `timers.nextN` (`name`, `state`, `at`), published by the
app's timers (`app/src-tauri/src/timers/signals.rs`) with Live telemetry on or off
([v21-timers-sounds-links.md](v21-timers-sounds-links.md)). `timers.nextN.name` is free text kept plain
under R19 because its values are a closed list the build defines: the built-in names and "Own
countdown, <length>"; the name the player types is never published (the `PLAIN_TEXT` list of the
catalogue test names them). A paired device gets `timers.*`.

**Version 8** (`CATALOGUE_VERSION` 8, 350 signals, 1 appended): `ship.quantum.destination_kind`, state
`marker`, `world`, `station`, `surface`, `rocks`, `Class::Plain`: what sort of place the jump ends at, from
the destination's name (`crates/starorg-telemetry/src/destination.rs`; method from Stay On Target, MIT). The
name itself is never a signal. `N/A` without a destination. English names; unverified in a real frame.

**Version 9** (`CATALOGUE_VERSION` 9, 362 signals, 12 appended, all `Class::Plain`): when each of the first
six shield faces of the player's own ship starts to recharge, worked out by
`crates/starorg-telemetry/src/shields.rs` (the game sends levels only).

| Signals | Kind | Source |
|---|---|---|
| `ship.face1.recharge` to `ship.face6.recharge` | State `none`, `counting`, `at_least`, `estimate`, `waiting` | after a hit; from nothing (a lower bound); the same by the stock shield although another seems fitted; the time is up and the face has not moved |
| `ship.face1.recharge_in` to `ship.face6.recharge_in` | Number, whole seconds | the time left; `N/A` with `none` and `waiting` |

- One tracker per stream in the app (`SignalFeed`, like the jump's progress), fed with every frame it
  gets and with the frame's own time, so all windows, the overlay and a paired device count alike.
- **A hit** is a fall of a face with both shield switches on and the shield lamp lit, not the same step on
  all faces or all but one (a drain, tuning), not gained by other faces in the same frame beyond what they
  were recharging by (power moved between faces; it also ends the timers of the faces involved), and, on a ship with several faces, with the hit lamp lit or
  the hull losing health at that time. It is shown 0.5 s later, as the lamp goes dark up to that long after
  the first fall of a switch-off. In doubt: `none`.
- **Cleared by** a gap over 1 s, time going back, another ship, seat or number of faces, no ship, the
  shields without power; then nothing starts for 1.5 s. `waiting` ends after 60 s.
- **How long**: `DamagedRegenDelay` and `DownedRegenDelay` of the ship's stock shields in the build's game
  data (in memory, else read from the cache on a thread of its own when a frame first has shield faces, and only
  the shields kept; never an extraction); none when they differ or are not read. The median of the last five waits
  measured on a ship (4 to 15 s, not spoiled by a hit, power, a gap or a face falling as this one rises) replaces
  the first. A wait more than 1 s from that median (another shield fitted, or something unseen) leaves no number
  until the next one: if the two agree they replace the rest, else the old median holds. The second is then
  the stock shield's if the measured one is its own (0.35 s), else that of the one shield of that size it
  fits (0.2 s), else the stock one as `estimate`. Measured values stay in memory, per ship, until the app
  closes or the stream's source or channel changes.
- They go where `ship.shield` goes: windows, the stream overlay's panels that draw them, a paired
  device, plugins allowed to read `ship.*`. No field was added to the frame, so the bridge's frame and
  the stream overlay's bar are as before.

**Version 10** (`CATALOGUE_VERSION` 10, 365 signals, 3 appended, family `control`, `Class::Plain`, need a ship):
what this app itself last sent for switches the game does not report (`crates/starorg-telemetry/src/sent.rs`).

| Signal | Kind | Set by |
|---|---|---|
| `control.sent.doors` | State `NONE`, `OPEN`, `CLOSED` | `v_open_all_doors`, `v_close_all_doors` |
| `control.sent.door_locks` | State `NONE`, `LOCKED`, `UNLOCKED` | `v_lock_all_doors`, `v_unlock_all_doors` |
| `control.sent.vtol` | State `NONE`, `ON`, `OFF` | `v_vtol_on`, `v_vtol_off` |

- **Never what is so.** `control.doors`, `.door_locks` and `.vtol` stay the game's own, unverified. `verified` is
  true here because the app knows what it sent; every screen words it as "Last sent".
- **Recorded in one place**, `TelemetryHost::trigger`, which every press goes through (PC, paired device, bridge), and
  only after the game answered `OK`. It is published at once and with every frame.
- **The game's blind toggle** of the same switch, no answer or an unclear one: back to `NONE`. Refused or `FAILED`: as before.
- **Kept for one seat** (vehicle by its entity name, role, seat name) **on one stream**: another ship or seat, standing up, a stale or
  lost link, stop, a new stream and the app's start forget it. The answer to a press begun before that is dropped.
  In memory only, in no file and no log; a replay reads `NONE`.

### 5. The bus

One `Bus` per app process. It keeps the latest `Sample` of every catalogue id and tells
subscribers which ids changed. It never calls subscriber code.

```rust
impl Bus {
    pub fn new() -> Self;
    /// One publisher per family; a second claim is an error (checked again by the P2
    /// manifest test).
    pub fn publisher(&self, owner: &'static str, families: &[Family])
        -> Result<Publisher, ClaimError>;
    pub fn subscribe(&self, select: &Selector, opts: SubOptions, access: &dyn Access)
        -> Result<Subscription, SubscribeError>;
    pub fn latest(&self, id: SignalId, sources: Sources) -> Sample;
    pub fn seq(&self) -> u64;
}

impl Publisher {
    /// A new stream. Every signal of this publisher's families goes to NoData.
    pub fn begin(&self, source: Source) -> Epoch;
    /// One consistent cut (all values of one frame). Dropped whole if `epoch` is not current.
    pub fn publish(&self, epoch: Epoch, source: Source, at_ms: u64, batch: Batch);
    /// The stream went stale: frame-derived signals go to NoData.
    pub fn stale(&self, epoch: Epoch);
    pub fn end(&self, epoch: Epoch);
}

pub struct SubOptions {
    pub sources: Sources,      // default: Game only
    pub max_hz: f32,           // numeric signals; default 2.0, clamped to 10.0
}

impl Subscription {
    /// Blocks the caller's own thread. Returns the signals that changed since the last
    /// call, each with its latest sample, or an empty list on timeout.
    pub fn changes(&self, timeout: Duration) -> Vec<(SignalId, Sample)>;
}
```

**Sequence number.** One counter for the bus. It goes up once per accepted batch, so all
values of one frame share a `seq`. A sample keeps the `seq` of the batch that last changed
it. A reader that saw `seq = n` and asks again gets only what changed after `n`. This is the
hub's `wait_change` model (`telemetry_hub.rs:557`) with the change set added.

**Epochs.** `begin` returns a rising number, as `Running::session` does. A batch that
arrives with an old epoch is dropped. `forward()` checks the session under its lock and
publishes after it, so a frame of an old stream can arrive after the next stream began.

**Change streams and rate caps.** Each subscription holds one dirty bit per catalogue id and
a `Condvar`. `publish` compares each value with the stored one, stores it, sets the bits and
wakes the waiters. There is no queue, so a slow subscriber costs nothing and always reads
the latest value.

| Kind | Delivery |
|---|---|
| `Bool`, `State`, `Count`, `AlertLevel`, `Text`, `TimeMs` | on change, at once |
| `AlertPulse`, `Pulse` | on change, at once; the counter shows how many were missed |
| `Number`, `Ratios` | on change after rounding to `step`, at most `max_hz` per signal (default 2, limit 10 = `UI_HZ`, `frames.rs:22`); the last value is always delivered |
| frame classes (section 6) | every frame, latest wins |

**Sources.** Every batch carries `Game`, `Replay` or `Mock`; a sample keeps it. A subscriber
that did not list a sample's source reads it as `NoData` and is not woken for it. The default
is `Game` only, so a replay or the mock generator lights nothing unless asked. The Game.log
reader publishes with its own source (`Mock` for the synthetic lines, `Game` for a channel's
log), separate from the frames' source.

**Access.** `subscribe` takes an `Access` value and asks it per id. P1 ships two: tests use
`AllowAll`; the app uses `PlainOnly`, which refuses every `Identity` id. The broker's
implementation arrives in P2 (`v2-plugin-host.md`). The bus checks; it does not decide.
Dependencies do not widen what `Access` allows.

**Locks.** `publish` takes the bus's own lock, swaps values, sets bits, releases, then
notifies. It runs no code it was handed. Rules:

1. A publisher calls `begin`, `publish`, `stale` and `end` with none of its own locks held.
   For `forward()` that is after line 1349.
2. A subscriber reads on its own thread and may take any lock it likes after `changes`
   returns.
3. The bus lock is a leaf: nothing is locked while it is held.

A press takes the telemetry state lock (`telemetry.rs:2931`). Because no subscriber runs on
the publisher's thread, a subscriber that reacts to a value can never hold up or deadlock
the stream. It also cannot press anything: the crate has no action type. A panic in a
subscriber stays on the subscriber's thread and never reaches the provider (threat model T13).

### 6. Frame classes (built-in only)

Two payloads ride the bus beside the typed signals. They are not in the catalogue and have no
signal id. Only a built-in manifest can name them (`frames = ["raw", "bridge-v1"]`, a
built-in-only key in `v2-plugin-host.md`), and no `Access` can grant them.

```rust
pub enum FrameClass {
    /// The frame as the game sent it. Main window, display window.
    Raw,
    /// The frame as the 1.x bridge serves it: `mask_frame` applied, nothing else.
    BridgeV1,
}

impl Publisher { pub fn frame(&self, epoch: Epoch, source: Source, raw: FramePair); }
impl Bus      { pub fn frames(&self) -> FrameTap; }   // not part of the plugin API
```

- `FramePair` is two `Arc<serde_json::Value>` made once per frame: the raw value, and a copy
  with `bridge::mask_frame` applied (`app/src-tauri/src/bridge.rs:172`, the two keys in
  `MASKED`, `bridge.rs:93`).
- `BridgeV1` is **not** identity-free. It keeps what `FRAME_SERVED_AS_SENT` lists
  (`bridge.rs:98-105`): ship name, seat, tracked contract, shard, game time. That is the
  umbrella's open decision 10; this spec only makes the class exact and hard to reach.
- "Byte for byte" means: serialising the `BridgeV1` value gives the same bytes as the `frame`
  member of `/api/snapshot` today, which masks its own serialised copy (`bridge.rs:444-463`).
  It is the same function on a clone of the same value; a golden test holds it.
- `FrameTap` is reached through `Bus::frames()`. The plugin API crate never re-exports it and
  no host function for tier 2 or tier 3 wraps it. For compiled-in Rust this is a rule kept by
  review and by one test that greps the plugin API for the type, not a sandbox; see
  `v2-threat-model.md`.

### 7. How today's code publishes

A new pure module `crates/starorg-telemetry/src/publish.rs` turns views into a `Batch`. The
app only calls it and hands the batch to the bus.

```rust
pub fn frame_batch(frame: &Frame, context: &ContextView, holding: Option<&[String]>,
                   fired: &[Alert]) -> Batch;      // control, ship, alert, game (frame part)
pub fn gamelog_batch(view: &GameLogView, missions: Option<&MissionsView>) -> Batch;
pub fn link_batch(status: &str, channel: Option<&str>) -> Batch;
```

| Where today | What happens there now | What P1 adds |
|---|---|---|
| `TelemetryHost::begin` (`telemetry.rs:1246`, `hub.begin`) | new session number, hub reset | `publisher.begin(source)` after the caller drops the state lock; `game.link = starting` |
| `forward()`, under the lock (`telemetry.rs:1271-1348`) | hub push, alerts, context, folds | copy out `active_now()` and the context for the batch. Nothing is published here |
| `forward()`, after the lock (`telemetry.rs:1349`) | usage, history, recorder, sink | `publisher.frame(..)` and `publisher.publish(frame_batch(..))`. |
| status events in `forward()` (`telemetry.rs:1277`) | `hub.set_link` | `link_batch` after the lock |
| stale thread (`telemetry.rs:1818`, `stale_context`, `telemetry.rs:619`) | clears `active_now`, advances context | `publisher.stale(epoch)`; `game.link = stale` |
| Game.log thread (`telemetry.rs:2648-2670`) | `hub.set_gamelog`, event alerts | after its lock block: `gamelog_batch`, and pulses for the event alerts |
| ready alerts (`telemetry.rs:2616-2628`) | `hub.push_alerts` | pulse `alert.contract_ready` |
| replay frames (`telemetry.rs:2246`) | `hub.push_frame` | the same two calls with `Source::Replay` |
| stop (`telemetry.rs:1971-1972`) | `hub.set_gamelog(None)`, `hub.end` | `publisher.end(epoch)`; `game.link = ended` |

What does **not** change in P1:

- `BridgeHub` keeps its fields, its lock, its `seq` and every method. Its pushes stay where
  they are, under the state lock; the hub runs no outside code, so that is safe. The bridge
  routes, the SSE pump (`bridge.rs:895-930`) and `/api/control-states` read the hub as today.
- `deliver_event` (`telemetry.rs:133`), the `Sink`, the LAN tap,
  history, the recorder and the alert delivery path are untouched.
- No contract type, command or sample changes. No `config.toml` key is read or written.

So in 1.x the bus is filled and nobody outside tests reads it. That is the point of the
phase: the catalogue and the publisher can be checked against the live consumers before any
of them depends on it.

Cost: one extra resolve of 35 groups and about 60 reads per UI frame (10 Hz), and one extra
masked copy of the frame. No subscriber, no wake.

### 8. Manifest shape (illustration)

Owned by `v2-plugin-host.md`; shown so the selector and source rules have a concrete form.

```toml
[capabilities]
signals = ["control.*", "alert.*", "game.link", "identity.shard"]   # identity by exact id
signal_sources = ["game"]   # default; add "replay" or "mock" to see them
```

`max_hz` has no manifest key in api `"1"`: the host subscribes with the default (2) unless
first-party code asks for more (Open 10).

## Tasks

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| S1 | M | - | Golden harness in the app crate: a fixed list of frames from `starorg_telemetry::mock::frame` at fixed times, synthetic Game.log lines (`gamelog/mock.rs`), a fixed clock. Capture bridge route bodies and SSE order, the LAN projection, the alert sequence, the `TelemetryEvent` stream. One harness for the three specs: the capture list is LT1 in `v2-telemetry-plugin.md`, the bridge route files are B1 in `v2-bridge-and-mcp-plugins.md` | New tests pass on the tree before any other task; goldens committed |
| S2 | S | - | Crate `starorg-signals`: `SignalDef`, `Kind`, `Class`, `Value`, `Sample`, `Selector`. Workspace member, lints, `cli-deps` pattern, `no_http.rs`, release-please entry | Gates; `cli-deps` job fails when the CLI is made to depend on it (tried once, not committed) |
| S3 | M | S2 | The version 1 table and `catalogue.golden.json`; append-only test; id format test (lower case, dots, no reuse) | Unit tests |
| S4 | M | S2 | `Bus`, `Publisher`, `Subscription`: latest value, `seq`, epochs, dirty bits, sources, `max_hz`, single owner per family, `Access` | Unit tests listed under Tests |
| S5 | S | S4 | `FrameClass`, `FramePair`, `FrameTap` | Unit tests; type absent from the crate's plugin-facing prelude |
| S6 | M | S3 | `controls::group_state` in `starorg-telemetry`, sharing code with `action_state`; pin tests catalogue against `MAP_JSON` and `alerts.default.json` | Existing `controls/golden.json` vectors unchanged; new pin tests |
| S7 | M | S4, S6 | `publish.rs`: `frame_batch`, `gamelog_batch`, `link_batch`, pure | Table tests on mock frames: no frame, no vehicle, absent field, stale |
| S8 | M | S1, S5, S7 | Wire the publisher: begin, frame, stale, Game.log, replay, end. One shared `Arc` for the raw frame | S1 goldens unchanged; parity tests (below) |
| S9 | S | S8 | Lock tests and the epoch race test | Tests under Tests |
| S10 | S | S8 | Docs: this spec to `active`, AGENTS.md layout row, index notes | `scripts/obsidian_frontmatter.py` check; links resolve |

S2 to S7 touch no existing behaviour and can merge one by one. S8 is the only task that edits
`telemetry.rs`.

### Built so far

S2, S3, S4 and S5 are built in `crates/starorg-signals`. Nothing publishes to the
bus and nothing reads it yet. The code differs from the sketches above in these points:

- `Publisher::begin`, `stale` and `end` take `at_ms`, so a reset sample has a time.
- `Publisher::stale` takes the families to clear. The bus does not know which signals come
  from a frame; the publisher does (S7 passes `Control`, `Ship` and what else it fills from a
  frame).
- A pulse is counted by the bus: `Batch::pulse(id)`. A publisher cannot set a count.
  `Kind::Pulse` is added for `alert.fired`, which has no rule behind it. Pulse counters are
  not reset by `begin`.
- A value of the wrong kind, or for a family the publisher does not own, is stored as `N/A`
  or dropped and counted in `Bus::rejected()`. Tests hold the count at zero.
- A reader that did not ask for a sample's source reads the signal's first value, which is
  `NoData` for all but `game.link` (`off`) and `game.running` (`false`).
- The first `changes()` call of a new subscription returns every selected signal, so a
  device starts from the current state.
- The map's `...` label (VTOL and transform while moving) is the key `MOVING`. Master mode
  spooling and a flashing lamp are the `pending` flag, not keys. IFCS assists use `OFF`,
  `ARMED`, `ON`; the two annunciator groups `OFF`, `NOM`, `MINOR`, `MAJOR`. S6 pins these
  against the map.
- `FrameTap` has `latest(class)` and `next(class, after, timeout)`.

S6 and S7 are built in `crates/starorg-telemetry` (`controls::group_state`,
`publish.rs`). Still nothing calls them outside tests. Differences from the sketches:

- `group_state(group, frame)` takes the group, not an index and a name, and returns
  `NoData`, `NoShip`, `Absent` or `Known { state, caution }`. `action_state` uses the same
  path and vehicle helpers; a test holds the two to the same text for every mapped action.
- `frame_batch(index, FrameInput)` takes one input struct. Alerts come as
  `Option<AlertInput { rules, holding, fired }>`: the rules are needed to tell a rule the
  user switched off (`N/A`) from one that does not hold.
- A level alert carries no number yet (`value` is always `None`). The engine keeps a rule's
  reading only inside the alert it fires, so it would show for one frame.
- With the engine off, level alerts and the two summaries read `N/A`; a pulse keeps its count.
- `gamelog_batch` became `mission_batch(missions, cooldowns, now_ms)`. Nothing else from
  Game.log is a signal. `game.armistice` is written by `frame_batch` only: the frame's value,
  else the Game.log flag the caller passes in (`log_armistice`).
- `mission.cooldown.running.count` counts cooldowns not yet past their firm bound;
  `next_ready_at` is the soonest of those bounds (the estimate when there is no bound).
  `mission.server.score` reads `N/A` while the health level is `unknown`.
- `link_batch` takes a `Link` enum, not the hub's status text. S8 maps the text.
- `publish::FRAME_FAMILIES` (control, ship, alert, game) is what `Publisher::stale` clears.
  That resets `game.link` too, so S8 publishes `link_batch(Link::Stale, ..)` right after.
- A state the catalogue does not list (a new enum value in a newer game build) reads `N/A`.
- Bus fix found by these tests: a number rounded to a step below 1 is now exact (`0.82`,
  not `0.8200000000000001`).

S1, S8 and S9 are built in the app crate. The bus is filled by every live stream, mock
stream and replay; nothing outside tests reads it.

- S1: `app/src-tauri/src/telemetry/golden.rs`, goldens in
  `app/src-tauri/tests/fixtures/{bridge-v1,live-telemetry}/`. It drives the real `forward()`
  with 400 mock frames. Not driven: the Game.log reader thread (wall clock throughout; its
  emit block is repeated in the harness), the replay path, the missions fold.
- S8: `app/src-tauri/src/signal_feed.rs` (`SignalFeed`) holds the bus and the one publisher.
  `TelemetryHost` calls it where it calls the hub. The goldens did not change.
- `begin` and `stop` call the feed **under** the state lock, not after it as section 7 says.
  The feed and the bus run no outside code, so this is as safe as the hub's pushes, and it
  closes a race: a frame of the old stream that is still on its way is dropped by its session
  number. Frames, link changes, stale and Game.log alerts are published after the lock.
- The frame's batch is **built** under the state lock (it reads the alert engine and the
  context there) and published after it.
- `Publisher::end` is not used on stop. Stop clears every family and then publishes
  `game.link = ended`, which needs a live epoch; the next `begin` starts a new one.
- A link status other than `Connected` clears the frame signals at once (`game.link` reads
  `connecting` for a failed attempt that is retried, `ended` for one that is not).
- A replay publishes with `Source::Replay`, alerts `N/A`, and the mode read from the frame
  alone (a replay has no context tracker).
- `mission.*` is wired: the Game.log reader hands the missions view and cooldowns it already
  builds for the panels to `mission_batch` (`SignalFeed::missions`) at most every 2 s, while
  "Missions" is on. No new parsing. `game.armistice` falls back to the Game.log flag; event
  alerts and the "contract is back" alert pulse.
- S9: `app/src-tauri/src/telemetry/signal_parity.rs`: parity on the 400 frames (control
  text, alert levels, `Raw`, `BridgeV1` against the hub's masked frame, link), the privacy
  canary, an old session's frame, and a subscriber that takes the state lock during 1000
  frames.

Gates run for these steps: `cargo fmt --check`, `cargo clippy --workspace --all-targets`,
`cargo test --workspace`, the app crate's clippy and tests with `--features store`, the
`cli-deps` tree check. Not run: `cargo deny`, the UI gates, and
`scripts/gen-notices.sh --check` (it needs `npm ci` in `app/`).

## Tests and gates

Gates from AGENTS.md that apply: `cargo fmt`, `cargo clippy --workspace`, `cargo test
--workspace`, the app crate's clippy and tests (default and `--features store`), `cargo
deny` (no new third-party crate is expected), `scripts/gen-notices.sh --check` (lock file
gains one workspace entry), the `cli-deps` job. The UI gates run but nothing in `app/src`
changes. No contract change, so no sample regeneration; `samples_match_the_committed_file`
must stay green untouched. `OUTPUT_VERSION` and `PROFILE_SCHEMA` are not touched.

New tests

- Catalogue: append-only against the golden; every id unique; every wildcard skips
  `Identity`; every `Text` signal is `Identity` except the named closed-vocabulary ones
  (Open 9; threat model R19); control table equals the map (35 groups, labels, 15 verified); alert table
  equals the rules file (48 rules, severities).
- Bus: a batch is one `seq`; an old epoch is dropped; `begin` resets to `NoData`; a second
  claim on a family fails; a subscriber without `Replay` reads `NoData` and is not woken;
  `max_hz` holds and the last value still arrives; a pulse counts every fire; `PlainOnly`
  refuses each `Identity` id by name and by wildcard.
- Locks: a subscriber thread that takes a mutex the publisher also uses, while the publisher
  publishes 1000 batches, finishes inside a timeout. A publish with no subscribers does not
  block.
- Parity (S8), on the S1 frames: for every mapped action, the bus value of its group gives
  the same text as `/api/control-states` for that action, except capability-gated rows;
  `alert.*` levels equal `active_now`; the `BridgeV1` value serialises to the bytes of
  `/api/snapshot`'s `frame`; `Raw` equals the frame the `Sink` got; `game.link` follows the
  hub status.
- Privacy canary: after a run with a synthetic handle, balance, ship name and shard in the
  frames, no typed sample on the bus contains any of them and `identity.*` reads `NoData`.
  The `BridgeV1` value holds neither the handle nor the balance. (`Raw` holds all four; that
  is what it is.)

Golden: the S1 captures and `catalogue.golden.json`. All come from the mock and synthetic
lines. A recording of a real session is never a fixture.

## Docs to update when built

- `AGENTS.md`: a layout row for `crates/starorg-signals`, and the crate in the "never
  depends" wording for the CLI and MCP.
- [CI](../../ci.md) and [release](../../release.md): the new name in the `cli-deps` rule.
- [Telemetry controls](../../telemetry-controls.md): one paragraph that each group also has
  a signal id, with the table's location.
- `docs/Home.md` and `docs/README.md`: index lines for this spec.
- Not changed in P1: [user guide](../../user-guide.md), [privacy](../../privacy.md),
  [Linux](../../linux.md), [Windows](../../windows.md). Nothing a user can see or switch is
  added, and no identity value is held in a new place. Release notes: one line under
  internal changes, no user-facing entry.

## Open

1. **Does any consumer read the bus in P1?** Designed as: no; P1 publishes and proves parity,
   the bridge is the first reader in P2. Recommendation: keep it that way. The only shipped
   outside consumer is the bridge, and moving it in the same release as the bus puts two
   risks in one step.
2. **Signal ids for the control groups.** The table renames some map ids
   (`power_shields` to `control.power.shields`, `gsafe` to `control.ifcs.g_safe`). Ids are
   frozen at the first 2.0 alpha. Recommendation: the owner reads the table once before S3
   merges; after that, add only.
3. **Player vitals** (health, oxygen, heart rate, hunger, thirst, `frames.rs:195`) have no
   family in the umbrella. Recommendation: leave them out of version 1; the vitals alerts
   cover the light-a-lamp case. Add an `actor.*` family in a later catalogue version if a
   sink asks for numbers. **Done in version 2** (panel designer parity): see section 4,
   "Version 2".
4. **Is location identity?** The umbrella lists handle, ship name, shard and balance. A
   place name alone names nobody, but with a shard it finds a player. Recommendation:
   `identity.location` as designed, and `game.armistice` plain. A class can be loosened
   later; it cannot be tightened.
5. **Alerts with Notifications Off.** (The user's own screens get them since 2.0; the lights do
   not yet.) P1 mirrors the engine: off means `N/A`. A user who
   wants LEDs but no toasts gets nothing. Recommendation: keep P1 as is; in P3 let an active
   alert binding keep the engine evaluating without delivering toasts
   (`v2-devices-and-bindings.md`).
6. **Master mode and gear appear only under `control.*`**, though the umbrella's table gives
   master mode as a `ship.*` example. Recommendation: one id per fact, as designed.
7. **Order against the OBS overlay and bridge-parity work** (umbrella section 9).
   Recommendation: S1 to S7 can land any time; S8 edits `forward()` and should land when no
   other branch has that function open.
8. **The 1.x bridge frame carries ship name and shard** (umbrella open decision 10). Not
   decided here. Designed under "keep as is in 2.0": `BridgeV1` is exact and built-in only.
9. **Three `Text` signals are `Plain`:** `ship.class`, `game.channel`, `game.locomotion`.
   The threat model (R19) makes every free-text field `Identity`. Assumed here and there:
   these three are values from a closed or build-defined list, not free text, and sit on an
   exception list the catalogue test pins. Recommendation: the owner confirms `ship.class`
   (with a shard and a time it narrows down a player); if in doubt it starts as `Identity`
   (rule 2).
10. **`max_hz` in the manifest.** `v2-plugin-host.md` has `signal_sources` and no rate key.
    Assumed: no key in api `"1"`; the default of 2 applies to every plugin subscription.
    Recommendation: add a key only when a sink asks for more.
11. **How the publisher gets outside the lock.** This spec: copy under the lock, publish at
    the existing point after it, drop by epoch; `BridgeHub` pushes stay under the lock (the
    hub runs no outside code). `v2-telemetry-plugin.md` section 7 designs an outbox queue
    that also moves the hub pushes out. Assumed in both specs: S8 uses the rule here, because
    this bus never calls subscriber code; the outbox (LT2) is built only if delivery order
    across the stream and Game.log threads must be exact. Recommendation: start with S8 and
    let the S9 lock tests decide.
