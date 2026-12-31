---
title: "Trade log: a ledger of commodity trades from Game.log, as a sandboxed plugin"
tags: [docs, plans, specs]
status: active
updated: 2026-12-30
---

# Trade log: a ledger of commodity trades from Game.log, as a sandboxed plugin

A first-party plugin that keeps every commodity buy and sell the game's log shows, and works out an estimated profit. It runs in
[the plugin sandbox](plugin-sandbox.md). The parser is written with all of T1 (branch `feat/trade-log`,
2026-12-30), and the built-in version is built ([as built](#12-as-built-built-in)); of the sandboxed one nothing is, and no
repository, key or slot row exists. "Checked": read in this worktree on 2026-12-30; p: a
proposal. Numbers "of the owner's logs" are counts of 2026-12-30, values only.

**Decided (owner, 2026-12-30): built in first**, as section 3's right column: a page with every trade, a capped store and the old-log
pass that exists. The sandboxed plugin (sections 2, 5, 7 and T2 to T9) waits for the host's table view; the parser, the names, the
matching (section 6) and the wording (section 9) hold for both.

## 1. What is there today

| What | State |
|---|---|
| Parser: `crates/starorg-telemetry/src/gamelog/trades.rs`, `GameLog::trades()` | Written. Memory only, at most 500, in no view and no event. Found all 91 trades of the owner's logs (25 buys, 66 sells, 5 refused; 90 in `LIVE`, 1 in `HOTFIX`). Off until `GameLog::set_trades(true)`; no amount in any `Debug` text; a log read again adds nothing twice |
| What a line gives | Side, the commodity's record id (`resourceGUID`), quantity, aUEC for all of it, auto-loading yes or no, the shop's class name. A buy counts cSCU (all 25 are whole SCU in boxes of 1, 8, 16 or 32), a sell whole SCU, a sell with `transactionMode[Entities]` loose items. Sell modes seen: `ResourceContainer` 49, `Entities` 11, `Warehouse` 4, `Location` 2. Every total is whole aUEC |
| What no line gives | That a trade went through. Only a refusal is logged (`RmToken_CommodityTransactionResponse`, about 1 s later). `AddPlayerCommodityItem` is a stock listing, not a receipt. No auto-loading fee, no ship, no balance |
| Place | The last `RequestLocationInventory` place, often missing; stale after a respawn elsewhere (no reliable line for it). The shop name is always there, but many stations share one |
| Sandbox services (checked) | `log` at three levels, `net`, `storage`, `data` (SQLite, 22.9), `values` (22.11), `content` (22.10). `SANDBOX_SLOTS` is empty: no sandboxed plugin has a row yet |
| What a plugin can show | Its own values on cockpit panels of this PC, and panels it brings as content. **No page, no table, no list, no button of its own, no input, no file export** (22.9, section 11 of the sandbox spec) |

## 2. How trades reach the plugin

The three log levels do not fit: `events` items also go to paired devices and the bridge, `redacted` removes the `resourceGUID` with
every UUID, and `raw` hands a profit counter the server address, the account id and every player name.

**Recommended: a grant of its own, `trades`, served by the host from the parser that exists.**

- Manifest: `[capabilities] trades = true`. Grant string `trades`. It needs `tools.starorg.telemetry` and Read Game.log events on,
  as `log` does (22.4.1), and counts as player data in 22.4.5. The row's ceiling has no `net`, `net_ws` or `user_origin`; a table
  test keeps `trades` and a way out from ever standing in one stub.
- Install line (p): "Your trades: this plugin is told what you buy and sell at commodity terminals: the commodity, how much, for how
  many aUEC, the shop's name and the game channel. No player names, and no player or shop ids."
- Event `trades { seq, dropped, items[] }`, at most 32 items (p). An item: `channel`, `run`, `t_ms`, `side`, `commodity` (the record
  id), `name?`, `quantity_c`, `unit`, `mode?`, `total`, `auto_load`, `shop`, `place?`, `refused?` (the reason). No action.
  `quantity_c` and `total` are **whole numbers**: cSCU (or the count, for `unit = item`) and aUEC. `mode` is the sell's
  `transactionMode`, stored and not interpreted (what each means is not known). `channel` is the log's folder (`LIVE`, `PTU`).
- **`run` names the log, not a read of it:** the Unix ms of the file's first time-stamped line, kept by `GameLog` for every log (a
  time only; `session.view().log_started` names the same start, as text). The same on every read, after any restart, in a backup.
- **Sent again when it changes.** When a refusal comes, the same item goes again with `refused`; the plugin replaces by key.
- **At start the service sends what the fold holds**, oldest first, then live ones. The 5 s live mark of 22.4.1 is not used: the key
  of section 5 makes a second copy harmless.
- **Only a real log feeds it** (`GameLogSource::Channel`). The mock and a replay send no `trades` event, as for the log service.
- **The fold runs only for it, and is set on the running reader** (`GameLog::set_trades`, as `set_tap` through `sync_tap`), **not by
  a reader restart**: a restart (the `people` way) drops events, people and signals and clears the hub for every user of Game.log,
  each time this plugin starts, stops, fails or updates. The cost: the fold begins at the next line, so the reader thread then reads
  the current file once, from its start to its own offset, **into the trade fold alone** (no other fold, event or hub change), at
  most once a minute (p). If that pass proves hard, leave it out: earlier trades then wait for section 8.
- Never on the bus, in `LogEvent`, a view, Activity, diagnostics or the audit list (counts only), so the LAN view, the overlays, the
  bridge, the relay and the MCP server cannot reach it; the word-list test of 22.11.1 names `trades`.

## 3. Sandboxed or built in: the cost of each

| | Sandboxed plugin | Built in (like `plugins/nav`) |
|---|---|---|
| New host pieces | The grant and service (T2 to T4), the first row of `SANDBOX_SLOTS`, a table view (own spec), a repository and a signing key | None: reads `GameLog::trades()` in process |
| First release shows | Sums on a cockpit panel. **No list of trades until the table view exists (T6)** | A ledger page in Svelte with every trade |
| Names | The host joins them into each item (section 4) | Joined in process |
| Old logs | New host work (T8) | The backup pass that exists (`Backfill`, `MissionBackfill`) |
| Store | SQLite, 50 MiB | Capped JSON as `runs.json` (2,000 rows, 1 MiB): at 91 trades in all kept logs that is years, **not a real limit** |
| Against it | Six new pieces before the player reads one trade | Code and amounts' store in every build; against 2.3, where features leave the app and the sandbox "must carry several plugins" |

Sections 5 to 9 hold for both. **Recommended: sandboxed, with the table view (T6) before the first release**, so no release stores
trades the player cannot read. If that is too much: built in first, moved out when the table view exists (question 1).

## 4. Commodity names

The plugin has no game data. **Recommended: the host adds `name` to each item**, from `game-commodities` (`ResourceType.id` is the
record id; `display_name`, else `name`), joined in process as the mission cooldowns do. With no datasets or a new id the trade reads
"Unknown commodity (1a2b3c4d)" until a later item brings the name. Not recommended: a name table in the package (stale).

## 5. Tables (schema 1), duplicates and the write budget

`data = "50MiB"`, `data_schema = 1`. **Only what was read is stored; every sum is worked out.**

| Table | Columns |
|---|---|
| `trade` | `id` integer key; `channel`; `run`; `t_ms`; `side`; `commodity`; `quantity_c` integer; `unit` (`scu`, `item`); `mode` null; `total` integer; `auto_load`; `shop`; `place` null; `refused` null |
| `commodity` | `id` key; `name`; `seen_ms` |

**One trade, one row.** Unique index over `(channel, t_ms, side, commodity, quantity_c, total, shop)`, whole numbers and text only.
The same request twice in one millisecond was not seen. An item whose key exists changes only `refused` (never back to empty) and
`place`, so a log read again, the catch-up and a later import add nothing twice. A trade with no log time is counted, not stored.
`run` never differs for one key.

**Write budget (checked): 60 writing statements a minute, a batch counted by its statements.** So no `position` table and no
`matched` or `cost` column to write again after every row. The plugin:

- keeps in memory the key, `refused` and `place` of the newest 500 rows, and drops an item that changes nothing before any SQL;
- writes one event with **one statement**, `INSERT ... SELECT ... FROM json_each(?)` with the conflict rule above (22.9 allows
  `json_each`), and a second for a new name: 500 catch-up items are 16 events, at most 32 statements;
- on `rate_limited`, `busy` or `disk_low` keeps the items in a queue (at most 2,000 (p), counted when over) and tries again; the
  next catch-up brings back what a stop loses.

No handle, shop id, kiosk id or account id is ever in an item, so none is in the file. The file is in no settings backup or
diagnostics report (22.9.2); uninstall asks keep or delete (22.9.5).

## 6. Matching a buy to a sell

Worked **in memory**, per channel and commodity, in time order, refused rows left out: at start from a paged `SELECT` (500 rows a
page; reads are outside the write budget), then with each item. An item older than its commodity's newest row (a late refusal, an
import) works that commodity again.

