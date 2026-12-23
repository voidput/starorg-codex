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

An NPC's body can hold an item two ways (`via` in the MCP answer):

| Via | From | Chance |
|---|---|---|
| `worn` | Its loadout (`game-npc-loadouts`): suit, armour, weapons, grenades, medpens, and what the loadout puts in its inventory (a security pass in the backpack) | The loadout's estimate: even picks between options, gated options decided from the NPC's tags |
| `body` | Its actor loot table (`lootTable` on the record) | One pick of the table: slot share (or 1 for a priority slot) x chance to exist x an even pick in the slot's pool |

Only lootable actors count; test, template and feature-test actors, the player stand-in
(`DummyPlayer`), Arena Commander records (`_EA`) and body parts are left out.

## Inventory items: the security passes

A loadout can put items in an NPC's inventory: entries with no port, inside the backpack. The
extractor keeps every one whose item record it knows, in the `Carried` slot (`slot_of` in
`domains/npc_loadouts.rs`); cosmetic and unlootable items are still left out. On LIVE 5.0 that
adds the security passes (`Security Pass Lvl. 01/02/03`) and nothing else that was missing: the
elite combatants `V2_Combatant_<side>_<role>_Elite_DoorAccessKeycard_<gang>[_MediumSec|_HighSec]`
pick one loadout group by a tag on their record (one tag per level), and that group puts the
pass of that level in the backpack. Tag gating is the same as for any other loadout group, so
each NPC carries exactly the pass of its level.

## Groups

Hundreds of near-identical NPC records collapse into a few groups
(`starorg_gamedata::query::npc_who`, `starorg_mcp::carried`):

1. **Combatant gangs.** A record named `V2_Combatant_<Criminal|Lawful>_<role words>_<gang>`
   belongs to the gang or company its last word names. Variant words after it (`HighSec`,
   `DefendAreaAssignable`) are stripped while the record without them exists too, so no list of
   gangs or variants is kept. A `Generic...` gang is its side's own label: `Outlaws` or
   `Security`. Others are named through the string table's `<word>_RepUI_Name` when it has
   one, else the word split (`FirstLegion` -> `First Legion`).
2. **Ground-combat enemies** named `PU_Human_Enemy_GroundCombat_NPC_<gang>_<role>` belong to
   the gang of their first word. It is named the same way, then by a string-table name or a
   faction spelt as the word (`CitizensforProsperity` -> `Citizens for Prosperity`); an
   acronym stays as it is; `pyro_outlaw`, `Security_Unlawful` and `GenericCriminal` are
   `Outlaws`, `Security_Lawful` is `Security`; a single word nothing names is
   `Hostile NPCs`.
3. **Everyone else** by faction (`Criminals`, `Nine Tails`), else by what they do (`Pilots`,
   `Mission givers`; fighters with nothing else to go by are `Hostile NPCs`), else
   `Other NPCs`. The civilian factions hold enemies too (security forces, raiders): only
   their town NPCs are `Civilians`, the rest go by what they do. No group is ever called
   `No faction`. A mission giver named `...RegenBoss` is a mission giver, not a boss.
4. **One group per name.** A faction and a gang of the same name (the `Nine Tails` faction
   and the `Nine Tails` combatants) are one group, with the gang's side; its records, chance
   and counts are merged.
5. **Town NPCs** are, by their record's words, populace, civilian archetypes (their pilots
   too), city archetypes that do not fight (city guards, a surgeon), civilians by wealth
   (`V2_Male_LowWealth_...`), and civilians, shop and bar staff, workers and mission givers,
   outside any gang. The role words count only when the record's faction is not a hostile one
   (Criminals, Nine Tails, Headhunters, Rough & Ready, XenoThreat, ...) and its words do not
   say outlaw, criminal or pirate: a gang's cook or engineer still fights. Town NPCs count in
   their group, but the in-game line reads only the group's other records (`outsideTown` in
   the answer; `town` when only they carry the item).

Outlaw groups (and every non-security group) come before security ones, then best chance
first. A group's chance is the best of its records that carry the item; the answer also says
how many of its records carry it (`npcs` of `of`) and whether they differ (`upTo`).

## The in-game line

The `Carried by:` line shows up to 12 groups and counts the rest:

- town NPCs are left out, so a city civilian's shirt gets no WHERE TO GET block from this
  line; a group that has both reads only its other records (chance, counts, `up to`);
- a group whose best chance is under 1% is left out; an item whose every group is under that
  gets no line;
- a line alone (an item with no shop, loot or other line) makes a WHERE TO GET block only
  when its best chance is at least 25% for clothing (and items of no known type) and 10% for
  armour, weapons and the rest; an item that has a block anyway keeps the 1% floor;
- Normal names the groups only. Detailed marks a security company and, when only part of
  the group's records (NPC types) carry the item, how many: `First Legion (5 of 28 types)`,
  `Covalex (security, 2 of 9 types)`. The chance follows only when it is under 100%, with
  `up to` when the records carry it at different chances: `Outlaws (3 of 12 types) · up to
  50%`. A group whose every record always carries it is just its name.

The MCP answer and the Loot screen keep every group, town NPCs included.

## Limits

- **No places.** No dataset ties an NPC to a place, mission or spawn point (spawns are runtime
  data), so no line, answer or row names where an NPC is met. `carriedBy.where` says so.
- **Odds are estimates.** The data gives no roll count for a body, so body odds may be a
  floor; loadout picks are assumed even.
- **Gangs depend on naming.** Only combatant records spell their gang; a record named another
  way falls back to its faction.
- **Needs the NPC loadouts.** Read game data and an apply extract them; a preview, the launch
  hooks and the MCP tools read only the cache (tools answer
  `carriedBy: {"unavailable": ...}` until they are cached). Hints built without them are
  complete: the apply says why in a note (`where to get: carried-by lines left out: ...`, in
  the CLI summary and the app's log), not a warning, and they are built again once the
  loadouts appear.

## Where it lives

- `crates/starorg-gamedata/src/domains/npc_loadouts.rs`: loadouts, inventory items (`slot_of`).
- `crates/starorg-gamedata/src/query/npc_who.rs`: combatant gangs and their names.
- `crates/starorg-mcp/src/carried.rs`: `Carriers` (grouping, floor, town NPCs, the MCP answer,
  the hints).
- `crates/starorg-mcp/src/loot.rs`: Loot screen rows and the source switches.
- `crates/starorg-core/src/enhance/obtain.rs`: the `Carried by:` line.
- Spec: [obtain hints, phase 5](plans/specs/obtain-hints.md).
