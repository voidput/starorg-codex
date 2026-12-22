---
title: "Refinery orders: your work orders with a countdown, marked READY from Game.log"
tags: [docs, plans, specs]
status: active
updated: 2026-12-21
---

# Refinery orders

A **Refinery orders** card on the Mining tab: the player types in their own refinery work
orders (station, ores, a note, the time left the refinery shows) and sees a live countdown.
While Live telemetry runs with "Read Game.log events" on, the game's refinery notice marks the
station's orders READY. Branch `feat/refinery-orders`, from `origin/dev` `4299a99`.

Builds on [Live telemetry: refinery done](telemetry-refinery-atc.md) §1: the
`refinery_done` Game.log event (`data: { type: 'refinery_done', count, station }`), its alert
rule and the mock line already exist. No new backend, command or setting.

## Why the player types the orders

The game logs nothing when an order is placed, and the completion notice names the station
and a count, never the order. So the list is the player's own, and a notice can only say "this
many orders at this station are done".

## Behaviour

| Piece | Rule |
|---|---|
| Order | `{ id, station, ores, note, readyAtMs, createdMs, state: 'pending' \| 'ready' }` |
| Add | Station required; time left as whole hours (0 to 999) and minutes (0 to 59), not both 0; `readyAtMs = now + time left`. At most 100 orders |
| Edit | Station, ores, note in place. A changed time restarts the countdown from now and makes a READY order pending again; an untouched time keeps the countdown |
| Delete | Two clicks (ConfirmButton) |
| Status | `ready` (state), `due` (pending, time up: "Time up"), `running` (countdown `2h 05m`, `12m 05s`, `45s`); ticks once a second only while an order runs |
| Mark ready | Per row, by hand (the notice often comes only at login) |
| Clear finished | Removes READY and time-up orders |
| Sort | READY, time up, then running soonest first |
| Game.log notice | Marks the `count` soonest-due pending orders whose station matches (case ignored, trimmed) and that were created before the notice's log time |
| Same notice twice | A notice is remembered by `log time · station · count` (the event `seq` restarts with each reader), so a later view of the same 200 events, or a reader restart, marks nothing more. Kept: the newest 200 keys; stored only when a new notice comes |
| Old notices | A notice older than an order is not counted for it (one at the order's exact creation time is): a log read from its start replays old notices. A notice without a log time is skipped |
| Storage | `localStorage` `starorg.refinery.orders.v1` (orders) and `starorg.refinery.seen.v1` (applied notices); parsed defensively like `lib/collapse.ts` (bad JSON or a bad entry drops that entry, never throws); blocked storage keeps the list for the session |

Orders are not per channel: LIVE and PTU share the one list (the station name tells them apart
well enough; revisit if testers ask).

## Code

| Piece | Where |
|---|---|
| Pure logic: add, edit, delete, mark ready, status, time left text, Clear finished, sort, station suggestions, `applyRefineryEvents`, parse / read / write | `app/src/lib/refinery.ts` |
| Tests | `app/tests/refinery.test.ts` |
| `eventsKey` (changes with each new Game.log event), `orderLabel` (row buttons' accessible name: station, ores, time left), `fresh` (new notices in a call) | `app/src/lib/refinery.ts` |
| App-level store: the order list, the applied-notice list (in memory, written only when a new notice comes) and the Game.log watcher keyed on `eventsKey` | `app/src/lib/stores/refinery.svelte.ts` |
| Watcher start (`refinery.watch()` on mount, main window) | `app/src/App.svelte` |
| Card (form, list, countdown, Clear finished; shows and edits the store's list) | `app/src/components/commodities/RefineryOrdersCard.svelte` |
| Placement: one instance below every state of the Mining page (loading, list error, not read, no channel, ready), so reading the game data never remounts it | `app/src/components/screens/CommoditiesScreen.svelte` |
| Renders `mining-refinery`, `mining-refinery-read` | `app/scripts/render-screens.cjs` |

The store reads `telemetry.gamelog.events` from the shared telemetry store, on whichever
screen is open: the watcher is app-wide, not part of the card, because the Mining page and the
Live telemetry page are never shown together. That view exists only while the stream runs in
this app (the Live telemetry page is open, or the telemetry display window holds the stream);
leaving the Live telemetry page otherwise stops the stream and the marking. The view keeps the
newest 200 events of every kind, but the watcher sees each change of it (at most twice a
second), so a notice is applied while it is new. Nothing is sent anywhere.

## Later (not built)

- **Bridge exposure for an Edge tile.** The telemetry display (Xeneon Edge) and the local
  bridge could show the next due order and READY count. The orders live in the main window's
  `localStorage`, so the host would need them: either a small `refinery_orders` command that
  the store writes to (kept in the app's data folder) or a bridge field the main window pushes.
  Out of scope here: the display, bridge and LAN files are being reshaped by another stream.
- An optional toast or sound when a countdown reaches zero (today the game's own notice and the
  `refinery_done` rule cover "done").
- Per-channel lists, if testers mix LIVE and PTU orders.

## Checks

- `npm test` (incl. `tests/refinery.test.ts`), `npm run check`, `npm run build`.
- Rendered light and dark at 1280x800, 1200x780 and 1024x700.
- No Rust changed.

## Owner checks

- [ ] In game: place an order, add it here with the time shown, and see it go READY from the
  notice while Live telemetry runs (singular notice verified in logs; plural UNVERIFIED, see
  [telemetry-refinery-atc](telemetry-refinery-atc.md)).
