---
title: "2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# 2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links

Owner picks, 2026-12-25. Nothing here is built. #158 (designs over MCP), #160 (overlay designer)
and the Dumper's Repo upload are 2.1 too and keep their own plans.

## Scope

| # | Item | Release | Needs first |
|---|---|---|---|
| 1 | Contested-zone and executive hangar timers | 2.1 | decision T1 |
| 2 | Timer sounds | 2.1 | 1; owner's OK on the voice credits |
| 3 | Sedona: the 34 missing lines | 2.1 | owner confirms the ElevenLabs voice |
| 4 | Alert sounds on a paired phone or tablet (#114, remote stage) | 2.1 | - |
| 5 | Community packs listed in the app | 2.1 | `starorg-codex-designs` public; decision P1 |
| 6 | "Open in Lab" links | 2.1 | - |
| 7 | Refinery orders on the bridge | 2.1 | - |
| 8 | Ctrl+K finds items, ships, missions and settings | 2.2 | - |
| 9 | "What changed this patch" for own ships and blueprints | 2.2 | - |
| 10 | StarOrg Tools: next event, notifications, work orders, stockpile | 2.2 | SC-ORG-BOT scopes |

Not picked: `/v2` bridge API, Discord presence, WebAssembly plugins.

## 1. Timers

Port of `cztimer-opendeck` (`plugin.js`; MIT, same owner) to Rust. Pure functions of a clock value,
tested against the plugin's own output over two full cycles.

- **Executive hangars:** about 65 min open, 120 min closed, on one fixed cycle. Five lights: open,
  one goes dark every 12 min; closed, one turns green every 24 min. Time to the next change.
- **Manual countdowns:** the plugin's presets (card printers, 30 min; the mine hole, 2 h) and a
  custom length. **Vault door:** open 1 min, closed 20 min, started by hand.
- **Correction:** offset in seconds, and Just opened / Just closed. A server restart can shift the
  cycle, so the screen always shows where the timing came from and how old it is.
- Values more than 5% away from 65 / 120 min are refused.
- Shown on a Timers page, as a Designer element, and on the local bridge.
- Works with Live telemetry off.

**T1 (open): where the cycle comes from.** The plugin asks cztimer.com, then exec.xyxyll.com, every
15 min. An app with many users should not do that to someone else's site unasked. Proposal: ship
built-in values plus manual sync; add the online source as a switch, off by default, after its
owner agrees. Credit both sites either way.

## 2. Timer sounds

New alert ids, all silent until the user turns the timer's alerts on: `hangar_opening_soon`,
`hangar_open`, `hangar_closing` (leave now), `hangar_closed`, `zone_timer_soon`, `zone_timer_done`,
`vault_open`. They use the existing sound choices (tone, voice, own file), volume and Mute.
Timer alerts are not telemetry rules: they must fire with the stream off.

Voice: 7 lines for each of the 10 packs, 70 clips. Show the credit cost before generating; never
repeat a generation call. Until a pack has a line, the computer's voice says it.

## 3. Sedona

Has 10 of the 44 lines the other packs have. `alert-sounds.md` holds the rest until its voice is
confirmed. Record the 34 in the same style, then the "Adding a voice pack" checks.

## 4. Sounds on a paired device

As written in `alert-sounds.md`, "Remote stage": authenticated file route by id, choices per
device, tap to enable (browsers block sound before a tap).

## 5. Community packs in the app

Read `catalogue.json`, show the list, download on click, check the SHA-256, then the existing pack
preview and consent. Installing still turns nothing on.

**P1 (open):** proposal is that opening the list is what fetches it, with nothing in the background.
The catalogue is empty today, so the three packs in `packs/` need entries first.

## 6. Open in Lab

Rust builds the address from a page and checked ids; the window never passes a URL. Move the map
link builder out of `starorg-mcp` (`labs_map`) so the app and the MCP server share it.

| From | Lab page |
|---|---|
| ore, place | map |
| ship | time to kill, repair |
| ship weapon, missile | time to kill, missiles |
| armour, FPS weapon | FPS kit |

LIVE and PTU only. First step: write down each page's query parameters and id format, and add a
test in `starorg-lab` that pins them. No link where the page cannot open on that record.

## 7. Refinery on the bridge

Orders live in the main window's store today. Move them to a file the app owns, then serve station,
due time and READY. Send the route and JSON shape to the Edge mining tile.

## 8 to 10 (2.2)

- **Search:** results in the existing palette, grouped, from datasets already loaded; it never
  starts an extraction.
- **What changed:** the existing Diff, filtered to own ships and blueprints, after a game update.
- **StarOrg Tools:** read-only first. The app's token reaches the account, blueprints and hangar
  only. SC-ORG-BOT needs new routes on that list and a new consent text; people already signed in
  must consent again. Its own spec, in that repository.

## Order for 2.1

6, 7, 1, 2, 4, then 5 and 3 as their blockers clear.
