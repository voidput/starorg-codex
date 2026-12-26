---
title: "Crafting data: recipes, quality and blueprint sources in the MCP server"
tags: [docs, plans, specs]
updated: 2026-12-25
status: active
---

# Crafting data: recipes, quality and blueprint sources in the MCP server

Game patch 5.0 makes crafting a main loop: blueprints, a bill of materials, craft time,
fabricators, and input material quality (0 to 1000) that changes the crafted item's stats.
This app extracts part of that today and its MCP server answers almost none of it. This spec
says what is there, what is dropped, and what to add. Partly built, see below.

## Built (2026-12-25)

On the data the local extractor and the published files already carry:

- `blueprint` (`crates/starorg-mcp/src/tools_recipes.rs`): recipe, craft time, materials with
  their sources, per-slot ranges and `atQuality`, the contracts that award it, `notStated`; list
  mode by `material` or `category`; `owned_by`. `query/craft.rs` holds the shared model
  (`recipe_slots`, `materials`, `recorded_at`).
- `diff`: the `crafting` list, `match` on names, the generator + contract key for `missions`,
  and fields only one build was read with left out of both sides (`notes`).
- `how_to_obtain`: `craftTimeSeconds`, and "names no source" in place of "no mission awards it".

Not built, because the data is not there yet (upstream phases 2 to 4): starter blueprints,
scenario rewards, fabricators and their times, the crafting rules, what `quantityMultiplier`
(shown as recorded) and `composition` do, property units, `game-item-obtain` rows. `where_mined` does not count the
blueprints an ore is used by; `blueprint` with `material` lists them.

Choices made with the proposed answer of an open question below, for the owner to confirm:

| Question | Built as |
|---|---|
| 1 markers or a schema bump | No bump. Presence of the field in the data decides, on each side of a diff too |
| 2 value at a quality | `quality` is there; `atQuality` names its basis and is empty outside every range |
| 3 combining slots | `blueprint` does not combine; it points at `crafted` in `item`, which is marked inferred |
| 4 property to stat | The property's name only |
| 5 no source in the data | "The game data read here names no source"; log history is not offered |
| 6 temporary blueprints | Left out |
| 7 `game-item-obtain` | Query-time joins through `obtain` kept |

