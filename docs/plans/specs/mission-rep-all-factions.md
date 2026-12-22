---
title: "Mission reputation: every faction a contract changes"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Mission reputation: every faction a contract changes

A contract can change reputation with several factions on success. Every career-board
(guild hall) contract pays two: a guild (`factionreputation_guild_industrial`, `_mercenary`,
`_transport`, `_science`) and the contracting company. Some contracts also take reputation
away from a rival faction on success. Before this change the generated text showed only the
first positive on-success entry (`Contract::reputation_gain`), so the second faction's gain
and every loss were dropped.

## Measurements (LIVE 5.0.205, cached local extraction)

- 2,562 released contracts: 376 change no reputation on success, 1,849 one faction, 337 two.
- Two-faction pairs: a guild plus a company on the board contracts (guild / company amounts
  50/50, 100/100, 100/50, 150/175, 200/400, 250/425, 300/425, 400/400), and a lawful / unlawful
  pair on others.
- 48 contracts take reputation away on success (`+400` with one faction, `−190,500` with its
  rival).
- No contract has a reputation entry on failure in this build. The failure lines are kept and
  get one line per faction when several factions lose.
- 472 contracts list the same faction twice on success, with different amounts (pairs such
  as 200/50, 100/50, 25/50, 25/100, 50/200, 75/100, 150/100, 100/400). The two entries differ
  by `contractResultReputationAmounts.reputationScope`: one is the faction's standing scope
  (`factionreputationscope`, `reputationscope_hauling`), the other `reputationscope_affinity`.
  The extraction reads it since `GAMEDATA_SCHEMA` 11 ([[mission-rep-toggles]]
  ([plain](mission-rep-toggles.md))): of the 472, 384 are standing plus affinity, 86 list the
  same standing scope twice and 2 list affinity twice.

## Rules

- **Order** (`model::rep_order`, the same in game text, the blueprint finder and its mock):
  gains before losses, guild records (`factionreputation_guild_*`) before other factions, then
  the faction record name. The order does not depend on the record order, which can change
  between builds. Guild first: it is the career track the board contract belongs to, and it is
  the same rule on every board contract.
- **One value per faction and contract** (`Contract::reputation_with`): on success the
  faction's first gain in the record, else its first loss; on failure the largest loss. This is
  the rule the single line always had, so a contract with one faction keeps exactly its old
  text. Two entries for one faction (two scopes) are neither added up nor maxed: they are
  separate tracks, and the `Requires: <rank>, N rep` line counts the standing scope.
- **MISSION DETAILS**: one line per faction, with the per-variant and range handling the single
  line had (`max_list` caps the variant labels):
  - `Reputation (Faction): 150 (Medium) · 200 (Hard)` for a gain.
  - `Reputation loss (Faction): 190,500` for a faction every variant takes reputation from: the
    label says loss, the value is its size.
  - `Failure: -1,000` when one faction loses on failure (as before), `Failure (Faction): -1,000`
    per faction when several do.
  - The faction name is the game's own. With several factions, one without a game name gets its
    record in words (`factionreputation_unlawful_x_y` reads `X Y`), so lines never share a
    label. A single faction without a game name keeps the plain `Reputation:` label.
  - A variant that does not pay a faction reads `none` in that faction's per-variant list.
- **Title tag**: one tag, `[N Rep]`, with N the largest of the factions' gains (each as above;
  a range over the title's contracts as before). When a contract pays one faction, or several
  the same amount, the tag is exactly what it was. Losses never go in the title. Since
  2026-12-20 the `title_rep_factions` setting (on by default) shows each faction's amount when
  they differ (`[250 / 425 Rep]`), and `rep_affinity` (on by default) splits off the affinity
  scope: see [[mission-rep-toggles]] ([plain](mission-rep-toggles.md)).
- **Blueprint finder** (`finder::Mission`, app contract `BlueprintMission`): `factions` and
  `reputation` list the factions it pays in the order above (they are the Reputation facet);
  the new `rep_changes` lists every faction with a signed amount text (`+150`, `+100–300`,
  `−190,500`) and the detail shows `Reputation: Guild +150, Company +175, Rival −900`. The
  mission list row names every faction it pays.
- **Telemetry mission details** (`ContractDetails::reputation`): one row per faction, with
  the amount and order above (three at most; no contract has more than two today). Before, it
  listed one row per entry, largest first, so a faction with two scopes showed twice and a
  rival's loss came first.
- **MCP `mission` tool**: prints the published missions dump as it is; contract reputation is
  not part of it. Not changed here.

## Checks

- `enhance/check.rs` rules (length, balanced EM tags, no broken `~mission()` tokens) hold for
  every contract: the full LIVE build drops nothing.
- `OUTPUT_VERSION` 18.

## Open questions (answered 2026-12-20)

- The same faction twice on one contract, and both amounts in the title tag: the owner chose
  both, each behind its own setting, on in Recommended: [[mission-rep-toggles]]
  ([plain](mission-rep-toggles.md)). With both settings off the text is the one described here.
- Guild before company: kept.
