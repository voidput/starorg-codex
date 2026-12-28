---
title: What to test in the 2.1 test build
tags: [docs]
updated: 2026-12-27
---

# What to test in the 2.1 test build

For the owner and the players who test StarOrg Codex 2.1 before it is released. Each block below is
one thing to check: how to set it up, what to do, what you should see, and what counts as a
failure. You do not need to do them all in one go, and you do not need to know how the app is
built. Skip a block you cannot do (no second player, no OBS) and say so in your report.

On Windows, use the two Windows lists instead of repeating their steps here:
[Windows test checklist](windows-test-checklist.md) for install, apply and the game text, and
[Windows overlay test checklist](windows-overlay-test-checklist.md) for the panel over the game.
This list is about what is new or fixed in 2.1 since the 2.0 release.

## Prerequisites

*Needs: nothing yet.*

- **The build.** Use the test AppImage `StarOrg-Codex-2.2-test.AppImage`. When you are sent a newer
  one, a plain window close is not enough: the app keeps running in the tray. Right-click the
  StarOrg Codex icon in the tray, press **Quit**, then start the new AppImage. Check the version in
  **About** (bottom of the window) after each restart.
- **Where things are.** The bar at the top has the sections (**Home**, **Game text**, **My stuff**,
  **Game data**, **App**, and **Live** and **Overlays & screens** while Live telemetry is on; they are
  written in capitals there). The sidebar on the left lists the pages of the section you opened. A
  path such as Settings → Add-ons → Plugins → Navigation means: open Settings (the cog at the
  bottom of the sidebar), pick **Add-ons**, find **Navigation** in the **Plugins** list, turn its
  switch on, then press the **Settings** link that appears on its row.
- **The game.** Each block says at the top whether it needs Star Citizen running. When it does,
  play in **Borderless** window mode, as for the game overlay.
