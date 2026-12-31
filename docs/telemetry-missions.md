---
title: "Live telemetry missions: contracts, cooldowns, earnings, server health and stats"
tags: [docs]
updated: 2026-12-20
---

# Live telemetry missions: contracts, cooldowns, earnings, server health and stats

The **Missions** switch (Settings > Add-ons > Live telemetry > Data and recording > More from Live
telemetry, under **Read Game.log events**; `[experimental] telemetry_missions`, off by
default) follows the contracts the channel's own `Game.log` names. It is a port of the
missions part of `sc-telemetry` (`sctelemetry/missions.py`, commit `9d74f91`). Plan and build
notes: [sc-telemetry port, track M](plans/specs/sc-telemetry-port.md). What is kept and what
is never kept: [privacy](privacy.md#live-telemetry-experimental-off-by-default).

Everything stays on this computer. The relay gets nothing of it. The telemetry bridge serves
the server health only.

## Where each part comes from

| Part | Source | Kept |
|---|---|---|
| Open contracts, recent runs, session counts | `Game.log` lines, parsed in `crates/starorg-telemetry/src/gamelog/missions.rs` | memory (at most 500 finished) |
| Mission history | contracts that ended, from `Game.log` and the older logs in `logbackups` | `<data>/telemetry/missions/runs.json`, 2000 rows and 1 MiB at most |
| Cooldowns | the history, the channel's game data, `[mission_cooldowns]` in `config.toml` | nothing: worked out on each look |
| Tracked contract, details, blueprint rewards | the latest live frame, the channel's game data, owned blueprints | nothing |
| Place of an open contract | its step or title, the channel's star map (`game-starmap`), strings and contracts | nothing |
| Earnings (wallet changes, payouts) | the live frames' wallet balance | memory, this server connection only |
| Server health | inventory requests, dropped connections and the hub link, from `Game.log` | memory |
| Mission stats | the shard history and the mission history files | nothing: worked out in the window |

The game's mission ids stay inside the parser module: each contract is known by `key`, 12
hex digits of the SHA-256 of its id. The player name of the end, comms and inventory lines is
never read. A contract's title is kept as the game wrote it and can name a player (a bounty
target): titles stay in memory, are never written to `runs.json` (one in an older file is
dropped when it is read), and a history row shows the contract's in-game title from game
data instead (`MissionsIndex::title_for`). The synthesised tracked row has no giver. The
wallet balance is used only to work out the next change; payouts are estimates (any rise
from 5 s before to 2 min after an own completed run counts), and the panel says so.

Steps: `ActiveMission.steps` lists the objectives Game.log named, in the order they came: the text of the
"New Objective" notice, whether it is a pickup or a drop-off, and the last state logged (`named` when none
was). The log never says how many are still to come. Phase markers and entries without an id are left
out. The texts stay in memory. The LAN view drops the steps; it serves the title and the current objective,
which can name a place. Of several open contracts with the title the game tracks, the frame's contract id or
its current objective tells which; when neither does, `tracked` is null. Control and format characters
(bidi overrides, zero-width) are taken out of every title and objective (`text::visible`).

Bounds: at most 200 open contracts (the oldest accept goes) and 64 objectives each; the
reader prunes stale ones at every poll. When Game.log has not been written for 5 minutes
(`CLOSED_LOG_AGE_MS`) and no fresh frame of the game's own stream comes, the panel's read and
`/api/missions` treat the game as closed (a crash logs no leave line): open contracts go, the
place is the menu, the health reads `unknown`. A `runs.json` that cannot be read is not
written over while the app runs, and Clear then fails and says so.

## The place of a contract

`missions/places.rs`, pure ([spec](plans/specs/mission-places.md)). `PlaceIndex::build` takes the
build's `game-starmap` document, stock strings and contracts; `annotate` puts `map` on each open
contract: up to three `places` (`name`, `record`, `system`) from the step, else the title, or `system`
when neither names one and game data gives the contract exactly one. The rules, each against a false match seen in real contract texts:

