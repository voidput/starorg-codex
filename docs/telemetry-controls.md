---
title: Live telemetry control states
tags: [docs]
updated: 2026-12-22
---

# Live telemetry control states

What the Actions panel shows next to an action ("Gear · DOWN"), where it comes from and what
differs from sc-telemetry, the tool it was ported from (same owner, MIT; `sctelemetry/controlstate.py`,
`shipcaps.py`, `data/action_state_map.json` and `docs/telemetry/action-state-map.md` at commit
`9d74f91`). Code: `crates/starorg-telemetry/src/controls/` (map, resolver, tests),
`crates/starorg-telemetry/data/action_state_map.json` (the map, byte for byte),
`crates/starorg-telemetry/src/shipcaps.rs` (ship capabilities), the `telemetry_control_states`
command (`app/src-tauri/src/contract/telemetry.rs`) and
`app/src/components/telemetry/ActionsPanel.svelte`.

## The map

`action_state_map.json` links each triggerable action to the telemetry field its state shows:
35 groups, 100 mapped actions, 25 stateless patterns (actions with no state, such as emotes, eject
or `v_salvage_*`). A group has a dotted `path` into the frame (or `path_by_master` per NAV/SCM, an
`alt_path` fallback), a `kind` and its actions, each `toggle`, `on`, `off`, `cycle`, `show` or
`{active_when}`.

