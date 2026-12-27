---
title: "What changed this patch, for your ships and blueprints"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# What changed this patch, for your ships and blueprints

Item 9 of [timers, sounds and links](v21-timers-sounds-links.md). After a new build of the channel
on screen, a card on Home lists what changed for the ships in the fleet and the blueprints the
player owns. Developer tools > Diff stays the full comparison.

## What is compared

| | Ships | Blueprints |
|---|---|---|
| Stats | cargo, crew, speeds, turn rates, shields, armour, weapon and missile damage, power, fuel, size | the made item's numbers (ship components, weapons, missiles) |
| Stock loadout | weapons, missiles, components, by name and count | - |
| Recipe | - | craft time, materials, least quality, "choose n of" slots (first tier, one craft) |
| Sources | - | missions that award it, with the odds the Blueprints page shows |
| Price | - | cheapest shop price of the made item, only from UEX files already on this PC |

A ship or blueprint that left the game files, or is new in them, is said as such.

## Where the data comes from

- Nothing is extracted or downloaded for this. It uses what **Read game data**, an apply or a screen
  already read. A build not read yet shows a line and the usual **Read game data** button.
- Each time the app has a build's game data in hand it keeps a summary of every ship and blueprint
  (the rows above, no text from the game except names and mission titles) in
  `patch-news/<install>-<CHANNEL>.json.gz` in the data folder. It needs no old dataset later.
- First run after an app update: when the old build's own game data is still in the cache, the
  summary is made from that. Otherwise the card says there is no earlier build to compare.
- **Cap:** three builds per channel, 4 MB on disk per channel. A summary over the cap is saved
  without the missions, then not at all. A build equal to its neighbour goes first.

## Rules

- **Compared with:** the build read last before the current one. When that one is the same for your
  ships and blueprints, the one before it: a small hotfix does not hide yesterday's patch. The card
  names both builds.
- Both sides go through the same summary, keyed by name, and are compared with the dataset diff
  (`starorg_core::dev::diff`). So order never counts. A stat, price or name only one build gives is
  not a change (a redacted or missing value), and rounding noise is dropped.
- A part one build did not have (recipes or missions not read) is left out and named on the card.
- Prices are player-reported and kept as they were when each build was read. Under 1% is dropped, and
  a price alone never picks the build to compare with.
- `patch_news::FACTS` is the version of these rules. Bump it when a kept value changes meaning; older
  summaries are then dropped rather than compared wrongly.

## Choices

| # | Question | Taken |
|---|---|---|
| N1 | Page or Home card | Home card, closed to one line per ship or blueprint; no new page |
| N2 | Whose blueprints | Every character of the channel (HOTFIX reads LIVE's), as "yours" |
| N3 | Which channel | The one on screen; each channel compares with its own earlier builds |
| N4 | Hiding it | **Hide until the next build**, per channel, on this PC |
| N5 | Nothing to compare | One plain line, which can be hidden the same way |

## Not in it

- Where a ship is sold, and its price: no data the app reads has them.
- Stats of armour pieces: the app's game data has none.
- What a material's quality does to the item, and tiers after the first.

## Command

`patch_news(req: ChannelRef) -> PatchNews`: `state` (`not-read`, `no-earlier`, `ready`), the two
builds, and per ship or blueprint its changes as text. Nothing is sent anywhere.

## As built (2026-12-26)

- **Core:** `starorg_core::patch_news` (summary, file, comparison), as above. `FACTS = 1`.
- **Noting:** the app notes a build whenever it has the game data in hand: `loaded` (any screen
  or apply that reads the current build) and the Blueprints catalogue read from the cache. Once
  per install, channel and cache key per run; the same build read again keeps its recipes.
- **Command:** `patch_news(req: ChannelRef) -> PatchNews` (`state`, `build`, `from`, `rows`,
  `ships`, `blueprints`, `not_compared`). `not-read` also covers a channel that is not set up,
  and a summary that could not be written. It never extracts: a build without cached game
  data is `not-read`.
- **Owned:** the fleet file's hulls, and every character's blueprint set plus the unattributed
  one of the channel's store (HOTFIX reads LIVE's), as stored: no log scan is started.
- **Recipes:** added to the current build's summary when `patch_news` is asked and the Plan
  materials (`game-blueprints`, read by **Read game data**) are cached for it: each top-level
  slot of one craft, a choice as its sorted options; nested recipes are not followed.
- **Card:** `PatchNewsCard.svelte` on Home under the four readings, for the channel on screen.
  One closed line per ship or blueprint (`<details>`), the change list inside. **Hide until the
  next build** per install and channel in the webview's storage (`lib/patchNews.ts`).
  `not-read` shows the usual **Read game data** button.

### Not built yet

- **Prices:** `Costs.prices` is never filled, so no price is compared and none is named as
  missing. Needs a cheapest-shop-price lookup by the made item from the cached UEX files.
- **Old build from the cache after an app update:** only the build the app reads is noted. A
  game update that lands before the first run of this version leaves no earlier build, and the
  card says "first build" until the next update. Taking it from an older cache entry needs a
  look through `cache/<install>/<CHANNEL>/` for entries other than the current key.
