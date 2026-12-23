---
title: "Live telemetry: refinery done, ATC place hint, missile lamp and quantum fuel checks"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Live telemetry: refinery done, ATC place hint, missile lamp and quantum fuel checks

Three small additions to Live telemetry, built from the game's own `Game.log` lines and the
telemetry frame. Branch `feat/telemetry-refinery-atc`, cut from `origin/dev` `2d73115`.

Line shapes were confirmed read-only against the owner's own logs (`Game.log` and
the 461 files in `logbackups/` of LIVE, HOTFIX and PTU) on 2026-12-20. No real line, name, id or
visit is in the repo: tests and the mock use synthetic lines shaped like the real ones, with
fake ids and `Mock ...` names.

## 1. Refinery done

**What the player gets.** An event in the Session tab's **All log events**, an entry in
**Highlights** (the session timeline) and, with Notifications on, an info toast and tone from
the new default rule `refinery_done`, naming the station.

**Source.** The HUD notice line the zone notices use:

```
<ts> [Notice] <SHUDEvent_OnNotification> Added notification "A Refinery Work Order has been Completed at <station>: " [n] to queue. ...
```

- Singular form: seen once in the owner's logs (LIVE, 4.x).
- Counted plural `<n> Refinery Work Orders have been Completed at <station>`: **UNVERIFIED**,
  a guess from the wording, never seen in a log. It is read anyway (marked in the code).
- The same text also appears in `<UpdateNotificationItem>` lines and indented repeats; only
  the `Added notification` line is read, so one notice is one event.

**Code.**

| Piece | Where |
|---|---|
| `classify_refinery(text) -> (count, station)`: case ignored, trailing `:` and spaces cut, station 2 to 80 characters, count 1 to 3 digits and at least 1 | `crates/starorg-telemetry/src/gamelog/signals.rs`, beside `classify_zone` |
| `EventKind::RefineryDone`, `EventData::RefineryDone { count, station }`; detail `Refinery work order ready at <station>` or `<n> refinery work orders ready at <station>` | `gamelog/mod.rs`, `signals.rs` `apply` (checked before the zone classifier, so it never touches zone or armistice state) |
| Timeline entry `TimelineKind::Refinery` ("Refinery order ready: <station>") | `gamelog/missions/summary.rs`, fed from `signal_events` in `gamelog/missions.rs` |
| Rule `refinery_done`: `kind: event`, info, any scope, cooldown 0 s (each notice toasts: orders ready at several stations arrive in the same second at login, and the game writes one `Added notification` line per notice), message `{detail}`, speech "Refinery order ready", sound `info`, on by default, `verified: false` | `crates/starorg-telemetry/data/alerts.default.json` |
| Bridge event fields `count` and `text` (the station) | `app/src-tauri/src/telemetry_hub.rs` `log_event_parts` |
| TS mirror: `refinery_done` event kind and data, `refinery` timeline kind, label "Refinery", tone success | `app/src/lib/contract/telemetry.ts`, `app/src/lib/telemetry.ts`, `app/src/lib/session.ts` |

The rule obeys the existing alert settings (Notifications off: nothing; the rule's own switch;
cooldown override). An old notice read from the start of a log is past the 30 s event age and
fires nothing.

**Limits (in the user guide).** The notice names the station, never the order. Nothing is
logged when an order is placed: no countdown, no list of open orders. The game often writes
the notice only at login.

## 2. ATC place hint

**What the player gets.** When the telemetry frame gives no place, the cockpit's *Where* line
(and the Events card) add *near <name> (ATC, from Game.log)*: the ATC you last called.

**Source.** Found in the owner's logs: 1,934 `DoEstablishCommunicationCommon` lines with an
`AImodule_ATC_` partner (the shape below) and 1,919 matching stop lines, in 464 files:

