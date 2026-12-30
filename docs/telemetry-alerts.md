---
title: Live telemetry alerts
tags: [docs]
updated: 2026-12-30
---

# Live telemetry alerts

How the app's alerts over live telemetry work, which rules ship by default and what differs
from sc-telemetry, the tool they were ported from (same owner, MIT; `sctelemetry/alerts.py`,
`data/alerts.default.json` and `docs/telemetry/alerts.md` at commit `9d74f91`). Code:
`crates/starorg-telemetry/src/alerts.rs` (engine), `crates/starorg-telemetry/data/alerts.default.json`
(rules), `app/src-tauri/src/telemetry.rs` (`AlertHub`: when they run and how they are delivered).
The game-context tracker the Live screen shows sits beside it in
`crates/starorg-telemetry/src/context.rs`.

## When alerts run

- The rules are read while a live stream runs. Anybody is told only while the user's own
  Notifications choice is not Off. It is Off by default and separate from Metrics and game
  actions.
- With Notifications Off the result goes to one place: the `alert.*` values of the user's own
  screens (the ready-made screens and the designer's, in the app and on the display window;
  `telemetry_signals`, `SignalFeed::screens`). The signal bus itself (plugins,
  lights) and the stream overlay's panel sources read `N/A` then, the bridge and the Alerts panel
  are empty, and no toast, sound or callout is made. Turning Notifications on takes what holds then as
  the baseline, so there is no burst (`AlertEngine::rearm`).
- A rule the user switched off reads `N/A` everywhere ("Alert switched off" on a screen).
- Frame rules see every frame the screen gets (at most 10 a second). Event rules see the new
  Game.log events when "Read Game.log events" is on too, and the frames' own game events
  (`events.events[].type`, counted once although the game repeats one on about three frames).