**Recommended: average cost in two lots, the buys of the sell's own `run` first, then older stock.** First in, first out claims to
know which crate was sold; the log cannot. One average over all time keeps stock never seen sold for ever, and the player has no
input to remove it.

| Case | Rule |
|---|---|
| Buy | Added to the lot of its `run`: quantity and cost |
| Sell in SCU | Matched against the lot of its own `run` at that lot's average, then against older stock at its average. Result: the matched share of `total` minus the matched cost. A lot taken whole is set to 0 quantity and 0 cost |
| Older stock | The buys of earlier runs, as one lot. **It is matched only up to 30 days (p) after its newest buy**; after that it leaves the position and its cost moves to `stale_cost` |
| Sell of more than is held | The rest of `total` is a **sale with no known purchase**: mined, salvaged, looted, or bought before the ledger began. Listed apart, **not** trading result |
| Sell of loose items (`unit = item`) | Never matched: a buy is always SCU and an item's size is not in the line. Listed with the row above |
| Refused | Stored and shown with its reason; in no sum and no lot |
| Auto-loading | Kept as a flag. The fee is in no line, so it is in no number |

No rounding rule: no buy has a fraction, so it would only move mined cargo into the result. **Worked example (a T5 test):** 100 SCU
bought for 600,000 and lost; in a later run 100 SCU bought for 700,000 and sold for 750,000. Result +50,000 (one average over all
gives +100,000); the 600,000 stays in `held_cost`, then goes to `stale_cost`. Still wrong: lost stock younger than 30 days is
matched by a sale with no buy in its own run. "Held" means "bought and not seen sold".

