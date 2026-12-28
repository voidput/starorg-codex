---
title: Windows overlay test checklist (2.1)
tags: [docs]
updated: 2026-12-26
---

# Windows overlay test checklist (2.1)

**Draft: do not send yet.** The overlay is still being built. Fill in every **[TO FILL IN]** from the
finished app first: the build and the names of the new buttons.

Thank you for testing. This version of StarOrg Codex can draw a panel over Star Citizen, for example your
team's health. It has never run on Windows before, so expect problems. Finding them is the point.

Allow about 55 minutes. Test 7 needs a second person. If you run out of time, do tests 1 to 4: they matter most.

## Before you start

**You need**

- Windows 10 or 11, with Star Citizen installed.
- The test installer: **[TO FILL IN: file name and link]**. It is not signed. If **Smart App Control** is on,
  Windows blocks it with no way around it. Please do not turn that off: tell us and skip the test.
- For test 7: a second person, and a join link for the same relay room.

**Write down**

- Windows version (Settings > System > About)
- Graphics card and driver version
- For each monitor: resolution and scale (Settings > System > Display)
- Which monitor the game is on

**Back up your Codex settings**

1. Quit StarOrg Codex. If it has an icon near the clock, quit it there too.
2. Paste `%APPDATA%\StarOrg Tools` into the File Explorer address bar and press Enter.
3. Copy the `Codex` folder to your desktop. If you never used StarOrg Codex, there is no folder: skip this.

**Install and set up**

1. Run the installer. Do not use "Run as administrator". If Windows says "Windows protected your PC", choose
   **More info**, then **Run anyway**.
2. Open StarOrg Codex. Check that it shows version **[TO FILL IN]**.
3. In Star Citizen's graphics settings, set the window mode to **Borderless**.
4. In StarOrg Codex, turn on **Live telemetry**.

## 1. Show the overlay without the game

**Setup:** the game is closed.

1. Open **[TO FILL IN: where the overlay page is]**.
2. Choose a ready-made design.
3. Choose the monitor you play on.
4. Click **[TO FILL IN: Preview button]**.

**Expect:** the design appears on that monitor for a short time, then goes away. You can see your desktop
through the empty parts.

**Fail if:** nothing appears, it is on the wrong monitor, it has a black or white background, or it stays.

## 2. It stays on top of the game

1. Turn the overlay on: **[TO FILL IN: switch name]**.
2. Start Star Citizen and load in.
3. Click in the game, then play for two minutes.

**Expect:** the overlay appears by itself and stays visible over the game.

**Fail if:** it never appears, disappears when you click in the game, flickers, or the game minimizes.

## 3. Clicks and keys reach the game

1. Point at something you can click in the game that lies under the overlay, such as a menu button.
2. Click it with the left button, then the right button.
3. Move the mouse and turn the scroll wheel over the overlay.
4. Walk or fly for a minute with your usual keys.

**Expect:** the game reacts as if the overlay were not there.

**Fail if:** a click does nothing, the mouse pointer changes over the overlay, or a key stops working.

## 4. Switching away and closing

1. With the overlay showing, press **Alt+Tab** to another program.
2. Go back to the game.
3. Do that five times, quickly.
4. Press **Alt+Tab** once more and look at the list of windows, then look at the taskbar.
5. Exit Star Citizen.
6. Right-click the StarOrg Codex icon in the tray, click **Game overlay** twice, and look at its tick.
7. Start the game again, wait for the overlay, then quit StarOrg Codex from the tray menu.

**Expect:** the overlay hides about a quarter to half a second after another program is in front (a quick Alt+Tab through a window does not make it blink) and comes back with the game. It is not in the
Alt+Tab list or on the taskbar. The tray icon is there while the overlay is on, even with Close to tray off;
**Game overlay** hides and shows it and its tick follows. With the game closed the item is greyed. It goes away when the game closes, and when StarOrg Codex closes.

**Fail if:** it covers other programs, does not come back, or is left on the screen after either one closes.

## 5. Size and place

1. Look at all four sides of the design in the game.
2. If you can, change the monitor's scale in Windows (for example 100% to 150%) and look again. Set it back after.
3. If you have two monitors, choose the other one for the overlay, then choose the first one again.

**Expect:** nothing is cut off or stretched, text is sharp, and the design moves to the monitor you chose.

**Fail if:** parts are missing, text is blurred or tiny, or it lands on the wrong monitor. Take a screenshot.

## 6. Frame rate

1. Stand still in a quiet place, such as your hangar, with the overlay **off**.
2. Show the frame rate with the tool you normally use. Watch it for one minute and note the usual number.
3. Turn the overlay **on**, stay where you are, and do the same.
4. Repeat both once.

