---
title: "Added in: the game version that added a blueprint or mission"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Added in: the game version that added a blueprint or mission

The owner asked for "when / what game version" a mission or blueprint was added. Tracking issue:
[#112](https://github.com/voidput/starorg-codex/issues/112).

## Decisions

- **App views only.** The Blueprints page shows it (Table, Collection, Plan, the blueprint
  heading and the mission facts). The enhance output and `global.ini` do not change, so
  `OUTPUT_VERSION` stays.
- **Data: a published index plus local tracking**, merged per id: the index wins when it has
  the id, else the local record, else nothing is shown.
- **The index** is `first-seen.json` (schema `first-seen@1`) at the root of
  `voidput/sc-gamedata-dumps` on `main`, never a build tag. It lists every published build in
  version order and, for the kinds `blueprints` and `contracts`, each id's first build, first
  LIVE build and (when removed) last build, all as indices into `builds[]`. There is no
  `missions` (broker entries) kind: a mission's date is its contracts'.
- **Fetch** reuses the prebuilt-data transport (`starorg-net`'s `GitHubTransport`): the
  repository is checked by its GitHub id first, no redirect is followed, the user agent is the
  only header. One request: `raw.githubusercontent.com/voidput/sc-gamedata-dumps/main/first-seen.json`.
  Governed by the prebuilt data switch (Settings -> Game, `[data] prebuilt_dumps`): no new
  switch; off = never fetched and the cached copy not used.
- **Checks:** at most 4 MB; `_schema` must be exactly `first-seen@1` (another schema is ignored
  quietly, the old copy kept); every index in range; a kind's baseline is its first build;
  first LIVE and last seen not before the first sighting; ids and build strings plain.
- **Cache and cadence:** `<cache>/first-seen/first-seen.json`, written only after the checks
  pass, so the last good copy stays for offline use. Asked again a day after an answer (a good
  copy, or another schema: then nothing is stored and the next try still waits a day), an hour
  after a failure, at once only when the copy stored last time is gone (`checked.json` beside
  it records the time, the outcome and whether a copy was stored). The download runs in a
  background thread started when the Blueprints page asks for its data; no screen waits for
  it. While it runs the finder answer says so (`added_refreshing`) and the page asks again
  every 4 seconds, at most 8 times per channel and scope, keeping what it shows until the new
  answer replaces it: a first download shows without leaving the page.
- **Local tracking:** `<data>/first-seen-local.json` (schema 2) records the builds this
  install read (`Data.Version`, short version, channel) and, per kind and id, the oldest of
  them it was seen in and the oldest LIVE one, written whenever the app reads a build's game
  data (once per build and channel per run). Builds are ordered by **version**, not by when
  they were read: short version, then the build's own numbers after the first two (an old
  `1.0.191.x` of a 4.10 branch is a 4.10 build before `4.10.197.x`). **Baseline:** every channel
  read before any channel's build changes (the first run reads LIVE, PTU and a stale HOTFIX in
  any order: all of them), so the first run claims nothing. After that an id is "added in" its
  oldest build only when an older build of the kind was read (and so lacked it); an id whose
  oldest build is a baseline, or has nothing older read before it (a stale channel met later),
  is only "`<version>` or earlier". At most 1,000 builds and 200,000 ids per kind; a file of
  another schema or out of shape is started over. It is used only for ids the index does not
  have (builds newer than the index, PTU or HOTFIX builds it lacks, the switch off), and is
  never sent anywhere.
- **Ids:** the blueprint record GUID and the contract GUID, lower case. Checked against a local
  LIVE 5.0 build's game data: all 1,721 blueprint ids and all 2,968 contract ids of that build
  are in the index, same GUIDs, same case. The finder's blueprint key is the same id lower
  cased; a blueprint without an id falls back to its record name on both sides.
- **CLI and MCP:** they make no request (they link no HTTP client for this). They do not read
  the cached copy in this change either: no MCP or CLI result carries a blueprint's or a
  contract's first build today without extra work, so `added_in` there is left for later.
  `starorg_core::first_seen::cached_index` reads the cache without the network, so adding it
  is cheap when wanted.

## Wording

- The headline is the short version: **Added in 5.0**. The full build is in the tooltip and
  the detail text only.
- **Baseline entries** (already in the oldest build the index has for that kind) read
  **4.10 or earlier**, never "added in" that build. The oldest published blueprints build reads
  version `1.0`, which says nothing; it sorts before the first 4.10 build in the index's
  version order, so "4.10 or earlier" is the honest wording: the next build in `builds[]` with
  a real version (major version 2 or more) stands in. Lists leave baseline entries without a
  chip (so the new ones stand out); the blueprint heading shows a muted chip.
