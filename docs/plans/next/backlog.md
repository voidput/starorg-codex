---
title: Next
tags: [docs, plans, next]
updated: 2026-11-27
---

# Next

M1–M4 shipped in 0.1.0–0.3.0 (apply core, hooks, GameData, enhancements, mission and blueprint
info, app screens, releases and the updater); see [CHANGELOG.md](../../../CHANGELOG.md).

- Release after 0.3: drop the `starorg-strings` CLI alias (tarball link, zip copy, install-linux.sh link), the legacy hook markers and `starorg_core::legacy` folder migration ([decision](../../decisions/rename-to-starorg-codex.md)) (tracking issue to be created)
- StarOrg Tools sign-in and blueprint pull/push: built in the app, waiting for the host to enable sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
- Published dumps: Developer mode's Diff reads past LIVE builds (Settings -> Network -> "Download published LIVE builds for Diff"); the dataset cache also takes prebuilt datasets from a tag (per-dataset stamps, `starorg-mcp/src/prebuilt.rs`); apply still reads `Data.p4k` ([#15](https://github.com/voidput/starorg-codex/issues/15))
- Candidates from the sc-gamedata docs (2026-11-27, none started, tracking issues to be created): mission reputation requirements and rewards in MISSION DETAILS once sc-gamedata reads them (its cross-dataset-derivations D2); `game-ordnance` (racks, bombs, countermeasures) for the Missiles tab; `game-paints` ("fits" on paint items); law, consumables and containers data in item text (parsed today, shown only through MCP)
- Flight model blocks (draft spec, 2026-12-13, tracking issue to be created): ship boost values come from the parameter block of a flight model the game has switched off; fix with sc-gamedata's `game-ships@2`, this app's release first, gated on the in-game Gladius roll test ([spec](../specs/flight-model-blocks.md))
- Crafting data (draft spec, 2026-12-13, tracking issue to be created): new `blueprint` MCP tool for recipes, per-slot quality ranges and blueprint sources; phase 1 needs no new upstream data ([spec](../specs/crafting-data.md))
- Wikelo trades (draft spec, 2026-12-13, tracking issue to be created): new `wikelo` MCP tool and trade-aware `diff`, consuming the upstream `game-wikelo-trades` dataset in place of the local extractor ([spec](../specs/wikelo-trades.md))
