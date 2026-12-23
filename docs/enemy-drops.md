---
title: "Enemy drops: which NPCs carry an item, and how far the data goes"
tags: [docs]
updated: 2026-12-22
---

# Enemy drops: which NPCs carry an item, and how far the data goes

How StarOrg Codex works out which NPCs (enemies included) carry an item, for the WHERE TO GET
`Carried by:` line, the MCP `carriedBy` answer and the Loot screen's NPC rows. Everything comes
from the channel's game data; nothing is guessed from outside it.

## Sources

An NPC's body can hold an item three ways (`via` in the MCP answer):

| Via | From | Chance |
|---|---|---|
| `worn` | Its loadout (`game-npc-loadouts`): suit, armour, weapons, grenades, medpens | The loadout's estimate: even picks between options, gated options decided from the NPC's tags |
| `body` | Its actor loot table (`lootTable` on the record) | One pick of the table: slot share (or 1 for a priority slot) x chance to exist x an even pick in the slot's pool |
| `named` | A body-loot set its record's name spells, which its own table never rolls | As `body`, over the table that rolls the set; narrowed by a level word in the name |

Only lootable actors count; test, template and feature-test actors and body parts are left out.

## Named carries (inferred)

Some NPCs carry an item only by their name. On LIVE 5.0 the security passes
(`Security Pass Lvl. 01/02/03`) are rolled by a body-loot set (`V3LootArchetype_DoorAccessKeycard`)
that one actor table rolls in a priority slot, but no NPC record points at that table: the
elite NPCs named `V2_Combatant_<side>_<role>_Elite_DoorAccessKeycard_<gang>[_MediumSec|_HighSec]`
all use the generic actor table. The record's name is the only link.

`starorg_gamedata::query::carried` makes that link, for any set and any NPC:

1. Body-loot sets: every archetype an `_Actor_` table rolls whose entries name items by class.
   Its key is the name after `LootArchetype_` (`DoorAccessKeycard`). Sets only containers roll
   (`Clothing`, `Food`) never count, so a word in a name does not make an item body loot.
2. An actor carries a set when its class-name tokens hold the key (longest key wins) and its
   own table does not already roll that set.
3. Chance: the slot odds of the table that rolls the set (a priority slot: 1), times each
   entry's share (base passes: level 1 50%, level 2 35%, level 3 15%).
4. A level word: a token after the key whose run-together form sits in exactly one entry's
   name (`MediumSec` -> `Keycard medium sec`) narrows the carry to that entry at 100%.
5. Who: the tokens after the key and the level word (`FirstLegion`). Named through the
   string table's `<Token>_RepUI_Name` when it has one (`ShatteredBlade` -> `Shattered Blade`),
   else the words split (`FirstLegion` -> `First Legion`, `GenericOutlaws` -> `Generic
   Outlaws`). NPCs without a named carry are grouped by faction (`Criminals`, `Civilians`).

The MCP answer lists named carries as `via: named` with the assumption spelt out; the Loot
screen puts them in a `Carried (by its name)` slot marked `inferred from the NPC record's name`.

## Limits

- **No places.** No dataset ties an NPC to a place, mission or spawn point (spawns are runtime
  data), so no line, answer or row names where an NPC is met. `carriedBy.where` says so.
- **Odds are estimates.** The data gives no roll count for a body, so body odds may be a
  floor; worn-gear picks are assumed even; named carries assume the NPC rolls the set's table
  once, as the table's priority slot does.
- **Named carries depend on naming.** A renamed record or set breaks the link (the carry
  disappears; nothing wrong is added). A set whose key is also an ordinary word in NPC names
  would over-match; requiring an `_Actor_` table to roll it keeps that out on LIVE 5.0.
- **Needs the NPC loadouts.** Read game data or an apply reads them; tools never extract
  them, and the line is missing until they are cached.

## Where it lives

- `crates/starorg-gamedata/src/query/carried.rs`: named carries, `who_name`.
- `crates/starorg-mcp/src/carried.rs`: `Carriers` (grouping, caps, the MCP answer, the hints).
- `crates/starorg-mcp/src/loot.rs`: Loot screen rows and the source switches.
- `crates/starorg-core/src/enhance/obtain.rs`: the `Carried by:` line.
- Spec: [obtain hints, phase 5](plans/specs/obtain-hints.md).