- whole words, letter case ignored, the longest name at a spot wins and uses up its words;
- only a name with exactly one star map entry, within the contract's systems when they are known;
  entries without a system (generic: "Salvage") never link and make a name they share ambiguous;
- a name the stock strings also write in small letters ("elsewhere"), one shorter than 4 letters,
  or one word shorter than 6 is skipped;
- a planet or moon that is a company too, an ordinary word or short counts only right after "on",
  "above", "near", "around", "orbiting" or "over" with nothing after it;
- the title of a contract that names a person (`~mission(TargetName)`) is not read;
- a name at the very end of a text cut at 120 characters is not trusted.

The index is built from cached data when a stream or replay starts and after **Read game data**, which
also reads `game-starmap`. `telemetry_missions` adds the places on each call. Not in `runs.json`, the
bridge, the relay or a stream overlay, and `lan/project.rs` takes `map` out for a paired device.

A press names the place (`LabTarget::Place` or `System`) and Rust builds the address from plain ids
(`starorg_core::lab::place`): channel, system and place, nothing else.

## Server health

`missions/health.rs`, the `health()` of the source without its `game.debug` terms (they are
left out until a real frame shows them):

- start at 100;
- inventory: with at least 8 requests in the last 5 minutes and 5 % or more failed, take off
  `min(60, pct * 2.5)`;
- backend hub link down: take off 20;
- connections dropped in the last hour: take off 25 if one is within 10 minutes, plus 10 for
  each, up to 3;
- level `unknown` when not on a Persistent Universe server and nothing dropped; otherwise
  `bad` under 50, `degraded` under 80, else `ok`;
- at most three reasons, each up to 60 characters.

No disconnect cause, shard name or address is kept. A new launch clears the hub link state;
the windows are measured from the log times of the results to the wall clock at each read
(the command and the bridge both).

## Older logs (backfill)

`missions/backfill.rs`, the same pattern as the shard history's backfill: with Missions on
and a channel source, the newest 40 files in `logbackups` are read once each, 4 MiB at a time,
one step per reader poll. A file over 128 MiB is cut there (runs open at the cut are dropped).
Each file gets a fresh session and missions fold, with the Clear watermark refreshed from the
history file before each step, so a cleared run never comes back. A file read is marked in
`runs.json` by its name and size only (`scanned`, at most 1000); a file that fails is tried 3
times. `MissionsView.backfill_pending` counts the files left; the panel shows it.

## The panels

On the Live telemetry page (section `missions` of `sectionPlan`, on the Missions and Session tabs):

- **Missions** (`components/telemetry/MissionsPanel.svelte`): a one-line health badge with
  its first reason and a button to the Session tab, open contracts (tracked mark, place with **Open on map**, details with
  respawn time, systems and item reward count, rewards), cooldowns
  (the latest time firm, the earliest marked as an estimate, never "available" before the
  latest; a timer with no latest, such as a `config.toml` entry with `cooldown_min` only,
  shows the estimate only), recent runs with payouts. Polled every 2 s while
  on screen and the window is shown; the cooldowns when the view or the history changed, or
  every 15 s. Game data has no contract time limits yet (spec step M1), so an open contract
  shows an end time only when the game tracks it. Each cooldown row carries its stage ("May be
  up" from the earliest time, "Up" from the latest; `readyStage`, the Rust
  `cooldowns::ready_stage`) and a window bar from the last end to the latest time with a tick
  at the earliest, with the same in words ("back between 14:05 and 14:20").
