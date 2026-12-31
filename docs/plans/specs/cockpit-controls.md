---
title: "Cockpit controls: header row, app switches, page groups and wheel menus (2.3)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-30
---

# Cockpit controls: header row, app switches, page groups and wheel menus (2.3)

Asked for by the owner on 2026-12-30: a header row on every screen that switches things in the app
(plugins, the relay and so on), radial menus, and widgets that open other pages or groups.

## What the player gets

1. **Header row.** One row above the page on a display, the same on every page and design. It is an
   ordinary panel one row high, so it is made, themed and shared like any other. One for all displays, and
   a display may have its own. Codex's own bar (move, window mode, Close) stays beside it.
2. **App switches.** A new part that switches something in the app and shows whether it is on: telemetry,
   alert sounds, game overlay, stream overlay, page follow, sharing to the relay, a plugin.
3. **Page groups.** A page can belong under another. It leaves the row of tabs and opens from a key, a
   wheel or the overview, with Back. A page overview shows every page as a tile.
4. **Wheel menu.** A wheel whose slices are an action, a page, an app switch or a further ring; the hub
   goes back.
5. **Tabs in one place.** Several panels in one place of a page, with tabs.

## Rules

- The app names a switch, never the design: a shared design cannot dress up one switch as another.
- Displays get one narrow pair of commands, `app_switches_get` and `app_switch_set { id, on }`, over a closed
  list. They never get the settings commands behind it (the relay's also carry its address and password).
- Whatever asks a question first (starting to share, a plugin that needs consent or setup) asks it in the
  main window on the PC. Stopping is direct.
- A phone, a game overlay, a stream and an assistant's draft never switch anything in the app: the part
  reads "Set on the PC" there. No rule ever flips a switch (threat model, R29 and R30).
- `actionsOf` walks into every ring of a wheel, so an import lists and strips what it finds there too.
- New element kinds, not new meanings in old ones: an older build keeps an unknown kind as a placeholder
  but would silently drop a slice it does not understand. `PANEL_VERSION` stays 1.

## Order

1. App switches: the command pair, the part, the displays' allowlist.
2. Header row, with a ready-made one.
3. Page groups, Back and the page overview.
4. Wheel menu.
5. Tabs in one place.

Later: holding the sound switch to mute and restore, hotkeys that turn pages, small shifts against burn-in,
dimming at night, saved places.

## Decisions taken unless the owner says otherwise

- One header for all displays, which a display may replace.
- A display may stop sharing at once; starting asks on the PC.
- Only plugins already set up can be switched from a display.
- A phone gets no app switches.
