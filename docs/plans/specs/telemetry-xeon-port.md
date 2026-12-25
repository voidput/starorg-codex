---
title: "Live telemetry page: more live info (ship, location, farm, session, long-term stats)"
tags: [docs, plans, specs]
status: active
updated: 2026-12-22
---

# Live telemetry page: more live info (ship, location, farm, session, long-term stats)

Written 2026-12-20 from a read of this repo at `origin/dev` `08a2f71` and of three read-only
references by the same owner: the OpenXeonEdge plugins (`sc-telemetry/parse.py`,
`sc-missions/parse.py`; "OXE" below), the sc-telemetry bridge (`sctelemetry/missions.py`,
`statsdb.py`, `gamelog.py`; "BR" below) and its docs (`docs/telemetry/api-reference.md`,
`gamelog-catalog.md`). Ideas and rules are ported and written fresh here; no code, game data or
player data is copied. The app still reads the game's gRPC frame and `Game.log` itself and does
not talk to the bridge. Nothing here is built yet.

Four packages, built in this order on one branch (`feat/telemetry-xeon-port`), each one
compiling, passing tests and usable alone:

| Package | What | Where it shows |
|---|---|---|
| A | Ship and location values the frame already carries | Now tab, glance bar |
| B | Farm rows, cooldown stages, the "contract is back" alert, quiet mode | Missions tab |
| C | One session card, a session timeline, server values | Events tab, renamed Session |
| D | Long-term totals, ships flown, the away view | Stats tab, Now tab |

## Rules for every package

- **No new line pattern without a source.** Each new `Game.log` pattern below names the BR
  line it comes from and gets a synthetic test line shaped after it (fake ids, fake names).
  A frame field is read by its proto path; one the reference never saw in a real frame is
  marked `UNVERIFIED` in a code comment and is hidden when absent.
- **Missing is hidden or "unknown", never 0.** `num()` in `frames.rs` stays the one number
  rule (not finite or `|v| > 1e30` is `None`). A field the build's schema lacks is absent from
  the JSON (`json.rs` writes every no-presence field of a set message, so inside a present
  message a 0 is a real 0).
- **Rust and TS stay in step.** Every new Rust field gets its TS twin in
  `app/src/lib/contract/telemetry.ts`; `snapshotFromRaw` (TS) mirrors `Snapshot::from_json`
  (Rust); `samples.gen.json` is regenerated (`contract/tests.rs` `samples()`), and
  `ts_mirror_lists_every_variant_and_command` covers each new enum and command.
- **The mock shows everything.** `crates/starorg-telemetry/src/mock.rs` (frames),
  `gamelog/mock.rs` (lines), `contract/mock_telemetry.rs` and
  `app/src/lib/contract/mock-telemetry.ts` produce every new field. Mock names are plainly
  fake ("Mock Station"); no real place, ship stat or player.
- **Money.** The wallet balance is never stored, served or shown. Payout amounts stay in
  memory (`wallet::Payouts`); `runs.json` keeps no amount. Nothing in this spec changes that.
- **Relay and bridge do not grow.** `relay::gamelog_feed` stays the same allowlist and the
  relay crate's group filter is untouched. The bridge builds its JSON by hand, so new view
  fields do not reach it; the one served struct is `ServerHealth` (`/api/missions`), which
  gets no new field (only its score and reasons can change, package C). New `EventData`
  variants are skipped in `telemetry_hub::log_event_parts`. The `relay` cargo feature stays
  out of `default`.
- **UI text**: plain words, no em dashes, colour never the only signal, both themes, no
  clipping at the 520 px container width, every new control reachable by keyboard.
- **Existing traps kept**: a corpse item list alone is not your death; one disconnect can log
  twice (2 s dedupe, `session.rs`); `tracked_contract` often has only `revision`.

## Page layout

Six tabs stay six. One is renamed; nothing new is added to the tab list.

| Tab (id) | Today | After |
|---|---|---|
| Now (`now`) | Cockpit, Alerts, History | Cockpit with a place line, a quantum strip (only while it has something to say), the ten lamps, more readouts; Alerts with "Holding now"; History in three groups of four graphs. Away body when not in the game world (D) |
| Actions (`actions`) | unchanged | unchanged |
| Missions (`missions`) | health line, open contracts, cooldowns, recent runs, earnings, server | Contracts only: health line (links to Session), Farming now, open contracts, cooldowns with stage and window bar, recent runs. Earnings and server move to Session |
| Session (`events`, label was "Events") | Events list, People | Session card, Server card, one timeline with a Highlights / All log events switch, People |
| Stats (`stats`) | mission stats, shard sessions | plus a Playtime card and a Ships card |
| Recordings (`recordings`) | unchanged | unchanged |

The tab id `events` and its saved value (`starorg.telemetry.tab`) do not change; only the
label ("Session") and hint ("This session, the server, events and people") do.

**Glance bar** (above every tab but Now) gains at most three things, so it stays one line:
the innermost place name after the title (hidden under 1000 px, like Quantum and Oxygen
today), a quantum item only while traveling ("Quantum 0:42" to arrival) and a CrimeStat chip
only at 1 or more. The warning count now counts lit lamps too. No mission or server value goes
on the glance bar: the tab badges carry those.

**What does not go on Now**: money, contracts, server values, long-term numbers. Now is what
the ship and the body are doing this second.

## Package A: ship and location (Now tab, glance bar)

### New fields

All in `crates/starorg-telemetry/src/frames.rs` (`Snapshot::from_json`), mirrored in
`TelemetrySnapshot` (TS). Paths are relative to the frame; "vs" is `vehicle.state`.

| Rust (`Vitals`) | TS | Path | Rule | Reference |
|---|---|---|---|---|
| `hunger: Option<f64>` | `hunger: number \| null` | `actor.vitals.hunger.{current,max}` | `current / max` clamped 0..1, 3 decimals; `max` missing or 0 is `None`. 1 = full | BR `missions.py` `vitals_view` |
| `thirst: Option<f64>` | `thirst: number \| null` | `actor.vitals.thirst.{current,max}` | same | same |

