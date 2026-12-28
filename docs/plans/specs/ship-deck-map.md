---
title: Ship deck map, opened from a key
tags: [docs, plans, specs]
status: draft
updated: 2026-12-27
---

# Ship deck map, opened from a key

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Asked by the owner 2026-12-25 with a picture of a
fan-made deck map of a large ship (decks listed on the left; markers for fire extinguishers,
fuses, toilets, medical stations and beds, terminals, components; fore, aft, port and starboard
marked). That map is someone else's hand-made art: none of its pictures, data or names are used.
Target: spike in 2.2, build in 2.3 if the spike says the game files can do it.

## What the player gets

On a big ship, a key (a designer button, a wheel slice, or a page key) opens **Deck map**: the
ship you are in, seen from above, one deck at a time, with markers by kind that can be turned on
and off. It shows on the display window (Xeneon Edge, tablet, LAN view), over the game through
the planned in-game overlay ([nav and in-game overlays](nav-game-overlay.md): `tools.starorg.game-overlay`
shows any design over the game), and, if the owner wants, as an OBS overlay source.

## What exists

- **Which ship:** the cockpit already knows it (`shipModelWhat` in `app/src/lib/shipmodel.ts`:
  the frame's `vehicle.state.class_name`, else the game context).
- **Geometry:** the model exporter (`crates/starorg-data/src/assets/model.rs`, StarBreaker
  `starbreaker_3d`) writes a ship with its interiors (`include_interior: true`, the full export;
  the Print shell leaves them out). Models need Developer mode today.
- **Item ports:** `game-ships` reads ports by name (`itemPortName`, `domains/ships.rs`), so
  components (power plants, coolers, shields, quantum drive) can be named; where they sit is not
  read yet.
- **Opening a view from a key:** the `page` element already moves to another page of a design
  without sending anything to the game, so "a key that opens the map" is a page key to a page
  holding a Deck map panel. Nothing new is needed for the trigger on the display window.

## What is not known (the spike answers it)

1. **Decks.** Can the interior geometry be cut into decks? Plan: floor faces (normal up) grouped
   by height; a deck is a band of heights with enough floor area. Check on a Carrack, an Idris
   (if in the files) and a Constellation.
2. **Markers.** Are fuse boxes, extinguishers, med beds, toilets and terminals placed entities in
   the ship's interior containers, with positions and class names that say what they are? If
   only some are, ship those kinds only.
3. **Component places:** the item port's helper position in the ship's frame.
4. **Size and speed:** an interior export of a big ship may take seconds and many MB. The map is
   made once per ship and build and cached (like datasets), never while flying.
5. **Developer mode:** the map needs the same file reading as model export. Ship the map
   without Developer mode, or keep it behind it?

## Shape if the spike passes

- **Data:** a new extractor `game-deckmaps`: per ship, decks (name or "Deck 1..n" bottom up,
  height band, 2D outline as simplified polygons in metres), markers (kind, deck, x, y), fore
  direction. Cached per build. No pictures stored, only vectors.
- **Element:** designer kind `deckmap` (view only, no actions): the current ship, a deck picker,
  marker filter chips, fore/aft/port/starboard labels. A ship without a map: "No deck map for
  this ship". Small ships (one deck, few markers) get none by a size rule.
- **Built-ins:** a **Deck map** panel and a page in the big-ship designs with a page key to it;
  a wheel slice can go there too once a wheel slice may be a page move (today slices are game
  actions only).
- **No position.** The game does not report where you stand inside a ship: no "you are here".

## Open (owner)

1. "Overlay" means which: the display window page (no new work for the trigger), the in-game
   overlay of [nav and in-game overlays](nav-game-overlay.md) (a key that shows and hides the map
   over the game: an app-side switch, not a game action; needs that window first), the OBS stream
   overlay, or all of them?
2. Developer mode required or not (see 5 above).
3. Which marker kinds matter most if the files only give some.
4. Big ships only (a size rule), or any ship with two or more decks?

## As built (trial command)

Built 2026-12-27 on `feat/deck-map-trial` (from `local/2.2`). Developer command only: no app
page, no Developer mode switch, no new dependency, no dataset cache key changed (the code is in
`starorg_data::deckmap`, outside the extraction modules `crates/starorg-mcp/build.rs` hashes).
First built on synthetic geometry only; tuned the same day against the owner's real Carrack
export (`fix/deck-map-real-ship-tuning`, numbers at the end).

**What it does.** `dev deckmap` exports the ship like `dev export-model`, but geometry only:
the hull, the interior containers and the items the loadout fits (seats, beds, doors), no
materials, no lights. Then:

1. Floor = triangles facing up (within 10 degrees); steeper up to 40 degrees = ramps, counted,
   never a deck. By default only the interior containers' triangles are used; when they hold
   no floor, all triangles (`--geometry auto|interior|all`).
2. Seen from above in 0.25 m cells, every surface that is not a wall is sampled; surfaces less
   than 5 cm apart in a cell are one (duplicates count once). A floor is **walkable** when the
   next surface above it is at least 1.8 m higher: table, bed and crate tops, stacked plates
   and the tops of lower rooms' ceilings drop out.
3. Deck levels are the peaks of walkable area by height (0.2 m bins, smoothed over 0.3 m),
   fullest first, each at least 2 m from the others. Walkable floor within 1.5 m of a level
   belongs to the nearest one; a level needs 8 m² (`--min-deck-area`) and 5 % of the largest,
   else its floor is loose (stairs, landings).
4. A level that lies mostly beside (at most 25 % over or under) a bigger level at most 4 m
   away is that deck's sub-level (the Carrack's cargo pods beside its vehicle bay). "Deck 1" is
   the lowest deck.
