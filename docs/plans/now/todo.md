---
title: Now
tags: [docs, plans, now]
updated: 2026-12-27
---

# Now

Open items only; done work is in [CHANGELOG.md](../../../CHANGELOG.md) (2.0.0 is released, `main`
is pushed). Spec: [[specs/starorg-codex-v1]] ([plain](../specs/starorg-codex-v1.md)) and its
addendum [[specs/starorg-codex-v1-addendum]] ([plain](../specs/starorg-codex-v1-addendum.md)).

Release 2.2

- [ ] Dumper's Repo blueprint upload ([[specs/dumpers-repo-upload]], [plain](../specs/dumpers-repo-upload.md)): on `local/2.2` as a built-in plugin, off by default, under Settings > Add-ons > Plugins in the group "Other services and makers"; upstream took the `starorg-codex` app (dumpers_repo PR 542, its `third-party-blueprints` API; no app secret: upstream dropped it, PR 543). Owner: turn the plugin on, paste a `tp_` sync key from the site's Dumper Apps > StarOrg Codex page, upload, and check the blueprints show as acquired on dumpers-repo.com

Owner checks for what is on `local/2.2` (short, in a real install):

- [ ] Tester guide for the 2.1 test build: owner and testers run [[what-to-test-2.1]] ([plain](../../what-to-test-2.1.md)) on `StarOrg-Codex-2.2-test.AppImage` and report by block and step; its "Never seen in the real app yet" list goes first

- [ ] What changed this patch: after a game patch (two builds read), open Home, find the **What changed this patch** card, open a line for one of your ships and one of your blueprints and compare with the game — [[specs/patch-news]] ([plain](../specs/patch-news.md))
- [ ] Navigation over the game: pick a place on the Navigation page, turn on **Show my position over the game**, add the Navigation parts to the game overlay, type `/showlocation` in the game; the heading strip, Way to a place and radar show over the game. End guidance: the strip and Way to a place vanish. Set **Stop guiding when this close** (Settings > Add-ons > Plugins > Navigation) to 1 km and fly in: guidance ends by itself and the parts vanish — [[specs/nav-game-overlay]] ([plain](../specs/nav-game-overlay.md))
- [ ] Team parts when alone: with See my team on and a team part over the game and on a stream, sit alone in a relay room: nothing is drawn; a teammate joins: the parts show — [[specs/relay-party-fleet]] ([plain](../specs/relay-party-fleet.md))
- [ ] Sidebar: drag its right edge wider and narrower, double-click the edge (default width), restart (width kept); press the cog at the bottom of the sidebar: Settings opens
- [ ] Timers page: Game data > Timers; line the hangar up with the doors in game (Just opened / Just closed), start a printer countdown, turn an alert on and press Test, then let one fire with Live telemetry off — [[specs/v21-timers-sounds-links]] ([plain](../specs/v21-timers-sounds-links.md))