- A replay never fires an alert: alerts are of the live game only.
- Delivery is the webview's: a toast, and with "In app + sound" a tone made in code and, with
  speech on, a callout in one of the computer's own voices. The host strips the tone and the
  speech text the user did not choose. No process is started. With "In app" the alert still
  carries its sound plan, marked as not for the PC (`pc_sound` false): a paired device with its
  own sound on plays it ([spec](plans/specs/alert-sounds.md#paired-devices-built)).

## How a rule fires

- `threshold` (`path op value`, with `rearm` hysteresis), `transition` (a value enters a set,
  e.g. an annunciator going `MAJOR_*`; with `from`, only when the last value outside the set
  is one of `from`), `edge` (a boolean flips), `composite` (`all`, `any`,
  `not` of conditions) and `event` (an event of a kind whose typed fields equal `match`).
- Never spam: the first frame, the first 1.5 s after a vehicle appears or changes, the first
  frame after a gap of more than 3 s, stepping into a rule's scope and a guard (`when`) turning
  true are baselines. A condition already true then fires only after it has cleared. A rule with
  `on_entry` fires on stepping into its scope instead (out into vacuum).
- Missing data never fires: a field the build lacks, NaN, the `FLT_MAX` sentinel, a gauge with a
  max of 0.
- A debounce means the condition must hold that long; a cooldown delays the next alert but
  never drops it. A stronger rule (`supersedes`) silences its weaker sibling in the same frame.
- Event rules have no baseline: an event older than 30 s by its own time (a Game.log read from
  its start) never fires; only the cooldown applies. They match on the event kind and its typed
  fields, never on its text (no pattern, no regex).
- Derived values a rule can watch: `$oxygen` (current / max), `$hunger` and `$thirst` (current /
  max, 1 is full), `$decoys` and `$noise` (countermeasures of that type, none when the ship lists
  no such type), `$shield_faces_down` (faces at 0 that are not tuned away) and `$quantum_seen`
  (quantum fuel has read above 0 on this vehicle).
- The rules whose condition holds in the latest frame, fired or not, are listed as `active` in
  the alerts view (sc-telemetry `active_now`); empty once the stream stops or drops.

## Changing a rule

Settings > Add-ons > Live telemetry > Alerts and sounds lists every rule. Per rule the user
can turn it off, change its cooldown and, for a threshold rule, its threshold (the re-arm point
moves with it). The changes are saved in `config.toml`
(`[experimental.telemetry_alerts.<id>]`: `enabled`, `cooldown_s`, `value`, `rearm`); a saved
change that no longer fits a rule is skipped with a warning. There is no rules file of the
user's own.

## Default rules

53 rules: 41 on frames, 12 on events. Generated from `crates/starorg-telemetry/data/alerts.default.json`.
Verified "no": the rule's data source has not been seen changing in a recording, so the trigger
is a reasonable guess, not observed behaviour.

| Rule | Fires when | Severity | Scope | Cooldown | Default | Verified |
| --- | --- | --- | --- | --- | --- | --- |
| `boost_low` | `vehicle.state.flight.instruments.boost.reserves` ≤ 0.25 (re-arms at 0.35); while `vehicle.state.power.engines` == true | warn | vehicle | 15 s | on | yes |
| `boost_empty` | `vehicle.state.flight.instruments.boost.reserves` ≤ 0.01 (re-arms at 0.1); while `vehicle.state.power.engines` == true; silences boost_low | warn | vehicle | 20 s | on | yes |
| `hydrogen_low` | `vehicle.state.flight.instruments.hydrogen_fuel` ≤ 0.2 (re-arms at 0.25); while `vehicle.state.power.engines` == true | warn | vehicle | 60 s | on | yes |
| `hydrogen_critical` | `vehicle.state.flight.instruments.hydrogen_fuel` ≤ 0.1 (re-arms at 0.15); while `vehicle.state.power.engines` == true; silences hydrogen_low | critical | vehicle | 60 s | on | yes |
| `quantum_low` | `vehicle.state.flight.instruments.quantum_fuel` ≤ 0.2 (re-arms at 0.25); while `$quantum_seen` == true and `vehicle.state.power.engines` == true | warn | vehicle | 120 s | on | no |
| `shields_low` | `vehicle.state.shields.level` ≤ 0.25 (re-arms at 0.4); while `vehicle.state.power.shield_generators` == true and `vehicle.state.power.shield_emitters` == true | warn | vehicle | 15 s | on | yes |
| `shield_face_down` | `$shield_faces_down` ≥ 1; while `vehicle.state.power.shield_generators` == true | warn | vehicle | 10 s | on | no |
| `shield_emitters_lost` | `vehicle.state.power.shield_emitters` == false and `vehicle.state.power.shield_generators` == true | critical | vehicle | 15 s | on | no |
| `hull_half` | `vehicle.state.health` ≤ 0.5 (re-arms at 0.6) | warn | vehicle | 30 s | on | no |
| `hull_critical` | `vehicle.state.health` ≤ 0.25 (re-arms at 0.35); silences hull_half | critical | vehicle | 30 s | on | no |
| `missile_lock` | stage 1, lock warning: `vehicle.state.annunciators.misl` enters MINOR_ON, MINOR_FLASHING from NOMINAL, OFF | warn | vehicle | 10 s | on | no |
| `missile_locked` | stage 2, missile locked: `misl` enters MAJOR_ON from NOMINAL, OFF, MINOR_ON, MINOR_FLASHING | warn | vehicle | 5 s | on | no |
| `missile_incoming` | stage 3, missile inbound: `misl` enters MAJOR_FLASHING | critical | vehicle | 2 s | on | no |
| `hit_warning` | `vehicle.state.annunciators.hit` enters MAJOR_ON, MAJOR_FLASHING | warn | vehicle | 15 s | on | yes |
| `proximity_warning` | `vehicle.state.annunciators.prox` enters MAJOR_ON, MAJOR_FLASHING | warn | vehicle | 10 s | on | yes |
| `oxygen_low` | `$oxygen` ≤ 0.25 (re-arms at 0.35) | critical | any | 30 s | on | no |
| `health_half` | `actor.vitals.health.current` ≤ 50 (re-arms at 60); while `actor.vitals.health.current` > 0 | warn | any | 30 s | on | no |
| `health_low` | `actor.vitals.health.current` ≤ 30 (re-arms at 40); while `actor.vitals.health.current` > 0; silences health_half | critical | any | 30 s | on | yes |
| `hunger_low` | `$hunger` ≤ 0.25 (re-arms at 0.35); while `actor.vitals.health.current` > 0 | warn | any | 120 s | on | no |
| `hunger_critical` | `$hunger` ≤ 0.1 (re-arms at 0.15); while `actor.vitals.health.current` > 0; silences hunger_low | critical | any | 120 s | on | no |
| `thirst_low` | `$thirst` ≤ 0.25 (re-arms at 0.35); while `actor.vitals.health.current` > 0 | warn | any | 120 s | on | no |
| `thirst_critical` | `$thirst` ≤ 0.1 (re-arms at 0.15); while `actor.vitals.health.current` > 0; silences thirst_low | critical | any | 120 s | on | no |
| `radiation` | `actor.environment.ambient_radiation_rate` ≥ 0.3 (re-arms at 0.2) | warn | any | 60 s | on | no |
| `radiation_critical` | `actor.environment.ambient_radiation_rate` ≥ 0.7 (re-arms at 0.5); silences radiation | critical | any | 60 s | on | no |
| `body_cold` | `actor.vitals.body_temperature.current` ≤ 35.0 (re-arms at 35.5); while `actor.vitals.health.current` > 0 | warn | any | 120 s | on | no |
| `body_cold_critical` | `actor.vitals.body_temperature.current` ≤ 34.0 (re-arms at 34.5); while `actor.vitals.health.current` > 0; silences body_cold | critical | any | 120 s | on | no |
| `body_hot` | `actor.vitals.body_temperature.current` ≥ 39.0 (re-arms at 38.5); while `actor.vitals.health.current` > 0 | warn | any | 120 s | on | no |
| `body_hot_critical` | `actor.vitals.body_temperature.current` ≥ 40.0 (re-arms at 39.5); while `actor.vitals.health.current` > 0; silences body_hot | critical | any | 120 s | on | no |
| `unbreathable` | `actor.environment.breathable_atmosphere` becomes false | warn | on_foot | 30 s | on | no |
| `gear_overspeed` | `vehicle.state.flight.state.gear` == DEPLOYED and `vehicle.state.flight.instruments.speed` > 120 and `vehicle.state.flight.state.is_landed` == false | warn | vehicle | 30 s | on | yes |
| `g_load` | `vehicle.state.flight.instruments.g_meter.current` >= 9 and `vehicle.state.flight.settings.ifcs_g_safe.active` == false | warn | vehicle | 20 s | on | yes |
| `decoys_empty` | `$decoys` ≤ 0 (re-arms at 1) | warn | pilot | 30 s | on | no |
| `noise_empty` | `$noise` ≤ 0 (re-arms at 1) | warn | pilot | 30 s | on | no |
| `crimestat_raised` | `actor.state.crime_stat` ≥ 1 (re-arms at 0.5); while `game.state` == IN_GAME | warn | any | 30 s | on | no |
| `crimestat_high` | `actor.state.crime_stat` ≥ 3 (re-arms at 2.5); while `game.state` == IN_GAME; silences crimestat_raised | critical | any | 30 s | on | no |
| `server_fps_low` | `game.debug.server.fps` ≤ 10 (re-arms at 15); while `game.state` == IN_GAME and `game.debug.server.fps` > 0 | warn | any | 120 s | on | no |
| `ping_high` | `game.debug.network.ping_ms` ≥ 200 (re-arms at 150); while `game.state` == IN_GAME | warn | any | 120 s | on | no |
| `packet_loss` | `game.debug.network.packet_loss_percent` ≥ 2 (re-arms at 1); while `game.state` == IN_GAME | warn | any | 120 s | on | no |
| `leaving_armistice` | event `zone` with armistice=false | info | any | 10 s | on | yes |
| `session_join` | event `session_join` / `session_shard_change` | info | any | 5 s | on | yes |
| `session_dropped` | event `session_dropped` | warn | any | 10 s | on | yes |
| `session_hub_down` | event `session_hub_down` | warn | any | 30 s | on | yes |
| `session_hub_up` | event `session_hub_up` | info | any | 30 s | on | yes |
| `session_queue` | event `session_queue` | info | any | 30 s | on | yes |
| `qt_arrived` | event `qt_arrived` with own=true | info | any | 5 s | on | yes |
| `you_died` | event `actor_dead` | critical | any | 30 s | on | no |
| `you_down` | event `actor_downed` | critical | any | 30 s | on | no |
| `corpse` | event `corpse_items` | info | any | 30 s | off | yes |
| `contract_ready` | event `contract_ready` | info | any | 0 s | on | no |
| `refinery_done` | event `refinery_done` | info | any | 0 s | on | no |
| `qt_available` | `$qt_floor_margin` ≥ 0 in NAV with `$quantum_seen` (re-arms at −250 or −15 % of the floor, the deeper) | info | vehicle | 300 s | on | no |
| `pull_up` | `$time_to_ground` ≤ 4 s (re-arms at 8), in a spaceship with the gear up, not landed; for 0.3 s | critical | pilot | 10 s | on | no |
| `heart_rate_high` | `actor.vitals.heart_rate` ≥ 160 (re-arms at 130) for 3 s while alive | warn | any | 120 s | off | no |
| `injury_severe` | event `injury` with severity=severe | critical | any | 5 s | on | yes |
| `injury_moderate` | event `injury` with severity=moderate | warn | any | 5 s | on | yes |
| `injury_minor` | event `injury` with severity=minor | info | any | 5 s | off | yes |

Notes on the table:

- **Missile stages** (`missile_lock` -> `missile_locked` -> `missile_incoming`). The game
  exposes only the missile lamp `misl` (NOMINAL, OFF, MINOR_ON, MINOR_FLASHING, MAJOR_ON,
  MAJOR_FLASHING): no target, missile type, size, count or shooter. What is known: two combat
  recordings go NOMINAL -> MAJOR_ON -> MAJOR_FLASHING, and in 20 local recordings MINOR was
  never seen. What is a guess: MINOR = being locked (stage 1), MAJOR_ON = locked with a missile
  (stage 2), MAJOR_FLASHING = missile fired (stage 3). The states are real; their meaning is
  inferred from the order, so all three are marked unverified. Stage 1 fires only from NOMINAL
  or OFF and stage 2 only from below MAJOR (easing off MAJOR to MINOR, or flashing back to
  steady, is not a new lock); stage 3 fires on every entry into MAJOR_FLASHING. Each stage has
  its own cooldown, so stage 1's 10 s never silences stage 2, and stage 3 supersedes the other
  two. Stage 3's cooldown is 2 s, so a second missile fired right after the first is called out. Stage 2 is a warning and stage 3 critical, so stage 3 cuts in over a stage 2 still
  sounding; stage 3 also cuts off any other alert still sounding, a critical one too, and goes
  ahead of everything waiting (a voice pack line can run 4-5.5 s); a lower stage still waiting to play is dropped when a higher one arrives. These
  replace `missile_warning` (lamp -> any MAJOR, critical) of 1.12: a saved change to it (on or
  off, cooldown, its own sound) is read as the same change to `missile_locked` and
  `missile_incoming`. With "Critical alerts only", stage 2 no longer sounds (stage 3 does).
- `server_fps_low`, `ping_high` and `packet_loss` read the `game.debug` block, which only a
  debug display setting fills. No real frame has carried it yet: unverified, silent without it.
- `you_died` and `you_down` need the frames' own game events (`GAME_EVENT_TYPE_ACTOR_DEAD`,
  `_DOWNED`). Whether a current build sends them is not verified; until it does, these two
  never fire.
- `leaving_armistice` reads the zone notice through the app's own zone classifier (leaving,
  left or exiting an armistice zone), `qt_arrived` the arrival's `own` field (your ship) and
  `corpse` the item count. `corpse` is off by default: a corpse's item list is not a death
  signal (a kill nearby streams the victim's list too).
- `contract_ready` is codex's own (not in sc-telemetry): the Game.log reader checks the farm
  every 2 s ([missions](telemetry-missions.md)) and reports each farmed contract's cooldown
  once when it is certainly back: past its latest time ("Contract is back: ..."), or past its
  earliest when no latest is known ("Contract may be back (estimate): ..."). The first check
  after the reader starts only takes note, and so does the first after a long Game.log or the
  older logs have been read in, after a new Game.log and after new cooldown timers (so a
  cooldown that ended long ago never fires); nothing fires while the farm is quiet. The
  name is game data's title or the contract's debug name, never the toast's title.
- `refinery_done` is codex's own too: the HUD notice `A Refinery Work Order has been Completed
  at <station>` (seen in a real log) becomes a `refinery_done` event with `count` and
  `station`; the toast is the event's text ("Refinery work order ready at <station>"). The
  counted plural (`<n> Refinery Work Orders have been Completed at ...`) is read too but is
  UNVERIFIED: a guess from the wording, never seen in a log. The notice names the station,
  never the order, and the game often writes it only at login; an old one read at start is
  past the 30 s event age and fires nothing. Cooldown 0: orders ready at several stations
  arrive in the same second at login and each gets its toast (the game writes one
  `Added notification` line per notice; its repeats are other lines, not read). Spec:
  [telemetry-refinery-atc](plans/specs/telemetry-refinery-atc.md).
- `qt_available` is codex's own: "Quantum available (est.)" once a ship in NAV climbs past the
  estimated quantum floor of the planet or moon it is at. `$qt_floor_margin` is the frame's
  altitude (`altitude`, else `radar_altitude`) minus that floor, which the app hands the engine
  per frame with the body's key (`AlertEngine::set_qt_floor`) from the streamed build's
  `game-bodies` ([telemetry-qt-floor](telemetry-qt-floor.md)); the host holds the last body's
  floor for 4 s over frames that name none. With no body or no data it has no value and the
  rule stays silent. Only with a quantum drive seen on the vehicle (`$quantum_seen`). A floor
  after none, or another body's, is a new baseline: arriving above a floor or flying level
  onto a body with a lower one does not chime. It re-arms 250 m or 15 % of the floor below it,
  whichever is deeper (the engine applies the 15 % to any threshold on `$qt_floor_margin`),
  with a 300 s cooldown, so low NAV flight around the floor does not repeat it; switching to
  NAV above the floor is a baseline, not a crossing. Unverified: the floor is modelled and has
  never been checked in flight.
- `pull_up`: `$time_to_ground` is the radar altitude divided by the sink rate, in seconds. It reads
  999 (far away) below a sink rate of 20 m/s and in quantum travel, and has no value without a radar
  altitude, so a slow approach is silent. It counts the present sink rate only: rising ground
  ahead in level flight is not seen. Unverified: the 4 s and the 20 m/s have never been tried in flight.
- `heart_rate_high` is off by default: how high a sprint alone takes the pulse is not known. 160 is
  where the panels turn the pulse red.
- `injury_severe`, `injury_moderate` and `injury_minor` read the HUD notice `<Severity> Injury
  Detected - <Part> - Tier <n> Treatment Required` from Game.log (seen in 4.10 and 5.0 builds, not
  in every one) as an `injury` event with `severity`, `part`, `part_text` and `tier`; the toast is
  the event's text ("Severe injury: torso. Tier 1 treatment"), the speech "Severe injury, torso"
  (`{part_text}`). A repeat of the same notice for the same part within 60 s is no new event. Minor is off
  by default: minor injuries come often and a med pen treats them. A severity the app does not know
  fires no rule ([spec](plans/specs/telemetry-injuries.md)).

## Alerts about your team

Not in this version: they need the relay, which [left the app in 2.3](user-guide.md#share-with-a-relay). In 2.0 to 2.2:

Three rules come from your [relay's room](user-guide.md#see-my-team), not from the game's stream. They run only
while See my team is on, and follow the same Notifications choice. Their words are fixed: no name, ship or
place. They stay on this PC: no paired device, stream overlay, bridge or voice pack gets them.

| Rule | Says | Severity |
|---|---|---|
| `team_down` | Teammate down | critical |
| `team_dead` | Teammate dead (only when the game itself said so; no sound) | info |
| `team_help` | A teammate needs help | warning |

A member who was already down when you joined raises none.

## Kept different from sc-telemetry on purpose

- Opt-in: nobody is told of anything until the user picks a Notifications choice; only the
  user's own screens show what holds.
- A replay fires nothing (sc-telemetry re-baselines on a replay loop and alerts on it).
- Audio stays in the webview: no OS player, no TTS process, no audio router, no bridge-side
  playback; sc-telemetry's `settings` block (sounds, TTS, speech gap, queue) is not ported.
- No user-authored rule file, no rule validation or merge of one, and no endpoint that changes
  rules: four per-rule overrides in `config.toml` instead.
- Event rules match typed fields, not `detail_re` text patterns.
- The engine evaluates every frame the screen gets; sc-telemetry's 20 Hz `max_eval_hz` limiter
  is not needed while the host throttles to 10 Hz.
- Fixed values: settle 1.5 s, stale gap 3 s, event age 30 s (sc-telemetry has them as
  settings).

sc-telemetry's own alerts doc (at `9d74f91`) has drifted from its data: its table lists
`corpse` as a critical "Corpse marked" alert while the rule is info, without speech and off, and
omits `session_dropped`, `session_hub_down`, `session_hub_up`, `session_queue`, `you_died` and
`you_down`. The table above is generated from the data file, so it cannot drift that way.

## Game context

`context.rs` reads each frame as one of `offline`, `loading`, `menu`, `onfoot`, `eva`,
`pilot`, `gunner`, `crew`, with the vehicle type, ship class (never an entity id) and master
mode. A new reading must hold 1.5 s before it is shown, going offline 5 s; leaving offline,
loading or menu applies at once. The crew role known for a vehicle sticks while the game reads
it as unspecified for a few frames after taking a seat. Within 2 s of a frame's seat, spawn or
death event a clear reading in the event's direction applies at once (unverified: see above
about frame events; without them only the hold applies). The Live screen's status strip shows
it as one word while the link is connected.