5. Each deck's walkable cells are its outline: cracks closed, patches and holes under 1 m²
   dropped, traced into rings (holes kept) and simplified to 0.3 m.
6. Markers are nodes whose name words say what they are (door, elevator, ladder, bed, seat,
   terminal, cargo, extinguisher, fuse, toilet, medical, locker); words of building parts and
   pieces (wall, floor, frame, beams, screen, anim, ...) never make one. One marker per object:
   not below another marker's node, not within 1 m of one of its kind. Item ports are the
   `hardpoint_*` nodes (power plant, cooler, shield, quantum drive and the like marked
   `component`). Each goes on the deck of the walkable floor under it (within 1 m across, up to
   3 m below), else the deck whose level is the highest below it.

**Owner run (game closed; about 4 GB free; a Linux path for the output):**

```sh
starorg-codex dev deckmap RSI_Constellation_Andromeda_GS --out ~/deckmap-trial --svg --keep-glb
starorg-codex dev deckmap ANVL_Carrack --out ~/deckmap-trial --svg --keep-glb
# Idris, if the files have it:
starorg-codex dev deckmap AEGS_Idris_M --out ~/deckmap-trial --svg
```

The Constellations were renamed in 4.10.197 (`RSI_Constellation_Andromeda` is now
`RSI_Constellation_Andromeda_GS`, see `crates/starorg-gamedata/README.md`); the first run used the
old name and failed with `no record`, which now suggests the `_GS` name. A name that does not
match: try the full record name or the GUID (`starorg-codex dev record
<name>` shows it). Each run prints the decks (level, floor area, markers), the marker counts,
the time taken and the peak memory, and writes into `~/deckmap-trial`:

- `<ship>-deckmap.json`: `ms` and `peak_rss` (bytes) for "size and speed"; `map.decks` (level,
  height range, outline rings in metres); `map.markers` (kind, node name, deck, position);
  `map.ports` (item port, deck, position); `map.other_names` (the interior node names that are
  no marker kind, most frequent first: what the files call things); `map.stats` (triangles,
  floor and ramp area, floor in no deck).
