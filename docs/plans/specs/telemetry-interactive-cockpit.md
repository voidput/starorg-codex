---
title: "Interactive cockpit: stateful controls, panels, layouts, windows and sharing"
tags: [docs, plans, specs]
status: active
updated: 2026-12-29
---

# Interactive cockpit: stateful controls, panels, layouts, windows and sharing

Owner asks (2026-12-21): "we need our telemetry page more interactive" (with a reference picture of
a wide touch dashboard: a status strip, three panels with their own tabs and Auto, stateful
control buttons, a quick-actions bar, page dots); "more customizable with ability to do multiple
screens or popouts and configurations with drag/drop for each one"; "also saving exporting
configs for friends".

The reference is used for the kind of interaction and the density only. Wording, layout, names
and look are this app's own.

Surfaces: Cockpit > Live telemetry (main window), the telemetry display window(s), pop-out panel
windows, and the LAN paired page (phone or tablet).

> **2026-12-29:** the display window has no pages of its own any more: it shows a cockpit (a screen design,
> [v2-panel-designer](v2-panel-designer.md)). Where this note gives the display a quick bar, an Actions page,
> cockpit buttons on its Cockpit page or "Classic", that now holds for the Live telemetry page and a paired phone only.

## 0. Rules this keeps

- One owner per setting ([cockpit-group](cockpit-group.md)). New settings get one owner each (section 6).
- Game actions: the same gate everywhere. "Allow game actions" (`gameActionsOn`), on the display
  and on a device also a live stream connected to the game (`localReady`, lan/actions.rs
  `readiness`), the Rust gate behind `telemetry_trigger`. Dangerous actions
  (`trigger::DANGEROUS`, 9 names) ask every time on the PC with `dangerConfirm`; on a device they
  are `pc_only`: named, never pressable. One tap is one press; no hold or repeat off the Actions tab.
  *Amended by stage 1.5:* the cockpit's own elements may hold (holdable actions, the PC only) and
  arm a dangerous action with a 1 s hold instead of the dialog (the PC only); still no repeat.
- The wallet balance is never stored, shown, served or exported ([privacy](../../privacy.md),
  "Wallet changes and payouts"). Only the existing changes: `MissionWallet.net/income/spent`,
  `SessionSummary.rate_h`, `FarmSession.earned/rate_h`, payouts. No new money field.
- The display windows call only the commands in `app/src-tauri/display-commands.json`
  (`display::guard`). A device gets only `REMOTE_SERVED` and `REMOTE_ACTIONS`.
- Touch rules of the display (44 px targets, 8 px gaps, nothing hover-only), the webview zoom
  from Rust, the maker theme (`maker-frame`, `data-maker-pos`), "Follow what I'm doing"
  (`followPage`, `followStep`, 10 s idle wait, a manual pick pauses until the context changes).
- No game data and no real player data in the repo; mocks stay synthetic.

## 1. What exists and what is missing

| Element | Exists (type, file) | Missing |
|---|---|---|
| Page tabs, auto mode | `ALL_DISPLAY_PAGES` (cockpit, missions, session, actions), `DisplayBar`, `DisplayPages` (scroll-snap swipe), Follow (`lib/follow.ts`, `lib/followPage.ts`: foot, ship, ground, quantum, mining, salvage) | `DISPLAY_FOLLOW` maps every context to Cockpit; no Farm, Log or Stats page on the display (`FarmPanel`, `EventsPanel`, `PlaytimePanel`, `ShipsPanel`, `MissionStatsPanel`, `SessionsPanel` exist for the main window only); no page dots |
| Food, drink | `TelemetryVitals.hunger`, `thirst` (0-1) | nothing |
| Role, ship, flight mode | `TelemetryContext.mode` (pilot, gunner, crew, onfoot, eva), `TelemetryActor.seat`, `operator_mode`, `TelemetryShip.name/class_name` (`shipLabel`), `master_mode`, `seatLine` | nothing |
| Earnings per hour | `SessionSummary.rate_h` (null under 15 min), `FarmSession.rate_h`, `MissionWallet.partial` | by design: no balance |
| Shard | `GameLogSession.shard_short`, `TelemetryPerf.shard_short` (needs "Read Game.log events" or the displayinfo line) | nothing |
| Speed, heading, G, altitude | `TelemetryShip.speed`, `heading`, `g`, `altitude`, `vsi`, `g_peak` (`headingText`, `altitudeText`, `seatView`) | no history series for heading or altitude (`TelemetrySeries` has speed, g, vsi, fuels, hull, shield, health, oxygen, heart rate, body temperature, boost) |
| Bars | `hull`, `shield`, `shield_faces`, `hydrogen_fuel`, `quantum_fuel`, `boost`, `vitals.health`, `oxygen` (`BigGauge`, `shieldView`) | nothing |
| System chips | `TelemetryShip.lamps`: pwr wpn thr shld cool qdrv radr prox hit misl, `level` off/nominal/minor/major/unknown, `flashing` (`LampStrip`, `lampViews`, `LAMP_LABEL`) | a chip has a level only: no cause, no component detail |
| "Switched off" line | `power_off`, `power_known`, `powerOffText`, `POWER_KEYS` | nothing |
| Mission tracker | `MissionsView.active`, `tracked_contract`, `recent`, `summary`; `MissionsPanel` | nothing |
| Timers | `MissionCooldowns.items` (earliest, latest, basis), `farm`, `readyStage`, `CooldownBar` | nothing |
| Pilot | `TelemetryVitals`, `TelemetryActor.crime_stat` (assumed 0-5, unverified above 0) | nothing |
| Session line | `MissionSession.counts`, `FarmSession.runs/earned`, `MissionWallet.net` | nothing |
| Location card | `TelemetryPlace.path/name/armistice`, `GameLogSignals.zone/jurisdiction/location/atc`, `GameLogSession.system`, `placeText`, `whereText` | `TelemetryPlace.jurisdiction` not yet seen in a real frame |
| Control list | `telemetry_actions`: `TriggerableAction { action_name, category, holdable }`, `dangerous`; `groupActions`, `humanName` | categories are the game's own strings; only the mock's are known in the repo |
| Control state | `telemetry_control_states`: `TelemetryControlState { group, text, tone, on, lit, caution, verified, available, reason }`, 35 groups, 100 mapped actions (`action_state_map.json`, [telemetry-controls](../../telemetry-controls.md)); `controlChip`, `CONTROL_GROUP_LABEL`, `pressWord` | polled about 1/s, not pushed; 20 of 35 groups unverified (no state shown); the label of the other state is not in the answer; stateless actions (`v_flightready`, hail, ATC...) have no state by nature; **not on the display window's allowlist** (LAN serves it already) |
| Press | `telemetry_trigger` + gate; `localPad` / `remotePad` (`lib/actionsPad.ts`), `padFeedback`, `padNeedsConfirm`, `ActionDialog` | `ActionsPad` shows no state; state display and polling live inside `ActionsPanel.svelte` only |
| Alerts, sound | `telemetry_alerts`, `telemetry_alerts_mute` (both on the display list), `SoundMuteButton`, `AlertsPanel`; device: `RemoteAlerts` banners | a device has no alerts command (by design) |
| Wallet balance | never | stays never |
| Clock, media, recorder | none | out of scope |

