---
title: "2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links"
tags: [docs, plans, specs]
status: active
updated: 2026-12-27
---

# 2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links

Owner picks, 2026-12-25. Built: 6 (all but ship weapons), 7 and 8. #158 (designs over MCP), #160 (overlay designer)
and the Dumper's Repo upload are 2.1 too and keep their own plans. The timers and their sounds
moved to 2.2 or later (owner, 2026-12-25): 2.1 keeps the rest of its scope.

## Scope

| # | Item | Release | Needs first |
|---|---|---|---|
| 1 | Contested-zone and executive hangar timers | 2.2+ | - |
| 2 | Timer sounds | 2.2+ | 1; owner's OK on the voice credits |
| 3 | Sedona: the 34 missing lines | 2.1 | owner confirms the ElevenLabs voice |
| 4 | Alert sounds on a paired phone or tablet (#114, remote stage) | 2.1 | - |
| 5 | Community packs listed in the app | 2.1 | `starorg-codex-designs` public; decision P1 |
| 6 | "Open in Lab" links | 2.1 | - |
| 7 | Refinery orders on the bridge | 2.1 | - |
| 8 | Ctrl+K finds items, ships, missions and settings | 2.2 | - |
| 9 | "What changed this patch" for own ships and blueprints | 2.2 | - |
| 10 | StarOrg Tools: next event, notifications, work orders, stockpile | 2.2 | SC-ORG-BOT scopes |

Not picked: `/v2` bridge API, Discord presence, WebAssembly plugins.

**As built (2026-12-27, on `local/2.2`):**

- Hangar and zone timers: the **Game data > Timers** page, with the hangar cycle, the countdowns and
  the vault door (section 1).
- Timer alerts: the seven alert ids, off until a timer's switch is on, with sound and a Test
  button (section 2).
- Bridge: `/api/timers` for other programs on this PC (section 1).
- What changed this patch: the Home card (section 8 to 10, [patch news](patch-news.md)).

**Left:**

- The timers as a Designer element: being built on `feat/timer-daylight-parts`.
- The 70 recorded voice lines: they wait for the owner's OK on the voice credits. Until then the
  computer's voice says them.

## 1. Timers

Port of the owner's own Stream Deck timer plugin to Rust. Pure functions of a clock value, tested
against that plugin's output over two full cycles.

- **Executive hangars:** about 65 min open, 120 min closed, on one fixed cycle. Five lights: open,
  one goes dark every 12 min; closed, one turns green every 24 min. Time to the next change.
- **Manual countdowns:** the plugin's presets (card printers, 30 min; the mine hole, 2 h) and a
  custom length. **Vault door:** open 1 min, closed 20 min, started by hand.
- **Correction:** offset in seconds, and Just opened / Just closed. A server restart can shift the
  cycle, so the screen always shows where the timing came from and how old it is.
- Values more than 5% away from 65 / 120 min are refused.
- Shown on a Timers page, as a Designer element, and on the local bridge.
- Works with Live telemetry off.

**Timing (T1):** built into the app, corrected by hand with Just opened / Just closed. No online
source, so the timers make no network request. A new game patch may need new built-in values.
Code or data taken from someone else's work keeps the notice its licence asks for
(`THIRD_PARTY_NOTICES.md`).

**As built (2026-12-26, branch `feat/hangar-timers-22`):**

- `starorg_core::timers`: the cycle, lights, correction, countdowns, vault door and which alerts
  come due, as pure functions of a clock value; checked against the Stream Deck plugin's own
  answers over two cycles (`tests/fixtures/timers-plugin.json`, `scripts/timers-fixture.cjs`).
  Built-in values read on patch 4.10.1.
- `contract/timers.rs`: `timers_get`, `timers_change` and `timers.json` beside `app.json` (a file
  from a newer version is never written over, a damaged one is kept aside). The display windows
  may read, only the main window changes.
- Page: **Game data > Timers** (`TimersScreen.svelte`, words in `lib/timers.ts`): hangar state,
  lights, where the timing comes from and how old it is, Just opened / Just closed / offset /
  Built-in timing; presets and up to 20 own countdowns; the vault door; the alert switches,
  warning leads and each alert's sound with Test.
- Bridge: `/api/timers` (docs/telemetry-bridge.md).
- Notice: exec.xyxyll.com (MIT) in `THIRD_PARTY_NOTICES.md` through `scripts/gen-notices.sh`.
- **Designer element, as built (2026-12-27, branch `feat/timer-daylight-parts`):** signal catalogue
  version 7 adds the family `timers.*` (23 signals, all plain): `timers.hangar` (closed / open) and
  `timers.hangar.at` (when it changes), `timers.vault` and `.at`, `timers.count`, and
  `timers.next1` to `next6` (`name`, `state` closed / open / running / ready / imploded, `at`), the
  vault and the started countdowns, the first to change first. `app/src-tauri/src/timers/signals.rs`
  publishes them on the signal bus from the timers themselves, on each change and at each due moment,
  so they work **with Live telemetry off** and reach the cockpit, paired devices, the game overlay,
  streams, rules and the bridge like any signal. Privacy (R19): a name is a built-in one (a preset,
  "Executive hangars", "Vault door"); an own countdown is published as "Own countdown, 45 min", never
  with the name the player typed. Element kind `timers` (`TimersElement.svelte`, words in
  `lib/designer/timersPart.ts`): name, state in this page's words ("Open, closes in 41:07", "Closed,
  opens in …", "12:05 left", "Ready", "Imploded"), the time counted down by the screen's clock between
  answers; `rows` 1 to 7, `started` leaves the hangars out. Built-in panels **Hangars and timers** and
  **Timers you started** (group Timers, "Runs with Live telemetry off"). No part condition: the timers
  have no on/off switch. Over the live game a part with nothing to show draws nothing. The PC's
  projection (`designer/panel_overlay.rs`) keeps `rows` and `started`. Not checked: over the real game
  and on a real device. A finished countdown stays listed as "Ready" until it is reset on the page.

## 2. Timer sounds

New alert ids, all silent until the user turns the timer's alerts on: `hangar_opening_soon`,
`hangar_open`, `hangar_closing` (leave now), `hangar_closed`, `zone_timer_soon`, `zone_timer_done`,
`vault_open`. They use the existing sound choices (tone, voice, own file), volume and Mute.
Timer alerts are not telemetry rules: they must fire with the stream off.

Voice: 7 lines for each of the 10 packs, 70 clips. Show the credit cost before generating; never
repeat a generation call. Until a pack has a line, the computer's voice says it.

**As built (2026-12-26):** the seven ids (`crates/starorg-core/data/timer-alerts.json`), each off
behind its timer's switch (hangar, countdowns, vault) on the Timers page. One thread in the app
(`app/src-tauri/src/timers.rs`) sleeps until the next one is due and sends it to every window as
`timer-alerts`, with its sound plan from the alert sound choices (by alert id, like a rule's own
choice); it needs no stream and ignores Notifications. The window plays it through the alert queue
with the volume, Mute and "critical only". An alert more than a minute late is dropped. **Not
done:** the 70 recorded lines (owner's OK on the voice credits); until then the computer's voice
says them.

## 3. Sedona

Has 10 of the 44 lines the other packs have. `alert-sounds.md` holds the rest until its voice is
confirmed. Record the 34 in the same style, then the "Adding a voice pack" checks.

## 4. Sounds on a paired device

Built: see `alert-sounds.md`, "Paired devices". Left: hear it on a real phone and tablet.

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
| ship | time to kill, missiles, fire targets |
| guided missile, torpedo | missiles, with it picked |
| armour, FPS weapon | FPS kit, with it worn or carried |
| ship weapon | none, see below |

LIVE and PTU only. First step: write down each page's query parameters and id format, and add a
test in `starorg-lab` that pins them. No link where the page cannot open on that record.

**Address forms** (read from the `starorg-lab` source, 2026-12-25; a test there is still to do):

- Missile: `ordnance.html?channel=live&attacker=&missile=<id>`. The id is the class name in lower
  case. The empty `attacker` matters: the page's default ship would swap a missile it cannot carry.
  The Lab lists guided `misl_` records only, so rockets and bombs get no link.
- Armour and FPS weapon: `kit.html?channel=live&k=<kit>`, the kit as JSON in base64url:
  `{"v":1,"ch":"live","armor":{"core":"<id>"}}` or `{"v":1,"ch":"live","guns":{"primary":{"id":"<id>"}}}`.
  Slots: undersuit, helmet, core, arms, legs, backpack; primary, sidearm (size 1 and not a `Gun`).
  A sidearm adds `s=` with `{"test":"sidearm"}` so the page tests that one.
- Ship weapon: **no page takes one in its address.** Time to kill reads a gun only from its whole
  shared state (`s=`), by display name, and that would replace the visitor's saved builds. It
  needs a parameter in the Lab first.

`lab_item` decides from the build's cached game data, by the Lab's own list rules, whether an item
has a page (`starorg_core::lab::item`). The button is on the blueprint detail, a shop item's
comparison, a loot item and the Explorer record.

**Chosen:** a kit link replaces the kit open in the Lab (its saved kits stay); the button's hint
says so.

## 7. Refinery on the bridge

Orders live in the main window's store today. Move them to a file the app owns, then serve station,
due time and READY. Send the route and JSON shape to the Edge mining tile.

## 8 to 10 (2.2)

- **Search (built 2026-12-25):** results in the existing palette, grouped, from datasets already
  loaded; it never starts an extraction. `palette_search` answers ships, missions, blueprints and,
  with the Developer tools on, item records from the cached game data (`starorg_core::palette`, one
  index per build), and items from the Shops and Loot screens' own indexes; settings are searched
  in the window. 150 ms after a key, two characters or more, 5 rows per group with the total.
  **Chosen:** a mission that awards blueprints opens in the Plan view, any other one opens its
  title in Strings, because no screen lists every mission; items are two groups (shops, loot), so
  each row opens one place; what is not read is a row with the way to read it.
- **What changed:** built as a Home card; its rules are in [patch news](patch-news.md).
- **StarOrg Tools:** read-only first. The app's token reaches the account, blueprints and hangar
  only. SC-ORG-BOT needs new routes on that list and a new consent text; people already signed in
  must consent again. Its own spec, in that repository.

## Order for 2.1

6, 7, 4, then 5 and 3 as their blockers clear. The timers (1) and their sounds (2) come after,
in 2.2 or later.
