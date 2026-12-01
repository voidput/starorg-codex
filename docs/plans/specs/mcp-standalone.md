---
title: "Standalone MCP: game data from the published dumps, UEX and the wikis, no install needed"
tags: [docs, plans, specs]
status: active
updated: 2026-11-30
---

# Standalone MCP: game data from the published dumps, UEX and the wikis

Today `starorg-codex mcp` needs a Star Citizen install: every dataset is extracted from the
channel's `Data.p4k`, or taken from a prebuilt dump of that exact build when the app has
downloaded one. This spec adds a **standalone mode** that needs no game, reads the published
dumps (`voidput/sc-gamedata-dumps`) over the network, and adds the tools SCMCP
(`voidput/SCMCP`) has that Codex lacks, so SCMCP can be retired.

Decided with the owner (2026-11-30): network in the CLI **behind a flag**; cover all four
SCMCP areas: patch-history diffs, generic dataset search, UEX economy tools, wiki lookups.

## Objective

One MCP server for an assistant, on a machine with or without the game:

- `starorg-codex mcp --online` (standalone, no install needed) and `starorg-codex mcp
  --online` on a machine with the game (local first, network for what is missing).
- Every tool Codex has today, answered from the dumps of the newest published build of each
  channel (LIVE, PTU), or a named build.
- SCMCP's tools, by area, with the same or better answers:

| SCMCP | Codex | How |
|---|---|---|
| `sc_list_builds` | `builds` (new) | The dump releases, newest first, with channel, build, revision |
| `sc_diff_versions` | `diff` (extended) | `from_build` / `to_build` take any published build, not only a cached one |
| `sc_local_datasets`, `sc_search_local`, `sc_read_local_collection`, `sc_get_vocabulary` | `datasets`, `dataset_search`, `dataset_read` (new) | Generic, over any `game-*` dataset of a build (cache or dump) |
| `uex_get_commodities`, `_prices`, `_averages`, `_terminals` | `commodity`, `commodity_prices`, `terminals` (new) | UEX API, cached; the existing `where_to_buy`/`shop_inventory` stay |
| `uex_get_trade_routes`, `uex_get_commodity_ranking` | `trade_routes`, `commodity_ranking` (new) | UEX API endpoints, cached |
| `scw_search`, `scw_get_vehicle`, `scw_get_item` | `wiki_search`, `wiki_page` (new, source `scw`) | api.star-citizen.wiki |
| `sct_search`, `sct_get_article` | `wiki_search`, `wiki_page` (source `sct`) | starcitizen.tools MediaWiki API |

Out of scope: a Docker image (SCMCP has one; can follow), writing anything to the game.

## Network rule

`ci.yml` keeps a check that the CLI's dependency tree holds no HTTP client. That rule stays
for the default build. The network moves behind a **cargo feature** `online` on
`starorg-cli` (pulling `starorg-net`), on in release builds, and a **runtime flag**
`--online` on `mcp`: without the flag no request is ever made, whatever the build.

- CI: the existing check runs on `--no-default-features` (no client); a second job builds
  with `online` and checks the client is only `ureq` (the app's).
- Hosts asked, all over HTTPS, with a `StarOrg-Codex/<version> (+repo URL)` User-Agent and no
  user data: `api.github.com` and `raw.githubusercontent.com` (dumps), `api.uexcorp.space`
  (UEX; token only when set), `api.star-citizen.wiki` and `starcitizen.tools` (wikis).
- Tokens from the environment only (`UEX_TOKEN`, `GITHUB_TOKEN`), never from a tool's
  arguments, never in an answer or a log line.
- Every answer from the network is cached on disk under `<cache>/mcp/online/` (dumps by
  commit, UEX for 5 minutes, wikis for 1 hour) so a busy assistant does not hammer anyone.

## Standalone channels

Without an install the store has no `ChannelSource` with a `Data.p4k`. New: a **dump
channel** (`ChannelSource` with `p4k: None`, build from the newest dump release of that
channel). Its extractor is a no-op (a dataset is downloaded or not there). With an install,
local channels stay as now and `--online` lets them take dumps (today only the app does).

**Redacted prose.** The dumps hold no CIG prose (descriptions, long titles): today a download
is filled from the build's own string table, extracted locally, and refused without it. A dump
channel has no local string table, so it serves the dump **unfilled**: names, stats, prices,
loot, mining, crafting work; descriptions are absent, and the answer says so once
(`descriptions: not available without a game install`). Nothing tries to fetch CIG text
from elsewhere.

## Commands

```sh
starorg-codex mcp --online                    # standalone if no install is found
starorg-codex mcp --online --channel PTU      # default channel for tools
starorg-codex mcp --online --http             # also over HTTP (existing flag)
UEX_TOKEN=... starorg-codex mcp --online      # UEX tools with a token
```

Gates as today (`cargo fmt`, `clippy -D warnings`, workspace tests, the CLI dependency
check in both builds).

## Structure

- `crates/starorg-mcp/src/online/` (new): `builds.rs` (dump releases, the `builds` tool),
  `generic.rs` (`datasets`, `dataset_search`, `dataset_read`), `uex_tools.rs`, `wiki.rs`.
  Network only through traits (as `DumpTransport`, `UexTransport`), so tests use fakes.
- `starorg-net`: a `WikiTransport` (two hosts) and UEX's extra endpoints.
- `starorg-mcp/src/store.rs`: dump channels (`p4k: None`), `allow_unfilled`.
- `starorg-cli`: feature `online`, flag `--online`, transports wired in `mcp_cmd.rs`.
- Docs: `docs/mcp.md` (Standalone mode, every new tool, sources and licences: UEX
  attribution, wiki text CC BY-SA / CC BY-NC-SA travels with it), `docs/privacy.md` (hosts).

## Style

Tool answers as today: compact JSON, paginated (`limit`, `cursor`), names over ids, an
`inexact` object when a name was guessed, a `source` on every answer from the network
(`dump:<tag>@r<n>`, `uex`, `wiki:sct <url>`). Wiki text is returned as plain text, trimmed,
with the page URL and licence.

## Testing

- Fakes for every transport: no test touches the network.
- A dump channel answers `item`, `where_found`, `where_mined`, `how_to_obtain` from fixture
  dumps; descriptions are absent and said so.
- `builds` and `diff` across two fixture builds (added, removed, changed fields).
- Generic search over a fixture dataset; pagination.
- UEX and wiki tools from recorded answers; token never in output.
- Without `--online`: no transport is built (a test fails if one is asked).
- CI: the dependency check in both builds.

## Boundaries

- Always: no request without `--online`; tokens from the environment only; caches with
  limits; sources named.
- Ask first: new hosts; anything that sends user data; a Docker image.
- Never: CIG prose from any source but the player's own install; writing to the game from
  the MCP; scraping pages a site's API serves.

## Open questions

1. Release builds with `online` on by default (simplest) or a separate download? Proposed: on.
2. The app's MCP switch: also offer standalone tools (UEX, wikis, builds) there? Proposed:
   yes, same flag as a setting, later.
3. SCMCP's in-memory 5-minute cache vs an on-disk cache: proposed on disk (survives the
   client restarting the server).

## Phases

1. Network flag and feature, CI check in both builds; dump channels with unfilled prose;
   every existing tool working standalone.
2. `builds`, `diff` across published builds, generic dataset tools.
3. UEX tools (prices, averages, terminals, routes, ranking).
4. Wiki tools (both sources).
5. Docs, privacy, setup prompts mention standalone; retire SCMCP notes.
