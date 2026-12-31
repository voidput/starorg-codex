---
title: Privacy policy
tags: [docs]
updated: 2026-12-30
---

# Privacy policy

*StarOrg Codex, desktop app and command-line tool. Applies to every build: Microsoft Store,
GitHub release downloads and builds from source.*

**Short version: StarOrg Codex collects nothing about you. It has no telemetry, no analytics,
no crash upload and no account of its own.**

## What the app does with data on your computer

- It reads your Star Citizen install (game files, `USER.cfg`) and, to find the install, the RSI
  Launcher's log files. On Linux it also reads the LUG Helper configuration.
- It writes the game's text file (`Data\Localization\english\global.ini`), one line in
  `USER.cfg`, and its own settings, backups and cache in your user folders
  (`%APPDATA%\StarOrg Tools\Codex\` and `%LOCALAPPDATA%\StarOrg Tools\Codex\` on Windows,
  `~/.config`, `~/.local/share` and `~/.cache` under `starorg-codex` on Linux).
- Setup turns nothing on by itself: a part is set up only when it is ticked, listed on the Review
  step, and you press **Set up**. Starting with the PC is one entry in your user's own startup list.
- None of this leaves your computer. Removing the app's folders and using **Remove** in the app
  deletes everything it made. Settings > Storage and help lists what is kept where and how much: the
  extracted game data cache, WHERE TO GET datasets, UEX market data, asset exports, temporary
  extraction folders, live telemetry schemas, recordings, session history, mission history and the trade log
  (experimental, below) and `global.ini` backups
  (gzip-compressed; 5 per channel plus the newest of each of the last 3 game builds). The cache folder is capped (1 GB by default).
- "Added in" on the Blueprints page: each time the app reads a game build's data it notes, in
  `first-seen-local.json` in its data folder, the builds it read (build number, game version
  and channel name such as LIVE or PTU) and the oldest of them in which this install saw each
  blueprint and contract id (the builds of its first run count only as "that build or
  earlier"). It holds game record ids, build numbers and channel names, nothing about you or
  your characters, and is never sent anywhere. Delete it to start over.
- "What changed this patch" on Home: each time the app reads a game build's data it keeps a
  summary of every ship and blueprint of that build (names, stats, stock loadout by item, craft
  time, recipe and the titles of the missions that award each blueprint, with their odds) in
  `patch-news/<install>-<CHANNEL>.json.gz` in its data folder: at most three builds per
  channel and 4 MB. It holds game data only. Which ships and blueprints are yours is matched
  when Home asks (from your fleet and blueprint files) and is not written to it. It is never
  sent anywhere. Delete the folder to start over. "Hide until the next build" is kept in the
  app window's own storage.
- Cockpit layouts: the panels, looks and layouts you make are kept in `cockpit-layouts.json`
  beside `app.json` in the app's config folder. They hold panel positions, the live values each
  panel shows (by name), game action names and colours; nothing about you, and never your wallet
  balance, handle, ship name, shard or location. They are never sent anywhere.
- Refinery orders: the orders you type in on the Mining page (station, ores, note, times) and
  which Game.log notices were counted for them are kept in `refinery-orders.json` in the same
  folder. The app never sends them anywhere. With the telemetry bridge on, programs on this PC can read each
  order's station, due time and status, never its ores or note ([below](#telemetry-bridge-off-by-default)).
- Folders from before version 0.3 (named `starorg-strings`, `StarOrg Tools\Strings` or
  `tools.starorg.strings`): the app and the command-line tool only check whether they are there,
  and never read, move or delete them. The app says once in Activity where they are and notes
  their paths in `old-folders-told.txt` in its data folder, so it does not say it again. It is
  never sent anywhere.
- Timers: the hangar correction, the countdowns you started (with the names of your own), when
  you saw the vault door open and the timers' alert switches are kept in `timers.json` in the
  same folder. The timers are worked out from this computer's clock: they make no network
  request and are never sent anywhere. With the telemetry bridge on, programs on this PC can read
  them ([below](#telemetry-bridge-off-by-default)).
- Diagnostics exports are files you save and share yourself. They replace your user name and home
  folder with placeholders.
- The app link (`starorg-codex://`): `starorg-codex://open/<screen>?q=<search>` opens a screen
  with its search filled in and does nothing else
  ([user guide](user-guide.md#links-that-open-a-screen)); Activity notes the screen, never the
  search. A ship list link (`starorg-codex://fleet/import?ships=...`, from RSI+ or any website) only fills
  the paste box of the Ships screen's import ([user guide](user-guide.md#a-ship-list-from-a-link)): the
  list stays in this computer's memory only, until you close the dialog (or, if you edited it, the app)
  or 10 minutes pass while it waits. It is not sent anywhere, and Activity notes the number of
  entries, never a ship. The relay's join link (`starorg-codex://relay/join`) does nothing in this version but add a line to Activity
  ([below](#telemetry-relay-off-by-default)). A plugin link (`starorg-codex://plugin/...`, for a
  sandboxed plugin, which no released version has) brings the app forward and asks you before
  the plugin gets its values. Whoever sent the link learns nothing: the app does the same whether or
  not you have such a plugin. Activity notes the plugin and the name of the link, never a value; the
  diagnostics report says only that there was a link.
  The links you always allow are in `plugins/links.json` in the app's data folder. Three links from a program on
  this PC, such as the OBS plugin (`overlay/sample`, `overlay/sample-off`, `overlay/test-alert`),
  press the stream overlay's **Sample data** and **Test alert** and nothing else, only while the
  overlay is on ([stream overlay](telemetry-overlay.md#links-from-another-program)). The
  installers register the link; an AppImage, portable or self-built copy registers it when it
  starts, unless an installed copy handles it already: on
  Linux the file `~/.local/share/applications/starorg-codex-app-handler.desktop` and one line in
  `~/.config/mimeapps.list`, on Windows the key `HKEY_CURRENT_USER\Software\Classes\starorg-codex`.
  Removing the app's folders does not remove these; delete them by hand
  ([Linux](linux.md#the-app-link-starorg-codex)). The link itself sends nothing.
- Developer tools (Developer mode before 2.1; Settings > Add-ons > Plugins > Developer tools, off by default) only reads: `Data.p4k` (read only, as
  for extraction) and the JSON folders you pick. Record and type exports go only to a file you
  choose in a save dialog. It makes no network request; the folder list is kept in `app.json`.
  Its Files browser, Sounds and Export model read `Data.p4k` the same way, only when you open
  them; extracted files, sounds and models go only to a folder or file you pick, never into the
  game folder. Decoded sounds, exported models and texture previews are kept in an asset cache
  (`<cache>/assets`, or a `StarOrg Codex asset cache` subfolder of a folder you choose in
  Settings > Advanced; 1 GB at most; only its own files are ever removed) that
  "Clear" empties. These are Cloud Imperium's assets: for your own use, not to redistribute.
- The memory limit of the Developer tools and MCP workers (Settings > Add-ons > Plugins > Developer tools > Memory limit,
  `[dev] memory_limit_gb` in `config.toml`) reads this computer's total and free RAM locally
  (`/proc/meminfo` on Linux, the system's memory status on Windows) to show it next to the slider
  and in the warning before Developer tools, its model exports or the MCP server are turned on. It is not sent anywhere.

## Network

With the default settings the app's own code makes two kinds of network request: **prebuilt game
data** (Settings > Game, on by default, first row below), and only while it reads game data,
and **patch repositories** (Settings > Online and privacy, on by default, second row). Turn both off and
the app's own code makes **no network request**. Each other item below is off until you turn it
on in Settings > Online and privacy (the setup wizard's Preferences step names the patch repositories
switch and asks about Check for updates and Connect StarOrg Tools, with both off unless you
switch them on). **LAN view** and the **Stream overlay (OBS)** send nothing to the internet;
each is off until you turn it on, and then listens for connections (LAN view on your private
network, port 8766; the overlay on this PC only, port 8768), as the table says:

| Setting | What is sent, to whom |
|---|---|
| Download prebuilt game data from voidput/sc-gamedata-dumps when it matches your game build (Settings > Game, **on** by default) | Only when the app reads game data it has not cached yet (**Read game data**, or a screen that needs a dataset), or, once per app start and in the background, game data it downloaded from there before (one request for the build's tag, `git/ref/tags/<build>`, to see whether that build was published again; only when it was do the requests below follow): `api.github.com` is asked whether the public repo `voidput/sc-gamedata-dumps` has a release for the exact game build you have installed (the request names the game build number, e.g. `4.10.201.48085`, and nothing else about you), then for that tag's commit, its revision tag (e.g. `4.10.201.48085-r3`) and file list, and `raw.githubusercontent.com` for the data files the app can use. These are public files; the requests send only the app name and version as the user agent: no account, token, install id, file path or anything about you or your game. The repository is first checked by its GitHub id (a renamed repository, or another one under its name, is refused) and no redirect is followed. Each file is checked by checksum and shape before it is used; no match, a failed check or no network and the data is read from `Data.p4k` on this computer as before. The game text (`global.ini`) is always read from `Data.p4k`. The same switch also covers one more file, for "Added in" on the Blueprints page: `first-seen.json` (which game version added each blueprint and contract), asked of `raw.githubusercontent.com` from the same repository's `main` branch after the same id check, when the Blueprints page opens and the last try is more than a day old (an hour after a failed try; at once only if the stored copy was deleted), in the background; while it runs the page asks the app (not the network) again every few seconds so the new copy shows. That request names only the repository and the file, with the same user agent: nothing about you, your game build or your blueprints. The file is checked (its schema, size and shape) and the last good copy is kept for offline use. Turn the switch off (stored as `[data] prebuilt_dumps = false` in `config.toml`) to never make these requests; datasets downloaded before are then read from `Data.p4k` again, and "Added in" uses only the app's own record (above). The command-line tool and the MCP server never make these requests. The app shows a one-time notice about this after the first Read game data. |
| Download text fixes from patch repositories (Settings > Online and privacy, **on** by default) | Text fixes from GitHub repositories of patch files. Per repository and check: `api.github.com` is asked for the repository's public record (its id and name) and its newest commit; only when that commit is new, for two folder listings (the root and `patches/`), and `raw.githubusercontent.com` for the patch files (`patch-repo.toml` and `patches/*.patch.toml`, nothing else in the repository). When: at app start (in the background; not on the first run, where the setup wizard names the switch), when you open Patches, on **Check now**, on **Fetch** in the Add repository dialog or **Review** of a repository added from the command line, and when you switch a repository on; the automatic checks at most every 6 hours per repository (30 minutes after a failed one); none at all, Check now included, while GitHub's request limit is used up. The requests name only the repository (and, for files, the commit and the file's path) and send only the app name and version as the user agent: no token, no account, no install id and nothing about you or your game. A **private** repository you added with an access token (2.3) is the exception: its requests carry that token, to `api.github.com` only (its files come from the API, not `raw.githubusercontent.com`), so GitHub knows which account's token read it. The token is kept in your system's keyring (or a private file in the app's settings folder when there is none), never in `config.toml`, the log or a diagnostics report. The host is always GitHub, also for a repository you add. Until you add one, the official repository (`voidput/starorg-codex-patches`) is the only one asked; the app shows a one-time notice before its first check after an update. Downloaded files are checked by hash and size and kept in `<data>/patch-repos/`; they hold text only (no code, no game data edits). No redirect is followed. Turn the switch off (stored as `[patch_repos] download = false` in `config.toml`) to never make these requests; patches already downloaded keep applying. A repository's own switch (Patches screen) stops requests for that one only. The command-line tool and the MCP server never make these requests. |
| Check for updates (direct download) | One request to `api.github.com` for the list of releases, at most once a day plus when you press Check now. It sends only the app name and version as its user agent: no account, token or install id. Installing an update downloads the release files from `github.com`. |
| Check for updates (Microsoft Store version) | Never contacts GitHub. The app asks Windows whether the Microsoft Store has an update waiting for it (Windows' Store API for packaged apps), at most once a day, once more right after the app was updated, and when you press Check now. What Windows and the Store send for that question is up to them, under Microsoft's privacy statement; the app adds nothing of its own (no account, token, install id or game data). The answer is only "an update is waiting", "none" or "could not tell"; the app downloads and installs nothing, and **Open Microsoft Store** opens the Store app's Downloads and updates page. Off: nothing is asked. |
| Connect StarOrg Tools | Nothing until you sign in, and then only to the environment chosen in Settings > Online and privacy > StarOrg Tools: `starorg.tools` (Production, the default) or `dev.starorg.tools` (Dev, the test server). Details below. |
| Download UEX market prices | Nothing until you press **Fetch now** (Settings > Online and privacy, or Enhancements > Where to get > Shops and sell prices). Then three requests to `api.uexcorp.space` (`terminals`, `items_prices_all`, `commodities_prices_all`: where items are sold and what commodity kiosks pay, player-reported), written to the UEX folder in the app's cache. They send the app name and version as the user agent and, only if you saved one, your UEX token (`Authorization: Bearer`); nothing else: no install id, no game data, no character. The token is kept in the system keyring (or, when there is none, a file only your user can read in the app's config folder), never in settings, logs or diagnostics, never shown again, and sent only to `api.uexcorp.space` (no redirect is followed). **Remove** deletes it. If the keyring refuses the delete (for example, it is locked and you dismiss the unlock prompt), the app forgets the token all the same and never sends it again, and says plainly where it is still kept (the keyring, the token file, or both); the card then shows it as no longer saved. |
| Dumper's Repo plugin (Settings > Add-ons > Plugins, off by default; "Upload blueprints to Dumper's Repo" in 2.1) | Nothing while the plugin is off, and nothing until you save your own Dumper's Repo sync key (made on the site under Dumper Apps > StarOrg Codex, and revoked there) and press **Sync now** or turn on **Send new blueprints automatically**. Then requests to `dcyugmcvlmhlfmillzma.supabase.co`, the server of dumpers-repo.com (a community site not run by StarOrg Codex): your sync key, the app name and version, one request for the blueprints your account already has, and the missing blueprints by record key or display name: one request each, or one list when there are more than three. Never a character id, account id or handle. The site keeps what you upload under your account there. |
| Share live telemetry with a relay (2.0 to 2.2 only; **not in this version**, 2.3 contacts no relay) | In 2.0 to 2.2, nothing until you start sharing: you type a relay address (empty by default, no suggested host), set a room and its password or accept an invite link, sign in to that relay and switch on at least one data group (every one is off), and only while Live telemetry streams your game. Then one WebSocket connection to the address you typed (`wss://` only; `ws://` only to this computer) carrying the fields of the groups you switched on, at most about once a second. Signing in is separate: **Sign in** opens that relay's login page in your browser and the app then makes one HTTPS request to it to fetch the token; while sharing, one more request about 5 minutes before the token expires renews it (it carries the token, to that relay only). **See my team** (its own switch, off by default) opens the same connection to receive what your teammates share, also while you share nothing: no game data is sent then, but the room sees that you are there. Details [below](#telemetry-relay-off-by-default). |
| Telemetry bridge (Settings > Add-ons > Telemetry bridge, off by default) | Nothing is sent anywhere. It opens a listening socket on `127.0.0.1` only (port 8765 unless you change it), and only while it and Live telemetry are both on. Programs on this PC can then read your live telemetry from it, and press game keys through it only with its own key-press switch on as well (off by default); other computers cannot reach it. Details [below](#telemetry-bridge-off-by-default). |
| LAN view (Settings > LAN view, or COCKPIT > Sharing; off by default) | Nothing is sent to the internet. Only while it and Live telemetry are both on, it opens a listening socket on this PC's private network address (10.x, 172.16-31.x or 192.168.x: found by itself or typed by you; never `0.0.0.0`, loopback or a public address), port 8766 unless you change it, and answers only peers with private addresses. Every device on that network can reach it, but an unpaired one gets only the pairing page; a phone or tablet you paired and accepted on this PC gets your live telemetry, over plain HTTP (not encrypted). Details [below](#lan-view-off-by-default). |
| Stream overlay (OBS) (Overlays & screens > Stream overlay, off by default) | Nothing is sent anywhere. Only while it and Live telemetry are both on, it opens a listening socket on `127.0.0.1` only (port 8768 unless you change it). Programs on this PC, such as OBS, can read the overlay data you switched on; other computers cannot reach it. Details [below](#stream-overlay-obs-off-by-default). |
| Game overlay (Overlays & screens > Game overlay, off by default) | Nothing is sent anywhere, and nothing listens: it is a window of the app on your own screen. Details [below](#game-overlay-off-by-default). |
| Download published LIVE builds for Diff (Developer mode only) | Only for Developer mode's Diff, to compare an old LIVE build with a new one: the Datasets and Diff screens ask `api.github.com` for the release list of `voidput/sc-gamedata-dumps` when they open or the channel changes (kept for 15 minutes), and **Download** on Datasets, or picking a published build that is not downloaded yet in Diff's **A** or **B** list, fetches that one build's tag, file list and data files from `api.github.com` and `raw.githubusercontent.com`, each checked by checksum and read as data only (the repository checked by its GitHub id first, no redirect followed). It sends only the app name and version as its user agent: nothing about you, no token, no install id. Downloaded builds stay in the app's cache until you delete them and work with the switch off. Applying never uses them: it always reads `Data.p4k` on this computer. |

Like any web request, these reveal your IP address to the server (GitHub, StarOrg Tools, UEX
Corp, Dumper's Repo's host). GitHub's privacy statement covers what GitHub logs; UEX Corp's covers `uexcorp.space`.

### StarOrg Tools

Settings > Online and privacy > StarOrg Tools > Environment picks the one host the app talks to: `starorg.tools` or
`dev.starorg.tools`. Switching signs you out of the other: its token is removed here, and revoked
there when "Connect StarOrg Tools" is on and the host answers. Changing the environment with
`starorg-codex sync set` signs the old one out the same way the next time the app opens StarOrg
Tools.

- **Sign-in.** Your browser opens StarOrg Tools' sign-in page, which signs you in with Discord
  there. The app only listens on `127.0.0.1` for the browser's return and then sends the one-time
  code with a check value (PKCE) to that host. A return this sign-in did not start gets an error
  page and is ignored; the app keeps waiting for its own until **Cancel** or the time runs out. It gets back a token (90 days, valid only for the
  routes below), your Discord user name and the orgs you belong to. The token is kept in the
  system keyring (Windows Credential Manager, the Secret Service on Linux), or, when there is
  none, in a file only your user can read in the app's config folder; never in its settings, logs
  or diagnostics. **Sign out** deletes it here, and revokes it on the server only while "Connect
  StarOrg Tools" is on and the host answers. Signed out with the switch off or offline, the token
  stays valid on the server until it expires; the app log says which happened. To end it there,
  sign out again with the switch on, or use "Sign out everywhere" on StarOrg Tools. Signing in
  again revokes the previous token on the server the same way before the new one replaces it.
  If the keyring refuses the delete (for example, it is locked and you dismiss the unlock
  prompt, or its service does not answer), you are signed out in the app all the same, its
  copy in the fallback file is removed, and the error and the app log say the token is still in
  the keyring. On a system with no keyring service at all the token was only ever in the file,
  and Sign out is done once the file is gone.
- **What to sync** (Settings > Online and privacy > StarOrg Tools), one switch each, also read by the command-line
  tool (`starorg-codex sync status`):

| Switch (default) | What is sent, to the chosen host |
|---|---|
| Import blueprints from Game.log (on) | Nothing: it reads the game's logs on this computer. Off, the app, the command-line tool and the post-exit hook do not read the logs at all. |
| Push owned blueprints (off) | The ids of the blueprints owned by the characters you tick, and when each was received when Game.log or StarOrg Tools says so (`POST …/me/blueprints`). First, the public blueprint list is downloaded without your token. Never character names, ids or log text; never removals. Names StarOrg Tools has no single blueprint for are not sent. |
| Pull owned blueprints (off) | Only the request with your token (`GET …/me/blueprints`); the list is added to one character here. |
| Pull fleet/hangar (off) | Only the request with your token (`GET /api/fleet/hangar`); ship names, counts and your ship names go into Ships. |
| Sync automatically after game exit (off) | Runs the switches above when the game closes, instead of only when you press Sync now. |

Owned-blueprint sync covers LIVE's list only: it runs on LIVE and on HOTFIX (which shares
LIVE's list; the request is the same and names no channel), never on PTU, EPTU or Tech
Preview, where nothing is sent or received, by hand or after the game closes.

The owned list belongs to your account, so there is no org to pick: the blueprint routes are
`…/crafting/me/blueprints`. Only a server older than 2.3.0 lacks them; there the app uses the
org route (`…/guilds/{id}/my-blueprints`, which carries the Discord id of one of your orgs with
blueprint tracking). The account and org names from sign-in are kept in `app.json`.

The Microsoft Store version never checks GitHub: the Store installs its updates. With Check for
updates on (Settings > Online and privacy, off by default; the same switch as the direct
download), it asks the Microsoft Store, through Windows, whether an update is waiting: what is
sent is up to Windows and the Store, and the app adds nothing. Turn the switch off and nothing is
asked.

**Support, Buy me a coffee and Patreon** (footer and Footer > About) open `discord.gg`,
`buymeacoffee.com` or `patreon.com` in your browser, only when you click them. The app itself
sends nothing: your browser loads the page, under that site's privacy terms. The **uexcorp.space**
link next to the UEX token (Settings > Online and privacy) works the same way.

**Open in Lab** (Ships, Mining, and an item on Blueprints, Shops, Loot and the Explorer) and **Open on map** (an open contract, in Missions and on a cockpit)
open a page of `lab.starorg.tools` in your browser, only when you click. The address names the page, LIVE
or PTU, and the ship, the ore, the item, or the star system and place; nothing about you or your fleet is in it, nor
the contract's title or text. The place is where the contract sends you, not where you are.

Apart from these addresses, a sign-in you start and pages this document names, the app opens
nothing in your browser.

## Plugins

Settings > Add-ons > **Plugins** lists Live telemetry, the telemetry bridge, the local
MCP server, Virpil LEDs, Joystick slots, Settings backup, Navigation and Trade log as plugins ([details](user-guide.md#plugins)). In every released build all plugins are
built into the app: none is downloaded, and nothing in the list can add one.

- **The switch is the permission.** While a built-in plugin's switch is on, it may do what its
  row's Details list; with the switch off it may do none of it. Nothing extra is asked or
  stored, and the switches are the ones in `config.toml` they always were. For code that is
  part of the app these words are a description of what it touches, not a sandbox.
- What the Details words mean: *reads the game install folder* (channel folders and build
  ids; for Joystick slots the game's saved controls; for Settings backup the game's `user` folder); *adds and removes its own lines in a channel's USER.cfg*; *writes the
  game's user folder and USER.cfg of a channel, only when you put a copy back*; *writes into the one
  folder you pick*; *reads Game.log and the
  logbackups folder*; *reads the game's data layout from StarCitizen.exe*; *connects to the
  game's own service on this PC*; *reads and writes the app's own data folders*; *asks the
  app's game data*; *opens a server on this PC only (127.0.0.1)*; *asks for key presses through
  the app* (only with "Allow game actions" on); *reads Live telemetry's sessions, missions and
  settings*; *fills* or *reads* a group of signals; *reads the 1.x bridge frame* (wallet and
  own handle removed).
- **Private plugins** (in no released build; only in one built with the feature `sandbox`, and off
  in the Microsoft Store version) are files you sign yourself, for a key you added on this PC.
  StarOrg does not see them, and nothing about them or your keys is sent to StarOrg or to anybody
  else. Such a plugin runs in a sandbox: it has no way to your files or your network but what you
  allowed in its review. At most that is the game's log with your handle and other players' names
  in it (never the complete log), two named internet hosts, a sign-in you start at one of them, and
  saved data on this PC. **A plugin that has both can send what it reads to those hosts**; the
  review says so, and the app does not check what it sends, only how much (16 MB a day). Your keys
  and what they signed are in `plugins/private.toml` in the app's data folder, guarded by an entry
  in your system's password store, where a plugin's sign-in is kept too. Remove a key or uninstall
  the plugin and its sign-in is deleted; whether its saved data stays is asked. If the password store
  does not delete it, the app says so, does not give it to the plugin again, and tries once more
  when the plugin starts. A private plugin may also bring themes, widgets, screens and overlay
  templates, and live values for its widgets. The values are shown in this app's own windows on this
  PC only: they are not on the stream overlay, the game overlay, a paired phone or tablet, the
  telemetry bridge or the relay, not in the MCP server's answers, and not in the diagnostics report. (What
  you capture of the app's own window is yours to watch.) A design you share may name such a value
  by a code made from the plugin's id; it holds no value and not the id itself.
- **Show activity** keeps the last 500 things plugins did in this run (started, stopped, a
  permission granted or refused, a key press) as plugin ids, names of permissions and counts:
  never a value from the game, a frame, a token or a path. It is held in memory only and gone
  when the app closes. The diagnostics report adds each plugin's state and these counts, with
  no error or reason text.

## Navigation (experimental, off by default)

Places and planet data come with the app; Navigation downloads and sends nothing. It knows where you are
only from a `/showlocation` line: the one you paste, or, with the option below on, the one the game puts
on the clipboard.

- **Clipboard** (option **Read /showlocation from the clipboard**, off by default). The app looks at the
  clipboard only while the option and Navigation are on and the game runs. Any text that is not that one
  line is dropped at once: not kept, logged or sent. What was on the clipboard before is ignored. On
  Wayland and Windows, what a password manager marks as secret is not read at all; the X11 tools do
  not pass that mark on.
- **Your position and destination** stay in memory. The position goes when you jump, respawn, change
  server, press **Forget it**, turn Navigation off or close the app. Neither is written to a file, a log,
  Activity, the diagnostics report or a recording.
- **Who sees it:** the Navigation page. Cockpit screens and the display window only with **Show my
  position on this PC's cockpit**; paired phones and tablets only with **Show my position on paired
  devices**; the game overlay (the window over the game, on this PC only) only with **Show my position
  over the game**. All three are off by default. A screen capture of the monitor the game overlay is on
  shows it; a game capture does not. It never goes to a stream overlay or OBS page, the relay, the
  bridge, device lights, another plugin or the MCP server.
- **I am here** saves one thing: by how many degrees a planet or moon was off, in the app's data folder.

A place link (`starorg-codex://nav/go`) opens the page on a place and does
nothing else; Activity does not name the place.

## Joystick slots (experimental, off by default)

**Nothing leaves this PC.** Devices > Joysticks ([user guide](user-guide.md#joysticks-experimental))
reads the names and product ids of your joysticks, the binds per slot and what moves your ship from `Game.log` and
`actionmaps.xml`, only while its plugin is on and the page is used. It writes nothing in the game
folder. When you save an order, the app keeps each slot's stick name, product id and a 32-bit mark
per bind (not the bind itself) in `<data>/channels/<install>/<CHANNEL>/joystick-slots.json`. None of
it goes into the diagnostics report, Activity, the bridge, LAN view, the overlay, the relay or the
MCP server.

## Trade log (experimental, off by default)

**Nothing leaves this PC.** While its plugin is on, the app reads the `Game.log` of one game channel for your
buys and sells at commodity terminals ([user guide](user-guide.md#trade-log-experimental)). While it is off,
nothing is read.

- **What is kept:** one file in the app's data folder, `telemetry/trades/trades.json`, with one row per trade:
  game channel, start of the game session, time, bought or sold, the commodity's record id, amount, aUEC,
  the kind of sale, auto-loading or not, the shop's name, the place when the log names one, and the reason
  if the server refused it. No player name, no player, shop or kiosk id, and no wallet balance. At most
  5000 trades and 2 MB; the oldest go first.
- **Older logs** (`logbackups`) are read only when you press **Read older game logs**. The file notes which
  ones were read, so none is read twice.
- **Who sees it:** the Trade log page in the app's own window. The trades never go to a paired phone or tablet,
  the bridge, the relay, the MCP server, an overlay, Activity, the diagnostics report or the app's log.
- **Clear** on the page deletes the trades of every channel. The file keeps only when you cleared it and which
  older logs were read. A damaged file is kept beside it as `trades.json.bad`, with the trades in it, until you
  press Clear. Turning the plugin off stops the reading and keeps the file. Settings > Storage and
  help counts it.

## Settings backup (off by default)

**Nothing leaves this PC, unless you pick a synced folder.** While the plugin is on, the app reads the
game's `user` folder and `USER.cfg` of every channel and keeps copies in `<data>/backups/settings/`
([user guide](user-guide.md#settings-backup)).

- The copies hold your keybinds file, which names your controllers, and your saved characters. The
  launcher's sign-in (`accounts`, the launcher's own files) is never copied, and neither are
  recordings or captures.
- It writes into the game folder only when you put a copy back and confirm it, never while the game
  runs, and copies the files in place first.
- **Also copy to a folder** is off until you turn it on and pick a folder. Then the same copies,
  with the names of your controllers, go there, under this PC's name; if a service syncs that folder,
  it gets them.
- Activity and the diagnostics report say when a copy was taken or put back, how many files, and
  the game's own fixed file names (such as `actionmaps.xml`): never a character's or a controller's
  name. The copies are not served by the bridge, LAN view, the overlay, the relay or the MCP server.

## Device lights (experimental, off by default)

Devices ([user guide](user-guide.md#devices-experimental)) lights LEDs on your own hardware
from the game. It is off until you turn it on (`[experimental] devices`), and a build without
device support has none of it.

- **Nothing leaves this PC.** Device lights have no network access. The Virpil plugin's
  permissions are its device interface (one report id on Virpil's vendor interface) and a small
  file of its own; it gets no game value, only what a light should show.
- **What is read from a device:** its USB vendor, product and usage page, and its serial number
  when it has one, to tell two devices apart; for Virpil devices also the model codes the device
  reports. Nothing else is read, and no input (buttons, axes) is read at all.
- **Where it is kept:** the bindings in the channel's `profile.toml`, keyed by the device's id,
  which includes the serial number. That file stays on this PC. The Virpil plugin keeps one
  "written to" mark per device in `<data>/plugins/tools.starorg.virpil.kv`, keyed by a hash with no
  serial in it, so a crash never leaves your device's colours changed.
- **Left out of the serial number:** layout files you export, the audit list of Settings >
  Plugins (ids and counts only, never bytes sent) and the diagnostics report (vendor, product and
  usage page, the state, counts, and the driver's counters and last error class).
- **What the app never does:** install a udev rule or run a command for you, write a device's
  stored profile or firmware, or send anything outside an allowlist of reports the host checks
  on every call.

## Local MCP server (experimental, off by default)

Settings > Add-ons > Plugins > Local MCP server, and the command `starorg-codex mcp`, let an AI
assistant on your computer ask read-only questions about your game data ([details](mcp.md)).

- **Let an assistant draft cockpit designs** (off by default, on the same page) also gives the
  assistant your cockpit designs, panels, looks and stream overlays: their names and every text you typed into them,
  and a drawing with made-up values when it asks for one. No live values, no character names,
  no names of your devices or screens. What it hands in waits in the app's data folder
  (`design-drafts/`, 16 at most) until you save or discard it, also while the switch is off. Drafts
  older than 14 days, and the app's answers to them, are deleted when the app starts, when you turn the switch
  off and when a new draft comes in. Your comments on a draft (40 at most) wait in the same folder,
  with the part you pointed at and the assistant's answers, and the assistant reads them when it asks. The
  five rounds before the current one are kept there too. The rounds go when you save or discard the draft,
  the comments with the app's answer about it, after 14 days. Times of day in a drawing are UTC, not your time zone. An assistant
  that runs in the cloud sends what it read to its provider.
- It makes no network request, unless you start the command-line server with `--online`
  (below). The app's server listens on `127.0.0.1` only (other computers cannot reach it) and
  needs a token that is made fresh each time it starts. It is off at every start of the app.
- **`starorg-codex mcp --online`** (standalone mode, only with that flag): the server also asks,
  over HTTPS, `api.github.com` and `raw.githubusercontent.com` for the public game data dumps
  (`voidput/sc-gamedata-dumps`: the list of builds, then the files a question needs),
  `api.uexcorp.space` for UEX market data (the commodity, item or terminal asked about; of marketplace
  listings, what players wrote about themselves is not kept), and
  `starcitizen.tools`, `star-citizen.wiki` and `api.star-citizen.wiki` for wiki searches and
  pages (the words or title asked about). No other host, and no redirect is followed to one. The
  requests carry the app name and version as the user agent and what the question names, nothing
  about you, your game or your blueprints. A UEX token is sent to UEX only when you set
  `UEX_TOKEN` in the server's environment; it is never in an answer or a log line. Answers are
  kept in `<cache>/mcp/online/` (UEX for 10 minutes, lists for 12 hours, wikis for an hour) so a
  question asked again is not asked again.
- Answers can include your owned blueprints and character names. They go only to the local
  client you connected. If that client is an assistant that runs in the cloud, it sends the
  answers to its provider as part of your conversation, under that provider's privacy terms.
- It writes only its cache in the app's cache folder. Shop and commodity prices are used only
  if the UEX files are there: downloaded by the app's **Fetch now** (above), or put there by you. The MCP
  server never downloads them.
- Its switch is also its row under Settings > Add-ons > [Plugins](#plugins); it has no
  dependency, reads no live telemetry and cannot press keys.

## Live telemetry (experimental, off by default)

Settings > Add-ons > Live telemetry reads Star Citizen's own live data (vitals, ship,
fuel, shields) from the game's local service while you play, for 5.0 builds and newer
([details](user-guide.md#live-telemetry)). It is also a row under [Plugins](#plugins), with the
same switch. The app still collects nothing. The screen and its
Settings section say so in one line: "Live data comes from your own game on this PC, through
the game's local telemetry API new in 5.0. Nothing leaves this PC." (Metrics + actions also
sends your button presses to the game, over the same loopback service on this PC.) The Game.log
panels (Events, People, Sessions) each say theirs: "Read from the game's own log file on this
PC. Nothing leaves this PC."

- It talks only to `127.0.0.1` on this computer (any other address is refused) and only while
  the switch is on and the Live telemetry page is open. It makes no network request. The
  one exception is the **Telemetry bridge** (`[bridge]` in `config.toml`, off by default):
  while it and Live telemetry are both on, the stream (and, with Read Game.log events on,
  the Game.log reader) of the channel that carries the telemetry line also runs with the
  screen closed, from the app's start until you turn either switch off or quit. Its frames
  stay in memory like the screen's, and a stream that runs only for the bridge is never
  recorded, even with Record sessions on. What the bridge serves, and to whom, is
  [below](#telemetry-bridge-off-by-default).
- The second exception is **LAN view** (off by default, [below](#lan-view-off-by-default)).
  While Live telemetry and LAN view are both on and a paired phone or tablet has its page open
  (its event stream connected), the same stream (and, with Read Game.log events on, the
  Game.log reader) of the channel that carries the telemetry line runs with the Live telemetry page closed, by the bridge's rule: started when the first device's page connects, kept
  when you press Stop on the Live screen while a device watches (the Live screen hands it over
  instead of stopping it), and stopped 10 seconds after the last device's page closed or went
  quiet (a page that sends nothing for 90 seconds, such as a phone that left the Wi-Fi, is
  dropped). Nothing starts with Live telemetry off, and turning it off stops LAN view and the
  stream at once. Such a stream is not recorded, even with Record sessions on. A paired device
  has no Start, Stop or Record control, and never gets the passphrase, file paths, your wallet
  balance or player name, People, recordings, settings, Activity or `USER.cfg`.
- The third exception is the **Stream overlay** (OBS) (off by default,
  [below](#stream-overlay-obs-off-by-default)). While Live telemetry and the overlay are both on and an OBS Browser Source on
  this PC has an overlay page open (its event stream connected), the same stream (and, with
  Read Game.log events on, the Game.log reader) runs with the Live telemetry page closed, by
  LAN view's rule: started when the first page connects, kept when you press Stop on the Live
  screen while a page is open, and stopped 10 seconds after the last page closed (a source
  that reconnects within those 10 seconds keeps the same stream). The overlay switch alone
  starts nothing, and a channel that was never set up for Live telemetry is never started for
  it. Such a stream is not recorded, even with Record sessions on. The overlay listens on
  `127.0.0.1` only and sends nothing anywhere.
- A refused pairing attempt on LAN view (no pairing window open, a wrong code, an old or
  expired code, too many tries) writes an Activity line with the reason in words and the
  device's address range (`10.x`, `172.16-31.x`, `192.168.x`), never the code, a secret or the
  address; at most one such line a minute per address range and reason, with a count of the
  ones left out, at most 3 per address range every 10 minutes plus one line saying how many
  were not listed, and at most 4 in all every 10 minutes plus one line saying how many were
  not listed.
- Frames are shown and then dropped, unless you turn on **Record sessions** (below): nothing
  is logged or sent anywhere. The screen's graphs keep the last 10 minutes of a few values
  (speed, G, fuel, hull, shields, health, oxygen) in memory while the app runs; they are never
  written to disk. Activity notes only the switch changes (on or off, the port, whether game
  actions are allowed, Game.log events on or off, People, Shard history and Missions on, Record sessions
  on or off), each start and stop, which cached schema a start used or why there was none (that
  reason can name the path of the game's exe), that Game.log events are being read, each
  replay started and recording deleted (by file name), that the shard history or the mission
  history was cleared, and
  the name and result of each game action pressed. None of these lines carries a log line,
  a shard, a handle or an address.
- **Record sessions** (its own switch, off by default; turning on Metrics never turns it on)
  saves each live stream, 4 frames a second, as a JSONL file in the app's data folder
  (`telemetry/recordings/` under `%APPDATA%\StarOrg Tools\Codex\data\` or
  `~/.local/share/starorg-codex/`). A file holds what the game sent in those frames: your
  in-game state (vitals, ship, position), the channel and the build's schema name, and, with
  the displayinfo line active, the game's debug values (your fps, frame and GPU time and the
  raw shard id); no account, no address. At most 20 files and 256 MB in all (64 MB each); the oldest go first. Settings >
  Storage and help counts them, the Missions & stats page lists, replays and deletes them, and turning
  the switch off ends a recording at once. They never leave the computer: share one only if you
  mean to.
- **Finding the game** (while Live telemetry is on, whatever "Read Game.log events" says):
  the app reads the head of the channel's current `Game.log` (at most 1 MiB, never
  `logbackups/`) for the startup block where the game names its local telemetry address
  (`127.0.0.1:<port>`) and echoes the launcher variables `GRPC_CLIENT_SERVER_*` and its
  telemetry `USER.cfg` line. Only those are parsed, kept in memory and shown as plain lines on
  the page; nothing about you, no game server address, nothing stored. It also reads, read
  only and locally, the launcher port variable from the running game's environment (Linux,
  your own process), the launch scripts in the channel's Wine prefix, the Windows
  user environment (`HKCU\Environment`) and its own environment. It never writes any of them.
- **The game's passphrase** (5.0.203 and newer protect the service with one): read from the
  channel's `USER.cfg` and the game profile on each connection attempt, or typed on the page.
  It is sent only to the game's loopback service, in the request header, and only to a port
  that first answered as the game's service without it (or that the game named in its log).
  A typed one stays in memory until Stop or a channel change, unless you turn on **Remember
  passphrase on this PC** (Settings > Add-ons > Live telemetry > More from Live telemetry, or the switch
  under the passphrase field; off by default). Then a passphrase you type is also kept, per
  channel, once the game has accepted it (a mistyped one is never saved), in the system keyring (Windows Credential Manager, the Secret Service on Linux) or,
  when there is none, in a file only your user can read in the app's config folder
  (`starorg-tokens/telemetry-passphrase.token`); the page and Settings say which. It is read
  back into memory once when a stream starts and tried right after one typed this session.
  **Forget** removes it (on the page: that channel's; in Settings: all); switching the option
  off removes every one. If the keyring refuses the delete, the app says plainly where it is
  still kept: with the option off it is never read again; with it on it would be read again at
  the next start, which the message says, and **Forget** stays offered to try again. A keyring
  that will not take a new value while it still holds an older one is an error and nothing
  changes, so no second copy is left in the file behind an entry that would hide it. Apart from that store, no passphrase is ever
  written, logged, shown, sent to the relay, put in a recording, an event, the Activity log or
  a diagnostics report.
- **The port** (`telemetry_port` in `config.toml`): when the game's log names a port other than
  one you chose in Settings, the Live telemetry page asks which counts (**Use** the log's,
  saved to Settings; or **Keep** yours, saved as `telemetry_port_pinned` and
  `telemetry_port_dismissed`, two keys that exist only once you choose Keep) and notes the two
  ports once in the Activity log. Nothing else is written.
- Turning it on writes two lines to the chosen channel's `USER.cfg`
  (`server.game.telemetry.enabled = 1` and `server.game.telemetry.debug.displayinfo = 1`, which
  adds your own fps, frame and GPU time and shard to the frames; a third one,
  `server.game.telemetry.trigger.actions.enabled = 1`, only with "Metrics + actions" chosen) and
  saves the switches in `config.toml`. It writes them only when you change something in
  Settings, never a passphrase line. The passphrase the game saved is read to talk to the game's
  local service and goes nowhere else (never logged). The first time the app changes a
  `USER.cfg` it keeps a reference copy of the file as it was (`data/cfg/<hash>.before.cfg`, it
  stays after you turn this off); a passphrase line in it is replaced by a comment, so the copy
  never holds the passphrase. The frame's shard id is shown, not stored by the app itself; it
  is in a recording's frames when Record sessions is on, and the localhost bridge serves it.
  Only that one channel carries the lines: picking another
  channel, or going back to "Metrics", takes them out of the others. Turning it off
  takes them out everywhere. That line is all the game needs; the launcher's port variable is
  optional and the app never sets it (it shows you how).
- To read the stream it reads the layout of the game's service from that channel's own
  `Bin64/StarCitizen.exe` and keeps it in the app's cache folder (Settings > Storage and help, the last
  3 builds). No game file is shipped with the app.
- "Metrics + actions" (a separate choice, not the default) lets the app press game inputs the game lists
  as triggerable, only when you press a button, or, with the Telemetry bridge's own **Allow
  key presses from the bridge** switch on as well (off by default), when a program on this PC
  asks the bridge to ([below](#telemetry-bridge-off-by-default)). On the screen, the first
  press of each app session asks first, and the dangerous actions (self destruct, eject, power
  off...) ask every time.
- Notifications (alerts on low fuel, shields, hull...) are their own choice, off by default;
  choosing Metrics does not turn them on. They are worked out on this computer from the frames
  above, also while the choice is Off: then only your own screens show them. The last 50 are kept in memory for the screen's Alerts panel and are gone when the app
  quits; Activity notes only a change of the choice (and a saved rule change that no longer fits). Tones are made by the app itself (no
  sound file, nothing from the game). Spoken callouts (a sound choice, never the default
  unless you had turned the old switch on) use only voices installed on this computer: a
  voice that would send the text to an online speech service is never used, so with no local
  voice nothing is spoken. A **voice pack** (Callout voice) plays recorded lines that are files
  inside the app itself (generated in advance with ElevenLabs voices by the app's owner; your
  alerts and words are never sent to ElevenLabs or anyone else, and nothing is downloaded); on
  a paired LAN view device the page loads those same files from this PC. The choice, your rule
  changes and your sound settings are saved in `config.toml`.
- **Your alert sounds** (Settings, Sounds, Add a sound file…): the file you pick is copied into
  the app's data folder (`telemetry/sounds/`, with a small index of name, format, size, length
  and checksum) and only that copy is played; the app never plays game files. They stay on
  this PC, with one exception: a phone or tablet you paired in LAN view, with **Sound on this
  device** turned on there, gets a sound that one of your alerts uses, when it plays that alert
  ([below](#lan-view-off-by-default)). Delete them there, or by deleting the folder.
- **Read Game.log events** (its own switch, off by default) reads the streamed channel's
  `Game.log` on this computer while the Live telemetry page is open (or, with the Telemetry
  bridge on, while its stream runs, and with LAN view or the stream overlay on while a paired
  device's page or an OBS page holds the stream; see above): read only, the bytes the game added since the
  last read, twice a second. What it shows (session, shard and region, star system, quantum
  route, zone notices, ship classes nearby, deaths and respawns, the injuries the HUD reports:
body part, severity and treatment tier) lives in memory and goes when
  the stream stops; nothing of it is written or sent. The game server's address, port and session ids in the log are never read into the
  app at all, and a disconnect line (which also names addresses, a session and your handle) is
  only classified, never kept. This is separate from "Import blueprints from Game.log", which
  reads only the blueprint lines.
- **The server on your cockpit.** A panel of yours can show the server you are on: the region,
  the shard (its short name, its number or its full id), the game channel, how long you have been there and the login queue's
  estimate (the panel **Server info** and the values named there). The app gives them only to its own windows on this PC and, while a
  part there reads them, to the overlay over the game. They come from `Game.log`, or the shard from
  the game's own telemetry while that switch is off. They are kept in memory only and go when you leave the
  server or the game closes. The server's network address is never read. No stream overlay, OBS page, paired
  device, relay, plugin, saved panel, recording or log gets these values from it. (What the stream
  overlay's own **Shard** switch and the Telemetry bridge send is separate, and described in their sections.)
- **Game log signals and watches** (with Read Game.log events on): panels, lights, sounds and
  stream overlays can use what the log says as events, times and counts: "a contract was accepted,
  12 seconds ago". They never hold a name, a place, a ship, a server or a contract.
  A **log watch** is a text of your own that each new line is compared with. Read: every line, in
  memory, as above. Kept: your watches (name, text, seconds) in `config.toml` on this PC, and in
  memory how often and when each matched. **Never kept or sent:** the line that matched. A design,
  a panel or a pack you share names a watch by its number only, never its name or text, and
  neither is in the diagnostics. The matching lines are shown in one place, on this PC, when you
  press **Test against Game.log**: read once from the current log, gone when you close the form.
- **Shard history** (its own switch under Read Game.log events, off by default; turning on
  Game.log events never turns it on): one row per shard you joined (channel, build, shard id
  and region, join and leave times, how long, the star systems you went to, why it ended, how
  many disconnects and whether it dropped, and, when the log names the server node, a short
  code made from the node's id that cannot be turned back into it, only to tell whether a
  later stay is on the same server), saved in one file in the app's data folder
  (`telemetry/sessions/history.json`). To start it with your past sessions it also reads the
  channel's own `logbackups/*.log` (the newest 40, each once, read only, at most 128 MB of
  each, a few MB at a time, never held open). With it off, no row is written and no backup is
  opened. No address, port, session id, handle or raw log line is in it. At most 2000 rows and
  2 MB; the oldest go first. Settings > Storage and help counts it; **Clear** (in the Sessions panel or
  Settings > Storage and help) empties it for good: the file keeps only when you cleared it, and no
  session that started before then is added again, even when the same Game.log or one of its
  backups is read again. Activity notes only that it was cleared.
- **Play time totals** (with Shard history, in `telemetry/sessions/usage.json` beside it):
  time at the main menu and in Arena Commander, launches and matches counted from the
  channel's own Game.log, and time per ship class and seat (pilot, gunner or crew, the seat's
  label) counted from the game's live data, with how often you left a ship's pilot seat. Per
  log it also keeps the log's start time and how far it counted, so a log read again adds
  nothing. No player name, balance, amount, address or shard id. Counting starts when the
  file is first written, not from older logs; replays and synthetic frames add nothing. At
  most 300 ship rows and 256 KB. The same **Clear** empties it, and Storage and help counts it
  with the shard history.
- **People** (another switch under it, off by default) also keeps the player handles Game.log
  names (crew channels, party notices, quantum calibration notices, players named in ship
  kills near you) and your own, to list them by how they relate to you. They stay in memory
  for the current Game.log only (**Clear** forgets them at once, People off or the screen
  closing too), are never written to a file, never go into Activity, and every handle held is
  replaced with `<handle>` in a diagnostics report. There is no online lookup of handles or
  orgs.
- **Missions** (another switch under it, off by default) also follows the contracts Game.log
  names: accepted, shared by someone else, completed, failed, abandoned or withdrawn, with
  their title, contract name, giver, type and objectives, and per session how many of each,
  how many connections dropped and how many inventory requests failed. That view stays in
  memory while the reader runs (at most 500 finished contracts). The game's mission ids stay
  inside the reader: each contract is known by a short code made from its id that cannot be
  turned back into it. The player name the end, comms and inventory lines carry is never
  read, and no amount or wallet balance is taken from them. A contract's title is kept as the
  game wrote it, and the game can put a player's name in it (the target of a bounty, for
  example): titles stay in memory only, for the panel, and are never written to a file. A
  synthesised row for the tracked contract has no giver. The session card adds counts (shards,
  deaths, blueprints and the last 3 blueprint names, your own ships lost or disabled), the
  last place a location inventory was opened, an Arena Commander mode and map, and a timeline
  of up to 60 entries with income and spend amounts (never the balance), all in memory only
  and gone with the session. With the live stream on, the game's debug ping, packet loss and
  server fps (when a frame carries them) are kept for 30 s, in memory only. After 5 minutes with Game.log quiet
  and no live frame the game counts as closed and the open contracts go. None of it goes
  into Activity or a diagnostics report, and none of it reaches the relay. The telemetry bridge serves only the server health worked out from
  it (below).
- **Server health** (with Missions on) is worked out from Game.log only: the share of
  inventory requests that failed in the last 5 minutes, connections dropped in the last hour
  and whether the backend hub link is down, and with the live stream on the game's debug
  ping, packet loss and server fps when a frame carried them in the last 30 s. It is a level, a score from 0 to 100 and up to
  three short reasons, kept in memory only. The telemetry bridge serves it (and nothing else
  of the missions) at `/api/missions`, for a Stream Deck key; no shard name, address or
  disconnect reason is in it.
- **Mission history** (written only while Missions is on): each contract that ended is saved
  as one row in one file in the app's data folder (`telemetry/missions/runs.json`): its short
  code, contract name and type, when it was accepted and ended, how long it took, the result
  and whether it was someone else's contract. No mission id, title (the game's title can name
  a player), player name, giver, shard, address, amount, payout or wallet balance is in it; a
  title in a file written by an earlier version is dropped when the file is next read. The
  list shows each row with the contract's in-game title from the channel's game data instead,
  when that is on this computer. A file that cannot be read is not written over while the app
  runs. The older logs of the channel in
  `logbackups` (the newest 40, each read once, at most 128 MB of each) are read in the same way
  on this computer; the file notes each one read by its name and size only, so it is not read
  again. The same contract read again (the
  reader starting over, the same Game.log read again) stays one row; a later end of it
  replaces the row. At most 2000 rows and 1 MB; the oldest go first. Settings > Storage and help counts
  it; **Clear mission history** there empties it for good: the file keeps only when you
  cleared it and the names and sizes of the older logs already read in, and no contract that
  ended before then is added again, nor shown again in the running view. A file of a newer
  format, or one that could not be read, is not cleared: Clear says so. Activity notes only that it was cleared. Missions off writes nothing more and
  leaves the file as it is.
- **Mission cooldowns** (with Missions on) are worked out each time they are asked for, from
  the mission history, the open contracts, the channel's game data already on this computer
  and your own `[mission_cooldowns]` entries in `config.toml`. Nothing about them is saved,
  logged, sent to the relay or the telemetry bridge, or looked up online.
- **Tracked contract and mission details** (with Missions on) are added to the open contracts
  each time the view is asked for, and nothing about them is saved. The contract you track in
  the game comes from the latest live telemetry frame (its title, objective, objective counts
  and end time; never its giver; the game's contract id is only compared, in a one-way code, and never kept or
  shown). Details and blueprint rewards come from the channel's game data already on this
  computer and the owned blueprints the app already keeps for that channel: no other program
  is run and nothing is looked up online. None of it goes into Activity, a diagnostics report,
  the relay or the telemetry bridge.
- **A contract's place** (with Missions on) is found in its step or title with the star map of the
  channel's game data on this computer, each time the view is asked for. It is never saved, not in the
  mission history either, and goes to no paired device, stream overlay, relay or bridge. A cockpit's map
  key never shows its name.
- **Wallet changes and payouts** (with Missions on and the game's live telemetry running) are
  worked out from the wallet balance in each live frame and kept in memory only, for the
  current server connection: how much came in, how much went out, the difference over time,
  and which finished contract a rise belongs to (a rise up to 2 minutes after one of your own
  completed contracts ended is its payout, each contract once; an estimate, as a sale or
  refund in that window counts too). The balance itself is used
  only to work out the next change: it is never saved, shown, logged, put in Activity or a
  diagnostics report, or sent to the relay or the telemetry bridge. The changes and payouts
  are not saved either (the mission history has no amount): they are gone when the app
  closes, Missions is turned off or the reader starts over.

## Telemetry bridge (off by default)

Settings > Add-ons > **Telemetry bridge** serves your live telemetry over plain HTTP to
programs on this PC, such as Stream Deck keys (the OpenDeck plugin) and the Edge Dash plugin
([details](telemetry-bridge.md)). It is off until you turn it on; then the choice and the port
are saved in `config.toml` (`[bridge]`) and it comes back at the next start. The same switch is
its row under [Plugins](#plugins).

- It listens on `127.0.0.1` only (port 8765 unless you change it), and only while the bridge
  switch and Live telemetry are both on. It stops when either goes off and when the app quits.
  Other computers cannot reach it. It makes no network request of its own.
- **Any program on this PC can read it, without a password.** The clients it is made for cannot
  send one. A check on the request's host and origin stops web pages in your browser from
  reading it through a name of their own, but a program you run can. Settings says this next
  to the switch.
- What it serves: the frames the game sends, the stream's state, game events, the debounced
  context, ship capabilities from game data, the graphs' last 180 s, the alerts (only while
  Notifications is on), and, with Read Game.log events on, the public session (channel, build,
  shard and region, star system, queue, hub link, disconnect causes), the zone, nearby
  ship classes, the station named by a refinery-ready notice and the injuries the HUD reports
  (body part, severity, tier). Also the station, due time and
  status of the refinery orders you typed in (not their ores or note), and the Timers page: the
  hangar state and its timing, the countdowns you started with their names, and the vault door. A program that reads it may store it or send it on; that is up to that
  program, not the app.
- **The frames are served as the game sends them, apart from two fields** (below). So they
  carry your vitals, ship, position, location, fuel, shields and CrimeStat, and also: the
  mission you track (its id, title, giver and objective text, which can name another player),
  your ship's name and your seat's name (which can end in the game's id for that ship or seat,
  and on newer builds the ship's name can be one you chose), the shard's id and name, and the
  game's clock.
- The game protects its telemetry with a passphrase (5.0.203 and newer). The app reads that
  passphrase only to talk to the game; the bridge never serves it, but serves the data it
  unlocks to local programs without any secret of their own.
- Never served: your wallet balance and player name (both removed from every frame, always),
  the People list of handles Game.log names, the server address, port and session ids (never
  read into the app), the mission and stats pages, and every mission detail apart from the
  server health. A name in the tracked mission's text
  is served, because the frame carries it.
- While the bridge is on, the game stream keeps running with the Live telemetry page
  closed. So, each only if its own switch is on, same-PC alerts and
  shard history keep running with the screen closed too.
- **Key presses** (`POST /api/trigger`): refused unless **Allow key presses from the bridge**
  (its own switch, off by default, saved as `[bridge] allow_triggers`) and **Allow game
  actions** in Live telemetry are both on. Then **any program on this PC can press the game
  keys the game lists, without a password**; Settings says this under the switch. The
  dangerous actions (self destruct, eject, emergency exit, power off, thrusters off, quantum
  drive, jettison cargo) are refused unless you ticked that exact action in Settings (saved as
  `[bridge] approved`, none by default) and the program confirms each press. Presses go
  through the same checks as the screen's buttons (only listed actions, one press of an
  action at a time, at most one a second). With the synthetic stream nothing reaches a game;
  during a replay nothing is sent.
- Nothing it serves is written to a file. Activity notes that the bridge started listening
  (with its loopback port), stopped, or could not start (for example "port in use"), a change
  of the key-press switch or the ticked actions, and each key press request with the action
  name and whether it was done or refused. After one refused request, further refusals for
  10 seconds are counted into one line instead of one line each, so a flood of refused
  requests (from a web page, say) cannot push your own history out of Activity. It never notes
  a read, a client or what was read, and no shard, handle or address.

## LAN view (off by default)

Settings > **LAN view** (also on COCKPIT > Sharing) shows the Live telemetry
display on your own phone or tablet, in its browser, on the same home network
([details](user-guide.md#lan-view-phone-or-tablet)). It is off until you turn it on; the
switch, an address you typed (none: automatic) and the port are saved in `config.toml`
(`[lan]`).

- **When it listens:** only while the LAN view switch and Live telemetry are both on. It stops
  when either goes off and when the app quits. Nothing listens until you turn it on.
- **Where:** on one private IPv4 address of this PC (10.x, 172.16-31.x or 192.168.x), port 8766
  unless you change it. By default the app uses the address of the network this PC reaches the
  internet through (asked of the operating system; no packet is sent); a public, shared
  (100.64.x) or link-local address is refused and nothing listens. It never listens on
  `0.0.0.0`, loopback or IPv6, and answers only requests from private addresses. No port
  mapping, relay or cloud service is involved.
- **Who can reach it:** every device on that network, including other users of a VPN or a
  shared network (dorm, hotel, office) that gives this PC its address. A device that was not
  paired gets only the pairing page and a challenge to sign; every data route needs a
  device key. A device is paired only while you opened a pairing window on the PC (2 minutes),
  after it shows the QR code's or the typed code's proof, and once you press **Accept** on the
  PC after comparing a 4-digit check number.
- **Not encrypted.** The connection is plain HTTP. Anyone who can watch traffic on your network
  can see the telemetry shown on a paired device. They cannot pair or use the device's access
  just by watching. Someone who can change that traffic could change what the page shows or
  what it does, and on a device you allowed to press actions, press them (each press still
  shows in Activity; dangerous actions are never pressed from a device). With the typed code
  (not the QR code), someone who recorded the pairing could try every code offline and get
  that device's access; scanning the QR code is safer. Use LAN view only on a home network
  you trust, never on public or shared Wi-Fi.
- **It stays on.** The switch is saved, so LAN view listens again at the next start, on
  whatever private network the PC is on then (a hotel or an office with a laptop). Only the
  pairing page is reachable there without a paired device. Turn it off before you travel.
- **The device keeps its key** in its browser's storage for the PC's address and port. A host
  on another network that has the same private address and port, and whose page is opened on
  the device there, could read that key. The key only works back on your home network; open
  the page only at home.
- **What a paired device gets:** the Live telemetry display's data (the frames the game sends,
  the stream's state, alerts, and with Game.log events on the missions view, session history
  and stats), at most 5 frames a second, like the bridge serves it, plus one word for the ship
  maker theme. Contract titles are the game's text and can name another player.
- **Screens on a device** only with that device's own **Screens on this device** switch on (you
  answer it when you accept a pairing; off for a device paired before this version). It then also
  gets the names of your own screens, and the one it opens with your panels and looks on it; and
  while a screen is open and the page is visible, at most 5 times a second, the latest values of
  the signals that screen reads. Not among those values: your balance and everything else about
  who you are, the tracked contract's text, CrimeStat and whether a CrimeStat alert is on, the
  place, jurisdiction changes and the log's "last event" text, and your log watches (nor their
  names, unless you wrote one into a text of the screen that has nothing to do with a watch).
  **Served:** whether you are in an armistice zone or monitored space, and when you entered or
  left one, if the screen shows it. The rest of the layouts file, overlay sources and pack files stay on the PC. The
  switch adds to what the device's other pages get, listed above; it takes nothing away from
  them. A device cannot change a screen.
- **Your own alert sounds** go to a paired device only while its **Sound on this device** is on,
  only over your network, and only a sound that one of your alerts plays now (not the rest of
  your sounds, and none with Notifications Off): the sound itself, never its name or where it is.
  The device keeps it in memory while the page is open, not on disk. Removing the device ends it.
- **Never sent to a device:** the telemetry passphrase, any file path, your wallet balance and
  player name, People and the handles Game.log names, a contract's giver, recordings,
  settings, Activity and `USER.cfg`; no Start, Stop, Record or replay control; none of LAN
  view's own controls (pairing, rename, Allow actions, remove).
- **Game actions from a device** only with that device's own **Allow actions** switch on (off
  when it pairs, turned on only on the PC after a question), **Allow game actions** on and the
  game running: one press per tap, at most 4 a second, each a line in Activity with the
  device's name. Dangerous actions (self destruct, eject and the like) are never pressed from a
  device.
- **Stored on this PC:** `lan-devices.json` in the app's config folder (owner-only): per device
  an id, the name, when it was paired and how, when it was last seen (to the minute) and its
  actions and screens switches and the cockpit screen you set for it; no key and no address. One master secret, made at the first pairing, in the
  OS keyring (Windows Credential Manager, or the Secret Service on Linux; an owner-only file
  where there is none). **Remove all** deletes every device and replaces it. **On the device:**
  its key, in that browser's storage for the PC's address and port; **Forget this device**
  there deletes it. It also keeps which screen is open there, the last one, and which of your
  settings it followed; these are ids and a number, and stay until that browser's data is cleared.
  Its sound choices (on or off, Mute, Critical only, volumes) and which of the last alerts it
  played (rule names and times) are kept there too, and go when the device is forgotten or the
  page learns that it was removed.
- Activity notes that LAN view started listening (with its port), stopped or could not start,
  each device paired, renamed or removed and each change of its actions or screens switch or cockpit screen (by the name
  you gave it), refused pairing attempts (see Live telemetry above) and each game action a
  device pressed; never a device's address, a code or a key. (If an address you typed in
  `config.toml` is not a private IPv4 address, the "could not start" line names it; a private
  one that is not on this PC is refused without naming it.)
- The first time it listens, Windows may ask whether to let the app accept connections on
  private networks; on Linux a firewall may block the port until you allow it.

## Stream overlay (OBS) (off by default)

Overlays & screens > **Stream overlay** serves small transparent pages of your live
telemetry to OBS Browser Sources on this PC ([details](user-guide.md#stream-overlay-obs)). It is
off until you turn it on; the switch, the port and each overlay's settings are saved in
`config.toml` (`[overlay]`).

- It listens on `127.0.0.1` only (port 8768 unless you change it), and only while the overlay
  switch and Live telemetry are both on. It stops when either goes off and when the app quits.
  Nothing listens until you turn it on. Other computers cannot reach it. It makes
  no network request of its own.
- **Programs on this PC can read it, without a password** (no token is used: OBS cannot send
  one, and a token in the URL would show on stream). A check on the request's host and origin
  stops web pages in your browser from reading it. It serves no key presses and has no route
  that changes anything.
- What it serves, per overlay, built from an allowlist: the ship bar, shields, hull and fuel,
  speed, alerts, the tracked contract and session stats you picked. Its privacy switches:
  earnings and mission rewards **on** by default (mission rewards: the blueprint count only;
  the aUEC reward has no source yet); location, ship name, CrimeStat, other players' names and
  the shard **off**. Your wallet balance and your handle are never served (nothing gives the
  overlay a handle, so the card has no switch for it). With
  Location off, mission text that could name a place is hidden (today the app cannot tell
  place names apart, so a contract's title reads "Contract" and its objective is not served).
  With Other players' names off, a contract another player made reads "Player contract".
  Alerts follow your Notifications setting and use fixed text.
- **Your own panels as overlay sources** serve only the signals the panel reads, never one about
  who you are, and CrimeStat only with that source's own switch on (off by default). With it off
  the number and severity of active alerts leave the CrimeStat alerts out, and the counter of all
  alerts is not served, so neither tells that you have one. Sample data replaces every real value
  there too. A page whose connection or game stream ends drops its values instead of keeping the
  last ones on stream. Your relay's teammates are on a source only with that source's own switch
  on (off by default), and never where they are ([See my team](#see-my-team-its-own-switch-off-by-default)).
- **Your own overlay designs** (Designer > Overlays, at `/d/overlay-1` to `/d/overlay-8` of the same
  address) follow the same rules, one CrimeStat switch and one sound switch per overlay, both off by default
  and left off by an import or an assistant's draft. A page gets only what the parts that show right now
  read, never the rules that pick them, and never your relay's teammates. **Picture behind** in the editor is read into the
  window's memory only: it is not saved, not shared and not served. **Cockpit guides** in the editor
  reads one number, the field of view, from the settings file the game saved
  (`user/client/0/Profiles/default/attributes.xml`), only once you picked a ship there. It stays in memory, and
  nothing else of that file is used for it, shown or logged.
- **Alert sounds** (per overlay, off by default): with **Play alert sounds in the overlay** on,
  an alert card the overlay shows also carries which tone or recorded voice line to play (ids
  of the app's own sounds). The words of a spoken alert, the names of your own sound files and
  your volume are never served; a spoken alert without a recorded line plays a tone.
- **Add to OBS** connects, only when you press it, to OBS's own WebSocket server on
  `127.0.0.1` (port 4455 unless you change it; any other address is refused before a
  connection), and asks OBS to create or update one Browser Source with the overlay's address
  and size. To find a source you already made for this overlay, it asks OBS for the address of
  its Browser Sources, the app's own first and the others only when none of those matches; the
  addresses are compared on this PC and never kept, logged or shown. The OBS password you type is used for that one connection, never written to a
  log, an error, Activity or `config.toml`. With **Remember the password on this PC** on, it
  is kept in the OS keyring (Windows Credential Manager, or the Secret Service on Linux; an
  owner-only file `starorg-tokens/obs-websocket.token` in the app's config folder where there is
  none) and never shown again, and only once OBS has asked for it and taken it; **Forget
  password** deletes it. `app.json` records only where it is kept, never the value. The port,
  when not 4455, is saved as `[overlay] obs_port`.
- **What a program on the typed port receives.** The password itself is never sent. Whatever
  program listens on that local port gets, if it asks for a password the way OBS does, a
  salted hash of it (OBS's own scheme), and that hash lets it try to guess a weak password
  offline. OBS's protocol gives the app no way to check that it is talking to OBS, so type the
  password only for the port OBS shows under Tools > WebSocket Server Settings, and use a
  strong one (OBS's generated password is).
- Nothing it serves is written to a file; nothing is kept beyond `config.toml`. Activity notes
  only that it started listening (with its loopback port), stopped or could not start.
- **OBS draws the overlay into your stream or recording.** What you switch on is then part of
  the video you choose to broadcast; the app sends nothing to the internet itself.

## Game overlay (off by default)

Overlays & screens > **Game overlay** shows one of your own overlays in a see-through window over the running
game ([details](user-guide.md#game-overlay-experimental)). It is off until you turn it on.

- It is a window of the app on this PC. It opens no port, makes no network request and writes
  nothing that comes from the game to a file. It puts nothing into the game, and reads neither the
  game's memory nor its picture.
- The window gets your design, the values that the parts showing right now read, and alerts in fixed
  words. Never a signal that says who you are, and CrimeStat only with this window's own switch on
  (off by default). Where you are (Navigation's parts) only with Navigation's **Show my position over
  the game** on (off by default; [Navigation](#navigation-experimental-off-by-default)). The server you are on (region, shard, channel, time on it)
  only while a part you put there reads them.
- Party, fleet, target and help parts draw nothing in this version. In 2.0 to 2.2 they show the teammates that your relay sends you
  ([See my team](#see-my-team-its-own-switch-off-by-default)). They are kept in memory only, and this
  window passes them on to nothing: overlay designs in OBS and paired devices do not get them.
- It takes no click and no key, and cannot press anything in the game. The one exception is
  **Build on screen** (and **New overlay on screen**), which only your own buttons in the app
  start: until you save, cancel, press Esc, open the editor or leave it alone for two minutes, the
  window takes the mouse and keys so you can add, move and set its parts. What you did not save is kept in memory until you close the app. It shows made-up values and teammates then, sends nothing, and the app itself makes it let
  clicks through again, also when its page stops.
- **A capture of the whole monitor shows this window**, with teammates, your server if a part shows it, and CrimeStat and your position
  if you turned them on: a screen share, or Display Capture in OBS. A capture of the game alone does not.
- It looks at the list of running programs to know whether the game runs, as Live telemetry
  does, and, with **Only while the game is in front** on, at which window is in front: Windows
  says; on KDE Plasma (Wayland) a small script the app loads into KWin while the game runs (and
  removes after) tells the app, and only the app, the process id, class and app id of the window
  that gets the focus; elsewhere on Linux the X server says. The app keeps only "the game", "the
  overlay" or "another window": no window title, nothing saved or logged.
- Its settings (on or off, which overlay, monitor, size, opacity) are saved in `config.toml`
  (`[game_overlay]`). Activity and the logs get no value and no teammate.
- **Global keys** (off by default): the system tells the app only about the keys you chose, never about
  others. On Wayland your desktop keeps them, under this app's name. The switch and the keys are saved in
  `config.toml` (`[hotkeys]`); no press is logged or sent.
- On KDE without gtk-layer-shell it can add one rule to your KWin window rules, only when you press
  **Add the rule**; **Remove the rule** takes it out. While it is there, the app updates the place and
  size in it when you change the monitor, the size or the overlay.

## Telemetry relay (off by default)

**Not in this version.** The relay left the app in 2.3 and returns as a separate plugin, which is not out yet.
Version 2.3 contacts no relay, renews no sign-in, opens no connection for it and does not read
its keyring entries, also when sharing was on in 2.2 and `config.toml` still says so. No live
telemetry leaves the PC except by a way you turn on yourself: LAN view, the bridge or the stream overlay.

What 2.2 stored stays on this PC, unused and unchanged: `[relay]` in `config.toml` (address, room, name,
groups, consent), the relay's token and the room password or invite in the OS keyring, and
`relay-signed-out.json`. Going back to 2.2 finds them, and the later plugin can use them. **Sign out** in 2.2
deletes the token; the keyring's own app deletes any of them.

**The rest of this section describes 2.0 to 2.2.**

A team can host its own relay (a small server, for example sc-tel-relay) so its members see
each other's ship and vitals. Sharing with one is the only way live telemetry leaves the PC,
and it needs every one of these, each set by you. While the **Telemetry relay** plugin is off
(Settings > Add-ons > Plugins; off by default, `[relay] plugin` in `config.toml`), the app contacts
no relay, renews no sign-in and does not open the keyring for one:

1. Live telemetry is on and is streaming the game itself. The practice stream of the mock and a
   replay of a recording are never sent. With the Telemetry bridge on, the stream (and so
   sharing) runs from app start even with the Live telemetry page closed.
2. The plugin is on, and sharing is started: **Start sharing**, which asks first (stored as `[relay]
   enabled` in `config.toml`; off by default). Turning the plugin on starts nothing.
3. A relay address you typed (empty by default; the app suggests no host). `wss://` or
   `https://` only; `ws://` and `http://` only for an address on this computer.
4. A room, with its password or the invite from a join link.
5. A sign-in to that relay: its Discord sign-in in your browser (others in the room see your
   Discord user id and the name the relay shows), or a client token you paste from the
   relay's page.
6. At least one data group switched on. Every group is off by default.

Miss any one and the app opens no data connection. Turning one off closes the connection at once;
so do the game stream ending (after about 15 seconds without the game's service) and closing
the app. Changing where or what is shared (the address, the room, your name in it, the room
password, a group turned off, a join link accepted while sharing) also closes it at once, even
while the system keyring is waiting for you to unlock it; it reconnects only with the new
settings.

**When the app starts again** it joins no room by itself. If sharing or See my team was on when
it last closed, it switches them off (and notes what was on, `[relay] resume` in `config.toml`)
and asks on the Live telemetry page: "Room “…”: reconnect?". Before asking it sends one HTTPS
request, `GET <relay>/healthz`, to the relay address you set: no token, no room, no name, no
cookie. That only says whether the relay server answers; the relay's protocol has no way to ask
whether a room is open without joining it, so the app never claims it is. Whether you are signed
in is read from this PC's keyring only. **Reconnect** turns on again what was on, with the same
groups; **Not now** keeps everything off until you start it, and the app asks again at the next
start. If the relay then refuses the room, the app says the room has closed (or its password
changed) and sends nothing. The same question comes when the game starts again after the app
left a room because the game was closed. **When the app starts: Reconnect by myself**
(`[relay] on_start = "reconnect"`; the default is to ask) turns it back on without the question,
as earlier versions did.

**On a relay with room ids** (a relay feature not released yet; older relays work as above),
two more things are exchanged, both only with the relay address you set. When you join, the
relay gives the room's id (a random code, not secret, nothing about you); the app keeps it in
`config.toml` as `[relay] room_id` and sends it back the next time you join, so the relay can say
when another room now has the name. It is dropped when you change the relay or the room. And at
the moment the question above is asked, if you are signed in to that relay, the app sends one
more HTTPS request instead of `/healthz`: `GET <relay>/rooms` with your relay sign-in token (to
that relay only, never to another address, no redirect followed). It joins nothing and shows you
to nobody. The relay answers with the rooms open right now that your account made or was let
into: each room's id, name, number of accounts online, your rank there, and whether you host it
or it is managed. The app uses the name, the id and the number online to word the question, and
keeps none of it. Nothing of this is sent at any other time without a click.

**When the game is closed** for 10 minutes (5, 10, 15 or Never: `[relay] leave_after_min`,
default 10), the app leaves the room as **Stop sharing** does: sharing and See my team go off,
the sign-in stays. A game started again before that cancels it; **Stay connected** cancels it
until the game next starts. A short network loss while the game runs still reconnects by itself
as before, never past this point.

**Signing in** contacts the relay only when you click **Sign in** (this works with the switch
off): your browser opens `<relay>/auth/login` with a one-time port, state and challenge, and the
app sends one HTTPS request to that relay to exchange the code the browser hands back for a
token. While sharing, about 5 minutes before the token expires, the app sends one more request
to that relay to renew it; that request carries the token. Nothing else goes to the relay
outside the data connection. If the relay keeps closing the connection, the app waits longer each
time (up to 30 seconds) before it sends the token and the room password again. Pasting a token instead sends nothing until sharing starts.

**Who can read it**: whoever runs the relay, and everyone in the room. They see the fields of
your groups, the name you show in the room, your Discord user id and the name the relay took
from Discord (your nickname in the relay's Discord server when it uses one, else your Discord
name). The relay is not ours: what it keeps is up to whoever runs it, and stopping does not take
back what others already saw. Share only with a relay and a room you trust.

**What is sent**: only the fields of the groups you switched on, copied from each live frame
one by one (Settings lists them next to each switch and shows the next message as it would
leave the PC):

| Group | Fields |
|---|---|
| Ship | ship class, hull, shield level, shield generators and power plants on, hydrogen and quantum fuel, the ship's display name from Game.log |
| Pilot | health, oxygen, heart rate, crew role, operator mode, breathable atmosphere; while [See my team](#see-my-team-its-own-switch-off-by-default) is on also whether you are incapacitated, down or dead, and for how long |
| Flight (with Ship only) | speed, boost, master mode, landed, gear |
| Location (needs Game.log events) | the zone text and armistice from Game.log, the star system |
| Crime, Contract | nothing yet: the relay's page reads neither, so they send nothing even when on |

With each message go the relay protocol's own parts: the room name, the name you show in the
room (your sign-in's name unless you set one), the list of groups shared and your token (sent
to that relay only, to sign in).

**Never sent, whatever is on**: other players' handles (People, the names nearby), your wallet
balance, entity ids, the server address, shard and session ids, the raw frame, game actions.

**Where the secrets are**: the relay's token and the room password or invite live in the OS
keyring (or, when there is none, files only your user can read in the app's config folder),
each tied to the relay (and room) it was given for, so a changed address never receives them.
They are never in `config.toml`, the Activity log, an error or a diagnostics report, and the app
never hands a kept one back to its window. The window sees only what you give it: a password or
token while you type or paste it, and a join link with its invite until you answer its question.
**Sign out** deletes the token and turns sharing off; a renewal or a browser sign-in still under way at that moment is discarded and never brings it back. If the keyring refuses or does not answer the delete (for example, it is locked and you dismiss the unlock prompt, or its service is there but does not answer), Sign out still stops sharing and says plainly that it could not remove the sign-in. You stay signed out all the same: the app notes the relay's address (no secret) in `relay-signed-out.json` in its data folder, ignores any token for that relay the keyring still holds, and removes it again at Retry or the next start. When the app cannot tell for sure which relay the sign-in it removes was for (it was never read, or it came from the fallback file in the config folder because the keyring held nothing or did not answer, while the keyring may still hold another), the note covers every relay, including any signed in to again since an earlier such note; only a new sign-in or a pasted token clears the note, for that relay only (if the note cannot be read, every relay counts as signed out, a token found then is left where it is, and a new sign-in lets in only its own relay). If the note cannot be saved in the data folder, it is saved beside the token files in the config folder instead (sign-outs only; a new sign-in needs the data folder written again). If it cannot be saved in either, Sign out says so and never reports a clean sign-out, also when the sign-in was removed as far as the app can tell (a keyring it cannot reach may still hold it): after a restart the keyring may hand the sign-in back, so remove it there by hand, or sign out again once the folder can be written. Its copy in the fallback file is always removed too; on a system with no keyring service at all that copy was the only one, and Sign out is done once it is gone (the note is kept all the same). **Stop sharing** keeps it, so you can start again without signing in. A join link
(`starorg-codex://relay/join?...`) only fills in the address, room and invite after you
confirm; it never turns on Live telemetry, the relay or a group and never carries a token.
When sharing is on and the link names another relay or room, accepting it turns sharing off:
nothing goes to the new room until you turn sharing on again.

**To stop**: click **Stop sharing** (Live telemetry > Relay settings, Live > Sharing, or
the Telemetry relay row in Settings > Add-ons > Plugins), or turn the plugin off, which keeps the
address, room, sign-in and choices. The connection closes at once and
stays closed until you start it again. **To remove the sign-in** from this PC, click **Sign out**.
Entering another relay address stops sharing too; the old relay's token, password and invite are
never given to the new address.

**After an update from 1.x**: sharing never starts by itself. If it was on in 1.x, it is off at the
first start of 2.0, Activity says so once, and so is the plugin; once you turn the plugin on, its row
and the Sharing page ask whether to start sharing again. Your sign-in, room password and choices are
kept. Only **Start sharing** in this version writes the consent (`[relay] consent` in
`config.toml`); with it, sharing you left on goes on after a normal restart, whenever Live
telemetry streams your game, also in the background for the Telemetry bridge. A switch left on
with no password, invite or sign-in on this PC is switched off at start too.

The **Plugins list**, its activity list and the plugins part of a diagnostics report name the
relay's host, the groups and the state, never the token, password, invite, room, your name or
the relay's own message.

**Activity** gives the relay's close code, never its own words (those are on the Sharing page
only), and counts repeated connects and losses instead of listing them. It notes when sharing starts and stops (with the relay's host and the groups, never
the room, password or token), the sign-in and sign-out, connects, refusals and renewals. Each of
these lines names the relay's host; none names your Discord account or the name in the room.
A diagnostics report copies the last Activity lines, so it can show the relay's host.

Like any connection, the relay sees your IP address; what it keeps is up to whoever runs it.
The command-line tool and the MCP server never connect to a relay.

### See my team (its own switch, off by default)

**See my team** (Live telemetry > Relay settings) receives what the other members of your room share and
shows it in the team parts of a panel. It is apart from sharing: each works without the other.

- **It connects to the relay.** With the switch on, the app opens the same data connection to the
  address you typed while the game streams, also when you share nothing. It then signs in with your token and
  the room's password or invite and **sends no game data at all**. The relay sees your IP address,
  and everyone in the room can see that you are there, with your Discord user id and the name the
  relay shows. It needs the plugin, an address, a room and a sign-in, as sharing does, but no data
  group.
- **One thing more is sent while you share the Pilot group**: whether you are incapacitated, down
  or dead, and for how long, so the team sees that you need help. It goes only while See my team is on too.
- **What comes in**: the fields each member chose to share (name, ship, hull, shields, fuel, health,
  place, whether they are down), the target the room called, and calls for help. The app shows at
  most 12 members. It also reads the room's **squads** (the names and types of the squads, which squad
  each member is in and who leads it), as the relay's web page stores them for the room; the app never
  writes them. Squads show only in the app and the in-game overlay, never on a stream, even with
  Show teammates on stream on.
- **It stays in memory.** Teammates' data is never written to a file, `config.toml`, a recording, the
  Activity log or a diagnostics report, and never goes to LAN view, a paired device, the telemetry
  bridge or the MCP server. It is gone when you switch See my team off, stop the stream or close the
  app. Alerts about teammates have fixed words with no name, ship or place, and only this PC shows
  them.
- **Need help** sends only when you press it: your star system and the name of the place you are at,
  never coordinates. It needs a connection that shares. The room sees it for a short time, then it ends by
  itself; a second press takes it back.
- **On a stream** the team parts are empty until you switch **Show teammates on stream** on for that
  one overlay source. Viewers then see your teammates' names, ships, hull, shields, fuel, health,
  whether they are down, that they called for help, and the called target. Where they are is never
  served to a stream. Ask your team before you switch it on.

Entering another relay address, or accepting a join link to another relay or room, switches See my
team off too.

## Things outside the app

- **Windows:** the window is drawn by Microsoft Edge WebView2, which Microsoft updates and which
  has its own diagnostic settings. The Microsoft Store collects install and crash data under
  Microsoft's privacy statement. The app cannot switch these off.
- **Linux:** the window shows only the app's own pages.

## Children

The app does not collect personal information from anyone, including children.

## Changes and contact

Changes to this policy are made in this file; its history is public at
<https://github.com/voidput/starorg-codex/commits/main/docs/privacy.md>. Questions: open an issue
at <https://github.com/voidput/starorg-codex/issues>.

StarOrg Codex is a fan-made tool. It is not affiliated with or endorsed by Cloud Imperium Games
or Roberts Space Industries.
