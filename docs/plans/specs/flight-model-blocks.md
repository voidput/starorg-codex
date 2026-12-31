---
title: "Flight model blocks: boost from the block the game uses"
tags: [docs, plans, specs]
status: active
updated: 2026-12-13
---

# Flight model blocks: boost from the block the game uses

Ship boost data served by this app (the local MCP server and Developer mode's Datasets and
Diff) comes from the wrong one of two parameter sets on every flight controller. The upstream
extractor, sc-gamedata, has a draft spec for the fix: `docs/plans/specs/flight-model-blocks.md`
in the `sc-gamedata` checkout (repository `voidput/sc-gamedata-extractor`), called "the upstream
spec" below. This spec is the consumer side of it: what is wrong here, what changes here, and
the order the two repositories must release in. Phases 3 and 4 (the `_schema` stamp on
locally extracted files and the `SCHEMA_CORRECTIONS` table in both diffs) are built, on
2026-12-27; they change no served value and extract no dataset again ("5. The stamp and the
cache keys" below). Everything else waits for the gate.

Field names, `game-ships@2`, `flight.boostModel`, `flight.boostNew`, `flight.newModel`,
`rules.flightModel` and the limiter type fields are the upstream spec's. Where this spec and
the upstream spec disagree, the upstream spec is right and this one is corrected.

## Problem and evidence

In short (the upstream spec, "Problem and evidence" and "What is live, and how we know", has
the tables and counts):

- Every `IFCSParams` record carries two boost blocks with the same keys: `afterburner` (tuned
  per ship) and `afterburnerNew` (one set of values on nearly every ship).
- `ifcs/ifcsgamemodeparams_default` has `enableNewModel` false, and no game mode overrides it.
  So `afterburnerNew` belongs to a flight model that is switched off.
- The extractor reads `afterburnerNew`. Published boost multipliers, the boost capacitor and
  the boost duration estimate are therefore wrong on every ship with a flight controller.
- That `enableNewModel` false means "the game reads `afterburner`" is an **inference** (the
  flag, a developer-only console variable, the `...Legacy` / `...New` naming in the same
  record, and the placeholder shape). In-game Gladius measurements by a third party match the
  legacy block. One test of our own gates the upstream fix: boosted roll on a stock Gladius on
  LIVE, 240 deg/s (legacy) or 200 deg/s (new).

Nothing in this repository adds evidence. The numbers below were recomputed on 2026-12-13 from
the upstream checkout (`data/game-ships.json`, `game-ships@1`, LIVE 4.10.201.48085, and the
controller records under `extracted-data/`), because this machine's app cache
(`~/.cache/starorg-codex/mcp`) holds no `game-ships.json` for any build.

| Ship | Field | Served today | `afterburner` (legacy) |
|---|---|---|---|
| Cutlass Black | `flight.boostCapacitor` max / regen per second / regen delay | 20 / 0.75 / 0.2 | 2800 / 100 / 0.7 |
| Cutlass Black | `flight.boost.durationEstimate` (dump only) | 20 s | 140 s (2800 / idle cost 20) |
| Pulse LX | `flight.boostCapacitor.max`, idle cost | 20, 1 (20 s) | 10, 4 (2.5 s) |
| Hammerhead | boosted roll = `flight.roll` 30 x `flight.boost.angVelocityMultiplier.y` (dump only) | 30 x 1.0 = 30 deg/s | 30 x 2.0 = 60 deg/s |
| Gladius | boosted roll, same product | 200 x 1.0 = 200 deg/s | 200 x 1.2 = 240 deg/s |

## What is affected here

First checked on 2026-12-13; the three places to change were checked again on 2026-12-31 and are
named by function or table row. A line number anywhere else in this spec is from 2026-12-13 and has
moved since: search for the name beside it, do not go by the number.

### Reported facts, checked

| Reported | Holds? | What the code says |
|---|---|---|
| The local extractor copy reads `afterburnerNew` in `parse_flight` (`crates/starorg-gamedata/src/domains/ships.rs`) | Yes, but narrower than "the same bug" | `let boost = ifcs.get("afterburnerNew")` reads it; the lines after it take only `capacitorMax`, `capacitorRegenPerSec` and `capacitorRegenDelayAfterUse` into `flight.boostCapacitor` (`struct BoostCapacitor`, field `boost_capacitor`). This copy has **no** `flight.boost.*`, no `durationEstimate`, no scales, no time-to-full-speed, no `rules`. It is the upstream file as it was before those were added: 1,146 lines against upstream's 2,809. |
| `game-ships` is pinned to `schemas: &[1]` in its row of `DUMP_USE` (`crates/starorg-mcp/src/prebuilt.rs`) | Yes | `DumpUse::accepts` refuses any other version with "schema ... is not one this app reads", and the store then extracts locally. |
| A `game-ships@2` dump makes the app fall back to local extraction, "which has the bug" | Yes for the fallback, partly for the bug | The fallback output is wrong only in `flight.boostCapacitor` (141 LIVE vehicles differ in `max`, 794 in `regenDelay`, upstream's counts). It also **loses** every field the dump had and this copy lacks, and it needs about 4.1 GB of memory (`docs/mcp.md:359`), so under a lower memory limit the answer is an error, not data. |
| The model reads flight at `crates/starorg-core/src/model/ships.rs:212`, speeds and rates only | Yes | `Flight` (210-232): `controller`, `scmSpeed`, `maxSpeed`, `boostSpeedForward`, `boostSpeedBackward`, `pitch`, `yaw`, `roll`. No boost block, capacitor, scale or limiter. |

Two things the report did not say:

- **The dump path is worse than the local path today.** A `game-ships@1` dump passes through
  the MCP tools untouched, so with "Download prebuilt game data" on the app serves all of
  upstream's wrong fields (`flight.boost.*`, `durationEstimate`, `flight.boostCapacitor`) and
  the new-model time-to-full-speed under a name that reads as live. With it off (and always in
  the CLI) it serves only the wrong capacitor.
- **The two sources already differ in shape.** The crate README's "field for field and byte for
  byte" (`crates/starorg-gamedata/README.md:3-5`) no longer holds for `game-ships`: the
  published file's `flight` has nine keys this copy does not write. Which shape a tool answer
  has depends on a setting, the network and the build, and nothing in the answer says which.
  Locally extracted files carried no `_schema` at all (no stamp anywhere in
  `crates/starorg-gamedata/src`). Since phase 4 the MCP store stamps them (Design 5).

### Every place the fields appear

| Where | file:line | Affected |
|---|---|---|
| Local extractor: `parse_flight`, one caller | `crates/starorg-gamedata/src/domains/ships.rs` | **Yes**: `boostCapacitor` from `afterburnerNew`. The `speedProfile.angularVelocity` fallback for rates never fires but would put a new-model value under a live name. |
| Local extractor: record filters | same file `:848-856` | No `ifcs/` or `gamemode/` records are read, so the flag cannot be read locally today. |
| Local extractor: unit test | same file, `flight_from_ifcs` | Fixture has `afterburnerNew` only and asserts the capacitor from it. |
| Dump acceptance | `crates/starorg-mcp/src/prebuilt.rs`: the `game-ships` row of `DUMP_USE`, `DumpUse::accepts`, `rule_key` | Pin to 1. A changed row changes `rule_key`, which takes every `game-ships` file taken from a dump out of service. |
| Dump acceptance, documented | `docs/mcp.md:294` | Table row says `_schema` 1. |
| MCP `item` | `crates/starorg-mcp/src/tools.rs:979-1001` (definition `:137-139`) | **Yes**: a ship's stats are the whole vehicle object minus `loadout`, `boundingBox`, `crossSection`, `description`. Every `flight.*` key is returned as it is in the file. |
| MCP `compare` | `tools.rs:1385-1412`, `:1414` (definition `:232-234`) | **Yes**: every numeric leaf, as a dotted path (`flight.boostCapacitor.max`, `flight.boost.durationEstimate`). After the upstream change `flight.boostNew.*` and `flight.newModel.*` would be listed beside the live values with nothing to tell them apart. |
| MCP `diff` | `tools.rs:1673` (definition `:264-266`), `leaf_diff` `:1644-1671` | **Yes**, see "Change tracking" below. |
| MCP test fixtures | `crates/starorg-mcp/tests/tools.rs:36-37`, `:906` | `flight.scmSpeed` only. Not affected; new tests go here. |
| App model parser (`starorg-data`, feeds enhance and the app) | `crates/starorg-data/src/gamedata/ships.rs:35-52` | Values: no (speeds at 47-48, rates). The same `speedProfile.angularVelocity` fallback is at 37-40, although the model's doc comment says "Never `speedProfile.angularVelocity`" (`crates/starorg-core/src/model/ships.rs:223-224`). |
| Description lines | `crates/starorg-core/src/enhance/ships.rs:107-112`; line key `ships.boost` (`app/src-tauri/src/contract/schema.rs:114`) | No: "Boost: 520 m/s fwd \| 268 m/s back" is `boostSpeedForward` / `boostSpeedBackward`, shared by both models. Nothing written into `global.ini` changes. |
| Developer mode Datasets and Diff | `crates/starorg-core/src/dev/diff.rs`, `dataset.rs`; fixture `crates/starorg-core/tests/fixtures/dev-shapes/game-ships.json` (`flight.boostCapacitor`) | **Yes**: generic over any dataset, published dumps are read with no schema check (none in `crates/starorg-core/src/dev` or `source/dump.rs`). |
| Search index | `crates/starorg-gamedata/src/search_index.rs` | No: reads `game-ships` but no `flight` field. |
| Docs | `docs/mcp.md:12` ("what changed in ships between LIVE and PTU?"), `:294`; `docs/plans/specs/starorg-codex-v1.md:841`, `:857` | The v1 spec's Boost line is speeds only: no change. `docs/mcp.md` changes with the fix. |
| `starorg-codex-patches` (sibling checkout) | whole tree | Not related: no file mentions boost, afterburner or flight. |

Live telemetry's boost readings (`crates/starorg-telemetry`, `app/src/lib/telemetry.ts`) come
from the game's telemetry service, not from this dataset, and are out of scope.

### What a user sees today

- MCP `item` for "cutlass black" answers `flight.boostCapacitor` 20 / 0.75 / 0.2. From a dump
  it also answers `flight.boost.durationEstimate` 20. An LLM client asked "how long can a
  Cutlass boost" says 20 seconds; the legacy block gives 140.
- MCP `compare` of a Hammerhead and a Gladius finds the same boost multipliers and capacitor
  on both (the placeholder), so it leaves those rows out as equal unless `all` is set, and with
  `all` shows the two ships boosting alike. The legacy blocks differ: angular multiplier 1.5 /
  2.0 / 1.5 against 1.2 / 1.2 / 1.2, regen delay 1.1 s against 0.2 s.
- The same question can get two different answers on two machines with the same build,
  depending on whether the file came from a dump.

## Design

### 1. The local extractor copy

The fix upstream lands in a file this copy is about 1,660 lines shorter than (1,146 against
2,809). Three ways to get it here:

| Option | For | Against |
|---|---|---|
| A. Hand-port only the flight change into this copy | Smallest diff | Produces a third shape: `@2` flight inside a vehicle that still lacks everything else upstream added. The output would claim `game-ships@2` without being it, or carry no `_schema` and stay untellable from a dump. Repeats the process that let the copy drift ("changes go into both", upstream's rust-pipeline step 6). |
| B. Drop local extraction for `game-ships`, dumps only | No duplicate | Breaks the rule the dump reader is built on ("an augment for speed, never a replacement", `prebuilt.rs:3-6`): no answer offline, in the CLI, with the setting off, or for a build with no published dump (this machine has PTU 5.0.204 builds cached; upstream's newest PTU dump is 5.0.203). |
| C. One producer: this app builds the ships domain from upstream's code | Local and published output are the same file by construction; the `_schema` stamp, `rules`, `_assumptions` and every later fix arrive with a pin bump | A dependency between the two repositories (see below). |

**Recommended: C, in two steps.**

1. **For this fix: replace the ships domain wholesale** with upstream's at the commit that
   lands `game-ships@2` (the file, the helpers it needs such as `helpers_ships::atmospheric`
   and `domains::fire`, and its tests), instead of porting the flight change by hand. Check it
   the way the port was first checked: `scripts/compare-gamedata.sh --domain game-ships`
   against the published `@2` file of the same build must report no difference. The working
   tree's own uncommitted change to this file (`loc` on `Vehicle`, lines 66-68 and 716-720)
   has to be reconciled with upstream first, not overwritten.
2. **Then stop copying**: make `crates/starorg-gamedata` depend on upstream's `sc-gamedata`
   crate at a pinned commit (both already pin the same StarBreaker revision), keeping here only
   what is this app's own (the `query` layer and anything upstream does not have). That is the
   "later decision" upstream's rust-pipeline step 6 leaves open; this spec asks for it but does
   not depend on it. Things to settle first are in Open questions (licence, the public state of
   the upstream repository, memory use, the worker).

Whichever way the code arrives, the local output gains what makes it tellable:

- `_schema: "game-ships@2"` on locally extracted files, as upstream stamps it.
- `rules.flightModel` read from `ifcs/ifcsgamemodeparams_default` and the `GameMode` records,
  which means adding `**/ifcs/**` and `**/gamemode/**` to the domain's filters
  (`ships.rs:848-856`).
- Upstream's guard, unchanged: with the flag record missing or overridden, `live` and
  `boostModel` are absent, `flight.boost` and `flight.boostCapacitor` are absent, and both
  blocks are written as `boostLegacy` and `boostNew`. Nothing is selected on a guess.

### 2. The schema pin and the release order

Change the `game-ships` row of `DUMP_USE` (`prebuilt.rs`) to `schemas: &[2]`, not `&[1, 2]`, in the same commit as
the extractor change, and add `rules.flightModel` to its `needs`.

- **Why not keep 1.** The field's own rule says so: "When this app's code for the dataset
  changes in a way older dumps lack, drop the old version" (`prebuilt.rs:138-140`). A `@1`
  file is known to carry the wrong block. Accepting it would keep serving wrong boost for every
  build upstream does not republish, and would make the answer depend on the source again.
- **What happens to `@1` dumps.** They are refused and the build is extracted locally by the
  fixed code. Files already taken from a dump go out of service on their own, because the
  changed row changes `rule_key` (`prebuilt.rs:277-300`); locally extracted files go out of
  service because the domain's code key changes (`stamps.rs:106-146`). No cache migration and
  no `KNOWN_BAD` entries are needed. The cost is one local `game-ships` extraction per build
  (about 2 s, 4.1 GB) until a `@2` dump of that build exists.
- **No transform of `@1` files.** Rewriting a `@1` file into `@2` in the app is not possible:
  the legacy block is not in it.

**Ordering constraint.** There are two ways to serve wrong data silently, and each rules out
one order:

1. *Upstream publishes `@2` while released apps still pin 1.* Every installed app refuses the
   file and extracts locally with the unfixed copy: wrong capacitor, fewer fields, 4.1 GB, no
   notice. This is the window the report warned about.
2. *This app ships the fix while upstream still publishes `@1`.* Safe, **because** the row
   drops 1: `@1` dumps are refused and the fixed local code answers.

So: **the app release that carries the fixed extractor and `schemas: &[2]` goes out first, and
upstream republishes LIVE and PTU as `@2` only after it.** The reverse order is the bad one.
Installed apps update on their own schedule, and no release can change what an older install
accepts, so some installs will sit in window 1 however long upstream waits. Upstream's step
"Tell starorg-codex first" (its phase 5) should therefore read "after the codex release with
the fix has been out for an agreed time". Until then the published `@1` files stay as they
are: wrong, but stamped as what they are.

Both sides are gated by the same test (the Gladius roll). Neither changes a value before it.

### 3. Model and API

**Model.** No new fields in `starorg_core::model::Flight` and no change to description lines:
nothing the app writes into `global.ini` or shows outside Developer mode reads the boost
blocks. One cleanup, matching upstream: remove the `speedProfile.angularVelocity` fallback in
`crates/starorg-data/src/gamedata/ships.rs:37-40` so the code does what the model's comment
says. It never fires on current data (all 277 controllers have `maxAngularVelocity`).

**MCP answers.** The `game-ships@2` vehicle passes through as upstream writes it. Changes a
client sees:

| Path | Before | After |
|---|---|---|
| `flight.boostCapacitor.*` | from `afterburnerNew` | from the block `flight.boostModel` names |
| `flight.boost.*`, `flight.boost.durationEstimate` | only when the file came from a dump; from `afterburnerNew` | always; from the block `flight.boostModel` names |
| `flight.boostModel` | absent | `"legacy"` or `"new"` |
| `flight.boostNew` (`flight.boostLegacy` if the flag flips) | absent | the block that is not in effect, with its `capacitor` |
| `flight.newModel.*` | absent | new-model values, not in effect |
| `flight.positiveLinearTimeToFullSpeed`, `flight.negativeLinearTimeToFullSpeed` | only from a dump | gone (moved under `flight.newModel`) |
| `flight.pitchYawLimiterType`, `flight.linearLimiterType` | absent | present |

No aliases for the two moved keys. They were never in locally extracted answers, no shipped
client is known to read them, and the server is marked experimental (`docs/mcp.md`). The
changelog names the move.

Three additions on this side, so an LLM client does not present values of a switched-off model
as what the ship does:

- **`item`** (ships): the answer gains `flightModel`, a copy of the dataset's
  `rules.flightModel` (the vehicle alone does not carry the flag), and one `notes` line when
  `flight.boostNew`, `flight.boostLegacy` or `flight.newModel` is present.
- **`compare`**: paths under `flight.boostNew.`, `flight.boostLegacy.` and `flight.newModel.`
  are left out unless `all` is set, and with `all` the answer carries the same note.
- **Tool descriptions** (`tools.rs:139`, `:234`), added sentence, draft:

  > For ships, `flight.boost` and `flight.boostCapacitor` are the boost values in effect
  > (`flight.boostModel` says which parameter block they came from). `flight.boostNew`,
  > `flight.boostLegacy` and `flight.newModel` are recorded values of a flight model that is
  > not in effect: never give them as the ship's performance. Which block the game uses is
  > inferred from a flag in the game data, not stated by it.

  The `notes` line in answers, draft: "`flight.boostNew` and `flight.newModel` are values for
  a flight model the game has switched off (`flightModel.enableNewModel` is false). They are
  not what the ship does."

When the guard fires (flag missing or overridden) the note changes to say that neither block
could be selected and both are given unranked.

### 4. Change tracking: a correction, not a balance change

What exists, and what the fix does to it:

- **MCP `diff`** compares two files record by record and lists at most 8 changed leaves per
  record (`tools.rs:1645`). After the fix both sides are always `@2` from the same code
  (section 2), so LIVE against PTU shows no correction noise. `from_build` against an older
  cached build answers "was extracted by other code than this app's; it is not used"
  (`store.rs:1106-1110`) for `game-ships`, as after any change to a domain. That is correct
  but unexplained.
- **Developer mode's Diff** reads published dumps of past LIVE builds with no schema check.
  The first comparison of a `@1` build with a `@2` build marks every vehicle with a flight
  controller as changed (1,029 on LIVE), and because changed records sort by number of changed
  fields, the correction buries the patch's real ship changes.
- **Mixed shapes today**: a dump on one side and a local extraction on the other already shows
  every ship as changed (nine `flight` keys present on one side only). The fix removes this.

Design (items 1 and 2 built, see "Phases"; 3 and 4 wait for a `@2` file to test against):

1. A small table in `starorg-core` (both diffs can reach it), `SCHEMA_CORRECTIONS`: dataset,
   from-version, to-version, the path prefixes whose change is a correction, and a one-line
   reason. First row: `game-ships`, 1 to 2, `flight.boost`, `flight.boostCapacitor`,
   `flight.boostModel`, `flight.boostNew`, `flight.boostLegacy`, `flight.newModel`,
   `flight.positiveLinearTimeToFullSpeed`, `flight.negativeLinearTimeToFullSpeed`,
   `flight.pitchYawLimiterType`, `flight.linearLimiterType`, `rules.flightModel`, reason "boost
   is now read from the parameter block in effect; the game did not change these values". A
   file with no `_schema` counts as the lowest version. **Built as**
   `starorg_core::schema_corrections` (`crates/starorg-core/src/schema_corrections.rs`), a
   module of its own and **not** in `starorg_core::dev`: `dev` is part of every dataset's code
   key (Design 5), so the table and its logic sitting there would re-extract every dataset for
   every user each time a row is added. Prefixes are relative to a record (`flight.boost`) or
   `<collection>.<key>` for a dataset-level object (`rules.flightModel`), matched whole
   segment by segment (`flight.boost` does not cover `flight.boostSpeedForward`, a live value).
2. Both diffs read `_schema` on each side. When the versions differ and a row matches, changes
   under those prefixes are not counted as changed fields. A record whose only differences are
   corrections counts as "same". The answer (MCP) or the table header (Developer mode) carries
   one line: "N records differ only by a data correction (game-ships@1 to @2): <reason>", with
   a way to list them (`all` in MCP, a filter chip in the app). **Built as**: MCP `diff` puts
   the line first in `notes` and the first 50 corrected keys in `corrected` (no new argument,
   so the tool's input schema is unchanged; `all` stays open); a record listed for a real
   change lists only its real fields. Developer mode applies the table to `diff_sources`'s
   result in the app (`correct_sources`, also after an identity change and in the record
   view, which drops corrected fields), and `DevDiffSummary.corrections` carries the lines,
   shown under the Compare bar. A key/value row added or removed whole under a prefix (the
   new `rules` / `flightModel`) is dropped too. The filter chip is not built.
3. A flag flip is the opposite case and is shown first: when `rules.flightModel.enableNewModel`
   or `live` differs between two sides of the **same** schema version, both diffs put "flight
   model switched" at the top, above the record list. Every boost value changes with it, and
   that is a real game change.
4. MCP `diff` `from_build`: when the older build's file is refused for its stamp, say that the
   dataset's reading changed and name the correction, instead of the bare "other code".
5. Release notes: the change goes in under `fix(ships)`, worded as a correction. Draft:
   "Ship boost values (multipliers, capacitor, duration) were read from parameters of a flight
   model the game has switched off. They are now read from the block in effect. Values change
   on every ship; the game did not change." The same paragraph goes into `docs/mcp.md`.

Upstream's own change notes and SCMCP's version diff are upstream's to mark (the upstream spec
notes SCMCP "diffs whole `vehicles` objects, so the change shows as a diff on every ship").

### 5. The stamp and the cache keys (built, phase 4)

The risk checked first: does a `_schema` stamp change the code key a cached dataset is kept
under, so that every user's cache is extracted again on update?

**Written by the extractor, as upstream does it: yes, every dataset.** The key of a dataset is
a hash of the source text of the code that writes it (`crates/starorg-mcp/build.rs`): its
domain file and what it uses (`:421-445`), plus a shared core of `domain`, `pipeline`,
`source`, `output` (`:414-416`), starorg-data's extraction adapter, and every starorg-core
module those name, with what those use (`:397-413`). `stamps::code_of` hashes that
(`crates/starorg-mcp/src/stamps.rs:138-156`), and a file whose stamp names another key is "made
by other code" and extracted again (`stamps.rs:416-442`). Upstream's way (a `schema_version()`
on the `Domain` trait, `_schema` in `output::envelope`) edits `domain.rs`, `output.rs` and every
domain file: all 31 extracted datasets get new keys (about 4.1 GB peak for `game-ships` alone).
The same holds for anything in `starorg_core::dev`: starorg-data's `starbreaker.rs:460-461`
names `starorg_core::dev`, so the whole module is in the shared core. Checked on 2026-12-27: a
one-line comment added to `crates/starorg-core/src/dev/diff.rs` changed 31 of the 32 keys in
the generated `dataset_codes.rs` (all but the search index).

**Built instead, with no key change:**

- The versions live in `starorg_gamedata::schemas::SCHEMAS`
  (`crates/starorg-gamedata/src/schemas.rs`), one row per extracted dataset, all at 1 today (the
  version this app also takes from a dump; a test holds the two tables together). No
  extraction code names that module, so it is in no key.
- The MCP store stamps a local extraction after the worker wrote it and its SHA-256 was
  checked, before the file and its stamp are put in place (`Store::stamp_schema`, called from
  `put_in_place` for `local` files only, `crates/starorg-mcp/src/store.rs`). `schemas::stamp`
  inserts one line, `"_schema": "game-ships@1"`, after `_source` / `_extracted` / `_build`,
  where sc-gamedata writes it; every other byte stays as the worker wrote it. A file already
  carrying `_schema`, or laid out otherwise, is left alone. The `.stamp` beside it then vouches
  for the stamped file. `store.rs` is not part of any key (only the worker body `extract.rs`
  is).
- Files already cached keep their keys and stay served without a stamp; they read as version 1
  (both `schemas::version_in` and `schema_corrections::version_of` treat a missing `_schema` as
  1), which is what they are. No migration, no re-extraction.
- Evidence: `dataset_codes.rs` generated before and after the change is byte-identical (32 keys,
  `DATASET_MODULES` and `CORE_MODULES` included). A test keeps it so
  (`stamps::tests::schema_stamps_and_corrections_are_not_in_any_code_key`).
- When the ships domain is replaced from upstream (phase 7), bump `game-ships` to 2 in
  `SCHEMAS` in the same commit; that commit changes the domain's code, so the dataset is
  extracted again anyway and the new file is stamped `@2`. If the replaced domain stamps
  `_schema` itself, the store leaves it as written.

What a user sees: nothing. Answers skip `_`-keys (`item`, `compare`, `where_to_buy`, `dataset_*`),
and published dumps already carry `_schema`.

## Tests

1. **Both blocks on one controller** (`crates/starorg-gamedata`, with the ships domain): the
   upstream Gladius fixture. Flag false: `boostModel` `legacy`, `boost.angVelocityMultiplier`
   1.2 / 1.2 / 1.2, `boostNew.angVelocityMultiplier` 1.15 / 1.0 / 1.15,
   `newModel.positiveLinearTimeToFullSpeed` 1.85 / 1.64 / 1.85, no top-level
   `...TimeToFullSpeed`, both limiter types. Flag true: the blocks swap names and `boostModel`
   is `new`. The current test `flight_from_ifcs` in `ships.rs` (one block, `afterburnerNew`) is replaced.
2. **Capacitor follows the block**: Cutlass-shaped fixture, `boostCapacitor.max` 2800,
   `boost.durationEstimate` 140, `boostNew.capacitor.max` 20.
3. **Guard**: flag record missing, or a game mode with its own `ifcsParams`: no `boostModel`,
   no `flight.boost`, both blocks under explicit names. One block missing on a controller
   fails the domain with the controller's name.
4. **Schema acceptance** (`prebuilt.rs` tests, beside
   `accepts_checks_build_schema_redaction_shape_and_type`): `game-ships@2` with
   `rules.flightModel` is accepted; `game-ships@1` is refused with the schema message;
   `game-ships@2` without `rules.flightModel` is refused by `needs`; a file with no `_schema`
   is refused. Store test: a `game-ships` file stamped from a dump under the old row is not
   current and is extracted again (the pattern of the `KNOWN_BAD` test at `store.rs:1741-1746`).
5. **Local output is stamped**: a locally extracted `game-ships` carries `_schema`
   `game-ships@2` and `rules.flightModel`. The stamp half is built at today's version
   (`store::tests::a_local_extraction_carries_its_schema_without_changing_its_code_key`,
   `@1`; `tests/pipeline.rs` for the exact bytes); `@2` and `rules.flightModel` come with
   phase 7.
6. **Same file from both producers** (ignored, needs an install and the upstream checkout):
   `scripts/compare-gamedata.sh --domain game-ships` against a published `@2` file reports no
   difference. Remove `game-ships` from `STALE_GOLDEN` (`crates/starorg-gamedata/tests/live.rs:32`)
   once it passes.
7. **MCP tools** (`crates/starorg-mcp/tests/tools.rs`): `item` on a ship carries `flightModel`
   and the note; `compare` leaves out `flight.boostNew.*` and `flight.newModel.*` by default
   and lists them with `all`; the tool descriptions contain "not in effect".
8. **Correction in diffs**: `@1` against `@2` fixtures where only the listed paths differ:
   zero changed records and the correction line, in MCP `diff` and in `dev/diff.rs`. One
   vehicle that also has a real `scmSpeed` change is still listed, with only `scmSpeed`.
   Built: `a_schema_correction_is_not_a_game_change_in_diff` (`crates/starorg-mcp/tests/tools.rs`,
   a fake extractor giving LIVE `@1` and PTU `@2`, since dumps of `@2` are refused until
   phase 7) and `schema_corrections::tests::a_correction_is_not_a_change_in_the_developer_diff`
   (Developer mode's `diff_sources` plus the correction, and the record view).
9. **Flag flip guard**: two `@2` fixtures whose `rules.flightModel.enableNewModel` differ: both
   diffs lead with "flight model switched". And on real archives (`tests/live.rs`): the flag
   record is present, every controller has both blocks, and `flight.boost` equals the block
   `boostModel` names, asserted per installed channel (LIVE and PTU may disagree).

## Phases

The gate is upstream's phase 1: the Gladius boosted roll test on LIVE (240 or 200 deg/s), and
the flag read from the current PTU build. If roll reads 200, the inference is wrong, the
upstream spec is rewritten and so is this one.

**Before the gate** (nothing here changes a served value):

1. Agree with upstream on the `@2` shape as frozen for this change, and on the release order
   in section 2.
2. Decide Design 1 (wholesale replace now, dependency later) and answer its open questions.
3. **Built (2026-12-27).** `SCHEMA_CORRECTIONS` and its use in both diffs, with test 8 on
   fixtures. It is inert until a `@2` file exists. Left: the "list them" control (`all` in
   MCP, a filter chip in Developer mode), Design 4 items 3 (flag flip first; test 9, which
   needs `rules.flightModel`) and 4 (the `from_build` wording), and the TypeScript browser
   mock's diff, which does not apply the table (its fixtures are all `@1`). The
   crafting-data spec's marker-keyed rows (same version on both sides) need a second key in
   the table; not built.
4. **Built (2026-12-27).** `_schema` on locally extracted files, at the versions the code has
   today (all 1), written by the store so no code key changes (Design 5). Not stamped: the
   derived search index, and files the `gamedata-port` harness writes.
5. Optional, owner's call: one sentence in the `item` and `compare` descriptions now, saying
   that ship boost values (`flight.boost*`) are under review and may be those of a flight
   model that is not in effect. True whatever the roll test says.

**After the gate, in this order:**

6. Upstream lands its phases 2 and 3 (extractor, guards). No publish yet.
7. Here: the ships domain replaced from that commit, `ifcs/` and `gamemode/` filters,
   `schemas: &[2]` with `rules.flightModel` in `needs`, the `starorg-data` fallback removed,
   tests 1 to 7 and 9.
8. Here: MCP `item` / `compare` additions and the description wording; `docs/mcp.md` (the
   table row, the correction paragraph); the crate README's status for `game-ships`.
9. Here: release, as `fix(ships)`. From this release on, `@1` dumps are refused and the fixed
   local code answers.
10. Upstream republishes LIVE and PTU as `@2`, after the agreed time. This app starts taking
    the dumps again with no further change.
11. Closeout: this spec to `status: done`; the dependency step of Design 1 as its own item.

## Open questions

1. **One producer.** Is a git dependency on upstream's `sc-gamedata` crate acceptable
   (Apache-2.0 into an MIT workspace, same author; `publish = false`; is
   `voidput/sc-gamedata-extractor` public, as a public app's build needs)? If not: a vendored
   copy with a sync script and a CI check that it equals a pinned upstream commit?
2. **Does upstream's ships domain fit this app's worker as it is?** Upstream opens the archive
   through its own `archive.rs`; here extraction runs in the memory-guarded worker. Peak memory
   of upstream's current domain is not measured here (today's local figure is 3.9 to 4.1 GB).
3. **Release order and waiting time.** How long after this app's release does upstream wait to
   republish, given installs that never update will extract with the old copy once `@2` is
   out? Is a notice in the app's update prompt wanted?
4. **`&[2]` or `&[1, 2]`.** This spec refuses `@1`. The cost is a 4.1 GB local extraction for
   every build that only has a `@1` dump, which fails under a memory limit below about 5 GB
   (`docs/mcp.md:359-360`). Acceptable, or should upstream republish more tags first?
5. **Interim wording** (phase 5): add the "under review" sentence before the gate, or say
   nothing until the test is flown?
6. **`compare` default**: hide the not-in-effect blocks unless `all` (as specced), or show them
   under a renamed prefix such as `notInEffect.`? Renaming departs from upstream's field names
   in answers.
7. **Should the model learn boost?** A description line such as "Boost: 140 s" would be the
   first user-facing use. Not proposed here: it would put an inferred value into `global.ini`.
8. **Developer mode's Diff and schema versions in general**: should it warn on any `_schema`
   mismatch between sides, not only ones with a `SCHEMA_CORRECTIONS` row?
9. **PTU 5.0.204** is installed here and newer than any build the upstream spec read the flag
   from. The guard covers a flip, but who checks the flag on a new PTU build before it is
   served: the `live.rs` test run by hand, or a line in `status`?
10. **Tracking issue**: not created (planning only). Create one when this goes active.

## Related

- Upstream spec: `docs/plans/specs/flight-model-blocks.md` in the `sc-gamedata` checkout
- [Local MCP server](../../mcp.md): tools, prebuilt datasets, the `_schema` table
- [starorg-gamedata README](../../../crates/starorg-gamedata/README.md): status of the port
- [v1 addendum](starorg-codex-v1-addendum.md): published dumps (section 1), Developer mode Diff (section 7.6)
- [Next](../next/backlog.md): where this is queued