| Kind | Reads | Shows |
|---|---|---|
| `bool` | true / false (`invert` flips) | the group's labels, `OFF` / `ON` by default |
| `enum` | an enum name minus its prefix | the label for the key, `on` lists the keys that count as on |
| `availability` | `{enabled, active}` | `ON` (active), `ARMED` (enabled only), `OFF` |
| `annunciator` | `ANNUNCIATOR_STATE_*` | `NOM`, `MINOR`, `MINOR!` (warn), `MAJOR`, `MAJOR!` (crit) |
| `value` | a number (the game's FLT_MAX means absent) | `format`, e.g. `peak 12.3 G` |
| `any_bool` | `weapons[*].ready_to_fire` | `GUNS` / `NOT GUNS` |

`caution` marks the state the pilot normally does not want: gear down (not while landed:
`caution_unless`), doors open, door locks off, G-safe off, ship, shield, thruster or weapon
power off. Only the field of `v_lights` was confirmed live as reacting to its action; 15 groups
are `verified` (their field was seen changing in recordings), 20 are not.

## What a button shows

Resolved in Rust from the latest frame (live or replay), asked for about once a second by one
shared store per window (`lib/stores/controls.svelte.ts`) while any button is drawn (the
Actions tab or page, the quick bar; not while they only show why nothing can be pressed, nor
while the Actions tab's card is scrolled away), through the window's own transport: the main window and the
display call `telemetry_control_states` on this PC, a paired device asks the PC over LAN view.
Never sent with each frame (the list is several times a frame's size). Reading a state never
presses anything.

- The text is always there: `Group · STATE`. The colour adds to it and follows caution, not
  on/off: amber with a warning icon for a state the pilot does not want, red for a `MAJOR`
  annunciator, plain for the rest.
- Resolution order: no frame for over 3 s reads `NO DATA`; no vehicle `NO SHIP`; a mode game data
  says the ship lacks `NO MINING` (and the like); a field the frame does not carry `N/A` (neutral,
  never a warning); else the state.
- A group not yet seen changing in game shows no state at all: no word, no lit edge, no tone,
  no "(on now)" and no `aria-pressed`; the button reads as its action's own words ("Open
  doors", "Prox assist on"), so the on, off and toggle of one group stay told apart, and its
  tooltip and description say *The game does not report this state*. No `?` mark anywhere.
- Operator modes (`v_set_mining_mode`, salvage, refuel, scan, quantum, guns): the game answers OK
  even on a hull without the hardware, so game data labels them. The label is information only:
  the button stays pressable (game data can be stale, a loadout changed).
- A press is optimistic (`lib/cockpit/press.ts`): the button goes pending at once, and shows the
  predicted state (italic) only when both labels of that group were seen this session and the
  group is two-state (`bool`, `any_bool`, `availability`, `enum` with an on/off); annunciators
  (radar ping, quantum spool), values, cycles and the set actions of NAV / SCM and the operator
  modes never predict. A read
  that differs from the state before the press confirms it; three fast reads follow an OK. A
  `verified` group whose state has not moved 2.5 s after an OK shows `No change` and its real
  state; an unverified group just ends pending, with no claim. No answer in 15 s gives up.
- A press shows its answer on the chip for 1.5 s (`SENT`, `TOO SOON`, `REFUSED`, the game's
  status). `FAILED` on a group with a known issue (doors, door locks) reads `UNSUPPORTED`, and that
  group shows `N/A` for this ship class until Refresh.
- A line under the action carries the group's known issue and note, and the capability text,
  so touch users see what a tooltip would say.

## The cockpit's own buttons

With **Cockpit buttons** on (stage 1.5 of [the interactive cockpit](plans/specs/telemetry-interactive-cockpit.md)),
the Live page's and the display's cockpit read the same states (the same store, polled only while
those buttons draw, never in a replay) and press directly: `lib/cockpit/cockpitControls.ts` maps
each element to its group and actions, `lib/cockpit/hold.ts` turns a press into a tap, a hold, an
armed release or "off", and `components/telemetry/controls/CockpitButton.svelte` draws it.

- The action: the set action for the opposite of the state now ("on" while off), else the toggle
  when that set action is not listed or the state is unknown. So switching power or thrusters on
  is a plain tap (`v_power_set_on` is not dangerous); only the off and toggle actions arm.
- Shields and G-safe: a tap switches on, a 0.6 s hold switches off; while on a tap sends nothing
  (the control says HOLD = OFF).
- What a release sends is `cockpitPlan` (pure): the action chosen at the press, or nothing when
  the choice moved meanwhile (a state change, a failed read, another ship). The browser's click
  is the press's own however late it comes; only a click with no press before it and no pointer
  behind it is an assistive click (a tap, or the PC's dialog for a dangerous action).
- A value or an annunciator group (Peak G's reset) never gets "No change"; a failed read of the
  control states makes the cockpit inert (*No data*) until a read works.
- `verified` decides what the corner badge may claim: the map's flag and the state's own must
  both be true for **ON** / **OFF** and `aria-pressed`. The `power` group is not verified, nor are
  `prox`, `radar` and `qdrive`: their lamps show no state, the power mark alone (RADR: **PING**;
  QDRV only its arming triangle); the tooltip says why; never ON, OFF or `No change`.
- A device: holds become taps (`hold_ms` is never sent; the LAN route refuses it), and the
  dangerous lamps read *On the PC only* (the PC's `pc_only` names), whatever else is allowed.
- The press book, pending, answers and rollbacks are the buttons' own (above); the cockpit's
  one status speaks them.

## A group on its own (2.x signals)

Each map group also has a signal id for the 2.x signal bus (`gear` is `control.gear`,
`power_shields` is `control.power.shields`). The table is `CONTROL_SIGNALS` in
`crates/starorg-telemetry/src/publish.rs`; the ids and their state keys are in
`crates/starorg-signals/src/table.rs`. A test holds the map and the two tables together.

`controls::group_state` gives a group's state without an action: no data, no ship, absent, or
the state with its caution flag. It uses the same path and vehicle rules as a button. What
belongs to one button stays out of it: lit, the capability gate (`NO MINING`) and the button
text. Nothing reads these signals yet (see the
[signals spec](plans/specs/v2-signals.md)).

## Ship capabilities

From the streamed channel's game data already in memory (`shipcaps::derive`): mining (a mining
laser or a mining role), salvage and refuel (role), tractor, guns (a gun or a turret), scan
(radar), quantum, quantum enforcement, EMP, missiles (racks), cargo and its SCU. Variants that
share a class are merged (a capability counts if either has it). The class is the telemetry
`class_name`, the record name minus `EntityClassDefinition.`. Only game data already read or
cached is used: no extraction for this, no file of its own, no environment variable, no download.
Without game data for the class nothing is labelled.

## What differs from sc-telemetry

- One resolver, in Rust, for the app (and later the bridge). The source's JavaScript emulation
  layer is not ported; parity with the OpenDeck plugin's `actionstate.js` is held by golden
  vectors generated once from it (`controls/golden.json`, 11 frames x 2 capability sets) and
  number-format cases pinned as tests (`12.25` -> `peak 12.3 G`, `-0.04` -> `0`, `2.45` -> `2.5`).
- Capabilities: no file candidates, mtime polling, cache file or hub download; no salvage
  dataset list and no upstream `capabilities` object (the app's ship model has neither).
- All 35 groups ship, the unverified ones with no state shown (the mark alone; the tooltip says
  why), not only the verified ones.
- The dangerous list gained `v_jettison_volatile_cargo` (9 actions, as in the source). It stays
  separate from the stateless list: the two overlap but mean different things.