- **Live telemetry.** The blocks over the game need Live telemetry on and connected: the Live
  telemetry page (top bar **Live**) shows **Connected**. How to set it up: the
  [user guide](user-guide.md#live-telemetry).
- **A second player.** The team blocks (C) need a second person in the same relay room, with
  their own StarOrg Codex. Their install can be the released 2.1 or this test build.
- **Back up first.** Settings and text changes are kept in the app's folders and survive a
  restart. Nothing in this list deletes them, but the Settings backup block writes your game
  settings on purpose.

## Never seen in the real app yet

Almost everything in this build was checked only by automated tests and by a mock of the app
without the game. Nobody has yet seen these working in a real install with Star Citizen, so they
matter most. Start with them if you have little time:

1. Navigation over the game after `/showlocation` (A1, B1 to B5), and the new **Light at a place** part (B6).
2. Team parts drawing nothing when you are alone, and showing with a second player (A2, C1 to C3).
3. The **Jump ready** line and the warning line naming each alert, in a real quantum jump (A6).
4. The **Timers** part over the game and a timer alert with Notifications off (D2, D3).
5. Settings backup: copies at game start and exit, and putting a copy back (E3).
6. The five new item text switches, read in game (G1).
7. The window going black on KDE Wayland with an NVIDIA card (A3): only time will tell.
8. Dumper's Repo upload and stopping it halfway (E2), What changed this patch after a real game
   patch (F1), private patch repos against GitHub (H1, H2): owner first.

## A. Fixes for what testers reported

### A1. Navigation parts said "Position is hidden" over the game

*Needs: the game running, Live telemetry on.*

**Setup:** Navigation is on (Settings → Add-ons → Plugins → **Navigation**), with
**Show my position over the game** and **Read /showlocation from the clipboard** on. The game
overlay is on (top bar **Overlays & screens** → **Game overlay**, switch **Show over the game**) and
shows the ready-made overlay **Navigation** (press **Use this** on it under **Which overlay**).

1. In the app, open top bar **Game data** → **Navigation**, pick a place on the planet or moon you
   are on and press **Go**.
2. In the game, type `/showlocation` in the chat.
3. Look at the top of the screen and the lower right.

**Expect:** within a few seconds the heading strip at the top shows the way to the place (a turn
such as "Turn left 30°", the distance, and the time to arrive), and the planet radar at the lower
right shows you and the place.

**Fail if:** a part says **Position is hidden**, or nothing appears although a place is picked and
you typed `/showlocation`. This was the original bug.

### A2. The PARTY box said "Not connected to your team" when alone

*Needs: the game running, Live telemetry on. No second player.*

**Setup:** an overlay over the game that has a **Party** part (add it with **Build on screen** →
**Parts**, search **Party**). **See my team** is off, or on in a room where you are alone.

1. Play for a minute with the overlay showing.

**Expect:** nothing at all where the Party part is: no box, no title, no words.

**Fail if:** a box over the game says **Not connected to your team**, **No teammates yet** or
**Connecting to your room**. That was the original bug.

### A3. Black or grey window on KDE Wayland with NVIDIA

*Needs: nothing. Only on KDE Plasma (Wayland) with an NVIDIA card.*

**Setup:** the new build, started fresh (Quit from the tray first).

1. Use the app as you normally would for 15 minutes: switch pages, open and close Settings, open
   a dialog or two.
2. Close the window to the tray and open it again from the tray icon, three times.
3. If you play, keep the app open next to the game for a session.

**Expect:** the window always shows its pages, with no flicker to black.

**Fail if:** the window turns black or grey, all or part of it, even for a moment. Note the time
and what you had just done. This one went wrong "now and then", so a clean hour is worth reporting
too.

### A4. The status in the page header was cut off

*Needs: nothing.*

**Setup:** any page with the channel status in its header, such as **Home** or **Game text** →
**Patches**.

1. Make the window narrow, about a third of the screen wide.
2. Look at the right side of the page header, where your channels show (for example "LIVE,
   Applied").

**Expect:** the status moves onto a second line when it does not fit. Every channel and word can
be read.

**Fail if:** words run off the left edge of the window or are hidden under the page title.

### A5. The settings list scrolled away with the settings

*Needs: nothing.*

**Setup:** Settings open (the cog at the bottom of the sidebar), the window not very tall.

1. Scroll down through the settings on the right.
2. Then scroll the list of categories on the left (**Game**, **LAN view**, **Look and window**,
   **Online and privacy**, **Add-ons**, **Storage and help**, **Advanced**).

**Expect:** the list on the left stays where it is while the settings scroll, and scrolls on its
own when you scroll it.

**Fail if:** the list on the left moves away with the settings, or cannot be scrolled to its end.

### A6. Jump panel: "Jump ready", and a warning line that names the alert

*Needs: the game running, Live telemetry on, a ship with a quantum drive.*

**Setup:** on the Live telemetry page, pick the cockpit **Quantum travel** (it has the **Jump**
panel and the warning line).

1. Pick a quantum target, spool the drive and align to it, but do not jump yet.
2. Watch the jump panel while the drive spools and calibrates.
3. Later, cause a warning on purpose (for example fly low and fast, or let the oxygen run down
   on foot) and look at the warning line at the top of the cockpit.

**Expect:** while spooling the panel says what to do next (**Spooling**, **Align to your
target**, **Too low: climb**), and once both bars are full it says **Jump ready**. The phase
lights go Idle, Spool, Align, Ready in order. The warning line names the worst alert and what to
do, such as **Pull up** or **Oxygen low: get to air**.

**Fail if:** the panel says "Not ready to jump" with spool and calibration both full, a phase
light is skipped, or the warning line only says "Check the lights" or "Act now". Those were the
original reports.

## B. Navigation over the game

All of B needs Navigation on (Settings → Add-ons → Plugins → **Navigation**) with **Show my
position over the game** on, and the overlay set up as in A1.

### B1. Nothing over the game without a destination or a fix

*Needs: the game running, Live telemetry on.*

**Setup:** Navigation on, no place picked (press **End guidance** on the Navigation page if one is
picked). Do not type `/showlocation` yet in this game session.

1. Look at the game with the **Navigation** overlay showing.
2. Type `/showlocation` in the game's chat.
3. On the Navigation page, press **Go** on a place.

**Expect:** after step 1 nothing is drawn: no strip, no radar, no box. After step 2 the radar
appears at the lower right; the strip stays away. After step 3 the strip appears too.

**Fail if:** a box over the game says **Pick a destination**, **Position is hidden** or similar
while there is nothing to show.

**Edge check:** turn **Show my position over the game** off while both parts show. Within a few
seconds both vanish and nothing about your position stays on screen. Turn it back on for the next
blocks.

### B2. Guidance stops by itself near the place

*Needs: the game running, Live telemetry on, a ship or vehicle.*

**Setup:** Settings → Add-ons → Plugins → Navigation → **Stop guiding when this close** set to
**1 km**. A place picked that is more than a few kilometres away.

1. Fly or drive towards the place, following the strip.
2. When you are within 1 km, type `/showlocation` once more.

**Expect:** guidance ends by itself: the Navigation page says **Arrived at** and the place's name,
and over the game the heading strip vanishes. The radar stays while your position is known.

**Fail if:** guidance goes on inside 1 km after a fresh `/showlocation`, ends far outside 1 km, or
the strip stays over the game after the page says **Arrived at**.

**Edge check:** try the other choices too (**500 m**, **2 km**, **5 km**). Quit the app from the
tray and start it again: the choice you made is still set, and the other Navigation switches are
as you left them.

### B3. "You are there" within 500 m, with the choice Off

*Needs: the game running, Live telemetry on.*

**Setup:** **Stop guiding when this close** set to **Off**. A place picked.

1. Go to the place and stand or land on it. Type `/showlocation`.
2. Walk or fly about 1 km away and type `/showlocation` again.

**Expect:** within 500 m (in a straight line, height included) the strip and the page say **You
are there**. Guidance does not end by itself: away from the place, the way shows again.

**Fail if:** guidance ends by itself with Off, or **You are there** shows when you are clearly
more than 500 m away (for example high above the place).

### B4. A place picked from close by keeps guiding

*Needs: the game running, Live telemetry on.*

**Setup:** **Stop guiding when this close** set to **2 km**. You are at an outpost or landing zone.

1. Type `/showlocation`, then pick a place less than 2 km away and press **Go**.
2. Follow the way to it.
3. Go more than 2 km away, then come back towards it.

**Expect:** after step 1 guidance starts and stays: the way, then **You are there** within 500 m.
It does not end on its own while you have not been farther than 2 km. After step 3, coming back
inside 2 km ends it with **Arrived at**.

**Fail if:** guidance ends at once after **Go** because you were already close.

### B5. Navigation off: the old behaviour

*Needs: nothing.*

**Setup:** turn the **Navigation** switch off under Settings → Add-ons → Plugins.

1. Look at the sidebar under top bar **Game data**.
2. Open **Overlays & screens** → **Game overlay**, press **Build on screen** (or **New overlay on
   screen**), press **Parts** and search for **Heading**.

**Expect:** **Navigation** is gone from the sidebar. The Navigation parts are not offered in the
parts list. An overlay that already has them draws nothing there.

**Fail if:** a Navigation control is left that does nothing, or a part says **Position is
hidden** over the game.

### B6. The new part: Light at a place

*Needs: the game running for the over-the-game step; Live telemetry on.*

**Setup:** Navigation on, a place picked on the Navigation page. No `/showlocation` needed.

1. Over the game, press **Build on screen**, then **Parts**, search **Light** and add **Light at a
   place**. Press **Save**.
2. Look at the part over the game.
3. Pick a place on the other side of the planet (where it is night if it is day at the first).

**Expect:** the part says whether it is light or night at the place, how long that lasts ("Light,
36 min left", "Night, 1 h 12 min until sunrise"), and a bar of the next hours. It changes when you
pick the other place. Without a place picked it draws nothing over the game.

**Fail if:** the times are clearly wrong compared with what you see at the place, or the part
shows on a stream overlay (it must never go to a stream).

## C. Team parts

### C1. Alone, or not in a room: nothing over the game or on a stream

*Needs: the game running, Live telemetry on. No second player.*

**Setup:** an overlay over the game with **Party**, **Fleet list** and **Called target** parts. If
you stream with OBS, also a stream overlay with a team part and **Show teammates on stream (off by
default)** ticked.

1. With **See my team** off (Live telemetry page → **Relay settings**), look at the game and at
   the stream preview in OBS.
2. Turn **See my team** on and join your room alone. Look again.

**Expect:** both times, no team part is drawn over the game or on the stream.

**Fail if:** any box or text of a team part appears.

**Note:** a **Need help** part keeps its key, so it shows even when you are alone. That is meant.

### C2. With a second player, the parts show

*Needs: the game running, Live telemetry on, a second player in the same relay room.*

**Setup:** as in C1, you in the room with **See my team** on. The second player joins the room
and presses **Start sharing**.

1. Wait for the second player to join.
2. Then ask them to press **Stop sharing** and leave the room.

**Expect:** within a few seconds of their joining, the Party part over the game lists them, and
the Fleet list shows their ship if they are in one. When they leave, the parts vanish again.

**Fail if:** the parts stay empty with a teammate in the room, or stay on screen with an empty
box after they left.

### C3. A player who only watches sees the team

*Needs: the game running, Live telemetry on, a second player.*

**Setup:** you press **Start sharing** in the room. The second player turns **See my team** on but
does **not** press **Start sharing**.

1. Ask the second player to look at their own Party part over the game.

**Expect:** their Party part shows you, although they share nothing.

**Fail if:** their parts draw nothing, or say **Not connected to your team**.

### C4. The editor and Build on screen always show sample teammates

*Needs: nothing.*

**Setup:** alone, no room.

1. Open top bar **Overlays & screens** → **Designer** and open a panel or overlay that has a
   **Party** part.
2. Over the game (or on the desktop), press **Build on screen** on that overlay.

**Expect:** in both, the Party part shows made-up teammates, so you can place and size it.

**Fail if:** the part is empty or missing in the editor or while building, so you cannot see
where it goes.

## D. Timers

### D1. The Timers page

*Needs: nothing for the page; the game helps to line up the hangar.*

**Setup:** top bar **Game data** → **Timers**. Live telemetry can be off.

1. Read the **Executive hangars** card: open or closed, the time to the next change, the five
   lights.
2. In the game, when you see the hangar doors open or close, press **Just opened** or **Just
   closed**.
3. Under **Countdowns**, press **Start** on a keycard printer. Then type a name and a number of
   **Minutes** under **Your own countdown** and press **Add and start**.
4. Quit the app from the tray and start it again.

**Expect:** after step 2 the hangar card matches the doors in game. The countdowns count down.
After the restart they are still running with the right time left.

**Fail if:** the hangar card disagrees with the game after you lined it up, or a countdown resets
or disappears after the restart.

### D2. The Timers part on a cockpit and over the game

*Needs: the game running for the over-the-game step; Live telemetry on.*

**Setup:** a countdown running from D1.

1. Over the game: **Build on screen** → **Parts**, search **Timers**, add **Hangars and timers**,
   press **Save**.
2. On a cockpit: in **Overlays & screens** → **Designer**, add the same panel (**Hangars and
   timers**, group **Timers**) to a screen design of your own, then open that cockpit.

**Expect:** both show the executive hangars and your countdowns, the next to change first, with
the time left counting down ("Open, closes in 41:07", "25:12 left"). Your own countdown shows as
**Own countdown** and its minutes, never the name you typed.

**Fail if:** the part is empty while timers run, shows a different time from the Timers page, or
shows the name you typed for your own countdown.

### D3. A timer alert sounds with Notifications off

*Needs: nothing. Speakers on.*

**Setup:** Settings → Add-ons → Plugins → Live telemetry → **Alerts and sounds**: set
**Notifications** to **Off**. On the Timers page, under **Alerts**, turn **Countdowns** on.

1. Under **Sounds** (Timers page), press **Test** on one of the countdown alerts.
2. Start **Your own countdown** of 1 minute and wait for it to end.

**Expect:** the test plays a sound. When the countdown ends, its alert sounds **once**.

**Fail if:** no sound with Notifications off, or the same alert plays twice or more.

**Edge check:** turn on **Mute** (in the alert sounds settings, next to the volume). Now nothing
plays: Mute silences everything, the Notifications choice does not. Turn it off again.

## E. Plugins

### E1. The two plugin groups

*Needs: nothing.*

**Setup:** Settings → **Add-ons** → **Plugins**.

1. Read the list.

**Expect:** two groups. **StarOrg**, with Live telemetry, Telemetry bridge, Telemetry relay,
Local MCP server, Joystick slots, Navigation, Settings backup and Developer tools. **Other services
and makers**, with Dumper's Repo and Virpil LEDs. Each group says how many of its plugins are on.

**Fail if:** a plugin is in the wrong group, listed twice, or missing.

### E2. Dumper's Repo as a plugin

*Needs: the owner's Dumper's Repo sync key (`tp_…`). Owner only.*

**Setup:** Settings → Add-ons → Plugins → **Dumper's Repo**, switched on. It starts off.

1. Paste the sync key from the site (Dumper Apps → StarOrg Codex) and press **Save**.
2. Press **Sync now**.
3. Start **Sync now** again with many blueprints to send, and turn the plugin's switch off while
   it says **Uploading…**.

**Expect:** after step 2 the blueprints show as acquired on dumpers-repo.com, and **Last result**
says how many went. After step 3 the upload stops at once with **Stopped: the plugin was turned
off.**, with no error left on the card.

**Fail if:** uploads go on after the switch is off, or the card keeps an error about it.

**Edge check:** with the plugin off, the Blueprints page shows no Dumper's Repo controls, only a
way back to the plugin.

### E3. Settings backup

*Needs: the game started and closed once. Live telemetry on for the automatic copies.*

**Setup:** Settings → Add-ons → Plugins → **Settings backup**, switched on, with **When the game
starts** and **When the game closes** on.

1. Start the game, load into the menu, then quit it.
2. Open top bar **Game text** → **Backups** → **Game settings**.
3. In the game, change one keybind you will recognise. Quit the game.
4. In Backups → **Game settings**, press **Put this copy back** on the copy marked **Game
   started**. Read the dialog, then confirm with **Put … files back**.
5. Start the game and look at the keybind.
6. Back in the app, press **Undo** in the message that appeared after step 4 (or put back the copy
   marked **Before a restore**).

**Expect:** after step 2 there are two new copies, **Game started** and **Game closed**. The
dialog in step 4 lists what you lose (the keybinds file) and what stays the same. After step 5 the
old keybind is back. After step 6 your changed keybind is back.

**Fail if:** a copy is missing, **Put this copy back** works while the game runs (it must be greyed
out, with a note to close the game), or the keybind does not change.

**Edge checks:**

- If you put back a copy whose `USER.cfg` has no `g_language = english` line, the message says so
  and that the enhanced text loads again after the next apply. Apply once and check the game text.
- If your channel's `user` folder is a link to another drive (some Linux setups do this), putting
  a copy back must work, not stop with "A link in … leads out of the game's folder".
- With the plugin off, the **Game settings** tab only says "Copies of your game settings, keybinds
  and characters show here while it is on. Copies you already have are kept.", with a way to turn
  it on, and no buttons that do nothing. Turned on again, the old copies are still there.

### E4. The choice "Stop guiding when this close"

*Needs: nothing.*

**Setup:** Settings → Add-ons → Plugins → **Navigation**.

1. Open the **Stop guiding when this close** list.
2. Pick each value in turn: **Off**, **500 m**, **1 km**, **2 km**, **5 km**.
3. Restart the app (Quit from the tray).

**Expect:** the list shows exactly these five, **2 km** on a fresh install. The value you picked
last is still set after the restart. The plugin's other switches did not change.

**Fail if:** a value does not stick, or picking one turns other Navigation switches on or off.

## F. Home

### F1. "What changed this patch"

*Needs: a channel whose game data has been read for two builds. The owner after a game patch.*

**Setup:** top bar **Home**.

1. Find the **What changed this patch** card.
2. Open a line for one of your ships and one for one of your blueprints.
3. Compare with the game.

**Expect:** one of these:

- Right after the first read of a channel: "This is the first build of this channel the app has
  read …. The next game update is compared with it."
- After a game patch, also when the older build was read by an earlier version of the app: "…
  compared with …: N changed among your ships and blueprints", with a line per change.
- A blueprint whose shop price changed has a short figure beside it, such as **Shop price +8%**.
  When the app had UEX prices for only one of the two builds, the card says shop prices are not
  compared.

**Fail if:** it says "first build" although you played the build before with this app installed,
a change does not match the game, or a price figure has an empty gap before it.

**Edge check:** press **Hide until the next build**, restart: the card stays hidden.

## G. Item text

### G1. Five new switches

*Needs: the game closed to apply, then the game running to read.*

**Setup:** top bar **Game text** → **Enhancements**. The preset **Everything** turns them all on.
Under **Recommended** they are off: turn them on one by one.

1. On the **General** tab, under **Item facts**: **Add the ships a paint fits**, **Add where
   goods are illegal**, **Add what food, drink and medicine do**, **Add storage to armour and
   clothing**.
2. On the **Missiles** tab: **Add bombs, bomb racks and countermeasures**.
3. Press **Save & apply**, then start the game.
4. Read in game: a ship paint, a commodity that is illegal somewhere, a food or medical item,
   an armour piece or backpack, a bomb and a countermeasure launcher.

**Expect:** a paint says which ships it fits ("Fits: Drake Cutlass Black, …"). A commodity says
"Illegal in: …", and for controlled goods the most you may carry. Food, drink and medicine say what
they restore and their effects. Armour and clothing say their storage ("Storage: 1,500 µSCU").
Bombs, bomb racks and launchers show their stats.

**Fail if:** a line is missing although its switch is on, a line repeats what the game already
says, or any text shows raw codes like `@item_…`.

**Edge check:** turn one switch off, apply again: its line is gone, the others stay.

## H. Private patch repositories

### H1. Add, test and remove a private repository

*Needs: a GitHub account with a private repository of patches. Owner only.*

**Setup:** a fine-grained GitHub token for that repository only, with **Contents: Read-only**.
"Download text fixes from patch repositories" is on under Settings → **Online and privacy**.

1. Top bar **Game text** → **Patches** → **Add repository**. Paste the address, tick **This
   repository is private**, paste the token, press **Next**, then **Fetch**, then **Add**.
2. On the repository's card press **Access token**, then **Test**.
3. In the same dialog press **Delete token**, then **Delete? Press again**.
4. Press **Remove** on the card, then **Remove? Press again**.

**Expect:** after step 1 the repository is listed with its patches. Step 2 says "GitHub let the
token read …: newest commit …". After step 3 a message says the token is deleted and the repository
is read as a public one. After step 4 it is gone from the list.

**Fail if:** the token is shown anywhere after saving, Test passes for a repository the token does
not cover, or Remove leaves the repository or its token behind.

### H2. A classic or wrong token

*Needs: nothing for the first check. A GitHub token you can delete for the second (owner).*

1. **Add repository**, tick **This repository is private**, paste any text that starts with
   `ghp_` and press **Next**.
2. Owner: on a private repository that works, delete its token on GitHub, then press **Access
   token** → **Test** in the app.

**Expect:** step 1 is refused before anything is sent: "Only a fine-grained access token is
accepted (it starts with github_pat_). Other tokens can do more than read one repository." Step 2
says GitHub refused the access token (expired or deleted?) and to paste a new one, and marks the
token field.

**Fail if:** a classic token is accepted, or a wrong token gives no clear message or shows the
token text in the message.

## I. Sidebar

### I1. Resize, cog and collapse

*Needs: nothing.*

**Setup:** the app open on any page.

1. Drag the right edge of the sidebar to make it wider, then narrower.
2. Double-click the edge.
3. Drag it wider again, then quit from the tray and start the app.
4. Press the cog at the bottom of the sidebar.
5. Press **Collapse sidebar** at its top, then **Expand sidebar**.

**Expect:** the width follows the drag within limits. A double-click puts back the default width.
After the restart the width you set is kept. The cog opens Settings. Collapsing leaves only the
icons; expanding brings back the width you set.

**Fail if:** the width resets after a restart, the page text stays selected or the cursor stays a
resize arrow after a drag, or the cog does not open Settings.

## J. Upgrade safety (only with old `starorg-strings` folders)

### J1. The stop at start for settings that were never moved

*Needs: only if you used version 0.2 (StarOrg Strings) and never started a version from 0.3 to
2.0 since. Do not set this up by hand unless you know how.*

**Setup:** nothing to do. If it applies to you, you will see it at the first start of 2.1.

1. Start the test build.

**Expect:** before any window opens, a message "StarOrg Codex: old settings found" lists the old
folders and two ways to keep them: start version 2.0 once (it moves them), or move the folders
yourself with the app closed. It has two buttons. **Quit** closes it and changes nothing. **Start
fresh anyway** asks once more ("Start with empty settings?") and only then starts with empty
settings. The old folders are never read, moved or deleted.

**Fail if:** the app starts with empty settings without asking, or the old folders are changed.

## K. Developer items (owner only)

### K1. Ship deck map trial, `patches check --strings`, Diff

*Needs: the game closed for K1's first step; Developer tools on for the last.*

1. `dev deckmap`: run it on a Carrack and a Constellation as listed in the spec's "Owner run"
   ([ship deck map](plans/specs/ship-deck-map.md)), note the time and peak memory, open the SVGs.
2. `starorg-codex patches check <dir> --strings <file>` on a copy of the patches repository and
   a `global.ini`: every patch is tried against the game's text, and it exits 1 on an error
   ([patch repositories](plans/specs/patch-repos.md)).
3. Diff (Developer tools): compare two builds. Where the only change comes from how the app
   reads the data, a note says how many records and why, and those count as the same. No game data
   file has such a change yet, so expect no note today.

**Fail if:** a command fails without a clear message, or Diff reports a reading change as a game
change once such a file exists.

## Not changed / known open

- The game overlay on Windows has its own list: [Windows overlay test checklist](windows-overlay-test-checklist.md).
  Install and apply on Windows: [Windows test checklist](windows-test-checklist.md).
- Your position never goes to a stream or the relay. The Navigation parts and **Light at a place**
  draw nothing on a stream overlay by design.
- Timer alerts have no recorded voice lines yet: a spoken callout uses the computer's own voice.
- The hangar times come from built-in values; a server restart can shift them. Use **Just opened**
  or **Just closed** to line them up.
- The automatic settings copies (game start and exit) need Live telemetry on; **Back up now** works
  without it.
- The five item text switches are on in **Everything** only. An older version of the app skips
  them with a warning.
- Launch hooks from before version 0.3 show as *Old block*: press **Remove hooks** and install them
  again.
- The ship deck map is a trial on the command line only; nothing in the app shows it yet.

## How to report

For each problem, write down:

1. The block and step, such as "B2, step 2".
2. The time it happened (from your clock), so it can be found in the logs.
3. What the part or page said, word for word, and what you expected instead.
4. A screenshot of the whole screen, with the game if it was over the game.
5. Your desktop (KDE Plasma, GNOME, Windows), graphics card, and whether you were streaming.

Also report a block that worked: "C2 OK" tells us it has been seen in the real game.
