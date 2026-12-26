---
title: "Item text data: ordnance, paints, law, consumables and storage"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Item text data: ordnance, paints, law, consumables and storage

More lines in item descriptions from game data the app did not use there. Five kinds, each its
own `[enhance]` switch: **off** in Recommended and Minimal, **on** in Everything. Nothing here has
been checked in game yet.

## The lines

| Switch | Goes on | Lines |
|---|---|---|
| `ordnance` | stat blocks of bombs, racks, countermeasure launchers | `Arms after: 3s`, `Bomb slots: 2× S3`, `Launch delay: 0.13s`, `Flares: 48  \|  Lifetime: 8s`, `Chaff: 40`, `Cloud radius: ...  \|  Forms after: ...  \|  Lasts: ...` |
| `paint_ships` | paints | `Fits: <ships>` (12 names, then `+3 more`) |
| `law` | commodities | `Illegal in: <jurisdictions>`, `Controlled: 0.125 SCU limit in <jurisdictions>` |
| `consumables` | food, drink, medical items | `Restores: Hunger 21  \|  Thirst 6  \|  Health 100`, `Stun: 1500`, `Blood drug level: +15`, `Effects: Energizing (20 min)` |
| `containers` | armour, backpacks, clothing | `Storage: 1,500 µSCU` |

The ordnance lines sit in the stats block and follow the Missiles (bombs) and Components (racks,
launchers) switches. Line ids `components.launch_delay` and `components.countermeasures` can be
switched off on their own. The other four come after the description and its stats block, before
WHERE TO GET, under the new category `item-facts`.

## Rules

- What the stock text already says is left out: `NDR:` and `HEI:` (the game's own hunger and
  thirst values), effects it names, a carrying capacity of the same amount (stock also writes
  7,500 µSCU as `7.5 µSCU`). A different amount gets its line.
- Several items on one description key get a line only when they would all say the same.
- Drug effects the data calls masks (what a pen hides) have no name a player would know: left out.
- Law: only what each jurisdiction lists itself. Whether a place also follows its parent's laws
  (`respectsParentLaws`) is not worked out, so `Illegal in: UEE` does not name every UEE place.
- Vehicles without a real name (templates, drones) are not listed as fits.

## Data

- **Ordnance** is read with the other stat blocks (`starorg-data`, `GAMEDATA_SCHEMA` 13): bomb
  records without a missile record, `bombCount` / `bombSize` / `launchDelay` of racks, and the
  countermeasure of a launcher's ammunition. No `game-ordnance` dataset.
- **Paints**: `game-paints`, ported from sc-gamedata (`domains/paints.rs`). It reads the vehicle
  definition files in `Data.p4k` for the paint port's tags. Its manufacturers are not ported.
- **Law, consumables, storage**: the datasets the MCP server already reads (`game-law`,
  `game-consumables`, `game-armor`). `game-containers` lists containers without the item that
  holds them; `game-armor` has the resolved amount per item.
- `ObtainSource::facts` hands them to the generator (`starorg_mcp::facts`). An apply extracts only
  what its switches ask for. A preview reads the cache. The launch hooks leave what is not cached
  for later (warning kind `item-facts`), and the output goes stale until the background job or the
  next apply adds it. **Read game data** reads all four, so a switch turned on shows in the preview.
- `OUTPUT_VERSION` 22. New `[enhance]` keys: name all five in the release notes
  ([profile compatibility](../../release.md)).

## Decisions

Taken as defaults, for the owner to confirm:

1. Five switches: paints, law, consumables and storage under General > Item facts, ordnance on the
   Missiles page.
2. The storage switch is called `containers` in `profile.toml` and "storage" on screen.
3. Facts are plain lines without a header.
4. Self-repair keeps its preset values (on in Recommended and Everything, off in Minimal).

## Left

- In game: do the lines show in full on paints and commodities, and do the amounts match?
- A real `game-paints` extraction with this app: only its synthetic tests ran, and its memory
  use (1.9 GB, as the other domain that reads archive files) is an estimate.
- The first start with this version reads all game data once more: the vehicle definition files
  are a new input of the build fingerprint ([MCP server](../../mcp.md)).
