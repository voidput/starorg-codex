---
title: "2.1 cockpit designs over MCP: let Claude draft and edit them"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
---

# 2.1 cockpit designs over MCP: let Claude draft and edit them

Owner ask (2026-12-25): "for 2.1 lets also allow the mcp to make designs for the cockpit fo people
to use claude to edit thier designs". Confirmed the same day, with
[overlay designs](overlay-designer.md) to use the same tools.

Tracking issue: [#158](https://github.com/voidput/starorg-codex/issues/158).

Builds on the [panel designer](v2-panel-designer.md) and the [local MCP server](../../mcp.md).
Rules it keeps: the [threat model](v2-threat-model.md).

## What the player gets

"Make me a mining cockpit for my tablet, big fuel gauge, orange" or "move the shields to the left
on Night desk". Claude writes a **draft**. The app shows it under Cockpits as *Draft from your
assistant*: drawn with sample values, beside the design it changes, with every button and the action
it really presses. The player picks **Save as new**, **Replace** (for an edit) or **Discard**.

Nothing reaches a cockpit, a phone or an overlay before that click.

## Decisions (proposed)

1. **The assistant drafts, the player saves.** No tool saves, replaces, deletes, opens or shows a
   design, turns a switch on, or presses anything.
2. **A switch of its own**, "Let an assistant draft cockpit designs", off by default, on the Local
   MCP server's page. Off: the tools are not listed. The game data tools stay read-only as today.
3. **One set of rules.** The TypeScript parsers (`parsePanel`, `parseLook`, the layout parser)
   decide what a design may hold, as for Import. Rust does not get a second copy of them.
   The document kind is a field from the start, so `overlay` joins later without a new tool.
4. **Works with both ways to connect.** Most players use the command line server
   (`starorg-codex mcp`), which runs without the app. Drafts therefore go through a folder of
   the app's own data, not through the app's process.
5. **Import's safety rules hold:** dangerous actions are removed unless the player ticks to keep
   them, identity signals are not shown, no code, no URL, no file, the same size caps.

## Tools

| Tool | Does |
|---|---|
| `design_guide` | How a design is built: screen shapes, element kinds and their fields, signals by family, action names, looks, limits, one small example. By topic, so an answer stays small |
| `designs_list` | The player's designs, panels and looks, and the ready-made ones: id, name, kind, shape |
| `design_read` | One of them in full, in the Share file format |
| `design_draft` | Hands in a new design, panel or look, or a changed one (`replaces`: the id and the revision it was read at; `own`: see below). `draft`: takes the place of an earlier draft. Answers with a draft id and what the first check found |
| `design_picture` | A drawing of a draft or a design with sample values (PNG), so the assistant sees its own layout. Needs the app open; else it says so. PNG, no side over 1280 px, never larger than the design's own size |
| `design_draft_status` | What the app made of it: dropped or unknown parts by element, or waiting, saved, discarded |

Annotations: all but `design_draft` are read-only; `design_draft` is not destructive.

## How it works

- `design_guide` and the first check come from a JSON file generated from the TypeScript
  catalogue and parsers, and built into the MCP crate. A test fails when it is out of date, as
  for `samples.gen.json`.
- A draft is one file in the app's data folder (`design-drafts/<id>.json`, atomic write). At most
  16 wait; 256 KB and 32 levels of nesting for each document; older than 14 days are
  removed: when the app starts, when the switch is turned off and with every new draft (no timer). With the
  switch off, drafts that wait stay until then.
- The main window watches the folder, parses the draft as an import, shows the card, and writes the
  result beside it for `design_draft_status`. With the app closed the status is "waiting for
  the app".
- **Replace** goes through `itemChange` and `base_rev`: a design changed since it was read is not
  written over without asking. The version before it can be brought back.
- The version before it goes into the layouts file itself, as `before`, in the same save as the Replace:
  one atomic write, so there is no state in which one is saved and the other lost, and it survives a
  restart. **Bring it back** puts it in and the replaced one in its place. One is kept. Items the Replace had added go again unless something uses them by now. An older version of
  the app does not know `before` and drops it at its next save.
- **A second Replace keeps the player's own version.** `before.wrote` marks (length and CRC-32 of the
  items) what the Replace left. While the same item is replaced again and still has that mark, `before`
  stays, and items only the second one touches join it as they are now. Edited in between, or another item: a new
  `before`, and the card says beside Replace which kept version goes. After **Bring it back** the kept one
  is the assistant's (`theirs`), so the next Replace takes the player's version again.