| Rust (`Ship`) | TS | Path | Rule | Reference |
|---|---|---|---|---|
| `heading: Option<u16>` | `heading: number \| null` | `vs.flight.instruments.heading` | whole degrees, `% 360`. `None` with no altitude and a heading of exactly 0 (no reference body reads 0) | OXE `ship_of:389` |
| `altitude: Option<f64>` | `altitude: number \| null` | `vs.flight.instruments.altitude`, else `.radar_altitude` | metres, whole; sentinel is `None` (deep space) | BR `ship_view` |
| `g_peak: Option<f64>` | `g_peak: number \| null` | `vs.flight.instruments.g_meter.max` | 1 decimal. The session's peak, not a limit | OXE `ship_of` |
| `g_safe: Option<bool>` | `g_safe: boolean \| null` | `vs.flight.settings.ifcs_g_safe.active` | bool or `None` | BR `ship_view` |
| `vehicle_type: Option<String>` | `vehicle_type: string \| null` | `vs.type` | `ship`, `ground`, `gravlev`, `boat` (as `context.rs`) | OXE `context_of:179` |
| `lamps: Vec<Lamp>` | `lamps: TelemetryLamp[]` | `vs.annunciators.{pwr,wpn,thr,shld,cool,qdrv,radr,prox,hit,misl}` | one entry per key the frame has, in this order. Empty when the block is absent | OXE `lights_of:360`, BR `light_state` |
| `power_off: Vec<String>` | `power_off: string[]` | `vs.power.{powerplants,engines,weapons,coolers,life_support,sensors,shield_generators,shield_emitters,gravity_generators}` | the keys that read `false`, in this order. A key that is not a bool is skipped | OXE `power_of:370` |
| `power_known: bool` | `power_known: boolean` | `vs.power` | at least one of the nine is a bool | new |
| `countermeasures: Option<Countermeasures>` | `countermeasures: TelemetryCountermeasures \| null` | `weapons.countermeasures[].{type,amount}` | `COUNTERMEASURE_TYPE_DECOY` / `_NOISE` with an integer amount; `None` when neither is there | OXE `countermeasures_of:376` |
| `quantum: Option<Quantum>` | `quantum: TelemetryQuantum \| null` | `vs.quantum_travel` | `None` without the block or with a state outside the five below | OXE `quantum_of:239` |

```rust
pub struct Lamp { pub key: String, pub level: LampLevel, pub flashing: bool }
pub enum LampLevel { Off, Nominal, Minor, Major, Unknown }   // serde snake_case
pub struct Countermeasures { pub decoy: Option<u32>, pub noise: Option<u32> }
pub struct Quantum {
    pub state: QuantumState,            // Off, Idle, Aligning, Traveling, Cooldown
    pub spool: f64,                     // 0..1; missing inside the block = 0
    pub calibration: f64,               // 0..1; missing = 0
    pub destination: Option<String>,    // destination.display_name, whitespace folded, 48 chars. UNVERIFIED
    pub eta_s: Option<u32>,             // eta_seconds, >= 0, rounded. UNVERIFIED
    pub distance_m: Option<f64>,        // remaining_distance_m, >= 0. UNVERIFIED
}
```

TS: `TelemetryLamp { key: string; level: 'off' | 'nominal' | 'minor' | 'major' | 'unknown'; flashing: boolean }`,
`TelemetryCountermeasures { decoy: number | null; noise: number | null }`,
`TelemetryQuantum { state: 'off' | 'idle' | 'aligning' | 'traveling' | 'cooldown'; spool: number; calibration: number; destination: string | null; eta_s: number | null; distance_m: number | null }`.

Lamp level: `ANNUNCIATOR_STATE_OFF` off, `_NOMINAL` nominal, `_MINOR_ON` / `_MINOR_FLASHING`
minor, `_MAJOR_ON` / `_MAJOR_FLASHING` major, anything else unknown; `flashing` is the
`_FLASHING` suffix.

New on `Snapshot`: `pub actor: ActorInfo` and `pub place: Option<Place>` (TS `actor: TelemetryActor`,
`place: TelemetryPlace | null`).

| Rust | TS | Path | Rule | Reference |
|---|---|---|---|---|
| `ActorInfo.seat: Option<String>` | `seat: string \| null` | `actor.state.seat_name` | cut a trailing `_` + 6 or more digits, cut the ship's class prefix (case-blind), split on `_`, drop the word `Seat`, join with spaces, 40 chars | BR `seat_label:1237` |
| `ActorInfo.operator_mode: Option<String>` | `operator_mode: string \| null` | `actor.state.operator_mode` | `flight`, `guns` (COMBAT), `quantum`, `scan`, `mining`, `salvage`, `refuel`, `missile`, `turret`, `inactive`; else `None` | OXE `operator_of:259` |
| `ActorInfo.locomotion: Option<String>` | `locomotion: string \| null` | `actor.state.locomotion` | enum tail, lower case; `unspecified` is `None` | BR `actor_mode` |
| `ActorInfo.crime_stat: Option<u32>` | `crime_stat: number \| null` | `actor.state.crime_stat` | integer or `None`. Range assumed 0..5, UNVERIFIED above 0 | OXE `where_of:214` |
| `Place.path: Vec<String>` | `path: string[]` | `actor.state.location.hierarchy[].display_name` | first 8, whitespace folded, 48 chars each, empty names dropped; outer to inner | OXE `where_of` |
| `Place.name: Option<String>` | `name: string \| null` | | last of `path` | same |
| `Place.jurisdiction: Option<String>` | `jurisdiction: string \| null` | `actor.state.location.jurisdiction.display_name` | folded, 48 chars. UNVERIFIED (not seen in a real frame) | same |
| `Place.armistice: Option<bool>` | `armistice: boolean \| null` | `actor.state.location.armistice_zone` | bool or `None` | same |

`place` is `None` when `actor.state.location` is absent (builds before the location block).

Not new fields, already there and now shown: the crew role (`TelemetryContext.mode`, whose
tracker already keeps the last role for the same vehicle while `crew_role` reads
`UNSPECIFIED`: `context.rs` `Memo`), `TelemetryContext.vehicle_type` and `.since`, and
`TelemetryAlerts.active` (the rules whose condition holds now).

History (`history.rs` `Sample` and `Series`, TS `TelemetrySeries`, `SERIES_KEYS`): four more
series, `heart_rate` (bpm), `body_temperature` (°C), `boost` (0..1), `vsi` (m/s), each from
the snapshot field of the same name. Ring size and interval do not change.

### Derived rules

