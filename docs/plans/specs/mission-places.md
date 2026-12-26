---
title: "2.1 missions show their place and open the Lab map"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# 2.1 missions show their place and open the Lab map

Owner ask, 2026-12-25: tie missions to places where we can, and let a click open the StarOrg Lab map
there. Truth note: [telemetry-missions](../../telemetry-missions.md#the-place-of-a-contract).

## Decisions

1. **Never guess.** The place comes from the contract's current step, else its title, matched with the
   star map of the build. A name counts only when it belongs to exactly one entry. Sites the game makes
   up for a contract are in no map data and get nothing.
2. Two different places in one text: both, at most three, in text order.
3. No place, but exactly one star system in game data: a link to the system. Otherwise nothing.
4. The webview names the place; Rust builds the address (`LabTarget::Place`, `System`). It carries
   channel, system and place, nothing about the player.
5. Found on each read, kept nowhere: not in `runs.json`, the bridge, the relay or an overlay.
6. **A cockpit panel shows no title, step or place name.** That rule stays
   ([panel designer](v2-panel-designer.md)): the `map` element opens the place without naming it, and
   the *Current contract* panel has steps, time left and that key. Names on panels need the switch
   proposed there, and its security review.
7. A paired device gets no places (as for the place signals) and opens nothing on the PC: the element
   reads *On the PC* there. An overlay leaves it out.
8. A display window may call `open_lab`: it opens only Lab pages Rust builds from plain ids.

## Measured (LIVE 5.0.205)

Texts as they are in the game data, most with a placeholder (`~mission(Location)`) the game fills in:

| Texts | With a place | Wrong ones seen |
|---|---|---|
| 1,047 contract titles | 16 | 0 |
| 2,734 strings with "obj" in their key | 106 | 0 |
| 836 visible places with a system, each put into "Deliver the package to ..." | 679 | 0 |

A plain whole-word search gave 53 titles and 194 step texts, with false ones such as "Salvage" (a
generic entry), "Crusader control" (the company), "Green light", "Constantine Hurston" and "elsewhere".

Given up for that: names that are everyday words (Windfall, Endgame), short ones (Yela only as "on
Yela"), names several entries share, and a dozen places whose record id has a space or an apostrophe,
which a link cannot carry (Security Post Criska).

## Open

- Owner: read game data once on 2.1, track a few contracts and check their links in game.
- The Lab may lack a place the star map has (a hidden entry): its map then opens on the system.
- Places on a paired device, opened there: needs a decision on sending places to devices.
