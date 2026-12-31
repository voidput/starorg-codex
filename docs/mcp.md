---
title: Local MCP server (experimental)
tags: [docs, mcp, experimental]
updated: 2026-12-27
---

# Local MCP server (experimental)

StarOrg Codex can answer questions about your game data for an AI assistant on the same
computer (Claude Code, Claude Desktop, or any other [Model Context Protocol](https://modelcontextprotocol.io)
client): "where do I get the FS-9?", "does Pilot_A own the Arrowhead blueprint?", "what changed
in ships between LIVE and PTU?". It is **local** and **changes nothing**: it reads the game install and
the app's own folders, writes only its cache, and makes no network request. With a switch of its own on,
it also takes [drafts of cockpit designs](#cockpit-designs), which wait for you to save them.

Three ways to run it, same tools:

| | Command line, stdio | Command line, HTTP | App |
|---|---|---|---|
| Start | `starorg-codex mcp [--channel PTU]` | `starorg-codex mcp --http [--port 4100]` | Settings > Add-ons > Plugins > **Local MCP server** |
| Transport | stdio (the client starts the process) | streamable HTTP on `127.0.0.1`; a free port unless `--port` | streamable HTTP on `127.0.0.1`, a free port |
| Auth | none needed (only the client that started it can talk to it) | bearer token, new at every start unless `STARORG_MCP_TOKEN` gives one | bearer token, new at every start |
| Stops | when the client closes stdin | Ctrl+C | when switched off, and when the app exits |
| Default | - | - | **off**; the switch is not saved, so each app start begins off |

`mcp --http` prints the address, the token and the `claude mcp add` line (one JSON object with
`--json`), then a line per tool call. The `claude mcp add` line does not hold the token: Claude
Code reads it from `STARORG_MCP_CLIENT_TOKEN` (see [Connect a client](#connect-a-client)). With
`--port` and a token of your own in `STARORG_MCP_TOKEN` (32 or more letters and digits) the
address and token stay the same from start to start, so a client you connected once keeps
working; read [Fixed token](#a-fixed-token) first. It listens on `127.0.0.1` only.

The app's server is the built-in plugin `tools.starorg.mcp` ([user guide](user-guide.md#plugins)),
with a page of its own under Settings > Add-ons > **Plugins**. That page is its only place in
Settings: its switch (still never saved; turning it on asks about memory first), and under it the
address, the token, the copy buttons and **How to connect**. Same tools, same token rules. The
command-line server is not a plugin and is not in that list.

It answers 8 connections at once; one more waits for a free one, up to 12 seconds, then gets
`503`. Each connection carries one request and closes, so that is 8 requests in flight. A server
many clients share (one behind an MCP gateway) raises it with `--max-connections N` (1 to 1024).

## Let Claude set it up

Paste this into Claude Code. It checks that the command line tool is there, finds your game,
adds the server and confirms that it connected. It installs nothing. `starorg-codex mcp
--setup-prompt` prints the same text, and the Local MCP server's page in Settings > Add-ons > Plugins has
it under **How to connect** > **Prompt for Claude Code**.

```text
Set up the StarOrg Codex MCP server for me in Claude Code. It answers questions about my Star Citizen game data from the files on this computer. It is local and changes nothing in my game or my settings. If I allow it in the app, it also takes drafts of cockpit designs, which only I can save. It makes no network request.

Do these steps in order and tell me what each one showed:

1. Run `starorg-codex --version`. If the command is not found, stop and tell me to install the StarOrg Codex command line tool from https://github.com/voidput/starorg-codex/releases/latest and to put it on my PATH. Do not download or install anything yourself.
2. Run `starorg-codex channels`. It lists the Star Citizen installs it found (LIVE, PTU, ...). If it finds none, ask me for the folder that contains LIVE and use it as `--game-dir "<folder>"` in step 4.
3. Run `claude mcp list`. If a server named `starorg-codex` is already there and connected, skip step 4.
4. Run `claude mcp add --scope user starorg-codex -- starorg-codex mcp` (with a game folder from step 2: `claude mcp add --scope user starorg-codex -- starorg-codex --game-dir "<folder>" mcp`).
5. Run `claude mcp list` again and check that `starorg-codex` shows as connected. If it does not, show me the error and stop.
6. Tell me to start a new Claude Code session (or run `/mcp`) so the tools load. Then I can ask things like "where do I get the FS-9?" or "what changed in ships between LIVE and PTU?".

Good to know: the first question about a game build reads the game files once and can take up to a minute; later answers are fast. To undo all of this: `claude mcp remove starorg-codex`.
```

### Claude chat app (Claude Desktop)

The chat app cannot run commands, so its prompt has Claude walk you through the steps instead:
find the tool's full path, add the server to the app's config file, restart, check. Paste it
into a chat in the desktop app (`starorg-codex mcp --setup-prompt --for chat` prints it; in
the app: **Prompt for Claude chat**):

```text
Help me connect the StarOrg Codex MCP server to this Claude desktop app. It answers questions about my Star Citizen game data from the files on this computer. It is local and changes nothing in my game or my settings. If I allow it in the app, it also takes drafts of cockpit designs, which only I can save. It makes no network request.

You cannot run commands on my computer, so walk me through it one step at a time and wait for my answer before the next step:

1. Ask me to open a terminal (Windows: PowerShell) and run `starorg-codex --version`, then `where.exe starorg-codex` on Windows or `which starorg-codex` on Linux, and to paste both answers. If the command is not found, tell me to install the StarOrg Codex command line tool from https://github.com/voidput/starorg-codex/releases/latest and stop there.
2. Ask me to open the app's config file: the Claude menu, Settings, the Developer tab, Edit Config. The file is `claude_desktop_config.json` (Windows: `%APPDATA%\Claude`, Linux: `~/.config/Claude`). Ask me to paste what is in it now; it may be empty.
3. Give me the whole new file to paste back. Keep everything that was there and add one entry under `mcpServers`: `"starorg-codex": {"command": "<the full path from step 1>", "args": ["mcp"]}`. On Windows write every backslash in the path twice. It must be valid JSON.
4. Tell me to save the file, quit the Claude app completely (also from the system tray) and start it again.
5. Tell me how to check: in a new chat, the button with the plus sign under the message box, then Connectors: `starorg-codex` should be listed. Then I ask "use starorg-codex: status" and you should get an answer that lists my game channels.
6. If it is not listed, ask me for the last lines of `mcp-server-starorg-codex.log` (Windows: `%APPDATA%\Claude\logs`, Linux: `~/.config/Claude/logs`) and help me fix it.

Good to know: this works in the Claude desktop app only; claude.ai in a web browser cannot reach a server on my computer. The first question about a game build reads the game files once and can take up to a minute. To undo it, remove the `starorg-codex` entry from the config file and restart the app.
```

By hand, the same thing: Claude menu -> Settings > Developer > **Edit Config**, add the
`starorg-codex` entry shown under [Connect a client](#connect-a-client) (with the full path of
`starorg-codex` as `command` when the app does not find it), save, quit the app completely and
start it again. Claude in a web browser (claude.ai) cannot use it: a browser chat only reaches
servers on the internet, and this one answers on your computer only.

### A server that is already running

For a server that is already running over HTTP, the prompt carries that run's address but not
its token: `starorg-codex mcp --http --setup-prompt` prints it, and in the app it is **Copy
setup prompt** while the server is on. The token stays out of the chat: before you start Claude
Code, put it in `STARORG_MCP_CLIENT_TOKEN` in that terminal (see [Connect a client](#connect-a-client)),
and Claude Code reads it from there when it connects. The prompt tells Claude never to ask for
the token or print it.

## Standalone mode (`--online`)

`starorg-codex mcp --online` answers without a game install: every dataset comes from the
published dumps (`voidput/sc-gamedata-dumps`), the newest build of each channel (LIVE, PTU)
unless a tool names another. With an install, the dumps fill in what is not extracted here yet.
Without the flag nothing is ever downloaded; a build of the command-line tool without the
`online` feature (`--no-default-features`) has no HTTP client at all.

```sh
starorg-codex mcp --online                     # standalone when no install is found
UEX_TOKEN=... starorg-codex mcp --online       # also UEX's 15-day averages
claude mcp add --scope user starorg-codex -- starorg-codex mcp --online
```

When UEX refuses the token (expired or mistyped), each request is asked once more without it, so the public endpoints keep working; only the endpoints that need a token then fail, with the token error.

Shop answers (`where_to_buy`, `shop_inventory`, the shop lines of `how_to_obtain`) read the
same UEX files the app downloads. Under `--online` a server fetches them in the background
into `<cache>/mcp/online/uex-market/` when they are missing or older than 6 hours, one server
at a time (a lock file with its process id); until they are there, shop answers say there is
no shop data.

Ships and ground vehicles: the game files do not say who sells them (the server sets shop
stock), so `--online` also fetches UEX's vehicle purchase and rental prices
(`uex-vehicle-prices.json`, same folder and schedule; the app does not download it). When the
name asked is a ship or vehicle, with or without its maker (`ATLS GEO`, `Drake Cutlass Black`,
`ARGO_ATLS_GEO`), `where_to_buy` and `how_to_obtain` add a `vehicle` block: the sellers to buy
(`buy`) and to rent (`rent`) at, cheapest first, each with `shopsElsewhere` and
`cheapestElsewhere` for a place. Items then count only when their name is exactly the one
asked, so the vehicle's seats, doors and toys are left out. Without the file, a vehicle the
game data knows gets a note that there is no vehicle shop data rather than an empty list.

The list of published builds is saved in `<cache>/mcp/online/dump-channels.json`. A server
started within 10 minutes of the last listing uses it without asking GitHub (a gateway starts
one server per session, and GitHub allows an address about 60 unsigned API calls an hour).
When the API refuses (its unsigned limit), the repository's releases feed
(`github.com/voidput/sc-gamedata-dumps/releases.atom`, not counted against that limit) is
asked instead; it only says which builds exist, and every file still comes through the
verified API. When neither answers, a saved listing of any age is used, with a line on
stderr; only with none saved does the server stop.

What changes without a game: the dumps carry no CIG prose, so item and mission descriptions
are absent (names, stats, prices, loot, mining, crafting and Wikelo all answer); the `status`
tool says so per channel. The string table and the `string` tool need a game install.

It adds these tools (listed only with `--online`; `builds` and the generic dataset tools are
always listed):

| Tool | Asks | Source |
|---|---|---|
| `builds` | the published builds, newest first, with their channel | GitHub releases of the dumps repo |
| `diff` (`from_build`, `to_build`) | a dataset between any two published builds (a usable local copy of a build is preferred) | the dumps |
| `datasets`, `dataset_search`, `dataset_read` | any dataset's collections, a search over record names (or every text field), one record or a page | the build's datasets |
| `uex_commodities`, `uex_commodity_prices`, `uex_commodity_averages`, `uex_terminals`, `uex_trade_routes`, `uex_commodity_ranking` | commodities, prices per terminal (best sell first), 15-day averages (needs `UEX_TOKEN`), terminals, trade routes (best profit first), UEX's ranking (an endpoint UEX marks deprecated) | UEX Corp API, player-reported |
| `uex_marketplace` (`item`, `operation`) | what players ask for an item (or offer to pay): lowest, median and highest of the open offers and of those sold out in the last 90 days, and the open offers. Pure and plain Carinite are two items. Asking prices, not confirmed sales; what players wrote (titles, descriptions, names) is neither answered nor kept | UEX Corp's marketplace |
| `wiki_search`, `wiki_page` | search and article text (lead section, or `full`) | starcitizen.tools (`sct`, default; CC BY-SA 4.0) or star-citizen.wiki (`scw`; CC BY-NC-SA 4.0, non-commercial) |
| `wiki_vehicle`, `wiki_item` | the Star Citizen Wiki's record of a vehicle or an item | api.star-citizen.wiki v2 |

Every network answer names its source; wiki answers carry the page link and the licence, and
the text keeps it: attribute the wiki when you use it. Answers are cached on disk in
`<cache>/mcp/online/` (UEX: 10 minutes for prices, offers and routes, 12 hours for the commodity, item
and terminal lists; wikis: 1 hour; dumps: by commit, as for the app). A dump the app's rules refuse
(an older extraction, a known bad file) is refused here too, with the reason.

This covers what SCMCP (`voidput/SCMCP`) offered: patch history (`builds`, `diff`), generic
dataset reads, UEX economy and both wikis.

## Connect a client

**Claude Code, command line server:**

```sh
claude mcp add starorg-codex -- starorg-codex mcp
```

**Claude Code, the app's server or `mcp --http`** (Settings shows this line with the real URL,
*Copy for Claude Code*; `mcp --http` prints it):

```sh
claude mcp add --transport http starorg-codex http://127.0.0.1:<port>/mcp --header 'Authorization: Bearer ${STARORG_MCP_CLIENT_TOKEN}'
```

The single quotes matter: they keep `${STARORG_MCP_CLIENT_TOKEN}` as written, so the token is not on
the command line or in Claude Code's config, and Claude Code fills it in from its environment
each time it connects. Start Claude Code from a terminal where the variable holds the token
(Settings: *Token*, copy; `mcp --http`: the `Token:` line). Typing it in at a hidden prompt
keeps it out of your shell history:

```sh
read -rs STARORG_MCP_CLIENT_TOKEN && export STARORG_MCP_CLIENT_TOKEN   # paste the token, Enter
claude
```

In PowerShell 7: `$env:STARORG_MCP_CLIENT_TOKEN = Read-Host -MaskInput`. Windows `cmd.exe`
passes single quotes on as they are, which breaks the header: there, write it in double quotes
(`--header "Authorization: Bearer ${STARORG_MCP_CLIENT_TOKEN}"`; cmd leaves `${...}` alone) and
set the variable with `set STARORG_MCP_CLIENT_TOKEN=<token>`, or run the line from PowerShell or
Git Bash. After the server starts again (new token), set the variable again and start a new
Claude Code session.

This is a different variable from `STARORG_MCP_TOKEN`, on purpose: that one is read by
`mcp --http` as a [fixed token](#a-fixed-token), so the client's copy can sit in your shell
profile without stopping the server from making a fresh token at each start.

**Claude Desktop** starts stdio servers from `claude_desktop_config.json`. Either the command line
server:

```json
{ "mcpServers": { "starorg-codex": { "command": "starorg-codex", "args": ["mcp"] } } }
```

or the app's server through the `mcp-remote` bridge (*Copy for Claude Desktop*; Desktop's `npx`
downloads the bridge from npm, which is the client's network use, not ours). The entry names one
release of the bridge (`mcp-remote@0.16.7`), so a newer upload to npm is not run with your
token until StarOrg Codex names it:

```json
{ "mcpServers": { "starorg-codex": {
    "command": "npx",
    "args": ["-y", "mcp-remote@0.16.7", "http://127.0.0.1:<port>/mcp", "--header", "Authorization:${STARORG_MCP_AUTH}"],
    "env": { "STARORG_MCP_AUTH": "Bearer <token>" } } } }
```

The token and port change every time the app's server starts: copy the config again after a
restart. The stdio command line server has neither; `mcp --http` keeps both when you set
`--port` and `STARORG_MCP_TOKEN`.

### A fixed token

A token of your own in `STARORG_MCP_TOKEN` stays valid across restarts until you change it, and
every client you gave it keeps sending it. While the server is stopped, any other program on this
computer could listen on the same port and receive that token from a client that tries to
connect, then use it once your server is back. Prefer the token made fresh at every start (leave
`STARORG_MCP_TOKEN` unset when you start `mcp --http`, or use the app's switch); use a fixed one
only on a computer where you trust every program, and change it if you suspect it leaked. When
`mcp --http` takes its token from `STARORG_MCP_TOKEN` it says so under the `Token:` line ("fixed
token ... not new at this start"; `"fixed_token": true` with `--json`), so a variable left set in
a shell profile does not quietly stop the token from changing. The app's server ignores the
variable.

## Tools

Every tool takes an optional `channel` (`LIVE`, `PTU`, ...; default the app's default channel,
else LIVE). An argument a tool does not take is an error that names it and what the tool takes
(a misheard name is not ignored). A value in another JSON type that says the same thing is taken
as meant (a shop id as a number, `"500"` for a number, `"true"`); any other wrong type is an error
that names the argument, and so is a text of more than 500 characters.

**Map links.** `planet`, `travel` (each end), `law` with `at`, and `where_mined` add `map`: a
link to the StarOrg Labs map (`https://lab.starorg.tools/map.html`) opened on the place (a
planet or moon on its surface, mining tab) or the ore's mining layer. The map is baked from its
own build of the game, which can be older than the one the answer read; a place it does not
know opens the system instead. Only LIVE and PTU get links (the map has no other channels). `site`
links to the site itself, the way the map's own "Copy link" gives it (below).

**App links.** Answers about an item, an ore or a body add `app`, a
`starorg-codex://open/<screen>?q=<text>` link that opens the StarOrg Codex app on that screen
with its search filled: `blueprints` (an item a blueprint makes, a mission's blueprints),
`loot` (`where_found`, `how_to_obtain` without a blueprint), `shops` (`where_to_buy`),
`mining` (`where_mined`, `planet`). Screens the link accepts: blueprints, mining, commodities,
loot, wikelo, shops, missions. The link only navigates: it never applies, launches or turns
anything on. Lists are paginated: `limit` (default 10, at most 50) and the `nextCursor` of the
previous page as `cursor`. Answers are compact JSON.

| Tool | Asks | Reads |
|---|---|---|
| `search` | items, ship weapons and components, and ships by name, class, maker, type (fuzzy, typos allowed) | `game-search-index` (from item-tags + ships), ship-components |
| `item` | one item or ship: identity, tags, loot eligibility, stats (an FPS weapon: game-weapons' full stats joined with fps-weapons); `crafted` for an item a blueprint makes (below); `magazine` (name, key, rounds) for a weapon; a ship's `loadout` as short lines per category and `loadoutPorts`, the parts it holds; `alsoMatches`: up to six other things the words name (`Q7` a module and a ship), ships first | item-tags; the stats dataset of its type (weapons + fps-weapons, armor, ship-components, consumables) or ships; blueprints |
| `where_to_buy` | shops for an item (cheapest first), or what a place sells (of several shops eight rows each, with `itemCount`; `shop_inventory` lists one in full). `vehicles`: ships and vehicles whose names hold the words asked ("Cutlass"), to ask with. A commodity gets a note that kiosks are not item shops | item-tags + UEX files, if there |
| `shop_inventory` | everything one shop sells (`terminal`: a UEX terminal name or id), by category, with buy and sell prices, the day UEX last confirmed each row and the class name when linked; `category` keeps one category. A name several shops fit (a place) answers their list with ids | UEX files; item-tags (+ ship-components) to name and link rows |
| `where_found` | loot spawns: best areas with place, container, contents, size and rarity, odds per box, fixed racks, other tables; `carriedBy`: NPCs whose bodies can hold it (below); `harvested`: where a plant or other harvestable grows (below) | item-tags, loot, item-sources; npc-loadouts, strings-english for `carriedBy`; mining-spawns, bodies for `harvested` |
| `where_mined` | where an ore is mined: bodies and belts that roll a rock with it (most common first), and loot-area spots (caves, asteroid bases, the Rock Cracker) that place one, and the quality it comes in (range, place overrides, the values the game shows with estimated shares). A harvestable asked here (not an ore) gets `harvested`; a misspelt ore name (`quantanium`) is answered with the closest ore and `inexact` (a typo only: one edit for 4 to 6 letters and never a replaced letter, two from 7 letters). Listed names work too (`Quantainium (Raw)`). `body` reads as a place also for presets without one (`Lagrange points`), and `system` is a star system or absent | mining-spawns, item-sources, commodities; bodies |
| `scan_signature` | what a mining scan shows: with `signature`, the rocks it can be as a count of one rock's signature (a cluster shows the sum), with mining kind, tier, site, scanner names and the ores it can hold (`holds`, the largest expected share first), or the three closest marked `inexact`; without it, the table of every rock signature, optionally filtered by `ore` | mining-spawns |
| `contract` | what a contract needs and gives (`unlocks`: contracts finishing it opens; `owned_by`: a pool's blueprints owned, `1/10`), by words in its title, contractor, type or codename: the standing range (rank names and the reputation each starts at), other reputation conditions (`not`: must not hold), crime stat, earlier contracts to finish (count and which grant the unlock), buy-in, for a Wikelo trade the `handIns` (what to bring); reputation amounts per faction and scope, payout (`calculated`: no amount in the records), items, blueprint pools with chance, badges; cooldown (no unit in the records), once only, localities. Variants alike are merged (`variants`, `where` combined); sorted by rank needed; `unreleased` adds not-for-release rows | contracts, reputation, item-tags; wikelo-trades for a Wikelo contract |
| `reputation` | a faction's reputation tracks (scopes): ranks in order with the reputation each starts at and its drift, and the rep released contracts give on the track (min, max, examples). Inferred: the ladder is the ranks contracts name plus the ranks of their record-name family; the game's scope records are not extracted | contracts, reputation |
| `law` | crimes (`crime`: felony, CrimeStat points, lifetime, cool-off, late-fine escalation; a drug or good given there is answered under `goods`: which jurisdictions control or prohibit it), jurisdictions (`jurisdiction`, or `at` a place: its own or its nearest parent's) with base fine, stolen goods allowed, prohibited goods, controlled substances, local crimes. No fine formula in the records | law, starmap |
| `refine` | refining methods with the game's yield, cost and speed ratings (best yield first), an ore's raw and refined form (`ore`), workload levels and settings. No percentages, prices, durations or stations in the records | refining |
| `travel` | straight-line distance between two places of one system; with `ship` (its default drive) or `drive`, an estimated quantum time (top speed, stage-one acceleration up and down, spool; a ship's name is looked up among ships, `inexact` when it was a guess). A place without a position uses its parent's (`positionOf`); different systems are not routed | starmap, ship-components, ships |
| `cargo` | a ship's cargo SCU and grids (`ship`, looked up among ships only: `C2` is the Hercules; other ships of the same words under `alsoMatches`), or ships with at least `min_scu`, largest first (variants of one name and capacity merged), with the game's loading rules | ships, cargo |
| `rules` | global settings by `topic`: salvage, quantum, cargo, refining | salvage, quantum, cargo, refining |
| `planet` | a planet, moon, belt or Lagrange point: atmosphere (pressure, temperature at altitude 0, gases), gravity, day length, weather, and what spawns there. A body with a planet file (Nyx I) lists its ground layers (terrain and ecosystem layers, the nearest thing to biomes in the data) with the mining rocks (deposit, tier, scan signature, density) and hand pickups on each; others list their spawn-table groups with shares. No creature spawns are extracted | bodies, mining-spawns |
| `site` | a surface site of the Lab map (settlement, compound, outlaw stash, cave, bunker, derelict...) by words of its name or its map id, narrowed by `body`, `system` or `kind`: kind, size, body, system, region and biome, cluster, latitude and longitude (signed and as the map prints them), altitude over the mean radius, who holds it (hostile by default or not), the site plan as tile counts, and on Nyx I its loot (ship component pools with per-slot and at-least-one chances, other containers) and the board contracts that can send you there; `map` opens the Lab map on it. Several matches are rows to pick from (below) | none: StarOrg Lab's data, baked into the crate |
| `voice_guide` | every player-facing name, for a voice assistant's speech recognition and name matching: ores (the game's commodity name, with mining kinds), harvestables, systems, bodies (with map key), stations, ships, weapons, components, commodities, factions (contractors). Skins folded into the base name (`Vendetta "Snow Camo" HMG` -> `Vendetta HMG`); string keys, class names and test records left out; alphabetical (the data gives no use counts). `spoken` has say-forms for Roman numerals (`Nyx I` -> `Nyx One`). `kinds` picks lists, `limit` caps each. Meant for a program at start-up | mining-spawns, commodities, item-tags, starmap, ships, weapons, contracts |
| `reward_pools` | the pools missions award crafting blueprints from (`owned_by`: `owned` count and the `missing` names): per pool matching `query` (pool name, a blueprint in it, or a contract, mission or generator awarding from it) its blueprints with weight and share, and `awardedBy` (contract, mission, generator, chance). Share = weight / pool total, one blueprint per award (inferred). Pools nothing awards from say so | blueprints |
| `how_to_obtain` | every source, easiest first: buy, contract/Wikelo reward, craft, loot; `wikelo`: the trades that give the item or ship, with their first hand-ins; `owned_by` marks blueprints a character owns; `carriedBy` and `harvested` as `where_found` | item-tags, loot, item-sources, blueprints, wikelo-trades, UEX; the owned-blueprint store; npc-loadouts, strings-english for `carriedBy`; mining-spawns, bodies for `harvested` |
| `blueprint` | a crafting recipe (`item`): craft time, slots with materials and amounts, what quality changes per slot (`quality`: at one quality), where the materials and the blueprint come from; or a list by `material` or `category`; `owned_by` marks owned ones (below) | blueprints, item-tags, commodities, refining; loot and item-sources when an item is among the materials; the owned-blueprint store |
| `wikelo` | Wikelo's trades, by what they give (`reward`), what he takes (`wants`, with totals), what a stock covers (`have`) or one `trade` in full (below) | wikelo-trades, blueprints, item-tags, strings-english, contracts, reputation; loot and item-sources for one trade |
| `mission` | missions and contracts by name, giver, type, with the blueprints (each with its reward pool, the contract's chance to award from it, its weight and the pool's total) and items contracts award | missions, blueprints, item-sources |
| `compare` | 2 to 4 items or ships side by side, every numeric stat they share (FPS weapons with the joined stats) | as `item` |
| `string` | a localization key, or a text search: stock text, and the text StarOrg Codex applied to that channel | strings-english; the channel's `global.ini` |
| `diff` | a dataset between two channels (`to`), or against an older cached build (`from_build`); `match` tests the key and the name; `blueprints` and `wikelo` also get a readable change list (below) | that dataset, twice |
| `status` | channels, cached builds and datasets, what extracting each cost, server memory | nothing |

`owned_by` is a character name, `active` (the channel's character setting; default the newest
session's character, or the most recent one that owns something when that one owns nothing) or
`any`. The answer names the characters, never their ids; `any` lists
every character name in the owned-blueprint store. HOTFIX answers from LIVE's store (a hotfix
build of LIVE: one universe, one account), and `active` is LIVE's setting there too; PTU and
EPTU from their own. The server never merges the separate HOTFIX list an older version kept: until
the app or a launch hook has read the blueprints once after an update, `ownedBy.warnings` says
those are not counted yet. A setting that names a character no longer known falls back to the
default, and `ownedBy.warnings` says so.

### Names, typos and ship weapons

An item argument is a class name or a name. An exact name, or a name holding every word asked,
is a match. Records the game gives no name (props, packaging) come after the named ones. Anything else (a typo, or an item that does not exist) is answered about the
**closest** name, and the answer then carries an `inexact` object: `asked`, `used` (key and
name), up to four `others`, and a note. A client should tell the user it guessed rather than
answer as if it had found the item; with nothing close, the tool returns an error pointing at
`search`.

`game-item-tags` lists only the ship weapons and components that carry loot tags (7 of 241
ship guns on LIVE 4.10, no M5A or Deadbolt). The tools also look names up in
`game-ship-components` (named, non-template records item-tags lacks), so `search`, `item`,
`compare`, `where_to_buy` and `how_to_obtain` answer for ship guns, shields, coolers and the
other components; their UEX prices match by the game's item id. These rows have no tags, so
`where_found` and loot eligibility say they are not loot. sc-gamedata's own `find`/`obtain` do
not do this lookup, so for these items the MCP answers go beyond the parity check below.

The answers come from the ported sc-gamedata query layer (`starorg_gamedata::query`), which
gives the same answers as sc-gamedata's own `find`/`obtain`/`where`/`shop` on the same data
(`scripts/compare-query.sh`: 514 of 514 identical on LIVE 4.10.200.58746). Loot odds are
estimates: an even pick inside a loot pool is assumed; the game data does not say so. The
app's **Loot** screen inverts the same per-box odds for every item at once (every area with what
drops there; [user guide](user-guide.md#loot)), from the same cached datasets
(`starorg_mcp::loot`).

### Carried by NPCs

`where_found` and `how_to_obtain` add `carriedBy` to an item some NPC body can hold
(`starorg_mcp::carried`): `groups` (at most 12, best first) of `who` (a gang, company or faction),
`chance` (the best estimated chance one body holds it), `npcs` (actor records in the group),
`via` (`worn`: its loadout; `body`: its own loot table; `named`: a body-loot archetype its record's
name spells, see [enemy drops](enemy-drops.md)) and up to five example `classes`; `total` groups
in all; `where`, which always says the data ties no NPC to a place or mission; and
`assumptions`. Unlootable and test actors are left out. The field is missing while the NPC
loadouts are not read for the build.

### Harvestables

A plant, fungus or the like picked by hand (item-tags subType `Harvestable`) is not a rock, so
`where_mined` has no ore for it. `where_found` and `how_to_obtain` add `harvested`: one row per
planet or moon, `body` (display name), `system`, `key`, and `from`:

- `spawn table`: a provider preset entry of `game-mining-spawns` `locations[]` (no `rock`),
  with `spawnShare` (its weight, summed over entries; comparable only between spawn-table rows)
  and `patch` (fewest and most placed in one spawn);
- `planet file`: rows of the body's planet file (`source: planetFile`), with `grounds` and the
  highest `density` the file gives (unit not stated);
- `resource library`: only `game-bodies` `planetResources[]` (`minable: false`) names the body.

No record links the item to a preset or a library entry: the join is by name (lower case,
`harvestable_` / `plant_` dropped, letters and digits only, and a looser match without `the`).
When a name fits the plant's commodity boxes first, the plant is answered as a fourth result.
`where_mined` asked for a harvestable answers the same rows under `harvested`; a hand-mined
mineral (`Harvestable_Mineral_...`) is pointed at `where_mined` (`seeAlso`).

### Surface sites

`site` answers from StarOrg Lab's map data, not from the game install: `scripts/build_mcp_sites.py`
bakes the Lab's committed `public/map-sites.json`, `public/map-site-loot.json` and `public/map.json`
(read with `git show` at a ref) into `crates/starorg-mcp/data/lab-sites.json`, and records the ref,
its commit and each file's build. Every answer carries `source` (channel, `sitesBuild`,
`lootBuild` when loot or missions are shown, `labCommit`, `labDate`) and, when the computer has the channel,
`game` (its build, and whether it is the data's): the Lab's build can be older or newer than the
one installed. No game install is needed for this tool and nothing is extracted. Bake again when
the Lab does:

```sh
python3 scripts/build_mcp_sites.py --lab <starorg-lab checkout> --ref origin/main
```

The fields are decoded the way the map's details panel shows them (`src/map/sites.ts`,
`loot.ts`, `geo.ts` in the Lab):

- `kind` the category's name for one site (`Compound`), `size` the template size in words;
  `region` the sector with its biome word, `cluster` the settlement group (only on Nyx I).
- `position`: `latitude` and `longitude` in signed degrees (north and east positive), `latLong`
  as the map prints them (`32.037° N 3.855° W`), `altitudeM` and `altitude` over the body's mean
  radius.
- `heldBy`: the holding faction, its default reaction to players and `hostile`; `shown` is the
  map's wording (`First Legion (hostile by default)`). An outlaw stash off Nyx I names only who
  holds it.
- `plan`: tiles counted by kind and nominal size, guild halls and pads first, clutter last.
- `loot` (Nyx I only: the Lab's loot file covers no other body; `lootNote` says so for a site
  elsewhere): spawn slots in the site's files. `componentSlots` has the ship component pools
  (`size`, `rarity`, `slots`) with each component's `perSlot` chance and `atLeastOne` (each slot
  drawn on its own: 1 - (1 - perSlot)^slots); `other` the remaining slots by what they are, with
  `filled` (chance a slot is filled), fixed `items` with a chance per filled slot, or the `kinds`
  a container rolls from (no odds: rarity and faction filters apply on top). Chances are 0 to 1,
  four decimals. Long lists stop at eight with `more`.
- `missions`: board contracts whose location rules fit the site, `byGiver` with counts, the first
  twelve `rows` (`title`, `giver`, `scope`: how far from the board, `variants`).
- `id` is the map's place id (`s:Nyx1:4b6f7792ed`), which `query` also takes. Ids belong to one
  bake: most change with a game update. `map` is
  `https://lab.starorg.tools/map.html?channel=live&sys=<system>&sel=<id>&surf=<body>`.

A name that several sites share (`Rock cave`, `Liberated Stronghold ...`) answers `matches`
(`name`, `kind`, `body`, `system`, `region`, `cluster`, `id`, `latLong`), paged: the sites named
exactly as asked first, then every other name that holds the words (`cave`: 27 `Cave`, then the
rest of 790). An id (any case), a name only one site has, or a single match answers `site`; when
that name is a word others hold too (`Terraformer`), `alsoByWords` counts them. A `channel` this
computer lacks only leaves `game` out. No match is an error that names the filters used.

### Crafted stats

`item` adds `crafted` to an item a blueprint makes (`game-blueprints` `produces`):
`blueprint` (name, record), `properties[]` and, when the item's stats record has the fields,
`stats[]`. Each property is the blueprint's slot modifiers combined: `slots`, `kind` (`factor`
or `additive`), `q0` and `q1000` (every slot at that material quality), `min` and `max` (any mix
of slot qualities), and `noRange` for slots whose modifier records no range (left out). `stats`
applies them to the base stats the record has (`base`, `q0`, `q1000`, `min`, `max`, `from`,
`estimated`): `alpha`, `fireRate`, `dps` of a weapon, with a row per fire mode (`mode`) when
it has several; `shieldHealth`, `powerOutput` (additive steps), `coolantOutput`, `driveSpeed`,
`quantumFuelRequirement` and `health` of a ship component; and for armour `damageTaken` (the
share of damage let through, one row per value with the damage types in `of`),
`temperatureMin`, `temperatureMax` and `radiationDissipationRate`. `estimated` is true when a property applied sits on two or more slots, so the value
rests on the combine rule below; false means one slot each. `materials` lists each slot's
material with the quality it is recorded to come in (`game-commodities`, place overrides
included, not below the recipe's minimum quality; a refined material without a recorded quality
takes its raw ore's), and properties and stats give `atMaterialLow` and `atMaterialHigh`: every
slot at the low or high end of that. They are absent when a slot's material has no recorded
quality. The game data states only the per-slot ranges (quality 0 to 1000, start
and end values, a `Linear` or `LinearIntegerAdditive` range type). What the answer adds is
inferred and says so in `rules` and `statsNote`: linear inside a range, slots multiplying
(factors) or adding (steps), and the property-to-stat link read from the names
(`gpp_weapon_damage` to alpha, `gpp_weapon_firerate` to fire rate, both to dps,
`gpp_shield_maxhealth` to shield health and so on). The armour formulas are inferred too:
damage mitigation scales the blocked share (`1 - (1 - multiplier) x factor`, not below 0), a
temperature bound moves away from the middle of the stock range by its factor, radiation
dissipation is multiplied. A quality outside every range (the 500 / 501 gap of two-range
modifiers, ranges that start at 500) takes the value at the nearest range end. A recorded
factor below 0.25 or above 4 is marked `suspect`, shown as recorded and applied to no stat. Local extraction
reads the modifiers (`modifiers[]` on cost nodes, `slot` on choices, `summary.withModifiers`),
with sc-gamedata's field names; a dataset written before that answers a note instead.

### Crafting recipes

`blueprint` answers one blueprint: `craftTimeSeconds`, `slots[]` (each option with `amount` in
SCU or pieces and `minQuality`), `materials[]` summed per material with the slots that offer a
choice apart in `choices[]`, and `sources` (the contracts that award it, ten of them, with
`missionCount` for all). A slot's `quality[]` holds the recorded ranges. With `quality`,
`atQuality` adds the value at that quality and its `basis`: the recorded step of a step band, or
this server's straight line between the two recorded ends. A quality no range holds has no value
here, unlike `crafted` in `item`, which extends the nearest end and combines the slots.
A slot that takes some of several slots lists those as its `options`, each with its own
`quality`. `quantityMultiplier` is shown where recorded and not applied.
A factor marked `suspect` is shown as recorded, as under `crafted`.
`notStated` lists what the records leave open: how slots combine, which stat a property changes,
which fabricator makes it.

A refined material names its ore (`refinedFrom`), an item its first ways to get it. "None in the
game data read" and "names no source" mean just that: starter blueprints and event rewards are
not extracted yet.

### Wikelo trades

`wikelo` gives each trade's rewards, hand-ins, reputation, blueprints and `requires`: the
CrimeStat range, the contracts to finish first and the standing, joined from the trade's
contract in `game-contracts` by its codename. One trade (`trade`, or a `reward` only one gives)
adds Wikelo's text, where each hand-in comes from, and the raw materials when the crafted ones
are crafted. `have` takes `[{"item", "count"}]` and lists the trades the stock covers, then the
others with what is `missing`. It counts each trade alone and does not know what the player
unlocked; a name that fits several hand-ins is returned under `unclear` and not counted.

Trades flagged not for release, or whose contracts all are, stay out unless
`include_unreleased`, also when asked for by title or id; `hiddenUnreleased` counts them. A name
that is another item's own (`Kopion Horn`, where he takes `Irradiated Kopion Horn`) is not
counted for `have`, and `wants` and `reward` say that the trades listed are for other things. A reward marked `inferred` is read from the
record's name, `unresolved` has no name in the data. `notStated` says what is not known: whether
a trade comes back after it is done, among others. The numbers come from the game files; no trade
was tried in game.

### What a build changed

`diff` of `blueprints` adds `crafting`: per blueprint the craft time, materials, quality ranges
and sources that differ. `diff` of `wikelo` adds `trades`: hand-ins, rewards, blueprints,
reputation and the trades file's release flag of each trade (a contract's own flag is not looked
at there; `wikelo` does). Both lists use the same `limit` and `cursor` as
`changes`. When only one of the two builds was read with a field (quality modifiers, the trades
that come from contracts), it is left out of both and named in `notes`: it tells which extractor
read the build, not what changed.

### Shop prices

Shop stock is server-side and in no game file. Prices come only from UEX (player-reported)
files in the cache folder, `<cache>/mcp/uex/uex-item-prices.json` and `uex-terminals.json`
(the `status` tool prints the folder). The app downloads them when Settings > Online and privacy >
*Download UEX market prices* is on and you press **Fetch now**; or put the files
`sc-gamedata fetch uex-item-prices uex-terminals` writes there yourself (same shape). The MCP
server itself never downloads anything; it reads a file again once it changed, and answers
built from the files (shop rows, the app's WHERE TO GET hints) are rebuilt then too. Without them,
the shop tools say so and the other sources still answer.

`shop_inventory` sorts each row into one of nine categories (`fps-weapons`, `fps-attachments`,
`armour`, `ship-weapons`, `missiles`, `ship-components`, `mining`, `consumables`, `other`): by
the game's item type when the row is linked to a record, else by the UEX category id every
price row carries (`starorg_mcp::shops::categorise`). A row links by the game item id UEX
stores (`item_uuid`), else by a name only one item has. `terminal` takes an id, a terminal name
(`Dumper's GrimHEX`, or UEX's full name), or words of a shop or its place; when several shops
fit, the answer lists them (`shops`, with `id`, up to 25) and a note to call again with one id.
The app's **Shops** screen shows the same rows ([user guide](user-guide.md#shops)).

The same **Fetch now** also writes `uex-commodity-prices.json` (UEX `commodities_prices_all`:
what each commodity kiosk asks and pays per SCU, `{ _source, _fetched, prices, summary }` like
the item prices; sc-gamedata has no fetch for it yet). The app's Sources card and the WHERE TO
GET sell line read it through this server's store (matched to the game's resources by name);
no MCP tool answers from it yet.

### Cockpit designs

Off by default. **Let an assistant draft cockpit designs** (Settings > Add-ons > Plugins > Local
MCP server) adds eight tools, for the app's server and for the command line server alike. A client that
lists the tools once, when it connects, needs a reconnect after the switch is turned.

| Tool | Does |
|---|---|
| `design_guide` | How a design is built, by topic: shapes, element kinds and their fields, signals, actions, looks, stream overlays, limits, an example |
| `designs_list` | Your designs, panels, looks and stream overlays, and the ready-made ones |
| `design_read` | One of them in full, in the Share file format, with its revision and `own` |
| `design_draft` | Hands in a new or a changed one. Answers with the draft's id, its round, what the first check found, and the `replaces` and `own` in force |
| `design_picture` | A PNG of a draft or a design with sample values, drawn by the app |
| `design_draft_status` | What became of a draft: waiting, shown (with what was left out), unreadable, saved, discarded, expired; with your comments that wait for an answer. Without a draft: all that wait, with how many comments are unread and unanswered |
| `design_draft_wait` | Waits up to 45 seconds for your next comment, save or discard, then says what happened; the assistant calls it again to go on waiting |
| `design_comment_answer` | A short answer to each comment it has read, with the round that did what you asked |

- **Stream overlays** are kind `overlay`: one canvas with parts placed freely (`design_guide`, topic
  `overlays`). Their ids are `overlay-1` to `overlay-8`, the end of their address in OBS. The CrimeStat
  and sound switches are the player's: never given out, and a draft cannot turn one on.
- **Nothing is saved by a tool.** A draft waits on the Cockpits page
  ([user guide](user-guide.md#drafts-from-your-assistant)); you save, replace or discard it there.
- **A change** names what it changes with `replaces` (the id and the revision it was read at), and with
  `own` which of the file's panels and looks are changed versions of yours. `own` goes with every hand-in,
  because the file's `u0`, `l0` are places in a list that may be another list now; what it does not
  name is saved as new.
- **Another round** of a draft: the same call with `draft`. With `round` as well it is refused when
  another was handed in, or you went back to an earlier version, since.
- **Your comments** on a draft are the assistant's to read and answer; it cannot write, change or delete one.
  It reads them only while it runs and asks: when it has stopped, say "check my comments" in its chat.
  Your comments count as your words about that draft and nothing else.
- **To steer a draft while it is made:** 1. turn the switch on and reconnect the client; 2. ask for a
  cockpit, and for it to wait for your comments; 3. in the app, **Overlays & screens > Cockpits**, **Open live
  view** on the draft's card; 4. click a part, say what should be different, **Send comment**; 5. watch the next
  version come in, and save it when it is right. The live view is in the
  [user guide](user-guide.md#steer-it-while-it-works-the-live-view).
- **Waiting** holds up nothing: other tools answer meanwhile. Two waits run at once at most, a third is told
  to ask later. A wait ends when the client cancels it, closes the connection or ends.
- **Earlier rounds:** the app keeps the five before the current one. When you go back to one, it becomes the
  newest round, and the assistant is told.
- **Pictures** need the app open, with its window not minimized or in the tray. No side is over 1280
  pixels. The app is asked through a file in the drafts folder; without an answer in 12 seconds the
  tool says to open StarOrg Codex. `tab` picks the tab open in each place that holds several panels.
- **Limits:** a document of 256 KB and 32 levels, 16 drafts at once; older than 14 days they go at the app's next
  start, when the switch is turned off or with the next draft. A design larger than
  that reads, and says that it cannot be handed back. Drafts are in the app's data folder, in
  `design-drafts/`. When too many other files lie there the tools and the Cockpits page say so; it works
  again once they are gone.

## Data, cache and memory

A tool loads only the datasets it needs, on first use. The first question about a build
extracts each needed dataset from `Data.p4k` (read only) in a **separate short-lived worker
process** (`starorg-codex mcp-extract-worker` / `starorg-codex-app mcp-extract-worker`, one
dataset per process), into a staging folder; the file is then put in place as
`<cache>/mcp/<CHANNEL>/<build>-<fingerprint>/by-code/<dataset>.<key>.json` and its cost recorded
in `by-code/measurements.json`. Later questions read the JSON. The fingerprint covers what
the datasets read and nothing else: name, size and checksum of each input entry, taken from the
archive's own directory, in name order, plus the cache format. The launcher applies small patches
under the same version and change number, and most touch only audio, textures or models: those
keep the folder, as does a new modification time (starting the game can change it). A patch that
adds, removes or changes an input gets a folder of its own, and every dataset is read again. The
first start of 2.0 reads the game data once more, because folders made before it have the old
name.

*The inputs* are what the code declares (`starorg-gamedata/src/inputs.rs` collects them; nothing
is listed twice): `Data/Game2.dcb` (`Data/Game.dcb`), `Data/Localization/english/global.ini`, and
each domain's `files()` and `follows()`: every `.socpak` below `Data/ObjectContainers/` (the star
map follows containers from file to file), `**/Libs/Planets/resources/*.resource`,
`**/Scripts/Entities/Vehicles/Implementations/Xml/**` (paint ports) and
`Data/Scripts/Loadouts/**`. A domain is handed only the files it declares, so reading anything
else fails its dataset (and a test) instead of going stale unseen. The checksum is the entry's
CRC-32C of the content; an entry with content whose field is 0 counts by the archive's SHA-256 of
its stored bytes.

*Remembered.* Reading the directory (about 490 MB) takes a moment, so the fingerprint is kept
in memory and in `<cache>/mcp/archive-identity.json` per archive path, size and modification
time. A damaged file, or one from a version that reads other inputs, is computed again. An
archive modified in the last 3 seconds is not remembered. When the directory cannot be read (it
is being written, or is a p4k v2 container), the archive's size and last 64 KB stand in.

*While the launcher is patching.* The worker reads only from an archive whose directory is whole
(as many entries as declared), and every file it reads must match its size and checksum there; a
mismatch fails the dataset. When the worker is done, the server reads the directory again: if the
fingerprint is no longer the folder's, the file is thrown away and the tool answers that
`Data.p4k` changed while it was read. A patch that touched no input during the read keeps it.

**One file per version of the code.** `<key>` (16 hex) is a hash of the dataset's code key
below (and, for a prebuilt dataset, the rule it may be taken under; for the search index, the
keys of the item-tags and ships files it is built from). Several versions of the app share one
cache folder (the installed app, its launch-hook CLI, a newer build, an MCP server): versions
whose code for a dataset is the same read and write the same file, versions whose code differs
each keep their own, so none re-extracts or removes what another still uses. The stored WHERE
TO GET hints are per version too (`by-code/obtain-hints.<key>.json`, the key a hash of
`HINTS_CODE` and every dataset's key), and their tag hashes only this version's stamps.

*Up to 1.12.0* (the layout before keys) each dataset was `<dataset>.json` with `<dataset>.stamp`
in the build folder itself, one per dataset for all versions, and the hints were one
`obtain-hints.json`: two versions with different code replaced each other's files on every run,
removed each other's datasets a day later, and made each other's stored hints stale, so the
launch hooks kept leaving the WHERE TO GET lines out. A dataset of that layout whose stamp names
this version's key is taken over, not extracted again: hard-linked (copied where links are not
possible) into `by-code` with its stamp and measurement, as a pair; the file stays for the
older version. Older versions never look inside `by-code`. A stamp names this version's key
only while the code that writes the dataset is unchanged, so the takeover saves the
extraction only for those datasets: from 1.12.0 to 1.13.0 all 30 dataset keys are the
same (checked by building both, 2026-12-22), so a 1.12.0 cache is taken over whole there. 2.0
changes the shared core (every read is checked), so all its keys are new. A later
change to the extraction code (or to a starorg-core module the keys hash) re-extracts the
datasets it covers as any app update does. Until 1.12.0's files go with their folder, a
dataset taken over by a hard link counts twice toward the cache size on disk, as on Windows
a copy does.

**Stamps.** Beside each `by-code/<dataset>.<key>.json` is `<dataset>.<key>.stamp`: the key it was written under,
where it came from (`local`: extracted from this computer's `Data.p4k`;
`dump:<tag>@r<n>-<commit12>`, or `dump:<tag>@<commit12>` for a dump without a checked
revision: a prebuilt dataset of the same build, below, with `dumpRef`, the tag's ref it was read
under; `derived`: the search index) and the size and SHA-256 of the file. A replaced file is
swapped in as a pair with its stamp: the stamp first names the new file as `next`, then the
file is renamed into place, then the stamp names it alone, so a crash at any step leaves a stamp
that vouches for the file on disk (old or new). A dataset is served only while its stamp is current: its key is the one
this app expects now, and the file is the one stamped (a worker reports the SHA-256 of what it
wrote, and only that file is put in place). Anything else (no stamp; another key; a replaced
file) is extracted again, and an older build's folder (Diff) serves only datasets stamped for
this app (its own, or one of the layout before keys it takes over). The key of a dataset is a hash of the code that writes it and nothing
else (`crates/starorg-mcp/build.rs`): its domain module, the modules that module uses (followed
through `crate::` and `super::` paths, nested `use` groups included), the shared extraction
core (`domain`, `pipeline`, `source`, `output` and what they use, starorg-data's `extract` and
StarBreaker adapter, the starorg-core modules that path names, the manifests, the StarBreaker
pin, the worker body `starorg-mcp/src/extract.rs`) and the cache format. Test modules, the
query layer (`query/`), the golden compare, fixtures and overlays do not count. A prebuilt
dataset's key adds the rule it was taken under (its `DUMP_USE` row, `RULES_VERSION` for every
row and `ROW_RULES` for single rows); the
search index's adds the SHA-256 of the item-tags and ships files it was built from. So an app
update re-extracts only the datasets whose code changed: a change to `domains/ships.rs`
re-extracts `game-ships` (and so the search index), a change to `query/obtain.rs` re-extracts
nothing (it only rebuilds the obtain hints, which key on `HINTS_CODE` and this version's
stamps), and a change to `records.rs` or the StarBreaker pin re-extracts everything. The
generated `dataset_codes.rs` (in the build's `OUT_DIR`) lists each key with the modules it
covers.

**Tidying.** After a dataset is read for the current build (once per run, under the
extraction lock), in the channel's cache:

- other folders of the same build go when they hold no stamp (the layout before stamps) or
  were not used for 7 days (another install of the same build keeps its folder while used);
- of the other builds, the most recently used folder stays (the previous build, for Diff) and
  the rest go;
- in the current folder's `by-code`, this version's files stay; another version's dataset or
  hints go once not used for 7 days (read or written; serving the stored WHERE TO GET hints,
  all a launch hook reads, marks the datasets they were built from used too), and beyond the
  five most recently used copies of each dataset once not used for 48 hours (a series of dev
  builds or updates leaves no pile, and never evicts a version in use); unstamped files, stamps
  without their file, leftover temp files and staging folders go after an hour;
- in the current folder itself (the layout before keys), a stamped dataset never goes on its
  own: versions up to 1.12.0 leave no sign of use when their hooks read the stored hints, so it
  goes with its build folder; unstamped ones and temp files go after an hour.

A version up to 1.12.0 still tidies by its own rules: it never looks inside `by-code`, so at
worst it removes a whole build folder (an older build's, or a second folder of the same build
it sees as from before stamps); the next question extracts that build again.

A folder being read (Diff) is skipped until the next run. Only `<CHANNEL>/<build>-<fingerprint>`
folders are touched: never the UEX folder, another channel, user data or anything outside the
dataset cache. Activity names what was removed. The app cache folder's cap (1 GB by default) can
still remove an older build's folder first ([storage](user-guide.md#storage)).

A loose-file dataset is not reused across game builds even when its input files are
unchanged: `game-npc-loadouts` reads DataCore records as well as the loadout files, and the
string table carries the build in its `_build` stamp, so reusing either would not be clean.
The string table is cheap anyway (it reads `global.ini` only).

### Prebuilt datasets

In the app, while Settings > Game > "Download prebuilt game data" is on (the default,
for people updating too; stored as `[data] prebuilt_dumps` in `config.toml`), a dataset the
cache lacks for build `B` of channel `C` is first looked for in
[voidput/sc-gamedata-dumps](https://github.com/voidput/sc-gamedata-dumps), which publishes one
tag and release per game build. This only saves the extraction: local extraction stays the
source of truth and the fallback for every dataset. The CLI and the MCP server never download
(the CLI links no HTTP client); they serve what the app put in the shared cache while the
setting is on, and extract it again locally while it is off (so does the app).

1. Only the release tagged exactly `B`, a build tag (`^\d+(\.\d+){2,3}$`). None: nothing is
   downloaded (never another build). A revision tag `B-r<n>` is never taken for a build (nor
   listed for Diff).
2. The tag's commit and its tree. When the tree lists `build.json`, it must match its blob id
   and read, or nothing of the tag is used: `build` must be `B`, `channel` (else the
   release's) must be `C` (same channel only), and a dump made by a dirty extractor checkout
   (`extractor.dirty`) is not used. Its `files` (`name` as `data/game-x.json` or
   `game-x.json`, `sha256`, `bytes`, `schema`) check each file; without them the tree's git
   blob id and size do. Unknown keys are ignored.
3. The revision. `B` moves when the build is published again; `build.json`'s `revision` (1 on
   the first publish, one more per republish) says which one it holds, and each publish also
   pushes the immutable tag `B-r<n>`. The revision counts only when that tag exists and points
   at `B`'s commit: `r<n>-<commit12>` (4.10.201.48085 is `r3-9a387f3b599e` since 2026-11-25).
   Without a revision, or with a revision tag missing or elsewhere, the short commit id names
   what was read.
4. Only the datasets in the table below, at most 32 MB each. The file must match its checksum,
   be a JSON object stamped `_build: B`, not be listed in `KNOWN_BAD` for that tag, not be
   older than the row's cut-off (`not_before`, against the file's own `_extracted`, else the
   release date: a republish of an old extraction does not pass it), carry a `_schema`
   (`<dataset>@<n>`, in the file or `build.json`) the row accepts, or, without one, be a tag
   the row lists as checked by hand (`ACCEPT_UNSCHEMAED`, one switch: off once sc-gamedata
   stamps every file). Every listed path must be present and not null, it must read with this
   app's typed reader where there is one, and `_redacted` may name only the prose the row lets
   go.
5. Redacted prose (`description`, refining's `rawDescription` and `refinedDescription`) is
   filled from this build's own string table, extracted locally from `Data.p4k`: every record
   with `<field>Key` gets the text it names, by the rule its domain writes that field with,
   in the place the domain writes it (`fill_text` / `fill_at` in `prebuilt.rs`): commodity
   descriptions and refining's `rawDescription` / `refinedDescription` by the commodities rule
   (markup stripped, the table's `\n` as line breaks, placeholders and "X description." stubs
   dropped); a refining process's `description` is the table's text trimmed; a manufacturer's
   the table's text as it is; the rest drop placeholders and unresolved keys. The file is
   marked `_filled` (fields, source, count) and written to a temp file beside the served one;
   then file and stamp (`dump:B@<revision>`, `dumpRef`) are swapped in as a pair. The served
   copy is not touched before the new one is accepted and filled.
6. Anything else (no release, a failed check, an incompatible shape, no network, the setting
   off): extracted from `Data.p4k` as before. A download asks GitHub for the tag once per
   build per app process (one prebuilt source serves every install and channel; a missing
   release is remembered for an hour; a network failure, the first failed download, or
   downloads over 60 s in all for ten minutes). Connections time out after 10 s; a download
   never holds up another dataset's extraction, and no lock is held across a request. Activity
   says once per build why a dump was not used, and each Read game data step what it downloaded
   (with the revision) and what it read locally.
7. A republish. Reading a dataset stamped from `B` never waits on the network: the cached copy
   is served at once. The first such read per build and app process starts a background check:
   one request for the tag's ref (`git/ref/tags/B`, 5 s timeouts). The stamp's ref: current,
   nothing more is asked until the app restarts. Another ref: a background resolve (steps 1-3)
   gives its revision; the same revision (the tag pushed again) only updates the stamp's ref,
   another one (or a stamp from before revisions) drops the dataset (and the values built from
   its folder) from memory, so the next read takes it again from the new revision, checked as
   any download. A new revision refused for the dataset is extracted locally, and should that
   fail too, the earlier copy is still served; a download that fails on the network leaves the
   tag unknown for ten minutes and serves the cached copy (Activity says so). Offline, the
   setting off or the CLI: the cached copy is served as it is. The search index ensures its
   item-tags and ships first, so it is built again from a republished input.

Where to get lines built from prebuilt datasets can be applied (they are the same build's data);
the game text itself is always read from `Data.p4k`.

The table (`DUMP_USE` in `crates/starorg-mcp/src/prebuilt.rs`; bump a schema, a path or a
cut-off there; bump `RULES_VERSION` when the checks change for every row, a row's `ROW_RULES`
entry when they change for that dataset only; refining, manufacturers and starmap are at 2):

| Dataset | `_schema` read | Shape checked by hand | Must carry (and typed reader) | May be redacted | Today |
|---|---|---|---|---|---|
| `game-ammo` | 1 | 4.10.200.58746 | `ammo`, `summary` | | compatible |
| `game-armor` | 1 | 4.10.200.58746 | `armor`, `clothing`, `bySlot`, `summary` | | compatible |
| `game-bodies` | 1 | | `bodies`, `summary.withModel` (bodies) | | not published yet |
| `game-blueprints` | 1 | 4.10.200.58746 | `blueprints`, `rewardPools`, `resourceUse`, `summary` (blueprints) | | compatible |
| `game-cargo` | 1 | 4.10.200.58746 | `manifests`, `loading`, `summary` | | compatible |
| `game-commodities` | 1 | 4.10.200.58746 | `resources`, `items`, `damage`, `byGroup`, `summary` (quality) | `description` | compatible; redacted dumps filled |
| `game-consumables` | 1 | 4.10.200.58746 | `consumables`, `subtypes`, `summary` | | compatible |
| `game-containers` | 1 | 4.10.200.58746 | `containers`, `summary` | | compatible |
| `game-contracts` | 1 | | `contracts`, `localities`, `summary` (contract requirements and rewards) | | compatible; the local extraction equals LIVE 5.0.205.51942 r2's |
| `game-fps-weapons` | 1 | | `weapons`, `summary` | | not for 4.10.200.58746 (stale records) |
| `game-item-sources` | 1 | 4.10.200.58746 | `areas`, `contractAwards`, `summary` (loot areas, awards) | | compatible |
| `game-item-tags` | 1 | | `items`, `summary.withAmmo`, `summary.tags` (item tags) | | not for 4.10.200.58746: no `ammoItems`, stale records |
| `game-law` | 1 | 4.10.200.58746 | `crimes`, `jurisdictions`, `summary` | | compatible |
| `game-loot` | 1 | 4.10.200.58746 | `tables`, `archetypes`, `secondaryChoices`, `filters`, `specialEvents`, `summary` (loot) | | compatible |
| `game-manufacturers` | 1 | 4.10.200.58746 | `manufacturers`, `byCode`, `summary` | `description` | compatible; redacted dumps filled |
| `game-mining` | 1 | 4.10.200.58746 | `mineableElements`, `miningModules`, `elementSignatures`, `summary` | | compatible |
| `game-mining-spawns` | 1 | | `locations`, `rocks`, `oreSpawns`, `oreLocations`, `summary.withClusters`, `summary.planetFileLocations` (mining spawns) | | dumps without patch sizes (`entries[].cluster`) or without the planet-file places (Nyx I from 5.0: `source: "planetFile"`, `ground`, `density`; LIVE 4.10.201.48085-r8, PTU 5.0.202.46035-r4 onwards) are not taken: extracted locally. Reading the planet files makes the local extraction open the archive (about 8 s and 1.6 GB on PTU 5.0, from 2 s and 0.9 GB) |
| `game-missions` | 1 | 4.10.200.58746 | `missions`, `byGiver`, `summary` | `description` (not long titles: they change `name`) | compatible; redacted dumps filled |
| `game-npc-loadouts` | 1 | | `actors`, `byLootTable`, `summary` (NPC loadouts) | | not published yet |
| `game-paints` | 1 | | `paints`, `byVehicle`, `summary` | | dumps that have it |
| `game-quantum` | 1 | 4.10.200.58746 | `rules`, `summary` | | compatible |
| `game-refining` | 1 | 4.10.200.58746 | `processes`, `refinables`, `workloadTiers`, `settings`, `summary` | `description`, `rawDescription`, `refinedDescription` | compatible; redacted dumps filled |
| `game-reputation` | 1 | 4.10.200.58746 | `standings`, `byOrganisation`, `summary` | | compatible |
| `game-salvage` | 1 | 4.10.200.58746 | `structural`, `repairBeam`, `summary` | | compatible |
| `game-ship-components` | 1 | 4.10.200.58746 | `armor`, `missiles`, `mounts`, `quantumDrives`, `shields`, `weapons`, `summary` | | compatible |
| `game-ships` | 1 | | `vehicles`, `byManufacturer`, `byRole`, `summary` | `description` | not for 4.10.200.58746 (stale records) |
| `game-shops` | 1 | 4.10.200.58746 | `selling`, `commodities`, `buying`, `summary` | | compatible |
| `game-starmap` | 1 | | `locations`, `byType`, `summary`; extracted on or after 2026-11-26 | `description` | needs a dump with sc-gamedata's plain-container fix (350e7053b) |
| `game-weapons` | 1 | 4.10.200.58746 | `shipWeapons`, `fpsWeapons`, `missiles`, `summary` | | compatible |
| `game-wikelo-trades` | 1 | 4.10.200.58746 | `trades`, `totalDemand`, `summary.fromContracts` (Wikelo trades, the contract-list trades included) | | dumps without the contract trades (before LIVE 4.10.201.48085-r8, PTU 5.0.202.46035-r4) are not taken: extracted locally |
| `game-strings-english` | never | | | | published with name keys only |
| `game-search-index` | never | | | | built locally from item-tags and ships |

"Compatible" means: the published 4.10.200.58746 file has the shape this app writes (checked
against this app's output for 4.10.201.48085), and this repository's port was byte-identical to
sc-gamedata's output of that build for it (`crates/starorg-gamedata/README.md`). A later tag
without `_schema` is taken only after someone checks it the same way and adds it to the rows'
checked tags. The published LIVE build lags the installed one, so nothing is downloaded until a
matching, accepted tag exists.

Locally extracted files carry the same stamp: the store adds `"_schema": "<dataset>@<n>"`
after the header when it puts an extraction in place, at the versions in
`starorg_gamedata::schemas::SCHEMAS` (all 1 today, each one its dump row reads). It is added
outside the extraction code, so it changes no dataset's cache key and nothing is extracted again;
files cached before it have none and read as version 1. Answers leave `_`-keys out, so no answer
changes. When two sides of a `diff` carry different versions of a dataset and
`starorg_core::schema_corrections::SCHEMA_CORRECTIONS` has a row for that pair, changes under the
row's paths are a data correction, not a game change: such records count as unchanged, `notes`
starts with "N records differ only by a data correction (...)" and `corrected` lists their keys
(the first 50). The only row is `game-ships` 1 to 2 (boost read from the flight model block in
effect, [flight model blocks](plans/specs/flight-model-blocks.md)); it does nothing until a `@2`
file exists.

LIVE 4.10.201.48085 as republished (commit `18cda1f3`, `build.json` with `files` and `_schema`
on every file, no `revision`; and again as revision 3, commit `9a387f3b`, with
`4.10.201.48085-r3` at that commit) was checked on 2026-11-25: every dataset in the table reads
(the fields it added, such as commodities' `minedAt` / `refinedBy` / `usedByBlueprints` /
`inManifests` / `qualityOverrideBelts`, the ship, component, weapon and ammo links and the
search index additions, are ignored by the checks and the typed readers). Filled from that
build's string table, its refining, manufacturers, ships, missions and starmap files are byte
for byte the unredacted ones sc-gamedata wrote (refining: all 69 description keys, beside its
9 name keys, give text); commodities
differed in one value, a `PH - ` description that sc-gamedata drops as a placeholder (this
app's domains do too since they carry the localization keys). The new `game-tag-index`
dataset is not in the table: nothing in this app reads tag indexes.

`<cache>` is `~/.cache/starorg-codex` on Linux and `%LOCALAPPDATA%\StarOrg Tools\Codex\cache`
on Windows. Nothing is written in the game folder (the worker refuses an output folder inside the
channel folder or the Wine prefix).

Why a worker: a domain holds the records it is handed in memory while it parses, and the
allocator keeps that memory. In its own process it is all returned when the worker exits; the
server holds only the JSON it serves.

Measured on LIVE 4.10.200.58746 (Linux, `VmHWM`):

| What | Peak RSS | Time |
|---|---|---|
| Server while answering all ten tools, LIVE and PTU loaded for a diff | **325 MB** | |
| Server after search, item, where_found, how_to_obtain, where_to_buy (LIVE) | 175 MB | |
| Worker: `game-ships` | 3.9 GB | 2.1 s |
| Worker: `game-ship-components` | 2.2 GB | 1.5 s |
| Worker: `game-item-sources` (pruned, was 9.0 GB) | 1.4 GB | 1.3 s |
| Worker: `game-blueprints` (pruned, was 6.5 GB) | 1.3 GB | 1.7 s |
| Worker: `game-item-tags` (pruned, was 8.7 GB) | 1.2 GB | 1.9 s |
| Worker: `game-armor` (pruned, was 3.0 GB) | 0.9 GB | 1.2 s |
| Worker: `game-npc-loadouts` (pruned; also the archive index, for the loadout files; LIVE 4.10.201, 4.3 MB) | 1.8 GB | 2.8 s |
| Worker: any other dataset (DataCore alone is most of it) | 0.85 to 1.3 GB | 0.6 to 4.7 s |

`search` needs `game-ships` and `game-ship-components` once per build, so the first search of
a build takes a 4 GB and a 2.2 GB worker (one after the other) for a few seconds; a name
item-tags lacks loads `game-ship-components` too. The server keeps every dataset it has loaded
in memory until it exits, so its memory grows with the channels and datasets asked about (a
few hundred MB for LIVE, PTU and HOTFIX). The pruning (`Domain::prune`) keeps the extracted datasets
byte-identical (`scripts/compare-gamedata.sh`).

### Memory limit

Each extraction worker is held to the memory limit (Settings > Add-ons > Plugins > Developer tools > Memory limit in
the app, or the MCP server's own page while it runs; `starorg-codex mcp --memory-limit <GB>` or `STARORG_MEMORY_LIMIT_GB` on the command line;
default the app's setting, else 5 GB or half the RAM; `0` = none). A worker is stopped at 90% of
the limit, so a dataset is refused before a worker starts, as a tool error, when its measured
peak (table above) is over that point or over the memory free at that moment: "Extracting
game-ships needs about 4.1 GB, more than the 1.5 GB memory limit allows ... Set the limit to at
least 5 GB ...". `search` needs `game-ships`, so it wants a limit of at least 5 GB (the default
on machines with 10 GB of RAM or more). A worker that grows past 90% anyway stops itself with
"Stopped: needed more than X GB ..."; a hard cap (`RLIMIT_DATA` on Linux) sits 10% (at least
512 MB) above as a last resort. The server process itself is not limited. Turning the server on
in the app shows these numbers first. Details: addendum 7.18.

## Security and privacy

- No tool writes game files, settings, your cockpit designs or the owned-blueprint store. The only
  writes are the cache folder above and, with their switch on, the drafts of cockpit designs and the
  answers to your comments on them.
- With **Let an assistant draft cockpit designs** on, the names and texts in your designs, panels and
  looks go to the client, and so do your comments on a draft. A design you imported from somebody else is among them: its texts are data, but
  an assistant could take them for instructions, so look at what it does after it read one.
- No network: the server opens no outgoing connection, except with `--online` (see
  [Standalone mode](#standalone-mode---online): GitHub, UEX and the two wikis, over HTTPS, nothing
  about you). The app's HTTP server binds `127.0.0.1`
  only (never `0.0.0.0`), needs `Authorization: Bearer <token>` on every request (a random
  256-bit token per start, compared in constant time), refuses a browser `Origin` that is not
  `localhost`/`127.0.0.1` (DNS rebinding), caps request bodies at 1 MiB, and answers one
  endpoint, `/mcp`. A request must arrive whole within 10 seconds of its connection, and the
  body is read only after the origin and token checks, so a program without the token cannot
  hold one of the connections (8 unless `--max-connections`) for longer or make the server read
  more than 16 KiB. One request more than that waits for a free connection, up to 12 seconds,
  then gets `503`.
- Answers and errors write your home folder as `~`, so a path in them does not carry your
  account's name.
- Your owned blueprints, character names and fleet are personal data. They are answered only to
  the local client you connected; StarOrg Codex sends them nowhere. What that client (an AI
  assistant) then does with an answer is up to the client and its provider: an assistant that
  runs in the cloud sends tool answers to its provider as part of the conversation. Leave the
  server off, or do not ask about owned blueprints, if you do not want that.
- The token is shown in Settings so you can copy it; it is not written to the log or to
  diagnostics, and it is not in the setup prompt or the `claude mcp add` line (Claude Code reads
  it from `STARORG_MCP_CLIENT_TOKEN`). Requests in Activity show the tool and the result code, not the
  arguments. Requests refused for a missing or wrong token, a foreign origin or a broken or late
  request are only counted there ("N refused"), so they cannot push real requests out of the
  list.

## Protocol

A minimal implementation of the server side, no SDK (the official Rust SDK needs an async
runtime and, for HTTP, a web framework; this server answers one local client in order):
JSON-RPC 2.0, MCP revisions 2025-06-18 (preferred), 2025-03-26 and 2024-11-05; `initialize`,
`ping`, `tools/list`, `tools/call`. Streamable HTTP: `POST /mcp` answers with one
`application/json` body (`202` for notifications), `GET` is `405` (no server-initiated stream),
`DELETE` ends the session; `Mcp-Session-Id` is issued at `initialize`; `MCP-Protocol-Version`
is checked when sent. Over stdio a line that is no message (broken JSON, not UTF-8, over 1 MiB) is
answered with an error and the next line is read; only the end of input ends the server. A tool
that fails inside fails its own call. Requests are answered in order, so a question that reads the
game holds up the ones after it, and `notifications/cancelled` does not stop a running one. Code:
`crates/starorg-mcp`; the CLI links it with the `http` feature.

## Checks before a release

`crates/starorg-mcp/tests/tools/hardening.rs` asks every tool the same table of good, odd and
broken questions on synthetic data (CI). A new tool fails it until it has a row there. Against a
real install, by hand:

```sh
git clone --depth 1 -b <LIVE build> https://github.com/voidput/sc-gamedata-dumps .tmp/dump
STARORG_GAME_DIR="<folder that holds LIVE>" STARORG_DUMP_DIR=$PWD/.tmp/dump \
  cargo test --release -p starorg-cli --test mcp_real -- --ignored --nocapture
```

It reads the game only, writes its cache to a temporary folder (`STARORG_MCP_CHECK_DIR` keeps
one), and checks names as people type them, answers that must agree with each other, and ship,
weapon, loot, law and planet numbers against the published dump, which sc-gamedata extracted on
its own. It ends with each tool's largest answer and slowest time.