## 7. What the player sees, and where

**On a cockpit panel** (`values = 9`, ids `plugin.tradelog.<name>`, `content = ["panels"]`, one panel "Trade log"; this PC only,
22.11). Sums are of `LIVE` (p); other channels are stored and shown only in the table.

| Value | Kind | Reads |
|---|---|---|
| `session_result` | number, credits, -1e12 to 1e12 | Estimated trading result of the **last game session**: the rows of the greatest `run` |
| `all_result` | number, credits, -1e12 to 1e12 | The same, of the whole ledger |
| `held_cost`, `stale_cost`, `other_sales` | number, credits, 0 to 1e12 | Bought and not seen sold; the same, older than 30 days; sales with no known purchase |
| `trades`, `refused` | number, 0 to 100,000 | Rows of the last game session |
| `session` | text, 48 | "Last game session: 30 Dec, 14:05", from `run`. It is the newest log read, also when that is from an earlier day |
| `last` | text, 48 | "Sold 32 SCU Gold" (no amount) |

A `number` must declare a finite `min` and `max` (22.11.1). The plugin does **not** clamp: a sum cut at the edge would be a wrong
number, so past the range the host shows N/A. No chart (22.11.1).

**The ledger table needs a new host feature** (own amendment to the sandbox spec, not designed here): the manifest names a fixed
`SELECT` and its column labels; the host runs it read only on the plugin's own database and draws a paged table on the plugin's
page. Still missing then: file export, any input.

## 8. Old logs

Not possible for a plugin today (`log_history` is only a name in 22.4.1); section 2 alone gives every trade of the current
`Game.log`. **Later, as host work:** a button "Read older game logs"; the host gives each file of `logbackups/` to a `Trades` fold
**alone** (not a whole `GameLog`), through the backup pass that exists, and sends the items with the file's own `run` and `channel`.
The key makes a second press safe and the queue of section 5 paces the writes. Own consent line and privacy row.

## 9. What is honest to call profit

- The words are **"Estimated trading result"**, never "earned" or "profit" alone, with the note "From the requests in your game log.
  The game does not log that a trade went through."
- A request the server dropped without an error line counts as done. A trade made while nothing read the log is missing until
  section 8.
- `all_result` **depends on the matching rule of section 6** (lots by run, 30 days): another rule gives another number. Not in it:
  auto-loading and other fees, fuel, repairs, fines, cargo lost or stolen. Stock never seen sold is "held at cost", not a loss.
- Sales with no known purchase are income, shown apart, never added to the trading result.
- **The wallet could confirm a trade, later (T9).** Decision 15 of the [telemetry port](sc-telemetry-port.md) forbids storing or
  showing the balance, not comparing with it, and the app already keeps balance changes in memory (`missions/wallet.rs`). The host
  could set `confirmed` on an item when a change of about `total` follows within seconds; the difference would show the auto-loading
  fee. Not in the first release: the wallet fold lives only with a telemetry stream and "Missions" on; no real pair was looked at.
- Decision 15 asks for a switch, a storage row and a privacy row before amounts are saved: the switch is the install with its two
  lines (`trades`, `data`), and [privacy.md](../../privacy.md) gets a "Trade log" part.

## 10. Tasks, in order, and docs

