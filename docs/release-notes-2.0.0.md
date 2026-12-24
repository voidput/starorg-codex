---
title: Release notes 2.0.0 (draft)
tags: [docs]
updated: 2026-12-24
---

# Release notes 2.0.0 (draft)

The text for the top of the 2.0.0 release and its changelog entry, above the list release-please
makes. The app shows the first 40 lines of a release under **What's new** as plain text, so keep it
short and free of tables. How to put it in place: [release](release.md#release-notes-by-hand).

Fill or delete each `PLACE` line before the release: those parts are still being built.

<!-- notes start -->

## StarOrg Codex 2.0

Your settings, blueprints, ships and backups stay as they are. Nothing new is switched on.

### New

- Plugins: Live telemetry, the telemetry bridge, the local MCP server and the telemetry relay each have one switch and a page of their own under Settings, Add-ons, Plugins. What is off leaves the rest of the app.
- Designer: make your own panels and screens from live values, with your own colours and rules, for a second monitor, a tablet or a touch strip. Show a screen in the app or on the display window, or use a panel as an OBS overlay.
- PLACE: ready-made screens.
- PLACE: new elements in the Designer.
- Packs: add sounds, looks and panels from a file you got from someone, and make a pack of your own. A pack is data only: nothing in it runs.
- Telemetry relay: share the live data you choose with a relay your team runs. Off until you turn the plugin on, set it up and start sharing.
- Stream overlay: Add to OBS makes the Browser Source for you, and the overlay can play your alert sounds.
- PLACE: Game.log events.
- PLACE: Joystick slots.
- Local MCP server: many more questions, such as contracts and what they need, reputation, crafted stats, plants, travel and who sells a ship.

- WHERE TO GET lines on about 125 more armour and clothing items. Home asks to re-apply once for this.

### Where things moved

- The sidebar has a Cockpit group: Live telemetry, Sharing (programs on this PC, team relay, phone or tablet, stream overlay) and Screens (Designer, Cockpit view, Display window). With Live telemetry off it is one entry.
- The local MCP server moved from Settings, Advanced to Settings, Add-ons, Plugins.
- Live telemetry's settings moved to its page under Plugins. LAN view and the stream overlay have their own place in Settings: LAN view and overlay.
- A HOTFIX channel with the same version as LIVE is hidden. Show older channels in Settings, Game brings it back.

### Good to know

- Sharing with a relay is off after the update, also if a 1.x build of yours had it on. The app asks once whether to start it again. Your sign-in, password and choices are kept.
- Whoever runs the relay and everyone in the room can read what you share, your Discord user id and the name the relay shows. Other players' names, your wallet and ids are never sent.
- Going back to 1.x works. Panels, screens and packs stay on disk and show again in 2.0.
- Voice packs, alerts and everything you set in Live telemetry are kept.

<!-- notes end -->

## Checked against the code

- Virpil lights are left out on purpose: the released build has no device support
  ([release](release.md#profile-compatibility-across-versions)).
- Packs come from a file or folder. There is no list of packs to browse in the app.
- No setting is migrated and no key is renamed; the one change on update is that relay sharing
  stops ([telemetry relay](plans/specs/telemetry-relay.md)).