- **Session tab** (package C; tab id `events`): `SessionPanel.svelte` (This session) and
  `ServerPanel.svelte` (Server) above `EventsPanel.svelte`, fed by the screen's own
  `telemetry_missions` poll (2 s on this tab). `MissionsView.summary`
  (`gamelog::missions::summary`, memory only): `play_s` (to now, to the log's last line once
  the game is closed, to the leave's log time while at the menu after a leave or
  disconnect), `rate_h` (net per hour from 15 minutes), shards, disconnects, deaths
  (a corpse list then your respawn: `EventData::Respawned { died }`), blueprints (toast
  `Received Blueprint:`; names distinct, newest 3), own ships lost (level 2 or more) or
  disabled (level 1) from `EventData::VehicleDestroyed`, the last `RequestLocationInventory`
  place on a PU shard, an arena (`EventData::Arena` from the loading line's `EA_` rules: mode
  and map in words, deaths, ships lost), and a timeline of up to 60 entries (wallet changes of
  one kind within 2 s merged; accept and end only on a PU shard), sorted newest first.
  `MissionsView.net` (`health::ServerNet`): the live frame's `game.debug` ping, packet loss and
  server fps, kept from the last frame that carried them (about 4% of frames) for 30 s; they
  add UNVERIFIED health terms (fps under 10 / 5, ping from 200 / 400 ms, loss from 2 / 5 %).
  `Stint.instance`: SHA-256 of a `node_id=` uuid, first 12 hex digits (never the id), on the
  stint open without a disconnect or the next join within 5 s; `shardVisits` in
  `app/src/lib/session.ts` turns it into "Same server as ..." or "Replaced since your last
  visit". The timeline's Highlights / All switch is `timelineRows`. Mock: `gamelog::mock::
  summary_lines` and `arena_lines`; the browser preview's `?missions=bad` and `?missions=arena`.
- **Farming now** (`components/telemetry/FarmPanel.svelte`, first on the right, only with a
  row), from `telemetry_mission_cooldowns.farm` (`starorg_telemetry::gamelog::missions::farm`,
  pure). The farm session: your own runs, newest back, while the idle gap from a run's end to
  the next run's accept is at most 30 minutes (an open contract of yours keeps the newest gap
  open). Its earnings: measured payouts, else the contract's median payout of this app run
  ("includes estimates"), else unknown ("partial"); per hour from 15 minutes of session. A farm
  row: a contract completed at least twice since the session began (the last 3 hours without
  a session) that is open again or on cooldown; at most 4, most runs first; with the typical
  payout ("from N payouts seen this session"), running since or stage and window bar, and the
  last 5 runs. Memory only: no payout is written anywhere.
- **Quiet mode**: off a Persistent Universe server, or joined with no contract accepted or
  ended on this visit (`MissionSession.visit_touched`) and none open, the farm and the
  cooldowns hide behind one line with a "Show them" button that holds for the visit. The
  `contract_ready` alert ([alerts](telemetry-alerts.md)) never fires then.
- **Mission stats** (`components/telemetry/MissionStatsPanel.svelte`, beside Sessions): worked
  out by `missionStats` in `app/src/lib/missions.ts` from `telemetry_sessions` and
  `telemetry_mission_history`, no database. Totals, the last 14 local days, your own contracts
  (shared ones left out), regions and how stays ended. Reloaded when
  `MissionsView.history_rev` changes. Arena Commander matches and seat time are not counted.

## Bridge

`GET /api/missions` (with the bridge on) answers `{available: true, server: {health}}` while
the missions fold runs, otherwise `{available: false}`. That is what the OpenDeck server key
reads (`server.health.level` and `.score`). Nothing else of the missions is served;
`/api/missions/ship` and `/api/stats` stay `404` ([bridge](telemetry-bridge.md)).

## Browser mock

`npm run dev`, then `?screen=telemetry&telemetry=missions` (Game.log events, People, Shard
history and Missions on), with `&missions=empty`, `busy` (48 synthetic runs in the history),
`bad` (a bad server health) or `quiet` (no contract touched on this visit). The mock moves its
contract times and its farm (a courier run farmed and running, a delivery run cooling) to now.

## Not built yet

- Arena Commander sessions and seat time in the stats.
- The `game.debug` health terms and the shard name beside the health.
- Stats per shard or place; earnings per hour and typical payouts across app runs (need
  persisted payouts, decision 15's second switch). The farm's are of this app run only.
- Contract time limits and the abandon cooldown from game data (spec step M1).
