---
title: "Mission reputation: per-faction title tag and affinity"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Mission reputation: per-faction title tag and affinity

Follows [[mission-rep-all-factions]] ([plain](mission-rep-all-factions.md)), which left two
open questions: the title tag form when a title's factions pay different amounts, and the
second reputation entry many contracts have for the same faction. Both became settings.

## Owner decisions (2026-12-20)

- "Both, but make a toggle for it in settings": each is its own profile setting, on in the
  Recommended preset (and in Everything; Minimal keeps the shared mission settings, with
  contracts off).
- The title tag counts the faction's standing scope only, never affinity (the recommended
  answer, taken with the setting below on). That question was about contracts that pay a
  faction in both scopes; for a contract with no standing gain at all see Setting B (review
  of #117, 2026-12-20: it keeps its tag from the affinity, open for the owner to overrule).
- Guild before company stays (the order of [[mission-rep-all-factions]]).

## What the data shows (LIVE 5.0.205, cached local extraction, read only)

- Every `contractResultReputationAmounts` names a `reputationScope` (3,467 entries over the
  131 contract generators). Scope records (`SReputationScopeParams`): the faction standing
  scopes (`factionreputationscope`, `reputationscope_guild`, `reputationscope_hauling`,
  `reputationscope_bounty_bountyhuntersguild`, a mission-provider scope, ...) and
  `ReputationScope_Affinity`.
- `ReputationScope_Affinity`: `scopeName` `Affinity`, `displayName`
  `@RepScope_MissionGiver_Default_Name` (stock text "Affinity"), `reputationCeiling` 10,000,
  `initialReputation` 0, 41 standings from `reputationstanding_affinity_ally_100` down to
  `reputationstanding_affinity_enemy_-100`. That is all the records say. What the game does
  with affinity in play (offers, prices, dialogue) is not verified.
- Released contracts, on success: 384 pay a faction in its standing scope and in affinity
  (2 list the affinity entry first), 37 pay a faction in affinity only, 86 list the same
  standing scope twice for one faction (`200` then `40`; the first gain counts, as before: not
  added up, not verified in game), 2 list affinity twice. No contract has an affinity entry on
  failure.
- The earlier spec's "472 contracts list the same faction twice" counted the 384, the 86 and
  the 2 together.

## Extraction

`ReputationReward::scope`: the scope record's short name, lower case
(`contractResultReputationAmounts.reputationScope`). `GAMEDATA_SCHEMA` 11. `AFFINITY_SCOPE` is
`reputationscope_affinity`; every other scope (and an entry without one) is the standing track
(`RepTrack::Standing`). `RepTrack::Any` is the rule before: the faction's first gain whatever
its scope.

## Setting A: `title_rep_factions` ("Each faction's amount")

- When a title's contracts pay two factions different amounts, the `[N Rep]` tag shows each in
  the fixed order (guild first, then company: `rep_order`), joined with ` / `:
  `[250 / 425 Rep]`. Each faction keeps today's range form over the title's contracts
  (`[100–250 / 100–425 Rep]`), counting only the contracts that pay it.
- Equal amounts (or ranges) collapse to one (`[50 Rep]`). One paying faction: the tag of
  before, byte for byte. Losses never go in the title.
- 3 or more paying factions (`TITLE_REP_FACTIONS_MAX` = 2), counted by faction whatever their
  amounts: the largest gain, the form of before. None on LIVE today; listing two of three
  would hide one, and listing amounts without names would not say whose they are.
- Length: the game cuts the title header to one line. A title the per-faction tag would make
  longer than `TITLE_SPLIT_MAX_CHARS` = 80 visible characters (EM tags not counted, a
  `~mission(...)` token as written) keeps the largest. On LIVE this applies to 5 of 126 titles
  (81 to 88 characters); the longest title that keeps the per-faction tag is 71. The longest
  title with a Rep tag overall stays 99 (a single-faction title, unchanged).
- Off: the largest gain, as before.

## Setting B: `rep_affinity` ("Affinity reputation")

- MISSION DETAILS: under a faction's reputation line, `Affinity (Faction): N` for the affinity
  scope, with the same per-variant (`50 (Easy) · 100 (Hard)`, `none` for a variant that does
  not pay it) and range handling. Its own line rather than `250 · Affinity 50` on one line: the
  per-variant lists already use ` · `, so one line would be ambiguous.
- The reputation line then counts the standing scope only (first gain, else first loss), so
  the two contracts that list affinity first show their standing (`400`, not `100`). A faction
  paid only in affinity gets only the `Affinity` line. A loss reads `Affinity loss (Faction):`.
  A single faction without a game name keeps the plain labels (`Reputation:`, `Affinity:`).
- The word is the stock name of the scope ("Affinity").
- The title tag (with A on or off) counts each contract's standing scope only. A contract
  that gains no standing at all counts its affinity instead (`title_track`): 16 LIVE titles
  are mission-giver contracts paid only in affinity (the scope's `displayName` key is
  `RepScope_MissionGiver_Default_Name`), up to `[3,200 Rep]`, and counting standing only
  would leave them without a tag in the default preset. Their tag is the one of before.
  Consequence on LIVE: 3 titles change value, where a contract paid both tracks and the
  range had mixed them (`[25–100 Rep]` becomes `[25 Rep]`, `[100–400 Rep]` becomes
  `[400 Rep]`; one `[50 Rep]` becomes `[25–50 Rep]`); no title loses its tag.
- Failure lines count every entry either way (no affinity entry on failure in LIVE).
- Off: one line per faction with its first entry, whatever the scope, as before.

## Profiles and app

- Both are `[enhance.mission]` keys, `true` in `Mission::default()`, so in every preset. A
  saved profile (schema 3, sparse) has neither key and follows its preset, as the earlier added
  switches did (`spawns`, `repair_time`): an existing Recommended user gets both on with the
  next apply. The Recommended hash is unchanged (only differences count).
- No CLI flags: the CLI takes a profile (`--profile`), as for every mission switch.
- App: switches under Enhancements › Mission titles (A, nested under the reputation tag) and
  Mission descriptions (B); contract `MissionSettings`, the mock previews (Rust and TS) and the
  samples. The setup wizard only picks a preset: no per-switch rows there.
- Blueprint finder (`RepChange::affinity`) and telemetry mission details
  (`ReputationGain::affinity`, up to 4 rows): one row per faction and track, standing then
  affinity, whatever setting B says. Why not follow it: these views are not the game text,
  have room for both, and the finder spans channels and is cached per build (no profile).
  The standing amount is the same as the mission text with B on.
- `OUTPUT_VERSION` 19.

## Measurements (LIVE 5.0.205, old = `origin/dev` 1ff5269, read-only `build`)

| Preset, A / B | strings changed | titles | descriptions | dropped |
| --- | --- | --- | --- | --- |
| Recommended on / on (default) | 246 | 121 | 125 | 0 |
| Recommended on / off | 121 | 121 | 0 | 0 |
| Recommended off / on | 128 | 3 | 125 | 0 |
| Recommended off / off | 0 (byte-identical) | | | 0 |
| Everything | same as Recommended | | | 0 |
| Minimal (contracts off) | 0 in every combination | | | 0 |

- Every changed title differs only in its `[... Rep]` tag; every changed description only in
  its `Reputation` / `Affinity` lines (125 gain one `Affinity` line; 20 of them have it in place
  of the `Reputation` line). EM tags balanced and `~mission()` tokens unchanged in every
  changed string. Mission title edits 800 and descriptions 988 in every combination: no title
  loses its tag (re-measured after the #117 review fixes).
- Longest changed title 71 visible characters (88 without the cap); longest changed
  description 1,954 characters, longest mission description overall 3,123 (unchanged).
