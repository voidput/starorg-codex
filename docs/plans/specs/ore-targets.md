---
title: "Ore targets: from the Blueprints plan to Mining"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Ore targets: from the Blueprints plan to Mining

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.1 (owner, 2026-12-25: "we will send it in 2.1"). Builds on
[Plan materials](blueprint-plan-materials.md), which left "a link from a mineable material to
Mining" for later.

## What the player gets

- **Blueprints -> Plan, Everything you need:** a **Mine these** button adds every SCU resource of
  the sum that is not ticked to the mining targets, with the amount the plan needs. (A per-row
  toggle needs a row slot in the shared Wikelo `TotalsCard`: later.)
- **Mining:** a **Targets** card under the signature lookup: each target with its amount, where it comes from
  ("Plan" or "added here") and a remove button; **Clear** empties it. A **Targets only** switch
  chip filters the list to target resources. A target resource carries a crosshair mark in the
  list; its detail has an **Add to targets** / **Target** button.
- **Signature lookup:** an ore in a match that is a target is marked, so "is this rock worth it"
  is one glance.

## Decisions

| Question | Decision |
|---|---|
| Key | The resource's name, lowercased. Plan materials key a resource by its name (`wikelo.rs`, `"resource"` part); Mining keys by record (`ore:<key>` without one). A target matches a mineral whose name or refined name equals it, case ignored. |
| Scope | Per install and channel on this PC (`starorg.mining.targets.v1:<install>/<channel>`), like Plan marks. Not dropped on a new build: a resource name rarely changes, and a target that no longer matches shows "not in this build". |
| Amount | Optional. From the plan: the summed SCU (re-adding replaces it). Added on Mining: none. |
| Quality | The plan's highest `min_quality` is kept and shown ("quality 500+"); no filtering by it. |
| Limit | 100 targets, oldest dropped. |
| Sync | None: this PC only. No server, no MCP tool in this step. |

## How it is built

| Piece | Where |
|---|---|
| Pure logic: keys, matching, add/merge/remove, load/save with caps | `app/src/lib/miningTargets.ts` (+ unit tests) |
| Store, per channel scope | `app/src/lib/stores/miningTargets.svelte.ts` |
| Mine these | `components/blueprints/PlanMaterials.svelte` |
| Targets card, filter, marks | `components/commodities/MiningTargets.svelte`, `CommoditiesScreen.svelte`, `MiningDetailView.svelte`, `MiningSignature.svelte` |

## State (2026-12-25)

Built and on `dev` (2026-12-25): lib, store, Mine these, Targets card, Targets
only chip, list mark, detail button, scan mark. `npm run check` 0 errors, `npm test` green
(6 new tests in `tests/miningtargets.test.ts`). Not seen in a running app yet (the browser mock
serves no mining data without a full setup).

## Tests

- Unit: key normalising, match by name and refined name, merge keeps the larger quality and
  replaces a plan amount, cap drops oldest, bad storage reads as empty.
- Owner: in the real app, Plan a few blueprints, Mine these, check the Mining list and a scan.

## Open

- An MCP tool (`mining_targets`) so an assistant can read the list: later, with
  cockpit designs over MCP (2.1).
- A Mining -> By place hint "N of your targets spawn here": after this ships.