```
<ts> [Notice] <Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: Update bubble created for communication connection '<id>' on channel '0' for <handle> [<id>] to track their communication partner AImodule_ATC_<module> [<id>] [Team_CoreGameplayFeatures][Comms]
```

with a matching `DoStopCommunicationCommon: Update bubble removed ...` line a few seconds
later. Calls happen both when asking to leave a hangar and when asking to land.

Module forms seen: `AImodule_ATC_<Name>_<id>` (a CamelCase place word),
`AImodule_ATC_<Name>ATC<nn>_<id>`, a system-wide `AImodule_ATC_SystemATC<nn>_<id>`, and a bare
`AImodule_ATC_<id>` with no name (about a quarter of the lines).

**Name mapping, mechanical only (no name table).** `atc_name` cuts the `AImodule_ATC_`
prefix, the entity id, a trailing `ATC` with digits (`ATC<nn>` or `_ATC_<nn>`, as one unit: a name that only ends
in digits keeps them), and splits camel case into words (the
same splitter as the Arena map names). A bare id and the system-wide module give no hint. The
result is a readable form of the game's internal name, so it can be rougher than the in-game
display name; no resolution through game data is attempted (the app has no mapping from ATC
module to location record).

**Rules.**

- A hint only: `SignalsView.atc { name, since_ms }`. The UI shows it only through the Game.log
  *Where* line, which the cockpit uses only when the frame's `actor.state.location` gives no
  place. A frame value is never overridden.
- Labelled as from the log in the UI text.
- Ends on: a newer named ATC call (replaces it), a quantum route you pick, your own quantum
  arrival, a respawn (you regenerated elsewhere; the login spawn keeps it), a "Leaving
  armistice" notice, a new shard or log, and 30 minutes of log time after
  the call (`ATC_HINT_MAX_MS`). The stop line does not end it (it follows the call within
  seconds, while you are still there).
- The handle and ids in the line are never kept. No event is emitted.
- Not sent over the bridge (`public_signals` is unchanged).

**Measured, not enforced.** In the owner's logs every Establish line with an `AImodule_ATC_`
partner names the login handle of that same log file (1,934 of 1,934 lines, 464 files, no
mismatch), so the line is written for the local player's own calls. The code does not check
the handle (a line naming another handle would still set the hint); given the data that is
accepted, and the handle is never kept.

## 3. Checks

**(a) Missile warning lamp.** The frame's annunciator block (`vehicle.state.annunciators`,
`sc.game.telemetry.v1.VehicleAnnunciator` in the schema read from the user's own executable)
has ten keys; the missile one is `misl`, a single `AnnunciatorState` (off, nominal, minor or
major, on or flashing). There is no separate "missile lock" and "incoming missile" field.
`frames.rs` `LAMP_KEYS` already reads `misl`, `LampStrip` shows it as **Missile**, and the
default rule `missile_warning` fires on it going major (since 1.13.0 the stages `missile_locked`
and `missile_incoming`, see [telemetry-alerts.md](../../telemetry-alerts.md)). Nothing dropped; no change.

**(b) Quantum fuel.** The frame carries `vehicle.state.flight.instruments.quantum_fuel`;
`frames.rs` reads it into `Ship.quantum_fuel` and the cockpit shows it as the **Quantum**
gauge beside hull, shields and hydrogen (and *unknown* in a seat without the pilot's
instruments). The quantum strip itself shows spool, calibration, destination, time and
distance only. The value is shown, not dropped; it was not duplicated into the strip, to keep
the UI change small.

## Checks run

See the pull request for the numbers: `cargo test -p starorg-telemetry`, the app crate's lib
tests (samples regenerated with `UPDATE_CONTRACT_SAMPLES=1`), `cargo fmt --check`, clippy as
CI runs it, and in `app/`: `npm run check`, `npm test`, `npm run build`.

## Open

- Confirm the plural refinery notice in a real log (several orders finishing together).
- Confirm in game that the ATC hint reads well at a few landing zones and stations.
