---
title: "Cockpit controls: header row, app switches, page groups and wheel menus (2.3)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-30
---

# Cockpit controls: header row, app switches, page groups and wheel menus (2.3)

Asked for by the owner on 2026-12-30: a header row on every screen that switches things in the app
(plugins, the relay and so on), radial menus, widgets that open other pages or groups, and indicators
that are also buttons, or push-and-hold buttons.

## What the player gets

1. **Header row.** (Changed by the owner on 2026-12-31: app switches are small icon keys in the bar of the page
   tabs, not a second row; only a header with other parts is a row.) One row above the page on a display, the same on every page and design. It is an
   ordinary panel one row high, so it is made, themed and shared like any other. One for all displays, and
   a display may have its own. A phone draws it without app switches. Codex's own bar (move, window mode, Close) stays beside it.
2. **App switches.** A new part that switches something in the app and shows whether it is on: telemetry,
   alert sounds, game overlay, stream overlay, page follow, sharing to the relay, a plugin.
3. **Page groups.** A page can belong under another. It leaves the row of tabs and opens from a key, a
   wheel or the overview, with Back. A page overview shows every page as a tile.
4. **Wheel menu.** A wheel whose slices are an action, a page, an app switch or a further ring; the hub
   goes back.
5. **Tabs in one place.** Several panels in one place of a page, with tabs.

6. **Indicators that press.** A lamp, a gauge, a dial, a bar, a figure, a shield or a ring can have a
   press of its own: tapping it sends one action, holding it another. It is still read as before, and shows
   that it can be pressed.

## Indicators that press

- One optional field on every indicator (and on each lamp of a grid): `press: { tap?, hold?, enabled? }`, at
  least one of the two. `tap` and `hold` are game actions by name, `enabled` as on a button.
- The press is the one keys have (`lib/cockpit/hold.ts`, `ControlKey.svelte`): one press, one action, through the app's
  gate; dangerous actions are armed by holding, so they can only be a `tap`, never a `hold` beside one.
- With only `hold`, a tap does nothing and says "Hold". A hold fills a ring or edge, and letting go early or
  sliding off sends nothing.
- It shows it can be pressed at rest, not only under a pointer: a thin key edge and a small corner mark, for a
  hold a second mark. Its name for a screen reader has the reading and what a press does.
- 44 px by touch at the least; the editor says so when the place is smaller. Two never overlap.
- What it reads still decides its colour. A press never paints it "on": only the game's own state does.
- `actionsOf` lists both, so an import shows them, and strips the dangerous ones. View-only screens, streams,
  the game overlay and drafts draw the indicator and take no press.
- An older build ignores the field: it shows the indicator and nothing can be pressed.

## Not only for ships

One ready-made cockpit, "Everywhere", whose main page follows what the player does, each with its own pages
under it and the shared ones always one press away (owner, 2026-12-30: "on ground, in a turret, other tabs
and sub panels for things like stats, missions").

| Situation | Main page | Under it |
|---|---|---|
| Pilot | flight, shields, fuel, switches | Combat, Quantum, Landing, Power, Systems |
| Turret | guns large, ammunition and heat by gun, shields of the ship, own health | Targets, Ship, Actions |
| On foot | body, health, oxygen, air and heat, light | Actions, Emotes, Surroundings, Way to a place |
| Ground vehicle | speed, heading, slope, fuel, lamps | Guns, Way to a place |
| Mining, salvage | the tool's own controls and hold | Refinery, Ship |
| Passenger | where the ship is and how it does | Team, Way to a place |

Always there, whatever the situation: **Missions** (contract and its steps, all active, cooldowns), **Stats** (this
session, earlier ones, deaths, ships lost), **Team**, **Timers**, **Session and server**.

- The main page changes with the situation; a shared page the player opened stays until they go back.
- An instrument with nothing to read in this seat leaves its room to the others. The turret's threats area is
  empty most of the time today: it shows the ship's shields until there is a threat.
- Missing today: a turret page with the guns large, the steps of a contract as a list, all active contracts, earlier
  sessions. First check which of them the game link and Game.log really give.
  Built: panels *Guns by name, large*, *Threats, or the ship*, *On foot, one row*, and the `logbook` part (steps,
  open contracts, cooldowns, earlier sessions, totals). Not given by the game: gun heat, ammunition, an
  overheated state, the order of the steps to come, deaths and ships lost of earlier sessions, a slope for
  ground vehicles, the daylight where you stand.

Built: `builtins/designs/everywhere.ts`, 24 pages (the limit). So some pages of the table are merged: the emotes
with the actions, the refinery with the ship, mining with salvage; the way to a place is a tab in a ground vehicle and as a
passenger. Four panels were made for it and one for its upright pages: ship and turret indicators that press, the tool
controls of mining or salvage, the jump or what is left, and the keys to the shared pages. The presses are only on
the two panels no other ready-made design may place (`tests/designerpress.test.ts`). Not in the game's data: a
hold's fill, and a passenger told from a crew station.

## Rules

- The app names a switch, never the design: a shared design cannot dress up one switch as another.
- Displays get one narrow pair of commands, `app_switches_get` and `app_switch_set { id, on }`, over a closed
  list. They never get the settings commands behind it (the relay's also carry its address and password).
- Turning on what sends or serves data (relay, stream overlay, bridge, Dumper's Repo) always asks in the main
  window on the PC; another plugin asks unless it ran since the app started. Turning off is direct.
- A phone, a game overlay, a stream and an assistant's draft never switch anything in the app: the part
  reads "Set on the PC" there. No rule ever flips a switch (threat model, R29 and R30).
- `actionsOf` walks into every ring of a wheel, so an import lists and strips what it finds there too.
- New element kinds, not new meanings in old ones: an older build keeps an unknown kind as a placeholder
  but would silently drop a slice it does not understand. `PANEL_VERSION` stays 1.

## Order

1. App switches: the command pair, the part, the displays' allowlist.
2. Indicators that press.
3. Header row, with a ready-made one.
4. Page groups, Back and the page overview.
5. Wheel menu.
6. Tabs in one place.

Later: holding the sound switch to mute and restore, hotkeys that turn pages, small shifts against burn-in,
dimming at night, saved places.

## Decisions taken unless the owner says otherwise

- One header for all displays, which a display may replace.
- A display may turn anything off at once; starting what sends or serves data asks on the PC.
- Only plugins already set up can be switched from a display.
- A phone gets no app switches.
