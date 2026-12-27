---
title: Release notes 2.2.0 (draft)
tags: [docs]
updated: 2026-12-27
---

# Release notes 2.2.0 (draft)

The text for the top of the 2.2.0 release and its changelog entry, gathered while 2.2 is built.
How to put it in place: [release](release.md#release-notes-by-hand).

<!-- notes start -->

## StarOrg Codex 2.2

Your settings, blueprints, ships and backups stay as they are, as long as they are already in
the `starorg-codex` folders (every install that started version 0.3 to 2.0 once).

### New

- Timers page under Game data: executive hangars, contested-zone countdowns and the vault door, with alerts that sound even with Live telemetry off.
- What changed this patch: a card on Home lists what a new game build changed for your ships and your blueprints.
- Settings backup plugin: copies of your keybinds and game settings, put back with the game closed, with Undo.
- Navigation over the game: the heading strip, Way to a place and the planet radar in the game overlay, with Show my position over the game on. They draw nothing without a destination or a fix.
- Navigation stops guiding by itself near the place: pick the distance, or Off, under Stop guiding when this close.
- Dumper's Repo is a plugin of its own, off by default. The Plugins list has two groups: StarOrg, and Other services and makers.
- Drag the sidebar's edge to make it wider or narrower; a cog at its foot opens Settings.
- A **Team** screen and panels for the people in your relay room: **Party** (state, ship or on foot, hull and shields or health), **My squad**, **Fleet list** (worst hull first), **Called target** and need-help. **Leave me out of the list** shows only your teammates. They draw nothing while you are alone in the room.
- Screens know your seat: flight, landing and power panels are the pilot's, guns and mining controls the pilot's or a gunner's. The ready-made screens send a passenger to a **Passenger** page and a gunner to a **Gunner** page by themselves (**Aboard** on the smaller screens); hull, shields, fuel, threats and the jump stay for everybody. In the Designer, tick **Pilot**, **Gunner** or **Crew** on a panel of your own.
- **Jump view**: a quantum jump drawn as a picture, with its phases and the time left. A ready-made panel, and an element for your own panels.
- A new look, **StarOrg Instrument** (deeper wells, keycap keys, tick marks), and a ready-made screen that wears it, **Tactical MFD**. Bars and gauges can read from the middle (**Center zero (bipolar)**).
- Levels, needles, alerts and the jump now move between values instead of jumping. Nothing moves at rest, and nothing at all with reduced motion set on your system.
- For AI assistants (MCP): a `site` tool finds a surface site of the Lab map by name, with a link to it.

### Fixed

- Over the game the Navigation parts said "Position is hidden" even with the position switch on.
- Team parts draw nothing over the game and on a stream while you are alone in the room.
- The settings list scrolls on its own, apart from the settings beside it.
- The page header's status wraps instead of running off the left edge.
- KDE Wayland with NVIDIA: the window no longer goes black now and then.
- Navigation finds a place by name in every star system, not only the one you are in.
- A bearing reads 0, never 360.
- On a stream, **My squad only** no longer lists the other squads or their numbers.
- The Jump view said "Calibrating" with the drive at rest.

### Good to know

- Coming from version 0.2 (StarOrg Strings), or did an earlier move of the old
  `starorg-strings` folders fail? 2.2 no longer moves them. When it finds old settings and no
  new ones, it stops at start before creating anything and shows the two ways to keep them:
  start version 2.0 once (it moves them), or move the folders by hand. **Start fresh anyway**
  (after a second question) starts with empty settings instead. The old folders are never read,
  moved or deleted.
- The installer no longer makes the `starorg-strings` command (an old link it made still runs
  `starorg-codex` until you delete it); call `starorg-codex`.
- Launch hooks written before 0.3 show as *Old block*: press Remove hooks, then install them
  again.
- Five new item text switches, on in Everything only: the ships a paint fits, where goods are
  illegal, what food, drink and medicine do, storage of armour and clothing, and bombs, bomb
  racks and countermeasures. In `profile.toml` they are `paint_ships`, `law`, `consumables`,
  `containers` and `ordnance`. Going back to an older version: it skips these keys with a
  warning; reset the Enhancements settings or delete the keys to silence it.

<!-- notes end -->
