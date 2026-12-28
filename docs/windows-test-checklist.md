---
title: Windows test checklist (real install)
tags: [docs]
updated: 2026-12-26
---

# Windows test checklist (real install)

For the person testing StarOrg Codex on a real Windows PC with Star Citizen installed
(spec 13 and 14, Q19). Takes about 45 minutes plus one game start. Nothing here needs
administrator rights; please do **not** use "Run as administrator" at any point.

Before you start, note: Windows version (Settings > System > About, e.g. "Windows 11 24H2"),
where the game library is (e.g. `D:\Roberts Space Industries\StarCitizen`), which channels are
installed, and whether Smart Citizen or another localization tool is installed.

Tick each box; when something differs, write down what you saw (a screenshot helps) and go on.

## 1. Install

- [ ] Download `StarOrg.Codex_<version>_x64-setup.exe` and `SHA256SUMS` from the release.
- [ ] Optional: in PowerShell, `Get-FileHash '.\StarOrg.Codex_<version>_x64-setup.exe'` matches
      the line in `SHA256SUMS`.
- [ ] Run the installer. If SmartScreen says "Windows protected your PC", note it, then
      More info -> Run anyway. No administrator (UAC) prompt appears.
- [ ] If the build is signed: right-click the setup file -> Properties -> Digital Signatures shows
      the publisher.
- [ ] StarOrg Codex starts from the Start menu; the window is not blank.

## 2. First-run wizard

- [ ] Step "Find your game": the text mentions the RSI Launcher logs and drives (not Wine,
      LUG or `/mnt`).
- [ ] Your install is listed **without** pressing Browse. Note the path shown and the
      "found by" label (e.g. "RSI Launcher log", "default install path").
- [ ] Every installed channel (LIVE, PTU, ...) is listed with a version.
- [ ] If it was not found: Browse... to the folder that contains `LIVE`; it is then listed.
      Report this as a discovery miss and include the library path.
- [ ] Step "Choose channels": pick **LIVE** only.
- [ ] Steps "Game data source" and "Pick enhancements": keep the defaults (Recommended).
- [ ] Step "Preferences": "Check for updates automatically" and "Connect StarOrg Tools" are
      **off**; the update hint names `api.github.com` and at most once a day. In the Microsoft
      Store build the same switch is there, its hint names the Microsoft Store (through
      Windows), not GitHub.
      Choosing Dark or Light changes the window at once; keep the defaults.
