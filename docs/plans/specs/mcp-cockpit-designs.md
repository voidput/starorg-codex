---
title: "2.1 cockpit designs over MCP: let Claude draft and edit them"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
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
| `design_picture` | A drawing of a draft or a design with sample values (PNG), so the assistant sees its own layout. Needs the app open; else it says so |
| `design_draft_status` | What the app made of it: dropped or unknown parts by element, or waiting, saved, discarded |

Annotations: all but `design_draft` are read-only; `design_draft` is not destructive.

## How it works

- `design_guide` and the first check come from a JSON file generated from the TypeScript
  catalogue and parsers, and built into the MCP crate. A test fails when it is out of date, as
  for `samples.gen.json`.
- A draft is one file in the app's data folder (`design-drafts/<id>.json`, atomic write). At most
  16 wait; 256 KB and 32 levels of nesting for each document; older than 14 days are removed.
- The main window watches the folder, parses the draft as an import, shows the card, and writes the
  result beside it for `design_draft_status`. With the app closed the status is "waiting for
  the app".
- **Replace** goes through `itemChange` and `base_rev`: a design changed since it was read is not
  written over without asking. The version before it can be brought back.
- An iteration replaces its own draft (same draft id), so ten tries are one card.
- A Share file names its own panels and looks `u0`, `l0`..., so it does not say which of them are
  the player's changed ones. `design_read` therefore also gives `own` (`{"u0": "panel-1"}`), and
  `design_draft` takes it back beside `replaces`. **Replace** writes those items over the player's
  and adds the others as new. Without `own` every panel and look of the draft is new.
- `replaces` with an older revision is taken and told (`changed_since`): the app asks, as for
  any edit. A ready-made item cannot be replaced.

## File formats

For the app side (steps 4 and 5). The Rust API is `starorg_mcp::designs::drafts` (`Drafts::new`,
`list`, `read`, `write_result`, `remove`, `clean_up`, `dir` for the watcher); the app does not
open the files itself. Writes take `<data>/locks/design-drafts.lock`.

`design-drafts/<id>.json`, `<id>` = `draft-` and 16 hex digits:

| Field | Holds |
|---|---|
| `format`, `version` | `starorg-codex-design-draft`, 1 |
| `id`, `kind`, `name` | `kind`: `design`, `panel` or `look` (`overlay` later); `name` is only to show |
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

`write_result` with `saved` or `discarded` also removes the draft; the answer stays 14 days for
`design_draft_status`. It writes nothing and says `false` when the draft is gone or has a newer round:
read it again. The assistant reads `error` and `parts`: no paths, device names or live values in them.

The switch is `[mcp] design_drafts = true` in `config.toml` (absent: off), written by the command
`set_mcp_design_drafts` and shown as `McpStatus.design_drafts`. Both transports read it at every
list and call; a client that lists tools only once at its start needs a reconnect to see them.

## Privacy

`designs_list` and `design_read` send the names and texts the player typed into their designs to the
assistant they connected. The switch says so. No live values, no player data, no device names and
no monitor names are in any answer.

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
