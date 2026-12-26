---
title: "Wikelo trades: what he wants, what he gives, what changed"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Wikelo trades: what he wants, what he gives, what changed

Wikelo is the Banu trader of the Wikelo Emporium: he gives items, armour, weapons and ships for
collected items. The local MCP server holds his trades as a dataset but has no tool that
answers a question about them. This spec is the codex side: what is here today, what an MCP
client gets, and what to add. Partly built, see below.

## Built (2026-12-25)

On the data the local extractor and the published files already carry:

- `wikelo` (`crates/starorg-mcp/src/tools_recipes.rs`) with `reward`, `wants`, `have`, `trade`
  and `include_unreleased`, over the Wikelo screen's index (`src/wikelo.rs`, `facts`).
  Prerequisites and once-only come from `game-contracts` and `game-reputation` by contract name.
- `diff` of `wikelo`: the `trades` list by trade id. The change list lives there, not in
  `compare_to` / `from_build` arguments of `wikelo` (Design 4 proposed those).
- `how_to_obtain` names the trades that give an item or a ship, with their first hand-ins.

Not built, because the data is not there yet (upstream phase 1): respawn and life times,
locations, and a release flag on every trade. A trade counts as unreleased when it is flagged or
all its contracts are; `diff` sees only the flag in the trades file.

Choices made with the proposed answer of an open question below, for the owner to confirm:

| Question | Built as |
|---|---|
| 1 markers or a schema bump | No bump; a build without `summary.fromContracts` is compared without contract trades, with a note |
| 2 flagged trades | Hidden by the flags of their contracts, not by a name rule; `hiddenUnreleased` counts them |
| 3 weighted rewards | Weight shown, meaning under `notStated` |
| 4 repeatable | Under `notStated`, unless the contract is marked once-only |
| 5 standings | As recorded |
| 6 locations | Left out |
| 7 unresolved classes | The class is shown, marked `unresolved` |
| 8 `game-item-obtain` | Query-time joins, as in the crafting spec |
| 9 planner across trades | No; each trade is compared alone and the answer says so |
| 10 one tool or several | One, with selectors |

**Upstream.** The extractor's spec is `docs/plans/specs/wikelo-trades-data.md` in the
`sc-gamedata` checkout ("the upstream spec"; a draft of the same day, uncommitted there, read in
full). It extends `game-wikelo-trades` with `requires`, `availability`, timers (`respawnTime`,
`lifeTime` and their `...Variation`), `handler`, `missionType`, release flags on every trade
(`notForRelease`, `workInProgress`), `tags{}` and `locations[]`, all optional, and keeps the
schema at `game-wikelo-trades@1`. It adds no provenance field: that is owned by upstream's
crafting-data spec and lands in `game-item-obtain`. Field names below are its names; where the two specs disagree the
upstream spec is right and this one is corrected. The page spec is `wikelo-trades.md` in
`starorg-lab`.

## Problem and users

Who asks the codex what, through an LLM client of the MCP server:

| Question | Needs |
|---|---|
| "What does Wikelo want for a Polaris / the Idris / this armour?" | trade by reward: hand-ins with counts, prerequisites |
| "What can I get with 40 favours and 20 carinite?" | trades by what the player holds, with what is missing |
| "Which trades need item Y, and how many in total?" | reverse index, hand-in to trades |
| "Where do I find item Y that a trade needs?" | item provenance (shared with crafting, see Design 2) |
| "What trades were added or changed this patch / on PTU?" | a diff that knows a trade's parts |

### Mechanics, from the records

Checked here against the DataCore dumps in the `sc-gamedata` checkout (`.tmp/dcb-live`,
`.tmp/dcb-ptu`, dated 2026-11-27, no build stamp; the LIVE generator file is byte-size equal to
the one under `extracted-data`, stamped LIVE 4.10.201.48085) and the published files (LIVE
4.10.201.48085, PTU 5.0.203.55743). The counts agree with the upstream spec's.