- **Blind seat** (BR `ship_view`): when the context mode is not `pilot` and hydrogen and
  quantum fuel both read 0 or `None`, hydrogen and quantum fuel are shown as "unknown"
  (other seats read 0 for the pilot's instruments); speed and heading only when both read 0
  too (as the reference: a real speed in another seat stays), and vertical speed and G by
  the same pair rule. Done in a pure TS function `seatView(snapshot, mode)`; the snapshot
  keeps the raw values. The glance bar (`glanceItems(snap, mode)`) and the warnings
  (`annunciators`: no fuel thresholds while blind) follow it too. Without a context (a
  replay has none) the values are shown as they are.
- **Shields without emitters** (OXE `shields_of:344`): `vs.power.shield_emitters == false`
  shows the level as "Off" and the faces as dashes. Faces stay F1..Fn; a face at full charge
  shows its share of the tuning, so no face is ever called "low" from its value alone while
  the level is above 0.9.
- **Warnings** (`annunciators()` in `lib/telemetry.ts`, the function WarningBand draws):
  first the game's lamps at `minor` (warning tone) or `major` (destructive tone), labelled
  Power, Weapons, Thrusters, Shields, Coolers, Quantum drive, Radar, Proximity, Hit, Missile
  (BR `LIGHTS`), with "(flashing)" in the text when flashing; then the app's own threshold
  warnings as today. A threshold warning is dropped when a lamp already says the same thing
  (`shields-off` and `shields-down` when the `shld` lamp is minor or major). New threshold
  warning `gsafe-off` ("G-safe off", warning) when `g_safe == false` and the mode is `pilot`.
  WarningBand's doc comment is corrected to say both sources.
- **Quantum strip** is shown when the state is `aligning`, `traveling` or `cooldown`, or
  `spool > 0`. ETA as `m:ss`; distance as km under 1 000 000 km, else Gm with one decimal;
  either is left out when `None`.
- **Glance bar**: the travel item is labelled "Quantum" (time to arrival, or "traveling"
  without an ETA), so the fuel item it already had is now labelled "Quantum fuel"; items are
  keyed by id.
- **Lamp words**: off OFF, nominal OK, minor CAUTION, major WARNING, unknown UNKNOWN, with
  "flashing" in the text.
- **History groups**: Flight (speed, vertical speed, G, boost), Ship (hull, shields,
  hydrogen, quantum fuel), Pilot (health, oxygen, heart rate, body temperature). Default:
  `pilot` Flight, `gunner` or `crew` Ship, anything else Pilot; a pick is kept under
  `starorg.telemetry.history_group`.
- **Holding now**: each chip is the rule's description up to its note in brackets (the whole
  description is the chip's title), most severe first.
- **CrimeStat** badge only at 1 or more. **Armistice** badge only when `true`.
- **Altitude** readout shows "No ground below" when it is `None` in a `ship`, and is left
  out for the other vehicle types when it is `None`.
- **Where line**: `place.path` joined with " · " (inner two names under 860 px), then
  jurisdiction; when `place` is `None` the existing Game.log `whereText` is used as today.

### Where it shows

| Value | Tab | Component | New or existing |
|---|---|---|---|
| Where line, armistice and CrimeStat badges, seat and operator mode ("Pilot · Guns"), vehicle type and "since" | Now | `Cockpit.svelte` header | existing |
| Lamps at minor or major, G-safe off | Now | `WarningBand.svelte` | existing |
| All ten lamps with state words (OK, OFF, CAUTION, WARNING) | Now | `LampStrip.svelte` | new |
| Quantum state, spool and calibration bars, destination, ETA, distance | Now | `QuantumStrip.svelte` | new |
| Heading, Altitude, Peak G | Now | `Cockpit.svelte` flight readouts (grid of 4 becomes 7) | existing |
| Hunger, Thirst | Now | `Cockpit.svelte` pilot column and on-foot body, the `small` bar snippet | existing |
| "Off: ..." list, Decoys and Noise counts | Now | `Cockpit.svelte` systems row (the Engines and Shield generators pills are replaced by the list) | existing |
| "Holding now" chips (rule descriptions of `active`) | Now | `AlertsPanel.svelte`, refreshed every 2 s while Now is shown | existing |
| Four new graphs; a Flight / Ship / Pilot switch (four graphs each), default by context, choice kept in `localStorage` | Now | `HistoryPanel.svelte` | existing |
| Place name, quantum ETA, CrimeStat chip, lamp count | glance bar | `GlanceBar.svelte` via `glanceItems()` | existing |

The "Off:" list carries the note "The game reports these as off. A ship without the part
reads off too." because the frame cannot tell the two apart.

### Quantum floor and jump speed (1.13.0)

- **Quantum floor** (truth: [telemetry-qt-floor](../../telemetry-qt-floor.md)): `Frame.qt_floor`
  (`{ body, floor_m, air_m, min_m }`, Rust `starorg_telemetry::qtfloor`), set by the host per
  frame from the streamed build's cached `game-bodies` and the frame's location hierarchy
  (ids anywhere first, names second; the last body held 4 s over frames naming none,
  `qtfloor::QtHold`; replays take the selected channel's floors).
  `lib/cockpit/qtFloor.ts` turns altitude, floor, master mode, operator mode, vehicle type,
  quantum state and spool into the Altitude cell's second line and the quantum card's "Too low"
  phase. The cell stays one readout: the line is 11 px under the value, so the pair row keeps
  its height beside the NAV / SCM buttons (checked at 2560x720 and 1280x360). Hidden without a
  floor, an altitude, a spaceship or the pilot's instruments, and while a jump aligns or
  travels. The "Too low" phase needs a quantum drive in the frame; spooling there reads
  "Blocked by atmosphere (est.)" only where the air figure is above the minimum, else "Too low
  for quantum (est.)". Alert: `qt_available` (`$qt_floor_margin`, appended to the default
  rules; NAV with `$quantum_seen`, rebaselined on a new body, 300 s cooldown).
- **Jump speed**: while `quantum.state` is `traveling` the speed cell shows the jump's speed
  (`lib/cockpit/qtSpeed.ts`): the frame's `speed` when over 5,000 m/s, else the slope of
  `remaining_distance_m` over arrival time across 2 s (est.), else distance / ETA (est.);
  "212K km/s", "640 km/s", "4.2 km/s", m/s below. Points older than 2 s before the current
  frame expire even without a new distance; a value above light speed or more than 10x off the
  previous estimate is not shown (distance / ETA, else nothing). Not on the quantum card: its
  line is full.
  UNVERIFIED: no real frame has carried the distance or the ETA yet.

| Value | Tab | Component | New or existing |
|---|---|---|---|
| QT min / to QT / QT clear line | Now, display window, LAN view | `Cockpit.svelte` Altitude cell | existing |
| "Too low" phase with climb, spool and calibration bars | Now, display window, LAN view | `QuantumStrip.svelte` | existing |
| Jump speed in km/s | Now, display window, LAN view | `Cockpit.svelte` speed | existing |

### Mock values

`mock.rs` schema gains the fields above (its own field numbers) and `MockState` drives them:
all ten lamps nominal, `qdrv` minor flashing while aligning (it flashed on a timer before and
keeps the action-state map's annunciator kind in the preview), `shld` minor while shield
generators are off, `prox` minor flashing for 3 s of every 60 s (states that fire no default
alert rule: those wait for MAJOR on `prox`, `hit` and `misl`); all nine power flags on but
`gravity_generators`; heading as today; `altitude` is proto3 `optional` as in the game's
schema and left out, so `radar_altitude` 850 ± 100 m is what shows; `g_meter.max` the running
peak; decoy 24, noise 12; a 90 s quantum cycle (idle 50 s, aligning 10 s with spool and
calibration rising, traveling 20 s to "Mock Station" with ETA 20 to 0 and distance falling
from 240 000 km, cooldown 10 s; `eta_seconds` and `remaining_distance_m` are `optional` and
set only while traveling); location "Mock System", "Mock Star", "Mock Planet", "Mock
Station", jurisdiction "Mock Authority", armistice on while the gear is down (the mock never
lands); `crime_stat` 1; hunger 82 of 100 and thirst 64 of 100, falling slowly; `crew_role`
pilot; `type` spaceship; seat `MOCK_Gladius_Seat_Pilot_100000000001` ("Pilot").
`mock-telemetry.ts` produces the same shape from the Rust sample frame, and its alert
engine reports what holds now as `active`, so "Holding now" shows in the browser preview.

### Tests

- `frames.rs`: every new field from the mock frame; absent blocks give `None` / empty; FLT_MAX
  altitude is `None`; a quantum block without ratios reads 0; lamp levels for all six enum
  names and an unknown one; `power_off` order; seat label vectors (id of 8 and of 12 digits,
  class prefix in another case, no `Seat` word).
- `history.rs`: the four series are pushed and served.
- TS `telemetryship.test.ts` (new; the existing `telemetry.test.ts` keeps the sample
  equality check): `snapshotFromRaw` equals the Rust snapshot on the regenerated samples and
  on the Rust test vectors; `annunciators()` order, flashing text and the shields de-duplication; `seatView`
  blind seat; quantum strip visibility; `glanceItems` with place, quantum and CrimeStat;
  history group defaults.
- `tests_telemetry.rs`: the TS mirror test passes with the new types.
- Relay: `gamelog_feed` output keys are asserted unchanged.

### Left out

| What | Why |
|---|---|
| Shield face names (front, back, ...) | the frame does not label faces; order is unverified |
| Quantum destination, ETA and distance as anything but "shown when present" | never seen in a real frame (`api-reference.md`: "not seen") |
| Jurisdiction from the frame as the source of truth | not seen in a real frame; the Game.log zone notice stays the fallback |
| `atmospheric_density`, `boost.output`, turret block | not asked for; no reference UI for them (the weapon list came with 2.0: guns by name with their state; the frame has no heat and no ammunition) |
| Altitude in deep space | the game sends a sentinel; shown as "No ground below" |

## Package B: farm and cooldown stages (Missions tab)

Already built and reused, not rebuilt: the shared-contract rule (`missions.rs`
`SHARED_WINDOW_MS` = 120 s, `MissionRun.shared`), cooldown earliest / latest / basis
(`cooldowns.rs`), payouts in memory (`wallet::Payouts`).

### New fields

New module `crates/starorg-telemetry/src/gamelog/missions/farm.rs`, pure:

```rust
pub const FARM_MIN_RUNS: u32 = 2;                 // OXE sc-missions/parse.py:18
pub const FARM_ROWS: usize = 4;                   // OXE MAX_FARM
pub const SESSION_GAP_MS: i64 = 30 * 60_000;      // BR missions.py:43
pub const RATE_MIN_SPAN_MS: i64 = 15 * 60_000;    // BR missions.py:44
pub const LAST_RUNS: usize = 5;

pub use super::cooldowns::{ReadyStage, ready_stage}; // enum Maybe | Up, serde snake_case
pub struct FarmRun { pub ended_ms: i64, pub dur_s: Option<f64>, pub auec: Option<i64> }
pub struct FarmRow {
    pub key: String, pub contract: String, pub title: String,
    pub runs: u32,                                // completed, own, since the farm session's start
    pub typical_auec: Option<i64>,                // median of the payouts measured this app run
    pub typical_samples: u32,
    pub running_since_ms: Option<i64>,            // open again now
    pub last_end_ms: Option<i64>, pub earliest_ms: Option<i64>, pub latest_ms: Option<i64>,
    pub last_runs: Vec<FarmRun>,                  // newest first, at most LAST_RUNS
}
pub struct FarmSession {
    pub start_ms: i64, pub runs: u32,
    pub earned: Option<i64>,                      // None while no payout is known
    pub partial: bool,                            // some completed run has no value at all
    pub estimated: bool,                          // some value is the contract's median, not measured
    pub rate_h: Option<i64>,                      // aUEC per hour; None under RATE_MIN_SPAN_MS
}
pub struct MissionFarm { pub session: Option<FarmSession>, pub rows: Vec<FarmRow>, pub quiet: bool }
```

Served as `MissionCooldowns.farm: MissionFarm` (the `telemetry_mission_cooldowns` answer,
which already joins runs, open contracts and the cooldown table). Built (package B): the
stage is not served; it is worked out at read time (`cooldowns::ready_stage`, TS
`readyStage`), so `ReadyStage` is defined beside `ready_stage` in `cooldowns.rs` and
re-exported from `farm.rs`. The host joins runs, cooldowns and farm in one function
(`telemetry::mission_cooldowns_of`) that both the command and the reader's ready alert use. `MissionSession` gains
`visit_touched: u32`. TS twins: `ReadyStage = 'maybe' | 'up'`, `FarmRun`, `FarmRow`,
`FarmSession`, `MissionFarm`, `MissionCooldowns.farm`, `MissionSession.visit_touched`.

### Derived rules

- **Farm session** (BR `_earnings:908`): take your own runs (not shared), newest first; a run
  joins the chain while the idle gap to the next newer run's accept (or to now for the
  newest, or to the newer run's end when it has no accept time) is at most 30 minutes; an
  open contract of yours keeps the newest gap open. Start = the smallest accept (or end)
  time in the chain.
- **Value of a run**: not complete is 0; complete is its measured payout, else the
  contract's median (`estimated`), else unknown (`partial`). `earned` is the sum of the known
  values, `None` when none is known. `rate_h = earned / span * 3600`, rounded, only when the
  span (newest end minus start) is at least 15 minutes and `earned` is known. `runs` counts
  every run of the chain, failed ones too (BR `len(chain)`).
- **Farm row** (OXE `farm_rows:280`): a contract completed at least 2 times, own, with an end
  at or after the farm session's start, that is open again or has a cooldown row. Most runs
  first, then title; at most 4. Without a farm session, runs of the last 3 hours count.
- **Typical payout**: the median of the payouts measured for that contract in this app run
  (memory only). The UI says "typical, from N payouts seen this session" and marks an
  estimated total with "includes estimates".
- **Stage** (OXE `ready_stage:400`), `cooldowns::ready_stage(earliest_ms, latest_ms, now_ms)`
  and its TS twin `readyStage` with the same test vectors: before `earliest`: none; from
  `earliest`: `maybe` ("May be up"); from `latest` when there is one: `up` ("Up"). A running
  contract has no stage. The existing wording rule stays: the earliest time is an estimate
  and is never called "available".
- **Window bar**: from `last_end` to `latest` (or to `earliest` when there is no latest),
  with a tick at `earliest`; the text carries the same information ("back between 14:05 and
  14:20").
- **Ready alert** (OXE `ready_alerts`): `farm::ReadyTracker` keeps, per contract, the pair
  `(last_end_ms, stage)`. On each host poll it reports a farm row once when its pair changed
  and the row is certain: stage `up`, or stage `maybe` with no `latest`. The first check
  after the tracker is created or after a reset only stores the pairs (nothing replays).
  `ReadyTracker::settle` resets it on every poll while a long Game.log is still caught up or
  the run backfill still reads backups, and when the log rotates or the cooldown timers
  change (a generation in `set_farm_inputs`), so rows that show up or change their times then
  are stored, not reported. The
  report goes to the alerts host as `EventInput { kind: "contract_ready", fields: { detail,
  stage, text } }` and fires the new default rule `contract_ready` (kind `event`, severity
  info, cooldown 0, sound `info`). Built differently from the first draft: the rules file has
  no completion sound (its tones are `info`, `warn`, `critical`), and a fixed "Contract is
  back" would call an estimate "back", so the message is "Contract {text}: {detail}" with
  `text` "is back" (`up`) or "may be back (estimate)" (`maybe` with no latest time). The
  Game.log reader checks the farm every 2 s (`READY_EVERY`) with the cooldown timers and
  game data titles the backend last handed over (`TelemetryHost::set_farm_inputs`, at the
  reader's start and on each cooldowns call; the packaged timers alone before that), and
  sends the alert on an alerts-only event. It is a normal rule: Notifications off silences it, and its switch is in the rule
  list. `detail` is the game-data title (`MissionsIndex::title_for`) or the contract's debug
  name, never the toast title, because a toast title can name a player and recent alerts are
  served on the local bridge.
- **Quiet mode** (OXE `build_payload`): `quiet` is true when the place is not the Persistent
  Universe, or when `visit_touched == 0` and no contract is open. `visit_touched` is reset
  when a server is joined from outside the PU and counts accepts and ends of this visit.
  While quiet, the farm and the cooldown list are hidden behind one line ("No contract
  touched on this server yet. Earlier timers are hidden.") with a "Show them" button that
  holds for this visit; no ready alert fires while quiet.

### Where it shows

| Value | Tab | Component | New or existing |
|---|---|---|---|
| Farm session line (runs, earned, per hour, partial / estimates note) and farm rows (runs, typical payout, running since or window bar with stage, last 5 runs) | Missions | `FarmPanel.svelte`, first in the right column, only when there are rows | new |
| Stage word and window bar on each cooldown row | Missions | `MissionsPanel.svelte` cooldown list, `cooldownLine()` extended | existing |
| Quiet line and "Show them" | Missions | `MissionsPanel.svelte` | existing |
| "Contract is back" | toast, Alerts list | alerts host, `alerts.default.json` | existing |

### Mock values

`gamelog/mock.rs` adds lines for one contract ("Mock Courier Run", debug name
`Mock_Courier_Run`) accepted and completed three times 6 minutes apart and a fourth accept,
plus one shared run that must not count. Built: an earlier delivery run too, so the
delivery contract is the second farm row (cooling; in the live mock its stage moves from
none to `maybe` to `up` and the ready alert fires). The samples' fold (fixed time) gives a
farm session of 5 own runs, 62 500 earned (four measured payouts, the third courier run
estimated at the courier median), a rate per hour, two farm rows (courier running, delivery
cooling) and `visit_touched` 16. `mock-telemetry.ts` serves the samples' farm moved to now,
and its `?missions=quiet` state has `quiet: true`.

### Tests

- `farm.rs`: chain stops at a 31 minute gap and holds at 30; an open contract keeps the
  chain; rate hidden at 14 minutes, shown at 15; partial and estimated flags; shared and
  failed runs do not count; row needs 2 completes and a running or cooling state; cap of 4
  and order; last 5 runs.
- `cooldowns.rs`: `ready_stage` vectors (before, at earliest, at latest, no latest).
- `ReadyTracker`: first check silent; one report per `(last_end, stage)`; `maybe` with a
  latest never reports; quiet never reports; a new `last_end` reports again.
- `missions/tests.rs`: `visit_touched` over join, accept, end, shard move (kept), menu and
  rejoin (reset).
- Alerts: `contract_ready` fires through `evaluate_event`, obeys its switch and Notifications
  off; its text never carries a toast title. (The rule count test goes from 46 to 47; the
  cooldowns command's "no balance" test checks `balance`, as `auec` is now a farm field.)
- TS `missions.test.ts`: `readyStage` twin vectors, window bar geometry, farm text
  (partial, estimates), quiet view.

### Left out

| What | Why |
|---|---|
| Payouts kept across app runs, "today" earnings | would store amounts; the no-money-on-disk decision stands |
| An alert for "may be up" when a latest time exists | the reference keeps it silent: not certain |
| Alerts for cooldowns that are not farmed | the reference alerts on farm rows only |

## Package C: session summary and server (Session tab)

### New fields

The missions fold already sees every non-session line with the own-ship test, and the events
of session lines. It gets one more input: `LineHook::signal(&mut self, events: &[LogEvent]) ->
bool` (default body `false`), called by `GameLog` with the events of each signal line. Two more
`EventData` variants carry what the fold needs without matching wording:
`Respawned { died: bool }` and `VehicleDestroyed { class: String, own: bool, soft: bool }`
(TS `GameLogEventData` twins). The trait has one implementor (`SharedMissions`) and the test
hooks.

New Game.log patterns:

| Line | Read | Source | Status |
|---|---|---|---|
| toast `Received Blueprint: <name>: ` | the name, folded, 60 chars | BR `_TOASTS`; this repo's `starorg-core` `blueprints/logscan.rs` already reads it | verified |
| `Loading screen for <map> : <rules> closed after` | `<rules>` when it starts with `EA_` (the arena mode), `<map>` as the arena map | BR `gamelog.py:64` `loading`, `missions.py` `on_session_event` | verified in the catalog (`gamerules="EA_*"`) |
| `<Join Match> ... type[<n>]` | already read (enters the arena); the number says nothing about the mode and is not shown | BR `match` | verified |
| `<RequestLocationInventory> ... Location[<place>]` | `<place>`, 1 to 60 chars | BR `place` | seen in real logs (catalog); shown labelled |
| `node_id=<uuid>` | SHA-256 of the uuid, first 12 hex digits; a uuid starting `00000000-0000-0000-0000` is the local client and is skipped | BR `node`, `statsdb.py:142`; line shape from BR's test (`<ContextEstablisher Remote Change State Success> x node_id=<uuid> ...`) | UNVERIFIED on 5.0: hidden when no node was read |

As built: `GameLog` reads the node on any line, before the session fold. It goes to the stint
that is open and has no disconnect yet; otherwise it waits up to 5 s for the next join (BR's
test puts the line just before the join).

`Standby, Local Emergency Services Are En Route` is not used: the catalog marks it 4.x only.
Deaths stay the existing rule (a corpse item list followed within 60 s by your own respawn).

The session fold reads `<rules>` from the loading line (today it drops it). The
`SessionSystem` event keeps its detail (the map token, which the missions fold already tests
for `EA_`) and, for an arena, carries the new `EventData::Arena { mode: String, map:
Option<String> }` (TS twin). `SessionView` gets no new field.

On `MissionsView` (TS twins with the same names):

```rust
pub summary: SessionSummary,
pub net: Option<ServerNet>,          // from the last live frame that carried game.debug, for 30 s

pub struct SessionSummary {
    pub play_s: Option<f64>,         // now (or the log's last line when the game is closed) minus session.start_ms
    pub rate_h: Option<i64>,         // wallet.net per hour; None under 15 min of play or without a net
    pub shards: u32,                 // distinct shards this session
    pub disconnects: u32,            // unexpected ones (session.counts.dropped)
    pub deaths: u32,
    pub blueprints: u32,
    pub blueprint_names: Vec<String>,// newest first, at most 3; memory only
    pub ships_lost: u32,             // own ship, destroyed (level b >= 2)
    pub ships_disabled: u32,         // own ship, soft death (level b == 1)
    pub last_place: Option<String>,  // from the last location inventory opened on this shard
    pub arena: Option<ArenaInfo>,
    pub timeline: Vec<TimelineEntry>,// newest first, at most 60
}
pub struct ArenaInfo { pub mode: Option<String>, pub map: Option<String>, pub since_ms: Option<i64>, pub deaths: u32, pub ships_lost: u32 }
pub struct TimelineEntry { pub t_ms: Option<i64>, pub kind: TimelineKind, pub text: String, pub auec: Option<i64> }
pub enum TimelineKind { Join, Shard, Accept, End, Income, Spend, Disconnect, Blueprint, Death, Ship, Arena }
pub struct ServerNet { pub ping_ms: Option<f64>, pub packet_loss_pct: Option<f64>, pub server_fps: Option<f64> }
```

`ServerNet` paths: `game.debug.network.ping_ms`, `game.debug.network.packet_loss_percent`,
`game.debug.server.fps` (BR `debug_net:995`, `public()`). All three are UNVERIFIED (never
seen in a real frame; they need the game's debug display switch). A ping of exactly 0 and an
fps of 0 or less are "no value". `net` is `None` when none of the three is there.

As built: the api-reference says `game` comes in about 4% of frames, so "the latest frame at
read time" would mostly read nothing. The missions fold keeps the values of the last frame
that carried `game.debug` and serves them (and their health terms, also on the bridge's
`/api/missions`, with no new field there) for 30 s.

`Stint` (and so `history.json`, additive with `#[serde(default)]`, format stays 1) gains
`instance: Option<String>`: the node hash of that stay. `docs/privacy.md` gets one line for it.

Money, counts and mission income are the existing `wallet` and `session.counts`.

### Derived rules

- **Arena names** (BR `pretty_ea`, `_arena_map`): cut `EA_`, split camel case and `_` into
  words ("EA_FreeFlight" is "Free Flight"); the map loses a trailing `_<mode>`.
- **Ships** (BR `apply`, `vehicle`): only your own ship counts; level `b >= 2` is lost,
  else disabled.
- **Timeline** (BR `_event`, OXE `EVENT_KINDS`): join ("Joined <shard short>"), shard
  ("Moved to ..."), accept, end ("Complete: ..."), income and spend (wallet changes; changes
  of one kind within 2 s are one entry with the amounts summed), disconnect ("Dropped:
  <reason and uptime>", the event's detail: the code is not in the event, the Server card
  shows it from the session view), blueprint, death ("Died and respawned"), ship ("Ship
  destroyed: <class>" or "Ship disabled: ..."), arena ("Arena Commander: <mode> · <map>").
  Reset with the session (a new server connection or game start). Accept and end entries are
  kept only while on a PU shard (that is the quiet rule of package B for this list). The view
  sorts by time, newest first: wallet entries carry wall time, the rest log time.
- **Blueprint names**: distinct, newest first; the count counts each name and time once.
- **Last place**: underscores read as spaces ("Mock Outpost"); cleared on leaving the shard.
- **Per hour**: `wallet.net / play_s * 3600`, only from 15 minutes of play; labelled
  "partial" when `wallet.partial`.
- **Health score** (`health.rs`, BR `health:942`), on top of today's terms, each only when
  its value is there: server fps under 10: minus 15, under 5: minus 30 ("server at N fps");
  ping from 200 ms: minus 8, from 400 ms: minus 15 ("ping N ms"); packet loss from 2 %:
  minus 8, from 5 %: minus 15 ("packet loss N%"). Constants carry the comment `UNVERIFIED:
  no real frame has carried game.debug`. `Health::view` takes `Option<&ServerNet>`; a missing
  value never lowers the score.
- **This shard** (pure TS over the saved stints, `shardVisits(items, current)`): "Visit N"
  and "last here <when>" from earlier stints of the same shard id. With an `instance` on
  both the current stint and the last earlier one: same hash is "Same server as <ago>",
  another hash is "Replaced since your last visit". No instance: nothing is said.
- **Here for**: now minus the current stint's join time.
- **Last disconnect**: code, reason, "your own exit" or "dropped" (`last_disconnect_expected`),
  how long that connection was up, "connected for <duration>" (`last_disconnect_uptime_s`,
  the Channel Disconnected line's `uptime_secs`; not the server's uptime), when (`last_disconnect_at_ms`).

Already folded and now shown: `signals.jurisdiction` (Server card, when the frame gives no
place), `signals.vehicles_destroyed` ("Ships destroyed nearby: N"), `qt.since_ms` (route
age in the timeline's All view), the three `last_disconnect_*` values, `counts.inventory_ok`
and `inventory_failed` (session totals beside the 5 minute window), and on an open contract's
details `respawn_min`, `systems` and `item_rewards`.

### Where it shows

| Value | Tab | Component | New or existing |
|---|---|---|---|
| Played, net, earned, spent, per hour, missions done of accepted, mission income, shards, disconnects, deaths, blueprints (count and last 3 names), ships lost and disabled, the wallet trend line | Session | `SessionPanel.svelte` | new (the earnings block moves here from `MissionsPanel`) |
| Health badge and reasons, ping, packet loss, server fps (each only when present, under "From the game's debug values, not yet confirmed"), here for, visit N, last here, same server or replaced, last disconnect, last place, jurisdiction, inventory totals | Session | `ServerPanel.svelte` | new (the server block moves here from `MissionsPanel`) |
| Timeline with a Highlights (session timeline) / All log events switch | Session | `EventsPanel.svelte` | existing |
| Respawn, systems, item reward count on a contract | Missions | `MissionsPanel.svelte` open contract details | existing |
| One-line health badge that opens Session | Missions | `MissionsPanel.svelte` | existing |

Session and Server cards need the Missions switch (they read the missions fold), as the
blocks they replace do today; with it off, the tab shows the events list and the existing
"switched off" row.

### Mock values

`gamelog/mock.rs`: two "Received Blueprint: Mock Blueprint A: " toasts, an own-ship
`<Vehicle Destroyed>` with `level [0] -> [1]` and one with `-> [2]`, a
`<RequestLocationInventory> ... Location[Mock_Outpost]` line, a `node_id=` line with a fake
uuid, and (second mock scene) a `Loading screen for EA_MockArena_MockMode : EA_MockMode
closed after 3.2 seconds`. Mock frame: `game.debug.network.ping_ms` 48,
`packet_loss_percent` 0.2, `game.debug.server.fps` 28.5. `mock_telemetry.rs` /
`mock-telemetry.ts`: a summary with play 1 h 12 m, 2 shards, 1 disconnect, 1 death, 2
blueprints, 1 ship lost, 1 disabled, last place "Mock Outpost", a 12 entry timeline covering
every kind, `net` as above.

As built: the samples are the Rust fold of the mock lines (`missions_fold_sample`), so the
summary is what those lines give: 1 shard, 1 death, 2 blueprints, 1 ship lost, 1 disabled,
last place "Mock Outpost", join, accept, end, income, spend, blueprint, death and ship entries,
and `net` as above. The browser mock runs the play time on from the session start to now.
Disconnect entries show in the `?missions=bad` demo (with poor debug values), the arena in the
new `?missions=arena` demo (the second mock scene). The seed stints give the two stays on
`mock_use1b_0_001` instance hashes of fake node ids, the later one the mock lines' node, so
the Server card says "Same server as ...".

### Tests

- Parser: each new line's synthetic shape and near misses (empty name, local node uuid,
  a non-`EA_` rules value, a 61 character place).
- Fold: blueprints counted once per name and time; own ship lost versus disabled, another
  player's ship ignored; death only through `Respawned { died: true }`; timeline order, cap
  of 60, 2 s wallet burst merge, reset on a new connection; arena mode and map names;
  `LineHook::signal` default keeps the test hooks compiling.
- `health.rs`: each new term at its two thresholds and just under; ping 0 and fps 0 ignored;
  no `net` gives today's score for today's vectors.
- `stints`: `instance` round trip, an old file without it loads.
- `telemetry_hub`: `log_event_parts` output unchanged for the new variants.
- TS: `shardVisits` (first visit, same instance, replaced, no instance), session card
  texts with missing values ("unknown", never 0), timeline filter, the renamed tab keeps its
  id (`parseTab('events')`).

### Left out

| What | Why |
|---|---|
| Arena score, kills, wave, round, player count | no source: the log carries none for the local player (BR `_arena`) and the frame has no such field |
| Death from the "Emergency Services" toast | 4.x only per the catalog |
| `server.max_frame_time_ms`, `hitch_count`, VRAM, client fps | not in the brief; unverified and of unknown meaning (per window or since start) |
| Balance in the trend chart | never kept; the chart stays net change |
| The raw node id, the server address | only the hash is kept; addresses are never read |

## Package D: long-term stats and the away view (Stats tab, Now tab)

### New fields

New module `crates/starorg-telemetry/src/gamelog/usage.rs` and file `usage.json` beside
`history.json` (same folder, same atomic write, `usage.json.bad` on a file that does not
parse, format 1, at most 256 KiB, at most 300 ship rows with the least-used dropped first).
It follows the Sessions switch (`TelemetrySettings.sessions`) and is cleared by the existing
"Clear the session history" (`telemetry_sessions_clear` clears both files) and counted by
the storage view like `history.json`. No player name, no balance, no amount, no shard id.

```rust
pub struct ShipUse { pub class: String, pub role: String, pub seat: Option<String>, pub seconds: f64, pub flights: u32 }
pub struct Usage {
    pub since_ms: Option<i64>,       // when the file started (or was last cleared)
    pub launches: u32,               // `Log started` seen by the live reader
    pub menu_s: f64, pub arena_s: f64, pub arena_matches: u32,
    pub ships: Vec<ShipUse>,
}
pub struct TelemetryUsage { pub usage: Usage, pub path: Option<String>, pub revision: u64, pub error: Option<String> }
```

New command `telemetry_usage` (Rust `TELEMETRY_COMMAND_NAMES`, TS `TELEMETRY_COMMANDS` and
`TelemetryCommandMap`), answer `TelemetryUsage`. `GameLogView` gains `usage_rev: u64` so the
Stats tab reloads when it moves (as `sessions_rev`).

As built (differs from or adds to the plan above):
- `ShipUse` and `Usage` live in `usage.rs`; `TelemetryUsage` sits in the app's contract
  module beside `TelemetrySessions`.
- The file also keeps, per log (its `Log started` text, at most 64), how far it counted
  (`logs`), so reading the same Game.log again (the app restarted while the game runs) adds
  nothing. No other log text is kept.
- `since_ms` is set when the first thing is counted; nothing before it counts (the current
  Game.log's earlier part included), and a Clear moves it to the time of the Clear.
- `telemetry_usage` answers with the switch off too (as `telemetry_sessions`); only counting
  needs "Shard history" on. Menu and arena time come from the channel's own Game.log only,
  never the mock's synthetic lines.
- The mock backend's storage row counts both files (`files: 2`).

### Derived rules

- **Menu and arena time** (BR `_new_session`, `_enter_arena`, `_leave_pu`): a tracker over the
  session events, by log time: menu runs from `Log started` or a leave to the next join or
  arena entry; arena from an `EA_` loading screen (or `Join Match`) to the next leave or
  join. An interval open when the log ends is closed at the log's last line. One interval
  longer than 24 h is dropped. As built: the real `Log started` line has no time stamp, so
  the launch and the menu start at the next time-stamped line; a disconnect line (expected
  or dropped) also starts the menu; each `Join Match` is a new match, and an `EA_` screen
  is one only when not already in a match; a shard change inside a match is not a join. The
  live reader reports an open interval up to the last line read at every poll and the store
  adds only the new part, so time shows while it runs; an interval that passes 24 h stops
  adding (what it added before stays).
- **Seat time** (BR `on_ship:644`): on each live frame (never the mock generator's own
  process time, never a replay), with a ship class and a mode of pilot, gunner or crew, add
  the time since the previous such frame when it is over 0 and at most 5 s, to the row
  (class, role, seat label). Written at most once a minute and when the stream ends. As
  built: the mode and class are the committed context's, the seat label package A's
  `actor.seat`; a frame off a seat breaks the chain; menu and arena time are written on the
  same once-a-minute rule.
- **Flights**: one per `VehicleReleased` event (leaving the pilot seat), on the class's
  pilot row (BR `pilot_end`). As built: the class is read back from the event's text
  (`Left the pilot seat of <class>`, spaces back to underscores), so `EventData` does not
  grow; the row is the class's pilot row with the most time, or a new pilot row without a
  seat.
- **Stats tab numbers** (pure TS, `missionStats` extended): time in the PU (existing, from
  stints), in arena and at the menu (usage); launches (usage); connections = stints whose
  predecessor in the same game start did not end with a shard change; shards and typical
  stay (existing); servers with most time = stints grouped by `shard_short`, top 6, with
  visits and disconnects; regions (existing); ships by time, top 6, with flights; seats by
  time, top 4. Usage numbers carry "since <date>" because they start when this ships, not at
  the oldest log.
- **Away view**: `awayView(context, place, gamelog)` (pure TS) gives `closed` (no live
  frame and the log quiet, the existing `game_closed` rule), `menu` (context mode `menu`),
  `loading` (mode `loading`), `arena` (`MissionPlace` arena) or `null`. Closed, menu and
  loading replace the cockpit's empty on-foot body with one block: the state in words
  ("Main menu", "Loading", "The game is closed"), since when, the last session's played time
  and net when known, four long-term numbers (time in the PU, sessions, contracts completed,
  most flown ship) and "Open Stats". Arena keeps the live cockpit and adds a header chip
  "Arena Commander: <mode> · <map>" with this match's deaths and ships lost. The setup
  standby (no stream at all) still wins when there is no frame and no Game.log, and
  whenever it carries an action or a problem (USER.cfg line missing, cannot read this build,
  cannot reach the game, stopped): `awayShown` lets "closed" replace only the plain
  "Waiting for the game" standby with the line set.
  Played time (`play_s`) ends at the leave's log time while at the menu (main menu loading
  screen, leave, disconnect), not at now.

  As built (the TS side):
  - The numbers live in a new `app/src/lib/usage.ts` (`connections`, `serverRows`,
    `shipRows`, `seatRows`, `playtime`, `awayView`, `awayBlock`, `arenaChip`, `usageHeld`)
    instead of growing `missionStats`, which `playtime` reuses for the PU time, shards and the
    typical stay (the median stay over a minute).
  - Servers carry visits and drops (stints that ended dropped, as the Regions table). Seats
    group by seat label, else the role in words ("Gunner"), over every ship. Ships group a
    class's rows over every seat; the class shows with underscores as spaces.
  - Arena, menu and launches read "unknown" until anything was counted (`since_ms` null).
  - `awayView` also takes whether a live frame came and the time: `closed` needs no live frame
    and a Game.log not written for 5 min (no file time, as for the mock, is never closed);
    `menu` and `loading` need a live frame (a stale context is not the menu). The block shows
    for menu and loading only without a ship in the frame (the context lags it a little).
  - "Sessions" in the away block is the number of shard stays. Contracts completed is read
    from the run history when the screen opens ("unknown" until read). "Since when" is the
    context's commit time, or Game.log's last write once closed.
  - The Sessions card's Clear is enabled while the totals hold something, even with no stays.

### Where it shows

| Value | Tab | Component | New or existing |
|---|---|---|---|
| Time in PU, arena, menu; launches; connections; shards; typical stay; servers with most time | Stats | `PlaytimePanel.svelte` | new |
| Ships flown most (time, flights), seats | Stats | `ShipsPanel.svelte` | new |
| Regions, how stays ended, contracts, 14 days | Stats | `MissionStatsPanel.svelte` | existing, unchanged |
| Away block | Now | `Cockpit.svelte`, a fourth body (`AwayCard.svelte`) | new |
| Arena chip | Now | `Cockpit.svelte` header | existing |

### Mock values

`mock_telemetry.rs` / `mock-telemetry.ts`: usage since 30 days ago, 14 launches, menu 2 h
5 m, arena 45 m in 3 matches, four ship rows ("MOCK_Fighter" pilot 6 h 10 m 9 flights,
"MOCK_Hauler" pilot 3 h 2 flights, "MOCK_Hauler" crew "Copilot" 40 m, "MOCK_Gunship" gunner
"Turret Top" 25 m). A TS mock state for each away kind.

### Tests

- `usage.rs`: menu and arena intervals over synthetic session events (start, join, leave,
  arena, drop, log end, a 25 h gap dropped); seat time adds only gaps in (0, 5] s; flights;
  the row cap; file round trip, a bad file is set aside, clear resets `since_ms`.
- Host (`tests_telemetry.rs`): `telemetry_usage` needs the Sessions switch; clear empties
  both files; a replay and the mock stream add no seat time; storage counts the file.
- TS: connections from stints, servers grouping and order, ship and seat tables,
  `awayView` for each kind and for "in the PU" (`null`), the away block's "unknown" texts.

### Left out

| What | Why |
|---|---|
| Usage from old logs (backfill) | seat time exists only in live frames; menu and arena time from backups would mix two starting points. Stints keep their backfill |
| Per-day ship time, per-build and "worst server" tables | not asked for; a larger file for little use |
| Arena score, kills, wave | no verified source (see package C) |
| Player names, balance, amounts in `usage.json` | never stored |

## Docs to update when each package lands

From the diff, not from memory: `docs/user-guide.md` (Live telemetry: tabs, the Session
rename), `docs/telemetry-missions.md` (farm, stages, quiet mode, session card, server
values, the three unverified health terms), `docs/telemetry-alerts.md` (`contract_ready`),
`docs/privacy.md` (the shard instance hash, `usage.json`), `docs/telemetry-bridge.md` (the
health score can now include the debug terms; no new field), `CHANGELOG.md` through the
commit messages. This spec's `status` goes to `done` at closeout.

## Open questions for the owner

1. The Events tab is renamed "Session" (id unchanged). Say so if the old label should stay.
2. Keeping a 12 hex digit hash of the shard's node id in `history.json` (package C) is new
   stored data. It is needed for "same server or replaced"; leave it out and that one line
   goes away.
3. `usage.json` shares the Sessions switch and its Clear button. A separate switch is
   possible if ship time should be opt-in on its own.
