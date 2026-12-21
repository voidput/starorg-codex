---
title: "Blueprints Plan: summed materials"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-21
---

# Blueprints Plan: summed materials

Part C ("Materials for the Plan's list") of the draft spec *Refinery ready event, break check and
Plan materials* (`refinery-break-plan-materials.md`, uncommitted on the
`refinery-break-hunting` branch when this was written), built on its own here. Branch
`feat/plan-materials` from `origin/dev` `4299a99`. Local only: nothing committed or pushed.

**Where the idea comes from.** A review of another fan companion app's feature list (closed
licence): features only. No code, data, wording or assets of it are used.

## What the player gets

Blueprints -> Plan, list **Blueprints**, nothing selected: under the list's summary,
**Everything you need** sums the raw materials of one craft of every listed blueprint the player
does not own. It is the Wikelo trade card (same ticks, picks, progress bar and Copy list) with
its own wording. Amounts only, no prices.

## Decisions (the source spec's open questions)

| Question | Decision |
|---|---|
| Recipe data: wait for [crafting data](crafting-data.md) phase 1, or read `game-blueprints` directly? | Read `game-blueprints` directly, through the Wikelo reader: it already walks a blueprint's first tier (choices, items made by other blueprints, minimum quality). No new dataset or field. |
| Owned blueprints: left out, or shown apart? | Left out. Maybe owned counts as not owned (as everywhere on the page). |
| Quality | Amounts only. A material keeps the highest "lowest quality" any listed blueprint asks for (the Wikelo rule); per-slot quality stays in the blueprint's detail. |

Also settled here:

- **Which blueprints:** the Plan list as it is (mode, search, filters), not owned, one blueprint
  each (a name-only row has no recipe). One craft each.
- **Which build:** the page's channel. A listed blueprint that channel's game data has no recipe
  for (another channel's blueprint under All channels, a name row) is counted under the card
  and left out of the sum.
- **Order:** SCU resources first, then items, each by name (a shopping list; Wikelo keeps recipe
  order).
- **Ticks and picks:** kept per install and channel on this PC (`starorg.bpplan.marks.v1:`),
  dropped when the build changes (the Wikelo rule, keyed on the build instead of a recipe
  fingerprint, because the list itself changes all the time). A pick is keyed by the blueprint,
  so it follows the blueprint when the list changes. At most 400 ticks and 400 picks are kept,
  newest last.
- **Loading and errors:** while a new list loads, the last sum of the channel stays, dimmed.
  An error shows only for the list asked for now (`planLoad` in `bpmaterials.ts`): after a
  failed refresh the old sum stays, dimmed, under the error; a newer list or another channel
  hides an older error. **Try again** asks again. Before the game data is read, **Read game
  data** runs the shared read in place (it warms the Wikelo index, which includes the
  blueprints).
- **Not in this step:** the source spec's link from a mineable material to **Mining -> By
  resource**; prices.

## How it is built

| Piece | Where |
|---|---|
| One craft of a blueprint by finder key (record id, or record short name), the Wikelo walk | `crates/starorg-mcp/src/wikelo.rs`: `WikeloScreen::blueprint_need`, `plan_materials`, `PlanMaterials`, `PlanCost`, `PLAN_DATASETS` (the recipe walk is factored into `recipe`; trades unchanged). Blueprints are held once as `Arc<BlueprintIn>`, shared by `makes` and `by_id`, so the extra index costs pointers, not copies |
| Cached index per build, no trades needed | `crates/starorg-mcp/src/tools.rs`: `plan_screen`, `plan_materials` |
| Command | `blueprint_materials(req: {target, keys}) -> BlueprintMaterials` (`missing` until Read game data); real backend, Rust mock (`mock_finder::materials`, made-up recipes for the mock catalogue), TS mock from the samples, per target channel (`mockMaterials` in `mock-finder.ts`: another channel's blueprint has no recipe, the build is the channel's) |
| The sum | `app/src/lib/bpmaterials.ts` on `tradePlan` of `app/src/lib/wikelo.ts`, which takes optional `roots` and `uses` (Wikelo calls it without them, unchanged); `listText` shared by both copy texts |
| UI | `app/src/components/blueprints/PlanMaterials.svelte` in `BlueprintPlan.svelte`; `wikelo/TotalsCard.svelte` takes `subtitle`, `note`, `idBase` (Wikelo's defaults unchanged) |

## Acceptance

- `cargo test -p starorg-mcp wikelo` (one craft each, a name row has no recipe, a choice stays
  a choice; one blueprint shared by every index, keyed by short name too) and the contract
  samples test pass.
- `node --test tests/bpmaterials.test.ts`: owned and name rows left out, sums and quality floor,
  no-recipe count, picks follow the blueprint, marks per channel and build, caps, blocked
  storage, plan options that only rename slots and "for" lines (the default output is pinned
  in `wikeloplan.test.ts`), the loading state (`planLoad`), and the per-channel TS mock.
- Renders `bp-plan-materials`, `bp-plan-materials-missing` and `bp-plan-materials-read`
  (render-blueprints.cjs), light
  and dark.

## Open

1. In-game check of one real list (the sum of two or three LIVE blueprints against their
   in-game recipes).
2. The Mining link per mineable material, once the Mining page can be opened at a resource.
