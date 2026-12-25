---
title: Next
tags: [docs, plans, next]
updated: 2026-11-27
---

# Next

M1–M4 shipped in 0.1.0–0.3.0 (apply core, hooks, GameData, enhancements, mission and blueprint
info, app screens, releases and the updater); see [CHANGELOG.md](../../../CHANGELOG.md).

- 2.1: an assistant drafts and edits cockpit designs over MCP; the player saves ([#158](https://github.com/voidput/starorg-codex/issues/158)) — [[specs/mcp-cockpit-designs]] ([plain](../specs/mcp-cockpit-designs.md))
- 2.1: a designer for whole stream overlays, with the cockpits' features ([#160](https://github.com/voidput/starorg-codex/issues/160)) — [[specs/overlay-designer]] ([plain](../specs/overlay-designer.md))
- In work for 2.0: several telemetry displays (owner, 2026-12-24, tracking issue to be created): up to 3 display windows, each with a cockpit screen and monitor of its own, opened one at a time or as a saved set ([spec, section 7](../specs/telemetry-interactive-cockpit.md))
- Release after 0.3: drop the `starorg-strings` CLI alias (tarball link, zip copy, install-linux.sh link), the legacy hook markers and `starorg_core::legacy` folder migration ([decision](../../decisions/rename-to-starorg-codex.md)) (tracking issue to be created)
- StarOrg Tools sign-in and blueprint pull/push: built in the app, waiting for the host to enable sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
- Published dumps: Developer mode's Diff reads past LIVE builds (Settings -> Network -> "Download published LIVE builds for Diff"); the dataset cache also takes prebuilt datasets from a tag (per-dataset stamps, `starorg-mcp/src/prebuilt.rs`); apply still reads `Data.p4k` ([#15](https://github.com/voidput/starorg-codex/issues/15))
- Candidates from the sc-gamedata docs (2026-11-27, none started, tracking issues to be created): mission reputation requirements and rewards in MISSION DETAILS once sc-gamedata reads them (its cross-dataset-derivations D2); `game-ordnance` (racks, bombs, countermeasures) for the Missiles tab; `game-paints` ("fits" on paint items); law, consumables and containers data in item text (parsed today, shown only through MCP)
- Flight model blocks (draft spec, 2026-12-13, tracking issue to be created): ship boost values come from the parameter block of a flight model the game has switched off; fix with sc-gamedata's `game-ships@2`, this app's release first, gated on the in-game Gladius roll test ([spec](../specs/flight-model-blocks.md))
- Crafting data (draft spec, 2026-12-13, tracking issue to be created): new `blueprint` MCP tool for recipes, per-slot quality ranges and blueprint sources; phase 1 needs no new upstream data ([spec](../specs/crafting-data.md))
- Repair time in component text (idea from Discord, 2026-12-18, tracking issue to be created): built 2026-12-18, gates green, not committed: a `Self-repair: 91s` line (seconds only, and not in the name: owner's call 2026-12-18) in component stat blocks (new `[enhance]` key `repair_time`, on in Recommended and Everything, off in Minimal (since `OUTPUT_VERSION` 16): name it in the release notes; line `components.repair`), from `ItemResourceComponentParams.selfRepair` as `stats.selfRepairTime` / `selfRepairCount` / `selfRepairHealthRatio`; `GAMEDATA_SCHEMA` 10, `OUTPUT_VERSION` 14. Covers every component category with a stat block plus ship weapons and missile racks (PTU 5.0.205: all coolers, power plants, shields, quantum drives, radars; 231 of 240 ship weapons; tanks, racks and thrusters all read 120 s). Still open: check in game that `timeToRepair` is the time players mean, add the line to the app's line list, the user guide and spec 5.3. Optional in the name: tag element `repair` (`[MIL-S2-C-91s]`), in no preset, on only when a profile lists it in `tags.components.elements`; the app's tag builder does not offer it yet
- Telemetry relay (draft spec, 2026-12-18, tracking issue to be created): the app as a publisher for sc-tel-relay, with a user-typed relay address (no default), its own switch and a per-group choice of what is sent, all off; seven open questions first ([spec](../specs/telemetry-relay.md))
- Wikelo trades (draft spec, 2026-12-13, tracking issue to be created): new `wikelo` MCP tool and trade-aware `diff`, consuming the upstream `game-wikelo-trades` dataset in place of the local extractor ([spec](../specs/wikelo-trades.md))
- Navigation (`/showlocation` guidance), overlays over the game, Lab and Snares links both ways — [[specs/nav-game-overlay]] ([plain](../specs/nav-game-overlay.md))
