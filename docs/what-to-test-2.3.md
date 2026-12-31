---
title: What to test in 2.3
tags: [docs, testing]
updated: 2026-12-31
---

# What to test in 2.3

For the owner and testers, by hand, in a real install. Automated tests and a mock of the app cover
the rest. Block A comes first: nobody has seen these in the real game yet. Report by block and
number, with what you saw. On Windows add the
[Windows test checklist](windows-test-checklist.md) and the
[overlay checklist](windows-overlay-test-checklist.md).

**Before you start:** quit the running app from its tray icon (a closed window keeps it running),
then start the test build. All builds share one settings folder: make a copy of it, or a backup under
Backups, first. Play in **Borderless** window mode.

## A. With the game

1. **Overlays.** Overlays & screens > Designer > Overlays: press Use this on **Visor**, show it over the game.
   Fly over bright ground and in dark space: every number stays readable, nothing covers the crosshair.
   Put the gear down: the landing line comes, and goes with the gear up. Start a jump: the jump line comes.
2. **All round.** Fly, jump, mine, drive a ground vehicle, get out: the page changes by itself each time.
3. **On foot.** Get hurt: the body figure appears beside your health, and goes when you are healed.
4. **Turret** and **Dogfight** in a turret and in a fight: shields, guns, decoys and the missile warning match the game.
5. **Global keys** (Game overlay page, bottom): with the game in front, Ctrl+Alt+O hides and shows the overlay.
6. **Displays.** Open two or more; Open on lists your monitors by name; turn on Open it when the game
   starts, quit the game and start it again: each opens on its monitor.
7. **Everywhere** cockpit: its main page follows what you do.
8. **Trade log** (plugin on): buy and sell one commodity; both are listed with the right amounts.
9. **Server info**, contracts and session panels show what the game shows.

## B. Cockpit by touch

1. Swipe between pages, starting on a button, on a hold button and on a gauge that presses: nothing is pressed.
2. Hold a push-and-hold button, then slide the finger off: nothing happens.
3. Open a wheel menu, go into a group and back, pick something.
4. Press an app switch key by the page tabs: off works at once; on for the bridge or the stream
   overlay asks in the main window.

## C. Plugins from a file

1. Settings > Add-ons > Plugins > Plugins from a file > **Install from a file**: pick the sample
   ([how to make one](private-plugins.md#the-sample)). The review names the maker's key and what it wants; the system asks once more.
2. Turn it on. Its values, widgets and theme are in the Designer.
3. Restart the app: it is still installed and on.
4. Install a newer version of it: the review says what changed, your choices are kept.
5. Change one byte of the file and install it: it is refused with a reason, the old version stays.
6. Remove its maker: the plugin goes, and the app asks about its data.

## D. Setup and updating

1. From 2.2: settings, cockpits, overlays and paired phones are as before, and nothing new is on. The
   relay is not offered anywhere.
2. Open setup again (Settings) and go through it: it changes only what you change.
3. Start with the PC, minimized: the app is in the tray after signing in.