- `<ship>-deck1.svg`, `-deck2.svg`, ...: each deck from above, nose up (+y), markers as dots
  (hover for the node name), item ports as squares. Open them in a browser.
- `<ship>-deckmap.glb` (`--keep-glb`): the export, to rerun with other settings without the
  game files: `starorg-codex dev deckmap <ship> --glb ~/deckmap-trial/<ship>-deckmap.glb --out
  ~/deckmap-trial --svg --geometry all`.

Write down, for the Carrack and the Constellation: the seconds and GB printed on the last line,
whether the deck count and outlines look like the ship, which marker kinds show up (and which
names in `other_names` should have been markers), and whether the component ports sit where
the components are.

**Not known until that run:** whether StarBreaker names interior placements by their mesh in a
way the marker words catch (the trial assumes node or mesh names such as `door_*`, `bed_*`);
whether "fore" is +y in the export; whether interior floors are one-sided and face up; the
real time and memory (the memory guard assumed about three Print shells, 3.6 to 4.8 GB; now
one Print shell and a quarter, see the Carrack run below).

**The owner's four questions, plainly:**

1. Where should the map show: on the display window page (a page key, no new work), over the
   game in the in-game overlay window, in the OBS stream overlay, or all three?
2. May the deck map work without Developer mode turned on, or only with it (it reads the game
   files the same way model export does)?
3. If the files name only some kinds of things, which matter most: fire extinguishers, fuses,
   toilets, medical beds and beds, terminals, doors and elevators, cargo grids, components?
4. Only big ships (a size rule), or any ship with two or more decks?

**First real run, Carrack (2026-12-27, game closed, LOD 1).** Export 3.1 s, all 3.9 s, peak
1.42 GB: the same as its Print shell export (1.41-1.43 GB), so the memory guard now asks for
one Print shell and a quarter (Carrack 2.0 GB, was 4.8 GB). The GLB is 112 MB, 5,149,000
triangles (3,692,327 interior), 8,151 nodes.

| Carrack | First cut (single-linkage bands) | Tuned (walkable peaks) |
|---|---|---|
| Decks | 2: -15.00 (655 m²), -2.51 spanning -12.6 to 5.3 (7,323 m²) | 4: -11.77 with sub-level -15.01 (682 m²), -6.01 (1,110 m²), -2.00 (1,032 m²), 3.99 (262 m²) |
| Floor | 7,987 m² floor faces | 8,108 m² floor surfaces seen from above, 3,201 m² walkable, 114 m² loose |
| Markers | 1,211 (230 elevator, 214 medical, 225 cargo, 255 door) | 183 (80 door, 28 elevator, 19 seat, 13 locker, 9 fuse, 8 ladder, 7 extinguisher, 6 terminal, 4 medical, 3 bed, 3 cargo, 3 toilet) |
| Cutting only (`--glb`) | | 1.1 s, 0.47 GB |

What the data showed: exact duplicate floor triangles are negligible (2 m² of 7,990), but half
the up-facing area has no head room (crate and cargo-wall tops, under-floor plates, lower
ceilings' tops); walkable floor sits in clean bands 3 to 6 m apart, each spread over up to
1.5 m (raised and sunken rooms), joined only by stairs and landings, which chained the first
cut's bands. Interior containers are flat lists of meshes named after kit pieces
(`anvl_crk_cargo_wall_low_a`, `anvl_crk_lift_beams_mod`) and props (`medical_box__needle_a`);
objects are placements named by their geometry file (`.../doors/anvl_crk_door_single_window.cga`)
or attached items with a subtree (`door_rn_roomconnector_*`, `relay_demo_fuse`). No node carries
an entity class except the ship's root. +y is the nose (the bridge seats are at +y). Before/after pictures:
`scratchpad/shots/deckmap/` of the tuning session (not kept in the repo).
