---
title: Next
tags: [docs, plans, next]
updated: 2026-12-28
---

# Next

M1–M4 shipped in 0.1.0–0.3.0 (apply core, hooks, GameData, enhancements, mission and blueprint
info, app screens, releases and the updater); see [CHANGELOG.md](../../../CHANGELOG.md).

- On `dev` for 2.1, trial on Windows left: an assistant drafts and edits cockpit designs over MCP; the player saves ([#158](https://github.com/voidput/starorg-codex/issues/158)) — [[specs/mcp-cockpit-designs]] ([plain](../specs/mcp-cockpit-designs.md))
- StarOrg Tools sign-in and blueprint pull/push: built in the app, waiting for the host to enable sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
- Ordnance, paints, law, food and storage lines in item text: built on `feat/item-text-ordnance-paints-law-22`, each its own switch (on in Everything). Left: check the lines in game, and one real `game-paints` read ([spec](../specs/item-text-data.md))
- Flight model blocks (active spec, tracking issue to be created): ship boost values come from the parameter block of a flight model the game has switched off; fix with sc-gamedata's `game-ships@2`, this app's release first, gated on the in-game Gladius roll test. Built before the gate on `feat/flight-model-schema-stamp` (2026-12-27): the `_schema` stamp on locally extracted files (no cache key changes, nothing extracted again) and `SCHEMA_CORRECTIONS` in both diffs, inert until a `@2` file exists; no served value changed. Left, after the gate: the Gladius roll test, upstream's `@2`, the ships domain replaced from it with `schemas: &[2]`, the `item` / `compare` notes, then the release ([spec](../specs/flight-model-blocks.md))
- Crafting data (active spec; tracking issue to be created): the `blueprint` MCP tool and the crafting list in `diff` are built. Left, waiting for sc-gamedata fields: starter blueprints, scenario rewards, fabricators, property units; and the owner's check of the choices in the spec ([spec](../specs/crafting-data.md))
- Repair time in component text: the line and its switch shipped (`repair_time`, #88). Left: check in game that `timeToRepair` is the time players mean, the app's line list, the tag builder's `repair` choice, the user guide
- Wikelo trades (active spec; tracking issue to be created): the `wikelo` MCP tool and the trade list in `diff` are built. Left, waiting for sc-gamedata fields: timers, locations, release flags on every trade; and the owner's check of the choices in the spec ([spec](../specs/wikelo-trades.md))
- Navigation, 2.2 (the page, places, `nav/go` links, live guidance, the cockpit parts and the parts over the game are built). Left: the check in the game (accuracy, which way the turn goes, the parts over the real game), Lab and Snares links both ways — [[specs/nav-game-overlay]] ([plain](../specs/nav-game-overlay.md))
- 2.1 (owner 2026-12-25, on `dev`): [ore targets](../specs/ore-targets.md) (blueprint plan -> Mining targets) and the [radial wheel](../specs/radial-wheel.md) element + wheel pack; owner checks both in the real app. 2.2: [on-foot HUD](../specs/on-foot-hud.md) needs no work (the On foot design has it); [ship deck map](../specs/ship-deck-map.md) spike (owner ask 2026-12-25); [party and fleet view on the relay](../specs/relay-party-fleet.md) (active spec, moved from 2.3 by the owner 2026-12-25; tracking issue to be created; no relay change: the app joins with `recv` or as a viewer; both steps built and on `local/2.2` (step 1 crate and backend, step 2 designer parts and settings); only the owner's checks are left: downed, revived and dead in game). Overview: [2.2 and 2.3](../specs/v2-2-v2-3-roadmap.md)
- 2.3, built on `feat/private-patch-repos-22` (2026-12-27): private patch repos with a fine-grained access token in the keyring ([#64](https://github.com/voidput/starorg-codex/issues/64)). Left: the owner's check with a real private repository and token, the keyring on a Microsoft Store install, the spec's open questions (expiry warning, shared tokens) — [[specs/private-patch-repos]] ([plain](../specs/private-patch-repos.md))
- 2.3 (specs active, brought up to date and verified 2026-12-28; [#199](https://github.com/voidput/starorg-codex/issues/199)): [plugin sandbox](../specs/plugin-sandbox.md) and the [relay plugin](../specs/relay-plugin.md): the telemetry relay leaves the app and is installed from GitHub; 2.1 and 2.2 keep it built in. Nothing is built. Phases A and B (S1 to S14, S18, S19) change no shipped build and may merge during 2.2; phase C is 2.3. First tasks, no owner input needed: S1 (`starorg-share`), S2 (engine), S3 (interface types), S4 (package reader), S7 (`starorg-plugin-net`). Owner first: the three repositories, the plugin signing key and its spare, hardware-key sign-in on the account, the Store answer; and Open 8 to 10 of the sandbox spec (room check in the host, rejoin by itself in 2.3, the unreleased room-id protocol).
- Plugins from a file (22.15 of the [plugin sandbox](../specs/plugin-sandbox.md)): anybody can install one since 2026-12-31. Left: a double click on a `.starorg` file opens the app with its review (file association in the installers and for the AppImage; the file must go the same way as a picked one).
- [Global keys](../specs/hotkeys.md): built 2026-12-30. Left: a real press with the game in front on KDE (Wayland), X11 and Windows.
- [Screen reader (OCR) that plugins extend](../specs/screen-reader.md): draft, four questions for the owner, then the trial of the reading engines.
- 2.3 (draft specs 2026-12-25, owner questions open): [ops calendar](../specs/ops-calendar.md) (needs a StarOrg ops API, perhaps through the Discord bot, and sign-in #18), [mining auto-read](../specs/mining-auto-read.md) (spec only; new `screen` permission in the threat model first)
- 2.3, from Stay On Target (AdobeWan AVS, MIT; owner 2026-12-29): the kind of place a jump ends at in the Jump view and the measured colours of seven maker looks are built on `feat/sot-ports`; being built: flight bindings read from the game's controls file, cockpit keep-clear zones with the player's field of view in the overlay editor. Owner: a jump to a station, a moon and a place on the ground in the game. **Later** (owner): live stick, throttle and pedal display (needs a safe-Rust axis reader on Windows and Linux), then the speed wall warning, which needs it

## 2.2 review findings left for 2.3

From the review of the first four fixes (2026-12-27), small:

- A window that first asks for the overlay's status after its thread stopped by a fault gets no status and never shows "Stopped"; only windows already listening do. `app/src-tauri/src/contract/game_overlay.rs:381`, `app/src-tauri/src/game_overlay/host.rs:255`. S
- The Need help key can say "Sign in to the relay again" for a moment while a token refresh is still running. `app/src-tauri/src/relay.rs` (`help_off`). S
- Copies taken before a restore by 2.2 name one channel only, so against the next copy they still list the whole shared `user/` as changed. Display only. `app/src-tauri/src/settings_backup/store.rs:384`. S

The 2.2 code review (2026-12-27) made 69 claims. Each was checked again against `local/2.3`
(`074d0690`) on 2026-12-27: 26 are fixed, 28 were still there (those left are below), 10 wait for the owner's word,
4 could not be settled from the code, 1 was wrong. The id in brackets is the claim's number in the
review; sizes are S (an hour or two), M (half a day to a day), L (more).

Not in `local/2.3` yet: `7b1aa7c3` on `local/2.2` (patch news: game data cached in another
schema is not taken as the build before). Merge `local/2.2` first.

### Timers

- The timers module says the alert texts in `data/timer-alerts.json` are also read by `scripts/voice_packs.py`, but the script never opens that file, so voice packs have no timer lines and the computer's voice speaks them. Wire the seven lines into the script (a dry run that prints the clips and the cost; no generation without the owner's OK), or correct the comment. `crates/starorg-core/src/timers.rs:17`, `scripts/voice_packs.py`. S [59-11]

### Patch news

- The kept build summaries are thrown away whenever the app's game data schema number changes. The rebuild from an older cache entry covers it only for schemas listed as summarising the same (`EARLIER_SCHEMA_FROM`, 11 to 13 today): after a schema bump that changes a value a summary reads, plus a game patch before the old build was read again, Home says "This is the first build of this channel the app has read" instead of what changed. Keep the summaries by their own version number only (a summary holds its own worked-out values), or convert them. `crates/starorg-core/src/patch_news.rs:503`, `crates/starorg-core/src/cache.rs` (`earlier_entry`). M [59-1]
- When the summary file cannot be written (too big, folder not writable) or the install has no id, the card says "The game data of this build is not read yet" and offers Read game data, which reads again and ends at the same card with no reason. Give this case its own text. `app/src-tauri/src/contract/real/patch_news.rs:308` and `:374`. S [59-5]

### Settings backup

- A copy is labelled "Game started" when the app, or the plugin, is started in the middle of a game session with Live telemetry streaming: the first reading of "game is running" counts as a start. Treat a first reading of "running" as already running. `app/src-tauri/src/plugins/settingsbackup/mod.rs:150` (`Game::signal`, `:79`). S [124-5]
- When a restore fails part way, taking it back fails too, and there was no copy from before, the app says "Everything is as it was" while a restored file is left in the game folder. Say that files were left behind. `app/src-tauri/src/settings_backup/restore.rs:351`. S [124-6]

### Overlay and Designer

- The tray's "Game overlay" item is ticked and can be clicked in states where the click does nothing (no overlay chosen, Live telemetry off, a missing library, a desktop that cannot). Grey it out with a short reason for each. `app/src-tauri/src/tray.rs:85`. S [91-5]
- An overlay that shows only alerts: after a short hide (alt-tab, the hide key) during an alert card's time, the window comes back empty for the rest of that time, with status "Showing". Forget the card's end time when the page is told to drop its cards. `app/src-tauri/src/game_overlay/host.rs:1342` (`rest`). S [91-6]

### Relay and team

- In a room of more than 12 members the squad headings, "ALPHA n", and My squad's UP and DOWN now show no numbers at all (`120530b2` took out the wrong ones), and a squad lead beyond the 12 rows handed on is not named. Count per squad in the relay client before the list is cut to 12 and hand the counts on. `crates/starorg-relay/src/team.rs` (`Book::team`), `app/src/lib/designer/team.ts:215` (`cutShort`). M [204-3]

### Other

- A player whose old folders from before 0.3 were already moved, with the old copy left behind, is still told to start version 2.0 "while the new folders are not there", which does not fit folders that are in use. (The never-moved case now stops the app before it creates anything, `f6ba42ce`.) For this case say only that the old folders can be deleted. `crates/starorg-core/src/old_folders.rs:140` (`notice`). S [0-5]

### Owner decisions

- Flight values: until the Gladius roll test is flown, should `item` and `compare` say that boost capacitor values are under review, or stay silent? (`crates/starorg-gamedata/src/domains/ships.rs:344` still reads the block of the switched-off flight model.) [0-1]
- Old folders: is 2.0 or 2.1 the last version that moves them? Either take the mover out of 2.1 too, or change "2.0" to "2.1" in the app's text, the docs and three tests (`crates/starorg-core/src/old_folders.rs:19`). [0-4]
- Navigation: should the cockpit strip and the parts over the game say "Arrived" after guidance ends by itself, or keep falling back to "Pick a destination" and nothing? And is 2 km the right stop distance while the position can be several km off, or should it be larger or off by default? (`app/src/lib/designer/nav.ts:62`) [32-3]
- Timers: should the offset field nudge the correction in use, or stay an absolute value against the built-in timing as now? (The hint now says it replaces a Just opened or Just closed fix, `3c3fb827`; `crates/starorg-core/src/timers.rs:439`.) [59-2]
- Patch news: may the "game data of this build is not read yet" card be hidden, or should it stay until the data is read? (`app/src/components/home/PatchNewsCard.svelte:100`) [59-4]
- Timers: should the vault alert stop by itself after some hours or cycles, or go on every 21 minutes until Clear, across restarts, as now? (`crates/starorg-core/src/timers.rs:632`) [59-6]
- Timers: when hangar alerts are turned on, or a warning time is raised, inside the warning window, should the warning come at once, or only from the next cycle as now? (`app/src-tauri/src/timers.rs:41`) [59-8]
- Game overlay: should End preview end only the preview, or also hide the live overlay while the game runs, as it does now? (`app/src-tauri/src/game_overlay/host.rs:899`) [91-2]
- Settings backup: should Undo also remove the files a restore added, or never delete, as now (then say so in the toast)? (`app/src/components/backups/SettingsRestoreDialog.svelte:80`) [124-7]
- Relay: may the app keep the status word (hostile, friendly) of targets that are not the called one, so the word shows when the host moves Priority to an existing target, or does every other entry stay dropped unread? (`crates/starorg-relay/src/team.rs:1118`) [204-1]

### Unsure

- After KWin restarts (or the app's KWin script is unloaded) the "which window is in front" watch may keep its last answer for ever, so the overlay stays hidden, or never hides, until the game restarts. The code has no check that the script is still loaded; whether a restarted KWin really loses it needs a test on KDE. `app/src-tauri/src/game_overlay/front/kwin.rs:173`. M [91-7]
- At app start the clean-up of stale KWin scripts runs on its own thread beside the overlay's and could unload the script the overlay just loaded. Timing dependent and never seen; needs a run with the game already up at app start. `app/src-tauri/src/game_overlay/desk.rs:375`. S [91-8]
- Windows, when no process list can be made: the rest of the app counts the game as running (pid 0) while the overlay drops pid 0 and waits for the game for ever. Needs a Windows machine where that happens, or a decision that it cannot. `app/src-tauri/src/game_overlay/desk.rs:267`. S [91-10]
- Overlay canvases under 1080 px on the short side (1280 x 720): new parts get smaller boxes while the type does not shrink, so labels may be squeezed or cut. Needs a look in the browser mock before a fix. `app/src/lib/designer/overlayDesigns.ts:351`. M [155-7]

Found wrong: the navigation estimate does not fly on with held speed when the stream stalls; a stale stream clears the ship values (`app/src-tauri/src/signal_feed.rs:149`), so no reading is passed on. [32-4]
