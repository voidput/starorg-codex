---
title: Release notes 2.3.0
tags: [docs]
updated: 2026-12-31
---

# Release notes 2.3.0

The text for the top of the 2.3.0 release and its changelog entry. The app shows its first 40 lines
under **What's new** as plain text. How to put it in place: [release](release.md#release-notes-by-hand).

<!-- notes start -->

## StarOrg Codex 2.3

Your settings, blueprints, ships, cockpits and backups stay as they are. New plugins and switches start off.

**Two things to know before you update**

- The Telemetry relay left the app and returns as a separate plugin, which is not out yet. Sharing and See my team stop with this update. Your relay settings and sign-in stay on your PC, unused; 2.2 finds them if you go back. Team parts stay in your cockpits and say what they need.
- Going back to 2.2 later: export your cockpits and overlays first. Saving anything in the 2.2 Designer removes what only 2.3 knows from all of them: page groups, tabs, the header row, No box, pages after the tenth and displays after the third.

### New

- Plugins from a file: install a `.starorg` or `.zip` plugin that you or somebody you trust made, after one review. It runs in a sandbox and gets only what you allow. It can bring its own values, widgets, themes, cockpits and overlays. The guide "Plugins from a file" shows how to make one. Not in the Microsoft Store version.
- Setup asks which features you want, one step at a time, and can be opened again.
- Overlays made to play with: Visor, Dogfight, Turret, On foot and All round stand around the crosshair without boxes. Lower third is for a stream. No box works on any panel of your own overlay.
- Overlay designer: size a part by any side or corner.
- Everywhere, a cockpit whose main page follows what you do, with missions, stats, timers and session one press away.
- Cockpits: page groups, shared pages, tabs, wheel menus with pages, and small keys that switch features of the app.
- Readouts, gauges and lamps can work as buttons: tap, or push and hold.
- Ten instrument styles, speed and altitude walls, and two themes for OLED screens.
- Panels for turrets, contracts, the session, being on foot, and the server you are on. A countdown per shield face until it recharges.
- Up to six cockpit displays, and Open on lists your monitors by name.
- Search, sort and group the panels in the Designer.
- Global keys for the game overlay on Windows and Linux.
- Trade log plugin: what you bought and sold, with an estimated result.
- An assistant's cockpit draft shows live while it works, and you can comment on it.
- Private patch repos, with an access token kept in your system's keyring.
- Keep screen on for a paired phone or tablet.

### Fixed

- Swiping to another page no longer presses a button, a hold or the Need help key.
- Setup switches off only what you untick, and Set up later keeps it closed.
- A plugin that reads the game's log gets it with every other page and window closed.
- A screen reader's first press on a choice such as Off or Metrics counts.
- The list of ships in Match ships by hand offers every ship.
- A hold sends nothing once All pages opens over its button.
- An overlay that shows only alerts no longer comes back empty after alt-tab.
- The tray greys out Game overlay when it cannot open, and says why.
- The Timers page reads again by itself after a fault.
- I am here stays after you arrive, so you can correct the position on the spot.
- Game settings copies: no "Game started" copy when the app opens during a game, and a restore that fails part way says which files stay.
- An overlay deleted in another window can be saved as a new one, and a name field can be emptied while you type.
- The Classic display pages are gone; displays that used one open a ready-made cockpit.

<!-- notes end -->

## Before publishing

- [ ] Every line above is in the final build.
- [ ] The version in the release pull request's title is 2.3.0.
- [ ] After publishing, the GitHub release starts with this text.
