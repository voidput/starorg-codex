---
title: "Live telemetry missions: contracts, cooldowns, earnings, server health and stats"
tags: [docs]
updated: 2026-12-19
---

# Live telemetry missions: contracts, cooldowns, earnings, server health and stats

The **Missions** switch (Settings -> Advanced -> Experimental -> Live telemetry -> More from Live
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

Bounds: at most 200 open contracts (the oldest accept goes) and 64 objectives each; the
reader prunes stale ones at every poll. When Game.log has not been written for 5 minutes
(`CLOSED_LOG_AGE_MS`) and no fresh frame of the game's own stream comes, the panel's read and
`/api/missions` treat the game as closed (a crash logs no leave line): open contracts go, the
place is the menu, the health reads `unknown`. A `runs.json` that cannot be read is not
written over while the app runs, and Clear then fails and says so.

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

On the Live telemetry page (section `missions` of `sectionPlan`, after Events):

- **Missions** (`components/telemetry/MissionsPanel.svelte`): server and session (place,
  health badge and reasons, counts), open contracts (tracked mark, details, rewards), cooldowns
  (the latest time firm, the earliest marked as an estimate, never "available" before the
  latest; a timer with no latest, such as a `config.toml` entry with `cooldown_min` only,
  shows the estimate only), earnings this session (no balance; payouts marked as estimates),
  recent runs with payouts. Polled every 2 s while
  on screen and the window is shown; the cooldowns when the view or the history changed, or
  every 15 s. Game data has no contract time limits yet (spec step M1), so an open contract
  shows an end time only when the game tracks it.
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
history and Missions on), with `&missions=empty`, `busy` (48 synthetic runs in the history) or
`bad` (a bad server health). The mock moves its contract times to now.

## Not built yet

- Arena Commander sessions and seat time in the stats.
- The `game.debug` health terms and the shard name beside the health.
- Stats per shard or place; earnings per hour and typical payouts (need persisted payouts,
  decision 15's second switch).
- Contract time limits and the abandon cooldown from game data (spec step M1).