Not available at all, so not designed: target or weapon-group data, missile counts, per-component
damage, a combat signal from the game (section 2.5 derives a "combat" context from the seat and
operator mode only).

## 2. Interaction model

### 2.1 Stateful action button (`ActionButton`)

One component for the Actions tab, the Actions page, the controls panel and the quick bar.

- **Text.** `Group · STATE` from `controlChip` ("Gear · DOWN"); a stateless action shows its
  `humanName` only. An unverified state is not shown at all (no word, no mark; the name alone,
  "The game does not report this state" as its title and description); N/A and NO SHIP still show. No custom labels or icons: the label
  always comes from the action id (also a safety rule for shared layouts, section 8).
- **Colour** follows the existing tones, never colour alone: `caution` amber with the warning
  icon, `crit` red, `lit` highlighted (the action matches the state now: the active one of NAV /
  SCM, of an operator mode), `muted` plain, `na` dashed. Dangerous: red outline and "Asks first".
- **Which action of a group.** A pinned group shows its `toggle` action as one button; set
  actions (`..._set_nav`, `..._set_scm`, operator modes) show as a segmented row where `lit` marks
  the active one.
- **Press, optimistic with rollback** (pure `pressStep` in `lib/cockpit/press.ts`):
  1. tap: the button goes `pending` at once (ring, `aria-busy`); other buttons stay usable unless
     the transport is busy with the same action (the Rust gate still decides).
  2. if the group is two-state (`on !== null`) and the label of the other state was seen this
     session (a per-group memory cache `{ on: text, off: text }`, filled from polls), the button
     shows that predicted text in the pending style; otherwise it keeps the old text with the
     pending mark. Cycles, values and annunciators never predict.
  3. answer OK: `SENT` for 1.5 s and control states are read again at 150, 400 and 900 ms instead
     of waiting for the 1 s tick; the first read that differs ends pending.
  4. rollback: refused, error, non-OK status, or (verified groups only) no change after 2.5 s:
     the real state returns, with `REFUSED`, `TOO SOON`, `UNSUPPORTED` (`pressWord`) or "No
     change" for 1.5 s and the reason in the status line (`triggerText`, `padFeedback`). An
     unverified group never claims "No change".
