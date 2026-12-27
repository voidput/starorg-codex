---
title: Next
tags: [docs, plans, next]
updated: 2026-12-27
---

# Next

M1–M4 shipped in 0.1.0–0.3.0 (apply core, hooks, GameData, enhancements, mission and blueprint
info, app screens, releases and the updater); see [CHANGELOG.md](../../../CHANGELOG.md).

- On `dev` for 2.1, trial on Windows left: an assistant drafts and edits cockpit designs over MCP; the player saves ([#158](https://github.com/voidput/starorg-codex/issues/158)) — [[specs/mcp-cockpit-designs]] ([plain](../specs/mcp-cockpit-designs.md))
- StarOrg Tools sign-in and blueprint pull/push: built in the app, waiting for the host to enable sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
- Ordnance, paints, law, food and storage lines in item text: built on `feat/item-text-ordnance-paints-law-22`, each its own switch (on in Everything). Left: check the lines in game, and one real `game-paints` read ([spec](../specs/item-text-data.md))
- Flight model blocks (active spec, tracking issue to be created): ship boost values come from the parameter block of a flight model the game has switched off; fix with sc-gamedata's `game-ships@2`, this app's release first, gated on the in-game Gladius roll test. Built before the gate on `feat/flight-model-schema-stamp` (2026-12-27): the `_schema` stamp on locally extracted files (no cache key changes, nothing extracted again) and `SCHEMA_CORRECTIONS` in both diffs, inert until a `@2` file exists; no served value changed. Left, after the gate: the Gladius roll test, upstream's `@2`, the ships domain replaced from it with `schemas: &[2]`, the `item` / `compare` notes, then the release ([spec](../specs/flight-model-blocks.md))
- Crafting data (active spec; tracking issue to be created): the `blueprint` MCP tool and the crafting list in `diff` are built. Left, waiting for sc-gamedata fields: starter blueprints, scenario rewards, fabricators, property units; and the owner's check of the choices in the spec ([spec](../specs/crafting-data.md))
- Repair time in component text: the line and its switch shipped (`repair_time`, #88). Left: check in game that `timeToRepair` is the time players mean, the app's line list, the tag builder's `repair` choice, the user guide
- Wikelo trades (active spec; tracking issue to be created): the `wikelo` MCP tool and the trade list in `diff` are built. Left, waiting for sc-gamedata fields: timers, locations, release flags on every trade; and the owner's check of the choices in the spec ([spec](../specs/wikelo-trades.md))
- Navigation, 2.2 (the page, places, `nav/go` links, live guidance, the cockpit parts and the parts over the game are built). Left: the check in the game (accuracy, which way the turn goes, the parts over the real game), Lab and Snares links both ways — [[specs/nav-game-overlay]] ([plain](../specs/nav-game-overlay.md))
- 2.1 (owner 2026-12-25, on `dev`): [ore targets](../specs/ore-targets.md) (blueprint plan -> Mining targets) and the [radial wheel](../specs/radial-wheel.md) element + wheel pack; owner checks both in the real app. 2.2: [on-foot HUD](../specs/on-foot-hud.md) needs no work (the On foot design has it); [ship deck map](../specs/ship-deck-map.md) spike (owner ask 2026-12-25); [party and fleet view on the relay](../specs/relay-party-fleet.md) (active spec, moved from 2.3 by the owner 2026-12-25; tracking issue to be created; no relay change: the app joins with `recv` or as a viewer; both steps built and on `local/2.2` (step 1 crate and backend, step 2 designer parts and settings); only the owner's checks are left: downed, revived and dead in game). Overview: [2.2 and 2.3](../specs/v2-2-v2-3-roadmap.md)
- 2.3, built on `feat/private-patch-repos-22` (2026-12-27): private patch repos with a fine-grained access token in the keyring ([#64](https://github.com/voidput/starorg-codex/issues/64)). Left: the owner's check with a real private repository and token, the keyring on a Microsoft Store install, the spec's open questions (expiry warning, shared tokens) — [[specs/private-patch-repos]] ([plain](../specs/private-patch-repos.md))
- 2.3 (draft specs 2026-12-25, owner questions open): [ops calendar](../specs/ops-calendar.md) (needs a StarOrg ops API, perhaps through the Discord bot, and sign-in #18), [mining auto-read](../specs/mining-auto-read.md) (spec only; new `screen` permission in the threat model first)