**Expect:** about the same number with and without.

**Fail if:** it is clearly lower both times with the overlay on, or the game stutters. Send all four numbers.

## 7. Team panels (two people)

**Setup:** both of you use this test build.

While sharing is on, everyone in the room can see what you share. Only use a room with people you trust.

1. Both: open **Live > Sharing > Team relay** and click **Set up step by step**. Use the same join link, turn on
   the **Ship** and **Pilot** groups, and finish with **Turn on sharing**.
2. Both: in **Relay settings**, turn on **See my team**.
3. Both: choose the design with the team panels: **[TO FILL IN: name]**. Load into the game.
4. One of you: get into a ship.
5. The same person: click **Stop sharing**.
6. Both, when done: click **Stop sharing** and turn **See my team** off.

**Expect:** you see each other's name, ship, hull and shields. After step 5 that row says **STALE**,
**DISCONNECTED** or **Not shared**, or goes away.

**Fail if:** someone in the room is missing, the numbers are clearly wrong, or old numbers stay as if they were live.

If one of you happens to go down, the row will probably say **DOWN** and not **INCAPACITATED**. That is expected
with the current game version.

## 8. Off means off

1. Turn the overlay off.
2. Close and reopen StarOrg Codex.
3. Start the game.

**Expect:** no overlay, and the switch is still off.

**Fail if:** it comes back by itself.

## 9. Build an overlay over the game

**Setup:** the game is running in Borderless, the overlay is on. Your mouse and keys go to the overlay during
this test, not to the game: stay somewhere safe in the game.

1. On the Game overlay page, click **New overlay on screen**.
2. A bar shows at the top, and a **Parts** list on the left. Click **Speed** in the list.
3. Drag **Party** from the list onto the middle of the screen and let go.
4. Click the party part. A small settings panel opens. Tick **Own settings for this part**, then **Leave me out
   of the list**. Click **+** under **Size** twice.
5. Press **Ctrl+D**, then **Delete**. Press **Ctrl+Z**.
6. Drag the bar, the parts list and the settings panel by their dotted handles to other places.
7. Press **Esc** three times.
8. Click **New overlay on screen** again, add any part, and click **Save** on the bar.

**Expect:**

- Step 2: Speed lands in a free spot, not in the middle of the screen and not under the bar or the list.
- Step 3: Party lands where you let go.
- Step 4: your own name goes from the party list, and the part grows.
- Step 5: a copy appears, goes, and comes back.
- Step 6: each one moves and stays fully on the screen.
- Step 7: the first Esc closes the settings panel, the second the parts list, the third ends it. Then clicks
  go to the game again, and the new overlay is gone (nothing was saved).
- Step 8: after Save, the overlay shows over the game with that part, and clicks go to the game.

**Fail if:** the game still gets your clicks or keys while you build, the game keeps no clicks after it ends,
a panel covers the whole screen or cannot be moved, or something you did cannot be undone.

## Already known: no need to report

- The overlay may not show in **Fullscreen** mode. Use **Borderless**.
- Buttons in a design do nothing when clicked. The overlay never takes clicks.
- The overlay has no sound.
- There is no show/hide key built into the app yet.

## Send us your results

Copy this, fill it in, and send it to **[TO FILL IN: where]** with your screenshots. Check them first: they may
show your name, your friends' names or your chat.

```text
Windows version:
Graphics card and driver:
Monitors (resolution, scale):          Game monitor:
Build version:

1 Without the game:    pass / fail / skipped   notes:
2 Stays on top:        pass / fail / skipped   notes:
3 Clicks and keys:     pass / fail / skipped   notes:
4 Switching, closing:  pass / fail / skipped   notes:
5 Size and place:      pass / fail / skipped   notes:
6 Frame rate:          off:     on:     off:     on:
7 Team panels:         pass / fail / skipped   notes:
8 Off means off:       pass / fail / skipped   notes:
9 Build over the game: pass / fail / skipped   notes:

For each fail: step number, what you saw, the time it happened, how often:
Did the game or StarOrg Codex crash? When?
Anything confusing:
```

## Go back to your normal version

1. Quit StarOrg Codex.
2. Windows **Settings > Apps > Installed apps > StarOrg Codex > Uninstall**.
3. Paste `%APPDATA%\StarOrg Tools` into the File Explorer address bar. Rename the `Codex` folder there to
   `Codex-test`, then copy your backup from the desktop into its place.
4. Install the version you had before.
5. Once everything works, delete `Codex-test`.