- **Disabled reasons**, always as visible text (no tooltip-only), `aria-disabled` so focus stays:
  game actions off; game not running / replay; on a device "Actions are off for this device";
  `pc_only` on a device ("On the PC only"); the game does not list the action now ("Not
  available now"); edit mode ("Editing layout"). `NO SHIP`, `NO DATA`, `N/A`, `NO MINING` are
  states, not disablers: the button stays pressable while the gate is ready, as the Actions tab does.
- **Dangerous.** PC: `ActionDialog` every time, also from the quick bar and inside a chip's
  detail. Device: shown disabled with the reason, never sent. Never in a default set.
- **Helmet and air.** `toggleEquipHelmet` is one press for on and off, and the game does not say
  whether the helmet is on. Where the last air reading says not breathable (and in EVA without a
  good reading) the button reads "No air here" (or "Open space") and the press asks in the same
  dialog, "Press anyway". Good air or no reading: as any other action, and nothing calls the air
  safe. `lib/cockpit/helmetAir.ts` decides, `controls.tap` is its one call site, so it holds for
  every button and panel key. A paired device asks too, in its own page: it is served the air
  reading, and what it sends stays one plain press without a confirmation.

### 2.2 Quick-actions bar (`QuickBar`)

- A `role="toolbar"` row (roving tabindex: Left, Right, Home, End) of `ActionButton`s, pinned at
  the bottom of a page (display, phone) or sticky under the tabs (main window). It overflows into
  a horizontal scroll with a "More" button that opens the controls panel's All set; never wraps
  to more than two rows.
- **Per-context sets.** A bar has `sets: { default, foot, flight, combat, ground, mining,
  salvage }`, each an ordered list of action ids (at most 16). The shown set is the one for
  `controlContext` (2.5), falling back to `default`. Switching sets obeys the idle rule (2.4).
- **Edit.** "Edit bar" opens a sheet: the current set as an ordered list (Move up / Move down /
  Remove buttons, drag by handle with pointer events), "Add action" with search over the game's
  list grouped by Flight / Combat / Ship / All, a set picker, "Copy from default", "Reset".
  Works by keyboard and touch; no drag needed.
- **Defaults** (only non-dangerous, only ids in the state map or the stateless list): flight:
  NAV, SCM, flight mode, guns mode, quantum mode, scan mode, gear, lights, doors, door locks,
  shields power, weapons power, gimbals, flight ready; foot: flashlight, mobiglas, starmap,
  visor wipe, with their icons (no ship buttons: they read NO SHIP on foot). An id the game does not list is skipped at render, kept in the set.
- Mute sounds and the alert indicator sit at the bar's end on the PC (`SoundMuteButton`); a device
  keeps its own "Sound on this device".

### 2.3 Panels, tabs and per-panel Auto

Every element is a panel (section 4). A panel may have tabs (WAI-ARIA tabs: Left, Right, Home,
End) and an **Auto** toggle (`role="switch"`, labelled "Auto", state as text "Auto · Combat").

| Panel | Tabs | Auto picks |
|---|---|---|
| Flight | Flight, Combat, Systems | foot: Systems is replaced by the pilot body; flight, ground: Flight; combat: Combat |
| Mission tracker | Mission, Timers, Pilot | a tracked or open contract: Mission; none open and a cooldown running: Timers; on foot with a low vital: Pilot |
| Ship controls | Flight, Combat, Ship, All | `controlContext` |

### 2.4 How panel Auto composes with page-level Follow

- **Follow** (the existing switch, one owner: the display bar and Cockpits > Display settings; key
  `starorg.telemetry.display.follow`) picks the **page**. Each page of a layout lists the
  contexts it is for (`contexts: FollowPage[]`); `DISPLAY_FOLLOW` becomes "the first page of the
  layout that lists this context", and the default layouts list every context on the first page,
  so behaviour is unchanged until the user makes a page per context.
- **Panel Auto** picks the **tab inside a panel**. It is a per-panel option stored in the layout,
  on by default, independent of Follow.
- Both use `followStep`. A panel keeps its own marks (`handled`, `touchedAt` for touches inside
  that panel): a tab picked by hand pauses that panel's Auto until the context changes; a switch
  waits for 10 s without a touch in the panel. Difference from pages: a panel that mounts or
  comes into view with Auto on goes to its context's tab at once (nobody is using it).
- Order when a context changes: Follow moves the page first (if on and idle), then the panels of
  the shown page settle. Neither acts in edit mode, while a dialog or sheet is open, or on the
  Actions page (`followActive`).
- The strip shows one chip "Auto · Flight" next to the Follow switch: the context word
  (`contextWord`), not a second switch.

### 2.5 Control sets and the control context

`lib/cockpit/controlSets.ts`, pure:

- `controlContext(context, snapshot)`: `foot` (onfoot, eva); in a seat: `mining` / `salvage`
  (operator mode), `combat` (context mode `gunner`, or operator mode `guns`, `missile`,
  `turret`), `ground` (ground, gravlev, boat), else `flight` (quantum counts as flight).
- Set membership, group id first: **Flight**: gear, vtol, transform, gsafe, esp, prox, decoupled,
  speed_limiter, gravity_comp, stability, ifcs_core, wind_comp, command, master, qdrive, gmeter,
  light_amp, adv_hud, lights. **Combat**: master, gimbals, magnified_ui, stagger, pip_fade,
  prec_lines, pip_lag, pip_single, operator_guns, power_weapons, power_shields, radar.
  **Ship**: power, power_shields, power_thrusters, power_weapons, doors, door_locks, lights,
  operator. Then category for unmapped actions: `spaceship_movement`, `spaceship_quantum`,
  `spaceship_hud`, `lights_controller` to Flight; `spaceship_weapons`, `spaceship_radar` to
  Combat; `spaceship_power`, `spaceship_general`, `spaceship_operator_modes` to Ship. Anything
  else: **All** only (All is `groupActions`, every listed action).
- A test reads `action_state_map.json` and fails when a group is in no set. Categories the real
  game sends that the table does not know are counted in a dev-only line of the All tab, so the
  table can be extended from real play (not confirmed here).

### 2.6 System chips

*Amended by stage 1.5:* the lamps press their own switch directly (below); the detail sheet
stays stage 2, opened another way. The text that follows is the stage 2 plan.

`LampStrip` chips become buttons (44 px on touch). A tap opens a detail sheet (bits-ui Dialog as
a bottom sheet on touch, a popover on the main window); it never presses an action by itself.

| Chip | Detail | Related controls in the sheet |
|---|---|---|
| PWR | level, the "Switched off" list | power group (dangerous ones ask first) |
| WPN | level | weapons power, gimbals, guns mode |
| THR | level | thrusters power (asks first) |
| SHLD | level, shield and faces | shields power |
| COOL | level | none (no mapped action) |
| QDRV | level, quantum strip | quantum mode; drive engagement asks first |
| RADR | level | ping |
| PROX | level | proximity assist |
| HIT, MISL | level, countermeasure counts when the frame has them | none mapped |

### 2.7 Tappable bars and readouts

*Amended by stage 1.5:* the readouts that own a switch (Shields, Mode, Gear, Peak G's Reset)
press it directly; the sheets stay stage 2 for the others.

A tap (or Enter) opens the same kind of sheet: the value, its last 3 minutes as a sparkline
(`telemetry_history`, `sparkPath`), min and max, and the related controls.

| Readout | Sheet |
|---|---|
| Speed | speed and vertical speed graphs; speed limiter, coupling |
| G | G graph, peak G; reset G-meter, G-safe |
| Heading, altitude | the value and unit only (no series exists) |
| Hull, hydrogen, quantum fuel, boost | graph, low threshold in words |
| Shields | graph, faces; shields power |
| Health, oxygen | graph, heart rate, body temperature, food, drink |

On the main window the sheet also links to the History panel's group.

### 2.8 Status strip

One row above the panels (two rows upright): link badge and channel (as today), the Follow switch
and context chip, page tabs, food and drink meters (text percent plus bar), `seat · ship ·
master mode`, earnings per hour (`rate_h`, hidden while null, "partial" when the wallet says so),
shard short name (only with Game.log on), Mute, the window controls. On the display it replaces
nothing: these are new cells in `DisplayBar`; on the main window they extend the existing header
row; on a device `RemoteBar`. Cells drop in a fixed order when the row is short: shard, earnings,
role line, meters.

### 2.9 Page dots, swipe, keyboard

- Swipe stays `DisplayPages`' scroll-snap. Dots are added under the pages as an indicator
  (`aria-hidden`; the tabs stay the control). On a short window (height under 400 CSS px) the tab
  row collapses to the current page's name with dots; the tabs move into a "Pages" menu button.
- Keyboard: Tab order is strip, page panels in reading order, quick bar. Tabs and the toolbar use
  roving tabindex. Sheets trap focus and return it. No global hotkeys press game actions.
- Reduced motion: no pending animation, state changes swap instantly.

## 3. Layouts per surface and size

Panel ids are from section 4. "Classic" is today's pages, kept as layouts.

| Surface, size (CSS px) | Default "Flight deck" layout | Collapse |
|---|---|---|
| Main window, content >= 1500 | strip; three columns: Flight (readouts, bars, chips) / Mission tracker / Location over Ship controls; quick bar sticky; Alerts and History below, scrolling | |
| Main window, 860-1499 | two columns: Flight / Mission tracker over Ship controls; Location becomes a strip line; quick bar sticky | |
| Main window, under 860 (down to 520x480) | one column: readouts 2x2, bars, chips, quick bar (one scrolling row), then tracker, controls | panel tabs become a select under 420 |
| Display 2560x720 (1707x480, zoom 1.5) | bar with strip 56; three panels 10/7/7 of 24 columns, fit to height; quick bar 56; dots | no vertical scroll |
| Display 1920x540 (1670x470, zoom 1.15) | same three panels | chips one row of ten, bars in two columns |
| Display 1280x360 (zoom 1.0) | page 1: Flight (readouts row, bars two columns, chips) + Ship controls; page 2: Mission tracker + Location; quick bar 48; strip merged into the bar | tab row becomes name + dots |
| Display upright 720x2560 (480x1707) | one column: strip (two rows), readouts 2x2 large, bars, chips 5x2, tracker, location, controls; quick bar fixed at the bottom, two rows | |
| Phone portrait (about 390 wide) | pages: Flight (readouts 2x2, bars, chips), Mission, Controls; quick bar fixed at the bottom, one scrolling row | sheets are full-height |
| Phone landscape (about 800x390) | two columns: Flight / Controls; Mission on page 2; quick bar one row | strip one line: link, context, page name |

Each layout page stores placements per form (`wide`, `desk`, `narrow`); a missing form is derived
by the pure `reflow` (reading order, clamped to each panel's minimum).

## 4. Panel system

### 4.1 Registry (`lib/cockpit/panels.ts`)

A panel type: `id`, `title`, `min` / `max` / `default` size in grid cells, `surfaces`
(`main`, `display`, `pop`, `phone`), `needs` (commands and switches, for the "why it is empty"
line and for hiding it where a surface cannot serve it), `options` (typed, with defaults), and
its component.

| Panel id | Built from | Surfaces | Options |
|---|---|---|---|
| `cockpit` (classic, whole) | `Cockpit.svelte` | all | layout page / strip |
| `status` | cockpit status block, `WarningBand` | all | |
| `readouts` | cockpit flight group | all | which four |
| `bars` | `BigGauge` group | all | which bars |
| `chips` | `LampStrip` + power-off line | all | |
| `quantum` | `QuantumStrip` | all | |
| `vitals` | cockpit pilot block | all | |
| `flight` (tabbed) | readouts + bars + chips | all | tab, Auto |
| `location` | new, from `placeText`, signals | all | |
| `tracker` (tabbed) | `MissionsPanel` parts, `CooldownBar`, `FarmPanel`, vitals | all | tab, Auto |
| `missions`, `session`, `server` (classic) | `MissionsPanel`, `SessionPanel`, `ServerPanel` | all | wide |
| `controls` (tabbed) | `ActionButton`s by set | all | set, Auto |
| `actions` (classic, all) | `ActionsPad` | display, pop, phone | |
| `quickbar` | `QuickBar` | all | bar id |
| `alerts` | `AlertsPanel` | main, display, pop | |
| `history` | `HistoryPanel` | all | group |
| `events` | `EventsPanel` | main, display, pop, phone | (People stays main-only) |
| `stats-*` | `PlaytimePanel`, `ShipsPanel`, `MissionStatsPanel`, `SessionsPanel` | main | |
| `shipmodel` | `ShipModelCard` | main | |
| `refinery` | `RefineryOrdersCard` | main | (its commands not checked here) |

Display and pop-out surfaces get a panel only when every command it calls is on the display list;
a test walks the registry against `display-commands.json` and `REMOTE_SERVED`.

### 4.2 Grid

- 24 columns. A page is `fit: 'height'` (12 rows that fill the window: display pages, pop-outs)
  or `fit: 'scroll'` (40 px rows, grows down: main window, phone).
- Pure engine `lib/cockpit/grid.ts`: `collides`, `move`, `resize`, `compact` (push down on scroll
  pages; on fit pages a drop that does not fit snaps back), `clampToRange`, `reflow`, `firstFree`.
  Node tests only; no DOM.

### 4.3 Edit mode

Entered by **Edit layout** (main: the page header; display: the bar's menu; phone: This device).
While editing: action buttons are inert, Follow and Auto pause, swipe is off, live data keeps
flowing.

- **Pointer** (mouse, pen, touch; pointer events, `touch-action: none` on handles only, no HTML5
  drag and drop): drag a panel by its header handle, resize by the corner handle (44 px on
  touch), both snapping to cells with a ghost outline. This amends the display's "no drag and
  drop" touch rule: drag exists in edit mode only.
- **Keyboard on the grid:** focus a panel, Enter or Space grabs it, arrows move one cell, Shift +
  arrows resize, Enter drops, Esc puts it back. A live region says where it is ("Ship controls:
  column 17, row 1, 7 wide, 12 tall").
- **List editor** (always offered; the only editor on a phone): the page's panels as an ordered
  list with Move up / Move down, width and height steppers within the panel's range, page picker,
  Options, Remove.
- **Add panel:** a catalogue sheet (name, one line, minimum size); panels the surface cannot show
  are not listed. **Options:** tab, Auto, action set, bar, per the registry.
- Undo / Redo (50 steps, this edit session), **Cancel** (discard), **Done** (save), **Reset to
  default** (asks first). Pages: add, rename, reorder, delete, "contexts this page is for".

### 4.4 Grid library or our own

| Candidate | Licence | Notes |
|---|---|---|
| gridstack.js | MIT | complete (drag, resize, touch), framework-free; owns its DOM (fights Svelte 5 rendering), keyboard access is thin, a sizeable addition to the bundle |
| svelte-grid, svelte-grid-extended | MIT | small; Svelte 3/4 era, upkeep uncertain on Svelte 5 |
| interact.js | MIT | gestures only; the grid logic is still ours |
| Muuri | MIT | sorting layouts, no resize, upkeep uncertain |

Sizes and upkeep were not checked online in this pass. **Recommendation: write it.** The pure
engine is needed anyway (node tests, `reflow`, import validation); the keyboard and list editors
are ours whichever library is used; pointer maths must respect the Rust-set webview zoom; and no
new entry in `deny.toml` / `THIRD_PARTY_NOTICES.md`. Fallback if the pointer layer overruns:
gridstack for main and display only.

## 5. Layouts ("configurations")

```ts
interface CockpitDoc { v: 1; rev: number; layouts: Layout[]; bars: QuickBar[]; assign: Assign }
interface Layout { id: string; name: string; surface: 'main' | 'display' | 'phone'; pages: Page[]; bar: string | null; hints?: Hints }
interface Page { id: string; name: string; fit: 'height' | 'scroll'; contexts: FollowPage[];
  panels: { id: string; type: string; opts: Record<string, string | number | boolean> }[];
  forms: Partial<Record<'wide' | 'desk' | 'narrow', { p: string; x: number; y: number; w: number; h: number }[]>> }
interface QuickBar { id: string; name: string; sets: Partial<Record<'default' | ControlContext, string[]>> }
interface Assign { main: string; display: Record<string, string>; pop: Record<string, { type: string; opts: object }>; phone?: string }
interface Hints { aspect?: string; size?: [number, number]; mode?: 'windowed' | 'borderless' | 'fullscreen'; look?: { maker_accent?: 'default' | 'auto'; accent?: string } }
```

- Named, duplicated, renamed, deleted (the built-ins are read-only: duplicate to edit).
  Built-ins per surface: **Classic** (today's pages exactly: one `cockpit` panel, `missions`,
  `session` + `server`, `actions`) and **Flight deck** (section 3).
- **Existing users lose nothing:** with no document saved, the surface uses Classic, and the old
  keys keep their meaning (`...display.page` picks the page, `...display.actionsPage` shows or
  hides the Actions page of Classic, `...telemetry.tab` the Live tab). New installs get Flight
  deck. A one-time card on each surface offers the other.
- Per context: pages carry `contexts`; Follow uses them (2.4). No separate layout per context.
- **Machine-specific state is not in the document:** window geometry, frame, monitor, on-top and
  fullscreen stay in per-window keys (section 7). That keeps export an allowlist copy.
- **Storage.** Stages 1-2: `localStorage` key `starorg.cockpit.doc` (one module writes it,
  `lib/cockpit/store.ts`; other windows follow the `storage` event, as the display's settings do
  today). From stage 3 (user-made layouts are real work): a file `cockpit-layouts.json` beside
  `app.json`, owned by Rust: `cockpit_layouts_get` and `cockpit_layouts_save { doc, base_rev }`
  (size cap 512 KB, refuses a stale `base_rev`, emits `cockpit-layouts` app-wide); the localStorage
  document is moved once and the key removed. Settings > Storage and help lists the file; the
  privacy page gains one line (layouts hold panel positions and action names, nothing personal).
- **Phone:** its own document in its own origin's storage, with the phone built-ins; layouts come
  in by pasted code (section 8). Nothing new is served: no LAN route, no change to
  `REMOTE_SERVED`. (Serving the PC's layouts read-only is a later option.)
- **Versioning:** `v` with a chain of pure migrations (`migrateDoc`), unknown panel types kept as
  an "Unknown panel" placeholder in the user's own document (never dropped silently), a newer `v`
  is not written over: the surface uses the built-ins and says so.

## 6. Settings and owners

| Setting | Owner | Stored | Also shown |
|---|---|---|---|
| Layout of a surface, pages, panel options (tab, Auto, set) | the surface's edit mode | the document | Cockpits > Display settings lists which layout each window uses (same store) |
| Quick bars | "Edit bar" sheet | the document | |
| Follow | unchanged | `starorg.telemetry.display.follow` | |
| Window mode, monitor, size, fullscreen at open, keep on top | Cockpits > Display settings, per window row; the window's own bar | per-slot keys + Rust | Settings > Live telemetry (mode, same component) |
| Allow game actions, notifications, sounds, LAN device switches | unchanged | unchanged | never changed by a layout or an import |
| Ship maker look | Settings > Look and window | `app.json` | a shared layout can only suggest it (section 8) |

## 7. Multiple display windows and pop-outs

**As built for 2.0** (details in [telemetry-display-window](telemetry-display-window.md#several-displays-and-display-sets-20)):
three display windows, per-slot state, display sets, the split button, sounds in the lowest open
slot. It differs from the plan below in this:

- The slot's screen is its own localStorage key, not an `assign` in the layouts document, and
  so are the sets: neither is in the exported file.
- The commands take `slot`, no `kind`: there are no pop-outs. `telemetry_display_open` has
  `place`, which moves an open display by reopening it.
- A monitor that is not there: the display opens windowed where the desktop puts it (not always the
  main one) and a message says so.
- Paired phones and tablets are lines of a set (`kind: 'device'`), beside the three windows or on
  their own: [how](telemetry-display-window.md#several-displays-and-display-sets-20).
- Not built: pop-outs, keep on top.

The plan, as written before (one window then): one window, label `telemetry-display`, one capability file, one reopen slot, keys without
a slot. For N:

- **Labels.** `telemetry-display` stays slot 1 (old keys and saved state keep working);
  `telemetry-display-2` and `-3`; pop-outs `telemetry-pop-1` to `-4`. A strict parser
  (`display::slot_of(label) -> Option<(Kind, u8)>`, TS twin) replaces comparisons with the constant.
- **Limits.** 6 display windows (3 until 2.2) and 4 pop-outs. Each is a webview (its own process on Linux, on
  the order of 100 MB or more each) and each receives every telemetry event.
- **Rust (`display.rs`).** `open`, `close`, `status`, `set_mode_on`, `released`, `reaction`,
  `apply_zoom` take the label; `Reopen` becomes a map per label; the main window's close closes
  all of them. `display_may_call` applies the list to every label `slot_of` accepts. Pop-outs
  use a shorter list in the same file (`"popout": [...]`: status, release, start is not needed,
  actions, trigger, control states, missions, cooldowns, history, alerts view and mute, layouts
  get). Capability: `telemetry-display.json` lists the seven labels explicitly (a glob would be
  shorter but is not confirmed for this Tauri version); the test pins the list.
- **Contract.** `DisplayOpenRequest`, `DisplayModeRequest` and close gain `slot` (default 1) and
  `kind`; `DisplayStatus` gains `slot`; new `telemetry_display_windows` (all open ones) and
  `telemetry_display_on_top { slot, kind, on }` (set from Rust; a window may set only its own).
  Samples regenerated.
- **Stream holds.** `ScreenHolds` is a set of labels already: each window holds, the last one out
  stops the stream, a destroyed window releases in Rust. A replay is still held only by the
  window that plays it.
- **Storage per window.** `starorg.telemetry.display.<slot>.window|frame|page|shown` and
  `starorg.telemetry.pop.<slot>.window|frame|ontop`; slot 1 reads the old names. The window's
  layout or panel comes from `assign` in the document by slot, never from the URL
  (`?window=display&slot=2`, `?window=pop&slot=1` carry the slot only).
- **Display sets** (owner, 2026-12-24). A set is a named list of displays: for each one the cockpit
  screen it shows (own, ready-made or from a pack), the monitor it goes to, and windowed, borderless
  or fullscreen. The **Open cockpit** button (was **Open telemetry display**) is a split button: click opens the last
  used display or set, the arrow lists single screens and the saved sets, **Close all** closes them.
  Cockpits > Display settings edits the sets and has **Save as a set**. A set can be
  opened by "Open it by itself" too. A monitor that is not there: that display opens windowed on the
  main one and says so; a screen that is gone says "missing". Stored beside the layouts, not in the
  exported file (monitor names are this PC's).
- **Paired devices in a set** (owner, 2026-12-24). A phone or tablet is a display like the others:
  each has a cockpit screen of its own, never the PC's. The device picks it itself (its Screens tab,
  remembered there); the PC can also set it, per device in its row and as a line of a set. Only
  for a device with "Screens on this device" on; the device opens it at once when connected, else when it comes
  back, and a tap on Back there still wins until the PC sets it again.
- **Sets under Wayland.** An app cannot place a window there. To test first: fullscreen on a chosen
  output (the protocol allows it; the app does not use it today). If it works, a set's monitor counts
  for fullscreen displays, and the page says that windowed ones go where the desktop puts them.
- **Pop-out.** Any panel's menu has **Pop out**: a small borderless or windowed window showing an
  independent copy of that panel (same options), a slim bar (drag handle, title, keep on top,
  close), minimum 240x160, zoom from `zoom_for`. Remembered per slot; never reopened at app start
  (as the display today); Cockpits > Display settings gets **Open all** for the remembered ones.
- **Keep on top.** X11 and Windows: `set_always_on_top` from Rust. Wayland: a client cannot ask
  for it; the control is shown disabled with the desktop's own way named (the window menu's "Keep
  above", or a window rule). It never covers a game in exclusive fullscreen on any system.
- **Positioning.** Wayland: size only, the desktop places windows (as today). Elsewhere the
  per-slot monitor name and position, kept only when exactly one current monitor matches.
- **Sounds.** `sounds.display` ("the display plays instead of the main window") means the lowest
  open display slot; pop-outs never play.
- **Performance.** Hidden or minimised windows stop rendering (`visibilitychange`); control
  states are polled once per window by one refcounted store, only while a button is on screen;
  if several webviews prove heavy, Rust sends pop-outs events without `raw` (`emit_filter`; no
  contract change). Measured in stage 5 before raising any limit.

## 8. Sharing layouts

### 8.1 Export

- **What:** one layout; all layouts of a surface (a set); or a profile (layouts + their quick
  bars + panel options).
- **File:** `<name>.codexlayout.json`:
  `{ "format": "starorg-codex-layout", "version": 1, "kind": "layout" | "set" | "profile",
  "name", "app": "<app version>", "layouts": [...], "bars": [...] }`. No author, no date.
  Saved through a Rust save dialog (`cockpit_layout_export { name, text }`, main window only).
- **Code for chat:** `SCL1.` + base64url(deflate-raw(minified JSON)) + `.` + CRC-32 (8 hex) of
  the JSON; `SCL0.` is the same without compression where the webview has no
  `CompressionStream`. **Copy code** puts it on the clipboard.
- **Allowlist.** `exportLayouts` builds a new object from named fields only (as
  `lan/project.rs` does): layout `name`, `surface`, `bar`, `hints`; page `name`, `fit`,
  `contexts`, `panels[].type`, `panels[].opts` (only the option keys the registry declares, only
  primitive values), `forms[].{p,x,y,w,h}`; bar `name`, `sets` (action ids). Hints: `aspect`,
  relative `size`, `mode`, `look`. Ids are replaced by short indexes.
- **Never exported:** handles, character or player names, channel and install names or paths,
  monitor names, window positions, passphrases, tokens, LAN device names or keys, wallet, session,
  mission or shard data, `assign`, anything outside the allowlist.

### 8.2 Import (untrusted input)

- **Ways in:** a Rust open dialog (`cockpit_layout_import`, reads at most 256 KB, returns text;
  main window only), a pasted code (any surface, the phone included), a file dropped on the main
  window (read through the File API so the webview never sees a path; needs
  `dragDropEnabled: false` on the main window, to be verified on both webviews).
- **Validation** (`lib/cockpit/share.ts`, pure, the same on PC and phone): size caps (file 256
  KB, code 64 K characters, inflated 512 KB with a counting reader that stops early); checksum;
  `format` and `version` (older: migrated; newer: refused with "made by a newer version");
  rebuilt by allowlist with caps (16 layouts, 8 pages, 24 panels a page, 16 bars, 24 actions a
  set, names 40 characters, grid numbers whole and in range, then `clampToRange` and `compact`);
  action ids must pass the same rule as `trigger::valid_action_name` (a shared fixture keeps the
  TS twin in step); names are plain text with control and direction-override characters removed.
  Nothing in a file is rendered as markup, no URL is read or fetched, no label or icon can be
  set for a button.
- **Preview before anything is saved:** name, surface, pages and panels it adds; panels this
  build lacks ("skipped: needs a newer version"); actions the game does not list now (they will
  show disabled); dangerous actions in its bars, removed unless "Keep (they still ask first)" is
  ticked; its suggested look, applied only if "Also use its look" is ticked (off by default; it
  then saves Appearance through the normal settings call, main window only).
- **Applying:** always as a new named layout ("Name (imported)", numbered on a clash); never
  over an existing one; not assigned to a window unless "Use it now" is chosen. Fresh ids.
- **Never:** turns on Allow game actions, LAN view, a device's switch, the bridge, the relay or
  any other gate; touches settings outside the document (apart from the ticked look).
- **Later, out of scope here:** browsing community layouts. If ever built it must go through the
  app's existing online-source consent rules.

## 9. Components and libraries

**Refactors (no visual change; renders pin them):**
- `Cockpit.svelte` splits into `cockpit/StatusBlock`, `FlightReadouts`, `ShipBars`,
  `SystemChips`, `PilotVitals` over one pure model `lib/cockpit/model.ts`; `Cockpit` composes
  them, the panels reuse them.
- Control states, the action list and presses move out of `ActionsPanel.svelte` and
  `ActionsPad.svelte` into `lib/stores/controls.svelte.ts` (one refcounted 1 Hz poller through
  the active transport, so it works on a device), and `lib/cockpit/press.ts` + a small press
  store (busy, feedback, confirm). Both existing components and the new ones use them: one
  poller, one feedback state per window.
- `DisplayShell` renders `LayoutHost` instead of fixed snippets; `DisplayPages` takes pages from
  the layout; `DisplayBar` and `RemoteBar` gain the strip cells.

**New components:** `ActionButton`, `QuickBar`, `QuickBarEditor`, `PanelHost` (frame, tabs,
Auto, menu, empty reason), `LayoutHost`, `LayoutEditor` (grid + list), `PanelCatalog`,
`DetailSheet`, `StatusStrip` cells, `LocationCard`, `MissionTracker`, `ControlsPanel`,
`PageDots`, `LayoutShareDialog`, `LayoutImportPreview`, `PopApp.svelte`.

**New pure libs with node tests:** `lib/cockpit/press.ts`, `controlSets.ts`, `panels.ts`,
`grid.ts`, `layouts.ts` (defaults, `migrateDoc`, `reflow`), `share.ts`, `panelAuto.ts` (over
`followStep`), `windows.ts` (slots, labels, keys).

**Contract and allowlists by stage:** stage 1: `display-commands.json` + `telemetry_control_states`.
Stage 2: + `telemetry_history`. Stage 3: `cockpit_layouts_get/save` (both on the display list).
Stage 4: `cockpit_layout_export/import` (main only). Stage 5-6: the window changes of section 7.
LAN: nothing in any stage.

## 10. Stages

Each ships alone, with `npm run check`, `npm test`, the Rust gates, and renders
(`render-screens.cjs`, `render-display.cjs`, `render-remote.cjs`; dark and light; the mock's
`?context=` walk).

1. **Stateful buttons and the quick bar.** The refactors of section 9; `ActionButton` in the
   Actions tab, Actions page and a fixed quick bar on all three surfaces; bar editor (list).
   Tests: `press.test.ts` (predict, confirm, rollback, never for unverified), `controlsets.test.ts`
   (every map group in a set), gate parity with `actionspad.test.ts`, device never sends a
   dangerous press. Renders: every display size with states, game actions off, a device `pc_only`.
   *Built in stage 1:* `ActionButton`, the controls store, `press.ts`, `controlSets.ts`, the quick
   bar on the three surfaces (hidden on the Actions page, which holds its buttons) and the list
   editor (Move up / Move down / Remove with focus kept, Add, Copy from default and Reset with
   Undo). *Left for later:* the bar's "More" button (2.2), the Mute button at the bar's end,
   reordering by drag (the list editor's buttons do it without drag), and the first refactor of
   section 9: `Cockpit.svelte` split into `cockpit/StatusBlock`, `FlightReadouts`, `ShipBars`,
   `SystemChips`, `PilotVitals` over `lib/cockpit/model.ts` (it goes with stage 2's panels).
2. **Panels and default layouts.** Registry, `LayoutHost` (static), Flight deck and Classic
   built-ins, tabs and Auto, status strip, chip and readout sheets, dots, pages with contexts.
   Tests: `panelauto.test.ts`, registry against both allowlists, defaults equal today's pages for
   Classic, wallet canary (a frame seeded with a balance never reaches the DOM or the strip).
   Renders: section 3's table, with overflow, 44 px and text-size asserts.
3. **Edit mode.** Grid engine, pointer and keyboard editing, list editor, add, remove, options,
   undo, reset; the layouts file and its two commands. Tests: `grid.test.ts`, keyboard walk in
   the renders, save conflict (`base_rev`), migration from the localStorage document.
4. **Layouts and sharing.** Named layouts, duplicate, per-surface assignment; export and import
   (file, code, drop), preview. Tests: round trip (file and code), export of a state seeded with
   secrets (handle, path, monitor name, passphrase, token, device name, balance, position) finds
   none of them, hostile imports (oversize, inflate bomb, wrong checksum, newer version, bad ids,
   markup and direction characters in names, 10 000 panels, unknown keys, dangerous actions),
   import never changes a gate. User guide: "Layouts", "Share a layout", what a file holds.
5. **Several display windows.** Section 7 without pop-outs. Tests: slot parser, guard per label,
   holds with three windows over IPC, per-slot keys with slot 1 on the old names, reopen per
   label, main close closes all.
6. **Pop-outs and keep on top.** Tests: pop-out command list, on-top only for the caller's own
   window, Wayland shows the reason. Renders: a pop-out of each panel at its minimum size.

Later: community layouts; PC-served layouts for devices; events without `raw` for small windows.

## 10.5 Stage 1.5: the cockpit presses directly

Owner decisions (2026-12-22), after the Xeon Edge dashboard's tiles (structure and control idioms
from there; this app's tokens, maker accent and wording). Amends rule 0, 2.6 and 2.7 above.

- **Where.** Every cockpit element that owns a switch is a button
  (`components/telemetry/controls/CockpitButton.svelte`): the lamp lenses (SHLD and WPN, verified;
  PROX, RADR, PWR and QDRV not verified: no state word (the power mark alone) and never ON / OFF or "No change"; THR; COOL, HIT and
  MISL own nothing and stay plain), the Shields gauge, "Turn on" after *Shields off* and
  *G-safe off*, a G-SAFE cell beside the flight figures (tap on, hold off), NAV / SCM, the Gear
  cell and pill, the Lights pill, Peak G's Reset, Weapons in the "Off:" line. What each presses: `lib/cockpit/cockpitControls.ts` (the set action for the
  opposite state, else the toggle).
- **Press and hold** (`lib/cockpit/hold.ts`): a tap; a holdable action sends the held time
  (350 ms to 10 s, a shorter press is a tap); a dangerous action is held 1 s to arm and sent
  confirmed on release, armed for 3 s (`controls.arm`), the dialog staying on the Actions page
  and for an assistive click; Shields and G-safe switch on with a tap and off with a 0.6 s hold.
  Sliding off, a scroll, Escape (wherever focus is), blur, the control turning inert or what it
  presses changing mid-press cancel and send nothing. The action is pinned at the press
  (`cockpitPlan`): the release sends that action or nothing. The browser's click belongs to its
  press: every pointer press, an ignored one on an inert control included, owes one click until
  700 ms after its release (a long touch may get none, and a key's never comes), and only a click with no press before it and no pointer behind it (`detail` 0) is
  assistive. A key released early on a dangerous control opens the dialog (a non-timed path).
- **One setting**, "Cockpit buttons" on Cockpits > Display settings (`DISPLAY_COCKPIT_BUTTONS_KEY`,
  on by default), for both PC windows. A device follows its own "Allow actions": holds are taps
  there and the dangerous lamps read "On the PC only". No change to the LAN allow lists,
  `display-commands.json` or the Rust refusals.
- **Inert, with a visible reason**: Replay, No data (also when the control states cannot be
  read), Link stale (no frame for 3 s by the frames' own age, or a device that lost its PC),
  Away, Game actions off (the line says where to turn them on): said once per cockpit (the line over the lamps,
  `aria-describedby` of every control), per control only for its own reason (On the PC only,
  Not available now). Off, or an element the game does not list: today's markup.
- **Look**: equal lenses 5x2 (ten in a row on a page from 1500 px), uppercase tracked captions,
  mono figures; state by colour, word and shape (corner badge with a power sign, a red triangle
  where a hold arms, PING on RADR, TAP: ON / HOLD: OFF on the Shields gauge; a second inset pixel
  when on; a dashed 2 px accent edge while busy, drawn as an outline so nothing changes size; a
  red plate with the control's name and RELEASE TO SEND when armed, the gauge a red frame and
  label with its value showing; dashed 1 px muted edge when inert; for 1.5 s why nothing was
  sent: HOLD 1 S, NOT SENT, HOLD = OFF); nothing moves on its own (a flashing lamp is a still
  hatch band; the ring follows the hold: a hold's full track with an arc going round every 2 s,
  in four steps with reduced motion). A stale link mutes by colour, never opacity (4.5:1 kept). Outlines 3:1 and text 4.5:1 in every accent
  (`tests/makertheme.test.ts`). The strip still fits 2560x720 with 44 px targets 8 px apart
  (`render-display.cjs cockpit-buttons`, which also checks that a slid-off, escaped or lapsed
  press released late and a press begun while waiting send nothing, and that no word is
  clipped).
- **Words**: the status line and the dialog say what a press does ("Thrusters off: sent.",
  "Switch thrusters off?"; `ACTION_WORDS` in lib/telemetry.ts). Peak G's reset and the
  unverified groups never claim "No change" (a value may read the same after it worked).
- **Also from the frame**: a G-load bar with the peak tick, LANDED / GEAR DOWN by the speed, gear
  moving drawn as busy, the "Off:" switches as chips, a heading tape (page only), a stale link
  muting figures and lamps. Not built: the one-shot hull-drop flash.
- **Left for later** (needs the backend): holds from a device, real key-down / key-up holds,
  gunner and per-situation arrangements, module-side missed-tap numbering, alert edge pulses.

## 11. Risks

- **A stale or wrong state on a button** (1 s poll, unverified groups): no state shown where
  unverified (never a guessed word), prediction only from labels seen, rollback says so.
- **Accidental presses** on a dense touch layout or while editing: inert in edit mode, dangerous
  ones always ask, none in defaults, no hotkeys.
- **Tapping a display or pop-out takes focus from the game** (not verified on hardware; exists
  today). A non-activating window option needs checking in the pinned Tauri version.
- **Several webviews:** memory and event fan-out; limits and the measures in section 7.
- **Wayland:** no placement, no keep on top, mode changes reopen the window (per label now).
- **`storage` events in the packaged app** are still unverified (stages 1-2 rely on them between
  windows); the file and its event from stage 3 remove that dependency.
- **Imports from strangers:** covered by allowlist rebuild, caps, preview, no labels, no gates.
- **Scope:** stages 3-6 are large; 1 and 2 already deliver what the reference shows.

## 12. Not verified

Real game categories; presses and state changes against the real game from the new buttons;
touch drag and resize on a real panel and on WebKitGTK; capability label globs; `CompressionStream`
on the oldest supported WebKitGTK; file drop without a path on both webviews; several real
monitors; a "pop-out / keep on top" backlog entry (none found under `docs/plans`); the commands
behind the refinery card; the main window's real minimum (the config says 520x480).

## 13. Questions for the owner

1. **Default layout.** Recommended: new installs get Flight deck, existing users keep Classic and
   get a one-time offer.
2. **Where layouts live from stage 3.** Recommended: the file beside `app.json` (two commands,
   listed in Storage), not localStorage.
3. **Window limits.** Recommended: 3 display windows and 4 pop-outs, never reopened at app start.
4. **Dangerous actions in a quick bar.** Recommended: allowed on the PC (always asking), never in
   defaults, removed from imports unless kept by hand, never pressable on a device.
5. **Grid.** Recommended: our own engine, no new dependency.
6. **Phone layouts.** Recommended: kept on the device, brought over by pasted code; nothing new
   served by the PC.