- [ ] Designer for whole stream overlays ([#160](https://github.com/voidput/starorg-codex/issues/160)): built with sharing, packs and assistant drafts; owner: a stream in OBS on Windows and Linux with a design added by **Add to OBS**, a run of some hours, a look at the editor in the app, and the owner's word on the choices table — [[specs/overlay-designer]] ([plain](../specs/overlay-designer.md))

- [ ] Sidebar groups by task ([[specs/cockpit-group]], [plain](../specs/cockpit-group.md)): on `local/2.2`; owner: fold a few groups, restart, and look at it at the default window size with everything on

- [ ] Ship deck map trial ([[specs/ship-deck-map]], [plain](../specs/ship-deck-map.md)): `dev deckmap` built on `feat/deck-map-trial`; owner, with the game closed: run it on a Carrack and a Constellation (commands in the spec's "As built" section), write down the time and peak memory, look at the SVGs, and answer the four questions there

- [ ] Injuries from Game.log ([[specs/telemetry-injuries]], [plain](../specs/telemetry-injuries.md)): on `local/2.2`; owner: with Read Game.log events on, get hurt in LIVE, check the Vitals panel and the cockpit line, the severe/moderate toast and voice, and that a respawn clears it. The `nav.*` signals (on `local/2.2`) are catalogue version 6

- [ ] Settings backup ([[specs/v2-settings-backup-plugin]], [plain](../specs/v2-settings-backup-plugin.md)): on `local/2.2`, off by default (tracking issue to be created). Owner: turn it on (Settings > Add-ons > Plugins), start and quit the game once and see two copies under Backups > Game settings; change a keybind, close the game, **Put this copy back**, check the old keybind is back, then press **Undo**

Release and Windows

- [ ] Windows tester (Q19) ([#9](https://github.com/voidput/starorg-codex/issues/9)); the release location (Q1) is settled: the repo is public and the update check's default works ([updates](../../updates.md#release-location-spec-q1))
- [ ] Windows tester runs [windows-test-checklist](../../windows-test-checklist.md) on a real install and files the report ([#9](https://github.com/voidput/starorg-codex/issues/9))
- [ ] Store build asks the Microsoft Store whether an update is waiting and offers Open Microsoft Store, never GitHub ([#110](https://github.com/voidput/starorg-codex/issues/110)); compile-checked in CI only: run the Store checks of [windows-test-checklist](../../windows-test-checklist.md) on a real Store install ([updates](../../updates.md#microsoft-store-build))
- [ ] Owner: delete the duplicate Partner Center app "StarOrgCodex" (identity `StarOrgLabs.StarOrgCodex`, never submitted). Keep "StarOrg Codex" (Store ID 9NWHZD6MLMLD, identity `StarOrgLabs.293108C0BE3BF`), which the repo variables MSIX_* / MS_STORE_* point at
- [ ] Project board: check that closed issues (#1–#8, #10–#15) are Done and #9, #18 match their state (#16, #17 closed 2026-11-17)

Apply, hooks and blueprints

- [ ] Blueprint names with quotes are not imported from Game.log: fixed (#119); owner checks after updating that the Model-K2 / Verdict variants show as owned ([#118](https://github.com/voidput/starorg-codex/issues/118))

- [ ] Blueprints received while the WHERE TO GET notes are applied are not imported from Game.log (the notice is written over several lines): fixed on `local/2.2`; owner checks after updating that Overrun Module and Deluge Module (HOTFIX, 2026-12-23) show as owned ([#188](https://github.com/voidput/starorg-codex/issues/188))

- [ ] "Added in" on Blueprints: owner checks the chips, New in filter and Added in sort against a real install with the index downloaded ([#112](https://github.com/voidput/starorg-codex/issues/112)) — [[specs/first-seen-version]] ([plain](../specs/first-seen-version.md))
- [ ] M1/M2 in-game checks (spec 13): owner plays a session with an applied LIVE file ([#10](https://github.com/voidput/starorg-codex/issues/10), [#14](https://github.com/voidput/starorg-codex/issues/14))
- [ ] Blueprints Plan materials: on `dev`; owner checks the sum of two or three LIVE blueprints against their in-game recipes — [[specs/blueprint-plan-materials]] ([plain](../specs/blueprint-plan-materials.md))
- [ ] Owner: replace the Smart Citizen block in the real `sc-prelaunch.sh` with `hook install` (agents never edit the real prefix) ([#11](https://github.com/voidput/starorg-codex/issues/11))

Fleet import and ship ordering (addendum §6)

- [ ] In-game checks (spec §13, Fleet rows): list sort (Q23), long vs short name (Q25), where the prefix shows, symbols ([#15](https://github.com/voidput/starorg-codex/issues/15))
- [ ] Owner: try an RSI+ export (`fleet import --dry-run`) and report store names that need aliases ([#15](https://github.com/voidput/starorg-codex/issues/15))

Developer mode (addendum §7)

- [ ] Owner: download two published LIVE builds on Datasets and compare them on Diff in the real app (rescoped 2026-11-17: dumps are Diff-only, apply reads Data.p4k; built on `feat/dump-diff`) ([#15](https://github.com/voidput/starorg-codex/issues/15))
- [ ] Owner: open a much-used record in the Explorer (a manufacturer, say) and its **Referenced by** card: note how long the first scan takes and the worker's memory ([#15](https://github.com/voidput/starorg-codex/issues/15))
- [ ] Owner: open Explorer on LIVE in the real app and try a type export ([#15](https://github.com/voidput/starorg-codex/issues/15))

Model export 3D print processing, experimental — [[specs/model-print]] ([plain](../specs/model-print.md))

- [ ] Owner: print a Skylark from `dev print-glb` output and report what the slicer says

Local MCP server, experimental (addendum §10)

- [ ] Owner: connect Claude Code / Claude Desktop to the app's server on a real install and try the tools ([#15](https://github.com/voidput/starorg-codex/issues/15))

Patch repos

- [ ] Official patch repo: CI checks every patch against the latest LIVE text ([#67](https://github.com/voidput/starorg-codex/issues/67))

Live telemetry page: more live info — [[specs/telemetry-xeon-port]] ([plain](../specs/telemetry-xeon-port.md))

- [ ] Owner: answer the spec's three open questions (tab rename, shard instance hash, `usage.json` switch) ([#103](https://github.com/voidput/starorg-codex/pull/103))

Telemetry display window (Xeneon Edge, touch) — [[specs/telemetry-display-window]] ([plain](../specs/telemetry-display-window.md))

- [ ] Second window for the Corsair Xeneon Edge, opened from the Live telemetry page ([#104](https://github.com/voidput/starorg-codex/issues/104)); owner: check it on the real panel (touch, fullscreen, Wayland placement)
- [ ] Windowed / Borderless / Fullscreen modes and borderless resize edges (owner ask 2026-12-21); owner: switch modes on KDE Wayland (reopen) and Windows (live), resize a borderless window from its edges with the mouse
- [ ] Actions page (shared with the LAN Actions tab), Start / Stop telemetry and compact Mute in the bar (owner ask 2026-12-21) — [[specs/telemetry-display-window]] ([plain](../specs/telemetry-display-window.md#actions-page-and-quick-buttons)); owner: press a few actions and a dangerous one (dialog) from the display on the real panel; review fixes in: the display window may call only its own commands (Rust guard, `display-commands.json`), a failed save of a device's "Allow actions" off still revokes, the bar's Start / Stop follows the cockpit and keeps the main window's channel, keyboard focus kept on a press, a short 1280x360 Actions page; owner: check the display still does everything on the real panel (Start, Stop, Mute, mode, passphrase, actions) now that other commands are refused

Stream overlay (OBS), in every shipped build from `feat/ship-lan-overlay` on (`overlay` in the app's `default`, off until the user turns it on) — [[specs/obs-overlay]] ([plain](../specs/obs-overlay.md))

- [ ] Stages 1-4 built on `feat/obs-overlay`, merged with #126; turned on for shipped builds on `feat/ship-lan-overlay` (stage 6, owner's yes 2026-12-22: "i need obs and lan released"). Owner: open a tracking issue, confirm the spec's "Decided by default" list, run stage 0 in a real OBS (Windows and Linux), then commit and open the PR. Review findings fixed (player objective, armistice alert, alert order, test alert queue, sample countdown, fit to the box, alert filter, port warning); decisions 28-35 added
- [ ] Sample data and Test alert by link (`starorg-codex://overlay/sample`, `sample-off`, `test-alert`) for the OBS plugin: on `dev`; opened through the system on Linux 2026-12-23 (`xdg-open` and the plugin's buttons, overlay on); left: Windows (`start`, the plugin in OBS on Windows) and the overlay off through the system ([#147](https://github.com/voidput/starorg-codex/issues/147))

Live telemetry: refinery done and ATC place hint — [[specs/telemetry-refinery-atc]] ([plain](../specs/telemetry-refinery-atc.md))

- [ ] Owner: confirm in game the refinery toast, the plural notice (UNVERIFIED) and the ATC hint at a few landing zones ([#106](https://github.com/voidput/starorg-codex/pull/106))

Live telemetry: the displayinfo line and this PC's fps — [[specs/telemetry-displayinfo]] ([plain](../specs/telemetry-displayinfo.md))

- [ ] Owner: confirm in game that `game.debug` arrives with the displayinfo line on (fps, frame and GPU time, shard; UNVERIFIED) and answer the spec's owner questions (fixed passphrase from the app)

LAN view actions and the paired-device list (owner ask 2026-12-21; committed on `local/all` in 888c364; the `lan` feature is in every shipped build from `feat/ship-lan-overlay` on, off until the user turns it on) — [[specs/telemetry-lan-view]] ([plain](../specs/telemetry-lan-view.md))

- [ ] Owner: review stage 5 (per-device "Allow actions", Actions tab on the device, "This device", alert banners), then try it from a real phone against the game

Interactive cockpit, stage 1: stateful buttons and the quick bar — [[specs/telemetry-interactive-cockpit]] ([plain](../specs/telemetry-interactive-cockpit.md))

- [ ] Owner: press a few quick-bar buttons in game from the main window, the display and a phone (state, SENT, a rollback "No change"), edit a bar, and check a dangerous action still asks on the PC and stays inert on the phone; left from stage 1's spec for later: the bar's "More" button, Mute at the bar's end, drag reordering, the `Cockpit.svelte` split over `lib/cockpit/model.ts` (spec sections 9 and 10); stages 2–6 shipped in part with 2.0 (panels, layouts, sharing, several displays), pop-outs and keep-on-top did not (panels, layouts, windows, sharing) not started

Alert sounds (the app and a paired LAN device) — [[specs/alert-sounds]] ([plain](../specs/alert-sounds.md))

- [ ] Per-alert sounds, volumes and Mute, own sound files, Game.log event sounds, display window sounds ([#114](https://github.com/voidput/starorg-codex/issues/114)); owner: listen on Windows (WebView2) and Linux (WebKitGTK), incl. an own Ogg and MP3
- [ ] Paired device: built (own sound files, its own volume, Mute and Critical only, sound without the PC playing too, no old or repeated alerts); owner: listen on a real phone and tablet, incl. an own Ogg on iOS ([#114](https://github.com/voidput/starorg-codex/issues/114))

Mission reputation of every faction — [[specs/mission-rep-all-factions]] ([plain](../specs/mission-rep-all-factions.md))

- [ ] Owner: check a guild-hall contract and a rival-loss contract in game with an applied LIVE file ([#107](https://github.com/voidput/starorg-codex/pull/107))

Live telemetry: find the game's port and passphrase — [[specs/telemetry-port-discovery]] ([plain](../specs/telemetry-port-discovery.md))

- [ ] Owner: run the spec's "How to check on a Windows PC" list and answer its owner questions
- [ ] Owner: check the port notice (Use / Keep) and Remember passphrase on Windows (spec steps 6 and 7, checklist §8b); relay terms question still open
- [ ] Owner, before 2.0: on a real relay, sign in with Discord from the installed Windows and Store builds, share, stop, sign out, open a join link (tests and renders used stand-ins on this PC only) — [[specs/telemetry-relay]] ([plain](../specs/telemetry-relay.md#as-a-plugin-built-2026-12-23)); paste the relay lines of `docs/store-listing.md` into the Store listing

Settings tree and Live telemetry quick settings — [[specs/settings-tree]] ([plain](../specs/settings-tree.md))

- [ ] Settings as a tree with Live telemetry as its own category, Telemetry settings on the Live page, the bridge's root page (on `dev`); owner: try the tree and the quick settings on a real install; after #120 and #115 merge, fill the spec's slots

Cockpit group in the sidebar — [[specs/cockpit-group]] ([plain](../specs/cockpit-group.md))

- [ ] Cockpit group (Live telemetry, Missions & stats, Sharing, Display window), on `dev`; owner: try it; check the display window's monitor pick on a multi-monitor desk and that an open display follows the page picked
- [ ] "Follow what I'm doing" (display window and Live telemetry page follow the game context; off by default), on `dev` — [[specs/telemetry-display-window]] ([plain](../specs/telemetry-display-window.md#follow-what-im-doing)); owner: try it in game (on foot, a seat, quantum, a ground vehicle, mining)

Mission reputation: per-faction title tag and affinity — [[specs/mission-rep-toggles]] ([plain](../specs/mission-rep-toggles.md))

- [ ] Owner: check in game a `[250 / 425 Rep]` title and an `Affinity (Faction):` line with an applied LIVE file, and confirm the 16 affinity-only (mission-giver) titles keep their tag from the affinity ([#117](https://github.com/voidput/starorg-codex/pull/117))

Refinery orders on the Mining tab — [[specs/refinery-orders]] ([plain](../specs/refinery-orders.md))

- [ ] Owner: add a real order with the refinery's time left and see it go READY from the Game.log notice while Live telemetry runs
- [ ] Later: next due order and READY count on the telemetry display (Edge tile) through the bridge (spec "Later")
Cockpit: the current ship in 3D — [[specs/cockpit-ship-model]] ([plain](../specs/cockpit-ship-model.md))

- [ ] Owner: open the Ship model card in a ship on a real install (cached and first export) and check that the game's class names find the right model for a few ships (variants, ground vehicles)

Look

- [ ] Ship maker theme (Appearance -> Ship maker: Auto): on `dev`; owner checks a ship of each styled maker in game against the reference sheet, light and dark, display window and phone — [[specs/maker-theme]] ([plain](../specs/maker-theme.md))

Apply

- [ ] Apply when the game closes (yellow header toggle while the game runs) and Settings -> Game -> "Always apply automatically when needed": on `dev`; owner queues an apply while playing and quits, then tries "Always" with a settings change and a launcher patch while the app runs, also with the window in the tray (review fixes applied: skip is not an attempt, Remove/Restore cancel the queue, Activity line when a queued apply does not run, unsaved-edits ask) — [[specs/apply-on-game-close]] ([plain](../specs/apply-on-game-close.md))

2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links — [[specs/v21-timers-sounds-links]] ([plain](../specs/v21-timers-sounds-links.md))

- [ ] Owner: publish `starorg-codex-designs`, confirm the Sedona voice
- [ ] 2.1: Open in Lab links ([#163](https://github.com/voidput/starorg-codex/issues/163)): ships, ores, missiles, armor and FPS weapons built; ship weapons wait for a Lab page that takes one in its address; owner: open a few of each from the app
- [ ] 2.1: missions show their place, a click opens the Lab map: on `dev`; owner: Read game data once, track a few contracts and open their places — [[specs/mission-places]] ([plain](../specs/mission-places.md))
- [ ] 2.1: Developer tools plugin (Developer mode before) and Show internal names: on `dev`; owner: update a 1.x settings folder with Developer mode on and check that Explorer and both exports stay on
- [ ] 2.1: ace pilot chance in the SPAWNS section: on `dev`; owner: Read game data once, apply, check a contract's text in game
- [ ] Downed flag and last reported injuries on the bridge (`/api/medical`, snapshot `medical`): on `local/2.2`; owner: with Read Game.log events on, get hurt in LIVE and read `/api/medical`; `downed` waits for a build that sends `ACTOR_DOWNED` ([#189](https://github.com/voidput/starorg-codex/issues/189))

- [ ] 2.1: refinery orders on the bridge ([#164](https://github.com/voidput/starorg-codex/issues/164)): on `dev`; owner: check it with real orders; next, the Edge mining tile reads `/api/refinery`
- [ ] 2.1: community packs in the app; Sedona's missing lines
- [ ] What goes in which release: [2.1, 2.2 and 2.3](../specs/v2-2-v2-3-roadmap.md)
- [ ] 2.1: Ctrl+K finds ships, missions, blueprints, items and settings: built; owner: try it on LIVE
- [ ] 2.2: hangar and contested-zone timers and their alerts: on `local/2.2` (Game data > Timers, `/api/timers`); owner check under Release 2.2. Left: the Designer element (being built on `feat/timer-daylight-parts`) and the 70 recorded voice lines (owner's OK on voice credits)