| # | Task | Needs | Tests |
|---|---|---|---|
| T1 | **Done (2026-12-30).** Parser: `Option<Trades>` with `set_trades`; `run_ms` (the log's first time stamp); whole numbers (cSCU, items, aUEC); `mode`; `Debug` without amounts; a refusal goes to the oldest unanswered request within 3 s, never to another when its own did not parse | - | `gamelog/trades/tests.rs`, redact fixtures; `cargo run -p starorg-telemetry --example trades -- <Game.log>` prints a real log's trades |
| T2 | `trades` in `starorg-plugin-api`: manifest key, grant string, ceiling, event type | T1 | Strict parse; above ceiling refused; a stub with `trades` and a way out fails the table test; event round trip |
| T3 | Service `services/trades.rs`: `sync` on the running reader, the one pass, catch-up, live, the second send, `channel`, name join, caps | T2 | Made-up lines in, items out; no grant, no event; **source `mock` and a replay send none**; turning it on changes no event, person or signal and clears no hub state; a plugin that fails in a loop causes at most one pass a minute; planted amount and id in no `Debug`, audit, Activity or diagnostics; the word-list test names `trades` |
| T4 | Install and update lines, plugin-page row, privacy.md part, sandbox spec amendment | T3 | Review text snapshot; update never adds `trades` silently |
| T5 | The plugin (own repository, Rust to wasm): schema 1, section 5 writes, section 6 in memory, the nine values | T3 | Each row of section 6's table and its worked example; a late refusal and an imported old trade rework the commodity; the same items twice write nothing; **500 catch-up items stay under 60 statements**; `rate_limited` is retried and nothing is lost; `PTU` rows change no `LIVE` sum; the host's SQL rules pass the insert |
| T6 | Host table view (own spec first) | T3 | With that spec |
| T7 | The panel and table documents; slot row in `SANDBOX_SLOTS` | T5, T6, a repository and a signing key | Slot table tests; package within ceiling; the panel passes the importer; a negative result is shown, one past the range reads N/A |
| T8 | "Read older game logs" | T7 | A folder of made-up logs: imported once, twice gives the same rows; only the trade fold ran |
| T9 | `confirmed` from balance changes (section 9) | T3, real pairs looked at | With its own note |

Built in instead (question 1): T1, then a page, a capped store and the backup pass; no T2 to T7. **Docs to update when built:**
privacy.md (new part), the sandbox spec (the grant, 22.4.5, the table view), `docs/Home.md` and `docs/README.md` (this spec is not
in them yet), the storage list, the changelog.

## 11. Questions for the owner (recommended answer first)

1. **Sandboxed with the table view first, or built in first?** Sandboxed: it is the 2.3 direction, and its new pieces serve later
   plugins; but there are six of them (section 3) before the player reads one trade. Built in needs none, shows the ledger at once
   and reads old logs with code that exists, and stays in the app.
2. **A public repository and a signing key for the plugin** (the row needs both): when, and under which name? Recommended id
   `tools.starorg.tradelog`.
3. **May the app read `logbackups/` for older trades (T8)?** Yes, on a button press only.
4. **Stock not seen sold for 30 days leaves the matching (section 6).** Yes: else lost cargo bends later results.

## 12. As built (built in)

Built on `feat/trade-log`, 2026-12-30: plugin `tools.starorg.tradelog`, experimental, switch `[experimental] trade_log`, off by default.

| Part | Where |
|---|---|
| Fold, store, old logs, matching | `crates/starorg-telemetry/src/gamelog/trades/` (`fold`, `store`, `backfill`, `ledger`) |
| Reader and plugin | `app/src-tauri/src/tradelog/`, `app/src-tauri/src/plugins/tradelog/` |
| Commands `trade_log_view`, `trade_log_read_old`, `trade_log_clear` | `app/src-tauri/src/contract/trade_log.rs`, `app/src/lib/contract/tradelog.ts` |
| Page and words | `app/src/components/screens/TradeLogScreen.svelte`, `app/src/lib/tradelog.ts` |

Where it differs from the text above:

- **Its own reader.** Section 3 reads `GameLog::trades()` in process. Built: the plugin has one thread of its own that follows the
  channel's `Game.log` into a fold for trades alone. So it works with Live telemetry off, and the telemetry reader is unchanged. The
  cost: with both on, the log is read twice.
- **Channel:** the one whose game runs, else the app's default one, looked up again every 10 s.
- **Store:** JSON, `<data>/telemetry/trades/trades.json`, 5000 rows and 2 MiB (section 3 named 2000 and 1 MiB). Clear leaves a time;
  no trade before it is added again. When the cap or a Clear removes a buy, a later sale of it has no known purchase.
- **Old logs** (section 8) are in, on a button press only: every unread log in `logbackups`, at most 128 MiB of each.
- **Names** are joined when the page asks, from cached game data only; none is stored.
- **Page** instead of the panel values and the table view of section 7. It is in the My stuff group, asks every 2 s while the window is
  visible, and gets the trades again only when they changed. "Last session" is the newest one with a trade. A result with no matched sale
  shows a dash, not 0.
- Not built: anything on a cockpit panel, a file export, `confirmed` from balance changes (T9).