**Upstream contract.** The extractor-side spec is `docs/plans/specs/crafting-data.md` in the
`sc-gamedata` checkout ("the upstream spec"; a draft of the same day, uncommitted there, read
in full on 2026-12-13). It extends `game-blueprints` with optional fields and top-level keys
and keeps the schema at `game-blueprints@1`: no new dataset, no bump. Dataset name, field names
and the schema version below are its; where the two specs disagree the upstream spec is right
and this one is corrected. It also owns the data side of item provenance (its "Item provenance
(owned here)"); Design 5 below is the codex side. The page spec is
`starorg-lab/docs/plans/specs/crafting-bom.md` (data gaps G1 to G7, model choices M1 to M10).

Not in the upstream spec, so still **to be aligned**: a dataset field for the two
`MissionModifier_TemporaryBlueprint` rows (upstream lists them as unread and publishes
nothing), and the choice between inline `modifiers[]` and an indexed `modifierSets[]`
(upstream's open question, decided from its `publish-dry`).

## Problem and users

Who asks the codex what, through an LLM client on the MCP server:

| Question | Answer today |
|---|---|
| "What do I need to craft X?" | **Missing.** `how_to_obtain` says a blueprint exists and which missions award it. No materials, amounts or time, although the dataset it loads has them. |
| "What does quality change on X, and by how much?" | **Missing.** The modifier ranges are in the records and in no dataset yet (upstream phase 1). |
| "Where does blueprint X drop?" | **Partly, and once misleading.** Missions are listed. A blueprint of the default selection answers "no mission in the data awards the blueprint", which is true and reads as "no source". |
| "Which fabricator makes it, how long there?" | **Missing.** Fabricator records are not read. |
| "What changed in crafting between builds?" | **Poor.** `diff` on `blueprints` works record by record but cannot say "this recipe now needs more Iron". |

The risk this spec is written around: a client that gets per-slot modifier ranges will be asked
"so what is my shield at quality 900?". 953 of 1,634 LIVE blueprints put the same property on
more than one slot, and the records do not say how slots combine. The server must hand over
what the records say and say plainly what they do not.

## What exists today

Checked on 2026-12-13 in this checkout (branch `feat/mission-rewards-details`, uncommitted work
in `tools.rs`, `obtain.rs`, `where_.rs` and others; line numbers are the working tree's).
Records were read from the upstream checkout's raw dumps: `.tmp/dcb-live` (counts equal
upstream's dataset doc for LIVE 4.10.201.48085) and `.tmp/dcb-ptu` (dumped 2026-11-27, **build
not stamped**; upstream's specs name it PTU 5.0.202.46035; 1,692 craft blueprints, so neither
the published 5.0.203.55743 with 1,704 nor Lab's 5.0.204.35660 with 1,712).

### Extracted and modelled

| What | file:line | Notes |
|---|---|---|
| Local extractor domain `game-blueprints` | `crates/starorg-gamedata/src/domains/blueprints.rs:388-545` | Writes `blueprints`, `rewardPools`, `resourceUse`, `byCategory`, `summary` (537-542). No `_schema`. |
| Cost tree | same file `:33-59`, `parse_cost` `:161-203` | `resource` (SCU, `minQuality`), `item` (count, `minQuality`), `choice` (`count`, `label`, `options`). **Never reads `context[]`**, where the quality modifiers are. |
| Tier | `:288-335` | Only `recipe.costs.craftTime` and `mandatoryCost`. `tiers[].research` and `recipe.results` are not read. Records without tiers (dismantle) are skipped (313-316). |
| Mission sources | `:229-286`, `:434-452` | `BlueprintRewards` under contract records, joined to `BlueprintPoolRecord`: `mission`, `contract`, `generator`, `pool`, `chance`, `weight`, `poolWeight`. |
| Domain tests | same file `:547-796` | Costs, choices, names, dismantle, rewards. Fixtures have no `context`. |
| Typed reader for tools | `crates/starorg-gamedata/src/query/obtain.rs:56-69` (`BlueprintLike`), `:43-52` (`RewardRef`) | Keeps `name`, `recordName`, `id`, `displayName`, `produces`, `rewardedBy{mission, contract, pool, chance}`. **Drops `tiers`, `category`, `weight`, `poolWeight`, `generator`.** |
| Resource quality | `crates/starorg-gamedata/src/domains/commodities.rs:387-402`; reader `query/quality.rs:51-56` | Distribution, place overrides, quantization. Served by `where_mined` only. |
| Refining settings | `crates/starorg-gamedata/src/domains/refining.rs:242` | `CraftingGlobalParams` is read for `refiningQualityUnitMultiplier`; its `defaultBlueprintSelection` is not. |
| App model (descriptions, blueprint finder) | `crates/starorg-core/src/model/missions.rs:255-283`; parser `crates/starorg-data/src/gamedata/missions.rs:388-435` | A **second parser** of the same records: `category`, `produces`, craft time per tier. No costs. |
| Description lines | `crates/starorg-core/src/enhance/obtain.rs:530-545` | "Craft: from blueprint, 1m 30s". No materials. |
| Dump acceptance | `crates/starorg-mcp/src/prebuilt.rs:206`, typed check `:180-182` | `game-blueprints`: `schemas: &[1]`, `verified: V200`, needs `blueprints`, `rewardPools`, `resourceUse`, `summary`. |
| Item provenance | `obtain` at `crates/starorg-gamedata/src/query/obtain.rs:1607` | Joins item-tags, loot, item-sources, blueprints, Wikelo trades and UEX at query time. `game-item-obtain` has no row in `DUMP_USE` and no local domain: this app does not read it. |
| Docs | `docs/mcp.md:74-75`, `:274`, `:339` | Tool rows, the `_schema` table, cost of local extraction (1.3 GB, 1.7 s). |

Upstream's copy of the domain is 100 lines longer (896 against 796) and differs in exactly one
thing: `missions[]` (the reverse of `rewardedBy`) and the `_schema` stamp. It does not read
`context[]` either. So the quality modifiers, fabricators, default selection and property names
are in **no** dataset today; the upstream spec's phases 1 to 3 add them.

`starorg-codex-patches` (sibling checkout): four name and description patches; nothing on
crafting.

### What the MCP server answers

| Tool | file:line | Crafting content |
|---|---|---|
| `how_to_obtain` | definition `crates/starorg-mcp/src/tools.rs:202-204`, code `:1245-1275`; rows from `query/where_.rs:202-212` | One `craft` row per blueprint: "blueprint <name>", detail "blueprint from <up to 3 missions>" or "no mission in the data awards the blueprint"; plus `blueprints[{name, record, owned}]`. |
| `mission` | definition `:216-218`, code `:1297-1375` | Contracts with the display names of blueprints they can award. No chance, no pool. |
| `where_mined` | definition `:189-191` | Quality range, overrides and shown values of an ore. Not linked to any recipe. |
| `diff` | definition `:264-266`, code `:1673`, `leaf_diff` `:1644-1671` | `blueprints` is a valid dataset. See Design 4. |
| `item`, `compare`, `search` | `:137`, `:232` | Nothing on crafting. The search index does not hold blueprints. |

Checked cases (recounted here from the two dumps unless a count is marked upstream's):

- **5CA 'Akura' shield** (`BP_CRAFT_SHLD_BEHR_S03_5CA_SCItem`). The cached file
  (`~/.cache/starorg-codex/mcp/LIVE/4.10.201.48085-1d4d4586/game-blueprints.json`, taken from
  dump `r8`) holds 780 s and three slots: Shell 1.2 SCU Iron, Field Array 1.9 SCU Corundum,
  Frequency Controller 170 Glacosite, each `minQuality` 1. None of it reaches a tool answer.
  The raw record also holds, per slot, a modifier with two linear ranges (Shell:
  `gpp_health_maxhealth` 0.8 at quality 0 to 1.0 at 500, 1.0 at 501 to 1.2 at 1000; Field
  Array and Frequency Controller: `gpp_shield_maxhealth` 0.9 to 1.0, 1.0 to 1.1 each, so this
  one recipe already has the same property on two slots). That is in no dataset.
- **Default blueprint selection.** `defaultBlueprintSelection.blueprintRecords` on LIVE lists 8
  craft blueprints (S-38 pistol and magazine, P4-AR and magazine, four Field Recon Suit parts)
  and the dismantle record. All 8 have no `rewardedBy`, so `how_to_obtain` says "no mission in
  the data awards the blueprint". Upstream publishes them as `starter`; that a new character
  owns them is read from the field's name, not tested in game.
- **Sources in the records.** Blueprint pools are referenced from `contracts/contractgenerator/`
  (the mission rewards read today) and from one scenario record,
  `contracts/contractscenarios/rox_scenarioprogress`: 25 pools as point-threshold tier rewards
  (`tierRewards[]{minPoints, blueprintPool[]}`, a path list and not a `BlueprintRewards`
  object, so nobody reads it; upstream phase 2 adds it as `scenarioRewards[]`). Two
  `MissionModifier_TemporaryBlueprint` entries (The Back Pocket) also point at a pool and are
  read by nobody. No loot table, shop or reputation record references a blueprint or a pool.
  931 of 1,634 LIVE blueprints have no mission row. Upstream's split of those: 25 scenario
  rewards, 8 in the default selection, 26 only in pools nothing references, **872 with no
  source in any record**.
- **How slots combine is not recorded.** The modifier struct
  (`CraftingGameplayPropertyModifierCommon`) has two fields, `gameplayPropertyRecord` and
  `valueRanges`; the context and list structs have none besides the list. No operator, no
  weight. LIVE: 4,237 modifier contexts on 1,569 blueprints, 5,783 modifiers, 24 distinct
  properties of 29 defined, 6,000 `..._Linear` ranges and 598 `..._LinearIntegerAdditive`;
  4,227 contexts sit on a slot and 10 on a leaf; 953 blueprints repeat a property across slots
  (PTU dump: 957 of 1,692).
- **Additive ranges are steps.** All 598 have the same value at both ends (0 sloped, both
  dumps): bands such as -1 / 0 / +1, all on `gpp_itemresource_powergeneration`.
- **490 modifiers have no range**: `valueRanges` is `[null]` (both dumps; 484 on
  `gpp_armor_damagemitigation` per upstream). Whether that is a real null is upstream's open
  question. Upstream writes them as `ranges: []`, `rangesNull: true`.
- **Two more context types** sit on cost nodes (upstream's table): a composition `Include` /
  `Exclude` on the root node and a `QuantityMultiplier` 1.15 on 3 resource leaves. Meanings not
  established.
- **`tiers[].research` and `recipe.results` carry nothing.** `research` is non-null on 937 LIVE
  tiers (942 in the PTU dump) and every one is `CraftingResearch {unlockRequirements: null,
  researchCosts: null}`; upstream closes G7 as empty and guards it with a test.
- **Fabricators** (`CrafterComponentParams`): 2 records on LIVE (standard, Alliance Aid), with
  no `baseCraftingTime` and no time modifiers; 4 in the PTU dump (plus Carrack and
  `drak_kit_01`, each `baseCraftingTime` 1.0, the two vehicle ones with a `timeMultiplier`
  0.7); 6 on 5.0.204.35660 per upstream and Lab (not read here). Which vehicles carry one is in
  the records (`hardpoint_fabricator` in the default loadout; upstream's `carriedBy[]`).

## Design

### 1. Data source

The same answer as the flight-model-blocks spec in this folder (its Design 1, option C, "one
producer"), for the same reason: the local copy drifts when changes are ported by hand, and
here it already has (no `missions[]`, no `_schema`).

- **Do not hand-port quality parsing into `crates/starorg-gamedata`.** The parsing is written
  once, upstream. This app replaces its `blueprints` domain wholesale with upstream's at the
  commit that has the upstream spec's phases 1 to 3, checked with `scripts/compare-gamedata.sh
  --domain game-blueprints` against the published file of the same build. When the crate
  dependency of the flight spec's step 2 exists, this domain comes with it and the copy goes.
- **Local extraction stays** ("an augment for speed, never a replacement",
  `prebuilt.rs:3-6`): this machine's PTU builds 5.0.204.35660 and 5.0.204.47090 have no
  published dump (newest upstream PTU data is 5.0.203.55743), and the CLI never downloads.
- **New inputs arrive with upstream's file**: one new filter,
  `**/entities/basebuilding/interactables/**` (fabricators); `crafting/craftedproperties` is
  already inside `**/crafting/**`; `prune` keeps `ResourceContainer` beside `AttachDef` on cost
  items. If upstream loads vehicle records for `carriedBy`, that is its choice (its open
  question) and its memory cost here: measure before release (the domain already needed
  pruning to get from 6.5 GB to 1.3 GB).
- **Stamp.** Local output carries `_schema: "game-blueprints@1"` (flight spec, phase 4).
- **Schema pin: by marker, since upstream does not bump.** The row at `prebuilt.rs:206` keeps
  `schemas: &[1]` (the flight spec bumps to `&[2]` only because upstream bumps `game-ships`;
  the rule in both is "follow upstream's version, and refuse files this app's code can not
  answer from"). `@1` will cover two shapes, so the shape is told by `needs`, which gains
  `summary.withModifiers`, `properties`, `rules` and `fabricators` (upstream's names; a marker
  as `summary.withAmmo` is for item-tags). `verified: V200` is dropped: the unstamped
  4.10.200.58746 file has none of them. The typed check reads the new `CraftBlueprint` (below)
  instead of `BlueprintLike`, so a file the tools cannot read is refused, not half-answered.
- **Release order.** App first, upstream publish second, as in the flight spec, but nothing
  here serves wrong data in the other order. An older app accepts a new-shape `@1` dump and
  ignores the new fields (`BlueprintLike` has no `deny_unknown_fields`; upstream's "effect:
  none while `@1`"). A new app that meets an old-shape dump refuses it by `needs` and extracts
  locally with the replaced domain, at about 1.3 GB (under the default 1.5 GB limit) until
  measured again. Two rules follow: the markers and the replaced domain land in the same
  release, and an older app's `diff` across a dump and a local file shows every blueprint
  changed (it has no corrections table, Design 4), which is the reason to keep the app first.
- **Sibling datasets stay as they are**: `game-commodities` (resource quality, `refinedBy`,
  `usedByBlueprints`) and `game-refining` are joined, not changed. `game-item-obtain`: see
  Design 5.

### 2. Model

Dataset shape, upstream's (its "Dataset design"; additions only, all optional):

```text
rules{ defaultCompositionQuality, refiningQualityUnitMultiplier,
       dismantle{ efficiency, timeSeconds, blacklistResources[], blacklistItems[] },
       starterBlueprints[] }
properties[]{ property, recordName, name, nameKey, unitKey, unitFormat,
              display[]{ type, scale? }, nameOverrides[]{ name, nameKey, itemTypes[] }, used }
fabricators[]{ class, name, nameKey, baseCraftingTime?, timeModifiers[]{ multiplier, categories[] }?,
               queues[]{ name, processTypes[], maxJobsInProgress, maxJobsWaiting, categories[] },
               carriedBy[] }
blueprints[].starter                      true on the default selection
blueprints[].composition                  "Exclude" when the root context says so
blueprints[].tiers[].costs[..]            any node may carry
    modifiers[]{ property, kind: "factor" | "additive",
                 ranges[]{ startQuality, endQuality, atStart, atEnd }, rangesNull? }
    choice nodes: slot, labelKey          item nodes: resource, containerMicroScu, randomQuality
    resource leaves: quantityMultiplier
scenarioRewards[]{ scenario, minPoints, pool }     upstream phase 2; placement is its open question
summary{ withModifiers, modifiers, modifiersWithoutRanges, propertiesUsed, fabricators, starter }
```

`baseCraftingTime` and `timeModifiers` are absent on LIVE (not in the records), never
zero-filled. No `stat` field on a property and no `combine` field anywhere: upstream publishes
neither because no record holds them.

Reader, in `crates/starorg-gamedata/src/query/craft.rs` (new; the `query` layer is this app's
own and stays so):

- `CraftBlueprint` (all of `BlueprintLike` plus `category`, `starter`, `composition`, `tiers`),
  `CraftTier`, `CostNode` (enum as the domain's `Cost`, plus the node fields above),
  `Modifier`, `QualityRange`, `Property`, `Fabricator`, `Rules`, `ScenarioReward`. `RewardRef`
  gains `generator`, `weight`, `pool_weight`. `BlueprintLike` stays as the narrow view `obtain`
  uses, or becomes an alias; `owned.rs:25` keeps working on name and id.
- Joins, all by fields that exist: `produces` to item-tags `className` (lower case);
  `resource` (on a resource node, and on an item node once upstream writes it) to
  `game-commodities` `resources[].name`; `item` cost to item-tags; `rewardedBy[].pool` and
  `scenarioRewards[].pool` to `rewardPools`; `category` to `fabricators[].queues[].categories`;
  `modifiers[].property` to `properties[].property`.
- Pure functions with unit tests: `materials(tier)` (totals per resource and item as recorded,
  `quantityMultiplier` **not** applied; `None` when a choice offers more options than its
  `count`: 3 nodes on LIVE, 4 on PTU per Lab); `range_at(modifier, q)` (the range containing
  `q`, or none).
- Not in the model, because no record states it: a combined modifier per property, a crafted
  stat value (no record links a `gpp_*` property to a stat field), time on a fabricator as one
  number, chance per completion as one number, a material's quality after refining.

The app model (`starorg_core::model::Blueprint`) and its second parser are not changed here.
Folding the two parsers into one is a follow-up (Open questions).

### 3. MCP tools

**New tool `blueprint`** ("Crafting blueprint"). Inputs: `item` (name, class or blueprint
record; fuzzy as elsewhere, `inexact` marker), or a list mode with `resource`, `category`,
`starter`, paged; `quality` (0 to 1000, optional); `owned_by` as in `how_to_obtain`. Answer
for one blueprint:

```text
blueprint{name, record, id, category, starter, composition?, owned?}   product{key, name, type}
craftTimeSeconds
slots[]{ slot, label, count,
         options[]{resource|item, scu|quantity, minQuality, quantityMultiplier?, sources},
         modifiers[]{ property, name, unitFormat, kind, ranges[], rangesNull?, atQuality? } }
materials[]{resource|item, scu|quantity} | materialsNote    (null when a real choice exists)
fabricators[]{name, class, carriedBy[], baseCraftingTime?, timeModifiers[]?}   as recorded, not multiplied
sources{ starter, missions[]{mission, contract, generator, pool, chance, weight, poolWeight},
         scenarios[]{scenario, minPoints, pool}, note }
notStated[]      fixed lines, each only where it applies
```

- `ranges[]` are the record's numbers, the three `9.0` values upstream found included.
- `atQuality` (only with `quality`) is **this server's arithmetic, not a recorded value**, and
  says so in the answer: `{value, basis}`. `kind: factor`: the value inside the one range that
  contains `quality`, linear between `atStart` and `atEnd`, `basis: "interpolated by this
  server between the two recorded ends; the records do not state the curve"` (Lab's model
  choice M1). `kind: additive`: the band's recorded step, `basis: "recorded step band"`. No
  range contains it (the 500 to 501 gap, ranges that start at 500, `rangesNull`): `null` and
  "no range recorded for this quality"; the server does not extend a range (M2).
- `options[].sources` is the shared provenance row of Design 5. For a resource it names the
  raw ore (`game-commodities` `refinedBy[].raw`) and points at `where_mined`; it does **not**
  copy the ore's quality range onto the refined material (M10: on LIVE no refined resource
  carries quality; on the published PTU build 24 of 29 do, and then it is shown as recorded).
- `notStated`, fixed lines:
  - "How modifiers of the same property on several slots combine."
  - "Which stat of the item a property changes."
  - "What a slot does at a quality outside every recorded range, or when a modifier has no
    range."
  - "What quality a slot has when fed mixed-quality material."
  - "Whether a bought item equals a craft at quality 500 (`defaultCompositionQuality`)."
  - "How `craftTimeSeconds`, `baseCraftingTime` and a fabricator's time multiplier combine."
  - "Whether refining keeps the ore's quality."
  - "What `quantityMultiplier` and `composition: Exclude` do." (only on those records)
  - "That `starter` blueprints are owned by a new character is read from the field's name
    (`defaultBlueprintSelection`), not tested in game." (only on those)
- `sources.note` when there is no mission, no scenario and it is not a starter: "The game data
  names no source for this blueprint. No blueprint has a loot, shop or reputation source in
  the data."

**Extended tools.**

- `how_to_obtain`: the craft row reads "in the default blueprint selection (starter)" for the
  8, "scenario reward: <scenario>, <minPoints> points" for the 25, and the no-source wording
  above replaces "no mission in the data awards the blueprint" (`where_.rs:209`). Each
  `blueprints[]` entry gains `starter` and `craftTimeSeconds`. The recipe itself stays in
  `blueprint`; the description points there.
- `mission`: contract rows give `blueprints[{name, pool, chance, weight, poolWeight}]` instead
  of names only. No product of the three.
- `where_mined`: answer gains `usedByBlueprints` (count, from `game-commodities`) so a client
  can go from an ore to `blueprint` list mode.

**Description wording** (draft, `blueprint`):

> A crafting blueprint as the game files record it: what it makes, craft time, each slot's
> material and amount (SCU or count) with minimum quality, the fabricators whose queue lists
> its category, and where the files say the blueprint comes from (default selection, mission
> reward pools, scenario rewards). Quality: each slot lists the properties it modifies as
> recorded ranges (quality 0 to 1000 to a factor or an additive step). These are per-slot
> ranges. `atQuality` is this server's interpolation inside one recorded range, not a value
> from the game files: when you give it, say it is computed and for one slot. The game files
> do not say how several slots combine, which item stat a property changes, what happens
> outside a range, or how fabricator time values combine: never give a combined or final stat
> value or a craft time on a fabricator, and say so when asked for one. `chance`, `weight` and
> `poolWeight` are recorded values, not a drop rate per run. Lines in `notStated` are unknown,
> not defaults: repeat them, do not resolve them. An empty source list means the files name
> none, not that the blueprint cannot be obtained. Nothing here was tested in game.

The sentence on combining is also the first entry of `notStated`, so it travels with every
answer and not only with the tool list.

### 4. Change tracking, LIVE and PTU

What `diff dataset=blueprints` does today:

- `blueprints[]` is keyed by `id` (`KEY_FIELDS`, `tools.rs:1612-1620`): added and removed
  blueprints are right.
- A changed recipe shows as at most 8 leaves (`:1645`) with paths such as
  `tiers[0].costs[0].options[1].options[0].scu`; a slot gaining an option changes an array's
  length, which is shown as one whole-array leaf (`:1664`).
- `missions[]` (dump only) has none of the key fields, so rows are keyed by position: one new
  contract shifts every row after it and all of them read as changed.
- A dump on one side and a local file on the other differ in `missions[]` and `_schema` today.
- The first comparison across the shape change marks every blueprint with modifiers as changed
  (1,569 on LIVE; upstream expects "about 1,560" in SCMCP's diff) though the game changed
  nothing.

Design:

1. **Shape change is not a game change.** Use the `SCHEMA_CORRECTIONS` table the
   flight-model-blocks spec adds to `starorg-core` (its Design 4). That table is keyed by
   `_schema` version, and here both sides are `@1`, so the row needs what the wikelo-trades
   spec also needs: a **marker** in place of the version pair (`summary.withModifiers` present
   on one side only). Row for `game-blueprints`: paths `blueprints.starter`,
   `blueprints.composition`, `blueprints.tiers.costs.**.{modifiers, slot, labelKey, resource,
   containerMicroScu, randomQuality, quantityMultiplier}`, `properties`, `fabricators`,
   `rules`, `scenarioRewards`, reason "fields added to the dataset; the game did not change".
   Paths are matched with array indices removed. The marker column is an extension of the
   flight spec's table and is that spec's owner's call (Open questions); if the table does not
   exist yet when this is built, this spec adds it.
2. **Keys for the new collections**: `fabricators` by `class`, `properties` by `property`,
   `missions` by `generator` + `contract` (a composite key rule in `key_field`, also fixing
   today's positional noise).
3. **A crafting summary in `diff`** when the dataset is `blueprints`: per changed blueprint,
   `craftTime{from,to}`, `materials[]{resource, from, to}` (from `materials()`), `modifiers[]
   {slot, property, from, to}`, `sources{added[], removed[]}`, `starter{from,to}`; and at the
   top, fabricators and properties added, removed or changed. Raw leaves stay available.
4. **LIVE against PTU** is the main use while 5.0 is on PTU: known differences are 1,634
   against 1,704 blueprints and 176 against 221 pools (published 4.10.201.48085 and
   5.0.203.55743), and fabricator time fields and vehicle fabricators that LIVE does not have.
   Both sides come from the same code after Design 1, so the comparison is clean. The answer's
   header already names both builds; it must also say when one side was extracted locally
   because no dump exists for that PTU build.
5. Developer mode's Diff (`crates/starorg-core/src/dev/diff.rs`, no schema check) gets the
   corrections row and nothing else from this spec.

### 5. Item provenance (codex side; designed once, here)

"Where does this item come from" is needed for a recipe's materials and for a Wikelo trade's
hand-ins. The data is designed once upstream (its "Item provenance (owned here)":
`game-item-obtain` gains `mined` rows, vehicle rows and `blueprints[].sources`, its phase 4;
shops and creature drops stay out). The codex side is designed once here;
[wikelo-trades](wikelo-trades.md) refers to this section and adds nothing of its own.

- **One function.** Every tool that names a source calls `obtain`
  (`query/obtain.rs:1607`) and shows its summary row: `how_to_obtain`, `blueprint`
  (`options[].sources`), `wikelo` (`handIns[].sources`). No tool has source logic of its own.
- **What it knows today**: loot areas and tables (`game-loot`, `game-item-sources.areas`),
  contract awards, crafting blueprints, UEX shops when the user's files are there. Nothing for
  mined or harvested items, vehicles, creature drops or mission carryables.
- **After upstream's phases 1 and 2** (fields of `game-blueprints`, no new dataset): blueprint
  source kinds `mission`, `scenario`, `starter` or none; and an item whose cost node carries
  `resource` is answered "mined or harvested as <resource>, see `where_mined`". That is a
  join on a published field, not a `mined` row built here.
- **After upstream's phase 4**: take `game-item-obtain` as upstream builds it, or keep the
  query-time joins. Taking it means a row in `DUMP_USE` and, because it is a derived dataset
  with no local domain here, upstream's post-pass (`item_obtain.rs`) brought in the same way
  as the domains (Design 1). Its `mined` and vehicle rows are **not** re-derived by hand in
  this app. Which of the two is the owner's call (Open questions); until then `obtain` stays
  the only source of provenance answers.
- **Wording, fixed**: an item with no row answers `sources: "none in the game data read"`,
  never "cannot be obtained". Loot rows are estimates and keep that word (upstream's dataset
  note).

## Tests

1. Domain (arrives with upstream's code and its tests 1 to 6): the 5CA record as a fixture:
   three slots, the two ranges on Shell, Field Array and Frequency Controller, `starter`
   absent; a starter record; an additive modifier with step bands; a `[null]` range giving
   `rangesNull`; a fabricator with a time modifier and a LIVE-shaped one without.
2. `query/craft.rs`: `materials` with nested choices, with a real choice (`None`) and with a
   `quantityMultiplier` leaf (amount as recorded); `range_at` at 0, 500, 501, 1000, in the gap,
   below a range that starts at 500, on a `rangesNull` modifier.
3. Dump acceptance (`prebuilt.rs`, beside `accepts_checks_build_schema_redaction_shape_and_type`):
   new shape accepted; a `@1` file without `summary.withModifiers` refused by `needs`; a file
   whose `tiers` do not read as `CraftTier` refused; the unstamped 4.10.200.58746 file refused.
4. MCP tools (`crates/starorg-mcp/tests/tools.rs`, fixture at `:103-107` extended): `blueprint`
   for the shield gives 780 s, three slots, materials, the modifier ranges and `notStated`;
   with `quality: 750` gives `atQuality` per slot with its `basis` and **no** key named
   `combined`, `total` or `final`; with a `quality` no range contains (below a range that
   starts at 500) gives `null`; a starter blueprint says so in `blueprint` and in
   `how_to_obtain` and carries the starter line; a scenario blueprint names the scenario; a
   sourceless blueprint carries the note; the tool description contains "do not say how
   several slots combine", "not a value from the game files" and "notStated".
5. `diff`: two fixtures differing in one SCU amount, one modifier end, one mission row inserted
   in the middle: the summary names exactly those; old shape against new shape (both `@1`, one
   without the marker) with no game change: zero changed blueprints and the corrections line.
6. Provenance: `blueprint` and `how_to_obtain` give the same source row for one item; an item
   with no source says "none in the game data read".
7. Ignored, needs an install: `compare-gamedata.sh --domain game-blueprints` reports no
   difference against the published file; on LIVE and PTU every `modifiers[].property` resolves
   in `properties`, every `resource` in `game-commodities`, every `rules.starterBlueprints`
   record in `blueprints`.

## Phases

1. **No new data** (can ship now): typed `CraftBlueprint` over today's `@1` file; `blueprint`
   tool with recipe, time, materials and mission sources; the composite key for `missions`;
   `mission` with pool numbers; description wording without the quality part. Fixes the first
   question in the table at the top.
2. **Align**: done for names and schema version on 2026-12-13 (this revision). Left: the
   temporary-blueprint rows, the marker column, and upstream's own open questions that change
   the shape (`modifierSets[]`, where `scenarioRewards` sits).
3. **Upstream lands** its phases 1 to 3 (modifiers and properties; rules, starter, item
   resource, scenario rewards; fabricators). No publish yet.
4. **Here**: domain replaced from that commit, the stamp, markers in `needs`, quality,
   fabricators, starter and scenario sources in `blueprint` and `how_to_obtain`, `notStated`,
   tests 1 to 4 and 6.
5. **Here**: corrections row and the crafting summary in `diff`; `docs/mcp.md` (tool row,
   `_schema` table); crate README status. Release.
6. **Upstream publishes** LIVE and PTU in the new shape (its phase 5).
7. **After upstream's phase 4**: the `game-item-obtain` decision of Design 5. Closeout:
   `status: done`.

## Open questions

1. **Markers instead of a bump.** Upstream keeps `game-blueprints@1` for a second shape (and
   `game-wikelo-trades@1` for a third). Is pinning by `needs` markers acceptable here, or
   should this app ask upstream for `@2`, which would also let the flight spec's
   `SCHEMA_CORRECTIONS` table work unchanged?
2. **Per-slot value at a quality**: `atQuality` is specced as a marked server computation
   (M1). The stricter alternative is ranges only, no `quality` input. Owner's call.
3. **Combining slots**: needs upstream's craft test 1 (one two-slot shield, known slot
   qualities, read the stat). Until then the server refuses to combine. Upstream would record
   a result in `_assumptions` as a cited test, never as a field: should the tool then quote
   that line, and marked how?
4. **Property to stat**: no record links `gpp_shield_maxhealth` to a field (upstream: not in
   the records, a consumer table). Serve the property's localized name only (proposed), or a
   hand-kept table marked as this app's?
5. **Blueprints with no source in the data** (872 on LIVE): is "the data names no source" the
   right answer, or should owned-blueprint history (which missions gave a blueprint to the
   user's characters, from logs) be offered as observed evidence, clearly marked?
6. **Temporary blueprints**: upstream publishes nothing for the two rows (names `tempBP`,
   `testIlya`). Ask upstream for a field, or leave them out (proposed: out)?
7. **`game-item-obtain`** (Design 5): take the derived dataset once upstream's phase 4 lands,
   with its post-pass as the local fallback, or keep query-time joins in `obtain`?
8. **Memory**: does the domain stay under the 1.5 GB limit with the interactables filter (and
   vehicle records, if upstream loads them for `carriedBy`)? Not measured.
9. **Counts on the published PTU build**: no DataCore dump of 5.0.203.55743 is on disk here or
   upstream. PTU numbers in this spec are the unstamped dump's (5.0.202 per upstream) or
   upstream's 5.0.204 ones; re-count before any is quoted elsewhere.
10. **One parser**: should the app model read `game-blueprints` instead of parsing the records
    a second time (`starorg-data/src/gamedata/missions.rs:388`)? Would give descriptions a
    materials line; out of scope here.
11. **Tracking issue**: not created (planning only).

## Related

- Upstream spec: `docs/plans/specs/crafting-data.md` and dataset note
  `docs/datasets/game-blueprints.md` in the `sc-gamedata` checkout
- [Flight model blocks](flight-model-blocks.md): the one-producer decision, `SCHEMA_CORRECTIONS`, release order
- [Wikelo trades](wikelo-trades.md): uses Design 5 for hand-ins
- [Local MCP server](../../mcp.md): tools, prebuilt datasets, the `_schema` table
- [starorg-gamedata README](../../../crates/starorg-gamedata/README.md): status of the port
- Lab page spec: `docs/plans/specs/crafting-bom.md` in the `starorg-lab` checkout (data gaps G1 to G7, model choices M1 to M10)