- A design deleted since: bringing it back keeps the panels and looks that are there (`before` with
  `design: null` and the design's name). Bringing that back takes the design out again. `before` goes only when
  nothing at all is there to keep. Panels other designs use too are named, as for Replace.
- **A panel the draft names but does not carry** is "not there" on the card and stays so after saving: its ref
  becomes an id nothing has, unless it is built in or the changed design uses it already. Else a draft
  could bring in one of the player's or a pack's panels, with buttons the card never showed. Looks: the default look.
- A designs file of a newer app version: the card says so, and nothing can be saved.
- **Only what the player saw is saved.** The card keeps the round it was opened with; a newer one is
  told ("A newer version of this draft arrived") and comes in on a click. Saving names the round and runs
  in Rust with the drafts folder locked (`Drafts::finish`): check the round, save the layouts, write the
  answer, remove the draft.
- An iteration replaces its own draft (same draft id), so ten tries are one card. `round` (optional) is
  refused when another round came in between.
- A Share file names its own panels and looks `u0`, `l0`..., so it does not say which of them are
  the player's changed ones. `design_read` therefore also gives `own` (`{"u0": "panel-1"}`), and
  `design_draft` takes it back beside `replaces`. **Replace** writes those items over the player's
  and adds the others as new. Without `own` every panel and look of the draft is new. `own` goes with every
  hand-in and is never kept from an earlier round: the refs are places in a list, and the list is new.
  The answer says the `replaces` and `own` in force. Its ids must be used by the replaced design.
- A design that uses a content pack's look or panels keeps them through a Replace (and in a copy):
  they are not in the file, so the check and the preview do not call them unknown there.
- An item with parts of a newer app version cannot be replaced, and `design_read` names those parts;
  it also says when a design is too large to be handed back (64 panels, 8 looks, 256 KB).
- `replaces` with an older revision is taken and told (`changed_since`): the app asks, as for
  any edit. A ready-made item cannot be replaced.

## File formats

For the app side (steps 4 and 5). The Rust API is `starorg_mcp::designs::drafts` (`Drafts::new`,
`list`, `read`, `finish` to save, `write_result`, `remove`, `clean_up`, `stamp` and `crowded` for the
watch, `pictures`, `answer_picture`); the app does not open the files itself. Writes take
`<data>/locks/design-drafts.lock`.

`design-drafts/<id>.json`, `<id>` = `draft-` and 16 hex digits:

| Field | Holds |
|---|---|
| `format`, `version` | `starorg-codex-design-draft`, 1 |
| `id`, `kind`, `name` | `kind`: `design`, `panel`, `look` or `overlay`; `name` is only to show |
| `created`, `updated` | Unix seconds |
| `round` | 1, and one more for each iteration |
| `replaces` | `{id, rev}`, only for a change |
| `own` | Only for a change of a design: the document's refs to the player's ids |
| `found` | What the first check said, `[{path, what, detail}]` |
| `document` | The Share file. Untrusted: read it with `buildPreview`, as an import |

`design-drafts/<id>.result.json`, the app's answer:

| Field | Holds |
|---|---|
| `format`, `version` | `starorg-codex-design-draft-result`, 1 |
| `id`, `round` | The round it is about. An answer to an earlier round does not count |
| `state` | `shown`, `unreadable`, `saved` or `discarded` |
| `error`, `parts` | Why it is unreadable; what the import dropped or changed, as `found` |
| `saved_as` | With `saved`: the id of the player's item |

A draft whose own round is saved or discarded counts as gone even when its file could not be removed;
the next clean-up removes it. `write_result` with `saved` or `discarded` also removes the draft; the answer stays 14 days for
`design_draft_status`. It writes nothing and says `false` when the draft is gone or has a newer round:
read it again. The assistant reads `error` and `parts`: no paths, device names or live values in them.

`design-drafts/picture-<16 hex>.request.json`, written by `design_picture`: `format`
(`starorg-codex-design-picture-request`), `version` 1, `id`, `shape` (or null: the design's own), `page`, `width`,
`document`. The app's answer is `picture-<16 hex>.answer.json`: `format`
(`starorg-codex-design-picture`), `version`, `id`, `png` (base64, 4 MiB
at most) or `error`. Four wait at once; both files go after the answer is read or when they are old.

The main window's commands are `design_drafts_get` (also starts the watch: once a second over names,
sizes and times, every ten seconds in a crowded folder, nothing at all while the switch is off), `design_draft_answer`, `design_draft_save` and
`design_picture_answer`, and the event `design-drafts`. A display window or a paired device cannot call them.

The picture is the app's own drawing in a place off the screen, cloned with the app's CSS and fonts
into an SVG and painted on a canvas (`lib/designer/picture.ts`): no new dependency, the CSP as it is, and
nothing loaded. Every time of day in it is UTC (`lib/designer/zone.ts`), so it does not say the time zone. It needs the window to be laid out, so with the window in the tray the answer says so.

`design-drafts/monitor.json`, written by the app at `design_drafts_get` while the switch is on, only
when it changed: `{w, h, chosen}`, the real pixels (as `main_monitor` reads them, not GDK's rounded
scale) of the monitor the game overlay shows on, found as the game overlay finds it (the chosen one by
name and corner, or the only one of its name; else the desktop's main one). `chosen` says which. No
name, no place. The MCP reads it (`Drafts::monitor`; a side outside 1 to 16384 or a damaged file
counts as none) for the `monitor` line below. It is not a draft or a picture, so the watch and the
clean-up leave it alone.

The switch is `[mcp] design_drafts = true` in `config.toml` (absent: off), written by the command
`set_mcp_design_drafts` and shown as `McpStatus.design_drafts`. Both transports read it at every
list and call; a client that lists tools only once at its start needs a reconnect to see them (the HTTP
server has no stream of its own to tell clients on, so the switch says to reconnect). The switch is on
the Local MCP server's page also while that server is off, as the command line server runs without it.

## Overlays over the game (2.2)

Owner ask (2026-12-26): "also have the MCP to design UIs for overlays". An overlay has two uses, a
stream and over the game on the player's monitor ([game overlay](game-overlay.md)); the guide and
the tools said only the first. A trial as an assistant would (guide, list, read, draft a 5120 x 2160
overlay with a party list, vitals and a scaled part, status, picture) found:

- the guide's overlays topic spoke of a stream only (canvas sizes up to 3840, "everybody who watches",
  "nothing presses"), and nothing named the team parts, `hide_me`, the game's HUD or the monitor;
- `hide_me` put on the part, where it is easily looked for, got only "not read";
- the draft's note sent the player to "Cockpits" and stopped there; status said "waiting" and no
  more: nothing said how a saved overlay gets over the game;
- the picture's team parts were empty, and a large canvas came out smaller without saying so.

What it does now:

1. **Guide** (generated, `gen-design-guide.ts`): `overlays.what` names both uses and says to ask which;
   `canvas` says 7680 and the monitor's pixels; `game_advice` (the middle and the game's HUD free,
   type grows with the canvas so `scale` 1.25 to 1.5 for what must read at a glance and not under 0.75,
   3 % margin, six parts a page, the team parts only over the game, `hide_me`, CrimeStat and sounds the
   player's, the advice and the picture, who saves); `game_example`, a whole 3840 x 2160 overlay
   (teammates without the player's row, vitals, shields at 1.25 in a ship, alerts) that the generator
   imports with `buildPreview` and a test drafts without a finding. No ready-made overlay was added:
   ready-mades are the app's built-ins, shown in the Designer and on the Game overlay page.
2. **Monitor**: `monitor` in `design_guide` (overview and overlays) and in `designs_list` (all, or kind
   overlay): "the player's monitor: 5120 x 2160 (the one chosen for the game overlay). An overlay over
   the game gets this canvas: w 5120, h 2160", from `monitor.json`; without it, to ask the player.
3. **Check**: team panels, a party element's `hide_me`, part `scale` 0.4 to 3 and a canvas to 7680
   were taken already, with exact errors past them; `hide_me` on a part now says it belongs to the
   party element. For an overlay the draft's answer has `advice: {about, found}`, apart from `found`
   and never a refusal: `over_centre` (a part over the centre 30 % across, 40 % down), `near_edge`
   (within 3 % of the shorter side), `small_text` (part `scale` under 0.75: the type grows with the
   canvas, so on the monitor's own pixels the scale alone says how large it reads), `many_parts`
   (over six on a page), and with `monitor.json` `not_the_monitor` (a canvas of another shape).
   Over the canvas's edge stays the `bad_place` finding it was.
4. **Picture**: the overlay is drawn whole at its own pixels and made smaller to the width asked for
   (1280 at most a side); the answer has `canvas`, `drawn_at` (the factor) and says to judge places,
   not type, when it is under 1. Team parts are drawn with the made-up team of Arrange on screen
   (`ARRANGE_TEAM`), never the player's.
5. **What next**: the draft's `note` and the status's `next` (waiting, shown, and saved for an overlay)
   give the way in the app's words: Overlays & screens > Cockpits, Save as new / Replace / Discard,
   then Overlays & screens > Designer > Overlays, Show in game or Arrange on screen (Copy address for a
   stream), and that the assistant can save, show, arrange or turn on nothing.
6. **Descriptions**: the instructions and `design_guide`, `designs_list`, `design_draft`,
   `design_picture`, `design_draft_status` say "over the game" in a few words.

Teammates stay unreadable through the MCP: only made-up rows are drawn, and no answer holds a name,
a place owned or a wallet.

## Privacy

`designs_list` and `design_read` send the names and texts the player typed into their designs to the
assistant they connected. The switch says so. No live values, no player data, no device names and
no monitor names are in any answer; a monitor is told by its pixels only.

## Not in 2.1

- Live telemetry over MCP.
- Changing displays, display sets, alert rules, sounds or settings.
- Installing packs or running anything from a draft.

## Build order

1. The generated guide and its freshness test.
2. `designs_list`, `design_read`, `design_guide` behind the switch, stdio and HTTP.
3. `design_draft`, the draft folder and `design_draft_status`.
4. The draft card with preview and compare, Save as new, Replace, Discard, bring back.
5. `design_picture`: the app draws, never a screenshot of the screen; sample values only.
6. Threat model rows, `docs/mcp.md`, the user guide, the setup prompts (they say "read-only" today).
7. A trial: Claude makes and then edits one design per screen shape, from plain requests.

## Tests

- Switch off: the tools are neither listed nor callable, on both transports.
- A draft never changes `cockpit-layouts.json`; only the player's click does.
- Hostile drafts (over size, deep nesting, relabelled buttons, dangerous actions, identity
  signals, path-like ids, thousands of files) are refused or shown as Import shows them.
- An edit of a design changed in between asks first.
- Every ready-made design read with `design_read` and drafted back is unchanged.
- Overlays over the game (`crates/starorg-mcp/tests/designs.rs`): the guide's both uses, its game
  example drafted clean, the descriptions; the monitor line with and without `monitor.json` (and a
  bad one); team parts, `scale`, `hide_me` and a 7680 canvas taken, the errors past them; each advice
  code and that advice is no finding; the picture's factor at 5120 x 2160, 3840 x 1080 and 1280 x 720;
  the next steps. The app: `the_monitor_for_an_assistant_is_the_game_overlays_with_no_name`. Pictures:
  `render-design-drafts.cjs` `picture-game-4k`, `picture-game-21-9`, `picture-game-32-9`.