- The internal codename is **TheCollector**. Reputation records use `Wikelo`; the standings'
  display keys use `Barter` (`RepStanding_Barter_Rank1_Name`). No shop record is involved.
- One record, `contracts/contractgenerator/thecollector`, holds every trade as a `Contract` in
  three handlers: `TheCollector_Small_Items` (40), `TheCollector_Standard` (7),
  `TheCollector_Vehicles` (42 LIVE, 47 PTU).
- Hand-ins come from the `ContractTemplate` (53 template trades) or from the contract's
  override of the shared template `itemresourcegathering_thecollector` (37 contract trades
  LIVE, 42 PTU: most ship trades). Two hand-ins are resources, in SCU.
- A trade pays items, reputation (61 trades) and blueprint pools. Weighted item results hold
  one group with one to several awards; in the published LIVE file the group's weight is 1 on
  33 trades, 0.25 on 3 and 0.15 on 1 (`rewards[].weighting`). What a weight under 1 on the
  only group does is not stated.
- **Prerequisites**: Small Items and Vehicles need a completion tag (`IntroDone`) that only
  `TheCollector_Intro` grants; all three handlers need CrimeStat 0 to 2; two contracts need
  reputation (`..._Small_Kruger_Wolf_Unique`: standing `Wikelo_001` to `_002`;
  `..._Super_Idris`: `Wikelo_002`). Standings in `game-reputation`: `_000` New Customer 0,
  `_001` Very Good Customer 340, `_002` Very Best Customer 999, `_003` (no name) 999.
- **18 contracts are flagged `notForRelease`**, 17 of them named `...(DO_NOT_USE_NOW_LOOT)` or
  `...(DO_NOT_USE_STORE_EXCLUSIVE)` (the other is `CollectorBlueprintFlowTest`). What the flag
  means for a player is read from those names; no record says.
- Places: five mission location templates carry the drop-off tag (upstream), and
  `game-starmap` holds four `TheCollectorAsteroid_*` objects described as the Emporium.

## What exists today