- **Gaps:** contracts were published for 4.10.201 and from 5.0.203 on. A contract first seen in
  a build after a gap in its kind's builds says "may date from build `<first missing build>`"
  in the detail; the short version stays right.
- **First LIVE build** ("On LIVE from build ..."): said only when every build from the first
  sighting up to it has a channel (the oldest builds have none, so one of them may have been
  LIVE already), and never for "or earlier" entries.
- **PTU only:** no first LIVE build yet, and every build it was in has a channel: the chip
  adds "· PTU" and a dashed outline. For the local record this is said only when a LIVE build
  no older than its first sighting was read and lacked it.
- **Removed:** a last sighting gives "Removed in build `<next build>`" when the next build of
  all is published for the kind; across builds not published for it, only "Removed after build
  `<last build>`". The chip adds "· removed".
- **An untrusted first build** (a `1.x` version, no patch) that is not the baseline still
  answers from the index, as "`<next real version>` or earlier"; it never falls through to the
  local record.
- **A mission** (the contracts sharing one title) is merged over its contracts (over the index
  when it knows any of them, else over the local record): the headline (version, first build,
  "or earlier", gap) of the earliest; the earliest first LIVE build of any; PTU only when all
  are; removed only when all are, as of the last to go.

## UI

- Chip (`AddedChip.svelte`): Table row (under the name, beside the maker), Collection tile
  (beside the type line, so it never runs past the tile), Plan list rows (blueprints and
  missions), the blueprint heading (with baseline). Same height as the other badges, no layout
  shift; text and icon, never colour alone. In list rows and tiles it is `compact`: the label
  only, PTU only as the dashed outline and removed as a struck-through label (each also said
  to screen readers), so the line beside it keeps its room. The details are the tooltip; the
  accessible name stays short (a row button does not read every detail), and the details are
  spelled out as text in the blueprint heading and the mission facts.
- Mission facts gain **Added** (`5.0 (build 5.0.110.2, may date from 5.0.100.1)`,
  `5.0, PTU only so far`, `4.10 or earlier`): the first build and the gap caveat without the
  tooltip.
- **More filters -> New in:** the versions the blueprints were added in, newest first; "or
  earlier" entries belong to none. **More filters -> Mission new in:** the versions one of a
  blueprint's missions (on the channels in view) was added in; in the Plan's Missions list it
  also keeps only those missions, so the missions a version added can be listed. Values are
  bare versions (the label says what they are). Cleared with the other filters, remembered
  with them. The Missions list keeps its own order (most still to get first): no Added sort
  there.
- **Sort: Added in** (first click newest first; unknown last both ways).

## Contract

- `AddedIn` (`version`, `build`, `at_or_before`, `live`, `ptu_only`, `removed`, `earlier`,
  `origin: 'index' | 'local'`), `added: AddedIn | null` on `BlueprintRow` and
  `BlueprintMission`; `added_refreshing: bool` on `BlueprintFinder` (a download of the index
  is in flight). Rust `contract/types.rs` and TS `types.ts` by hand; samples regenerated
  from the Rust mock (`mock_finder.rs` holds a synthetic index and local record).
- The core finder's `Mission` carries its contract ids in a field that takes no part in
  comparisons, so the same mission on two channels stays one entry with their ids joined.

## Code

- `crates/starorg-core/src/first_seen.rs`: parse and check, local record, merge, cache and
  refresh (`IndexTransport` trait, no network).
- `crates/starorg-net/src/lib.rs`: `IndexTransport` for `GitHubTransport` (`main` branch).
- `app/src-tauri/src/contract/real/first_seen.rs`: the switch, the background refresh, the
  local record on every game data read.
- `app/src/lib/addedin.ts`, `AddedChip.svelte`, `bpfinder.ts` (facet and sort), `bpdetail.ts`.

## Checks

- Core and net unit tests (synthetic index: size cap on valid JSON, gaps in a kind's builds,
  channel-less builds, untrusted first builds, mission merge, cadence after another schema and
  a lost copy, local version order over several channels and older builds, the local bounds),
  the app's real-backend tests (first read = baseline, nothing fetched by a test source; the
  switch off = no request and the cached copy unused, on = one background download that the
  answer reports until it lands), `tests/addedin.test.ts`, render shots
  `bp-added-sort`, `bp-new-in`, `bp-added-detail`, `bp-added-collection`, `bp-mission-new-in` in
  `scripts/render-blueprints.cjs`.
- `first_seen_index_live` (`starorg-net`, ignored, network): one read-only fetch of the real
  index through this transport, parse and merge, counts only.
