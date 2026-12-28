---
title: "2.x Settings backup: the game's user folder, kept and restorable"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
---

# 2.x Settings backup: the game's user folder, kept and restorable

A built-in plugin, `tools.starorg.settingsbackup`, that keeps copies of what a player sets up in
the game and loses easily: graphics and game settings, keybinds, exported control mappings,
characters and `USER.cfg`, per channel. It copies them when the game starts and when it exits,
keeps the copies on this PC (and, if asked, in a folder of the player's choice), and puts any
copy back in one click. Planned for 2.1, merged into 2.2. Windows and Linux alike.

It is the app version of the owner's Linux hook `sc-backup.sh` (sc-setup), which mirrored the
same folders into a private git repository at every launch and exit. That hook needs git, a
GitHub login and a shell; this plugin needs none of them.

Built on 2026-12-25, off by default; the owner's checks on a real install are open. What was built,
and what the open questions became, is in section 12.

## 1. Why

- A game patch, a channel wipe, a reinstall or a verify that resets `user/` takes keybinds and
  settings with it. Players find out at the next launch.
- A bad session can save broken binds (the 2026-12-05 incident: a stick renumbered inside Wine,
  and the game saved every bind on the wrong slot). Without a copy from before, the binds are
  rebuilt by hand. Joystick slots (`tools.starorg.joysticks`) finds that case. This plugin
  keeps the copy that undoes it.
- PTU starts from a copy of LIVE's settings or from nothing. Taking LIVE's into PTU is a
  restore across channels.

## 2. Non-goals

- No upload. Nothing leaves the PC except into a folder the player picks (which may be synced
  by OneDrive, Dropbox or Syncthing; that sync is theirs, not ours). No git, no GitHub, no
  account of ours.
- Never the launcher's login state. `accounts/`, the RSI Launcher's store files and anything
  under `%APPDATA%\rsilauncher` are out, whatever the player picks.
- Not the game text. `global.ini` and its backups are the Backups screen's (spec 7.6). This
  plugin shares that screen's look and nothing else.
- Not recordings or captures: `combatrecordings/` and `autoperfcaptures/` are left out (large,
  and not settings).
- No merging of two copies. A restore puts back a whole copy, or chosen files of one.

## 3. What is copied

Per channel folder (LIVE, PTU, HOTFIX, EPTU, TECH-PREVIEW, whatever the install has):

| Path, under the channel | What it is |
|---|---|
| `user/client/0/Profiles/` | game settings and the saved keybinds (`actionmaps.xml`) |
| `user/client/0/controls/mappings/` | control mappings exported from the game |
| `user/client/0/customcharacters/` | saved character looks |
| `user/client/0/PowerPresets/` | ship power presets |
| `user/client/0/game.cfg` | the client's own cfg |
| `user/client/0/frontend/`, `spawnscreen/` | small UI state |
| `USER.cfg` | the player's console variables, next to `Data.p4k` |

- Everything else under `user/` is copied too, except the left-out folders in section 2. A
  new folder the game adds later is kept without a release of ours.
- Size: the owner's whole `user/` is 424 KB. A copy is small, so a copy is whole: no
  deduplication store, no diffs. A file over 16 MB is skipped with an Activity line (none is
  expected; it guards against a crash dump landing there).
- Channels that share one `user/` (a symlink or junction, as the owner's Linux setup does) are
  copied once, under the name `shared`, as `sc-backup.sh` did. Found by resolving the real
  path.
- Links are followed for reading, never written through on restore (section 6).

## 4. When

| Moment | How it is known | Default |
|---|---|---|
| The game starts | `game.running` turns true (signal from Live telemetry) | on |
| The game exits | `game.running` turns false | on |
| The app starts and the newest copy is older than 24 h | at plugin start | on |
| "Back up now" | a button on the plugin's page and on the Backups screen | always there |
| Before every restore | the restore itself (section 6) | always, not a switch |

- Start and exit need Live telemetry. The plugin `requires` nothing: without telemetry it
  still works at app start and by the button, and its page says that turning Live telemetry
  on adds the start and exit copies.
- A copy at game start is taken before the game has read the files, as far as we can tell:
  `game.running` turns true when the process appears, and the game reads `user/` a few
  seconds later. If a copy races a game write, the file is read again once; a file still
  changing is kept as it was read, and the copy is marked "taken while the game wrote".
- A copy whose files are all identical to the newest copy of that channel is not kept: the
  newest copy's time is moved forward instead. So an exit right after a start with nothing
  changed adds nothing.
- At most one copy runs at a time; a second request while one runs is merged into it.
- A copy run gives an install its id in `config.toml` only when one of the channels it was
  asked for has a file to copy: a background copy never registers a game the player did not
  set up.

## 5. Where, and how long

- Copies live in the app's data folder, `backups/settings/<channel>/<UTC time>-<reason>/`,
  each with a `copy.json`: channel, reason (start, exit, app, manual, before-restore), app
  version, game build when known, file list with size and SHA-256.
- Kept: the newest 20 copies per channel, plus the newest of each of the last 14 days, plus
  every "before-restore" copy of the last 30 days. Older ones are deleted after a new copy is
  written, never before.
- Option "Also copy to a folder" (off by default): every new copy is written there as well,
  under `<folder>/<PC name>/<channel>/...`, the same layout. The folder is picked once with the
  system folder dialog. A folder that is missing or not writable skips that write with one
  Activity line per session, never an error dialog. The same keep rules apply there; files
  there that this plugin did not write are never deleted.

## 6. Restore

- From the Backups screen's new "Game settings" view (section 8): pick a copy, then "Put this
  copy back" (all files) or tick single files first (for example only `actionmaps.xml`).
- Refused while the game runs (`game.running`, and a process check when telemetry is off):
  the game rewrites `user/` at exit and would undo the restore.
- Before writing, a "before-restore" copy of the current files is taken. If it fails, nothing
  is written.
- A restored `USER.cfg` is never edited afterwards, also not to put the app's
  `g_language = english` line back: that line belongs to apply (its ledger and lock). When the
  channel is set up and the restored file lacks the line, the result's `note` and an Activity
  warning say the enhanced text loads only after the next apply.
- Each file is written to a temporary name beside the target, then renamed over it. A file
  that is a link (a shared `user/`) is written to the link's target, after checking that the
  target is inside the install or the channel's own `user/` folder (followed when it is a link,
  shared or not, for example to another drive): a link pointing elsewhere, also one inside that
  `user/` folder, is refused.
- Files in the channel that the copy does not have are left alone (a restore does not delete).
- Across channels: "Put into another channel" copies a LIVE copy into PTU, for example. Same
  steps, same before-restore copy of the target channel.
- After a restore, an Activity line names the copy, the files and the before-restore copy, and
  the toast has "Undo" (put the before-restore copy back).

## 7. The plugin

```toml
[plugin]
id = "tools.starorg.settingsbackup"
name = "Settings backup"
description = "Keeps copies of your game settings, keybinds and characters, and puts them back."
version = "1.0.0"
api = "1"
kind = ["sink"]

[capabilities]
signals = ["game.running", "game.channel"]   # when a copy is due (section 12)
trusted = [
  "install",        # finds the channels and reads their user/ and USER.cfg
  "user-folder",    # NEW: writes the game's user/ and USER.cfg, on restore only
  "app-data",       # the copies
  "pick-folder",    # NEW: the "Also copy to a folder" target, picked by the player
]

[settings]
at_game_start = true
at_game_exit = true
at_app_start = true
copy_to_folder = false
```

- Options (the per-plugin extra switches, v2-plugin-host.md section 9a on
  `feat/v21-plugin-options`, also 2.1): the four booleans above. The
  folder path itself is plugin storage, not an option.
- New capability `user-folder`: "writes the game's `user/` folder and `USER.cfg` of a channel".
  Built-ins only, like every `trusted` name. Added to v2-plugin-host.md's table and to the
  threat model (it can change a player's binds: the before-restore copy and the confirm are
  the guard).
- New capability `pick-folder`: "writes into one folder the player picked with the system
  dialog". The path never comes from the plugin.
- Starts off for new installs. Turning it on takes a first copy at once, so the player sees one
  in the list right away.
- Signals out: none in 2.1. (A `backup.last` time for a deck tile is an idea, not planned.)

## 8. UI

- Settings > plugin page "Settings backup": the switch, the options, "Back up now", the folder
  picker when "Also copy to a folder" is on, the newest copy per channel with its time, and
  the space used.
- Backups screen: a second view next to the game text timeline, "Game settings", per channel:
  the copies newest first, each with its reason, time, game build and the files that changed
  since the copy before (names only). Actions: "Put this copy back", "Choose files…", "Put into
  another channel…", "Open folder", "Delete" (two clicks, as on the timeline).
- PluginOff when the plugin is off: "Settings backup is off, turn it on in Settings".
- Joystick slots: section 8a.

## 8a. With Joystick slots

Joystick slots (`tools.starorg.joysticks`) finds binds on the wrong stick. It never writes to
the game folder, and this does not change that: it only links to a restore here, which keeps
its own confirm.

- **The moment decides the fix, never both.** With the game running, Joystick slots offers its
  console swap line, and no restore (a restore must wait for the game to close, and the game
  writes `actionmaps.xml` at exit, over ours). With the game closed, it offers the restore,
  and no swap line (the swap works only in a running game).
- **Only a good copy.** A copy taken before that game start may already hold the wrong order.
  The restore is offered only when the stick order recorded in the copy's `actionmaps.xml`
  equals the order the player saved as good in Joystick slots. Otherwise the message says no
  good copy exists, and offers nothing here.
- **What is lost, said first.** The restore puts back the whole `actionmaps.xml`, so binds
  changed since that copy are lost. The confirm says so, with the copy's time, and the
  before-restore copy of the current file is taken as for every restore (section 6).
- **The cause, not only the undo.** If the sticks were renumbered at this start, they may be
  again at the next. The message names the cause Joystick slots found (for example the
  device order changing, or devices duplicated under Wine) next to the restore, so the player
  fixes that too.

## 8b. Privacy

- Stick names and product ids stay in the app's window, as Joystick slots keeps them: they
  never go to the log file, diagnostics, the bridge, LAN, the relay or MCP. Backup lists,
  Activity lines and errors follow the same rule: they name files and times, not devices.
- The copies themselves hold `actionmaps.xml`, which names the player's devices. So "Also
  copy to a folder" copies that out of the app: the switch's text says so ("Copies your
  settings, keybinds and the names of your controllers into this folder; a synced folder
  takes them to that service").

## 9. Windows and Linux

- Paths come from the channel discovery the app already has (`install` capability): the same
  code on both. Under Wine, the channel folder is inside the prefix's `drive_c`.
- Links: Windows junctions and symlinks, Linux symlinks; both resolved for reading and checked
  on restore (section 6).
- File locking: on Windows, a file the game holds open fails to read. Such files are retried
  once after one shared wait of 2 s per copy run (not 2 s each: the one lock for all copies and
  restores is held meanwhile), then skipped with an Activity line; the copy is kept and marked
  incomplete.
- The process check without telemetry is the one `apply` already uses:
  `starorg_core::running::game_running(prefix, channel, channel_dir)`, on both systems.

## 10. Tests

- Copy: synthetic channel trees (Zz names, no game files) with nested folders, a left-out
  folder, a file over the size cap, a shared `user/` link across two channels; the copy has
  exactly the expected files and hashes.
- An unchanged copy only moves the newest copy's time.
- Keep rules over 60 synthetic days of copies; before-restore copies survive 30 days.
- Restore: refused while a fake game runs; writes a before-restore copy first and nothing when
  that fails; writes through a link inside the install and into a channel's `user/` linked to
  another drive, and refuses a link that points anywhere else;
  never deletes extra files; Undo puts the previous files back byte for byte.
- Across channels: a LIVE copy into PTU leaves LIVE untouched.
- Folder target: missing folder (one Activity line, no error), a folder with foreign files (kept).
- Never copied: `accounts/`, launcher files, recordings, captures, even when present in the
  synthetic tree.
- UI: mock backend list and restore flow; the Joystick slots offer appears only with a copy
  from before the start.

## 11. Open (answered in section 12)

1. Copy at game start: does the game read `user/` before our copy finishes on a slow disk?
   Measure on both systems before relying on "taken before the game read it".
2. Should "Also copy to a folder" also take a copy out of band (a ZIP export for sharing a
   setup with a friend)? Leaning no for 2.1: keybind sharing is Bindscape's job.
3. `kind = ["sink"]` fits poorly (the same question as Developer tools in v2-plugin-host.md).
4. Comparing stick order between a copy and the saved good order needs Joystick slots' order
   reader as a shared function (it lives in the app's `joysticks` module today); both plugins
   then call it, neither reads the other's storage.
5. Whether the Linux hook `sc-backup.sh` should be retired once this ships (the owner's
   machine), or keep its git mirror as an extra.

## 12. Built

Code: the rules in `app/src-tauri/src/settings_backup/` (files, store, restore; no app state), the
commands in `contract/settings_backup.rs` and `real/settings_backup.rs`, the plugin in
`plugins/settingsbackup/`, the words in `app/src/lib/settingsBackup.ts`. The switch is
`[experimental] settings_backup` in `config.toml`.

Section 11's questions, each with its proposed answer (the owner may change them):

1. **The race at game start.** Not measured: nobody has timed the game's own read. So nothing in the
   app says that a start copy is from before the game read its files, a file that changes while it is
   read is marked, and Joystick slots never trusts a start copy because of when it was taken: it
   compares the order in it.
2. **No ZIP export.**
3. **`kind = ["sink"]`** stays.
4. **The order reader** is `joysticks::order::good_copy`, over the parser Joystick slots already had.
   The backend asks it with the saved order Joystick slots' own reader returns. It also asks that the
   binds are in their saved slots: a copy with the right sticks and swapped binds is no good copy.
5. **The Linux hook `sc-backup.sh`** is the owner's; the app does not touch it.

Where the build is more exact than the sections above, or differs:

- **Folders.** `backups/settings/<install>/<channel>/<UTC time>-<reason>/`: the install is in the
  path, because two installs can both have a LIVE. The player's folder is `<folder>/<PC name>/` and
  then the same.
- **A shared `user/`** is copied as `shared`; each channel's own `USER.cfg` is still copied under its
  channel, since it is not shared. A before-restore copy holds the channel's whole view, so one Undo
  brings all of it back, and it is kept even when it equals the newest copy.
- **The exit copy waits for the process.** `game.running` follows the telemetry stream, which can
  end while the game runs. After a start the plugin looks for the process every 10 seconds and copies
  when it is gone, but only once the scan has seen the game running since that start: a scan that
  never matches it is "unknown", not "closed", so no exit copy then (otherwise one would come
  10 seconds after the start, labelled as the exit copy, and none at the real exit). For the same reason start and exit copies happen only while something keeps Live
  telemetry streaming; the plugin does not hold the stream open itself.
- **`experimental = true`** until the owner's checks are done, as for the other new built-ins.
- **`signals`** is in the manifest (section 7 left it out): the host gives a plugin no signal
  that it does not name.
- **The restore** also needs the stamp of the comparison the player saw: files that changed since are
  not overwritten unseen. A write that fails half way puts the files written before it back.
- **The folder path** is in `backups/settings/folder.json`, not in the host's plugin storage, which
  built-ins do not use. The game's folders and every folder of the app (data, config, cache, which is pruned
  without asking, and the asset cache) are refused as the picked folder, also any folder inside them.
- **Deleting** a copy, by hand or by the keep rules, removes only the files its `copy.json` lists.
- **A second request** while a copy runs waits for it, and then finds nothing new to keep.
- **Names in Activity**: counts, and only the game's fixed file names, because a report holds these
  lines and a character's file name is a name the player chose.
- **Undo** opens the same dialog on the copy from before: it overwrites files too, so it asks too.

- **In 2.2's navigation** Backups sits under **Game text** in the sidebar (the redesign moved it
  there from App); its page has the two views, game text and **Game settings**, as built here. The
  Settings backup page is under Settings > Add-ons > Plugins, as for the other plugins.

Not checked in the game or on Windows by whoever built this: the copy at start and exit in a real
session, the game taking the restored files, and a file the game holds open on Windows.