Checked in this checkout on 2026-12-13, branch `feat/mission-rewards-details`, with uncommitted
work in several files named below (line numbers are the working tree's).

| What | file:line | State |
|---|---|---|
| Local extractor domain | `crates/starorg-gamedata/src/domains/wikelo.rs` (681 lines; upstream's is 1,147) | Template trades only (`parse_wikelo_trade` :341, filters :370-375). Rewards joined from the generator (`with_rewards` :195) are **uncommitted**; at `HEAD` there is only `rewardInferred`, a guess from the record name (`split_record_name` :326). |
| What that copy drops | same file | Contract trades (37 LIVE: the names in its own `summary.contractsWithoutTemplateTrade`, :449-451), resource hand-ins, `repRewards`, `blueprintRewards`, `title`, `maxPerPlayer`, `notForRelease`, `totalResourceDemand`, `_schema`. |
| Dump acceptance | `crates/starorg-mcp/src/prebuilt.rs:236`; typed check :183-185; schema check :364-373 | `schemas: &[1]`, `verified: V200`, `needs` `trades`, `totalDemand`, `summary`. Takes the 90-trade file and the unstamped 53-trade file of 4.10.200.58746 alike. |
| Typed reader | `crates/starorg-gamedata/src/query/obtain.rs:72-77` | `WikeloTradeLike { name, reward_inferred }`. Hand-ins and rewards are not modelled. |
| Only use of the trades | `obtain.rs:1705-1718`; shown at `obtain.rs:2027-2036`, `query/where_.rs:184-195` | When an item has no contract award, trades whose squashed `rewardInferred` equals the squashed item name become "Wikelo trade, reward inferred from its name". |
| Wikelo rewards as contract awards | `crates/starorg-gamedata/src/domains/item_sources.rs:408-496` (uncommitted rewrite); `obtain.rs:1644` | `game-item-sources.contractAwards` lists what collector contracts award, flagged contracts left out. This is where "Wikelo gives X" comes from today. |
| MCP `how_to_obtain` | definition `crates/starorg-mcp/src/tools.rs:202-204`; body :1245; corpus :531-534 | Row: method `contract` (or `wikelo`), the contract's title or debug name, effort 2. No hand-ins. |
| MCP `mission` | `tools.rs:1297`, awards :1369-1378 | "TheCollector" lists collector contracts and what they award. No hand-ins. |
| MCP `diff` | `tools.rs:1673`; alias `wikelo` :1594; keys :1612-1629; `match` :1714; leaf cap :1645 | The only tool that returns trade rows. Keyed by `id` (unique). |
| Item resolver | `tools.rs:753-796` | Item-tags and ship-components only. Ships are not items. |
| App model, `global.ini` | `crates/starorg-core/src/enhance/quest.rs:10-12`, :24 | Wikelo is excluded on purpose: `TRADE_GENERATORS` keeps collector hand-ins out of "Used in" hints. No trade struct in `starorg-core` or `starorg-data`. |
| Tests, fixtures | `wikelo.rs:458-681` (unit, synthetic); `crates/starorg-mcp/tests/tools.rs:110` (`{"trades": []}`) | No MCP test has a trade in it. |
| Docs | `docs/mcp.md:74`, `:298` | "contract/Wikelo reward"; the dump row. |
| `starorg-codex-patches` | whole tree | Not related: text patches, no file mentions Wikelo or the collector. |

### What an MCP client gets today

From reading the code and joining the cached files (`~/.cache/starorg-codex/mcp`) and the
published files with a script. The server was **not** run for this.

| Question | Answer today | Verdict |
|---|---|---|
| "What does Wikelo want for X" | No tool returns hand-ins. `how_to_obtain` on a rewarded item says "contract award: <title>". | Missing |
| The same for a ship | `resolve` finds no ship; "polaris" matches 15 items (first: "Polaris Bit", itself a hand-in). 37 of 153 awarded classes on LIVE are ships. | Wrong item, silently |
| "Which trades need Y", "what can I get with these" | Nothing. `totalDemand` is in the file; no tool reads it. | Missing |
| "What changed", `diff dataset=wikelo` | Right when both sides are dumps: LIVE to PTU is 5 added (Ironclad Assault and Base, Pitbull, Starlite, Tiburon), 2 changed, as raw leaves capped at 8. `match: "idris"` finds nothing: the filter tests the key, a GUID. | Partly |
| The same with mixed sources | Here LIVE is from a dump (`game-wikelo-trades.stamp`: `dump:4.10.201.48085@r8`); the cached PTU builds (5.0.204.x) have no published dump, so PTU is extracted locally: 53 trades in the short shape against 90. Every shared trade "changed", 37 "removed". | Wrong |
| Prerequisites, repeat rules | Not in the dataset yet (upstream phase 1). This app reads no `game-contracts`. | Missing |
| Is the trade obtainable | 15 template trades whose only contract is flagged carry no flag (the file flags 3 contract trades). | Stated as available |

## Design

### 1. Data source

**Consume the published dataset; make the local fallback the same file.** As the
flight-model-blocks spec in this folder decides and the crafting-data spec follows (Design 1,
"one producer": wholesale replace now, crate dependency later):
local extraction stays, because the dump reader is "an augment for speed, never a
replacement" (`prebuilt.rs:3-6`) and this machine's PTU builds have no dump, but the local
domain stops being a hand-kept copy.

1. **Replace `domains/wikelo.rs` wholesale** with upstream's file, first at its current
   commit (contract trades), again at the commit that lands the upstream spec's phases 1 and
   2. It adds the `reputation`, `factions/factionreputation` and `crafting/blueprintrewards`
   filters (later `tagdatabase` and five location templates) and needs localization. The
   uncommitted reward work here is a subset of upstream's and is dropped, not merged. Check:
   `scripts/compare-gamedata.sh --domain game-wikelo-trades` against the published file of the
   same build reports no difference. When the flight-model spec's pinned crate dependency
   lands, this file goes with it. No field is ported by hand.
2. **Stamp** local output `_schema: "game-wikelo-trades@1"` (flight-model phase 4).
3. **Pin by marker, since upstream does not bump** (the same mechanism as the crafting-data
   spec; the flight spec changes `schemas` only because upstream bumps `game-ships`). `@1`
   already covers two shapes (53 trades unstamped, 90 stamped) and will cover a third. The row
   at `prebuilt.rs:236` keeps `schemas: &[1]`, drops `verified: V200`, and `needs` gains
   `summary.fromContracts` now and `summary.withRequires` with the second replacement. The typed check reads the full `Trade`
   (Design 2), so a file the tool cannot read is refused, not half-answered.

**Release order.** No bad window on the dump side: old apps keep accepting `@1` and ignore the
new fields (the upstream spec's "effect: none" holds). The risk is the other way round: an
app that adds `summary.withRequires` to `needs` before upstream publishes refuses every dump
and extracts locally. That is correct only if step 1 shipped in the same release, so the
marker and the replaced domain always land together. A changed row changes the rule key, so
files taken under the old row go out of service on their own. The order is otherwise the
flight spec's and the crafting spec's: the app release first, upstream's publish of the new
shape after it, because an older app's `diff` has no corrections table (Design 4).

One correction for the upstream spec's consumer table: this app is not only a reader of the
dump. Its local copy writes a 53-trade file under the same dataset name; until step 1 ships,
no upstream change reaches a user whose build has no dump.

### 2. Model

A query module, `crates/starorg-gamedata/src/query/wikelo.rs`, beside `obtain.rs`. Nothing in
`starorg-core::model`: no name or description line reads a trade, and `quest.rs` keeps its
exclusion.

```rust
pub struct Trade {            // one row of trades[], read in full (replaces WikeloTradeLike)
    pub id: String,           // unique; `name` is not (TheCollector_FoodOrder is two trades)
    pub name: String, pub title: Option<String>,
    pub handler: Option<String>,           // group by this; `category` is a name fragment
    pub mission_type: Option<String>,      // "wikelo_smallitems" | "wikelo_ships"
    pub source: Option<String>,            // "contract", or absent on a template trade
    pub hand_ins: Vec<HandIn>,             // item, amount, max_amount, kind ("resource" = SCU)
    pub rewards: Vec<Reward>,              // item, amount, weighting, source: award | inferred
    pub rep_rewards: Vec<RepReward>, pub blueprint_rewards: Vec<PoolReward>,
    pub contracts: Vec<String>, pub max_per_player: Option<f64>,
    pub not_for_release: bool, pub work_in_progress: bool,
    pub requires: Option<Requires>,        // crimeStat, completedTags, reputation
    pub availability: Option<Availability>,
    pub respawn_time: Option<f64>, pub respawn_time_variation: Option<f64>,
    pub life_time: Option<f64>, pub life_time_variation: Option<f64>,
}
pub struct WikeloIndex { by_id, by_reward_class, by_hand_in_class, by_contract, tags, locations }
```

`Requires` and `Availability` are upstream's `game-contracts` shapes, one reader type for both.
Joins, all at query time:

| Join | Through | LIVE 4.10.201.48085 |
|---|---|---|
| Item names | `game-item-tags` `className`, then ship-components (`extra_items`, `tools.rs:437`) | 111 of 153 reward classes; 118 of 122 hand-ins |
| Ship rewards | `game-ships` `recordName` stem | 37 reward classes |
| Unresolved | class name kept, `nameStatus: "unresolved"` | 5 ATLS reward classes; hand-in `argo_atls` |
| Resources | `kind: "resource"`, unit SCU, no item join | `Savrilium`, `Quantanium` |
| Blueprints granted | `blueprintRewards[].pool` to `game-blueprints.rewardPools[].name` | 8 trades (13 PTU) |
| Unlock | `requires.completedTags` to `tags{}.grantedBy` | `IntroDone`, from `TheCollector_Intro` |
| Standing needed | `requires.reputation` to `game-reputation.byOrganisation.Wikelo` | 2 trades |
| Award to trade | `ContractAward.contract` to `Trade.contracts[]` | gives `how_to_obtain` its hand-ins |

The name-guess path (`wikelo_inferred`) stays only for trades whose sole reward is `inferred`
(3 on LIVE).

**Item provenance** is not designed here. Upstream owns the data in its crafting-data spec
("Item provenance (owned here)": `mined` rows and vehicle rows in `game-item-obtain`, its phase
4; upstream's Wikelo spec adds no provenance field). The codex side is designed once, in
[crafting-data](crafting-data.md), Design 5: one `obtain` function for every tool, the fixed
wording, and the decision on reading `game-item-obtain`. This spec only uses it: each hand-in
carries that section's summary row, or `sources: "none in the game data read"`. What that
leaves open for Wikelo today: no harvestable, creature-drop or mission-carryable source;
upstream counts 16 of 120 LIVE hand-ins with no `game-item-obtain` row at all, and 42 of 153
reward classes (ships, ATLS suits) with no item row until its vehicle rows land.

### 3. MCP tools

**New tool `wikelo`**: one tool, one of four selectors (none lists all trades, paged).

| Input | Meaning |
|---|---|
| `reward` | Item or ship name, class or key: trades that give it |
| `wants` | Item: trades that ask for it, amount per trade and the sum |
| `have` | `[{item, count}]`: trades fully covered, then partly covered with `missing[]` |
| `trade` | A trade id, record name or title |
| `compare_to` / `from_build` | A channel or cached build: answer as a change list (Design 4) |
| `include_unreleased` | Also flagged trades (default false; counted in `hiddenUnreleased`) |
| `channel`, `limit`, `cursor` | As every tool |

A trade in an answer: `id`, `name`, `title`, `kind` (`template` / `contract`), `handler`,
`handIns[]` (`item`, `name`, `amount`, `unit`, `sources`), `rewards[]` (`item`, `name`, `type`
item / ship / unresolved, `amount`, `source`), `reputationGain[]`, `blueprints[]`, `requires`
(with the tag's name and granting contract, the standing's name and minimum), `availability`,
`maxPerPlayer`, `unreleased`, and `notStated[]`: fixed lines, each only where it applies.

- "Whether a finished trade is offered again is not stated (`onceOnly` false, at most
  `maxPerPlayer` at a time)."
- "When the blueprint is granted is not stated: its result flag is the second of five, never
  the first."
- "The rewards share one weighted group (its `weighting` is shown). That every listed reward
  is given, and what a weight under 1 does, are not stated."
- "Item rewards are read as given on success from the first of five outcome flags; which
  outcome each flag stands for is not stated." (upstream's `_assumptions[0]`)
- "`unreleased` is the files' `notForRelease` flag. Whether a flagged trade is offered in game
  is not stated." (on flagged trades, and beside `hiddenUnreleased`)
- "A trade that is both a template and a contract trade (`TheCollector_FoodOrder`): which one
  the game offers is not stated."
- "That the contract's hand-in list replaces the template's is inferred (the template has
  none)."
- "Times (`respawnTime`, `lifeTime`) have no unit in the records."
- "Prerequisites are not in this build's data." (files without `summary.withRequires`)
- "Reward read from the record's name, not from a reward record." (`source: inferred`)

`have` compares counts per trade: it is this server's arithmetic over the recorded amounts,
and `covered` means "the listed hand-in counts are met", not "the trade is available". It does
not plan several trades from one stock, and its `note` says both. Prerequisites are shown, never used to hide a trade: the server cannot know a
player's standing.

**Tool description**, draft:

> Wikelo Emporium barter trades as the game files record them (internal name TheCollector):
> what each trade asks for and what it gives. `reward`: what he wants for an item or ship.
> `wants`: which trades need an item. `have`: which trades' hand-in counts a stock of items
> meets (a count comparison by this server, not a statement that a trade is available).
> Answers are game data of the build named in the answer, not tested in game: say "the game
> files list". Do not add locations, prices, drop rates, odds, cooldowns, repeat rules or
> steps the answer does not contain. Lines in `notStated` are unknown, not defaults: repeat
> them, do not resolve them. `source: inferred` is a guess from a record name. `requires` and
> `unreleased` are recorded flags and conditions: the server does not know a player's standing
> or whether a flagged trade is offered. PTU answers describe a test build and may never reach
> LIVE.

**Existing tools:**

- `how_to_obtain`: a ship name is looked up in the Wikelo index (not passed to `obtain`); a
  Wikelo row gains `trade` (id, title) and `handIns` (first five, with `handInCount`). The
  description adds "for a Wikelo trade's cost use `wikelo`".
- `diff`: `match` also tests the row's label (`tools.rs:1638`), so a name filters a dataset
  keyed by GUID. Fixes name filters on `blueprints` and `missions` too.
- `search`: no change.

### 4. Change tracking, LIVE and PTU

1. **A trade-aware change list** (`wikelo` with `compare_to` or `from_build`), by `id`:
   `added[]`, `removed[]`, and per changed trade `handIns` (`added`, `removed`, `amount` from
   and to, by item), `rewards`, `requires`, `unreleased` flips. Title text and array order are
   not changes. LIVE 4.10.201.48085 to PTU 5.0.203.55743 must give 5 added, 0 removed, 2
   changed (`TheCollector_Vehicle_DrakeClipper`, `..._L22_Wolf`: hand-ins and blueprints).
2. **Never compare two shapes.** `diff` and the change list read the markers
   (`summary.fromContracts`, `summary.withRequires`) on each side. Where one side lacks a
   marker, what it gates is left out of both sides and the answer says "N trades are not
   compared: one build's data was extracted without them". With Design 1 this stops happening
   for current builds.
3. **Extractor additions are not patch notes.** Published files of 4.10.200.58746 and older
   have 53 trades; 4.10.201.48085 has 90. The 37 came from the extractor (2026-11-30), not the
   patch, and the upstream additions will mark every trade changed once more (the upstream
   spec says so for SCMCP). Developer mode's Diff reads past builds with no schema check. Use
   the flight-model spec's `SCHEMA_CORRECTIONS` table with a marker column (that table is
   keyed by `_schema` version and both sides are `@1` here; the crafting-data spec needs the
   same extension, and it is the flight spec's owner's call): rows whose only difference a
   marker covers count as "same", under one line naming the correction.
4. **Channel in every answer**: the header carries `channel` and `build` (`tools.rs:798-808`);
   the description tells the client to name the build and call PTU content unreleased.
5. **`from_build`** on an older cache folder answers "was extracted by other code than this
   app's" (`store.rs:1108`) once the domain is replaced. Name the change, as the flight-model
   spec proposes.

## Tests

1. **Domain equals upstream** (ignored, needs an install): `compare-gamedata.sh --domain
   game-wikelo-trades`; unit tests arrive with upstream's file.
2. **Dump acceptance** (`prebuilt.rs` tests): `@1` with the markers accepted; without one,
   refused by `needs`; the unstamped 4.10.200.58746 shape refused.
3. **Fixture** cut from the published LIVE file: a template trade, a contract trade with a
   resource hand-in, the duplicate-name pair, a flagged trade, an inferred-only trade, a ship
   reward, an unresolved class, the Idris trade with `requires`. Replaces `{"trades": []}` at
   `crates/starorg-mcp/tests/tools.rs:110`.
4. **`wikelo` selectors**: `reward` by item name, ship name and class; `wants` sums equal
   `totalDemand`; `have` full and partial with `missing`; `trade` by id; the duplicate name
   answers both rows; flagged trades hidden and counted.
5. **Wording**: a blueprint trade carries the grant-timing line; a trade with a `weighting`
   under 1 carries the weight line; a flagged trade carries the `unreleased` line; a file
   without `summary.withRequires` carries the prerequisites line; the description contains
   "not tested in game", "notStated" and "count comparison".
6. **`how_to_obtain`**: a rewarded item's row has `trade` and `handIns`; a ship name reaches
   the Wikelo row, not an item sharing a word.
7. **`diff` `match`** by name on a GUID-keyed dataset.
8. **Change list**: LIVE and PTU fixtures give 5 / 0 / 2 with per-item hand-in changes; a
   53-trade side against a 90-trade side answers "not compared", not 37 added.
9. **Real archives** (`tests/live.rs`): every reward and hand-in class resolves or is on an
   allow-list, so a new unresolved class fails.

## Phases

1. **Fix what is wrong today**, no new tool: the domain replaced at upstream's current
   commit, the stamp, `summary.fromContracts` in `needs`, `diff` `match` by label, the shape
   guard. Tests 1, 2, 7.
2. **Model and the `wikelo` tool**: `reward`, `wants`, `trade`, list; `notStated`; the
   description; `docs/mcp.md`. Tests 3 to 5.
3. **`have`** and the `how_to_obtain` changes. Tests 4, 6.
4. **Change list** and the correction marker. Test 8.
5. **After upstream's phases 1 and 2**: the domain replaced again, `summary.withRequires` in
   `needs`, `requires` / `availability` / unlock in answers, flagged template trades hidden.
6. **Provenance per hand-in**, with the crafting-data spec's Design 5 (its phases 4 and 7).
7. Closeout: `docs/mcp.md`, changelog, this spec to `status: done`.

Phases 1 to 4 need nothing new from upstream.

## Open questions

1. **Markers instead of a bump.** Upstream keeps `@1` for a third shape. Is pinning by
   `summary.*` markers acceptable here, or should this app ask upstream for `@2`?
2. **Flagged trades before upstream phase 1.** Hide the 15 template trades by a name rule
   (`contracts[]` all contain `DO_NOT_USE`), or show them unmarked until the flag arrives?
   What `notForRelease` means for a player is itself read from the name (the Lab spec's W1).
3. **Weighted rewards.** State "all rewards of the group are given" (a gun with its 20
   magazines suggests it; the Lab spec assumes it as W2), or keep "not stated" until checked?
   Four LIVE trades have a group weight of 0.25 or 0.15, which the reading does not explain.
4. **Repeatable.** Upstream publishes no verdict. Keep the `notStated` line until someone
   finishes a trade and looks?
5. **Standings.** `Wikelo_002` and the unnamed `_003` both have minimum 999; the Wolf trade
   asks `_001` to `_002` and the Idris trade `_002`. Report as recorded?
6. **Locations.** Upstream's `locations[]` are record stems of five templates; what they
   resolve to and what "min 3, max 3" means is open there. Show them, show the four starmap
   objects, or leave place out until it resolves?
7. **Unresolved classes.** Where should the five ATLS reward classes and `argo_atls` get a
   name (the Lab spec asks upstream as G5)?
8. **`game-item-obtain`.** Asked once, in the crafting-data spec (its Design 5 and open
   question 7): take the derived dataset with upstream's post-pass as local fallback, or keep
   query-time joins. Wikelo needs its `mined` and vehicle rows for 16 hand-ins and 42 rewards.
9. **`have` across trades**: is a planner wanted (the Lab page's shopping list), or is that
   the page's job?
10. **One tool with selectors, or one per question?**
11. **Not verified here**: the server was not run; the local domain's 53-trade count is read
    from the code and the published rows without `source`; the `.tmp/dcb-*` dumps carry no
    build stamp. No tracking issue was created.

## Related

- Upstream spec: `docs/plans/specs/wikelo-trades-data.md` and dataset note
  `docs/datasets/game-wikelo-trades.md` in the `sc-gamedata` checkout
- [Crafting data](crafting-data.md): the codex side of item provenance (Design 5) and blueprint sources
- [Flight model blocks](flight-model-blocks.md): one producer, pins, release order, `SCHEMA_CORRECTIONS`
- [Obtain hints](obtain-hints.md): the obtain datasets and their in-game use
- [Local MCP server](../../mcp.md): tools, prebuilt datasets, the `_schema` table
- [starorg-gamedata README](../../../crates/starorg-gamedata/README.md): status of the port
