---
title: "Setup: one wizard for every feature"
tags: [docs, plans, specs]
status: active
updated: 2026-12-30
---

# Setup: one wizard for every feature

Owner asks (2026-12-30): a better first run, with a choice of screen for cockpits, MFDs and
overlays; a wizard that can be opened again and asks which features you want; starting with the PC,
minimized to the taskbar; and overlays and MFDs that open on chosen screens when the game is
detected. This spec is what was built for that and what is left. How to use it:
[user guide](../../user-guide.md#first-run).

## The flow

One wizard (`app/src/components/wizard/`), not two. It opens by itself on a first run only, and any
time from Home (**Setup**), Settings > Game (**Open setup**) and Ctrl+K.

1. **What do you want to use?** Better game text; Live telemetry, and under it extra screens and
   MFDs, the overlay over the game (experimental), the overlay for OBS and a phone or tablet; then
   the plugins that need setting up. Ticking a child ticks Live telemetry and says so. **Use the
   recommended setup** goes from here to Review.
2. Only the steps the ticked parts need (`stepsFor` in `features.ts`):

| Step | Shown for |
|---|---|
| Find your game | Game text, or Live telemetry turned on, while no install is saved; game text with more than one install |
| Choose channels, Pick enhancements | Better game text |
| Live telemetry, Your cockpit | Live telemetry, and anything under it while it is off |
| Screens and MFDs | Extra screens and MFDs |
| Overlays and phone | Either overlay, or a phone or tablet |
| Preferences | The first run |
| Starting up | Everyone; opened for one part, only with screens |

3. **Review** lists every change in order, with the way it all starts as one sentence. One button
   makes them. **Result** has a line for each, with the page where something is left to do; **Try
   again** repeats only what failed.

Opened again, each part shows as it is now. Only what the player changes is written; with no change
Review says *Nothing to change.* Unticking a part that is on says what that does. It switches off and
never deletes: applied game text, display sets, cockpits, overlays and paired devices stay.

**One part at a time.** `app.openWizard(only)` opens it for one feature or for `startup`, titled
*Setup: ...*, with only those steps and a draft of its own, so a half-done setup is never replaced.
Closing gives the focus back to the control that opened it, and asks nothing while nothing was chosen.

| From | Opens |
|---|---|
| **Set up LIVE** on Home, Backups and pages of a channel that is not set up | Better game text; the whole setup, where it was left, while the first one was never finished |
| Settings > Look and window > Window | Starting up |
| Settings > Add-ons > Live telemetry, and pages that need it while it is off | Live telemetry |
| Cockpits | Extra screens and MFDs |
| Game overlay, Stream overlay, Phone or tablet | That part |
| Ctrl+K | All of it, or any part |

**The offer on Home.** People who had the app before get one card, once (`lib/setupOffer.ts`). **Not
now**, or opening the whole setup, puts it away for good. A first run and a finished setup never see it.

## What each choice writes

Setup has no settings of its own but its draft and "setup was finished" (this app window's storage).

| Choice | Written through | Change it later |
|---|---|---|
| Better game text | `setup`, then `apply` for each ticked channel | Enhancements, Home |
| Live telemetry | Its plugin and `telemetry_configure`: the switch, and its line in `USER.cfg` | Settings > Add-ons > Live telemetry |
| Your cockpit | The Live telemetry page's cockpit | Live telemetry |
| Extra screens and MFDs | A new display set, or the changes listed to one the player picked | Cockpits > Display settings |
| Overlay over the game | The game overlay's switch, overlay and monitor; a ready-made one is added as a copy | Game overlay |
| Overlay for streaming, phone or tablet | Their switches | Stream overlay, Sharing |
| Plugins | Their switches | Settings > Add-ons |
| Start with the PC | The system's own startup entry (below) | Settings > Look and window |
| Start minimized, tray or taskbar | `[window]` in `config.toml` (`start_minimized`, `start_to_taskbar`) | Settings > Look and window |
| Open with the game | The switches of Display settings, and which set | Cockpits > Display settings |

A switch goes off only when the player unticks it here: with Live telemetry off already, or not
read, the switches of what needs it stay as they are.

## Suggestions

Pure rules in `suggest.ts`, all changeable in the step.

- **Main cockpit**, from what the player does most: Full dashboard (a bit of everything), Flight,
  Combat, Mining (mining or hauling), On foot.
- **Other screens**, from their shape first: a wide strip gets Full dashboard (Combat first for
  combat), a small 4:3 screen the Tactical MFD, an upright one Pocket. Any other shape, and a cockpit
  already used on another screen, takes the next one for the activity.
- The main screen is left to the game. At most six displays, as everywhere in the app; the first three are ticked.
- One screen only: setup says a display would cover the game and offers a phone or tablet.

## Starting with the PC

Off by default (`app/src-tauri/src/autostart.rs`). The switch shows what the system has now, not a
saved wish. An entry of a moved or another copy is said, and turning the switch on points it here. It
only ever writes or removes the app's own entry.

| System | Entry | State |
|---|---|---|
| Linux: AppImage | `starorg-codex-autostart.desktop` in `~/.config/autostart/` (or under `$XDG_CONFIG_HOME`), naming the AppImage file, not the folder it is mounted at | Built |
| Linux: deb, rpm, portable | The same entry, naming the program | Built |
| Flatpak, Snap | None: the package may not write there | Says "Not available in this package" |
| Windows: installer, portable | `StarOrg Codex` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Task Manager's own off switch is read, never changed | Built, not run on Windows yet |
| Microsoft Store | None: it needs a startup task in the package, which could not be built and tested here | Says "Not available in the Microsoft Store version yet" |

**Start minimized** goes to the tray where there is one, as before, or to the taskbar when chosen.
Nobody's saved choice changed.

## Opening with the game

"Open the display when the game starts" has **Which**: what was opened last (the default, and what
everyone had) or a named display set, each display on its own screen. A set that was deleted since
falls back to what was opened last, and the page says so. When it opens and whether it closes with
the game are the switches that were there. The overlay over the game comes and goes with the game by
itself, on one screen.

## Where the split is not clean

1. **`first_run` means game text only.** The backend calls it a first run until a channel's text is
   set up. Someone with Live telemetry only stays "first run" there, so the app keeps its own mark
   that setup was finished (`lib/setupDone.ts`).
2. **Live telemetry writes to the game's folder.** It needs one line in `USER.cfg`. Its step shows
   the line and the file, and Review lists it; no channel is set up for game text by it.
3. **The old step list.** A draft of the older wizard keeps its choices, its ticks for Live telemetry,
   the overlay for OBS and LAN view among them, and starts again at the first step. The tests that pinned the fixed steps were changed with it (`tests/wizard.test.ts`,
   `tests/setup-plugins.test.ts`).

## Open

- The Store version's startup task.
- The overlay over the game on more than one screen, or another overlay on each. Displays cover the
  other screens until then.
- Setup numbers the screens on its map and says where each sits. It does not show the number on the
  screens themselves.
- Everything in the hand test below: only tests with temporary folders and a mock backend ran.

## Hand test

1. **The desk.** An ultrawide main screen, a wide strip above it and two upright screens: the map
   matches the desk, the strip gets a wide cockpit and the upright ones an upright one. Set up, open
   the set: each display is on its screen.
2. **With the PC.** Turn it on, sign out and in: the app is there. Repeat with **Start minimized** in
   the tray, then on the taskbar.
3. **Started hidden and never shown.** Start in the tray, do not open the window, start the game: the
   chosen set opens on its screens, and closes with the game if ticked.
4. **A moved AppImage.** With the entry on, move the AppImage and start it from there: Settings says
   another copy is started; turning the switch on points it at this one.
5. **Windows.** The entry shows in Task Manager > Startup apps. Switched off there, the app says so.
   Off in the app removes the value.
6. **Opened again.** With everything set up: Review says *Nothing to change.* Untick game text:
   the applied text stays.
