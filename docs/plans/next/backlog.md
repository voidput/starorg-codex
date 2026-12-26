---
title: Next
tags: [docs, plans, next]
updated: 2026-12-25
---

# Next

M1–M4 shipped in 0.1.0–0.3.0 (apply core, hooks, GameData, enhancements, mission and blueprint
info, app screens, releases and the updater); see [CHANGELOG.md](../../../CHANGELOG.md).

- On `dev` for 2.1, trial on Windows left: an assistant drafts and edits cockpit designs over MCP; the player saves ([#158](https://github.com/voidput/starorg-codex/issues/158)) — [[specs/mcp-cockpit-designs]] ([plain](../specs/mcp-cockpit-designs.md))
- 2.1: a designer for whole stream overlays, with the cockpits' features ([#160](https://github.com/voidput/starorg-codex/issues/160)) — [[specs/overlay-designer]] ([plain](../specs/overlay-designer.md))
- Release after 0.3: drop the `starorg-strings` CLI alias (tarball link, zip copy, install-linux.sh link), the legacy hook markers and `starorg_core::legacy` folder migration ([decision](../../decisions/rename-to-starorg-codex.md)) (tracking issue to be created)
- StarOrg Tools sign-in and blueprint pull/push: built in the app, waiting for the host to enable sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
- Candidates from the sc-gamedata docs (2026-11-27, none started, tracking issues to be created): `game-ordnance` (racks, bombs, countermeasures) for the Missiles tab; `game-paints` ("fits" on paint items); law, consumables and containers data in item text (parsed today, shown only through MCP)
- Flight model blocks (draft spec, 2026-12-13, tracking issue to be created): ship boost values come from the parameter block of a flight model the game has switched off; fix with sc-gamedata's `game-ships@2`, this app's release first, gated on the in-game Gladius roll test ([spec](../specs/flight-model-blocks.md))
- Crafting data (draft spec, 2026-12-13, tracking issue to be created): new `blueprint` MCP tool for recipes, per-slot quality ranges and blueprint sources; `item` already gives quality ranges (`crafted`); the recipe tool and sources are not built ([spec](../specs/crafting-data.md))
- Repair time in component text: the line and its switch shipped (`repair_time`, #88). Left: check in game that `timeToRepair` is the time players mean, the app's line list, the tag builder's `repair` choice, the user guide
- Wikelo trades (draft spec, 2026-12-13, tracking issue to be created): new `wikelo` MCP tool and trade-aware `diff` (the Wikelo screen and the contract trades are built, the tool and the diff are not), consuming the upstream `game-wikelo-trades` dataset in place of the local extractor ([spec](../specs/wikelo-trades.md))
- Navigation, 2.2 (the page, places, `nav/go` links, live guidance and the cockpit parts are built). Left: the check in the game (accuracy, which way the turn goes), overlays over the game, Snares links — [[specs/nav-game-overlay]] ([plain](../specs/nav-game-overlay.md))
- 2.1 (owner 2026-12-25, on `dev`): [ore targets](../specs/ore-targets.md) (blueprint plan -> Mining targets) and the [radial wheel](../specs/radial-wheel.md) element + wheel pack; owner checks both in the real app. 2.2: [on-foot HUD](../specs/on-foot-hud.md) needs no work (the On foot design has it); [ship deck map](../specs/ship-deck-map.md) spike (owner ask 2026-12-25). Overview: [2.2 and 2.3](../specs/v2-2-v2-3-roadmap.md)
- 2.3 (draft specs 2026-12-25, owner questions open): [ops calendar](../specs/ops-calendar.md) (needs a StarOrg ops API, perhaps through the Discord bot, and sign-in #18), [relay party fleet](../specs/relay-party-fleet.md) (needs a relay subscriber role), [mining auto-read](../specs/mining-auto-read.md) (spec only; new `screen` permission in the threat model first)