- [ ] Step "Review" lists Updates (in the Store build: "asks the Microsoft Store through
      Windows"), Appearance and StarOrg Tools as chosen.

## 3. Dry run (Review step)

- [ ] The Review step builds a preview without writing to the game: note how long it takes
      (first build reads `Data.p4k`, can take a few minutes).
- [ ] Open the preview list: a component (e.g. a cooler or power plant) shows a tag like
      `[MIL-S1-B]`, a ship weapon a stats block, and the main-menu version line ends with
      "Text enhanced with StarOrg Codex v<version>".
- [ ] `<library>\LIVE\Data\Localization\english\global.ini` still does **not** exist (or is
      unchanged if another tool made it).

## 4. Apply on LIVE

- [ ] Make sure the game is not running. Press Apply. It finishes with "applied".
- [ ] `<library>\LIVE\Data\Localization\english\global.ini` now exists.
- [ ] `<library>\LIVE\USER.cfg` contains `g_language = english` and your other lines are
      unchanged (open it in Notepad).
- [ ] Home shows LIVE as applied; other channels are untouched.
- [ ] Start the game from the RSI Launcher, then try Apply again while it runs: it is skipped with
      "the game is running for LIVE". Quit the game afterwards if you want, or go on in game.

## 5. In game (LIVE)

- [ ] Main menu: the version text in the corner ends with **"Text enhanced with StarOrg Codex"**
      and the version number.
- [ ] A **component tag**: open a ship's components (or a shop list) and look at a component
      name, e.g. a power plant or cooler shows `[MIL-S1-B]`-style tag text.
- [ ] A **ship stats block**: a ship description (e.g. in a terminal or the mobiGlas) shows a
      `--- STATS ---` block with the ship's values.
- [ ] Optional: a mission description shows extra mission info.
- [ ] Nothing shows raw keys like `@item_Name...` or broken text where the game had text before.
- [ ] Quit the game.

## 6. Remove

- [ ] In the app, Remove for LIVE. It finishes; LIVE shows "not applied".
- [ ] `global.ini` is gone, or (if another tool's file was there before) it is that tool's file
      again.
- [ ] `USER.cfg` no longer has the line we added (lines you had before stay).
- [ ] Optional: start the game; the version text no longer mentions StarOrg Codex.

## 7. Restore a backup

- [ ] Apply LIVE again, then open Backups: there is a backup for LIVE.
- [ ] Restore it. The app shows the result; Home shows the state the backup was taken in.

## 8. With Smart Citizen (skip if you do not use it)

- [ ] With Smart Citizen's `global.ini` in place, start Apply on LIVE: the app says the file comes
      from another tool and backs it up before writing.
- [ ] Backups lists that file as from another tool (Smart Citizen).
- [ ] Remove (or restore that backup): Smart Citizen's file is back byte for byte (Smart Citizen
      still works in game).
- [ ] Blueprints > Import from Smart Citizen: the picker opens in Downloads (or the folder of
      the last import); pick the file to check, and again to confirm. The character list shows each of your
      characters once (two with one name show "newest" / "last seen").
- [ ] Blueprints > Fix owned blueprints > Re-scan game logs and Re-import from Smart Citizen:
      each shows what changes before Confirm. After Confirm, Overview offers a re-apply ("owned
      blueprints"), and missions list blueprints you own with [Owned].

## 8b. Live telemetry (5.0 channel; skip if not offered)

- [ ] Note which build is under test: Microsoft Store or the installer.
- [ ] With the game closed, open Live telemetry: within a few seconds it says "Game not
      running" (not a long "Connecting").
- [ ] Settings > Add-ons > Live telemetry: choose Metrics for the 5.0
      channel. Set no launcher variables. Start the game.
- [ ] In the channel's `Game.log`, near the top: `[User CFG ] server.game.telemetry.enabled=true`
      and a line `[sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:<port> [Insecure]`.
      Note the port, the line number of that line (the app reads the first 1 MiB) and any
      `[Env Var  ] GRPC_CLIENT_SERVER_` lines.
- [ ] Open Live telemetry: it says "Dialling 127.0.0.1:<port> (from the game's log)" and
      "Launcher port variable: ..." matching what Game.log showed, then connects. Note the line
      "Passphrase that worked: ..." (USER.cfg, game profile, typed or none needed).
- [ ] If it says "The game refused the passphrase": the "Game running" step shows running.
      Type the passphrase from the game's Options > Comms into the field (the field stays put
      while the page retries), press Use: it connects within about 10 s. Press Stop then
      Start: the typed one is gone.
- [ ] Remember passphrase: under the passphrase field (or Settings > Add-ons > Live telemetry > More
      from Live telemetry) turn on "Remember passphrase on this PC" and type a wrong
      passphrase first: it is refused and nothing is remembered (no Credential Manager entry).
      Type the right one: once it connects it says "Remembered in the system keyring". Windows Credential Manager -> Windows
      Credentials lists a `starorg-codex` entry named `telemetry-passphrase` (do not open or
      copy its value). Quit the app, start it, open Live telemetry: it connects without typing,
      and "Passphrase that worked" says "remembered on this PC". The Activity log and a
      diagnostics report hold no passphrase. Press Forget in Settings: the entry is gone from
      Credential Manager. Turn the switch off: nothing is kept.
- [ ] Port notice: in Settings set the Port to a free port such as 2950 (the game still
      serves on its own port). Open Live telemetry: it says "Game is listening on port <port>
      (from its log). Settings says 2950." with Use <port> and Keep 2950, and still connects
      on the game's port; the Activity log notes the two ports once. Press Keep 2950: the
      notice goes, the page dials 2950 (no answer: that is expected), Settings says "Kept over
      port <port>". Type 2942 back in Settings (or press Use <port> after setting 2950 again):
      it connects on the game's port and the notice does not come back. Quit the game with
      2950 set again: the notice goes away (a closed game's log is never offered).
- [ ] Which passphrase the game honours: put a deliberately different
      `server.game.telemetry.passphrase = something-else` line in `USER.cfg`, restart the game,
      and note which source the page says worked. Take the line out again.
- [ ] Fresh profile (or a channel never started with telemetry on): before the game has saved
      a passphrase, the page names no source it found and says where to find the passphrase
      (Options > Comms), or "The game has no passphrase yet". After the first game exit,
      `user\client\0\Profiles\default\attributes.xml` holds a `GameTelemetryPassphrase`
      attribute (do not copy its value into the report).
- [ ] Stay at the main menu for more than 5 minutes with the page open: it never calls the game
      closed.
- [ ] Launcher variable detection: in PowerShell run `setx GRPC_CLIENT_SERVER_PORT 2943`.
      Open Live telemetry (game running, launcher not restarted): it says "Launcher port
      variable: set to 2943 (in your Windows user environment, takes effect once the RSI
      Launcher is restarted)" and "This page is dialling 2942, not 2943". Quit the launcher from
      the tray, start it and the game again: it says "set to 2943 (seen in the game's log)" and
      dials 2943. Undo: `reg delete HKCU\Environment /F /V GRPC_CLIENT_SERVER_PORT`, restart the
      launcher.
- [ ] **Close the game first** (the app refuses USER.cfg changes while it runs). Make
      `USER.cfg` read-only (Properties), then choose Off: the error names the Read-only
      attribute and the file is unchanged. Clear it again.

## 8c. LAN view (skip if you have no phone or tablet on the same Wi-Fi)

Needs a phone on the same home Wi-Fi as the PC, and the game running for the action steps.

- [ ] Settings > Network & internet -> your connection: note the **Network profile type**. It
      should be **Private**.
- [ ] Turn on Live telemetry. On Settings > **LAN view**, press **Turn on**.
      The card shows "Address in use: 192.168.x.x (private address), automatic" and the port
      (8766). Activity says `LAN view: listening (port 8766)`.
- [ ] Firewall prompt: the first time it listens, Windows Defender Firewall asks about
      StarOrg Codex. Note the exact text, tick **Private networks** only, press **Allow**.
      Store build: after a Store update, note whether the question comes back.
- [ ] With a VPN on (if you have one): note the address the card shows. A 10.x address from
      the VPN is the known limit; type the home address and press Turn on again.
- [ ] Pair a phone: press **Pair a device**. A QR code, a URL, a code `XXXX-XXXX` and
      "Closes in ..." show. Scan the QR with the phone's camera; the page opens and asks for a
      name. The PC shows "<name> asks to pair. Check number NNNN" and the phone the same 4
      digits. Press **Accept**: the phone shows the Cockpit page; the device is in the list.
- [ ] Pair once more with the typed code (open the plain URL, type the code). A wrong code is
      refused with a message; 3 wrong codes close the window.
- [ ] View: Cockpit, Missions and Session update while flying. No wallet balance, player name,
      file path, Start/Stop or setting appears. Turn the phone sideways: no cut-off text.
      Close the Live telemetry page on the PC: the phone keeps updating.
- [ ] Allow actions: in the device list turn **Allow actions** on for the phone and confirm
      "Allow actions from <name>?". Turn on **Allow game actions**. An Actions tab appears on
      the phone within a few seconds.
- [ ] Press: tap a harmless action (lights). It happens in game, the button shows Sent, and
      Activity says `LAN view: <name> pressed v_lights: ...`. Tap fast many times: some are
      refused, and Activity gets one line plus a count, not a flood.
- [ ] A dangerous action is refused: self destruct, eject and power off are only under
      "Pressed on the PC only" and cannot be tapped. Turn **Allow game actions** off: the
      phone's Actions page shows why and no buttons.
- [ ] Revoke: turn **Allow actions** off; the phone's next tap is refused and the Actions tab
      goes. Press **Remove**: the phone shows "Removed on the PC" at once and Activity says
      `LAN view: removed <name>`. **Remove all** (confirm): every device must pair again.
- [ ] Turn LAN view off: Activity says `LAN view: stopped (port 8766)` and the phone shows its
      reconnect banner.

## 8d. Stream overlay (OBS) (skip if you do not use OBS)

Needs OBS Studio on the same PC.

- [ ] Turn on Live telemetry. On Overlays & screens > **Stream overlay** turn the switch
      on: the badge says "Listening on 127.0.0.1:8768, waiting for an OBS page". No firewall
      question appears.
- [ ] Add a browser source: in OBS **+** -> **Browser**, name it "Codex ship bar". Press
      **Copy OBS URL** on Ship status bar and paste it into **URL** (Local file unticked), enter
      the Width and Height from **Copy size**, leave Custom CSS as it is, set Page permissions to
      **No access to OBS Studio**. The card now says 1 of 8 overlay pages open.
- [ ] Turn on **Sample data**: the bar draws on the scene. Note whether OBS's preview shows a
      checkerboard or your scene behind it: the page must be **transparent** (no black or white
      box). Turn Sample data off again.
- [ ] Add **Mission tracker** and **Alert pop-ups** the same way. Press **Test alert** on Alert
      pop-ups: one card slides in and leaves after a few seconds.
- [ ] Switch states: on Ship status bar turn **Location** on: the card warns "Stream overlay
      shows: location" and, in flight, the place appears; turn it off: it goes within a few seconds. On
      Mission tracker with a contract tracked and Location off: it shows "Contract" and the
      progress only. Change **Look** -> **Theme** to Light and **Plate opacity** to 60: the open
      source follows without a refresh. Type 99999 into Width: the card says it set 3840.
      Press **Reset**: the defaults come back.
- [ ] Restart the app while OBS runs: quit StarOrg Codex from the tray, wait 10 s (the sources
      go blank), start it again. The sources draw again by themselves within about 10 s. If one
      stays blank or shows an OBS error page, note it, then right-click -> **Refresh**.
- [ ] Turn the overlay off: every source goes blank; the card says Off. Turn it on again: they
      come back.
- [ ] Leave the sources open for 30 minutes in a scene: note OBS's CPU in Task Manager, and
      that the values still update.

## 9. Odds and ends

- [ ] Settings > Online and privacy: everything is off by default except "Download patches from patch
      repositories". Turning on "Check for updates" and pressing Check now gives a result (or a
      clear "can't see releases" message).
- [ ] **Microsoft Store build only** (installed from the Store; the app never asks GitHub, see
      [updates](updates.md#microsoft-store-build)):
  - [ ] Packaged, an update pending (an older Store version installed while a newer one is
        published): turn on "Check for updates". Within seconds a banner and the Settings line
        say "An update is waiting in the Microsoft Store." with no version number. **Open
        Microsoft Store** opens the Store app on Downloads and updates, showing the update. No
        Windows dialog appeared, the app downloaded nothing; install it from the Store, reopen
        the app: no banner, and the first start asks again. (Windows answers at most one real
        check per 30 minutes with the last known status: if the banner is still there after a
        quick reinstall, wait 30 minutes and press Check now before reporting a bug.)
        If only "Updates come from the Microsoft Store." shows instead of the banner, copy the
        Activity line "Update check: the Microsoft Store could not tell (Windows error ...)"
        into the report: `0x80070578` means the Store query needs the UI thread or the owner
        window (see [updates](updates.md#microsoft-store-build)).
  - [ ] Packaged, up to date: Check now says "Up to date (Microsoft Store)." and no banner.
  - [ ] Offline (Wi-Fi off / network unplugged), Check now: only "Updates come from the
        Microsoft Store.", no error toast, no banner.
  - [ ] Switch off: nothing changes on Check now (the button is gone), Activity logs no
        "Update check" line.
  - [ ] Unpackaged (a `--features store` build started directly, not from the Store): turning the
        switch on shows "Updates come from the Microsoft Store." and nothing else; the app does
        not crash; Activity says "Update check: the Microsoft Store could not tell", followed by
        a Windows error code such as "(Windows error 0x80073D54)" (no package identity).
- [ ] Private patch repository (2.3; skip without a private GitHub repo of patches): Patches > Add
      repository, tick "This repository is private", paste a fine-grained token (Contents:
      Read-only, that repository only), Fetch, Add. The header shows *Private*. **Access token >
      Test** names the newest commit. Windows Credential Manager (Control Panel > Credential
      Manager > Windows Credentials) lists a `starorg-codex` entry for `patch-repo-...`;
      `%APPDATA%\StarOrg Tools\Codex\config\config.toml` (the Store build: the redirected package folder) has
      `private = true` and no token. **Remove** the repository: the Credential Manager entry is
      gone. Do this in the Store build too if you have it.
- [ ] Activity > Diagnostics: export a report. Open it: your Windows user name does not appear.
- [ ] Touch panel, game running and in control of the mouse: open the cockpit display on the panel,
      click into the game, then tap buttons and tabs on the display. The taps work, the cursor does
      not stay on the panel and the ship still follows the mouse. Try Windowed, Borderless and
      Fullscreen.
- [ ] Close and reopen the app: it does not ask to set up again; LIVE state is as you left it.
- [ ] Uninstall from Settings > Apps, after Remove: the game folder has no `global.ini` from us.

## Report template

Copy this into a GitHub issue (title "Windows test: <version>, <Windows version>") and attach the
Diagnostics export and any screenshots.

```text
StarOrg Codex version:
Windows version and edition:
Installer: setup.exe / msi / Store / zip     Signed: yes / no
SmartScreen or Smart App Control prompt: none / "Run anyway" / blocked
Library path:
Channels installed:
Other tools installed (Smart Citizen, ...):

1 Install:            pass / fail  notes:
2 Wizard / discovery: pass / fail  found by:            notes:
3 Dry run:            pass / fail  time to build:       notes:
4 Apply LIVE:         pass / fail  notes:
5 In game:            version text: yes / no   component tag: yes / no   ship stats: yes / no
6 Remove:             pass / fail  notes:
7 Restore:            pass / fail  notes:
8 Smart Citizen:      pass / fail / skipped  notes:
9 Odds and ends:      notes:
  Store update check: pending / up to date / offline / unpackaged  Activity error code:  notes:

Anything else that looked wrong or confusing:
```
